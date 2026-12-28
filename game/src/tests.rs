//! The rules, without a disc.
use crate::fight::*;
use glam::Vec2;
use kumite_sdk::button::*;

const FLOOR: [Vec2; 2] = [Vec2::new(-4., -4.), Vec2::new(4., 4.)];

fn started() -> Fight {
    let mut f = Fight::new([10, 13], FLOOR, false);
    while f.phase != Phase::Fight {
        f.tick([0; 2]);
    }
    f
}
/// Presses `pad` for one tick, then waits.
fn press(f: &mut Fight, pad: u16, other: u16, ticks: u16) -> Vec<Event> {
    (0..ticks).filter_map(|t| f.tick([if t == 0 { pad } else { 0 }, other])).collect()
}
fn close(f: &mut Fight) {
    f.players[0].pos = Vec2::new(-0.5, 0.);
    f.players[1].pos = Vec2::new(0.5, 0.);
}

#[test]
fn every_strike_of_every_fighter_connects_up_close() {
    for id in 0..crate::roster::FIGHTERS.len() {
        for (pad, damage) in [(1, 7), (1 | RIGHT, 10), (2, 8), (4, 17)] {
            let mut f = started();
            f.players[0].id = id;
            close(&mut f);
            press(&mut f, pad, 0, 80);
            assert_eq!(f.players[1].hp, HEALTH - damage, "fighter {id}, buttons {pad}");
        }
    }
}

#[test]
fn a_strike_misses_from_afar_and_beside() {
    let mut f = started();
    press(&mut f, 1, 0, 60);
    assert_eq!(f.players[1].hp, HEALTH);
    let mut f = started();
    close(&mut f);
    f.tick([1, 0]);
    f.players[1].pos = Vec2::new(0.3, 0.9);
    press(&mut f, 0, 0, 30);
    assert_eq!(f.players[1].hp, HEALTH);
}

#[test]
fn guard_and_jump_defend() {
    let mut f = started();
    close(&mut f);
    assert_eq!(press(&mut f, 1, 8, 40), [Event::Block]);
    assert!(f.players[1].hp > HEALTH - 7);
    // A low strike (hit at 18) passes below a jump.
    let mut f = started();
    close(&mut f);
    assert!(press(&mut f, 2, SHOULDERS[0], 30).is_empty());
    // The keyboard has only TAG for it.
    let mut f = started();
    f.tick([TAG, 0]);
    assert_eq!(f.players[0].action, Action::Jump);
}

#[test]
fn both_can_hit_each_other_and_nobody_leaves_the_floor() {
    let mut f = started();
    f.players[1].id = 10;
    close(&mut f);
    f.tick([1, 1]);
    press(&mut f, 0, 0, 40);
    assert_eq!(f.players.map(|p| p.hp), [HEALTH - 7; 2]);
    for _ in 0..600 {
        f.tick([LEFT | UP, RIGHT]);
        assert!(f.players.iter().all(|p| p.pos.cmpge(FLOOR[0]).all() && p.pos.cmple(FLOOR[1]).all()));
    }
}

#[test]
fn directions_follow_the_screen() {
    let mut f = started();
    let before = f.players[0].pos;
    f.tick([RIGHT, 0]);
    assert!(f.players[0].pos.x > before.x && f.players[0].action == Action::Walk(Way::Forward));
    // The camera stands at +Z of fighters on the X axis, so up is -Z.
    f.tick([UP, 0]);
    assert!(f.players[0].pos.y < before.y && f.players[0].action == Action::Walk(Way::Left));
    f.tick([0, UP]);
    assert_eq!(f.players[1].action, Action::Walk(Way::Right));
}

#[test]
fn a_match_ends_after_two_rounds_and_replays_the_same() {
    let play = || {
        let mut f = Fight::new([10, 13], FLOOR, true);
        let mut ends = 0;
        for _ in 0..60 * 60 * 5 {
            ends += usize::from(f.tick([0, 0]) == Some(Event::End));
        }
        (ends, f.wins, f.players.map(|p| (p.hp, p.pos)))
    };
    let (ends, wins, state) = play();
    assert_eq!((ends, wins), (1, [0, GOAL]), "the CPU beats a player who does nothing");
    assert_eq!(play(), (ends, wins, state));
}

#[test]
fn a_draw_never_ends_the_match_for_both() {
    let mut f = started();
    for _ in 0..60 * 60 * 5 {
        f.tick([0; 2]);
    }
    assert_eq!((f.wins, f.winner()), ([1, 1], None));
}
