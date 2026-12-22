use std::error::Error as StdError;

use object_store::{
    Error as StoreError,
    client::{HttpError, HttpErrorKind},
};
use thiserror::Error;

type BoxError = Box<dyn StdError + Send + Sync>;

#[derive(Error, Debug)]
#[non_exhaustive]
pub enum StorageError {
    #[error("Object not found: {bucket}/{key}")]
    NotFound { bucket: String, key: String },

    #[error("Object already exists: {bucket}/{key}")]
    AlreadyExists { bucket: String, key: String },

    /// The object changed (or was deleted) since its etag was read.
    #[error("Object was changed by someone else: {bucket}/{key}")]
    PreconditionFailed { bucket: String, key: String },

    #[error("Permission denied: {bucket}/{key}")]
    PermissionDenied {
        bucket: String,
        key: String,
        source: BoxError,
    },

    /// Timeouts, connection failures, throttling and 5xx responses that outlasted the
    /// built-in retries. Trying again later may work.
    #[error("Storage temporarily unavailable: {bucket}/{key}")]
    Transient {
        bucket: String,
        key: String,
        source: BoxError,
    },

    #[error("Invalid object key {key:?}: {reason}")]
    InvalidKey { key: String, reason: &'static str },

    #[error("Invalid {what} {value:?}: {reason}")]
    InvalidName {
        what: &'static str,
        value: String,
        reason: &'static str,
    },

    #[error("Invalid storage config for bucket {bucket}")]
    InvalidConfig { bucket: String, source: BoxError },

    /// The data being uploaded could not be read.
    #[error("Failed to read upload data for {bucket}/{key}")]
    ReadInput {
        bucket: String,
        key: String,
        source: BoxError,
    },

    #[error("Presigned URLs are not supported by bucket {bucket}")]
    PresignUnsupported { bucket: String },

    #[error("Storage operation failed: {bucket}/{key}")]
    Other {
        bucket: String,
        key: String,
        source: BoxError,
    },
}

pub type StorageResult<T> = Result<T, StorageError>;

impl StorageError {
    /// `true` if the same call may succeed later.
    pub fn is_transient(&self) -> bool {
        matches!(self, Self::Transient { .. })
    }

    pub(crate) fn from_store(bucket: &str, key: &str, err: StoreError) -> Self {
        let bucket = bucket.to_owned();
        let key = key.to_owned();

        match err {
            StoreError::NotFound { .. } => Self::NotFound { bucket, key },
            StoreError::AlreadyExists { .. } => Self::AlreadyExists { bucket, key },
            StoreError::Precondition { .. } => Self::PreconditionFailed { bucket, key },
            StoreError::PermissionDenied { .. } | StoreError::Unauthenticated { .. } => {
                Self::PermissionDenied {
                    bucket,
                    key,
                    source: err.into(),
                }
            }
            _ if is_transient(&err) => Self::Transient {
                bucket,
                key,
                source: err.into(),
            },
            _ => Self::Other {
                bucket,
                key,
                source: err.into(),
            },
        }
    }
}

/// Looks through the error's causes for a failed request that is worth repeating.
fn is_transient(err: &(dyn StdError + 'static)) -> bool {
    std::iter::successors(Some(err), |&e| e.source()).any(|e| {
        if let Some(e) = e.downcast_ref::<HttpError>() {
            return matches!(
                e.kind(),
                HttpErrorKind::Connect
                    | HttpErrorKind::Request
                    | HttpErrorKind::Timeout
                    | HttpErrorKind::Interrupted
            );
        }
        http_status(&e.to_string()).is_some_and(|s| s >= 500 || s == 408 || s == 429)
    })
}

/// `object_store` keeps its status error type private, so the code has to come from the
/// message. The `server_errors_are_transient` test fails if an upgrade rewords it.
fn http_status(message: &str) -> Option<u16> {
    message
        .strip_prefix("Server returned non-2xx status code: ")?
        .get(..3)?
        .parse()
        .ok()
}
