//! A clumsy flipper bot plays every room, to prove that each door, star and
//! boss can actually be reached with the real physics.
use std::sync::atomic::{AtomicUsize, Ordering::Relaxed};
use tiltbound::game::*;
use tiltbound::math::*;
use tiltbound::rooms::*;
use tiltbound::sim::*;

/// Flips when a falling ball is over a flipper, with sloppy random timing so
/// shots leave at many angles.
struct Bot {
    rng: Rng,
    line: f32,
    hold: [i32; 2],
}
impl Bot {
    fn new(seed: u32) -> Bot {
        Bot { rng: Rng::new(seed ^ 0xB07), line: 150.0, hold: [0; 2] }
    }
    fn act(&mut self, s: &Sim) -> [bool; 2] {
        for b in &s.balls {
            let side = (b.p.x > 100.0) as usize;
            let reach = b.p.x > 60.0 && b.p.x < 140.0;
            if self.hold[side] <= -6 && reach && b.v.y > -5.0 && b.p.y > self.line && b.p.y < 168.0 {
                self.hold[side] = 10;
                self.line = self.rng.range(140.0, 158.0);
            }
        }
        for h in &mut self.hold {
            *h -= 1;
        }
        [self.hold[0] > 0, self.hold[1] > 0]
    }
}

fn ctx() -> Ctx {
    Ctx { stars: 35, all_keys: true, blue_ready: true, ..Default::default() }
}

/// Plays `mins` of simulated time, restarting the room on every exit or drain.
fn play(id: usize, mins: u32) -> (Vec<Event>, usize, f32) {
    let mut events = vec![];
    let mut bot = Bot::new(id as u32 + 1);
    let mut visits = 0;
    let mut frames = 0;
    let mut seed = 1;
    while frames < mins * 3600 {
        visits += 1;
        seed += 1;
        let mut s = Sim::new(room(id), ctx(), Entry::Below, seed);
        loop {
            let [l, r] = bot.act(&s);
            let ev = s.tick(l, r, false);
            frames += 1;
            for b in &s.balls {
                assert!(b.p.x.is_finite() && b.p.y.is_finite(), "room {id}: ball position broke");
                assert!((-6.0..206.0).contains(&b.p.x) && b.p.y > -6.0, "room {id}: ball escaped to {:?}", b.p);
            }
            let over = ev.iter().any(|e| {
                matches!(e, Event::Enter(_) | Event::Drain | Event::MiniWin | Event::MiniLose)
            });
            events.extend(ev.into_iter().filter(|e| !matches!(e, Event::Sfx(_))));
            if over || frames >= mins * 3600 {
                break;
            }
        }
    }
    (events, visits, frames as f32 / 60.0 / visits as f32)
}
fn count(ev: &[Event], want: Event) -> usize {
    ev.iter().filter(|e| **e == want).count()
}

/// Plays several rooms at once, on at most half the machine's cores.
fn play_all(ids: &[usize], mins: u32) -> Vec<(usize, Vec<Event>, usize, f32)> {
    let cores = std::thread::available_parallelism().map_or(2, |n| n.get());
    let next = AtomicUsize::new(0);
    let done = std::sync::Mutex::new(vec![]);
    std::thread::scope(|scope| {
        for _ in 0..(cores / 2).max(1) {
            scope.spawn(|| loop {
                let i = next.fetch_add(1, Relaxed);
                let Some(&id) = ids.get(i) else { break };
                let (ev, visits, avg) = play(id, mins);
                done.lock().unwrap().push((id, ev, visits, avg));
            });
        }
    });
    let mut out = done.into_inner().unwrap();
    assert_eq!(out.len(), ids.len(), "a room panicked");
    out.sort_by_key(|r| r.0);
    out
}

fn check(ids: &[usize], mins: u32) {
    let mut bad = vec![];
    for (id, ev, visits, avg) in play_all(ids, mins) {
        let r = room(id);
        let mut line = format!("{id:2} {:24} visits {visits:4} avg {avg:5.1}s", r.name);
        let mut need = |label: String, want: Event, min: usize| {
            let n = count(&ev, want);
            line += &format!(" | {label} {n}");
            if n < min {
                bad.push(format!("{}: {label} only {n}x", r.name));
            }
        };
        for d in &r.doors {
            need(format!("->{} {:?}", d.to, d.cond), Event::Enter(d.to), 3);
        }
        if r.star.is_some() {
            need("star".into(), Event::Star, 5);
        }
        if r.blue.is_some() {
            need("blue".into(), Event::Blue, 5);
        }
        if r.boss.is_some() {
            need("boss".into(), Event::BossDown, 3);
        }
        println!("{line}");
    }
    assert!(bad.is_empty(), "unreachable content:\n{}", bad.join("\n"));
}

#[test]
fn every_door_star_and_boss_is_reachable() {
    check(&(0..FINAL).collect::<Vec<_>>(), 90);
}

/// The last boss is the hardest room, so the clumsy bot gets longer.
#[test]
fn final_boss_can_be_beaten() {
    check(&[FINAL], 240);
}

#[test]
fn minigames_can_be_won_and_lost() {
    let mut bad = vec![];
    for (id, ev, _, _) in play_all(&(FIRST_MINI..ROOMS).collect::<Vec<_>>(), 90) {
        let (w, l) = (count(&ev, Event::MiniWin), count(&ev, Event::MiniLose));
        println!("{id} {:20} won {w} lost {l}", room(id).name);
        if w < 2 || l < 1 {
            bad.push(id);
        }
    }
    assert!(bad.is_empty(), "minigames unbalanced: {bad:?}");
}

/// Stars held when starting each world, then the finale: five of the six in
/// every world, which is what the last gate asks for.
const HELD: [u32; 6] = [0, 5, 10, 15, 20, 25];

/// A player who can aim, imperfectly: when a ball reaches a flipper it tries
/// several timings on a copy of the room and usually picks the best one.
struct Aimer {
    rng: Rng,
    wait: i32,
    hold: i32,
    side: u32,
}
impl Aimer {
    fn act(&mut self, g: &Game, w: usize) -> u32 {
        self.wait -= 1;
        if self.wait < 0 {
            self.hold -= 1;
        }
        // Six idle frames between shots let the flipper drop again.
        if self.hold < -6 {
            let ready = |b: &&Ball| b.v.y > -5.0 && (138.0..166.0).contains(&b.p.y) && (62.0..138.0).contains(&b.p.x);
            let Some(b) = g.sim.balls.iter().find(ready) else { return 0 };
            self.side = if b.p.x < 100.0 { LEFT } else { RIGHT };
            self.wait = if self.rng.unit() < 0.3 {
                self.rng.range(0.0, 12.0) as i32
            } else {
                (0..12).max_by_key(|&d| self.score(g, w, d)).unwrap()
            };
            self.hold = 10;
        }
        if self.wait < 0 && self.hold > 0 {
            self.side
        } else {
            0
        }
    }
    /// How well a flip after `delay` frames turns out over the next two seconds.
    fn score(&self, g: &Game, w: usize, delay: i32) -> i32 {
        let mut s = g.sim.clone();
        let worth = |s: &Sim| {
            let hits = s.switches.iter().filter(|&&x| x).count() + s.crates.iter().filter(|&&x| !x).count();
            let foes: i32 = s.foes.iter().map(|f| f.hp.max(0)).sum();
            hits as i32 * 8 - foes * 8 - s.boss.as_ref().map_or(0, |b| b.hp * 30)
        };
        let start = worth(&s);
        for f in 0..120 {
            let up = f > delay && f <= delay + 10;
            for e in s.tick(up && self.side == LEFT, up && self.side == RIGHT, false) {
                let gain = worth(&s) - start;
                match e {
                    Event::Star => return gain + 100,
                    Event::BossDown => return gain + 300,
                    Event::Drain => return gain - 60,
                    Event::Enter(to) => {
                        let onward = match to {
                            HUB2 => w >= 2,
                            32 | FINAL => w == 5,
                            _ => world_of(to) == Some(w),
                        };
                        // Prefer to leave with this room's star in hand.
                        let star = star_bit(g.room).is_some() && !g.save.has_star(g.room);
                        return gain + if !onward { -60 } else if star { 5 } else { 80 };
                    }
                    _ => {}
                }
            }
        }
        worth(&s) - start
    }
}

/// Plays one leg of the real game through button presses alone: falling,
/// climbing, shopping and gates included. Leg `w` starts with only what the
/// legs before it guarantee, and must earn what the next leg starts with, so
/// all six together prove a new game can be finished. Returns bot-hours.
fn leg(w: usize, max_hours: u32) -> Option<f32> {
    let start = Save { stars: (1 << HELD[w]) - 1, keys: (1 << w) - 1, ..Save::default() };
    let mut g = Game::new(start, w as u32 + 1);
    let mut bot = Aimer { rng: Rng::new(w as u32 + 1), wait: 0, hold: 0, side: LEFT };
    for frame in 1..max_hours * 216_000 {
        let pulse = frame % 2 == 0;
        let lost = match g.room {
            HUB | HUB2 => false,
            id if id >= FINAL - 1 => w < 5,
            id => world_of(id) != Some(w),
        };
        let keys = match g.mode {
            // In the wrong world: quit from the map and continue at the plaza.
            Mode::Play if lost => pulse as u32 * START,
            Mode::Pause => [DOWN, 0, ACT, 0][frame as usize % 4],
            Mode::Play => {
                let boss = g.sim.boss.is_some() && g.sim.time > 1.0;
                bot.act(&g, w) | ((boss && pulse) as u32 * ACT)
            }
            // Buy the first thing it can afford.
            Mode::Shop if g.save.item.is_none() && g.save.coins >= 10 => pulse as u32 * ACT,
            Mode::Shop | Mode::Arcade => pulse as u32 * START,
            _ => pulse as u32 * ACT,
        };
        g.tick(keys);
        g.sfx.clear();
        let done = match HELD.get(w + 1) {
            Some(&next) => g.save.has_key(w) && g.save.star_count() >= next,
            None => g.save.finished,
        };
        // A room nobody can leave would show up as one endless visit.
        assert!(g.sim.time < 1800.0, "leg {w}: stuck in {} at {:?}", g.sim.room.name, g.sim.balls[0]);
        if done {
            return Some(frame as f32 / 216_000.0);
        }
    }
    None
}

#[test]
fn a_new_game_can_be_finished() {
    let cores = std::thread::available_parallelism().map_or(2, |n| n.get());
    let next = AtomicUsize::new(0);
    let stuck = std::sync::Mutex::new(vec![]);
    std::thread::scope(|scope| {
        for _ in 0..(cores / 2).max(1) {
            scope.spawn(|| loop {
                let w = next.fetch_add(1, Relaxed);
                if w >= HELD.len() {
                    break;
                }
                match leg(w, 20) {
                    Some(h) => println!("leg {w}: {h:.1} bot-hours"),
                    None => stuck.lock().unwrap().push(w),
                }
            });
        }
    });
    assert_eq!(stuck.into_inner().unwrap(), Vec::<usize>::new(), "legs that could not be finished");
}
