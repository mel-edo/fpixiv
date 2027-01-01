use std::path::{Path, PathBuf};
use serde::{Deserialize, Serialize};

use crate::models::{CacheKey, SizeTier};
use crate::proxy::ImageProxy;

#[derive(Debug, Clone, Deserialize)]
pub struct DownloadPageSpec {
    pub page_index: u32,
    pub original_url: String,
}

#[derive(Debug, Clone, Serialize)]
pub struct DownloadReport {
    pub folder: String,
    pub saved_count: usize,
    pub skipped_existing: usize,
}

pub async fn download_original_pages(
    proxy: &ImageProxy,
    downloads_root: &Path,
    illust_id: u64,
    user_id: u64,
    user_name: &str,
    pages: Vec<DownloadPageSpec>,
) -> Result<DownloadReport, String> {
    let base_dir = downloads_root.join("fpixiv");
    let artist_dir = resolve_artist_folder(&base_dir, user_name, user_id)
        .map_err(|e| format!("Failed to prepare artist folder: {e}"))?;

    let mut saved_count = 0usize;
    let mut skipped_existing = 0usize;

    for spec in pages {
        if spec.original_url.is_empty() {
            continue;
        }
        let ext = extract_ext_from_url(&spec.original_url);
        let file_name = sanitize_component(&format!("{illust_id}_p{}.{ext}", spec.page_index));
        let dest = artist_dir.join(file_name);

        if dest.exists() {
            skipped_existing += 1;
            continue;
        }

        let key = CacheKey::new(illust_id, spec.page_index, SizeTier::Original);
        let img = proxy
            .get_or_fetch(&key, &spec.original_url)
            .await
            .map_err(|e| e.to_string())?;

        match tokio::fs::OpenOptions::new()
            .write(true)
            .create_new(true)
            .open(&dest)
            .await
        {
            Ok(mut file) => {
                use tokio::io::AsyncWriteExt;
                file.write_all(&img.bytes)
                    .await
                    .map_err(|e| format!("Write failed: {e}"))?;
                saved_count += 1;
            }
            Err(e) if e.kind() == std::io::ErrorKind::AlreadyExists => {
                skipped_existing += 1;
            }
            Err(e) => return Err(format!("Failed to create file: {e}")),
        }
    }

    Ok(DownloadReport {
        folder: artist_dir.to_string_lossy().into_owned(),
        saved_count,
        skipped_existing,
    })
}

pub fn resolve_artist_folder(
    base_dir: &Path,
    artist: &str,
    artist_id: u64,
) -> std::io::Result<PathBuf> {
    std::fs::create_dir_all(base_dir)?;
    let suffix = format!("_{artist_id}");

    if let Ok(entries) = std::fs::read_dir(base_dir) {
        for entry in entries.flatten() {
            let path = entry.path();
            if path.is_dir() {
                if let Some(name) = path.file_name().and_then(|n| n.to_str()) {
                    if name.ends_with(&suffix) {
                        return Ok(path);
                    }
                }
            }
        }
    }

    let safe_artist = sanitize_component(artist);
    let safe_artist = if safe_artist.is_empty() {
        "artist".to_owned()
    } else {
        safe_artist
    };
    let folder = base_dir.join(format!("{safe_artist}_{artist_id}"));
    std::fs::create_dir_all(&folder)?;
    Ok(folder)
}

fn sanitize_component(raw: &str) -> String {
    raw.chars()
        .map(|c| match c {
            '/' | '\\' | ':' | '*' | '?' | '"' | '<' | '>' | '|' | '\0' => '_',
            c if c.is_control() => '_',
            c => c,
        })
        .collect::<String>()
        .trim()
        .trim_matches('.')
        .to_owned()
}

fn extract_ext_from_url(url: &str) -> String {
    let path = url.split('?').next().unwrap_or(url);
    let ext = path.rsplit_once('.').map(|(_, e)| e).unwrap_or("jpg");
    let clean = sanitize_component(&ext.to_ascii_lowercase());
    if clean.is_empty() {
        "jpg".to_owned()
    } else {
        clean
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn reuses_artist_folder_by_id_and_sanitizes_names() {
        let dir = tempfile::TempDir::new().unwrap();
        let base = dir.path().join("fpixiv");

        let first = resolve_artist_folder(&base, "Old/Name:Test", 4242).unwrap();
        assert_eq!(
            first.file_name().unwrap().to_str().unwrap(),
            "Old_Name_Test_4242"
        );

        let second = resolve_artist_folder(&base, "NewName", 4242).unwrap();
        assert_eq!(first, second);
    }
}
