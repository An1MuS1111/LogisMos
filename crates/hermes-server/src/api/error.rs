use axum::{
    Json,
    extract::rejection::JsonRejection,
    http::StatusCode,
    response::{IntoResponse, Response},
};
use hermes_auth::AuthError;
use serde::Serialize;

/// What a client sees when a request fails: `{"error": "<code>", "message": "<text>"}`.
#[derive(Debug, Serialize)]
pub struct ApiError {
    #[serde(skip)]
    status: StatusCode,
    /// Stable, for code to match on.
    #[serde(rename = "error")]
    code: &'static str,
    /// For people.
    message: String,
}

impl ApiError {
    pub fn new(status: StatusCode, code: &'static str, message: impl Into<String>) -> Self {
        Self {
            status,
            code,
            message: message.into(),
        }
    }

    pub fn not_logged_in() -> Self {
        Self::new(StatusCode::UNAUTHORIZED, "not_logged_in", "please log in")
    }

    /// Our fault: the details go to the log, never to the client.
    pub fn internal(err: impl std::fmt::Debug) -> Self {
        tracing::error!(error = ?err, "request failed");
        Self::new(
            StatusCode::INTERNAL_SERVER_ERROR,
            "internal",
            "something went wrong",
        )
    }
}

impl IntoResponse for ApiError {
    fn into_response(self) -> Response {
        (self.status, Json(self)).into_response()
    }
}

impl From<AuthError> for ApiError {
    fn from(err: AuthError) -> Self {
        let (status, code) = match &err {
            AuthError::InvalidEmail => (StatusCode::UNPROCESSABLE_ENTITY, "invalid_email"),
            AuthError::PasswordLength => (StatusCode::UNPROCESSABLE_ENTITY, "password_length"),
            AuthError::EmailTaken => (StatusCode::CONFLICT, "email_taken"),
            AuthError::InvalidCredentials => (StatusCode::UNAUTHORIZED, "invalid_credentials"),
            AuthError::NoTenant => (StatusCode::FORBIDDEN, "no_tenant"),
            AuthError::BadHeader(_) => (StatusCode::BAD_REQUEST, "bad_header"),
            AuthError::Hash(_) | AuthError::Task(_) | AuthError::Database(_) => {
                return Self::internal(err);
            }
        };

        Self::new(status, code, err.to_string())
    }
}

impl From<tower_sessions::session::Error> for ApiError {
    fn from(err: tower_sessions::session::Error) -> Self {
        Self::internal(err)
    }
}

impl From<JsonRejection> for ApiError {
    fn from(rejection: JsonRejection) -> Self {
        // The original text can quote the request, which may hold a password.
        Self::new(
            rejection.status(),
            "invalid_request",
            "the request body is not valid for this endpoint",
        )
    }
}
