use std::path::{Path, PathBuf};
use std::time::Duration;

use chromiumoxide::browser::BrowserConfig;

use super::error::ChromeError;

/// How to launch the browser.
#[derive(Debug)]
pub(super) struct LaunchOptions {
    /// The Chrome or Chromium binary to run, or `None` to let chromiumoxide find one.
    pub path: Option<PathBuf>,
    /// The time the launch gets, which is also chromiumoxide's limit for a protocol call.
    pub timeout: Duration,
    /// Whether the browser has a window instead of running headless.
    pub has_window: bool,
    /// Further command-line switches, without the leading `--`, added after the built-in
    /// ones.
    pub extra_args: Vec<String>,
}

impl LaunchOptions {
    // Replaces chromiumoxide's DEFAULT_ARGS: must omit --enable-automation, else CloudFlare detects it.
    /// The built-in switches, used in place of chromiumoxide's defaults. They leave out
    /// `--enable-automation` and disable the automation-controlled blink feature.
    const BUILT_IN_SWITCHES: &[&str] = &[
        "no-first-run",
        "no-default-browser-check",
        "disable-blink-features=AutomationControlled",
        "disable-infobars",
        "disable-dev-shm-usage",
        "disable-background-networking",
        "disable-sync",
        "metrics-recording-only",
        "mute-audio",
        "enable-features=NetworkService,NetworkServiceInProcess",
        "disable-background-timer-throttling",
        "disable-backgrounding-occluded-windows",
        "disable-breakpad",
        "disable-client-side-phishing-detection",
        "disable-component-extensions-with-background-pages",
        "disable-default-apps",
        "disable-features=TranslateUI",
        "disable-hang-monitor",
        "disable-ipc-flooding-protection",
        "disable-popup-blocking",
        "disable-prompt-on-repost",
        "disable-renderer-backgrounding",
        "force-color-profile=srgb",
        "password-store=basic",
        "use-mock-keychain",
        "enable-blink-features=IdleDetection",
        "lang=en_US",
    ];

    /// Builds the chromiumoxide configuration: a 1920 by 1080 window without viewport
    /// emulation or sandbox, the built-in switches, then `extra_args`, with `profile`
    /// as the user data directory and `timeout` in place of chromiumoxide's own time limits
    /// for the launch and for a protocol call. Fails with [`ChromeError::Config`] when
    /// chromiumoxide rejects the configuration.
    pub(super) fn build_config(&self, profile: &Path) -> Result<BrowserConfig, ChromeError> {
        let mut builder = BrowserConfig::builder()
            .disable_default_args()
            .no_sandbox()
            .window_size(1920, 1080)
            .viewport(None)
            .launch_timeout(self.timeout)
            .request_timeout(self.timeout)
            .user_data_dir(profile);

        if let Some(ref path) = self.path {
            builder = builder.chrome_executable(path);
        }
        if self.has_window {
            builder = builder.with_head();
        }
        for switch in Self::BUILT_IN_SWITCHES {
            builder = builder.arg(*switch);
        }
        for switch in &self.extra_args {
            builder = builder.arg(switch.as_str());
        }

        builder.build().map_err(ChromeError::Config)
    }
}
