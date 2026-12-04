use std::mem;
use std::sync::Arc;
use std::time::Duration;

use dispatch2::MainThreadBound;
use objc2::MainThreadMarker;
use objc2::rc::autoreleasepool;
use objc2_core_foundation::{CFRunLoop, CFString};
use tokio::time;

use super::application::{Application, DEFAULT_RUN_LOOP_MODE};
use crate::WebviewError;
use crate::panic::Panic;

/// Why no session can start: nothing serves the main thread, where every window lives.
pub(super) const NO_EVENT_LOOP: &str = "the main thread runs no event loop; await the call on the main thread, or run an event loop there";
/// Why a launch awaited by blocking the main thread from inside its event loop cannot start.
const MAIN_THREAD_BLOCKED: &str =
    "the main thread is blocked waiting for this call; await it from a task instead";
/// The most a launch from another thread waits to see the main thread's run loop run.
const RUN_LOOP_TIMEOUT: Duration = Duration::from_secs(1);
/// The pause between two looks of such a launch at the main thread's run loop.
const RUN_LOOP_PAUSE: Duration = Duration::from_millis(20);
/// The longest the main thread's run loop runs, in seconds, each time a call polled on the main
/// thread outside any event loop is still waiting.
const RUN_LOOP_TURN_SECONDS: f64 = 0.05;

/// The main thread, where every window and webview lives.
pub(super) struct MainThread;

impl MainThread {
    /// Returns once the main thread can be reached: at once on the main thread, otherwise once
    /// its run loop is seen running, which fails after a second, or `timeout` when shorter.
    pub(super) async fn wait_until_reachable(timeout: Duration) -> Result<(), WebviewError> {
        if MainThreadMarker::new().is_some() {
            return Ok(());
        }
        time::timeout(RUN_LOOP_TIMEOUT.min(timeout), Self::wait_for_run_loop())
            .await
            .map_err(|_| WebviewError::unavailable(NO_EVENT_LOOP))
    }

    /// Returns once the main thread's run loop is seen running.
    async fn wait_for_run_loop() {
        while !Self::is_run_loop_running() {
            time::sleep(RUN_LOOP_PAUSE).await;
        }
    }

    /// Whether the main thread's run loop runs in some mode right now; it does not in a terminal
    /// program, a server, a test under libtest, or while `main` blocks outside any event loop.
    fn is_run_loop_running() -> bool {
        CFRunLoop::main().is_some_and(|main| main.current_mode().is_some())
    }

    /// Whether this is the main thread and no run loop runs there, so that this call has to run
    /// it.
    pub(super) fn needs_serving_here() -> bool {
        MainThreadMarker::new().is_some() && !Self::is_run_loop_running()
    }

    /// Runs the main thread's run loop in its default mode until one source has been handled,
    /// the main dispatch queue included, or for a short turn at most, then hands the program's
    /// windows the events queued for them, which the event loop this program does not run would
    /// do.
    pub(super) fn turn_run_loop() {
        autoreleasepool(|_| {
            let mode = CFString::from_static_str(DEFAULT_RUN_LOOP_MODE);
            let _ = CFRunLoop::run_in_mode(Some(&mode), RUN_LOOP_TURN_SECONDS, true);
            if let Some(mtm) = MainThreadMarker::new() {
                Application::new(mtm).deliver_events();
            }
        });
    }

    /// Returns why a launch got no answer in `timeout`: a caller on the main thread whose run
    /// loop runs is blocking that thread from inside its event loop; otherwise the main thread
    /// was too busy.
    pub(super) fn start_timeout_error(timeout: Duration) -> WebviewError {
        if MainThreadMarker::new().is_some() && Self::is_run_loop_running() {
            WebviewError::unavailable(MAIN_THREAD_BLOCKED)
        } else {
            WebviewError::Timeout(timeout)
        }
    }

    /// Runs `work` with the main thread's marker, or drops it unrun where the main dispatch queue
    /// runs on another thread, as it does after `dispatch_main`, where no window can exist.
    pub(super) fn run_with_marker(work: impl FnOnce(MainThreadMarker)) {
        if let Some(mtm) = MainThreadMarker::new() {
            Self::run_in_autorelease_pool(|| work(mtm));
        }
    }

    /// Runs `work` with the state on the main thread, then lets go of the state there; where the
    /// main dispatch queue runs on another thread, the state is leaked instead, since
    /// `MainThreadBound` would wait for the main thread forever to drop it.
    pub(super) fn run_with_state<T>(state: Arc<MainThreadBound<T>>, work: impl FnOnce(&T)) {
        match MainThreadMarker::new() {
            Some(mtm) => Self::run_in_autorelease_pool(|| {
                work(state.get(mtm));
                drop(state);
            }),
            None => mem::forget(state),
        }
    }

    /// Lets go of the state on the main thread, or leaks it as [`MainThread::run_with_state`]
    /// does.
    pub(super) fn drop_state<T>(state: Arc<MainThreadBound<T>>) {
        Self::run_with_state(state, |_| {});
    }

    /// Runs `work` in an autorelease pool and stops a panic from unwinding into libdispatch,
    /// which would abort the program.
    fn run_in_autorelease_pool(work: impl FnOnce()) {
        Panic::catch(|| autoreleasepool(|_| work()));
    }
}
