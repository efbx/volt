use chromiumoxide::error::CdpError;
use volt_browser::Error;

/// A failure to configure, launch or drive the browser, which a caller gets as the
/// [`volt_browser::Error`] it turns into.
#[derive(Debug, thiserror::Error)]
pub(super) enum ChromeError {
    /// The launch configuration could not be built, for example when no Chrome binary
    /// is found.
    #[error("browser config: {0}")]
    Config(String),
    /// Launching the browser or a `DevTools` protocol call failed.
    #[error("{0}")]
    Cdp(#[from] CdpError),
}

impl From<ChromeError> for Error {
    fn from(error: ChromeError) -> Self {
        match error {
            ChromeError::Cdp(CdpError::ChannelSendError(_)) => Self::Closed,
            ChromeError::Cdp(CdpError::JavascriptException(details)) => Self::Script(
                details
                    .exception
                    .and_then(|exception| exception.description)
                    .unwrap_or(details.text),
            ),
            error @ (ChromeError::Config(_) | ChromeError::Cdp(_)) => Self::Engine(Box::new(error)),
        }
    }
}

#[cfg(test)]
mod tests {
    use chromiumoxide::error::CdpError;
    use futures::channel::oneshot::Canceled;
    use volt_browser::Error;

    use super::ChromeError;

    #[test]
    fn a_page_whose_channel_is_gone_is_closed() {
        assert!(matches!(
            Error::from(ChromeError::Cdp(CdpError::from(Canceled))),
            Error::Closed
        ));
    }

    #[test]
    fn a_configuration_that_cannot_be_built_is_the_engines_failure() {
        let config = Error::from(ChromeError::Config("no binary".to_owned()));
        assert!(matches!(
            config,
            Error::Engine(cause) if cause.to_string() == "browser config: no binary"
        ));
    }
}
