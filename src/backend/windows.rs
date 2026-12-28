use std::io;
use std::mem::size_of;
use std::time::Duration;

use windows_sys::Win32::Foundation::POINT;
use windows_sys::Win32::Graphics::Gdi::{MONITOR_DEFAULTTONULL, MonitorFromPoint};
use windows_sys::Win32::System::SystemInformation::GetTickCount;
use windows_sys::Win32::UI::Input::KeyboardAndMouse::{
    GetLastInputInfo, INPUT, INPUT_0, INPUT_KEYBOARD, INPUT_MOUSE, KEYBDINPUT, KEYEVENTF_KEYUP,
    LASTINPUTINFO, MOUSE_EVENT_FLAGS, MOUSEEVENTF_MOVE, MOUSEEVENTF_WHEEL, MOUSEINPUT, SendInput,
    VK_SHIFT,
};
use windows_sys::Win32::UI::WindowsAndMessaging::{GetCursorPos, SetCursorPos, WHEEL_DELTA};

use crate::engine::{Backend, BackendError, target_on_screen};

#[derive(Debug, Default)]
pub struct WindowsBackend;

impl WindowsBackend {
    pub fn new(_paths: &crate::paths::Paths) -> Self {
        Self
    }
}

impl Backend for WindowsBackend {
    fn prepare(&mut self) -> Result<(), BackendError> {
        Ok(())
    }

    fn idle_time(&mut self) -> Result<Duration, BackendError> {
        let mut info = LASTINPUTINFO {
            cbSize: size_of::<LASTINPUTINFO>() as u32,
            dwTime: 0,
        };
        // SAFETY: `info` is a valid, writable struct with `cbSize` set.
        let read = unsafe { GetLastInputInfo(&raw mut info) } != 0;
        check(read, "read idle time")?;
        // SAFETY: no preconditions.
        let now = unsafe { GetTickCount() };
        // Both counters wrap around after 49.7 days.
        Ok(Duration::from_millis(now.wrapping_sub(info.dwTime).into()))
    }

    fn move_mouse(&mut self, dx: i32, dy: i32) -> Result<(), BackendError> {
        let mut point = POINT { x: 0, y: 0 };
        // SAFETY: `point` is a valid, writable struct.
        let read = unsafe { GetCursorPos(&raw mut point) } != 0;
        check(read, "read the cursor position")?;
        let (x, y) = target_on_screen((point.x, point.y), (dx, dy), |(x, y)| {
            // SAFETY: takes plain values; a null result means no monitor.
            !unsafe { MonitorFromPoint(POINT { x, y }, MONITOR_DEFAULTTONULL) }.is_null()
        });
        // The input event resets the idle timer but is subject to pointer
        // acceleration, so the exact position is set afterwards.
        send(&[mouse(MOUSEEVENTF_MOVE, x - point.x, y - point.y, 0)])?;
        // SAFETY: takes plain values.
        check(unsafe { SetCursorPos(x, y) } != 0, "move the cursor")
    }

    fn scroll(&mut self) -> Result<(), BackendError> {
        let distance = -2 * WHEEL_DELTA as i32;
        send(&[mouse(MOUSEEVENTF_WHEEL, 0, 0, distance)])
    }

    fn tap_shift(&mut self) -> Result<(), BackendError> {
        send(&[shift(0), shift(KEYEVENTF_KEYUP)])
    }
}

fn mouse(flags: MOUSE_EVENT_FLAGS, dx: i32, dy: i32, data: i32) -> INPUT {
    INPUT {
        r#type: INPUT_MOUSE,
        Anonymous: INPUT_0 {
            mi: MOUSEINPUT {
                dx,
                dy,
                mouseData: data as _,
                dwFlags: flags,
                time: 0,
                dwExtraInfo: 0,
            },
        },
    }
}

fn shift(flags: u32) -> INPUT {
    INPUT {
        r#type: INPUT_KEYBOARD,
        Anonymous: INPUT_0 {
            ki: KEYBDINPUT {
                wVk: VK_SHIFT,
                wScan: 0,
                dwFlags: flags,
                time: 0,
                dwExtraInfo: 0,
            },
        },
    }
}

fn send(inputs: &[INPUT]) -> Result<(), BackendError> {
    // SAFETY: the pointer and length describe `inputs`, whose union fields
    // match their `type`, and the size is that of one element.
    let sent = unsafe {
        SendInput(
            inputs.len() as u32,
            inputs.as_ptr(),
            size_of::<INPUT>() as i32,
        )
    };
    check(sent as usize == inputs.len(), "simulate input")
}

/// Input calls fail while the lock screen or a UAC prompt is shown.
fn check(success: bool, action: &str) -> Result<(), BackendError> {
    if success {
        return Ok(());
    }
    let error = io::Error::last_os_error();
    Err(BackendError::Temporary(format!("Cannot {action}: {error}")))
}
