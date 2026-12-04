//! The page most tests load.

use volt_browser::{Error, Settings};
use volt_webview::Webview;

/// The URL of a page titled `volt`.
pub const TITLED_PAGE_URL: &str = "data:text/html,%3Ctitle%3Evolt%3C%2Ftitle%3E";

/// The page at [`TITLED_PAGE_URL`].
pub struct TitledPage;

impl TitledPage {
    /// Loads the page in a session launched from `settings` and returns its title.
    pub async fn load_and_read_title(settings: Settings) -> Result<String, Error> {
        let session = Webview.launch(settings).await?;
        session
            .run(|page| async move {
                page.goto(TITLED_PAGE_URL).await?;
                page.title().await
            })
            .await
    }
}
