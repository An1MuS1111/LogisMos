//! Object storage access for every Hermes service.
//!
//! [`Storage`] is built once from config and hands out a [`BucketHandle`] per [`BucketKind`].
//! Code working for one tenant should start from [`Storage::for_tenant`].

mod bucket;
mod error;
mod key;
mod layout;
mod scoped;
mod storage;
mod types;

pub use bucket::BucketHandle;
pub use error::{StorageError, StorageResult};
pub use key::ObjectKey;
pub use layout::{LandingKey, TableLocation, TenantId, scratch_key};
pub use storage::{BucketKind, Storage};
pub use types::{DirListing, ObjectInfo, PutOptions, PutOutcome};
