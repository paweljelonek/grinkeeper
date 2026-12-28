//! The tray icon, its menu and the main loop.

#[cfg(target_os = "linux")]
mod linux;
#[cfg(any(windows, target_os = "macos"))]
mod native;

#[cfg(target_os = "linux")]
pub use linux::run;
#[cfg(any(windows, target_os = "macos"))]
pub use native::run;

fn about_label() -> String {
    format!("About {}", crate::NAME)
}
