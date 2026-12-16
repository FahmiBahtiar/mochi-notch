//! Typed errors for the platform layer.
//!
//! Each domain module owns an error enum derived with `thiserror` so callers
//! can match on the failure kind instead of parsing strings. Display strings
//! intentionally preserve the messages previously produced by
//! `Result<_, String>` so user-visible text and logs stay unchanged.

use thiserror::Error;

/// Errors from the WinHTTP transport in [`crate::http`].
#[derive(Debug, Error)]
pub enum HttpError {
    #[error("Unsupported URL scheme")]
    UnsupportedScheme,
    #[error("missing host")]
    MissingHost,
    #[error("Invalid HTTP method")]
    InvalidMethod,
    #[error("Invalid header")]
    InvalidHeader,
    #[error("HTTP request body exceeds maximum size")]
    RequestBodyTooLarge,
    #[error("WinHttpOpen failed")]
    OpenFailed,
    #[error("WinHttpSetTimeouts failed")]
    SetTimeoutsFailed,
    #[error("WinHttpConnect failed")]
    ConnectFailed,
    #[error("WinHttpOpenRequest failed")]
    OpenRequestFailed,
    #[error("WinHttpSetOption failed")]
    SetOptionFailed,
    #[error("WinHttpAddRequestHeaders failed")]
    AddHeadersFailed,
    #[error("WinHttpSendRequest failed")]
    SendFailed,
    #[error("WinHttpReceiveResponse failed")]
    ReceiveFailed,
    #[error("WinHttpQueryHeaders failed")]
    QueryHeadersFailed,
    #[error("WinHttpQueryDataAvailable failed")]
    QueryDataAvailableFailed,
    #[error("WinHttpReadData failed")]
    ReadDataFailed,
    #[error("HTTP response exceeded size limit")]
    ResponseTooLarge,
    #[error("Untrusted download URL")]
    UntrustedDownloadUrl,
    #[error("HTTP {0}")]
    HttpStatus(u32),
    #[error("Download exceeded size limit")]
    DownloadTooLarge,
    #[error("Too many redirects")]
    TooManyRedirects,
    #[error("Download size overflow")]
    DownloadSizeOverflow,
    #[error("{0}")]
    Url(#[from] url::ParseError),
    #[error("{0}")]
    Io(#[from] std::io::Error),
    #[error("{0}")]
    Message(String),
}

impl From<&str> for HttpError {
    fn from(value: &str) -> Self {
        Self::Message(value.to_string())
    }
}

/// Errors from the self-update flow in [`crate::updates`].
#[derive(Debug, Error)]
pub enum UpdateError {
    #[error("{0}")]
    Http(#[from] HttpError),
    #[error("{0}")]
    Io(#[from] std::io::Error),
    #[error("installer hash mismatch")]
    HashMismatch,
    #[error("installer size mismatch: expected {expected}, got {actual}")]
    SizeMismatch { expected: u64, actual: u64 },
    #[error("installer size out of range")]
    SizeOutOfRange,
    #[error("{0}")]
    Message(String),
}

impl From<&str> for UpdateError {
    fn from(value: &str) -> Self {
        Self::Message(value.to_string())
    }
}

/// Errors from Google OAuth / API calls in [`crate::google`] and [`crate::tasks`].
#[derive(Debug, Error)]
pub enum GoogleError {
    #[error("{0}")]
    Http(#[from] HttpError),
    #[error("{0}")]
    Io(#[from] std::io::Error),
    #[error("{0}")]
    Json(#[from] serde_json::Error),
    #[error("auth lock poisoned")]
    LockPoisoned,
    #[error("{0}")]
    Message(String),
}

impl From<&str> for GoogleError {
    fn from(value: &str) -> Self {
        Self::Message(value.to_string())
    }
}

/// Errors from local service operations (agent setup, radio toggles).
#[derive(Debug, Error)]
pub enum ServiceError {
    #[error("{0}")]
    Io(#[from] std::io::Error),
    #[error("{0}")]
    Json(#[from] serde_json::Error),
    #[error("{0}")]
    Message(String),
}

impl From<&str> for ServiceError {
    fn from(value: &str) -> Self {
        Self::Message(value.to_string())
    }
}

impl From<String> for ServiceError {
    fn from(value: String) -> Self {
        Self::Message(value)
    }
}

impl From<String> for GoogleError {
    fn from(value: String) -> Self {
        Self::Message(value)
    }
}

impl From<String> for UpdateError {
    fn from(value: String) -> Self {
        Self::Message(value)
    }
}

/// Convenience Result alias for the platform layer.
pub type Result<T> = std::result::Result<T, ServiceError>;
