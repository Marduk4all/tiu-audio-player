//! MC-Übertrager zwischen Tonabnehmer und Phonovorstufe (MM-Eingang mit 47 kΩ).
//!
//! Nachgebildet sind die beiden Bandgrenzen und der Kern:
//!
//! * **Unten** bildet die Primärinduktivität mit dem Widerstand davor (Tonabnehmer, Wicklung, zurücktransformierter
//!   Abschluss) einen Hochpass. Der Fluss im Kern ist der Zustand dieses Hochpasses.
//! * **Kern:** Mit dem Fluss wächst der Magnetisierungsstrom überproportional. Sein Spannungsabfall am Widerstand
//!   davor ergibt ungerade Oberwellen, die zu tiefen Frequenzen und hohen Pegeln steigen.
//! * **Oben** bilden Spule und Streuinduktivität mit Wicklungs-, Kabel- und Eingangskapazität einen Tiefpass zweiter
//!   Ordnung, gedämpft durch die Widerstände und den Abschluss. Niederohmige Tonabnehmer überhöhen dabei die
//!   Höhen leicht; ein hochohmiger am großen Verhältnis wird so stark bedämpft, dass sie abfallen.
//!
//! Der Abschluss des Tonabnehmers ist damit 47 kΩ/n². Alle Werte sind Annahmen, kein bestimmtes Gerät.

use std::f64::consts::PI;

use tube_dsp::tolerance::Jitter;

use crate::biquad::{Biquad, prewarp};

/// Eingangswiderstand der Phonovorstufe an der Sekundärseite.
pub const INPUT_OHM: f64 = 47_000.0;

/// Sekundärseite (für alle Verhältnisse gleich): Induktivität, Streuinduktivität, Wicklungskapazität, Widerstand.
const L_SEC: f64 = 200.0;
const L_LEAK: f64 = 0.02;
const C_WIND: f64 = 150e-12;
const R_SEC: f64 = 800.0;
/// Widerstand der Primärwicklung.
const R_PRIM: f64 = 1.0;
/// Flussverkettung der Primärseite, bei der sich der Magnetisierungsstrom verdoppelt: `FLUX_SAT / n`.
const FLUX_SAT: f64 = 60e-6;

const L_SIGMA: f64 = 0.1;
const C_SIGMA: f64 = 0.05;
const R_SIGMA: f64 = 0.03;

/// Übersetzungsverhältnis.
#[derive(Debug, Clone, Copy, PartialEq, Eq, Default)]
pub enum StepUp {
    /// Kein Übertrager modelliert (MC wird wie hinter einem idealen gerechnet).
    #[default]
    None,
    R10,
    R20,
    R30,
}

impl StepUp {
    pub const ALL: [StepUp; 4] = [StepUp::None, StepUp::R10, StepUp::R20, StepUp::R30];

    pub const fn ratio(self) -> f64 {
        match self {
            StepUp::None => 1.0,
            StepUp::R10 => 10.0,
            StepUp::R20 => 20.0,
            StepUp::R30 => 30.0,
        }
    }

    /// Schlüssel in Einstellungen und Presets.
    pub const fn key(self) -> &'static str {
        match self {
            StepUp::None => "none",
            StepUp::R10 => "10",
            StepUp::R20 => "20",
            StepUp::R30 => "30",
        }
    }

    pub fn from_key(key: &str) -> Option<Self> {
        Self::ALL.into_iter().find(|p| p.key() == key)
    }

    /// Abschluss, den der Tonabnehmer sieht (Ω).
    pub fn reflected_ohm(self) -> f64 {
        INPUT_OHM / (self.ratio() * self.ratio())
    }
}

/// Streuung der Bauteile eines Übertragers.
#[derive(Debug, Clone, Copy)]
pub struct SutParts {
    pub primary_l: f64,
    pub leak_l: f64,
    pub wind_c: f64,
    pub sec_r: f64,
}

impl SutParts {
    pub const NOMINAL: Self = Self { primary_l: 1.0, leak_l: 1.0, wind_c: 1.0, sec_r: 1.0 };

    /// Zieht immer vier Zufallszahlen.
    pub fn jittered(j: &mut Jitter) -> Self {
        Self { primary_l: j.factor(L_SIGMA), leak_l: j.factor(L_SIGMA), wind_c: j.factor(C_SIGMA), sec_r: j.factor(R_SIGMA) }
    }
}

/// Was außen am Übertrager hängt.
#[derive(Debug, Clone, Copy)]
pub struct SutSource {
    /// Spule und Widerstand des Tonabnehmers.
    pub cart_l: f64,
    pub cart_r: f64,
    /// Kabel- und Eingangskapazität an der Sekundärseite (F).
    pub load_c: f64,
    /// Primärspannung bei Vollaussteuerung der Rille (V Spitze).
    pub full_scale_v: f64,
}

/// Ein Kanal. Ein- und Ausgang in Vollaussteuerung der Primärseite (die Übersetzung selbst rechnet das Modell).
pub struct Transformer {
    fs: f64,
    /// Widerstand vor der Primärinduktivität (Ersatzquelle) und die Induktivität selbst.
    r: f64,
    lp: f64,
    flux_sat: f64,
    full_scale: f64,
    band: bool,
    core: bool,
    treble: Biquad,
    flux: f64,
}

impl Transformer {
    pub fn new(fs: f64) -> Self {
        Self { fs, r: 1.0, lp: 1.0, flux_sat: 1.0, full_scale: 1.0, band: false, core: false, treble: Biquad::identity(), flux: 0.0 }
    }

    /// Einstellen; `band` = Bandgrenzen, `core` = Kernverzerrung. Zustände bleiben.
    pub fn set(&mut self, ratio: StepUp, parts: SutParts, source: SutSource, band: bool, core: bool) {
        let n = ratio.ratio();
        let primary = source.cart_r + R_PRIM;
        let sec_r = R_SEC * parts.sec_r;
        let back = (sec_r + INPUT_OHM) / (n * n);
        self.r = primary * back / (primary + back);
        self.lp = L_SEC / (n * n) * parts.primary_l;
        self.flux_sat = FLUX_SAT / n;
        self.full_scale = source.full_scale_v;
        (self.band, self.core) = (band, core);
        let treble = if band {
            let r = n * n * primary + sec_r;
            let l = n * n * source.cart_l + L_LEAK * parts.leak_l;
            let c = C_WIND * parts.wind_c + source.load_c;
            let den = [INPUT_OHM + r, l + r * c * INPUT_OHM, l * c * INPUT_OHM];
            let f0 = (den[0] / den[2]).sqrt() / (2.0 * PI);
            Biquad::from_analog([INPUT_OHM, 0.0, 0.0], den, prewarp(f0.min(0.4 * self.fs), self.fs))
        } else {
            Biquad::identity()
        };
        self.treble.set_coeffs(&treble);
    }

    pub fn reset(&mut self) {
        self.flux = 0.0;
        self.treble.reset();
    }

    /// Untere Grenzfrequenz (−3 dB) in Hz.
    pub fn low_corner_hz(&self) -> f64 {
        self.r / (2.0 * PI * self.lp)
    }

    /// Betrag des Kleinsignal-Frequenzgangs bei `f`.
    pub fn magnitude(&self, f: f64) -> f64 {
        if !self.band {
            return 1.0;
        }
        let low = self.low_corner_hz();
        f / (f * f + low * low).sqrt() * self.treble.magnitude(f, self.fs)
    }

    #[inline]
    pub fn process(&mut self, x: f64) -> f64 {
        if !self.band && !self.core {
            return x;
        }
        let v = x * self.full_scale;
        let linear = self.flux / self.lp;
        let extra = if self.core { let s = self.flux / self.flux_sat; linear * s * s } else { 0.0 };
        // Der Fluss folgt immer der ganzen Gleichung; an den Ausgang kommt nur, was eingeschaltet ist
        self.flux = (self.flux + (v - self.r * (linear + extra)) / self.fs).clamp(-20.0 * self.flux_sat, 20.0 * self.flux_sat);
        let y = v - self.r * (if self.band { linear } else { 0.0 } + extra);
        self.treble.process(y / self.full_scale)
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    const FS: f64 = 384_000.0;
    const SOURCE: SutSource = SutSource { cart_l: 15e-6, cart_r: 6.0, load_c: 200e-12, full_scale_v: 1.2e-3 };

    fn make(ratio: StepUp, source: SutSource, band: bool, core: bool) -> Transformer {
        let mut t = Transformer::new(FS);
        t.set(ratio, SutParts::NOMINAL, source, band, core);
        t
    }

    /// Amplitude der k-ten Oberwelle über vier Perioden nach dem Einschwingen.
    fn harmonic(t: &mut Transformer, f: f64, amp: f64, k: f64) -> f64 {
        t.reset();
        let period = (FS / f) as usize;
        let (mut re, mut im) = (0.0, 0.0);
        for i in 0..period * 44 {
            let p = 2.0 * PI * f * i as f64 / FS;
            let y = t.process(amp * p.sin());
            if i >= period * 40 {
                re += y * (k * p).cos();
                im += y * (k * p).sin();
            }
        }
        2.0 * (re * re + im * im).sqrt() / (period * 4) as f64
    }

    #[test]
    fn flat_in_the_middle_and_bounded_at_both_ends() {
        for ratio in [StepUp::R10, StepUp::R20, StepUp::R30] {
            let t = make(ratio, SOURCE, true, false);
            let db = |f: f64| 20.0 * (t.magnitude(f) / t.magnitude(1000.0)).log10();
            println!("{ratio:?}: {:.1} Hz, 20 Hz {:+.2}, 10 kHz {:+.2}, 20 kHz {:+.2} dB", t.low_corner_hz(), db(20.0), db(10_000.0), db(20_000.0));
            assert!(t.low_corner_hz() < 8.0 && db(20.0).abs() < 1.0);
            assert!(db(20_000.0).abs() < 3.0, "{}", db(20_000.0));
        }
        // Ein hochohmiger Tonabnehmer am großen Verhältnis wird stark bedämpft: die Höhen fallen
        let mid = SutSource { cart_l: 100e-6, cart_r: 40.0, ..SOURCE };
        let treble = |r| { let t = make(r, mid, true, false); t.magnitude(20_000.0) / t.magnitude(1000.0) };
        println!("40 Ω, 20 kHz: 1:10 {:.3}, 1:30 {:.3}", treble(StepUp::R10), treble(StepUp::R30));
        assert!(treble(StepUp::R10) > 1.0 && treble(StepUp::R30) < 0.9);
    }

    #[test]
    fn a_higher_source_resistance_raises_the_low_corner() {
        let high = SutSource { cart_r: 40.0, ..SOURCE };
        assert!(make(StepUp::R30, high, true, false).low_corner_hz() > 2.0 * make(StepUp::R30, SOURCE, true, false).low_corner_hz());
    }

    #[test]
    fn measured_response_matches_the_computed_one() {
        let mut t = make(StepUp::R30, SOURCE, true, false);
        for f in [20.0, 1000.0, 16_000.0] {
            let measured = harmonic(&mut t, f, 0.1, 1.0) / 0.1;
            let d = 20.0 * (measured / t.magnitude(f)).log10();
            assert!(d.abs() < 0.1, "{f} Hz: {d} dB");
        }
    }

    #[test]
    fn the_core_distorts_odd_and_mostly_at_low_frequencies_and_high_ratios() {
        let third = |ratio, f| {
            let mut t = make(ratio, SOURCE, true, true);
            let h1 = harmonic(&mut t, f, 0.11, 1.0);
            harmonic(&mut t, f, 0.11, 3.0) / h1
        };
        let (a, b, c) = (third(StepUp::R10, 20.0), third(StepUp::R30, 20.0), third(StepUp::R30, 200.0));
        println!("k3: 1:10 20 Hz {:.3} %, 1:30 20 Hz {:.3} %, 1:30 200 Hz {:.4} %", a * 100.0, b * 100.0, c * 100.0);
        assert!(a > 5e-5 && b > 5.0 * a && b < 0.05 && c < b / 20.0, "{a} {b} {c}");
        let mut clean = make(StepUp::R30, SOURCE, true, false);
        assert!(harmonic(&mut clean, 20.0, 0.11, 3.0) < 1e-6);
    }

    #[test]
    fn large_clicks_stay_finite_and_off_it_passes_the_signal() {
        let mut t = make(StepUp::R30, SOURCE, true, true);
        for i in 0..40_000 {
            let y = t.process(if i % 5000 == 0 { 30.0 } else { 0.0 });
            assert!(y.is_finite() && y.abs() < 200.0, "{i}: {y}");
        }
        let mut off = make(StepUp::R30, SOURCE, false, false);
        assert_eq!(off.process(0.3), 0.3);
    }
}
