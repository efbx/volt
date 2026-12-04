//! Pages in shown windows on a Mac.

use std::fmt::{self, Write};
use std::time::Duration;

use volt_browser::{Error, Page, Settings};
use volt_webview::Webview;

/// A page that fills its window and titles itself `clicked` when clicked.
const CLICKABLE_PAGE: &str =
    r#"<body style="margin: 0; height: 100vh" onclick="document.title = 'clicked'">"#;
/// The function that tells whether the clickable page was clicked.
const IS_CLICKED_SCRIPT: &str = "function () { return document.title === 'clicked'; }";
/// The most a job with a shown page takes.
const JOB_TIMEOUT: Duration = Duration::from_secs(30);

/// A page in a shown window, in a session of its own.
pub struct ShownPage;

impl ShownPage {
    /// Shows the page `html` and hands it to `job`.
    pub async fn run_job<T, F, Fut>(html: &str, job: F) -> Result<T, Error>
    where
        F: FnOnce(Page) -> Fut,
        Fut: Future<Output = Result<T, Error>>,
    {
        let settings = Settings {
            visible: true,
            timeout: JOB_TIMEOUT,
            ..Settings::default()
        };
        let session = Webview.launch(settings).await?;
        session
            .run(|page| async move {
                page.goto(&DataUrl(html).to_string()).await?;
                job(page).await
            })
            .await
    }

    /// Shows the clickable page, has `click` click in it, and gives whether the page took the
    /// click. It did not when `click` gives false, which means that it could not click in the
    /// page's window. A click that was made and that the page missed is an error.
    pub async fn show_and_click<F, Fut>(click: F) -> Result<bool, Error>
    where
        F: FnOnce(Page) -> Fut,
        Fut: Future<Output = bool>,
    {
        Self::run_job(CLICKABLE_PAGE, |page| async move {
            let could_click = click(page.clone()).await;
            if could_click {
                page.wait_until(IS_CLICKED_SCRIPT, &()).await?;
            }
            Ok(could_click)
        })
        .await
    }
}

/// The data URL of an HTML page. Everything in the page but letters and digits is escaped, since
/// macOS rewrites a URL with characters RFC 3986 does not allow.
struct DataUrl<'a>(&'a str);

impl fmt::Display for DataUrl<'_> {
    fn fmt(&self, formatter: &mut fmt::Formatter<'_>) -> fmt::Result {
        formatter.write_str("data:text/html,")?;
        for byte in self.0.bytes() {
            if byte.is_ascii_alphanumeric() {
                formatter.write_char(char::from(byte))?;
            } else {
                write!(formatter, "%{byte:02X}")?;
            }
        }
        Ok(())
    }
}
