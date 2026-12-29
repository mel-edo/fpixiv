use thiserror::Error;

#[derive(Debug, Error)]
pub enum AppError {
    #[error("HTTP request failed: {0}")]
    Http(#[from] reqwest::Error),

    #[error("Upstream returned non-success status {status} for {url}")]
    UpstreamStatus { status: u16, url: String },

    #[error("Invalid pximg:// URI: {0}")]
    InvalidUri(String),

    #[error("Cache I/O error: {0}")]
    Io(#[from] std::io::Error),

    #[error("SQLite cache error: {0}")]
    Sqlite(#[from] rusqlite::Error),

    #[error("Singleflight leader cancelled before completion")]
    SingleflightCancelled,
}

pub type AppResult<T> = Result<T, AppError>;
