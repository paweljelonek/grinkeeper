//! Opens each window where it was closed. Wayland does not allow that: there,
//! programs can neither read nor set the position of a window.

use std::io;
use std::path::{Path, PathBuf};
use std::sync::{Arc, Mutex, PoisonError};

use serde::{Deserialize, Serialize};
use winit::dpi::{LogicalPosition, PhysicalPosition};
use winit::monitor::MonitorHandle;
use winit::window::Window;

use crate::paths::write_atomic;

/// Distance from the top of a window to the middle of its title bar.
const TITLE_BAR: f64 = 12.0;

/// The top left corner of a window, in the units of [`unit`].
#[derive(Debug, Clone, Copy, PartialEq, Serialize, Deserialize)]
pub struct Position {
    pub x: f64,
    pub y: f64,
}

impl Position {
    /// Returns `None` for a missing or broken file.
    pub fn load(path: &Path) -> Option<Self> {
        match std::fs::read(path) {
            Ok(content) => serde_json::from_slice(&content).ok(),
            Err(error) => {
                if error.kind() != io::ErrorKind::NotFound {
                    eprintln!("cannot read {}: {error}", path.display());
                }
                None
            }
        }
    }

    fn save(self, path: &Path) -> io::Result<()> {
        write_atomic(path, &serde_json::to_vec(&self)?)
    }
}

#[derive(Debug, Clone, Copy, PartialEq)]
struct Area {
    x: f64,
    y: f64,
    width: f64,
    height: f64,
}

impl Area {
    fn of(monitor: &MonitorHandle) -> Self {
        let unit = unit(monitor.scale_factor());
        let (position, size) = (monitor.position(), monitor.size());
        Self {
            x: f64::from(position.x) / unit,
            y: f64::from(position.y) / unit,
            width: f64::from(size.width) / unit,
            height: f64::from(size.height) / unit,
        }
    }

    fn contains(&self, x: f64, y: f64) -> bool {
        (self.x..self.x + self.width).contains(&x) && (self.y..self.y + self.height).contains(&y)
    }
}

/// Pixels per unit of the desktop. Monitors share one space of pixels, but on
/// macOS it is one of points.
fn unit(scale_factor: f64) -> f64 {
    if cfg!(target_os = "macos") {
        scale_factor
    } else {
        1.0
    }
}

/// Chooses where to open a window of the given size. The first monitor is the
/// main one. Returns `None` if there are no monitors.
fn choose(saved: Option<Position>, size: [f64; 2], monitors: &[Area]) -> Option<Position> {
    let [width, height] = size;
    // The title bar must be in reach, for example after a monitor is gone.
    let reachable = |position: &Position| {
        let (x, y) = (position.x + width / 2.0, position.y + TITLE_BAR);
        monitors.iter().any(|monitor| monitor.contains(x, y))
    };
    saved.filter(reachable).or_else(|| {
        monitors.first().map(|monitor| Position {
            x: (monitor.x + (monitor.width - width) / 2.0).round(),
            y: (monitor.y + (monitor.height - height) / 2.0).round(),
        })
    })
}

/// Moves a new window to its saved position or to the center of the main monitor.
pub fn restore(window: &Window, saved: Option<Position>) {
    let primary = window.primary_monitor();
    let monitors: Vec<Area> = primary
        .into_iter()
        .chain(window.available_monitors())
        .map(|monitor| Area::of(&monitor))
        .collect();
    let (size, unit) = (window.outer_size(), unit(window.scale_factor()));
    let size = [f64::from(size.width) / unit, f64::from(size.height) / unit];
    if let Some(Position { x, y }) = choose(saved, size, &monitors) {
        if cfg!(target_os = "macos") {
            window.set_outer_position(LogicalPosition::new(x, y));
        } else {
            window.set_outer_position(PhysicalPosition::new(x, y));
        }
    }
}

/// Saves the position when the window closes.
///
/// Holds the only lasting extra reference to the window and gives it up in
/// [`save`]: the window cannot close while anything refers to it.
///
/// [`save`]: Keeper::save
#[derive(Clone)]
pub struct Keeper {
    window: Arc<Mutex<Option<Arc<Window>>>>,
    path: PathBuf,
}

impl Keeper {
    pub fn new(path: PathBuf) -> Self {
        Self {
            window: Arc::default(),
            path,
        }
    }

    pub fn watch(&self, window: Arc<Window>) {
        *self.window.lock().unwrap_or_else(PoisonError::into_inner) = Some(window);
    }

    pub fn has_focus(&self) -> bool {
        // Not asked under the lock: on macOS the answer comes from the main
        // thread, which may be waiting for the lock in `save`.
        let window = self
            .window
            .lock()
            .unwrap_or_else(PoisonError::into_inner)
            .clone();
        window.is_some_and(|window| window.has_focus())
    }

    /// Saves the position once. Later calls do nothing.
    pub fn save(&self) {
        let window = self
            .window
            .lock()
            .unwrap_or_else(PoisonError::into_inner)
            .take();
        let Some(window) = window else { return };
        // A minimized window has no useful position.
        if window.is_minimized() == Some(true) {
            return;
        }
        // Fails on Wayland.
        let Ok(position) = window.outer_position() else {
            return;
        };
        let unit = unit(window.scale_factor());
        let position = Position {
            x: f64::from(position.x) / unit,
            y: f64::from(position.y) / unit,
        };
        if let Err(error) = position.save(&self.path) {
            eprintln!("cannot save {}: {error}", self.path.display());
        }
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    const SIZE: [f64; 2] = [400.0, 300.0];
    const MAIN: Area = Area {
        x: 1920.0,
        y: 120.0,
        width: 1920.0,
        height: 1080.0,
    };
    const LEFT: Area = Area {
        x: 0.0,
        y: 0.0,
        width: 1920.0,
        height: 1200.0,
    };

    fn at(x: f64, y: f64) -> Option<Position> {
        Some(Position { x, y })
    }

    #[test]
    fn saved_position_is_used_on_any_monitor() {
        for saved in [at(2000.0, 200.0), at(10.0, 20.0), at(-150.0, 0.0)] {
            assert_eq!(choose(saved, SIZE, &[MAIN, LEFT]), saved);
        }
    }

    #[test]
    fn first_window_is_centered_on_the_main_monitor() {
        let center = at(1920.0 + 760.0, 120.0 + 390.0);
        assert_eq!(choose(None, SIZE, &[MAIN, LEFT]), center);
    }

    #[test]
    fn window_from_a_missing_monitor_comes_back() {
        let center = choose(None, SIZE, &[MAIN]);
        for saved in [
            at(10.0, 20.0),
            at(5000.0, 200.0),
            at(2000.0, -200.0),
            at(2000.0, 1195.0),
        ] {
            assert_eq!(choose(saved, SIZE, &[MAIN]), center, "{saved:?}");
        }
    }

    #[test]
    fn nothing_is_chosen_without_monitors() {
        assert_eq!(choose(at(1.0, 1.0), SIZE, &[]), None);
    }

    #[test]
    fn position_is_saved_and_loaded() {
        let dir = tempfile::tempdir().unwrap();
        let path = dir.path().join("nested/window.json");
        assert_eq!(Position::load(&path), None);
        let position = Position { x: -12.5, y: 340.0 };
        position.save(&path).unwrap();
        assert_eq!(Position::load(&path), Some(position));
    }

    #[test]
    fn broken_file_is_ignored() {
        let dir = tempfile::tempdir().unwrap();
        let path = dir.path().join("window.json");
        for content in ["", "{", "[]", r#"{"x":1}"#, r#"{"x":"a","y":2}"#] {
            std::fs::write(&path, content).unwrap();
            assert_eq!(Position::load(&path), None, "{content}");
        }
    }
}
