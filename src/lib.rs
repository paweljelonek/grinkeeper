//! Tray app that keeps a computer awake by simulating input when it is idle.

pub mod app;
pub mod autostart;
pub mod backend;
pub mod config;
pub mod engine;
mod host;
mod icon;
pub mod instance;
pub mod ipc;
pub mod paths;
pub mod runner;
mod tray;
mod ui;

use std::error::Error;

use ipc::WindowKind;

pub const NAME: &str = "Grinkeeper";
pub const VERSION: &str = env!("CARGO_PKG_VERSION");
/// Reverse domain name used for the desktop file, bundle and launch agent.
pub const APP_ID: &str = "io.github.paweljelonek.grinkeeper";
pub const REPOSITORY: &str = env!("CARGO_PKG_REPOSITORY");

const USAGE: &str = "Usage: grinkeeper [--version | --help]";

/// Runs the program with the given command line arguments.
pub fn run(args: impl Iterator<Item = String>) -> Result<(), Box<dyn Error>> {
    let args: Vec<String> = args.collect();
    let args: Vec<&str> = args.iter().map(String::as_str).collect();
    match args.as_slice() {
        [] => run_tray(),
        ["--version" | "-V"] => {
            println!("{NAME} {VERSION}");
            Ok(())
        }
        ["--help" | "-h"] => {
            println!("{USAGE}");
            Ok(())
        }
        ["--window", kind] => ui::run(kind.parse::<WindowKind>()?),
        _ => Err(USAGE.into()),
    }
}

fn run_tray() -> Result<(), Box<dyn Error>> {
    let paths = paths::Paths::for_user()?;
    let Some(_lock) = instance::InstanceLock::acquire(&paths.lock)? else {
        println!("{NAME} is already running");
        return Ok(());
    };
    tray::run(&paths)
}
