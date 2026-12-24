use std::sync::LazyLock;

use sqlx::PgPool;
use uuid::Uuid;

use crate::{
    AuthContext, AuthError, AuthResult, Email, Password,
    blocking::run_hashing,
    pwd::{hash_password, verify_password},
};

/// Checked when there is no such user, so that takes as long as a wrong password.
static DECOY_HASH: LazyLock<String> = LazyLock::new(|| {
    let password = Password::new("not anyone's password".into()).expect("long enough");
    hash_password(&password).expect("the decoy password can be hashed")
});

/// Checks an email and password. Every mistake gives the same
/// [`AuthError::InvalidCredentials`], so nobody can find out which emails have an account.
pub async fn log_in(db: &PgPool, email: &str, password: String) -> AuthResult<AuthContext> {
    let user: Option<(Uuid, String)> = match Email::new(email) {
        Ok(email) => {
            sqlx::query_as("SELECT id, password_hash FROM users WHERE lower(email) = $1")
                .bind(email.as_str())
                .fetch_optional(db)
                .await?
        }
        Err(_) => None,
    };

    let (user_id, stored) = user.unzip();

    let matches = run_hashing(move || {
        // Created on first use, so do that for known users too.
        let decoy = DECOY_HASH.as_str();
        verify_password(&password, stored.as_deref().unwrap_or(decoy))
    })
    .await??;

    match user_id {
        Some(user_id) if matches => AuthContext::load_default(db, user_id)
            .await?
            .ok_or(AuthError::NoTenant),
        _ => Err(AuthError::InvalidCredentials),
    }
}
