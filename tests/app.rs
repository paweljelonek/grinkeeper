//! Starts the real program. Ignored by default because it needs a desktop.

use std::path::{Path, PathBuf};
use std::process::{Child, Command, Stdio};
use std::thread::sleep;
use std::time::{Duration, Instant};

use grinkeeper::config::Theme;
use grinkeeper::ipc::{self, ToWindow};

const PROGRAM: &str = env!("CARGO_BIN_EXE_grinkeeper");

struct Running(Child);

impl Drop for Running {
    fn drop(&mut self) {
        let _ = self.0.kill();
        let _ = self.0.wait();
    }
}

#[test]
fn version_and_usage() {
    let run = |arg| Command::new(PROGRAM).arg(arg).output().unwrap();
    let version = run("--version");
    assert!(version.status.success());
    assert_eq!(
        String::from_utf8_lossy(&version.stdout).trim(),
        format!("Grinkeeper {}", env!("CARGO_PKG_VERSION"))
    );
    assert!(!run("--unknown").status.success());
}

/// The program with its settings in `home`.
fn program(home: &Path) -> Command {
    let mut command = Command::new(PROGRAM);
    command
        .env("HOME", home)
        .env("XDG_CONFIG_HOME", home)
        .env("APPDATA", home);
    command
}

fn open_about(home: &Path) -> Running {
    let child = program(home)
        .args(["--window", "about"])
        .stdin(Stdio::piped())
        .stdout(Stdio::null())
        .spawn()
        .unwrap();
    let mut window = Running(child);
    let stdin = window.0.stdin.as_mut().unwrap();
    ipc::write(stdin, &ToWindow::Theme(Theme::Light)).unwrap();
    sleep(Duration::from_secs(5));
    assert_eq!(
        window.0.try_wait().unwrap(),
        None,
        "the window must stay open"
    );
    window
}

fn wait_for_end(window: &mut Running) {
    let deadline = Instant::now() + Duration::from_secs(10);
    let status = loop {
        if let Some(status) = window.0.try_wait().unwrap() {
            break status;
        }
        assert!(Instant::now() < deadline, "the window did not close");
        sleep(Duration::from_millis(50));
    };
    assert!(status.success());
}

/// Finds the file whatever the configuration folder of the system is.
fn find(dir: &Path, name: &str) -> Option<PathBuf> {
    std::fs::read_dir(dir).unwrap().find_map(|entry| {
        let path = entry.unwrap().path();
        if path.is_dir() {
            find(&path, name)
        } else {
            path.ends_with(name).then_some(path)
        }
    })
}

#[test]
#[ignore = "needs a desktop"]
fn window_closes_with_its_pipe_and_reopens_in_the_same_place() {
    let home = tempfile::tempdir().unwrap();
    let mut window = open_about(home.path());
    drop(window.0.stdin.take());
    wait_for_end(&mut window);

    let Some(file) = find(home.path(), "window-about.json") else {
        assert!(
            std::env::var_os("WAYLAND_DISPLAY").is_some(),
            "the position was not saved"
        );
        return;
    };
    let read =
        || -> serde_json::Value { serde_json::from_slice(&std::fs::read(&file).unwrap()).unwrap() };
    let position = serde_json::json!({ "x": 40.0, "y": 60.0 });
    std::fs::write(&file, position.to_string()).unwrap();
    for _ in 0..2 {
        let mut window = open_about(home.path());
        drop(window.0.stdin.take());
        wait_for_end(&mut window);
        assert_eq!(read(), position, "the window has moved");
    }
}

#[test]
#[ignore = "needs a desktop"]
fn second_instance_ends_and_the_first_stays() {
    let home = tempfile::tempdir().unwrap();
    let command = || program(home.path());
    let mut first = Running(command().spawn().unwrap());
    sleep(Duration::from_secs(5));
    assert_eq!(
        first.0.try_wait().unwrap(),
        None,
        "the app must keep running"
    );

    let second = command().output().unwrap();
    assert!(second.status.success());
    assert_eq!(
        String::from_utf8_lossy(&second.stdout).trim(),
        "Grinkeeper is already running"
    );
    assert_eq!(first.0.try_wait().unwrap(), None);
}
