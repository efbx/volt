/// How a session's pages open.
#[derive(Debug)]
pub(crate) struct PageSettings {
    /// Whether new windows are shown, in front of the program's other windows but without the
    /// keyboard focus.
    pub(crate) visible: bool,
    /// A full user agent override; `None` keeps the webview's own.
    pub(crate) user_agent: Option<String>,
}
