use std::sync::Arc;

use hermes_config::StorageConfig;
use object_store::aws::AmazonS3Builder;

use crate::{BucketHandle, StorageError, StorageResult, TenantId};

/// Selects a bucket by its role instead of its name.
#[derive(Debug, Clone, Copy, PartialEq, Eq, Hash)]
pub enum BucketKind {
    /// Raw files as they arrive.
    Landing,
    /// Tables.
    Lake,
    /// Job outputs, libraries, notebooks.
    Artifacts,
    /// Hermes' own state and scratch space.
    System,
}

/// Entry point to object storage. Build it once; clones are cheap.
#[derive(Debug, Clone)]
pub struct Storage {
    landing: BucketHandle,
    lake: BucketHandle,
    artifacts: BucketHandle,
    system: BucketHandle,
}

impl Storage {
    /// Sets up the clients. Does not contact the server.
    pub fn from_config(config: &StorageConfig) -> StorageResult<Self> {
        Ok(Self {
            landing: connect(config, &config.bucket_landing)?,
            lake: connect(config, &config.bucket_lake)?,
            artifacts: connect(config, &config.bucket_artifacts)?,
            system: connect(config, &config.bucket_system)?,
        })
    }

    /// Four empty in-memory buckets, for tests.
    pub fn in_memory() -> Self {
        Self {
            landing: BucketHandle::in_memory(),
            lake: BucketHandle::in_memory(),
            artifacts: BucketHandle::in_memory(),
            system: BucketHandle::in_memory(),
        }
    }

    /// The same buckets, limited to one tenant. See [`BucketHandle::for_tenant`].
    pub fn for_tenant(&self, tenant: &TenantId) -> Self {
        Self {
            landing: self.landing.for_tenant(tenant),
            lake: self.lake.for_tenant(tenant),
            artifacts: self.artifacts.for_tenant(tenant),
            system: self.system.for_tenant(tenant),
        }
    }

    pub fn bucket(&self, kind: BucketKind) -> &BucketHandle {
        match kind {
            BucketKind::Landing => &self.landing,
            BucketKind::Lake => &self.lake,
            BucketKind::Artifacts => &self.artifacts,
            BucketKind::System => &self.system,
        }
    }
}

fn connect(config: &StorageConfig, bucket: &str) -> StorageResult<BucketHandle> {
    let mut builder = AmazonS3Builder::new()
        .with_bucket_name(bucket)
        .with_region(&config.region)
        .with_access_key_id(&config.access_key_id)
        .with_secret_access_key(&config.secret_access_key)
        .with_virtual_hosted_style_request(!config.force_path_style)
        .with_allow_http(config.allow_http);

    if let Some(endpoint) = &config.endpoint {
        builder = builder.with_endpoint(bucket_endpoint(endpoint, bucket, config.force_path_style));
    }

    let store = builder.build().map_err(|e| StorageError::InvalidConfig {
        bucket: bucket.to_owned(),
        source: e.into(),
    })?;

    Ok(BucketHandle::from_s3(bucket, Arc::new(store)))
}

/// `object_store` expects the bucket to be part of a custom endpoint unless path style is used.
fn bucket_endpoint(endpoint: &str, bucket: &str, path_style: bool) -> String {
    let endpoint = endpoint.trim_end_matches('/');

    match endpoint.split_once("://") {
        Some((scheme, host)) if !path_style => format!("{scheme}://{bucket}.{host}"),
        _ => endpoint.to_owned(),
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn endpoint_includes_bucket_only_for_virtual_hosts() {
        let endpoint = "http://rustfs:9000/";
        assert_eq!(
            bucket_endpoint(endpoint, "lake", true),
            "http://rustfs:9000"
        );
        assert_eq!(
            bucket_endpoint(endpoint, "lake", false),
            "http://lake.rustfs:9000"
        );
    }
}
