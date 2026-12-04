use std::io::ErrorKind;
use std::path::{Path, PathBuf};
use std::time::{Duration, SystemTime, UNIX_EPOCH};

use tokio::time;

/// A fresh user data directory under the system temp directory, removed on drop.
#[derive(Debug)]
pub(super) struct TempProfile {
    /// The directory.
    path: PathBuf,
    /// Whether the directory was removed. What another program then makes under its name is not
    /// this profile's to remove.
    removed: bool,
}

impl TempProfile {
    /// How often [`TempProfile::remove`] tries.
    const REMOVAL_TRIES: usize = 30;
    /// The pause between two of those tries.
    const REMOVAL_PAUSE: Duration = Duration::from_millis(100);

    /// Creates the directory. Its name ends in the current time in nanoseconds, so that this
    /// process does not use a name twice. Where the name exists, the next number is tried. Windows
    /// lets nothing be made under the name of a removed directory until the last process of its
    /// browser has let go of it. A failure to create the directory is ignored and left for the
    /// browser to report.
    pub(super) fn create() -> Self {
        let temp = std::env::temp_dir();
        let process = std::process::id();
        let mut number = SystemTime::now()
            .duration_since(UNIX_EPOCH)
            .map_or(0, |since| since.as_nanos());
        loop {
            let path = temp.join(format!("volt-chrome-{process}-{number}"));
            if Self::create_unless_taken(&path) {
                return Self {
                    path,
                    removed: false,
                };
            }
            number += 1;
        }
    }

    /// Returns the directory's path.
    pub(super) fn path(&self) -> &Path {
        &self.path
    }

    /// Removes the directory with everything in it, trying again for a few seconds where that
    /// fails: the processes of a browser that is ending can write to it a moment longer.
    pub(super) async fn remove(&mut self) {
        for _ in 0..Self::REMOVAL_TRIES {
            self.try_removing();
            if self.removed {
                return;
            }
            time::sleep(Self::REMOVAL_PAUSE).await;
        }
    }

    /// Tries once to remove the directory, unless it was removed before.
    fn try_removing(&mut self) {
        self.removed =
            self.removed || std::fs::remove_dir_all(&self.path).is_ok() || !self.path.exists();
    }

    /// Creates the directory `path` and returns whether the name was free. Another failure to
    /// create it counts as free.
    fn create_unless_taken(path: &Path) -> bool {
        !std::fs::create_dir(path).is_err_and(|error| error.kind() == ErrorKind::AlreadyExists)
    }
}

impl Drop for TempProfile {
    fn drop(&mut self) {
        self.try_removing();
    }
}

#[cfg(test)]
mod tests {
    use super::TempProfile;
    use crate::profile_marker::ProfileMarker;

    #[test]
    fn each_profile_gets_a_directory_of_its_own_until_dropped() {
        let first = TempProfile::create();
        let second = TempProfile::create();
        assert_ne!(first.path(), second.path());
        assert!(first.path().is_dir() && second.path().is_dir());
        let marker = ProfileMarker::create(&first);
        drop(first);
        assert!(!marker.exists());
    }

    #[test]
    fn a_profile_never_takes_the_name_of_one_that_is_gone() {
        let first = TempProfile::create();
        let gone = first.path().to_owned();
        drop(first);
        let later = [
            TempProfile::create(),
            TempProfile::create(),
            TempProfile::create(),
        ];
        assert!(
            later.iter().all(|profile| profile.path() != gone),
            "{gone:?}"
        );
    }

    #[tokio::test]
    async fn a_removed_profile_leaves_its_name_to_whoever_takes_it_next() {
        let path =
            std::env::temp_dir().join(format!("volt-chrome-{}-taken-again", std::process::id()));
        std::fs::create_dir(&path).unwrap();
        let mut first = TempProfile {
            path: path.clone(),
            removed: false,
        };
        first.remove().await;
        std::fs::create_dir(&path).unwrap();
        drop(first);
        assert!(path.is_dir(), "{path:?}");
        std::fs::remove_dir(&path).unwrap();
    }
}
