//! The rules, on a made-up fighter. With `EHRGEIZ_MOVES`, a folder of the pak's `moves/*.txt`, also on the disc's own.
use super::*;
use crate::{fight::*, kit::Kit, online, roster};
use glam::{Vec2, Vec3, Vec4};
use kumite_sdk::button::*;
use std::sync::Arc;

const FLOOR: Ground = Ground { yaw: 180., ..roster::plain([-4., -4., 4., 4.]) };
const CLOUD: usize = 10;

/// Motions: 1 idle, 2 the first strides and 22 and 23 the ones that repeat, 3 ducking down, 4 held, 5 jump, 6 rise,
/// 7 hurt, 8 guarded, 9 fall, 10 high strike and its follow-up 11, 12 low strike, 13 thrower, 14 thrown, 15 charge and
/// 17 its shot, 16 reaching for a throw, 18 taking hold, 19 middle strike, 20 a half turn, 21 stop.
fn kit() -> Arc<Kit> {
    let mut actions = vec![0u16; roster::ACTION_COUNT];
    actions[roster::IDLE] = 1;
    actions[roster::STANCE] = 1;
    actions[roster::RUN..][..8].fill(2);
    actions[roster::STRIDE..][..2].copy_from_slice(&[22, 23]);
    actions[roster::JUMP] = 5;
    actions[roster::RISE..][..7].fill(6);
    actions[roster::TURN.start] = 20;
    for (i, id) in [(0x33, 3), (0xe, 4), (2, 3), (0x3a, 9), (0xe2, 10), (0xe4, 12), (0xe7, 19), (0xf8, 12), (0xf7, 19)]
    {
        actions[i] = id;
    }
    for (i, id) in [(roster::CHARGE, 15), (roster::CHARGE + 1, 17), (roster::GRAB, 16), (0x16d, 18), (0x1c5, 13)] {
        actions[i] = id;
    }
    // A sweep from ahead shows as a hit from the side.
    let reaction = |i: usize| match (i % 2, i / 16) {
        (1, _) => 8,
        (_, 5 | 14) => 9,
        _ => 7,
    };
    let reactions: Vec<u16> = (0..16 * roster::REACTIONS).map(reaction).collect();
    let hex = |v: &[u16]| v.iter().map(|v| format!(" {v:x}")).collect::<String>();
    let stand = |n: usize, body: &str| format!("p{}\n", format!(" 0 0 {body}").repeat(n + 1));
    let blow = "0 0 0 1 5 1 5 30 30 30 30 30 30 30 30 30 30";
    let mut text = format!("a{}\nr{}\n", hex(&actions), hex(&reactions));
    let mut add = |id: u16, frames: usize, span: &str, path: String, rest: &str| {
        text += &format!("m {id:x} Move {id:03} {frames} {span} 0\n{path}{rest}");
    };
    let ahead: String = (0..=20).map(|f| format!(" 0 {} 8 145", -4 * f)).collect();
    add(1, 40, "0 0 0", stand(40, "8 145"), "");
    add(2, 20, "0 0 0", format!("p{ahead}\n"), "l ff 15 1 255\nd 5\n");
    add(3, 15, "0 0 0", stand(15, "8 126"), "");
    add(4, 20, "0 0 0", stand(20, "8 100"), "");
    add(5, 45, "0 0 0", stand(45, "8 145"), "j 10 21 34\ne 10 7f\n");
    add(6, 20, "0 0 20", stand(20, "8 145"), "");
    add(7, 30, "0 0 0", stand(30, "8 145"), "");
    add(8, 30, "0 0 0", stand(30, "8 145"), "");
    add(9, 40, "0 0 0", stand(40, "8 20"), "f\n");
    let hit = |level: u8, damage: u8, y: u8| format!("h {level} {damage} 5 0 {blow}\ns 0 {y} -90 0 {y} -90\n");
    add(10, 40, "10 11 30", stand(40, "8 145"), &(hit(0, 10, 130) + "l 0 b 11 14\n"));
    add(11, 40, "10 11 30", stand(40, "8 145"), &hit(0, 12, 130));
    add(12, 40, "15 16 30", stand(40, "8 100"), &hit(2, 13, 20));
    add(13, 60, "0 0 0", stand(60, "8 145"), "t e 1 40 30 0 0\n");
    add(14, 60, "0 0 0", stand(60, "8 20"), "v d\n");
    add(15, 60, "1 0 0", stand(60, "8 145"), "c 20 50\ng 9 1\n");
    add(16, 40, "10 11 40", stand(40, "8 145"), &hit(0, 15, 100));
    add(17, 50, "1 4 40", stand(50, "8 145"), "g 33 0\n");
    add(18, 30, "0 0 0", stand(30, "8 145"), "");
    add(19, 40, "10 11 30", stand(40, "8 145"), &hit(1, 15, 90));
    add(20, 20, "1 20 15", stand(20, "8 145"), "o 8\n");
    add(21, 20, "0 0 0", stand(20, "8 145"), "");
    add(22, 14, "0 0 0", stand(14, "8 145"), "");
    add(23, 14, "0 0 0", stand(14, "8 145"), "");
    Arc::new(Kit::parse(&text).unwrap())
}

fn fight(mode: Mode, count: usize, skill: &[Option<u32>]) -> Fight {
    let kit = kit();
    Fight::new(mode, &vec![(CLOUD, kit); count], skill, FLOOR, 1998)
}
fn wait(f: &mut Fight, ticks: usize, pads: &[u16]) -> Vec<Event> {
    (0..ticks).flat_map(|_| f.tick(pads)).collect()
}
/// A running fight of two at arm's length.
fn close() -> Fight {
    let mut f = fight(Mode::Versus, 2, &[]);
    while f.phase != Phase::Fight {
        f.tick(&[]);
    }
    (f.players[0].pos, f.players[1].pos) = (Vec2::new(-0.5, 0.), Vec2::new(0.5, 0.));
    f
}
fn press(f: &mut Fight, pad: u16, other: u16, ticks: usize) -> Vec<Event> {
    let mut events = wait(f, 1, &[pad, other]);
    events.extend(wait(f, ticks, &[0, other]));
    events
}

/// What of a fight can be heard besides the sounds of the motions.
fn heard(events: Vec<Event>) -> Vec<Event> {
    events.into_iter().filter(|e| !matches!(e, Event::Sound(_))).collect()
}

#[test]
fn a_strike_hurts_only_up_close_and_leads_on() {
    let mut f = close();
    assert_eq!(heard(press(&mut f, 2, 0, 60)), [Event::Hit]);
    assert_eq!(f.players[1].hp, HEALTH - 13);
    // Pressed again during the strike, the second hit of a combo does 85 percent. A runner has no guard.
    let mut f = close();
    press(&mut f, 1, LEFT, 6);
    press(&mut f, 1, LEFT, 60);
    assert_eq!(f.players[1].hp, HEALTH - 10 - 12 * 85 / 100);
    let mut f = close();
    f.players[1].pos.x = 1.6;
    assert_eq!(heard(press(&mut f, 1, 0, 60)), []);
}

#[test]
fn standing_guards_by_itself_and_ducking_stops_the_low_ones() {
    // High, middle and low against somebody who stands, ducks or runs in.
    for (other, damage) in [(0, [0, 0, 13]), (8, [0, 15, 0]), (LEFT, [10, 15, 13])] {
        for (pad, damage) in [1, 1 | 4, 2].into_iter().zip(damage) {
            let mut f = close();
            wait(&mut f, if other == 8 { 20 } else { 1 }, &[0, other]);
            press(&mut f, pad, other, 28);
            assert_eq!(f.players[1].hp, HEALTH - damage, "strike {pad} against {other}");
        }
    }
    let mut f = close();
    wait(&mut f, 12, &[0, TAG]);
    press(&mut f, 2, 0, 18);
    assert!(f.players[1].height > 0. && f.players[1].hp == HEALTH, "a jump clears a low strike");
}

#[test]
fn a_guard_does_not_cover_the_back() {
    let mut f = close();
    f.players[1].facing = Vec2::X;
    press(&mut f, 1, 0, 30);
    assert_eq!(f.players[1].hp, HEALTH - 10);
}

#[test]
fn a_fighter_turns_only_to_strike() {
    let mut f = close();
    f.players[0].facing = -Vec2::X;
    wait(&mut f, 60, &[]);
    assert_eq!(f.players[0].facing, -Vec2::X);
    press(&mut f, 2, 0, 60);
    assert!(f.players[0].facing.x > 0.9);
    assert_eq!(f.players[1].hp, HEALTH - 13);
}

#[test]
fn a_throw_takes_hold_and_can_be_broken() {
    let mut f = close();
    let events = press(&mut f, 3 | 8, 0, 90);
    assert!(events.contains(&Event::Hit));
    assert_eq!((f.players[1].hp, f.players[1].state), (HEALTH - 40, State::Held(0)));
    wait(&mut f, 120, &[]);
    assert_eq!(f.players[1].state, State::Free, "it gets up");
    let mut f = close();
    press(&mut f, 3 | 8, 0, 14);
    assert_eq!(f.players[1].state, State::Held(0));
    press(&mut f, 0, 1, 1);
    assert_eq!(f.players[1].hp, HEALTH);
    assert!(!matches!(f.players[1].state, State::Held(_)));
}

#[test]
fn a_shot_passes_the_guard_and_a_longer_charge_hits_harder() {
    let shoot = |held: usize| {
        let mut f = close();
        f.players[1].pos.x = 2.;
        wait(&mut f, held, &[4]);
        while f.shots.is_empty() {
            f.tick(&[]);
        }
        while !f.shots.is_empty() {
            f.tick(&[]);
        }
        assert!(f.players[0].gauge < GAUGE);
        HEALTH - f.players[1].hp
    };
    let (short, long) = (shoot(2), shoot(80));
    assert_eq!(short, 20);
    assert!(long > 50, "{long}");
}

#[test]
fn two_buttons_need_not_come_in_the_same_tick() {
    let mut f = close();
    f.tick(&[1]);
    f.tick(&[1 | 4]);
    assert_eq!(f.players[0].motion, 19);
}

#[test]
fn a_run_goes_on_while_the_stick_is_held() {
    let mut f = close();
    f.players[1].pos = Vec2::new(3., 3.);
    let mut seen = vec![];
    for i in 0..70 {
        f.tick(&[if i < 40 { RIGHT } else { 0 }]);
        if seen.last() != Some(&f.players[0].motion) {
            seen.push(f.players[0].motion);
        }
    }
    assert_eq!(seen, [2, 22, 23, 1], "strides end at once without a last one of their own");
    assert!(f.players[0].pos.x > 1.);
    let mut f = close();
    press(&mut f, LEFT, 0, 5);
    assert_eq!(f.players[0].motion, 21, "a tap is one step");
}

#[test]
fn teams_and_free_for_all_end_with_one_side_standing() {
    for (mode, count, sides) in [(Mode::Teams, 4, 2), (Mode::Free, 3, 3), (Mode::Free, 4, 4)] {
        let mut f = fight(mode, count, &vec![Some(6); count]);
        assert_eq!(f.wins.len(), sides);
        let mut ends = 0;
        for _ in 0..60 * 60 * 8 {
            ends += f.tick(&[]).iter().filter(|e| **e == Event::End).count();
        }
        assert_eq!(ends, 1, "{mode:?} of {count}");
        assert_eq!(f.wins.iter().filter(|w| **w == GOAL).count(), 1);
    }
    // Partners cannot hurt each other.
    let mut f = fight(Mode::Teams, 4, &[]);
    while f.phase != Phase::Fight {
        f.tick(&[]);
    }
    for (i, x) in [0., 0.8, 3.5, 3.5].into_iter().enumerate() {
        f.players[i].pos = Vec2::new(x, 0.);
    }
    press(&mut f, 2, 0, 40);
    assert_eq!(f.players[1].hp, HEALTH);
}

#[test]
fn a_draw_never_ends_the_match_for_both() {
    let mut f = fight(Mode::Versus, 2, &[]);
    wait(&mut f, 60 * 60 * 5, &[]);
    assert_eq!((f.wins.as_slice(), f.winner()), ([1, 1].as_slice(), None));
}

#[test]
fn an_online_pad_keeps_every_command() {
    for pad in [TAG, SHOULDERS[0], 1 | UP, 2 | START, 4 | LEFT, 8 | RIGHT] {
        assert_eq!(online::pack(pad) & !(UP | DOWN | LEFT | RIGHT | START | 15), 0);
    }
    let motion = |pad| {
        let mut f = close();
        wait(&mut f, 8, &[pad]);
        f.players[0].motion
    };
    assert_eq!(motion(TAG), motion(online::pack(TAG)));
}

/// Random pads: the state stays sane, and two computers with the same pads see the same fight.
fn fuzz(fighters: &[(usize, Arc<Kit>)], mode: Mode, seed: u32, ticks: usize) -> usize {
    let skill: Vec<_> =
        (0..fighters.len()).map(|i| (seed as usize + i).is_multiple_of(3).then_some(seed % 11)).collect();
    let start = || [(); 2].map(|()| Fight::new(mode, fighters, &skill, FLOOR, 1998));
    let mut fights = start();
    let (mut random, mut pads, mut hits) = (seed | 1, [0u16; 4], 0);
    for tick in 0..ticks {
        if fights[0].winner().is_some() && matches!(fights[0].phase, Phase::Over(200..)) {
            fights = start();
        }
        for pad in &mut pads {
            random ^= random << 13;
            random ^= random >> 17;
            random ^= random << 5;
            if random.is_multiple_of(6) {
                *pad = (random >> 8) as u16 & (UP | DOWN | LEFT | RIGHT | TAG | SHOULDERS[0] | 15);
            }
        }
        let [a, b] = &mut fights;
        let events = a.tick(&pads);
        assert_eq!((events.clone(), a.hash()), (b.tick(&pads), b.hash()), "apart at tick {tick}");
        hits += events.iter().filter(|e| matches!(e, Event::Hit)).count();
        for (i, p) in a.players.iter().enumerate() {
            let m = p.current();
            assert!((0..=HEALTH).contains(&p.hp) && (0. ..=GAUGE).contains(&p.gauge), "tick {tick}");
            assert!(
                p.pos.is_finite() && p.facing.is_normalized() && (0. ..4.).contains(&p.height),
                "tick {tick}: {} {} {}",
                p.pos,
                p.facing,
                p.height
            );
            assert!(FLOOR.hold(p.pos) == p.pos, "tick {tick}: {}", p.pos);
            assert!(p.state == State::Win || p.frame <= m.frames, "tick {tick}: {} frame {}", m.clip, p.frame);
            // Nothing holds a fighter for good.
            let stuck = p.age > 700
                && !matches!(p.state, State::Free | State::Win)
                && !p.current().links.iter().any(|l| l.slot < 3)
                && p.hp > 0;
            assert!(!stuck, "tick {tick}: fighter {i} hangs in {:?} {} at {}", p.state, m.clip, p.frame);
            if let State::Held(by) = p.state {
                assert!(a.players[by].id < 18 && by != i);
            }
        }
    }
    hits
}

#[test]
fn random_pads_break_nothing() {
    let kit = kit();
    for (seed, (mode, count)) in [(Mode::Versus, 2), (Mode::Teams, 4), (Mode::Free, 3)].into_iter().enumerate() {
        let hits = fuzz(&vec![(CLOUD, Arc::clone(&kit)); count], mode, seed as u32 + 1, 20_000);
        assert!(hits > 20, "{mode:?}: {hits}");
    }
}

#[test]
fn a_broken_move_file_is_an_error() {
    for text in ["", "x", "a 1\nr 1\n", "h 1 2\n", "a 0\nm zz Move 1 1 0 0 0 0\n", "m 1 Move 001 -4 0 0 0 0\n"] {
        assert!(Kit::parse(text).is_err(), "{text:?}");
    }
}

fn disc() -> Vec<(usize, Arc<Kit>)> {
    let Some(dir) = std::env::var_os("EHRGEIZ_MOVES") else { return vec![] };
    let read = |i: usize| std::fs::read_to_string(std::path::Path::new(&dir).join(format!("{i:02}.txt"))).unwrap();
    (0..roster::FIGHTERS.len()).map(|i| (i, Arc::new(Kit::parse(&read(i)).unwrap()))).collect()
}

#[test]
fn every_fighter_of_the_disc_can_fight() {
    let all = disc();
    for (id, kit) in &all {
        for (pad, name) in [(1, "high"), (2, "low")] {
            let mut f = Fight::new(Mode::Versus, &[(*id, Arc::clone(kit)), all[CLOUD].clone()], &[], FLOOR, 1998);
            while f.phase != Phase::Fight {
                f.tick(&[]);
            }
            (f.players[0].pos, f.players[1].pos) = (Vec2::new(-0.4, 0.), Vec2::new(0.4, 0.));
            // From behind nothing is guarded.
            f.players[1].facing = Vec2::X;
            press(&mut f, pad, 0, 90);
            assert!(f.players[1].hp < HEALTH, "fighter {id}: {name} misses");
        }
        // A beast is low, but no strike or shot may pass over it.
        for (pad, gap) in [(1, 0.8), (4, 2.5)] {
            let mut f = Fight::new(Mode::Versus, &[all[CLOUD + 1].clone(), (*id, Arc::clone(kit))], &[], FLOOR, 1998);
            while f.phase != Phase::Fight {
                f.tick(&[]);
            }
            (f.players[0].pos, f.players[1].pos) = (Vec2::new(-gap / 2., 0.), Vec2::new(gap / 2., 0.));
            f.players[1].facing = Vec2::X;
            press(&mut f, pad, 0, 150);
            assert!(f.players[1].hp < HEALTH, "fighter {id} is not hit by button {pad}");
        }
        for side in 0..4 {
            let beast = matches!(id, 0 | 5 | 12);
            assert_eq!(kit.throw(roster::THROW + 3 * side).is_none(), beast, "fighter {id}, side {side}");
        }
    }
}

#[test]
fn random_pads_break_nothing_with_the_moves_of_the_disc() {
    let all = disc();
    std::thread::scope(|scope| {
        for part in 0..if all.is_empty() { 0 } else { 6 } {
            // A pak stays on its thread.
            scope.spawn(move || {
                let all = disc();
                for seed in (part..36).step_by(6) {
                    let mode = [Mode::Versus, Mode::Teams, Mode::Free][seed % 3];
                    let count = if mode == Mode::Versus { 2 } else { 4 };
                    let four: Vec<_> = (0..count).map(|i| all[(seed + i * 5) % all.len()].clone()).collect();
                    assert!(fuzz(&four, mode, seed as u32 + 100, 8_000) > 10, "seed {seed}");
                }
            });
        }
    });
}

#[test]
fn a_round_is_announced_and_follows_the_rules_of_the_match() {
    let kit = kit();
    let rules = Rules { goal: 1, seconds: 2, hp: [100, 60, 100, 100] };
    let mut f = Fight::new(Mode::Versus, &[(2, kit.clone()), (4, kit)], &[], ground(0, false), 1).ruled(rules);
    assert_eq!([f.players[0].hp, f.players[1].hp], [100, 60]);
    assert!(f.tick(&[]).contains(&Event::Sound(roster::ANNOUNCE)));
    let events = wait(&mut f, usize::from(fight::READY), &[]);
    assert!(events.contains(&Event::Go) && events.contains(&Event::Sound(roster::BELL)));
    // Time runs out: whoever has more left wins, and one round is enough here.
    wait(&mut f, 130, &[]);
    assert_eq!(f.winner(), Some(0));
}

#[test]
fn options_are_kept_and_broken_ones_replaced() {
    let mut o = Options::load(None);
    o.change(2, -1);
    o.change(1, 1);
    assert_eq!((TIMES[o.time], o.goal), (30, 3));
    assert_eq!(Options::load(Some(o.bytes().to_vec())), o);
    for bad in [vec![], vec![9, 2, 1, 92, 1], vec![2, 0, 1, 92, 1], vec![2, 2, 9, 92, 1], vec![2, 2, 1, 0, 1]] {
        assert_eq!(Options::load(Some(bad)), Options::load(None));
    }
}

#[test]
fn a_heart_vessel_stores_what_a_full_bar_cannot() {
    assert_eq!(carry(100, 30, 0, 1), (130, 0));
    assert_eq!(carry(170, 30, 0, 1), (HEALTH, 16));
    assert_eq!(carry(100, 10, 40, 1), (150, 0));
    assert_eq!(carry(HEALTH, 60, 40, 2), (HEALTH, 2 * VESSEL));
}

#[test]
fn walls_hold_everywhere_and_let_one_slide() {
    for (i, arena) in roster::ARENAS.iter().enumerate() {
        for arcade in [false, true] {
            let g = ground(i, arcade);
            for k in 0..1600 {
                let p = g.hold(Vec2::new((k % 40) as f32 * 0.5 - 10., (k / 40) as f32 * 0.5 - 10.));
                assert!(g.hold(p).distance(p) < 1e-3, "{} {p}", arena.name);
            }
            for x in [-1.1, 1.1] {
                let p = Vec2::from(g.start) + g.right() * x;
                assert!(g.hold(p) == p, "{} starts in a wall", arena.name);
            }
        }
    }
    // The slanted wall of the computer turns a step sideways into one along it.
    let g = ground(10, false);
    let (from, to) = (g.hold(Vec2::splat(-9.)), g.hold(g.hold(Vec2::splat(-9.)) - Vec2::X * 0.1));
    assert!(to.x < from.x && to.y > from.y, "{from} {to}");
}

#[test]
fn nobody_sinks_into_one_at_the_wall() {
    let mut f = close();
    (f.players[0].pos, f.players[1].pos) = (Vec2::new(-4., 0.), Vec2::new(-3.9, 0.));
    wait(&mut f, 2, &[0, 0]);
    let gap = f.players[0].pos.distance(f.players[1].pos);
    assert!(gap > 0.65, "{gap}");
}

#[test]
fn the_camera_starts_and_stops_gently() {
    let (mut c, to) = (view::Eased::new(Vec4::ZERO, 0), Vec4::new(3., 0., 0., 4.));
    let mut last = 0.;
    for tick in 1..300 {
        let next = c.follow(to, tick);
        let step = next.at.x - c.at.x;
        assert!(step.abs() < 0.076 && (step - last).abs() < 0.019, "{tick}: {step}");
        (c, last) = (next, step);
    }
    assert!((c.at - to).length() < 0.01, "{}", c.at);
    assert_eq!(c.follow(to, 299).at, c.at);
    assert_eq!(c.follow(Vec4::ONE, 5).at, Vec4::ONE);
}

#[test]
fn an_arenas_textures_change_at_their_pace() {
    let state = |name: &str, tick| model::Change::parse(name).unwrap().state(tick, 64);
    // Half a row a tick, of 64.
    assert_eq!([0, 1, 127, 128].map(|t| state("scroll 8", t)), [0, 8, 1016, 0]);
    assert_eq!([0, 30, 60, 61].map(|t| state("ramp 60", t)), [32, 16, 0, 32]);
    assert_eq!([0, 85, 86].map(|t| state("ramp 1109", t)), [0, 32, 0]);
    assert_eq!([0, 66, 132].map(|t| state("pulse 2178", t)), [32, 16, 32]);
    assert_eq!(state("blink 20", 20), state("blink 20", 39));
    assert!(["scroll", "scroll 0", "fade 3"].iter().all(|n| model::Change::parse(n).is_err()));
}

#[test]
fn the_scenery_passes_without_gaps() {
    for arena in &roster::ARENAS {
        for &(first, last, how) in arena.moves {
            let roster::Motion::Pass(way, middle) = how else { continue };
            let (way, middle, count) = (Vec3::from(way), Vec3::from(middle), u32::from(last - first) + 1);
            let links: Vec<_> = (0..count)
                .map(|i| model::Drive::new(vec![how], Vec3::ZERO, [way * i as f32 / count as f32].into_iter()))
                .collect();
            for tick in 0..600 {
                let place = |d: &model::Drive| {
                    let at = d.at(tick, 1.).transform_point3(d.middle);
                    (at - middle).dot(way) / way.length_squared()
                };
                let mut at: Vec<f32> = links.iter().map(place).collect();
                at.sort_by(f32::total_cmp);
                assert!(at[0] > -0.501 && at[at.len() - 1] < 0.501, "{} {tick}: {at:?}", arena.name);
                assert!(at.windows(2).all(|w| (w[1] - w[0] - 1. / count as f32).abs() < 1e-3), "{at:?}");
            }
        }
    }
}

#[test]
fn soles_stand_on_the_floor() {
    let sole = 0.06;
    assert_eq!(model::lift(0., sole), 0.);
    assert_eq!(model::lift(sole, sole), sole);
    // The toe of a kick does not raise the other foot, a body far below comes up.
    assert_eq!(model::lift(0.2, sole), sole);
    assert!((model::lift(1.2, sole) - 0.95).abs() < 1e-5);
}

#[test]
fn a_runner_never_runs_on_the_spot() {
    const WAYS: [u16; 8] = [RIGHT, RIGHT | UP, UP, LEFT | UP, LEFT, LEFT | DOWN, DOWN, RIGHT | DOWN];
    let field = Ground { yaw: 180., ..roster::plain([-60., -60., 60., 60.]) };
    for (id, kit) in disc().into_iter().chain([(CLOUD, kit())]) {
        for (from, to, ticks) in (0..64).flat_map(|k| [6, 40, 70].map(|t| (k / 8, k % 8, t))) {
            let mut f = Fight::new(Mode::Versus, &vec![(id, Arc::clone(&kit)); 2], &[], field, 1);
            wait(&mut f, 300, &[]);
            (f.players[0].pos, f.players[1].pos) = (Vec2::ZERO, Vec2::splat(50.));
            wait(&mut f, ticks, &[WAYS[from]]);
            // Time to finish the first strides and to turn round.
            wait(&mut f, 75, &[WAYS[to]]);
            let start = f.players[0].pos;
            wait(&mut f, 60, &[WAYS[to]]);
            let way = f.right.rotate(Vec2::from_angle(to as f32 * -std::f32::consts::FRAC_PI_4));
            let far = (f.players[0].pos - start).dot(way);
            assert!(far > 5., "{id} from {from} to {to} after {ticks}: {far} m");
        }
    }
}

#[test]
fn the_weapon_is_in_hand_from_the_charge_to_the_shot() {
    let mut f = close();
    let armed = |f: &mut Fight, ticks: usize, pad: u16| {
        wait(f, ticks, &[pad]);
        f.players[0].armed
    };
    assert!(!armed(&mut f, 5, 4));
    assert!(armed(&mut f, 30, 4), "drawn while it charges");
    assert!(armed(&mut f, 10, 0), "still there when it fires");
    assert!(!armed(&mut f, 40, 0), "put away after");
    // A hit takes it away.
    let mut f = close();
    assert!(armed(&mut f, 30, 4));
    f.tick(&[4, 1]);
    assert!(!armed(&mut f, 14, 4));
}

#[test]
fn a_held_special_waits_and_always_comes_out() {
    let fighters = disc().into_iter().filter(|(id, _)| roster::ORDER.contains(id));
    for (id, kit) in fighters.chain([(CLOUD, kit())]) {
        for hold in [3, 30, 60, 85, 130] {
            let mut f = Fight::new(Mode::Versus, &vec![(id, Arc::clone(&kit)); 2], &[], FLOOR, 1);
            wait(&mut f, 300, &[]);
            let charge = f.players[0].kit.actions[roster::CHARGE];
            let mut after = charge;
            for tick in 0..240 {
                f.tick(&[if tick < hold { 4 } else { 0 }]);
                if after == charge {
                    after = f.players[0].motion;
                }
            }
            let idle = [roster::IDLE, roster::STANCE].map(|a| kit.actions[a]);
            assert!(!idle.contains(&after), "{id} held for {hold} ticks does nothing");
        }
    }
}

#[test]
fn the_head_follows_the_opponent_until_it_is_behind() {
    let mut f = close();
    let look = |f: &mut Fight, at: Vec2| {
        for _ in 0..60 {
            let p = &f.players[0];
            f.players[1].pos = p.pos + p.facing * at.x - p.facing.perp() * at.y;
            f.tick(&[]);
        }
        f.players[0].look
    };
    assert!(look(&mut f, Vec2::new(3., 0.)).x.abs() < 0.01);
    assert!((look(&mut f, Vec2::new(2., 2.)).x - 0.785).abs() < 0.02, "to the left");
    assert!((look(&mut f, Vec2::new(2., -2.)).x + 0.785).abs() < 0.02, "to the right");
    assert_eq!(look(&mut f, Vec2::new(-3., 1.)), Vec2::ZERO);
}

#[test]
fn an_arcade_victory_ends_out_of_the_arena() {
    for (arena, show) in show::SHOWS.iter().enumerate() {
        let mut f = close();
        (f.show, f.wins[0], f.phase) = (Some(arena), f.rules.goal, Phase::Over(show::WAIT - 1));
        f.players[1].hp = 0;
        f.tick(&[]);
        let mut last: Option<Vec3> = None;
        for tick in 0..show.end {
            assert_eq!(f.showing().map(|s| s.1), Some(tick));
            f.tick(&[]);
            let p = &f.players[0];
            assert!(p.frame <= p.current().frames || p.state == State::Win);
            let at = Vec3::new(p.pos.x, p.height, p.pos.y);
            assert!(last.is_none_or(|l| l.distance(at) < 0.4), "{arena}: a leap at {tick}");
            last = Some(at);
            let [eye, aim] = show.camera(tick);
            assert!(eye.distance(aim) > 1.5 && eye.y > -5., "{arena}: the camera at {tick}: {eye} {aim}");
        }
    }
}
