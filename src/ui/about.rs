use std::sync::mpsc::Receiver;

use eframe::egui::{self, CentralPanel, Ui, ViewportCommand};

use crate::ipc::ToWindow;

pub struct AboutWindow {
    /// Kept open so that the reader thread can go on.
    _messages: Receiver<ToWindow>,
}

impl AboutWindow {
    pub fn new(messages: Receiver<ToWindow>) -> Self {
        Self {
            _messages: messages,
        }
    }
}

impl eframe::App for AboutWindow {
    fn ui(&mut self, ui: &mut Ui, _: &mut eframe::Frame) {
        CentralPanel::default().show(ui, |ui| {
            ui.heading(crate::NAME);
            ui.label(format!("Version {}", crate::VERSION));
            ui.add_space(8.0);
            ui.label(format!("{}.", env!("CARGO_PKG_DESCRIPTION")));
            ui.add_space(8.0);
            egui::Grid::new("details")
                .num_columns(2)
                .spacing([16.0, 6.0])
                .show(ui, |ui| {
                    ui.label("Author");
                    ui.label(env!("CARGO_PKG_AUTHORS"));
                    ui.end_row();
                    ui.label("License");
                    ui.label(env!("CARGO_PKG_LICENSE"));
                    ui.end_row();
                    ui.label("Website");
                    ui.hyperlink(crate::REPOSITORY);
                    ui.end_row();
                    ui.label("Based on");
                    ui.vertical(|ui| {
                        ui.hyperlink_to(
                            "paweljelonek/keep-presence-gui (MIT)",
                            "https://github.com/paweljelonek/keep-presence-gui",
                        );
                        ui.hyperlink_to(
                            "carrot69/keep-presence (CC0-1.0)",
                            "https://github.com/carrot69/keep-presence",
                        );
                    });
                    ui.end_row();
                });
            ui.add_space(12.0);
            if ui.button("Close").clicked() {
                ui.ctx().send_viewport_cmd(ViewportCommand::Close);
            }
        });
    }
}
