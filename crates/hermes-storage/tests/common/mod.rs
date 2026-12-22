use hermes_config::StorageConfig;
use hermes_storage::Storage;

/// Connects to the throwaway server started by `docker/rustfs/test.sh`.
///
/// Deliberately ignores the usual `HERMES_*` settings, so tests can never touch real buckets.
pub fn storage_with_secret(secret: &str) -> Storage {
    let endpoint = std::env::var("HERMES_TEST_ENDPOINT")
        .expect("HERMES_TEST_ENDPOINT is not set; run docker/rustfs/test.sh");

    Storage::from_config(&StorageConfig {
        endpoint: Some(endpoint),
        region: "us-east-1".into(),
        access_key_id: "hermes-test".into(),
        secret_access_key: secret.into(),
        force_path_style: true,
        allow_http: true,
        bucket_landing: "hermes-test-landing".into(),
        bucket_lake: "hermes-test-lake".into(),
        bucket_artifacts: "hermes-test-artifacts".into(),
        bucket_system: "hermes-test-system".into(),
    })
    .unwrap()
}

pub fn storage() -> Storage {
    storage_with_secret("hermes-test-secret")
}
