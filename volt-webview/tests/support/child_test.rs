//! Tests that run in processes of their own.

use std::env;
use std::process::Command;

/// A test that another test runs in a process of its own.
pub struct ChildTest;

impl ChildTest {
    /// The environment variable that marks a process as one started for a child test.
    const MARKER_VARIABLE: &str = "VOLT_WEBVIEW_CHILD_TEST";

    /// Whether this process was started for a child test.
    pub fn is_this_process() -> bool {
        env::var_os(Self::MARKER_VARIABLE).is_some()
    }

    /// Runs child test `name` of this binary in a process of its own and checks that it exists and
    /// passes. The process has this one's environment, but for the variables `changes` names: one
    /// with a value is set to it, one without is removed.
    #[track_caller]
    pub fn run(name: &str, changes: &[(&str, Option<&str>)]) {
        let program = env::current_exe().unwrap();
        let listed = Command::new(&program)
            .args(["--list", "--ignored", "--exact", name])
            .output()
            .unwrap();
        assert!(
            listed.stdout.starts_with(name.as_bytes()),
            "no child test is named {name}"
        );
        let mut command = Command::new(program);
        command
            .args(["--ignored", "--exact", name, "--nocapture"])
            .env(Self::MARKER_VARIABLE, "1");
        for (variable, value) in changes {
            match value {
                Some(value) => command.env(variable, value),
                None => command.env_remove(variable),
            };
        }
        let status = command.status().unwrap();
        assert!(status.success(), "{status}");
    }
}
