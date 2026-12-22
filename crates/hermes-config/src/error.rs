use thiserror::Error;

#[derive(Error, Debug)]
pub enum ConfigError {
    #[error("Missing config: {0}")]
    MissingEnv(&'static str),

    #[error("Wrong format for config: {0}")]
    WrongFormat(&'static str),
}

pub type ConfigResult<T> = Result<T, ConfigError>;
