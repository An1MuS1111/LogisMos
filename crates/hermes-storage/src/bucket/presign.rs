use std::time::Duration;

use http::Method;

use super::BucketHandle;
use crate::{ObjectKey, StorageError, StorageResult};

/// The URLs work for anyone who has them until they expire. S3 allows at most 7 days.
impl BucketHandle {
    /// A URL for downloading an object without credentials.
    pub async fn presigned_get(&self, key: &ObjectKey, ttl: Duration) -> StorageResult<String> {
        self.presign(Method::GET, key, ttl).await
    }

    /// A URL for uploading an object without credentials.
    pub async fn presigned_put(&self, key: &ObjectKey, ttl: Duration) -> StorageResult<String> {
        self.presign(Method::PUT, key, ttl).await
    }

    async fn presign(
        &self,
        method: Method,
        key: &ObjectKey,
        ttl: Duration,
    ) -> StorageResult<String> {
        let signer = self
            .signer
            .as_ref()
            .ok_or_else(|| StorageError::PresignUnsupported {
                bucket: self.name.to_string(),
            })?;

        signer
            .signed_url(method, key.as_path(), ttl)
            .await
            .map(String::from)
            .map_err(|e| self.error(key, e))
    }
}
