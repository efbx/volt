use std::future::{Future, poll_fn};
use std::pin::pin;

use super::main_thread::MainThread;

/// The thread a call is awaited on. When that is the main thread and no event loop runs there,
/// as in a terminal program that awaits the call in `main`, it runs the main thread's run loop
/// while it waits, which serves the call, and hands the program's windows their events.
pub(crate) struct CallerThread;

impl CallerThread {
    /// Waits for `future`, running the main thread's run loop and handing the windows their
    /// events between polls when this is the main thread and nothing else runs that loop.
    pub(crate) async fn wait_serving_windows<F: Future>(future: F) -> F::Output {
        let mut future = pin!(future);
        poll_fn(|context| {
            let polled = future.as_mut().poll(context);
            if polled.is_pending() && MainThread::needs_serving_here() {
                MainThread::turn_run_loop();
                context.waker().wake_by_ref();
            }
            polled
        })
        .await
    }
}
