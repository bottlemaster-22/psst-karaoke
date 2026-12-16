//! Small OS hooks that keep the window out of a game's way.

/// Runs the window below normal priority, so a busy game always gets the CPU first.
/// `PSST_LYRICS_PRIORITY=normal` turns this off.
pub fn lower_priority() {
    if std::env::var("PSST_LYRICS_PRIORITY").is_ok_and(|v| v.eq_ignore_ascii_case("normal")) {
        return;
    }
    #[cfg(windows)]
    {
        use windows_sys::Win32::System::Threading::{
            GetCurrentProcess, SetPriorityClass, BELOW_NORMAL_PRIORITY_CLASS,
        };
        // SAFETY: the pseudo handle of this process is always valid.
        let ok = unsafe { SetPriorityClass(GetCurrentProcess(), BELOW_NORMAL_PRIORITY_CLASS) };
        if ok == 0 {
            log::debug!("lyrics window: could not lower the process priority");
        }
    }
    #[cfg(unix)]
    {
        // SAFETY: plain syscall on this process; raising niceness needs no privileges.
        let result = unsafe { libc::setpriority(libc::PRIO_PROCESS, 0, 5) };
        if result != 0 {
            log::debug!("lyrics window: could not lower the process priority");
        }
    }
}

/// Whether another app fills the monitor this window is on and has the focus, like a game in
/// fullscreen. Nothing of this window can be seen then, so drawing it is wasted work.
#[cfg(windows)]
pub fn covered_by_fullscreen(window: &winit::window::Window) -> bool {
    use std::mem::size_of;

    use windows_sys::Win32::{
        Foundation::{HWND, RECT},
        Graphics::Gdi::{
            GetMonitorInfoW, MonitorFromWindow, MONITORINFO, MONITOR_DEFAULTTONEAREST,
        },
        UI::WindowsAndMessaging::{
            GetDesktopWindow, GetForegroundWindow, GetShellWindow, GetWindowRect,
        },
    };
    use winit::raw_window_handle::{HasWindowHandle, RawWindowHandle};

    let Ok(handle) = window.window_handle() else {
        return false;
    };
    let RawWindowHandle::Win32(handle) = handle.as_raw() else {
        return false;
    };
    let ours = handle.hwnd.get() as HWND;
    // SAFETY: plain queries on window handles; a stale handle only makes them fail.
    unsafe {
        let front = GetForegroundWindow();
        if front.is_null()
            || front == ours
            || front == GetShellWindow()
            || front == GetDesktopWindow()
        {
            return false;
        }
        let monitor = MonitorFromWindow(ours, MONITOR_DEFAULTTONEAREST);
        if monitor != MonitorFromWindow(front, MONITOR_DEFAULTTONEAREST) {
            return false;
        }
        let mut info: MONITORINFO = std::mem::zeroed();
        info.cbSize = size_of::<MONITORINFO>() as u32;
        let mut rect: RECT = std::mem::zeroed();
        if GetMonitorInfoW(monitor, &mut info) == 0 || GetWindowRect(front, &mut rect) == 0 {
            return false;
        }
        let screen = info.rcMonitor;
        rect.left <= screen.left
            && rect.top <= screen.top
            && rect.right >= screen.right
            && rect.bottom >= screen.bottom
    }
}

#[cfg(not(windows))]
pub fn covered_by_fullscreen(_window: &winit::window::Window) -> bool {
    false
}
