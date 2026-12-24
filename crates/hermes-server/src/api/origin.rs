use std::sync::Arc;

use axum::{
    extract::{Request, State},
    http::{HeaderMap, Method, StatusCode, header::ORIGIN},
    middleware::Next,
    response::Response,
};

use super::error::ApiError;

pub type PublicOrigin = Arc<str>;

/// Refuses changes requested by other websites, which would carry the user's cookie (CSRF).
///
/// This relies on GET requests never changing anything.
pub async fn check(
    State(ours): State<PublicOrigin>,
    request: Request,
    next: Next,
) -> Result<Response, ApiError> {
    let is_read = matches!(
        *request.method(),
        Method::GET | Method::HEAD | Method::OPTIONS
    );

    if is_read || is_allowed(request.headers(), &ours) {
        return Ok(next.run(request).await);
    }
    tracing::warn!("refused a request from another website");
    Err(ApiError::new(
        StatusCode::FORBIDDEN,
        "wrong_origin",
        "this request came from another website",
    ))
}

fn is_allowed(headers: &HeaderMap, ours: &str) -> bool {
    if let Some(origin) = headers.get(ORIGIN) {
        return origin.as_bytes() == ours.as_bytes();
    }
    // Browsers send at least one of the two. Tools like curl send neither, but they also have
    // no logged-in user to abuse.
    headers
        .get("sec-fetch-site")
        .is_none_or(|site| site == "same-origin" || site == "none")
}
