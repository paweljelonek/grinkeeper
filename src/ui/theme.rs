//! Window colors.
//!
//! On Windows and macOS egui knows the theme of the system. On Linux it does
//! not, so [`detect`] asks the desktop portal, both on X11 and on Wayland.

use eframe::egui::{Context, ThemePreference};

use crate::config::Theme;

pub fn apply(context: &Context, theme: Theme) {
    context.set_theme(match theme {
        Theme::System => ThemePreference::System,
        Theme::Light => ThemePreference::Light,
        Theme::Dark => ThemePreference::Dark,
    });
}

#[cfg(target_os = "linux")]
pub use linux::detect;

/// Nothing to do: egui follows the system.
#[cfg(not(target_os = "linux"))]
pub fn detect(_: &Context) {}

#[cfg(target_os = "linux")]
mod linux {
    use std::sync::mpsc;
    use std::thread;
    use std::time::Duration;

    use ashpd::desktop::settings::{ColorScheme, Settings};
    use ashpd::zbus::block_on;
    use eframe::egui::{Context, Theme};

    /// The longest time that a window waits for the portal before it opens.
    const PORTAL_WAIT: Duration = Duration::from_millis(200);

    /// Sets the theme used for [`super::Theme::System`].
    pub fn detect(context: &Context) {
        detect_with(context, PORTAL_WAIT, || {
            block_on(async { Settings::new().await?.color_scheme().await })
        });
    }

    /// Runs `read` on a thread. An answer that comes after `wait` is still
    /// used, but the window opens without it.
    pub(super) fn detect_with<E: std::fmt::Display>(
        context: &Context,
        wait: Duration,
        read: impl FnOnce() -> Result<ColorScheme, E> + Send + 'static,
    ) {
        let (done, finished) = mpsc::channel();
        let context = context.clone();
        let result = thread::Builder::new().name("theme".into()).spawn(move || {
            match read() {
                Ok(scheme) => {
                    context.options_mut(|options| options.fallback_theme = theme(scheme));
                    context.request_repaint();
                }
                Err(error) => eprintln!("cannot read the system theme: {error}"),
            }
            // Fails when nobody waits any more.
            let _ = done.send(());
        });
        match result {
            // On a timeout the window opens with the default theme.
            Ok(_) => drop(finished.recv_timeout(wait)),
            Err(error) => eprintln!("cannot read the system theme: {error}"),
        }
    }

    pub(super) fn theme(scheme: ColorScheme) -> Theme {
        match scheme {
            ColorScheme::PreferLight => Theme::Light,
            ColorScheme::PreferDark | ColorScheme::NoPreference => Theme::Dark,
        }
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn every_choice_is_applied() {
        let context = Context::default();
        for (theme, expected) in [
            (Theme::Light, ThemePreference::Light),
            (Theme::Dark, ThemePreference::Dark),
            (Theme::System, ThemePreference::System),
        ] {
            apply(&context, theme);
            assert_eq!(
                context.options(|options| options.theme_preference),
                expected
            );
        }
    }

    #[cfg(target_os = "linux")]
    mod linux {
        use std::sync::mpsc;
        use std::time::{Duration, Instant};

        use ashpd::desktop::settings::ColorScheme;
        use eframe::egui;

        use super::super::linux::{detect_with, theme};
        use super::*;

        const LONG: Duration = Duration::from_secs(10);

        #[test]
        fn only_a_light_preference_gives_a_light_theme() {
            assert_eq!(theme(ColorScheme::PreferLight), egui::Theme::Light);
            assert_eq!(theme(ColorScheme::PreferDark), egui::Theme::Dark);
            assert_eq!(theme(ColorScheme::NoPreference), egui::Theme::Dark);
        }

        #[test]
        fn detected_theme_is_used_only_for_system() {
            let context = Context::default();
            detect_with(&context, LONG, || Ok::<_, String>(ColorScheme::PreferLight));
            assert_eq!(context.theme(), egui::Theme::Light);
            apply(&context, Theme::Dark);
            assert_eq!(context.theme(), egui::Theme::Dark);
        }

        #[test]
        fn failure_keeps_the_dark_theme() {
            let context = Context::default();
            detect_with(&context, LONG, || Err("no portal"));
            assert_eq!(context.theme(), egui::Theme::Dark);
        }

        #[test]
        fn slow_portal_does_not_hold_the_window_and_is_used_later() {
            let context = Context::default();
            let (answer, portal) = mpsc::channel();
            detect_with(&context, Duration::from_millis(1), move || portal.recv());
            assert_eq!(context.theme(), egui::Theme::Dark);

            answer.send(ColorScheme::PreferLight).unwrap();
            let deadline = Instant::now() + LONG;
            while context.theme() != egui::Theme::Light {
                assert!(Instant::now() < deadline, "the answer was not used");
                std::thread::yield_now();
            }
        }
    }
}
