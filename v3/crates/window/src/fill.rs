//! Puts what is known on the page that is open. Only what is different is drawn again.
use crate::data::{self, list, Data, PLANS};
use crate::made::*;
use crate::{act, image, Dialog, Here, View};
use serde_json::Value;
use slint::{ComponentHandle, Model, ModelRc, SharedString, VecModel};
use std::cell::RefCell;
use std::rc::Rc;

type List<T> = Rc<VecModel<T>>;

/// The lists of the window. They stay the same objects, so that a change of one line touches this line only.
#[derive(Default)]
pub struct Models {
    pages: List<Page>, notices: List<Notice>, bars: List<Bar>, soon: List<Soon>, ticks: List<Tick>, facts: List<Fact>,
    groups: List<JobGroup>, jobs: RefCell<Vec<(String, List<Job>)>>, options: List<Row>, plans: List<Plan>, needs: List<SharedString>,
    account_options: List<Row>, accounts: List<Account>, turns: RefCell<Vec<List<Turn>>>, battles: List<Battle>, pub log: List<LogLine>,
    emulator: List<Row>, farm: List<Row>, looks: List<Row>, phone: List<Row>, site: List<Row>, about: List<Row>, found: List<Found>, checks: List<Check>,
    welcome: List<Row>, welcome_jobs: List<Job>, dialog_facts: List<Fact>, tiles: List<TileGroup>, shots: List<Shot>, tile_lists: RefCell<Vec<(String, List<Tile>)>>,
}

fn sync<T: Clone + PartialEq + 'static>(m: &VecModel<T>, new: Vec<T>) {
    while m.row_count() > new.len() {
        m.remove(m.row_count() - 1);
    }
    for (i, x) in new.into_iter().enumerate() {
        if i >= m.row_count() {
            m.push(x);
        } else if m.row_data(i).as_ref() != Some(&x) {
            m.set_row_data(i, x);
        }
    }
}

/// Lists in groups with a title: the lines stay the same objects too.
fn grouped<T: Clone + PartialEq + 'static, G: Clone + 'static>(outer: &VecModel<G>, kept: &RefCell<Vec<(String, List<T>)>>, new: Vec<(String, Vec<T>)>, make: impl Fn(&str, ModelRc<T>) -> G) {
    let mut kept = kept.borrow_mut();
    let same = kept.len() == new.len() && kept.iter().zip(&new).all(|(a, b)| a.0 == b.0);
    if same {
        kept.iter().zip(new).for_each(|(k, n)| sync(&k.1, n.1));
    } else {
        *kept = new.into_iter().map(|(t, l)| (t, Rc::new(VecModel::from(l)))).collect();
        outer.set_vec(kept.iter().map(|(t, l)| make(t, l.clone().into())).collect::<Vec<_>>());
    }
}

impl Models {
    pub fn give(&self, a: &App) {
        fn m<T: Clone + 'static>(l: &List<T>) -> ModelRc<T> {
            l.clone().into()
        }
        a.set_pages(m(&self.pages));
        a.set_notices(m(&self.notices));
        a.set_bars(m(&self.bars));
        a.set_soon(m(&self.soon));
        a.set_ticks(m(&self.ticks));
        a.set_facts(m(&self.facts));
        a.set_groups(m(&self.groups));
        a.set_options_of_job(m(&self.options));
        a.set_plans(m(&self.plans));
        a.set_needs(m(&self.needs));
        a.set_account_options(m(&self.account_options));
        a.set_accounts(m(&self.accounts));
        a.set_battles(m(&self.battles));
        a.set_log(m(&self.log));
        a.set_emulator(m(&self.emulator));
        a.set_farm(m(&self.farm));
        a.set_looks(m(&self.looks));
        a.set_phone(m(&self.phone));
        a.set_site_options(m(&self.site));
        a.set_report_shots(m(&self.shots));
        a.set_about(m(&self.about));
        a.set_found(m(&self.found));
        a.set_checks(m(&self.checks));
        a.set_welcome_options(m(&self.welcome));
        a.set_welcome_jobs(m(&self.welcome_jobs));
        a.set_dialog_facts(m(&self.dialog_facts));
        a.set_tiles(m(&self.tiles));
    }
}

fn s(v: &Value) -> SharedString {
    v.as_str().unwrap_or_default().into()
}

fn strs(v: &Value) -> Vec<String> {
    list(v).filter_map(|x| x.as_str().map(String::from)).collect()
}

/// The line of one setting. None: it does not count now, because what it depends on is off.
fn row(d: &Data, k: &str, master: &str) -> Option<Row> {
    let mut r = Row { key: k.into(), index: -1, ..Default::default() };
    if k == "@plan" {
        return Some(Row { kind: "plans".into(), title: d.t("Attack plan").into(), ..r });
    }
    let key = match k {
        "@army" if d.on("LOOTMAX_ENABLED") => "LOOTMAX_ARMY_SLOT",
        "@army" => "SELECTED_ARMY_SLOT",
        k => k,
    };
    let set = d.setting(key);
    if k != "@army" && !d.met(&set["depends_on"], master) {
        return None;
    }
    r.key = key.into();
    r.title = d.t(if k == "@army" { "Army to use" } else { set["title"].as_str().unwrap_or(key) }).into();
    r.help = if k == "@army" { "".into() } else { d.help(key).into() };
    r.own = d.own.iter().any(|o| o == key);
    let v = d.val(key);
    let kind = set["kind"].as_str().unwrap_or("text");
    if kind == "bool" {
        r.kind = "switch".into();
        r.on = data::truthy(&v);
    } else if key.contains("_PICK") || key.contains("_LEVELS") || matches!(key, "SUPER_TROOPS" | "DONATE_TROOPS") {
        r.kind = "pick".into();
        r.text = d.picked(key).into();
    } else if key.ends_with("ARMY_SLOT") || key.ends_with("HOUR") || key == "START_PROFILE" || kind == "choice" || key.contains("CSV") && key.ends_with("SCRIPT") {
        choice(d, &mut r, "");
    } else if kind == "int" || kind == "float" {
        r.kind = "number".into();
        // a port is a name, not an amount
        r.text = if key.ends_with("PORT") { v.to_string().into() } else { d.number(&v).into() };
        r.small = set["max"].as_f64().is_some_and(|m| m < 100_000.0);
        let (lo, hi, _) = act::ends(key, &set);
        if let Some(v) = v.as_f64().filter(|_| hi > lo && !key.ends_with("PORT")) {
            r.slide = true;
            (r.lo, r.hi) = (lo as f32, hi.max(v) as f32);
            r.at = ((v - lo) / (hi.max(v) - lo)) as f32;
        }
    } else {
        let text = v.as_str().map_or_else(|| if v.is_null() { String::new() } else { v.to_string() }, String::from);
        r.kind = if ["TOKEN", "PASSWORD", "WEBHOOK"].iter().any(|w| key.contains(w)) { "secret" } else { "text" }.into();
        r.wide = text.chars().count() > 28 || key == "AUTO_UPGRADE_ONLY";
        r.text = text.into();
    }
    Some(r)
}

fn choice(d: &Data, r: &mut Row, filter: &str) {
    let (all, now) = (d.options(&r.key), d.chosen(&r.key, filter));
    let at = all.iter().position(|o| o.0 == now || o.0.as_f64().is_some() && o.0.as_f64() == now.as_f64());
    r.kind = "select".into();
    r.index = at.map_or(-1, |i| i as i32);
    // a value that is not in the list (a script whose file is gone) is shown as it is
    r.text = at.map_or_else(|| now.as_str().unwrap_or_default().to_string(), |i| all[i].1.clone()).into();
}

fn rows<'a>(d: &Data, keys: impl IntoIterator<Item = &'a str>, master: &str) -> Vec<Row> {
    keys.into_iter().filter_map(|k| row(d, k, master)).collect()
}

fn head(d: &Data, title: &str) -> Row {
    Row { kind: "head".into(), title: d.t(title).into(), ..Default::default() }
}

fn first(mut all: Vec<Row>) -> Vec<Row> {
    if let Some(r) = all.first_mut() {
        r.first = true;
    }
    all
}

fn pref(d: &Data, key: &str, title: &str, help: &str) -> Row {
    let mut r = Row { key: format!("p:{key}").into(), title: d.t(title).into(), help: d.t(help).into(), ..Default::default() };
    if matches!(key, "language" | "theme" | "scale") {
        choice(d, &mut r, "");
    } else {
        r.kind = "switch".into();
        r.on = d.s["prefs"][key] == true;
    }
    r
}

fn job(d: &Data, j: &Value) -> Job {
    Job {
        id: s(&j["id"]), icon: s(&j["icon"]), title: d.t(j["title"].as_str().unwrap_or_default()).into(), say: d.say(j).into(), master: s(&j["master"]),
        on: d.job_on(j), away: !d.plays(j),
    }
}

/// Everything under the title of a job. In the simple view an option that was changed stays in sight: nothing works in secret.
fn options(d: &Data, j: &Value) -> Vec<Row> {
    let master = j["master"].as_str().unwrap_or_default();
    let simple = strs(&j["simple"]);
    let mut all = rows(d, simple.iter().map(|k| k.as_str()), master);
    let more: Vec<(String, Vec<String>)> = list(&j["more"]).map(|m| (m[0].as_str().unwrap_or_default().to_string(), strs(&m[1]))).collect();
    if d.adv() {
        for (title, keys) in &more {
            let r = rows(d, keys.iter().map(|k| k.as_str()), master);
            if !r.is_empty() {
                all.push(head(d, title));
                all.extend(r);
            }
        }
        return all;
    }
    let hidden: Vec<&String> = more.iter().flat_map(|m| &m.1).collect();
    let kept: Vec<Row> = rows(d, hidden.iter().filter(|k| d.changed(k)).map(|k| k.as_str()), master);
    let left = hidden.len() - kept.len();
    if !kept.is_empty() {
        all.push(head(d, "Changed in Advanced"));
        all.extend(kept);
    }
    if left > 0 {
        all.push(Row { kind: "link".into(), key: "advanced".into(), title: d.tf("Show {0} more options", &[&left.to_string()]).into(), ..Default::default() });
    }
    all
}

fn matches(d: &Data, j: &Value, search: &str) -> bool {
    let q = search.trim().to_lowercase();
    let mut words: Vec<String> = [&j["title"], &j["about"]].iter().filter_map(|x| x.as_str().map(String::from)).collect();
    let keys = j["master"].as_str().map(String::from).into_iter().chain(strs(&j["simple"])).chain(list(&j["more"]).flat_map(|m| strs(&m[1])));
    words.extend(keys.filter(|k| !k.starts_with('@')).filter_map(|k| d.setting(&k)["title"].as_str().map(String::from)));
    q.is_empty() || words.iter().any(|w| format!("{w} {}", d.t(w)).to_lowercase().contains(&q))
}

fn notices(d: &Data, h: &Here) -> Vec<Notice> {
    let st = &d.s;
    let mut all = vec![];
    let said = |v: &Value| { let a = strs(&v["args"]); d.tf(v["text"].as_str().unwrap_or_default(), &a.iter().map(|x| x.as_str()).collect::<Vec<_>>()) };
    let empty = || Notice { progress: -1.0, ..Default::default() };
    if d.phase() == "problem" {
        all.push(Notice {
            id: "problem".into(), icon: "warn".into(), tone: 2, title: said(&st["problem"]).into(), text: d.t(st["problem"]["help"].as_str().unwrap_or_default()).into(),
            yes: d.t("Check the emulator").into(), yes_do: "go-settings".into(), ..empty()
        });
    }
    if st["question"].is_object() {
        all.push(Notice {
            id: "question".into(), icon: "phone".into(), title: said(&st["question"]).into(), yes: d.t("Continue").into(), yes_do: "answer".into(),
            no: d.t("Go on without").into(), no_do: "answer".into(), ..empty()
        });
    }
    let u = &st["update"];
    if let Some(version) = u["version"].as_str().filter(|_| !h.later) {
        let mut n = Notice { id: "update".into(), icon: "gift".into(), tone: 1, title: d.tf("Version {0} is ready", &[version]).into(), ..empty() };
        if let Some(p) = u["progress"].as_f64() {
            n.progress = p as f32;
        } else {
            n.text = match u["error"].as_str() {
                Some(e) => format!("{} {}", d.t("The update was not installed. Your version stays as it is."), d.t(e)),
                None => d.t("Your settings and accounts stay as they are."),
            }.into();
            (n.yes, n.yes_do, n.no, n.no_do) = (d.t("Update now").into(), "update".into(), d.t("Later").into(), "later".into());
        }
        all.push(n);
    }
    all
}

fn battles(d: &Data, most: usize) -> Vec<Battle> {
    list(&d.s["battles"]).take(most).map(|b| {
        let (stars, [gold, elixir, dark], about, time) = d.battle(b);
        Battle { stars, gold: gold.into(), elixir: elixir.into(), dark: dark.into(), about: about.into(), time: time.into() }
    }).collect()
}

fn log_line(l: &str) -> LogLine {
    let (time, text, tone) = data::line(l);
    LogLine { time: time.into(), text: text.into(), tone }
}

/// So many lines of the log are kept in the window.
const LINES: usize = 1500;

impl View {
    /// Colours, size and language, then everything else.
    pub(crate) fn looks(&self) {
        {
            let d = self.d.borrow();
            let p = &d.s["prefs"];
            let ui = self.ui.global::<Ui>();
            let theme = match p["theme"].as_str().unwrap_or("auto") {
                "light" => 0,
                "dark" => 1,
                "contrast" => 2,
                _ => self.system_dark.get() as i32,
            };
            ui.set_theme(theme);
            ui.set_scale(p["scale"].as_f64().unwrap_or(1.0) as f32);
            ui.set_rtl(d.rtl());
            self.ui.set_font(crate::font(d.lang()).into());
            let (big, size, line) = crate::big(d.lang());
            ui.set_big(big.into());
            ui.set_big_size(size);
            ui.set_big_line(line);
        }
        // outside of the borrow: the texts are asked for again at once
        let ui = self.ui.global::<Ui>();
        ui.set_language(ui.get_language() + 1);
        self.room();
        self.log_again();
    }

    /// The window has another size.
    pub(crate) fn room(&self) {
        let a = self.ui.global::<App>();
        a.set_room(self.ui.get_room());
        self.scene(false);
        {
            let mut h = self.h.borrow_mut();
            if h.job.is_none() && a.get_wide() {
                h.job = Some("attack".into());
            }
        }
        self.show();
    }

    pub(crate) fn log_again(&self) {
        let (d, h) = (self.d.borrow(), self.h.borrow());
        if h.page == "activity" && h.tab == "log" {
            let all: Vec<&String> = d.log.iter().filter(|l| Data::seen(l, &h.filter, &h.look)).collect();
            self.models.log.set_vec(all[all.len().saturating_sub(LINES)..].iter().map(|l| log_line(l)).collect::<Vec<_>>());
        } else {
            self.models.log.set_vec(vec![]);
        }
    }

    pub(crate) fn log_line(&self, l: &str) {
        let mut d = self.d.borrow_mut();
        d.log.push(l.into());
        if d.log.len() > 3000 {
            d.log.drain(..500);
        }
        let h = self.h.borrow();
        if h.page == "activity" && h.tab == "log" && Data::seen(l, &h.filter, &h.look) {
            self.models.log.push(log_line(l));
            if self.models.log.row_count() > LINES {
                self.models.log.remove(0);
            }
        }
    }

    pub(crate) fn live(&self) {
        let a = self.ui.global::<App>();
        if self.h.borrow().page != "home" || !self.h.borrow().live || !self.shown.get() || !self.d.borrow().active() {
            return;
        }
        if let Some(p) = self.program.live() {
            a.set_live(image(p));
            a.set_has_live(true);
        }
    }

    /// The open page and the menu say what is true now.
    pub fn show(&self) {
        let (d, h, m) = (&*self.d.borrow(), &*self.h.borrow(), &self.models);
        let a = self.ui.global::<App>();
        let phase = d.phase().to_string();
        a.set_page(h.page.as_str().into());
        a.set_advanced(d.adv());
        a.set_version(s(&d.s["version"]));
        a.set_active(d.active());
        a.set_paused(phase == "paused");
        a.set_stopping(phase == "stopping");
        a.set_phase_text(d.phase_text().into());
        let update = &d.s["update"];
        sync(&m.pages, [("home", "home", "Village"), ("jobs", "list", "Jobs"), ("accounts", "people", "Accounts"), ("activity", "pulse", "History"), ("settings", "gear", "Settings")]
            .map(|(id, icon, title)| Page { id: id.into(), icon: icon.into(), title: d.t(title).into(), dot: id == "home" && phase == "problem" || id == "settings" && update["version"].is_string() }).to_vec());
        // do the names of the pages have room?
        let wide = |c: char| if c > '\u{2e80}' { 17.5 } else { 9.3 };
        let small = a.get_room() <= 760.0;
        let need: f32 = m.pages.iter().map(|p| p.title.chars().map(wide).sum::<f32>() + if small { 23.0 } else { 34.0 }).sum();
        a.set_words(need + if small { 62.0 } else { 220.0 } < a.get_room());
        a.set_phase(phase.as_str().into());
        a.set_headline(d.headline_parts().0.into());
        a.set_site(s(&d.s["site"]["state"]));
        a.set_show_live(h.live);
        if !matches!(h.page.as_str(), "home" | "welcome") {
            a.set_scene0(Default::default());
            a.set_scene1(Default::default());
            self.scene.take();
        } else {
            self.scene(true);
        }
        match h.page.as_str() {
            "home" => self.home(d, h),
            "jobs" => self.jobs(d, h),
            "accounts" => {
                let keys = strs(&d.j["accounts"]);
                sync(&m.account_options, first(rows(d, keys.iter().map(|k| k.as_str()).filter(|k| *k != "START_PROFILE" || d.adv()), "")));
                let mut farm = vec![head(d, "More bots at once")];
                farm.extend(rows(d, ["SMART_FARM_INSTANCES", "SMART_FARM_HEADLESS"], ""));
                sync(&m.farm, farm);
                let turns = d.turns();
                m.turns.borrow_mut().resize_with(turns.len(), Default::default);
                sync(&m.accounts, list(&d.s["accounts"]).zip(turns).zip(m.turns.borrow().iter()).map(|((x, (when, turns)), kept)| {
                    sync(kept, turns.into_iter().map(|(x, width, now)| Turn { x, width, now }).collect());
                    let own = if data::truthy(&x["own"]) { d.tf("{0} settings of its own", &[&d.number(&x["own"])]) } else { String::new() };
                    Account {
                        name: s(&x["name"]), on: x["enabled"] == true, playing: d.active() && x["name"] == d.s["account"], turns: kept.clone().into(),
                        when: [when.as_str(), &own].into_iter().filter(|w| !w.is_empty()).collect::<Vec<_>>().join(" · ").into(), about: d.t("Uses the main settings").into(),
                    }
                }).collect());
            }
            "activity" => {
                a.set_tab(h.tab.as_str().into());
                a.set_look(h.look.as_str().into());
                a.set_filter(d.options("filter").into_iter().find(|o| o.0 == h.filter.as_str()).map(|o| o.1).unwrap_or_default().into());
                sync(&m.battles, if h.tab == "battles" { battles(d, 200) } else { vec![] });
                sync(&m.facts, d.facts().into_iter().map(|(t, v)| Fact { title: t.into(), value: v.into() }).collect());
                self.night(d, 12.0 * 60.0, 0.012);
            }
            "settings" => self.settings(d, h),
            _ => {
                a.set_welcome(h.step);
                let mut language = pref(d, "language", "Language", "The game itself must stay in English: the bot reads its buttons.");
                language.first = true;
                sync(&m.welcome, vec![language]);
                self.emulator(d, h);
                sync(&m.welcome_jobs, ["attack", "collect", "events", "donate", "builderbase", "breaks"].iter().filter_map(|id| list(&d.j["jobs"]).find(|j| j["id"] == *id)).map(|j| job(d, j)).collect());
            }
        }
        self.dialog(d, h);
        self.tick();
    }

    fn home(&self, d: &Data, h: &Here) {
        let (a, m, st) = (self.ui.global::<App>(), &self.models, &d.s["stats"]);
        if !d.active() {
            a.set_has_live(false);
        } else if h.live && !a.get_has_live() && data::truthy(&d.s["frame"]) {
            if let Some(p) = self.program.live() {
                a.set_live(image(p));
                a.set_has_live(true);
            }
        }
        sync(&m.notices, notices(d, h));
        let (head, more) = d.headline_parts();
        let long: usize = head.chars().map(|c| if c > '\u{2e80}' { 2 } else { 1 }).sum();
        a.set_say_size(match long { 0..=17 => 1.0, 18..=28 => 0.84, 29..=42 => 0.72, _ => 0.58 });
        a.set_subline([more, d.subline()].into_iter().filter(|x| !x.is_empty()).collect::<Vec<_>>().join(", ").into());
        a.set_clock(if d.active() { d.clock() } else { String::new() }.into());
        a.set_gold(d.number(&st["gold"]).into());
        a.set_gold_hour(d.an_hour("gold").into());
        a.set_elixir(d.number(&st["elixir"]).into());
        a.set_elixir_hour(d.an_hour("elixir").into());
        a.set_dark(d.number(&st["dark"]).into());
        a.set_dark_hour(d.an_hour("dark").into());
        self.night(d, 126.0, 0.57);
    }

    fn night(&self, d: &Data, most: f64, ahead: f64) {
        let (a, m, n) = (self.ui.global::<App>(), &self.models, d.night(most, ahead));
        sync(&m.bars, n.bars.into_iter().map(|(x, gold, elixir, stars, title, g, e)| Bar { x, gold, elixir, stars, title: title.into(), gold_text: g.into(), elixir_text: e.into() }).collect());
        sync(&m.soon, n.soon.into_iter().map(|(x, height, title, at)| Soon { x, height, title: title.into(), at: at.into() }).collect());
        sync(&m.ticks, n.ticks.into_iter().map(|(x, t)| Tick { x, text: t.into() }).collect());
        a.set_bar_width(n.width);
        a.set_now_at(n.now);
        a.set_now_text(n.clock.into());
    }

    fn jobs(&self, d: &Data, h: &Here) {
        let (a, m) = (self.ui.global::<App>(), &self.models);
        let focus = d.focus();
        a.set_focus(list(&d.j["focus"]).find(|f| f[0] == focus.as_str()).map(|f| d.t(f[1].as_str().unwrap_or_default())).unwrap_or_default().into());
        a.set_focus_note(if focus == "all" { String::new() } else {
            let about = list(&d.j["focus"]).find(|f| f[0] == focus.as_str()).and_then(|f| f[2].as_str()).unwrap_or_default();
            format!("{} {}", d.t(about), d.t("The faded jobs wait until you choose Everything again."))
        }.into());
        a.set_account(d.account.clone().unwrap_or_default().into());
        a.set_has_accounts(list(&d.s["accounts"]).next().is_some());
        a.set_find(h.find.as_str().into());
        let search = if d.adv() { h.find.as_str() } else { "" };
        let groups = list(&d.j["groups"]).map(|g| {
            let jobs: Vec<Job> = list(&d.j["jobs"]).filter(|j| j["group"] == g[0] && matches(d, j, search)).map(|j| job(d, j)).collect();
            (d.t(g[1].as_str().unwrap_or_default()), jobs)
        }).filter(|g| !g.1.is_empty()).collect();
        grouped(&m.groups, &m.jobs, groups, |t, jobs| JobGroup { title: t.into(), jobs });
        let open = h.job.clone().unwrap_or_default();
        let Some(j) = list(&d.j["jobs"]).find(|j| j["id"] == open.as_str()) else {
            a.set_job("".into());
            return;
        };
        a.set_job_title(d.t(j["title"].as_str().unwrap_or_default()).into());
        a.set_job_about(d.t(j["about"].as_str().unwrap_or_default()).into());
        a.set_job_spends(d.t(j["spends"].as_str().unwrap_or_default()).into());
        a.set_job_master(s(&j["master"]));
        a.set_job_on(d.job_on(j));
        if open == "attack" {
            let plan = d.plan();
            sync(&m.plans, PLANS.iter().map(|(id, title, pic)| Plan {
                id: (*id).into(), title: d.t(title).into(), on: *id == plan, picture: if pic.is_empty() { Default::default() } else { self.picture(&format!("templates/tabs/{pic}.png")) },
            }).collect());
            sync(&m.needs, list(&d.j["needs"][&plan]).filter_map(|x| x.as_str()).map(|x| format!("•  {}", d.t(x)).into()).collect());
        }
        sync(&m.options, options(d, j));
        a.set_job(open.into());
    }

    fn emulator(&self, d: &Data, h: &Here) {
        let (a, m) = (self.ui.global::<App>(), &self.models);
        let by_hand = d.adv() || d.val("EMULATOR_SELECTION") == "other";
        sync(&m.emulator, first(rows(d, ["EMULATOR_SELECTION", "EMULATOR_IP", "EMULATOR_PORT"].into_iter().take(if by_hand { 3 } else { 1 }), "")));
        a.set_searched(h.found.is_some());
        sync(&m.found, h.found.iter().flatten().map(|f| Found { name: s(&f["name"]), address: s(&f["address"]) }).collect());
        let checks = h.checks.as_ref().unwrap_or(&d.s["checks"]);
        sync(&m.checks, list(checks).map(|c| {
            let args = strs(&c["args"]);
            Check {
                title: d.t(c["name"].as_str().unwrap_or_default()).into(), text: d.tf(c["text"].as_str().unwrap_or_default(), &args.iter().map(|x| x.as_str()).collect::<Vec<_>>()).into(),
                state: c["ok"].as_bool().map_or(0, |ok| if ok { 1 } else { 2 }), fix: if c["ok"] == false { s(&c["fix"]) } else { "".into() },
            }
        }).collect());
    }

    fn settings(&self, d: &Data, h: &Here) {
        let (a, m) = (self.ui.global::<App>(), &self.models);
        self.emulator(d, h);
        let mut looks = vec![
            pref(d, "advanced", "Advanced", "Shows every option. Without it you see what most people need."),
            pref(d, "language", "Language", "The game itself must stay in English: the bot reads its buttons."),
            pref(d, "theme", "Colours", ""), pref(d, "scale", "Text size", ""),
            pref(d, "tray", "Keep running when the window is closed", "The window is then released completely, which saves memory and power. Click the icon near the clock to bring it back."),
            pref(d, "autostart", "Open when the computer starts", ""),
        ];
        if d.adv() {
            looks.push(pref(d, "saver", "Save power", "Looks at the screen a little less often while nothing is urgent."));
        }
        sync(&m.looks, first(looks));
        let mut phone = vec![];
        for p in list(&d.j["phone"]) {
            let keys = strs(&p[1]);
            phone.push(head(d, p[0].as_str().unwrap_or_default()));
            phone.extend(rows(d, keys.iter().map(|k| k.as_str()), ""));
        }
        sync(&m.phone, first(phone));
        self.site(d);
        let web = d.s["web"].as_str().unwrap_or_default();
        a.set_web(web.into());
        a.set_web_note(if web.is_empty() || web.contains("127.0.0.1") || web.contains("localhost") { String::new() } else { d.t("Open on your phone:") }.into());
        let u = &d.s["update"];
        a.set_update_ready(u["version"].is_string());
        a.set_update_text(match u["version"].as_str() {
            Some(v) => d.tf("Version {0} is ready", &[v]),
            None if data::truthy(&u["checked"]) => d.t("You have the newest version."),
            None => String::new(),
        }.into());
        let switch = |key: &str, title: &str, help: &str, on: bool| Row { kind: "switch".into(), key: key.into(), title: d.t(title).into(), help: d.t(help).into(), on, ..Default::default() };
        let mut about = vec![switch("daily", "Look for updates every day", "A new version is only installed when you say so.", d.updates["daily"] == true)];
        if d.adv() {
            about.push(switch("community", "Share community statistics", "The number of attacks, the loot and whether the bot is running, with a random ID. No names and no pictures.", d.s["community"] == true));
        }
        sync(&m.about, about);
        a.set_undo(d.updates["undo"].as_str().filter(|_| d.adv()).map(|v| d.tf("Back to version {0}", &[v])).unwrap_or_default().into());
    }

    /// The connection to the website.
    fn site(&self, d: &Data) {
        let (a, v) = (self.ui.global::<App>(), &d.s["site"]);
        let state = v["state"].as_str().unwrap_or_default();
        a.set_site_code(s(&v["code"]));
        a.set_site_page(v["url"].as_str().unwrap_or_default().split('?').next().unwrap_or_default().into());
        a.set_site_note(v["note"].as_str().filter(|n| !n.is_empty()).map_or(String::new(), |n| d.t(n)).into());
        let who = v["account"].as_str().unwrap_or_default();
        let (title, text) = match state {
            "waiting" => (String::new(), d.t("Sign in on the website and type this code there. It is good for 15 minutes. Enter it only in your own account: whoever has the code can control this bot.")),
            "on" => (d.t("Connected to the website"), if who.is_empty() { String::new() } else { d.tf("Account: {0}", &[who]) }),
            "silent" => (d.t("The website does not answer"), d.t("The bot goes on and tries it again by itself.")),
            _ => (d.t("On any phone or computer, wherever you are"), d.t("See on the website what the bot is doing, and start, pause or stop it there. You need a free account.")),
        };
        a.set_site_title(title.into());
        a.set_site_text(text.into());
        let mut all = vec![];
        if matches!(state, "on" | "silent") {
            let switch = |key: &str, title: &str, help: &str, on: bool| Row { kind: "switch".into(), key: key.into(), title: d.t(title).into(), help: d.t(help).into(), on, ..Default::default() };
            all.push(switch("site:control", "Control from the website", "Off: the bot can only be watched there.", v["control"] == true));
            if v["control"] == true {
                all.push(switch("site:spend", "Also jobs that spend something", "Upgrades, war attacks and the like can then be switched on from the website too. Switching off always works.", v["spend"] == true));
            }
        }
        sync(&self.models.site, all);
        a.set_site(state.into());
    }

    fn dialog(&self, d: &Data, h: &Here) {
        let (a, m) = (self.ui.global::<App>(), &self.models);
        self.ui.global::<Ui>().set_layer(h.dialog.is_some() as i32);
        let (kind, title, text, yes) = match &h.dialog {
            None => ("", "", "", ""),
            Some(Dialog::Sure("forget")) => ("sure", "Forget all accounts?", "Their own settings are deleted too. The bot learns the accounts again at the next start. Nothing changes in the game.", "Forget all"),
            Some(Dialog::Sure(_)) => ("sure", "Back to the version before?", "Your settings and accounts stay as they are. The program closes and opens again.", "Go back"),
            Some(Dialog::Rename { from, .. }) => {
                a.set_dialog_value(from.as_str().into());
                ("rename", "Rename", "", "Save")
            }
            Some(Dialog::Goal(changes)) => {
                sync(&m.dialog_facts, changes.iter().map(|(k, v)| Fact {
                    title: d.t(d.setting(k)["title"].as_str().unwrap_or(k)).into(),
                    value: match v {
                        Value::Bool(b) => d.t(if *b { "On" } else { "Off" }),
                        Value::Number(_) => d.number(v),
                        v => v.as_str().unwrap_or_default().into(),
                    }.into(),
                }).collect());
                ("goal", "These settings would change", "", "Change them")
            }
            Some(Dialog::Report) => {
                let r = &h.report;
                a.set_report_kind(r.kind.as_str().into());
                // the fields keep what is typed by themselves; this is for the next time they open
                a.set_report_title(r.title.as_str().into());
                a.set_report_text(r.text.as_str().into());
                a.set_report_contact(r.contact.as_str().into());
                a.set_report_log(r.log);
                a.set_report_looking(r.looking);
                a.set_report_busy(r.busy);
                a.set_report_note(d.t(&r.note).into());
                let mut own = 0;
                sync(&m.shots, r.shots.iter().map(|(id, name, on)| Shot {
                    id: id.as_str().into(), picture: self.picture(&format!("report/{id}")), on: *on,
                    title: match name.as_str() {
                        "now" => d.t("The game now"),
                        "" => { own += 1; format!("{} {own}", d.t("Picture")) }
                        n => n.replace('_', " "),
                    }.into(),
                }).collect());
                ("report", "Tell us", "", if r.busy { "Sending…" } else { "Send" })
            }
            Some(Dialog::Pick(p)) => {
                self.tiles(d, p);
                let title = d.setting(&p.key)["title"].as_str().unwrap_or_default().to_string();
                a.set_dialog_title(d.t(&title).into());
                a.set_dialog_text(d.t(p.hint()).into());
                a.set_dialog_yes(d.t("Save").into());
                a.set_dialog("pick".into());
                return;
            }
        };
        a.set_dialog_title(d.t(title).into());
        a.set_dialog_text(d.t(text).into());
        a.set_dialog_yes(d.t(yes).into());
        a.set_dialog(kind.into());
    }

    fn tiles(&self, d: &Data, p: &act::Pick) {
        let (a, m) = (self.ui.global::<App>(), &self.models);
        let plain = |s: &str| s.to_lowercase().chars().filter(|c| c.is_alphanumeric()).collect::<String>();
        let q = plain(&p.search);
        let groups = list(&p.list["groups"]).map(|g| {
            let tiles: Vec<Tile> = list(&g[1]).filter_map(|x| {
                let name = x["name"].as_str()?;
                let title = d.t(x["title"].as_str().unwrap_or(name));
                let count = p.chosen(name);
                (q.is_empty() || plain(&format!("{name}{title}")).contains(&q)).then(|| Tile {
                    name: name.into(), title: title.into(), picture: self.picture(x["pic"].as_str().unwrap_or_default()), on: count.is_some(),
                    count: count.filter(|_| p.counts()).map(|c| if c == "max" { d.t("all") } else { c.into() }).unwrap_or_default().into(),
                })
            }).collect();
            (d.t(g[0].as_str().unwrap_or_default()), tiles)
        }).filter(|g| !g.1.is_empty()).collect();
        grouped(&m.tiles, &m.tile_lists, groups, |t, tiles| TileGroup { title: t.into(), tiles });
        a.set_tiles_search(p.known().len() > 24);
        a.set_tiles_free(p.list["free"] == true);
        a.set_tiles_other(p.other.as_str().into());
    }
}
