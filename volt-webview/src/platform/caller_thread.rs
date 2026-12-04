use std::future::Future;

/// The thread a call is awaited on. Outside macOS no window needs it, so it only waits.
pub(crate) struct CallerThread;

impl CallerThread {
    /// Waits for `future`.
    pub(crate) async fn wait_serving_windows<F: Future>(future: F) -> F::Output {
        future.await
    }
}
