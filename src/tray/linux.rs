//! StatusNotifierItem tray over D-Bus.

use std::error::Error;
use std::sync::Arc;
use std::sync::mpsc::{self, RecvTimeoutError, Sender};
use std::time::{Duration, Instant};

use ksni::blocking::{Handle, TrayMethods};
use ksni::menu::{RadioGroup, RadioItem, StandardItem, Submenu};
use ksni::{MenuItem, ToolTip};

use crate::app::{Event, TrayState};
use crate::config::Mode;
use crate::paths::Paths;
use crate::{host, icon};

/// Time for the desktop to finish loading after login.
const TRAY_GRACE: Duration = Duration::from_secs(15);

#[derive(Clone)]
struct Tray {
    state: TrayState,
    events: Sender<Event>,
}

impl Tray {
    fn send(&self, event: Event) {
        // Fails only while the program is ending.
        let _ = self.events.send(event);
    }

    fn item(label: impl Into<String>, event: Event) -> MenuItem<Self> {
        StandardItem {
            label: label.into(),
            activate: Box::new(move |tray: &mut Self, _| tray.send(event.clone())),
            ..Default::default()
        }
        .into()
    }
}

impl ksni::Tray for Tray {
    fn id(&self) -> String {
        "grinkeeper".into()
    }

    fn title(&self) -> String {
        crate::NAME.into()
    }

    fn icon_pixmap(&self) -> Vec<ksni::Icon> {
        let Ok(mut image) = icon::tray(self.state.is_active()) else {
            return Vec::new();
        };
        for pixel in image.rgba.as_chunks_mut::<4>().0 {
            // RGBA to ARGB.
            pixel.rotate_right(1);
        }
        vec![ksni::Icon {
            width: image.width as i32,
            height: image.height as i32,
            data: image.rgba,
        }]
    }

    fn tool_tip(&self) -> ToolTip {
        ToolTip {
            title: self.state.tooltip(),
            ..Default::default()
        }
    }

    fn activate(&mut self, _: i32, _: i32, _: Option<String>) {
        self.send(Event::Configure);
    }

    fn tray_available(&self) {
        self.send(Event::TrayFound);
    }

    fn menu(&self) -> Vec<MenuItem<Self>> {
        let modes = RadioGroup {
            selected: Mode::ALL
                .iter()
                .position(|mode| *mode == self.state.mode)
                .unwrap_or_default(),
            select: Box::new(|tray: &mut Self, index, _| {
                if let Some(mode) = Mode::ALL.get(index) {
                    tray.send(Event::SetMode(*mode));
                }
            }),
            options: Mode::ALL
                .iter()
                .map(|mode| RadioItem {
                    label: mode.to_string(),
                    ..Default::default()
                })
                .collect(),
        };
        vec![
            Self::item("Configure...", Event::Configure),
            MenuItem::Separator,
            Self::item(self.state.toggle_label(), Event::Toggle),
            Submenu {
                label: "Mode".into(),
                submenu: vec![modes.into()],
                ..Default::default()
            }
            .into(),
            MenuItem::Separator,
            Self::item(super::about_label(), Event::About),
            Self::item("Quit", Event::Quit),
        ]
    }
}

/// Shows the tray icon. The time is set if the desktop has no tray yet.
fn show(tray: &Tray) -> Result<(Handle<Tray>, Option<Instant>), ksni::Error> {
    match tray.clone().spawn() {
        Ok(handle) => Ok((handle, None)),
        Err(ksni::Error::NoWatcher | ksni::Error::NoHost) => {
            let handle = tray.clone().assume_sni_available(true).spawn()?;
            Ok((handle, Some(Instant::now() + TRAY_GRACE)))
        }
        Err(error) => Err(error),
    }
}

pub fn run(paths: &Paths) -> Result<(), Box<dyn Error>> {
    let (sender, events) = mpsc::channel();
    let host_events = sender.clone();
    let mut app = host::start(
        paths,
        Arc::new(move |event| {
            let _ = host_events.send(event);
        }),
    )?;
    let tray = Tray {
        state: app.tray_state(),
        events: sender,
    };
    let (handle, mut deadline) = match show(&tray) {
        Ok((handle, deadline)) => (Some(handle), deadline),
        Err(error) => {
            eprintln!("cannot create the tray icon: {error}");
            (None, Some(Instant::now()))
        }
    };
    let mut shown = app.tray_state();
    loop {
        let event = match deadline {
            Some(time) => events.recv_timeout(time.saturating_duration_since(Instant::now())),
            None => events.recv().map_err(RecvTimeoutError::from),
        };
        let event = match event {
            Ok(event) => event,
            Err(RecvTimeoutError::Timeout) => Event::TrayMissing,
            Err(RecvTimeoutError::Disconnected) => return Ok(()),
        };
        if matches!(event, Event::TrayMissing | Event::TrayFound) {
            deadline = None;
        }
        if !app.handle(event) {
            return Ok(());
        }
        let state = app.tray_state();
        if state != shown {
            shown = state.clone();
            if let Some(handle) = &handle {
                handle.update(|tray| tray.state = state);
            }
        }
    }
}
