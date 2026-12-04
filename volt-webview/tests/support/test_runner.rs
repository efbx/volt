//! Runs the tests of a program that has a `main` of its own, and prints their outcomes as libtest
//! would. Every such test opens webview windows, so they run only when the command line asks for
//! them with `--ignored` or `--include-ignored`, as libtest runs ignored tests.

use std::env;
use std::pin::Pin;
use std::process;

/// What a test does, as a future its program awaits.
pub type TestFuture = Pin<Box<dyn Future<Output = ()> + Send>>;

/// A test of a program, as [`test_table!`] lists it.
pub struct Test {
    /// The name of the function that is the test.
    pub name: &'static str,
    /// Whether this machine may run the test.
    pub may_run: fn() -> bool,
    /// Starts the test; a test that another system has is listed without this.
    pub start: Option<fn() -> TestFuture>,
}

/// Lists functions of a type as tests, in the order they run. A function marked with `#[cfg]` is
/// listed on every system and runs where the attribute holds. One followed by `if` and a condition
/// runs only on a machine where the condition is true. A test that puts a window on the screen has
/// `shown` in its name, by which CI picks the tests that need a screen.
macro_rules! test_table {
    ($tests:ident: $($(#[cfg($system:meta)])? $name:ident $(if $condition:expr)?),+ $(,)?) => {
        &[$(
            $crate::support::test_runner::Test {
                name: stringify!($name),
                may_run: || true $(&& $condition)?,
                $(#[cfg($system)])?
                start: Some(|| Box::pin($tests::$name())),
                $(
                    #[cfg(not($system))]
                    start: None,
                )?
            },
        )+]
    };
}

pub(crate) use test_table;

/// Runs the tests the command line picks.
pub struct TestRunner {
    /// Whether the command line asks for ignored tests, which every test here is.
    pub runs_ignored: bool,
    /// The texts of which a test's name must contain one to run, when any is given.
    filters: Vec<String>,
    /// The texts whose tests are left out.
    skipped: Vec<String>,
}

impl TestRunner {
    /// Reads the command line as libtest does, for the flags this runner knows: names run only the
    /// tests whose names contain one of them, and `--skip NAME` leaves out those whose names
    /// contain that one. The value of a flag that has no meaning here is left out with it.
    pub fn from_args() -> Self {
        let mut runner = Self {
            runs_ignored: false,
            filters: Vec::new(),
            skipped: Vec::new(),
        };
        let mut args = env::args().skip(1);
        while let Some(arg) = args.next() {
            match arg.as_str() {
                "--ignored" | "--include-ignored" => runner.runs_ignored = true,
                "--skip" => runner.skipped.extend(args.next()),
                "--test-threads" | "--color" | "--format" | "--logfile" | "--shuffle-seed"
                | "-Z" => {
                    drop(args.next());
                }
                flag if flag.starts_with('-') => {}
                _ => runner.filters.push(arg),
            }
        }
        runner
    }

    /// Lists `tests` as ignored, as libtest does for ignored tests nobody asked for.
    pub fn list_as_ignored<'a>(tests: impl Iterator<Item = &'a Test> + Clone) {
        let count = tests.clone().count();
        println!("\nrunning {count} tests");
        for test in tests {
            println!("test {} ... ignored, opens webview windows", test.name);
        }
        println!("\ntest result: ok. 0 passed; 0 failed; {count} ignored\n");
    }

    /// Runs the tests of `tests` the command line picks, each with `run_test`, which gives whether
    /// the test passed. Prints their outcomes and returns how many failed.
    pub fn run<'a>(
        &self,
        tests: impl IntoIterator<Item = &'a Test>,
        run_test: impl Fn(TestFuture) -> bool,
    ) -> usize {
        let mut failures = 0;
        for test in tests.into_iter().filter(|test| self.selects(test.name)) {
            let start = test.start.filter(|_| (test.may_run)());
            let outcome = start.map(|start| run_test(start()));
            println!("test {} ... {}", test.name, Self::outcome_words(outcome));
            failures += usize::from(outcome == Some(false));
        }
        failures
    }

    /// Prints how the run went and ends the process.
    pub fn finish(failures: usize) -> ! {
        let all_passed = failures == 0;
        println!(
            "\ntest result: {}. {failures} failed\n",
            Self::outcome_words(Some(all_passed))
        );
        process::exit(i32::from(!all_passed));
    }

    /// Whether a test may take over the screen of this machine or kill other programs' processes.
    /// It may anywhere but on a Mac that is no GitHub runner, where a person may sit.
    pub fn may_disturb_this_machine() -> bool {
        !cfg!(target_os = "macos") || env::var_os("GITHUB_ACTIONS").is_some()
    }

    /// Whether the command line picks test `name`.
    fn selects(&self, name: &str) -> bool {
        let contains_text = |text: &String| name.contains(text.as_str());
        (self.filters.is_empty() || self.filters.iter().any(contains_text))
            && !self.skipped.iter().any(contains_text)
    }

    /// Returns libtest's words for `outcome`: whether a test passed, or none when it did not run.
    fn outcome_words(outcome: Option<bool>) -> &'static str {
        match outcome {
            Some(true) => "ok",
            Some(false) => "FAILED",
            None => "ignored, not for this machine",
        }
    }
}
