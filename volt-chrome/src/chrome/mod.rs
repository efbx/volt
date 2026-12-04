#[cfg(test)]
mod tests;

use std::path::PathBuf;

use tokio::runtime::Handle;
use volt_browser::{Error, Session, Settings};

use super::launch_options::LaunchOptions;
use super::launched_chrome::LaunchedChrome;
use super::profile::TempProfile;

/// Chrome as a browser for the commands of [`volt_browser`]: launch it and get a
/// [`volt_browser::Session`], whose pages take every selector, action and storage command.
///
/// The browser launches without the switches that announce automation, in a temporary profile
/// that goes away with it. [`Settings::visible`] decides between a window and none, and
/// [`Settings::user_agent`] overrides the user agent. [`Settings::timeout`] is the most the
/// launch, a load and every other call wait; a call that runs out of it fails with
/// [`volt_browser::Error::Timeout`], also on a page too busy to answer. A page whose load ran out
/// may hold back its next load for up to 30 seconds, chromiumoxide's own limit. A page's dialogs
/// are dismissed at once, and a page that asks before it is left is left.
///
/// Every failure is a [`volt_browser::Error`]. A failure only Chrome can have is
/// [`volt_browser::Error::Engine`], with the reason as its message: no binary found, a launch that
/// runs out of time, a `DevTools` protocol call Chrome refuses. Once the Chrome process has died,
/// every call fails with [`volt_browser::Error::Closed`].
#[derive(Clone, Debug, Default)]
pub struct Chrome {
    /// The Chrome or Chromium binary to run, or `None` to let chromiumoxide find one.
    pub path: Option<PathBuf>,
    /// Further command-line switches, without the leading `--`, added after the built-in ones.
    pub extra_args: Vec<String>,
}

impl Chrome {
    /// Launches Chrome as `settings` say and returns the session over it. It must be awaited
    /// inside a Tokio runtime with timers.
    ///
    /// # Errors
    ///
    /// Outside a Tokio runtime it fails with [`volt_browser::Error::NoRuntime`]. A browser that
    /// cannot be configured, or that has not started within [`Settings::timeout`], fails with
    /// [`volt_browser::Error::Engine`].
    pub async fn launch(self, settings: Settings) -> Result<Session, Error> {
        let runtime = Handle::try_current().map_err(|_| Error::NoRuntime)?;
        self.launch_with_profile(TempProfile::create(), runtime, settings)
            .await
    }

    /// Launches Chrome with `profile` as `settings` say and returns the session over it, which
    /// removes the profile once the browser has quit.
    async fn launch_with_profile(
        self,
        profile: TempProfile,
        runtime: Handle,
        settings: Settings,
    ) -> Result<Session, Error> {
        let options = self.launch_options(&settings);
        let browser = LaunchedChrome::launch(&options, profile, runtime).await?;
        Session::new(browser, settings)
    }

    /// Returns the launch options `settings` ask for.
    fn launch_options(self, settings: &Settings) -> LaunchOptions {
        let mut extra_args = self.extra_args;
        if let Some(user_agent) = &settings.user_agent {
            extra_args.push(format!("user-agent={user_agent}"));
        }
        LaunchOptions {
            path: self.path,
            timeout: settings.timeout,
            has_window: settings.visible,
            extra_args,
        }
    }
}
