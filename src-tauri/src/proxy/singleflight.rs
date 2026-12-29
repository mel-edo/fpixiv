use std::collections::HashMap;
use std::future::Future;
use std::sync::{Arc, Mutex};
use tokio::sync::watch;

use crate::error::{AppError, AppResult};
use crate::models::CachedImage;

type FlightResult = Result<CachedImage, String>;
type FlightMap = HashMap<String, watch::Receiver<Option<FlightResult>>>;

/// Deduplicates concurrent requests for the same key (singleflight pattern).
///
/// If multiple callers request the same image URL simultaneously (e.g., UI + prefetcher),
/// only one upstream fetch executes; all other callers await the same result.
#[derive(Clone, Default)]
pub struct Singleflight {
    in_flight: Arc<Mutex<FlightMap>>,
}

impl Singleflight {
    pub fn new() -> Self {
        Self::default()
    }

    /// Executes `work` for `key` if no request for `key` is currently in flight.
    /// Otherwise awaits the in-flight request's outcome and returns a zero-copy clone.
    pub async fn do_work<F, Fut>(&self, key: &str, work: F) -> AppResult<CachedImage>
    where
        F: FnOnce() -> Fut,
        Fut: Future<Output = AppResult<CachedImage>>,
    {
        enum Role {
            Leader(watch::Sender<Option<FlightResult>>),
            Follower(watch::Receiver<Option<FlightResult>>),
        }

        let role = {
            let mut map = self.in_flight.lock().expect("singleflight mutex poisoned");
            if let Some(rx) = map.get(key) {
                Role::Follower(rx.clone())
            } else {
                let (tx, rx) = watch::channel(None);
                map.insert(key.to_owned(), rx);
                Role::Leader(tx)
            }
        };

        match role {
            Role::Follower(mut rx) => {
                let res = rx
                    .wait_for(|v| v.is_some())
                    .await
                    .map_err(|_| AppError::SingleflightCancelled)?;
                match res.as_ref().expect("wait_for guaranteed Some") {
                    Ok(img) => Ok(img.clone()),
                    Err(msg) => Err(AppError::InvalidUri(msg.clone())),
                }
            }
            Role::Leader(tx) => {
                // Ensure the key is removed from `in_flight` even if `work()` panics or is cancelled.
                struct Guard {
                    in_flight: Arc<Mutex<FlightMap>>,
                    key: String,
                }
                impl Drop for Guard {
                    fn drop(&mut self) {
                        if let Ok(mut map) = self.in_flight.lock() {
                            map.remove(&self.key);
                        }
                    }
                }

                let _guard = Guard {
                    in_flight: Arc::clone(&self.in_flight),
                    key: key.to_owned(),
                };

                let result = work().await;
                let broadcast_val = match &result {
                    Ok(img) => Ok(img.clone()),
                    Err(e) => Err(e.to_string()),
                };
                let _ = tx.send(Some(broadcast_val));
                result
            }
        }
    }
}

#[cfg(test)]
mod tests {
    use super::*;
    use bytes::Bytes;
    use std::sync::atomic::{AtomicUsize, Ordering};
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
                    .do_work("12345_p0_large", || async move {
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
            .do_work("12345_p0_large", || async move {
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
}
