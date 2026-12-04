//! Pages in a program of any kind, on every system, hidden ones and ones in a shown window. The
//! program has a `main` of its own, because on macOS a tao event loop runs on the main thread while
//! the tests run on another thread. Elsewhere the tests run on the main thread, since volt-webview
//! brings its own window thread there.

mod support {
    #[cfg(target_os = "windows")]
    pub mod click_and_typing;
    pub mod engine_error;
    #[cfg(target_os = "macos")]
    pub mod macos_event_loop;
    #[cfg(target_os = "windows")]
    pub mod powershell;
    pub mod site;
    pub mod test_runner;
    pub mod test_session;
    pub mod titled_page;
    pub mod web_process_crash;
    pub mod web_processes;
    #[cfg(target_os = "windows")]
    pub mod windows_screen;
}

use std::sync::Arc;
use std::sync::mpsc::{self, Receiver};
use std::time::{Duration, Instant};

#[cfg(target_os = "macos")]
use futures::{executor, future};
use serde_json::Value;
#[cfg(target_os = "windows")]
use support::click_and_typing::ClickAndTyping;
use support::engine_error::EngineError;
#[cfg(target_os = "macos")]
use support::macos_event_loop::MainEventLoop;
use support::site::{SilentSite, Site};
use support::test_runner::{Test, TestFuture, TestRunner, test_table};
use support::test_session::TestSession;
use support::titled_page::{TITLED_PAGE_URL, TitledPage};
use support::web_process_crash::WebProcessCrash;
use support::web_processes::WebProcesses;
#[cfg(target_os = "windows")]
use support::windows_screen::Screen;
use tokio::runtime::Runtime;
use volt_browser::{By, Error, Settings};
use volt_browser_checks::{Checks, Failure};
use volt_http::middleware::BrowserBuilder;
use volt_http::{Client, StatusCode};
use volt_webview::Webview;
use wreq::cookie::Jar;

/// A URL on a port no webview uses, so that a load there fails.
const BLOCKED_PORT_URL: &str = "http://127.0.0.1:1/";
/// The script that asks for the camera, for the place the machine is at and for leave to send
/// notifications, and gives for each `given`, `refused`, or `unanswered` after two seconds.
const PERMISSIONS_SCRIPT: &str = include_str!("support/scripts/ask_for_permissions.js");
/// The answer to a request for a file to download.
const DOWNLOAD_RESPONSE: &str = "HTTP/1.1 200 OK\r\n\
    Content-Type: application/octet-stream\r\n\
    Content-Disposition: attachment; filename=volt.bin\r\n\
    Content-Length: 4\r\n\
    Connection: close\r\n\r\n\
    volt";

/// The tests, each run in a task of its own; the first two settle whether anything else can work
/// on a system.
const TESTS: &[Test] = test_table!(Tests:
    a_new_page_finishes_loading_about_blank,
    cookies_include_http_only_ones,
    a_loaded_page_evaluates_expressions,
    the_shared_checks_pass_on_hidden_pages,
    a_page_that_replaces_its_own_json_cannot_break_a_call,
    the_user_agent_is_the_webviews_own_unless_overridden,
    a_window_can_be_opened_shown_and_hidden,
    the_shared_checks_pass_on_shown_pages,
    a_hidden_page_has_a_real_viewport,
    a_job_that_outlasts_the_timeout_fails_at_its_timeout,
    closing_the_session_closes_its_pages,
    a_new_goto_replaces_one_still_waiting,
    a_failed_load_ends_as_the_platform_reports_it,
    a_url_that_does_not_parse_fails_without_a_panic,
    an_address_reaches_the_server_with_its_escapes_as_they_were,
    dialogs_and_downloads_never_block_a_page,
    two_sessions_run_side_by_side,
    a_hosted_job_drives_a_page,
    a_page_behind_a_password_never_holds_its_goto,
    a_goto_right_after_a_failed_one_waits_for_its_own_load,
    a_script_that_never_ends_fails_at_the_timeout_and_the_session_goes_on,
    a_cookie_stays_in_its_session_and_ends_with_it,
    a_page_that_asks_for_a_window_gets_none,
    a_file_or_colour_field_opens_no_picker if TestRunner::may_disturb_this_machine(),
    a_page_whose_web_process_dies_loads_again if TestRunner::may_disturb_this_machine(),
    a_page_that_asks_for_a_permission_is_not_given_it if TestRunner::may_disturb_this_machine(),
    #[cfg(target_os = "windows")]
    a_hidden_page_puts_no_window_on_the_screen,
    #[cfg(target_os = "windows")]
    a_shown_window_is_on_the_screen_until_it_is_hidden_or_a_person_closes_it,
    #[cfg(target_os = "windows")]
    a_shown_window_takes_a_click_and_the_keyboard_from_the_system,
    a_refused_request_is_solved_in_the_webview_and_sent_again,
);

/// The tests that the main thread polls inside its event loop, where the program owns it.
const MAIN_THREAD_TESTS: &[Test] = test_table!(Tests:
    #[cfg(target_os = "macos")]
    a_task_polled_on_the_main_thread_completes,
    #[cfg(target_os = "macos")]
    blocking_the_main_thread_fails_with_main_thread_blocked,
);

/// The tests of this program.
struct Tests;

impl Tests {
    /// Runs `test` in a task of `runtime` and gives whether it passed.
    fn run_in_task(test: TestFuture, runtime: &Runtime) -> bool {
        runtime.block_on(runtime.spawn(test)).is_ok()
    }

    /// Opens a page, which only returns once `about:blank` has finished loading.
    async fn a_new_page_finishes_loading_about_blank() {
        let (session, page) = TestSession::launch_with_page(Settings::default()).await;
        assert_eq!(page.url().await.unwrap().as_str(), "about:blank");
        session.close().await;
    }

    /// Reads an `HttpOnly` cookie set by a local site.
    async fn cookies_include_http_only_ones() {
        let site = Site::start();
        let (session, page) = TestSession::launch_with_page(Settings::default()).await;
        page.goto(&site.url(Site::COOKIE_PATH)).await.unwrap();
        let cookies = page.cookies().await.unwrap();
        session.close().await;
        assert!(
            cookies
                .iter()
                .any(|cookie| cookie.name == "token" && cookie.value == "abc" && cookie.http_only),
            "{cookies:?}"
        );
    }

    /// Loads a titled page and evaluates expressions whose values JSON holds or cannot hold.
    async fn a_loaded_page_evaluates_expressions() {
        let (session, page) = TestSession::launch_with_page(Settings::default()).await;
        page.goto(TITLED_PAGE_URL).await.unwrap();
        assert_eq!(
            page.evaluate::<String>("document.title").await.unwrap(),
            "volt"
        );
        assert_eq!(
            page.evaluate::<String>("document.title;").await.unwrap(),
            "volt"
        );
        assert_eq!(
            page.evaluate::<Value>("undefined").await.unwrap(),
            Value::Null
        );
        assert_eq!(page.evaluate::<u8>("1+1").await.unwrap(), 2);
        assert_eq!(page.evaluate::<Value>("0/0").await.unwrap(), Value::Null);
        assert!(
            page.evaluate::<Value>("new Date(0)")
                .await
                .unwrap()
                .is_string()
        );
        let thrown = page.evaluate::<Value>("missing.name").await;
        assert!(matches!(thrown, Err(Error::Script(_))), "{thrown:?}");
        assert!(
            page.evaluate::<bool>("(function () { return document.title === 'volt'; })()")
                .await
                .unwrap()
        );
        session.close().await;
    }

    /// Runs the checks every engine of volt-browser has to pass, on hidden pages.
    async fn the_shared_checks_pass_on_hidden_pages() {
        let failures = TestSession::run_checks(Settings::default()).await;
        assert!(failures.is_empty(), "{failures:#?}");
    }

    /// Replaces the page's `navigator.userAgent` and `JSON.stringify`, then evaluates: the calls
    /// answer or fail, and none of them panics.
    async fn a_page_that_replaces_its_own_json_cannot_break_a_call() {
        let (session, page) = TestSession::launch_with_page(Settings::default()).await;
        page.goto(TITLED_PAGE_URL).await.unwrap();
        page.evaluate::<Value>(
            "void Object.defineProperty(navigator,'userAgent',{get(){return new Date()}})",
        )
        .await
        .unwrap();
        assert_ne!(page.user_agent().await.unwrap(), "");
        let replacing = page
            .evaluate::<Value>("void (JSON.stringify=function(){return new Date()})")
            .await;
        assert!(
            matches!(replacing, Ok(Value::Null) | Err(Error::Detached)),
            "{replacing:?}"
        );
        let broken = page.evaluate::<Value>("1").await;
        assert!(
            matches!(broken, Ok(Value::Null) | Err(Error::Detached)),
            "{broken:?}"
        );
        session.close().await;
    }

    /// Reads the webview's own user agent, then an override.
    async fn the_user_agent_is_the_webviews_own_unless_overridden() {
        let (session, page) = TestSession::launch_with_page(Settings::default()).await;
        assert_ne!(page.user_agent().await.unwrap(), "");
        session.close().await;
        let settings = Settings {
            user_agent: Some("volt-webview-test/1.0".to_owned()),
            ..Settings::default()
        };
        let (session, page) = TestSession::launch_with_page(settings).await;
        assert_eq!(page.user_agent().await.unwrap(), "volt-webview-test/1.0");
        session.close().await;
    }

    /// Opens a shown window, then hides and shows it.
    async fn a_window_can_be_opened_shown_and_hidden() {
        let (session, page) = TestSession::launch_with_page(TestSession::shown_settings()).await;
        page.hide().await.unwrap();
        page.show().await.unwrap();
        session.close().await;
    }

    /// Runs the checks every engine of volt-browser has to pass, on shown pages.
    async fn the_shared_checks_pass_on_shown_pages() {
        let failures = TestSession::run_checks(TestSession::shown_settings()).await;
        assert!(failures.is_empty(), "{failures:#?}");
    }

    /// Reads the width a hidden page reports, which anti-bot scripts look at.
    async fn a_hidden_page_has_a_real_viewport() {
        let (session, page) = TestSession::launch_with_page(Settings::default()).await;
        page.goto(TITLED_PAGE_URL).await.unwrap();
        let width: u64 = page.evaluate("window.innerWidth").await.unwrap();
        assert!(width > 0, "{width}");
        session.close().await;
    }

    /// Runs a job past its timeout, which fails at the timeout.
    async fn a_job_that_outlasts_the_timeout_fails_at_its_timeout() {
        let settings = Settings {
            timeout: Duration::from_secs(1),
            ..Settings::default()
        };
        let start = Instant::now();
        let session = TestSession::launch(settings).await;
        let result = session
            .run(|_page| async {
                tokio::time::sleep(Duration::from_secs(5)).await;
                Ok(())
            })
            .await;
        assert!(matches!(result, Err(Error::Timeout(_))), "{result:?}");
        assert!(start.elapsed() < Duration::from_secs(3));
    }

    /// Closes the session and uses its page.
    async fn closing_the_session_closes_its_pages() {
        let (session, page) = TestSession::launch_with_page(Settings::default()).await;
        session.close().await;
        assert!(matches!(
            page.evaluate::<Value>("1").await,
            Err(Error::Closed)
        ));
    }

    /// Starts a goto to a site that never answers, then replaces it.
    async fn a_new_goto_replaces_one_still_waiting() {
        let silent_site = SilentSite::start();
        let silent_url = silent_site.url();
        let (session, page) = TestSession::launch_with_page(Settings::default()).await;
        let (first, second) = tokio::join!(page.goto(&silent_url), async {
            tokio::time::sleep(Duration::from_millis(500)).await;
            page.goto(TITLED_PAGE_URL).await
        });
        assert!(
            matches!(
                &first,
                Err(Error::Engine(cause))
                    if cause.to_string() == "a later goto on the same page replaced this one"
            ),
            "{first:?}"
        );
        second.unwrap();
        session.close().await;
    }

    /// Loads from a port no webview uses, then a page that loads.
    async fn a_failed_load_ends_as_the_platform_reports_it() {
        let (session, page) =
            TestSession::launch_with_page(TestSession::short_timeout_settings()).await;
        let failed = page.goto(BLOCKED_PORT_URL).await;
        assert!(
            LoadResult::is_expected_for_blocked_port(&failed),
            "{failed:?}"
        );
        page.goto(TITLED_PAGE_URL).await.unwrap();
        session.close().await;
    }

    /// Hands the webview URLs that do not parse, and one that only `NSURL` may reject.
    async fn a_url_that_does_not_parse_fails_without_a_panic() {
        let (session, page) =
            TestSession::launch_with_page(TestSession::short_timeout_settings()).await;
        assert!(matches!(
            page.goto("not a url").await,
            Err(Error::InvalidUrl)
        ));
        assert!(matches!(page.goto("").await, Err(Error::InvalidUrl)));
        let opaque = page.goto("volt:{opaque}").await;
        assert!(!matches!(opaque, Err(Error::Closed)), "{opaque:?}");
        assert_eq!(page.evaluate::<u8>("1").await.unwrap(), 1);
        session.close().await;
    }

    /// Loads a URL that has escapes in it beside characters a webview may escape on its way: the
    /// server is asked for that URL, with the escapes it came with. The site titles its page by
    /// what it was asked for.
    async fn an_address_reaches_the_server_with_its_escapes_as_they_were() {
        let site = Site::start();
        let (session, page) =
            TestSession::launch_with_page(TestSession::short_timeout_settings()).await;
        page.goto(&site.url("/a%20b?names=c%20d|e%26f{1}"))
            .await
            .unwrap();
        let asked = page.title().await.unwrap();
        let asked = asked
            .replace("%7C", "|")
            .replace("%7B", "{")
            .replace("%7D", "}");
        assert_eq!(asked, "a%20b?names=c%20d|e%26f{1}");
        session.close().await;
    }

    /// Opens an alert in a hidden page and goes to a download.
    async fn dialogs_and_downloads_never_block_a_page() {
        let (request_sender, requests) = mpsc::channel();
        let site = Site::start_with_answers(move |_| {
            let _ = request_sender.send(());
            DOWNLOAD_RESPONSE.to_owned()
        });
        let (session, page) =
            TestSession::launch_with_page(TestSession::short_timeout_settings()).await;
        page.goto(TITLED_PAGE_URL).await.unwrap();
        page.evaluate::<Value>("setTimeout(function(){alert('volt')},0)")
            .await
            .unwrap();
        tokio::time::sleep(Duration::from_millis(200)).await;
        assert_eq!(page.evaluate::<u8>("1+1").await.unwrap(), 2);
        let _ = page.goto(&site.url("/")).await;
        assert_eq!(page.evaluate::<u8>("1+1").await.unwrap(), 2);
        session.close().await;
        requests
            .recv_timeout(Duration::from_secs(5))
            .expect("the webview asked for the download");
    }

    /// Runs two sessions at once.
    async fn two_sessions_run_side_by_side() {
        let (first, second) = tokio::join!(
            TitledPage::load_and_read_title(Settings::default()),
            TitledPage::load_and_read_title(Settings::default()),
        );
        assert_eq!(first.unwrap(), "volt");
        assert_eq!(second.unwrap(), "volt");
    }

    /// Hands `Webview::host` a job that opens a session, loads the titled page and reads its
    /// title.
    async fn a_hosted_job_drives_a_page() {
        let title = Webview
            .host(TitledPage::load_and_read_title(Settings::default()))
            .await;
        assert_eq!(title.unwrap(), "volt");
    }

    /// Loads a page its server gives only to someone with a password, which no one is there to
    /// give: the goto ends at once, as this system ends it, and the page loads the next one.
    async fn a_page_behind_a_password_never_holds_its_goto() {
        let site = Site::start();
        let (session, page) =
            TestSession::launch_with_page(TestSession::short_timeout_settings()).await;
        let start = Instant::now();
        let locked = page.goto(&site.url(Site::LOCKED_PATH)).await;
        assert!(
            start.elapsed() < Duration::from_secs(3),
            "{:?}",
            start.elapsed()
        );
        assert!(
            LoadResult::is_expected_for_locked_page(&locked),
            "{locked:?}"
        );
        page.goto(&site.url(Site::UNLOCKED_PATH)).await.unwrap();
        assert_eq!(page.title().await.unwrap(), "unlocked");
        session.close().await;
    }

    /// Fails a load and loads a slow page right after it, twice: each goto waits for its own
    /// load, not for the end of the one before.
    async fn a_goto_right_after_a_failed_one_waits_for_its_own_load() {
        let site = Site::start();
        let (session, page) =
            TestSession::launch_with_page(TestSession::short_timeout_settings()).await;
        page.goto(TITLED_PAGE_URL).await.unwrap();
        for _ in 0..2 {
            let failed = page.goto(BLOCKED_PORT_URL).await;
            assert!(
                LoadResult::is_expected_for_blocked_port(&failed),
                "{failed:?}"
            );
            page.goto(&site.url(Site::SLOW_PATH)).await.unwrap();
            assert_eq!(page.title().await.unwrap(), "slow");
        }
        session.close().await;
    }

    /// Runs a script that never ends: the call fails at the timeout, the page can still be
    /// closed, and the session opens and drives another.
    async fn a_script_that_never_ends_fails_at_the_timeout_and_the_session_goes_on() {
        let settings = Settings {
            timeout: Duration::from_secs(2),
            ..Settings::default()
        };
        let (session, stuck_page) = TestSession::launch_with_page(settings).await;
        stuck_page.goto(TITLED_PAGE_URL).await.unwrap();
        let start = Instant::now();
        let endless = stuck_page
            .evaluate::<Value>("(function () { for (;;) {} })()")
            .await;
        assert!(matches!(endless, Err(Error::Timeout(_))), "{endless:?}");
        assert!(
            start.elapsed() < Duration::from_secs(4),
            "{:?}",
            start.elapsed()
        );
        stuck_page.close().await.unwrap();
        let fresh_page = session.new_page().await.unwrap();
        assert_eq!(fresh_page.evaluate::<u8>("1+1").await.unwrap(), 2);
        session.close().await;
    }

    /// Takes a cookie in one session while another is open: the other sees it only on Windows,
    /// where the sessions of a program share one store. Elsewhere a session opened after both
    /// have closed sees none either.
    async fn a_cookie_stays_in_its_session_and_ends_with_it() {
        let url = Site::start().url(Site::COOKIE_PATH);
        let first = TestSession::launch(Settings::default()).await;
        let second = TestSession::launch(Settings::default()).await;
        let page = first.new_page().await.unwrap();
        page.goto(&url).await.unwrap();
        let second_page = second.new_page().await.unwrap();
        let shared = second_page.cookies_for(&url).await.unwrap();
        assert_eq!(
            shared.iter().any(|cookie| cookie.name == "token"),
            cfg!(target_os = "windows"),
            "{shared:?}"
        );
        first.close().await;
        second.close().await;
        if cfg!(target_os = "windows") {
            return;
        }
        let (later, page) = TestSession::launch_with_page(Settings::default()).await;
        let remaining = page.cookies_for(&url).await.unwrap();
        later.close().await;
        assert!(remaining.is_empty(), "{remaining:?}");
    }

    /// Has a page ask for windows, by its own script and by a link a command clicks: it gets
    /// none, and stays the page it was.
    async fn a_page_that_asks_for_a_window_gets_none() {
        let site = Site::start();
        let (session, page) =
            TestSession::launch_with_page(TestSession::short_timeout_settings()).await;
        page.goto(&site.url(Site::LINK_PATH)).await.unwrap();
        assert!(
            page.evaluate::<bool>("window.open('about:blank') === null")
                .await
                .unwrap()
        );
        page.find(By::id("blank")).click().await.unwrap();
        tokio::time::sleep(Duration::from_millis(300)).await;
        assert_eq!(page.title().await.unwrap(), "link");
        session.close().await;
    }

    /// Clicks a file field and a colour field, then has the page's own script ask for the picker
    /// of each: no picker opens, the file field is told each time that the choice was cancelled,
    /// and the page goes on answering. A picker that did open would be a system panel on the
    /// screen, so a Mac runs this on a GitHub runner only.
    async fn a_file_or_colour_field_opens_no_picker() {
        let site = Site::start();
        let (session, page) =
            TestSession::launch_with_page(TestSession::short_timeout_settings()).await;
        page.goto(&site.url(Site::PICKERS_PATH)).await.unwrap();
        for field in ["file", "colour"] {
            page.find(By::id(field)).click().await.unwrap();
        }
        page.wait_until("function (count) { return cancelled >= count; }", &1)
            .await
            .unwrap();
        tokio::time::sleep(Duration::from_millis(500)).await;
        assert_eq!(page.evaluate::<u8>("cancelled").await.unwrap(), 1);
        for field in ["file", "colour"] {
            page.find(By::id(field))
                .call::<(), _>("function (field) { field.showPicker(); }", &())
                .await
                .unwrap();
        }
        page.wait_until("function (count) { return cancelled >= count; }", &2)
            .await
            .unwrap();
        tokio::time::sleep(Duration::from_millis(500)).await;
        assert_eq!(page.evaluate::<u8>("cancelled").await.unwrap(), 2);
        assert_eq!(page.title().await.unwrap(), "pickers");
        session.close().await;
    }

    /// Kills the web content process of a page while a goto waits on it: the goto ends as this
    /// system ends it, and the page loads the next one. The process is found among the ones
    /// this program started, which a Mac does not tell apart from another program's, so a Mac
    /// runs this on a GitHub runner only.
    async fn a_page_whose_web_process_dies_loads_again() {
        let before = WebProcesses::ids();
        let kill_process = || {
            let killed_count = WebProcesses::kill_started_since(&before);
            assert!(killed_count > 0, "no web content process was found");
        };
        WebProcessCrash::check(kill_process, LoadResult::is_expected_for_killed_web_process).await;
    }

    /// Has a page ask for the camera, for the place it is at and for leave to send notifications:
    /// none is given, whether the webview refuses or leaves the page without an answer. A
    /// request that got through would be the system's own prompt on the screen, so a Mac runs
    /// this on a GitHub runner only.
    async fn a_page_that_asks_for_a_permission_is_not_given_it() {
        let site = Site::start();
        let (session, page) =
            TestSession::launch_with_page(TestSession::short_timeout_settings()).await;
        page.goto(&site.url(Site::PLAIN_PATH)).await.unwrap();
        let answers: Vec<String> = page.evaluate(PERMISSIONS_SCRIPT).await.unwrap();
        assert_eq!(answers.len(), 3, "{answers:?}");
        assert!(
            answers.iter().all(|answer| answer != "given"),
            "{answers:?}"
        );
        assert_eq!(page.title().await.unwrap(), "plain");
        session.close().await;
    }

    /// Opens a hidden page: the program has no window on the screen.
    #[cfg(target_os = "windows")]
    async fn a_hidden_page_puts_no_window_on_the_screen() {
        let (session, page) =
            TestSession::launch_with_page(TestSession::short_timeout_settings()).await;
        page.goto(TITLED_PAGE_URL).await.unwrap();
        assert!(!Screen::shows_page_window());
        session.close().await;
    }

    /// Shows a page, hides it, shows it again, and closes its window the way a person does: the
    /// window is on the screen only while it is shown, a person's close only takes it off the
    /// screen, and the page goes on answering and can be shown again.
    #[cfg(target_os = "windows")]
    async fn a_shown_window_is_on_the_screen_until_it_is_hidden_or_a_person_closes_it() {
        let settings = Settings {
            timeout: TestSession::SHORT_TIMEOUT,
            ..TestSession::shown_settings()
        };
        let (session, page) = TestSession::launch_with_page(settings).await;
        page.goto(TITLED_PAGE_URL).await.unwrap();
        assert!(Screen::shows_page_window());
        page.hide().await.unwrap();
        assert!(!Screen::shows_page_window());
        page.show().await.unwrap();
        assert!(Screen::shows_page_window());

        Screen::close_page_window();
        assert!(!Screen::shows_page_window());
        assert_eq!(page.title().await.unwrap(), "volt");
        page.show().await.unwrap();
        assert!(Screen::shows_page_window());
        session.close().await;
    }

    /// Clicks in a shown page through the system and types into its text box: the page gets the
    /// click and the letters.
    #[cfg(target_os = "windows")]
    async fn a_shown_window_takes_a_click_and_the_keyboard_from_the_system() {
        ClickAndTyping::check().await;
    }

    /// Sends a request a site refuses until volt-http has opened the site in a hidden page of the
    /// webview, and reads the request it then sent again.
    async fn a_refused_request_is_solved_in_the_webview_and_sent_again() {
        let (site, answered_requests) = CookieChallengeSite::start();
        let jar = Arc::new(Jar::default());
        let browser = BrowserBuilder::new(jar.clone(), |settings| Webview.launch(settings))
            .recovery_url(site.url("/solve"))
            .headed(false)
            .solve_timeout(Duration::from_secs(60))
            .build();
        let client = Client::builder()
            .cookie_jar(jar)
            .middleware(browser)
            .build()
            .unwrap();

        let response = client.get(site.url("/data")).send().await.unwrap();

        assert_eq!(response.status(), StatusCode::OK);
        let sent_again = answered_requests.try_recv().unwrap();
        assert!(
            sent_again.contains("user-agent: mozilla/5.0"),
            "{sent_again}"
        );
    }

    /// Loads a page from a task.
    #[cfg(target_os = "macos")]
    async fn a_task_polled_on_the_main_thread_completes() {
        let title = TitledPage::load_and_read_title(Settings::default()).await;
        assert_eq!(title.unwrap(), "volt");
    }

    /// Blocks on a launch with a short timeout.
    #[cfg(target_os = "macos")]
    async fn blocking_the_main_thread_fails_with_main_thread_blocked() {
        let settings = Settings {
            timeout: Duration::from_secs(2),
            ..Settings::default()
        };
        let launched = future::lazy(|_| executor::block_on(Webview.launch(settings))).await;
        assert!(
            EngineError::message_starts_with(
                &launched,
                "the system webview cannot run here: the main thread is blocked"
            ),
            "{launched:?}"
        );
    }
}

/// The result of a load that does not bring its page, which each system's webview gives its own
/// way.
struct LoadResult;

impl LoadResult {
    /// Whether `result` is how a load from [`BLOCKED_PORT_URL`] ends: `WKWebView` gives the load
    /// up without a word, which the waiting goto notices, `WebKitGTK` reports the failure, and
    /// `WebView2` shows its error page, whose error code the load then fails for. Newer `WebKit`,
    /// seen with Safari 27.2 and `WebKitGTK` 2.52.6, opens a blank page instead, which fails the
    /// load on both.
    fn is_expected_for_blocked_port(result: &Result<(), Error>) -> bool {
        if cfg!(target_os = "windows") {
            EngineError::message_starts_with(result, "the load failed: ERR_")
        } else {
            EngineError::message_starts_with(result, "the load failed")
        }
    }

    /// Whether `result` is how the load of a page that asks for a password ends: `WKWebView`
    /// shows the page the server sent along with its refusal, and the others fail the load.
    fn is_expected_for_locked_page(result: &Result<(), Error>) -> bool {
        if cfg!(target_os = "macos") {
            result.is_ok()
        } else {
            EngineError::message_starts_with(result, "the load failed")
        }
    }

    /// Whether `result` is how a load whose web content process was killed ends: `WebView2` is
    /// not asked about its processes, so the goto there ends at its timeout, and the others
    /// report the end of the process.
    fn is_expected_for_killed_web_process(result: &Result<(), Error>) -> bool {
        if cfg!(target_os = "windows") {
            matches!(result, Err(Error::Timeout(_)))
        } else {
            EngineError::message_starts_with(result, "the page's web content process ended")
        }
    }
}

impl TestSession {
    /// Runs the checks every engine of volt-browser has to pass in a session launched as
    /// `settings` say, and returns the ones that did not hold.
    async fn run_checks(settings: Settings) -> Vec<Failure> {
        let session = Self::launch(settings).await;
        let failures = Checks::run(&session).await.unwrap();
        session.close().await;
        failures
    }
}

impl WebProcesses {
    /// Kills every web content process that runs now and is not among `before`, and returns how
    /// many there were.
    fn kill_started_since(before: &[u32]) -> usize {
        let mut started = Self::ids();
        started.retain(|id| !before.contains(id));
        for id in &started {
            Self::kill(*id);
        }
        started.len()
    }
}

impl Site {
    /// A page with nothing but its title.
    const PLAIN_PATH: &str = "/plain";
}

/// A site that refuses every request without its cookie, and gives the cookie, hidden from
/// scripts, to whoever opens `/solve`.
struct CookieChallengeSite;

impl CookieChallengeSite {
    /// Starts the site, and returns it with the requests for `/data` it does not refuse, in lower
    /// case.
    fn start() -> (Site, Receiver<String>) {
        let (request_sender, answered_requests) = mpsc::channel();
        let site = Site::start_with_answers(move |request| {
            let request = request.to_ascii_lowercase();
            if request.starts_with("get /solve") {
                let cookie = "Set-Cookie: pass=1; HttpOnly; Path=/\r\n";
                Site::response("200 OK", cookie, "<title>Solved</title>")
            } else if request.starts_with("get /data") && request.contains("pass=1") {
                let _ = request_sender.send(request);
                Site::response("200 OK", "", "data")
            } else {
                Site::response("403 Forbidden", "", "")
            }
        });
        (site, answered_requests)
    }
}

fn main() {
    let runner = TestRunner::from_args();
    let all_tests = TESTS.iter().chain(MAIN_THREAD_TESTS);
    if !runner.runs_ignored {
        return TestRunner::list_as_ignored(all_tests);
    }
    let runtime = Runtime::new().unwrap();
    #[cfg(target_os = "macos")]
    MainEventLoop::run(runtime, move |runtime, main_event_loop| {
        let failures = runner.run(TESTS, |test| Tests::run_in_task(test, runtime))
            + runner.run(MAIN_THREAD_TESTS, |test| main_event_loop.run_test(test));
        TestRunner::finish(failures);
    });
    #[cfg(not(target_os = "macos"))]
    TestRunner::finish(runner.run(all_tests, |test| Tests::run_in_task(test, &runtime)));
}
