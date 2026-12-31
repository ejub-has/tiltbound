//! A clumsy flipper bot plays every room, to prove that each door, star and
//! boss can actually be reached with the real physics.
use std::sync::atomic::{AtomicBool, Ordering::Relaxed};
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
    let next = std::sync::atomic::AtomicUsize::new(0);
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

/// Plays the real game loop from a new save through button presses alone:
/// falling, climbing, shopping and gates included. Returns hours played.
/// Gives up early once `won` says another run has finished.
fn campaign(seed: u32, max_hours: u32, won: &AtomicBool) -> (Save, f32) {
    let mut g = Game::new(Save::default(), seed);
    let mut bot = Bot::new(seed);
    let limit = max_hours * 216_000;
    let mut frames = 0;
    while frames < limit && !g.save.finished && !won.load(Relaxed) {
        frames += 1;
        let pulse = frames % 2 == 0;
        let keys = match g.mode {
            Mode::Play => {
                let [l, r] = bot.act(&g.sim);
                let boss = g.sim.boss.is_some() && g.sim.time > 1.0;
                (l as u32 * LEFT) | (r as u32 * RIGHT) | ((boss && pulse) as u32 * ACT)
            }
            // Buy the first thing it can afford, play arcade games when able.
            Mode::Shop if g.save.item.is_none() && g.save.coins >= 10 => pulse as u32 * ACT,
            Mode::Arcade if g.save.blue >= 3 => pulse as u32 * ACT,
            Mode::Shop | Mode::Arcade => pulse as u32 * START,
            _ => pulse as u32 * ACT,
        };
        g.tick(keys);
        g.sfx.clear();
    }
    (g.save, frames as f32 / 216_000.0)
}

/// Several bots start new games side by side; one reaching the end is proof
/// enough, and stops the rest.
#[test]
fn a_new_game_can_be_finished() {
    let cores = std::thread::available_parallelism().map_or(2, |n| n.get());
    let won = AtomicBool::new(false);
    std::thread::scope(|scope| {
        for seed in 1..=(cores / 2).max(2) as u32 {
            let won = &won;
            scope.spawn(move || {
                let (save, hours) = campaign(seed, 400, won);
                if save.finished {
                    won.store(true, Relaxed);
                    println!("seed {seed}: finished in {hours:.1} bot-hours with {} stars", save.star_count());
                }
            });
        }
    });
    assert!(won.into_inner());
}
