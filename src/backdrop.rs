//! What the window asks of Windows' compositor: its build, and no stretched transitions.

/// The Windows build this runs on (22000 and up is Windows 11), as the registry says.
#[cfg(windows)]
pub fn windows_build() -> Option<u32> {
    use windows::Win32::System::Registry::{HKEY_LOCAL_MACHINE, RRF_RT_REG_SZ, RegGetValueW};
    use windows::core::w;
    let mut buf = [0u16; 16];
    let mut size = std::mem::size_of_val(&buf) as u32;
    // SAFETY: an out-buffer of the size passed; the strings are static.
    let read = unsafe { RegGetValueW(HKEY_LOCAL_MACHINE, w!(r"SOFTWARE\Microsoft\Windows NT\CurrentVersion"), w!("CurrentBuildNumber"), RRF_RT_REG_SZ, None, Some(buf.as_mut_ptr() as *mut _), Some(&mut size)) };
    let len = buf.iter().position(|&c| c == 0).unwrap_or(buf.len());
    if read.is_err() {
        return None;
    }
    String::from_utf16_lossy(&buf[..len]).parse().ok()
}

/// Turn off Windows' own maximize, restore and minimize animation for this window: it
/// draws the window's last picture stretched to the new size, which is what stretched
/// the text. The app draws its own short fade in its place (ui/mod.rs).
#[cfg(windows)]
pub fn no_transitions(hwnd: *mut std::ffi::c_void) {
    use windows::Win32::Foundation::HWND;
    use windows::Win32::Graphics::Dwm::{DWMWA_TRANSITIONS_FORCEDISABLED, DwmSetWindowAttribute};
    let off = 1i32;
    // SAFETY: this process's own window; the value and its size.
    let _ = unsafe { DwmSetWindowAttribute(HWND(hwnd), DWMWA_TRANSITIONS_FORCEDISABLED, (&raw const off).cast(), size_of_val(&off) as u32) };
}

#[cfg(not(windows))]
pub fn no_transitions(_: *mut std::ffi::c_void) {}
