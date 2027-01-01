//! Start, stop, pause, hold and "Run recovery". Every look at the screen, tap and wait asks here first.
use std::sync::atomic::{AtomicBool, AtomicU64, Ordering::SeqCst};

/// Why the bot leaves what it is doing. Passed up with `?`, so a stop takes effect everywhere.
#[derive(Debug, Clone, PartialEq)]
pub enum Halt {
    Stopped,
    /// "Run recovery" was pressed
    Recovery,
    /// the game was loaded again: begin a new round
    Restarted,
    /// the bot does not know this screen or something did not open: run the recovery
    Lost(String),
    /// the emulator does not answer any more
    DeviceLost(String),
    Failed(String),
}

pub type Res<T> = Result<T, Halt>;

impl std::fmt::Display for Halt {
    fn fmt(&self, f: &mut std::fmt::Formatter) -> std::fmt::Result {
        match self {
            Halt::Stopped => write!(f, "stopped"),
            Halt::Recovery => write!(f, "recovery asked for"),
            Halt::Restarted => write!(f, "the game was restarted"),
            Halt::DeviceLost(s) | Halt::Failed(s) | Halt::Lost(s) => write!(f, "{s}"),
        }
    }
}

impl std::error::Error for Halt {}

/// `return lost("the army window did not open")`
pub fn lost<T>(why: impl Into<String>) -> Res<T> {
    Err(Halt::Lost(why.into()))
}

impl From<std::io::Error> for Halt {
    fn from(e: std::io::Error) -> Halt {
        Halt::Failed(e.to_string())
    }
}

#[derive(Default)]
pub struct Control {
    pub running: AtomicBool,
    pub paused: AtomicBool,
    /// save power: look less often where nothing is urgent
    pub saver: AtomicBool,
    recovery: AtomicBool,
    /// a recovery may only end the part of the bot that can be left at any time
    pub may_recover: AtomicBool,
    hold_until: AtomicU64,
    /// the bot keeps still now: an ordered break waits for the end of a battle
    pub still: AtomicBool,
    /// somebody plays the village on another device
    pub conflict: AtomicBool,
}

impl Control {
    pub fn start(&self) {
        self.running.store(true, SeqCst);
        self.paused.store(false, SeqCst);
        self.recovery.store(false, SeqCst);
        self.set_hold(0.0);
    }

    pub fn stop(&self) {
        self.running.store(false, SeqCst);
        self.paused.store(false, SeqCst);
    }

    pub fn is_running(&self) -> bool {
        self.running.load(SeqCst)
    }

    pub fn is_paused(&self) -> bool {
        self.paused.load(SeqCst)
    }

    pub fn pause(&self, on: bool) {
        self.paused.store(on, SeqCst);
    }

    pub fn ask_recovery(&self) {
        self.set_hold(0.0);
        self.recovery.store(true, SeqCst);
    }

    pub fn recovery_asked(&self) -> bool {
        self.recovery.load(SeqCst)
    }

    pub fn recovery_done(&self) {
        self.recovery.store(false, SeqCst);
        self.set_hold(0.0);
    }

    /// Leave the village alone until this time (seconds since 1970, 0 = no hold).
    pub fn set_hold(&self, until: f64) {
        self.hold_until.store(until.to_bits(), SeqCst);
    }

    pub fn hold(&self) -> f64 {
        f64::from_bits(self.hold_until.load(SeqCst))
    }

    pub fn check(&self) -> Res<()> {
        if !self.is_running() {
            return Err(Halt::Stopped);
        }
        if self.recovery_asked() && self.may_recover.load(SeqCst) {
            return Err(Halt::Recovery);
        }
        Ok(())
    }
}
