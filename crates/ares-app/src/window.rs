//! Win32 window geometry helpers used by the agent split view.

use serde::Serialize;

/// Window + screen geometry reported to the frontend.
#[derive(Debug, Clone, Default, Serialize)]
pub struct WindowInfo {
    pub x: i32,
    pub y: i32,
    pub width: i32,
    pub height: i32,
    pub screen_width: i32,
    pub screen_height: i32,
}

/// Decide whether the window must grow before splitting in an agent pane.
///
/// If the window is narrower than half the screen, double its width (capped at
/// the screen width). Otherwise split in place.
pub fn split_target_width(current_width: i32, screen_width: i32) -> Option<i32> {
    if screen_width > 0 && (current_width as f64) < (screen_width as f64) * 0.5 {
        Some((current_width * 2).min(screen_width))
    } else {
        None
    }
}

#[cfg(windows)]
mod imp {
    use super::WindowInfo;
    use windows::Win32::Foundation::{HWND, RECT};
    use windows::Win32::UI::WindowsAndMessaging::{
        GetSystemMetrics, GetWindowRect, SM_CXSCREEN, SM_CYSCREEN, SWP_NOACTIVATE, SWP_NOMOVE,
        SWP_NOZORDER, SetWindowPos,
    };

    pub fn hwnd_from_isize(ptr: isize) -> HWND {
        HWND(ptr as *mut core::ffi::c_void)
    }

    pub fn window_info(ptr: isize) -> WindowInfo {
        let hwnd = hwnd_from_isize(ptr);
        unsafe {
            let mut rect = RECT::default();
            let _ = GetWindowRect(hwnd, &mut rect);
            let screen_width = GetSystemMetrics(SM_CXSCREEN);
            let screen_height = GetSystemMetrics(SM_CYSCREEN);
            WindowInfo {
                x: rect.left,
                y: rect.top,
                width: rect.right - rect.left,
                height: rect.bottom - rect.top,
                screen_width,
                screen_height,
            }
        }
    }

    pub fn resize(ptr: isize, width: i32, height: i32) {
        let hwnd = hwnd_from_isize(ptr);
        unsafe {
            let _ = SetWindowPos(
                hwnd,
                None,
                0,
                0,
                width.max(1),
                height.max(1),
                SWP_NOMOVE | SWP_NOZORDER | SWP_NOACTIVATE,
            );
        }
    }
}

#[cfg(not(windows))]
mod imp {
    use super::WindowInfo;

    pub fn window_info(_ptr: isize) -> WindowInfo {
        WindowInfo::default()
    }
    pub fn resize(_ptr: isize, _width: i32, _height: i32) {}
}

pub use imp::{resize, window_info};

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn grows_when_narrow() {
        // 600 wide on a 1920 screen: less than half -> double to 1200.
        assert_eq!(split_target_width(600, 1920), Some(1200));
    }

    #[test]
    fn doubles_just_below_half() {
        // 950 on a 1920 screen: below half -> double to 1900.
        assert_eq!(split_target_width(950, 1920), Some(1900));
    }

    #[test]
    fn splits_in_place_when_wide() {
        // At/above half the screen -> no resize.
        assert_eq!(split_target_width(960, 1920), None);
        assert_eq!(split_target_width(1100, 1920), None);
    }

    #[test]
    fn ignores_unknown_screen_width() {
        assert_eq!(split_target_width(600, 0), None);
    }
}
