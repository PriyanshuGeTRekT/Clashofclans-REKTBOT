//! The small jobs in the home village between two attacks. Every chore has `due` (is it switched on and is it time?) and `run`.
pub mod collect;
pub mod donate;
pub mod helpers;
pub mod intro;
pub mod login;
mod look;
pub mod obstacles;
pub mod rewards;
pub mod supertroops;
pub mod trader;
pub mod treasury;

/// Is a chore due that taps something standing in the village? Then the village has to be at the usual zoom first
/// (`zoom::out_home`), otherwise a plain zoom-out is enough.
pub fn needs_zoom(b: &core3::Bot) -> bool {
    [collect::due, helpers::due, supertroops::due, obstacles::due, treasury::due, trader::due].iter().any(|due| due(b))
}
