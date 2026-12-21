//! Einfacher Klangregler (EQ) mit zwei Reglern, Bass und Höhen, wie bei einem Stereo-Vollverstärker.
//!
//! Bass ist ein Tiefenfilter (Low-Shelf), Höhen ein Höhenfilter (High-Shelf), jeweils ±10 dB mit sanfter Flanke
//! (Güte 0,5, etwa 6 dB je Oktave im Übergang, wie ein passives Baxandall-Netz). In der Mitte oder bei „Aus“ geht das
//! Signal unverändert durch (wie die Direkt-Stellung eines Verstärkers). Die Eckfrequenzen sind einstellbar.
//!
//! Dazu kommt „Air“ nach dem Air Band des Maag EQ4: eine nur anhebende, sehr flache Höhenanhebung (0 bis +17 dB) mit
//! wählbarer Eckfrequenz bis 40 kHz. Belegt sind Stellbereich, Eckfrequenzen und „flache Flanke“; die genaue Form
//! ist eine Annahme (siehe [`air_target_db`]) und wird mit vier Höhenfiltern nachgebildet.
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
/// Größte Anhebung von Air in dB (beim Vorbild +17 dB bei Reglerstellung 10).
pub const AIR_MAX_DB: f32 = 17.0;
/// Wählbare Eckfrequenzen von Air in Hz; die letzte (40 kHz) liegt über der halben Abtastrate.
pub const AIR_CORNERS: [f32; 6] = [2500.0, 5000.0, 10000.0, 15000.0, 20000.0, 40000.0];
pub const DEFAULT_AIR_HZ: f32 = 40000.0;
/// Flankenexponent der Wunschkurve: je kleiner, desto flacher.
const AIR_K: f64 = 0.6;
/// Zahl der Höhenfilter, mit denen Air nachgebildet wird.
const AIR_SHELVES: usize = 4;

/// Nächste wählbare Eckfrequenz von Air.
pub fn snap_air_hz(hz: f32) -> f32 {
    *AIR_CORNERS.iter().min_by(|a, b| (a.ln() - hz.max(1.0).ln()).abs().total_cmp(&(b.ln() - hz.max(1.0).ln()).abs())).unwrap()
}

/// Wunschkurve von Air in dB: g / (1 + (Eck/f)^0,6). Halbe Anhebung bei der Eckfrequenz, sehr flach, weit darunter noch
/// ein Rest. Annahme, die zu „+17 dB höchstens, unter 1 dB Anhebung der Mitten bis Stellung 5, etwa +4 dB insgesamt“
/// passt; kein Messwert.
pub fn air_target_db(f: f64, gain_db: f64, corner_hz: f64) -> f64 {
    gain_db / (1.0 + (corner_hz / f).powf(AIR_K))
}

/// Löst das kleine lineare System `a x = b` (Gauß, Spaltenpivot).
fn solve<const N: usize>(mut a: [[f64; N]; N], mut b: [f64; N]) -> [f64; N] {
    for i in 0..N {
        let p = (i..N).max_by(|&x, &y| a[x][i].abs().total_cmp(&a[y][i].abs())).unwrap();
        a.swap(i, p);
        b.swap(i, p);
        for r in i + 1..N {
            let k = a[r][i] / a[i][i];
            for c in i..N {
                a[r][c] -= k * a[i][c];
            }
            b[r] -= k * b[i];
        }
    }
    let mut x = [0.0; N];
    for i in (0..N).rev() {
        let s: f64 = (i + 1..N).map(|c| a[i][c] * x[c]).sum();
        x[i] = (b[i] - s) / a[i][i];
    }
    x
}

/// Eckfrequenzen der vier Höhenfilter: in Zweioktavschritten um die Eckfrequenz, höchstens knapp unter der halben Abtastrate.
fn air_corners(corner_hz: f64, fs: f64) -> [f64; AIR_SHELVES] {
    std::array::from_fn(|j| (corner_hz * 4f64.powi(j as i32 - 2)).min(0.42 * fs))
}

/// Anhebungen (dB je Filter) der vier Höhenfilter, die die Wunschkurve von 20 Hz bis knapp unter die halbe Abtastrate treffen
/// (Kleinste-Quadrate-Anpassung, keine negativen Anteile).
fn air_fit(gain_db: f32, corner_hz: f32, fs: f64) -> [f64; AIR_SHELVES] {
    let corners = air_corners(corner_hz as f64, fs);
    let top = 0.45 * fs;
    let grid: Vec<f64> = (0..40).map(|i| 20.0 * (top / 20.0).powf(i as f64 / 39.0)).collect();
    let unit = 6.0;
    let basis: Vec<[f64; AIR_SHELVES]> = grid
        .iter()
        .map(|&f| std::array::from_fn(|j| Coef::design(Shape::HighShelf, corners[j], Q, unit, fs).magnitude_db(f, fs) / unit))
        .collect();
    let target: Vec<f64> = grid.iter().map(|&f| air_target_db(f, gain_db as f64, corner_hz as f64)).collect();
    let mut ata = [[0.0; AIR_SHELVES]; AIR_SHELVES];
    let mut atb = [0.0; AIR_SHELVES];
    for (row, t) in basis.iter().zip(&target) {
        for i in 0..AIR_SHELVES {
            atb[i] += row[i] * t;
            for j in 0..AIR_SHELVES {
                ata[i][j] += row[i] * row[j];
            }
        }
    }
    for (i, row) in ata.iter_mut().enumerate() {
        row[i] += 1e-3 * (1.0 + row[i]);
    }
    let mut w = solve(ata, atb);
    for x in &mut w {
        *x = x.max(0.0);
    }
    w
}

/// Alle Einstellungen des EQ.
#[derive(Clone, Copy, Debug, PartialEq)]
pub struct Settings {
    pub on: bool,
    pub bass_db: f32,
    pub treble_db: f32,
    pub bass_hz: f32,
    pub treble_hz: f32,
    /// Air: Anhebung in dB (0 bis `AIR_MAX_DB`) und Eckfrequenz.
    pub air_db: f32,
    pub air_hz: f32,
}

impl Default for Settings {
    fn default() -> Self {
        Self { on: false, bass_db: 0.0, treble_db: 0.0, bass_hz: DEFAULT_BASS_HZ, treble_hz: DEFAULT_TREBLE_HZ, air_db: 0.0, air_hz: DEFAULT_AIR_HZ }
    }
}

const FILTERS: usize = 2 + AIR_SHELVES;

fn coefs(bass_db: f32, treble_db: f32, bass_hz: f32, treble_hz: f32, air_db: f32, air_hz: f32, fs: f64) -> [Coef; FILTERS] {
    let low = if bass_db.abs() < 1e-3 { Coef::IDENTITY } else { Coef::design(Shape::LowShelf, bass_hz as f64, Q, bass_db as f64, fs) };
    let high = if treble_db.abs() < 1e-3 { Coef::IDENTITY } else { Coef::design(Shape::HighShelf, treble_hz as f64, Q, treble_db as f64, fs) };
    let mut out = [Coef::IDENTITY; FILTERS];
    out[0] = low;
    out[1] = high;
    if air_db > 1e-3 {
        let corners = air_corners(air_hz as f64, fs);
        let gains = air_fit(air_db, air_hz, fs);
        for j in 0..AIR_SHELVES {
            if gains[j] > 1e-3 {
                out[2 + j] = Coef::design(Shape::HighShelf, corners[j], Q, gains[j], fs);
            }
        }
    }
    out
}

/// Frequenzgang der Stufe in dB bei `f` Hz (für die Anzeige im Streifen).
pub fn curve_db(s: &Settings, f: f32, fs: f32) -> f32 {
    if !s.on {
        return 0.0;
    }
    coefs(s.bass_db, s.treble_db, s.bass_hz, s.treble_hz, s.air_db, s.air_hz, fs as f64).iter().map(|c| c.magnitude_db(f as f64, fs as f64)).sum::<f64>() as f32
}

/// Der Prozessor: zwei Filter und vier Air-Filter je Kanal, die Gewinne laufen sanft nach, damit beim Drehen nichts knackt.
pub struct Eq {
    fs: f64,
    /// Aktuelle (nachgeführte) Gewinne in dB: Bass, Höhen, Air.
    gain: [f32; 3],
    state: [[State; FILTERS]; 2],
    coef: [Coef; FILTERS],
    bypass: bool,
}

impl Eq {
    pub fn new(fs: u32) -> Self {
        Self { fs: fs as f64, gain: [0.0; 3], state: [[State::default(); FILTERS]; 2], coef: [Coef::IDENTITY; FILTERS], bypass: true }
    }

    pub fn reset(&mut self) {
        self.state = [[State::default(); FILTERS]; 2];
    }

    /// Bearbeitet einen Block (verschachtelt links/rechts) an Ort und Stelle.
    pub fn process(&mut self, buf: &mut [f32], s: &Settings) {
        let target = if s.on {
            [s.bass_db.clamp(-RANGE_DB, RANGE_DB), s.treble_db.clamp(-RANGE_DB, RANGE_DB), s.air_db.clamp(0.0, AIR_MAX_DB)]
        } else {
            [0.0; 3]
        };
        let mut moving = false;
        for i in 0..3 {
            let d = target[i] - self.gain[i];
            if d.abs() > 0.01 {
                self.gain[i] += d * 0.35;
                moving = true;
            } else {
                self.gain[i] = target[i];
            }
        }
        if !moving && self.gain == [0.0; 3] {
            if !self.bypass {
                self.reset();
            }
            self.bypass = true;
            return;
        }
        self.bypass = false;
        self.coef = coefs(
            self.gain[0],
            self.gain[1],
            s.bass_hz.clamp(BASS_HZ_RANGE.0, BASS_HZ_RANGE.1),
            s.treble_hz.clamp(TREBLE_HZ_RANGE.0, TREBLE_HZ_RANGE.1),
            self.gain[2],
            snap_air_hz(s.air_hz),
            self.fs,
        );
        for frame in buf.chunks_exact_mut(2) {
            for ch in 0..2 {
                let mut x = frame[ch] as f64;
                for k in 0..FILTERS {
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

    #[test]
    fn air_lifts_the_highs_gently_and_stays_close_to_the_target() {
        for corner in AIR_CORNERS {
            let s = Settings { on: true, air_db: 12.0, air_hz: corner, ..Default::default() };
            let fs = 96_000.0;
            let mut worst: f64 = 0.0;
            for i in 0..30 {
                let f = 100.0 * (30_000.0f64 / 100.0).powf(i as f64 / 29.0);
                let want = air_target_db(f, 12.0, corner as f64);
                worst = worst.max((curve_db(&s, f as f32, fs) as f64 - want).abs());
            }
            assert!(worst < 1.6, "{corner} Hz: Abweichung {worst:.2} dB");
        }
    }

    #[test]
    fn air_is_boost_only_and_leaves_the_lows_alone_at_low_settings() {
        let s = Settings { on: true, air_db: 17.0 * 0.5, air_hz: 10_000.0, ..Default::default() };
        assert!(gain_at(&s, 50.0).abs() < 1.0, "{}", gain_at(&s, 50.0));
        assert!(gain_at(&s, 15_000.0) > 4.0);
        for f in [30.0, 300.0, 3000.0, 12000.0] {
            assert!(curve_db(&s, f, 48_000.0) > -0.1);
        }
    }

    #[test]
    fn air_at_40_khz_keeps_rising_up_to_the_top_of_the_band() {
        let s = Settings { on: true, air_db: 10.0, air_hz: 40_000.0, ..Default::default() };
        let (a, b, c) = (curve_db(&s, 2000.0, 48_000.0), curve_db(&s, 10_000.0, 48_000.0), curve_db(&s, 20_000.0, 48_000.0));
        assert!(a < b && b < c && c > 3.5 && a > 0.5, "{a} {b} {c}");
    }

    #[test]
    fn the_air_corner_snaps_to_the_nearest_choice() {
        assert_eq!(snap_air_hz(12_000.0), 10_000.0);
        assert_eq!(snap_air_hz(30_000.0), 40_000.0);
        assert_eq!(snap_air_hz(1.0), 2500.0);
    }
}
