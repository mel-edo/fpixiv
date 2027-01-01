use std::collections::HashMap;
use std::future::Future;
use std::sync::atomic::{AtomicUsize, Ordering};
use std::sync::{Arc, Mutex};
use tokio::sync::watch;
use tokio::task::AbortHandle;
use tokio_util::sync::CancellationToken;

use crate::error::{AppError, AppResult};
use crate::models::CachedImage;

#[derive(Clone, Debug)]
enum FlightError {
    UpstreamStatus { status: u16, url: String },
    Other(String),
}

impl From<&AppError> for FlightError {
    fn from(err: &AppError) -> Self {
        match err {
            AppError::UpstreamStatus { status, url } => Self::UpstreamStatus {
                status: *status,
                url: url.clone(),
            },
            other => Self::Other(other.to_string()),
        }
    }
}

impl From<&FlightError> for AppError {
    fn from(err: &FlightError) -> Self {
        match err {
            FlightError::UpstreamStatus { status, url } => AppError::UpstreamStatus {
                status: *status,
                url: url.clone(),
            },
            FlightError::Other(msg) => AppError::Other(msg.clone()),
        }
    }
}

type FlightResult = Result<CachedImage, FlightError>;

struct FlightEntry {
    rx: watch::Receiver<Option<FlightResult>>,
    waiters: AtomicUsize,
    abort_handle: Mutex<Option<AbortHandle>>,
}

type FlightMap = HashMap<String, Arc<FlightEntry>>;

/// Deduplicates concurrent requests for the same key (singleflight pattern).
///
/// Each upstream fetch runs in its own `tokio::spawn` task so:
/// - If a single waiter (e.g. a prefetch task) cancels, other waiters (e.g. UI) still succeed.
/// - Only when the last waiter drops/cancels is the upstream task aborted.
#[derive(Clone, Default)]
pub struct Singleflight {
    in_flight: Arc<Mutex<FlightMap>>,
}

impl Singleflight {
    pub fn new() -> Self {
        Self::default()
    }

    /// Executes `work` for `key` in a shared background task, or joins an existing flight.
    pub async fn do_work<F, Fut>(&self, key: &str, work: F) -> AppResult<CachedImage>
    where
        F: FnOnce() -> Fut + Send + 'static,
        Fut: Future<Output = AppResult<CachedImage>> + Send + 'static,
    {
        self.do_work_cancellable(key, CancellationToken::new(), work)
            .await
    }

    /// Same as `do_work`, but stops waiting immediately if `cancel` triggers.
    /// Does not abort the underlying fetch unless no other waiters remain.
    pub async fn do_work_cancellable<F, Fut>(
        &self,
        key: &str,
        cancel: CancellationToken,
        work: F,
    ) -> AppResult<CachedImage>
    where
        F: FnOnce() -> Fut + Send + 'static,
        Fut: Future<Output = AppResult<CachedImage>> + Send + 'static,
    {
        if cancel.is_cancelled() {
            return Err(AppError::SingleflightCancelled);
        }

        let entry = {
            let mut map = self.in_flight.lock().expect("singleflight mutex poisoned");
            if let Some(existing) = map.get(key) {
                existing.waiters.fetch_add(1, Ordering::SeqCst);
                Arc::clone(existing)
            } else {
                let (tx, rx) = watch::channel(None);
                let entry = Arc::new(FlightEntry {
                    rx,
                    waiters: AtomicUsize::new(1),
                    abort_handle: Mutex::new(None),
                });
                map.insert(key.to_owned(), Arc::clone(&entry));

                let in_flight_clone = Arc::clone(&self.in_flight);
                let key_owned = key.to_owned();
                let join = tokio::spawn(async move {
                    struct Cleanup {
                        in_flight: Arc<Mutex<FlightMap>>,
                        key: String,
                    }
                    impl Drop for Cleanup {
                        fn drop(&mut self) {
                            if let Ok(mut map) = self.in_flight.lock() {
                                map.remove(&self.key);
                            }
                        }
                    }
                    let _cleanup = Cleanup {
                        in_flight: in_flight_clone,
                        key: key_owned,
                    };

                    let result = work().await;
                    let broadcast_val = match &result {
                        Ok(img) => Ok(img.clone()),
                        Err(e) => Err(FlightError::from(e)),
                    };
                    let _ = tx.send(Some(broadcast_val));
                });

                *entry.abort_handle.lock().expect("abort handle poisoned") =
                    Some(join.abort_handle());
                entry
            }
        };

        struct WaiterGuard {
            in_flight: Arc<Mutex<FlightMap>>,
            key: String,
            entry: Arc<FlightEntry>,
        }
        impl Drop for WaiterGuard {
            fn drop(&mut self) {
                if self.entry.waiters.fetch_sub(1, Ordering::SeqCst) == 1 {
                    // Last waiter left; abort upstream fetch if it hasn't completed.
                    if let Ok(mut guard) = self.entry.abort_handle.lock() {
                        if let Some(handle) = guard.take() {
                            handle.abort();
                        }
                    }
                    if let Ok(mut map) = self.in_flight.lock() {
                        if let Some(cur) = map.get(&self.key) {
                            if Arc::ptr_eq(cur, &self.entry) {
                                map.remove(&self.key);
                            }
                        }
                    }
                }
            }
        }

        let _waiter_guard = WaiterGuard {
            in_flight: Arc::clone(&self.in_flight),
            key: key.to_owned(),
            entry: Arc::clone(&entry),
        };

        let mut rx = entry.rx.clone();
        tokio::select! {
            _ = cancel.cancelled() => Err(AppError::SingleflightCancelled),
            res = rx.wait_for(|v| v.is_some()) => {
                let guard = res.map_err(|_| AppError::SingleflightCancelled)?;
                match guard.as_ref().expect("wait_for guaranteed Some") {
                    Ok(img) => Ok(img.clone()),
                    Err(err) => Err(AppError::from(err)),
                }
            }
        }
    }
}

#[cfg(test)]
mod tests {
    use super::*;
    use bytes::Bytes;
    use std::sync::atomic::AtomicBool;
    use tokio::time::{sleep, Duration};

    #[tokio::test]
    async fn deduplicates_concurrent_requests_for_same_key() {
        let sf = Singleflight::new();
        let calls = Arc::new(AtomicUsize::new(0));

        let mut handles = Vec::new();
        for _ in 0..8 {
            let sf_clone = sf.clone();
            let calls_clone = Arc::clone(&calls);
            handles.push(tokio::spawn(async move {
                sf_clone
                    .do_work("12345_p0_large", move || async move {
                        calls_clone.fetch_add(1, Ordering::SeqCst);
                        sleep(Duration::from_millis(40)).await;
                        Ok(CachedImage {
                            bytes: Bytes::from_static(b"deduped-image-bytes"),
                            content_type: "image/png".to_owned(),
                        })
                    })
                    .await
            }));
        }

        for h in handles {
            let res = h.await.unwrap().unwrap();
            assert_eq!(res.bytes.as_ref(), b"deduped-image-bytes");
            assert_eq!(res.content_type, "image/png");
        }

        assert_eq!(
            calls.load(Ordering::SeqCst),
            1,
            "all 8 concurrent callers must share 1 upstream execution"
        );

        // After completion, a subsequent request for the same key executes again.
        let calls_clone = Arc::clone(&calls);
        let res2 = sf
            .do_work("12345_p0_large", move || async move {
                calls_clone.fetch_add(1, Ordering::SeqCst);
                Ok(CachedImage {
                    bytes: Bytes::from_static(b"fresh-bytes"),
                    content_type: "image/jpeg".to_owned(),
                })
            })
            .await
            .unwrap();
        assert_eq!(res2.bytes.as_ref(), b"fresh-bytes");
        assert_eq!(calls.load(Ordering::SeqCst), 2);
    }

    #[tokio::test]
    async fn cancelled_prefetch_does_not_fail_ui_waiter() {
        let sf = Singleflight::new();
        let prefetch_cancel = CancellationToken::new();
        let ui_cancel = CancellationToken::new();

        let sf1 = sf.clone();
        let pc = prefetch_cancel.clone();
        let prefetch_handle = tokio::spawn(async move {
            sf1.do_work_cancellable("999_p0_large", pc, || async move {
                sleep(Duration::from_millis(60)).await;
                Ok(CachedImage {
                    bytes: Bytes::from_static(b"shared-payload"),
                    content_type: "image/jpeg".to_owned(),
                })
            })
            .await
        });

        // Let prefetch start and register the flight
        sleep(Duration::from_millis(10)).await;

        let sf2 = sf.clone();
        let ui_handle = tokio::spawn(async move {
            sf2.do_work_cancellable("999_p0_large", ui_cancel, || async move {
                unreachable!("UI should join existing flight");
            })
            .await
        });

        // Cancel the prefetch waiter while UI is still waiting
        sleep(Duration::from_millis(10)).await;
        prefetch_cancel.cancel();

        assert!(matches!(
            prefetch_handle.await.unwrap(),
            Err(AppError::SingleflightCancelled)
        ));
        let ui_res = ui_handle.await.unwrap().unwrap();
        assert_eq!(ui_res.bytes.as_ref(), b"shared-payload");
    }

    #[tokio::test]
    async fn aborts_upstream_task_when_last_waiter_cancels() {
        let sf = Singleflight::new();
        let cancel = CancellationToken::new();
        let completed = Arc::new(AtomicBool::new(false));

        let sf1 = sf.clone();
        let c1 = cancel.clone();
        let comp = Arc::clone(&completed);
        let handle = tokio::spawn(async move {
            sf1.do_work_cancellable("777_p0_large", c1, move || async move {
                sleep(Duration::from_millis(200)).await;
                comp.store(true, Ordering::SeqCst);
                Ok(CachedImage {
                    bytes: Bytes::from_static(b"never"),
                    content_type: "image/jpeg".to_owned(),
                })
            })
            .await
        });

        sleep(Duration::from_millis(15)).await;
        cancel.cancel();
        assert!(matches!(
            handle.await.unwrap(),
            Err(AppError::SingleflightCancelled)
        ));

        sleep(Duration::from_millis(220)).await;
        assert!(
            !completed.load(Ordering::SeqCst),
            "upstream task must be aborted when no waiters remain"
        );
    }
}
