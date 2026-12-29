use std::collections::BTreeMap;

#[derive(Clone, Debug, Default, PartialEq)]
pub struct Stats {
    pub started: f64,
    pub paused_since: Option<f64>,
    pub paused_total: f64,
    pub attacks: u32,
    pub gold: i64,
    pub elixir: i64,
    pub dark: i64,
    /// battles that ended with 0, 1, 2 and 3 stars
    pub stars: [u32; 4],
    /// attacks per Town Hall level, 0 = not recognised
    pub townhalls: BTreeMap<u32, u32>,
    pub walls: u32,
    pub troops_donated: u32,
    pub spells_donated: u32,
    pub requests_answered: u32,
    pub builder: BuilderStatus,
}

/// What the Builder Base page of the dashboard shows.
#[derive(Clone, Debug, PartialEq)]
pub struct BuilderStatus {
    pub attacks: u32,
    pub status: String,
    pub gold: Option<i64>,
    pub elixir: Option<i64>,
    pub resources_at: Option<f64>,
    pub cart_at: Option<f64>,
}

impl Default for BuilderStatus {
    fn default() -> Self {
        BuilderStatus { attacks: 0, status: "Not visited".into(), gold: None, elixir: None, resources_at: None, cart_at: None }
    }
}

impl Stats {
    pub fn new(now: f64) -> Stats {
        Stats { started: now, ..Default::default() }
    }

    pub fn elapsed(&self, now: f64) -> f64 {
        (self.paused_since.unwrap_or(now) - self.started - self.paused_total).max(0.0)
    }

    pub fn clock(&self, now: f64) -> String {
        let s = self.elapsed(now) as u64;
        format!("{:02}:{:02}:{:02}", s / 3600, s % 3600 / 60, s % 60)
    }

    pub fn pause(&mut self, now: f64) {
        self.paused_since.get_or_insert(now);
    }

    pub fn resume(&mut self, now: f64) {
        if let Some(t) = self.paused_since.take() {
            self.paused_total += now - t;
        }
    }

    pub fn record_stars(&mut self, stars: usize) {
        if stars < 4 {
            self.stars[stars] += 1;
        }
    }

    /// `name` is the picture's name (th17), None when the Town Hall was not recognised.
    pub fn record_townhall(&mut self, name: Option<&str>) {
        let level = name.and_then(|n| n.strip_prefix("th")?.parse().ok()).filter(|n| (1..=19).contains(n)).unwrap_or(0);
        *self.townhalls.entry(level).or_default() += 1;
    }

    /// Gold, elixir and dark elixir per hour.
    pub fn per_hour(&self, now: f64) -> [i64; 3] {
        let hours = (self.elapsed(now) / 3600.0).max(0.01);
        [self.gold, self.elixir, self.dark].map(|v| (v as f64 / hours) as i64)
    }
}
