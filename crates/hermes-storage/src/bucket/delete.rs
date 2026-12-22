use futures::{StreamExt, TryStreamExt, future, stream, stream::BoxStream};
use object_store::{ObjectStore, ObjectStoreExt, path::Path};

use super::BucketHandle;
use crate::{ObjectKey, StorageError, StorageResult, key::parse_prefix};

impl BucketHandle {
    /// Deletes an object. Succeeds if it does not exist.
    pub async fn delete(&self, key: &ObjectKey) -> StorageResult<()> {
        match self.store.delete(key.as_path()).await {
            Ok(()) | Err(object_store::Error::NotFound { .. }) => Ok(()),
            Err(e) => Err(self.error(key, e)),
        }
    }

    /// Deletes many objects using batch requests. Keys that do not exist are ignored.
    /// Stops at the first failure, so some objects may already be gone.
    pub async fn delete_many(
        &self,
        keys: impl IntoIterator<Item = ObjectKey>,
    ) -> StorageResult<()> {
        let paths: Vec<_> = keys
            .into_iter()
            .map(|key| Ok(key.as_path().clone()))
            .collect();

        self.delete_paths("", stream::iter(paths).boxed()).await?;
        Ok(())
    }

    /// Deletes everything under a folder-like prefix and returns how many objects that was.
    /// The empty prefix is refused, so this cannot wipe the whole bucket by accident.
    pub async fn delete_prefix(&self, prefix: &str) -> StorageResult<u64> {
        let Some(path) = parse_prefix(prefix)? else {
            return Err(StorageError::InvalidKey {
                key: String::new(),
                reason: "deleting needs a non-empty prefix",
            });
        };

        let paths = self
            .store
            .list(Some(&path))
            .map_ok(|object| object.location)
            .boxed();

        self.delete_paths(prefix, paths).await
    }

    /// Copies an object within the bucket, on the server. S3 limits this to 5 GB.
    pub async fn copy(&self, from: &ObjectKey, to: &ObjectKey) -> StorageResult<()> {
        self.store
            .copy(from.as_path(), to.as_path())
            .await
            .map_err(|e| self.error(from, e))
    }

    /// Copies an object and then deletes the original. NOT atomic: others can see both
    /// objects in between, and both remain if the delete fails.
    pub async fn rename(&self, from: &ObjectKey, to: &ObjectKey) -> StorageResult<()> {
        if from == to {
            // Copying onto itself and then deleting would lose the object.
            return match self.exists(from).await? {
                true => Ok(()),
                false => Err(StorageError::NotFound {
                    bucket: self.name.to_string(),
                    key: from.to_string(),
                }),
            };
        }

        self.copy(from, to).await?;
        self.delete(from).await
    }

    /// `context` names what is being deleted in errors that are not about a single key.
    async fn delete_paths(
        &self,
        context: &str,
        paths: BoxStream<'static, object_store::Result<Path>>,
    ) -> StorageResult<u64> {
        self.store
            .delete_stream(paths)
            .try_fold(0, |count, _| future::ok(count + 1))
            .await
            .map_err(|e| self.error(context, e))
    }
}
