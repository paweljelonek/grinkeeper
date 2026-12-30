use std::io::Write;
use std::sync::mpsc::Receiver;

use eframe::egui::{
    self, Align, CentralPanel, ComboBox, DragValue, Layout, Panel, Ui, ViewportCommand,
};

use super::theme;
use crate::config::{IDLE_SECONDS, Mode, PIXELS, Theme};
use crate::engine::Status;
use crate::ipc::{self, Form, FromWindow, ToWindow};

pub struct SettingsWindow {
    form: Form,
    /// The form as the tray process knows it.
    reported: Form,
    status: Status,
    error: Option<String>,
    messages: Receiver<ToWindow>,
    output: Box<dyn Write>,
}

impl SettingsWindow {
    pub fn new(
        form: Form,
        status: Status,
        messages: Receiver<ToWindow>,
        output: Box<dyn Write>,
    ) -> Self {
        Self {
            reported: form.clone(),
            form,
            status,
            error: None,
            messages,
            output,
        }
    }

    fn send(&mut self, message: &FromWindow) {
        if let Err(error) = ipc::write(&mut self.output, message) {
            self.error = Some(format!("Cannot reach {}: {error}", crate::NAME));
        }
    }

    fn form(&mut self, ui: &mut Ui) {
        let settings = &mut self.form.settings;
        egui::Grid::new("values")
            .num_columns(2)
            .spacing([16.0, 10.0])
            .show(ui, |ui| {
                let label = ui.label("Mode");
                ComboBox::from_id_salt("mode")
                    .selected_text(settings.mode.to_string())
                    .show_ui(ui, |ui| {
                        for mode in Mode::ALL {
                            ui.selectable_value(&mut settings.mode, mode, mode.to_string());
                        }
                    })
                    .response
                    .labelled_by(label.id);
                ui.end_row();

                let label = ui.label("Idle interval");
                ui.add(
                    DragValue::new(&mut settings.idle_seconds)
                        .range(IDLE_SECONDS)
                        .suffix(" s"),
                )
                .labelled_by(label.id);
                ui.end_row();

                let label = ui.label("Mouse movement");
                ui.add(
                    DragValue::new(&mut settings.pixels)
                        .range(PIXELS)
                        .speed(0.2)
                        .suffix(" px"),
                )
                .labelled_by(label.id);
                ui.end_row();

                let label = ui.label("Theme");
                let old_theme = settings.theme;
                ComboBox::from_id_salt("theme")
                    .selected_text(settings.theme.to_string())
                    .show_ui(ui, |ui| {
                        for theme in Theme::ALL {
                            ui.selectable_value(&mut settings.theme, theme, theme.to_string());
                        }
                    })
                    .response
                    .labelled_by(label.id);
                if settings.theme != old_theme {
                    theme::apply(ui.ctx(), settings.theme);
                }
                ui.end_row();
            });
        ui.add_space(8.0);
        ui.checkbox(&mut settings.circular, "Circular mouse movement");
        ui.checkbox(&mut settings.start_on_launch, "Start when the app opens");
        ui.checkbox(
            &mut settings.notify,
            "Show a notification after each action",
        );
        ui.checkbox(&mut self.form.launch_at_login, "Launch at login");
    }

    fn status(&self, ui: &mut Ui) {
        ui.label(format!(
            "Status: {}",
            if self.status.running {
                "running"
            } else {
                "paused"
            }
        ));
        for text in [&self.status.problem, &self.error].into_iter().flatten() {
            ui.colored_label(ui.visuals().error_fg_color, text);
        }
        #[cfg(target_os = "macos")]
        if self.status.running
            && self.status.problem.is_some()
            && ui.button("Open System Settings").clicked()
        {
            ui.ctx().open_url(egui::OpenUrl::same_tab(
                "x-apple.systempreferences:com.apple.preference.security?Privacy_Accessibility",
            ));
        }
    }

    fn buttons(&mut self, ui: &mut Ui) {
        ui.horizontal(|ui| {
            let toggle = if self.status.running {
                "Pause"
            } else {
                "Start"
            };
            if ui.button(toggle).clicked() {
                self.send(&FromWindow::Toggle);
            }
            ui.with_layout(Layout::right_to_left(Align::Center), |ui| {
                if ui.button("Save").clicked() {
                    self.error = None;
                    self.send(&FromWindow::Save(self.form.clone()));
                }
                if ui.button("Cancel").clicked() {
                    ui.ctx().send_viewport_cmd(ViewportCommand::Close);
                }
            });
        });
    }
}

impl eframe::App for SettingsWindow {
    fn ui(&mut self, ui: &mut Ui, _: &mut eframe::Frame) {
        while let Ok(message) = self.messages.try_recv() {
            match message {
                ToWindow::Status(status) => self.status = status,
                ToWindow::Saved(None) => ui.ctx().send_viewport_cmd(ViewportCommand::Close),
                ToWindow::Saved(error) => self.error = error,
                ToWindow::Init { .. } | ToWindow::Theme(_) | ToWindow::Show => {}
            }
        }
        Panel::bottom("buttons").show(ui, |ui| {
            ui.add_space(8.0);
            self.buttons(ui);
            ui.add_space(8.0);
        });
        CentralPanel::default().show(ui, |ui| {
            self.form(ui);
            ui.add_space(8.0);
            ui.separator();
            self.status(ui);
        });
        if self.form != self.reported {
            self.reported = self.form.clone();
            self.send(&FromWindow::Draft(self.form.clone()));
        }
    }
}

#[cfg(test)]
mod tests {
    use std::io;
    use std::sync::mpsc::{self, Sender};
    use std::sync::{Arc, Mutex};

    use eframe::egui::accesskit::Role;
    use egui_kittest::Harness;
    use egui_kittest::kittest::Queryable;

    use super::*;
    use crate::config::Settings;

    #[derive(Clone, Default)]
    struct Pipe(Arc<Mutex<Vec<u8>>>);

    impl Write for Pipe {
        fn write(&mut self, bytes: &[u8]) -> io::Result<usize> {
            self.0.lock().unwrap().write(bytes)
        }
        fn flush(&mut self) -> io::Result<()> {
            Ok(())
        }
    }

    impl Pipe {
        fn take(&self) -> Vec<FromWindow> {
            let bytes = std::mem::take(&mut *self.0.lock().unwrap());
            let mut reader = bytes.as_slice();
            std::iter::from_fn(|| ipc::read(&mut reader).unwrap()).collect()
        }

        /// The first message that is not a draft.
        fn next(&self) -> Option<FromWindow> {
            let is_draft = |message: &FromWindow| matches!(message, FromWindow::Draft(_));
            self.take().into_iter().find(|message| !is_draft(message))
        }
    }

    fn window(status: Status) -> (Harness<'static, SettingsWindow>, Sender<ToWindow>, Pipe) {
        let (sender, receiver) = mpsc::channel();
        let pipe = Pipe::default();
        let output = Box::new(pipe.clone());
        let form = Form {
            settings: Settings::default(),
            launch_at_login: false,
        };
        let harness = Harness::builder()
            .with_size(super::super::SETTINGS_SIZE)
            .build_eframe(|_| SettingsWindow::new(form, status, receiver, output));
        (harness, sender, pipe)
    }

    #[test]
    fn save_sends_the_edited_form() {
        let (mut window, _sender, pipe) = window(Status::default());
        window.get_by_label("Launch at login").click();
        window.get_by_label("Circular mouse movement").click();
        window.run();
        window.get_by_label("Save").click();
        window.run();
        let expected = Form {
            settings: Settings {
                circular: true,
                ..Settings::default()
            },
            launch_at_login: true,
        };
        assert_eq!(pipe.next(), Some(FromWindow::Save(expected)));
    }

    fn choose_theme(window: &mut Harness<'static, SettingsWindow>, theme: Theme) {
        window
            .get_by_role_and_label(Role::ComboBox, "Theme")
            .click();
        window.run();
        window
            .get_by_role_and_label(Role::Button, &theme.to_string())
            .click();
        window.run();
    }

    #[test]
    fn chosen_theme_is_previewed_and_saved() {
        let (mut window, _sender, pipe) = window(Status::default());
        choose_theme(&mut window, Theme::Light);
        assert_eq!(window.ctx.theme(), egui::Theme::Light);
        choose_theme(&mut window, Theme::Dark);
        assert_eq!(window.ctx.theme(), egui::Theme::Dark);
        assert_eq!(pipe.next(), None, "a preview must not save anything");

        window.get_by_label("Save").click();
        window.run();
        let Some(FromWindow::Save(form)) = pipe.next() else {
            panic!("the form was not sent");
        };
        assert_eq!(form.settings.theme, Theme::Dark);
    }

    #[test]
    fn cancel_does_not_save_the_theme() {
        let (mut window, _sender, pipe) = window(Status::default());
        choose_theme(&mut window, Theme::Light);
        window.get_by_label("Cancel").click();
        window.run();
        assert_eq!(pipe.next(), None);
    }

    #[test]
    fn each_edit_is_reported_once_as_a_draft() {
        let (mut window, _sender, pipe) = window(Status::default());
        window.run();
        assert_eq!(pipe.take(), []);
        window.get_by_label("Launch at login").click();
        window.run();
        let expected = Form {
            settings: Settings::default(),
            launch_at_login: true,
        };
        assert_eq!(pipe.take(), [FromWindow::Draft(expected)]);
        window.run();
        assert_eq!(pipe.take(), []);
    }

    #[test]
    fn toggle_button_follows_the_status() {
        let (mut window, sender, pipe) = window(Status::default());
        window.get_by_label("Start").click();
        window.run();
        assert_eq!(pipe.next(), Some(FromWindow::Toggle));
        let running = Status {
            running: true,
            problem: None,
        };
        sender.send(ToWindow::Status(running)).unwrap();
        window.run();
        assert!(window.query_by_label("Pause").is_some());
        assert!(window.query_by_label("Status: running").is_some());
    }

    #[test]
    fn problems_and_save_errors_are_shown() {
        let (mut window, sender, _pipe) = window(Status {
            running: true,
            problem: Some("no access".into()),
        });
        sender
            .send(ToWindow::Saved(Some("disk full".into())))
            .unwrap();
        window.run();
        assert!(window.query_by_label("no access").is_some());
        assert!(window.query_by_label("disk full").is_some());
    }

    #[test]
    fn every_control_is_inside_the_window() {
        let problem = "Allow Grinkeeper in System Settings > Privacy & Security > Accessibility";
        let (mut window, _sender, _pipe) = window(Status {
            running: true,
            problem: Some(problem.into()),
        });
        window.run();
        let buttons = window.get_by_label("Save").rect();
        assert!(buttons.max.y <= super::super::SETTINGS_SIZE[1]);
        assert!(window.get_by_label(problem).rect().max.y < buttons.min.y);
    }
}
