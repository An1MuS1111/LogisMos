//! The HTTP API. Everything lives under `/api`, next to the future web page.

mod auth;
mod error;
mod origin;
mod rate_limit;
pub mod session;

use axum::{Router, middleware, routing::get};
use hermes_config::AuthConfig;
use sqlx::PgPool;

/// Must be served with connect info, which the rate limits need.
pub fn router(db: PgPool, config: &AuthConfig) -> Router {
    let origin: origin::PublicOrigin = config.public_origin.as_str().into();

    Router::new()
        .route("/api/me", get(auth::me))
        .nest("/api/auth", auth::router())
        .layer(session::layer(db.clone(), config))
        .route("/api/health", get(|| async { "ok" }))
        // Last, so it covers every route.
        .layer(middleware::from_fn_with_state(origin, origin::check))
        .with_state(db)
}

#[cfg(test)]
mod tests;
