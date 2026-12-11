//! Window motion on Windows: minimize, maximize and restore use Windows' own animation,
//! which carries the picture of the window to its new place and size without a blank
//! frame. It is off at other times (see `backdrop::no_transitions`).

#[cfg(windows)]
pub use windows_only::{install, post};
#[cfg(not(windows))]
pub fn install(_: *mut std::ffi::c_void) {}

#[cfg(not(windows))]
pub fn post(_: &egui::ViewportCommand) -> bool {
    false
}

#[cfg(windows)]
mod windows_only {
    use std::sync::atomic::{AtomicPtr, AtomicU32, Ordering};
    use std::time::Duration;
    use windows::Win32::Foundation::{HWND, LPARAM, LRESULT, WPARAM};
    use windows::Win32::Graphics::Dwm::{DWMWA_TRANSITIONS_FORCEDISABLED, DwmSetWindowAttribute};
    use windows::Win32::UI::Shell::{DefSubclassProc, SetWindowSubclass};
    use windows::Win32::UI::WindowsAndMessaging::{IsIconic, IsZoomed, PostMessageW, SC_MAXIMIZE, SC_MINIMIZE, SC_RESTORE, WM_SYSCOMMAND};

    static WINDOW: AtomicPtr<std::ffi::c_void> = AtomicPtr::new(std::ptr::null_mut());
    /// Counts the animations, so only the latest one turns them off again.
    static ANIMATIONS: AtomicU32 = AtomicU32::new(0);
    /// Watch the app's window for the commands that change its size.
    pub fn install(hwnd: *mut std::ffi::c_void) {
        // SAFETY: the app's own window, on the thread that made it; the subclass lives as
        // long as the window.
        if unsafe { SetWindowSubclass(HWND(hwnd), Some(proc), 2, 0) }.as_bool() {
            WINDOW.store(hwnd, Ordering::Relaxed);
        } else {
            log::warn!("window motion: couldn't subclass the window");
        }
    }

    /// Send the app's own minimize, maximize and restore buttons the way Windows' go, so
    /// they move the same. False when `command` is something else, or there's no window.
    pub fn post(command: &egui::ViewportCommand) -> bool {
        let sc = match command {
            egui::ViewportCommand::Minimized(true) => SC_MINIMIZE,
            egui::ViewportCommand::Maximized(true) => SC_MAXIMIZE,
            egui::ViewportCommand::Maximized(false) => SC_RESTORE,
            _ => return false,
        };
        let hwnd = HWND(WINDOW.load(Ordering::Relaxed));
        // SAFETY: the app's own window; the message carries no pointers.
        !hwnd.0.is_null() && unsafe { PostMessageW(Some(hwnd), WM_SYSCOMMAND, WPARAM(sc as usize), LPARAM(0)) }.is_ok()
    }

    unsafe extern "system" fn proc(hwnd: HWND, msg: u32, wparam: WPARAM, lparam: LPARAM, _: usize, _: usize) -> LRESULT {
        if msg == WM_SYSCOMMAND {
            // The low four bits are Windows' own.
            let sc = (wparam.0 & 0xFFF0) as u32;
            // SAFETY: the app's own window.
            let (iconic, zoomed) = unsafe { (IsIconic(hwnd).as_bool(), IsZoomed(hwnd).as_bool()) };
            let resize = !iconic && ((sc == SC_MAXIMIZE && !zoomed) || (sc == SC_RESTORE && zoomed));
            if sc == SC_MINIMIZE || (sc == SC_RESTORE && iconic) || (resize && crate::theme::motion() > 0.0) {
                system_animation(hwnd);
            }
        }
        // SAFETY: the window's own message, passed on as it came.
        unsafe { DefSubclassProc(hwnd, msg, wparam, lparam) }
    }

    fn transitions(hwnd: HWND, on: bool) {
        let off = i32::from(!on);
        // SAFETY: this process's own window; the value and its size.
        let _ = unsafe { DwmSetWindowAttribute(hwnd, DWMWA_TRANSITIONS_FORCEDISABLED, (&raw const off).cast(), size_of_val(&off) as u32) };
    }

    /// Let Windows animate this one change, then turn it off again.
    fn system_animation(hwnd: HWND) {
        let this = ANIMATIONS.fetch_add(1, Ordering::Relaxed) + 1;
        transitions(hwnd, true);
        let window = hwnd.0 as usize;
        std::thread::spawn(move || {
            std::thread::sleep(Duration::from_millis(600));
            if ANIMATIONS.load(Ordering::Relaxed) == this {
                transitions(HWND(window as *mut _), false);
            }
        });
    }
}
