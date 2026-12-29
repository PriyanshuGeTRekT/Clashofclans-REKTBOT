//! Where the optional smart features join in. The parts of the bot ask, the `smart` crate answers.
use crate::{Bot, Frame, Pt, Res};
use serde_json::Value;

/// How a battle went.
#[derive(Clone, Debug, Default, PartialEq)]
pub struct Battle {
    /// farm, ranked, war
    pub kind: String,
    pub strategy: String,
    pub stars: usize,
    /// gold, elixir, dark elixir: won and offered by the base
    pub won: [i64; 3],
    pub offered: [i64; 3],
    pub townhall: Option<String>,
    pub damage: Option<i64>,
    pub seconds: f64,
}

/// What to do instead of the next attack.
#[derive(Clone, Debug, PartialEq)]
pub enum Gate {
    /// a wanted end was reached: stop the bot
    End(String),
    /// the game was closed for a while: start it and begin again
    Relaunch,
    BuilderBase,
    SwitchAccount,
}

/// Every answer has a harmless default, so the bot also runs without a brain.
pub trait Brain: Send + Sync {
    /// Is this base worth attacking, apart from the minimum loot? Called once per base.
    fn skip_base(&self, _b: &Bot, _f: &Frame, _offered: [i64; 3], _strategy: &str) -> bool {
        false
    }
    /// The point that decides from which side to attack, given the Town Hall or the middle of the base.
    fn entry_point(&self, _b: &Bot, _f: &Frame, townhall: Pt) -> Pt {
        townhall
    }
    fn battle_ended(&self, _b: &Bot, _f: &Frame, _battle: &Battle) {}
    /// Called at the start of every round in the home village.
    fn at_home(&self, _b: &Bot, _f: &Frame) -> Res<Option<Gate>> {
        Ok(None)
    }
    /// Called when the jobs in the village are done and nothing is left to spend the loot on: is there room for more?
    fn storages_full(&self, _b: &Bot, _f: &Frame) -> Res<Option<Gate>> {
        Ok(None)
    }
    /// A button was not found: learn its new look. True when there is a new picture to try.
    fn heal(&self, _b: &Bot, _f: &Frame, _key: &str) -> bool {
        false
    }
    /// Get home with safe taps before the game is restarted. True when the village is back.
    fn rescue(&self, _b: &Bot) -> Res<bool> {
        Ok(false)
    }
    /// Something worth telling: for the replay, the phone and the dashboard. `kind` is one short word.
    fn event(&self, _b: &Bot, _kind: &str, _text: &str, _data: Value, _f: Option<&Frame>) {}
}

pub struct NoBrain;
impl Brain for NoBrain {}
