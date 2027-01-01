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

    #[error("Authentication required: {0}")]
    AuthRequired(String),

    #[error("Authentication failed: {0}")]
    AuthFailed(String),

    #[error("Keyring error: {0}")]
    Keyring(String),

    #[error("Pixiv API error ({status}): {message}")]
    ApiError { status: u16, message: String },

    #[error("Query syntax error: {0}")]
    QueryParse(String),

    #[error("{0}")]
    Other(String),
}

pub type AppResult<T> = Result<T, AppError>;
