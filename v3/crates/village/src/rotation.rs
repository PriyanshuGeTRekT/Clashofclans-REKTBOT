//! Taking turns between the home village and the Builder Base, by minutes or until the storages are full.
use core3::{Bot, Config, Frame};

/// Is taking turns switched on, and is there a home village to return to?
pub fn enabled(cfg: &Config) -> bool {
    cfg.on("BB_ROTATE") && cfg.on("BB_ATTACKS_ENABLED") && !cfg.on("BB_ONLY") && !cfg.on("DONATE_ONLY")
        && !(cfg.on("CLAN_GAMES") && cfg.on("CG_ONLY"))
}

fn seconds(cfg: &Config, key: &str) -> f64 {
    60.0 * cfg.int(key).clamp(1, 1440) as f64
}

#[derive(Clone)]
pub struct Rotation {
    home: f64,
    builder: f64,
    /// gold and elixir at which the Builder Base counts as full, 0: does not matter
    caps: [i64; 2],
    home_until: f64,
    builder_until: f64,
    /// the farm loop's reason to go home early: its schedule, its end conditions
    leave: Option<fn(&Bot) -> bool>,
}

impl Rotation {
    /// None when it is switched off. The time at home starts now.
    pub fn new(b: &Bot) -> Option<Rotation> {
        let cfg = b.cfg();
        enabled(&cfg).then(|| {
            let home = seconds(&cfg, "BB_HOME_MINUTES");
            Rotation {
                home,
                builder: seconds(&cfg, "BB_VISIT_MINUTES"),
                caps: [cfg.int("BB_GOLD_CAP"), cfg.int("BB_ELIXIR_CAP")],
                home_until: b.now() + home,
                builder_until: 0.0,
                leave: None,
            }
        })
    }

    /// Asked before every battle on the Builder Base; true ends the visit.
    pub fn leave_when(&mut self, leave: fn(&Bot) -> bool) {
        self.leave = Some(leave);
    }

    pub(crate) fn must_leave(&self, b: &Bot) -> bool {
        self.leave.is_some_and(|f| f(b))
    }

    pub fn start_home(&mut self, b: &Bot) {
        self.home_until = b.now() + self.home;
    }

    pub fn start_builder(&mut self, b: &Bot) {
        self.builder_until = b.now() + self.builder;
    }

    /// Time that was spent elsewhere (Clan Capital) does not count as time at home.
    pub fn not_counted(&mut self, seconds: f64) {
        self.home_until += seconds.max(0.0);
    }

    pub fn home_due(&self, b: &Bot) -> bool {
        b.now() >= self.home_until
    }

    pub fn builder_due(&self, b: &Bot) -> bool {
        b.now() >= self.builder_until
    }

    /// All three storages at home are full. A village without dark elixir never is: its missing bar looks empty.
    pub fn home_full(&self, b: &Bot, f: &Frame) -> bool {
        b.vision.storage_full(f).iter().all(|full| *full)
    }

    /// The bars of the Builder Base have other colours: its counters are compared with the amounts that were typed in.
    pub fn builder_full(&self, b: &Bot, f: &Frame) -> bool {
        let (gold, elixir) = b.vision.read_loot(f);
        self.caps != [0, 0] && [gold, elixir].iter().zip(self.caps).all(|(have, cap)| cap == 0 || *have >= cap)
    }
}
