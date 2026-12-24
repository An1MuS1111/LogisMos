use crate::ConfigResult;
use crate::env::{get_env, get_env_or, get_env_parse_or};
use std::fmt;
use std::sync::OnceLock;

pub struct DbConfig {
    /// `localhost` for the Docker Postgres.
    pub host: String,
    pub port: u16,
    pub user: String,
    pub password: String,
    /// Name of the database, not the server.
    pub name: String,
}

/// Loaded on first call. Call it once at the top of `main` to fail fast on bad config.
pub fn db_config() -> &'static DbConfig {
    static INSTANCE: OnceLock<DbConfig> = OnceLock::new();

    INSTANCE.get_or_init(|| {
        DbConfig::load_from_env()
            .unwrap_or_else(|e| panic!("FATAL: failed to load database config: {e}"))
    })
}

impl DbConfig {
    fn load_from_env() -> ConfigResult<Self> {
        Ok(Self {
            host: get_env("HERMES_DB_HOST")?,
            port: get_env_parse_or("HERMES_DB_PORT", 5432)?,
            user: get_env_or("HERMES_DB_USER", "hermes"),
            password: get_env("HERMES_DB_PASSWORD")?,
            name: get_env_or("HERMES_DB_NAME", "hermes"),
        })
    }
}

// Hand-written so the password never ends up in logs.
impl fmt::Debug for DbConfig {
    fn fmt(&self, f: &mut fmt::Formatter<'_>) -> fmt::Result {
        f.debug_struct("DbConfig")
            .field("host", &self.host)
            .field("port", &self.port)
            .field("user", &self.user)
            .field("password", &"<redacted>")
            .field("name", &self.name)
            .finish()
    }
}
