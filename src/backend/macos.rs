use std::ptr;
use std::time::Duration;

use objc2_application_services::{
    AXIsProcessTrusted, AXIsProcessTrustedWithOptions, kAXTrustedCheckOptionPrompt,
};
use objc2_core_foundation::{CFBoolean, CFDictionary, CFRetained, CFString, CGPoint};
use objc2_core_graphics::{
    CGError, CGEvent, CGEventSource, CGEventSourceStateID, CGEventTapLocation, CGEventType,
    CGGetDisplaysWithPoint, CGMouseButton, CGScrollEventUnit,
};
use objc2_io_kit::{IOPMAssertionDeclareUserActivity, IOPMAssertionID, IOPMUserActiveType};

use crate::engine::{Backend, BackendError, target_on_screen};

const SHIFT: u16 = 56;
/// `kCGAnyInputEventType` from `CGEventTypes.h`.
const ANY_INPUT: CGEventType = CGEventType(u32::MAX);

#[derive(Debug, Default)]
pub struct MacBackend {
    asked_for_access: bool,
    activity: IOPMAssertionID,
}

impl MacBackend {
    pub fn new(_paths: &crate::paths::Paths) -> Self {
        Self::default()
    }

    fn post(&mut self, event: Option<CFRetained<CGEvent>>) -> Result<(), BackendError> {
        let event =
            event.ok_or_else(|| BackendError::Temporary("Cannot create an input event".into()))?;
        CGEvent::post(CGEventTapLocation::HIDEventTap, Some(&event));
        Ok(())
    }

    /// Resets the display sleep timer, which simulated input alone may not do.
    fn declare_activity(&mut self) {
        let name = CFString::from_static_str(crate::NAME);
        // SAFETY: the name is a valid string and `activity` a writable id that
        // is passed back on each call, as the API asks.
        let result = unsafe {
            IOPMAssertionDeclareUserActivity(
                Some(&name),
                IOPMUserActiveType::Local,
                &raw mut self.activity,
            )
        };
        if result != 0 {
            eprintln!("cannot declare user activity: {result:#x}");
        }
    }
}

impl Backend for MacBackend {
    fn prepare(&mut self) -> Result<(), BackendError> {
        // SAFETY: no preconditions.
        if unsafe { AXIsProcessTrusted() } {
            return Ok(());
        }
        if !self.asked_for_access {
            self.asked_for_access = true;
            // SAFETY: the static is a constant string set by the framework.
            let prompt = unsafe { kAXTrustedCheckOptionPrompt };
            let options = CFDictionary::from_slices(&[prompt], &[CFBoolean::new(true)]);
            // SAFETY: the dictionary has the documented key and value types.
            unsafe { AXIsProcessTrustedWithOptions(Some(options.as_opaque())) };
        }
        Err(BackendError::Temporary(
            "Allow Grinkeeper in System Settings > Privacy & Security > Accessibility".into(),
        ))
    }

    fn idle_time(&mut self) -> Result<Duration, BackendError> {
        let seconds = CGEventSource::seconds_since_last_event_type(
            CGEventSourceStateID::CombinedSessionState,
            ANY_INPUT,
        );
        Duration::try_from_secs_f64(seconds)
            .map_err(|error| BackendError::Temporary(format!("Cannot read idle time: {error}")))
    }

    fn move_mouse(&mut self, dx: i32, dy: i32) -> Result<(), BackendError> {
        let position = CGEvent::location(CGEvent::new(None).as_deref());
        // Positions are finite and far below the i32 range.
        let start = (position.x as i32, position.y as i32);
        let (x, y) = target_on_screen(start, (dx, dy), is_on_display);
        self.post(CGEvent::new_mouse_event(
            None,
            CGEventType::MouseMoved,
            point((x, y)),
            CGMouseButton::Left,
        ))?;
        self.declare_activity();
        Ok(())
    }

    fn scroll(&mut self) -> Result<(), BackendError> {
        self.post(CGEvent::new_scroll_wheel_event2(
            None,
            CGScrollEventUnit::Line,
            1,
            -2,
            0,
            0,
        ))?;
        self.declare_activity();
        Ok(())
    }

    fn tap_shift(&mut self) -> Result<(), BackendError> {
        // Both events exist before the first is sent, so Shift cannot get stuck.
        let press = CGEvent::new_keyboard_event(None, SHIFT, true);
        let release = CGEvent::new_keyboard_event(None, SHIFT, false);
        if release.is_none() {
            return self.post(None);
        }
        self.post(press)?;
        self.post(release)?;
        self.declare_activity();
        Ok(())
    }
}

fn point((x, y): (i32, i32)) -> CGPoint {
    CGPoint {
        x: x.into(),
        y: y.into(),
    }
}

fn is_on_display(position: (i32, i32)) -> bool {
    let mut count = 0;
    // SAFETY: a null list with a maximum of 0 only asks for the count, which
    // is written to a valid pointer.
    let result =
        unsafe { CGGetDisplaysWithPoint(point(position), 0, ptr::null_mut(), &raw mut count) };
    result == CGError::Success && count > 0
}
