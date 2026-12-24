use sqlx::PgPool;
use uuid::Uuid;

use crate::{AuthError, AuthResult, Email, Password, blocking::run_hashing, pwd::hash_password};

#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub struct NewAccount {
    pub user_id: Uuid,
    pub tenant_id: Uuid,
}

/// Creates a user together with a tenant they own. Either all of it is saved or nothing.
pub async fn sign_up(db: &PgPool, email: &Email, password: Password) -> AuthResult<NewAccount> {
    // Before the transaction, so waiting for a hash never holds a database connection.
    let hash = run_hashing(move || hash_password(&password)).await??;

    let mut tx = db.begin().await?;

    let user_id: Uuid =
        sqlx::query_scalar("INSERT INTO users (email, password_hash) VALUES ($1, $2) RETURNING id")
            .bind(email.as_str())
            .bind(hash)
            .fetch_one(&mut *tx)
            .await
            .map_err(email_taken)?;

    let tenant_id: Uuid = sqlx::query_scalar("INSERT INTO tenants (name) VALUES ($1) RETURNING id")
        .bind("My workspace")
        .fetch_one(&mut *tx)
        .await?;

    sqlx::query("INSERT INTO memberships (tenant_id, user_id, role) VALUES ($1, $2, 'owner')")
        .bind(tenant_id)
        .bind(user_id)
        .execute(&mut *tx)
        .await?;

    tx.commit().await?;
    Ok(NewAccount { user_id, tenant_id })
}

/// The database decides, so two sign-ups at the same moment cannot both succeed.
fn email_taken(err: sqlx::Error) -> AuthError {
    match err.as_database_error() {
        Some(e) if e.constraint() == Some("users_email_key") => AuthError::EmailTaken,
        _ => err.into(),
    }
}
