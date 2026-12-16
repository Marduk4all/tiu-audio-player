//! Tonabnehmer: elektrisches Ersatzschaltbild mit Last.
//!
//! Die Quelle liefert eine geschwindigkeitsproportionale Spannung (flach). Dahinter liegen Spulenwiderstand
//! `R` und Induktivität `L` in Reihe, am Ausgang Lastwiderstand `Rl` und Kapazität `C` (Kabel und Eingang)
//! parallel. Daraus folgt
//!
//! `H(s) = 1 / (1 + R/Rl + s·(L/Rl + R·C) + s²·L·C)`
//!
//! Digital (bilinear bei 8-facher Rate) weicht der Betrag bis 20 kHz um höchstens 0,15 dB vom analogen ab, am
//! meisten in der steilen Flanke hinter der Resonanz.
//!
//! Beim MM-Tonabnehmer liegt die Resonanz im Hörbereich oder knapp darüber; beim MC weit darüber, dort ist der
//! Frequenzgang flach und die Last ändert nur den Pegel. Der Betrag ist bei 1 kHz auf 0 dB normiert.

use std::f64::consts::PI;
use std::sync::OnceLock;

use serde::Deserialize;
use tube_dsp::tolerance::Jitter;

use crate::biquad::{Biquad, prewarp};

/// Bauart des Tonabnehmers.
#[derive(Debug, Clone, Copy, PartialEq, Eq, Deserialize)]
#[serde(rename_all = "lowercase")]
pub enum Kind {
    /// Moving Magnet: große Spule, Resonanz mit Kabelkapazität im oder knapp über dem Hörbereich.
    Mm,
    /// Moving Coil: kleine Spule, flacher Frequenzgang.
    Mc,
}

/// Ein Tonabnehmer aus dem Katalog.
#[derive(Debug, Clone, Deserialize)]
pub struct CartridgeSpec {
    pub name: String,
    pub description: String,
    pub kind: Kind,
    pub inductance_h: f64,
    pub resistance_ohm: f64,
    /// Voreingestellte Last: Widerstand in Ω und Kapazität (Kabel und Eingang) in pF.
    pub load_ohm: f64,
    pub load_pf: f64,
    /// Klirr bei 5 cm/s Rillengeschwindigkeit: zweite Oberwelle in Prozent (ohne die Abtastverzerrung der Nadel).
    /// Ausgangsspannung bei 5 cm/s in mV (nur für MC am Übertrager gebraucht).
    #[serde(default)]
    pub output_mv: f64,
    #[serde(default)]
    pub h2_percent: f64,
    /// Dritte Oberwelle in Prozent bei 20 cm/s (ungerader Anteil) und Schwelle in cm/s, ab der er einsetzt. 0 = kein
    /// ungerader Anteil.
    #[serde(default)]
    pub h3_percent: f64,
    #[serde(default)]
    pub h3_knee_cm_s: f64,
    /// Kanaltrennung in dB bei 1 kHz und bei 10 kHz (Annahmen; phys.org: Schallplatte höchstens etwa 30 dB).
    #[serde(default = "default_separation")]
    pub separation_db: f64,
    #[serde(default = "default_separation_hf")]
    pub separation_hf_db: f64,
}

fn default_separation() -> f64 {
    30.0
}

fn default_separation_hf() -> f64 {
    20.0
}

impl CartridgeSpec {
    /// Zulässiger Bereich des Lastwiderstands in Ω.
    pub fn load_ohm_range(&self) -> (f64, f64) {
        match self.kind {
            Kind::Mm => (10_000.0, 100_000.0),
            Kind::Mc => (5.0, 1000.0),
        }
    }

    /// Zulässiger Bereich der Lastkapazität in pF.
    pub fn load_pf_range(&self) -> (f64, f64) {
        (50.0, 1000.0)
    }
}

const BUILTIN: [&str; 5] = [
    include_str!("../presets/cartridge/mm_standard.toml"),
    include_str!("../presets/cartridge/mm_high_inductance.toml"),
    include_str!("../presets/cartridge/mc_low.toml"),
    include_str!("../presets/cartridge/mc_mid.toml"),
    include_str!("../presets/cartridge/mm_odd.toml"),
];

/// Mitgelieferte Tonabnehmer, in der Reihenfolge der Dateien.
pub fn cartridges() -> &'static [CartridgeSpec] {
    static LIST: OnceLock<Vec<CartridgeSpec>> = OnceLock::new();
    LIST.get_or_init(|| BUILTIN.iter().map(|t| toml::from_str(t).expect("Tonabnehmer-Preset lesbar")).collect())
}

/// Bauteile nach der Streuung.
#[derive(Debug, Clone, Copy)]
pub struct CartridgeParts {
    pub l: f64,
    pub r: f64,
    /// Lastkapazität in F.
    pub c: f64,
}

/// Streubreiten (1 σ bei 100 % Bauteilstreuung): Induktivität 5 %, Spulenwiderstand 3 %, Kabel- und
/// Eingangskapazität 5 % (Annahmen).
const L_SIGMA: f64 = 0.05;
const R_SIGMA: f64 = 0.03;
const C_SIGMA: f64 = 0.05;

impl CartridgeParts {
    /// Zieht immer drei Zufallszahlen.
    pub fn new(spec: &CartridgeSpec, load_pf: f64, j: &mut Jitter) -> Self {
        Self { l: spec.inductance_h * j.factor(L_SIGMA), r: spec.resistance_ohm * j.factor(R_SIGMA), c: load_pf * 1e-12 * j.factor(C_SIGMA) }
    }
}

/// Nenner `a0 + a1·s + a2·s²` der Übertragungsfunktion.
fn denominator(p: &CartridgeParts, load_ohm: f64) -> [f64; 3] {
    [1.0 + p.r / load_ohm, p.l / load_ohm + p.r * p.c, p.l * p.c]
}

/// Resonanzfrequenz in Hz (Eigenfrequenz des Nenners).
pub fn resonance_hz(p: &CartridgeParts, load_ohm: f64) -> f64 {
    let d = denominator(p, load_ohm);
    (d[0] / d[2]).sqrt() / (2.0 * PI)
}

/// Analoger Betrag in dB, bei 1 kHz auf 0 dB bezogen (Referenz für Tests).
pub fn analog_db(p: &CartridgeParts, load_ohm: f64, f: f64) -> f64 {
    let d = denominator(p, load_ohm);
    let mag = |f: f64| {
        let w = 2.0 * PI * f;
        1.0 / ((d[0] - d[2] * w * w).powi(2) + (d[1] * w).powi(2)).sqrt()
    };
    20.0 * (mag(f) / mag(1000.0)).log10()
}

/// Digitales Filter bei Abtastrate `fs`, bei 1 kHz auf 0 dB normiert. Liegt die Resonanz weit über dem
/// Hörbereich (MC), ist der Frequenzgang bis 20 kHz flach und das Filter durchlässig.
pub fn filter(p: &CartridgeParts, load_ohm: f64, fs: f64) -> Biquad {
    let d = denominator(p, load_ohm);
    let f0 = (d[0] / d[2]).sqrt() / (2.0 * PI);
    let mut f = if f0 <= 0.4 * fs {
        Biquad::from_analog([1.0, 0.0, 0.0], d, prewarp(f0.min(15_000.0), fs))
    } else {
        // Die Spule allein bildet mit der Last einen Tiefpass erster Ordnung (MC bei sehr kleiner Last);
        // liegt auch er weit über dem Hörbereich, bleibt das Filter durchlässig.
        let pole = d[0] / (2.0 * PI * d[1]);
        if pole > 0.4 * fs {
            return Biquad::identity();
        }
        Biquad::from_analog([1.0, 0.0, 0.0], [d[0], d[1], 0.0], prewarp(pole.min(10_000.0), fs))
    };
    f.scale(1.0 / f.magnitude(1000.0, fs));
    f
}

/// Frequenz der Überhöhung in Hz, wenn es eine gibt (Güte über 0,707), sonst `None`.
pub fn peak_hz(p: &CartridgeParts, load_ohm: f64) -> Option<f64> {
    let d = denominator(p, load_ohm);
    let q = (d[0] * d[2]).sqrt() / d[1];
    let f0 = (d[0] / d[2]).sqrt() / (2.0 * PI);
    (q > std::f64::consts::FRAC_1_SQRT_2).then(|| f0 * (1.0 - 1.0 / (2.0 * q * q)).sqrt())
}

#[cfg(test)]
mod tests {
    use super::*;

    const FS: f64 = 384_000.0;

    fn nominal(spec: &CartridgeSpec) -> CartridgeParts {
        CartridgeParts { l: spec.inductance_h, r: spec.resistance_ohm, c: spec.load_pf * 1e-12 }
    }

    #[test]
    fn catalog_has_mm_and_mc_with_sane_values() {
        let list = cartridges();
        assert_eq!(list.len(), 5);
        assert!(list.iter().any(|c| c.kind == Kind::Mm) && list.iter().any(|c| c.kind == Kind::Mc));
        for c in list {
            let (lo, hi) = c.load_ohm_range();
            assert!(c.load_ohm >= lo && c.load_ohm <= hi, "{}: Last außerhalb des Bereichs", c.name);
            let (lo, hi) = c.load_pf_range();
            assert!(c.load_pf >= lo && c.load_pf <= hi, "{}", c.name);
            assert!(!c.description.is_empty());
        }
    }

    #[test]
    fn mm_peak_follows_the_lc_formula() {
        // Hochinduktiv mit viel Kabelkapazität: deutliche Überhöhung. Ungedämpft läge sie bei 1/(2π√(LC)).
        let spec = &cartridges()[1];
        let p = CartridgeParts { c: 500e-12, ..nominal(spec) };
        let ideal = 1.0 / (2.0 * PI * (p.l * p.c).sqrt());
        let f0 = resonance_hz(&p, spec.load_ohm);
        assert!((f0 / ideal - 1.0).abs() < 0.02, "{f0} gegen {ideal}");
        let peak = peak_hz(&p, spec.load_ohm).expect("Überhöhung");
        // Das Maximum des digitalen Filters liegt bei dieser Frequenz
        let filt = filter(&p, spec.load_ohm, FS);
        let best = (100..3000).map(|i| i as f64 * 10.0).map(|f| (f, filt.magnitude(f, FS))).fold((0.0, 0.0), |a, b| if b.1 > a.1 { b } else { a });
        assert!((best.0 / peak - 1.0).abs() < 0.03, "Maximum bei {} Hz, erwartet {peak}", best.0);
        let gain = 20.0 * (best.1 / filt.magnitude(1000.0, FS)).log10();
        assert!(gain > 2.0 && gain < 3.0, "Überhöhung {gain} dB");
        // Kleine Kapazität und Last: keine Überhöhung
        let calm = CartridgeParts { c: 50e-12, ..nominal(spec) };
        assert!(peak_hz(&calm, 22_000.0).is_none());
    }

    #[test]
    fn digital_filter_follows_the_analog_curve() {
        for spec in cartridges().iter().filter(|c| c.kind == Kind::Mm) {
            let p = nominal(spec);
            let filt = filter(&p, spec.load_ohm, FS);
            for i in 0..100 {
                let f = 20.0 * 1000f64.powf(i as f64 / 99.0);
                let d = 20.0 * (filt.magnitude(f, FS) / filt.magnitude(1000.0, FS)).log10();
                let a = analog_db(&p, spec.load_ohm, f);
                assert!((d - a).abs() < 0.15, "{} bei {f} Hz: digital {d}, analog {a}", spec.name);
            }
        }
    }

    #[test]
    fn more_cable_capacitance_lowers_the_resonance_and_raises_the_peak() {
        let spec = &cartridges()[0];
        let at = |pf: f64| {
            let p = CartridgeParts { c: pf * 1e-12, ..nominal(spec) };
            (resonance_hz(&p, spec.load_ohm), (0..40).map(|i| analog_db(&p, spec.load_ohm, 8000.0 + i as f64 * 300.0)).fold(f64::MIN, f64::max))
        };
        let (f_low, peak_low) = at(100.0);
        let (f_high, peak_high) = at(500.0);
        assert!(f_high < f_low && peak_high > peak_low + 2.0, "{f_low}/{peak_low} gegen {f_high}/{peak_high}");
    }

    #[test]
    fn lower_load_resistance_damps_the_mm_peak() {
        let spec = &cartridges()[1];
        let p = nominal(spec);
        let peak = |rl: f64| (0..60).map(|i| analog_db(&p, rl, 5000.0 + i as f64 * 300.0)).fold(f64::MIN, f64::max);
        assert!(peak(100_000.0) > peak(10_000.0) + 0.3, "{} gegen {}", peak(100_000.0), peak(10_000.0));
    }

    /// Stereophile: Die Last von 100 bis 5 Ω änderte den Frequenzgang eines MC nicht (innerhalb der
    /// Messgenauigkeit). Das Modell hält die Abweichung unter 0,15 dB bei 20 kHz, auch bei 5 Ω.
    #[test]
    fn mc_load_barely_changes_the_frequency_response() {
        for spec in cartridges().iter().filter(|c| c.kind == Kind::Mc) {
            let p = nominal(spec);
            // 5 Ω nur beim Tonabnehmer, der dafür gedacht ist (6 Ω Spule)
            for load in [5.0, 100.0, 1000.0].into_iter().filter(|&l| l >= 100.0 || spec.resistance_ohm <= 10.0) {
                let filt = filter(&p, load, FS);
                for f in [20.0, 1000.0, 10_000.0, 20_000.0] {
                    let digital = 20.0 * (filt.magnitude(f, FS) / filt.magnitude(1000.0, FS)).log10();
                    let analog = analog_db(&p, load, f);
                    assert!(analog.abs() < 0.15, "{} analog bei {load} Ω, {f} Hz: {analog}", spec.name);
                    assert!((digital - analog).abs() < 0.05, "{} bei {load} Ω, {f} Hz: digital {digital}, analog {analog}", spec.name);
                }
            }
        }
    }

    #[test]
    fn jitter_changes_values_by_a_few_percent_and_is_off_at_zero() {
        let spec = &cartridges()[0];
        let mut j0 = Jitter::new(tube_dsp::Tolerance::new(0.0, 5), 0);
        let p0 = CartridgeParts::new(spec, spec.load_pf, &mut j0);
        assert_eq!(p0.l, spec.inductance_h);
        let mut j1 = Jitter::new(tube_dsp::Tolerance::new(1.0, 5), 0);
        let p1 = CartridgeParts::new(spec, spec.load_pf, &mut j1);
        assert!((p1.l / spec.inductance_h - 1.0).abs() < 0.11 && p1.l != spec.inductance_h);
    }
}
