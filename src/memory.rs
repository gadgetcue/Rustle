//! Giving memory back to the system while nothing is on screen. Each platform's own way
//! of doing it stays in this file.

/// Hand back what the process isn't using. Pages it still needs come back as they're
/// touched, so this is only worth calling when the window goes out of sight.
pub fn release() {
    #[cfg(windows)]
    {
        use windows::Win32::System::Threading::{GetCurrentProcess, SetProcessWorkingSetSize};
        // SAFETY: the pseudo handle of this process; (-1, -1) asks to empty its working set.
        if let Err(e) = unsafe { SetProcessWorkingSetSize(GetCurrentProcess(), usize::MAX, usize::MAX) } {
            log::debug!("releasing memory: {e}");
        }
    }
    #[cfg(all(target_os = "linux", target_env = "gnu"))]
    // SAFETY: takes no pointers; glibc locks each heap while it trims it.
    unsafe {
        libc::malloc_trim(0);
    }
}