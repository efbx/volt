use std::sync::Arc;
use std::time::Duration;

use async_trait::async_trait;
use tokio::runtime::Handle;
use tokio::sync::Mutex;
use tokio::time;
use volt_browser::{Browser, Engine, Error};

use super::chrome_process::ChromeProcess;
use super::error::ChromeError;
use super::launch_options::LaunchOptions;
use super::profile::TempProfile;
use super::tab::Tab;

/// A launched Chrome as a browser of [`volt_browser`], which can be closed once.
#[derive(Debug)]
pub(super) struct LaunchedChrome {
    /// The browser's process, until the browser is closed.
    process: Mutex<Option<ChromeProcess>>,
    /// Whether the browser has a window.
    has_window: bool,
    /// The most a call to the browser waits.
    timeout: Duration,
    /// The runtime that times the calls, which may come from another executor, and quits the
    /// browser.
    runtime: Handle,
}

impl LaunchedChrome {
    /// Launches the browser described by `options` in `profile`, which goes away once the
    /// browser has quit. `runtime` times the calls to the browser and quits it.
    pub(super) async fn launch(
        options: &LaunchOptions,
        profile: TempProfile,
        runtime: Handle,
    ) -> Result<Self, ChromeError> {
        let process = ChromeProcess::launch(options, profile).await?;
        Ok(Self {
            process: Mutex::new(Some(process)),
            has_window: options.has_window,
            timeout: options.timeout,
            runtime,
        })
    }
}

#[async_trait]
impl Browser for LaunchedChrome {
    async fn open(&self) -> Result<Arc<dyn Engine>, Error> {
        let process = self.process.lock().await;
        let process = process.as_ref().ok_or(Error::Closed)?;
        let opening_with_timeout = {
            let _entered = self.runtime.enter();
            time::timeout(self.timeout, process.open_blank_page())
        };
        let page = opening_with_timeout
            .await
            .map_err(|_| Error::Timeout(self.timeout))??;
        let tab = Tab::new(page, self.has_window, self.timeout, self.runtime.clone()).await?;
        Ok(Arc::new(tab))
    }

    async fn close(&self) {
        let process = self.process.lock().await.take();
        if let Some(process) = process {
            let _ = self.runtime.spawn(process.quit_and_remove_profile()).await;
        }
    }
}

impl Drop for LaunchedChrome {
    fn drop(&mut self) {
        if let Some(process) = self.process.get_mut().take() {
            self.runtime.spawn(process.quit_and_remove_profile());
        }
    }
}
