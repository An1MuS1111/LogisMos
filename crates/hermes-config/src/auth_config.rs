use crate::env::{get_env, get_env_or};
use crate::{ConfigError, ConfigResult};
use std::fmt;
use std::sync::OnceLock;

pub struct AuthConfig {
    /// Signs the session cookies, so a leaked database is not enough to log in as someone.
    pub session_key: [u8; 64],
    /// What browsers show in the address bar: `https://hermes.example.com`, without a path.
    /// Always https, except on localhost.
    pub public_origin: String,
}

/// Loaded on first call. Call it once at the top of `main` to fail fast on bad config.
pub fn auth_config() -> &'static AuthConfig {
    static INSTANCE: OnceLock<AuthConfig> = OnceLock::new();

    INSTANCE.get_or_init(|| {
        AuthConfig::load_from_env()
            .unwrap_or_else(|e| panic!("FATAL: failed to load auth config: {e}"))
    })
}

impl AuthConfig {
    fn load_from_env() -> ConfigResult<Self> {
        let key = "HERMES_SESSION_KEY";
        let origin = "HERMES_PUBLIC_ORIGIN";

        let session_key = parse_key(&get_env(key)?).ok_or(ConfigError::WrongFormat(key))?;
        let public_origin = get_env_or(origin, "http://localhost:8080");
        if !is_safe_origin(&public_origin) {
            return Err(ConfigError::WrongFormat(origin));
        }

        Ok(Self {
            session_key,
            public_origin,
        })
    }
}

/// 128 hex digits, as printed by `openssl rand -hex 64`.
fn parse_key(hex: &str) -> Option<[u8; 64]> {
    if hex.len() != 128 || !hex.bytes().all(|b| b.is_ascii_hexdigit()) {
        return None;
    }

    let mut key = [0; 64];
    for (i, byte) in key.iter_mut().enumerate() {
        *byte = u8::from_str_radix(&hex[2 * i..2 * i + 2], 16).ok()?;
    }
    Some(key)
}

/// Browsers send the origin in lowercase and without a trailing `/`; it must match exactly.
fn is_safe_origin(origin: &str) -> bool {
    let Some((scheme, host)) = origin.split_once("://") else {
        return false;
    };
    let is_host = !host.is_empty()
        && host
            .chars()
            .all(|c| c.is_ascii_lowercase() || c.is_ascii_digit() || ".-:[]".contains(c));
    let name = host.split(':').next();

    is_host
        && match scheme {
            "https" => true,
            "http" => matches!(name, Some("localhost" | "127.0.0.1")),
            _ => false,
        }
}

// Hand-written so the key never ends up in logs.
impl fmt::Debug for AuthConfig {
    fn fmt(&self, f: &mut fmt::Formatter<'_>) -> fmt::Result {
        f.debug_struct("AuthConfig")
            .field("session_key", &"<redacted>")
            .field("public_origin", &self.public_origin)
            .finish()
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn keys_are_128_hex_digits() {
        assert_eq!(parse_key(&"0f".repeat(64)), Some([0x0f; 64]));
        for bad in [
            "",
            "change-me",
            &"0f".repeat(63),
            &"zz".repeat(64),
            &"é".repeat(64),
        ] {
            assert_eq!(parse_key(bad), None, "{bad:?}");
        }
    }

    #[test]
    fn plain_http_only_works_on_localhost() {
        for ok in [
            "https://hermes.example.com",
            "http://localhost:5173",
            "http://127.0.0.1:8080",
        ] {
            assert!(is_safe_origin(ok), "{ok}");
        }
        for bad in [
            "",
            "hermes.example.com",
            "http://hermes.example.com",
            "http://localhost.evil.com",
            "https://hermes.example.com/",
            "https://Hermes.example.com",
            "ftp://localhost",
        ] {
            assert!(!is_safe_origin(bad), "{bad}");
        }
    }

    #[test]
    fn debug_hides_the_key() {
        let config = AuthConfig {
            session_key: [7; 64],
            public_origin: "http://localhost:8080".into(),
        };
        assert!(!format!("{config:?}").contains('7'));
    }
}
