//! Connects the app logic to the real system.

use std::io::BufReader;
use std::process::{Child, ChildStdin, Command, Stdio};
use std::sync::Arc;
use std::{io, thread};

use crate::app::{App, Event, Host};
use crate::autostart::Autostart;
use crate::backend::SystemBackend;
use crate::config::Settings;
use crate::engine::SystemClock;
use crate::ipc::{self, ToWindow, WindowKind};
use crate::paths::Paths;
use crate::runner::Runner;

/// Passes an event to the main loop from any thread.
pub type EventSender = Arc<dyn Fn(Event) + Send + Sync>;

pub struct SystemHost {
    paths: Paths,
    autostart: Autostart,
    runner: Runner,
    windows: Vec<(WindowKind, ChildStdin)>,
    events: EventSender,
}

/// Loads the settings and starts the app.
pub fn start(paths: &Paths, events: EventSender) -> io::Result<App<SystemHost>> {
    // Without this, macOS shows notifications as coming from Finder. It fails
    // when the program does not run from its app bundle.
    #[cfg(target_os = "macos")]
    if let Err(error) = notify_rust::set_application(crate::APP_ID) {
        eprintln!("notifications will not show the app name: {error}");
    }

    let settings = Settings::load(&paths.config);
    let backend_paths = paths.clone();
    let engine_events = Arc::clone(&events);
    let host = SystemHost {
        paths: paths.clone(),
        autostart: Autostart::for_user()?,
        runner: Runner::spawn(
            move || SystemBackend::new(&backend_paths),
            || SystemClock,
            settings.clone(),
            move |event| engine_events(Event::Engine(event)),
        )?,
        windows: Vec::new(),
        events,
    };
    Ok(App::new(host, settings))
}

impl SystemHost {
    fn spawn_window(&self, kind: WindowKind) -> io::Result<ChildStdin> {
        let mut child = Command::new(std::env::current_exe()?)
            .args(["--window", &kind.to_string()])
            .stdin(Stdio::piped())
            .stdout(Stdio::piped())
            .spawn()?;
        let stdin = child
            .stdin
            .take()
            .ok_or_else(|| io::Error::other("no pipe to the window"))?;
        let events = Arc::clone(&self.events);
        thread::Builder::new()
            .name(format!("window-{kind}"))
            .spawn(move || {
                forward_messages(kind, &mut child, &events);
                if let Err(error) = child.wait() {
                    eprintln!("cannot wait for the {kind} window: {error}");
                }
                events(Event::WindowClosed(kind));
            })?;
        Ok(stdin)
    }
}

/// Forwards messages until the window closes.
fn forward_messages(kind: WindowKind, child: &mut Child, events: &EventSender) {
    let Some(stdout) = child.stdout.take() else {
        return;
    };
    let mut reader = BufReader::new(stdout);
    loop {
        match ipc::read(&mut reader) {
            Ok(Some(message)) => events(Event::Window(kind, message)),
            Ok(None) => return,
            Err(error) => {
                eprintln!("bad message from the {kind} window: {error}");
                return;
            }
        }
    }
}

impl Host for SystemHost {
    fn start_engine(&mut self) {
        self.runner.start();
    }

    fn stop_engine(&mut self) {
        self.runner.stop();
    }

    fn configure_engine(&mut self, settings: &Settings) {
        self.runner.configure(settings.clone());
    }

    fn save_settings(&mut self, settings: &Settings) -> Result<(), String> {
        settings
            .save(&self.paths.config)
            .map_err(|error| error.to_string())
    }

    fn launch_at_login(&mut self) -> bool {
        self.autostart.is_enabled()
    }

    fn set_launch_at_login(&mut self, enabled: bool) -> Result<(), String> {
        self.autostart
            .set_enabled(enabled)
            .map_err(|error| format!("Cannot change launch at login: {error}"))
    }

    fn open_window(&mut self, kind: WindowKind) -> bool {
        if self.windows.iter().any(|(open, _)| *open == kind) {
            return false;
        }
        match self.spawn_window(kind) {
            Ok(stdin) => self.windows.push((kind, stdin)),
            Err(error) => self.notify(&format!("Cannot open the window: {error}")),
        }
        true
    }

    fn window_closed(&mut self, kind: WindowKind) {
        self.windows.retain(|(open, _)| *open != kind);
    }

    fn send(&mut self, kind: WindowKind, message: ToWindow) {
        let window = self.windows.iter_mut().find(|(open, _)| *open == kind);
        if let Some((_, stdin)) = window
            && let Err(error) = ipc::write(stdin, &message)
        {
            // The window is closing; its reader thread reports that.
            eprintln!("cannot reach the {kind} window: {error}");
        }
    }

    fn notify(&mut self, text: &str) {
        let text = text.to_owned();
        // Some systems block until the notification is handled.
        let result = thread::Builder::new()
            .name("notification".into())
            .spawn(move || {
                let result = notify_rust::Notification::new()
                    .appname(crate::NAME)
                    .summary(crate::NAME)
                    .body(&text)
                    .icon(crate::APP_ID)
                    .show();
                if let Err(error) = result {
                    eprintln!("cannot show a notification: {error}");
                }
            });
        if let Err(error) = result {
            eprintln!("cannot show a notification: {error}");
        }
    }
}
