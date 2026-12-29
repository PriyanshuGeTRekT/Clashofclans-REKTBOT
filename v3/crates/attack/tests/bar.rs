//! Reading the made-up bar.
mod common;
use attack::bar::{Bar, Hero, Kind, Look};
use common::*;
use core3::Frame;

fn read(cards: Vec<Card>) -> (Bar, Frame) {
    let g = Game::new(cards);
    let f = Frame::new(g.see(|w| w.draw()));
    (Bar::read(&core3::testing::vision(), &f, &mut None), f)
}

#[test]
fn every_card_with_its_number() {
    let (bar, _) = read(vec![card("troop_dragon", 12), card("new_troop", 8), card("troop_balloon", 0), card("siege_wrecker", 0), card("hero_king", 0),
        card("hero_queen", 0), card("spell_rage", 3), card("new_spell", 2), card("spell_freeze", 1)]);
    let got: Vec<_> = bar.cards.iter().map(|c| (c.kind, c.name.as_str(), c.x, c.count)).collect();
    assert_eq!(got, [(Kind::Troop, "troop_dragon", 100, Some(12)), (Kind::Troop, "", 221, Some(8)), (Kind::Siege, "siege_wrecker", 463, None),
        (Kind::Hero, "hero_king", 584, None), (Kind::Hero, "hero_queen", 705, None), (Kind::Spell, "spell_rage", 826, Some(3)), (Kind::Spell, "", 947, Some(2)),
        (Kind::Spell, "spell_freeze", 1068, Some(1))]);
    assert!(!bar.small);
}

#[test]
fn the_same_spell_on_two_cards() {
    let (bar, _) = read(vec![card("troop_dragon", 12), card("spell_rage", 3), card("spell_freeze", 1), card("spell_rage", 1)]);
    assert_eq!(bar.total("spell_rage"), 4);
    assert_eq!(bar.of(Kind::Spell).count(), 3);
}

#[test]
fn heroes_and_machines_on_the_map() {
    let mut cards = vec![card("hero_king", 0), card("troop_dragon", 5), card("hero_queen", 0), card("troop_balloon", 5), card("hero_warden", 0), card("siege_wrecker", 0)];
    cards[0].state = State::Out;
    cards[2].state = State::Used;
    let (_, f) = read(cards.clone());
    let look = Look::new(&f);
    assert_eq!([100, 342, 584].map(|x| look.hero(x)), [Some(Hero::Ready), Some(Hero::Used), None]);
    assert_eq!([100, 342, 584].map(|x| look.hero_waits((x, 811))), [false, false, true]);
    assert_eq!(look.ready_heroes().len(), 1);
    assert!(!look.siege_is_out(705));
    cards[5].state = State::Out;
    let (_, f) = read(cards);
    assert!(Look::new(&f).siege_is_out(705));
}

#[test]
fn a_fighting_hero_is_no_troop() {
    // found live: the white edge of the ability's little picture was read as 11, and the King was tapped as a troop
    let mut cards = vec![card("troop_dragon", 0), card("siege_wrecker", 0), card("new_troop", 11), card("hero_warden", 0)];
    let nameless = |cards: &[Card]| read(cards.to_vec()).0.cards.iter().filter(|c| !c.known()).count();
    assert_eq!(nameless(&cards), 1);
    cards[2].state = State::Used;
    cards[3].state = State::Used;
    assert_eq!(nameless(&cards), 0);
}

#[test]
fn an_empty_field_has_no_cards() {
    let (bar, f) = read(vec![]);
    assert_eq!(bar.cards, []);
    assert_eq!(Look::new(&f).slots(), []);
}
