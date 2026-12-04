//! The screen of a machine with Linux or a BSD, and the windows on it.

use std::env;
use std::fs::File;
use std::future;
use std::process::Command;
use std::sync::mpsc;
use std::time::Duration;

use gtk::glib::MainContext;
use gtk::prelude::{Cast, GtkWindowExt, ObjectExt, WidgetExt};
use gtk::{OffscreenWindow, Widget, Window};
use tokio::time;

use super::polling::Polling;

/// How long a window that has just come to a Wayland compositor's screen is left alone before the
/// pointer goes to it.
const WAIT_BEFORE_CLICK: Duration = Duration::from_millis(500);

/// The screen, whose pointer and keyboard `xdotool` moves as a person's hands would. `xdotool`
/// moves those of an X display. Under Wayland a test therefore needs a compositor that shows its
/// screen as a window of an X display, as sway does when it is started in one. Such a compositor
/// passes the pointer and the keyboard on to its own windows.
pub struct Screen;

impl Screen {
    /// The most a test waits for a window to come to the screen.
    const WINDOW_TIMEOUT: Duration = Duration::from_secs(10);

    /// Whether a page's window is on the screen.
    pub fn shows_page_window() -> bool {
        GtkWindows::shown_count() > 0
    }

    /// Clicks in the shown window of a page once it is on the screen, and panics when it never is.
    /// On an X display the pointer goes to the window by its id. A Wayland compositor's screen has
    /// no such ids for `xdotool`, so there the pointer goes to a spot on that screen, which the
    /// window fills under sway.
    pub async fn click_page_window() {
        if Self::is_on_wayland() {
            let is_shown = Polling::wait_until(Self::WINDOW_TIMEOUT, || {
                future::ready(Self::shows_page_window())
            });
            assert!(is_shown.await, "no window of a page is shown");
            time::sleep(WAIT_BEFORE_CLICK).await;
            Self::xdotool(&["mousemove", "500", "400", "click", "1"]);
        } else {
            let window = Self::page_window_id().await;
            Self::xdotool(&["mousemove", "--window", &window, "640", "400", "click", "1"]);
        }
    }

    /// Types `abc` into the shown window of a page. On an X display the window is given the
    /// keyboard first; a Wayland compositor has given it to the window it showed last.
    pub async fn type_abc() {
        if !Self::is_on_wayland() {
            let window = Self::page_window_id().await;
            Self::xdotool(&["windowfocus", "--sync", &window]);
        }
        Self::xdotool(&["type", "abc"]);
    }

    /// Asks the shown windows of this program to close, as the close button of their frames does.
    pub fn close_page_window() {
        MainContext::default().invoke(|| {
            Window::list_toplevels()
                .iter()
                .filter(|window| GtkWindows::is_shown(window))
                .filter_map(|window| window.downcast_ref::<Window>())
                .for_each(GtkWindowExt::close);
        });
    }

    /// Whether the screen is a Wayland compositor's.
    fn is_on_wayland() -> bool {
        env::var_os("WAYLAND_DISPLAY").is_some()
    }

    /// Returns the X display's id for the shown window of a page, once it is there.
    async fn page_window_id() -> String {
        let mut id = None;
        Polling::wait_until(Self::WINDOW_TIMEOUT, || {
            id = Self::find_page_window();
            future::ready(id.is_some())
        })
        .await;
        id.expect("a shown window of a page came to the display")
    }

    /// Returns the X display's id for the shown window of a page, if there is one.
    fn find_page_window() -> Option<String> {
        let found = Command::new("xdotool")
            .args(["search", "--onlyvisible", "--name", "volt-webview"])
            .output()
            .expect("xdotool is installed");
        let ids = String::from_utf8_lossy(&found.stdout);
        ids.lines().last().map(str::to_owned)
    }

    /// Has `xdotool` do what `steps` say.
    fn xdotool(steps: &[&str]) {
        let done = Command::new("xdotool")
            .args(steps)
            .status()
            .expect("xdotool is installed");
        assert!(done.success(), "xdotool {steps:?}: {done}");
    }
}

/// A lock on the screen, which one test process holds at a time. A test that shows a window holds
/// it for as long as it runs: the windows of two such tests would cover each other, and they share
/// the one pointer.
pub struct ScreenLock {
    /// The locked file, whose lock ends when it is closed.
    _file: File,
}

impl ScreenLock {
    /// Waits for the lock and holds it until the returned value is dropped.
    pub fn take() -> Self {
        let file = File::create(env::temp_dir().join("volt-webview-screen")).unwrap();
        file.lock().unwrap();
        Self { _file: file }
    }
}

/// The windows GTK has in this process.
pub struct GtkWindows;

impl GtkWindows {
    /// Returns how many windows there are, shown or not.
    pub fn count() -> usize {
        Self::count_where(|_| true)
    }

    /// Returns how many windows are on the screen: the visible ones but for the offscreen ones
    /// that hold hidden pages.
    pub fn shown_count() -> usize {
        Self::count_where(Self::is_shown)
    }

    /// Returns how many windows `condition` is true of, counted on the thread that runs GTK.
    fn count_where(condition: fn(&Widget) -> bool) -> usize {
        let (count_sender, count) = mpsc::channel();
        MainContext::default().invoke(move || {
            let windows = Window::list_toplevels();
            let _ = count_sender.send(windows.iter().filter(|window| condition(window)).count());
        });
        count.recv().unwrap()
    }

    /// Whether `window` is on the screen.
    fn is_shown(window: &Widget) -> bool {
        window.is_visible() && !window.is::<OffscreenWindow>()
    }
}
