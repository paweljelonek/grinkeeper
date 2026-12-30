use std::sync::mpsc::Receiver;

use eframe::egui::{
    self, CentralPanel, ColorImage, Context, Image, TextureFilter, TextureHandle, TextureOptions,
    Ui,
};

use super::theme;
use crate::icon;
use crate::ipc::ToWindow;

const ICON_SIZE: f32 = 64.0;
const ICON_LABEL: &str = "Grinkeeper icon";

pub struct AboutWindow {
    icon: TextureHandle,
    messages: Receiver<ToWindow>,
}

impl AboutWindow {
    pub fn new(
        context: &Context,
        messages: Receiver<ToWindow>,
    ) -> Result<Self, png::DecodingError> {
        Ok(Self {
            icon: load_icon(context)?,
            messages,
        })
    }
}

/// Loads the large icon, which stays sharp on high density screens.
fn load_icon(context: &Context) -> Result<TextureHandle, png::DecodingError> {
    let image = icon::app()?;
    let size = [image.width as usize, image.height as usize];
    let options = TextureOptions::LINEAR.with_mipmap_mode(Some(TextureFilter::Linear));
    Ok(context.load_texture(
        "icon",
        ColorImage::from_rgba_unmultiplied(size, &image.rgba),
        options,
    ))
}

impl eframe::App for AboutWindow {
    fn ui(&mut self, ui: &mut Ui, _: &mut eframe::Frame) {
        while let Ok(message) = self.messages.try_recv() {
            if let ToWindow::Theme(theme) = message {
                theme::apply(ui.ctx(), theme);
            }
        }
        CentralPanel::default().show(ui, |ui| {
            ui.vertical_centered(|ui| {
                ui.add_space(8.0);
                ui.add(
                    Image::new(&self.icon)
                        .fit_to_exact_size([ICON_SIZE; 2].into())
                        .alt_text(ICON_LABEL),
                );
                ui.add_space(4.0);
                ui.heading(crate::NAME);
                ui.label(format!("Version {}", crate::VERSION));
                ui.add_space(8.0);
                ui.label(format!("{}.", env!("CARGO_PKG_DESCRIPTION")));
            });
            ui.add_space(12.0);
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
                    ui.label("Inspired by");
                    ui.hyperlink_to(
                        "keep-presence-gui",
                        "https://github.com/paweljelonek/keep-presence-gui",
                    );
                    ui.end_row();
                });
        });
    }
}

#[cfg(test)]
mod tests {
    use std::sync::mpsc;

    use egui_kittest::Harness;
    use egui_kittest::kittest::Queryable;

    use super::*;
    use crate::config::Theme;

    fn window() -> Harness<'static, AboutWindow> {
        let (_, receiver) = mpsc::channel();
        let mut window = Harness::builder()
            .with_size(super::super::ABOUT_SIZE)
            .build_eframe(|context| AboutWindow::new(&context.egui_ctx, receiver).unwrap());
        window.run();
        window
    }

    #[test]
    fn theme_changes_while_the_window_is_open() {
        let (sender, receiver) = mpsc::channel();
        let mut window = Harness::builder()
            .build_eframe(|context| AboutWindow::new(&context.egui_ctx, receiver).unwrap());
        for (theme, expected) in [
            (Theme::Light, egui::Theme::Light),
            (Theme::Dark, egui::Theme::Dark),
        ] {
            sender.send(ToWindow::Theme(theme)).unwrap();
            window.run();
            assert_eq!(window.ctx.theme(), expected);
        }
    }

    #[test]
    fn there_is_no_close_button() {
        assert!(window().query_by_label("Close").is_none());
    }

    #[test]
    fn icon_is_centered_above_the_name() {
        let window = window();
        let icon = window.get_by_label(ICON_LABEL).rect();
        let name = window.get_by_label(crate::NAME).rect();
        assert_eq!(icon.size(), [ICON_SIZE; 2].into());
        assert!(icon.max.y <= name.min.y);
        assert!((icon.center().x - super::super::ABOUT_SIZE[0] / 2.0).abs() <= 1.0);
        assert!((icon.center().x - name.center().x).abs() <= 1.0);
    }

    #[test]
    fn everything_fits_without_a_large_gap() {
        let window = window();
        let [width, height] = super::super::ABOUT_SIZE;
        for label in [ICON_LABEL, crate::NAME, "Author", crate::REPOSITORY] {
            let rect = window.get_by_label(label).rect();
            assert!(rect.min.x >= 0.0 && rect.min.y >= 0.0, "{label}");
            assert!(rect.max.x <= width && rect.max.y <= height, "{label}");
        }
        let last = window.get_by_label("keep-presence-gui").rect();
        let gap = height - last.max.y;
        assert!((8.0..=24.0).contains(&gap), "gap below the text: {gap}");
    }
}
