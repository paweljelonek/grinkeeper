//! Picks the X11 or Wayland implementation for the current session.

pub mod portal;
pub mod wayland;
pub mod x11;

use std::path::PathBuf;
use std::time::Duration;

use crate::engine::{Backend, BackendError};

/// Connects to the session when first needed, and again after a failure.
pub struct LinuxBackend {
    portal_token: PathBuf,
    session: Option<Box<dyn Backend>>,
}

impl LinuxBackend {
    pub fn new(paths: &crate::paths::Paths) -> Self {
        Self {
            portal_token: paths.portal_token.clone(),
            session: None,
        }
    }

    fn connect(&self) -> Result<Box<dyn Backend>, BackendError> {
        let is_set = |name| std::env::var_os(name).is_some_and(|value| !value.is_empty());
        if is_set("WAYLAND_DISPLAY") {
            Ok(Box::new(wayland::WaylandBackend::connect(
                &self.portal_token,
            )?))
        } else if is_set("DISPLAY") {
            Ok(Box::new(x11::X11Backend::connect()?))
        } else {
            Err(BackendError::Permanent(
                "No X11 or Wayland session found".into(),
            ))
        }
    }

    fn with_session<T>(
        &mut self,
        action: impl FnOnce(&mut dyn Backend) -> Result<T, BackendError>,
    ) -> Result<T, BackendError> {
        let session = match &mut self.session {
            Some(session) => session,
            None => {
                let session = self.connect()?;
                self.session.insert(session)
            }
        };
        let result = action(session.as_mut());
        if result.is_err() {
            self.session = None;
        }
        result
    }
}

impl Backend for LinuxBackend {
    fn prepare(&mut self) -> Result<(), BackendError> {
        self.with_session(|session| session.prepare())
    }
    fn idle_time(&mut self) -> Result<Duration, BackendError> {
        self.with_session(|session| session.idle_time())
    }
    fn move_mouse(&mut self, dx: i32, dy: i32) -> Result<(), BackendError> {
        self.with_session(|session| session.move_mouse(dx, dy))
    }
    fn scroll(&mut self) -> Result<(), BackendError> {
        self.with_session(|session| session.scroll())
    }
    fn tap_shift(&mut self) -> Result<(), BackendError> {
        self.with_session(|session| session.tap_shift())
    }
}
