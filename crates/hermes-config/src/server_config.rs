use crate::ConfigResult;
use crate::env::get_env_parse_or;
use std::net::{Ipv4Addr, SocketAddr};
use std::sync::OnceLock;

#[derive(Debug)]
pub struct ServerConfig {
    /// Where the API listens. Only reachable from this machine unless changed.
    pub addr: SocketAddr,
}

/// Loaded on first call. Call it once at the top of `main` to fail fast on bad config.
pub fn server_config() -> &'static ServerConfig {
    static INSTANCE: OnceLock<ServerConfig> = OnceLock::new();

    INSTANCE.get_or_init(|| {
        ServerConfig::load_from_env()
            .unwrap_or_else(|e| panic!("FATAL: failed to load server config: {e}"))
    })
}

impl ServerConfig {
    fn load_from_env() -> ConfigResult<Self> {
        let default = SocketAddr::from((Ipv4Addr::LOCALHOST, 8080));
        Ok(Self {
            addr: get_env_parse_or("HERMES_SERVER_ADDR", default)?,
        })
    }
}
