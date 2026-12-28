//! Decides when to simulate input. Contains no operating system calls.

use std::time::{Duration, Instant};

use crate::config::{Mode, Settings};

/// Pause before trying again after a temporary problem.
const RETRY: Duration = Duration::from_secs(5);
/// Longest wait between checks, so a clock that stops during system sleep
/// delays an action only slightly.
const MAX_WAIT: Duration = Duration::from_secs(30);

#[derive(Debug, Clone, PartialEq, Eq, thiserror::Error)]
pub enum BackendError {
    /// May go away without the user pressing Start, so the engine tries again.
    #[error("{0}")]
    Temporary(String),
    /// Needs the user to act, so the engine pauses.
    #[error("{0}")]
    Permanent(String),
}

/// Access to the input system of the computer.
pub trait Backend {
    /// Makes sure input can be simulated. Called before every check.
    fn prepare(&mut self) -> Result<(), BackendError>;
    /// Time since the last mouse or keyboard input.
    fn idle_time(&mut self) -> Result<Duration, BackendError>;
    /// Moves the cursor by the given number of pixels, staying on screen.
    fn move_mouse(&mut self, dx: i32, dy: i32) -> Result<(), BackendError>;
    /// Scrolls down by two notches.
    fn scroll(&mut self) -> Result<(), BackendError>;
    /// Presses and releases Shift.
    fn tap_shift(&mut self) -> Result<(), BackendError>;
}

pub trait Clock {
    fn now(&self) -> Instant;
}

#[derive(Debug, Default, Clone, Copy)]
pub struct SystemClock;

impl Clock for SystemClock {
    fn now(&self) -> Instant {
        Instant::now()
    }
}

/// Whether the engine is on and what stops it from working.
#[derive(Debug, Clone, PartialEq, Eq, Default, serde::Serialize, serde::Deserialize)]
pub struct Status {
    pub running: bool,
    pub problem: Option<String>,
}

#[derive(Debug, PartialEq, Eq)]
pub struct Tick {
    /// The action performed in this tick.
    pub action: Option<Mode>,
    /// Time until the next tick, or `None` to wait for a command.
    pub wait: Option<Duration>,
}

pub struct Engine<B, C> {
    backend: B,
    clock: C,
    settings: Settings,
    status: Status,
    /// Start of the current idle period at the earliest: the moment of the
    /// last start or action. Not every system counts simulated input.
    baseline: Instant,
    direction: usize,
}

impl<B: Backend, C: Clock> Engine<B, C> {
    pub fn new(backend: B, clock: C, settings: Settings) -> Self {
        let baseline = clock.now();
        Self {
            backend,
            clock,
            settings,
            status: Status::default(),
            baseline,
            direction: 0,
        }
    }

    pub fn status(&self) -> &Status {
        &self.status
    }

    pub fn configure(&mut self, settings: Settings) {
        self.settings = settings;
    }

    pub fn start(&mut self) {
        if !self.status.running {
            self.status = Status {
                running: true,
                problem: None,
            };
            self.baseline = self.clock.now();
        }
    }

    pub fn stop(&mut self) {
        self.status = Status::default();
    }

    /// Checks the idle time and acts if it reached the configured interval.
    pub fn tick(&mut self) -> Tick {
        if !self.status.running {
            return Tick {
                action: None,
                wait: None,
            };
        }
        match self.check() {
            Ok(tick) => {
                self.status.problem = None;
                tick
            }
            Err(error) => {
                let running = matches!(error, BackendError::Temporary(_));
                self.status = Status {
                    running,
                    problem: Some(error.to_string()),
                };
                Tick {
                    action: None,
                    wait: running.then_some(RETRY),
                }
            }
        }
    }

    fn check(&mut self) -> Result<Tick, BackendError> {
        self.backend.prepare()?;
        let interval = Duration::from_secs(self.settings.idle_seconds.into());
        let since_baseline = self.clock.now().saturating_duration_since(self.baseline);
        let idle = self.backend.idle_time()?.min(since_baseline);
        if idle < interval {
            return Ok(Tick {
                action: None,
                wait: Some((interval - idle).min(MAX_WAIT)),
            });
        }
        self.act()?;
        self.baseline = self.clock.now();
        Ok(Tick {
            action: Some(self.settings.mode),
            wait: Some(interval.min(MAX_WAIT)),
        })
    }

    fn act(&mut self) -> Result<(), BackendError> {
        match self.settings.mode {
            Mode::Mouse => self.move_mouse(),
            Mode::Keyboard => self.backend.tap_shift(),
            Mode::Both => {
                self.move_mouse()?;
                self.backend.tap_shift()
            }
            Mode::Scroll => self.backend.scroll(),
        }
    }

    fn move_mouse(&mut self) -> Result<(), BackendError> {
        const DIRECTIONS: [(i32, i32); 4] = [(1, 1), (-1, 1), (-1, -1), (1, -1)];

        if !self.settings.circular {
            self.direction = 0;
        }
        let (x, y) = DIRECTIONS[self.direction];
        let pixels = i32::try_from(self.settings.pixels).unwrap_or(i32::MAX);
        self.backend.move_mouse(x * pixels, y * pixels)?;
        if self.settings.circular {
            self.direction = (self.direction + 1) % DIRECTIONS.len();
        }
        Ok(())
    }
}

/// Picks the target of a cursor movement. If the plain target is off screen,
/// the movement is mirrored on one axis, then on both.
pub fn target_on_screen(
    (x, y): (i32, i32),
    (dx, dy): (i32, i32),
    on_screen: impl Fn((i32, i32)) -> bool,
) -> (i32, i32) {
    [(dx, dy), (-dx, dy), (dx, -dy), (-dx, -dy)]
        .into_iter()
        .map(|(dx, dy)| (x.saturating_add(dx), y.saturating_add(dy)))
        .find(|&target| on_screen(target))
        .unwrap_or((x, y))
}

#[cfg(test)]
mod tests {
    use std::cell::{Cell, RefCell};
    use std::rc::Rc;

    use super::*;

    #[derive(Debug, Clone, PartialEq)]
    enum Call {
        Move(i32, i32),
        Scroll,
        Shift,
    }

    /// Fake computer: time moves only when a test says so.
    #[derive(Clone)]
    struct Fake {
        start: Instant,
        now: Rc<Cell<Duration>>,
        last_input: Rc<Cell<Duration>>,
        simulated_input_counts: Rc<Cell<bool>>,
        calls: Rc<RefCell<Vec<Call>>>,
        error: Rc<RefCell<Option<BackendError>>>,
    }

    impl Fake {
        fn new() -> Self {
            Self {
                start: Instant::now(),
                now: Rc::default(),
                last_input: Rc::default(),
                simulated_input_counts: Rc::new(Cell::new(true)),
                calls: Rc::default(),
                error: Rc::default(),
            }
        }

        fn advance(&self, seconds: u64) {
            self.now.set(self.now.get() + Duration::from_secs(seconds));
        }

        fn user_input(&self) {
            self.last_input.set(self.now.get());
        }

        fn record(&self, call: Call) -> Result<(), BackendError> {
            self.calls.borrow_mut().push(call);
            if self.simulated_input_counts.get() {
                self.user_input();
            }
            Ok(())
        }

        fn take_calls(&self) -> Vec<Call> {
            self.calls.take()
        }
    }

    impl Clock for Fake {
        fn now(&self) -> Instant {
            self.start + self.now.get()
        }
    }

    impl Backend for Fake {
        fn prepare(&mut self) -> Result<(), BackendError> {
            self.error.borrow().clone().map_or(Ok(()), Err)
        }
        fn idle_time(&mut self) -> Result<Duration, BackendError> {
            Ok(self.now.get() - self.last_input.get())
        }
        fn move_mouse(&mut self, dx: i32, dy: i32) -> Result<(), BackendError> {
            self.record(Call::Move(dx, dy))
        }
        fn scroll(&mut self) -> Result<(), BackendError> {
            self.record(Call::Scroll)
        }
        fn tap_shift(&mut self) -> Result<(), BackendError> {
            self.record(Call::Shift)
        }
    }

    fn settings(mode: Mode) -> Settings {
        Settings {
            mode,
            idle_seconds: 10,
            pixels: 3,
            ..Settings::default()
        }
    }

    fn engine(settings: Settings) -> (Fake, Engine<Fake, Fake>) {
        let fake = Fake::new();
        let mut engine = Engine::new(fake.clone(), fake.clone(), settings);
        engine.start();
        (fake, engine)
    }

    #[test]
    fn acts_exactly_at_the_interval() {
        let (fake, mut engine) = engine(settings(Mode::Mouse));
        fake.advance(9);
        assert_eq!(engine.tick().wait, Some(Duration::from_secs(1)));
        assert!(fake.take_calls().is_empty());
        fake.advance(1);
        assert_eq!(engine.tick().action, Some(Mode::Mouse));
        assert_eq!(fake.take_calls(), [Call::Move(3, 3)]);
    }

    #[test]
    fn each_mode_simulates_its_input() {
        for (mode, expected) in [
            (Mode::Mouse, vec![Call::Move(3, 3)]),
            (Mode::Keyboard, vec![Call::Shift]),
            (Mode::Both, vec![Call::Move(3, 3), Call::Shift]),
            (Mode::Scroll, vec![Call::Scroll]),
        ] {
            let (fake, mut engine) = engine(settings(mode));
            fake.advance(10);
            engine.tick();
            assert_eq!(fake.take_calls(), expected, "{mode}");
        }
    }

    #[test]
    fn user_input_postpones_the_action() {
        let (fake, mut engine) = engine(settings(Mode::Mouse));
        fake.advance(8);
        fake.user_input();
        fake.advance(8);
        assert_eq!(engine.tick().wait, Some(Duration::from_secs(2)));
        assert!(fake.take_calls().is_empty());
    }

    #[test]
    fn repeats_once_per_interval_even_if_the_system_ignores_simulated_input() {
        let (fake, mut engine) = engine(settings(Mode::Keyboard));
        fake.simulated_input_counts.set(false);
        fake.advance(10);
        engine.tick();
        engine.tick();
        assert_eq!(fake.take_calls().len(), 1);
        fake.advance(10);
        engine.tick();
        assert_eq!(fake.take_calls().len(), 1);
    }

    #[test]
    fn idle_time_before_start_does_not_count() {
        let fake = Fake::new();
        let mut engine = Engine::new(fake.clone(), fake.clone(), settings(Mode::Mouse));
        fake.advance(100);
        assert_eq!(engine.tick().wait, None);
        engine.start();
        engine.tick();
        assert!(fake.take_calls().is_empty());
        fake.advance(10);
        engine.tick();
        assert_eq!(fake.take_calls().len(), 1);
    }

    #[test]
    fn repeated_start_keeps_the_idle_period() {
        let (fake, mut engine) = engine(settings(Mode::Mouse));
        fake.advance(9);
        engine.start();
        fake.advance(1);
        assert!(engine.tick().action.is_some());
    }

    #[test]
    fn paused_engine_does_nothing() {
        let (fake, mut engine) = engine(settings(Mode::Mouse));
        engine.stop();
        fake.advance(100);
        let expected = Tick {
            action: None,
            wait: None,
        };
        assert_eq!(engine.tick(), expected);
        assert!(fake.take_calls().is_empty());
    }

    #[test]
    fn circular_movement_returns_to_the_start() {
        let (fake, mut engine) = engine(Settings {
            circular: true,
            ..settings(Mode::Mouse)
        });
        for _ in 0..5 {
            fake.advance(10);
            engine.tick();
        }
        let expected = [
            Call::Move(3, 3),
            Call::Move(-3, 3),
            Call::Move(-3, -3),
            Call::Move(3, -3),
            Call::Move(3, 3),
        ];
        assert_eq!(fake.take_calls(), expected);
    }

    #[test]
    fn new_settings_apply_to_the_current_idle_period() {
        let (fake, mut engine) = engine(settings(Mode::Mouse));
        fake.advance(6);
        engine.configure(Settings {
            idle_seconds: 5,
            ..settings(Mode::Scroll)
        });
        engine.tick();
        assert_eq!(fake.take_calls(), [Call::Scroll]);
    }

    #[test]
    fn long_waits_are_split() {
        let (_fake, mut engine) = engine(Settings::default());
        assert_eq!(engine.tick().wait, Some(MAX_WAIT));
    }

    #[test]
    fn temporary_problem_is_retried_and_cleared() {
        let (fake, mut engine) = engine(settings(Mode::Mouse));
        *fake.error.borrow_mut() = Some(BackendError::Temporary("no access".into()));
        fake.advance(10);
        assert_eq!(engine.tick().wait, Some(RETRY));
        assert!(engine.status().running);
        assert_eq!(engine.status().problem.as_deref(), Some("no access"));
        *fake.error.borrow_mut() = None;
        assert!(engine.tick().action.is_some());
        assert_eq!(engine.status().problem, None);
    }

    #[test]
    fn permanent_problem_pauses_until_the_next_start() {
        let (fake, mut engine) = engine(settings(Mode::Mouse));
        *fake.error.borrow_mut() = Some(BackendError::Permanent("denied".into()));
        assert_eq!(engine.tick().wait, None);
        assert!(!engine.status().running);
        assert_eq!(engine.status().problem.as_deref(), Some("denied"));
        *fake.error.borrow_mut() = None;
        engine.start();
        assert_eq!(engine.status().problem, None);
        assert!(engine.tick().wait.is_some());
    }

    #[test]
    fn cursor_target_stays_on_screen() {
        let screen = |(x, y): (i32, i32)| (0..100).contains(&x) && (0..50).contains(&y);
        assert_eq!(target_on_screen((10, 10), (3, 3), screen), (13, 13));
        assert_eq!(target_on_screen((99, 10), (3, 3), screen), (96, 13));
        assert_eq!(target_on_screen((10, 49), (3, 3), screen), (13, 46));
        assert_eq!(target_on_screen((99, 49), (3, 3), screen), (96, 46));
        assert_eq!(target_on_screen((0, 0), (-3, -3), screen), (3, 3));
        assert_eq!(target_on_screen((5, 5), (3, 3), |_| false), (5, 5));
    }
}
