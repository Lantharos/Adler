use std::future::Future;

use tokio::task::JoinHandle;

/// Starts something beside what the app is doing. It runs on the app's own thread, so it can use
/// state and everything else that isn't `Send`.
pub fn spawn<F>(work: F) -> JoinHandle<F::Output>
where
    F: Future + 'static,
    F::Output: 'static,
{
    tokio::task::spawn_local(work)
}

/// Does something slow on another thread, such as reading a large file, and waits for what it gives
/// while the app goes on.
pub async fn blocking<T: Send + 'static>(work: impl FnOnce() -> T + Send + 'static) -> T {
    match tokio::task::spawn_blocking(work).await {
        Ok(value) => value,
        Err(stopped) => std::panic::resume_unwind(stopped.into_panic()),
    }
}
