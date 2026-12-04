use std::time::Duration;

use chromiumoxide::browser::Browser;
use chromiumoxide::{Handler, Page};
use futures::StreamExt;
use tokio::task::JoinHandle;
use tokio::time;

use super::error::ChromeError;
use super::launch_options::LaunchOptions;
use super::profile::TempProfile;

/// The process of a running Chrome, with the task that drives its events and the profile it runs
/// in.
#[derive(Debug)]
pub(super) struct ChromeProcess {
    /// chromiumoxide's browser, which holds the process and the connection to it.
    browser: Browser,
    /// The task that drives the browser's events, stopped with the process.
    event_task: JoinHandle<()>,
    /// The process's user data directory.
    profile: TempProfile,
}

impl ChromeProcess {
    /// The most quitting waits for the browser's answer, and then for its process to end.
    const QUIT_TIMEOUT: Duration = Duration::from_secs(5);

    /// Launches the browser described by `options` with `profile` as its user data directory,
    /// and spawns the task that drives its events on the tokio runtime.
    pub(super) async fn launch(
        options: &LaunchOptions,
        profile: TempProfile,
    ) -> Result<Self, ChromeError> {
        let config = options.build_config(profile.path())?;
        let (browser, handler) = Browser::launch(config).await?;
        let event_task = tokio::spawn(Self::drive_events(handler));
        Ok(Self {
            browser,
            event_task,
            profile,
        })
    }

    /// Drives the browser's events until its connection ends or fails, as when its process
    /// dies. The handler is dropped then, which fails every call still waiting, and every later
    /// one, as made to a closed browser.
    async fn drive_events(mut handler: Handler) {
        while let Some(Ok(())) = handler.next().await {}
    }

    /// Opens a new tab on `about:blank` and returns its chromiumoxide page.
    pub(super) async fn open_blank_page(&self) -> Result<Page, ChromeError> {
        Ok(self.browser.new_page("about:blank").await?)
    }

    /// Quits the browser and removes its profile, which waits until the process has ended, so
    /// that nothing writes to the profile any more.
    pub(super) async fn quit_and_remove_profile(mut self) {
        self.quit().await;
        self.profile.remove().await;
    }

    /// Asks the browser to quit and waits, a few seconds at most, until its process has ended. A
    /// browser not known to have ended by then is killed. Then stops the event task.
    async fn quit(&mut self) {
        let _ = time::timeout(Self::QUIT_TIMEOUT, self.browser.close()).await;
        let ended = time::timeout(Self::QUIT_TIMEOUT, self.browser.wait()).await;
        if !matches!(ended, Ok(Ok(_))) {
            let _ = self.browser.kill().await;
        }
        self.event_task.abort();
        let _ = (&mut self.event_task).await;
    }
}

impl Drop for ChromeProcess {
    fn drop(&mut self) {
        self.event_task.abort();
    }
}
