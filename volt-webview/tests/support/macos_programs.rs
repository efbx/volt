//! Programs with windows on a Mac. The test binary runs as one of them in a process of its own.

use std::env;
use std::future;
use std::process::{self, Child, Command};
use std::thread;
use std::time::Duration;

use dispatch2::DispatchQueue;
use objc2::{MainThreadMarker, MainThreadOnly};
use objc2_app_kit::{
    NSApplication, NSApplicationActivationPolicy, NSScreen, NSView, NSViewController, NSWindow,
    NSWorkspace,
};
use tokio::runtime::Runtime;

use super::macos_main_thread::MainThread;
use super::macos_screen::Screen;
use super::macos_shown_page::ShownPage;
use super::polling::Polling;

/// A program whose main thread runs the application's event loop, as a program with windows does.
pub struct EventLoopProgram;

impl EventLoopProgram {
    /// The environment variable that names the program the test binary is to run as.
    const NAME_VARIABLE: &str = "VOLT_WEBVIEW_PROGRAM";

    /// Returns the name of the program this process was started to run as, if it was.
    pub fn requested_program() -> Option<String> {
        env::var(Self::NAME_VARIABLE).ok()
    }

    /// Returns the command that starts the test binary as the program `name`.
    pub fn command(name: &str) -> Command {
        let mut command = Command::new(env::current_exe().expect("this binary has a path"));
        command.env(Self::NAME_VARIABLE, name);
        command
    }

    /// Runs this process as a program: does `start`, keeps what it returned, and runs the event
    /// loop until the process is killed or `limit` has passed.
    pub fn run_in_this_process<T>(limit: Duration, start: impl FnOnce(MainThreadMarker) -> T) -> ! {
        thread::spawn(move || {
            thread::sleep(limit);
            process::exit(2);
        });
        let mtm = MainThreadMarker::new().expect("a process starts on its main thread");
        let app = NSApplication::sharedApplication(mtm);
        let _ = app.setActivationPolicy(NSApplicationActivationPolicy::Regular);
        let _kept = start(mtm);
        app.run();
        process::exit(3)
    }
}

/// A program whose window covers the screen and which is the frontmost one, for a page's window
/// to come in front of. It is killed when this value is dropped.
pub struct CoveringProgram {
    /// The process of the program.
    process: Child,
}

impl CoveringProgram {
    /// The name of the program.
    pub const NAME: &str = "covering";
    /// How long the program stays when nobody kills it.
    const TIME_LIMIT: Duration = Duration::from_secs(120);

    /// Starts the program and returns once its window covers the middle of the screen, a click in
    /// it has made the program the frontmost one, and the windows have settled.
    pub async fn start() -> Self {
        let mtm = MainThreadMarker::new().expect("the main thread waits for the program");
        let _ = NSApplication::sharedApplication(mtm);
        let behind = Screen::middle_window();
        let program = Self {
            process: EventLoopProgram::command(Self::NAME)
                .spawn()
                .expect("this binary starts"),
        };
        let covers_the_middle = Polling::wait_until(Screen::WINDOW_TIMEOUT, || {
            MainThread::turn_run_loop();
            future::ready(Screen::middle_window() != behind)
        })
        .await;
        assert!(covers_the_middle, "no other program's window came up");
        let is_frontmost = Polling::wait_until(Screen::WINDOW_TIMEOUT, || {
            MainThread::turn_run_loop();
            let is_frontmost = program.is_frontmost();
            if !is_frontmost {
                Screen::click_middle();
            }
            future::ready(is_frontmost)
        })
        .await;
        assert!(is_frontmost, "no other program came to the front");
        Screen::wait_until_windows_settle().await;
        program
    }

    /// Runs this process as the program.
    pub fn run_in_this_process() -> ! {
        EventLoopProgram::run_in_this_process(Self::TIME_LIMIT, |mtm| {
            let frame = NSScreen::screens(mtm)
                .firstObject()
                .expect("the machine has a screen")
                .frame();
            let view = NSView::initWithFrame(NSView::alloc(mtm), frame);
            let controller = NSViewController::new(mtm);
            controller.setView(&view);
            let window = NSWindow::windowWithContentViewController(&controller);
            window.setFrame_display(frame, true);
            window.makeKeyAndOrderFront(None);
            window
        })
    }

    /// Whether the program is the frontmost one.
    fn is_frontmost(&self) -> bool {
        NSWorkspace::sharedWorkspace()
            .frontmostApplication()
            .and_then(|program| u32::try_from(program.processIdentifier()).ok())
            .is_some_and(|program| program == self.process.id())
    }
}

impl Drop for CoveringProgram {
    fn drop(&mut self) {
        let _ = self.process.kill();
        let _ = self.process.wait();
    }
}

/// A program with an event loop that shows a page and clicks in it as a person would. Its exit code
/// tells whether the page took the click.
pub struct ClickTestProgram;

impl ClickTestProgram {
    /// The name of the program.
    pub const NAME: &str = "click_test";
    /// How long the program stays when its work never ends.
    const TIME_LIMIT: Duration = Duration::from_secs(90);

    /// Runs this process as the program, whose work starts on a thread of its own once the event
    /// loop runs.
    pub fn run_in_this_process() -> ! {
        EventLoopProgram::run_in_this_process(Self::TIME_LIMIT, |_| {
            DispatchQueue::main().exec_async(|| {
                thread::spawn(Self::click_and_exit);
            });
        })
    }

    /// Does the program's work and ends the process, with 0 when the page took the click.
    fn click_and_exit() {
        let runtime = Runtime::new().expect("a runtime starts");
        let click =
            |_| MainThread::wait_until(Screen::WINDOW_TIMEOUT, Screen::try_click_page_window);
        let took_click = runtime.block_on(ShownPage::show_and_click(click));
        let passed = matches!(took_click, Ok(true));
        if !passed {
            eprintln!("the click in a program with an event loop: {took_click:?}");
            DispatchQueue::main().exec_sync(Screen::print_windows);
        }
        process::exit(i32::from(!passed));
    }
}
