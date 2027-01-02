//! One account being played: look at the home village, do the jobs that are due, find a base, attack, again.
use core3::config::CURRENT_ARMY;
use core3::{actions, lost, points as p, recovery, say, zoom, Bot, Frame, Gate, Halt, Res};
use village::builder::{self, Visit};

/// Why the loop for one account ended.
#[derive(Debug, PartialEq)]
pub enum End {
    /// a wanted end was reached
    Finished(String),
    NextAccount,
    /// the game was closed for a while: start it again
    Relaunch,
}

/// How the accounts are going, kept by whoever switches them.
#[derive(Default)]
pub struct Table {
    pub names: Vec<String>,
    pub current: usize,
    pub since: f64,
    /// accounts whose storages were full when they were left
    pub full: Vec<String>,
}

#[derive(Clone, Copy, PartialEq, Debug)]
enum Army {
    Farm,
    Ranked,
}

const LITTLE_GOLD: i64 = 1700;
const LITTLE_GOLD_REST: f64 = 180.0;
/// the game blocks attacks for some minutes, never for so long
const NO_ATTACK_LIMIT: f64 = 1800.0;
const NO_ARMIES_REST: f64 = 3600.0;
const HOME_WAIT: f64 = 45.0;
const SEARCH_LOOKS: u32 = 11;
/// Without the button to go home the search is only slow, for example with several emulators on one computer.
const SLOW_SEARCH_LOOKS: u32 = 30;
const AT_HOME_LOOKS: u32 = 6;
const CLOUD_HOME: core3::Area = (0, 700, 300, 900);
const ARMY_LIST: core3::Area = (400, 0, 1200, 450);
/// new looks at the loot of one base until its numbers stand still
const LOOT_LOOKS: u32 = 8;

pub struct Farm<'a> {
    b: &'a Bot,
    accounts: &'a mut Table,
    rotation: Option<village::rotation::Rotation>,
    army: Option<Army>,
    /// clouds that never ended, one after the other
    clouds: u32,
    /// searches that never left the village, one after the other
    stayed: u32,
    ignore_loot: bool,
}

impl<'a> Farm<'a> {
    pub fn new(b: &'a Bot, accounts: &'a mut Table) -> Self {
        let mut rotation = village::rotation::Rotation::new(b);
        if let Some(r) = &mut rotation {
            r.leave_when(smart::schedule::leave);
        }
        Farm { b, accounts, rotation, army: None, clouds: 0, stayed: 0, ignore_loot: false }
    }

    /// Play until there is a reason to leave this account.
    pub fn play(&mut self) -> Res<End> {
        loop {
            match self.round() {
                Ok(None) => {}
                Ok(Some(end)) => return Ok(end),
                // the game was loaded again in the middle of something: a new round finds out where it is
                Err(Halt::Restarted) => self.army = None,
                Err(e) => return Err(e),
            }
        }
    }

    fn round(&mut self) -> Res<Option<End>> {
        let b = self.b;
        b.pause_point()?;
        let home = self.arrive()?;
        let c = b.cfg();
        if let Some(g) = smart::schedule::gate(b)? {
            return Ok(Some(end_of(g)));
        }
        if c.on("DONATE_ONLY") {
            b.doing("Waiting for donation requests", &[]);
            chores::donate::run_only(b)?;
            return Ok(None);
        }
        if c.on("BB_ONLY") {
            b.doing("Fighting on the Builder Base", &[]);
            builder::run_only(b)?;
            return Ok(None);
        }
        if builder::on_it(b, &home) {
            say!("[HOME] On the Builder Base, taking the boat home");
            builder::go_home(b)?;
            return Ok(None);
        }
        b.tap_away()?;
        say!("[HOME] Home Village confirmed");
        if !c.on("HOME_ATTACK_ONLY") {
            match self.jobs()? {
                Next::Attack => {}
                Next::Again => return Ok(None),
                Next::Leave(end) => return Ok(Some(end)),
            }
        } else {
            zoom::out(b)?;
            if let Some(Next::Leave(end)) = self.elsewhere(None)? {
                return Ok(Some(end));
            }
        }
        self.attack()?;
        Ok(None)
    }

    /// Wait until the village can be seen, closing what is in front of it.
    fn arrive(&mut self) -> Res<Frame> {
        let b = self.b;
        let start = b.now();
        let (mut said, mut act, mut back) = (0.0, start + 1.5, false);
        // right after its start the game may still be loading
        let (patience, press_back) = if b.next_time("fresh start") > start { (HOME_WAIT * 2.0, 30.0) } else { (HOME_WAIT, 14.0) };
        loop {
            b.pause_point()?;
            let f = b.grab()?;
            if b.vision.is_home(&f) || b.vision.is_builder_base(&f) {
                return Ok(f);
            }
            let (now, waited) = (b.now(), b.now() - start);
            if waited > patience {
                return lost("The village did not show");
            }
            if now >= said {
                b.doing("Waiting for the village", &[]);
                say!("[HOME] Waiting for home village");
                said = now + 5.0;
            }
            if now >= act {
                // a reward after a battle covers the village at once, everything else gets a moment to go away by itself
                if actions::reward_scene(b, true)?.is_some() {
                    act = b.now() + 0.5;
                } else if waited > 6.0 {
                    if chores::login::check(b, &f)?.is_some() || actions::close_popups(b, 2)?.is_some() {
                    } else if waited > press_back && !back {
                        say!("[HOME] Still not home, pressing Back");
                        b.save_picture(&f, "not_home");
                        b.back()?;
                        back = true;
                    } else {
                        b.tap(p::HOME_ARMY_TAB_CLOSE)?;
                    }
                    act = b.now() + 4.0;
                } else {
                    act = b.now() + 1.5;
                }
            }
            b.wait(0.5)?;
        }
    }

    /// Everything the village needs before the next attack.
    fn jobs(&mut self) -> Res<Next> {
        let b = self.b;
        b.doing("Looking after the village", &[]);
        if clan::games::at_home(b)? {
            self.army = None;
        }
        let only_games = clan::games::active(b) && b.cfg().on("CG_ONLY");
        if let Some(g) = b.brain().at_home(b, &b.grab()?)? {
            return Ok(Next::Leave(end_of(g)));
        }
        if chores::needs_zoom(b) || clan::forge::due(b) {
            zoom::out_home(b)?;
        } else {
            zoom::out(b)?;
        }
        type Job = (fn(&Bot) -> bool, fn(&Bot) -> Res<()>, &'static str, &'static str);
        const JOBS: &[Job] = &[
            (chores::collect::due, chores::collect::run, "Collecting resources", "collect"),
            (chores::helpers::due, chores::helpers::run, "Visiting the Helper Hut", "helpers"),
            (chores::supertroops::due, chores::supertroops::run, "Boosting Super Troops", "supertroops"),
            (chores::obstacles::due, chores::obstacles::run, "Clearing obstacles", "obstacles"),
            (chores::treasury::due, chores::treasury::run, "Looking into the Treasury", "treasury"),
            (chores::trader::due, chores::trader::run, "Shopping with Raid Medals", "trader"),
            (chores::rewards::due, chores::rewards::run, "Claiming free rewards", "rewards"),
            (chores::donate::due, chores::donate::run, "Donating troops", "donate"),
        ];
        for (due, run, what, timer) in JOBS {
            if due(b) {
                b.doing(what, &[]);
                self.careful(what, run, timer)?;
            }
        }
        let mut started = 0;
        if village::upgrades::due(b) {
            b.doing("Looking for upgrades", &[]);
            started = village::upgrades::run(b)?;
            zoom::out(b)?;
        }
        if village::walls::due(b) {
            b.doing("Upgrading walls", &[]);
            village::walls::run(b)?;
        }
        if village::timers::due(b, started > 0) {
            village::timers::run(b)?;
        }
        if clan::forge::due(b) {
            b.doing("Visiting the Forge", &[]);
            self.capital(clan::forge::run)?;
            return Ok(Next::Again); // there may be room in the storages now
        }
        // only now: an upgrade, the walls or the Forge may have made room
        let full = match b.brain().storages_full(b, &b.grab()?)? {
            Some(g @ (Gate::End(_) | Gate::Relaunch)) => return Ok(Next::Leave(end_of(g))),
            g => g,
        };
        if let Some(n) = self.elsewhere(full)? {
            return Ok(n);
        }
        if clan::games::active(b) {
            b.doing("Looking at the Clan Games", &[]);
            clan::games::run(b)?;
            if only_games {
                match clan::games::only_gate(b)? {
                    clan::games::OnlyGate::Attack => {}
                    clan::games::OnlyGate::Again => return Ok(Next::Again),
                    clan::games::OnlyGate::Leave(g) => return Ok(Next::Leave(end_of(g))),
                }
            }
        }
        if attack::war::due(b) {
            b.doing("Looking at the Clan War", &[]);
            // a ranked battle may have left its own army chosen
            if attack::ranked::army_slot(b).is_some() && self.army != Some(Army::Farm) {
                self.open_battle_menu()?;
                self.choose_army(Army::Farm)?;
                self.close_menu()?;
            }
            if attack::war::run(b)? {
                return Ok(Next::Again);
            }
        }
        if clan::capital::contribute_due(b) {
            b.doing("Giving Capital Gold", &[]);
            self.capital(clan::capital::contribute)?;
            return Ok(Next::Again);
        }
        if clan::capital::due(b) {
            b.doing("Raiding in the Clan Capital", &[]);
            self.capital(clan::capital::run)?;
            return Ok(Next::Again);
        }
        if self.rotation.is_none() && builder::due(b) {
            b.doing("Fighting on the Builder Base", &[]);
            builder::run(b, None)?;
            return Ok(Next::Again);
        }
        if clan::games::pending_edit(b) {
            self.army = None; // the challenge changes the saved army, so that has to be chosen first
        }
        Ok(Next::Attack)
    }

    /// A small job that loses its way is left out for now; everything after it still gets its turn.
    fn careful(&self, what: &str, run: &fn(&Bot) -> Res<()>, timer: &str) -> Res<()> {
        match run(self.b) {
            Err(Halt::Lost(why)) => {
                say!("[HOME] {what}: {why}. Going on without it");
                if self.b.due(timer) {
                    self.b.later(timer, 900.0); // not again in the very next round
                }
                recovery::run(self.b, false)?;
                Err(Halt::Restarted)
            }
            r => r,
        }
    }

    /// Time in the Clan Capital does not count for the turns between the villages.
    fn capital(&mut self, run: fn(&Bot) -> Res<()>) -> Res<()> {
        let start = self.b.now();
        let r = run(self.b);
        if let Some(turns) = &mut self.rotation {
            turns.not_counted(self.b.now() - start);
        }
        r
    }

    /// Time for the Builder Base or another account?
    fn elsewhere(&mut self, full: Option<Gate>) -> Res<Option<Next>> {
        let b = self.b;
        let c = b.cfg();
        let several = c.on("MULTI_VILLAGE_ENABLED") && self.accounts.names.len() > 1;
        if let Some(turns) = &mut self.rotation {
            let home_full = turns.home_full(b, &b.grab()?);
            if !home_full && !turns.home_due(b) {
                return Ok(None);
            }
            b.doing("Fighting on the Builder Base", &[]);
            let visit = builder::run(b, Some(turns))?;
            let blocked = home_full && visit != Visit::Played;
            if several {
                self.accounts.left_full(b, blocked);
                if !self.accounts.all_full() {
                    return Ok(Some(Next::Leave(End::NextAccount)));
                }
                self.accounts.full.clear();
            }
            if blocked {
                rest(b, "No village has room for more loot")?;
                return Ok(Some(Next::Leave(End::Relaunch)));
            }
            turns.start_home(b);
            return Ok(Some(Next::Again));
        }
        match full {
            Some(Gate::SwitchAccount) => return Ok(Some(Next::Leave(End::NextAccount))),
            Some(Gate::BuilderBase) => {
                b.doing("Fighting on the Builder Base", &[]);
                if builder::run(b, None)? == Visit::Skipped {
                    smart::economy::builder_base_unavailable(b);
                }
                return Ok(Some(Next::Again));
            }
            _ => {}
        }
        if !several {
            return Ok(None);
        }
        let played = b.now() - self.accounts.since;
        let long_enough = played >= c.num("VILLAGE_SWITCH_MINUTES").max(1.0) * 60.0;
        if c.on("SWITCH_ON_LOOT_FULL") {
            let full = b.vision.storage_full(&b.grab()?).iter().all(|f| *f);
            self.accounts.left_full(b, full);
            if !full {
                return Ok(None);
            }
            if self.accounts.all_full() {
                self.accounts.full.clear();
                rest(b, "Every storage of every account is full")?;
                return Ok(Some(Next::Leave(End::Relaunch)));
            }
            say!("[FARMING] All storages are full, switching to the next account");
        } else if c.on("SWITCH_ON_BUILDERS_BUSY") {
            if !long_enough || b.vision.builders_free(&b.grab()?) != Some(0) {
                return Ok(None);
            }
            say!("[FARMING] All builders are busy, switching to the next account");
        } else if !long_enough {
            return Ok(None);
        } else {
            say!("[FARMING] Time for the next account");
        }
        Ok(Some(Next::Leave(End::NextAccount)))
    }

    // ---- attacking ----

    fn trained_army(&self) -> bool {
        self.b.cfg().int("SELECTED_ARMY_SLOT") == CURRENT_ARMY || !self.b.due("saved armies")
    }

    fn attack(&mut self) -> Res<()> {
        let b = self.b;
        self.look_at_gold()?;
        b.doing("Getting ready to attack", &[]);
        self.open_battle_menu()?;
        if self.army.is_none() {
            self.choose_army(Army::Farm)?;
        }
        // ranked battles can have an army of their own
        let ranked = attack::ranked::battle_menu(b)?;
        let want = if ranked == Some(attack::ranked::Action::Match) && attack::ranked::army_slot(b).is_some() { Army::Ranked } else { Army::Farm };
        if ranked != Some(attack::ranked::Action::SignedUp) && self.army != Some(want) {
            self.choose_army(want)?;
            attack::ranked::battle_menu(b)?;
        }
        if ranked == Some(attack::ranked::Action::Match) {
            b.doing("Playing a ranked battle", &[]);
            if !attack::ranked::run_match(b)? {
                // its window may still open: the buttons for farming would press something in there
                attack::ranked::not_now(b);
                self.army = None;
                self.close_menu()?;
            }
            return Ok(());
        } else if ranked.is_some() {
            b.wait(1.0)?;
        }
        let asked = b.now();
        while b.find("attack_timeout", 0.85, p::HOME_ATTACK_TIMEOUT_REGION)?.is_some() {
            if b.now() - asked > NO_ATTACK_LIMIT {
                return lost("The game did not allow an attack for a long time");
            }
            b.doing("The game does not allow an attack yet", &[]);
            b.wait(5.0)?;
            b.pause_point()?;
        }
        b.tap(p::HOME_FIND_BATTLE_BUTTON)?;
        b.wait(0.5)?;
        if clan::games::before_attack(b)? == clan::games::ArmyState::SelectArmyAgain {
            self.army = None;
            return self.close_menu();
        }
        if b.cfg().on("REQUEST_DONATIONS") && !clan::games::uses_request(b) {
            if let Some(at) = b.vision.request_button(&b.grab()?, false) {
                say!("[CC] Asking the clan for troops");
                b.tap(at)?;
                b.wait(0.2)?;
                b.tap(p::HOME_SEND_TROOP_REQUEST)?;
                b.wait(0.6)?;
            }
        }
        b.tap(p::HOME_CONFIRM_ATTACK_BUTTON)?;
        let Some(offered) = self.search()? else { return Ok(()) };
        b.doing("Attacking a base", &[]);
        let c = b.cfg();
        let wanted = c.text("SELECTED_ATTACK_STRATEGY");
        let strategy = if c.on("LOOTMAX_ENABLED") { "lootmax" } else { attack::STRATEGIES.iter().find(|s| **s == wanted.trim()).copied().unwrap_or("edragon") };
        if let Some(battle) = attack::battle(b, "farm", strategy, offered)? {
            clan::games::battle_done(b, battle.stars);
        }
        Ok(())
    }

    /// With hardly any gold the next base is attacked for whatever it has, after the collectors were emptied.
    /// Only a number that was read twice counts: a covered counter once looked like an empty storage.
    fn look_at_gold(&mut self) -> Res<()> {
        let b = self.b;
        let gold = || -> Res<Option<i64>> {
            b.tap_away()?;
            b.wait(0.2)?;
            let (gold, elixir) = b.vision.read_loot(&b.grab()?);
            if gold >= LITTLE_GOLD {
                return Ok(Some(gold));
            }
            b.wait(0.4)?;
            let (again, elixir2) = b.vision.read_loot(&b.grab()?);
            Ok(if again >= LITTLE_GOLD { Some(again) } else { Some(gold).filter(|g| *g == again && (*g, elixir, elixir2) != (0, 0, 0)) })
        };
        let little = |g: Option<i64>| g.is_some_and(|g| g < LITTLE_GOLD);
        self.ignore_loot = false;
        let mut have = gold()?;
        if !b.due("little gold") {
            self.ignore_loot = little(have);
            return Ok(());
        }
        if have.is_none_or(|g| g < LITTLE_GOLD) && actions::reward_scene(b, true)?.is_some() {
            b.wait(1.0)?;
            have = gold()?;
        }
        if have.is_none() {
            say!("[STATUS] The gold counter could not be read, attacking with the minimum loot as set");
        }
        if !little(have) {
            return Ok(());
        }
        self.ignore_loot = true;
        b.later("little gold", LITTLE_GOLD_REST);
        if b.cfg().on("HOME_ATTACK_ONLY") {
            return Ok(());
        }
        say!("[STATUS] Only {} gold, collecting from every collector before the next attack", have.unwrap_or(0));
        zoom::out_home(b)?;
        chores::collect::run(b)?;
        have = gold()?;
        self.ignore_loot = little(have);
        say!("[STATUS] {}", if self.ignore_loot { "Attacking the next base to get more" } else { "Enough gold now, attacking" });
        Ok(())
    }

    fn open_battle_menu(&self) -> Res<()> {
        let b = self.b;
        zoom::out(b)?;
        say!("[SEARCH] Finding battle");
        let f = b.grab()?;
        let button = b.vision.find(&f, "attack_button", 0.85, p::HOME_ATTACK_BUTTON_REGION);
        if button.is_none() {
            say!("[SEARCH] Attack button not found. Is the game set to English?");
        }
        for again in [true, false] {
            b.tap(button.unwrap_or(p::HOME_ATTACK_BUTTON))?;
            b.wait(0.6)?;
            // a slow game misses the tap, and every tap after it would land in the village
            let open = |b: &Bot, f: &Frame| b.vision.find(f, "army_button", 0.85, p::HOME_BUTTONS_LEFT_REGION).is_some() || !b.vision.is_home(f);
            if !again || b.wait_until(2.5, 0.3, |b, f| Ok(open(b, f).then_some(())))?.is_some() {
                break;
            }
            say!("[SEARCH] The battle menu did not open, tapping again");
        }
        if b.find("league_overview", 0.85, None)?.is_some() {
            b.tap(p::LEAGUE_OVERVIEW_CLOSE)?;
            b.wait(0.4)?;
            b.tap(p::HOME_ATTACK_BUTTON)?;
            b.wait(0.4)?;
        }
        Ok(())
    }

    fn close_menu(&self) -> Res<()> {
        for _ in 0..3 {
            self.b.tap(p::HOME_ARMY_TAB_CLOSE)?;
            self.b.wait(0.8)?;
            if self.b.is_home()? {
                break;
            }
        }
        Ok(())
    }

    /// Choose the saved army. Without saved armies the trained one is used, and looked again in an hour.
    fn choose_army(&mut self, which: Army) -> Res<()> {
        let b = self.b;
        self.army = Some(which);
        if self.trained_army() {
            return Ok(());
        }
        let mut open = b.wait_for("army_button", 0.9, p::HOME_BUTTONS_LEFT_REGION, 2.0, 0.25)?;
        if open.is_none() && b.brain().heal(b, &b.grab()?, "army_button") {
            open = b.wait_for("army_button", 0.9, p::HOME_BUTTONS_LEFT_REGION, 1.0, 0.25)?;
        }
        let Some(open) = open else { return lost("The army button was not found") };
        b.tap(open)?;
        b.wait(0.5)?;
        let Some(list) = b.wait_for("army_dropdown", 0.9, ARMY_LIST, 6.0, 0.4)? else { return self.no_saved_armies("The list of saved armies was not found") };
        b.tap(list)?;
        b.wait(0.3)?;
        let bars = b.wait_until(3.5, 0.4, |b, f| Ok(Some(b.vision.army_bars(f)).filter(|l| !l.is_empty())))?;
        let Some(bars) = bars else { return self.no_saved_armies("No saved army in the list") };
        let slot = if which == Army::Ranked { attack::ranked::army_slot(b) } else { None }.unwrap_or_else(|| b.cfg().int("SELECTED_ARMY_SLOT"));
        match bars.get(slot.max(0) as usize) {
            Some(bar) => {
                b.tap(*bar)?;
                say!("[ARMY] Saved army {} chosen", slot + 1);
            }
            None => say!("[ARMY] There is no saved army {}, keeping the trained one", slot + 1),
        }
        for _ in 0..2 {
            b.wait(0.3)?;
            if let Some(okay) = b.vision.find_okay(&b.grab()?) {
                b.tap(okay)?;
            }
        }
        self.close_army_window()
    }

    /// The arrow of the list of saved armies: it is there as long as the army window is open.
    fn army_window(&self, f: &Frame) -> Option<core3::Pt> {
        self.b.vision.find(f, "army_dropdown", 0.85, ARMY_LIST)
    }

    /// The first tap may only close the list, or come while the game still changes the army.
    fn close_army_window(&self) -> Res<()> {
        let b = self.b;
        for _ in 0..5 {
            b.tap(p::HOME_ARMY_TAB_CLOSE)?;
            b.wait(0.6)?;
            if self.army_window(&b.grab()?).is_none() {
                return Ok(());
            }
        }
        say!("[ARMY] The army window does not close");
        Ok(())
    }

    fn no_saved_armies(&self, what: &str) -> Res<()> {
        let b = self.b;
        b.later("saved armies", NO_ARMIES_REST);
        say!("[ARMY] {what}. Attacking with the army that is trained now. To let the bot choose an army, save one in the game \
              (Army, then the save button), or set \"Army to use\" to the trained army");
        for _ in 0..3 {
            let f = b.grab()?;
            if b.vision.find(&f, "army_button", 0.9, p::HOME_BUTTONS_LEFT_REGION).is_some() {
                return Ok(());
            }
            if b.vision.is_home(&f) {
                return self.open_battle_menu();
            }
            b.tap(p::HOME_ARMY_TAB_CLOSE)?;
            b.wait(0.8)?;
        }
        Ok(())
    }

    /// Look at base after base. The loot of the one to attack, None when the search was given up.
    fn search(&mut self) -> Res<Option<[i64; 3]>> {
        let b = self.b;
        say!("[SEARCH] Searching");
        b.doing("Searching for a base", &[]);
        let (mut looks, mut empty, mut skipped) = (0, 0, 0u32);
        loop {
            b.wait(if looks == 0 { 0.8 } else { 1.5 })?;
            b.only_pause()?;
            let f = b.grab()?;
            if !b.vision.is_battle(&f) {
                looks += 1;
                if b.vision.find(&f, "search_unable_to_attack", 0.8, (420, 440, 1180, 550)).is_some() {
                    say!("[SEARCH] The game does not allow an attack right now, waiting a minute at home");
                    b.tap((105, 800))?;
                    b.wait(60.0)?;
                    return Ok(None);
                }
                // a slow game misses a tap: the village is still there, and nothing has to be restarted for that
                if looks >= AT_HOME_LOOKS && self.stayed < 3 && (b.vision.is_home(&f) || self.army_window(&f).is_some() || b.vision.store_window(&f).is_some()) {
                    self.stayed += 1;
                    say!("[SEARCH] The game is still in the village, trying again ({}/3)", self.stayed);
                    return Ok(None);
                }
                let hanging = b.vision.find(&f, "search_cloud_return_home", 0.85, CLOUD_HOME).is_some();
                if looks >= if hanging || self.ignore_loot { SEARCH_LOOKS } else { SLOW_SEARCH_LOOKS } {
                    return self.stuck_search(&f);
                }
                continue;
            }
            looks = 0;
            let offered = self.whole_loot(b.vision.enemy_loot(&f))?;
            let [gold, elixir, dark] = offered;
            say!("[SEARCH] G:{gold} E:{elixir} D:{dark}");
            if offered == [0; 3] {
                empty += 1;
                if empty >= 3 {
                    if !b.vision.has_next(&f) {
                        return lost("The loot of the base could not be read");
                    }
                    say!("[SEARCH] The loot could not be read three times, taking the next base");
                    b.tap(p::BATTLE_NEXT_BUTTON)?;
                    empty = 0;
                }
                continue;
            }
            empty = 0;
            (self.clouds, self.stayed) = (0, 0);
            let c = b.cfg();
            let strategy = if c.on("LOOTMAX_ENABLED") { "lootmax".to_string() } else { c.text("SELECTED_ATTACK_STRATEGY") };
            let enough = gold >= c.int("ATTACK_MIN_GOLD") && elixir >= c.int("ATTACK_MIN_ELIXIR") && dark >= c.int("ATTACK_MIN_DARK");
            let take = if self.ignore_loot {
                say!("[SEARCH] Little gold at home: attacking whatever is here");
                true
            } else {
                !b.brain().skip_base(b, &f, offered, strategy.trim()) && (c.on("XP_FARMING") || enough)
            };
            if take {
                say!("[SEARCH] Loot good. Attacking");
                self.ignore_loot = false;
                return Ok(Some(offered));
            }
            skipped += 1;
            say!("[SEARCH] Loot bad, skipping");
            b.doing("Searching for a base ({0} skipped)", &[&skipped.to_string()]);
            b.tap(p::BATTLE_NEXT_BUTTON)?;
            looks = 1;
        }
    }

    /// The clouds fade while the numbers are there already, and digits behind them are not seen. The loot counts once
    /// it reads the same twice, or three times when a number is missing.
    fn whole_loot(&self, first: [i64; 3]) -> Res<[i64; 3]> {
        let (mut loot, mut same) = (first, 1);
        for _ in 0..LOOT_LOOKS {
            if same >= if loot.contains(&0) { 3 } else { 2 } {
                break;
            }
            self.b.wait(0.25)?;
            let f = self.b.grab()?;
            if !self.b.vision.is_battle(&f) {
                break;
            }
            let now = self.b.vision.enemy_loot(&f);
            same = if now == loot { same + 1 } else { 1 };
            loot = now;
        }
        Ok(loot)
    }

    /// Clouds that do not end: go home and try again twice before the game is restarted.
    fn stuck_search(&mut self, f: &Frame) -> Res<Option<[i64; 3]>> {
        let b = self.b;
        if let Some(home) = b.vision.find(f, "search_cloud_return_home", 0.85, CLOUD_HOME).filter(|_| self.clouds < 2) {
            self.clouds += 1;
            say!("[SEARCH] The search is hanging, returning home and searching again ({}/2)", self.clouds);
            b.tap(home)?;
            b.wait(5.0)?;
            return Ok(None);
        }
        (self.clouds, self.stayed) = (0, 0);
        if self.ignore_loot {
            say!("[SEARCH] No battle was found and there is little gold. Waiting 3 minutes for the collectors");
            b.doing("Waiting for the collectors", &[]);
            b.wait(LITTLE_GOLD_REST)?;
            b.later("little gold", 0.0);
        } else {
            b.save_picture(f, "search_stuck");
        }
        lost("The search did not find a base")
    }
}

enum Next {
    Attack,
    Again,
    Leave(End),
}

fn end_of(g: Gate) -> End {
    match g {
        Gate::End(why) => End::Finished(why),
        Gate::SwitchAccount => End::NextAccount,
        Gate::Relaunch | Gate::BuilderBase => End::Relaunch,
    }
}

fn rest(b: &Bot, why: &str) -> Res<()> {
    b.doing("Resting: every storage is full", &[]);
    smart::schedule::idle(b, b.cfg().num("SMART_ECON_IDLE_MINUTES").max(1.0) * 60.0, why)
}

impl Table {
    pub fn name(&self) -> Option<&str> {
        self.names.get(self.current).map(String::as_str)
    }

    fn left_full(&mut self, _b: &Bot, full: bool) {
        let Some(name) = self.name().map(String::from) else { return };
        self.full.retain(|n| *n != name);
        if full {
            self.full.push(name);
        }
    }

    fn all_full(&self) -> bool {
        self.names.iter().all(|n| self.full.contains(n))
    }
}

#[cfg(test)]
mod tests {
    use super::*;
    use core3::testing::{bot, Fake};
    use core3::Img;
    use serde_json::json;

    /// The turn at home is over: off to the Builder Base, whether the storages are full or not.
    #[test]
    fn the_villages_take_turns_by_time() {
        let fake = Fake::new(Img::new(1600, 900, 3), |_, _| {});
        let b = bot(fake, &[("BB_ROTATE", json!(true)), ("BB_ATTACKS_ENABLED", json!(true)), ("BB_HOME_MINUTES", json!(1))]);
        let mut table = Table::default();
        let mut farm = Farm::new(&b, &mut table);
        assert!(farm.elsewhere(None).unwrap().is_none(), "the time at home has just begun");
        let before = builder::next_visit(&b);
        b.wait(61.0).unwrap();
        assert!(matches!(farm.elsewhere(None).unwrap(), Some(Next::Again)));
        assert!(builder::next_visit(&b) != before, "nobody went to look for the boat");
        assert!(farm.elsewhere(None).unwrap().is_none(), "a new turn at home begins");
    }

    /// A window nobody knows lies over the village and goes away on Back.
    #[test]
    fn an_unknown_window_is_closed_soon() {
        let fake = Fake::new(core3::testing::plain([70, 60, 50]), |s, what| {
            if what.contains("keyevent 4") {
                s.screen = core3::testing::home();
            }
        });
        let b = bot(fake, &[]);
        let mut table = Table::default();
        let start = b.now();
        Farm::new(&b, &mut table).arrive().unwrap();
        assert!((14.0..24.0).contains(&(b.now() - start)), "{}", b.now() - start);
    }
}

#[cfg(test)]
#[path = "farm_tests.rs"]
mod screens;
