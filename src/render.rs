//! Software renderer: a 240x160, 15-bit picture like the GBA's.
//!
//! Each room is built once as a height field and ray-marched into a still
//! picture with baked light and shadow (the "pre-rendered" look). Moving things
//! are small signed-distance models drawn over it each frame, tested against the
//! stored depth so they pass behind walls correctly.
use crate::math::*;
use crate::rooms::*;
use crate::sim::*;

pub const W: usize = 240;
pub const H: usize = 160;
type Col = [f32; 3];

const FOCAL: f32 = 307.0;
const DIST: f32 = 330.0;
const SIN: f32 = 0.848_05;
const COS: f32 = 0.529_92;
const MID_Y: f32 = 80.0;
const CAM: V3 = v3(100.0, 88.0 + DIST * COS, DIST * SIN);
const FWD: V3 = v3(0.0, -COS, -SIN);
const LIGHT: V3 = v3(-0.445, 0.395, 0.803);

// Height field: half-unit cells covering the table and the scenery around it.
const CELL: f32 = 0.5;
const X0: f32 = -60.0;
const Y0: f32 = -44.0;
const NX: usize = 640;
const NY: usize = 490;
const TOP: f32 = 30.0;
const LOW: f32 = -6.0;

#[derive(Clone, Copy, PartialEq)]
enum Mat {
    Floor,
    Wall,
    Ground,
    Leaf,
    Rock,
    Metal,
    /// Which of the three roof colours a house got.
    Roof(u8),
    Plaster,
    Dark,
    Gold,
    Ring,
    Exit,
    Kick,
}

pub struct Renderer {
    pub fb: Vec<u32>,
    col: Vec<Col>,
    z: Vec<f32>,
    bg: Vec<Col>,
    bg_z: Vec<f32>,
    height: Vec<f32>,
    mat: Vec<Mat>,
    theme: usize,
}

fn hash(x: i32, y: i32) -> f32 {
    let mut h = (x.wrapping_mul(374_761_393) ^ y.wrapping_mul(668_265_263)) as u32;
    h = (h ^ (h >> 13)).wrapping_mul(1_274_126_177);
    ((h ^ (h >> 16)) & 0xffff) as f32 / 65535.0
}
fn noise(x: f32, y: f32) -> f32 {
    let (xi, yi) = (x.floor(), y.floor());
    let (fx, fy) = (smooth(0.0, 1.0, x - xi), smooth(0.0, 1.0, y - yi));
    let (i, j) = (xi as i32, yi as i32);
    mix(
        mix(hash(i, j), hash(i + 1, j), fx),
        mix(hash(i, j + 1), hash(i + 1, j + 1), fx),
        fy,
    )
}
fn blend(a: Col, b: Col, t: f32) -> Col {
    [mix(a[0], b[0], t), mix(a[1], b[1], t), mix(a[2], b[2], t)]
}
fn lit(c: Col, k: f32, add: f32) -> Col {
    [c[0] * k + add, c[1] * k + add, c[2] * k + add]
}
/// Signed distance to a five-pointed star of radius `r`, point towards +y.
fn star2(x: f32, y: f32, r: f32) -> f32 {
    let (k1, k2) = (v(0.809_017, -0.587_785), v(-0.809_017, -0.587_785));
    let mut p = v(x.abs(), y);
    p -= k1 * (2.0 * k1.dot(p).max(0.0));
    p -= k2 * (2.0 * k2.dot(p).max(0.0));
    p = v(p.x.abs(), p.y - r);
    let ba = v(0.587_785, 0.809_017) * 0.48 - v(0.0, 1.0);
    let h = (p.dot(ba) / ba.dot(ba)).clamp(0.0, r);
    (p - ba * h).len() * (p.y * ba.x - p.x * ba.y).signum()
}
fn extrude(d: f32, z: f32, half: f32) -> f32 {
    let (a, b) = (d, z.abs() - half);
    a.max(b).min(0.0) + v(a.max(0.0), b.max(0.0)).len()
}
fn sph(p: V3, c: V3, r: f32) -> f32 {
    (p - c).len() - r
}
fn cap(p: V3, a: V3, b: V3, r: f32) -> f32 {
    let ab = b - a;
    let t = ((p - a).dot(ab) / ab.dot(ab)).clamp(0.0, 1.0);
    (p - a - ab * t).len() - r
}
fn cuboid(p: V3, half: V3, round: f32) -> f32 {
    let q = v3(p.x.abs() - half.x + round, p.y.abs() - half.y + round, p.z.abs() - half.z + round);
    let out = v3(q.x.max(0.0), q.y.max(0.0), q.z.max(0.0)).len();
    out + q.x.max(q.y).max(q.z).min(0.0) - round
}
type Hit = (f32, Col);
fn join(a: Hit, d: f32, c: Col) -> Hit {
    if d < a.0 {
        (d, c)
    } else {
        a
    }
}
fn turn(p: V3, a: f32) -> V3 {
    let (s, c) = a.sin_cos();
    v3(p.x * c + p.y * s, p.y * c - p.x * s, p.z)
}
/// Two cartoon eyes on the camera-facing side of a head.
fn eyes(h: Hit, p: V3, c: V3, gap: f32, r: f32) -> Hit {
    let q = v3((p.x - c.x).abs() - gap, p.y - c.y, p.z - c.z);
    let h = join(h, q.len() - r, [0.98, 0.98, 0.98]);
    join(h, sph(q, v3(0.0, r * 0.62, r * 0.35), r * 0.55), [0.05, 0.05, 0.1])
}

const WHITE: Col = [1.0, 1.0, 1.0];
const GOLD: Col = [1.0, 0.8, 0.18];
const RED: Col = [0.92, 0.2, 0.18];

pub fn project(p: V3) -> (f32, f32, f32) {
    let d = p - CAM;
    let t = d.dot(FWD);
    let up = d.y * -SIN + d.z * COS;
    (120.0 + FOCAL * d.x / t, MID_Y - FOCAL * up / t, t)
}
/// Ray through a pixel, scaled so that its parameter is view depth.
fn ray(sx: f32, sy: f32) -> V3 {
    let (a, b) = ((sx - 120.0) / FOCAL, (MID_Y - sy) / FOCAL);
    v3(a, FWD.y - b * SIN, FWD.z + b * COS)
}

fn inside(p: V2) -> bool {
    let edge = (p.x.min(200.0 - p.x)).min(p.y);
    let corner = p.x.min(200.0 - p.x) + p.y > CORNER;
    let k = (PIVOT_Y - FUNNEL_Y) / PIVOT_X;
    let floor = FUNNEL_Y + p.x.min(200.0 - p.x) * k;
    let drain = p.x > PIVOT_X && p.x < 200.0 - PIVOT_X;
    edge > 0.0 && corner && (p.y < floor || drain)
}

impl Default for Renderer {
    fn default() -> Self {
        Self::new()
    }
}

impl Renderer {
    pub fn new() -> Renderer {
        Renderer {
            fb: vec![0; W * H],
            col: vec![[0.0; 3]; W * H],
            z: vec![0.0; W * H],
            bg: vec![[0.0; 3]; W * H],
            bg_z: vec![0.0; W * H],
            height: vec![0.0; NX * NY],
            mat: vec![Mat::Floor; NX * NY],
            theme: 0,
        }
    }

    // ---- Height-field modelling --------------------------------------------

    fn stamp(&mut self, c: V2, reach: f32, cut: bool, f: impl Fn(V2) -> Option<(f32, Mat)>) {
        let ix = |x: f32| (((x - X0) / CELL).max(0.0) as usize).min(NX);
        let iy = |y: f32| (((y - Y0) / CELL).max(0.0) as usize).min(NY);
        for j in iy(c.y - reach)..iy(c.y + reach + CELL) {
            for i in ix(c.x - reach)..ix(c.x + reach + CELL) {
                let p = v(X0 + i as f32 * CELL, Y0 + j as f32 * CELL);
                if let Some((h, m)) = f(p) {
                    let k = j * NX + i;
                    if cut || h > self.height[k] {
                        self.height[k] = h;
                        self.mat[k] = m;
                    }
                }
            }
        }
    }
    fn bar(&mut self, a: V2, b: V2, r: f32, h: f32, m: Mat) {
        self.stamp((a + b) * 0.5, (b - a).len() * 0.5 + r, false, |p| {
            let d = r - (p - closest(a, b, p).0).len();
            let bevel = (1.4 - d).max(0.0);
            (d > 0.0).then_some((h - bevel * bevel * 0.9, m))
        });
    }
    fn dome(&mut self, c: V2, r: f32, h: f32, m: Mat) {
        self.stamp(c, r, false, |p| {
            let k = 1.0 - (p - c).dot(p - c) / (r * r);
            (k > 0.0).then(|| (h * k.sqrt(), m))
        });
    }
    fn cone(&mut self, c: V2, r: f32, h: f32, m: Mat) {
        self.stamp(c, r, false, |p| {
            let k = 1.0 - (p - c).len() / r;
            (k > 0.0).then_some((h * k, m))
        });
    }
    fn gear(&mut self, c: V2, r: f32, h: f32, m: Mat) {
        self.stamp(c, r, false, |p| {
            let d = p - c;
            let tooth = if (d.y.atan2(d.x) * 10.0 / std::f32::consts::TAU).rem_euclid(1.0) < 0.5 { r } else { r * 0.8 };
            let l = d.len();
            (l < tooth).then_some((if l < r * 0.25 { h + 3.0 } else { h }, m))
        });
    }
    fn house(&mut self, c: V2, s: f32, h: f32, paint: u8) {
        self.stamp(c, s * 1.2, false, |p| {
            let d = (p.x - c.x).abs().max((p.y - c.y).abs());
            if d < s * 0.85 {
                Some((h + (s - d) * 0.9, Mat::Roof(paint)))
            } else {
                (d < s).then_some((h * 0.8, Mat::Plaster))
            }
        });
    }

    fn scenery(&mut self, room: &Room) {
        let mut rng = Rng::new(room.id as u32 * 77 + 5);
        for _ in 0..150 {
            let p = v(rng.range(-50.0, 250.0), rng.range(-34.0, 178.0));
            let near = |x: f32, y: f32| inside(p + v(x, y));
            let clear = [0.0f32, 1.0, 2.0, 3.0, 4.0, 5.0, 6.0, 7.0]
                .iter()
                .all(|k| !near((k * 0.785).cos() * 13.0, (k * 0.785).sin() * 13.0));
            let at_door = room.doors.iter().any(|d| (p - (d.pos() - d.inward() * 10.0)).len() < 20.0);
            if !clear || at_door {
                continue;
            }
            // Keep things low in front of the table so they never hide it.
            let k = if p.y > 100.0 { 0.45 } else { 1.0 };
            let s = rng.range(0.7, 1.25);
            let odd = rng.unit() < 0.4;
            match self.theme {
                T_MEADOW if odd => self.dome(p, 6.0 * s, 6.0 * s * k, Mat::Leaf),
                T_MEADOW => self.cone(p, 8.0 * s, 24.0 * s * k, Mat::Leaf),
                T_DESERT if odd => {
                    self.bar(p, p + v(0.1, 0.0), 2.4 * s, 17.0 * s * k, Mat::Leaf);
                    self.bar(p - v(4.5, 0.0), p + v(4.5, 0.0), 1.6 * s, 10.0 * s * k, Mat::Leaf);
                }
                T_DESERT => self.dome(p, 9.0 * s, 9.0 * s * k, Mat::Rock),
                T_ICE if odd => self.dome(p, 10.0 * s, 7.0 * s * k, Mat::Ground),
                T_ICE => self.cone(p, 5.0 * s, 25.0 * s * k, Mat::Rock),
                T_OCEAN if odd => self.dome(p, 8.0 * s, 7.0 * s * k, Mat::Rock),
                T_OCEAN => {
                    for i in 0..6 {
                        let a = i as f32 * 1.05;
                        let q = p + v(a.cos(), a.sin()) * (5.0 * s);
                        self.bar(q, p, 1.3, (8.0 + 9.0 * hash(i, p.x as i32)) * k, Mat::Leaf);
                    }
                }
                T_CLOCK if odd => self.bar(p, p + v(0.1, 0.0), 4.0 * s, 20.0 * s * k, Mat::Rock),
                T_CLOCK => self.gear(p, 11.0 * s, 9.0 * s * k, Mat::Metal),
                T_CITADEL if odd => self.cone(p, 5.0 * s, 26.0 * s * k, Mat::Leaf),
                T_CITADEL => self.bar(p, p + v(0.1, 0.0), 5.0 * s, 20.0 * s * k, Mat::Rock),
                _ if odd => self.dome(p, 6.0 * s, 7.0 * s * k, Mat::Leaf),
                _ => self.house(p, 9.0 * s, 9.0 * s * k, (rng.bits() >> 9) as u8 % 3),
            }
        }
    }

    /// Models and renders the still picture for a room.
    pub fn build(&mut self, room: &Room) {
        self.theme = room.theme;
        for j in 0..NY {
            for i in 0..NX {
                let p = v(X0 + i as f32 * CELL, Y0 + j as f32 * CELL);
                let k = j * NX + i;
                (self.height[k], self.mat[k]) = if inside(p) {
                    (0.0, Mat::Floor)
                } else {
                    (noise(p.x * 0.07, p.y * 0.07) * 4.0 - 2.0, Mat::Ground)
                };
            }
        }
        self.scenery(room);
        for (a, b) in boundary() {
            self.bar(a, b, WALL_R, 10.0, Mat::Wall);
        }
        for w in &room.walls {
            let (h, m) = if w.kick { (9.0, Mat::Kick) } else { (9.0, Mat::Wall) };
            self.bar(w.a, w.b, WALL_R, h, m);
        }
        for d in &room.doors {
            let (c, n) = (d.pos(), d.inward());
            let t = n.perp();
            self.stamp(c - n * 8.0, 20.0, true, |p| {
                let r = p - c;
                let hall = r.dot(t).abs() < DOOR_HALF && (-18.0..3.0).contains(&r.dot(n));
                hall.then_some((0.0, Mat::Dark))
            });
            for s in [-1.0, 1.0] {
                let q = c + t * (s * (DOOR_HALF + 1.5));
                self.bar(q, q - n * 5.0, 3.6, 17.0, Mat::Gold);
            }
        }
        for c in &room.chutes {
            for (p, m) in [(c.from, Mat::Ring), (c.to, Mat::Exit)] {
                self.stamp(p, HOLE_R + 2.0, true, |q| {
                    let d = (q - p).len();
                    if d < HOLE_R {
                        Some((-5.0, Mat::Dark))
                    } else {
                        (d < HOLE_R + 2.0).then_some((0.8, m))
                    }
                });
            }
        }
        for y in 0..H {
            for x in 0..W {
                let mut sum = [0.0; 3];
                let mut depth = f32::MAX;
                for (dx, dy) in [(0.25, 0.25), (0.75, 0.25), (0.25, 0.75), (0.75, 0.75)] {
                    let (c, t) = self.trace(x as f32 + dx, y as f32 + dy, room);
                    for k in 0..3 {
                        sum[k] += c[k] * 0.25;
                    }
                    depth = depth.min(t);
                }
                self.bg[y * W + x] = sum;
                self.bg_z[y * W + x] = depth;
            }
        }
    }

    fn cell(&self, x: f32, y: f32) -> Option<usize> {
        let (i, j) = (((x - X0) / CELL) as i32, ((y - Y0) / CELL) as i32);
        ((0..NX as i32).contains(&i) && (0..NY as i32).contains(&j)).then(|| j as usize * NX + i as usize)
    }
    fn h(&self, x: f32, y: f32) -> f32 {
        self.cell(x, y).map_or(-2.0, |k| self.height[k])
    }

    fn trace(&self, sx: f32, sy: f32, room: &Room) -> (Col, f32) {
        let d = ray(sx, sy);
        let (t0, t1) = ((TOP - CAM.z) / d.z, (LOW - CAM.z) / d.z);
        const STEPS: usize = 56;
        let dt = (t1 - t0) / STEPS as f32;
        let mut t = t0;
        for _ in 0..STEPS {
            let p = CAM + d * t;
            if p.z <= self.h(p.x, p.y) {
                break;
            }
            t += dt;
        }
        let (mut lo, mut hi) = (t - dt, t);
        for _ in 0..5 {
            let m = (lo + hi) * 0.5;
            let p = CAM + d * m;
            if p.z <= self.h(p.x, p.y) {
                hi = m;
            } else {
                lo = m;
            }
        }
        let p = CAM + d * hi;
        let e = 0.75;
        let gx = self.h(p.x + e, p.y) - self.h(p.x - e, p.y);
        let gy = self.h(p.x, p.y + e) - self.h(p.x, p.y - e);
        let n = v3(-gx, -gy, 2.0 * e).norm();

        let mut sun = 1.0f32;
        for i in 1..30 {
            let q = p + LIGHT * (i as f32 * 1.1);
            let over = self.h(q.x, q.y) - q.z;
            if over > 0.2 {
                sun = sun.min(1.0 - (over * 0.7).min(1.0));
            }
        }
        let mut near = 0.0;
        for i in 0..8 {
            let a = i as f32 * 0.785;
            near += (self.h(p.x + a.cos() * 5.0, p.y + a.sin() * 5.0) - p.z).clamp(0.0, 9.0);
        }
        let ao = 1.0 - near * 0.011;
        let m = self.cell(p.x, p.y).map_or(Mat::Ground, |k| self.mat[k]);
        let (base, gloss) = self.paint(m, p, room);
        let half = (LIGHT - d.norm()).norm();
        let spec = n.dot(half).max(0.0).powi(24) * gloss * sun;
        let diff = n.dot(LIGHT).max(0.0) * sun;
        let mut c = [0.0; 3];
        // Warm sun, cool shade.
        for (k, (s, a)) in [(0.86, 0.40), (0.82, 0.43), (0.72, 0.54)].iter().enumerate() {
            c[k] = base[k] * (diff * s + a * ao) + spec;
        }
        (c, hi)
    }

    /// Surface colour and glossiness.
    fn paint(&self, m: Mat, p: V3, room: &Room) -> (Col, f32) {
        let (x, y) = (p.x, p.y);
        let grain = noise(x * 0.9, y * 0.9) * 0.12 - 0.06;
        let check = |s: f32| ((x / s).floor() + (y / s).floor()).rem_euclid(2.0) < 1.0;
        let th = self.theme;
        match m {
            Mat::Floor => {
                let (mut c, mut g) = match th {
                    T_MEADOW => {
                        let c = if check(14.0) { [0.47, 0.80, 0.27] } else { [0.36, 0.70, 0.22] };
                        let bloom = hash((x / 5.0).floor() as i32, (y / 5.0).floor() as i32);
                        let mid = v(x.rem_euclid(5.0) - 2.5, y.rem_euclid(5.0) - 2.5).len();
                        if bloom > 0.965 && mid < 1.3 {
                            (if bloom > 0.982 { [1.0, 0.95, 0.5] } else { [1.0, 0.7, 0.85] }, 0.0)
                        } else {
                            (c, 0.0)
                        }
                    }
                    T_DESERT => {
                        let w = (y * 0.55 + noise(x * 0.05, y * 0.05) * 14.0).sin() * 0.05;
                        ([0.93 + w, 0.74 + w, 0.42 + w], 0.0)
                    }
                    T_ICE => {
                        let r = (noise(x * 0.06, y * 0.06) - 0.5).abs().min((noise(x * 0.05 + 9.0, y * 0.05) - 0.5).abs());
                        let c = [0.66, 0.86, 0.97];
                        (if r < 0.012 { [0.92, 0.98, 1.0] } else { c }, 0.55)
                    }
                    T_OCEAN => {
                        let r = (noise(x * 0.09, y * 0.09) - noise(x * 0.09 + 31.0, y * 0.09 + 7.0)).abs();
                        let k = smooth(0.09, 0.0, r) * 0.45;
                        (blend([0.14, 0.52, 0.64], [0.55, 0.95, 0.92], k), 0.1)
                    }
                    T_CLOCK => {
                        let (u, w) = (x.rem_euclid(25.0), y.rem_euclid(25.0));
                        let seam = u.min(w) < 0.9;
                        let rivet = v((u - 12.5).abs() - 9.5, (w - 12.5).abs() - 9.5).len() < 1.2;
                        let c = if check(25.0) { [0.58, 0.47, 0.35] } else { [0.50, 0.42, 0.34] };
                        (if seam { [0.28, 0.22, 0.18] } else if rivet { [0.85, 0.70, 0.42] } else { c }, 0.35)
                    }
                    T_CITADEL => (if check(16.0) { [0.36, 0.27, 0.56] } else { [0.24, 0.18, 0.42] }, 0.4),
                    _ => {
                        let row = (y / 7.0).floor();
                        let u = (x + row.rem_euclid(2.0) * 7.0).rem_euclid(14.0);
                        let seam = u < 0.9 || y.rem_euclid(7.0) < 0.9;
                        let tone = hash(((x + row.rem_euclid(2.0) * 7.0) / 14.0).floor() as i32, row as i32) * 0.1;
                        (if seam { [0.60, 0.47, 0.38] } else { [0.80 + tone, 0.66 + tone, 0.52 + tone] }, 0.0)
                    }
                };
                if th == T_HUB || th == T_CITADEL {
                    let s = star2(x - 100.0, 96.0 - y, 26.0);
                    if s < 0.0 {
                        c = if s > -2.0 { [0.7, 0.45, 0.1] } else { [1.0, 0.82, 0.3] };
                    }
                }
                for z in &room.zones {
                    let soft = noise(x * 0.3, y * 0.3) * 3.0;
                    let d = (x - z.min.x).min(z.max.x - x).min(y - z.min.y).min(z.max.y - y);
                    let sand = z.kind == ZoneKind::Sand;
                    if d > if sand { soft } else { 0.0 } {
                        let tint = match (z.kind, th) {
                            (ZoneKind::Sand, _) => [0.66, 0.47, 0.25],
                            (_, T_CLOCK) => [0.20, 0.20, 0.24],
                            (_, T_DESERT) => [1.0, 0.95, 0.8],
                            (_, T_OCEAN) => [0.35, 0.80, 0.95],
                            _ => [0.95, 1.0, 1.0],
                        };
                        c = blend(c, tint, if sand { 0.75 } else if th == T_CLOCK { 0.85 } else { 0.32 });
                        g = 0.0;
                    }
                }
                (lit(c, 1.0 + grain, 0.0), g)
            }
            Mat::Wall => {
                let stripe = ((x + y) / 9.0).floor().rem_euclid(2.0) < 1.0;
                let (a, b) = match th {
                    T_MEADOW => ([0.72, 0.48, 0.26], [0.62, 0.40, 0.20]),
                    T_DESERT => ([0.86, 0.52, 0.30], [0.76, 0.42, 0.24]),
                    T_ICE => ([0.40, 0.62, 0.92], [0.92, 0.96, 1.0]),
                    T_OCEAN => ([0.95, 0.62, 0.52], [0.98, 0.80, 0.66]),
                    T_CLOCK => ([0.80, 0.58, 0.26], [0.42, 0.44, 0.50]),
                    T_CITADEL => ([0.62, 0.58, 0.76], [0.45, 0.40, 0.62]),
                    _ => ([0.90, 0.30, 0.28], [0.96, 0.94, 0.88]),
                };
                (lit(if stripe { a } else { b }, 1.0 + grain, 0.0), 0.25)
            }
            Mat::Ground => {
                let c = match th {
                    T_MEADOW | T_HUB => [0.26, 0.58, 0.22],
                    T_DESERT => [0.86, 0.62, 0.34],
                    T_ICE => [0.90, 0.95, 1.0],
                    T_OCEAN => [0.08, 0.32, 0.50],
                    T_CLOCK => [0.24, 0.20, 0.22],
                    _ => [0.14, 0.10, 0.26],
                };
                (lit(c, 1.0 + grain * 2.0, 0.0), 0.0)
            }
            Mat::Leaf => {
                let c = match th {
                    T_OCEAN => if hash(x as i32 / 24, y as i32 / 24) > 0.5 { [0.98, 0.42, 0.58] } else { [1.0, 0.68, 0.30] },
                    T_CITADEL => [0.75, 0.35, 0.95],
                    T_DESERT => [0.30, 0.62, 0.30],
                    _ => [0.16, 0.50, 0.18],
                };
                (lit(c, 1.0 + grain * 2.5 + p.z * 0.018, 0.0), if th == T_CITADEL { 0.6 } else { 0.0 })
            }
            Mat::Rock => match th {
                T_ICE => ([0.55, 0.80, 1.0], 0.9),
                T_OCEAN => (lit([0.22, 0.38, 0.50], 1.0 + grain * 2.0, 0.0), 0.1),
                T_CLOCK => ([0.62, 0.36, 0.24], 0.5),
                T_CITADEL => ([0.50, 0.46, 0.64], 0.3),
                _ => (lit([0.74, 0.44, 0.28], 1.0 + grain * 2.0, 0.0), 0.0),
            },
            Mat::Metal => ([0.78, 0.62, 0.32], 0.7),
            Mat::Roof(k) => ([[0.25, 0.45, 0.85], [0.90, 0.35, 0.25], [0.30, 0.65, 0.45]][k as usize], 0.1),
            Mat::Plaster => ([0.95, 0.90, 0.78], 0.0),
            Mat::Dark => ([0.07, 0.06, 0.12], 0.0),
            Mat::Gold => ([1.0, 0.78, 0.25], 0.8),
            Mat::Ring => ([0.35, 0.95, 0.45], 0.4),
            Mat::Exit => ([1.0, 0.55, 0.20], 0.4),
            Mat::Kick => (if ((x + y) / 4.0).floor().rem_euclid(2.0) < 1.0 { GOLD } else { RED }, 0.3),
        }
    }

    // ---- Per-frame drawing ---------------------------------------------------

    fn shadow(&mut self, p: V3, r: f32) {
        let k = p.z / LIGHT.z;
        let g = v(p.x - LIGHT.x * k, p.y - LIGHT.y * k);
        let (sx, sy, t) = project(g.at(0.0));
        let pr = r * FOCAL / t + 1.0;
        self.each(sx, sy, pr, |s, i, d| {
            let q = CAM + d * (-CAM.z / d.z);
            let a = smooth(r, r * 0.6, (v(q.x, q.y) - g).len()) * 0.42;
            if a > 0.0 {
                s.col[i] = lit(s.col[i], 1.0 - a, 0.0);
            }
        });
    }
    fn each(&mut self, sx: f32, sy: f32, pr: f32, mut f: impl FnMut(&mut Self, usize, V3)) {
        let lim = |a: f32, n: usize| a.clamp(0.0, n as f32) as usize;
        for y in lim(sy - pr, H)..lim(sy + pr + 1.0, H) {
            for x in lim(sx - pr, W)..lim(sx + pr + 1.0, W) {
                f(self, y * W + x, ray(x as f32 + 0.5, y as f32 + 0.5));
            }
        }
    }

    /// Draws a small distance-field model inside the sphere (`c`, `rad`).
    fn model(&mut self, c: V3, rad: f32, gloss: f32, glow: f32, f: impl Fn(V3) -> Hit) {
        let (sx, sy, t) = project(c);
        let oc = CAM - c;
        self.each(sx, sy, rad * FOCAL / t + 1.0, |s, i, d| {
            let l = d.len();
            let d = d * (1.0 / l);
            let b = oc.dot(d);
            let q = b * b - oc.dot(oc) + rad * rad;
            if q <= 0.0 {
                return;
            }
            let (mut k, end) = (-b - q.sqrt(), -b + q.sqrt());
            for _ in 0..28 {
                let p = oc + d * k;
                let (dist, base) = f(p);
                if dist < 0.08 {
                    let depth = k / l;
                    if depth >= s.z[i] {
                        return;
                    }
                    s.z[i] = depth;
                    let e = 0.12;
                    let g = |a: V3| a * f(p + a * e).0;
                    let n = (g(v3(1.0, -1.0, -1.0)) + g(v3(-1.0, -1.0, 1.0)) + g(v3(-1.0, 1.0, -1.0)) + g(v3(1.0, 1.0, 1.0))).norm();
                    let half = (LIGHT - d).norm();
                    let spec = n.dot(half).max(0.0).powi(22) * gloss;
                    let rim = (1.0 + n.dot(d)).clamp(0.0, 1.0).powi(3) * 0.35;
                    let shade = n.dot(LIGHT).max(0.0) * 0.72 + 0.46 - rim + glow;
                    s.col[i] = lit(base, shade, spec);
                    return;
                }
                k += dist * 0.92;
                if k > end {
                    return;
                }
            }
        });
    }

    fn dot(&mut self, p: V3, c: Col, big: bool) {
        let (sx, sy, t) = project(p);
        for (dx, dy) in [(0, 0), (1, 0), (0, 1), (1, 1)].iter().take(if big { 4 } else { 1 }) {
            let (x, y) = (sx as i32 + dx, sy as i32 + dy);
            if (0..W as i32).contains(&x) && (0..H as i32).contains(&y) {
                let i = y as usize * W + x as usize;
                if t < self.z[i] + 2.0 {
                    self.col[i] = c;
                }
            }
        }
    }
    fn line(&mut self, a: V3, b: V3, c: Col) {
        let n = ((b - a).len() * 1.4) as usize + 1;
        for i in 0..=n {
            self.dot(a + (b - a) * (i as f32 / n as f32), c, false);
        }
    }

    pub fn draw(&mut self, sim: &Sim) {
        self.col.copy_from_slice(&self.bg);
        self.z.copy_from_slice(&self.bg_z);
        let t = sim.time;
        self.draw_floor_marks(sim, t);
        self.draw_shadows(sim);
        self.draw_doors(sim, t);
        self.draw_furniture(sim, t);
        for (i, f) in sim.foes.iter().enumerate() {
            if f.hp > 0 {
                self.draw_foe(f, sim.room.theme, t + i as f32);
            }
        }
        if let Some(b) = &sim.boss {
            self.draw_boss(b, t);
        }
        for f in &sim.flippers {
            self.draw_flipper(f, sim.tilt > 0.0);
        }
        for b in sim.balls.iter().filter(|b| b.tube <= 0.0) {
            self.draw_ball(b, sim.power);
        }
        for s in &sim.sparks {
            self.dot(s.p, s.col, s.life > 0.25);
        }
        if sim.shock > 0.0 {
            let r = (0.6 - sim.shock) * 260.0;
            for i in 0..220 {
                let a = i as f32 * std::f32::consts::TAU / 220.0;
                let p = v(100.0 + a.cos() * r, 80.0 + a.sin() * r);
                self.dot(p.at(6.0), [1.0, 1.0, 0.7], true);
            }
        }
    }

    fn draw_floor_marks(&mut self, sim: &Sim, t: f32) {
        for z in &sim.room.zones {
            let ZoneKind::Push(px, py) = z.kind else { continue };
            let dir = v(px, py).norm();
            let side = dir.perp();
            let size = z.max - z.min;
            let run = (size.x * dir.x + size.y * dir.y).abs();
            let wide = (size.x * dir.y + size.y * dir.x).abs();
            let mid = (z.min + z.max) * 0.5;
            let c = if sim.room.theme == T_CLOCK { [0.95, 0.75, 0.2] } else { [0.9, 1.0, 1.0] };
            let lanes = (wide / 18.0).max(1.0) as i32;
            for l in 0..lanes {
                let off = (l as f32 + 0.5) / lanes as f32 * wide - wide * 0.5;
                let mut s = (t * v(px, py).len() * 0.3).rem_euclid(26.0);
                while s < run - 2.0 {
                    let tip = mid + dir * (s - run * 0.5 + 2.0) + side * off;
                    for k in [-1.0, 1.0] {
                        self.line(tip.at(0.4), (tip - dir * 4.0 + side * (4.0 * k)).at(0.4), c);
                    }
                    s += 26.0;
                }
            }
        }
        for (s, on) in sim.room.switches.iter().zip(&sim.switches).filter(|(s, _)| s.pad) {
            let on = *on;
            self.model(s.p.at(0.3), 7.5, 0.3, if on { 0.35 } else { 0.0 }, move |p| {
                let r = v(p.x, p.y).len();
                let ring = (extrude(r - 7.0, p.z, 0.5), [0.25, 0.25, 0.32]);
                join(ring, extrude(r - 5.0, p.z, if on { 0.8 } else { 1.8 }), if on { [0.3, 1.0, 0.45] } else { [1.0, 0.5, 0.15] })
            });
        }
        if sim.guard > 0.0 && (sim.guard > 4.0 || (t * 8.0) as i32 % 2 == 0) {
            for i in 0..3 {
                let y = 166.0 + i as f32;
                self.line(v3(66.0, y, 3.0), v3(134.0, y, 3.0), [0.3 + 0.3 * i as f32, 0.9, 1.0]);
            }
        }
    }

    fn draw_shadows(&mut self, sim: &Sim) {
        for b in sim.balls.iter().filter(|b| b.tube <= 0.0) {
            self.shadow(b.p.at(b.r), b.r);
        }
        for f in sim.foes.iter().filter(|f| f.hp > 0) {
            self.shadow(f.p.at(5.0), 6.0);
        }
        for &p in &sim.room.bumpers {
            self.shadow(p.at(5.0), 8.0);
        }
        for (&p, _) in sim.room.crates.iter().zip(&sim.crates).filter(|c| *c.1) {
            self.shadow(p.at(5.0), 6.5);
        }
        for (&p, _) in sim.room.coins.iter().zip(&sim.coins).filter(|c| *c.1) {
            self.shadow(p.at(5.0), 2.5);
        }
        if let (true, Some((p, _))) = (sim.star_visible(), sim.room.star) {
            self.shadow(p.at(9.0), 5.0);
        }
        if let (true, Some(p)) = (sim.ctx.tent_here, sim.room.tent) {
            self.shadow(p.at(7.0), 10.0);
        }
        if let Some(b) = sim.boss.as_ref().filter(|b| b.hp > 0 && !b.hidden) {
            self.shadow(b.p.at(10.0), b.radius());
        }
        for f in &sim.flippers {
            for k in [0.2, 0.5, 0.8] {
                self.shadow((f.pivot + (f.tip() - f.pivot) * k).at(4.0), 4.5);
            }
        }
    }

    fn draw_doors(&mut self, sim: &Sim, t: f32) {
        for d in &sim.room.doors {
            let (c, n) = (d.pos(), d.inward());
            if sim.met(d.cond) {
                let q = (t * 1.5).fract();
                let a = c + n * (14.0 - q * 10.0);
                for k in [-1.0, 1.0] {
                    for w in 0..2 {
                        let o = n * w as f32;
                        self.line((a + o).at(0.5), (a + o + n * 4.0 + n.perp() * (4.0 * k)).at(0.5), [1.0, 1.0, 0.6]);
                    }
                }
                continue;
            }
            let tint = match d.cond {
                Cond::Switches => [0.95, 0.5, 0.2],
                Cond::Foes => [0.85, 0.2, 0.25],
                Cond::Crates => [0.62, 0.42, 0.22],
                Cond::Stars(_) => [0.95, 0.78, 0.2],
                Cond::Keys => [0.65, 0.4, 0.95],
                _ => [0.5, 0.5, 0.58],
            };
            let half = if d.side == Side::N { v3(DOOR_HALF, 1.5, 6.5) } else { v3(1.5, DOOR_HALF, 6.5) };
            let north = d.side == Side::N;
            self.model(c.at(6.5), 14.0, 0.4, 0.0, |p| {
                let u = if north { p.x } else { p.y };
                let groove = u.rem_euclid(6.0) < 1.2;
                (cuboid(p, half, 0.5), if groove { lit(tint, 0.45, 0.0) } else { tint })
            });
        }
    }

    fn draw_furniture(&mut self, sim: &Sim, t: f32) {
        let room = &sim.room;
        for (&p, &flash) in room.bumpers.iter().zip(&sim.bump_flash) {
            let r = BUMP_R - 1.0 + flash * 1.6;
            self.model(p.at(5.0), 13.0, 0.7, flash * 0.7, |q| {
                let l = v(q.x, q.y).len();
                let base = (extrude(l - r, q.z + 2.5, 2.0), [0.96, 0.95, 0.9]);
                let top = (l - r * 0.82).max(sph(q, v3(0.0, 0.0, -6.5), 11.5));
                let c = if star2(q.x, -q.y, 4.6) < 0.0 { GOLD } else { RED };
                join(base, top, c)
            });
        }
        for (w, &flash) in room.walls.iter().zip(&sim.kick_flash) {
            if flash > 0.0 {
                self.line(w.a.at(9.0), w.b.at(9.0), WHITE);
            }
        }
        for (s, &on) in room.switches.iter().zip(&sim.switches).filter(|(s, _)| !s.pad) {
            let c = if on { [0.3, 1.0, 0.45] } else { [1.0, 0.5, 0.15] };
            self.model(s.p.at(6.0), 9.0, 0.6, if on { 0.35 } else { 0.0 }, |q| {
                let l = v(q.x, q.y).len();
                let post = (extrude(l - 2.6, q.z + 2.0, 4.0), [0.6, 0.6, 0.68]);
                join(post, sph(q, v3(0.0, 0.0, 3.0), TARGET_R), c)
            });
        }
        for (&p, _) in room.crates.iter().zip(&sim.crates).filter(|c| *c.1) {
            self.model(p.at(5.0), 9.5, 0.1, 0.0, |q| {
                let edge = [q.x.abs(), q.y.abs(), q.z.abs()].iter().filter(|a| **a > 3.6).count() > 1;
                let x = (q.x.abs() - q.z.abs()).abs() < 0.9 && q.y > 4.0;
                (cuboid(q, v3(5.2, 5.2, 5.0), 0.6), if edge || x { [0.92, 0.68, 0.36] } else { [0.66, 0.42, 0.2] })
            });
        }
        for (i, (&p, _)) in room.coins.iter().zip(&sim.coins).enumerate().filter(|(_, c)| *c.1) {
            self.coin(p, t * 3.0 + i as f32 * 0.4, 3.4, GOLD);
        }
        if let (true, Some(p)) = (sim.blue, room.blue) {
            self.coin(p, t * 3.0, 4.6, [0.25, 0.55, 1.0]);
        }
        if let (true, Some((p, _))) = (sim.star_visible(), room.star) {
            let z = 9.0 + (t * 3.0).sin() * 1.5;
            self.model(p.at(z), 9.0, 0.9, 0.18, |q| {
                let q = turn(q, t * 2.2);
                (extrude(star2(q.x, q.z, 6.6) - 0.6, q.y, 0.9 + (1.0 - v(q.x, q.z).len() / 7.0).max(0.0) * 1.2) * 0.8, [1.0, 0.86, 0.15])
            });
        }
        for (r, &a) in room.rotors.iter().zip(&sim.rotors) {
            self.rotor(r.p, a, r.len, sim.room.theme);
        }
        if let (true, Some(p)) = (sim.ctx.tent_here, room.tent) {
            self.model(p.at(8.0), 17.0, 0.1, 0.0, |q| {
                let l = v(q.x, q.y).len();
                let a = (q.y.atan2(q.x) * 10.0 / std::f32::consts::TAU).floor().rem_euclid(2.0) < 1.0;
                let stripe = if a { [0.95, 0.25, 0.3] } else { [0.98, 0.95, 0.88] };
                let door = q.y > 0.0 && q.x.abs() < 2.4 && q.z < 0.0;
                let wall = (extrude(l - 8.0, q.z + 4.0, 4.0), if door { [0.15, 0.1, 0.2] } else { stripe });
                let roof = ((l + (q.z - 9.0) * 1.05) * 0.69).max(-q.z - 0.5);
                let h = join(wall, roof, stripe);
                join(h, sph(q, v3(0.0, 0.0, 9.5), 1.6), GOLD)
            });
        }
    }

    fn coin(&mut self, p: V2, a: f32, r: f32, c: Col) {
        self.model(p.at(r + 2.0), r + 1.0, 0.9, 0.12, |q| {
            let q = turn(q, a);
            let l = v(q.x, q.z).len();
            (extrude(l - r, q.y, 0.8), if l < r * 0.55 { lit(c, 0.78, 0.0) } else { c })
        });
    }

    fn rotor(&mut self, p: V2, a: f32, len: f32, theme: usize) {
        let d = v(a.cos(), a.sin()) * len;
        let c = match theme {
            T_MEADOW => [0.95, 0.93, 0.85],
            T_ICE => [0.6, 0.85, 1.0],
            T_OCEAN => [0.95, 0.75, 0.55],
            T_CITADEL => [0.7, 0.4, 0.95],
            _ => [0.80, 0.82, 0.88],
        };
        self.model(p.at(5.0), len + 4.0, 0.8, 0.0, |q| {
            let l = v(q.x, q.y).len();
            let arm = cap(q, (-d).at(0.0), d.at(0.0), 3.0);
            let h = (arm, if l > len - 5.0 { RED } else { c });
            join(h, extrude(l - 4.0, q.z, 5.0), GOLD)
        });
    }

    fn draw_flipper(&mut self, f: &Flipper, tilt: bool) {
        let d = f.tip() - f.pivot;
        let mid = f.pivot + d * 0.5;
        let c = if f.stun > 0.0 || tilt { [0.45, 0.6, 0.85] } else { [0.95, 0.22, 0.2] };
        self.model(mid.at(5.0), 21.0, 0.8, 0.0, |q| {
            let (e, t) = closest(d * -0.5, d * 0.5, v(q.x, q.y));
            let r = mix(FLIP_R0, FLIP_R1, t);
            let l = (v(q.x, q.y) - e).len();
            let body = extrude(l - r + 0.8, q.z, 3.0) - 0.8;
            let stripe = l < r * 0.45 && q.z > 1.0;
            (body, if stripe { [1.0, 0.95, 0.85] } else { c })
        });
    }

    fn draw_ball(&mut self, b: &Ball, power: Option<(Item, f32)>) {
        let rot = b.rot;
        let r = b.r;
        let trim = match power {
            Some((_, t)) if t < 3.0 && (t * 8.0) as i32 % 2 == 0 => WHITE,
            Some((Item::Grow, _)) => [0.95, 0.3, 0.2],
            Some((Item::Shrink, _)) => [0.3, 0.85, 0.4],
            _ => [0.22, 0.42, 0.95],
        };
        self.model(b.p.at(r), r + 0.6, 1.1, 0.06, |q| {
            // rot rows are the ball's own axes, so this reads its local surface.
            let (x, z) = (q.dot(rot[0]) / r, q.dot(rot[2]) / r);
            let c = if z.abs() < 0.26 {
                trim
            } else if x.abs() < 0.22 {
                GOLD
            } else {
                [0.88, 0.90, 0.95]
            };
            (q.len() - r, c)
        });
    }

    fn draw_foe(&mut self, f: &Foe, theme: usize, t: f32) {
        let hop = (t * 6.0).sin().abs();
        let glow = if f.hurt > 0.0 { 0.6 } else { 0.0 };
        let step = (t * 9.0).sin() * 1.4;
        self.model(f.p.at(6.0 + hop), 11.5, 0.5, glow, |q| match theme {
            T_DESERT => {
                let g = [0.36, 0.72, 0.34];
                let h = (cap(q, v3(0.0, 0.0, -3.0), v3(0.0, 0.0, 3.0), 3.9), g);
                let h = join(h, cap(q, v3(-6.0, 0.0, 2.0), v3(-3.0, 0.0, -1.0), 1.6), g);
                let h = join(h, cap(q, v3(6.0, 0.0, 3.5), v3(3.0, 0.0, 0.0), 1.6), g);
                let h = join(h, sph(q, v3(0.0, 0.0, 7.0), 2.0), [1.0, 0.45, 0.65]);
                eyes(h, q, v3(0.0, 3.3, 1.5), 1.7, 1.5)
            }
            T_ICE => {
                let c = if q.y > 1.5 && q.z < 2.0 { WHITE } else { [0.18, 0.24, 0.42] };
                let h = (sph(q, v3(0.0, 0.0, -1.0), 5.0), c);
                let h = join(h, sph(q, v3(0.0, 0.0, 4.0), 3.6), [0.18, 0.24, 0.42]);
                let h = join(h, sph(q, v3(0.0, 4.2, 3.0), 1.3), [1.0, 0.6, 0.1]);
                let h = join(h, sph(v3(q.x.abs(), q.y, q.z), v3(2.2, 2.0, -5.0), 1.6), [1.0, 0.6, 0.1]);
                eyes(h, q, v3(0.0, 2.8, 5.2), 1.6, 1.3)
            }
            T_OCEAN => {
                let c = [0.98, 0.5, 0.85];
                let dome = sph(q, v3(0.0, 0.0, 0.0), 5.6).max(-q.z - 1.0);
                let legs = v3(q.x.rem_euclid(3.0) - 1.5, q.y, q.z);
                let d = cap(legs, v3(0.0, 0.0, -1.0), v3(step * 0.5, 0.0, -5.5), 0.8).max(q.x.abs() - 4.6);
                let h = join((dome, c), d * 0.8, [1.0, 0.8, 0.95]);
                eyes(h, q, v3(0.0, 4.6, 1.2), 1.9, 1.4)
            }
            T_CLOCK => {
                let h = (sph(q, V3::default(), 5.0), [0.30, 0.32, 0.40]);
                let h = join(h, extrude(v(q.x, q.y).len() - 5.8, q.z, 0.8), GOLD);
                let h = join(h, cap(q, v3(0.0, 0.0, 5.0), v3(0.0, 0.0, 7.5), 0.9), GOLD);
                let h = join(h, sph(v3(q.x.abs(), q.y, q.z), v3(2.6, step, -4.6), 1.7), [0.8, 0.5, 0.25]);
                eyes(h, q, v3(0.0, 4.0, 2.2), 1.9, 1.5)
            }
            T_CITADEL => {
                let h = (sph(q, V3::default(), 5.4), [0.42, 0.18, 0.62]);
                let h = join(h, cap(v3(q.x.abs(), q.y, q.z), v3(3.0, 0.0, 4.0), v3(5.0, 0.0, 7.5), 1.0), GOLD);
                eyes(h, q, v3(0.0, 4.4, 1.6), 2.0, 1.7)
            }
            _ => {
                let spot = (v(q.x.abs() - 2.8, q.y + 0.5).len() < 1.4 || q.x.abs() < 0.4) && q.z > 0.0;
                let shell = sph(q, v3(0.0, -0.5, -1.5), 6.0).max(-q.z - 3.0);
                let h = (shell, if spot { [0.1, 0.1, 0.12] } else { [0.95, 0.22, 0.15] });
                let h = join(h, sph(q, v3(0.0, 4.8, -1.0), 2.9), [0.14, 0.14, 0.18]);
                let h = join(h, sph(v3(q.x.abs(), q.y, q.z), v3(4.4, step, -4.4), 1.5), [0.14, 0.14, 0.18]);
                eyes(h, q, v3(0.0, 6.4, 0.8), 1.5, 1.3)
            }
        });
    }

    fn draw_boss(&mut self, b: &Boss, t: f32) {
        if b.hidden {
            // A shaking mound hints at where the boss will surface.
            let p = b.p + v((t * 40.0).sin(), 0.0);
            self.model(p.at(0.0), 12.0, 0.0, 0.0, |q| {
                (sph(q, v3(0.0, 0.0, -6.0), 11.0) + (q.x * 1.3).sin() * 0.3, [0.70, 0.50, 0.30])
            });
            return;
        }
        for s in &b.shots {
            self.model(s.p.at(6.0), 5.0, 0.5, 0.5, |q| (q.len() - 4.0 + (t * 20.0).sin() * 0.4, [0.55, 0.75, 1.0]));
        }
        for i in 0..b.shards.len() {
            if b.shards[i] <= 0.0 {
                let c = if b.kind == 5 { [0.8, 0.4, 1.0] } else { [0.25, 0.55, 1.0] };
                self.model(b.shard_pos(i).at(7.0), 8.0, 1.0, 0.1, |q| {
                    ((q.x.abs() + q.y.abs() + q.z.abs() * 0.65 - 5.0) * 0.6, c)
                });
            }
        }
        if b.dead > 1.2 {
            return;
        }
        let k = (1.0 - b.dead / 1.2).max(0.05);
        if b.arms && b.hp > 0 {
            self.rotor(b.p, b.arm_ang, ARM_LEN, T_CLOCK);
        }
        let glow = if b.hurt > 0.0 && (t * 20.0) as i32 % 2 == 0 { 0.7 } else { 0.0 };
        let r = b.radius();
        let bob = (t * 4.0).sin();
        let pull = b.pulse;
        self.model(b.p.at(r * k), (r + 11.0) * k, 0.6, glow, |q| {
            let q = q * (1.0 / k);
            let m = v3(q.x.abs(), q.y, q.z);
            let (d, c) = match b.kind {
                0 => {
                    let a = q.y.atan2(q.x);
                    let spikes = ((a * 9.0).sin() * (q.z * 0.8).sin()).max(0.0) * 1.8;
                    let h = ((q.len() - r - spikes * 0.7) * 0.75, [0.45, 0.30, 0.16]);
                    let h = join(h, sph(q, v3(0.0, 7.0, -1.0), 8.2), [0.96, 0.80, 0.60]);
                    let h = join(h, sph(q, v3(0.0, 15.4, 0.0), 2.3), [0.15, 0.1, 0.1]);
                    eyes(h, q, v3(0.0, 13.0, 4.5), 3.6, 2.6)
                }
                1 => {
                    let stripe = (q.z * 0.9).sin() > 0.55;
                    let h = ((q.len() - r) * 0.95, if stripe { [0.2, 0.35, 0.8] } else { [1.0, 0.78, 0.25] });
                    let h = join(h, cap(m, v3(7.0, 6.0, 0.0), v3(14.0, 12.0, 4.0 + bob), 2.6), [0.85, 0.55, 0.15]);
                    let h = join(h, cap(q, v3(0.0, 5.0, 11.0), v3(0.0, 8.0, 18.0), 2.0), [0.95, 0.3, 0.25]);
                    eyes(h, q, v3(0.0, 11.0, 5.0), 4.2, 3.0)
                }
                2 => {
                    let fur = (q.x * 1.6).sin() * (q.z * 1.6).sin() * 0.7;
                    let h = ((q.len() - r - fur) * 0.8, [0.88, 0.95, 1.0]);
                    let h = join(h, sph(q, v3(0.0, 6.5, 0.0), 8.4), [0.45, 0.65, 0.95]);
                    let h = join(h, sph(m, v3(14.0, 5.0, -4.0 + bob * 2.0), 5.0), [0.88, 0.95, 1.0]);
                    let h = join(h, cap(m, v3(3.0, 14.0, -3.0), v3(3.0, 14.8, -6.0), 1.1), WHITE);
                    eyes(h, q, v3(0.0, 13.0, 4.0), 3.6, 2.6)
                }
                3 => {
                    let c = if pull > 0.0 { [0.95, 0.3, 0.6] } else if pull < 0.0 { [0.3, 0.9, 0.9] } else { [0.55, 0.32, 0.85] };
                    let h = (sph(q, v3(0.0, 0.0, 3.0), r - 1.5), c);
                    let a = q.y.atan2(q.x);
                    let wave = (a * 8.0 + bob).cos();
                    let l = v(q.x, q.y).len();
                    let skirt = extrude(l - 15.0 - wave * 5.0, q.z + 8.0, 1.4) - 1.2;
                    let h = join(h, skirt * 0.55, lit(c, 0.85, 0.0));
                    eyes(h, q, v3(0.0, 10.0, 6.0), 4.4, 3.4)
                }
                4 => {
                    let l = v(q.x, q.y).len();
                    let teeth = if (q.y.atan2(q.x) * 1.91).rem_euclid(1.0) < 0.5 { 1.5 } else { 0.0 };
                    let h = (extrude(l - r - teeth, q.z + 3.0, 5.0) * 0.8, [0.82, 0.60, 0.25]);
                    let h = join(h, sph(q, v3(0.0, 0.0, 3.0), 10.0), [0.40, 0.44, 0.55]);
                    let h = join(h, extrude(v(q.x, q.z - 5.0).len() - 5.0, q.y - 9.5, 0.8), WHITE);
                    eyes(h, q, v3(0.0, 9.5, 7.0), 3.2, 2.2)
                }
                _ => {
                    let h = (sph(q, V3::default(), r - 0.5), [0.36, 0.16, 0.55]);
                    let zag = (q.y.atan2(q.x) * 7.0).cos() * 2.0;
                    let crown = extrude((v(q.x, q.y).len() - 9.5).abs() - 1.0, q.z - 14.0, 3.0 + zag);
                    let h = join(h, crown * 0.6, GOLD);
                    let h = join(h, cap(m, v3(1.0, 13.5, -3.0), v3(6.0, 11.5, -1.5 + bob), 1.4), WHITE);
                    eyes(h, q, v3(0.0, 12.0, 4.0), 5.0, 3.4)
                }
            };
            (d * k, c)
        });
    }

    // ---- 2D overlay ----------------------------------------------------------

    pub fn rect(&mut self, x: i32, y: i32, w: i32, h: i32, c: Col, a: f32) {
        for j in y.max(0)..(y + h).min(H as i32) {
            for i in x.max(0)..(x + w).min(W as i32) {
                let k = j as usize * W + i as usize;
                self.col[k] = blend(self.col[k], c, a);
            }
        }
    }
    pub fn panel(&mut self, x: i32, y: i32, w: i32, h: i32) {
        self.rect(x, y, w, h, [0.95, 0.80, 0.35], 1.0);
        self.rect(x + 1, y + 1, w - 2, h - 2, [0.10, 0.09, 0.22], 1.0);
        self.rect(x + 2, y + 2, w - 4, 1, [0.35, 0.32, 0.6], 1.0);
    }
    /// Draws text with a dark drop shadow; returns the x after it.
    pub fn text(&mut self, x: i32, y: i32, s: &str, c: Col) -> i32 {
        for (dx, dy, c) in [(1, 1, [0.03, 0.02, 0.08]), (0, 0, c)] {
            for (i, ch) in s.bytes().enumerate() {
                let g = FONT[(ch.to_ascii_uppercase().clamp(32, 95) - 32) as usize];
                for (cx, bits) in g.iter().enumerate() {
                    for row in 0..8 {
                        if bits >> row & 1 == 1 {
                            self.rect(x + (i * 6 + cx) as i32 + dx, y + row + dy, 1, 1, c, 1.0);
                        }
                    }
                }
            }
        }
        x + s.len() as i32 * 6
    }
    pub fn center(&mut self, y: i32, s: &str, c: Col) {
        self.text((W as i32 - s.len() as i32 * 6 + 1) / 2, y, s, c);
    }
    /// Double-size text for titles.
    pub fn big(&mut self, y: i32, s: &str, c: Col) {
        let x = (W as i32 - s.len() as i32 * 12 + 2) / 2;
        for (dx, dy, k) in [(2, 2, 0.0), (0, 0, 1.0)] {
            for (i, ch) in s.bytes().enumerate() {
                let g = FONT[(ch.to_ascii_uppercase().clamp(32, 95) - 32) as usize];
                for (cx, bits) in g.iter().enumerate() {
                    for row in 0..8 {
                        if bits >> row & 1 == 1 {
                            let shade = lit(c, (1.0 - row as f32 * 0.07) * k, 0.0);
                            self.rect(x + (i * 12 + cx * 2) as i32 + dx, y + row * 2 + dy, 2, 2, shade, 1.0);
                        }
                    }
                }
            }
        }
    }
    /// Blacks out everything beyond `r` pixels from a point (room wipe).
    pub fn iris(&mut self, sx: f32, sy: f32, r: f32) {
        for y in 0..H {
            for x in 0..W {
                if v(x as f32 - sx, y as f32 - sy).len() > r {
                    self.col[y * W + x] = [0.0; 3];
                }
            }
        }
    }
    /// Converts to the framebuffer with ordered dithering to 5 bits a channel.
    pub fn present(&mut self) {
        const BAYER: [f32; 16] =
            [0.0, 8.0, 2.0, 10.0, 12.0, 4.0, 14.0, 6.0, 3.0, 11.0, 1.0, 9.0, 15.0, 7.0, 13.0, 5.0];
        for (i, c) in self.col.iter().enumerate() {
            let d = (BAYER[(i / W % 4) * 4 + i % W % 4] + 0.5) / 16.0;
            let q = |a: f32| {
                let n = (a.clamp(0.0, 1.0) * 31.0 + d * 0.98) as u32;
                n.min(31) * 255 / 31
            };
            self.fb[i] = 0xff00_0000 | q(c[2]) << 16 | q(c[1]) << 8 | q(c[0]);
        }
    }
}

/// 5x7 column font for ASCII 32..=95. `[` is a star, `\` a coin, `]` a key and
/// `^` an up arrow.
const FONT: [[u8; 5]; 64] = [
    [0x00, 0x00, 0x00, 0x00, 0x00],
    [0x00, 0x00, 0x5F, 0x00, 0x00],
    [0x00, 0x07, 0x00, 0x07, 0x00],
    [0x14, 0x7F, 0x14, 0x7F, 0x14],
    [0x24, 0x2A, 0x7F, 0x2A, 0x12],
    [0x23, 0x13, 0x08, 0x64, 0x62],
    [0x36, 0x49, 0x56, 0x20, 0x50],
    [0x00, 0x00, 0x07, 0x00, 0x00],
    [0x00, 0x1C, 0x22, 0x41, 0x00],
    [0x00, 0x41, 0x22, 0x1C, 0x00],
    [0x2A, 0x1C, 0x7F, 0x1C, 0x2A],
    [0x08, 0x08, 0x3E, 0x08, 0x08],
    [0x00, 0x80, 0x70, 0x30, 0x00],
    [0x08, 0x08, 0x08, 0x08, 0x08],
    [0x00, 0x00, 0x60, 0x60, 0x00],
    [0x20, 0x10, 0x08, 0x04, 0x02],
    [0x3E, 0x51, 0x49, 0x45, 0x3E],
    [0x00, 0x42, 0x7F, 0x40, 0x00],
    [0x72, 0x49, 0x49, 0x49, 0x46],
    [0x21, 0x41, 0x49, 0x4D, 0x33],
    [0x18, 0x14, 0x12, 0x7F, 0x10],
    [0x27, 0x45, 0x45, 0x45, 0x39],
    [0x3C, 0x4A, 0x49, 0x49, 0x31],
    [0x41, 0x21, 0x11, 0x09, 0x07],
    [0x36, 0x49, 0x49, 0x49, 0x36],
    [0x46, 0x49, 0x49, 0x29, 0x1E],
    [0x00, 0x00, 0x14, 0x00, 0x00],
    [0x00, 0x40, 0x34, 0x00, 0x00],
    [0x00, 0x08, 0x14, 0x22, 0x41],
    [0x14, 0x14, 0x14, 0x14, 0x14],
    [0x00, 0x41, 0x22, 0x14, 0x08],
    [0x02, 0x01, 0x59, 0x09, 0x06],
    [0x3E, 0x41, 0x5D, 0x59, 0x4E],
    [0x7C, 0x12, 0x11, 0x12, 0x7C],
    [0x7F, 0x49, 0x49, 0x49, 0x36],
    [0x3E, 0x41, 0x41, 0x41, 0x22],
    [0x7F, 0x41, 0x41, 0x41, 0x3E],
    [0x7F, 0x49, 0x49, 0x49, 0x41],
    [0x7F, 0x09, 0x09, 0x09, 0x01],
    [0x3E, 0x41, 0x41, 0x51, 0x73],
    [0x7F, 0x08, 0x08, 0x08, 0x7F],
    [0x00, 0x41, 0x7F, 0x41, 0x00],
    [0x20, 0x40, 0x41, 0x3F, 0x01],
    [0x7F, 0x08, 0x14, 0x22, 0x41],
    [0x7F, 0x40, 0x40, 0x40, 0x40],
    [0x7F, 0x02, 0x1C, 0x02, 0x7F],
    [0x7F, 0x04, 0x08, 0x10, 0x7F],
    [0x3E, 0x41, 0x41, 0x41, 0x3E],
    [0x7F, 0x09, 0x09, 0x09, 0x06],
    [0x3E, 0x41, 0x51, 0x21, 0x5E],
    [0x7F, 0x09, 0x19, 0x29, 0x46],
    [0x26, 0x49, 0x49, 0x49, 0x32],
    [0x03, 0x01, 0x7F, 0x01, 0x03],
    [0x3F, 0x40, 0x40, 0x40, 0x3F],
    [0x1F, 0x20, 0x40, 0x20, 0x1F],
    [0x3F, 0x40, 0x38, 0x40, 0x3F],
    [0x63, 0x14, 0x08, 0x14, 0x63],
    [0x03, 0x04, 0x78, 0x04, 0x03],
    [0x61, 0x59, 0x49, 0x4D, 0x43],
    [0x24, 0x1C, 0x1F, 0x1C, 0x24],
    [0x1C, 0x22, 0x2A, 0x22, 0x1C],
    [0x0E, 0x11, 0x0E, 0x04, 0x1C],
    [0x04, 0x02, 0x7F, 0x02, 0x04],
    [0x40, 0x40, 0x40, 0x40, 0x40],
];
