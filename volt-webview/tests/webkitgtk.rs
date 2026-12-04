//! What only the `WebKitGTK` backend can get wrong, on Linux and the BSDs. Some tests go through a
//! scenario of `pages.rs` again. Each of those says what it checks beyond the test there.
//!
//! The tests that open pages run only when asked for with `--ignored`. They need a display, which
//! may be a virtual one. The ones with `shown` in their names put a window on that display and act
//! on it as a person would. Every other page stays hidden.
//!
//! Tests whose names start with `child_` do nothing unless another test runs them in a process of
//! their own. GTK starts only once per process, and only a process with one page has one web
//! content process to kill.

#![cfg(any(
    target_os = "linux",
    target_os = "dragonfly",
    target_os = "freebsd",
    target_os = "netbsd",
    target_os = "openbsd"
))]

mod support {
    pub mod child_test;
    pub mod click_and_typing;
    pub mod engine_error;
    pub mod linux_screen;
    pub mod polling;
    pub mod site;
    pub mod test_session;
    pub mod titled_page;
    pub mod web_process_crash;
    pub mod web_processes;
}

use std::future;
use std::process;
use std::sync::mpsc;
use std::thread;
use std::time::{Duration, Instant};

use gtk::glib::{self, MainContext, MainLoop};
use serde_json::Value;
use support::child_test::ChildTest;
use support::click_and_typing::ClickAndTyping;
use support::engine_error::EngineError;
use support::linux_screen::{GtkWindows, Screen, ScreenLock};
use support::polling::Polling;
use support::site::{SilentSite, Site};
use support::test_session::TestSession;
use support::titled_page::{TITLED_PAGE_URL, TitledPage};
use support::web_process_crash::WebProcessCrash;
use support::web_processes::WebProcesses;
use tokio::runtime::Runtime;
use volt_browser::Settings;
use volt_webview::Webview;

/// A display no server answers on.
const ABSENT_DISPLAY: &str = ":999";
/// How many times the test for a crash on close shows, uses and closes a window.
const CLOSE_ROUNDS: usize = 25;
/// The most a window that was closed stays on the screen, or in GTK.
const CLOSE_TIMEOUT: Duration = Duration::from_secs(2);

impl Site {
    /// The name of this machine that the cookie `whole_domain` is set for as a domain.
    const DOMAIN: &str = "app.localhost";
    /// A page to go to from the one that asks before it is left.
    const NEXT_PATH: &str = "/next";
    /// A page to go to from the one with paragraphs.
    const OTHER_PATH: &str = "/other";

    /// Returns the URL of a site that has ended, whose port is closed and refuses connections.
    /// Unlike a port a webview blocks, it makes a load fail only once the webview has tried to
    /// connect.
    fn closed_port_url() -> String {
        SilentSite::start().url()
    }
}

/// A program that runs an event loop itself: GTK's main loop or a plain `GLib` one.
struct EventLoopProgram;

impl EventLoopProgram {
    /// Runs GTK's main loop on this thread while another does `work`, and ends the program once
    /// the work is done.
    fn run_gtk(work: impl Future<Output = ()> + Send + 'static) -> ! {
        gtk::init().unwrap();
        let worker = thread::spawn(|| {
            let _quit_guard = GtkLoopQuitGuard;
            Runtime::new().unwrap().block_on(work);
        });
        gtk::main();
        worker.join().unwrap();
        Self::exit_with_success()
    }

    /// Ends this process with exit code 0. A test whose own thread ran the main loop must not
    /// return instead: its thread would end while the process lives on, and `WebKit`, which took
    /// that thread for the program's main one, sometimes waits for good in what it does when a
    /// thread ends.
    fn exit_with_success() -> ! {
        process::exit(0)
    }
}

/// Quits GTK's main loop when dropped, also when its thread panics, so that the thread that runs
/// the loop gets to see how the work ended.
struct GtkLoopQuitGuard;

impl Drop for GtkLoopQuitGuard {
    fn drop(&mut self) {
        MainContext::default().invoke(gtk::main_quit);
    }
}

#[test]
fn a_launch_after_a_failed_gtk_start_fails_at_once() {
    ChildTest::run(
        "child_two_launches_where_the_display_is_gone",
        &[("DISPLAY", Some(ABSENT_DISPLAY)), ("WAYLAND_DISPLAY", None)],
    );
}

#[tokio::test(flavor = "multi_thread")]
#[ignore = "runs in the process its parent test starts"]
async fn child_two_launches_where_the_display_is_gone() {
    if !ChildTest::is_this_process() {
        return;
    }
    for _ in 0..2 {
        let start = Instant::now();
        let launched = Webview.launch(TestSession::short_timeout_settings()).await;
        assert!(
            EngineError::message_starts_with(&launched, "the system webview cannot run here"),
            "{launched:?}"
        );
        assert!(
            start.elapsed() < Duration::from_secs(2),
            "{:?}",
            start.elapsed()
        );
    }
}

#[test]
#[ignore = "opens webview windows"]
fn a_program_that_runs_gtk_serves_the_session() {
    ChildTest::run("child_a_session_in_a_program_that_runs_gtk", &[]);
}

#[test]
#[ignore = "runs in the process its parent test starts"]
fn child_a_session_in_a_program_that_runs_gtk() {
    if !ChildTest::is_this_process() {
        return;
    }
    EventLoopProgram::run_gtk(async {
        let title = TitledPage::load_and_read_title(TestSession::short_timeout_settings()).await;
        assert_eq!(title.unwrap(), "volt");
    });
}

#[test]
#[ignore = "opens webview windows"]
fn a_program_with_a_plain_glib_loop_serves_the_session() {
    ChildTest::run("child_a_session_in_a_program_with_a_plain_glib_loop", &[]);
}

#[test]
#[ignore = "runs in the process its parent test starts"]
fn child_a_session_in_a_program_with_a_plain_glib_loop() {
    if !ChildTest::is_this_process() {
        return;
    }
    let main_loop = MainLoop::new(None, false);
    let (started_sender, started) = mpsc::channel();
    let _ = glib::idle_add_once(move || {
        let _ = started_sender.send(());
    });
    let loop_to_quit = main_loop.clone();
    let worker = thread::spawn(move || {
        started.recv().unwrap();
        let title = Runtime::new()
            .unwrap()
            .block_on(TitledPage::load_and_read_title(
                TestSession::short_timeout_settings(),
            ));
        loop_to_quit.quit();
        title
    });
    main_loop.run();
    assert_eq!(worker.join().unwrap().unwrap(), "volt");
    assert!(gtk::is_initialized_main_thread());
    EventLoopProgram::exit_with_success();
}

#[tokio::test(flavor = "multi_thread")]
#[ignore = "opens webview windows"]
async fn a_page_that_asks_before_unload_can_be_left() {
    let site = Site::start();
    let (session, page) =
        TestSession::launch_with_page(TestSession::short_timeout_settings()).await;
    page.goto(&site.url(Site::ASKS_BEFORE_LEAVING_PATH))
        .await
        .unwrap();
    assert_eq!(page.title().await.unwrap(), "asks-before-leaving");

    let next_load = page.goto(&site.url(Site::NEXT_PATH)).await;
    assert!(next_load.is_ok(), "{next_load:?}");
    assert_eq!(page.title().await.unwrap(), "next");
    session.close().await;
}

#[tokio::test(flavor = "multi_thread")]
#[ignore = "opens webview windows"]
async fn a_goto_within_the_same_document_ends() {
    let site = Site::start();
    let (session, page) =
        TestSession::launch_with_page(TestSession::short_timeout_settings()).await;
    let url = site.url(Site::ANCHORS_PATH);
    page.goto(&url).await.unwrap();

    for fragment in ["low", "top"] {
        let start = Instant::now();
        let moved = page.goto(&format!("{url}#{fragment}")).await;
        assert!(moved.is_ok(), "{moved:?}");
        assert!(
            start.elapsed() < Duration::from_secs(2),
            "{:?}",
            start.elapsed()
        );
        assert_eq!(page.url().await.unwrap().fragment(), Some(fragment));
    }
    page.goto(&format!("{url}#top")).await.unwrap();
    page.goto(&site.url(Site::OTHER_PATH)).await.unwrap();
    assert_eq!(page.url().await.unwrap().path(), Site::OTHER_PATH);
    session.close().await;
}

/// Checks beyond `a_page_behind_a_password_never_holds_its_goto` that the page stays where it was.
#[tokio::test(flavor = "multi_thread")]
#[ignore = "opens webview windows"]
async fn a_page_behind_a_password_fails_its_goto() {
    let site = Site::start();
    let (session, page) =
        TestSession::launch_with_page(TestSession::short_timeout_settings()).await;
    page.goto(&site.url(Site::UNLOCKED_PATH)).await.unwrap();

    let locked = page.goto(&site.url(Site::LOCKED_PATH)).await;
    assert!(
        EngineError::message_starts_with(&locked, "the load failed"),
        "{locked:?}"
    );
    assert_eq!(page.title().await.unwrap(), "unlocked");
    page.goto(TITLED_PAGE_URL).await.unwrap();
    assert_eq!(page.title().await.unwrap(), "volt");
    session.close().await;
}

/// Checks beyond the test of this name in `pages.rs` a load that fails for a closed port, and a
/// page that loads in between.
#[tokio::test(flavor = "multi_thread")]
#[ignore = "opens webview windows"]
async fn a_goto_right_after_a_failed_one_waits_for_its_own_load() {
    let site = Site::start();
    let closed_port_url = Site::closed_port_url();
    let (session, page) =
        TestSession::launch_with_page(TestSession::short_timeout_settings()).await;
    page.goto(TITLED_PAGE_URL).await.unwrap();

    for _ in 0..5 {
        let failed = page.goto(&closed_port_url).await;
        assert!(
            EngineError::message_starts_with(&failed, "the load failed"),
            "{failed:?}"
        );
        page.goto(&site.url(Site::SLOW_PATH)).await.unwrap();
        assert_eq!(page.title().await.unwrap(), "slow");
        page.goto(TITLED_PAGE_URL).await.unwrap();
    }
    session.close().await;
}

#[tokio::test(flavor = "multi_thread")]
#[ignore = "opens webview windows"]
async fn a_failed_load_leaves_the_page_where_it_was() {
    let closed_port_url = Site::closed_port_url();
    let (session, page) =
        TestSession::launch_with_page(TestSession::short_timeout_settings()).await;
    page.goto(TITLED_PAGE_URL).await.unwrap();

    assert!(page.goto(&closed_port_url).await.is_err());
    tokio::time::sleep(Duration::from_millis(300)).await;
    assert_eq!(page.title().await.unwrap(), "volt");
    assert_eq!(page.url().await.unwrap().as_str(), TITLED_PAGE_URL);
    session.close().await;
}

#[tokio::test(flavor = "multi_thread")]
#[ignore = "opens webview windows"]
async fn clearing_cookies_removes_a_sites_domain_cookies() {
    let url = Site::start().url_on(Site::DOMAIN, Site::DOMAIN_COOKIES_PATH);
    let (session, page) =
        TestSession::launch_with_page(TestSession::short_timeout_settings()).await;
    page.goto(&url).await.unwrap();
    let stored = page.cookies().await.unwrap();
    assert_eq!(stored.len(), 2, "{stored:?}");
    for name in ["one_host", "whole_domain"] {
        assert!(
            stored.iter().any(|cookie| cookie.name == name),
            "{stored:?}"
        );
    }

    page.delete_cookie("whole_domain").await.unwrap();
    let remaining = page.cookies().await.unwrap();
    assert!(
        remaining.iter().all(|cookie| cookie.name != "whole_domain"),
        "{remaining:?}"
    );
    page.goto(&url).await.unwrap();
    page.clear_cookies().await.unwrap();
    let remaining = page.cookies().await.unwrap();
    assert!(remaining.is_empty(), "{remaining:?}");
    session.close().await;
}

/// Checks beyond `a_file_or_colour_field_opens_no_picker` that GTK shows no window.
#[tokio::test(flavor = "multi_thread")]
#[ignore = "opens webview windows"]
async fn a_file_or_colour_input_opens_no_panel() {
    let site = Site::start();
    let (session, page) =
        TestSession::launch_with_page(TestSession::short_timeout_settings()).await;
    page.goto(&site.url(Site::PICKERS_PATH)).await.unwrap();

    for id in ["file", "colour"] {
        page.evaluate::<Value>(&format!("void document.getElementById('{id}').click()"))
            .await
            .unwrap();
    }
    page.wait_until("function (count) { return cancelled >= count; }", &1)
        .await
        .unwrap();
    tokio::time::sleep(Duration::from_millis(500)).await;
    assert_eq!(GtkWindows::shown_count(), 0);
    assert_eq!(page.evaluate::<u8>("cancelled").await.unwrap(), 1);
    session.close().await;
}

#[test]
#[ignore = "opens webview windows"]
fn hidden_pages_show_no_window_and_leave_none_behind() {
    ChildTest::run("child_windows_of_hidden_pages", &[]);
}

#[tokio::test(flavor = "multi_thread")]
#[ignore = "runs in the process its parent test starts"]
async fn child_windows_of_hidden_pages() {
    if !ChildTest::is_this_process() {
        return;
    }
    let (session, first) =
        TestSession::launch_with_page(TestSession::short_timeout_settings()).await;
    let second = session.new_page().await.unwrap();
    first.goto(TITLED_PAGE_URL).await.unwrap();
    assert_eq!(GtkWindows::count(), 4);
    assert_eq!(GtkWindows::shown_count(), 0);

    second.close().await.unwrap();
    session.close().await;
    let all_closed = Polling::wait_until(CLOSE_TIMEOUT, || future::ready(GtkWindows::count() == 0));
    assert!(all_closed.await, "{} left", GtkWindows::count());
}

#[test]
#[ignore = "opens webview windows"]
fn a_shown_window_is_on_the_screen_until_it_is_hidden_or_a_person_closes_it() {
    ChildTest::run("child_a_shown_window_hidden_and_closed", &[]);
}

#[tokio::test(flavor = "multi_thread")]
#[ignore = "runs in the process its parent test starts"]
async fn child_a_shown_window_hidden_and_closed() {
    if !ChildTest::is_this_process() {
        return;
    }
    let _screen_lock = ScreenLock::take();
    let settings = Settings {
        timeout: TestSession::SHORT_TIMEOUT,
        ..TestSession::shown_settings()
    };
    let (session, page) = TestSession::launch_with_page(settings).await;
    page.goto(TITLED_PAGE_URL).await.unwrap();
    assert_eq!(GtkWindows::shown_count(), 1);
    page.hide().await.unwrap();
    assert_eq!(GtkWindows::shown_count(), 0);
    page.show().await.unwrap();
    assert_eq!(GtkWindows::shown_count(), 1);

    Screen::close_page_window();
    let is_closed = Polling::wait_until(CLOSE_TIMEOUT, || {
        future::ready(GtkWindows::shown_count() == 0)
    });
    assert!(is_closed.await, "{} shown", GtkWindows::shown_count());
    assert_eq!(page.title().await.unwrap(), "volt");
    page.show().await.unwrap();
    assert_eq!(GtkWindows::shown_count(), 1);
    session.close().await;
}

#[test]
#[ignore = "opens webview windows"]
fn a_shown_window_takes_a_click_and_the_keyboard_from_the_system() {
    ChildTest::run("child_a_shown_window_clicked_and_typed_in", &[]);
}

/// Shows a page, clicks and types in it and closes it, [`CLOSE_ROUNDS`] times over, each in a
/// process of its own. Under Wayland on Ubuntu 26.04 about one such close in forty ended the
/// process while GTK destroyed the window, until the window was hidden before it is closed.
#[test]
#[ignore = "opens webview windows"]
fn a_shown_window_a_person_clicked_in_closes_cleanly_time_after_time() {
    for round in 0..CLOSE_ROUNDS {
        println!("round {round}");
        ChildTest::run("child_a_shown_window_clicked_and_typed_in", &[]);
    }
}

#[tokio::test(flavor = "multi_thread")]
#[ignore = "runs in the process its parent test starts"]
async fn child_a_shown_window_clicked_and_typed_in() {
    if !ChildTest::is_this_process() {
        return;
    }
    let _screen_lock = ScreenLock::take();
    ClickAndTyping::check().await;
}

#[test]
#[ignore = "opens webview windows"]
fn a_shown_window_in_a_program_that_runs_gtk_takes_a_click_and_the_keyboard() {
    ChildTest::run("child_a_shown_window_in_a_program_that_runs_gtk", &[]);
}

#[test]
#[ignore = "runs in the process its parent test starts"]
fn child_a_shown_window_in_a_program_that_runs_gtk() {
    if !ChildTest::is_this_process() {
        return;
    }
    EventLoopProgram::run_gtk(async {
        let _screen_lock = ScreenLock::take();
        ClickAndTyping::check().await;
    });
}

/// Checks beyond `a_page_whose_web_process_dies_loads_again` that the page has one web process.
#[test]
#[ignore = "opens webview windows"]
fn a_web_process_that_dies_fails_the_goto_and_the_page_recovers() {
    ChildTest::run("child_a_goto_whose_web_process_dies", &[]);
}

#[tokio::test(flavor = "multi_thread")]
#[ignore = "runs in the process its parent test starts"]
async fn child_a_goto_whose_web_process_dies() {
    if !ChildTest::is_this_process() {
        return;
    }
    let kill_process = || {
        let processes = WebProcesses::ids();
        assert_eq!(processes.len(), 1, "{processes:?}");
        assert!(WebProcesses::kill(processes[0]).success());
    };
    WebProcessCrash::check(kill_process, |cut_off| {
        EngineError::message_starts_with(cut_off, "the page's web content process ended")
    })
    .await;
}
