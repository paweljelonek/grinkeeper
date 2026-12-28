//! Runs the engine on its own thread.

use std::sync::mpsc::{self, Receiver, RecvTimeoutError, Sender};
use std::thread;

use crate::config::{Mode, Settings};
use crate::engine::{Backend, Clock, Engine, Status};

#[derive(Debug, Clone, PartialEq, Eq)]
pub enum EngineEvent {
    Status(Status),
    Acted(Mode),
}

enum Command {
    Start,
    Stop,
    Configure(Settings),
}

/// Controls the engine thread. The thread ends when this is dropped.
pub struct Runner {
    commands: Sender<Command>,
}

impl Runner {
    /// The backend is created on the new thread and never leaves it.
    pub fn spawn<B: Backend, C: Clock>(
        make_backend: impl FnOnce() -> B + Send + 'static,
        make_clock: impl FnOnce() -> C + Send + 'static,
        settings: Settings,
        on_event: impl Fn(EngineEvent) + Send + 'static,
    ) -> std::io::Result<Self> {
        let (commands, receiver) = mpsc::channel();
        thread::Builder::new()
            .name("engine".into())
            .spawn(move || {
                let engine = Engine::new(make_backend(), make_clock(), settings);
                run(engine, &receiver, on_event);
            })?;
        Ok(Self { commands })
    }

    pub fn start(&self) {
        self.send(Command::Start);
    }

    pub fn stop(&self) {
        self.send(Command::Stop);
    }

    pub fn configure(&self, settings: Settings) {
        self.send(Command::Configure(settings));
    }

    fn send(&self, command: Command) {
        if self.commands.send(command).is_err() {
            eprintln!("the engine thread has ended");
        }
    }
}

fn run<B: Backend, C: Clock>(
    mut engine: Engine<B, C>,
    commands: &Receiver<Command>,
    on_event: impl Fn(EngineEvent),
) {
    let mut reported = Status::default();
    let mut report = |status: &Status| {
        if *status != reported {
            reported.clone_from(status);
            on_event(EngineEvent::Status(status.clone()));
        }
    };
    let mut wait = None;
    loop {
        let command = match wait {
            Some(timeout) => commands.recv_timeout(timeout),
            None => commands.recv().map_err(RecvTimeoutError::from),
        };
        match command {
            Ok(Command::Start) => engine.start(),
            Ok(Command::Stop) => engine.stop(),
            Ok(Command::Configure(settings)) => engine.configure(settings),
            Err(RecvTimeoutError::Timeout) => {}
            Err(RecvTimeoutError::Disconnected) => return,
        }
        // The tick may wait for the user to answer a permission dialog.
        report(engine.status());
        let tick = engine.tick();
        report(engine.status());
        if let Some(mode) = tick.action {
            on_event(EngineEvent::Acted(mode));
        }
        wait = tick.wait;
    }
}

#[cfg(test)]
mod tests {
    use std::time::Duration;

    use super::*;
    use crate::engine::{BackendError, SystemClock};

    struct AlwaysReady;

    impl Backend for AlwaysReady {
        fn prepare(&mut self) -> Result<(), BackendError> {
            Ok(())
        }
        fn idle_time(&mut self) -> Result<Duration, BackendError> {
            Ok(Duration::ZERO)
        }
        fn move_mouse(&mut self, _: i32, _: i32) -> Result<(), BackendError> {
            Ok(())
        }
        fn scroll(&mut self) -> Result<(), BackendError> {
            Ok(())
        }
        fn tap_shift(&mut self) -> Result<(), BackendError> {
            Ok(())
        }
    }

    #[test]
    fn reports_each_status_change_once_and_ends_when_dropped() {
        let (sender, events) = mpsc::channel();
        let runner = Runner::spawn(
            || AlwaysReady,
            || SystemClock,
            Settings::default(),
            move |event| sender.send(event).unwrap(),
        )
        .unwrap();
        runner.start();
        runner.start();
        runner.configure(Settings::default());
        runner.stop();
        drop(runner);
        let running = |running| {
            EngineEvent::Status(Status {
                running,
                problem: None,
            })
        };
        // The iterator ends only when the thread drops the sender.
        let events: Vec<_> = events.iter().collect();
        assert_eq!(events, [running(true), running(false)]);
    }
}
