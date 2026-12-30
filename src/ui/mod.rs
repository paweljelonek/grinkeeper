//! Windows, each running in its own process.

mod about;
mod position;
mod settings;
mod theme;

use std::error::Error;
use std::io::{self, StdinLock};
use std::sync::mpsc::{self, Receiver};
use std::thread;

use eframe::egui::{Context, Ui, ViewportBuilder};

use crate::config::Theme;
use crate::icon;
use crate::ipc::{self, FromWindow, ToWindow, WindowKind};
use crate::paths::Paths;
use position::{Keeper, Position};

const SETTINGS_SIZE: [f32; 2] = [430.0, 400.0];
const ABOUT_SIZE: [f32; 2] = [430.0, 280.0];

type WindowError = Box<dyn Error + Send + Sync>;

pub fn run(kind: WindowKind) -> Result<(), Box<dyn Error>> {
    match kind {
        WindowKind::Settings => {
            let Some(ToWindow::Init { form, status }) = ipc::read(&mut io::stdin().lock())? else {
                return Err("the settings window is opened from the tray menu".into());
            };
            let theme = form.settings.theme;
            let title = "Grinkeeper - Configuration";
            open(kind, title, SETTINGS_SIZE, theme, |_, messages| {
                Ok(Box::new(settings::SettingsWindow::new(
                    form,
                    status,
                    messages,
                    Box::new(io::stdout()),
                )))
            })
        }
        WindowKind::About => {
            let Some(ToWindow::Theme(theme)) = ipc::read(&mut io::stdin().lock())? else {
                return Err("the about window is opened from the tray menu".into());
            };
            open(
                kind,
                "About Grinkeeper",
                ABOUT_SIZE,
                theme,
                |context, messages| Ok(Box::new(about::AboutWindow::new(context, messages)?)),
            )
        }
    }
}

fn open(
    kind: WindowKind,
    title: &str,
    size: [f32; 2],
    theme: Theme,
    make: impl FnOnce(&Context, Receiver<ToWindow>) -> Result<Box<dyn eframe::App>, WindowError>,
) -> Result<(), Box<dyn Error>> {
    let path = Paths::for_user()?.window(kind);
    let saved = Position::load(&path);
    let keeper = Keeper::new(path);
    let start = saved.unwrap_or(Position { x: 0.0, y: 0.0 });
    let options = eframe::NativeOptions {
        viewport: ViewportBuilder::default()
            // Corrected once the monitors are known. Without any position here,
            // X11 window managers would choose one.
            .with_position([start.x as f32, start.y as f32])
            .with_app_id(crate::APP_ID)
            .with_icon(eframe::icon_data::from_png_bytes(icon::APP)?)
            .with_inner_size(size)
            .with_resizable(false)
            .with_maximize_button(false),
        #[cfg(target_os = "macos")]
        event_loop_builder: Some(Box::new(|builder| {
            use winit::platform::macos::{ActivationPolicy, EventLoopBuilderExtMacOS};
            builder.with_activation_policy(ActivationPolicy::Accessory);
        })),
        ..Default::default()
    };
    eframe::run_native(
        title,
        options,
        Box::new(|context| {
            if let Some(window) = context.winit_window() {
                position::restore(window, saved);
                keeper.watch(window.clone());
            }
            theme::apply(&context.egui_ctx, theme);
            theme::detect(&context.egui_ctx);
            let messages = receive(context.egui_ctx.clone(), keeper.clone())?;
            let app = make(&context.egui_ctx, messages)?;
            Ok(Box::new(Window { app, keeper }))
        }),
    )?;
    Ok(())
}

/// Saves the position of the window when it closes.
struct Window {
    app: Box<dyn eframe::App>,
    keeper: Keeper,
}

impl eframe::App for Window {
    fn ui(&mut self, ui: &mut Ui, frame: &mut eframe::Frame) {
        self.app.ui(ui, frame);
    }
}

impl Drop for Window {
    fn drop(&mut self) {
        self.keeper.save();
    }
}

/// Reads messages on a thread and wakes the window for each one.
fn receive(context: Context, keeper: Keeper) -> io::Result<Receiver<ToWindow>> {
    let (sender, receiver) = mpsc::channel();
    thread::Builder::new()
        .name("messages".into())
        .spawn(move || {
            let mut stdin: StdinLock<'static> = io::stdin().lock();
            while let Ok(Some(message)) = ipc::read(&mut stdin) {
                if message == ToWindow::Show {
                    // Asked directly: a hidden window may not get new frames.
                    if keeper.has_focus() {
                        continue;
                    }
                    // Few systems let a program bring its window to the current
                    // desktop, but a new window always opens there.
                    keeper.save();
                    if let Err(error) = ipc::write(&mut io::stdout(), &FromWindow::Reopen) {
                        eprintln!("cannot reach the tray process: {error}");
                    }
                    std::process::exit(0);
                } else if sender.send(message).is_err() {
                    return;
                }
                context.request_repaint();
            }
            // The tray process has ended.
            keeper.save();
            std::process::exit(0);
        })?;
    Ok(receiver)
}
