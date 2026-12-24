use crate::ConfigResult;
use std::sync::OnceLock;

pub struct AuthConfig {}

fn auth_config() -> &'static AuthConfig {
    static INSTANCE: OnceLock<AuthConfig> = OnceLock::new();

    INSTANCE.get_or_init(|| {
        AuthConfig::load_from_env()
            .unwrap_or_else(|e| panic!("FATAL: failed to load auth config: {e}"))
    })
}

impl AuthConfig {
    fn load_from_env() -> ConfigResult<Self> {
        Ok(Self {})
    }
}
