//! Simulates real input. Ignored by default because it moves the cursor of
//! the current desktop. Run with `cargo test --test input -- --ignored`.

use std::thread::sleep;
use std::time::{Duration, Instant};

use grinkeeper::backend::SystemBackend;
use grinkeeper::engine::{Backend, BackendError};
use grinkeeper::paths::Paths;

fn backend(dir: &tempfile::TempDir) -> SystemBackend {
    let mut backend = SystemBackend::new(&Paths {
        config: dir.path().join("config.json"),
        lock: dir.path().join("lock"),
        portal_token: dir.path().join("portal-token"),
    });
    backend.prepare().unwrap();
    backend
}

fn wait_for(what: &str, mut condition: impl FnMut() -> bool) {
    let deadline = Instant::now() + Duration::from_secs(10);
    while !condition() {
        assert!(Instant::now() < deadline, "timeout: {what}");
        sleep(Duration::from_millis(50));
    }
}

#[test]
#[ignore = "simulates real input"]
fn every_kind_of_input_resets_the_idle_time() {
    type Action = fn(&mut SystemBackend) -> Result<(), BackendError>;
    let actions: [(&str, Action); 3] = [
        ("mouse", |backend| backend.move_mouse(3, 3)),
        ("scroll", |backend| backend.scroll()),
        ("shift", |backend| backend.tap_shift()),
    ];
    let dir = tempfile::tempdir().unwrap();
    let mut backend = backend(&dir);
    for (name, action) in actions {
        let limit = Duration::from_millis(1500);
        wait_for("idle", || backend.idle_time().unwrap() >= limit);
        action(&mut backend).unwrap();
        wait_for(name, || backend.idle_time().unwrap() < limit);
    }
}

#[cfg(target_os = "linux")]
#[test]
#[ignore = "simulates real input"]
fn x11_cursor_moves_exactly_and_stays_on_screen() {
    use grinkeeper::backend::linux::x11::X11Backend;

    if std::env::var_os("WAYLAND_DISPLAY").is_some() {
        return;
    }
    let mut backend = X11Backend::connect().unwrap();
    backend.move_mouse(-1, -1).unwrap();
    let (x, y) = backend.cursor().unwrap();
    backend.move_mouse(7, 7).unwrap();
    assert_eq!(backend.cursor().unwrap(), (x + 7, y + 7));

    // Reaches the corner and turns back instead of getting stuck.
    let mut previous = backend.cursor().unwrap();
    for _ in 0..100 {
        backend.move_mouse(100, 100).unwrap();
        let current = backend.cursor().unwrap();
        assert_ne!(current, previous);
        previous = current;
    }
}
