//! The event loop a Mac's program with windows runs on its main thread.

use std::panic::AssertUnwindSafe;
use std::sync::{Arc, Mutex, PoisonError, mpsc};
use std::task::{Context, Wake, Waker};
use std::thread;

use futures::FutureExt;
use tao::event::Event;
use tao::event_loop::{ControlFlow, EventLoopBuilder, EventLoopProxy};
use tao::platform::macos::{ActivationPolicy, EventLoopExtMacOS};
use tokio::runtime::Runtime;

use super::test_runner::TestFuture;

/// What another thread asks of the main thread.
enum MainThreadRequest {
    /// Poll this task on the main thread until it is done.
    Start(TestFuture),
    /// Poll the task again: its waker fired.
    PollAgain,
}

/// A tao event loop on the main thread, as another thread reaches it.
pub struct MainEventLoop {
    /// Where the requests to the main thread go.
    requests: EventLoopProxy<MainThreadRequest>,
}

impl MainEventLoop {
    /// Runs `work` on another thread while the event loop, which never activates the program, runs
    /// on the main thread. The work ends the process.
    pub fn run(runtime: Runtime, work: impl FnOnce(&Runtime, &Self) + Send + 'static) -> ! {
        let _context = runtime.enter();
        let mut event_loop = EventLoopBuilder::<MainThreadRequest>::with_user_event().build();
        event_loop.set_activation_policy(ActivationPolicy::Accessory);
        event_loop.set_activate_ignoring_other_apps(false);
        let mut main_thread_task = MainThreadTask::new(event_loop.create_proxy());
        let main_event_loop = Self {
            requests: event_loop.create_proxy(),
        };
        thread::spawn(move || work(&runtime, &main_event_loop));
        event_loop.run(move |event, _, control_flow| {
            *control_flow = ControlFlow::Wait;
            if let Event::UserEvent(request) = event {
                main_thread_task.handle(request);
            }
        })
    }

    /// Has the main thread poll `test` from inside its event loop, and gives whether it passed.
    pub fn run_test(&self, test: TestFuture) -> bool {
        let (passed_sender, passed) = mpsc::channel();
        let task = Box::pin(async move {
            let result = AssertUnwindSafe(test).catch_unwind().await;
            let _ = passed_sender.send(result.is_ok());
        });
        let _ = self.requests.send_event(MainThreadRequest::Start(task));
        passed.recv().unwrap_or(false)
    }
}

/// The task the main thread polls, with the waker that asks for its next poll.
struct MainThreadTask {
    /// The task, until it is done.
    task: Option<TestFuture>,
    /// The waker that sends [`MainThreadRequest::PollAgain`] to the event loop.
    waker: Waker,
}

impl MainThreadTask {
    /// Returns no task, with a waker that sends its requests to `requests`.
    fn new(requests: EventLoopProxy<MainThreadRequest>) -> Self {
        Self {
            task: None,
            waker: Waker::from(Arc::new(EventLoopWaker(Mutex::new(requests)))),
        }
    }

    /// Takes up `request`: a new task to poll, or another poll of the current one.
    fn handle(&mut self, request: MainThreadRequest) {
        if let MainThreadRequest::Start(task) = request {
            self.task = Some(task);
        }
        self.poll();
    }

    /// Polls the current task once, dropping it when it is done.
    fn poll(&mut self) {
        let Some(task) = self.task.as_mut() else {
            return;
        };
        if task
            .as_mut()
            .poll(&mut Context::from_waker(&self.waker))
            .is_ready()
        {
            self.task = None;
        }
    }
}

/// Wakes the main thread's task by sending [`MainThreadRequest::PollAgain`] to its event loop.
struct EventLoopWaker(Mutex<EventLoopProxy<MainThreadRequest>>);

impl Wake for EventLoopWaker {
    fn wake(self: Arc<Self>) {
        let _ = self
            .0
            .lock()
            .unwrap_or_else(PoisonError::into_inner)
            .send_event(MainThreadRequest::PollAgain);
    }
}
