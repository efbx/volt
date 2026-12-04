use std::env;
use std::fs;

use gtk::glib::Type;

use crate::WebviewError;

/// The types GDK registers only once it has opened a display, on X11 or Wayland. Broadway's is
/// left out: GDK registers it before it tries to connect, so a start that failed leaves it
/// behind, and a display on Broadway cannot be told from none.
const DISPLAY_TYPES: [&str; 2] = ["GdkX11Display", "GdkWaylandDisplay"];
/// The type GDK registers the first time a start of GTK is tried, whether a display opens or
/// not.
const DISPLAY_MANAGER_TYPE: &str = "GdkDisplayManager";
/// Why no session can start without a display.
const NO_DISPLAY: &str = "no display: neither DISPLAY nor WAYLAND_DISPLAY is set";
/// Why no session can start in a setuid or setgid program, which GTK ends at once.
const SETUID_PROGRAM: &str = "GTK refuses to run in a setuid or setgid program";
/// Why a session cannot start where gtk-rs runs GTK on a thread that does not serve it.
const GTK_ON_OTHER_THREAD: &str =
    "GTK runs on another thread, which does not serve the default context";

/// The start of GTK in this process: whether it can start here, whether it has, and starting it.
pub(super) struct GtkStart;

impl GtkStart {
    /// Makes GTK usable through gtk-rs on this thread, the one serving the default context:
    /// GTK may already run here, or C code or a plain `GLib` loop may own the context without
    /// gtk-rs knowing.
    pub(super) fn ensure_initialized() -> Result<(), WebviewError> {
        if gtk::is_initialized_main_thread() {
            return Ok(());
        }
        if gtk::is_initialized() {
            return Err(WebviewError::unavailable(GTK_ON_OTHER_THREAD));
        }
        Self::refuse_setuid_program()?;
        Self::initialize()
    }

    /// Starts GTK on this thread. The first start in the process leaves the process's locale
    /// alone; a later one finds that choice made, by an earlier try or by C code, and GTK warns
    /// when it is made again.
    pub(super) fn initialize() -> Result<(), WebviewError> {
        if !Self::was_tried() {
            gtk::disable_setlocale();
        }
        gtk::init().map_err(|error| WebviewError::Unavailable(error.message))
    }

    /// Whether GDK has already opened a display, which means that C code started GTK without
    /// gtk-rs.
    pub(super) fn has_open_display() -> bool {
        DISPLAY_TYPES
            .into_iter()
            .any(|name| Type::from_name(name).is_some())
    }

    /// Whether a start of GTK was already tried in this process, by this crate or by C code.
    fn was_tried() -> bool {
        Type::from_name(DISPLAY_MANAGER_TYPE).is_some()
    }

    /// Fails unless `DISPLAY` or `WAYLAND_DISPLAY` names a display.
    pub(super) fn require_display() -> Result<(), WebviewError> {
        let named = ["DISPLAY", "WAYLAND_DISPLAY"]
            .into_iter()
            .filter_map(env::var_os)
            .any(|name| !name.is_empty());
        if named {
            Ok(())
        } else {
            Err(WebviewError::unavailable(NO_DISPLAY))
        }
    }

    /// Fails in a setuid or setgid program: when the process's real and effective user or group
    /// ids differ, as far as Linux's `/proc` tells; where it cannot be read, as on the BSDs,
    /// nothing is checked.
    pub(super) fn refuse_setuid_program() -> Result<(), WebviewError> {
        let status = fs::read_to_string("/proc/self/status").unwrap_or_default();
        if status.lines().any(Self::has_differing_ids) {
            Err(WebviewError::unavailable(SETUID_PROGRAM))
        } else {
            Ok(())
        }
    }

    /// Whether `line` is the `Uid:` or `Gid:` line of a process whose real and effective ids
    /// differ.
    fn has_differing_ids(line: &str) -> bool {
        let Some(ids) = line
            .strip_prefix("Uid:")
            .or_else(|| line.strip_prefix("Gid:"))
        else {
            return false;
        };
        let mut ids = ids.split_whitespace();
        ids.next() != ids.next()
    }
}
