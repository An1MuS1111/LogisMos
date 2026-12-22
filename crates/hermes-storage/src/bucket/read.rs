use std::ops::Range;

use bytes::Bytes;
use futures::{StreamExt, TryStreamExt, stream::BoxStream};
use object_store::{GetOptions, ObjectStore, ObjectStoreExt};

use super::BucketHandle;
use crate::{ObjectInfo, ObjectKey, StorageError, StorageResult};

impl BucketHandle {
    /// Reads a whole object into memory. Use [`Self::get_stream`] for large objects.
    pub async fn get(&self, key: &ObjectKey) -> StorageResult<Bytes> {
        let result = self
            .store
            .get(key.as_path())
            .await
            .map_err(|e| self.error(key, e))?;

        result.bytes().await.map_err(|e| self.error(key, e))
    }

    /// Reads an object in chunks, without loading it all into memory.
    pub async fn get_stream(
        &self,
        key: &ObjectKey,
    ) -> StorageResult<BoxStream<'static, StorageResult<Bytes>>> {
        let result = self
            .store
            .get(key.as_path())
            .await
            .map_err(|e| self.error(key, e))?;

        let (bucket, key) = (self.clone(), key.clone());
        Ok(result
            .into_stream()
            .map_err(move |e| bucket.error(&key, e))
            .boxed())
    }

    /// Reads part of an object, such as a Parquet footer.
    pub async fn get_range(&self, key: &ObjectKey, range: Range<u64>) -> StorageResult<Bytes> {
        self.store
            .get_range(key.as_path(), range)
            .await
            .map_err(|e| self.error(key, e))
    }

    /// Reads several parts of an object, merging nearby ranges into fewer requests.
    pub async fn get_ranges(
        &self,
        key: &ObjectKey,
        ranges: &[Range<u64>],
    ) -> StorageResult<Vec<Bytes>> {
        self.store
            .get_ranges(key.as_path(), ranges)
            .await
            .map_err(|e| self.error(key, e))
    }

    /// Returns the object's details, or `None` if it does not exist.
    pub async fn head(&self, key: &ObjectKey) -> StorageResult<Option<ObjectInfo>> {
        let options = GetOptions {
            head: true,
            ..Default::default()
        };

        match self.store.get_opts(key.as_path(), options).await {
            Ok(result) => Ok(Some(ObjectInfo::new(result.meta, &result.attributes))),
            Err(e) => match self.error(key, e) {
                StorageError::NotFound { .. } => Ok(None),
                e => Err(e),
            },
        }
    }

    pub async fn exists(&self, key: &ObjectKey) -> StorageResult<bool> {
        Ok(self.head(key).await?.is_some())
    }
}
