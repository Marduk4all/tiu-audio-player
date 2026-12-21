//! Adaptive Loudness hinter dem Fader.
//!
//! **Idee.** Bei leiser Wiedergabe hört das Ohr Bass und hohe Höhen schwächer als die Mitten (Kurven gleicher
//! Lautstärke, ISO 226). Ein klassischer Loudness-Regler hebt beides fest oder nach Reglerstellung an. Hier misst die
//! Stufe den Pegel, der wirklich ankommt (Effektivwert hinter Fader und Balance, langsam geglättet), und leitet daraus
//! die Anhebung ab: gerade so viel, dass der Frequenzverlauf wie beim Referenzpegel klingt.
//!
//! **Referenz.** Absolute Schalldruckpegel kennt der Player nicht. Deshalb stellt der Nutzer die Lautstärke ein, bei der
//! es „richtig“ klingt, und drückt „Referenz setzen“. Der gemessene Pegel dieses Moments gilt als [`REF_PHON`] (80 phon),
//! dort wirkt die Stufe nicht. Jedes dB darunter zählt als ein phon weniger. Lauter als die Referenz bleibt es neutral.
//!
//! **Zielkurve.** Aus ISO 226:2003 (Formel des Anhangs, gleiche Werte wie ISO 226:2023 auf 0,6 dB): Die Anhebung bei der
//! Frequenz `f` ist `D(f, Pegel) − D(f, Referenz)` mit `D = Schalldruck der Kurve − Phonzahl`. Die Kurven gelten für reine
//! Töne; für Musik ist das eine Näherung, darum gibt es Stärke und Grenze.
//!
//! **Filter.** Tiefen-Shelf (120 Hz), Absenkung oder Anhebung bei 3,5 kHz und Höhen-Shelf (7 kHz), Gewichte per
//! Kleinste-Quadrate-Anpassung an die Zielkurve (Basisfunktionen sind feste Biquad-Gänge, die Matrix wird nur einmal je
//! Abtastrate berechnet). Die Verstärkungen folgen dem Ziel mit etwa 100 ms, damit nichts knackt.

use std::f64::consts::PI;

/// Pegel, bei dem die Stufe nichts tut (phon).
pub const REF_PHON: f32 = 80.0;
/// Untere Grenze der Kurven (ISO 226 gilt ab 20 phon).
pub const MIN_PHON: f32 = 20.0;
/// Voreinstellungen.
pub const DEFAULT_STRENGTH: f32 = 1.0;
pub const DEFAULT_CAP_DB: f32 = 12.0;
/// Gemessener Pegel (dBFS Effektivwert hinter dem Fader) der Referenz, solange nichts kalibriert ist.
pub const DEFAULT_REF_DB: f32 = -24.0;
/// Zeitkonstante der Pegelmessung in Sekunden.
pub const DEFAULT_SMOOTH_S: f32 = 4.0;
pub const SMOOTH_RANGE: (f32, f32) = (1.0, 15.0);
pub const STRENGTH_MAX: f32 = 1.5;
pub const CAP_RANGE: (f32, f32) = (6.0, 18.0);
/// Handeinstellung: Verschiebung des Referenzpegels in dB. Positiv = der Pegel liegt weiter unter der Referenz, also mehr
/// Anhebung auch bei schon leisen Stücken; negativ = erst bei noch leiserem Pegel.
pub const OFFSET_RANGE: (f32, f32) = (-12.0, 12.0);
/// Unter diesem Pegel (dBFS, Effektivwert) gilt das Signal als Stille: Die Messung hält an.
const GATE_DB: f32 = -70.0;
/// Verhältnis der Höhengrenze zur Bassgrenze (die Höhen brauchen weniger).
const HIGH_CAP_RATIO: f32 = 0.45;

// ------------------------------------------------------------------ ISO 226

/// Stützfrequenzen der Norm (Hz) …
const F: [f64; 29] = [
    20.0, 25.0, 31.5, 40.0, 50.0, 63.0, 80.0, 100.0, 125.0, 160.0, 200.0, 250.0, 315.0, 400.0, 500.0, 630.0, 800.0, 1000.0, 1250.0, 1600.0, 2000.0, 2500.0, 3150.0, 4000.0, 5000.0, 6300.0, 8000.0, 10000.0, 12500.0,
];
/// … Exponent der Lautheitsfunktion …
const AF: [f64; 29] = [
    0.532, 0.506, 0.480, 0.455, 0.432, 0.409, 0.387, 0.367, 0.349, 0.330, 0.315, 0.301, 0.288, 0.276, 0.267, 0.259, 0.253, 0.250, 0.246, 0.244, 0.243, 0.243, 0.243, 0.242, 0.242, 0.245, 0.254, 0.271, 0.301,
];
/// … Betragsanpassung …
const LU: [f64; 29] = [
    -31.6, -27.2, -23.0, -19.1, -15.9, -13.0, -10.3, -8.1, -6.2, -4.5, -3.1, -2.0, -1.1, -0.4, 0.0, 0.3, 0.5, 0.0, -2.7, -4.1, -1.0, 1.7, 2.5, 1.2, -2.1, -7.1, -11.2, -10.7, -3.1,
];
/// … und Hörschwelle (dB).
const TF: [f64; 29] = [
    78.5, 68.7, 59.5, 51.1, 44.0, 37.5, 31.5, 26.5, 22.1, 17.9, 14.4, 11.4, 8.6, 6.2, 4.4, 3.0, 2.2, 2.4, 3.5, 1.7, -1.3, -4.2, -6.0, -5.4, -1.5, 6.0, 12.6, 13.9, 12.3,
];

/// Parameter an einer beliebigen Frequenz: linear in log f zwischen den Stützstellen.
fn params(f: f64) -> (f64, f64, f64) {
    let f = f.clamp(F[0], F[28]);
    let i = F.iter().position(|&x| x >= f).unwrap_or(28).max(1);
    let t = (f.ln() - F[i - 1].ln()) / (F[i].ln() - F[i - 1].ln());
    let mix = |a: &[f64; 29]| a[i - 1] + (a[i] - a[i - 1]) * t;
    (mix(&AF), mix(&LU), mix(&TF))
}

/// Schalldruckpegel (dB SPL) der Kurve gleicher Lautstärke für `phon` bei `f` Hz.
pub fn iso226_spl(f: f64, phon: f64) -> f64 {
    let (af, lu, tf) = params(f);
    let a = 4.47e-3 * (10f64.powf(0.025 * phon) - 1.15) + (0.4 * 10f64.powf((tf + lu) / 10.0 - 9.0)).powf(af);
    10.0 / af * a.log10() - lu + 94.0
}

/// Abstand der Kurve zur Phonzahl: wie viel mehr Schalldruck als bei 1 kHz nötig ist.
fn offset(f: f64, phon: f64) -> f64 {
    iso226_spl(f, phon) - phon
}

/// Anhebung in dB bei `f`, damit bei `level` phon derselbe Frequenzverlauf klingt wie bei `reference` phon.
pub fn target_gain_db(f: f64, level: f64, reference: f64) -> f64 {
    offset(f, level.max(MIN_PHON as f64)) - offset(f, reference)
}

// ------------------------------------------------------------------ Filter

/// Verstärkungen der drei Filter in dB.
#[derive(Clone, Copy, PartialEq, Debug, Default)]
pub struct Gains {
    pub low: f32,
    pub mid: f32,
    pub high: f32,
}

impl Gains {
    pub const FLAT: Gains = Gains { low: 0.0, mid: 0.0, high: 0.0 };
    fn near(&self, o: &Gains, tol: f32) -> bool {
        (self.low - o.low).abs() <= tol && (self.mid - o.mid).abs() <= tol && (self.high - o.high).abs() <= tol
    }
    fn max_abs(&self) -> f32 {
        self.low.abs().max(self.mid.abs()).max(self.high.abs())
    }
}

#[derive(Clone, Copy)]
pub(crate) enum Shape {
    LowShelf,
    Peak,
    HighShelf,
}

/// Eckfrequenz, Güte und Form der drei Filter.
const SHAPES: [(Shape, f64, f64); 3] = [(Shape::LowShelf, 120.0, 0.7), (Shape::Peak, 3500.0, 0.9), (Shape::HighShelf, 7000.0, 0.7)];

/// Koeffizienten eines Biquads, auf `a0 = 1` normiert.
#[derive(Clone, Copy, Debug)]
pub(crate) struct Coef {
    pub(crate) b: [f64; 3],
    pub(crate) a: [f64; 2],
}

impl Coef {
    pub(crate) const IDENTITY: Coef = Coef { b: [1.0, 0.0, 0.0], a: [0.0, 0.0] };

    /// Entwurf nach dem Audio-EQ-Kochbuch (RBJ).
    pub(crate) fn design(shape: Shape, f: f64, q: f64, gain_db: f64, fs: f64) -> Coef {
        let a = 10f64.powf(gain_db / 40.0);
        let w = 2.0 * PI * f / fs;
        let (cw, alpha) = (w.cos(), w.sin() / (2.0 * q));
        let sa = 2.0 * a.sqrt() * alpha;
        let (b, d) = match shape {
            Shape::Peak => ([1.0 + alpha * a, -2.0 * cw, 1.0 - alpha * a], [1.0 + alpha / a, -2.0 * cw, 1.0 - alpha / a]),
            Shape::LowShelf => (
                [a * ((a + 1.0) - (a - 1.0) * cw + sa), 2.0 * a * ((a - 1.0) - (a + 1.0) * cw), a * ((a + 1.0) - (a - 1.0) * cw - sa)],
                [(a + 1.0) + (a - 1.0) * cw + sa, -2.0 * ((a - 1.0) + (a + 1.0) * cw), (a + 1.0) + (a - 1.0) * cw - sa],
            ),
            Shape::HighShelf => (
                [a * ((a + 1.0) + (a - 1.0) * cw + sa), -2.0 * a * ((a - 1.0) + (a + 1.0) * cw), a * ((a + 1.0) + (a - 1.0) * cw - sa)],
                [(a + 1.0) - (a - 1.0) * cw + sa, 2.0 * ((a - 1.0) - (a + 1.0) * cw), (a + 1.0) - (a - 1.0) * cw - sa],
            ),
        };
        Coef { b: [b[0] / d[0], b[1] / d[0], b[2] / d[0]], a: [d[1] / d[0], d[2] / d[0]] }
    }

    /// Betrag des Frequenzgangs in dB.
    pub(crate) fn magnitude_db(&self, f: f64, fs: f64) -> f64 {
        let w = 2.0 * PI * f / fs;
        let (c1, s1, c2, s2) = (w.cos(), w.sin(), (2.0 * w).cos(), (2.0 * w).sin());
        let num = (self.b[0] + self.b[1] * c1 + self.b[2] * c2).powi(2) + (self.b[1] * s1 + self.b[2] * s2).powi(2);
        let den = (1.0 + self.a[0] * c1 + self.a[1] * c2).powi(2) + (self.a[0] * s1 + self.a[1] * s2).powi(2);
        10.0 * (num / den).log10()
    }
}

fn coefs(g: Gains, fs: f64) -> [Coef; 3] {
    let gains = [g.low, g.mid, g.high];
    std::array::from_fn(|i| if gains[i].abs() < 1e-4 { Coef::IDENTITY } else { Coef::design(SHAPES[i].0, SHAPES[i].1, SHAPES[i].2, gains[i] as f64, fs) })
}

/// Frequenzgang der Stufe in dB (für die Anzeige).
pub fn curve_db(g: Gains, f: f32, fs: f32) -> f32 {
    coefs(g, fs as f64).iter().map(|c| c.magnitude_db(f as f64, fs as f64)).sum::<f64>() as f32
}

/// Anpassung der drei Verstärkungen an die Zielkurve.
pub struct Fit {
    freqs: Vec<f64>,
    /// Frequenzgang je dB Verstärkung (dB), eine Zeile je Filter.
    basis: [Vec<f64>; 3],
    /// Inverse der Normalmatrix.
    inv: [[f64; 3]; 3],
}

impl Fit {
    pub fn new(fs: f32) -> Self {
        let fs = fs as f64;
        // Anpassungsbereich: 31,5 Hz bis 12,5 kHz (Stützstellen der Norm), nicht über 0,45 fs
        let freqs: Vec<f64> = F.iter().copied().filter(|&f| (31.5..=12500.0).contains(&f) && f < 0.45 * fs).collect();
        let unit = 6.0;
        let basis: [Vec<f64>; 3] = std::array::from_fn(|k| freqs.iter().map(|&f| Coef::design(SHAPES[k].0, SHAPES[k].1, SHAPES[k].2, unit, fs).magnitude_db(f, fs) / unit).collect());
        let mut n = [[0.0f64; 3]; 3];
        for (i, row) in n.iter_mut().enumerate() {
            for (j, v) in row.iter_mut().enumerate() {
                *v = basis[i].iter().zip(&basis[j]).map(|(a, b)| a * b).sum::<f64>() + if i == j { 1e-6 } else { 0.0 };
            }
        }
        Self { freqs, basis, inv: invert3(n) }
    }

    /// Verstärkungen für `delta` dB unter der Referenz (negativ = leiser). `delta ≥ 0` gibt `Gains::FLAT`.
    pub fn gains(&self, delta: f32, strength: f32, cap_db: f32) -> Gains {
        if delta >= 0.0 || strength <= 0.0 {
            return Gains::FLAT;
        }
        let level = (REF_PHON as f64 + delta as f64).max(MIN_PHON as f64);
        let target: Vec<f64> = self.freqs.iter().map(|&f| target_gain_db(f, level, REF_PHON as f64)).collect();
        let rhs: [f64; 3] = std::array::from_fn(|k| self.basis[k].iter().zip(&target).map(|(a, t)| a * t).sum());
        let x: [f64; 3] = std::array::from_fn(|i| (0..3).map(|j| self.inv[i][j] * rhs[j]).sum());
        let s = strength as f64;
        let cap = cap_db as f64;
        Gains {
            low: (x[0] * s).clamp(-6.0, cap) as f32,
            mid: (x[1] * s).clamp(-3.0, 3.0) as f32,
            high: (x[2] * s).clamp(-6.0, cap * HIGH_CAP_RATIO as f64) as f32,
        }
    }

    /// Ungedeckelte Zielkurve in dB an `f` (gestrichelte Linie der Anzeige).
    pub fn ideal_db(delta: f32, strength: f32, f: f32) -> f32 {
        if delta >= 0.0 {
            return 0.0;
        }
        (target_gain_db(f as f64, (REF_PHON as f64 + delta as f64).max(MIN_PHON as f64), REF_PHON as f64) * strength as f64) as f32
    }
}

fn invert3(m: [[f64; 3]; 3]) -> [[f64; 3]; 3] {
    let det = m[0][0] * (m[1][1] * m[2][2] - m[1][2] * m[2][1]) - m[0][1] * (m[1][0] * m[2][2] - m[1][2] * m[2][0]) + m[0][2] * (m[1][0] * m[2][1] - m[1][1] * m[2][0]);
    let c = |r1: usize, c1: usize, r2: usize, c2: usize| m[r1][c1] * m[r2][c2] - m[r1][c2] * m[r2][c1];
    let d = 1.0 / det;
    [
        [c(1, 1, 2, 2) * d, -c(0, 1, 2, 2) * d, c(0, 1, 1, 2) * d],
        [-c(1, 0, 2, 2) * d, c(0, 0, 2, 2) * d, -c(0, 0, 1, 2) * d],
        [c(1, 0, 2, 1) * d, -c(0, 0, 2, 1) * d, c(0, 0, 1, 1) * d],
    ]
}

// ------------------------------------------------------------------ Verarbeitung

/// Einstellungen, wie die Stufe sie je Block bekommt.
#[derive(Clone, Copy, PartialEq, Debug)]
pub struct Settings {
    pub on: bool,
    pub strength: f32,
    pub cap_db: f32,
    /// Gemessener Pegel (dBFS) der Referenz.
    pub ref_db: f32,
    pub smooth_s: f32,
    /// Pegelmessung anhalten: Die Kurve bleibt, wie sie ist.
    pub hold: bool,
    /// Nur hören, was die Stufe hinzufügt.
    pub delta: bool,
}

impl Default for Settings {
    fn default() -> Self {
        Self { on: false, strength: DEFAULT_STRENGTH, cap_db: DEFAULT_CAP_DB, ref_db: DEFAULT_REF_DB, smooth_s: DEFAULT_SMOOTH_S, hold: false, delta: false }
    }
}

#[derive(Clone, Copy, Default)]
pub(crate) struct State {
    z: [f64; 2],
}

impl State {
    #[inline]
    pub(crate) fn run(&mut self, c: &Coef, x: f64) -> f64 {
        let y = c.b[0] * x + self.z[0];
        self.z[0] = c.b[1] * x - c.a[0] * y + self.z[1];
        self.z[1] = c.b[2] * x - c.a[1] * y;
        y
    }
}

pub struct Loudness {
    fs: f32,
    fit: Fit,
    coef: [Coef; 3],
    designed: Gains,
    now: Gains,
    states: [[State; 3]; 2],
    // Pegelmessung
    hp_z: [f64; 2],
    hp_a: f64,
    power: f64,
    valid: bool,
    warm_s: f32,
    silent_s: f32,
    /// Zwischenspeicher des letzten Ziels (Abstand in 0,1 dB, Stärke, Grenze), damit die Anpassung nicht jeden Block läuft.
    cache: Option<((i32, u32, u32), Gains)>,
}

/// Was ein Block meldet.
#[derive(Clone, Copy, Debug)]
pub struct Report {
    /// Gemessener Pegel in dBFS (Effektivwert), `None` solange noch nichts gemessen wurde.
    pub level_db: Option<f32>,
    /// Aktuell wirkende Verstärkungen.
    pub gains: Gains,
}

impl Loudness {
    pub fn new(fs: u32) -> Self {
        let fs = fs as f32;
        // Hochpass 80 Hz (ein Pol): Gleichanteil und tiefstes Grollen zählen nicht zum Pegel
        let hp_a = (-2.0 * PI * 80.0 / fs as f64).exp();
        Self { fs, fit: Fit::new(fs), coef: [Coef::IDENTITY; 3], designed: Gains::FLAT, now: Gains::FLAT, states: Default::default(), hp_z: [0.0; 2], hp_a, power: 0.0, valid: false, warm_s: 0.0, silent_s: 0.0, cache: None }
    }

    /// Gemessener Pegel in dBFS (Effektivwert, beide Kanäle gemittelt).
    pub fn level_db(&self) -> Option<f32> {
        self.valid.then(|| (10.0 * self.power.max(1e-12).log10()) as f32)
    }

    pub fn gains(&self) -> Gains {
        self.now
    }

    /// Neuer Titel oder Sprung: Messung neu beginnen, Filter löschen.
    pub fn reset(&mut self) {
        self.states = Default::default();
        self.hp_z = [0.0; 2];
        self.warm_s = 0.0;
        self.silent_s = 0.0;
    }

    /// Verarbeitet einen Block (verschachtelt L R) im Puffer.
    pub fn process(&mut self, buf: &mut [f32], s: &Settings) -> Report {
        let frames = buf.len() / 2;
        if frames == 0 {
            return Report { level_db: self.level_db(), gains: self.now };
        }
        let dt = frames as f32 / self.fs;
        self.measure(buf, dt, s.smooth_s.clamp(SMOOTH_RANGE.0, SMOOTH_RANGE.1), s.hold);
        // Ziel: nur bei eingeschalteter Stufe und gültiger Messung
        let target = match (s.on, self.level_db()) {
            (true, Some(level)) => self.target(level - s.ref_db, s),
            _ => Gains::FLAT,
        };
        // Weich nachführen (etwa 100 ms)
        let k = 1.0 - (-dt / 0.1).exp();
        self.now = Gains { low: self.now.low + (target.low - self.now.low) * k, mid: self.now.mid + (target.mid - self.now.mid) * k, high: self.now.high + (target.high - self.now.high) * k };
        if self.now.max_abs() < 0.005 && target.max_abs() < 0.005 {
            self.now = Gains::FLAT;
        }
        if !self.now.near(&self.designed, 0.005) {
            self.coef = coefs(self.now, self.fs as f64);
            self.designed = self.now;
        }
        if self.designed == Gains::FLAT {
            self.states = Default::default();
        } else {
            let delta = s.delta;
            for frame in buf.chunks_exact_mut(2) {
                for (ch, v) in frame.iter_mut().enumerate() {
                    let x = *v as f64;
                    let mut y = x;
                    for (st, c) in self.states[ch].iter_mut().zip(&self.coef) {
                        y = st.run(c, y);
                    }
                    *v = if delta { (y - x) as f32 } else { y as f32 };
                }
            }
        }
        Report { level_db: self.level_db(), gains: self.now }
    }

    fn target(&mut self, delta_db: f32, s: &Settings) -> Gains {
        let key = ((delta_db * 10.0).round() as i32, s.strength.to_bits(), s.cap_db.to_bits());
        if let Some((k, g)) = self.cache {
            if k == key {
                return g;
            }
        }
        let g = self.fit.gains(key.0 as f32 / 10.0, s.strength, s.cap_db.clamp(CAP_RANGE.0, CAP_RANGE.1));
        self.cache = Some((key, g));
        g
    }

    /// Der Hochpass läuft immer mit (auch bei angehaltener Messung), damit sein Zustand nicht veraltet.
    fn measure(&mut self, buf: &[f32], dt: f32, smooth_s: f32, hold: bool) {
        let (mut sum, mut raw) = (0.0f64, 0.0f64);
        for frame in buf.chunks_exact(2) {
            for (ch, &v) in frame.iter().enumerate() {
                let x = v as f64;
                // Ein-Pol-Hochpass: y = x − tiefer Anteil
                self.hp_z[ch] = x * (1.0 - self.hp_a) + self.hp_z[ch] * self.hp_a;
                let y = x - self.hp_z[ch];
                sum += y * y;
                raw += x * x;
            }
        }
        if hold {
            return;
        }
        let block = sum / buf.len() as f64;
        // Stille nach dem Eingangssignal beurteilen: das Ausschwingen des Hochpasses am Ende eines Tons zählt nicht
        if 10.0 * (raw / buf.len() as f64).max(1e-20).log10() <= GATE_DB as f64 {
            self.silent_s += dt;
            if self.silent_s > 2.0 {
                self.warm_s = 0.0;
            }
            return;
        }
        self.silent_s = 0.0;
        if !self.valid {
            self.power = block;
            self.valid = true;
        } else {
            // Die Zeitkonstante wächst vom Start an bis `smooth_s`: Der Anfang ist wie ein Mittelwert, danach träge
            let tau = (0.5 + self.warm_s).min(smooth_s);
            self.power += (block - self.power) * (1.0 - (-dt / tau).exp()) as f64;
        }
        self.warm_s += dt;
    }

    /// Pegel direkt setzen (Einstellungen laden, Tests).
    pub fn set_level_db(&mut self, db: f32) {
        self.power = 10f64.powf(db as f64 / 10.0);
        self.valid = true;
        self.warm_s = 100.0;
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    fn sine(f: f32, db: f32, frames: usize, fs: f32) -> Vec<f32> {
        let a = 10f32.powf(db / 20.0) * std::f32::consts::SQRT_2; // db = Effektivwert
        (0..frames).flat_map(|i| { let x = (i as f32 * 2.0 * std::f32::consts::PI * f / fs).sin() * a; [x, x] }).collect()
    }

    /// Stationäre Amplitude am Ende, relativ zur Eingangsamplitude, in dB.
    fn gain_at(f: f32, db: f32, s: &Settings, preset_level: Option<f32>) -> f32 {
        let fs = 48000.0;
        let mut l = Loudness::new(fs as u32);
        if let Some(p) = preset_level {
            l.set_level_db(p);
        }
        let input = sine(f, db, 48000 * 3, fs);
        let mut out = input.clone();
        for block in out.chunks_mut(2048) {
            l.process(block, s);
        }
        let peak = |v: &[f32]| v[v.len() - 9600..].iter().fold(0f32, |a, x| a.max(x.abs()));
        20.0 * (peak(&out) / peak(&input)).log10()
    }

    #[test]
    fn the_equal_loudness_formula_hits_the_standard() {
        // Bei 1 kHz ist der Schalldruck gleich der Phonzahl
        for n in [20.0, 40.0, 60.0, 80.0] {
            assert!((iso226_spl(1000.0, n) - n).abs() < 0.15, "{n}: {}", iso226_spl(1000.0, n));
        }
        // Bekannte Werte der 40-phon-Kurve aus der Norm
        for (f, want) in [(20.0, 99.85), (100.0, 64.37), (500.0, 43.05), (2500.0, 36.51)] {
            let got = iso226_spl(f, 40.0);
            assert!((got - want).abs() < 0.1, "{f} Hz: {got} statt {want}");
        }
    }

    #[test]
    fn quieter_means_more_bass_and_treble_compensation() {
        let g = |level: f64| (target_gain_db(63.0, level, 80.0), target_gain_db(1000.0, level, 80.0), target_gain_db(10000.0, level, 80.0));
        assert_eq!(target_gain_db(100.0, 80.0, 80.0), 0.0);
        let (b60, m60, h60) = g(60.0);
        let (b40, _, h40) = g(40.0);
        assert!(b60 > 5.0 && b40 > b60 + 5.0, "{b60} {b40}");
        assert!(m60.abs() < 0.2, "1 kHz bleibt stehen: {m60}");
        assert!(h60 > 0.5 && h40 > h60, "{h60} {h40}");
    }

    #[test]
    fn the_fit_follows_the_target_and_respects_the_limits() {
        let fit = Fit::new(48000.0);
        assert_eq!(fit.gains(0.0, 1.0, 12.0), Gains::FLAT);
        assert_eq!(fit.gains(5.0, 1.0, 12.0), Gains::FLAT, "lauter als die Referenz: nichts");
        // Ungedeckelt (große Grenze, mäßiger Abstand): Anpassung innerhalb weniger dB an die Norm
        let g = fit.gains(-20.0, 1.0, 40.0);
        let mut err = 0.0;
        let mut n = 0;
        for f in [40.0, 63.0, 100.0, 160.0, 250.0, 500.0, 1000.0, 2000.0, 4000.0, 8000.0, 12500.0] {
            let want = target_gain_db(f, 60.0, 80.0);
            let got = curve_db(g, f as f32, 48000.0) as f64;
            err += (want - got).powi(2);
            n += 1;
        }
        let rms = (err / n as f64).sqrt();
        assert!(rms < 2.5, "Fehler {rms} dB, Verstärkungen {g:?}");
        // Grenzen
        let c = fit.gains(-60.0, 1.5, 12.0);
        assert!(c.low <= 12.0 + 1e-4 && c.high <= 12.0 * HIGH_CAP_RATIO + 1e-4 && c.mid.abs() <= 3.0 + 1e-4, "{c:?}");
        assert!(c.low > 11.0, "bei 60 dB Abstand greift die Grenze: {c:?}");
        // Mehr Stärke, mehr Anhebung
        assert!(fit.gains(-20.0, 1.0, 40.0).low > fit.gains(-20.0, 0.5, 40.0).low * 1.5);
    }

    #[test]
    fn a_quiet_signal_gets_bass_and_a_loud_one_does_not() {
        let on = Settings { on: true, ..Default::default() };
        // Messpegel 21 dB unter der Referenz (−24 dBFS): Bass hoch, 1 kHz bleibt
        let bass = gain_at(100.0, -45.0, &on, None);
        let mid = gain_at(1000.0, -45.0, &on, None);
        assert!(bass > 3.0, "Bass nur {bass} dB");
        assert!(mid.abs() < 0.8, "1 kHz {mid} dB");
        // Über der Referenz: keine Anhebung
        let loud = gain_at(100.0, -10.0, &on, None);
        assert!(loud.abs() < 0.2, "{loud}");
        // Aus: unverändert
        let off = gain_at(100.0, -45.0, &Settings::default(), None);
        assert!(off.abs() < 1e-3, "{off}");
    }

    #[test]
    fn the_reference_level_means_no_change_and_the_curve_follows_the_level() {
        // Messung angehalten, damit der vorgegebene Pegel gilt (Ton bei 100 Hz zählt wegen des Hochpasses der Messung weniger)
        let on = Settings { on: true, ref_db: -30.0, hold: true, ..Default::default() };
        let at_ref = gain_at(100.0, -30.0, &on, Some(-30.0));
        assert!(at_ref.abs() < 0.1, "{at_ref}");
        let quieter = gain_at(100.0, -30.0, &on, Some(-50.0));
        assert!(quieter > 4.0, "{quieter}");
        let quietest = gain_at(100.0, -30.0, &on, Some(-70.0));
        assert!(quietest > quieter && quietest < 12.0 + 0.1, "{quieter} {quietest}");
    }

    #[test]
    fn hold_freezes_the_measurement_and_silence_does_not_blow_up() {
        let fs = 48000.0;
        let on = Settings { on: true, ..Default::default() };
        let mut l = Loudness::new(fs as u32);
        let mut quiet = sine(100.0, -45.0, 48000, fs);
        for block in quiet.chunks_mut(2048) {
            l.process(block, &on);
        }
        let held = l.level_db().unwrap();
        // Haltet an, auch wenn es laut wird
        let hold = Settings { hold: true, ..on };
        let mut loud = sine(100.0, -10.0, 48000, fs);
        for block in loud.chunks_mut(2048) {
            l.process(block, &hold);
        }
        assert_eq!(l.level_db().unwrap(), held);
        // Stille: Messung hält, nichts wird unendlich
        let mut silence = vec![0.0f32; 2 * 48000 * 3];
        for block in silence.chunks_mut(2048) {
            l.process(block, &on);
        }
        assert!(silence.iter().all(|v| v.is_finite()) && silence[silence.len() - 2000..].iter().all(|v| v.abs() < 1e-6));
        // Das Ausschwingen des Messhochpasses am Ende des Tons zählt noch einen Hauch mit
        assert!((l.level_db().unwrap() - held).abs() < 0.05, "{held} {:?}", l.level_db());
    }

    #[test]
    fn listening_to_the_difference_cancels_where_the_filter_is_flat() {
        let delta = Settings { on: true, delta: true, ..Default::default() };
        // Bei 1 kHz ist der Unterschied viel kleiner als im Bass
        let (mid, bass) = (gain_at(1000.0, -45.0, &delta, None), gain_at(60.0, -45.0, &delta, None));
        assert!(mid < bass - 10.0, "1 kHz {mid} dB, 60 Hz {bass} dB");
    }

    #[test]
    fn a_new_loudness_level_is_picked_up_within_a_few_seconds() {
        let fs = 48000.0;
        let mut l = Loudness::new(fs as u32);
        let on = Settings { on: true, ..Default::default() };
        let mut a = sine(500.0, -40.0, 48000 * 2, fs);
        for b in a.chunks_mut(2048) {
            l.process(b, &on);
        }
        assert!((l.level_db().unwrap() + 40.0).abs() < 1.0, "{:?}", l.level_db());
        let mut b2 = sine(500.0, -20.0, 48000 * 12, fs);
        for b in b2.chunks_mut(2048) {
            l.process(b, &on);
        }
        assert!((l.level_db().unwrap() + 20.0).abs() < 1.5, "{:?}", l.level_db());
    }
}
