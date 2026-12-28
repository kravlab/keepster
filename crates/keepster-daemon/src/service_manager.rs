//! What `keepster install`, `keepster service` and `keepster update` do alike when they ask the
//! platform's service manager: how long a daemon it starts has to answer, and how a step of the platform's
//! is run off the async runtime.

use std::time::Duration;

use keepster_service::autostart;

/// How long a daemon the service manager was asked to start has to answer: its start recovers every
/// Root's index first, which on a large store is not instant.
pub(crate) const START_PATIENCE: Duration = Duration::from_secs(20);

/// Run a platform step off the async runtime: each one starts a process and waits for it.
pub(crate) async fn blocking<T: Send + 'static>(
    step: impl FnOnce() -> Result<T, autostart::ServiceError> + Send + 'static,
) -> Result<T, autostart::ServiceError> {
    tokio::task::spawn_blocking(step)
        .await
        .unwrap_or_else(|error| {
            Err(autostart::ServiceError {
                step: "run a platform step".to_owned(),
                detail: error.to_string(),
            })
        })
}
