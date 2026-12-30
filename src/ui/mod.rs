//! Windows, each running in its own process.

mod about;
mod settings;
mod theme;

use std::error::Error;
use std::io::{self, StdinLock};
use std::sync::mpsc::{self, Receiver};
use std::thread;

use eframe::egui::{Context, ViewportBuilder, ViewportCommand};

use crate::config::Theme;
use crate::icon;
use crate::ipc::{self, ToWindow, WindowKind};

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
            open(title, SETTINGS_SIZE, theme, |_, messages| {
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
                "About Grinkeeper",
                ABOUT_SIZE,
                theme,
                |context, messages| Ok(Box::new(about::AboutWindow::new(context, messages)?)),
            )
        }
    }
}

fn open(
    title: &str,
    size: [f32; 2],
    theme: Theme,
    make: impl FnOnce(&Context, Receiver<ToWindow>) -> Result<Box<dyn eframe::App>, WindowError>,
) -> Result<(), Box<dyn Error>> {
    let options = eframe::NativeOptions {
        viewport: ViewportBuilder::default()
            .with_app_id(crate::APP_ID)
            .with_icon(eframe::icon_data::from_png_bytes(icon::APP)?)
            .with_inner_size(size)
            .with_resizable(false)
            .with_maximize_button(false),
        centered: true,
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
            theme::apply(&context.egui_ctx, theme);
            theme::detect(&context.egui_ctx);
            let messages = receive(context.egui_ctx.clone())?;
            make(&context.egui_ctx, messages)
        }),
    )?;
    Ok(())
}

/// Reads messages on a thread and wakes the window for each one.
fn receive(context: Context) -> io::Result<Receiver<ToWindow>> {
    let (sender, receiver) = mpsc::channel();
    thread::Builder::new()
        .name("messages".into())
        .spawn(move || {
            let mut stdin: StdinLock<'static> = io::stdin().lock();
            while let Ok(Some(message)) = ipc::read(&mut stdin) {
                if message == ToWindow::Focus {
                    context.send_viewport_cmd(ViewportCommand::Minimized(false));
                    context.send_viewport_cmd(ViewportCommand::Focus);
                } else if sender.send(message).is_err() {
                    return;
                }
                context.request_repaint();
            }
            // The tray process has ended and there is nothing left to save.
            std::process::exit(0);
        })?;
    Ok(receiver)
}
