use std::net::TcpListener;
use std::path::{Path, PathBuf};
use std::process::Command;
use std::time::{Duration, Instant};

use futures::executor;
use serde_json::Value;
use tokio::runtime::{Builder, Handle};
use volt_browser::{Error, Page, Session, Settings};
use volt_browser_checks::{Checks, Failure};

use super::{Chrome, TempProfile};
use crate::profile_marker::ProfileMarker;

/// The URL of a page titled `volt`.
const TITLED_PAGE_URL: &str = "data:text/html,%3Ctitle%3Evolt%3C%2Ftitle%3E";

/// Makes the settings of the tests, launches their sessions and opens their pages.
struct TestSession;

impl TestSession {
    /// The most the launch and each call of a session with
    /// [`TestSession::short_timeout_settings`] wait: short enough to wait out in a test, and long
    /// enough for a browser to launch on a machine that has launched one before.
    const SHORT_TIMEOUT: Duration = Duration::from_secs(15);

    /// Returns the settings of a session that waits [`TestSession::SHORT_TIMEOUT`] at most.
    fn short_timeout_settings() -> Settings {
        Settings {
            timeout: Self::SHORT_TIMEOUT,
            ..Settings::default()
        }
    }

    /// Returns the settings of a session whose browser has a window.
    fn shown_settings() -> Settings {
        Settings {
            visible: true,
            ..Settings::default()
        }
    }

    /// Launches Chrome as `settings` say.
    async fn launch(settings: Settings) -> Session {
        Chrome::default().launch(settings).await.unwrap()
    }

    /// Launches Chrome as `settings` say and opens the first page of its session.
    async fn launch_with_page(settings: Settings) -> (Session, Page) {
        let session = Self::launch(settings).await;
        let page = session.new_page().await.unwrap();
        (session, page)
    }

    /// Launches Chrome with `profile` as `settings` say.
    async fn launch_with_profile(profile: TempProfile, settings: Settings) -> Session {
        Chrome::default()
            .launch_with_profile(profile, Handle::current(), settings)
            .await
            .unwrap()
    }

    /// Launches a browser with the default timeout and closes it. The first launch on a machine,
    /// as on a runner that has just come up, can take longer than [`TestSession::SHORT_TIMEOUT`].
    /// The ones after it do not.
    async fn warm_up() {
        Self::launch(Settings::default()).await.close().await;
    }

    /// Opens a new page of `session` on [`TITLED_PAGE_URL`].
    async fn open_titled_page(session: &Session) -> Page {
        let page = session.new_page().await.unwrap();
        page.goto(TITLED_PAGE_URL).await.unwrap();
        page
    }

    /// Runs every shared check in a browser launched as `settings` say and returns the ones that
    /// did not hold.
    async fn run_checks(settings: Settings) -> Vec<Failure> {
        let session = Self::launch(settings).await;
        let failures = Checks::run(&session).await.unwrap();
        session.close().await;
        failures
    }
}

/// A web site on a free port that takes connections and never answers, until it is dropped.
struct SilentSite(TcpListener);

impl SilentSite {
    /// Starts the site.
    fn start() -> Self {
        Self(TcpListener::bind("127.0.0.1:0").unwrap())
    }

    /// Returns the URL of the site.
    fn url(&self) -> String {
        format!("http://{}/", self.0.local_addr().unwrap())
    }
}

/// The processes of the Chrome that runs in a profile's directory. Their command lines name the
/// directory, which no other program's do.
struct ProfileProcesses;

impl ProfileProcesses {
    /// Kills every process whose command line names `directory`, as a crash would, and returns
    /// how many there were.
    #[cfg(unix)]
    fn kill_all(directory: &Path) -> usize {
        let found = Command::new("pgrep")
            .arg("-f")
            .arg(directory)
            .output()
            .unwrap();
        let listed = String::from_utf8_lossy(&found.stdout);
        let ids: Vec<&str> = listed.lines().collect();
        if !ids.is_empty() {
            let _ = Command::new("kill").arg("-9").args(&ids).status();
        }
        ids.len()
    }

    /// Kills every process whose command line names `directory`, as a crash would, and returns
    /// how many there were.
    #[cfg(windows)]
    fn kill_all(directory: &Path) -> usize {
        let killed = Command::new("powershell")
            .args(["-NoProfile", "-NonInteractive", "-Command"])
            .arg(include_str!("kill_processes.ps1"))
            .env("DIRECTORY_NAME", directory.file_name().unwrap())
            .output()
            .unwrap();
        String::from_utf8_lossy(&killed.stdout)
            .trim()
            .parse()
            .unwrap_or(0)
    }
}

#[tokio::test(flavor = "multi_thread")]
#[ignore = "launches Chrome"]
async fn a_closed_session_leaves_no_profile_behind() {
    let profile = TempProfile::create();
    let marker = ProfileMarker::create(&profile);
    let session = TestSession::launch_with_profile(profile, Settings::default()).await;
    let _page = TestSession::open_titled_page(&session).await;
    session.close().await;
    assert!(!marker.exists(), "{marker:?}");
}

#[tokio::test(flavor = "multi_thread")]
#[ignore = "launches Chrome"]
async fn chrome_passes_every_shared_check() {
    let failures = TestSession::run_checks(Settings::default()).await;
    assert!(failures.is_empty(), "{failures:#?}");
}

#[tokio::test(flavor = "multi_thread")]
#[ignore = "launches Chrome with a window"]
async fn chrome_passes_every_shared_check_in_a_shown_window() {
    let failures = TestSession::run_checks(TestSession::shown_settings()).await;
    assert!(failures.is_empty(), "{failures:#?}");
}

#[tokio::test(flavor = "multi_thread")]
#[ignore = "launches Chrome"]
async fn closing_the_session_closes_its_pages() {
    let (session, page) = TestSession::launch_with_page(Settings::default()).await;
    session.close().await;
    let outcome = page.evaluate::<Value>("1").await;
    assert!(matches!(outcome, Err(Error::Closed)), "{outcome:?}");
}

#[tokio::test(flavor = "multi_thread")]
#[ignore = "launches Chrome"]
async fn a_script_that_does_not_parse_fails_as_a_script() {
    let (session, page) = TestSession::launch_with_page(Settings::default()).await;
    let outcome = page.evaluate::<Value>("1 +").await;
    session.close().await;
    assert!(matches!(outcome, Err(Error::Script(_))), "{outcome:?}");
}

#[tokio::test(flavor = "multi_thread")]
#[ignore = "launches Chrome"]
async fn a_script_that_never_ends_fails_at_the_timeout_and_the_session_goes_on() {
    TestSession::warm_up().await;
    let session = TestSession::launch(TestSession::short_timeout_settings()).await;
    let stuck_page = TestSession::open_titled_page(&session).await;
    let start = Instant::now();
    let endless = stuck_page
        .evaluate::<Value>("(function () { for (;;) {} })()")
        .await;
    assert!(matches!(endless, Err(Error::Timeout(_))), "{endless:?}");
    let elapsed = start.elapsed();
    assert!(elapsed < TestSession::SHORT_TIMEOUT * 2, "{elapsed:?}");
    let fresh_page = session.new_page().await.unwrap();
    assert_eq!(fresh_page.evaluate::<u8>("1+1").await.unwrap(), 2);
    session.close().await;
}

#[tokio::test(flavor = "multi_thread")]
#[ignore = "launches Chrome"]
async fn a_load_that_never_ends_fails_at_the_timeout_and_the_session_goes_on() {
    let silent_site = SilentSite::start();
    let silent_url = silent_site.url();
    TestSession::warm_up().await;
    let (session, stuck_page) =
        TestSession::launch_with_page(TestSession::short_timeout_settings()).await;
    let start = Instant::now();
    let loaded = stuck_page.goto(&silent_url).await;
    assert!(matches!(loaded, Err(Error::Timeout(_))), "{loaded:?}");
    let elapsed = start.elapsed();
    assert!(elapsed < TestSession::SHORT_TIMEOUT * 2, "{elapsed:?}");
    let fresh_page = TestSession::open_titled_page(&session).await;
    assert_eq!(fresh_page.title().await.unwrap(), "volt");
    session.close().await;
}

#[tokio::test(flavor = "multi_thread")]
#[ignore = "launches Chrome"]
async fn a_browser_that_died_fails_its_calls_instead_of_holding_them() {
    TestSession::warm_up().await;
    let profile = TempProfile::create();
    let directory = profile.path().to_owned();
    let session =
        TestSession::launch_with_profile(profile, TestSession::short_timeout_settings()).await;
    let page = TestSession::open_titled_page(&session).await;

    let killed = ProfileProcesses::kill_all(&directory);
    assert!(killed > 0, "no process ran in {directory:?}");
    let start = Instant::now();
    let read = page.title().await;
    assert!(matches!(read, Err(Error::Closed)), "{read:?}");
    let opened = session.new_page().await.map(drop);
    assert!(matches!(opened, Err(Error::Closed)), "{opened:?}");
    let elapsed = start.elapsed();
    assert!(elapsed < TestSession::SHORT_TIMEOUT, "{elapsed:?}");
}

#[tokio::test(flavor = "multi_thread")]
#[ignore = "launches Chrome"]
async fn a_dropped_session_quits_its_browser_and_removes_its_profile() {
    let profile = TempProfile::create();
    let marker = ProfileMarker::create(&profile);
    let session = TestSession::launch_with_profile(profile, Settings::default()).await;
    let page = TestSession::open_titled_page(&session).await;
    drop(page);
    drop(session);

    let start = Instant::now();
    while marker.exists() && start.elapsed() < Duration::from_secs(20) {
        tokio::time::sleep(Duration::from_millis(100)).await;
    }
    assert!(!marker.exists(), "{marker:?}");
}

#[tokio::test(flavor = "multi_thread")]
#[ignore = "launches Chrome"]
async fn a_browser_without_a_window_stays_hidden_and_tells_no_one_it_is_driven() {
    let settings = Settings {
        user_agent: Some("volt-chrome-test/1.0".to_owned()),
        ..Settings::default()
    };
    let session = TestSession::launch(settings).await;
    let page = TestSession::open_titled_page(&session).await;
    let shown = page.show().await;
    assert!(matches!(shown, Err(Error::Unsupported(_))), "{shown:?}");
    page.hide().await.unwrap();
    assert!(
        !page
            .evaluate::<bool>("navigator.webdriver === true")
            .await
            .unwrap()
    );
    assert_eq!(page.user_agent().await.unwrap(), "volt-chrome-test/1.0");
    session.close().await;
}

#[tokio::test(flavor = "multi_thread")]
#[ignore = "launches Chrome with a window"]
async fn a_shown_browser_comes_forward_and_cannot_be_hidden() {
    let (session, page) = TestSession::launch_with_page(TestSession::shown_settings()).await;
    page.show().await.unwrap();
    let hidden = page.hide().await;
    assert!(matches!(hidden, Err(Error::Unsupported(_))), "{hidden:?}");
    session.close().await;
}

#[tokio::test]
async fn a_launch_without_a_binary_fails_at_once() {
    let chrome_without_binary = Chrome {
        path: Some(PathBuf::from("/nowhere/chrome")),
        extra_args: Vec::new(),
    };
    let start = Instant::now();
    let launched = chrome_without_binary.launch(Settings::default()).await;
    assert!(matches!(launched, Err(Error::Engine(_))), "{launched:?}");
    let elapsed = start.elapsed();
    assert!(elapsed < Duration::from_secs(5), "{elapsed:?}");
}

#[test]
fn a_launch_outside_a_runtime_says_so() {
    let launched = executor::block_on(Chrome::default().launch(Settings::default()));
    assert!(matches!(launched, Err(Error::NoRuntime)), "{launched:?}");
}

#[test]
#[ignore = "launches Chrome"]
fn a_page_works_from_another_executor_while_its_runtime_runs() {
    let runtime = Builder::new_multi_thread().enable_all().build().unwrap();
    let session = runtime.block_on(TestSession::launch(Settings::default()));
    executor::block_on(async {
        let page = TestSession::open_titled_page(&session).await;
        assert_eq!(page.title().await.unwrap(), "volt");
        session.close().await;
    });
}

#[tokio::test(flavor = "multi_thread")]
#[ignore = "launches Chrome"]
async fn a_launch_ends_at_the_timeout() {
    let settings = Settings {
        timeout: Duration::from_millis(1),
        ..Settings::default()
    };
    let outcome = Chrome::default().launch(settings).await;
    assert!(outcome.is_err(), "{outcome:?}");
}

#[test]
fn the_settings_become_the_launch_options() {
    let chrome = Chrome {
        path: Some(PathBuf::from("/opt/chrome")),
        extra_args: vec!["lang=de".to_owned()],
    };
    let settings = Settings {
        visible: true,
        user_agent: Some("Agent/1.0".to_owned()),
        ..Settings::default()
    };
    let options = chrome.launch_options(&settings);
    assert_eq!(options.path, Some(PathBuf::from("/opt/chrome")));
    assert_eq!(options.timeout, settings.timeout);
    assert!(options.has_window);
    assert_eq!(options.extra_args, ["lang=de", "user-agent=Agent/1.0"]);
}

#[test]
fn the_default_runs_the_found_chrome_without_a_window() {
    let options = Chrome::default().launch_options(&Settings::default());
    assert_eq!(options.path, None);
    assert!(!options.has_window);
    assert_eq!(options.extra_args, [""; 0]);
}
