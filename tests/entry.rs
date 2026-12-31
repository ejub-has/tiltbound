//! Entering a room must leave the player time to react.
use tiltbound::rooms::*;
use tiltbound::sim::*;

struct Arrival {
    secs: f32,
    speed: f32,
}

/// Lets a ball enter with no buttons pressed until it reaches a flipper or is
/// lost. `Err` means it left the room before the player could touch it.
fn arrive(id: usize, entry: Entry, seed: u32) -> Result<Arrival, Event> {
    let ctx = Ctx { stars: 35, all_keys: true, blue_ready: true, tent_here: true, ..Default::default() };
    let mut s = Sim::new(room(id), ctx, entry, seed);
    for f in 1..60 * 60 {
        let speed = s.balls[0].v.len();
        let ev = s.tick(false, false, false);
        if let Some(e) = ev.into_iter().find(|e| matches!(e, Event::Enter(_) | Event::Drain | Event::Tent)) {
            return Err(e);
        }
        let near = s.balls.first().is_none_or(|b| {
            b.p.y > 140.0 && b.v.y > 0.0 && (60.0..140.0).contains(&b.p.x)
        });
        if near {
            return Ok(Arrival { secs: f as f32 / 60.0, speed });
        }
    }
    panic!("room {id} {entry:?} seed {seed}: ball never came down, now at {:?}", s.balls[0].p);
}

#[test]
fn entries_leave_time_to_react() {
    let (mut n, mut lost, mut quick, mut fast) = (0, 0, 0, 0);
    let (mut secs, mut speed) = (0.0, 0.0);
    for id in 0..FIRST_MINI {
        let doors = room(id).doors.into_iter().map(|d| Entry::FromDoor(d.to));
        for entry in std::iter::once(Entry::Below).chain(doors) {
            for seed in 1..=40 {
                n += 1;
                match arrive(id, entry, seed) {
                    Ok(a) => {
                        secs += a.secs;
                        speed += a.speed;
                        quick += (a.secs < 1.2) as u32;
                        fast += (a.speed > 170.0) as u32;
                    }
                    Err(_) => lost += 1,
                }
            }
        }
    }
    let ok = (n - lost) as f32;
    println!(
        "{n} entries: {lost} left untouched, {quick} under 1.2 s, {fast} over 170 u/s, mean {:.2} s at {:.0} u/s",
        secs / ok,
        speed / ok
    );
    assert_eq!((lost, quick, fast), (0, 0, 0));
}
