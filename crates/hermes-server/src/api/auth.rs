use axum::{
    Json, Router,
    extract::{DefaultBodyLimit, State, rejection::JsonRejection},
    http::StatusCode,
    routing::post,
};
use hermes_auth::{Email, Password};
use serde::{Deserialize, Serialize};
use sqlx::PgPool;
use tower_sessions::Session;
use uuid::Uuid;

use super::{
    error::ApiError,
    rate_limit,
    session::{self, CurrentUser},
};

/// Plenty for an email and a password.
const MAX_BODY_BYTES: usize = 4 * 1024;

pub fn router() -> Router<PgPool> {
    // These hash a password on every request.
    let expensive = Router::new()
        .route("/sign-up", post(sign_up))
        .route("/login", post(log_in));

    rate_limit::per_client(expensive)
        .route("/logout", post(log_out))
        .layer(DefaultBodyLimit::max(MAX_BODY_BYTES))
}

// No `Debug`, so the password cannot be logged by accident.
#[derive(Deserialize)]
struct SignUpRequest {
    email: String,
    password: String,
}

#[derive(Serialize)]
struct SignUpResponse {
    user_id: Uuid,
    tenant_id: Uuid,
}

async fn sign_up(
    State(db): State<PgPool>,
    body: Result<Json<SignUpRequest>, JsonRejection>,
) -> Result<(StatusCode, Json<SignUpResponse>), ApiError> {
    let Json(request) = body?;
    let email = Email::new(&request.email)?;
    let password = Password::new(request.password)?;

    let account = hermes_auth::sign_up(&db, &email, password).await?;
    tracing::info!(user_id = %account.user_id, "user signed up");

    let response = SignUpResponse {
        user_id: account.user_id,
        tenant_id: account.tenant_id,
    };
    Ok((StatusCode::CREATED, Json(response)))
}

#[derive(Deserialize)]
struct LogInRequest {
    email: String,
    password: String,
}

async fn log_in(
    State(db): State<PgPool>,
    session: Session,
    body: Result<Json<LogInRequest>, JsonRejection>,
) -> Result<Json<MeResponse>, ApiError> {
    let Json(request) = body?;

    let user = hermes_auth::log_in(&db, &request.email, request.password)
        .await
        // Without the email: people sometimes type their password there.
        .inspect_err(|err| tracing::warn!(%err, "login failed"))?;
    session::start(&session, &user).await?;
    tracing::info!(user_id = %user.user_id(), "user logged in");

    Ok(Json(CurrentUser(user).into()))
}

/// Also fine when not logged in, so clients can always call it.
async fn log_out(session: Session) -> Result<StatusCode, ApiError> {
    session.flush().await?;
    Ok(StatusCode::NO_CONTENT)
}

#[derive(Serialize)]
pub struct MeResponse {
    user_id: Uuid,
    email: String,
    tenant_id: Uuid,
    role: &'static str,
}

impl From<CurrentUser> for MeResponse {
    fn from(CurrentUser(user): CurrentUser) -> Self {
        Self {
            user_id: user.user_id(),
            email: user.email().to_owned(),
            tenant_id: user.tenant_id(),
            role: user.role().as_str(),
        }
    }
}

/// Who is logged in.
pub async fn me(user: CurrentUser) -> Json<MeResponse> {
    Json(user.into())
}
