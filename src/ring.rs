//! A duel on screen and at the keyboard: whose hands move whom, the way in
//! from the board and back, and the figures, pillars and lights of the ring.

use crate::audio::Sound;
use crate::duel::{self, Act, Bot, Duel, Fighter, Hands, Puff, V2, stats};
use crate::game::Played;
use crate::model::{Break, Pose};
use crate::raster::Vec3;
use crate::rng::Rng;
use crate::scene::{Camera, Figure, Fx};
use cozy_chess::{Board, Color, Move, Piece, Square};
use std::f32::consts::{PI, TAU};
use std::time::{Duration, Instant};

/// The camera dives at the square, then the two stand ready, then they fight.
pub const DIVE: f32 = 0.7;
const READY: f32 = 1.0;
/// and a while to see who fell
const AFTER: f32 = 1.5;

/// How long a key counts as held without word from the terminal, for those
/// that do not tell when a key is let go: until its repeats begin, and
/// between them.
const PRE_REPEAT: Duration = Duration::from_millis(260);
const REPEAT_GAP: Duration = Duration::from_millis(110);
/// A press just before the piece is ready still counts.
const LATCH: f32 = 0.16;

#[derive(Clone, Copy, Default)]
struct Hold {
    down: bool,
    last: Option<Instant>,
    repeats: u32,
}

/// One player's keys.
#[derive(Clone, Copy, Default)]
pub struct Keys {
    /// left, right, up, down
    hold: [Hold; 4],
    /// where a press sent the piece, for two at a keyboard that tells
    /// nothing of releases: it walks on until told otherwise
    steer: V2,
    strike: f32,
    dodge: f32,
}

#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum Press {
    Way(usize),
    Strike,
    Dodge,
}

const WAYS: [V2; 4] = [(-1.0, 0.0), (1.0, 0.0), (0.0, -1.0), (0.0, 1.0)];

impl Keys {
    fn walk(&self, exact: bool, steer: bool, now: Instant) -> V2 {
        if steer {
            return self.steer;
        }
        let mut w = (0.0, 0.0);
        for (h, d) in self.hold.iter().zip(WAYS) {
            let on = if exact {
                h.down
            } else {
                h.last.is_some_and(|l| now.duration_since(l) <= if h.repeats == 0 { PRE_REPEAT } else { REPEAT_GAP })
            };
            if on {
                w = (w.0 + d.0, w.1 + d.1);
            }
        }
        w
    }
}

pub struct Bout {
    pub duel: Duel,
    pub mv: Move,
    pub p: Played,
    bots: [Bot; 2],
    /// whose hands: true a person's, false the computer's
    pub human: [bool; 2],
    keys: [Keys; 2],
    /// the terminal reports releases
    exact: bool,
    steer: bool,
    /// seconds since the bout began
    pub t: f32,
    crowd: Vec<(Piece, Color)>,
    cheer: f32,
}

impl Bout {
    pub fn new(mv: Move, p: Played, board: &Board, human: [bool; 2], level: usize, exact: bool, seed: u64) -> Bout {
        let (taken, at) = p.captured.expect("a duel is over a capture");
        let mut rng = Rng::new(seed);
        // everyone who is left looks on, White on one side, Black on the other
        let mut crowd = Vec::new();
        for c in Color::ALL {
            let mut v: Vec<Piece> = board.colors(c).into_iter().filter(|s| *s != p.from && *s != at).filter_map(|s| board.piece_on(s)).collect();
            v.sort_by_key(|&k| -crate::game::value(k));
            crowd.extend(v.into_iter().take(7).map(|k| (k, c)));
        }
        Bout {
            duel: Duel::new((p.piece, p.colour), taken, at),
            mv,
            bots: [Bot::new(level, rng.next()), Bot::new(level, rng.next())],
            human,
            keys: [Keys::default(); 2],
            exact,
            steer: !exact && human[0] && human[1],
            t: 0.0,
            crowd,
            cheer: 9.0,
            p,
        }
    }

    pub fn done(&self) -> bool {
        self.duel.over >= AFTER
    }

    pub fn won(&self) -> bool {
        self.duel.winner == Some(0)
    }

    /// In the ring yet, or still diving at the board?
    pub fn inside(&self) -> bool {
        self.t >= DIVE
    }

    pub fn ready(&self) -> bool {
        self.t < DIVE + READY
    }

    /// Hands a person's piece to the computer, or back.
    pub fn hand_over(&mut self, who: [bool; 2]) {
        self.human = if self.human == [false; 2] { who } else { [false; 2] };
        self.keys = [Keys::default(); 2];
    }

    /// Which of the two (0 the taker) plays `c`.
    pub fn index(&self, c: Color) -> usize {
        usize::from(self.duel.f[0].colour != c)
    }

    pub fn press(&mut self, i: usize, k: Press, down: bool, repeat: bool) {
        let keys = &mut self.keys[i];
        match k {
            Press::Way(w) => {
                let h = &mut keys.hold[w];
                h.down = down;
                if down {
                    h.repeats = if repeat || h.last.is_some_and(|l| l.elapsed() < PRE_REPEAT) { h.repeats + 1 } else { 0 };
                    h.last = Some(Instant::now());
                    if !repeat {
                        // the same way again stops
                        keys.steer = if keys.steer == WAYS[w] { (0.0, 0.0) } else { WAYS[w] };
                    }
                } else {
                    h.last = None;
                }
            }
            Press::Strike if down => keys.strike = LATCH,
            Press::Dodge if down => keys.dodge = LATCH,
            _ => {}
        }
    }

    pub fn step(&mut self, dt: f32) -> Vec<Sound> {
        self.t += dt;
        self.cheer += dt;
        if self.ready() {
            return Vec::new();
        }
        let now = Instant::now();
        let (human, exact, steer) = (self.human, self.exact, self.steer);
        let (keys, bots) = (&mut self.keys, &mut self.bots);
        self.duel.advance(dt, |d| {
            [0, 1].map(|i| {
                if !human[i] {
                    return bots[i].hands(d, i);
                }
                let k = &mut keys[i];
                let h = Hands { walk: k.walk(exact, steer, now), strike: k.strike > 0.0, dodge: k.dodge > 0.0 };
                if d.f[i].act != Act::Ready {
                    // the press has done its work, or waits its short while
                    k.strike -= duel::DT;
                    k.dodge -= duel::DT;
                } else {
                    k.strike = 0.0;
                    k.dodge = (k.dodge - duel::DT).max(0.0);
                }
                h
            })
        });
        let out = std::mem::take(&mut self.duel.sounds);
        if out.iter().any(|s| matches!(s, Sound::Capture | Sound::Shatter)) {
            self.cheer = 0.0;
        }
        out
    }

    pub fn camera(&self) -> Camera {
        // a slow drift in at the end, on the one left standing
        let mut target = Vec3::new(0.0, 0.35, -0.15);
        let mut zoom = 1.62;
        if let Some(w) = self.duel.winner {
            let k = (self.duel.over / AFTER).clamp(0.0, 1.0);
            let k = k * k * (3.0 - 2.0 * k);
            let p = self.duel.f[w].pos;
            target = target.add(Vec3::new(p.0, 0.45, p.1).sub(target).scale(k * 0.7));
            zoom += 0.7 * k;
        }
        Camera { yaw: 0.0, pitch: 0.80, zoom, target }
    }

    pub fn figures(&self) -> (Vec<Figure>, Vec<Fx>) {
        let d = &self.duel;
        let mut figs = Vec::new();
        let mut fx = Vec::new();
        // the crowd, on the far half of the ring's edge
        let mut n = [0usize; 2];
        for (k, c) in &self.crowd {
            let side = self.index(*c);
            let i = n[side];
            n[side] += 1;
            let a = -PI * (0.555 + 0.082 * i as f32);
            let x = a.cos() * 4.15;
            let mut pose = Pose::at(Vec3::new(if side == 0 { x } else { -x }, 0.0, a.sin() * 3.75), 0.0);
            pose.size = 0.8;
            pose.yaw = (-pose.pos.x).atan2(-pose.pos.z);
            let glad = d.f[1 - side].hurt < 0.9;
            if glad {
                pose.lift = 0.22 * ((self.cheer * 13.0 + i as f32 * 1.7).sin()).max(0.0) * (1.0 - d.f[1 - side].hurt / 0.9);
            }
            figs.push(Figure { piece: *k, colour: *c, pose, pick: 0 });
        }
        for (i, f) in d.f.iter().enumerate() {
            let mut pose = pose(f, &mut fx);
            if let Some(w) = d.winner
                && w != i
            {
                pose.broken = match d.f[w].piece {
                    Piece::Bishop | Piece::Queen => Break::Dissolve((d.over / 0.9).min(1.0)),
                    Piece::King => Break::Split(d.over, Vec3::new(1.0, 0.0, 0.0)),
                    _ => Break::Shatter(d.over),
                };
                if d.over > 1.1 {
                    continue;
                }
            }
            // whose is whose: a mark over a person's piece
            if self.human[i] && d.winner.is_none() {
                let bob = 0.06 * (self.t * 5.0).sin();
                let rgb = if f.colour == Color::White { [255.0, 214.0, 90.0] } else { [255.0, 90.0, 100.0] };
                fx.push(Fx::Spark { pos: pose.pos.add(Vec3::new(0.0, 1.62 + bob + pose.lift, 0.0)), size: 0.10, rgb });
            }
            figs.push(Figure { piece: f.piece, colour: f.colour, pose, pick: 0 });
        }
        self.lights(&mut fx);
        (figs, fx)
    }

    fn lights(&self, fx: &mut Vec<Fx>) {
        let d = &self.duel;
        for s in &d.shots {
            let k = (s.age / s.life).clamp(0.0, 1.0);
            if s.stone {
                fx.push(Fx::Stone { pos: at(s.pos, 0.8 * (1.0 - k) + 1.6 * 4.0 * k * (1.0 - k) * 0.6 + 0.06), r: 0.13, rgb: [170.0, 158.0, 146.0] });
                // where it will come down
                let left = s.life - s.age;
                let down = (s.pos.0 + s.vel.0 * left, s.pos.1 + s.vel.1 * left);
                for p in duel::round(down, 0.5, 10) {
                    fx.push(Fx::Spark { pos: at(p, 0.03), size: 0.035, rgb: [255.0, 150.0, 60.0] });
                }
            } else {
                let tail = (s.pos.0 - s.vel.0 * 0.09, s.pos.1 - s.vel.1 * 0.09);
                fx.push(Fx::Beam { a: at(tail, 0.6), b: at(s.pos, 0.6), width: 0.07, rgb: [200.0, 235.0, 255.0] });
                fx.push(Fx::Spark { pos: at(s.pos, 0.6), size: 0.12, rgb: [255.0, 255.0, 255.0] });
            }
        }
        for (puff, p, t) in &d.puffs {
            match puff {
                Puff::Hit => burst(fx, at(*p, 0.5), *t, 12, [255.0, 220.0, 130.0], 2.2),
                Puff::Stone => burst(fx, at(*p, 0.1), *t, 14, [230.0, 190.0, 140.0], 1.8),
                Puff::Dust | Puff::Ring => {
                    let (reach, len, rgb, y) = if *puff == Puff::Ring { (stats(Piece::Queen).reach, 0.35, [255.0, 130.0, 235.0], 0.45) } else { (stats(Piece::Knight).reach, 0.4, [214.0, 194.0, 156.0], 0.08) };
                    if *t < len {
                        let k = t / len;
                        for q in duel::round(*p, reach * (0.25 + 0.75 * k), 30) {
                            fx.push(Fx::Spark { pos: at(q, y + 0.2 * k), size: 0.085 * (1.0 - 0.6 * k), rgb });
                        }
                    }
                }
                Puff::Sweep(aim) => {
                    if *t < 0.22 {
                        let a0 = aim.1.atan2(aim.0);
                        for i in 0..16 {
                            let a = a0 + (i as f32 / 15.0 - 0.5) * 2.6 * (0.4 + t / 0.22 * 0.6);
                            fx.push(Fx::Spark { pos: at((p.0 + a.cos() * 1.1, p.1 + a.sin() * 1.1), 0.5), size: 0.07 * (1.0 - t / 0.3), rgb: [255.0, 250.0, 225.0] });
                        }
                    }
                }
            }
        }
        // the ring's edge, and a hotter one once it closes
        let r = d.ring();
        let hot = r < duel::RING;
        let n = 72;
        for (i, p) in duel::round((0.0, 0.0), r, n).enumerate() {
            let flick = 0.5 + 0.5 * (self.t * 9.0 + i as f32 * 2.4).sin();
            let (rgb, size, y) = if hot { ([255.0, 90.0 + 110.0 * flick, 30.0], 0.06 + 0.05 * flick, 0.05 + 0.18 * flick) } else { ([150.0, 116.0, 54.0], 0.035, 0.02) };
            fx.push(Fx::Spark { pos: at(p, y), size, rgb });
        }
    }
}

fn at(p: V2, y: f32) -> Vec3 {
    Vec3::new(p.0, y, p.1)
}

fn burst(fx: &mut Vec<Fx>, at: Vec3, t: f32, n: u32, rgb: [f32; 3], speed: f32) {
    if t > 0.45 {
        return;
    }
    for i in 0..n {
        let a = i as f32 / n as f32 * TAU + 0.3;
        let up = 0.4 + 0.9 * ((i * 7 % 5) as f32 / 4.0);
        let pos = at.add(Vec3::new(a.cos(), up, a.sin()).scale(speed * t)).add(Vec3::new(0.0, -4.0 * t * t, 0.0));
        fx.push(Fx::Spark { pos: Vec3::new(pos.x, pos.y.max(0.03), pos.z), size: 0.075 * (1.0 - t / 0.45), rgb });
    }
}

/// How a fighter stands at this moment.
fn pose(f: &Fighter, fx: &mut Vec<Fx>) -> Pose {
    let s = stats(f.piece);
    let mut p = Pose::at(at(f.pos, 0.0), f.face.0.atan2(f.face.1));
    let forward = Vec3::new(f.face.0, 0.0, f.face.1);
    // a rocking walk
    p.roll = 0.09 * (f.walked * 7.0).sin();
    p.lift = 0.05 * (f.walked * 7.0).cos().abs() * (f.walked * 9.0).min(1.0);
    p.flash = (1.0 - f.hurt / 0.22).clamp(0.0, 1.0);
    p.lean = -0.4 * (1.0 - f.hurt / 0.25).clamp(0.0, 1.0);
    let rest = if f.piece == Piece::Pawn { 1.05 } else { 0.25 };
    p.arm = rest;
    let wind = if let Act::Windup(t) = f.act { t / s.windup } else { 0.0 };
    // 1 at the blow, falling to 0
    let follow = if let Act::Recover(t) = f.act { (1.0 - t / 0.25).max(0.0) } else { 0.0 };
    match f.piece {
        Piece::Pawn => {
            p.arm = rest + 0.5 * wind.max(follow);
            p.pos = p.pos.add(forward.scale(0.35 * follow - 0.12 * wind));
            p.lean += 0.2 * follow;
        }
        Piece::King => {
            p.arm = rest - 1.0 * wind + 1.7 * follow;
            p.yaw += 0.5 * wind - 0.6 * follow;
        }
        Piece::Knight => {
            p.lift += 0.85 * 4.0 * wind * (1.0 - wind);
            p.lean += -0.6 * wind + 0.5 * follow;
        }
        Piece::Bishop => {
            p.arm = rest + 0.9 * wind.max(follow);
            p.flash = p.flash.max(0.5 * wind);
            if wind > 0.0 {
                fx.push(Fx::Spark { pos: p.tip_world(Piece::Bishop), size: 0.05 + 0.09 * wind, rgb: [220.0, 240.0, 255.0] });
            }
        }
        Piece::Rook => p.squash = 1.0 - 0.18 * wind + 0.12 * follow,
        Piece::Queen => {
            p.yaw += TAU * wind;
            p.lift += 0.3 * wind + 0.2 * follow;
            p.arm = rest + 0.9 * wind.max(follow);
        }
    }
    if let Act::Dodge(_) = f.act {
        p.squash = 0.72;
        p.lean += 0.5;
        for k in 1..4 {
            let back = 0.22 * k as f32;
            fx.push(Fx::Spark { pos: at((f.pos.0 - f.face.0 * back, f.pos.1 - f.face.1 * back), 0.25), size: 0.07 - 0.015 * k as f32, rgb: [190.0, 180.0, 170.0] });
        }
    }
    p
}

/// The ring's floor takes the colour of the square fought over.
pub fn floor(sq: Square) -> [f32; 3] {
    if duel::light(sq) { [214.0, 200.0, 168.0] } else { [118.0, 92.0, 70.0] }
}

#[cfg(test)]
mod tests {
    use super::*;
    use crate::game::{describe, find_move};

    fn bout(human: [bool; 2], exact: bool) -> Bout {
        let b: Board = "6k1/8/8/3r4/8/2N5/8/6K1 w - - 0 1".parse().unwrap();
        let m = find_move(&b, Square::C3, Square::D5, None).unwrap();
        Bout::new(m, describe(&b, m), &b, human, 1, exact, 3)
    }

    #[test]
    fn a_bout_runs_to_its_end_and_draws_all_the_way() {
        let mut b = bout([false; 2], true);
        for _ in 0..60 * 60 {
            b.step(1.0 / 30.0);
            let (figs, fx) = b.figures();
            assert!(!figs.is_empty() && fx.len() < 400);
            if b.done() {
                return;
            }
        }
        panic!("no end");
    }

    #[test]
    fn held_keys_walk_and_a_press_strikes() {
        let mut b = bout([true, true], true);
        b.t = 5.0;
        b.press(0, Press::Way(2), true, false);
        let y = b.duel.f[0].pos.1;
        for _ in 0..10 {
            b.step(1.0 / 30.0);
        }
        assert!(b.duel.f[0].pos.1 < y - 0.3, "up is away");
        b.press(0, Press::Way(2), false, false);
        let y = b.duel.f[0].pos.1;
        b.step(1.0 / 30.0);
        assert_eq!(b.duel.f[0].pos.1, y, "let go, it stands");
        b.press(1, Press::Strike, true, false);
        b.step(1.0 / 30.0);
        assert!(matches!(b.duel.f[1].act, Act::Windup(_)));
        for _ in 0..60 {
            b.step(1.0 / 30.0);
        }
        assert_eq!(b.duel.f[1].act, Act::Ready, "one press, one blow");
    }

    #[test]
    fn two_at_a_plain_keyboard_steer() {
        let mut b = bout([true, true], false);
        b.t = 5.0;
        b.press(0, Press::Way(3), true, false);
        b.press(1, Press::Way(2), true, false);
        std::thread::sleep(Duration::from_millis(300));
        let (a, c) = (b.duel.f[0].pos.1, b.duel.f[1].pos.1);
        for _ in 0..6 {
            b.step(1.0 / 30.0);
        }
        assert!(b.duel.f[0].pos.1 > a && b.duel.f[1].pos.1 < c, "both walk on");
    }
}
