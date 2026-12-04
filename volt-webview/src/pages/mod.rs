mod awaited_load;
#[cfg(test)]
mod tests;

use std::cell::RefCell;
use std::collections::HashMap;
use std::rc::Rc;

use tokio::sync::oneshot::Sender;
use url::Url;
use volt_browser::Cookie;

use crate::WebviewError;
use crate::panic::Panic;
use crate::platform::{LoadEvent, PageSettings, WebviewStore, WebviewWindow};
use awaited_load::{AwaitedLoad, GotoTarget};

/// Where the answer to one call goes.
pub(crate) type AnswerSender<T> = Sender<Result<T, WebviewError>>;

/// A session's pages by id, on the one thread that may touch their windows. Webview calls can
/// run that thread's event loop while they wait, so load events reach a page while a call on it
/// still runs: no borrow lasts across a webview call, and a page in use outlives its removal.
pub(crate) struct Pages {
    /// The open pages by id, or `None` once the session is closed; dropped before `store`.
    by_id: RefCell<Option<HashMap<u64, Rc<OpenPage>>>>,
    /// The webview store the session's pages share, where the platform has one.
    store: WebviewStore,
    /// How new pages open.
    settings: PageSettings,
}

impl Pages {
    /// Returns a session's pages, none open yet, which open as `settings` say.
    pub(crate) fn new(settings: PageSettings) -> Self {
        Self {
            by_id: RefCell::new(Some(HashMap::new())),
            store: WebviewStore::new(),
            settings,
        }
    }

    /// Opens page `id` on `about:blank` and answers once that load has finished; a closed session
    /// opens no window.
    pub(crate) fn open(&self, id: u64, answer_sender: AnswerSender<()>) {
        if self.by_id.borrow().is_none() {
            return Self::answer_closed(answer_sender);
        }
        let load = SharedAwaitedLoad::new(AwaitedLoad::NewPage(answer_sender));
        match WebviewWindow::open(&self.store, &self.settings, load.listener()) {
            Ok(window) => self.insert(id, OpenPage { window, load }),
            Err(error) => load.fail(error),
        }
    }

    /// Starts loading `url` in page `id` and answers once that load has ended; the goto still
    /// waiting there fails with [`WebviewError::Replaced`].
    pub(crate) fn goto(&self, id: u64, url: &str, answer_sender: AnswerSender<()>) {
        match self.page(id) {
            Some(page) => page.goto(url, answer_sender),
            None => Self::answer_closed(answer_sender),
        }
    }

    /// Ends the goto page `id` still waits for when its webview has no load under way and none
    /// has started for that goto: the webview gave the load up, which `WKWebView` does not
    /// report.
    #[cfg(any(test, target_os = "macos"))]
    pub(crate) fn end_given_up_load(&self, id: u64) {
        if let Some(page) = self.page(id)
            && !page.window.is_loading()
        {
            page.load.apply_event(LoadEvent::GivenUp);
        }
    }

    /// Runs `script` in page `id` and answers with its value as JSON text, which is empty or
    /// `null` for a script that gives none.
    pub(crate) fn evaluate(&self, id: u64, script: &str, answer_sender: AnswerSender<String>) {
        match self.page(id) {
            Some(page) => page.window.evaluate(script, move |json| {
                let _ = answer_sender.send(json);
            }),
            None => Self::answer_closed(answer_sender),
        }
    }

    /// Reads the cookies page `id`'s cookie store sends to `url` and answers with them.
    pub(crate) fn cookies(&self, id: u64, url: &Url, answer_sender: AnswerSender<Vec<Cookie>>) {
        match self.page(id) {
            Some(page) => page.window.cookies(url, move |cookies| {
                let _ = answer_sender.send(cookies);
            }),
            None => Self::answer_closed(answer_sender),
        }
    }

    /// Adds `cookie` to page `id`'s cookie store and answers once it is there.
    pub(crate) fn set_cookie(&self, id: u64, cookie: &Cookie, answer_sender: AnswerSender<()>) {
        match self.page(id) {
            Some(page) => page.window.set_cookie(cookie, move |stored| {
                let _ = answer_sender.send(stored);
            }),
            None => Self::answer_closed(answer_sender),
        }
    }

    /// Removes `cookie` from page `id`'s cookie store and answers once it is gone.
    pub(crate) fn delete_cookie(&self, id: u64, cookie: &Cookie, answer_sender: AnswerSender<()>) {
        match self.page(id) {
            Some(page) => page.window.delete_cookie(cookie, move |removed| {
                let _ = answer_sender.send(removed);
            }),
            None => Self::answer_closed(answer_sender),
        }
    }

    /// Shows page `id`'s window in front with the keyboard focus, or hides it.
    pub(crate) fn set_visible(&self, id: u64, visible: bool) -> Result<(), WebviewError> {
        let page = self.page(id).ok_or(WebviewError::Closed)?;
        page.window.set_visible(visible);
        Ok(())
    }

    /// Closes page `id`, whose window goes once no running call uses it; the load its caller
    /// waits for fails with [`WebviewError::Closed`].
    pub(crate) fn close(&self, id: u64) -> Result<(), WebviewError> {
        let page = self
            .by_id
            .borrow_mut()
            .as_mut()
            .and_then(|pages| pages.remove(&id))
            .ok_or(WebviewError::Closed)?;
        page.load.fail(WebviewError::Closed);
        Ok(())
    }

    /// Closes every page and refuses new ones; the loads their callers wait for fail with
    /// [`WebviewError::Closed`].
    pub(crate) fn close_all(&self) {
        let pages = self.by_id.borrow_mut().take();
        for page in pages.into_iter().flat_map(HashMap::into_values) {
            page.load.fail(WebviewError::Closed);
        }
    }

    /// Adds `page` as page `id`, or closes it when the session closed while it opened.
    fn insert(&self, id: u64, page: OpenPage) {
        let page_to_close = match self.by_id.borrow_mut().as_mut() {
            Some(pages) => pages.insert(id, Rc::new(page)),
            None => Some(Rc::new(page)),
        };
        if let Some(page) = page_to_close {
            page.load.fail(WebviewError::Closed);
        }
    }

    /// Returns page `id`, shared, so that it outlives its removal by a call that runs while it is
    /// in use.
    fn page(&self, id: u64) -> Option<Rc<OpenPage>> {
        self.by_id.borrow().as_ref()?.get(&id).map(Rc::clone)
    }

    /// Answers a call on a page that does not exist, or no longer does.
    fn answer_closed<T>(answer_sender: AnswerSender<T>) {
        let _ = answer_sender.send(Err(WebviewError::Closed));
    }
}

impl Drop for Pages {
    fn drop(&mut self) {
        let pages = self.by_id.get_mut().take();
        Panic::catch(|| drop(pages));
    }
}

/// One open page: the window with its webview, and the load its caller waits for.
struct OpenPage {
    /// The window and the webview in it.
    window: WebviewWindow,
    /// The load its caller waits for, shared with the webview's load events.
    load: SharedAwaitedLoad,
}

impl OpenPage {
    /// Starts loading `url` and answers once that load has ended; the goto it replaces fails with
    /// [`WebviewError::Replaced`].
    fn goto(&self, url: &str, answer_sender: AnswerSender<()>) {
        self.load.begin_goto(answer_sender, GotoTarget::of(url));
        self.window.start_load(url, |error| self.load.fail(error));
    }
}

/// The load a page's caller waits for, shared by the page and its webview's load events.
#[derive(Clone)]
struct SharedAwaitedLoad(Rc<RefCell<AwaitedLoad<AnswerSender<()>>>>);

impl SharedAwaitedLoad {
    /// Returns a load that starts as `awaited`.
    fn new(awaited: AwaitedLoad<AnswerSender<()>>) -> Self {
        Self(Rc::new(RefCell::new(awaited)))
    }

    /// Returns the handler for the webview's load events, which answers the caller whose load
    /// ended.
    fn listener(&self) -> impl Fn(LoadEvent) + Clone + 'static {
        let load = self.clone();
        move |event| load.apply_event(event)
    }

    /// Applies `event`, answering the caller whose load it ends.
    fn apply_event(&self, event: LoadEvent) {
        let ended = self.0.borrow_mut().apply_event(event);
        if let Some((answer_sender, end)) = ended {
            let _ = answer_sender.send(end.outcome());
        }
    }

    /// Waits for the load a goto to `target` starts next, failing the goto it replaces with
    /// [`WebviewError::Replaced`].
    fn begin_goto(&self, answer_sender: AnswerSender<()>, target: GotoTarget) {
        let replaced = self.0.borrow_mut().begin_goto(answer_sender, target);
        if let Some(replaced) = replaced {
            let _ = replaced.send(Err(WebviewError::Replaced));
        }
    }

    /// Fails the caller still waiting with `error`.
    fn fail(&self, error: WebviewError) {
        let pending = self.0.borrow_mut().abandon();
        if let Some(answer_sender) = pending {
            let _ = answer_sender.send(Err(error));
        }
    }
}
