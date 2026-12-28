//! Tray for Windows and macOS.

use std::error::Error;
use std::sync::Arc;

use tray_icon::menu::{CheckMenuItem, Menu, MenuEvent, MenuItem, PredefinedMenuItem, Submenu};
use tray_icon::{Icon, TrayIcon, TrayIconBuilder};
use winit::application::ApplicationHandler;
use winit::event::{StartCause, WindowEvent};
use winit::event_loop::{ActiveEventLoop, EventLoop};
use winit::window::WindowId;

use crate::app::{App, Event, TrayState};
use crate::config::Mode;
use crate::host::{self, SystemHost};
use crate::icon;
use crate::paths::Paths;

const CONFIGURE: &str = "configure";
const TOGGLE: &str = "toggle";
const ABOUT: &str = "about";
const QUIT: &str = "quit";

fn menu_event(id: &str) -> Option<Event> {
    match id {
        CONFIGURE => Some(Event::Configure),
        TOGGLE => Some(Event::Toggle),
        ABOUT => Some(Event::About),
        QUIT => Some(Event::Quit),
        mode => Mode::ALL
            .into_iter()
            .find(|candidate| candidate.to_string() == mode)
            .map(Event::SetMode),
    }
}

struct Tray {
    icon: TrayIcon,
    toggle: MenuItem,
    modes: Vec<(Mode, CheckMenuItem)>,
}

impl Tray {
    fn new(state: &TrayState) -> Result<Self, Box<dyn Error>> {
        let toggle = MenuItem::with_id(TOGGLE, state.toggle_label(), true, None);
        let modes: Vec<_> = Mode::ALL
            .into_iter()
            .map(|mode| {
                let name = mode.to_string();
                let item =
                    CheckMenuItem::with_id(name.as_str(), &name, true, mode == state.mode, None);
                (mode, item)
            })
            .collect();
        let mode_menu = Submenu::new("Mode", true);
        for (_, item) in &modes {
            mode_menu.append(item)?;
        }
        let menu = Menu::new();
        menu.append_items(&[
            &MenuItem::with_id(CONFIGURE, "Configure...", true, None),
            &PredefinedMenuItem::separator(),
            &toggle,
            &mode_menu,
            &PredefinedMenuItem::separator(),
            &MenuItem::with_id(ABOUT, super::about_label(), true, None),
            &MenuItem::with_id(QUIT, "Quit", true, None),
        ])?;
        let icon = TrayIconBuilder::new()
            .with_menu(Box::new(menu))
            .with_menu_on_left_click(cfg!(target_os = "macos"))
            .with_icon(load_icon(state)?)
            .with_tooltip(state.tooltip())
            .build()?;
        Ok(Self {
            icon,
            toggle,
            modes,
        })
    }

    fn update(&self, state: &TrayState) -> Result<(), Box<dyn Error>> {
        self.toggle.set_text(state.toggle_label());
        for (mode, item) in &self.modes {
            item.set_checked(*mode == state.mode);
        }
        self.icon.set_icon(Some(load_icon(state)?))?;
        self.icon.set_tooltip(Some(state.tooltip()))?;
        Ok(())
    }
}

fn load_icon(state: &TrayState) -> Result<Icon, Box<dyn Error>> {
    let image = icon::tray(state.is_active())?;
    Ok(Icon::from_rgba(image.rgba, image.width, image.height)?)
}

struct Main {
    app: App<SystemHost>,
    tray: Option<Tray>,
    error: Option<Box<dyn Error>>,
}

impl ApplicationHandler<Event> for Main {
    fn new_events(&mut self, event_loop: &ActiveEventLoop, cause: StartCause) {
        // macOS allows a tray icon only once the loop is running.
        if cause == StartCause::Init {
            match Tray::new(&self.app.tray_state()) {
                Ok(tray) => self.tray = Some(tray),
                Err(error) => {
                    self.error = Some(error);
                    event_loop.exit();
                }
            }
        }
    }

    fn resumed(&mut self, _: &ActiveEventLoop) {}

    fn window_event(&mut self, _: &ActiveEventLoop, _: WindowId, _: WindowEvent) {}

    fn user_event(&mut self, event_loop: &ActiveEventLoop, event: Event) {
        if !self.app.handle(event) {
            event_loop.exit();
            return;
        }
        // Always updated: a click on a checked mode unchecks its menu item.
        if let Some(tray) = &self.tray
            && let Err(error) = tray.update(&self.app.tray_state())
        {
            eprintln!("cannot update the tray icon: {error}");
        }
    }
}

pub fn run(paths: &Paths) -> Result<(), Box<dyn Error>> {
    let mut builder = EventLoop::<Event>::with_user_event();
    #[cfg(target_os = "macos")]
    {
        use winit::platform::macos::{ActivationPolicy, EventLoopBuilderExtMacOS};
        // No Dock icon and no menu bar.
        builder
            .with_activation_policy(ActivationPolicy::Accessory)
            .with_default_menu(false);
    }
    let event_loop = builder.build()?;

    let proxy = event_loop.create_proxy();
    let events: host::EventSender = Arc::new(move |event| {
        // Fails only while the program is ending.
        let _ = proxy.send_event(event);
    });
    let menu_events = Arc::clone(&events);
    MenuEvent::set_event_handler(Some(Arc::new(move |event: MenuEvent| {
        if let Some(event) = menu_event(event.id().as_ref()) {
            menu_events(event);
        }
    })));
    #[cfg(windows)]
    {
        use tray_icon::{MouseButton, MouseButtonState, TrayIconEvent};
        let click_events = Arc::clone(&events);
        TrayIconEvent::set_event_handler(Some(move |event| {
            if let TrayIconEvent::Click {
                button: MouseButton::Left,
                button_state: MouseButtonState::Up,
                ..
            } = event
            {
                click_events(Event::Configure);
            }
        }));
    }

    let mut main = Main {
        app: host::start(paths, events)?,
        tray: None,
        error: None,
    };
    event_loop.run_app(&mut main)?;
    main.error.map_or(Ok(()), Err)
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn every_menu_id_has_an_event() {
        for id in [CONFIGURE, TOGGLE, ABOUT, QUIT] {
            assert!(menu_event(id).is_some(), "{id}");
        }
        for mode in Mode::ALL {
            assert_eq!(menu_event(&mode.to_string()), Some(Event::SetMode(mode)));
        }
        assert_eq!(menu_event("other"), None);
    }
}
