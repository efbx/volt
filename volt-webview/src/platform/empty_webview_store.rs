/// A session's webview store on a platform whose pages share none, which holds nothing. On macOS
/// every page opens in an incognito store of its own.
pub(crate) struct WebviewStore;

impl WebviewStore {
    /// Returns the empty store.
    pub(crate) fn new() -> Self {
        Self
    }
}
