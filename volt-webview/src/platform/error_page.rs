use volt_browser::Cause;

use crate::WebviewError;
use crate::wrapped_expression::WrappedExpression;

/// What a load that ended on the error page failed for when the page names no error code.
const ERROR_PAGE_WITHOUT_CODE: &str = "the webview showed its error page";

/// The page `WebView2` shows in place of one it could not load. That load ends as a finished one,
/// so only the page it ended on tells that it failed.
pub(crate) struct ErrorPage;

impl ErrorPage {
    /// The JavaScript that gives the error code of the error page, empty when the page names
    /// none, and `null` on any other page.
    pub(crate) const ERROR_CODE_SCRIPT: &str = include_str!("error_page.js");

    /// Fails when the load ended on the error page, as `json` tells, which the webview handed back
    /// for [`ErrorPage::ERROR_CODE_SCRIPT`]. The reason is the page's error code, or a fixed text
    /// when it names none.
    pub(crate) fn check_error_code(json: &str) -> Result<(), WebviewError> {
        match WrappedExpression::parse_string(json)? {
            None => Ok(()),
            Some(code) if code.is_empty() => Err(WebviewError::LoadFailed(Cause::from(
                ERROR_PAGE_WITHOUT_CODE,
            ))),
            Some(code) => Err(WebviewError::LoadFailed(Cause::from(code))),
        }
    }
}

#[cfg(test)]
mod tests {
    use super::ErrorPage;
    use crate::WebviewError;

    #[test]
    fn a_load_that_ended_on_another_page_is_fine() {
        assert!(ErrorPage::check_error_code("null").is_ok());
    }

    #[test]
    fn a_load_that_ended_on_the_error_page_failed_for_the_code_it_names() {
        assert!(matches!(
            ErrorPage::check_error_code(r#""ERR_CONNECTION_REFUSED""#),
            Err(WebviewError::LoadFailed(code)) if code.to_string() == "ERR_CONNECTION_REFUSED"
        ));
    }

    #[test]
    fn an_error_page_that_names_no_code_still_fails_the_load() {
        assert!(matches!(
            ErrorPage::check_error_code(r#""""#),
            Err(WebviewError::LoadFailed(reason)) if reason.to_string() == "the webview showed its error page"
        ));
    }
}
