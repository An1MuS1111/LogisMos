//! Environment variables belong to the whole process, so these tests must not overlap.

use std::env;

use serial_test::serial;

use super::*;
use crate::ConfigError;

const REQUIRED: [&str; 6] = [
    "HERMES_STORAGE_ACCESS_KEY_ID",
    "HERMES_STORAGE_SECRET_ACCESS_KEY",
    "HERMES_BUCKET_LANDING",
    "HERMES_BUCKET_LAKE",
    "HERMES_BUCKET_ARTIFACTS",
    "HERMES_BUCKET_SYSTEM",
];

const OPTIONAL: [&str; 4] = [
    "HERMES_STORAGE_ENDPOINT",
    "HERMES_STORAGE_REGION",
    "HERMES_STORAGE_FORCE_PATH_STYLE",
    "HERMES_STORAGE_ALLOW_HTTP",
];

fn set(name: &str, value: &str) {
    // SAFETY: every test here is `#[serial]`, and no other thread touches the environment.
    unsafe { env::set_var(name, value) }
}

fn unset(name: &str) {
    // SAFETY: as in `set`.
    unsafe { env::remove_var(name) }
}

/// Sets each required variable to its own name, and clears the optional ones.
fn required_only() {
    REQUIRED.iter().for_each(|name| set(name, name));
    OPTIONAL.iter().for_each(|name| unset(name));
}

#[test]
#[serial]
fn defaults_apply_when_only_required_variables_are_set() {
    required_only();
    let config = StorageConfig::load_from_env().unwrap();

    assert_eq!(config.endpoint, None);
    assert_eq!(config.region, "us-east-1");
    assert!(!config.force_path_style);
    assert!(!config.allow_http);
}

#[test]
#[serial]
fn every_variable_reaches_its_own_field() {
    required_only();
    set("HERMES_STORAGE_ENDPOINT", "http://localhost:9000");
    set("HERMES_STORAGE_REGION", "ap-south-1");
    set("HERMES_STORAGE_FORCE_PATH_STYLE", "true");
    set("HERMES_STORAGE_ALLOW_HTTP", "true");
    let config = StorageConfig::load_from_env().unwrap();

    assert_eq!(config.endpoint.as_deref(), Some("http://localhost:9000"));
    assert_eq!(config.region, "ap-south-1");
    assert!(config.force_path_style);
    assert!(config.allow_http);
    assert_eq!(
        [
            config.access_key_id,
            config.secret_access_key,
            config.bucket_landing,
            config.bucket_lake,
            config.bucket_artifacts,
            config.bucket_system,
        ],
        REQUIRED
    );
}

#[test]
#[serial]
fn empty_optional_variables_count_as_unset() {
    required_only();
    OPTIONAL.iter().for_each(|name| set(name, ""));
    let config = StorageConfig::load_from_env().unwrap();

    assert_eq!(config.endpoint, None);
    assert_eq!(config.region, "us-east-1");
    assert!(!config.force_path_style);
}

#[test]
#[serial]
fn each_missing_required_variable_is_named() {
    for missing in REQUIRED {
        required_only();
        unset(missing);
        let err = StorageConfig::load_from_env().unwrap_err();
        assert!(
            matches!(err, ConfigError::MissingEnv(name) if name == missing),
            "{err:?}"
        );
    }
}

#[test]
#[serial]
fn badly_formatted_flags_are_named() {
    for flag in [
        "HERMES_STORAGE_FORCE_PATH_STYLE",
        "HERMES_STORAGE_ALLOW_HTTP",
    ] {
        required_only();
        set(flag, "yes");
        let err = StorageConfig::load_from_env().unwrap_err();
        assert!(
            matches!(err, ConfigError::WrongFormat(name) if name == flag),
            "{err:?}"
        );
    }
}

#[test]
#[serial]
fn debug_output_hides_the_secret() {
    required_only();
    set("HERMES_STORAGE_SECRET_ACCESS_KEY", "hunter2");
    let text = format!("{:?}", StorageConfig::load_from_env().unwrap());

    assert!(!text.contains("hunter2"), "{text}");
    assert!(text.contains("<redacted>"));
}

#[test]
#[serial]
fn the_shared_config_is_loaded_once() {
    required_only();
    let first = storage_config();
    set("HERMES_BUCKET_LAKE", "changed-later");

    assert!(std::ptr::eq(first, storage_config()));
    assert_eq!(storage_config().bucket_lake, "HERMES_BUCKET_LAKE");
}
