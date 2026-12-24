use thiserror::Error;

#[derive(Debug, Error)]
pub enum AuthError {
    #[error("missing or malformed credentials: {0}")]
    BadHeader(&'static str),

    #[error("wrong email or password")]
    InvalidCredentials,

    #[error("password must be 15 to 128 characters")]
    PasswordLength,

    #[error("password hashing failed: {0}")]
    Hash(#[from] argon2::password_hash::Error),

    #[error("password hashing task failed: {0}")]
    Task(#[from] tokio::task::JoinError),

    #[error("database error: {0}")]
    Database(#[from] sqlx::Error),
}

pub type AuthResult<T> = Result<T, AuthError>;
