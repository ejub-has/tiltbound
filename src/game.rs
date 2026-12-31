//! Progression, menus and saves: everything around the room being played.
use crate::math::*;
use crate::render::*;
use crate::rooms::*;
use crate::sim::*;

pub const LEFT: u32 = 1;
pub const RIGHT: u32 = 2;
pub const UP: u32 = 4;
pub const DOWN: u32 = 8;
pub const ACT: u32 = 16;
pub const START: u32 = 32;

const WHITE: [f32; 3] = [1.0, 1.0, 1.0];
const DIM: [f32; 3] = [0.62, 0.62, 0.78];
const GOLD: [f32; 3] = [1.0, 0.84, 0.25];
const BLUE: [f32; 3] = [0.45, 0.72, 1.0];
const GREEN: [f32; 3] = [0.45, 1.0, 0.55];
const RED: [f32; 3] = [1.0, 0.42, 0.38];

const FADE: f32 = 22.0;
/// Rooms to visit before a blue coin grows back.
const BLUE_REGROW: u32 = 6;
const HUB_DRAIN_FEE: u32 = 5;
const MINI_COST: u32 = 3;

#[derive(Clone, PartialEq, Debug)]
pub struct Save {
    pub stars: u64,
    pub keys: u8,
    pub coins: u32,
    pub blue: u32,
    pub item: Option<Item>,
    pub visited: u64,
    /// Best Time Attack result per world in frames; 0 means none.
    pub best: [u32; 5],
    pub finished: bool,
}
pub const SAVE_LEN: usize = 46;
const MAGIC: [u8; 4] = *b"TBD1";

impl Default for Save {
    fn default() -> Save {
        Save { stars: 0, keys: 0, coins: 10, blue: 0, item: None, visited: 0, best: [0; 5], finished: false }
    }
}
impl Save {
    pub fn star_count(&self) -> u32 {
        self.stars.count_ones()
    }
    pub fn has_star(&self, room: usize) -> bool {
        star_bit(room).is_some_and(|b| self.stars >> b & 1 == 1)
    }
    pub fn has_key(&self, w: usize) -> bool {
        self.keys >> w & 1 == 1
    }
    pub fn to_bytes(&self) -> [u8; SAVE_LEN] {
        let mut out = [0; SAVE_LEN];
        out[..4].copy_from_slice(&MAGIC);
        out[4..12].copy_from_slice(&self.stars.to_le_bytes());
        out[12] = self.keys;
        out[13..15].copy_from_slice(&(self.coins as u16).to_le_bytes());
        out[15] = self.blue as u8;
        out[16] = self.item.map_or(0, |i| ITEMS.iter().position(|x| *x == i).unwrap_or(0) as u8 + 1);
        out[17..25].copy_from_slice(&self.visited.to_le_bytes());
        for (i, b) in self.best.iter().enumerate() {
            out[25 + i * 4..29 + i * 4].copy_from_slice(&b.to_le_bytes());
        }
        out[45] = self.finished as u8;
        out
    }
    /// Rejects anything that is not a complete save written by this version.
    pub fn from_bytes(b: &[u8]) -> Option<Save> {
        if b.len() != SAVE_LEN || b[..4] != MAGIC {
            return None;
        }
        let mut best = [0; 5];
        for (i, t) in best.iter_mut().enumerate() {
            *t = u32::from_le_bytes(b[25 + i * 4..29 + i * 4].try_into().ok()?);
        }
        Some(Save {
            stars: u64::from_le_bytes(b[4..12].try_into().ok()?) & ((1 << TOTAL_STARS) - 1),
            keys: b[12] & 31,
            coins: (u16::from_le_bytes([b[13], b[14]]) as u32).min(999),
            blue: (b[15] as u32).min(99),
            item: (b[16] as usize).checked_sub(1).and_then(|i| ITEMS.get(i).copied()),
            visited: u64::from_le_bytes(b[17..25].try_into().ok()?),
            best,
            finished: b[45] != 0,
        })
    }
}

#[derive(Clone, Copy, PartialEq, Debug)]
pub enum Mode {
    Title,
    Help,
    Races,
    Play,
    Pause,
    Shop,
    Arcade,
    Ending,
}
#[derive(Clone, Copy, PartialEq, Debug)]
enum Goto {
    Room(usize, Entry),
    Title,
    Races,
    Ending,
}
#[derive(Clone, Copy)]
struct Race {
    world: usize,
    frames: u32,
    /// Set once the boss falls; the clock stops there.
    over: bool,
}

pub struct Game {
    pub save: Save,
    pub mode: Mode,
    pub room: usize,
    pub sim: Sim,
    pub ren: Renderer,
    pub sfx: Vec<Sfx>,
    pub dirty: bool,
    /// Rooms below this one, nearest last. Draining pops it.
    stack: Vec<usize>,
    sel: usize,
    help_page: usize,
    fade: f32,
    goto: Option<Goto>,
    banner: f32,
    toast: (String, f32),
    race: Option<Race>,
    rooms_seen: u32,
    blue_at: [u32; ROOMS],
    tent: usize,
    after_boss: f32,
    keys: u32,
    seed: u32,
    clock: u32,
    built: usize,
}

impl Game {
    pub fn new(save: Save, seed: u32) -> Game {
        let mut g = Game {
            save,
            mode: Mode::Title,
            room: HUB,
            sim: Sim::new(room(HUB), Ctx::default(), Entry::Below, seed),
            ren: Renderer::new(),
            sfx: vec![],
            dirty: false,
            stack: vec![],
            sel: 0,
            help_page: 0,
            fade: FADE,
            goto: None,
            banner: 0.0,
            toast: (String::new(), 0.0),
            race: None,
            rooms_seen: BLUE_REGROW,
            blue_at: [0; ROOMS],
            tent: HUB,
            after_boss: 0.0,
            keys: 0,
            seed,
            clock: 0,
            built: usize::MAX,
        };
        g.load(HUB, Entry::Below);
        g
    }

    fn ctx(&self, id: usize) -> Ctx {
        Ctx {
            stars: self.save.star_count(),
            all_keys: self.save.keys == 31,
            star_taken: self.save.has_star(id) || self.race.is_some(),
            race: self.race.is_some(),
            blue_ready: self.race.is_none() && self.rooms_seen - self.blue_at[id] >= BLUE_REGROW,
            tent_here: self.race.is_none() && self.tent == id,
        }
    }

    /// Swaps in a room immediately (the screen is black when this runs).
    fn load(&mut self, id: usize, entry: Entry) {
        self.seed = self.seed.wrapping_add(0x9E37);
        let (power, guard) = (self.sim.power, self.sim.guard);
        self.room = id;
        self.rooms_seen += 1;
        self.sim = Sim::new(room(id), self.ctx(id), entry, self.seed);
        if self.mode == Mode::Play && self.sim.room.mini.is_none() {
            self.sim.power = power;
            self.sim.guard = guard;
            self.sim.apply_size();
        }
        self.banner = 150.0;
        self.after_boss = 0.0;
        if self.mode == Mode::Play && self.race.is_none() && self.save.visited >> id & 1 == 0 {
            self.save.visited |= 1 << id;
            self.dirty = true;
        }
        // The merchant packs up every few rooms, but not while you are watching.
        if self.rooms_seen % 5 == 0 && self.tent != id {
            let stops: Vec<usize> = (0..FINAL)
                .filter(|&r| r != id && r != self.tent && (r == HUB || self.save.visited >> r & 1 == 1))
                .filter(|&r| room(r).tent.is_some())
                .collect();
            if !stops.is_empty() {
                self.tent = stops[(self.rooms_seen as usize / 5) % stops.len()];
            }
        }
    }

    fn go(&mut self, to: Goto) {
        if self.goto.is_none() {
            self.goto = Some(to);
            self.fade = 0.0;
        }
    }
    fn say(&mut self, s: impl Into<String>) {
        self.toast = (s.into(), 130.0);
    }

    /// Where a lost ball lands: the room below, or `None` at the bottom.
    fn fall(&mut self) {
        let from = self.room;
        match self.stack.pop() {
            Some(below) => self.go(Goto::Room(below, Entry::FromDoor(from))),
            None => {
                if self.race.is_none() && self.save.coins > 0 {
                    let fee = self.save.coins.min(HUB_DRAIN_FEE);
                    self.save.coins -= fee;
                    self.dirty = true;
                    self.say(format!("LOST {fee} COINS"));
                }
                self.go(Goto::Room(from, Entry::Below));
            }
        }
    }

    fn climb(&mut self, to: usize) {
        if to == ARCADE {
            self.mode = Mode::Arcade;
            self.sel = 0;
            return;
        }
        if to == HUB {
            self.stack.clear();
        } else if let Some(i) = self.stack.iter().position(|&r| r == to) {
            self.stack.truncate(i);
        } else {
            self.stack.push(self.room);
        }
        self.go(Goto::Room(to, Entry::Below));
    }

    fn handle(&mut self, e: Event) {
        match e {
            Event::Sfx(s) => self.sfx.push(s),
            Event::Coin => {
                if self.race.is_none() && self.sim.room.mini.is_none() {
                    self.save.coins = (self.save.coins + 1).min(999);
                    self.dirty = true;
                }
            }
            Event::Blue => {
                self.save.blue = (self.save.blue + 1).min(99);
                self.blue_at[self.room] = self.rooms_seen;
                self.dirty = true;
            }
            Event::Star => self.award_star(),
            // A finished race or a fallen king has its own way out.
            Event::Enter(_) | Event::Drain if self.after_boss > 0.0 && (self.race.is_some() || self.room == FINAL) => {}
            Event::Enter(to) => self.climb(to),
            Event::Drain => self.fall(),
            Event::Saved => {
                self.sfx.push(Sfx::Warp);
                self.say("BALL SAVED - TRY AGAIN");
            }
            Event::Tent if self.save.coins < ITEMS[0].price() => self.say("TENT: BRING 10 COINS"),
            Event::Tent => {
                self.mode = Mode::Shop;
                self.sel = 0;
                self.sfx.push(Sfx::Select);
            }
            Event::BossDown => {
                self.sfx.push(Sfx::Win);
                self.after_boss = 1.0;
                if let Some(r) = &mut self.race {
                    r.over = true;
                    let (w, f) = (r.world, r.frames);
                    let old = self.save.best[w];
                    if old == 0 || f < old {
                        self.save.best[w] = f;
                        self.dirty = true;
                        self.say(format!("NEW BEST {}", clock(f)));
                    } else {
                        self.say(format!("TIME {}", clock(f)));
                    }
                } else if let Some(w) = world_of(self.room) {
                    let first = !self.save.has_key(w);
                    self.save.keys |= 1 << w;
                    self.award_star();
                    if first {
                        let tail = if w == 0 { " - TIME ATTACK OPEN" } else { "" };
                        self.say(format!("] BOSS KEY{tail}"));
                    }
                } else {
                    self.save.finished = true;
                }
                self.dirty = true;
            }
            Event::MiniWin => {
                self.sfx.push(Sfx::Win);
                if self.save.has_star(self.room) {
                    self.save.coins = (self.save.coins + 15).min(999);
                    self.dirty = true;
                    self.say("YOU WIN! +15 COINS");
                } else {
                    self.award_star();
                    self.say("YOU WIN! [ STAR GET");
                }
                self.leave_mini();
            }
            Event::MiniLose => {
                self.sfx.push(Sfx::Deny);
                self.say("TIME UP - TRY AGAIN");
                self.leave_mini();
            }
        }
    }
    fn leave_mini(&mut self) {
        self.go(Goto::Room(HUB, Entry::FromDoor(ARCADE)));
    }
    fn award_star(&mut self) {
        if let (Some(b), None) = (star_bit(self.room), self.race) {
            if self.save.stars >> b & 1 == 0 {
                self.save.stars |= 1 << b;
                self.sim.ctx.stars = self.save.star_count();
                self.say(format!("[ STAR {} OF {TOTAL_STARS}", self.save.star_count()));
            }
        }
        self.dirty = true;
    }

    /// Number of selectable rows on the current menu.
    fn rows(&self) -> usize {
        match self.mode {
            Mode::Title => 3 + (self.save.keys != 0) as usize,
            Mode::Races => 5,
            Mode::Pause => 2,
            Mode::Shop => ITEMS.len() + 1,
            Mode::Arcade => ROOMS - FIRST_MINI + 1,
            _ => 1,
        }
    }

    /// Advances one 60 Hz frame with the currently held buttons.
    pub fn tick(&mut self, keys: u32) {
        let hit = keys & !self.keys;
        self.keys = keys;
        self.clock += 1;
        self.toast.1 = (self.toast.1 - 1.0).max(0.0);
        self.fade += 1.0;
        if let Some(to) = self.goto {
            if self.fade >= FADE {
                self.goto = None;
                self.fade = 0.0;
                self.arrive(to);
            }
            return;
        }
        // Hold play until the wipe has opened, so nothing moves unseen.
        if self.mode == Mode::Play && self.fade < FADE {
            return;
        }
        match self.mode {
            Mode::Play => self.tick_play(keys, hit),
            Mode::Title | Mode::Help | Mode::Races => {
                self.attract();
                self.tick_menu(hit);
            }
            _ => self.tick_menu(hit),
        }
    }

    fn arrive(&mut self, to: Goto) {
        match to {
            Goto::Room(id, entry) => {
                self.mode = Mode::Play;
                self.load(id, entry);
            }
            Goto::Title | Goto::Races => {
                self.race = None;
                self.stack.clear();
                self.sim.power = None;
                self.sim.guard = 0.0;
                self.mode = if to == Goto::Title { Mode::Title } else { Mode::Races };
                self.sel = 0;
                self.load(HUB, Entry::Below);
            }
            Goto::Ending => {
                self.mode = Mode::Ending;
                self.stack.clear();
                self.load(HUB2, Entry::Below);
            }
        }
    }

    /// Keeps a ball rolling behind the title screen.
    fn attract(&mut self) {
        let flip = |s: &Sim, right: bool| {
            s.balls.iter().any(|b| b.v.y > 0.0 && b.p.y > 145.0 && (b.p.x > 100.0) == right)
        };
        let (l, r) = (flip(&self.sim, false), flip(&self.sim, true));
        let over = self.sim.tick(l, r, false).iter().any(|e| matches!(e, Event::Enter(_) | Event::Drain));
        if over {
            self.seed = self.seed.wrapping_add(1);
            self.sim = Sim::new(room(HUB), self.ctx(HUB), Entry::Below, self.seed);
        }
    }

    fn tick_play(&mut self, keys: u32, hit: u32) {
        if hit & START != 0 {
            self.mode = Mode::Pause;
            self.sel = 0;
            self.sfx.push(Sfx::Select);
            return;
        }
        self.banner = (self.banner - 1.0).max(0.0);
        let mut events = vec![];
        if hit & ACT != 0 && self.sim.room.mini.is_none() && self.race.is_none() {
            match self.save.item.take() {
                Some(item) => {
                    self.sim.use_item(item, &mut events);
                    self.dirty = true;
                }
                None => events.push(Event::Sfx(Sfx::Deny)),
            }
        }
        if let Some(r) = self.race.as_mut().filter(|r| !r.over) {
            r.frames += 1;
        }
        events.extend(self.sim.tick(keys & LEFT != 0, keys & RIGHT != 0, hit & UP != 0));
        for e in events {
            self.handle(e);
        }
        if self.after_boss > 0.0 {
            self.after_boss += 1.0;
            if self.after_boss > 190.0 {
                if self.race.is_some() {
                    self.go(Goto::Races);
                } else if self.room == FINAL {
                    self.go(Goto::Ending);
                }
            }
        }
    }

    fn tick_menu(&mut self, hit: u32) {
        let n = self.rows();
        if hit & (UP | LEFT) != 0 {
            self.sel = (self.sel + n - 1) % n;
            self.sfx.push(Sfx::Flip);
        }
        if hit & (DOWN | RIGHT) != 0 {
            self.sel = (self.sel + 1) % n;
            self.sfx.push(Sfx::Flip);
        }
        let (ok, back) = (hit & ACT != 0, hit & START != 0);
        if ok {
            self.sfx.push(Sfx::Select);
        }
        match self.mode {
            Mode::Title if ok => match self.sel {
                0 => self.go(Goto::Room(HUB, Entry::Below)),
                1 => {
                    self.mode = Mode::Help;
                    self.help_page = 0;
                }
                2 if self.save.keys != 0 => {
                    self.mode = Mode::Races;
                    self.sel = 0;
                }
                _ => {
                    // Erasing takes a second press so it cannot happen by accident.
                    if self.toast.1 > 0.0 && self.toast.0.starts_with("ERASE") {
                        self.save = Save::default();
                        self.dirty = true;
                        self.sel = 0;
                        self.tent = HUB;
                        self.blue_at = [0; ROOMS];
                        self.sim.ctx = self.ctx(HUB);
                        self.say("SAVE ERASED");
                    } else {
                        self.say("ERASE ALL? PRESS AGAIN");
                    }
                }
            },
            Mode::Help if ok || back => {
                self.help_page += 1;
                if self.help_page >= HELP.len() || back {
                    self.mode = Mode::Title;
                    self.sel = 1;
                }
            }
            Mode::Races if back => {
                self.mode = Mode::Title;
                self.sel = 0;
            }
            Mode::Races if ok => {
                if self.save.has_key(self.sel) {
                    self.race = Some(Race { world: self.sel, frames: 0, over: false });
                    self.stack.clear();
                    self.go(Goto::Room(world_start(self.sel), Entry::Below));
                } else {
                    self.sfx.push(Sfx::Deny);
                }
            }
            Mode::Pause if back || ok && self.sel == 0 => self.mode = Mode::Play,
            Mode::Pause if ok => {
                self.go(if self.race.is_some() { Goto::Races } else { Goto::Title });
                self.dirty = true;
            }
            Mode::Shop if back || ok && self.sel == ITEMS.len() => self.mode = Mode::Play,
            Mode::Shop if ok => {
                let item = ITEMS[self.sel];
                if self.save.item == Some(item) || self.save.coins < item.price() {
                    self.sfx.push(Sfx::Deny);
                } else {
                    self.save.coins -= item.price();
                    self.save.item = Some(item);
                    self.sfx.push(Sfx::Item);
                    self.dirty = true;
                    self.mode = Mode::Play;
                }
            }
            Mode::Arcade if back || ok && self.sel == ROOMS - FIRST_MINI => {
                self.go(Goto::Room(HUB, Entry::FromDoor(ARCADE)));
            }
            Mode::Arcade if ok => {
                if self.save.blue >= MINI_COST {
                    self.save.blue -= MINI_COST;
                    self.dirty = true;
                    self.go(Goto::Room(FIRST_MINI + self.sel, Entry::Below));
                } else {
                    self.sfx.push(Sfx::Deny);
                }
            }
            Mode::Ending if ok => self.go(Goto::Title),
            _ => {}
        }
    }

    /// Music index: a world theme, or 7 for bosses.
    pub fn tune(&self) -> usize {
        match &self.sim.boss {
            Some(b) if b.hp > 0 => 7,
            _ => self.sim.room.theme,
        }
    }

    // ---- Drawing -----------------------------------------------------------

    pub fn render(&mut self) {
        if self.built != self.room {
            self.ren.build(&self.sim.room);
            self.built = self.room;
        }
        self.ren.draw(&self.sim);
        match self.mode {
            Mode::Title => self.draw_title(),
            Mode::Help => self.draw_help(),
            Mode::Races => self.draw_races(),
            Mode::Ending => self.draw_ending(),
            _ => {
                self.draw_hud();
                match self.mode {
                    Mode::Pause => self.draw_pause(),
                    Mode::Shop => self.draw_shop(),
                    Mode::Arcade => self.draw_arcade(),
                    _ => self.draw_banner(),
                }
            }
        }
        if self.toast.1 > 0.0 && self.mode != Mode::Play {
            let s = self.toast.0.clone();
            let w = s.len() as i32 * 6 + 12;
            let y = if self.mode == Mode::Title { 143 } else { 112 };
            self.ren.panel((W as i32 - w) / 2, y, w, 15);
            self.ren.center(y + 4, &s, GOLD);
        }
        if self.goto.is_some() || self.fade < FADE {
            let k = if self.goto.is_some() { 1.0 - self.fade / FADE } else { self.fade / FADE };
            let p = self.sim.balls.first().map_or(v(100.0, 90.0), |b| b.p);
            let (x, y, _) = project(p.at(0.0));
            self.ren.iris(x, y.min(150.0), k.max(0.0) * 230.0);
        }
        self.ren.present();
    }

    fn draw_hud(&mut self) {
        let r = &mut self.ren;
        r.rect(0, 0, W as i32, 11, [0.05, 0.04, 0.14], 0.72);
        let x = r.text(3, 2, "[", GOLD);
        let x = r.text(x + 1, 2, &format!("{:<3}", self.save.star_count()), WHITE);
        let x = r.text(x, 2, "\\", GOLD);
        let x = r.text(x + 1, 2, &format!("{:<4}", self.save.coins), WHITE);
        let x = r.text(x, 2, "\\", BLUE);
        let x = r.text(x + 1, 2, &format!("{:<3}", self.save.blue), WHITE);
        let x = r.text(x, 2, "]", GOLD);
        r.text(x + 1, 2, &format!("{}", self.save.keys.count_ones()), WHITE);

        let (s, c) = if let Some(m) = self.sim.room.mini {
            let left = self.sim.mini_left.max(0.0).ceil();
            (format!("{}/{} T{left}", self.sim.mini_score.min(m.goal), m.goal), WHITE)
        } else if let Some(race) = self.race {
            (clock(race.frames), if race.over { GREEN } else { WHITE })
        } else if let Some((item, t)) = self.sim.power {
            (format!("{} {:.0}", item.name(), t.ceil()), GREEN)
        } else if self.sim.guard > 0.0 {
            (format!("DRAIN GUARD {:.0}", self.sim.guard.ceil()), GREEN)
        } else {
            self.save.item.map_or(("NO ITEM".into(), DIM), |i| (i.name().into(), GOLD))
        };
        r.text(W as i32 - 3 - s.len() as i32 * 6, 2, &s, c);

        // Star gates show their price above the door.
        for d in &self.sim.room.doors {
            if let (Cond::Stars(n), false) = (d.cond, self.sim.met(d.cond)) {
                let (x, y, _) = project((d.pos() - d.inward() * 3.0).at(20.0));
                let s = format!("[{n}");
                let w = s.len() as i32 * 6;
                let x = (x as i32 - w / 2).clamp(1, W as i32 - w - 1);
                let y = (y as i32 - 5).max(13);
                r.rect(x - 2, y - 1, w + 2, 9, [0.08, 0.06, 0.18], 1.0);
                r.text(x, y, &s, GOLD);
            }
        }
        if let Some(b) = self.sim.boss.as_ref().filter(|b| b.hp > 0) {
            r.text(3, 141, BOSS_NAMES[b.kind], WHITE);
            for i in 0..b.max {
                let c = if i < b.hp { RED } else { [0.2, 0.18, 0.3] };
                r.rect(3 + i * 9, 151, 8, 4, [0.03, 0.02, 0.08], 1.0);
                r.rect(4 + i * 9, 152, 6, 2, c, 1.0);
            }
        }
        if self.sim.tilt > 0.0 && self.clock / 8 % 2 == 0 {
            r.big(70, "TILT!", RED);
        }
    }

    fn goal_line(&self) -> &'static str {
        let room = &self.sim.room;
        if let Some(m) = room.mini {
            return match m.kind {
                MiniKind::Coins => "GRAB 18 COINS",
                MiniKind::Targets => "LIGHT EVERY TARGET",
                MiniKind::Foes => "KNOCK OUT 12 FOES",
                MiniKind::Bricks => "BREAK EVERY CRATE",
                MiniKind::Survive => "KEEP A BALL ALIVE",
            };
        }
        if room.boss.is_some() {
            return "HIT THE BOSS!";
        }
        let star = room.star.filter(|_| self.sim.star).map(|s| s.1);
        let conds = room.doors.iter().map(|d| d.cond).chain(star);
        for c in conds {
            match c {
                Cond::Switches => return "HIT EVERY SWITCH",
                Cond::Foes => return "CLEAR ALL FOES",
                Cond::Crates => return "BREAK THE CRATES",
                _ => {}
            }
        }
        "AIM FOR A DOOR"
    }

    /// News takes over the status bar, so it never hides the ball.
    fn draw_banner(&mut self) {
        let (line, c) = if self.toast.1 > 0.0 {
            (self.toast.0.clone(), GREEN)
        } else if self.banner > 0.0 {
            (format!("{} - {}", self.sim.room.name, self.goal_line()), GOLD)
        } else {
            return;
        };
        self.ren.rect(0, 0, W as i32, 11, [0.10, 0.09, 0.30], 1.0);
        self.ren.center(2, &line, c);
    }

    fn menu(&mut self, x: i32, y: i32, step: i32, rows: &[(String, [f32; 3])]) {
        for (i, (s, c)) in rows.iter().enumerate() {
            let y = y + i as i32 * step;
            if i == self.sel {
                let bob = (self.clock / 10 % 2) as i32;
                self.ren.text(x - 9 + bob, y, ">", GOLD);
            }
            self.ren.text(x, y, s, if i == self.sel { *c } else { [c[0] * 0.75, c[1] * 0.75, c[2] * 0.8] });
        }
    }

    fn draw_title(&mut self) {
        self.ren.rect(0, 0, W as i32, H as i32, [0.05, 0.03, 0.18], 0.35);
        self.ren.big(26, "TILTBOUND", GOLD);
        self.ren.center(46, "A PINBALL ADVENTURE", WHITE);
        let start = if self.save.visited == 0 { "START GAME" } else { "CONTINUE" };
        let mut rows = vec![(start.to_string(), WHITE), ("HOW TO PLAY".into(), WHITE)];
        if self.save.keys != 0 {
            rows.push(("TIME ATTACK".into(), WHITE));
        }
        rows.push(("ERASE SAVE".into(), WHITE));
        self.ren.panel(66, 78, 108, 12 + rows.len() as i32 * 12);
        self.menu(86, 85, 12, &rows);
        if self.save.visited != 0 {
            let done = if self.save.finished { " - KING BEATEN" } else { "" };
            self.ren.center(62, &format!("[ {}/{TOTAL_STARS}  ] {}/5{done}", self.save.star_count(), self.save.keys.count_ones()), GOLD);
        }
    }

    fn draw_help(&mut self) {
        let page = HELP[self.help_page.min(HELP.len() - 1)];
        self.ren.panel(12, 14, 216, 132);
        for (i, l) in page.iter().enumerate() {
            self.ren.text(21, 22 + i as i32 * 11, l, if i == 0 { GOLD } else { WHITE });
        }
        self.ren.text(21, 134, &format!("PAGE {}/{}  SPACE: NEXT", self.help_page + 1, HELP.len()), DIM);
    }

    fn draw_races(&mut self) {
        self.ren.panel(14, 24, 212, 104);
        self.ren.center(31, "TIME ATTACK", GOLD);
        let rows: Vec<_> = (0..5)
            .map(|w| {
                if self.save.has_key(w) {
                    let t = self.save.best[w];
                    let t = if t == 0 { "-:--.--".into() } else { clock(t) };
                    (format!("{:<17}{t:>10}", WORLD_NAMES[w]), WHITE)
                } else {
                    (format!("{:<17}{:>10}", "???", "BEAT BOSS"), DIM)
                }
            })
            .collect();
        self.menu(36, 47, 12, &rows);
        self.ren.center(114, "REACH AND BEAT THE BOSS FAST", DIM);
    }

    fn draw_pause(&mut self) {
        self.ren.panel(18, 14, 204, 134);
        let name = self.sim.room.name;
        self.ren.center(20, name, GOLD);
        for (w, name) in WORLD_NAMES.iter().enumerate().take(5) {
            let y = 34 + w as i32 * 13;
            let key = self.save.has_key(w);
            self.ren.text(27, y, name, if key { GREEN } else { WHITE });
            self.ren.text(121, y, if key { "]" } else { "-" }, GOLD);
            for k in 0..6 {
                let id = world_start(w) + k;
                let x = 133 + k as i32 * 13;
                let seen = self.save.visited >> id & 1 == 1;
                let here = id == self.room && self.clock / 15 % 2 == 0;
                let edge = if here { WHITE } else if seen { [0.45, 0.42, 0.7] } else { [0.2, 0.18, 0.34] };
                self.ren.rect(x, y - 2, 11, 11, edge, 1.0);
                self.ren.rect(x + 1, y - 1, 9, 9, [0.10, 0.09, 0.22], 1.0);
                if self.save.has_star(id) {
                    self.ren.text(x + 3, y, "[", GOLD);
                } else if seen {
                    self.ren.text(x + 3, y, "-", DIM);
                }
            }
        }
        let arcade = (FIRST_MINI..ROOMS).filter(|&m| self.save.has_star(m)).count();
        self.ren.text(27, 100, &format!("ARCADE [ {arcade}/5   TOTAL [ {}/{TOTAL_STARS}", self.save.star_count()), WHITE);
        self.ren.text(27, 111, &format!("TENT: {}", room(self.tent).name), DIM);
        let quit = if self.race.is_some() { "QUIT RACE" } else { "SAVE AND QUIT" };
        self.menu(36, 123, 11, &[("RESUME".into(), WHITE), (quit.into(), WHITE)]);
    }

    fn draw_shop(&mut self) {
        self.ren.panel(22, 16, 196, 128);
        self.ren.center(22, "TRAVELING MERCHANT", GOLD);
        let have = self.save.coins;
        let mut rows: Vec<_> = ITEMS
            .iter()
            .map(|i| {
                let c = if have >= i.price() { WHITE } else { RED };
                (format!("{:<16}\\{:>3}", i.name(), i.price()), c)
            })
            .collect();
        rows.push(("LEAVE".into(), WHITE));
        self.menu(50, 36, 12, &rows);
        let blurb = ITEMS.get(self.sel).map_or("SAFE TRAVELS!", |i| i.blurb());
        self.ren.center(111, blurb, BLUE);
        let own = self.save.item.map_or("NOTHING", |i| i.name());
        self.ren.center(121, &format!("COINS {have}   HOLDING {own}"), DIM);
        self.ren.center(131, "YOU CAN CARRY ONE ITEM", DIM);
    }

    fn draw_arcade(&mut self) {
        self.ren.panel(22, 20, 196, 118);
        self.ren.center(27, "BLUE COIN ARCADE", GOLD);
        let mut rows: Vec<_> = (FIRST_MINI..ROOMS)
            .map(|m| {
                let s = if self.save.has_star(m) { "[" } else { " " };
                (format!("{:<20}{s}", room(m).name), WHITE)
            })
            .collect();
        rows.push(("LEAVE".into(), WHITE));
        self.menu(50, 42, 12, &rows);
        let c = if self.save.blue >= MINI_COST { BLUE } else { RED };
        self.ren.center(117, &format!("COSTS {MINI_COST} BLUE - YOU HAVE {}", self.save.blue), c);
        self.ren.center(127, "FIRST WIN EARNS A STAR", DIM);
    }

    fn draw_ending(&mut self) {
        self.ren.rect(0, 0, W as i32, H as i32, [0.05, 0.03, 0.18], 0.45);
        self.ren.big(30, "LEVEL AGAIN", GOLD);
        self.ren.center(56, "THE TILT KING HAS FALLEN", WHITE);
        self.ren.center(68, "AND THE TABLES STAND STRAIGHT.", WHITE);
        let n = self.save.star_count();
        self.ren.center(92, &format!("[ {n} OF {TOTAL_STARS}"), GOLD);
        let more = if n == TOTAL_STARS { "EVERY STAR FOUND. PERFECT!" } else { "MORE STARS ARE STILL OUT THERE" };
        self.ren.center(104, more, if n == TOTAL_STARS { GREEN } else { DIM });
        self.ren.center(132, "PRESS SPACE", WHITE);
    }
}

/// Formats 60 Hz frames as m:ss.cc.
pub fn clock(frames: u32) -> String {
    let cs = frames as u64 * 100 / 60;
    format!("{}:{:02}.{:02}", cs / 6000, cs / 100 % 60, cs % 100)
}

const HELP: [&[&str]; 3] = [
    &[
        "CONTROLS",
        "",
        "LEFT / Z    LEFT FLIPPER",
        "RIGHT / M   RIGHT FLIPPER",
        "UP          NUDGE THE TABLE",
        "SPACE       USE ITEM / OK",
        "ESC         MAP AND PAUSE",
        "",
        "NUDGE TOO MUCH AND YOU TILT.",
    ],
    &[
        "CLIMBING",
        "",
        "SHOOT THE BALL INTO DOORWAYS",
        "TO CLIMB. DRAIN, AND YOU DROP",
        "TO THE ROOM BELOW.",
        "SWITCHES AND FOES RESET.",
        "",
        "GATES MARKED [ NEED STARS.",
        "FIVE BOSS KEYS ] OPEN THE END.",
    ],
    &[
        "TREASURE",
        "",
        "\\ COINS BUY ONE ITEM AT THE",
        "STRIPED TENT. IT MOVES AROUND:",
        "THE MAP SHOWS WHERE.",
        "",
        "BLUE \\ PAY FOR THE ARCADE,",
        "LEFT DOOR OF PLUNGER PLAZA.",
        "GREEN HOLES LEAD TO ORANGE.",
    ],
];

#[cfg(test)]
mod tests {
    use super::*;

    fn game(save: Save) -> Game {
        let mut g = Game::new(save, 1);
        g.tick(0);
        g.tick(ACT);
        settle(&mut g);
        g
    }
    fn settle(g: &mut Game) {
        g.tick(0);
        while g.goto.is_some() || g.fade < FADE {
            g.tick(0);
        }
    }

    #[test]
    fn save_round_trips_and_rejects_junk() {
        let s = Save {
            stars: 0x5_1234_5678,
            keys: 21,
            coins: 321,
            blue: 7,
            item: Some(Item::Shock),
            visited: 0xFF_FFFF,
            best: [1, 2, 3, 4, 99999],
            finished: true,
        };
        assert_eq!(Save::from_bytes(&s.to_bytes()), Some(s.clone()));
        assert_eq!(Save::from_bytes(b"nope"), None);
        let mut b = s.to_bytes();
        b[0] = 0;
        assert_eq!(Save::from_bytes(&b), None);
    }

    #[test]
    fn there_are_35_stars_and_over_30_rooms() {
        let bits: std::collections::HashSet<_> = (0..ROOMS).filter_map(star_bit).collect();
        assert_eq!(bits.len() as u32, TOTAL_STARS);
        for id in 2..32 {
            let r = room(id);
            assert!(r.star.is_some() != r.boss.is_some(), "{} needs exactly one star source", r.name);
        }
        const { assert!(FIRST_MINI >= 30) };
        // Name and goal share one 40-character status bar.
        for id in 0..ROOMS {
            let mut g = Game::new(Save::default(), 1);
            g.load(id, Entry::Below);
            let line = format!("{} - {}", g.sim.room.name, g.goal_line());
            assert!(line.len() <= 40, "{line} is too long");
        }
    }

    /// Walks the door graph collecting every reachable star. Star gates must
    /// never need more than the player can have without the arcade.
    #[test]
    fn star_gates_never_lock_the_player_out() {
        let (mut stars, mut keys) = (0u32, 0);
        let mut seen = std::collections::HashSet::from([HUB]);
        loop {
            let before = seen.len();
            for id in seen.clone() {
                for d in room(id).doors {
                    let open = match d.cond {
                        Cond::Stars(n) => stars >= n,
                        Cond::Keys => keys == 5,
                        _ => true,
                    };
                    if open && d.to != ARCADE && seen.insert(d.to) {
                        stars += star_bit(d.to).is_some() as u32;
                        keys += (room(d.to).boss.is_some() && d.to != FINAL) as u32;
                    }
                }
            }
            if seen.len() == before {
                break;
            }
        }
        assert_eq!((seen.len(), stars, keys), (FIRST_MINI, 30, 5));
    }

    #[test]
    fn draining_drops_to_the_previous_room() {
        let mut g = game(Save::default());
        assert_eq!((g.mode, g.room), (Mode::Play, HUB));
        g.handle(Event::Enter(2));
        settle(&mut g);
        g.handle(Event::Enter(3));
        settle(&mut g);
        assert_eq!(g.room, 3);
        g.handle(Event::Drain);
        settle(&mut g);
        assert_eq!(g.room, 2);
        assert!(g.sim.balls[0].p.y < 30.0, "ball should fall out of the upper door");
        g.handle(Event::Drain);
        settle(&mut g);
        assert_eq!(g.room, HUB);
        let coins = g.save.coins;
        g.handle(Event::Drain);
        settle(&mut g);
        assert_eq!((g.room, g.save.coins), (HUB, coins - 5));
    }

    #[test]
    fn shop_stores_one_item_and_charges_for_it() {
        let mut g = game(Save { coins: 27, ..Save::default() });
        g.handle(Event::Tent);
        g.tick(0);
        g.tick(ACT);
        assert_eq!((g.mode, g.save.item, g.save.coins), (Mode::Play, Some(Item::Shrink), 17));
        g.tick(0);
        g.tick(ACT);
        assert_eq!(g.save.item, None);
        assert!(matches!(g.sim.power, Some((Item::Shrink, _))));
        g.save.coins = 9;
        g.handle(Event::Tent);
        assert_eq!(g.mode, Mode::Play, "an empty purse should not interrupt play");
        g.save.coins = 17;
        g.handle(Event::Tent);
        g.sel = 4;
        g.tick(0);
        g.tick(ACT);
        assert_eq!((g.mode, g.save.coins), (Mode::Shop, 17), "cannot afford the shockwave");
    }

    #[test]
    fn first_boss_gives_key_star_and_time_attack() {
        let mut g = game(Save::default());
        g.go(Goto::Room(7, Entry::Below));
        settle(&mut g);
        g.handle(Event::BossDown);
        assert!(g.save.has_key(0) && g.save.has_star(7));
        g.go(Goto::Races);
        settle(&mut g);
        assert_eq!(g.mode, Mode::Races);
        g.tick(ACT);
        settle(&mut g);
        assert_eq!((g.mode, g.room), (Mode::Play, 2));
        for _ in 0..30 {
            g.tick(0);
        }
        let stars = g.save.stars;
        g.handle(Event::BossDown);
        assert!(g.save.best[0] >= 30 && g.save.stars == stars);
    }

    #[test]
    fn arcade_costs_blue_coins_and_first_win_gives_a_star() {
        let mut g = game(Save { blue: 4, ..Save::default() });
        g.handle(Event::Enter(ARCADE));
        assert_eq!(g.mode, Mode::Arcade);
        g.tick(0);
        g.tick(ACT);
        settle(&mut g);
        assert_eq!((g.room, g.save.blue), (FIRST_MINI, 1));
        g.handle(Event::MiniWin);
        settle(&mut g);
        assert_eq!((g.room, g.save.star_count()), (HUB, 1));
    }

    #[test]
    fn every_screen_renders() {
        let mut g = game(Save { keys: 31, visited: !0 >> 25, ..Save::default() });
        for m in [Mode::Title, Mode::Help, Mode::Races, Mode::Play, Mode::Pause, Mode::Shop, Mode::Arcade, Mode::Ending] {
            g.mode = m;
            for sel in 0..g.rows() {
                g.sel = sel;
                g.render();
            }
        }
        assert!(g.ren.fb.iter().any(|&c| c != g.ren.fb[0]));
        assert_eq!(clock(3661), "1:01.01");
    }
}
