//! Input simulation and idle time for each platform.

#[cfg(target_os = "linux")]
pub mod linux;
#[cfg(target_os = "macos")]
mod macos;
#[cfg(windows)]
mod windows;

#[cfg(target_os = "linux")]
pub use linux::LinuxBackend as SystemBackend;
#[cfg(target_os = "macos")]
pub use macos::MacBackend as SystemBackend;
#[cfg(windows)]
pub use windows::WindowsBackend as SystemBackend;
