//! Runs PowerShell scripts.

use std::process::Command;

/// PowerShell, which knows the machine's processes and windows and can act on them.
pub struct PowerShell;

impl PowerShell {
    /// Runs `script` and returns what it printed.
    pub fn run(script: &str) -> String {
        let output = Command::new("powershell")
            .args(["-NoProfile", "-NonInteractive", "-Command", script])
            .output()
            .expect("PowerShell runs");
        String::from_utf8_lossy(&output.stdout).trim().to_owned()
    }
}
