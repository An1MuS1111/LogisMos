use std::{sync::Arc, time::Duration};

use axum::{
    Router,
    http::{StatusCode, header::RETRY_AFTER},
    response::{IntoResponse, Response},
};
use tower_governor::{GovernorError, GovernorLayer, governor::GovernorConfigBuilder};

use super::error::ApiError;

const BURST: u32 = 10;
const ONE_MORE_EVERY: Duration = Duration::from_secs(6);

/// Limits these routes together to 10 requests at once per client address, then 10 per minute.
///
/// Uses the address of the connection. Behind a reverse proxy that is the proxy's, so everyone
/// would share one limit: switch to a header that proxy sets before deploying behind one.
pub fn per_client<S: Clone + Send + Sync + 'static>(routes: Router<S>) -> Router<S> {
    let config = Arc::new(
        GovernorConfigBuilder::default()
            .period(ONE_MORE_EVERY)
            .burst_size(BURST)
            .finish()
            .expect("the limits are not zero"),
    );

    // Forget clients that are back at their full limit, or memory would only ever grow.
    let limiter = Arc::downgrade(config.limiter());
    tokio::spawn(async move {
        let mut timer = tokio::time::interval(Duration::from_secs(60));
        loop {
            timer.tick().await;
            let Some(limiter) = limiter.upgrade() else {
                break;
            };
            limiter.retain_recent();
        }
    });

    routes.route_layer(GovernorLayer::new(config).error_handler(respond))
}

fn respond(err: GovernorError) -> Response {
    match err {
        GovernorError::TooManyRequests { wait_time, .. } => {
            tracing::warn!("rate limit reached");
            let error = ApiError::new(
                StatusCode::TOO_MANY_REQUESTS,
                "too_many_requests",
                "too many attempts, please wait a moment",
            );
            // The wait is rounded down.
            ([(RETRY_AFTER, (wait_time + 1).to_string())], error).into_response()
        }
        err => ApiError::internal(err).into_response(),
    }
}
