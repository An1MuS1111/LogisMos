use tokio::{sync::Semaphore, task::spawn_blocking};
use tracing::Span;

use crate::error::AuthResult;

/// At most 4 hashes at once: 4 x 64 MiB = 256 MiB.
static HASHING: Semaphore = Semaphore::const_new(4);

/// Runs slow password work off the async threads and keeps the current tracing span.
pub async fn run_hashing<F, T>(work: F) -> AuthResult<T>
where
    F: FnOnce() -> T + Send + 'static,
    T: Send + 'static,
{
    let permit = HASHING.acquire().await.expect("semaphore is never closed");
    let span = Span::current();

    let result = spawn_blocking(move || {
        // Held until the work ends, even if the client disconnects first.
        let _permit = permit;
        span.in_scope(work)
    })
    .await?;

    Ok(result)
}
