use serde::{Deserialize, Serialize};
use std::cmp::Ordering;
use std::collections::{BinaryHeap, HashMap};
use std::sync::atomic::{AtomicU64, Ordering as AtomicOrdering};
use std::sync::{Arc, Mutex, RwLock};
use tokio::sync::{Notify, Semaphore};
use tokio_util::sync::CancellationToken;
use tracing::debug;

use crate::models::{CacheKey, PageUrls, SizeTier};
use crate::proxy::ImageProxy;

pub const DEFAULT_PREFETCH_CONCURRENCY: usize = 4;

#[derive(Debug, Clone, Copy, PartialEq, Eq, PartialOrd, Ord, Serialize, Deserialize)]
pub enum Priority {
    P0 = 0,    // Critical: currently visible page
    Hover = 1, // Hover-intent preload (higher than P1/P2/P3)
    P1 = 2,    // High: n+1, n+2, n+3, n-1
    P2 = 3,    // Normal: n+4..n+10 (or remaining pages if <= 30 pages)
    P3 = 4,    // Low: feed thumbnails & related artworks
}

#[derive(Debug, Clone, Serialize)]
pub struct PrefetchProgressEvent {
    pub illust_id: u64,
    pub page_index: u32,
    pub tier: SizeTier,
}

pub type ProgressCallback = Arc<dyn Fn(PrefetchProgressEvent) + Send + Sync>;

#[derive(Clone)]
struct PrefetchTask {
    priority: Priority,
    seq: u64,
    key: CacheKey,
    url: String,
    cancel: CancellationToken,
}

impl PartialEq for PrefetchTask {
    fn eq(&self, other: &Self) -> bool {
        self.priority == other.priority && self.seq == other.seq
    }
}

impl Eq for PrefetchTask {}

impl PartialOrd for PrefetchTask {
    fn partial_cmp(&self, other: &Self) -> Option<Ordering> {
        Some(self.cmp(other))
    }
}

impl Ord for PrefetchTask {
    fn cmp(&self, other: &Self) -> Ordering {
        // Reverse ordering so BinaryHeap (max-heap) pops lowest Priority value (P0) first,
        // and lowest seq (FIFO) within the same priority.
        other
            .priority
            .cmp(&self.priority)
            .then_with(|| other.seq.cmp(&self.seq))
    }
}

/// Windowed multi-page prefetcher with `P0-P3` priority queue, bounded semaphore concurrency,
/// and instant cancellation on page jump or viewer close.
pub struct PrefetchManager {
    proxy: Arc<ImageProxy>,
    semaphore: RwLock<Arc<Semaphore>>,
    concurrency: AtomicU64,
    queue: Arc<Mutex<BinaryHeap<PrefetchTask>>>,
    queued_keys: Arc<Mutex<HashMap<String, Priority>>>,
    notify: Arc<Notify>,
    seq: AtomicU64,
    active_post_id: Mutex<Option<u64>>,
    active_post_token: Mutex<Option<CancellationToken>>,
    active_p01_tokens: Mutex<HashMap<u32, CancellationToken>>,
    active_hover_token: Mutex<Option<CancellationToken>>,
    on_progress: RwLock<Option<ProgressCallback>>,
}

impl PrefetchManager {
    pub fn new(proxy: Arc<ImageProxy>, concurrency: usize) -> Arc<Self> {
        let clamped = concurrency.clamp(2, 8);
        let manager = Arc::new(Self {
            proxy,
            semaphore: RwLock::new(Arc::new(Semaphore::new(clamped))),
            concurrency: AtomicU64::new(clamped as u64),
            queue: Arc::new(Mutex::new(BinaryHeap::new())),
            queued_keys: Arc::new(Mutex::new(HashMap::new())),
            notify: Arc::new(Notify::new()),
            seq: AtomicU64::new(0),
            active_post_id: Mutex::new(None),
            active_post_token: Mutex::new(None),
            active_p01_tokens: Mutex::new(HashMap::new()),
            active_hover_token: Mutex::new(None),
            on_progress: RwLock::new(None),
        });
        manager
    }

    pub fn set_progress_callback(&self, cb: ProgressCallback) {
        *self.on_progress.write().expect("progress rwlock poisoned") = Some(cb);
    }

    pub fn set_concurrency(&self, concurrency: usize) {
        let clamped = concurrency.clamp(2, 8);
        self.concurrency
            .store(clamped as u64, AtomicOrdering::Relaxed);
        *self.semaphore.write().expect("semaphore rwlock poisoned") =
            Arc::new(Semaphore::new(clamped));
        self.notify.notify_one();
    }

    pub fn get_concurrency(&self) -> usize {
        self.concurrency.load(AtomicOrdering::Relaxed) as usize
    }

    /// Spawns the background dispatcher loop that drains the priority queue.
    /// Acquires the semaphore permit *before* popping the heap so a newer P0 task
    /// never waits behind an already-popped lower-priority task.
    pub fn spawn_worker(self: &Arc<Self>, shutdown: CancellationToken) {
        let mgr = Arc::clone(self);
        tauri::async_runtime::spawn(async move {
            loop {
                // Ensure there is at least one non-cancelled task before acquiring a permit.
                let has_work = {
                    let mut heap = mgr.queue.lock().expect("prefetch heap poisoned");
                    let mut qkeys = mgr.queued_keys.lock().expect("queued_keys poisoned");
                    while let Some(top) = heap.peek() {
                        if top.cancel.is_cancelled() {
                            if let Some(popped) = heap.pop() {
                                qkeys.remove(&popped.key.as_storage_key());
                            }
                        } else {
                            break;
                        }
                    }
                    !heap.is_empty()
                };

                if !has_work {
                    tokio::select! {
                        _ = shutdown.cancelled() => break,
                        _ = mgr.notify.notified() => continue,
                    }
                }

                let sem = mgr
                    .semaphore
                    .read()
                    .expect("semaphore rwlock poisoned")
                    .clone();

                let permit = tokio::select! {
                    _ = shutdown.cancelled() => break,
                    res = sem.acquire_owned() => match res {
                        Ok(p) => p,
                        Err(_) => continue,
                    }
                };

                // Pop the highest-priority non-cancelled task *after* acquiring the permit.
                let maybe_task = {
                    let mut heap = mgr.queue.lock().expect("prefetch heap poisoned");
                    let mut qkeys = mgr.queued_keys.lock().expect("queued_keys poisoned");
                    let mut popped = None;
                    while let Some(task) = heap.pop() {
                        qkeys.remove(&task.key.as_storage_key());
                        if !task.cancel.is_cancelled() {
                            popped = Some(task);
                            break;
                        }
                    }
                    popped
                };

                let Some(task) = maybe_task else {
                    drop(permit);
                    continue;
                };

                let mgr_clone = Arc::clone(&mgr);
                tokio::spawn(async move {
                    let _permit = permit;
                    if task.cancel.is_cancelled() {
                        return;
                    }
                    if mgr_clone
                        .proxy
                        .get_or_fetch_cancellable(&task.key, &task.url, task.cancel.clone())
                        .await
                        .is_ok()
                    {
                        if let Some(cb) = mgr_clone
                            .on_progress
                            .read()
                            .expect("progress rwlock poisoned")
                            .as_ref()
                        {
                            cb(PrefetchProgressEvent {
                                illust_id: task.key.illust_id,
                                page_index: task.key.page_index,
                                tier: task.key.size_tier,
                            });
                        }
                    }
                });
            }
        });
    }

    /// Cancels any previous post's tasks (or demotes/cancels `P0/P1` pages outside `current_page ± 2`
    /// on the same post) and enqueues the new priority window around `current_page`.
    pub fn prefetch_post_window(
        &self,
        illust_id: u64,
        pages: &[PageUrls],
        current_page: u32,
        tier: SizeTier,
    ) {
        let same_post = {
            let mut post_guard = self.active_post_id.lock().expect("active_post_id poisoned");
            let same = *post_guard == Some(illust_id);
            *post_guard = Some(illust_id);
            same
        };

        let post_token = {
            let mut guard = self
                .active_post_token
                .lock()
                .expect("active_post_token poisoned");
            if same_post {
                guard.get_or_insert_with(CancellationToken::new).clone()
            } else {
                let new_token = CancellationToken::new();
                if let Some(prev) = guard.replace(new_token.clone()) {
                    prev.cancel();
                }
                new_token
            }
        };

        // Cancel P0/P1 tokens for pages that left the current_page ± 2 viewport window.
        let mut p01_map = self
            .active_p01_tokens
            .lock()
            .expect("active_p01_tokens poisoned");
        if !same_post {
            for (_, tok) in p01_map.drain() {
                tok.cancel();
            }
        } else {
            p01_map.retain(|&page_idx, tok| {
                let in_window = page_idx.abs_diff(current_page) <= 2;
                if !in_window {
                    tok.cancel();
                }
                in_window
            });
        }

        let plan = build_window_plan(pages.len(), current_page as usize);
        if plan.is_empty() {
            return;
        }

        {
            let mut heap = self.queue.lock().expect("prefetch heap poisoned");
            let mut qkeys = self.queued_keys.lock().expect("queued_keys poisoned");
            for (idx, priority) in plan {
                if let Some(page_urls) = pages.get(idx) {
                    let url = match tier {
                        SizeTier::SquareMedium => &page_urls.square_medium,
                        SizeTier::Medium => &page_urls.medium,
                        SizeTier::Large => &page_urls.large,
                        SizeTier::Original => &page_urls.original,
                    };
                    if url.is_empty() {
                        continue;
                    }
                    let key = CacheKey::new(illust_id, idx as u32, tier);
                    let sk = key.as_storage_key();
                    if let Some(&existing_prio) = qkeys.get(&sk) {
                        if existing_prio <= priority {
                            continue;
                        }
                    }
                    let task_cancel = if matches!(priority, Priority::P0 | Priority::P1) {
                        p01_map
                            .entry(idx as u32)
                            .or_insert_with(|| post_token.child_token())
                            .clone()
                    } else {
                        post_token.clone()
                    };
                    qkeys.insert(sk, priority);
                    let seq = self.seq.fetch_add(1, AtomicOrdering::Relaxed);
                    heap.push(PrefetchTask {
                        priority,
                        seq,
                        key,
                        url: url.clone(),
                        cancel: task_cancel,
                    });
                }
            }

            // When viewing Large, also background-prefetch Original for the current page (P2)
            // and next page (P3) so pressing 'O' / zooming is instantaneous without starving P0/P1.
            if tier == SizeTier::Large {
                for (offset, prio) in [(0usize, Priority::P2), (1usize, Priority::P3)] {
                    let target_idx = current_page as usize + offset;
                    if let Some(page_urls) = pages.get(target_idx) {
                        if !page_urls.original.is_empty() {
                            let key = CacheKey::new(
                                illust_id,
                                target_idx as u32,
                                SizeTier::Original,
                            );
                            let sk = key.as_storage_key();
                            if let Some(&existing_prio) = qkeys.get(&sk) {
                                if existing_prio <= prio {
                                    continue;
                                }
                            }
                            qkeys.insert(sk, prio);
                            let seq = self.seq.fetch_add(1, AtomicOrdering::Relaxed);
                            heap.push(PrefetchTask {
                                priority: prio,
                                seq,
                                key,
                                url: page_urls.original.clone(),
                                cancel: post_token.clone(),
                            });
                        }
                    }
                }
            }
        }

        debug!(
            "Scheduled windowed prefetch for illust {} around page {} ({} pages)",
            illust_id,
            current_page,
            pages.len()
        );
        self.notify.notify_one();
    }

    /// Cancels all active post prefetch tasks (e.g. when closing the viewer).
    pub fn cancel_post_prefetch(&self) {
        *self.active_post_id.lock().expect("active_post_id poisoned") = None;
        for (_, tok) in self
            .active_p01_tokens
            .lock()
            .expect("active_p01_tokens poisoned")
            .drain()
        {
            tok.cancel();
        }
        let mut guard = self
            .active_post_token
            .lock()
            .expect("active_post_token poisoned");
        if let Some(prev) = guard.take() {
            prev.cancel();
        }
    }

    /// Cancels any previous hover preload and enqueues `items` at `Priority::Hover`.
    pub fn enqueue_hover_prefetch(&self, items: Vec<(CacheKey, String)>) {
        let new_token = CancellationToken::new();
        {
            let mut guard = self
                .active_hover_token
                .lock()
                .expect("active_hover_token poisoned");
            if let Some(prev) = guard.replace(new_token.clone()) {
                prev.cancel();
            }
        }
        if items.is_empty() {
            return;
        }
        {
            let mut heap = self.queue.lock().expect("prefetch heap poisoned");
            let mut qkeys = self.queued_keys.lock().expect("queued_keys poisoned");
            for (key, url) in items {
                if url.is_empty() {
                    continue;
                }
                let sk = key.as_storage_key();
                if let Some(&existing_prio) = qkeys.get(&sk) {
                    if existing_prio <= Priority::Hover {
                        continue;
                    }
                }
                qkeys.insert(sk, Priority::Hover);
                let seq = self.seq.fetch_add(1, AtomicOrdering::Relaxed);
                heap.push(PrefetchTask {
                    priority: Priority::Hover,
                    seq,
                    key,
                    url,
                    cancel: new_token.clone(),
                });
            }
        }
        self.notify.notify_one();
    }

    /// Cancels any active hover preload (called on mouse leave / blur).
    pub fn cancel_hover_prefetch(&self) {
        let mut guard = self
            .active_hover_token
            .lock()
            .expect("active_hover_token poisoned");
        if let Some(prev) = guard.take() {
            prev.cancel();
        }
    }

    /// Enqueues `P3` (low-priority) background tasks for feed thumbnails or related artworks.
    pub fn enqueue_low_priority(&self, items: Vec<(CacheKey, String)>) {
        if items.is_empty() {
            return;
        }
        let token = CancellationToken::new();
        {
            let mut heap = self.queue.lock().expect("prefetch heap poisoned");
            let mut qkeys = self.queued_keys.lock().expect("queued_keys poisoned");
            for (key, url) in items {
                if url.is_empty() {
                    continue;
                }
                let sk = key.as_storage_key();
                if qkeys.contains_key(&sk) {
                    continue;
                }
                qkeys.insert(sk, Priority::P3);
                let seq = self.seq.fetch_add(1, AtomicOrdering::Relaxed);
                heap.push(PrefetchTask {
                    priority: Priority::P3,
                    seq,
                    key,
                    url,
                    cancel: token.clone(),
                });
            }
        }
        self.notify.notify_one();
    }

    /// Returns per-page cache status (`true` = cached in L1 or L2) for `illust_id`.
    pub async fn get_post_cache_status(
        &self,
        illust_id: u64,
        page_count: u32,
        tier: SizeTier,
    ) -> Vec<bool> {
        let mut status = Vec::with_capacity(page_count as usize);
        for p in 0..page_count {
            let key = CacheKey::new(illust_id, p, tier);
            let cached = self.proxy.cache.contains(&key).await.unwrap_or(false);
            status.push(cached);
        }
        status
    }
}

/// Computes `(page_index, Priority)` pairs:
/// - `P0`: `current`
/// - `P1`: `current + 1`, `current + 2`, `current - 1`
/// - `P2`: `current + 3 ..= current + 6` (or all remaining pages when `total_pages <= 20`)
pub fn build_window_plan(total_pages: usize, current: usize) -> Vec<(usize, Priority)> {
    if total_pages == 0 || current >= total_pages {
        return Vec::new();
    }

    let mut seen = vec![false; total_pages];
    let mut plan = Vec::with_capacity(total_pages);

    let mut push = |idx: usize, prio: Priority| {
        if idx < total_pages && !seen[idx] {
            seen[idx] = true;
            plan.push((idx, prio));
        }
    };

    push(current, Priority::P0);
    push(current + 1, Priority::P1);
    push(current + 2, Priority::P1);
    if current > 0 {
        push(current - 1, Priority::P1);
    }

    if total_pages <= 20 {
        for idx in (current + 3)..total_pages {
            push(idx, Priority::P2);
        }
        for idx in 0..current {
            push(idx, Priority::P2);
        }
    } else {
        for idx in (current + 3)..=(current + 6) {
            push(idx, Priority::P2);
        }
    }

    plan
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn window_plan_for_large_post_prioritizes_correctly() {
        let plan = build_window_plan(30, 5);
        assert_eq!(plan[0], (5, Priority::P0));
        assert_eq!(plan[1], (6, Priority::P1));
        assert_eq!(plan[2], (7, Priority::P1));
        assert_eq!(plan[3], (4, Priority::P1));
        assert_eq!(
            &plan[4..],
            &[
                (8, Priority::P2),
                (9, Priority::P2),
                (10, Priority::P2),
                (11, Priority::P2),
            ]
        );
    }

    #[test]
    fn window_plan_for_small_post_schedules_all_remaining_pages() {
        let plan = build_window_plan(8, 2);
        assert_eq!(plan.len(), 8);
        assert_eq!(plan[0], (2, Priority::P0));
        assert!(plan.contains(&(0, Priority::P2)));
        assert!(plan.contains(&(7, Priority::P2)));
    }

    #[test]
    fn priority_heap_pops_p0_before_p3_fifo() {
        let mut heap = BinaryHeap::new();
        let cancel = CancellationToken::new();

        heap.push(PrefetchTask {
            priority: Priority::P3,
            seq: 1,
            key: CacheKey::new(1, 0, SizeTier::Medium),
            url: String::new(),
            cancel: cancel.clone(),
        });
        heap.push(PrefetchTask {
            priority: Priority::P1,
            seq: 2,
            key: CacheKey::new(1, 1, SizeTier::Large),
            url: String::new(),
            cancel: cancel.clone(),
        });
        heap.push(PrefetchTask {
            priority: Priority::P0,
            seq: 3,
            key: CacheKey::new(1, 0, SizeTier::Large),
            url: String::new(),
            cancel: cancel.clone(),
        });
        heap.push(PrefetchTask {
            priority: Priority::Hover,
            seq: 4,
            key: CacheKey::new(2, 0, SizeTier::Large),
            url: String::new(),
            cancel,
        });

        assert_eq!(heap.pop().unwrap().priority, Priority::P0);
        assert_eq!(heap.pop().unwrap().priority, Priority::Hover);
        assert_eq!(heap.pop().unwrap().priority, Priority::P1);
        assert_eq!(heap.pop().unwrap().priority, Priority::P3);
    }

    #[test]
    fn viewport_demotion_cancels_p01_outside_plus_minus_two() {
        let dir = tempfile::TempDir::new().unwrap();
        let cache = crate::cache::TwoTierCache::new(dir.path(), 1024, 1024 * 1024).unwrap();
        let client = crate::proxy::client::build_http_client().unwrap();
        let proxy = Arc::new(crate::proxy::ImageProxy::new(client, cache));
        let mgr = PrefetchManager::new(proxy, 4);

        let pages: Vec<PageUrls> = (0..12)
            .map(|i| PageUrls {
                square_medium: format!("https://i.pximg.net/sq_{i}.jpg"),
                medium: format!("https://i.pximg.net/med_{i}.jpg"),
                large: format!("https://i.pximg.net/lg_{i}.jpg"),
                original: format!("https://i.pximg.net/orig_{i}.jpg"),
            })
            .collect();

        mgr.prefetch_post_window(100, &pages, 0, SizeTier::Large);
        let tok0 = mgr
            .active_p01_tokens
            .lock()
            .unwrap()
            .get(&0)
            .unwrap()
            .clone();
        let tok2 = mgr
            .active_p01_tokens
            .lock()
            .unwrap()
            .get(&2)
            .unwrap()
            .clone();

        // Jump to page 4: page 0 is outside 4 ± 2 so it must be cancelled; page 2 is inside 4 ± 2.
        mgr.prefetch_post_window(100, &pages, 4, SizeTier::Large);
        assert!(
            tok0.is_cancelled(),
            "page 0 left ±2 window and must be cancelled"
        );
        assert!(
            !tok2.is_cancelled(),
            "page 2 is within ±2 window and must stay active"
        );
    }
}
