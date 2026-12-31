//! Every room in the game, described as data.
//!
//! Rooms share one frame: x runs 0..200 left to right, y runs 0 (far wall) to
//! ~176 (drain). The outer walls, funnel and flippers are the same everywhere;
//! `Room` holds what makes each one different.
use crate::math::*;

pub const PIVOT_X: f32 = 62.0;
pub const PIVOT_Y: f32 = 150.0;
pub const FUNNEL_Y: f32 = 112.0;
pub const CORNER: f32 = 22.0;
pub const DOOR_HALF: f32 = 12.0;

pub const ROOMS: usize = 39;
pub const HUB: usize = 0;
pub const HUB2: usize = 1;
pub const FINAL: usize = 33;
pub const FIRST_MINI: usize = 34;
/// Pseudo-room: the door opens the minigame menu instead of a table.
pub const ARCADE: usize = 100;
pub const TOTAL_STARS: u32 = 35;

pub const WORLD_NAMES: [&str; 7] = [
    "MOSSY MEADOW",
    "SUNSCORCH DUNES",
    "ICICLE HOLLOW",
    "SUNKEN REEF",
    "CLOCKWORK WORKS",
    "TILT CITADEL",
    "PLUNGER PLAZA",
];
pub const T_MEADOW: usize = 0;
pub const T_DESERT: usize = 1;
pub const T_ICE: usize = 2;
pub const T_OCEAN: usize = 3;
pub const T_CLOCK: usize = 4;
pub const T_CITADEL: usize = 5;
pub const T_HUB: usize = 6;

/// How a world changes the ball.
#[derive(Clone, Copy)]
pub struct Phys {
    pub gravity: f32,
    pub drag: f32,
    pub bounce: f32,
    pub grip: f32,
}
pub fn phys(theme: usize) -> Phys {
    let (gravity, drag, bounce, grip) = match theme {
        T_DESERT => (185.0, 0.22, 0.42, 0.30),
        T_ICE => (150.0, 0.0, 0.72, 0.02),
        T_OCEAN => (78.0, 0.62, 0.50, 0.10),
        T_CLOCK => (215.0, 0.08, 0.58, 0.20),
        T_CITADEL => (190.0, 0.08, 0.55, 0.18),
        _ => (180.0, 0.10, 0.52, 0.20),
    };
    Phys { gravity, drag, bounce, grip }
}

#[derive(Clone, Copy, PartialEq, Debug)]
pub enum Side {
    N,
    W,
    E,
}
/// What must be true for a door to open or a star to appear.
#[derive(Clone, Copy, PartialEq, Debug)]
pub enum Cond {
    Open,
    Switches,
    Foes,
    Crates,
    Stars(u32),
    Keys,
    Boss,
}
#[derive(Clone, Copy)]
pub struct Door {
    pub side: Side,
    pub at: f32,
    pub to: usize,
    pub cond: Cond,
}
impl Door {
    pub fn pos(&self) -> V2 {
        match self.side {
            Side::N => v(self.at, 0.0),
            Side::W => v(0.0, self.at),
            Side::E => v(200.0, self.at),
        }
    }
    /// Unit vector pointing into the room.
    pub fn inward(&self) -> V2 {
        match self.side {
            Side::N => v(0.0, 1.0),
            Side::W => v(1.0, 0.0),
            Side::E => v(-1.0, 0.0),
        }
    }
}
#[derive(Clone, Copy)]
pub struct Wall {
    pub a: V2,
    pub b: V2,
    pub kick: bool,
}
#[derive(Clone, Copy)]
pub struct Switch {
    pub p: V2,
    /// Floor pads are rolled over; targets are solid and must be struck.
    pub pad: bool,
}
#[derive(Clone, Copy)]
pub struct FoeSpec {
    pub a: V2,
    pub b: V2,
    pub hp: i32,
}
#[derive(Clone, Copy)]
pub struct Chute {
    pub from: V2,
    pub to: V2,
    pub shoot: V2,
}
#[derive(Clone, Copy, PartialEq)]
pub enum ZoneKind {
    /// Heavy drag.
    Sand,
    /// Constant push: wind, water current or conveyor.
    Push(f32, f32),
}
#[derive(Clone, Copy)]
pub struct Zone {
    pub min: V2,
    pub max: V2,
    pub kind: ZoneKind,
}
#[derive(Clone, Copy)]
pub struct Rotor {
    pub p: V2,
    pub len: f32,
    pub speed: f32,
}
#[derive(Clone, Copy, PartialEq, Debug)]
pub enum MiniKind {
    Coins,
    Targets,
    Foes,
    Bricks,
    Survive,
}
#[derive(Clone, Copy)]
pub struct Mini {
    pub kind: MiniKind,
    pub secs: f32,
    pub goal: u32,
}

#[derive(Clone)]
pub struct Room {
    pub id: usize,
    pub name: &'static str,
    pub theme: usize,
    pub walls: Vec<Wall>,
    pub bumpers: Vec<V2>,
    pub doors: Vec<Door>,
    pub switches: Vec<Switch>,
    pub foes: Vec<FoeSpec>,
    pub coins: Vec<V2>,
    pub blue: Option<V2>,
    pub star: Option<(V2, Cond)>,
    pub chutes: Vec<Chute>,
    pub zones: Vec<Zone>,
    pub rotors: Vec<Rotor>,
    pub crates: Vec<V2>,
    pub tent: Option<V2>,
    pub boss: Option<usize>,
    pub mini: Option<Mini>,
}

impl Room {
    fn new(id: usize, name: &'static str, theme: usize) -> Room {
        Room {
            id,
            name,
            theme,
            walls: vec![],
            bumpers: vec![],
            doors: vec![],
            switches: vec![],
            foes: vec![],
            coins: vec![],
            blue: None,
            star: None,
            chutes: vec![],
            zones: vec![],
            rotors: vec![],
            crates: vec![],
            tent: None,
            boss: None,
            mini: None,
        }
    }
    fn door(mut self, side: Side, at: f32, to: usize, cond: Cond) -> Self {
        self.doors.push(Door { side, at, to, cond });
        self
    }
    fn n(self, at: f32, to: usize, cond: Cond) -> Self {
        self.door(Side::N, at, to, cond)
    }
    fn w(self, at: f32, to: usize, cond: Cond) -> Self {
        self.door(Side::W, at, to, cond)
    }
    fn e(self, at: f32, to: usize, cond: Cond) -> Self {
        self.door(Side::E, at, to, cond)
    }
    fn wall(mut self, x1: f32, y1: f32, x2: f32, y2: f32) -> Self {
        self.walls.push(Wall { a: v(x1, y1), b: v(x2, y2), kick: false });
        self
    }
    fn kick(mut self, x1: f32, y1: f32, x2: f32, y2: f32) -> Self {
        self.walls.push(Wall { a: v(x1, y1), b: v(x2, y2), kick: true });
        self
    }
    fn bump(mut self, x: f32, y: f32) -> Self {
        self.bumpers.push(v(x, y));
        self
    }
    fn pad(mut self, x: f32, y: f32) -> Self {
        self.switches.push(Switch { p: v(x, y), pad: true });
        self
    }
    fn tgt(mut self, x: f32, y: f32) -> Self {
        self.switches.push(Switch { p: v(x, y), pad: false });
        self
    }
    fn foe(mut self, x1: f32, y1: f32, x2: f32, y2: f32, hp: i32) -> Self {
        self.foes.push(FoeSpec { a: v(x1, y1), b: v(x2, y2), hp });
        self
    }
    fn coins(mut self, x1: f32, y1: f32, x2: f32, y2: f32, n: usize) -> Self {
        for i in 0..n {
            let t = if n == 1 { 0.0 } else { i as f32 / (n - 1) as f32 };
            self.coins.push(v(mix(x1, x2, t), mix(y1, y2, t)));
        }
        self
    }
    fn blue(mut self, x: f32, y: f32) -> Self {
        self.blue = Some(v(x, y));
        self
    }
    fn star(mut self, x: f32, y: f32, c: Cond) -> Self {
        self.star = Some((v(x, y), c));
        self
    }
    fn chute(mut self, from: (f32, f32), to: (f32, f32), shoot: (f32, f32)) -> Self {
        self.chutes.push(Chute {
            from: v(from.0, from.1),
            to: v(to.0, to.1),
            shoot: v(shoot.0, shoot.1),
        });
        self
    }
    fn zone(mut self, x0: f32, y0: f32, x1: f32, y1: f32, kind: ZoneKind) -> Self {
        self.zones.push(Zone { min: v(x0, y0), max: v(x1, y1), kind });
        self
    }
    fn rotor(mut self, x: f32, y: f32, len: f32, speed: f32) -> Self {
        self.rotors.push(Rotor { p: v(x, y), len, speed });
        self
    }
    fn crates(mut self, list: &[(f32, f32)]) -> Self {
        self.crates.extend(list.iter().map(|c| v(c.0, c.1)));
        self
    }
    fn tent(mut self, x: f32, y: f32) -> Self {
        self.tent = Some(v(x, y));
        self
    }
    fn boss(mut self, k: usize) -> Self {
        self.boss = Some(k);
        self
    }
    fn mini(mut self, kind: MiniKind, secs: f32, goal: u32) -> Self {
        self.mini = Some(Mini { kind, secs, goal });
        self
    }
}

/// First room of world `w`.
pub fn world_start(w: usize) -> usize {
    2 + w * 6
}
/// World index for the 30 world rooms, `None` for hubs, finale and minigames.
pub fn world_of(id: usize) -> Option<usize> {
    (2..32).contains(&id).then(|| (id - 2) / 6)
}
/// Bit used for the star found in a room or minigame.
pub fn star_bit(id: usize) -> Option<u32> {
    match id {
        2..=31 => Some(id as u32 - 2),
        34..=38 => Some(id as u32 - 4),
        _ => None,
    }
}

pub fn room(id: usize) -> Room {
    use Cond::*;
    use ZoneKind::*;
    let r = |name, theme| Room::new(id, name, theme);
    match id {
        // ---- Hub -------------------------------------------------------
        0 => r("PLUNGER PLAZA", T_HUB)
            .n(50.0, 2, Open)
            .n(150.0, 8, Stars(4))
            .n(100.0, 1, Stars(6))
            .w(62.0, ARCADE, Open)
            .bump(100.0, 62.0)
            .wall(75.0, 14.0, 75.0, 30.0)
            .wall(125.0, 14.0, 125.0, 30.0)
            .coins(35.0, 88.0, 75.0, 98.0, 3)
            .coins(125.0, 98.0, 165.0, 88.0, 3)
            .tent(176.0, 62.0),
        1 => r("UPPER COURT", T_HUB)
            .w(60.0, 14, Stars(9))
            .e(60.0, 20, Stars(14))
            .n(60.0, 26, Stars(19))
            .n(140.0, 32, Keys)
            .bump(100.0, 40.0)
            .bump(70.0, 75.0)
            .bump(130.0, 75.0)
            .coins(80.0, 18.0, 120.0, 18.0, 4),

        // ---- World 1: Mossy Meadow --------------------------------------
        2 => r("MEADOW GATE", T_MEADOW)
            .n(100.0, 3, Open)
            .w(62.0, 4, Switches)
            .pad(42.0, 34.0)
            .pad(158.0, 34.0)
            .bump(68.0, 66.0)
            .bump(132.0, 66.0)
            .star(180.0, 66.0, Open)
            .wall(160.0, 78.0, 176.0, 86.0)
            .coins(80.0, 30.0, 120.0, 30.0, 4)
            .tent(24.0, 98.0),
        3 => r("BEETLE LANE", T_MEADOW)
            .n(60.0, 5, Foes)
            .e(58.0, 4, Open)
            .foe(40.0, 40.0, 90.0, 40.0, 1)
            .foe(110.0, 40.0, 160.0, 40.0, 1)
            .foe(60.0, 72.0, 140.0, 72.0, 1)
            .star(140.0, 18.0, Foes)
            .wall(100.0, 12.0, 100.0, 28.0)
            .coins(30.0, 60.0, 30.0, 90.0, 3)
            .blue(172.0, 28.0),
        4 => r("HEDGE MAZE", T_MEADOW)
            .n(100.0, 5, Switches)
            .wall(62.0, 32.0, 84.0, 32.0)
            .wall(116.0, 32.0, 138.0, 32.0)
            .wall(30.0, 60.0, 62.0, 68.0)
            .wall(138.0, 68.0, 170.0, 60.0)
            .tgt(40.0, 24.0)
            .tgt(160.0, 24.0)
            .tgt(100.0, 62.0)
            .star(73.0, 18.0, Open)
            .coins(116.0, 18.0, 140.0, 18.0, 3)
            .coins(40.0, 86.0, 70.0, 92.0, 3),
        5 => r("WINDMILL GREEN", T_MEADOW)
            .n(100.0, 6, Open)
            .w(48.0, 7, Stars(3))
            .rotor(100.0, 50.0, 22.0, 1.6)
            .tgt(38.0, 82.0)
            .tgt(162.0, 82.0)
            .star(162.0, 34.0, Switches)
            .bump(55.0, 24.0)
            .bump(145.0, 60.0)
            .coins(75.0, 86.0, 125.0, 86.0, 4)
            .blue(180.0, 50.0)
            .tent(24.0, 100.0),
        6 => r("CRATE ORCHARD", T_MEADOW)
            .n(100.0, 7, Stars(3))
            .crates(&[(55.0, 40.0), (75.0, 40.0), (125.0, 40.0), (145.0, 40.0), (65.0, 58.0), (135.0, 58.0)])
            .star(100.0, 46.0, Crates)
            .chute((22.0, 60.0), (178.0, 40.0), (-90.0, 20.0))
            .bump(100.0, 78.0)
            .coins(165.0, 60.0, 165.0, 90.0, 4),
        7 => r("BRAMBLEHOG'S DEN", T_MEADOW)
            .n(100.0, HUB, Boss)
            .boss(0)
            .bump(24.0, 76.0)
            .bump(176.0, 76.0),

        // ---- World 2: Sunscorch Dunes ------------------------------------
        8 => r("DUNE DOORSTEP", T_DESERT)
            .n(60.0, 9, Open)
            .e(56.0, 10, Switches)
            .zone(70.0, 36.0, 130.0, 72.0, Sand)
            .tgt(100.0, 22.0)
            .tgt(30.0, 50.0)
            .star(100.0, 54.0, Switches)
            .wall(140.0, 24.0, 158.0, 36.0)
            .coins(40.0, 80.0, 60.0, 95.0, 3)
            .coins(140.0, 95.0, 160.0, 80.0, 3)
            .tent(176.0, 98.0),
        9 => r("CACTUS ROW", T_DESERT)
            .n(140.0, 11, Foes)
            .w(60.0, 10, Open)
            .foe(50.0, 30.0, 50.0, 70.0, 1)
            .foe(100.0, 70.0, 100.0, 30.0, 2)
            .foe(150.0, 30.0, 150.0, 70.0, 1)
            .wall(75.0, 34.0, 75.0, 56.0)
            .wall(125.0, 34.0, 125.0, 56.0)
            .star(100.0, 16.0, Open)
            .coins(170.0, 40.0, 170.0, 90.0, 4)
            .blue(24.0, 90.0),
        10 => r("BURIED COURT", T_DESERT)
            .n(100.0, 11, Switches)
            .zone(24.0, 24.0, 76.0, 76.0, Sand)
            .zone(124.0, 24.0, 176.0, 76.0, Sand)
            .pad(50.0, 50.0)
            .pad(150.0, 50.0)
            .crates(&[(82.0, 30.0), (100.0, 30.0), (118.0, 30.0)])
            .star(180.0, 32.0, Crates)
            .bump(100.0, 70.0)
            .coins(30.0, 90.0, 60.0, 104.0, 4),
        11 => r("SCORPION PIT", T_DESERT)
            .n(100.0, 12, Foes)
            .e(48.0, 13, Stars(8))
            .foe(40.0, 34.0, 160.0, 34.0, 1)
            .foe(160.0, 54.0, 40.0, 54.0, 1)
            .foe(50.0, 76.0, 150.0, 76.0, 1)
            .star(24.0, 40.0, Foes)
            .kick(24.0, 86.0, 40.0, 98.0)
            .kick(176.0, 86.0, 160.0, 98.0)
            .coins(60.0, 18.0, 140.0, 18.0, 5)
            .tent(24.0, 64.0),
        12 => r("MIRAGE STEPS", T_DESERT)
            .n(100.0, 13, Stars(8))
            .wall(40.0, 74.0, 66.0, 74.0)
            .wall(134.0, 74.0, 160.0, 74.0)
            .wall(64.0, 44.0, 86.0, 44.0)
            .wall(114.0, 44.0, 136.0, 44.0)
            .zone(66.0, 80.0, 134.0, 112.0, Push(0.0, -110.0))
            .chute((26.0, 40.0), (150.0, 24.0), (-70.0, 40.0))
            .tgt(75.0, 28.0)
            .tgt(125.0, 28.0)
            .star(178.0, 44.0, Switches)
            .coins(44.0, 62.0, 62.0, 62.0, 3)
            .blue(147.0, 62.0),
        13 => r("TOMB OF KHEPRUM", T_DESERT)
            .n(100.0, HUB, Boss)
            .boss(1)
            .zone(76.0, 82.0, 124.0, 106.0, Sand),

        // ---- World 3: Icicle Hollow -------------------------------------
        14 => r("FROZEN PORCH", T_ICE)
            .n(140.0, 15, Open)
            .w(56.0, 16, Switches)
            .bump(70.0, 40.0)
            .bump(100.0, 62.0)
            .pad(100.0, 24.0)
            .pad(170.0, 50.0)
            .star(38.0, 28.0, Switches)
            .coins(50.0, 90.0, 80.0, 100.0, 3)
            .coins(120.0, 100.0, 150.0, 90.0, 3)
            .tent(176.0, 98.0),
        15 => r("SNOWBIRD SLIDE", T_ICE)
            .n(60.0, 17, Foes)
            .w(60.0, 16, Open)
            .foe(50.0, 50.0, 150.0, 30.0, 1)
            .foe(150.0, 60.0, 50.0, 76.0, 1)
            .wall(90.0, 14.0, 110.0, 40.0)
            .star(170.0, 36.0, Foes)
            .bump(176.0, 74.0)
            .coins(60.0, 24.0, 60.0, 60.0, 4)
            .blue(130.0, 18.0),
        16 => r("ICICLE GALLERY", T_ICE)
            .n(100.0, 17, Switches)
            .wall(50.0, 20.0, 50.0, 46.0)
            .wall(83.0, 20.0, 83.0, 40.0)
            .wall(117.0, 20.0, 117.0, 40.0)
            .wall(150.0, 20.0, 150.0, 46.0)
            .tgt(66.0, 20.0)
            .tgt(134.0, 20.0)
            .star(32.0, 36.0, Open)
            .rotor(100.0, 74.0, 16.0, -1.8)
            .coins(166.0, 40.0, 180.0, 80.0, 4),
        17 => r("GLACIER VAULT", T_ICE)
            .n(100.0, 18, Crates)
            .e(48.0, 19, Stars(13))
            .crates(&[
                (76.0, 26.0),
                (92.0, 30.0),
                (108.0, 30.0),
                (124.0, 26.0),
                (84.0, 46.0),
                (100.0, 48.0),
                (116.0, 46.0),
            ])
            .star(100.0, 16.0, Crates)
            .bump(36.0, 50.0)
            .bump(160.0, 80.0)
            .coins(40.0, 84.0, 70.0, 92.0, 3)
            .blue(30.0, 30.0)
            .tent(24.0, 92.0),
        18 => r("BLIZZARD BRIDGE", T_ICE)
            .n(60.0, 19, Stars(13))
            .zone(20.0, 30.0, 180.0, 56.0, Push(75.0, 0.0))
            .zone(20.0, 62.0, 180.0, 88.0, Push(-75.0, 0.0))
            .wall(70.0, 59.0, 130.0, 59.0)
            .foe(60.0, 44.0, 140.0, 44.0, 2)
            .star(28.0, 42.0, Foes)
            .coins(90.0, 18.0, 160.0, 18.0, 5),
        19 => r("FROSTMAW'S LEDGE", T_ICE)
            .n(100.0, HUB, Boss)
            .boss(2)
            .bump(22.0, 50.0)
            .bump(178.0, 50.0),

        // ---- World 4: Sunken Reef -----------------------------------------
        20 => r("TIDE POOL", T_OCEAN)
            .n(60.0, 21, Open)
            .n(140.0, 22, Switches)
            .zone(84.0, 30.0, 116.0, 110.0, Push(0.0, -70.0))
            .tgt(30.0, 40.0)
            .tgt(170.0, 40.0)
            .star(100.0, 18.0, Switches)
            .bump(60.0, 62.0)
            .bump(140.0, 62.0)
            .coins(40.0, 86.0, 70.0, 98.0, 3)
            .tent(176.0, 92.0),
        21 => r("JELLY DRIFT", T_OCEAN)
            .n(100.0, 23, Foes)
            .e(56.0, 22, Open)
            .foe(50.0, 26.0, 50.0, 80.0, 1)
            .foe(100.0, 80.0, 100.0, 34.0, 1)
            .foe(150.0, 26.0, 150.0, 80.0, 1)
            .star(24.0, 52.0, Foes)
            .coins(65.0, 40.0, 85.0, 40.0, 3)
            .coins(115.0, 40.0, 135.0, 40.0, 3)
            .blue(172.0, 84.0),
        22 => r("CORAL CHUTES", T_OCEAN)
            .n(100.0, 23, Switches)
            .chute((40.0, 70.0), (164.0, 24.0), (-40.0, 30.0))
            .chute((160.0, 70.0), (36.0, 24.0), (40.0, 30.0))
            .wall(70.0, 24.0, 86.0, 44.0)
            .wall(130.0, 24.0, 114.0, 44.0)
            .pad(36.0, 40.0)
            .pad(164.0, 40.0)
            .star(100.0, 62.0, Switches)
            .coins(70.0, 86.0, 130.0, 86.0, 5),
        23 => r("WHIRLPOOL WALTZ", T_OCEAN)
            .n(60.0, 24, Open)
            .n(140.0, 25, Stars(18))
            .zone(24.0, 24.0, 100.0, 52.0, Push(60.0, 0.0))
            .zone(100.0, 24.0, 176.0, 52.0, Push(0.0, 60.0))
            .zone(100.0, 52.0, 176.0, 84.0, Push(-60.0, 0.0))
            .zone(24.0, 52.0, 100.0, 84.0, Push(0.0, -60.0))
            .rotor(100.0, 52.0, 18.0, 1.4)
            .tgt(28.0, 30.0)
            .tgt(172.0, 78.0)
            .star(172.0, 32.0, Switches)
            .coins(60.0, 96.0, 140.0, 96.0, 5)
            .blue(30.0, 80.0)
            .tent(24.0, 104.0),
        24 => r("SHIPWRECK HOLD", T_OCEAN)
            .n(100.0, 25, Stars(18))
            .crates(&[(60.0, 30.0), (76.0, 36.0), (124.0, 36.0), (140.0, 30.0)])
            .wall(34.0, 60.0, 70.0, 74.0)
            .wall(166.0, 60.0, 130.0, 74.0)
            .foe(80.0, 56.0, 120.0, 56.0, 2)
            .star(100.0, 30.0, Crates)
            .coins(30.0, 44.0, 44.0, 52.0, 3)
            .coins(156.0, 52.0, 170.0, 44.0, 3),
        25 => r("ABYSS OF INKERTON", T_OCEAN)
            .n(100.0, HUB, Boss)
            .boss(3)
            .zone(20.0, 88.0, 180.0, 108.0, Push(0.0, -35.0)),

        // ---- World 5: Clockwork Works ---------------------------------------
        26 => r("GEAR FOYER", T_CLOCK)
            .n(100.0, 27, Open)
            .w(56.0, 28, Switches)
            .rotor(60.0, 40.0, 17.0, 2.2)
            .rotor(140.0, 40.0, 17.0, -2.2)
            .tgt(100.0, 48.0)
            .tgt(176.0, 80.0)
            .star(26.0, 32.0, Switches)
            .coins(80.0, 80.0, 120.0, 80.0, 4)
            .tent(24.0, 98.0),
        27 => r("CONVEYOR HALL", T_CLOCK)
            .n(150.0, 29, Foes)
            .e(60.0, 28, Open)
            .zone(24.0, 28.0, 176.0, 46.0, Push(-150.0, 0.0))
            .zone(24.0, 64.0, 176.0, 82.0, Push(150.0, 0.0))
            .foe(50.0, 37.0, 150.0, 37.0, 1)
            .foe(150.0, 73.0, 50.0, 73.0, 1)
            .foe(60.0, 55.0, 140.0, 55.0, 2)
            .star(40.0, 18.0, Foes)
            .coins(80.0, 18.0, 125.0, 18.0, 4)
            .blue(24.0, 96.0),
        28 => r("PISTON PASS", T_CLOCK)
            .n(60.0, 29, Switches)
            .kick(80.0, 30.0, 80.0, 52.0)
            .kick(120.0, 30.0, 120.0, 52.0)
            .kick(28.0, 78.0, 50.0, 90.0)
            .kick(172.0, 78.0, 150.0, 90.0)
            .tgt(100.0, 20.0)
            .tgt(30.0, 46.0)
            .tgt(170.0, 46.0)
            .star(100.0, 36.0, Switches)
            .bump(100.0, 76.0)
            .coins(140.0, 18.0, 160.0, 30.0, 3),
        29 => r("MAINSPRING", T_CLOCK)
            .n(100.0, 30, Crates)
            .w(46.0, 31, Stars(23))
            .rotor(100.0, 46.0, 24.0, -2.6)
            .crates(&[(50.0, 28.0), (150.0, 28.0), (50.0, 66.0), (150.0, 66.0)])
            .star(176.0, 46.0, Crates)
            .chute((178.0, 88.0), (30.0, 80.0), (50.0, -140.0))
            .coins(80.0, 90.0, 120.0, 90.0, 4)
            .blue(60.0, 48.0)
            .tent(24.0, 104.0),
        30 => r("ESCAPEMENT", T_CLOCK)
            .n(140.0, 31, Stars(23))
            .rotor(50.0, 56.0, 15.0, 2.4)
            .rotor(100.0, 40.0, 15.0, -2.4)
            .rotor(150.0, 56.0, 15.0, 2.4)
            .foe(30.0, 84.0, 170.0, 84.0, 2)
            .tgt(60.0, 20.0)
            .tgt(178.0, 36.0)
            .star(26.0, 34.0, Switches)
            .coins(80.0, 62.0, 120.0, 62.0, 3),
        31 => r("GRAND TICKTOCK", T_CLOCK)
            .n(100.0, HUB, Boss)
            .boss(4)
            .kick(22.0, 74.0, 40.0, 86.0)
            .kick(178.0, 74.0, 160.0, 86.0),

        // ---- Finale -----------------------------------------------------
        32 => r("CITADEL GATE", T_CITADEL)
            .n(100.0, FINAL, Stars(25))
            .rotor(60.0, 50.0, 15.0, 2.0)
            .rotor(140.0, 50.0, 15.0, -2.0)
            .foe(70.0, 76.0, 130.0, 76.0, 2)
            .bump(100.0, 44.0)
            .coins(30.0, 30.0, 30.0, 80.0, 5)
            .coins(170.0, 30.0, 170.0, 80.0, 5)
            .tent(24.0, 98.0),
        33 => r("THRONE OF THE TILT KING", T_CITADEL)
            .boss(5)
            .bump(22.0, 66.0)
            .bump(178.0, 66.0),

        // ---- Arcade minigames -------------------------------------------
        34 => r("COIN RUSH", T_MEADOW)
            .bump(60.0, 50.0)
            .bump(140.0, 50.0)
            .bump(100.0, 34.0)
            .coins(30.0, 28.0, 170.0, 28.0, 8)
            .coins(30.0, 66.0, 170.0, 66.0, 8)
            .coins(45.0, 90.0, 155.0, 90.0, 8)
            .mini(MiniKind::Coins, 45.0, 18),
        35 => r("TARGET TEMPEST", T_DESERT)
            .tgt(40.0, 24.0)
            .tgt(80.0, 18.0)
            .tgt(120.0, 18.0)
            .tgt(160.0, 24.0)
            .tgt(24.0, 60.0)
            .tgt(176.0, 60.0)
            .tgt(100.0, 48.0)
            .mini(MiniKind::Targets, 50.0, 7),
        36 => r("SNOWBIRD SCRAMBLE", T_ICE)
            .foe(40.0, 30.0, 160.0, 30.0, 1)
            .foe(160.0, 50.0, 40.0, 50.0, 1)
            .foe(60.0, 72.0, 140.0, 72.0, 1)
            .mini(MiniKind::Foes, 45.0, 12),
        37 => r("REEF BREAKER", T_OCEAN)
            .crates(&[
                (52.0, 24.0),
                (68.0, 24.0),
                (84.0, 24.0),
                (100.0, 24.0),
                (116.0, 24.0),
                (132.0, 24.0),
                (148.0, 24.0),
                (60.0, 40.0),
                (76.0, 40.0),
                (92.0, 40.0),
                (108.0, 40.0),
                (124.0, 40.0),
                (140.0, 40.0),
            ])
            .mini(MiniKind::Bricks, 75.0, 13),
        38 => r("OVERCLOCK", T_CLOCK)
            .rotor(100.0, 46.0, 20.0, 2.8)
            .bump(50.0, 40.0)
            .bump(150.0, 40.0)
            .kick(28.0, 80.0, 48.0, 92.0)
            .kick(172.0, 80.0, 152.0, 92.0)
            .mini(MiniKind::Survive, 25.0, 25),
        _ => panic!("no room {id}"),
    }
}
