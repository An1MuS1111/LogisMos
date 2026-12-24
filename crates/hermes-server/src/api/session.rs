use axum::{
    extract::{FromRef, FromRequestParts},
    http::request::Parts,
};
use hermes_auth::AuthContext;
use hermes_config::AuthConfig;
use serde::{Deserialize, Serialize};
use sqlx::PgPool;
use tower_sessions::{
    ExpiredDeletion, Expiry, Session, SessionManagerLayer,
    cookie::{
        Key, SameSite,
        time::{Duration, OffsetDateTime},
    },
    service::SignedCookie,
};
use tower_sessions_sqlx_store::PostgresStore;
use uuid::Uuid;

use super::error::ApiError;

/// Counted from login and never extended. Requests therefore only read their session, so one
/// that is still running during a logout cannot bring the session back by saving it.
const LIFETIME: Duration = Duration::hours(12);

const KEY: &str = "user";

/// The only thing kept in a session. Everything else is looked up on each request.
#[derive(Serialize, Deserialize)]
struct SessionUser {
    user_id: Uuid,
    tenant_id: Uuid,
}

pub fn layer(db: PgPool, config: &AuthConfig) -> SessionManagerLayer<PostgresStore, SignedCookie> {
    // Browsers accept a `__Host-` cookie only from this exact host, so a subdomain cannot
    // plant one. It needs https.
    let name = if config.public_origin.starts_with("https://") {
        "__Host-hermes_session"
    } else {
        "hermes_session"
    };

    SessionManagerLayer::new(store(db))
        .with_name(name)
        // Browsers and curl treat localhost as secure, so this works in development too.
        .with_secure(true)
        .with_http_only(true)
        .with_same_site(SameSite::Lax)
        .with_signed(Key::from(&config.session_key))
}

fn store(db: PgPool) -> PostgresStore {
    PostgresStore::new(db)
        .with_schema_name("public")
        .and_then(|store| store.with_table_name("sessions"))
        .expect("the names are valid")
}

/// Expired sessions are already refused; this only frees their space.
pub async fn delete_expired_forever(db: PgPool) {
    let store = store(db);
    let mut timer = tokio::time::interval(std::time::Duration::from_secs(60 * 60));
    loop {
        timer.tick().await;
        if let Err(err) = store.delete_expired().await {
            tracing::error!(?err, "could not delete expired sessions");
        }
    }
}

/// Logs the user in, replacing whoever was logged in before.
pub async fn start(session: &Session, user: &AuthContext) -> Result<(), ApiError> {
    // A new id, so one that an attacker planted or saw before the login is worthless.
    session.cycle_id().await?;
    session.set_expiry(Some(Expiry::AtDateTime(
        OffsetDateTime::now_utc() + LIFETIME,
    )));
    let user = SessionUser {
        user_id: user.user_id(),
        tenant_id: user.tenant_id(),
    };
    session.insert(KEY, user).await?;
    Ok(())
}

/// The logged-in user. Taking this as an argument is what makes a handler require a login.
pub struct CurrentUser(pub AuthContext);

impl<S> FromRequestParts<S> for CurrentUser
where
    S: Send + Sync,
    PgPool: FromRef<S>,
{
    type Rejection = ApiError;

    async fn from_request_parts(parts: &mut Parts, state: &S) -> Result<Self, ApiError> {
        let session = Session::from_request_parts(parts, state)
            .await
            .map_err(ApiError::internal)?;
        let SessionUser { user_id, tenant_id } = session
            .get(KEY)
            .await?
            .ok_or_else(ApiError::not_logged_in)?;

        AuthContext::load(&PgPool::from_ref(state), user_id, tenant_id)
            .await?
            .map(Self)
            .ok_or_else(ApiError::not_logged_in)
    }
}
