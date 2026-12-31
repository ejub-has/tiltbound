//! One room in motion: ball physics, flippers, foes, bosses and triggers.
//!
//! The simulation knows nothing about saves or menus. `Sim::tick` advances one
//! 60 Hz frame and returns `Event`s for the game layer to act on, which is also
//! what lets the tests play thousands of rooms without a browser.
use crate::math::*;
use crate::rooms::*;

pub const SUBSTEPS: usize = 8;
pub const TICK: f32 = 1.0 / 60.0;
pub const DT: f32 = TICK / SUBSTEPS as f32;

pub const BALL_R: f32 = 4.5;
pub const WALL_R: f32 = 2.5;
pub const BUMP_R: f32 = 8.0;
pub const FOE_R: f32 = 6.0;
pub const CRATE_R: f32 = 6.0;
pub const TARGET_R: f32 = 4.0;
pub const TENT_R: f32 = 9.0;
pub const HOLE_R: f32 = 7.0;
pub const FLIP_LEN: f32 = 29.0;
pub const FLIP_R0: f32 = 4.6;
pub const FLIP_R1: f32 = 3.0;
const FLIP_REST: f32 = 0.47;
const FLIP_UP: f32 = -0.52;
const FLIP_SPEED: f32 = 21.0;
const MAX_SPEED: f32 = 520.0;
const DRAIN_Y: f32 = 184.0;
/// Until a flipper touches it, an entering ball falls gently and is capped.
const SERVE_PULL: f32 = 0.6;
const SERVE_SPEED: f32 = 160.0;
/// Pause before an entering ball moves, so the eye can find it.
const SERVE_HOLD: f32 = 0.5;

#[derive(Clone, Copy, PartialEq, Debug)]
pub enum Sfx {
    Flip,
    Bump,
    Wall,
    Coin,
    Blue,
    Star,
    Switch,
    Hit,
    Break,
    Open,
    Warp,
    Drain,
    Boss,
    Win,
    Select,
    Deny,
    Item,
    Tilt,
}

#[derive(Clone, Copy, PartialEq, Debug)]
pub enum Event {
    Sfx(Sfx),
    Coin,
    Blue,
    Star,
    Enter(usize),
    Drain,
    /// An unplayed ball was served again instead of draining.
    Saved,
    Tent,
    BossDown,
    MiniWin,
    MiniLose,
}

#[derive(Clone, Copy, PartialEq, Debug)]
pub enum Item {
    Grow,
    Shrink,
    Multi,
    Shock,
    Guard,
}
pub const ITEMS: [Item; 5] = [Item::Shrink, Item::Grow, Item::Guard, Item::Multi, Item::Shock];
impl Item {
    pub fn name(self) -> &'static str {
        match self {
            Item::Grow => "MEGA BALL",
            Item::Shrink => "MINI BALL",
            Item::Multi => "MULTIBALL",
            Item::Shock => "SHOCKWAVE",
            Item::Guard => "DRAIN GUARD",
        }
    }
    pub fn blurb(self) -> &'static str {
        match self {
            Item::Grow => "BIG, HEAVY, DOUBLE DAMAGE",
            Item::Shrink => "SLIPS THROUGH TIGHT GAPS",
            Item::Multi => "TWO EXTRA BALLS",
            Item::Shock => "CLEARS FOES, HURTS BOSSES",
            Item::Guard => "BLOCKS THE DRAIN A WHILE",
        }
    }
    pub fn price(self) -> u32 {
        match self {
            Item::Shrink => 10,
            Item::Grow => 15,
            Item::Guard => 20,
            Item::Multi => 25,
            Item::Shock => 30,
        }
    }
}

#[derive(Clone, Debug)]
pub struct Ball {
    pub p: V2,
    pub v: V2,
    /// Spin about the vertical axis, fed by glancing contacts.
    pub w: f32,
    pub r: f32,
    /// Orientation, only used to draw the rolling pattern.
    pub rot: [V3; 3],
    /// Time left inside a chute, and which one.
    pub tube: f32,
    pub tube_id: usize,
    /// Ignores doors, tents and chutes while positive.
    pub cool: f32,
    /// True from entering a room until the first flipper contact. Doors and the
    /// tent ignore a serving ball, so it never leaves before you can play it.
    pub serving: bool,
    hold: f32,
    still: f32,
}
impl Ball {
    pub fn new(p: V2, vel: V2) -> Ball {
        Ball {
            p,
            v: vel,
            w: 0.0,
            r: BALL_R,
            rot: [v3(1.0, 0.0, 0.0), v3(0.0, 1.0, 0.0), v3(0.0, 0.0, 1.0)],
            tube: 0.0,
            tube_id: 0,
            cool: 0.5,
            serving: true,
            hold: SERVE_HOLD,
            still: 0.0,
        }
    }
}

#[derive(Clone)]
pub struct Flipper {
    pub pivot: V2,
    /// +1 for the left flipper (points right), -1 for the right one.
    pub side: f32,
    pub ang: f32,
    vel: f32,
    pub held: bool,
    pub stun: f32,
}
impl Flipper {
    fn new(side: f32) -> Flipper {
        let x = if side > 0.0 { PIVOT_X } else { 200.0 - PIVOT_X };
        Flipper { pivot: v(x, PIVOT_Y), side, ang: FLIP_REST, vel: 0.0, held: false, stun: 0.0 }
    }
    pub fn tip(&self) -> V2 {
        self.pivot + v(self.ang.cos() * self.side, self.ang.sin()) * FLIP_LEN
    }
    fn step(&mut self) {
        self.stun = (self.stun - DT).max(0.0);
        let up = self.held && self.stun <= 0.0;
        let (goal, speed) = if up { (FLIP_UP, -FLIP_SPEED) } else { (FLIP_REST, FLIP_SPEED * 0.6) };
        // A short ramp makes late contact weaker than contact mid-swing.
        self.vel = mix(self.vel, speed, 0.12);
        self.ang += self.vel * DT;
        if self.ang <= FLIP_UP && self.vel < 0.0 || self.ang >= FLIP_REST && self.vel > 0.0 {
            self.ang = goal;
            self.vel = 0.0;
        }
    }
}

#[derive(Clone)]
pub struct Foe {
    pub p: V2,
    pub a: V2,
    pub b: V2,
    pub t: f32,
    pub hp: i32,
    pub hurt: f32,
    /// Counts down to a respawn in the foe minigame.
    pub gone: f32,
}

#[derive(Clone)]
pub struct Shot {
    pub p: V2,
    pub v: V2,
}
#[derive(Clone)]
pub struct Boss {
    pub kind: usize,
    pub hp: i32,
    pub max: i32,
    pub p: V2,
    pub t: f32,
    pub hurt: f32,
    pub hidden: bool,
    /// Seconds until each shield shard regrows; 0 means it is up.
    pub shards: Vec<f32>,
    pub arms: bool,
    pub arm_ang: f32,
    pub shots: Vec<Shot>,
    shot_t: f32,
    /// Signed pull (+) or push (-) on balls.
    pub pulse: f32,
    pub dead: f32,
}
pub const BOSS_NAMES: [&str; 6] =
    ["BRAMBLEHOG", "KHEPRUM", "FROSTMAW", "INKERTON", "TICKTOCK", "THE TILT KING"];
const BOSS_HP: [i32; 6] = [4, 5, 5, 6, 7, 9];
pub const SHARD_ORBIT: f32 = 25.0;
pub const ARM_LEN: f32 = 32.0;

impl Boss {
    fn new(kind: usize) -> Boss {
        let shards = match kind {
            2 => 3,
            5 => 3,
            _ => 0,
        };
        Boss {
            kind,
            hp: BOSS_HP[kind],
            max: BOSS_HP[kind],
            p: v(100.0, 46.0),
            t: 0.0,
            hurt: 0.0,
            hidden: false,
            shards: vec![0.0; shards],
            arms: kind == 4,
            arm_ang: 0.0,
            shots: vec![],
            shot_t: 3.0,
            pulse: 0.0,
            dead: 0.0,
        }
    }
    pub fn radius(&self) -> f32 {
        if self.kind == 5 {
            15.0
        } else {
            13.0
        }
    }
    /// The final boss changes pattern as it loses health.
    pub fn phase(&self) -> usize {
        match (self.kind, self.hp) {
            (5, 7..) => 0,
            (5, 4..=6) => 1,
            (5, _) => 2,
            _ => 0,
        }
    }
    pub fn shard_pos(&self, i: usize) -> V2 {
        let a = self.t * 1.3 + i as f32 * std::f32::consts::TAU / self.shards.len() as f32;
        self.p + v(a.cos(), a.sin()) * SHARD_ORBIT
    }
    fn burrow(&mut self) {
        const CYCLE: f32 = 3.4;
        let spots = [v(52.0, 44.0), v(148.0, 44.0), v(100.0, 30.0), v(100.0, 66.0)];
        let n = (self.t / CYCLE) as usize;
        self.p = spots[(n * 3 + 1) % spots.len()];
        self.hidden = self.t % CYCLE < 0.8;
    }
    fn step(&mut self, rng: &mut Rng, out: &mut Vec<Event>) {
        self.t += DT;
        self.hurt = (self.hurt - DT).max(0.0);
        let t = self.t;
        self.pulse = 0.0;
        let mut fires = 0.0;
        match (self.kind, self.phase()) {
            (0, _) => self.p = v(100.0 + 55.0 * (t * 0.8).sin(), 45.0 + 6.0 * (t * 2.0).sin()),
            (1, _) => self.burrow(),
            (2, _) => {
                self.p = v(100.0 + 30.0 * (t * 0.5).sin(), 50.0);
                fires = 5.0;
            }
            (3, _) => {
                self.p = v(100.0 + 50.0 * (t * 0.7).sin(), 50.0 + 16.0 * (t * 1.4).sin());
                let c = t % 10.0;
                self.pulse = if (3.0..4.5).contains(&c) {
                    130.0
                } else if (8.0..9.5).contains(&c) {
                    -130.0
                } else {
                    0.0
                };
            }
            (4, _) => {
                self.p = v(100.0, 50.0);
                self.arm_ang += DT * self.arm_speed();
                fires = 4.5;
            }
            (_, 0) => self.p = v(100.0 + 35.0 * (t * 0.6).sin(), 48.0),
            (_, 1) => {
                self.shards.clear();
                self.burrow();
                fires = 3.5;
            }
            _ => {
                self.hidden = false;
                self.arms = true;
                self.p = v(100.0 + 25.0 * (t * 0.7).sin(), 50.0);
                self.arm_ang += DT * self.arm_speed();
                fires = 3.2;
            }
        }
        for s in &mut self.shards {
            *s = (*s - DT).max(0.0);
        }
        if fires > 0.0 && !self.hidden {
            self.shot_t -= DT;
            if self.shot_t <= 0.0 {
                self.shot_t = fires;
                let x = if rng.unit() < 0.5 { 78.0 } else { 122.0 };
                let d = (v(x, 154.0) - self.p).norm();
                self.shots.push(Shot { p: self.p + d * 16.0, v: d * 62.0 });
                out.push(Event::Sfx(Sfx::Boss));
            }
        }
        for s in &mut self.shots {
            s.p += s.v * DT;
        }
    }
    fn arm_speed(&self) -> f32 {
        if self.t % 12.0 < 6.0 {
            1.8
        } else {
            -1.8
        }
    }
}

/// A short-lived visual particle.
#[derive(Clone)]
pub struct Spark {
    pub p: V3,
    pub v: V3,
    pub life: f32,
    pub col: [f32; 3],
}

/// What the room needs to know about the player's progress.
#[derive(Clone, Copy, Default)]
pub struct Ctx {
    pub stars: u32,
    pub all_keys: bool,
    pub star_taken: bool,
    /// Time Attack ignores star gates.
    pub race: bool,
    pub blue_ready: bool,
    pub tent_here: bool,
}
#[derive(Clone, Copy, PartialEq, Debug)]
pub enum Entry {
    /// Shot up through the drain from the room below.
    Below,
    /// Dropped back out of the door that leads to this room.
    FromDoor(usize),
}

#[derive(Clone)]
pub struct Sim {
    pub room: Room,
    pub ctx: Ctx,
    pub balls: Vec<Ball>,
    pub flippers: [Flipper; 2],
    pub foes: Vec<Foe>,
    pub switches: Vec<bool>,
    pub crates: Vec<bool>,
    pub coins: Vec<bool>,
    pub blue: bool,
    pub star: bool,
    pub boss: Option<Boss>,
    pub rotors: Vec<f32>,
    pub bump_flash: Vec<f32>,
    pub kick_flash: Vec<f32>,
    pub sparks: Vec<Spark>,
    /// Grow or Shrink with seconds left.
    pub power: Option<(Item, f32)>,
    pub guard: f32,
    pub shock: f32,
    pub time: f32,
    pub mini_left: f32,
    pub mini_score: u32,
    pub tilt: f32,
    nudges: f32,
    done: bool,
    /// One free serve per visit if the ball drains before you touch it.
    ball_save: bool,
    door_was_open: Vec<bool>,
    solid: Vec<(V2, V2)>,
    phys: Phys,
    pub rng: Rng,
}

/// Resolves a ball against a round-ended shape whose nearest core point is `q`.
/// Returns the closing speed, or `None` when they do not touch.
fn contact(b: &mut Ball, q: V2, rad: f32, surf: V2, bounce: f32, grip: f32) -> Option<f32> {
    let d = b.p - q;
    let reach = b.r + rad;
    if d.dot(d) >= reach * reach {
        return None;
    }
    let n = d.norm();
    b.p = q + n * reach;
    let rel = b.v - surf;
    let vn = rel.dot(n);
    if vn >= 0.0 {
        return Some(0.0);
    }
    let e = if vn > -14.0 { 0.0 } else { bounce };
    let jn = -(1.0 + e) * vn;
    b.v += n * jn;
    // Coulomb friction couples sliding into spin (solid sphere, I = 2/5 r^2).
    let t = n.perp();
    let slip = rel.dot(t) - b.w * b.r;
    let jt = (-slip / 3.5).clamp(-grip * jn, grip * jn);
    b.v += t * jt;
    b.w -= 2.5 * jt / b.r;
    Some(-vn)
}

pub fn boundary() -> Vec<(V2, V2)> {
    let c = CORNER;
    vec![
        (v(0.0, FUNNEL_Y), v(0.0, c)),
        (v(0.0, c), v(c, 0.0)),
        (v(c, 0.0), v(200.0 - c, 0.0)),
        (v(200.0 - c, 0.0), v(200.0, c)),
        (v(200.0, c), v(200.0, FUNNEL_Y)),
        (v(0.0, FUNNEL_Y), v(PIVOT_X - 2.0, PIVOT_Y - 1.5)),
        (v(200.0, FUNNEL_Y), v(202.0 - PIVOT_X, PIVOT_Y - 1.5)),
        // Drain walls keep a lost ball falling straight down.
        (v(PIVOT_X - 2.0, PIVOT_Y), v(PIVOT_X + 6.0, 200.0)),
        (v(202.0 - PIVOT_X, PIVOT_Y), v(194.0 - PIVOT_X, 200.0)),
    ]
}

impl Sim {
    pub fn new(room: Room, ctx: Ctx, entry: Entry, seed: u32) -> Sim {
        let foes = room
            .foes
            .iter()
            .map(|f| Foe { p: f.a, a: f.a, b: f.b, t: 0.0, hp: f.hp, hurt: 0.0, gone: 0.0 })
            .collect();
        let mut s = Sim {
            foes,
            switches: vec![false; room.switches.len()],
            crates: vec![true; room.crates.len()],
            coins: vec![true; room.coins.len()],
            blue: room.blue.is_some() && ctx.blue_ready,
            star: room.star.is_some() && !ctx.star_taken,
            boss: room.boss.map(Boss::new),
            rotors: vec![0.0; room.rotors.len()],
            bump_flash: vec![0.0; room.bumpers.len()],
            kick_flash: vec![0.0; room.walls.len()],
            mini_left: room.mini.map_or(0.0, |m| m.secs),
            door_was_open: vec![],
            phys: phys(room.theme),
            room,
            ctx,
            balls: vec![],
            flippers: [Flipper::new(1.0), Flipper::new(-1.0)],
            sparks: vec![],
            power: None,
            guard: 0.0,
            shock: 0.0,
            time: 0.0,
            mini_score: 0,
            tilt: 0.0,
            nudges: 0.0,
            done: false,
            ball_save: true,
            solid: boundary(),
            rng: Rng::new(seed),
        };
        s.door_was_open = s.room.doors.iter().map(|d| s.met(d.cond)).collect();
        s.spawn(entry);
        if s.is_mini(MiniKind::Survive) {
            for x in [50.0, 150.0] {
                s.balls.push(Ball::new(v(x, 20.0), v(100.0 - x, 0.0)));
            }
        }
        s
    }

    /// Puts one ball into play for the given way of entering.
    pub fn spawn(&mut self, entry: Entry) {
        let drift = self.rng.range(-26.0, 26.0);
        let ball = match entry {
            Entry::Below => {
                let pull = self.phys.gravity * SERVE_PULL;
                let climb = (2.0 * pull * 100.0).sqrt() + self.phys.drag * 70.0;
                // Lean to one side so it comes down on a flipper, not the drain.
                let lean = (6.0 + drift.abs() * 0.3) * drift.signum();
                Ball::new(v(100.0, 176.0), v(lean, -climb))
            }
            Entry::FromDoor(to) => {
                let d = self.room.doors.iter().find(|d| d.to == to).copied();
                let d = d.unwrap_or(Door { side: Side::N, at: 100.0, to, cond: Cond::Open });
                let n = d.inward();
                let p = d.pos() + n * 9.0;
                // Roll out gently towards the nearer flipper.
                let left = if (p.x - 100.0).abs() < 1.0 { drift < 0.0 } else { p.x < 100.0 };
                let target = if left { 80.0 } else { 120.0 };
                let fall = (2.0 * (PIVOT_Y - p.y) / (self.phys.gravity * SERVE_PULL)).sqrt();
                Ball::new(p, n * 20.0 + v((target - p.x) / fall, 0.0))
            }
        };
        self.balls.push(ball);
        self.apply_size();
    }

    pub fn apply_size(&mut self) {
        let r = match self.power {
            Some((Item::Grow, _)) => 6.8,
            Some((Item::Shrink, _)) => 2.8,
            _ => BALL_R,
        };
        for b in &mut self.balls {
            b.r = r;
        }
    }

    pub fn met(&self, c: Cond) -> bool {
        match c {
            Cond::Open => true,
            Cond::Switches => self.switches.iter().all(|&s| s),
            Cond::Foes => self.foes.iter().all(|f| f.hp <= 0),
            Cond::Crates => self.crates.iter().all(|&c| !c),
            Cond::Stars(n) => self.ctx.race || self.ctx.stars >= n,
            Cond::Keys => self.ctx.all_keys,
            Cond::Boss => self.boss.as_ref().is_some_and(|b| b.hp <= 0),
        }
    }
    pub fn star_visible(&self) -> bool {
        self.star && self.room.star.is_some_and(|(_, c)| self.met(c))
    }

    fn damage(&self) -> i32 {
        if matches!(self.power, Some((Item::Grow, _))) {
            2
        } else {
            1
        }
    }

    pub fn use_item(&mut self, item: Item, out: &mut Vec<Event>) {
        out.push(Event::Sfx(Sfx::Item));
        match item {
            Item::Grow | Item::Shrink => {
                self.power = Some((item, 15.0));
                self.apply_size();
            }
            Item::Guard => self.guard = 18.0,
            Item::Multi => {
                let Some(src) = self.balls.first().cloned() else { return };
                for k in [-1.0, 1.0] {
                    let mut b = src.clone();
                    b.tube = 0.0;
                    b.serving = false;
                    b.hold = 0.0;
                    if src.tube > 0.0 {
                        b.p = self.room.chutes[src.tube_id].to;
                    }
                    b.v = v(k * 70.0, -90.0);
                    self.balls.push(b);
                }
            }
            Item::Shock => {
                self.shock = 0.6;
                for i in 0..self.foes.len() {
                    if self.foes[i].hp > 0 {
                        self.foes[i].hp = 0;
                        self.foe_down(i, out);
                    }
                }
                for i in 0..self.crates.len() {
                    if self.crates[i] {
                        self.break_crate(i, out);
                    }
                }
                if let Some(b) = &mut self.boss {
                    b.shots.clear();
                    b.shards.iter_mut().for_each(|s| *s = 6.0);
                }
                self.hurt_boss(3, out);
            }
        }
    }

    fn burst(&mut self, p: V2, z: f32, n: usize, col: [f32; 3]) {
        for _ in 0..n {
            let a = self.rng.range(0.0, std::f32::consts::TAU);
            let s = self.rng.range(15.0, 60.0);
            let up = self.rng.range(20.0, 80.0);
            let life = self.rng.range(0.3, 0.7);
            self.sparks.push(Spark { p: p.at(z), v: v3(a.cos() * s, a.sin() * s, up), life, col });
        }
    }

    fn foe_down(&mut self, i: usize, out: &mut Vec<Event>) {
        let p = self.foes[i].p;
        self.burst(p, 6.0, 12, [1.0, 0.7, 0.3]);
        out.push(Event::Sfx(Sfx::Break));
        out.push(Event::Coin);
        self.mini_score += self.is_mini(MiniKind::Foes) as u32;
        self.foes[i].gone = 1.0;
    }
    fn break_crate(&mut self, i: usize, out: &mut Vec<Event>) {
        self.crates[i] = false;
        self.burst(self.room.crates[i], 6.0, 10, [0.75, 0.5, 0.25]);
        out.push(Event::Sfx(Sfx::Break));
        self.mini_score += self.is_mini(MiniKind::Bricks) as u32;
    }
    fn hurt_boss(&mut self, dmg: i32, out: &mut Vec<Event>) {
        let Some(b) = &mut self.boss else { return };
        if b.hp <= 0 || b.hidden {
            return;
        }
        b.hp = (b.hp - dmg).max(0);
        b.hurt = 0.7;
        let (p, dead) = (b.p, b.hp <= 0);
        if dead {
            b.shots.clear();
            b.shards.clear();
            out.push(Event::BossDown);
        }
        out.push(Event::Sfx(Sfx::Hit));
        self.burst(p, 12.0, if dead { 60 } else { 14 }, [1.0, 0.9, 0.4]);
    }
    fn is_mini(&self, k: MiniKind) -> bool {
        self.room.mini.is_some_and(|m| m.kind == k)
    }

    /// Advances one 60 Hz frame.
    pub fn tick(&mut self, left: bool, right: bool, nudge: bool) -> Vec<Event> {
        let mut out = vec![];
        self.time += TICK;
        self.tilt = (self.tilt - TICK).max(0.0);
        self.nudges = (self.nudges - TICK * 0.8).max(0.0);
        if nudge && self.tilt <= 0.0 {
            self.nudges += 1.0;
            if self.nudges > 2.6 {
                self.tilt = 2.5;
                self.nudges = 0.0;
                out.push(Event::Sfx(Sfx::Tilt));
            } else {
                out.push(Event::Sfx(Sfx::Wall));
                for b in &mut self.balls {
                    let side = if b.p.x < 100.0 { 1.0 } else { -1.0 };
                    b.v += v(side * 28.0, -48.0);
                }
            }
        }
        for (f, held) in self.flippers.iter_mut().zip([left, right]) {
            let held = held && self.tilt <= 0.0;
            if held && !f.held {
                out.push(Event::Sfx(if f.stun > 0.0 { Sfx::Deny } else { Sfx::Flip }));
            }
            f.held = held;
        }
        for _ in 0..SUBSTEPS {
            self.substep(&mut out);
        }
        self.slow_updates(&mut out);
        out
    }

    fn slow_updates(&mut self, out: &mut Vec<Event>) {
        for f in self.bump_flash.iter_mut().chain(&mut self.kick_flash) {
            *f = (*f - TICK * 4.0).max(0.0);
        }
        self.guard = (self.guard - TICK).max(0.0);
        self.shock = (self.shock - TICK).max(0.0);
        for s in &mut self.sparks {
            s.life -= TICK;
            s.v.z -= 220.0 * TICK;
            s.p += s.v * TICK;
        }
        self.sparks.retain(|s| s.life > 0.0 && s.p.z > 0.0);
        if let Some((item, t)) = self.power {
            self.power = (t > TICK).then_some((item, t - TICK));
            if self.power.is_none() {
                self.apply_size();
            }
        }
        if let Some(b) = &mut self.boss {
            if b.hp <= 0 {
                b.dead += TICK;
            }
        }
        for i in 0..self.room.doors.len() {
            let open = self.met(self.room.doors[i].cond);
            if open && !self.door_was_open[i] {
                out.push(Event::Sfx(Sfx::Open));
            }
            self.door_was_open[i] = open;
        }
        if self.is_mini(MiniKind::Foes) {
            for f in self.foes.iter_mut().filter(|f| f.hp <= 0) {
                f.gone -= TICK;
                if f.gone <= 0.0 {
                    f.hp = 1;
                    std::mem::swap(&mut f.a, &mut f.b);
                    f.t = 0.0;
                }
            }
        }
        if let (Some(m), false) = (self.room.mini, self.done) {
            self.mini_left -= TICK;
            if m.kind == MiniKind::Survive {
                self.mini_score = (m.secs - self.mini_left) as u32;
            }
            if self.mini_score >= m.goal {
                self.done = true;
                out.push(Event::MiniWin);
            } else if self.mini_left <= 0.0 || self.balls.is_empty() {
                self.done = true;
                out.push(Event::MiniLose);
            }
        }
    }

    fn substep(&mut self, out: &mut Vec<Event>) {
        for f in &mut self.flippers {
            f.step();
        }
        for (a, r) in self.rotors.iter_mut().zip(&self.room.rotors) {
            *a += r.speed * DT;
        }
        for f in &mut self.foes {
            f.hurt = (f.hurt - DT).max(0.0);
            f.t += DT * 34.0 / (f.b - f.a).len().max(1.0);
            let k = 1.0 - (f.t % 2.0 - 1.0).abs();
            f.p = f.a + (f.b - f.a) * k;
        }
        if let Some(b) = &mut self.boss {
            if b.hp > 0 {
                b.step(&mut self.rng, out);
                for s in b.shots.iter().filter(|s| s.p.y > 146.0) {
                    self.flippers[(s.p.x > 100.0) as usize].stun = 1.6;
                    out.push(Event::Sfx(Sfx::Deny));
                }
                b.shots.retain(|s| s.p.y <= 146.0);
            }
        }
        // Balls are moved out while stepping so the rest of the room stays borrowable.
        let mut balls = std::mem::take(&mut self.balls);
        for b in &mut balls {
            self.step_ball(b, out);
        }
        for i in 1..balls.len() {
            let (head, tail) = balls.split_at_mut(i);
            for a in head {
                collide_pair(a, &mut tail[0]);
            }
        }
        let unplayed = balls.iter().all(|b| b.serving);
        balls.retain(|b| b.p.y < DRAIN_Y);
        self.balls = balls;
        if self.balls.is_empty() && !self.done {
            match self.room.mini {
                Some(m) if m.kind == MiniKind::Survive => {}
                Some(_) => {
                    out.push(Event::Sfx(Sfx::Drain));
                    self.spawn(Entry::Below);
                }
                None if unplayed && self.ball_save => {
                    self.ball_save = false;
                    out.push(Event::Saved);
                    self.spawn(Entry::Below);
                }
                None => {
                    self.done = true;
                    out.push(Event::Sfx(Sfx::Drain));
                    out.push(Event::Drain);
                }
            }
        }
    }

    fn step_ball(&mut self, b: &mut Ball, out: &mut Vec<Event>) {
        b.cool = (b.cool - DT).max(0.0);
        if b.tube > 0.0 {
            b.tube -= DT;
            if b.tube <= 0.0 {
                let c = self.room.chutes[b.tube_id];
                b.p = c.to;
                b.v = c.shoot;
                b.cool = 0.4;
                out.push(Event::Sfx(Sfx::Warp));
            }
            return;
        }

        if b.hold > 0.0 {
            b.hold -= DT;
            return;
        }

        // Forces.
        let mut acc = v(0.0, self.phys.gravity);
        let mut drag = self.phys.drag;
        for z in &self.room.zones {
            if b.p.x > z.min.x && b.p.x < z.max.x && b.p.y > z.min.y && b.p.y < z.max.y {
                match z.kind {
                    ZoneKind::Sand => drag += 1.4,
                    ZoneKind::Push(x, y) => acc += v(x, y),
                }
            }
        }
        if let Some(boss) = &self.boss {
            if boss.pulse != 0.0 && boss.hp > 0 {
                acc += (boss.p - b.p).norm() * boss.pulse;
            }
        }
        if b.serving {
            acc = acc * SERVE_PULL;
        }
        b.v += acc * DT;
        b.v = b.v * (1.0 - drag * DT);
        b.w *= 1.0 - 0.8 * DT;
        let speed = b.v.len();
        let limit = if b.serving { SERVE_SPEED } else { MAX_SPEED };
        if speed > limit {
            b.v = b.v * (limit / speed);
        }
        b.p += b.v * DT;
        roll(b);

        // Doors are part of the outer wall, so test them before bouncing.
        if b.cool <= 0.0 && !b.serving && !self.done {
            for d in &self.room.doors {
                let rel = b.p - d.pos();
                let n = d.inward();
                let lined_up = rel.dot(n.perp()).abs() < DOOR_HALF - 1.5;
                if lined_up && rel.dot(n) < b.r + WALL_R + 0.8 && self.met(d.cond) {
                    self.done = true;
                    out.push(Event::Sfx(Sfx::Warp));
                    out.push(Event::Enter(d.to));
                    return;
                }
            }
        }

        let still = V2::default();
        let (e, mu) = (self.phys.bounce, self.phys.grip);
        let mut knock = 0.0f32;
        for &(p, q) in &self.solid {
            let c = closest(p, q, b.p).0;
            knock = knock.max(contact(b, c, WALL_R, still, e, mu).unwrap_or(0.0));
        }
        for i in 0..self.room.walls.len() {
            let w = self.room.walls[i];
            let c = closest(w.a, w.b, b.p).0;
            if let Some(hit) = contact(b, c, WALL_R, still, e, mu) {
                if w.kick && hit > 25.0 {
                    b.v += (b.p - c).norm() * 110.0;
                    self.kick_flash[i] = 1.0;
                    out.push(Event::Sfx(Sfx::Bump));
                } else {
                    knock = knock.max(hit);
                }
            }
        }
        if knock > 70.0 {
            out.push(Event::Sfx(Sfx::Wall));
        }
        for i in 0..self.room.bumpers.len() {
            let c = self.room.bumpers[i];
            if contact(b, c, BUMP_R, still, 0.6, mu).is_some() {
                let n = (b.p - c).norm();
                // Bumpers always throw the ball at least this fast.
                b.v += n * (150.0 - b.v.dot(n)).max(0.0);
                self.bump_flash[i] = 1.0;
                out.push(Event::Sfx(Sfx::Bump));
            }
        }
        for (r, ang) in self.room.rotors.iter().zip(&self.rotors) {
            let d = v(ang.cos(), ang.sin()) * r.len;
            let c = closest(r.p - d, r.p + d, b.p).0;
            contact(b, c, 3.0, (c - r.p).perp() * r.speed, e, mu);
        }
        for f in &self.flippers {
            let (c, t) = closest(f.pivot, f.tip(), b.p);
            let rad = mix(FLIP_R0, FLIP_R1, t);
            let n = (b.p - c).norm();
            let surf = (c + n * rad - f.pivot).perp() * (f.vel * f.side);
            if contact(b, c, rad, surf, 0.42, 0.25).is_some() {
                b.serving = false;
            }
        }
        // The guard only blocks from above, so balls still launch up through it.
        if self.guard > 0.0 && b.v.y > 0.0 && (163.0..172.0).contains(&b.p.y) {
            b.v = v(self.rng.range(-20.0, 20.0), -(2.0 * self.phys.gravity * 110.0).sqrt());
            out.push(Event::Sfx(Sfx::Bump));
        }

        self.touch_things(b, out);
        self.touch_boss(b, out);

        // Free a ball that has come to rest somewhere a flipper cannot reach.
        let cradled = b.p.y > FUNNEL_Y && self.flippers.iter().any(|f| f.held);
        b.still = if b.v.len() < 6.0 && !cradled { b.still + DT } else { 0.0 };
        if b.still > 1.2 {
            b.still = 0.0;
            b.v = v(self.rng.range(-70.0, 70.0), self.rng.range(-110.0, -50.0));
        }
    }

    fn touch_things(&mut self, b: &mut Ball, out: &mut Vec<Event>) {
        let still = V2::default();
        let dmg = self.damage();
        let near = |p: V2, r: f32, b: &Ball| (b.p - p).len() < r + b.r;
        for i in 0..self.room.switches.len() {
            let s = self.room.switches[i];
            let hit = if s.pad {
                near(s.p, 3.5, b)
            } else {
                contact(b, s.p, TARGET_R, still, 0.6, 0.1).is_some()
            };
            if hit && !self.switches[i] {
                self.switches[i] = true;
                self.mini_score += self.is_mini(MiniKind::Targets) as u32;
                self.burst(s.p, 5.0, 6, [0.4, 1.0, 0.6]);
                out.push(Event::Sfx(Sfx::Switch));
            }
        }
        for i in 0..self.crates.len() {
            if self.crates[i] {
                let p = self.room.crates[i];
                if contact(b, p, CRATE_R, still, 0.5, 0.1).is_some_and(|h| h > 20.0) {
                    self.break_crate(i, out);
                }
            }
        }
        for i in 0..self.foes.len() {
            if self.foes[i].hp <= 0 {
                continue;
            }
            let p = self.foes[i].p;
            if contact(b, p, FOE_R, still, 0.8, 0.1).is_some() && self.foes[i].hurt <= 0.0 {
                let n = (b.p - p).norm();
                b.v += n * (90.0 - b.v.dot(n)).max(0.0);
                self.foes[i].hp -= dmg;
                self.foes[i].hurt = 0.35;
                if self.foes[i].hp <= 0 {
                    self.foe_down(i, out);
                } else {
                    out.push(Event::Sfx(Sfx::Hit));
                }
            }
        }
        for i in 0..self.coins.len() {
            let p = self.room.coins[i];
            if self.coins[i] && near(p, 3.0, b) {
                self.coins[i] = false;
                self.mini_score += self.is_mini(MiniKind::Coins) as u32;
                self.burst(p, 5.0, 4, [1.0, 0.85, 0.2]);
                out.push(Event::Sfx(Sfx::Coin));
                out.push(Event::Coin);
            }
        }
        if let (true, Some(p)) = (self.blue, self.room.blue) {
            if near(p, 4.0, b) {
                self.blue = false;
                self.burst(p, 5.0, 8, [0.3, 0.6, 1.0]);
                out.push(Event::Sfx(Sfx::Blue));
                out.push(Event::Blue);
            }
        }
        if let (true, Some((p, _))) = (self.star_visible(), self.room.star) {
            if near(p, 5.0, b) {
                self.star = false;
                self.burst(p, 6.0, 24, [1.0, 0.95, 0.4]);
                out.push(Event::Sfx(Sfx::Star));
                out.push(Event::Star);
            }
        }
        if let (true, Some(p)) = (self.ctx.tent_here, self.room.tent) {
            let ready = b.cool <= 0.0 && !b.serving;
            if contact(b, p, TENT_R, still, 0.5, 0.1).is_some() && ready {
                b.cool = 2.0;
                out.push(Event::Tent);
            }
        }
        if b.cool <= 0.0 {
            let hole = self.room.chutes.iter().position(|c| (b.p - c.from).len() < HOLE_R - 1.0);
            if let Some(i) = hole {
                b.tube = 0.6;
                b.tube_id = i;
                b.p = self.room.chutes[i].from;
                b.v = still;
                out.push(Event::Sfx(Sfx::Warp));
            }
        }
    }

    fn touch_boss(&mut self, b: &mut Ball, out: &mut Vec<Event>) {
        let still = V2::default();
        let dmg = self.damage();
        let Some(boss) = &mut self.boss else { return };
        if boss.hp <= 0 {
            return;
        }
        let before = boss.shots.len();
        boss.shots.retain(|s| (s.p - b.p).len() > b.r + 4.0);
        if boss.shots.len() < before {
            out.push(Event::Sfx(Sfx::Break));
        }
        if boss.hidden {
            return;
        }
        for i in 0..boss.shards.len() {
            if boss.shards[i] <= 0.0 && contact(b, boss.shard_pos(i), 5.0, still, 0.7, 0.1).is_some() {
                boss.shards[i] = 9.0;
                out.push(Event::Sfx(Sfx::Break));
            }
        }
        if boss.arms {
            let d = v(boss.arm_ang.cos(), boss.arm_ang.sin()) * ARM_LEN;
            let c = closest(boss.p - d, boss.p + d, b.p).0;
            let surf = (c - boss.p).perp() * boss.arm_speed();
            contact(b, c, 2.5, surf, 0.6, 0.1);
        }
        let (p, rad, ready) = (boss.p, boss.radius(), boss.hurt <= 0.0);
        if contact(b, p, rad, still, 0.8, 0.1).is_some() {
            let n = (b.p - p).norm();
            b.v += n * (120.0 - b.v.dot(n)).max(0.0);
            if ready {
                self.hurt_boss(dmg, out);
            }
        }
    }
}

fn collide_pair(a: &mut Ball, b: &mut Ball) {
    if a.tube > 0.0 || b.tube > 0.0 {
        return;
    }
    let d = b.p - a.p;
    let gap = a.r + b.r - d.len();
    if gap <= 0.0 {
        return;
    }
    // Balls split from one spot have no direction between them yet.
    let n = if d.len() < 1e-3 { v(1.0, 0.0) } else { d.norm() };
    a.p -= n * (gap * 0.5);
    b.p += n * (gap * 0.5);
    let vn = (b.v - a.v).dot(n);
    if vn < 0.0 {
        let j = n * (-0.95 * vn);
        a.v -= j;
        b.v += j;
    }
}

/// Turns the ball's orientation by the distance it just rolled.
fn roll(b: &mut Ball) {
    let speed = b.v.len();
    if speed < 1.0 {
        return;
    }
    let axis = v3(-b.v.y / speed, b.v.x / speed, 0.0);
    let (s, c) = (speed * DT / b.r).sin_cos();
    for m in &mut b.rot {
        *m = (*m * c + axis.cross(*m) * s + axis * (axis.dot(*m) * (1.0 - c))).norm();
    }
}
