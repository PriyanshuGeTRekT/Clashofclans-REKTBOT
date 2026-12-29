//! Loot Maxxing in waves: the troops go in as two to four waves with a pause in between, and a share can be kept for the
//! end. Every wave covers the whole way round, so the later ones follow the first.
use core3::Config;

#[derive(Clone, Copy, Debug, PartialEq)]
pub struct Waves {
    pub count: usize,
    pub pause: f64,
    /// percent kept for the end
    pub keep: usize,
    pub main_first: bool,
}

/// None: everything at once.
pub fn options(c: &Config) -> Option<Waves> {
    c.on("WAVES_ENABLED").then(|| Waves {
        count: c.int("WAVES_COUNT").clamp(2, 4) as usize,
        pause: c.int("WAVES_PAUSE").clamp(1, 10) as f64,
        keep: c.int("WAVES_KEEP").clamp(0, 30) as usize,
        main_first: c.text("WAVES_ORDER") != "others",
    })
}

/// The troops of one card and where they go.
#[derive(Clone, Debug, PartialEq)]
pub struct Group<C, T> {
    pub card: C,
    pub main: bool,
    pub at: Vec<T>,
}

/// The waves and what is kept back. Every place is in exactly one of them; at least one troop of every card goes in with
/// the first wave.
pub fn plan<C: Clone, T: Clone>(mut groups: Vec<Group<C, T>>, o: Waves) -> (Vec<Vec<Group<C, T>>>, Vec<Group<C, T>>) {
    groups.retain(|g| !g.at.is_empty());
    groups.sort_by_key(|g| g.main != o.main_first);
    let (mut waves, mut kept) = (vec![vec![]; o.count], vec![]);
    for g in groups {
        let n = g.at.len();
        let held = (n - 1).min(n * o.keep / 100);
        // taken from all along the way, not from its end
        let back: Vec<usize> = (0..held).map(|i| (2 * i + 1) * n / (2 * held)).collect();
        let part = |at: Vec<T>| Group { card: g.card.clone(), main: g.main, at };
        let now: Vec<&T> = g.at.iter().enumerate().filter(|(i, _)| !back.contains(i)).map(|x| x.1).collect();
        for (w, wave) in waves.iter_mut().enumerate() {
            let at: Vec<T> = now.iter().skip(w).step_by(o.count).map(|t| (*t).clone()).collect();
            if !at.is_empty() {
                wave.push(part(at));
            }
        }
        if held > 0 {
            kept.push(part(back.iter().map(|i| g.at[*i].clone()).collect()));
        }
    }
    waves.retain(|w: &Vec<_>| !w.is_empty());
    (waves, kept)
}
