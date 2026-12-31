//! Sounds, all made here from square, triangle and noise waves: no sound
//! files. (The synthesis follows 1D-Pong's, by way of Ratty's Cube and
//! Möbius Chess.)

use rodio::buffer::SamplesBuffer;
use rodio::Source;
use rodio::mixer::Mixer;
use std::num::NonZero;
use std::sync::mpsc::channel;
use std::time::Duration;

const RATE: u32 = 44_100;

#[derive(Clone, Copy, Debug)]
pub enum Sound {
    /// a piece put down
    Move,
    Capture,
    Check,
    /// the game is won (true) or lost (false) by the player at the keyboard
    Mate(bool),
    Draw,
    Pick,
    Toggle,
    /// a footfall at the end of a walk
    Step,
    /// steel on steel
    Clash,
    /// a heavy blow, a landing, a hit
    Boom,
    /// a stone fired
    Fire,
    /// a bolt of light
    Zap,
    /// a ring of magic
    Whoosh,
    /// a sword coming down
    Chop,
    /// a piece flying apart
    Shatter,
    /// a pawn crowned
    Crown,
}

pub struct Audio {
    sink: Option<Mixer>,
    pub muted: bool,
}

#[derive(Clone, Copy)]
enum Wave {
    Square,
    Triangle,
    Noise,
}

/// One note: frequency sweeps from `f0` to `f1` over `secs`, with a short
/// attack and a linear decay.
fn note(out: &mut Vec<f32>, wave: Wave, f0: f32, f1: f32, secs: f32, vol: f32) {
    let n = (secs * RATE as f32) as usize;
    let mut phase = 0.0f32;
    let mut seed = 0x9e37_79b9u32;
    for i in 0..n {
        let k = i as f32 / n as f32;
        let f = f0 + (f1 - f0) * k;
        phase = (phase + f / RATE as f32).fract();
        let s = match wave {
            Wave::Square => {
                if phase < 0.5 {
                    1.0
                } else {
                    -1.0
                }
            }
            Wave::Triangle => 4.0 * (phase - 0.5).abs() - 1.0,
            Wave::Noise => {
                seed ^= seed << 13;
                seed ^= seed >> 17;
                seed ^= seed << 5;
                (seed as f32 / u32::MAX as f32) * 2.0 - 1.0
            }
        };
        let attack = (i as f32 / (RATE as f32 * 0.003)).min(1.0);
        out.push(s * vol * attack * (1.0 - k));
    }
}

impl Audio {
    pub fn new(muted: bool) -> Audio {
        // The device is opened on a thread of its own, which then keeps it:
        // where no sound server answers, the system's library now and then
        // never comes back (one start in 150), and the game must not wait.
        let (tx, rx) = channel();
        std::thread::spawn(move || match rodio::DeviceSinkBuilder::open_default_sink() {
            Ok(mut s) => {
                s.log_on_drop(false);
                if tx.send(Ok(s.mixer().clone())).is_ok() {
                    loop {
                        std::thread::park();
                    }
                }
            }
            Err(e) => {
                let _ = tx.send(Err(e.to_string()));
            }
        });
        let sink = match rx.recv_timeout(Duration::from_secs(2)) {
            Ok(Ok(m)) => Some(m),
            Ok(Err(e)) => {
                log::warn!("no audio: {e}");
                None
            }
            Err(_) => {
                log::warn!("no audio: the device does not answer");
                None
            }
        };
        Audio { sink, muted }
    }

    /// No device at all (tests, and a placeholder while a game restarts).
    pub fn none() -> Audio {
        Audio { sink: None, muted: true }
    }

    pub fn available(&self) -> bool {
        self.sink.is_some()
    }

    pub fn play(&self, s: Sound) {
        if self.muted {
            return;
        }
        let Some(sink) = &self.sink else { return };
        let mut v = Vec::new();
        match s {
            Sound::Move => {
                note(&mut v, Wave::Noise, 0.0, 0.0, 0.012, 0.18);
                note(&mut v, Wave::Triangle, 240.0, 180.0, 0.05, 0.3);
            }
            Sound::Capture => {
                note(&mut v, Wave::Noise, 0.0, 0.0, 0.03, 0.28);
                note(&mut v, Wave::Triangle, 180.0, 90.0, 0.12, 0.4);
            }
            Sound::Check => {
                note(&mut v, Wave::Square, 880.0, 880.0, 0.06, 0.12);
                note(&mut v, Wave::Square, 1175.0, 1175.0, 0.1, 0.12);
            }
            Sound::Mate(true) => {
                for f in [523.0, 659.0, 784.0, 1047.0] {
                    note(&mut v, Wave::Square, f, f, 0.1, 0.15);
                }
                note(&mut v, Wave::Square, 1319.0, 1319.0, 0.4, 0.15);
            }
            Sound::Mate(false) => {
                for f in [392.0, 330.0, 262.0] {
                    note(&mut v, Wave::Triangle, f, f, 0.16, 0.3);
                }
                note(&mut v, Wave::Triangle, 196.0, 150.0, 0.5, 0.3);
            }
            Sound::Draw => {
                note(&mut v, Wave::Triangle, 440.0, 440.0, 0.15, 0.25);
                note(&mut v, Wave::Triangle, 440.0, 440.0, 0.25, 0.2);
            }
            Sound::Pick => note(&mut v, Wave::Square, 1320.0, 1320.0, 0.02, 0.07),
            Sound::Toggle => note(&mut v, Wave::Square, 880.0, 880.0, 0.03, 0.1),
            Sound::Step => note(&mut v, Wave::Noise, 0.0, 0.0, 0.02, 0.12),
            Sound::Clash => {
                note(&mut v, Wave::Square, 1760.0, 1500.0, 0.05, 0.12);
                note(&mut v, Wave::Noise, 0.0, 0.0, 0.08, 0.15);
            }
            Sound::Boom => {
                note(&mut v, Wave::Noise, 0.0, 0.0, 0.05, 0.35);
                note(&mut v, Wave::Triangle, 120.0, 40.0, 0.3, 0.5);
            }
            Sound::Fire => {
                note(&mut v, Wave::Noise, 0.0, 0.0, 0.04, 0.3);
                note(&mut v, Wave::Triangle, 300.0, 120.0, 0.12, 0.35);
            }
            Sound::Zap => {
                note(&mut v, Wave::Square, 300.0, 2400.0, 0.18, 0.1);
                note(&mut v, Wave::Square, 2400.0, 1800.0, 0.5, 0.08);
            }
            Sound::Whoosh => {
                note(&mut v, Wave::Noise, 0.0, 0.0, 0.1, 0.08);
                for f in [660.0, 880.0, 1100.0, 1320.0] {
                    note(&mut v, Wave::Triangle, f, f * 1.02, 0.07, 0.25);
                }
            }
            Sound::Chop => {
                note(&mut v, Wave::Noise, 0.0, 0.0, 0.06, 0.3);
                note(&mut v, Wave::Square, 900.0, 300.0, 0.1, 0.12);
                note(&mut v, Wave::Triangle, 90.0, 50.0, 0.2, 0.45);
            }
            Sound::Shatter => {
                for f in [2600.0, 3100.0, 2200.0, 3500.0] {
                    note(&mut v, Wave::Noise, 0.0, 0.0, 0.015, 0.2);
                    note(&mut v, Wave::Square, f, f * 0.8, 0.03, 0.05);
                }
                note(&mut v, Wave::Noise, 0.0, 0.0, 0.25, 0.12);
            }
            Sound::Crown => {
                for f in [784.0, 988.0, 1175.0, 1568.0] {
                    note(&mut v, Wave::Square, f, f, 0.07, 0.1);
                }
            }
        }
        let buf = SamplesBuffer::new(NonZero::new(1).unwrap(), NonZero::new(RATE).unwrap(), v);
        sink.add(buf.amplify(0.8));
    }
}
