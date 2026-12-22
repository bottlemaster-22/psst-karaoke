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

/// How far one notch of the mouse wheel scrolls, in points: as far as in a web browser, by the
/// number of lines set in the system.
pub fn wheel_notch() -> f32 {
    const LINE: f32 = 100.0 / 3.0;
    #[cfg(windows)]
    {
        use windows_sys::Win32::UI::WindowsAndMessaging::{
            SystemParametersInfoW, SPI_GETWHEELSCROLLLINES,
        };
        let mut lines: u32 = 3;
        let read = unsafe {
            SystemParametersInfoW(
                SPI_GETWHEELSCROLLLINES,
                0,
                &mut lines as *mut u32 as *mut _,
                0,
            )
        };
        // Above that it stands for a screenful at a time.
        if read != 0 {
            return lines.min(15) as f32 * LINE;
        }
    }
    3.0 * LINE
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

/// Puts the calling thread in the background: it runs only when nothing else wants the CPU,
/// and its disk and memory use give way too.
#[cfg_attr(not(feature = "voice"), allow(dead_code))]
pub fn background_thread() {
    #[cfg(windows)]
    unsafe {
        use windows_sys::Win32::System::Threading::{
            GetCurrentThread, SetThreadPriority, THREAD_MODE_BACKGROUND_BEGIN,
        };
        SetThreadPriority(GetCurrentThread(), THREAD_MODE_BACKGROUND_BEGIN);
    }
    #[cfg(target_os = "linux")]
    unsafe {
        // On Linux a thread's own id names it alone.
        let tid = libc::syscall(libc::SYS_gettid) as libc::id_t;
        libc::setpriority(libc::PRIO_PROCESS, tid, 19);
    }
}

/// Whether this system can say when another window covers Psst; see [`covered`].
pub const KNOWS_WHEN_COVERED: bool = cfg!(windows);

/// Whether the window in front, usually a game, covers this one completely. `None` where the
/// system cannot tell. Windows sends no event for this, so it is asked now and then.
pub fn covered(window: &Window) -> Option<bool> {
    #[cfg(windows)]
    {
        use raw_window_handle::{HasWindowHandle, RawWindowHandle};
        use windows_sys::Win32::{
            Foundation::{HWND, RECT},
            Graphics::Dwm::{DwmGetWindowAttribute, DWMWA_CLOAKED, DWMWA_EXTENDED_FRAME_BOUNDS},
            UI::WindowsAndMessaging::{
                GetForegroundWindow, GetWindow, GetWindowRect, IsIconic, IsWindowVisible,
                GW_HWNDNEXT,
            },
        };
        let RawWindowHandle::Win32(handle) = window.window_handle().ok()?.as_raw() else {
            return None;
        };
        let ours = handle.hwnd.get() as HWND;
        let front = unsafe { GetForegroundWindow() };
        if front.is_null() || front == ours {
            return Some(false);
        }
        if unsafe { IsWindowVisible(front) == 0 || IsIconic(front) != 0 } {
            return Some(false);
        }
        let mut cloaked: u32 = 0;
        unsafe {
            DwmGetWindowAttribute(
                front,
                DWMWA_CLOAKED as u32,
                &mut cloaked as *mut u32 as *mut _,
                std::mem::size_of::<u32>() as u32,
            );
        }
        if cloaked != 0 {
            return Some(false);
        }
        // The front window must sit above this one: clicking the desktop makes the desktop
        // the front window, and it is behind everything.
        let mut below = unsafe { GetWindow(front, GW_HWNDNEXT) };
        let mut above = false;
        for _ in 0..1024 {
            if below.is_null() {
                break;
            }
            if below == ours {
                above = true;
                break;
            }
            below = unsafe { GetWindow(below, GW_HWNDNEXT) };
        }
        if !above {
            return Some(false);
        }
        let bounds = |hwnd: HWND| -> Option<RECT> {
            let mut rect = RECT {
                left: 0,
                top: 0,
                right: 0,
                bottom: 0,
            };
            let framed = unsafe {
                DwmGetWindowAttribute(
                    hwnd,
                    DWMWA_EXTENDED_FRAME_BOUNDS as u32,
                    &mut rect as *mut RECT as *mut _,
                    std::mem::size_of::<RECT>() as u32,
                )
            } == 0;
            (framed || unsafe { GetWindowRect(hwnd, &mut rect) } != 0).then_some(rect)
        };
        let (cover, us) = (bounds(front)?, bounds(ours)?);
        Some(
            cover.left <= us.left
                && cover.top <= us.top
                && cover.right >= us.right
                && cover.bottom >= us.bottom,
        )
    }
    #[cfg(not(windows))]
    {
        let _ = window;
        None
    }
}
