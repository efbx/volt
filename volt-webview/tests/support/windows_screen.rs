//! The screen of a Windows machine.

use std::process;

use tokio::task;

use super::powershell::PowerShell;

/// The screen, looked at and used as a person would, through PowerShell.
pub struct Screen;

impl Screen {
    /// Whether a window of this program is on the screen.
    pub fn shows_page_window() -> bool {
        Self::is_true(&format!(
            "(Get-Process -Id {}).MainWindowHandle -ne 0",
            process::id()
        ))
    }

    /// Asks this program's window to close, as the close button of its frame does.
    pub fn close_page_window() {
        PowerShell::run(&format!(
            "(Get-Process -Id {}).CloseMainWindow()",
            process::id()
        ));
    }

    /// Clicks in the middle of this program's window. First asks the system to bring the window to
    /// the front, waits until it is there, and pauses for a moment. Panics when the window has not
    /// come to the front after about ten seconds.
    pub async fn click_page_window() {
        let clicked = task::spawn_blocking(|| {
            Self::is_true(&format!(
                "Add-Type '{}'; [PageWindow]::Click({})",
                include_str!("scripts/click_page_window.cs"),
                process::id()
            ))
        });
        assert!(
            clicked.await.unwrap(),
            "the page's window did not come to the front"
        );
    }

    /// Types `abc` into whatever has the keyboard.
    pub async fn type_abc() {
        task::spawn_blocking(|| PowerShell::run(include_str!("scripts/type_abc.ps1")))
            .await
            .unwrap();
    }

    /// Whether `expression` is true to PowerShell.
    fn is_true(expression: &str) -> bool {
        PowerShell::run(expression) == "True"
    }
}
