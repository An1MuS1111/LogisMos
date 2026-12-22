use futures::{StreamExt, TryStreamExt, stream::BoxStream};
use object_store::ObjectStore;

use super::BucketHandle;
use crate::{DirListing, ObjectInfo, ObjectKey, StorageResult, key::parse_prefix};

/// Prefixes are folders: `a/b` and `a/b/` both match `a/b/c` but not `a/bc`.
/// An empty prefix matches the whole bucket.
impl BucketHandle {
    /// Streams every object under a prefix, at any depth, fetching pages as needed.
    pub fn list(
        &self,
        prefix: &str,
    ) -> StorageResult<BoxStream<'static, StorageResult<ObjectInfo>>> {
        let path = parse_prefix(prefix)?;
        let (bucket, prefix) = (self.clone(), prefix.to_owned());

        Ok(self
            .store
            .list(path.as_ref())
            .map_ok(ObjectInfo::from)
            .map_err(move |e| bucket.error(&prefix, e))
            .boxed())
    }

    /// Lists a single level, like `ls`.
    pub async fn list_dir(&self, prefix: &str) -> StorageResult<DirListing> {
        let path = parse_prefix(prefix)?;
        let listing = self
            .store
            .list_with_delimiter(path.as_ref())
            .await
            .map_err(|e| self.error(prefix, e))?;

        Ok(DirListing {
            dirs: listing
                .common_prefixes
                .into_iter()
                .map(|dir| format!("{dir}/"))
                .collect(),
            objects: listing.objects.into_iter().map(ObjectInfo::from).collect(),
        })
    }

    /// Collects every key under a prefix. Use [`Self::list`] where there may be very many.
    pub async fn list_keys(&self, prefix: &str) -> StorageResult<Vec<ObjectKey>> {
        self.list(prefix)?
            .map_ok(|object| object.key)
            .try_collect()
            .await
    }
}
