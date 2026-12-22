use crate::ConfigResult;
use crate::env::{get_env, get_env_opt, get_env_or, get_env_parse_or};
use std::fmt;
use std::sync::OnceLock;

pub struct StorageConfig {
    /// `None` = real AWS; `Some("http://localhost:9000")` for RustFS.
    pub endpoint: Option<String>,
    pub region: String,
    pub access_key_id: String,
    pub secret_access_key: String,
    /// `true` for RustFS / any self-hosted S3.
    pub force_path_style: bool,
    /// `true` only for local development.
    pub allow_http: bool,
    pub bucket_landing: String,
    pub bucket_lake: String,
    pub bucket_artifacts: String,
    pub bucket_system: String,
}

/// Loaded on first call. Call it once at the top of `main` to fail fast on bad config.
pub fn storage_config() -> &'static StorageConfig {
    static INSTANCE: OnceLock<StorageConfig> = OnceLock::new();

    INSTANCE.get_or_init(|| {
        StorageConfig::load_from_env()
            .unwrap_or_else(|e| panic!("FATAL: failed to load storage config: {e}"))
    })
}

impl StorageConfig {
    fn load_from_env() -> ConfigResult<Self> {
        Ok(Self {
            endpoint: get_env_opt("HERMES_STORAGE_ENDPOINT"),
            region: get_env_or("HERMES_STORAGE_REGION", "us-east-1"),
            access_key_id: get_env("HERMES_STORAGE_ACCESS_KEY_ID")?,
            secret_access_key: get_env("HERMES_STORAGE_SECRET_ACCESS_KEY")?,
            force_path_style: get_env_parse_or("HERMES_STORAGE_FORCE_PATH_STYLE", false)?,
            allow_http: get_env_parse_or("HERMES_STORAGE_ALLOW_HTTP", false)?,
            bucket_landing: get_env("HERMES_BUCKET_LANDING")?,
            bucket_lake: get_env("HERMES_BUCKET_LAKE")?,
            bucket_artifacts: get_env("HERMES_BUCKET_ARTIFACTS")?,
            bucket_system: get_env("HERMES_BUCKET_SYSTEM")?,
        })
    }
}

#[cfg(test)]
mod tests;

// Hand-written so the secret never ends up in logs.
impl fmt::Debug for StorageConfig {
    fn fmt(&self, f: &mut fmt::Formatter<'_>) -> fmt::Result {
        f.debug_struct("StorageConfig")
            .field("endpoint", &self.endpoint)
            .field("region", &self.region)
            .field("access_key_id", &self.access_key_id)
            .field("secret_access_key", &"<redacted>")
            .field("force_path_style", &self.force_path_style)
            .field("allow_http", &self.allow_http)
            .field("bucket_landing", &self.bucket_landing)
            .field("bucket_lake", &self.bucket_lake)
            .field("bucket_artifacts", &self.bucket_artifacts)
            .field("bucket_system", &self.bucket_system)
            .finish()
    }
}
