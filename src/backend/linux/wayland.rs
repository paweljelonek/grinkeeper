//! Wayland. Idle time comes from the compositor. Input goes through the
//! wlroots virtual devices if present, or else through the desktop portal.

use std::fmt::Display;
use std::io::{Seek, Write};
use std::os::fd::AsFd;
use std::path::Path;
use std::sync::mpsc;
use std::sync::{Arc, Mutex, PoisonError};
use std::thread;
use std::time::{Duration, Instant};

use ashpd::zbus;
use wayland_client::globals::{GlobalList, GlobalListContents, registry_queue_init};
use wayland_client::protocol::{wl_pointer, wl_registry, wl_seat};
use wayland_client::{Connection, Dispatch, EventQueue, QueueHandle, delegate_noop};
use wayland_protocols::ext::idle_notify::v1::client::{
    ext_idle_notification_v1::{self, ExtIdleNotificationV1},
    ext_idle_notifier_v1::ExtIdleNotifierV1,
};
use wayland_protocols_misc::zwp_virtual_keyboard_v1::client::{
    zwp_virtual_keyboard_manager_v1::ZwpVirtualKeyboardManagerV1,
    zwp_virtual_keyboard_v1::ZwpVirtualKeyboardV1,
};
use wayland_protocols_wlr::virtual_pointer::v1::client::{
    zwlr_virtual_pointer_manager_v1::ZwlrVirtualPointerManagerV1,
    zwlr_virtual_pointer_v1::ZwlrVirtualPointerV1,
};

use super::portal::Portal;
use crate::engine::{Backend, BackendError};

/// Linux input event code of the left Shift key.
pub(super) const KEY_LEFTSHIFT: u32 = 42;
/// Inactivity after which the compositor reports the user as idle.
const IDLE_THRESHOLD: Duration = Duration::from_secs(1);
/// Scroll distance that compositors use for one wheel notch.
const NOTCH: f64 = 15.0;
/// Keymap with only a Shift key. XKB keycodes are input codes plus 8.
const KEYMAP: &str = r#"xkb_keymap {
xkb_keycodes "grinkeeper" { minimum = 8; maximum = 255; <LFSH> = 50; };
xkb_types "grinkeeper" { include "complete" };
xkb_compatibility "grinkeeper" { include "complete" };
xkb_symbols "grinkeeper" { key <LFSH> { [ Shift_L ] }; modifier_map Shift { <LFSH> }; };
};
"#;

fn failed(error: impl Display) -> BackendError {
    BackendError::Temporary(format!("Wayland error: {error}"))
}

pub struct WaylandBackend {
    idle: IdleSource,
    input: InputSink,
}

enum IdleSource {
    Compositor(IdleWatcher),
    Mutter(zbus::Connection),
}

enum InputSink {
    Virtual(VirtualInput),
    Portal(Portal),
}

impl WaylandBackend {
    /// May block while the desktop asks the user for permission.
    pub fn connect(portal_token: &Path) -> Result<Self, BackendError> {
        let idle = match IdleWatcher::spawn()? {
            Some(watcher) => IdleSource::Compositor(watcher),
            None => IdleSource::Mutter(connect_to_mutter()?),
        };
        let input = match VirtualInput::connect()? {
            Some(input) => InputSink::Virtual(input),
            None => InputSink::Portal(Portal::connect(portal_token)?),
        };
        Ok(Self { idle, input })
    }
}

impl Backend for WaylandBackend {
    fn prepare(&mut self) -> Result<(), BackendError> {
        Ok(())
    }

    fn idle_time(&mut self) -> Result<Duration, BackendError> {
        match &self.idle {
            IdleSource::Compositor(watcher) => watcher.idle_time(),
            IdleSource::Mutter(connection) => mutter_idle_time(connection).map_err(failed),
        }
    }

    fn move_mouse(&mut self, dx: i32, dy: i32) -> Result<(), BackendError> {
        // The position is unknown here; the compositor stops at the edges.
        match &mut self.input {
            InputSink::Virtual(input) => input.move_mouse(dx, dy),
            InputSink::Portal(portal) => portal.move_mouse(dx, dy),
        }
    }

    fn scroll(&mut self) -> Result<(), BackendError> {
        match &mut self.input {
            InputSink::Virtual(input) => input.scroll(),
            InputSink::Portal(portal) => portal.scroll(),
        }
    }

    fn tap_shift(&mut self) -> Result<(), BackendError> {
        match &mut self.input {
            InputSink::Virtual(input) => input.tap_shift(),
            InputSink::Portal(portal) => portal.tap_shift(),
        }
    }
}

fn connect_to_mutter() -> Result<zbus::Connection, BackendError> {
    let connection = zbus::block_on(zbus::Connection::session()).map_err(failed)?;
    mutter_idle_time(&connection).map_err(|_| {
        BackendError::Permanent("This Wayland desktop does not report idle time".into())
    })?;
    Ok(connection)
}

fn mutter_idle_time(connection: &zbus::Connection) -> zbus::Result<Duration> {
    let milliseconds: u64 = zbus::block_on(connection.call_method(
        Some("org.gnome.Mutter.IdleMonitor"),
        "/org/gnome/Mutter/IdleMonitor/Core",
        Some("org.gnome.Mutter.IdleMonitor"),
        "GetIdletime",
        &(),
    ))?
    .body()
    .deserialize()?;
    Ok(Duration::from_millis(milliseconds))
}

fn open<S>() -> Result<(Connection, GlobalList, EventQueue<S>), BackendError>
where
    S: Dispatch<wl_registry::WlRegistry, GlobalListContents> + 'static,
{
    let connection = Connection::connect_to_env().map_err(failed)?;
    let (globals, queue) = registry_queue_init::<S>(&connection).map_err(failed)?;
    Ok((connection, globals, queue))
}

/// State shared with the watcher thread.
#[derive(Debug, Clone, Copy)]
enum Activity {
    Active,
    IdleSince(Instant),
    Disconnected,
}

/// Follows idle events on its own thread, so each one is timed on arrival.
struct IdleWatcher {
    activity: Arc<Mutex<Activity>>,
}

struct IdleEvents {
    activity: Arc<Mutex<Activity>>,
}

impl IdleEvents {
    fn set(&self, activity: Activity) {
        *self.activity.lock().unwrap_or_else(PoisonError::into_inner) = activity;
    }
}

impl IdleWatcher {
    /// Returns `None` if the compositor does not support idle events.
    fn spawn() -> Result<Option<Self>, BackendError> {
        let (sender, receiver) = mpsc::channel();
        thread::Builder::new()
            .name("wayland-idle".into())
            .spawn(move || {
                let (mut queue, mut events) = match Self::subscribe() {
                    Ok(Some((queue, events))) => {
                        let activity = Arc::clone(&events.activity);
                        // The receiver waits for exactly this message.
                        if sender.send(Ok(Some(Self { activity }))).is_err() {
                            return;
                        }
                        (queue, events)
                    }
                    result => {
                        let _ = sender.send(result.map(|_| None));
                        return;
                    }
                };
                while queue.blocking_dispatch(&mut events).is_ok() {}
                events.set(Activity::Disconnected);
            })
            .map_err(failed)?;
        receiver.recv().map_err(failed)?
    }

    fn subscribe() -> Result<Option<(EventQueue<IdleEvents>, IdleEvents)>, BackendError> {
        let (_connection, globals, mut queue) = open::<IdleEvents>()?;
        let handle = queue.handle();
        let Ok(notifier) = globals.bind::<ExtIdleNotifierV1, _, _>(&handle, 1..=2, ()) else {
            return Ok(None);
        };
        let seat: wl_seat::WlSeat = globals.bind(&handle, 1..=1, ()).map_err(failed)?;
        let threshold = IDLE_THRESHOLD.as_millis() as u32;
        // Version 2 can ignore idle inhibitors, such as a playing video.
        if wayland_client::Proxy::version(&notifier) >= 2 {
            notifier.get_input_idle_notification(threshold, &seat, &handle, ());
        } else {
            notifier.get_idle_notification(threshold, &seat, &handle, ());
        }
        let mut events = IdleEvents {
            activity: Arc::new(Mutex::new(Activity::Active)),
        };
        queue.roundtrip(&mut events).map_err(failed)?;
        Ok(Some((queue, events)))
    }

    fn idle_time(&self) -> Result<Duration, BackendError> {
        let activity = *self.activity.lock().unwrap_or_else(PoisonError::into_inner);
        match activity {
            Activity::Active => Ok(Duration::ZERO),
            Activity::IdleSince(start) => Ok(start.elapsed() + IDLE_THRESHOLD),
            Activity::Disconnected => Err(failed("connection lost")),
        }
    }
}

impl Dispatch<ExtIdleNotificationV1, ()> for IdleEvents {
    fn event(
        state: &mut Self,
        _: &ExtIdleNotificationV1,
        event: ext_idle_notification_v1::Event,
        (): &(),
        _: &Connection,
        _: &QueueHandle<Self>,
    ) {
        match event {
            ext_idle_notification_v1::Event::Idled => {
                state.set(Activity::IdleSince(Instant::now()));
            }
            ext_idle_notification_v1::Event::Resumed => state.set(Activity::Active),
            _ => {}
        }
    }
}

impl Dispatch<wl_registry::WlRegistry, GlobalListContents> for IdleEvents {
    fn event(
        _: &mut Self,
        _: &wl_registry::WlRegistry,
        _: wl_registry::Event,
        _: &GlobalListContents,
        _: &Connection,
        _: &QueueHandle<Self>,
    ) {
    }
}

delegate_noop!(IdleEvents: ignore wl_seat::WlSeat);
delegate_noop!(IdleEvents: ExtIdleNotifierV1);

/// Virtual mouse and keyboard of wlroots based compositors.
struct VirtualInput {
    queue: EventQueue<Ignore>,
    pointer: ZwlrVirtualPointerV1,
    keyboard: Option<(ZwpVirtualKeyboardManagerV1, wl_seat::WlSeat)>,
    start: Instant,
}

struct Ignore;

impl VirtualInput {
    /// Returns `None` if the compositor has no virtual pointer.
    fn connect() -> Result<Option<Self>, BackendError> {
        let (_connection, globals, queue) = open::<Ignore>()?;
        let handle = queue.handle();
        let Ok(manager) = globals.bind::<ZwlrVirtualPointerManagerV1, _, _>(&handle, 1..=1, ())
        else {
            return Ok(None);
        };
        let seat: wl_seat::WlSeat = globals.bind(&handle, 1..=1, ()).map_err(failed)?;
        let pointer = manager.create_virtual_pointer(Some(&seat), &handle, ());
        let keyboard = globals.bind(&handle, 1..=1, ()).ok();
        let mut input = Self {
            queue,
            pointer,
            keyboard: keyboard.map(|manager| (manager, seat)),
            start: Instant::now(),
        };
        input.sync()?;
        Ok(Some(input))
    }

    /// Waits until the compositor has handled all requests.
    fn sync(&mut self) -> Result<(), BackendError> {
        self.queue.roundtrip(&mut Ignore).map_err(failed)?;
        Ok(())
    }

    /// Event time in milliseconds. Wraps around, as the protocol allows.
    fn time(&self) -> u32 {
        self.start.elapsed().as_millis() as u32
    }

    fn move_mouse(&mut self, dx: i32, dy: i32) -> Result<(), BackendError> {
        self.pointer.motion(self.time(), dx.into(), dy.into());
        self.pointer.frame();
        self.sync()
    }

    fn scroll(&mut self) -> Result<(), BackendError> {
        self.pointer.axis_source(wl_pointer::AxisSource::Wheel);
        self.pointer.axis_discrete(
            self.time(),
            wl_pointer::Axis::VerticalScroll,
            2.0 * NOTCH,
            2,
        );
        self.pointer.frame();
        self.sync()
    }

    fn tap_shift(&mut self) -> Result<(), BackendError> {
        let Some((manager, seat)) = &self.keyboard else {
            return Err(BackendError::Permanent(
                "This Wayland desktop does not allow simulated keys, use the mouse mode".into(),
            ));
        };
        let mut keymap = tempfile::tempfile().map_err(failed)?;
        keymap.write_all(KEYMAP.as_bytes()).map_err(failed)?;
        // The protocol expects a terminating zero.
        keymap.write_all(&[0]).map_err(failed)?;
        keymap.rewind().map_err(failed)?;

        // Exists only for the key press, so it does not affect the layout.
        let keyboard = manager.create_virtual_keyboard(seat, &self.queue.handle(), ());
        let xkb_v1 = 1;
        keyboard.keymap(xkb_v1, keymap.as_fd(), KEYMAP.len() as u32 + 1);
        keyboard.key(self.time(), KEY_LEFTSHIFT, 1);
        keyboard.key(self.time(), KEY_LEFTSHIFT, 0);
        keyboard.destroy();
        self.sync()
    }
}

impl Dispatch<wl_registry::WlRegistry, GlobalListContents> for Ignore {
    fn event(
        _: &mut Self,
        _: &wl_registry::WlRegistry,
        _: wl_registry::Event,
        _: &GlobalListContents,
        _: &Connection,
        _: &QueueHandle<Self>,
    ) {
    }
}

delegate_noop!(Ignore: ignore wl_seat::WlSeat);
delegate_noop!(Ignore: ZwlrVirtualPointerManagerV1);
delegate_noop!(Ignore: ZwlrVirtualPointerV1);
delegate_noop!(Ignore: ZwpVirtualKeyboardManagerV1);
delegate_noop!(Ignore: ZwpVirtualKeyboardV1);
