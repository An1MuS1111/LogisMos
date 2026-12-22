use crate::{ConfigError, ConfigResult};
use std::{env, str::FromStr};

/// Required variable: errors if missing.
pub(crate) fn get_env(name: &'static str) -> ConfigResult<String> {
    env::var(name).map_err(|_| ConfigError::MissingEnv(name))
}

/// Optional variable: `None` if missing or empty.
pub(crate) fn get_env_opt(name: &'static str) -> Option<String> {
    env::var(name).ok().filter(|v| !v.is_empty())
}

/// Optional variable with a default.
pub(crate) fn get_env_or(name: &'static str, default: &str) -> String {
    get_env_opt(name).unwrap_or_else(|| default.to_owned())
}

/// Optional variable parsed into `T`, with a default. Errors if present but unparsable.
pub(crate) fn get_env_parse_or<T: FromStr>(name: &'static str, default: T) -> ConfigResult<T> {
    match get_env_opt(name) {
        Some(v) => v.parse().map_err(|_| ConfigError::WrongFormat(name)),
        None => Ok(default),
    }
}
