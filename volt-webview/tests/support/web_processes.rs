//! The processes in which the webviews run the content of their pages.

use std::process::{Command, ExitStatus};

#[cfg(target_os = "windows")]
use super::powershell::PowerShell;

/// The web content processes: those of this program's webviews, except on macOS, where they are
/// the whole machine's, since the system does not tell them apart by the program they serve.
pub struct WebProcesses;

impl WebProcesses {
    /// Returns the ids of this program's children that run `WebKitGTK`'s web process.
    #[cfg(not(any(target_os = "macos", target_os = "windows")))]
    pub fn ids() -> Vec<u32> {
        let parent_id = std::process::id().to_string();
        Self::pgrep(&["-P", &parent_id, "-f", "WebKitWebProcess"])
    }

    /// Returns the ids of the web content processes of the machine's `WKWebView`s.
    #[cfg(target_os = "macos")]
    pub fn ids() -> Vec<u32> {
        Self::pgrep(&["-f", "com.apple.WebKit.WebContent"])
    }

    /// Returns the ids of the renderers of the `WebView2` browser processes that are this
    /// program's children. The script takes the id of this program as `$parentId`.
    #[cfg(target_os = "windows")]
    pub fn ids() -> Vec<u32> {
        let parent_id = std::process::id();
        let script = include_str!("scripts/list_web_processes.ps1");
        Self::read_ids(&PowerShell::run(&format!(
            "$parentId = {parent_id}\n{script}"
        )))
    }

    /// Kills process `id`, which ends at once, as in a crash.
    pub fn kill(id: u32) -> ExitStatus {
        let mut command = if cfg!(target_os = "windows") {
            let mut taskkill = Command::new("taskkill");
            taskkill.args(["/F", "/PID"]);
            taskkill
        } else {
            let mut kill = Command::new("kill");
            kill.arg("-9");
            kill
        };
        command.arg(id.to_string()).output().unwrap().status
    }

    /// Returns the ids of the processes `pgrep` finds with `arguments`.
    #[cfg(not(target_os = "windows"))]
    fn pgrep(arguments: &[&str]) -> Vec<u32> {
        let found = Command::new("pgrep")
            .args(arguments)
            .output()
            .expect("pgrep is installed");
        Self::read_ids(&String::from_utf8_lossy(&found.stdout))
    }

    /// Reads the process ids `listed` holds, one to a line.
    fn read_ids(listed: &str) -> Vec<u32> {
        listed
            .lines()
            .filter_map(|line| line.trim().parse().ok())
            .collect()
    }
}
