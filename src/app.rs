//! Reacts to events from the tray, the engine and the windows.

use crate::config::{Mode, Settings};
use crate::engine::Status;
use crate::ipc::{Form, FromWindow, ToWindow, WindowKind};
use crate::runner::EngineEvent;

#[derive(Debug, Clone, PartialEq, Eq)]
pub enum Event {
    Configure,
    Toggle,
    SetMode(Mode),
    About,
    Quit,
    /// The desktop has no place to show the tray icon.
    TrayMissing,
    TrayFound,
    Engine(EngineEvent),
    Window(WindowKind, FromWindow),
    WindowClosed(WindowKind),
}

/// Everything the app does to the outside world.
pub trait Host {
    fn start_engine(&mut self);
    fn stop_engine(&mut self);
    fn configure_engine(&mut self, settings: &Settings);
    fn save_settings(&mut self, settings: &Settings) -> Result<(), String>;
    fn launch_at_login(&mut self) -> bool;
    fn set_launch_at_login(&mut self, enabled: bool) -> Result<(), String>;
    /// Opens a window. Returns `false` if it is already open.
    fn open_window(&mut self, kind: WindowKind) -> bool;
    /// Called after a window has closed.
    fn window_closed(&mut self, kind: WindowKind);
    /// Sends a message to a window. Does nothing if it is closed.
    fn send(&mut self, kind: WindowKind, message: ToWindow);
    fn notify(&mut self, text: &str);
}

/// What the tray icon and menu show.
#[derive(Debug, Clone, PartialEq, Eq)]
pub struct TrayState {
    pub mode: Mode,
    pub status: Status,
}

impl TrayState {
    /// Whether to show the active icon.
    pub fn is_active(&self) -> bool {
        self.status.running && self.status.problem.is_none()
    }

    pub fn toggle_label(&self) -> &'static str {
        if self.status.running {
            "Pause"
        } else {
            "Start"
        }
    }

    pub fn tooltip(&self) -> String {
        let state = match &self.status.problem {
            Some(problem) => problem,
            None if self.status.running => "running",
            None => "paused",
        };
        format!("{} - {state}", crate::NAME)
    }
}

pub struct App<H> {
    host: H,
    settings: Settings,
    status: Status,
    has_tray: bool,
}

impl<H: Host> App<H> {
    /// Starts the engine too if the settings ask for it.
    pub fn new(mut host: H, settings: Settings) -> Self {
        if settings.start_on_launch {
            host.start_engine();
        }
        Self {
            host,
            settings,
            status: Status::default(),
            has_tray: true,
        }
    }

    pub fn tray_state(&self) -> TrayState {
        TrayState {
            mode: self.settings.mode,
            status: self.status.clone(),
        }
    }

    /// Handles one event. Returns `false` when the program should end.
    #[must_use]
    pub fn handle(&mut self, event: Event) -> bool {
        match event {
            Event::Configure => self.open_settings(),
            Event::Toggle | Event::Window(_, FromWindow::Toggle) => {
                if self.status.running {
                    self.host.stop_engine();
                } else {
                    self.host.start_engine();
                }
            }
            Event::SetMode(mode) => {
                self.settings.mode = mode;
                self.host.configure_engine(&self.settings);
                if let Err(error) = self.host.save_settings(&self.settings) {
                    self.host.notify(&format!("Cannot save settings: {error}"));
                }
            }
            Event::About => {
                let message = if self.host.open_window(WindowKind::About) {
                    ToWindow::Theme(self.settings.theme)
                } else {
                    ToWindow::Focus
                };
                self.host.send(WindowKind::About, message);
            }
            Event::Quit => return false,
            Event::TrayMissing => {
                self.has_tray = false;
                self.host
                    .notify("No system tray found. Closing the settings window will quit the app.");
                self.open_settings();
            }
            Event::TrayFound => self.has_tray = true,
            Event::Engine(EngineEvent::Status(status)) => {
                // Temporary problems, such as a locked screen, only change the icon.
                if let Some(problem) = &status.problem
                    && !status.running
                {
                    self.host.notify(problem);
                }
                self.host
                    .send(WindowKind::Settings, ToWindow::Status(status.clone()));
                self.status = status;
            }
            Event::Engine(EngineEvent::Acted(mode)) => {
                if self.settings.notify {
                    self.host.notify(action_text(mode));
                }
            }
            Event::Window(_, FromWindow::Save(form)) => {
                let old_theme = self.settings.theme;
                let error = self.save(form).err();
                self.host.send(WindowKind::Settings, ToWindow::Saved(error));
                if self.settings.theme != old_theme {
                    let message = ToWindow::Theme(self.settings.theme);
                    self.host.send(WindowKind::About, message);
                }
            }
            Event::WindowClosed(kind) => {
                self.host.window_closed(kind);
                // Without a tray there is no other way to reach the app.
                return self.has_tray || kind != WindowKind::Settings;
            }
        }
        true
    }

    fn open_settings(&mut self) {
        let message = if self.host.open_window(WindowKind::Settings) {
            ToWindow::Init {
                form: Form {
                    settings: self.settings.clone(),
                    launch_at_login: self.host.launch_at_login(),
                },
                status: self.status.clone(),
            }
        } else {
            ToWindow::Focus
        };
        self.host.send(WindowKind::Settings, message);
    }

    fn save(&mut self, form: Form) -> Result<(), String> {
        let settings = form.settings.validated();
        self.host.save_settings(&settings)?;
        self.host.configure_engine(&settings);
        self.settings = settings;
        if form.launch_at_login != self.host.launch_at_login() {
            self.host.set_launch_at_login(form.launch_at_login)?;
        }
        Ok(())
    }
}

fn action_text(mode: Mode) -> &'static str {
    match mode {
        Mode::Mouse => "Mouse moved",
        Mode::Keyboard => "Shift key pressed",
        Mode::Both => "Mouse moved and Shift key pressed",
        Mode::Scroll => "Mouse wheel scrolled",
    }
}

#[cfg(test)]
mod tests {
    use super::*;
    use crate::config::Theme;

    #[derive(Default)]
    struct FakeHost {
        running: bool,
        engine_settings: Option<Settings>,
        saved: Option<Settings>,
        save_error: Option<String>,
        login: bool,
        open: Vec<WindowKind>,
        sent: Vec<(WindowKind, ToWindow)>,
        notifications: Vec<String>,
    }

    impl Host for FakeHost {
        fn start_engine(&mut self) {
            self.running = true;
        }
        fn stop_engine(&mut self) {
            self.running = false;
        }
        fn configure_engine(&mut self, settings: &Settings) {
            self.engine_settings = Some(settings.clone());
        }
        fn save_settings(&mut self, settings: &Settings) -> Result<(), String> {
            if let Some(error) = &self.save_error {
                return Err(error.clone());
            }
            self.saved = Some(settings.clone());
            Ok(())
        }
        fn launch_at_login(&mut self) -> bool {
            self.login
        }
        fn set_launch_at_login(&mut self, enabled: bool) -> Result<(), String> {
            self.login = enabled;
            Ok(())
        }
        fn open_window(&mut self, kind: WindowKind) -> bool {
            let closed = !self.open.contains(&kind);
            if closed {
                self.open.push(kind);
            }
            closed
        }
        fn window_closed(&mut self, kind: WindowKind) {
            self.open.retain(|open| *open != kind);
        }
        fn send(&mut self, kind: WindowKind, message: ToWindow) {
            self.sent.push((kind, message));
        }
        fn notify(&mut self, text: &str) {
            self.notifications.push(text.into());
        }
    }

    fn app() -> App<FakeHost> {
        App::new(FakeHost::default(), Settings::default())
    }

    fn status(running: bool, problem: Option<&str>) -> Event {
        Event::Engine(EngineEvent::Status(Status {
            running,
            problem: problem.map(Into::into),
        }))
    }

    #[test]
    fn start_on_launch_is_respected() {
        assert!(app().host.running);
        let settings = Settings {
            start_on_launch: false,
            ..Settings::default()
        };
        assert!(!App::new(FakeHost::default(), settings).host.running);
    }

    #[test]
    fn toggle_follows_the_reported_status() {
        let mut app = app();
        assert!(app.handle(status(true, None)));
        assert_eq!(app.tray_state().toggle_label(), "Pause");
        assert!(app.handle(Event::Toggle));
        assert!(!app.host.running);
        assert!(app.handle(status(false, None)));
        assert_eq!(app.tray_state().toggle_label(), "Start");
        assert!(app.handle(Event::Window(WindowKind::Settings, FromWindow::Toggle)));
        assert!(app.host.running);
    }

    #[test]
    fn mode_from_the_tray_is_applied_and_saved() {
        let mut app = app();
        assert!(app.handle(Event::SetMode(Mode::Scroll)));
        assert_eq!(app.tray_state().mode, Mode::Scroll);
        assert_eq!(app.host.saved.as_ref().unwrap().mode, Mode::Scroll);
        assert_eq!(
            app.host.engine_settings.as_ref().unwrap().mode,
            Mode::Scroll
        );
    }

    #[test]
    fn settings_window_opens_once() {
        let mut app = app();
        assert!(app.handle(Event::Configure));
        assert!(app.handle(Event::Configure));
        assert_eq!(app.host.open, [WindowKind::Settings]);
        assert!(matches!(app.host.sent[0].1, ToWindow::Init { .. }));
        assert_eq!(app.host.sent[1].1, ToWindow::Focus);
        assert!(app.handle(Event::WindowClosed(WindowKind::Settings)));
        assert!(app.handle(Event::Configure));
        assert!(matches!(app.host.sent[2].1, ToWindow::Init { .. }));
    }

    #[test]
    fn about_window_gets_the_theme_first_and_opens_once() {
        let mut app = app();
        app.settings.theme = Theme::Light;
        assert!(app.handle(Event::About));
        assert!(app.handle(Event::About));
        assert_eq!(app.host.open, [WindowKind::About]);
        assert_eq!(
            app.host.sent,
            [
                (WindowKind::About, ToWindow::Theme(Theme::Light)),
                (WindowKind::About, ToWindow::Focus),
            ]
        );
    }

    fn save_theme(app: &mut App<FakeHost>, theme: Theme) {
        let form = Form {
            settings: Settings {
                theme,
                ..Settings::default()
            },
            launch_at_login: false,
        };
        assert!(app.handle(Event::Window(WindowKind::Settings, FromWindow::Save(form))));
    }

    #[test]
    fn saved_theme_reaches_the_about_window_only_when_changed() {
        let changed = (WindowKind::About, ToWindow::Theme(Theme::Light));
        let mut app = app();
        save_theme(&mut app, Theme::System);
        assert_eq!(app.host.sent.len(), 1);
        save_theme(&mut app, Theme::Light);
        assert_eq!(app.host.saved.as_ref().unwrap().theme, Theme::Light);
        assert_eq!(app.host.sent.last(), Some(&changed));
    }

    #[test]
    fn theme_that_was_not_saved_is_not_applied() {
        let mut app = app();
        app.host.save_error = Some("disk full".into());
        save_theme(&mut app, Theme::Dark);
        assert_eq!(app.settings.theme, Theme::System);
        assert_eq!(app.host.sent.len(), 1);
    }

    #[test]
    fn save_applies_everything() {
        let mut app = app();
        let settings = Settings {
            pixels: 5,
            ..Settings::default()
        };
        let form = Form {
            settings: settings.clone(),
            launch_at_login: true,
        };
        assert!(app.handle(Event::Window(WindowKind::Settings, FromWindow::Save(form))));
        assert_eq!(app.host.saved, Some(settings.clone()));
        assert_eq!(app.host.engine_settings, Some(settings));
        assert!(app.host.login);
        assert_eq!(app.host.sent[0].1, ToWindow::Saved(None));
    }

    #[test]
    fn failed_save_changes_nothing_and_is_reported() {
        let mut app = app();
        app.host.save_error = Some("disk full".into());
        let form = Form {
            settings: Settings {
                mode: Mode::Both,
                ..Settings::default()
            },
            launch_at_login: true,
        };
        assert!(app.handle(Event::Window(WindowKind::Settings, FromWindow::Save(form))));
        assert_eq!(app.tray_state().mode, Mode::Mouse);
        assert_eq!(app.host.engine_settings, None);
        assert!(!app.host.login);
        assert_eq!(
            app.host.sent[0].1,
            ToWindow::Saved(Some("disk full".into()))
        );
    }

    #[test]
    fn action_notification_is_optional() {
        let mut app = app();
        let acted = Event::Engine(EngineEvent::Acted(Mode::Mouse));
        assert!(app.handle(acted.clone()));
        assert!(app.host.notifications.is_empty());
        app.settings.notify = true;
        assert!(app.handle(acted));
        assert_eq!(app.host.notifications, ["Mouse moved"]);
    }

    #[test]
    fn a_problem_is_shown_and_announced_when_it_pauses_the_app() {
        let mut app = app();
        assert!(app.handle(status(true, Some("no access"))));
        assert!(app.host.notifications.is_empty());
        assert!(app.handle(status(false, Some("no access"))));
        assert_eq!(app.host.notifications, ["no access"]);
        assert!(!app.tray_state().is_active());
        assert_eq!(app.tray_state().tooltip(), "Grinkeeper - no access");
    }

    #[test]
    fn closing_settings_quits_only_without_a_tray() {
        let mut app = app();
        assert!(app.handle(Event::WindowClosed(WindowKind::Settings)));
        assert!(app.handle(Event::TrayMissing));
        assert_eq!(app.host.open, [WindowKind::Settings]);
        assert!(app.handle(Event::WindowClosed(WindowKind::About)));
        assert!(!app.handle(Event::WindowClosed(WindowKind::Settings)));
        assert!(app.handle(Event::TrayFound));
        assert!(app.handle(Event::WindowClosed(WindowKind::Settings)));
        assert!(!app.handle(Event::Quit));
    }
}
