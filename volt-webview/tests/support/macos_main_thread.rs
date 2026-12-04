//! The main thread of a program on a Mac.

use std::time::Duration;

use dispatch2::DispatchQueue;
use objc2_core_foundation::{CFRunLoop, CFString};
use tokio::sync::oneshot;

use super::polling::Polling;

/// The main thread, which alone may look at the screen and use it.
pub struct MainThread;

impl MainThread {
    /// Has the main thread run `work` while its run loop runs, and returns what `work` returned.
    pub async fn run<T: Send + 'static>(work: fn() -> T) -> T {
        let (output, done) = oneshot::channel();
        DispatchQueue::main().exec_async(move || {
            let _ = output.send(work());
        });
        done.await.expect("the main thread ran the work")
    }

    /// Has the main thread look until `look` gives true, for `timeout` at most, and gives whether
    /// it ever did.
    pub async fn wait_until(timeout: Duration, look: fn() -> bool) -> bool {
        Polling::wait_until(timeout, || Self::run(look)).await
    }

    /// Turns the run loop of the main thread, which is the caller's, once. That is when the system
    /// brings up to date what it tells this program of the others.
    pub fn turn_run_loop() {
        let mode = CFString::from_static_str("kCFRunLoopDefaultMode");
        let _ = CFRunLoop::run_in_mode(Some(&mode), 0.0, false);
    }
}
