use std::collections::{HashMap, HashSet};
use std::sync::Arc;
use std::time::Instant;

use egui::{ColorImage, TextureHandle, TextureOptions};
use fpixiv_core::models::{CacheKey, SizeTier};
use fpixiv_core::proxy::ImageProxy;
use tokio::sync::{mpsc, Semaphore};

const MAX_VRAM_BYTES: usize = 256 * 1024 * 1024;
const MAX_TEXTURE_COUNT: usize = 400;
const MAX_UPLOADS_PER_FRAME: usize = 8;
const MAX_DECODED_DIM: u32 = 3072;

pub struct DecodedImage {
    pub key: String,
    pub image: ColorImage,
}

struct CachedTexture {
    handle: TextureHandle,
    bytes: usize,
    last_used_frame: u64,
    loaded_at: Instant,
}

/// Off-thread image decoder + bounded VRAM LRU texture cache.
/// Never decodes images on the UI render thread and caps GPU uploads per frame
/// so scrolling and pan/zoom stay locked at native display refresh rate.
pub struct TextureManager {
    proxy: Arc<ImageProxy>,
    runtime: tokio::runtime::Handle,
    tx: mpsc::UnboundedSender<Result<DecodedImage, String>>,
    rx: mpsc::UnboundedReceiver<Result<DecodedImage, String>>,
    fg_sem: Arc<Semaphore>,
    bg_sem: Arc<Semaphore>,
    textures: HashMap<String, CachedTexture>,
    in_flight: HashSet<String>,
    failed: HashSet<String>,
    total_vram_bytes: usize,
    frame_idx: u64,
}

impl TextureManager {
    pub fn new(proxy: Arc<ImageProxy>, runtime: tokio::runtime::Handle) -> Self {
        let (tx, rx) = mpsc::unbounded_channel();
        Self {
            proxy,
            runtime,
            tx,
            rx,
            fg_sem: Arc::new(Semaphore::new(8)),
            bg_sem: Arc::new(Semaphore::new(2)),
            textures: HashMap::new(),
            in_flight: HashSet::new(),
            failed: HashSet::new(),
            total_vram_bytes: 0,
            frame_idx: 0,
        }
    }

    pub fn begin_frame(&mut self, ctx: &egui::Context) {
        self.frame_idx = self.frame_idx.wrapping_add(1);
        let mut uploaded = 0usize;

        while uploaded < MAX_UPLOADS_PER_FRAME {
            match self.rx.try_recv() {
                Ok(Ok(decoded)) => {
                    self.in_flight.remove(&decoded.key);
                    self.failed.remove(&decoded.key);
                    let bytes = decoded.image.size[0] * decoded.image.size[1] * 4;
                    let handle = ctx.load_texture(
                        decoded.key.clone(),
                        decoded.image,
                        TextureOptions::LINEAR,
                    );
                    if let Some(old) = self.textures.insert(
                        decoded.key,
                        CachedTexture {
                            handle,
                            bytes,
                            last_used_frame: self.frame_idx,
                            loaded_at: Instant::now(),
                        },
                    ) {
                        self.total_vram_bytes = self.total_vram_bytes.saturating_sub(old.bytes);
                    }
                    self.total_vram_bytes = self.total_vram_bytes.saturating_add(bytes);
                    uploaded += 1;
                }
                Ok(Err(failed_key)) => {
                    self.in_flight.remove(&failed_key);
                    if self.failed.len() > 1000 {
                        self.failed.clear();
                    }
                    self.failed.insert(failed_key);
                }
                Err(_) => break,
            }
        }

        if uploaded == MAX_UPLOADS_PER_FRAME {
            ctx.request_repaint();
        }

        self.evict_if_needed();
    }

    fn evict_if_needed(&mut self) {
        if self.total_vram_bytes <= MAX_VRAM_BYTES && self.textures.len() <= MAX_TEXTURE_COUNT {
            return;
        }

        let mut entries: Vec<(String, u64, usize)> = self
            .textures
            .iter()
            .map(|(k, v)| (k.clone(), v.last_used_frame, v.bytes))
            .collect();
        entries.sort_by_key(|(_, frame, _)| *frame);

        let target_bytes = MAX_VRAM_BYTES * 85 / 100;
        let target_count = MAX_TEXTURE_COUNT * 85 / 100;
        for (key, _, bytes) in entries {
            if self.total_vram_bytes <= target_bytes && self.textures.len() <= target_count {
                break;
            }
            if self.textures.remove(&key).is_some() {
                self.total_vram_bytes = self.total_vram_bytes.saturating_sub(bytes);
            }
        }
    }

    /// Returns `(TextureId, size, fade_alpha)` if already in VRAM, or schedules an async
    /// fetch + off-thread decode if not already in flight.
    pub fn get_or_request(
        &mut self,
        ctx: &egui::Context,
        illust_id: u64,
        page_index: u32,
        tier: SizeTier,
        url: &str,
    ) -> Option<(egui::TextureId, [usize; 2], f32)> {
        if url.is_empty() {
            return None;
        }
        let cache_key = CacheKey::new(illust_id, page_index, tier);
        let storage_key = cache_key.as_storage_key();

        if let Some(entry) = self.textures.get_mut(&storage_key) {
            entry.last_used_frame = self.frame_idx;
            let elapsed = entry.loaded_at.elapsed().as_secs_f32();
            let alpha = (elapsed / 0.15).clamp(0.0, 1.0);
            if alpha < 1.0 {
                ctx.request_repaint();
            }
            return Some((entry.handle.id(), entry.handle.size(), alpha));
        }

        self.spawn_decode(ctx, cache_key, storage_key, url, true);
        None
    }

    /// Schedules a low-priority background fetch + decode into VRAM without starving
    /// currently visible pages.
    pub fn predecode_page(
        &mut self,
        ctx: &egui::Context,
        illust_id: u64,
        page_index: u32,
        tier: SizeTier,
        url: &str,
    ) {
        if url.is_empty() {
            return;
        }
        let cache_key = CacheKey::new(illust_id, page_index, tier);
        let storage_key = cache_key.as_storage_key();
        if self.textures.contains_key(&storage_key) {
            return;
        }
        self.spawn_decode(ctx, cache_key, storage_key, url, false);
    }

    fn spawn_decode(
        &mut self,
        ctx: &egui::Context,
        cache_key: CacheKey,
        storage_key: String,
        url: &str,
        high_priority: bool,
    ) {
        if self.in_flight.contains(&storage_key) || self.failed.contains(&storage_key) {
            return;
        }

        self.in_flight.insert(storage_key.clone());
        let proxy = Arc::clone(&self.proxy);
        let tx = self.tx.clone();
        let url_owned = url.to_owned();
        let ctx_clone = ctx.clone();
        let sem = if high_priority {
            Arc::clone(&self.fg_sem)
        } else {
            Arc::clone(&self.bg_sem)
        };

        self.runtime.spawn(async move {
            let _permit = sem.acquire_owned().await.ok();
            let res = match proxy.get_or_fetch(&cache_key, &url_owned).await {
                Ok(cached) => {
                    let bytes = cached.bytes;
                    let sk = storage_key.clone();
                    tokio::task::spawn_blocking(move || decode_color_image(&bytes))
                        .await
                        .ok()
                        .flatten()
                        .map(|image| DecodedImage { key: sk, image })
                        .ok_or(storage_key)
                }
                Err(_) => Err(storage_key),
            };
            let _ = tx.send(res);
            ctx_clone.request_repaint();
        });
    }

    pub fn is_cached_in_vram(&self, illust_id: u64, page_index: u32, tier: SizeTier) -> bool {
        let key = CacheKey::new(illust_id, page_index, tier).as_storage_key();
        self.textures.contains_key(&key)
    }
}

fn decode_color_image(bytes: &[u8]) -> Option<ColorImage> {
    let mut img = image::load_from_memory(bytes).ok()?;
    let (w, h) = (img.width(), img.height());
    if w > MAX_DECODED_DIM || h > MAX_DECODED_DIM {
        img = img.resize(
            MAX_DECODED_DIM,
            MAX_DECODED_DIM,
            image::imageops::FilterType::Triangle,
        );
    }
    let rgba = img.to_rgba8();
    let size = [rgba.width() as usize, rgba.height() as usize];
    Some(ColorImage::from_rgba_unmultiplied(size, rgba.as_raw()))
}
