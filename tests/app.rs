//! Starts the real program. Ignored by default because it needs a desktop.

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

#[test]
#[ignore = "needs a desktop"]
fn window_opens_and_closes_with_its_pipe() {
    let child = Command::new(PROGRAM)
        .args(["--window", "about"])
        .stdin(Stdio::piped())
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

    drop(window.0.stdin.take());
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

#[test]
#[ignore = "needs a desktop"]
fn second_instance_ends_and_the_first_stays() {
    let home = tempfile::tempdir().unwrap();
    let command = || {
        let mut command = Command::new(PROGRAM);
        command
            .env("HOME", home.path())
            .env("XDG_CONFIG_HOME", home.path());
        command
    };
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
