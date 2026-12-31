//! A duel: the taker and the taken really fight, in a round ring, and the
//! winner keeps the square. Runs at a fixed step on its own random numbers,
//! so the same seed and the same hands give the same fight.
//!
//! Ring space: the middle at the origin, x and z on the floor, one unit a
//! figure's width (as on the board).

use crate::audio::Sound;
use crate::rng::Rng;
use cozy_chess::{Color, Piece, Square};
use std::f32::consts::TAU;

pub const DT: f32 = 1.0 / 60.0;
/// the ring's radius at the start, and at its smallest
pub const RING: f32 = 3.2;
const RING_END: f32 = 0.9;
/// when the ring begins to close, and how long that takes
pub const CLOSING: f32 = 20.0;
const CLOSE_LEN: f32 = 14.0;
/// health lost a second outside the ring
const BURN: f32 = 18.0;
pub const BODY: f32 = 0.30;
pub const PILLAR: f32 = 0.30;
const DODGE_LEN: f32 = 0.22;
const DODGE_SPEED: f32 = 6.5;
const DODGE_WAIT: f32 = 1.4;
/// the taker comes with a run-up: this much more health
const CHARGE: f32 = 1.12;
/// on a square of its own colour a piece has this much more health
const HOME: f32 = 1.12;

pub type V2 = (f32, f32);

fn add(a: V2, b: V2) -> V2 {
    (a.0 + b.0, a.1 + b.1)
}
fn sub(a: V2, b: V2) -> V2 {
    (a.0 - b.0, a.1 - b.1)
}
fn mul(a: V2, k: f32) -> V2 {
    (a.0 * k, a.1 * k)
}
fn dot(a: V2, b: V2) -> f32 {
    a.0 * b.0 + a.1 * b.1
}
pub fn len(a: V2) -> f32 {
    dot(a, a).sqrt()
}
fn norm(a: V2) -> V2 {
    let l = len(a);
    if l < 1e-4 { (0.0, 0.0) } else { (a.0 / l, a.1 / l) }
}

/// What a piece is like in the ring.
#[derive(Clone, Copy, Debug)]
pub struct Stats {
    pub health: f32,
    pub speed: f32,
    pub damage: f32,
    /// how far the blow carries
    pub reach: f32,
    /// from the press to the blow, and from the blow to the next press
    pub windup: f32,
    pub recover: f32,
}

pub fn stats(p: Piece) -> Stats {
    let s = |health, speed, damage, reach, windup, recover| Stats { health, speed, damage, reach, windup, recover };
    match p {
        // a quick spear
        Piece::Pawn => s(55.0, 2.55, 11.5, 1.25, 0.12, 0.38),
        // a leap that lands in a ring of dust
        Piece::Knight => s(80.0, 2.8, 19.5, 1.03, 0.37, 0.59),
        // a bolt of light, straight and far
        Piece::Bishop => s(80.0, 2.4, 16.0, 6.0, 0.23, 0.60),
        // a slow stone that flies over pillars
        Piece::Rook => s(114.0, 1.8, 25.0, 5.0, 0.28, 0.85),
        // a ring of light all round her
        Piece::Queen => s(110.0, 2.75, 20.0, 1.80, 0.29, 0.73),
        // one great sweep of the sword
        Piece::King => s(116.0, 2.2, 25.0, 1.32, 0.30, 0.66),
    }
}

/// How a piece fights, for the line under the duel.
pub fn weapon(p: Piece) -> &'static str {
    match p {
        Piece::Pawn => "spear: quick jabs, get close",
        Piece::Knight => "leap: jump on them",
        Piece::Bishop => "light: a bolt, straight and far",
        Piece::Rook => "stones: they fly over pillars",
        Piece::Queen => "ring of light: hits all round",
        Piece::King => "sword: one great sweep",
    }
}

/// The chance that `a`, taking, beats `d`, for the computer's choice of
/// captures: measured by `the_odds_table` with equal hands on both sides.
/// `level` is the strength both fight at: the computer cannot know how good
/// a person is, so it takes them for its equal.
pub fn odds(level: usize, a: Piece, d: Piece) -> f32 {
    ODDS[level.min(2)][a as usize][d as usize]
}

// easy, normal, hard; taker down, taken across: pawn knight bishop rook
// queen king
#[rustfmt::skip]
const ODDS: [[[f32; 6]; 6]; 3] = [[
    [0.61, 0.67, 0.38, 0.05, 0.01, 0.01],
    [0.57, 0.61, 0.40, 0.18, 0.01, 0.01],
    [0.83, 0.75, 0.65, 0.20, 0.02, 0.12],
    [0.98, 0.91, 0.91, 0.55, 0.23, 0.50],
    [0.99, 0.99, 0.99, 0.89, 0.62, 0.92],
    [0.99, 0.99, 0.96, 0.71, 0.17, 0.61],
], [
    [0.67, 0.35, 0.38, 0.19, 0.12, 0.25],
    [0.84, 0.60, 0.85, 0.94, 0.06, 0.37],
    [0.83, 0.38, 0.63, 0.18, 0.62, 0.83],
    [0.90, 0.14, 0.89, 0.58, 0.53, 0.74],
    [0.97, 0.99, 0.64, 0.69, 0.66, 0.91],
    [0.82, 0.84, 0.29, 0.47, 0.26, 0.65],
], [
    [0.81, 0.02, 0.42, 0.30, 0.09, 0.32],
    [0.99, 0.62, 0.96, 0.90, 0.44, 0.49],
    [0.79, 0.22, 0.63, 0.12, 0.65, 0.90],
    [0.81, 0.20, 0.91, 0.56, 0.80, 0.84],
    [0.95, 0.89, 0.58, 0.46, 0.71, 0.92],
    [0.75, 0.69, 0.17, 0.36, 0.25, 0.69],
]];

/// One tick of one player's hands.
#[derive(Clone, Copy, Debug, Default, PartialEq)]
pub struct Hands {
    /// where to walk (any length; only the direction counts)
    pub walk: V2,
    pub strike: bool,
    pub dodge: bool,
}

#[derive(Clone, Copy, Debug, PartialEq)]
pub enum Act {
    Ready,
    /// seconds into the wind-up
    Windup(f32),
    /// seconds since the blow
    Recover(f32),
    Dodge(f32),
}

#[derive(Clone, Copy, Debug)]
pub struct Fighter {
    pub piece: Piece,
    pub colour: Color,
    pub pos: V2,
    /// unit vector the figure faces
    pub face: V2,
    pub health: f32,
    pub full: f32,
    pub act: Act,
    /// seconds since the last hit taken
    pub hurt: f32,
    pub dodge_wait: f32,
    shove: V2,
    aim: V2,
    pub walked: f32,
}

#[derive(Clone, Copy, Debug)]
pub struct Shot {
    /// index of the fighter who sent it
    pub from: usize,
    pub stone: bool,
    pub pos: V2,
    pub vel: V2,
    pub age: f32,
    pub life: f32,
    pub damage: f32,
}

#[derive(Clone, Copy, Debug, PartialEq)]
pub enum Puff {
    Hit,
    Dust,
    Ring,
    Sweep(V2),
    Stone,
}

pub struct Duel {
    /// 0 the taker, 1 the taken
    pub f: [Fighter; 2],
    pub shots: Vec<Shot>,
    /// effects: what, where, seconds since
    pub puffs: Vec<(Puff, V2, f32)>,
    pub pillars: Vec<V2>,
    pub t: f32,
    pub winner: Option<usize>,
    /// seconds since the end
    pub over: f32,
    pub square: Square,
    pub sounds: Vec<Sound>,
    left: f32,
}

pub fn light(sq: Square) -> bool {
    (sq.file() as usize + sq.rank() as usize) % 2 == 1
}

/// Does `c` stand on its own colour here?
pub fn home(c: Color, sq: Square) -> bool {
    light(sq) == (c == Color::White)
}

impl Duel {
    pub fn new(taker: (Piece, Color), taken: Piece, square: Square) -> Duel {
        let make = |piece: Piece, colour: Color, first: bool| {
            let mut health = stats(piece).health;
            if first {
                health *= CHARGE;
            }
            if home(colour, square) {
                health *= HOME;
            }
            let x = if first { -2.2 } else { 2.2 };
            Fighter {
                piece,
                colour,
                pos: (x, 0.0),
                face: (-x.signum(), 0.0),
                health,
                full: health,
                act: Act::Ready,
                hurt: 9.0,
                dodge_wait: 0.0,
                shove: (0.0, 0.0),
                aim: (-x.signum(), 0.0),
                walked: 0.0,
            }
        };
        // the pillars stand differently on every square, the same for both
        let turn = (square as usize * 7 % 16) as f32 / 16.0 * 0.6 + 0.5;
        let r = 1.25 + 0.25 * (square as usize % 3) as f32;
        let pillars = if square as usize % 4 == 3 {
            vec![(0.0, 1.2), (0.0, -1.2)]
        } else {
            [turn, -turn].iter().flat_map(|a| [(a.cos() * r, a.sin() * r), (-a.cos() * r, -a.sin() * r)]).collect()
        };
        Duel { f: [make(taker.0, taker.1, true), make(taken, !taker.1, false)], shots: Vec::new(), puffs: Vec::new(), pillars, t: 0.0, winner: None, over: 0.0, square, sounds: Vec::new(), left: 0.0 }
    }

    /// The ring's radius now.
    pub fn ring(&self) -> f32 {
        let k = ((self.t - CLOSING) / CLOSE_LEN).clamp(0.0, 1.0);
        RING + (RING_END - RING) * k
    }

    /// Moves on by `dt` seconds of real time in whole steps.
    pub fn advance(&mut self, dt: f32, mut hands: impl FnMut(&Duel) -> [Hands; 2]) {
        self.left += dt;
        while self.left >= DT {
            self.left -= DT;
            let h = hands(self);
            self.step(h);
        }
    }

    pub fn step(&mut self, hands: [Hands; 2]) {
        for p in &mut self.puffs {
            p.2 += DT;
        }
        self.puffs.retain(|p| p.2 < 0.7);
        for f in &mut self.f {
            f.hurt += DT;
            f.dodge_wait = (f.dodge_wait - DT).max(0.0);
        }
        if self.winner.is_some() {
            self.over += DT;
            return;
        }
        self.t += DT;
        for (i, h) in hands.into_iter().enumerate() {
            self.act(i, h);
        }
        self.part();
        self.fly();
        let r = self.ring();
        for f in &mut self.f {
            if len(f.pos) > r {
                f.health -= BURN * DT;
            }
        }
        // both down in the same step: the one taken holds the square
        if self.f[1].health <= 0.0 && self.f[0].health > 0.0 {
            self.end(0);
        } else if self.f[0].health <= 0.0 {
            self.end(1);
        }
    }

    fn end(&mut self, winner: usize) {
        self.winner = Some(winner);
        self.shots.clear();
        self.f[1 - winner].health = 0.0;
        self.sounds.push(Sound::Shatter);
    }

    fn act(&mut self, i: usize, h: Hands) {
        let s = stats(self.f[i].piece);
        let walk = norm(h.walk);
        let f = &mut self.f[i];
        let mut step = mul(f.shove, DT);
        f.shove = mul(f.shove, 1.0 - 9.0 * DT);
        let mut blow = false;
        match f.act {
            Act::Ready => {
                if h.dodge && f.dodge_wait <= 0.0 && walk != (0.0, 0.0) {
                    f.aim = walk;
                    f.act = Act::Dodge(0.0);
                    f.dodge_wait = DODGE_WAIT;
                    self.sounds.push(Sound::Step);
                } else if h.strike {
                    f.aim = f.face;
                    f.act = Act::Windup(0.0);
                }
            }
            Act::Windup(t) => {
                if t + DT >= s.windup {
                    f.act = Act::Recover(0.0);
                    blow = true;
                } else {
                    f.act = Act::Windup(t + DT);
                }
            }
            Act::Recover(t) => f.act = if t + DT >= s.recover { Act::Ready } else { Act::Recover(t + DT) },
            Act::Dodge(t) => f.act = if t + DT >= DODGE_LEN { Act::Ready } else { Act::Dodge(t + DT) },
        }
        let pace = match f.act {
            Act::Ready => 1.0,
            Act::Recover(_) => 0.75,
            // the knight's wind-up is its leap
            Act::Windup(_) if f.piece == Piece::Knight => 0.0,
            Act::Windup(_) => 0.35,
            Act::Dodge(_) => 0.0,
        };
        step = add(step, mul(walk, s.speed * pace * DT));
        f.walked += len(walk) * s.speed * pace * DT;
        match f.act {
            Act::Dodge(_) => step = add(step, mul(f.aim, DODGE_SPEED * DT)),
            Act::Windup(_) if f.piece == Piece::Knight => step = add(step, mul(f.aim, 4.6 * DT)),
            _ => {}
        }
        if walk != (0.0, 0.0) && matches!(f.act, Act::Ready | Act::Recover(_)) {
            f.face = walk;
        }
        let to = add(f.pos, step);
        self.f[i].pos = self.free(to);
        if blow {
            self.blow(i, s);
        }
    }

    /// The nearest place to `p` where a body fits: outside the pillars and
    /// not far past the ring's first edge.
    fn free(&self, mut p: V2) -> V2 {
        for q in &self.pillars {
            let d = sub(p, *q);
            let l = len(d);
            if l < BODY + PILLAR {
                p = add(*q, mul(if l < 1e-3 { (1.0, 0.0) } else { mul(d, 1.0 / l) }, BODY + PILLAR));
            }
        }
        let l = len(p);
        if l > RING { mul(p, RING / l) } else { p }
    }

    /// Two bodies do not share a place.
    fn part(&mut self) {
        if self.f.iter().any(|f| f.piece == Piece::Knight && matches!(f.act, Act::Windup(_))) {
            return;
        }
        let d = sub(self.f[1].pos, self.f[0].pos);
        let l = len(d);
        if l < BODY * 2.0 {
            let n = if l < 1e-3 { (1.0, 0.0) } else { mul(d, 1.0 / l) };
            let k = BODY - l / 2.0;
            let (a, b) = (sub(self.f[0].pos, mul(n, k)), add(self.f[1].pos, mul(n, k)));
            self.f[0].pos = self.free(a);
            self.f[1].pos = self.free(b);
        }
    }

    fn blow(&mut self, i: usize, s: Stats) {
        let me = self.f[i];
        let foe = self.f[1 - i];
        let d = sub(foe.pos, me.pos);
        let dist = len(d) - BODY;
        let facing = dot(norm(d), me.aim);
        match me.piece {
            Piece::Pawn => {
                self.sounds.push(Sound::Clash);
                if dist < s.reach - BODY && facing > 0.80 {
                    self.hit(1 - i, s.damage, me.aim);
                }
            }
            Piece::King => {
                self.sounds.push(Sound::Chop);
                self.puffs.push((Puff::Sweep(me.aim), me.pos, 0.0));
                if dist < s.reach - BODY && facing > 0.2 {
                    self.hit(1 - i, s.damage, norm(d));
                }
            }
            Piece::Knight => {
                self.sounds.push(Sound::Boom);
                self.puffs.push((Puff::Dust, me.pos, 0.0));
                if dist < s.reach - BODY {
                    self.hit(1 - i, s.damage, norm(d));
                }
            }
            Piece::Queen => {
                self.sounds.push(Sound::Whoosh);
                self.puffs.push((Puff::Ring, me.pos, 0.0));
                if dist < s.reach - BODY {
                    self.hit(1 - i, s.damage, norm(d));
                }
            }
            Piece::Bishop => {
                self.sounds.push(Sound::Zap);
                self.shots.push(Shot { from: i, stone: false, pos: me.pos, vel: mul(me.aim, 7.5), age: 0.0, life: s.reach / 7.5, damage: s.damage });
            }
            Piece::Rook => {
                self.sounds.push(Sound::Fire);
                // the stone comes down where the foe stood, if in front
                let far = if facing > 0.7 { len(d).clamp(0.8, s.reach) } else { 2.4 };
                self.shots.push(Shot { from: i, stone: true, pos: me.pos, vel: mul(if facing > 0.7 { norm(d) } else { me.aim }, 4.6), age: 0.0, life: far / 4.6, damage: s.damage });
            }
        }
    }

    fn hit(&mut self, i: usize, damage: f32, dir: V2) {
        let f = &mut self.f[i];
        // a dodge slips under a blow
        if matches!(f.act, Act::Dodge(_)) {
            return;
        }
        f.health -= damage;
        f.hurt = 0.0;
        f.shove = mul(dir, 3.2);
        // a hit breaks a slow wind-up, not a leap
        if matches!(f.act, Act::Windup(_)) && f.piece != Piece::Knight {
            f.act = Act::Recover(0.0);
        }
        let at = f.pos;
        self.puffs.push((Puff::Hit, at, 0.0));
        self.sounds.push(Sound::Capture);
    }

    fn fly(&mut self) {
        let mut hits = Vec::new();
        for s in &mut self.shots {
            s.age += DT;
            s.pos = add(s.pos, mul(s.vel, DT));
            let foe = &self.f[1 - s.from];
            if s.stone {
                if s.age >= s.life {
                    hits.push((s.from, s.damage, s.pos, s.vel, len(sub(foe.pos, s.pos)) < 0.62));
                }
            } else if len(sub(foe.pos, s.pos)) < BODY + 0.1 && !matches!(foe.act, Act::Dodge(_)) {
                hits.push((s.from, s.damage, s.pos, s.vel, true));
                s.age = s.life;
            } else if self.pillars.iter().any(|q| len(sub(*q, s.pos)) < PILLAR + 0.03) {
                s.age = s.life;
            }
        }
        let stones: Vec<V2> = self.shots.iter().filter(|s| s.stone && s.age >= s.life).map(|s| s.pos).collect();
        self.shots.retain(|s| s.age < s.life);
        for at in stones {
            self.puffs.push((Puff::Stone, at, 0.0));
            self.sounds.push(Sound::Boom);
        }
        for (from, damage, _, vel, landed) in hits {
            if landed {
                self.hit(1 - from, damage, norm(vel));
            }
        }
    }
}

/// The computer's hands. It sees the ring a moment late and aims a little
/// off, more of both the easier it is.
pub struct Bot {
    delay: f32,
    wobble: f32,
    dodges: f32,
    rng: Rng,
    /// until the next look, and what it decided
    wait: f32,
    plan: Hands,
    side: f32,
    /// did it already think about this blow?
    seen: bool,
}

impl Bot {
    pub fn new(level: usize, seed: u64) -> Bot {
        let (delay, wobble, dodges) = [(0.34, 0.42, 0.10), (0.20, 0.20, 0.35), (0.10, 0.07, 0.70)][level.min(2)];
        Bot { delay, wobble, dodges, rng: Rng::new(seed), wait: 0.0, plan: Hands::default(), side: 1.0, seen: false }
    }

    fn roll(&mut self) -> f32 {
        // xorshift's low bits are its weakest
        (self.rng.next() >> 20 & 0xFFFF) as f32 / 65536.0
    }

    pub fn hands(&mut self, d: &Duel, i: usize) -> Hands {
        self.wait -= DT;
        if self.wait > 0.0 {
            return Hands { strike: false, dodge: false, ..self.plan };
        }
        self.wait = self.delay * (0.6 + 0.8 * self.roll());
        self.plan = self.think(d, i);
        self.plan
    }

    fn think(&mut self, d: &Duel, i: usize) -> Hands {
        let (me, foe) = (&d.f[i], &d.f[1 - i]);
        let s = stats(me.piece);
        let to = sub(foe.pos, me.pos);
        let dist = len(to);
        let dir = norm(to);
        let across = mul((-dir.1, dir.0), self.side);
        if self.roll() < 0.08 {
            self.side = -self.side;
        }
        // danger: a shot on its way, or a blow being wound up close by
        let near = stats(foe.piece).reach + 0.4;
        let danger = d.shots.iter().any(|q| q.from != i && len(sub(q.pos, me.pos)) < 2.2 && dot(norm(q.vel), norm(sub(me.pos, q.pos))) > 0.7)
            || (matches!(foe.act, Act::Windup(_)) && dist < near.min(2.6) && !matches!(foe.piece, Piece::Rook | Piece::Bishop));
        if danger && !self.seen {
            self.seen = true;
            if self.roll() < self.dodges {
                let away = if foe.piece == Piece::Bishop || foe.piece == Piece::Rook { across } else { add(mul(dir, -1.0), mul(across, 0.5)) };
                return Hands { walk: self.inside(d, me.pos, away), strike: false, dodge: true };
            }
        }
        if !danger {
            self.seen = false;
        }
        let range = match me.piece {
            Piece::Pawn => s.reach - 0.1,
            Piece::King => s.reach - 0.1,
            Piece::Knight => 2.1,
            Piece::Queen => s.reach - 0.25,
            Piece::Bishop => 5.0,
            Piece::Rook => 4.5,
        };
        let clear = me.piece != Piece::Bishop || !d.pillars.iter().any(|q| blocks(me.pos, foe.pos, *q));
        let aimed = dot(me.face, dir) > 0.93;
        if dist < range && clear && matches!(me.act, Act::Ready) {
            if aimed || me.piece == Piece::Queen {
                return Hands { walk: dir, strike: true, dodge: false };
            }
            // turn toward them first, a little off
            let a = (self.roll() - 0.5) * 2.0 * self.wobble;
            return Hands { walk: (dir.0 * a.cos() - dir.1 * a.sin(), dir.0 * a.sin() + dir.1 * a.cos()), strike: false, dodge: false };
        }
        // where to stand: shooters keep away, the others close in, and all
        // step back while they recover next to something dangerous
        let want = match me.piece {
            Piece::Bishop | Piece::Rook => {
                if dist < 2.3 {
                    add(mul(dir, -1.0), mul(across, 0.7))
                } else if clear {
                    across
                } else {
                    add(across, mul(dir, 0.5))
                }
            }
            _ if matches!(me.act, Act::Recover(_)) && dist < near.min(2.0) => add(mul(dir, -1.0), mul(across, 0.8)),
            _ => add(dir, mul(across, if dist > 2.0 { 0.35 } else { 0.1 })),
        };
        Hands { walk: self.inside(d, me.pos, want), strike: false, dodge: false }
    }

    /// Bends a wish to walk so that it stays in the ring and goes round
    /// pillars.
    fn inside(&self, d: &Duel, pos: V2, want: V2) -> V2 {
        let mut w = norm(want);
        let ahead = add(pos, mul(w, 0.5));
        for q in &d.pillars {
            let o = sub(ahead, *q);
            if len(o) < BODY + PILLAR + 0.12 {
                w = norm(add(mul(w, 0.5), mul((-o.1, o.0), self.side)));
            }
        }
        let r = d.ring() - 0.35;
        if len(add(pos, mul(w, 0.5))) > r {
            w = norm(add(mul(w, 0.4), mul(norm(pos), -1.0)));
        }
        w
    }
}

/// Does a pillar at `q` stand between `a` and `b`?
fn blocks(a: V2, b: V2, q: V2) -> bool {
    let ab = sub(b, a);
    let k = (dot(sub(q, a), ab) / dot(ab, ab).max(1e-4)).clamp(0.0, 1.0);
    len(sub(q, add(a, mul(ab, k)))) < PILLAR + 0.05
}

/// A pillar's outline, for drawing.
pub fn round(at: V2, r: f32, n: usize) -> impl Iterator<Item = V2> {
    (0..=n).map(move |i| {
        let a = i as f32 / n as f32 * TAU;
        (at.0 + a.cos() * r, at.1 + a.sin() * r)
    })
}

#[cfg(test)]
mod tests {
    use super::*;

    /// (did the taker win, how long it took)
    fn fight(a: Piece, d: Piece, sq: Square, levels: [usize; 2], seed: u64) -> (bool, f32) {
        let mut duel = Duel::new((a, if seed % 2 == 0 { Color::White } else { Color::Black }), d, sq);
        let mut bots = [Bot::new(levels[0], seed * 2 + 1), Bot::new(levels[1], seed * 7919 + 5)];
        while duel.winner.is_none() {
            let h = [bots[0].hands(&duel, 0), bots[1].hands(&duel, 1)];
            duel.step(h);
            assert!(duel.t < 90.0, "{a:?} against {d:?} never ends");
            for f in &duel.f {
                assert!(len(f.pos) <= RING + 0.01 && f.pos.0.is_finite(), "{f:?}");
            }
        }
        (duel.winner == Some(0), duel.t)
    }

    fn rate(a: Piece, d: Piece, levels: [usize; 2], n: u64) -> (f32, f32) {
        let (mut won, mut time) = (0, 0.0);
        for s in 1..=n {
            let (w, t) = fight(a, d, Square::index((s * 13 % 64) as usize), levels, s);
            won += w as u32;
            time += t;
        }
        (won as f32 / n as f32, time / n as f32)
    }

    /// cargo test --release the_odds_table -- --ignored --nocapture
    #[test]
    #[ignore = "a measurement"]
    fn the_odds_table() {
        for level in 0..3 {
            println!("level {level}");
            for a in Piece::ALL {
                let row: Vec<_> = Piece::ALL.iter().map(|&d| rate(a, d, [level, level], 600)).collect();
                println!("    [{}], // {a:?}  seconds {}", row.iter().map(|r| format!("{:.2}", r.0)).collect::<Vec<_>>().join(", "), row.iter().map(|r| format!("{:.0}", r.1)).collect::<Vec<_>>().join(" "));
            }
        }
        for l in [[2, 1], [1, 0], [2, 0]] {
            let r: f32 = Piece::ALL.iter().map(|&p| rate(p, p, l, 400).0).sum::<f32>() / 6.0;
            let q: f32 = Piece::ALL.iter().map(|&p| rate(p, p, [l[1], l[0]], 400).0).sum::<f32>() / 6.0;
            println!("level {} against {}: {:.2} taking, {:.2} taken", l[0], l[1], r, 1.0 - q);
        }
    }

    #[test]
    fn the_table_is_still_true() {
        for level in 0..3 {
            for a in Piece::ALL {
                for d in Piece::ALL {
                    let (r, _) = rate(a, d, [level, level], 100);
                    assert!((r - odds(level, a, d)).abs() < 0.2, "{a:?} takes {d:?} at {level}: {r}, the table says {}", odds(level, a, d));
                }
            }
        }
    }

    #[test]
    fn the_same_seed_is_the_same_fight() {
        let once = fight(Piece::Knight, Piece::Rook, Square::D5, [1, 2], 9);
        assert_eq!(once, fight(Piece::Knight, Piece::Rook, Square::D5, [1, 2], 9));
    }

    #[test]
    fn a_dodge_slips_a_blow_and_a_pillar_stops_a_bolt() {
        let mut d = Duel::new((Piece::King, Color::White), Piece::Pawn, Square::E4);
        d.f[1].act = Act::Dodge(0.0);
        let before = d.f[1].health;
        d.hit(1, 30.0, (1.0, 0.0));
        assert_eq!(d.f[1].health, before);

        let mut d = Duel::new((Piece::Bishop, Color::White), Piece::Pawn, Square::E4);
        d.pillars = vec![(0.0, 0.0)];
        let before = d.f[1].health;
        d.step([Hands { strike: true, ..Hands::default() }, Hands::default()]);
        for _ in 0..120 {
            d.step([Hands::default(); 2]);
        }
        assert_eq!(d.f[1].health, before, "the pillar is in the way");
        d.pillars.clear();
        d.step([Hands { strike: true, ..Hands::default() }, Hands::default()]);
        for _ in 0..120 {
            d.step([Hands::default(); 2]);
        }
        assert!(d.f[1].health < before, "and now it is not");
    }

    #[test]
    fn nobody_fights_for_ever() {
        // two pawns who never lift a hand: the ring closes on both, and the
        // one taken holds the square
        let mut d = Duel::new((Piece::Pawn, Color::White), Piece::Pawn, Square::E4);
        for _ in 0..60 * 60 {
            d.step([Hands::default(); 2]);
        }
        assert!(d.winner.is_some());
    }
}
