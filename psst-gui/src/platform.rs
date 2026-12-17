//! The little that differs per operating system.

use winit::window::Window;

/// Windows 11 rounds the corners of a window without decorations only when asked.
pub fn round_corners(window: &Window) {
    #[cfg(windows)]
    {
        use raw_window_handle::{HasWindowHandle, RawWindowHandle};
        use windows_sys::Win32::Graphics::Dwm::{
            DwmSetWindowAttribute, DWMWA_WINDOW_CORNER_PREFERENCE, DWMWCP_ROUND,
        };
        let Ok(handle) = window.window_handle() else {
            return;
        };
        if let RawWindowHandle::Win32(handle) = handle.as_raw() {
            let preference = DWMWCP_ROUND;
            // Older Windows ignores the attribute; nothing to do when it fails.
            unsafe {
                DwmSetWindowAttribute(
                    handle.hwnd.get() as _,
                    DWMWA_WINDOW_CORNER_PREFERENCE as _,
                    &preference as *const _ as *const _,
                    std::mem::size_of_val(&preference) as u32,
                );
            }
        }
    }
    #[cfg(not(windows))]
    let _ = window;
}

/// Asks the system to run Psst after other programs, such as a game, when both want the CPU.
pub fn lower_priority() {
    #[cfg(windows)]
    unsafe {
        use windows_sys::Win32::System::Threading::{
            GetCurrentProcess, SetPriorityClass, BELOW_NORMAL_PRIORITY_CLASS,
        };
        SetPriorityClass(GetCurrentProcess(), BELOW_NORMAL_PRIORITY_CLASS);
    }
    #[cfg(unix)]
    unsafe {
        // Threads started from here on inherit it.
        libc::setpriority(libc::PRIO_PROCESS, 0, 10);
    }
}
