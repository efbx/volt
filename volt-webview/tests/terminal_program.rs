//! Pages in a program that runs no event loop, as a terminal program is. The program has a `main`
//! of its own, because its tests run on the main thread. On macOS a call awaited there runs the
//! main thread's event loop while it waits, which serves the call and the page's window. A job
//! handed to `Webview::host` runs on another thread while the main thread serves the windows the
//! whole time. The other systems have a window thread of their own, and the same program has to
//! work there as it stands.
//!
//! The tests in `screen_tests` are for macOS and look at the screen. The ones with `shown` in their
//! names also show a page and use it there as a person would. That takes over the pointer and the
//! keyboard of whoever sits at the machine, so those tests run only on a GitHub runner. For
//! comparison, one of them has the click made in a second program, which does run an event loop.

mod support {
    #[cfg(target_os = "macos")]
    pub mod macos_main_thread;
    #[cfg(target_os = "macos")]
    pub mod macos_programs;
    #[cfg(target_os = "macos")]
    pub mod macos_screen;
    #[cfg(target_os = "macos")]
    pub mod macos_shown_page;
    #[cfg(target_os = "macos")]
    pub mod polling;
    pub mod test_runner;
    pub mod titled_page;
}

use std::panic::{self, AssertUnwindSafe};
use std::thread;

#[cfg(target_os = "macos")]
use support::macos_programs::{ClickTestProgram, CoveringProgram, EventLoopProgram};
#[cfg(target_os = "macos")]
use support::macos_screen::Screen;
use support::test_runner::{Test, TestFuture, TestRunner, test_table};
use support::titled_page::TitledPage;
use tokio::runtime::Runtime;
use volt_browser::Settings;
use volt_webview::Webview;

/// The tests, each run on the main thread, inside a runtime's `block_on` and outside any event
/// loop.
const TESTS: &[Test] = test_table!(Tests:
    a_call_awaited_on_an_idle_main_thread_is_served,
    a_hosted_job_drives_a_page_from_another_thread,
    #[cfg(target_os = "macos")]
    a_shown_window_without_an_event_loop_takes_a_click if TestRunner::may_disturb_this_machine(),
    #[cfg(target_os = "macos")]
    a_shown_window_takes_a_click_while_its_hosted_job_waits_on_its_own if TestRunner::may_disturb_this_machine(),
    #[cfg(target_os = "macos")]
    hidden_pages_put_no_window_on_the_screen,
    #[cfg(target_os = "macos")]
    a_shown_window_takes_the_keyboard_after_a_click if TestRunner::may_disturb_this_machine(),
    #[cfg(target_os = "macos")]
    a_person_closing_a_shown_window_only_hides_it if TestRunner::may_disturb_this_machine(),
    #[cfg(target_os = "macos")]
    a_shown_window_takes_a_click_in_a_program_with_an_event_loop if TestRunner::may_disturb_this_machine(),
);

/// The tests of this program.
struct Tests;

impl Tests {
    /// Runs `test` on this thread and gives whether it passed; on macOS a test that failed is
    /// followed by what the system says of the program and its windows.
    fn run_test(test: TestFuture, runtime: &Runtime) -> bool {
        let passed = panic::catch_unwind(AssertUnwindSafe(|| runtime.block_on(test))).is_ok();
        #[cfg(target_os = "macos")]
        if !passed {
            Screen::print_windows();
        }
        passed
    }

    /// Reads a page's title.
    async fn a_call_awaited_on_an_idle_main_thread_is_served() {
        let title = TitledPage::load_and_read_title(Settings::default()).await;
        assert_eq!(title.unwrap(), "volt");
    }

    /// Reads a page's title in a hosted job, which runs on another thread than this one.
    async fn a_hosted_job_drives_a_page_from_another_thread() {
        let job = async {
            let title = TitledPage::load_and_read_title(Settings::default()).await;
            (title, thread::current().id())
        };
        let (title, job_thread) = Webview.host(job).await;
        assert_eq!(title.unwrap(), "volt");
        assert_ne!(job_thread, thread::current().id());
    }
}

#[cfg(target_os = "macos")]
mod screen_tests {
    use std::future;
    use std::time::{Duration, SystemTime, UNIX_EPOCH};

    use tokio::sync::oneshot;
    use tokio::time;
    use volt_browser::Settings;
    use volt_webview::Webview;

    use super::Tests;
    use super::support::macos_main_thread::MainThread;
    use super::support::macos_programs::{ClickTestProgram, CoveringProgram, EventLoopProgram};
    use super::support::macos_screen::Screen;
    use super::support::macos_shown_page::ShownPage;
    use super::support::polling::Polling;
    use super::support::titled_page::TITLED_PAGE_URL;

    /// A page that fills its window and, when clicked, puts the time of the click in its title,
    /// in milliseconds since the epoch.
    const CLICK_TIME_PAGE: &str =
        r#"<body style="margin: 0; height: 100vh" onclick="document.title = Date.now()">"#;
    /// A page that fills its window and counts in `clicks` and `keys` the presses of the mouse
    /// and of the keyboard it gets.
    const INPUT_COUNTER_PAGE: &str = include_str!("support/pages/input_counter.html");
    /// The expression that gives how many clicks and how many keys the input counter got.
    const COUNTS_SCRIPT: &str = "[window.clicks, window.keys]";
    /// How long a hosted job goes on waiting on its own once the click in its page was made.
    const WAIT_AFTER_CLICK: Duration = Duration::from_secs(3);
    /// How long a window that has just come to take the keyboard is left alone before anything
    /// is typed.
    const WAIT_BEFORE_TYPING: Duration = Duration::from_millis(500);

    impl Tests {
        /// Shows a page while another program's window covers the screen, and clicks in it: the
        /// page's window comes in front and takes the click. The page is asked about itself
        /// meanwhile, so that the main thread keeps serving its window.
        pub(super) async fn a_shown_window_without_an_event_loop_takes_a_click() {
            let _covering = CoveringProgram::start().await;
            let took_click = ShownPage::show_and_click(|page| async move {
                Polling::wait_until(Screen::WINDOW_TIMEOUT, || async {
                    page.evaluate::<u8>("1").await.unwrap();
                    Screen::try_click_page_window()
                })
                .await
            })
            .await;
            assert!(matches!(took_click, Ok(true)), "{took_click:?}");
        }

        /// Shows a page from a hosted job while another program's window covers the screen, and
        /// clicks in it while that job waits on its own, asking the page nothing: the page takes
        /// the click before that wait is over. The click is awaited on the main thread beside the
        /// hosted job, so the call that hosts the job has to let that thread do other work too.
        pub(super) async fn a_shown_window_takes_a_click_while_its_hosted_job_waits_on_its_own() {
            let _covering = CoveringProgram::start().await;
            let (loaded_sender, loaded) = oneshot::channel();
            let (click_sender, clicked) = oneshot::channel();
            let job = ShownPage::run_job(CLICK_TIME_PAGE, |page| async move {
                let _ = loaded_sender.send(());
                let clicked_at: SystemTime = clicked.await.expect("the click was made");
                time::sleep(WAIT_AFTER_CLICK).await;
                let waited_until = SystemTime::now();
                let title = page.title().await?;
                let milliseconds = title.parse().expect("the page took the click");
                let taken_at = UNIX_EPOCH + Duration::from_millis(milliseconds);
                assert!(taken_at < waited_until, "{taken_at:?}, {waited_until:?}");
                let delay = taken_at.duration_since(clicked_at).unwrap_or_default();
                println!("the page took the click {delay:?} after it was made");
                Ok(())
            });
            let click = async move {
                if loaded.await.is_err() {
                    return;
                }
                let clicked = Polling::wait_until(Screen::WINDOW_TIMEOUT, || {
                    future::ready(Screen::try_click_page_window())
                });
                assert!(clicked.await, "the page's window did not come to the front");
                let _ = click_sender.send(SystemTime::now());
            };
            let (result, ()) = tokio::join!(Webview.host(job), click);
            result.unwrap();
        }

        /// Opens two hidden pages: no window of a page is on the screen while they are open, nor
        /// once their session has closed.
        pub(super) async fn hidden_pages_put_no_window_on_the_screen() {
            let job = async {
                let session = Webview.launch(Settings::default()).await.unwrap();
                let first = session.new_page().await.unwrap();
                let _second = session.new_page().await.unwrap();
                first.goto(TITLED_PAGE_URL).await.unwrap();
                assert!(!MainThread::run(Screen::shows_page_window).await);
                session.close().await;
                assert!(!MainThread::run(Screen::shows_page_window).await);
            };
            Webview.host(job).await;
        }

        /// Shows a page, clicks in it and, once the click has made its window the one that takes
        /// the keyboard, types three letters: the page gets them.
        pub(super) async fn a_shown_window_takes_the_keyboard_after_a_click() {
            let job = ShownPage::run_job(INPUT_COUNTER_PAGE, |page| async move {
                assert!(
                    MainThread::wait_until(Screen::WINDOW_TIMEOUT, Screen::try_click_page_window)
                        .await,
                    "the page's window did not come to the front"
                );
                assert!(
                    MainThread::wait_until(
                        Screen::WINDOW_TIMEOUT,
                        Screen::page_window_has_keyboard
                    )
                    .await,
                    "the page's window did not come to take the keyboard"
                );
                time::sleep(WAIT_BEFORE_TYPING).await;
                MainThread::run(Screen::type_abc).await;

                Polling::wait_until(Screen::WINDOW_TIMEOUT, || async {
                    let counts = page.evaluate::<(u32, u32)>(COUNTS_SCRIPT).await;
                    matches!(counts, Ok((1.., 3)))
                })
                .await;
                let (clicks, keys): (u32, u32) = page.evaluate(COUNTS_SCRIPT).await?;
                assert!(clicks >= 1 && keys == 3, "{clicks} clicks, {keys} keys");
                Ok(())
            });
            Webview.host(job).await.unwrap();
        }

        /// Shows a page and closes its window as its close button does: the window leaves the
        /// screen while the page goes on answering, and comes back when shown again.
        pub(super) async fn a_person_closing_a_shown_window_only_hides_it() {
            let job = ShownPage::run_job("<title>volt</title>", |page| async move {
                assert!(MainThread::run(Screen::shows_page_window).await);
                MainThread::run(Screen::close_page_window).await;
                assert!(!MainThread::run(Screen::shows_page_window).await);
                assert_eq!(page.title().await?, "volt");
                page.show().await?;
                assert!(MainThread::run(Screen::shows_page_window).await);
                Ok(())
            });
            Webview.host(job).await.unwrap();
        }

        /// Runs the click test program, once this program's own windows have left the screen,
        /// where they would cover its page: the page takes the click.
        pub(super) async fn a_shown_window_takes_a_click_in_a_program_with_an_event_loop() {
            Screen::wait_until_windows_settle().await;
            let status = EventLoopProgram::command(ClickTestProgram::NAME).status();
            assert!(status.unwrap().success());
        }
    }
}

fn main() {
    #[cfg(target_os = "macos")]
    match EventLoopProgram::requested_program().as_deref() {
        Some(CoveringProgram::NAME) => CoveringProgram::run_in_this_process(),
        Some(ClickTestProgram::NAME) => ClickTestProgram::run_in_this_process(),
        _ => {}
    }
    let runner = TestRunner::from_args();
    if !runner.runs_ignored {
        return TestRunner::list_as_ignored(TESTS.iter());
    }
    let runtime = Runtime::new().unwrap();
    let failures = runner.run(TESTS, |test| Tests::run_test(test, &runtime));
    drop(runtime);
    TestRunner::finish(failures);
}
