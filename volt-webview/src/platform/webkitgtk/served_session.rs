use std::io::{ErrorKind, Read};
use std::os::fd::AsRawFd;
use std::os::unix::net::UnixStream;
use std::sync::mpsc::Receiver;

use gtk::glib::{self, ControlFlow, IOCondition};

use crate::panic::Panic;
use crate::platform::job::Job;

/// A session served on the GTK thread: its state, and where its jobs and wake-ups arrive.
pub(super) struct ServedSession<T> {
    /// The state, until the session's last handle is gone.
    state: Option<T>,
    /// Where jobs arrive.
    job_receiver: Receiver<Job<T>>,
    /// The end of the socket pair the main loop watches.
    wake_receiver: UnixStream,
}

impl<T: 'static> ServedSession<T> {
    /// Has the default main context run the session's jobs, with `state`, whenever a byte arrives
    /// on `wake_receiver`; the source goes once the other end closes.
    pub(super) fn attach_to_main_loop(
        state: T,
        job_receiver: Receiver<Job<T>>,
        wake_receiver: UnixStream,
    ) {
        let fd = wake_receiver.as_raw_fd();
        let mut session = Self {
            state: Some(state),
            job_receiver,
            wake_receiver,
        };
        let _ = glib::unix_fd_add_local(
            fd,
            IOCondition::IN | IOCondition::HUP | IOCondition::ERR,
            move |_, _| Panic::catch(|| session.handle_wake_up()).unwrap_or(ControlFlow::Break),
        );
    }

    /// Runs the jobs that arrived, and drops the state and the source once the session's last
    /// handle is gone.
    fn handle_wake_up(&mut self) -> ControlFlow {
        let is_open = self.read_wake_ups();
        self.run_jobs();
        if is_open {
            ControlFlow::Continue
        } else {
            self.state = None;
            ControlFlow::Break
        }
    }

    /// Reads the bytes that woke the thread and returns whether the session's handle still
    /// exists; at its end the read finds the socket closed.
    fn read_wake_ups(&self) -> bool {
        let mut wake_ups = [0; 64];
        match (&self.wake_receiver).read(&mut wake_ups) {
            Ok(0) => false,
            Ok(_) => true,
            Err(error) => matches!(error.kind(), ErrorKind::WouldBlock | ErrorKind::Interrupted),
        }
    }

    /// Runs every job in the channel with the state.
    fn run_jobs(&self) {
        let Some(state) = &self.state else {
            return;
        };
        for job in self.job_receiver.try_iter() {
            job(state);
        }
    }
}
