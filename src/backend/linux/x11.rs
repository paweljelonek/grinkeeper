//! X11: XTEST for input, MIT-SCREEN-SAVER for idle time.

use std::fmt::Display;
use std::time::Duration;

use x11rb::connection::{Connection, RequestConnection};
use x11rb::protocol::xproto::{
    BUTTON_PRESS_EVENT, BUTTON_RELEASE_EVENT, ConnectionExt as _, KEY_PRESS_EVENT,
    KEY_RELEASE_EVENT, MOTION_NOTIFY_EVENT, Window,
};
use x11rb::protocol::xtest::ConnectionExt as _;
use x11rb::protocol::{screensaver, screensaver::ConnectionExt as _, xtest};
use x11rb::rust_connection::RustConnection;

use crate::engine::{Backend, BackendError, target_on_screen};

const SHIFT_L: u32 = 0xffe1;
const SCROLL_DOWN: u8 = 5;

pub struct X11Backend {
    connection: RustConnection,
    root: Window,
    shift: u8,
}

fn failed(error: impl Display) -> BackendError {
    BackendError::Temporary(format!("X11 error: {error}"))
}

impl X11Backend {
    pub fn connect() -> Result<Self, BackendError> {
        let (connection, screen) = x11rb::connect(None).map_err(failed)?;
        for name in [xtest::X11_EXTENSION_NAME, screensaver::X11_EXTENSION_NAME] {
            if connection
                .extension_information(name)
                .map_err(failed)?
                .is_none()
            {
                return Err(BackendError::Permanent(format!(
                    "The X server has no {name} extension"
                )));
            }
        }
        let root = connection
            .setup()
            .roots
            .get(screen)
            .ok_or_else(|| failed("no screen"))?
            .root;
        let shift = find_keycode(&connection, SHIFT_L)?;
        Ok(Self {
            connection,
            root,
            shift,
        })
    }

    pub fn cursor(&self) -> Result<(i32, i32), BackendError> {
        let pointer = self
            .connection
            .query_pointer(self.root)
            .map_err(failed)?
            .reply()
            .map_err(failed)?;
        Ok((pointer.root_x.into(), pointer.root_y.into()))
    }

    fn fake(&self, kind: u8, detail: u8, (x, y): (i16, i16)) -> Result<(), BackendError> {
        self.connection
            .xtest_fake_input(kind, detail, x11rb::CURRENT_TIME, self.root, x, y, 0)
            .map_err(failed)?
            .check()
            .map_err(failed)
    }
}

fn find_keycode(connection: &RustConnection, keysym: u32) -> Result<u8, BackendError> {
    let first = connection.setup().min_keycode;
    let count = connection.setup().max_keycode - first + 1;
    let mapping = connection
        .get_keyboard_mapping(first, count)
        .map_err(failed)?
        .reply()
        .map_err(failed)?;
    let per_keycode = usize::from(mapping.keysyms_per_keycode).max(1);
    (first..=u8::MAX)
        .zip(mapping.keysyms.chunks(per_keycode))
        .find(|(_, keysyms)| keysyms.contains(&keysym))
        .map(|(keycode, _)| keycode)
        .ok_or_else(|| failed("the keyboard has no Shift key"))
}

impl Backend for X11Backend {
    fn prepare(&mut self) -> Result<(), BackendError> {
        Ok(())
    }

    fn idle_time(&mut self) -> Result<Duration, BackendError> {
        let info = self
            .connection
            .screensaver_query_info(self.root)
            .map_err(failed)?
            .reply()
            .map_err(failed)?;
        Ok(Duration::from_millis(info.ms_since_user_input.into()))
    }

    fn move_mouse(&mut self, dx: i32, dy: i32) -> Result<(), BackendError> {
        // Asked each time, because the resolution can change.
        let size = self
            .connection
            .get_geometry(self.root)
            .map_err(failed)?
            .reply()
            .map_err(failed)?;
        let (x, y) = target_on_screen(self.cursor()?, (dx, dy), |(x, y)| {
            (0..size.width.into()).contains(&x) && (0..size.height.into()).contains(&y)
        });
        let target = (
            i16::try_from(x).map_err(failed)?,
            i16::try_from(y).map_err(failed)?,
        );
        self.fake(MOTION_NOTIFY_EVENT, 0, target)
    }

    fn scroll(&mut self) -> Result<(), BackendError> {
        for _ in 0..2 {
            self.fake(BUTTON_PRESS_EVENT, SCROLL_DOWN, (0, 0))?;
            self.fake(BUTTON_RELEASE_EVENT, SCROLL_DOWN, (0, 0))?;
        }
        Ok(())
    }

    fn tap_shift(&mut self) -> Result<(), BackendError> {
        self.fake(KEY_PRESS_EVENT, self.shift, (0, 0))?;
        self.fake(KEY_RELEASE_EVENT, self.shift, (0, 0))
    }
}
