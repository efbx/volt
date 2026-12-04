//! Everything on Windows that needs unsafe code: a page's window, the window thread's message
//! queue, and what wakes that thread.

#![allow(unsafe_code)]

use std::error;
use std::io;
use std::num::NonZeroIsize;
use std::os::windows::io::AsRawHandle;
use std::thread::JoinHandle;

use windows::Win32::Foundation::{
    ERROR_CLASS_ALREADY_EXISTS, HANDLE, HINSTANCE, HWND, LPARAM, LRESULT, WPARAM,
};
use windows::Win32::System::LibraryLoader::GetModuleHandleW;
use windows::Win32::System::Threading::GetThreadId;
use windows::Win32::UI::WindowsAndMessaging::{
    CW_USEDEFAULT, CreateWindowExW, DefWindowProcW, DestroyWindow, DispatchMessageW, GetMessageW,
    MSG, PM_NOREMOVE, PeekMessageW, PostThreadMessageW, RegisterClassW, SW_HIDE, SW_SHOWNOACTIVATE,
    SW_SHOWNORMAL, SetForegroundWindow, ShowWindow, TranslateMessage, WINDOW_EX_STYLE, WM_APP,
    WM_CLOSE, WM_QUIT, WM_USER, WNDCLASSW, WS_OVERLAPPEDWINDOW,
};
use windows::core::PCWSTR;
use wry::raw_window_handle::{
    HandleError, HasWindowHandle, RawWindowHandle, Win32WindowHandle, WindowHandle,
};
use wry::{WebView, WebViewBuilder, WebViewExtWindows};

use super::webview_store::WebviewStore;
use crate::WebviewError;
use crate::platform::window_defaults::{WINDOW_HEIGHT, WINDOW_TITLE, WINDOW_WIDTH};

/// [`WINDOW_TITLE`] as the NUL-terminated UTF-16 text Win32 takes.
const TITLE_UTF16: &[u16; WINDOW_TITLE.len() + 1] =
    &NativeWindow::nul_terminated_utf16(WINDOW_TITLE);
/// The window class name, unique to this crate and its version, so that two versions in one
/// program each keep their own window procedure.
const CLASS_NAME: &str = concat!(env!("CARGO_PKG_NAME"), " ", env!("CARGO_PKG_VERSION"));
/// [`CLASS_NAME`] as the NUL-terminated UTF-16 text Win32 takes.
const CLASS_NAME_UTF16: &[u16; CLASS_NAME.len() + 1] =
    &NativeWindow::nul_terminated_utf16(CLASS_NAME);

/// A page's top-level Win32 window, hidden until shown and destroyed when dropped; it never leaves
/// the thread that opened it. A person's close only hides it.
#[derive(Debug)]
pub(crate) struct NativeWindow {
    /// The window.
    handle: HWND,
    /// The module that owns the window's class.
    instance: HINSTANCE,
}

impl NativeWindow {
    /// Registers the window class when no session has yet, and opens a hidden window of it.
    pub(crate) fn new() -> Result<Self, WebviewError> {
        let instance = Self::register_class().map_err(Self::webview_error)?;
        let handle = unsafe {
            CreateWindowExW(
                WINDOW_EX_STYLE::default(),
                PCWSTR(CLASS_NAME_UTF16.as_ptr()),
                PCWSTR(TITLE_UTF16.as_ptr()),
                WS_OVERLAPPEDWINDOW,
                CW_USEDEFAULT,
                CW_USEDEFAULT,
                i32::from(WINDOW_WIDTH),
                i32::from(WINDOW_HEIGHT),
                None,
                None,
                Some(instance),
                None,
            )
        }
        .map_err(Self::webview_error)?;
        Ok(Self { handle, instance })
    }

    /// Builds the webview `configure` describes into the window, with the session's data folder,
    /// and turns off its own script dialogs. wry reports no end of `WebView2`'s web content
    /// process, so `_on_crash` is never called and a crashed page's calls time out.
    pub(crate) fn build_webview(
        &self,
        store: &WebviewStore,
        _on_crash: impl Fn() + 'static,
        configure: impl FnOnce(WebViewBuilder<'_>) -> WebViewBuilder<'_>,
    ) -> Result<WebView, WebviewError> {
        let mut context = store.context.borrow_mut();
        let webview = configure(WebViewBuilder::new_with_web_context(&mut context)).build(self)?;
        Self::turn_off_dialogs(&webview)?;
        Ok(webview)
    }

    /// Starts loading `url` in `webview`. `WebView2` reads a URL the way the `url` crate writes
    /// it, and reports one it cannot parse as an error of its own.
    pub(crate) fn start_load(webview: &WebView, url: &str) -> Result<(), WebviewError> {
        Ok(webview.load_url(url)?)
    }

    /// Turns off `WebView2`'s own dialogs for `alert`, `confirm`, `prompt` and `beforeunload`,
    /// which wry leaves on and which would stop a hidden page's scripts until a person answers
    /// them; with no handler for them, `WebView2` answers each at once.
    fn turn_off_dialogs(webview: &WebView) -> Result<(), WebviewError> {
        let core = webview.webview();
        unsafe {
            let settings = core.Settings().map_err(Self::webview_error)?;
            settings
                .SetAreDefaultScriptDialogsEnabled(false)
                .map_err(Self::webview_error)
        }
    }

    /// Shows the window without activating it, so that the keyboard focus stays where it is.
    pub(crate) fn show_without_focus(&self) {
        let _ = unsafe { ShowWindow(self.handle, SW_SHOWNOACTIVATE) };
    }

    /// Shows the window, restored when minimized, and brings it to the foreground, which Windows
    /// grants only while the program is in the foreground; otherwise its taskbar button flashes.
    pub(crate) fn show_with_focus(&self) {
        unsafe {
            let _ = ShowWindow(self.handle, SW_SHOWNORMAL);
            let _ = SetForegroundWindow(self.handle);
        }
    }

    /// Hides the window.
    pub(crate) fn hide(&self) {
        let _ = unsafe { ShowWindow(self.handle, SW_HIDE) };
    }

    /// Registers the window class, or finds it registered by an earlier session, and returns the
    /// program's module, which owns it.
    fn register_class() -> io::Result<HINSTANCE> {
        let instance = HINSTANCE::from(unsafe { GetModuleHandleW(PCWSTR::null()) }?);
        let class = WNDCLASSW {
            lpfnWndProc: Some(Self::window_procedure),
            hInstance: instance,
            lpszClassName: PCWSTR(CLASS_NAME_UTF16.as_ptr()),
            ..WNDCLASSW::default()
        };
        if unsafe { RegisterClassW(&raw const class) } == 0 {
            Self::accept_existing_class(io::Error::last_os_error())?;
        }
        Ok(instance)
    }

    /// Accepts the failure to register when it only says that the class exists already.
    fn accept_existing_class(error: io::Error) -> io::Result<()> {
        if error.raw_os_error() == Some(ERROR_CLASS_ALREADY_EXISTS.0.cast_signed()) {
            Ok(())
        } else {
            Err(error)
        }
    }

    /// Returns the failure of a call on the window or its webview.
    fn webview_error(error: impl error::Error + Send + Sync + 'static) -> WebviewError {
        WebviewError::Webview(Box::new(error))
    }

    /// Answers a page window's messages: a close request hides the window instead of destroying
    /// it, and every other message gets the default handling.
    ///
    /// # Safety
    ///
    /// Only the system calls it, for a live window of the calling thread, with the arguments of
    /// that message.
    unsafe extern "system" fn window_procedure(
        window: HWND,
        message: u32,
        wparam: WPARAM,
        lparam: LPARAM,
    ) -> LRESULT {
        if message == WM_CLOSE {
            let _ = unsafe { ShowWindow(window, SW_HIDE) };
            return LRESULT(0);
        }
        unsafe { DefWindowProcW(window, message, wparam, lparam) }
    }

    /// Returns ASCII `text` as NUL-terminated UTF-16 of `N` units, `N` being its length plus one.
    const fn nul_terminated_utf16<const N: usize>(text: &str) -> [u16; N] {
        let bytes = text.as_bytes();
        assert!(text.is_ascii() && bytes.len() + 1 == N);
        let mut units = [0; N];
        let mut index = 0;
        while index < bytes.len() {
            units[index] = u16::from_le_bytes([bytes[index], 0]);
            index += 1;
        }
        units
    }
}

impl HasWindowHandle for NativeWindow {
    /// Returns a Win32 handle to the window. Borrowing it is sound: the window lives until this
    /// value is dropped, which `&self` prevents for as long as the handle lives, and this value
    /// never leaves the thread that created the window, as the handle requires. wry keeps the
    /// window's handle after building into it; every webview is dropped before its window, and
    /// only this value destroys the window, since its procedure turns a close into a hide.
    fn window_handle(&self) -> Result<WindowHandle<'_>, HandleError> {
        let hwnd = NonZeroIsize::new(self.handle.0.addr().cast_signed())
            .ok_or(HandleError::Unavailable)?;
        let mut raw = Win32WindowHandle::new(hwnd);
        raw.hinstance = NonZeroIsize::new(self.instance.0.addr().cast_signed());
        Ok(unsafe { WindowHandle::borrow_raw(RawWindowHandle::Win32(raw)) })
    }
}

impl Drop for NativeWindow {
    fn drop(&mut self) {
        let _ = unsafe { DestroyWindow(self.handle) };
    }
}

/// A window thread's message queue, read one message at a time.
#[derive(Debug)]
pub(super) struct MessageQueue {
    /// The message read last.
    message: MSG,
}

impl MessageQueue {
    /// Creates the calling thread's message queue, so that a wake-up sent from now on reaches it.
    pub(super) fn create() -> Self {
        let mut message = MSG::default();
        let _ = unsafe { PeekMessageW(&raw mut message, None, WM_USER, WM_USER, PM_NOREMOVE) };
        Self { message }
    }

    /// Waits for the next message; `false` once a quit message arrives.
    pub(super) fn wait_for_message(&mut self) -> bool {
        unsafe { GetMessageW(&raw mut self.message, None, 0, 0) }.0 > 0
    }

    /// Hands the message to its window, with the characters its keys type.
    pub(super) fn dispatch_message(&self) {
        unsafe {
            let _ = TranslateMessage(&raw const self.message);
            DispatchMessageW(&raw const self.message);
        }
    }
}

/// Wakes a window thread from any thread by posting to its message queue. It holds the thread's
/// handle, which keeps the thread's id from going to another thread, even after the thread ends.
#[derive(Debug)]
pub(super) struct ThreadWaker {
    /// The window thread.
    thread: JoinHandle<()>,
}

impl ThreadWaker {
    /// Returns the waker of `thread`.
    pub(super) fn new(thread: JoinHandle<()>) -> Self {
        Self { thread }
    }

    /// Wakes the thread so that it reads its channel.
    pub(super) fn wake(&self) {
        self.post(WM_APP);
    }

    /// Ends whichever message loop the thread is in, its own or one inside the webview, unless the
    /// thread has ended already.
    pub(super) fn end_message_loop(&self) {
        if !self.thread.is_finished() {
            self.post(WM_QUIT);
        }
    }

    /// Posts `message` to the thread's queue; a thread that has ended gets nothing.
    fn post(&self, message: u32) {
        unsafe {
            let thread = GetThreadId(HANDLE(self.thread.as_raw_handle()));
            let _ = PostThreadMessageW(thread, message, WPARAM(0), LPARAM(0));
        }
    }
}
