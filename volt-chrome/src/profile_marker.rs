use std::path::PathBuf;

use super::profile::TempProfile;

/// A file in a profile's directory, by which a test sees whether the directory was removed.
pub(super) struct ProfileMarker;

impl ProfileMarker {
    /// Creates the file in `profile`'s directory and returns its path. The file is gone only once
    /// that very directory was removed, whatever has the directory's name by then.
    pub(super) fn create(profile: &TempProfile) -> PathBuf {
        let marker = profile.path().join("marker");
        std::fs::write(&marker, "").unwrap();
        marker
    }
}
