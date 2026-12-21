//! Einfacher Klangregler (EQ) mit zwei Reglern, Bass und Höhen, wie bei einem Stereo-Vollverstärker.
//!
//! Bass ist ein Tiefenfilter (Low-Shelf), Höhen ein Höhenfilter (High-Shelf), jeweils ±10 dB mit sanfter Flanke
//! (Güte 0,5, etwa 6 dB je Oktave im Übergang, wie ein passives Baxandall-Netz). In der Mitte oder bei „Aus“ geht das
//! Signal unverändert durch (wie die Direkt-Stellung eines Verstärkers). Die Eckfrequenzen sind einstellbar.
//! Die Angaben der Schwestermodelle des Harman Kardon PM635i (PM655: je ±10 dB, Eckfrequenzen Bass 200/400 Hz,
//! Höhen 2/6 kHz) sind das Vorbild; zur Schaltung des PM635i selbst ist nichts veröffentlicht.

use crate::loudness::{Coef, Shape, State};

/// Stellbereich der beiden Regler in dB (plus/minus).
pub const RANGE_DB: f32 = 10.0;
/// Voreingestellte Eckfrequenzen in Hz.
pub const DEFAULT_BASS_HZ: f32 = 200.0;
pub const DEFAULT_TREBLE_HZ: f32 = 6000.0;
/// Einstellbare Eckfrequenzen in Hz.
pub const BASS_HZ_RANGE: (f32, f32) = (100.0, 400.0);
pub const TREBLE_HZ_RANGE: (f32, f32) = (2000.0, 8000.0);
/// Güte der beiden Filter: klein, damit die Flanke sanft ist.
const Q: f64 = 0.5;

/// Alle Einstellungen des EQ.
#[derive(Clone, Copy, Debug, PartialEq)]
pub struct Settings {
    pub on: bool,
    pub bass_db: f32,
    pub treble_db: f32,
    pub bass_hz: f32,
    pub treble_hz: f32,
}

impl Default for Settings {
    fn default() -> Self {
        Self { on: false, bass_db: 0.0, treble_db: 0.0, bass_hz: DEFAULT_BASS_HZ, treble_hz: DEFAULT_TREBLE_HZ }
    }
}

fn coefs(bass_db: f32, treble_db: f32, bass_hz: f32, treble_hz: f32, fs: f64) -> [Coef; 2] {
    let low = if bass_db.abs() < 1e-3 { Coef::IDENTITY } else { Coef::design(Shape::LowShelf, bass_hz as f64, Q, bass_db as f64, fs) };
    let high = if treble_db.abs() < 1e-3 { Coef::IDENTITY } else { Coef::design(Shape::HighShelf, treble_hz as f64, Q, treble_db as f64, fs) };
    [low, high]
}

/// Frequenzgang der Stufe in dB bei `f` Hz (für die Anzeige im Streifen).
pub fn curve_db(s: &Settings, f: f32, fs: f32) -> f32 {
    if !s.on {
        return 0.0;
    }
    coefs(s.bass_db, s.treble_db, s.bass_hz, s.treble_hz, fs as f64).iter().map(|c| c.magnitude_db(f as f64, fs as f64)).sum::<f64>() as f32
}

/// Der Prozessor: zwei Filter je Kanal, die Gewinne laufen sanft nach, damit beim Drehen nichts knackt.
pub struct Eq {
    fs: f64,
    /// Aktuelle (nachgeführte) Gewinne in dB: Bass, Höhen.
    gain: [f32; 2],
    state: [[State; 2]; 2],
    coef: [Coef; 2],
    bypass: bool,
}

impl Eq {
    pub fn new(fs: u32) -> Self {
        Self { fs: fs as f64, gain: [0.0; 2], state: [[State::default(); 2]; 2], coef: [Coef::IDENTITY; 2], bypass: true }
    }

    pub fn reset(&mut self) {
        self.state = [[State::default(); 2]; 2];
    }

    /// Bearbeitet einen Block (verschachtelt links/rechts) an Ort und Stelle.
    pub fn process(&mut self, buf: &mut [f32], s: &Settings) {
        let target = if s.on { [s.bass_db.clamp(-RANGE_DB, RANGE_DB), s.treble_db.clamp(-RANGE_DB, RANGE_DB)] } else { [0.0, 0.0] };
        let mut moving = false;
        for i in 0..2 {
            let d = target[i] - self.gain[i];
            if d.abs() > 0.01 {
                self.gain[i] += d * 0.35;
                moving = true;
            } else {
                self.gain[i] = target[i];
            }
        }
        if !moving && self.gain == [0.0, 0.0] {
            if !self.bypass {
                self.reset();
            }
            self.bypass = true;
            return;
        }
        self.bypass = false;
        self.coef = coefs(self.gain[0], self.gain[1], s.bass_hz.clamp(BASS_HZ_RANGE.0, BASS_HZ_RANGE.1), s.treble_hz.clamp(TREBLE_HZ_RANGE.0, TREBLE_HZ_RANGE.1), self.fs);
        for frame in buf.chunks_exact_mut(2) {
            for ch in 0..2 {
                let mut x = frame[ch] as f64;
                for k in 0..2 {
                    x = self.state[ch][k].run(&self.coef[k], x);
                }
                frame[ch] = x as f32;
            }
        }
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    fn gain_at(s: &Settings, hz: f32) -> f32 {
        let fs = 48_000u32;
        let mut eq = Eq::new(fs);
        let n = fs as usize;
        let mut buf: Vec<f32> = (0..n).flat_map(|i| { let x = (std::f32::consts::TAU * hz * i as f32 / fs as f32).sin() * 0.1; [x, x] }).collect();
        for block in buf.chunks_mut(960) {
            eq.process(block, s);
        }
        let tail = &buf[buf.len() / 2..];
        let rms = (tail.iter().map(|x| x * x).sum::<f32>() / tail.len() as f32).sqrt();
        20.0 * (rms / (0.1 / 2f32.sqrt())).log10()
    }

    #[test]
    fn bass_lifts_the_lows_and_leaves_the_highs() {
        let s = Settings { on: true, bass_db: 8.0, ..Default::default() };
        assert!(gain_at(&s, 40.0) > 6.5, "{}", gain_at(&s, 40.0));
        assert!(gain_at(&s, 5000.0).abs() < 0.8);
    }

    #[test]
    fn treble_cuts_the_highs_and_leaves_the_lows() {
        let s = Settings { on: true, treble_db: -8.0, ..Default::default() };
        assert!(gain_at(&s, 15_000.0) < -6.5, "{}", gain_at(&s, 15_000.0));
        assert!(gain_at(&s, 100.0).abs() < 0.8);
    }

    #[test]
    fn off_and_centre_pass_the_signal_unchanged() {
        let off = Settings { on: false, bass_db: 10.0, treble_db: 10.0, ..Default::default() };
        assert!(gain_at(&off, 60.0).abs() < 0.01);
        let centre = Settings { on: true, ..Default::default() };
        assert!(gain_at(&centre, 60.0).abs() < 0.01 && gain_at(&centre, 10_000.0).abs() < 0.01);
    }

    #[test]
    fn the_curve_for_the_display_matches_the_filter() {
        let s = Settings { on: true, bass_db: 6.0, treble_db: -4.0, ..Default::default() };
        let c = curve_db(&s, 50.0, 48_000.0);
        assert!((c - gain_at(&s, 50.0)).abs() < 0.3, "{c}");
        assert_eq!(curve_db(&Settings::default(), 50.0, 48_000.0), 0.0);
    }
}
