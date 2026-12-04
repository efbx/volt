//! The screen of a Mac.

use std::future;
use std::time::Duration;

use objc2::MainThreadMarker;
use objc2::rc::Retained;
use objc2_app_kit::{NSApplication, NSScreen, NSWindow};
use objc2_core_graphics::{CGEvent, CGEventTapLocation, CGEventType, CGMouseButton};
use objc2_foundation::{NSPoint, ns_string};

use super::macos_main_thread::MainThread;
use super::polling::Polling;

/// How many looks in a row have to find the same window in the middle of the screen before the
/// windows count as settled.
const SETTLED_LOOKS: usize = 5;
/// The keyboard's codes for the letters `a`, `b` and `c`.
const ABC_KEY_CODES: [u16; 3] = [0, 11, 8];

/// The screen, looked at and used as a person would, through the system's event stream. Only the
/// main thread may look at it and use it.
pub struct Screen;

impl Screen {
    /// The most a test waits for a window to come to the screen and to take what is done in it.
    pub const WINDOW_TIMEOUT: Duration = Duration::from_secs(15);

    /// Whether a page's window is on the screen.
    pub fn shows_page_window() -> bool {
        MainThreadMarker::new()
            .and_then(Self::page_window)
            .is_some()
    }

    /// Closes the page's window the way a person's click on its close button does.
    pub fn close_page_window() {
        let window = MainThreadMarker::new().and_then(Self::page_window);
        if let Some(window) = window {
            window.performClose(None);
        }
    }

    /// Clicks in the middle of the page's window when a click there would hit that window and no
    /// other, and gives whether it clicked.
    pub fn try_click_page_window() -> bool {
        Self::page_window_middle().map(Self::click_at).is_some()
    }

    /// Whether the program is the active one and a page's window is its key window, which is
    /// where the system sends what is typed.
    pub fn page_window_has_keyboard() -> bool {
        MainThreadMarker::new().is_some_and(|mtm| {
            NSApplication::sharedApplication(mtm).isActive()
                && Self::page_window(mtm).is_some_and(|window| window.isKeyWindow())
        })
    }

    /// Types `abc` into whatever has the keyboard.
    pub fn type_abc() {
        for key_code in ABC_KEY_CODES {
            for pressed in [true, false] {
                let event = CGEvent::new_keyboard_event(None, key_code, pressed);
                CGEvent::post(CGEventTapLocation::HIDEventTap, event.as_deref());
            }
        }
    }

    /// Returns the number of the window, of any program, in the middle of the screen.
    pub fn middle_window() -> Option<isize> {
        let mtm = MainThreadMarker::new()?;
        Some(Self::window_at(Self::middle(mtm)?, mtm))
    }

    /// Clicks in the middle of the screen.
    pub fn click_middle() {
        if let Some(middle) = MainThreadMarker::new().and_then(Self::middle) {
            Self::click_at(middle);
        }
    }

    /// Prints what the system says of the program and its windows, for a test that failed.
    pub fn print_windows() {
        let Some(mtm) = MainThreadMarker::new() else {
            return eprintln!("the test does not run on the main thread");
        };
        let app = NSApplication::sharedApplication(mtm);
        eprintln!(
            "the program: policy {:?}, active {}, window {:?} in the middle of the screen",
            app.activationPolicy(),
            app.isActive(),
            Self::middle_window()
        );
        for window in &app.windows() {
            eprintln!(
                "a window: number {}, title {}, visible {}, key {}, occlusion {:?}, frame {:?}",
                window.windowNumber(),
                window.title(),
                window.isVisible(),
                window.isKeyWindow(),
                window.occlusionState(),
                window.frame()
            );
        }
    }

    /// Waits until the same window stays in the middle of the screen, and goes on without it after
    /// [`Screen::WINDOW_TIMEOUT`]. A program that has just become the frontmost one goes on
    /// bringing its windows forward for a moment, and would cover a window shown in that moment. A
    /// window this program closed stays on the screen until its main thread's run loop has turned.
    pub async fn wait_until_windows_settle() {
        let mut last = None;
        let mut same_looks = 0;
        Polling::wait_until(Self::WINDOW_TIMEOUT, || {
            MainThread::turn_run_loop();
            let window = Self::middle_window();
            same_looks = if window == last { same_looks + 1 } else { 0 };
            last = window;
            future::ready(same_looks == SETTLED_LOOKS)
        })
        .await;
    }

    /// Returns the program's window that shows a page, if it has one on the screen.
    fn page_window(mtm: MainThreadMarker) -> Option<Retained<NSWindow>> {
        NSApplication::sharedApplication(mtm)
            .windows()
            .iter()
            .find(|window| {
                window.isVisible() && window.title().isEqualToString(ns_string!("volt-webview"))
            })
    }

    /// Returns the middle of the page's window, in the screen's coordinates, when a click there
    /// would hit that window and no other.
    fn page_window_middle() -> Option<NSPoint> {
        let mtm = MainThreadMarker::new()?;
        let window = Self::page_window(mtm)?;
        let frame = window.frame();
        let middle = NSPoint::new(
            frame.origin.x + frame.size.width / 2.0,
            frame.origin.y + frame.size.height / 2.0,
        );
        (Self::window_at(middle, mtm) == window.windowNumber()).then_some(middle)
    }

    /// Returns the middle of the screen, in the screen's coordinates.
    fn middle(mtm: MainThreadMarker) -> Option<NSPoint> {
        let size = NSScreen::screens(mtm).firstObject()?.frame().size;
        Some(NSPoint::new(size.width / 2.0, size.height / 2.0))
    }

    /// Returns the number of the window, of any program, that a click at `point` would hit.
    fn window_at(point: NSPoint, mtm: MainThreadMarker) -> isize {
        NSWindow::windowNumberAtPoint_belowWindowWithWindowNumber(point, 0, mtm)
    }

    /// Moves the pointer to `point`, in the screen's coordinates, and presses and lets go of the
    /// left button there.
    fn click_at(point: NSPoint) {
        let Some(mtm) = MainThreadMarker::new() else {
            return;
        };
        let Some(screen) = NSScreen::screens(mtm).firstObject() else {
            return;
        };
        let from_the_top = NSPoint::new(point.x, screen.frame().size.height - point.y);
        for kind in [
            CGEventType::MouseMoved,
            CGEventType::LeftMouseDown,
            CGEventType::LeftMouseUp,
        ] {
            let event = CGEvent::new_mouse_event(None, kind, from_the_top, CGMouseButton::Left);
            CGEvent::post(CGEventTapLocation::HIDEventTap, event.as_deref());
        }
    }
}
