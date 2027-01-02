//! What the window knows, and how it puts it into words. Nothing in here draws.
use serde_json::{json, Map, Value};

/// The line of the night: places and heights from 0 to 1.
pub struct Night {
    /// (place, gold, elixir, stars, title, gold in words, elixir in words)
    pub bars: Vec<(f32, f32, f32, i32, String, String, String)>,
    /// (place, height, title, when)
    pub soon: Vec<(f32, f32, String, String)>,
    pub ticks: Vec<(f32, String)>,
    pub width: f32,
    pub now: f32,
    pub clock: String,
}

#[derive(Default)]
pub struct Data {
    /// what the bot is doing, sent by the program
    pub s: Value,
    /// the list of all settings
    pub c: Value,
    /// ui/jobs.json
    pub j: Value,
    /// values of the settings that are shown now
    pub v: Map<String, Value>,
    /// settings the shown account has for itself
    pub own: Vec<String>,
    pub words: Value,
    pub log: Vec<String>,
    pub updates: Value,
    /// the clock of the program minus ours
    pub skew: f64,
    /// the settings of this account are shown; None: the main ones
    pub account: Option<String>,
}

pub fn truthy(v: &Value) -> bool {
    match v {
        Value::Null => false,
        Value::Bool(b) => *b,
        Value::Number(n) => n.as_f64() != Some(0.0),
        Value::String(s) => !s.is_empty(),
        _ => true,
    }
}

fn text(v: &Value) -> String {
    v.as_str().map_or_else(|| if v.is_null() { String::new() } else { v.to_string() }, String::from)
}

pub fn list(v: &Value) -> impl Iterator<Item = &Value> {
    v.as_array().into_iter().flatten()
}

fn now() -> f64 {
    chrono::Utc::now().timestamp_millis() as f64 / 1000.0
}

pub const PLANS: &[(&str, &str, &str)] = &[
    ("lootmax", "50% Loot Maxxing", "troop_edragon"), ("edragon", "Electro Dragons", "troop_edragon"), ("dragon", "Dragons", "troop_dragon"),
    ("valkyrie", "Valkyries", "troop_valkyrie"), ("sminion", "Super Minions", "troop_super_minion"), ("sbarb", "Super Barbarians", "troop_super_barbarian"),
    ("barch", "Barbarians and Archers", "troop_archer"), ("thrower", "Throwers", "troop_thrower"), ("csv", "My own script", ""),
];

impl Data {
    // ---- words and numbers ----

    pub fn lang(&self) -> &str {
        self.s["prefs"]["language"].as_str().unwrap_or("en")
    }

    pub fn rtl(&self) -> bool {
        matches!(self.lang(), "ar" | "fa" | "he" | "ur")
    }

    pub fn t(&self, s: &str) -> String {
        self.words[s].as_str().filter(|w| !w.is_empty()).unwrap_or(s).to_string()
    }

    pub fn tf(&self, s: &str, args: &[&str]) -> String {
        args.iter().enumerate().fold(self.t(s), |t, (i, a)| t.replace(&format!("{{{i}}}"), a))
    }

    /// {text, args} from the program
    fn said(&self, v: &Value) -> String {
        let args: Vec<String> = list(&v["args"]).map(text).collect();
        self.tf(v["text"].as_str().unwrap_or_default(), &args.iter().map(|a| a.as_str()).collect::<Vec<_>>())
    }

    fn marks(&self) -> (&'static str, &'static str) {
        match self.lang() {
            "de" | "es" | "id" | "it" | "nl" | "pt" | "tr" | "vi" => (".", ","),
            "fi" | "fr" | "no" | "pl" | "ru" | "uk" => ("\u{a0}", ","),
            _ => (",", "."),
        }
    }

    /// 1,234,567.5
    pub fn n(&self, v: f64) -> String {
        let (group, point) = self.marks();
        let whole = (v.abs() * 100.0).round() / 100.0;
        let digits = format!("{}", whole.trunc() as u64);
        let mut out = String::new();
        for (i, c) in digits.chars().enumerate() {
            if i > 0 && (digits.len() - i) % 3 == 0 {
                out += group;
            }
            out.push(c);
        }
        let rest = format!("{:.2}", whole.fract());
        let rest = rest[2..].trim_end_matches('0');
        format!("{}{out}{}{rest}", if v < 0.0 { "-" } else { "" }, if rest.is_empty() { "" } else { point })
    }

    /// 1.2M, as the game writes it
    pub fn short(&self, v: f64) -> String {
        if v.abs() < 100_000.0 {
            return self.n(v);
        }
        let units: &[(f64, &str)] = match self.lang() {
            "zh" => &[(1e8, "亿"), (1e4, "万")],
            "tw" => &[(1e8, "億"), (1e4, "萬")],
            "ja" => &[(1e8, "億"), (1e4, "万")],
            "ko" => &[(1e8, "억"), (1e4, "만")],
            _ => &[(1e9, "B"), (1e6, "M"), (1e3, "K")],
        };
        // 999,960 is 1M and not 1,000K
        let (size, unit) = units.iter().find(|u| v.abs() >= u.0 * 0.99995).unwrap_or(&units[units.len() - 1]);
        self.n((v / size * 10.0).round() / 10.0) + unit
    }

    pub fn number(&self, v: &Value) -> String {
        v.as_f64().map_or("–".into(), |x| self.n(x))
    }

    pub fn now(&self) -> f64 {
        now() + self.skew
    }

    pub fn span(&self, sec: f64) -> String {
        let sec = sec.round().max(0.0) as i64;
        let (h, m) = (sec / 3600, sec % 3600 / 60);
        let (hs, ms) = (h.to_string(), m.to_string());
        match (h, m) {
            (0, 0) => self.tf("{0} s", &[&sec.to_string()]),
            (0, _) => self.tf("{0} min", &[&ms]),
            (_, 0) => self.tf("{0} h", &[&hs]),
            _ => self.tf("{0} h {1} min", &[&hs, &ms]),
        }
    }

    pub fn ago(&self, at: f64) -> String {
        let s = self.now() - at;
        if s < 60.0 { self.t("just now") } else { self.tf("{0} ago", &[&self.span(s)]) }
    }

    pub fn soon(&self, at: f64) -> String {
        let s = at - self.now();
        if s < 45.0 { self.t("next round") } else { self.tf("in {0}", &[&self.span(s + 30.0)]) }
    }

    // ---- settings ----

    pub fn setting(&self, k: &str) -> Value {
        list(&self.c["settings"]).find(|s| s["key"] == k).cloned().unwrap_or_else(|| json!({ "key": k, "kind": "text", "title": k }))
    }

    pub fn val(&self, k: &str) -> Value {
        match self.v.get(k) {
            Some(v) if !v.is_null() => v.clone(),
            _ => self.setting(k)["default"].clone(),
        }
    }

    pub fn on(&self, k: &str) -> bool {
        truthy(&self.val(k))
    }

    pub fn num(&self, k: &str) -> f64 {
        let v = self.val(k);
        v.as_f64().or_else(|| v.as_str()?.parse().ok()).unwrap_or(0.0)
    }

    pub fn adv(&self) -> bool {
        self.s["prefs"]["advanced"] == true
    }

    /// Whether what a setting depends on is switched on. `on`: counts as on, because its job shows its options anyway.
    pub fn met(&self, dep: &Value, on: &str) -> bool {
        match dep {
            Value::Null => true,
            Value::String(d) => d.is_empty() || d == on || self.on(d),
            _ => match (dep["any"].as_array(), dep["all"].as_array()) {
                (Some(any), _) => any.iter().any(|d| self.met(d, on)),
                (_, Some(all)) => all.iter().all(|d| self.met(d, on)),
                _ => dep["key"] == on || self.val(dep["key"].as_str().unwrap_or_default()) == dep["is"],
            },
        }
    }

    pub fn help(&self, k: &str) -> String {
        self.t(self.j["help"][k].as_str().or(self.setting(k)["help"].as_str()).unwrap_or_default())
    }

    pub fn names(&self, k: &str) -> Vec<String> {
        text(&self.val(k)).split(',').map(|x| x.trim().to_string()).filter(|x| !x.is_empty()).collect()
    }

    /// What a "Choose" button says.
    pub fn picked(&self, k: &str) -> String {
        let v = self.names(k);
        if v.is_empty() {
            return self.t(if matches!(k, "RAID_MEDALS_PICK" | "SUPER_TROOPS" | "DONATE_TROOPS") { "Choose…" } else { "Everything" });
        }
        if k == "WALL_LEVELS" {
            return self.tf("Level {0}", &[&v.join(", ")]);
        }
        let shown: Vec<String> = v.iter().take(2).map(|x| self.t(&nice(x.split(':').next().unwrap_or_default()))).collect();
        shown.join(", ") + &if v.len() > 2 { format!(" + {}", v.len() - 2) } else { String::new() }
    }

    /// The entries of a list to choose from: what is saved, and what is shown.
    pub fn options(&self, k: &str) -> Vec<(Value, String)> {
        let plain = |all: &[(&str, &str)]| all.iter().map(|(a, b)| (json!(a), self.t(b))).collect::<Vec<_>>();
        match k {
            "account" => std::iter::once((json!(""), self.t("All accounts"))).chain(list(&self.s["accounts"]).map(|a| (a["name"].clone(), text(&a["name"])))).collect(),
            "focus" => list(&self.j["focus"]).map(|f| (f[0].clone(), self.t(&text(&f[1])))).collect(),
            "filter" => plain(&[("all", "Everything"), ("important", "Important only"), ("attacks", "Attacks"), ("problems", "Problems only")]),
            "p:language" => list(&self.s["languages"]).map(|l| (l[0].clone(), text(&l[1]))).collect(),
            "p:theme" => plain(&[("auto", "Like the system"), ("light", "Light"), ("dark", "Dark"), ("contrast", "High contrast")]),
            "p:scale" => [0.9, 1.0, 1.15, 1.3, 1.5].iter().map(|x| (json!(x), format!("{} %", (x * 100.0_f64).round()))).collect(),
            "LOOTMAX_ARMY_SLOT" | "SELECTED_ARMY_SLOT" => (0..9).map(|i| (json!(i), if i == 8 { self.t("The trained army") } else { self.tf("Saved army {0}", &[&(i + 1).to_string()]) })).collect(),
            "START_PROFILE" => std::iter::once((json!(""), self.t("The first one"))).chain(list(&self.s["accounts"]).map(|a| (a["name"].clone(), text(&a["name"])))).collect(),
            _ if k.ends_with("HOUR") => (0..24).map(|h| (json!(h), format!("{h:02}:00"))).collect(),
            _ if k.contains("CSV") && k.ends_with("SCRIPT") => std::iter::once((json!(""), self.t("Standard script"))).chain(list(&self.s["scripts"]).map(|x| (x.clone(), text(x)))).collect(),
            _ => list(&self.setting(k)["choices"]).map(|c| (c[0].clone(), self.t(&text(&c[1])))).collect(),
        }
    }

    pub fn chosen(&self, k: &str, filter: &str) -> Value {
        match k {
            "account" => json!(self.account.clone().unwrap_or_default()),
            "focus" => json!(self.focus()),
            "filter" => json!(filter),
            _ => match k.strip_prefix("p:") {
                Some(p) => self.s["prefs"][p].clone(),
                None => match self.val(k) {
                    Value::Null => json!(""),
                    v => v,
                },
            },
        }
    }

    // ---- jobs ----

    pub fn plan(&self) -> String {
        if self.on("LOOTMAX_ENABLED") { "lootmax".into() } else { text(&self.val("SELECTED_ATTACK_STRATEGY")) }
    }

    pub fn job_on(&self, j: &Value) -> bool {
        j["master"].as_str().is_none_or(|m| self.on(m))
    }

    pub fn focus(&self) -> String {
        let all: Vec<&Value> = list(&self.j["focus"]).collect();
        let first = |f: &Value| f[3].as_object().and_then(|m| m.keys().next().cloned()).unwrap_or_default();
        all.iter().skip(1).find(|f| self.on(&first(f))).or(all.first()).map(|f| text(&f[0])).unwrap_or_default()
    }

    /// Whether the job runs with what is chosen above the list ("Only attacks" and so on).
    pub fn plays(&self, j: &Value) -> bool {
        let focus = self.focus();
        let some: &[&str] = match focus.as_str() {
            "farm" => &["fight", "time"],
            "builder" => &["builderbase", "collect", "time"],
            "donate" => &["donate", "time"],
            "games" => &["attack", "early", "clangames", "time"],
            _ => return true,
        };
        let (id, group) = (j["id"].as_str().unwrap_or_default(), j["group"].as_str().unwrap_or_default());
        some.contains(&id) || some.contains(&group) && !(focus == "farm" && matches!(id, "builderbase" | "war"))
    }

    pub fn changed(&self, k: &str) -> bool {
        let d = self.setting(k)["default"].clone();
        !k.starts_with('@') && !d.is_null() && self.val(k) != d
    }

    /// One line that says what the job will do, so nobody has to open it to know.
    pub fn say(&self, j: &Value) -> String {
        let about = self.t(j["about"].as_str().unwrap_or_default());
        if !self.job_on(j) {
            return about;
        }
        let v = |k: &str| self.number(&self.val(k));
        let hour = |k: &str| format!("{:02}:00", self.num(k) as i64);
        match j["id"].as_str().unwrap_or_default() {
            "attack" => {
                let plan = PLANS.iter().find(|p| p.0 == self.plan()).map(|p| self.t(p.1)).unwrap_or_default();
                let least: Vec<String> = [("ATTACK_MIN_GOLD", "gold"), ("ATTACK_MIN_ELIXIR", "elixir"), ("ATTACK_MIN_DARK", "dark elixir")].iter()
                    .filter(|(k, _)| self.on(k)).map(|(k, n)| format!("{} {}", self.short(self.num(k)), self.t(n))).collect();
                plan + ". " + &if self.on("XP_FARMING") || least.is_empty() { self.t("Takes any base.") } else { self.tf("From {0}.", &[&least.join(", ")]) }
            }
            "early" => {
                let all: Vec<String> = [
                    self.on("END_BATTLE_STARS").then(|| self.tf("{0} stars", &[&v("END_BATTLE_STARS")])),
                    self.on("END_BATTLE_DAMAGE").then(|| v("END_BATTLE_DAMAGE") + " %"),
                    self.on("END_BATTLE_NO_CHANGE_SECONDS").then(|| self.tf("{0} s without a change", &[&v("END_BATTLE_NO_CHANGE_SECONDS")])),
                ].into_iter().flatten().collect();
                if all.is_empty() { self.t("Choose when to leave.") } else { all.join(", ") }
            }
            "builderbase" if self.on("BB_ROTATE") => self.t("Takes turns with the home village."),
            "builderbase" => self.tf("{0} battles every {1}.", &[&v("BB_ATTACKS_PER_VISIT"), &self.span(self.num("BB_INTERVAL_MINUTES") * 60.0)]),
            "buildings" => self.picked("UPGRADE_PICK_BUILDINGS")
                + &if self.on("AUTO_UPGRADE_KEEP_BUILDERS") { ". ".to_string() + &self.tf("Keeps {0} builders free.", &[&v("AUTO_UPGRADE_KEEP_BUILDERS")]) } else { String::new() },
            "walls" => self.tf("From {0} % full.", &[&v("WALL_MIN_FILL")]) + &if self.names("WALL_LEVELS").is_empty() { String::new() } else { " ".to_string() + &self.picked("WALL_LEVELS") },
            "lab" => self.picked("UPGRADE_PICK_LAB"),
            "pets" => self.picked("UPGRADE_PICK_PETS"),
            "equipment" => self.picked("UPGRADE_PICK_EQUIPMENT"),
            "supertroops" => self.picked("SUPER_TROOPS"),
            "ranked" => self.tf("Up to {0} a day.", &[&v("RANKED_MAX_PER_DAY")]),
            "war" => self.tf("Up to {0} attacks a war.", &[&v("WAR_MAX_ATTACKS")]),
            "medals" => self.picked("RAID_MEDALS_PICK"),
            "clangames" if self.names("CG_PICK").is_empty() => self.t("Every challenge it can do."),
            "clangames" => self.picked("CG_PICK"),
            "hours" => format!("{} – {}", hour("SCHED_START_HOUR"), hour("SCHED_END_HOUR")),
            "breaks" => self.tf("Every {0} to {1} min, for {2} to {3} min.", &[&v("SCHED_BREAK_EVERY_MIN"), &v("SCHED_BREAK_EVERY_MAX"), &v("SCHED_BREAK_LENGTH_MIN"), &v("SCHED_BREAK_LENGTH_MAX")]),
            "stop" => {
                let all: Vec<String> = [
                    self.on("END_AFTER_HOURS").then(|| self.tf("after {0} h", &[&v("END_AFTER_HOURS")])),
                    self.on("END_AFTER_ATTACKS").then(|| self.tf("after {0} attacks", &[&v("END_AFTER_ATTACKS")])),
                    self.on("END_AFTER_GOLD").then(|| self.tf("at {0} gold", &[&self.short(self.num("END_AFTER_GOLD"))])),
                ].into_iter().flatten().collect();
                if all.is_empty() { self.t("Choose a goal.") } else { all.join(", ") }
            }
            _ => about,
        }
    }

    // ---- home ----

    pub fn phase(&self) -> &str {
        self.s["phase"].as_str().unwrap_or("stopped")
    }

    pub fn active(&self) -> bool {
        !matches!(self.phase(), "stopped" | "problem")
    }

    pub fn phase_text(&self) -> String {
        self.t(match self.phase() {
            "starting" => "Starting",
            "running" => "Running",
            "paused" => "Paused",
            "resting" => "Resting",
            "stopping" => "Stopping",
            "problem" => "Stopped by a problem",
            _ => "Not running",
        })
    }

    pub fn headline(&self) -> String {
        match self.phase() {
            "running" if truthy(&self.s["doing"]["text"]) => self.said(&self.s["doing"]),
            p => self.t(match p {
                "running" => "Working",
                "starting" => "Starting",
                "paused" => "Paused",
                "resting" => "Resting",
                "stopping" => "Stopping",
                "problem" => "The bot needs you",
                _ => "Ready when you are",
            }),
        }
    }

    pub fn subline(&self) -> String {
        match self.phase() {
            "problem" => self.said(&self.s["problem"]),
            "resting" => match self.s["until"].as_f64() {
                Some(at) => {
                    self.tf("Plays again at {0}.", &[&self.time(at)])
                }
                None => self.said(&self.s["doing"]),
            },
            "running" => self.s["account"].as_str().map(|a| self.tf("Account: {0}", &[a])).unwrap_or_default(),
            "starting" => self.t("Getting the emulator and the game ready."),
            "paused" => self.t("The bot leaves the game alone until you continue."),
            "stopping" => self.t("Finishing the last move."),
            _ => self.t("Press Start. The bot opens the game if it has to."),
        }
    }

    pub fn elapsed(&self) -> f64 {
        let s = &self.s["stats"];
        let f = |k: &str| s[k].as_f64().unwrap_or(0.0);
        (s["paused_since"].as_f64().unwrap_or_else(|| self.now()) - f("started") - f("paused_total")).max(0.0)
    }

    pub fn clock(&self) -> String {
        let s = self.elapsed() as i64;
        format!("{:02}:{:02}:{:02}", s / 3600, s % 3600 / 60, s % 60)
    }

    pub fn an_hour(&self, res: &str) -> String {
        let v = self.s["stats"][res].as_f64().unwrap_or(0.0);
        if v == 0.0 { String::new() } else { self.tf("{0} an hour", &[&self.short((v / (self.elapsed() / 3600.0).max(1.0 / 60.0)).round())]) }
    }

    pub fn stars_average(&self) -> String {
        let all: Vec<f64> = list(&self.s["stats"]["stars"]).filter_map(Value::as_f64).collect();
        if !truthy(&self.s["stats"]["attacks"]) {
            return String::new();
        }
        let sum: f64 = all.iter().enumerate().map(|(i, x)| i as f64 * x).sum();
        self.tf("{0} stars on average", &[&self.n((sum / all.iter().sum::<f64>().max(1.0) * 10.0).round() / 10.0)])
    }

    /// 22:47
    pub fn time(&self, at: f64) -> String {
        chrono::DateTime::from_timestamp((at - self.skew) as i64, 0).map(|d| d.with_timezone(&chrono::Local).format("%H:%M").to_string()).unwrap_or_default()
    }

    /// (stars, gold, elixir, dark elixir, about, time)
    pub fn battle(&self, b: &Value) -> (i32, [String; 3], String, String) {
        let kind = match b["kind"].as_str() {
            Some("ranked") => self.t("Ranked battle"),
            Some("war") => self.t("War attack"),
            _ => String::new(),
        };
        let th = b["townhall"].as_u64().map(|t| self.tf("Town Hall {0}", &[&t.to_string()])).unwrap_or_default();
        let about: Vec<String> = [th, kind, text(&b["account"])].into_iter().filter(|x| !x.is_empty()).collect();
        (b["stars"].as_i64().unwrap_or(0) as i32, std::array::from_fn(|i| self.number(&b["won"][i])), about.join(" · "), self.time(b["at"].as_f64().unwrap_or(0.0)))
    }

    /// What comes next: (name, when, the time)
    pub fn next(&self) -> Vec<(String, String, f64)> {
        let mut all: Vec<(String, f64, bool)> = list(&self.j["jobs"]).filter(|j| j["master"].is_string() && self.job_on(j) && self.plays(j))
            .filter_map(|j| Some((self.t(j["title"].as_str()?), self.s["next"][j["id"].as_str()?].as_f64()?, false))).collect();
        all.extend(list(&self.s["builders"]).filter_map(|b| Some((self.t(b["name"].as_str()?), b["at"].as_f64()?, true))));
        all.sort_by(|a, b| a.1.total_cmp(&b.1));
        all.into_iter().map(|(n, at, ready)| (n, if ready { self.tf("ready {0}", &[&self.soon(at)]) } else { self.soon(at) }, at)).collect()
    }

    /// The attacks on a line of time. `most`: so many minutes at most; `ahead`: room for what comes, as a part of them.
    pub fn night(&self, most: f64, ahead: f64) -> Night {
        let now = self.now();
        let at = |b: &Value| b["at"].as_f64().unwrap_or(0.0);
        let won = |b: &Value, i: usize| b["won"][i].as_f64().unwrap_or(0.0).max(0.0);
        let all: Vec<&Value> = list(&self.s["battles"]).filter(|b| (0.0..most * 60.0).contains(&(now - at(b)))).collect();
        let oldest = all.iter().map(|b| now - at(b)).fold(0.0, f64::max);
        let past = if all.is_empty() { 7200.0 } else { (oldest + 300.0).clamp(2700.0, most * 60.0) };
        let (from, total) = (now - past, past * (1.0 + ahead));
        let place = |t: f64| ((t - from) / total) as f32;
        let top = all.iter().map(|b| won(b, 0) + won(b, 1)).fold(300_000.0, f64::max);
        let bars = all.iter().rev().map(|b| {
            let (stars, [gold, elixir, _], about, time) = self.battle(b);
            (place(at(b)), (won(b, 0) / top) as f32, (won(b, 1) / top) as f32, stars, if about.is_empty() { time } else { format!("{time}, {about}") }, gold, elixir)
        }).collect();
        let soon = self.next().into_iter().filter(|n| ahead > 0.1 && n.2 < from + total * 0.995).take(3).enumerate()
            .map(|(i, (title, when, t))| { let x = place(t).max(place(now) + 0.02); (x, [0.76, 0.5, 0.25][i], title, when) }).collect();
        // full hours of the clock on the wall
        let step = [1800.0, 3600.0, 7200.0, 10800.0, 21600.0].into_iter().find(|s| total / s <= 7.0).unwrap_or(43200.0);
        let off = chrono::Local::now().offset().local_minus_utc() as f64 - self.skew;
        let first = ((from + off) / step).ceil() as i64;
        let ticks = (first..first + 9).map(|i| i as f64 * step - off).map(|t| (place(t), self.time(t))).filter(|t| (0.03..0.97).contains(&t.0)).collect();
        Night { bars, soon, ticks, width: (126.0 / total) as f32, now: place(now), clock: self.time(now) }
    }

    /// The headline in large letters, and what stands in brackets behind it.
    pub fn headline_parts(&self) -> (String, String) {
        let all = self.headline();
        match all.char_indices().find(|c| matches!(c.1, '(' | '（')) {
            Some((i, c)) if i > 3 && all.ends_with([')', '）']) => {
                let inside = all[i + c.len_utf8()..].trim_end_matches([')', '）']);
                (all[..i].trim().to_string(), inside.to_string())
            }
            _ => (all, String::new()),
        }
    }

    /// The picture of the village that fits to what the bot does.
    pub fn scene(&self) -> &'static str {
        let doing = self.s["doing"]["text"].as_str().unwrap_or_default();
        let has = |words: &[&str]| words.iter().any(|w| doing.contains(w));
        if self.phase() != "running" {
            "rest"
        } else if has(&["Searching", "Looking for a base"]) {
            "search"
        } else if has(&["Attacking", "Fighting", "Raiding", "battle", "to attack"]) {
            "attack"
        } else if has(&["pgrad", "Forge"]) {
            "build"
        } else {
            "rest"
        }
    }

    /// When the accounts play: for each one what to say about it, and its turns as (place, width, now).
    pub fn turns(&self) -> Vec<(String, Vec<(f32, f32, bool)>)> {
        let all: Vec<(&str, bool)> = list(&self.s["accounts"]).map(|a| (a["name"].as_str().unwrap_or_default(), a["enabled"] == true)).collect();
        let on: Vec<usize> = (0..all.len()).filter(|i| all[*i].1).collect();
        let minutes = self.num("VILLAGE_SWITCH_MINUTES").max(1.0);
        let mut out = vec![(String::new(), vec![]); all.len()];
        if on.is_empty() || !self.on("MULTI_VILLAGE_ENABLED") {
            return out;
        }
        let playing = self.s["account"].as_str().filter(|_| self.active()).and_then(|a| on.iter().position(|i| all[*i].0 == a));
        // full storages end a turn: then nobody knows when
        let left = self.s["turn"].as_f64().filter(|_| playing.is_some() && !self.on("SWITCH_ON_LOOT_FULL")).map(|t| ((t - self.now()) / 60.0).clamp(0.0, minutes));
        let slots = (on.len() * 4).clamp(8, 24);
        let (mut at, whole) = (0.0, minutes * slots as f64);
        for n in 0..=slots {
            let who = on[(playing.unwrap_or(0) + n) % on.len()];
            let long = if n == 0 { left.unwrap_or(minutes).max(minutes * 0.12) } else { minutes };
            let now = n == 0 && playing.is_some();
            if out[who].1.is_empty() {
                out[who].0 = if now { self.t("Playing") } else if left.is_some() { self.soon(self.now() + at * 60.0) } else { String::new() };
            }
            if at < whole {
                out[who].1.push(((at / whole) as f32, (long.min(whole - at) / whole) as f32, now));
            }
            at += long;
        }
        out
    }

    pub fn facts(&self) -> Vec<(String, String)> {
        let s = &self.s["stats"];
        if !self.adv() || !truthy(&s["attacks"]) {
            return vec![];
        }
        let mut th: Vec<(String, i64)> = s["townhalls"].as_object().into_iter().flatten().filter(|(k, _)| k.parse::<u32>().is_ok_and(|k| k > 0)).map(|(k, v)| (k.clone(), v.as_i64().unwrap_or(0))).collect();
        th.sort_by_key(|t| -t.1);
        let games = &self.s["clangames"];
        let games: Vec<String> = [
            games["challenge"].as_str().filter(|c| !c.is_empty()).or(games["state"].as_str()).map(|x| self.t(x)).unwrap_or_default(),
            if truthy(&games["points"]) { self.tf("{0} points", &[&self.number(&games["points"])]) } else { String::new() },
        ].into_iter().filter(|x| !x.is_empty()).collect();
        let count = |v: &Value| if truthy(v) { self.number(v) } else { String::new() };
        [
            ("Stars per attack", (0..4).map(|i| format!("{i}★ {}", s["stars"][i])).collect::<Vec<_>>().join("   ")),
            ("Town Halls attacked", th.iter().take(4).map(|(k, v)| format!("{}: {v}", self.tf("Town Hall {0}", &[k]))).collect::<Vec<_>>().join(", ")),
            ("Walls upgraded", count(&s["walls"])), ("Troops donated", count(&s["troops_donated"])), ("Spells donated", count(&s["spells_donated"])),
            ("Requests answered", count(&s["requests_answered"])), ("Builder Base battles", count(&s["builder"]["attacks"])), ("Clan Games", games.join(", ")),
        ].into_iter().filter(|x| !x.1.is_empty()).map(|(k, v)| (self.t(k), v)).collect()
    }

    // ---- log ----

    /// Whether a line is shown with this filter and this search.
    pub fn seen(line: &str, filter: &str, look: &str) -> bool {
        (match filter {
            "attacks" => ["[BATTLE", "[ATTACK", "[SEARCH", "[DEPLOY", "[CARD"].iter().any(|w| line.contains(w)),
            "problems" => bad(line),
            "important" => bad(line) || good(line),
            _ => true,
        }) && (look.is_empty() || line.to_lowercase().contains(&look.to_lowercase()))
    }
}

fn bad(line: &str) -> bool {
    let l = line.to_lowercase();
    ["error", "fail", "stuck", "recover", "crash", "lost", "not found", "problem", "warn"].iter().any(|w| l.contains(w))
}

fn good(line: &str) -> bool {
    let l = line.to_lowercase();
    ["result:", "loot good", "started", "upgraded", "collected", "donated", "bought", "claimed"].iter().any(|w| l.contains(w))
}

/// (time, text, 0 plain / 1 good / 2 bad)
pub fn line(l: &str) -> (&str, &str, i32) {
    let tone = if bad(l) { 2 } else if good(l) { 1 } else { 0 };
    let b = l.as_bytes();
    if b.len() > 9 && b[2] == b':' && b[5] == b':' && b[8] == b' ' { (&l[..8], &l[9..], tone) } else { ("", l, tone) }
}

pub fn nice(x: &str) -> String {
    let x = ["troop_", "spell_", "siege_", "hero_"].iter().find_map(|p| x.strip_prefix(p)).unwrap_or(x).replace('_', " ");
    let mut c = x.chars();
    c.next().map(|f| f.to_uppercase().collect::<String>() + c.as_str()).unwrap_or_default()
}

/// "800k", "1.2m", "1 200 000" and "1,200,000" are all fine.
pub fn read_number(typed: &str) -> Option<f64> {
    let s: String = typed.trim().to_lowercase().chars().filter(|c| !matches!(c, ' ' | '\'' | '’' | '\u{a0}' | '\u{202f}')).collect();
    let end = s.find(|c: char| !(c.is_ascii_digit() || c == '.' || c == ',')).unwrap_or(s.len());
    let (digits, unit) = s.split_at(end);
    let times = match unit.chars().next() {
        Some('k') => 1e3,
        Some('m') => 1e6,
        Some('b') => 1e9,
        _ => 1.0,
    };
    // a point or comma with exactly three digits after it parts thousands
    let groups: Vec<&str> = digits.split(['.', ',']).collect();
    let plain = if times == 1.0 && groups.len() > 1 && groups[1..].iter().all(|g| g.len() == 3) { groups.concat() } else { digits.replacen(',', ".", 1) };
    plain.parse::<f64>().ok().map(|v| v * times)
}

pub fn clamp(s: &Value, v: f64) -> Value {
    let v = v.max(s["min"].as_f64().unwrap_or(0.0)).min(s["max"].as_f64().unwrap_or(1e12));
    if s["kind"] == "float" { json!((v * 1000.0).round() / 1000.0) } else { json!(v.round() as i64) }
}

#[cfg(test)]
mod tests {
    use super::*;

    fn data(lang: &str) -> Data {
        Data { s: json!({ "prefs": { "language": lang } }), ..Default::default() }
    }

    #[test]
    fn the_line_of_the_night() {
        let mut d = data("en");
        let empty = d.night(126.0, 0.57);
        assert!(empty.bars.is_empty() && empty.soon.is_empty() && empty.ticks.len() >= 3 && (0.6..0.7).contains(&empty.now));
        let b = |min: f64, gold: i64, stars: i32| json!({ "at": now() - min * 60.0, "won": [gold, gold, 0], "stars": stars });
        d.s["battles"] = json!([b(1.0, 500_000, 1), b(60.0, 1_000_000, 3), b(500.0, 9_000_000, 2)]);
        let n = d.night(126.0, 0.57);
        // the oldest is out of sight and does not decide how high the others are
        assert_eq!(n.bars.iter().map(|b| (b.1, b.2, b.3)).collect::<Vec<_>>(), [(0.5, 0.5, 3), (0.25, 0.25, 1)]);
        assert!(n.bars[0].0 < n.bars[1].0 && n.bars[1].0 < n.now);
        let whole = d.night(720.0, 0.012);
        assert!(whole.bars.len() == 3 && whole.now > 0.98 && whole.ticks.windows(2).all(|t| t[0].0 < t[1].0));
    }

    #[test]
    fn whose_turn_it_is() {
        let mut d = data("en");
        d.s["accounts"] = json!([{ "name": "a", "enabled": true }, { "name": "b", "enabled": false }, { "name": "c", "enabled": true }]);
        assert!(d.turns().iter().all(|t| t.0.is_empty() && t.1.is_empty()), "they don't take turns");
        d.v = Map::from_iter([("MULTI_VILLAGE_ENABLED".into(), json!(true)), ("VILLAGE_SWITCH_MINUTES".into(), json!(30))]);
        let t = d.turns();
        assert!(t[0].1[0].0 == 0.0 && !t[0].1[0].2 && t[1].1.is_empty() && t[2].1[0].0 > 0.0);
        // c plays, for ten more minutes
        (d.s["phase"], d.s["account"], d.s["turn"]) = (json!("running"), json!("c"), json!(now() + 600.0));
        let t = d.turns();
        assert_eq!((t[2].0.as_str(), t[2].1[0].2), ("Playing", true));
        assert!(t[0].0.starts_with("in 10"), "{}", t[0].0);
        assert!(t.iter().flat_map(|t| &t.1).all(|t| t.0 + t.1 < 1.001));
        // with "switch when storages are full" nobody knows when
        d.v.insert("SWITCH_ON_LOOT_FULL".into(), json!(true));
        assert_eq!(d.turns()[0].0, "");
    }

    #[test]
    fn what_stands_over_the_village() {
        let mut d = data("en");
        assert_eq!(d.scene(), "rest");
        d.s["phase"] = json!("running");
        for (doing, args, scene, parts) in [("Searching for a base ({0} skipped)", json!([14]), "search", ("Searching for a base", "14 skipped")), ("Attacking a base", json!([]), "attack", ("Attacking a base", "")),
            ("Upgrading walls", json!([]), "build", ("Upgrading walls", "")), ("Looking after the village", json!([]), "rest", ("Looking after the village", ""))] {
            d.s["doing"] = json!({ "text": doing, "args": args });
            assert_eq!(d.scene(), scene);
            assert_eq!(d.headline_parts(), (parts.0.to_string(), parts.1.to_string()));
        }
    }

    #[test]
    fn numbers_as_people_write_them() {
        for (typed, v) in [("800k", 8e5), ("1.2m", 1.2e6), ("1,2 M", 1.2e6), ("1 200 000", 1.2e6), ("1,200,000", 1.2e6), ("1.200.000", 1.2e6), ("1,200", 1200.0), ("2.5", 2.5), ("0", 0.0), ("400000 gold", 4e5)] {
            assert_eq!(read_number(typed), Some(v), "{typed}");
        }
        assert_eq!(read_number("many"), None);
        assert_eq!(read_number(""), None);
    }

    #[test]
    fn numbers_as_people_read_them() {
        let (en, de, zh) = (data("en"), data("de"), data("zh"));
        assert_eq!((en.n(1234567.0), de.n(1234567.0), en.n(2.5), de.n(2.5), en.n(-12.0)), ("1,234,567".into(), "1.234.567".into(), "2.5".into(), "2,5".into(), "-12".into()));
        assert_eq!((en.short(99_999.0), en.short(812_300.0), en.short(999_960.0), en.short(23_110_850.0)), ("99,999".into(), "812.3K".into(), "1M".into(), "23.1M".into()));
        assert_eq!((de.short(1_250_000.0), zh.short(812_300.0)), ("1,3M".into(), "81.2万".into()));
    }

    #[test]
    fn log_lines() {
        assert_eq!(line("12:01:10 [HOME]Village confirmed"), ("12:01:10", "[HOME]Village confirmed", 0));
        assert_eq!(line("[ARMY] button not found").2, 2);
        assert!(Data::seen("x [BATTLE] Result: 2", "attacks", "result") && !Data::seen("x [HOME]", "attacks", ""));
        assert_eq!(line("ééé:ab:cd e").0, "");
    }

    #[test]
    fn dependencies() {
        let mut d = data("en");
        d.v = Map::from_iter([("A".to_string(), json!(true)), ("B".to_string(), json!("csv"))]);
        assert!(d.met(&Value::Null, "") && d.met(&json!("A"), "") && !d.met(&json!("C"), "") && d.met(&json!("C"), "C"));
        assert!(d.met(&json!({ "key": "B", "is": "csv" }), "") && !d.met(&json!({ "all": ["A", "C"] }), "") && d.met(&json!({ "any": ["A", "C"] }), ""));
    }
}
