//! Waiting by looking again and again.

use std::time::Duration;

use tokio::time;

/// Looks, one after the other, for what takes a moment to come.
pub struct Polling;

impl Polling {
    /// The pause between two looks.
    const LOOK_PAUSE: Duration = Duration::from_millis(100);

    /// Looks until `look` gives true, for `timeout` at most, and gives whether it ever did.
    pub async fn wait_until<Look>(timeout: Duration, mut look: impl FnMut() -> Look) -> bool
    where
        Look: Future<Output = bool>,
    {
        let looks = async {
            while !look().await {
                time::sleep(Self::LOOK_PAUSE).await;
            }
        };
        time::timeout(timeout, looks).await.is_ok()
    }
}
