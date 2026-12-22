mod delete;
mod list;
mod presign;
mod read;
mod write;

#[cfg(test)]
mod tests;

use std::{fmt, sync::Arc};

use object_store::{
    ObjectStore, aws::AmazonS3, memory::InMemory, prefix::PrefixStore, signer::Signer,
};

use crate::{StorageError, TableLocation, TenantId, scoped::Scoped};

/// One bucket. Clones are cheap and share the same connections.
#[derive(Debug, Clone)]
pub struct BucketHandle {
    name: Arc<str>,
    store: Arc<dyn ObjectStore>,
    /// `None` for in-memory buckets, which have no URLs to sign.
    signer: Option<Arc<dyn Signer>>,
}

impl BucketHandle {
    pub(crate) fn from_s3(name: &str, store: Arc<AmazonS3>) -> Self {
        Self {
            name: name.into(),
            store: store.clone(),
            signer: Some(store),
        }
    }

    /// An empty in-memory bucket, for tests.
    pub fn in_memory() -> Self {
        Self {
            name: "in-memory".into(),
            store: Arc::new(InMemory::new()),
            signer: None,
        }
    }

    pub fn name(&self) -> &str {
        &self.name
    }

    /// The same bucket, limited to `t/{tenant}/`. Keys stay the same full keys, but using one
    /// that belongs to anyone else fails with [`StorageError::PermissionDenied`]. Listing the
    /// empty prefix lists the tenant's folder.
    ///
    /// The limit also applies to [`Self::as_object_store`] and presigned URLs. It guards
    /// against mistakes in Hermes; it does not replace authorization checks.
    pub fn for_tenant(&self, tenant: &TenantId) -> Self {
        let root = tenant.root();

        Self {
            name: Arc::clone(&self.name),
            store: Arc::new(Scoped::new(Arc::clone(&self.store), root.clone())),
            signer: self
                .signer
                .as_ref()
                .map(|signer| Arc::new(Scoped::new(Arc::clone(signer), root)) as Arc<dyn Signer>),
        }
    }

    /// A store rooted at one table, as delta-rs expects: paths in it are relative to the
    /// table, such as `_delta_log/00000000000000000000.json`.
    pub fn table_store(&self, table: &TableLocation) -> Arc<dyn ObjectStore> {
        Arc::new(PrefixStore::new(
            Arc::clone(&self.store),
            table.path().clone(),
        ))
    }

    /// The underlying store, for DataFusion, delta-rs and Parquet readers.
    pub fn as_object_store(&self) -> Arc<dyn ObjectStore> {
        Arc::clone(&self.store)
    }

    /// Converts a store error, adding the bucket and key it happened on.
    fn error(&self, key: impl fmt::Display, err: object_store::Error) -> StorageError {
        StorageError::from_store(&self.name, &key.to_string(), err)
    }
}
