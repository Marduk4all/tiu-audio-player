//! RIAA-Entzerrung: Vorverzerrung beim Schneiden, Entzerrung beim Abspielen.
//!
//! Zeitkonstanten 3180 µs, 318 µs und 75 µs. Die Wiedergabe-Entzerrung ist
//! `(1 + s·318 µs) / ((1 + s·3180 µs)(1 + s·75 µs))`, die Schneidkennlinie ihre Umkehrung. Beide sind bei
//! 1 kHz auf 0 dB normiert. Jede Zeitkonstante entsteht aus einem Widerstand und einem Kondensator; deren
//! Toleranz verschiebt die Entzerrung gegenüber der Schneidkennlinie.
//!
//! Annahme (keine Studie dazu in den Quellen): Widerstände streuen mit 1 %, Kondensatoren mit 3 % (1 σ bei 100 %
//! Bauteilstreuung); die Zeitkonstanten ergeben sich als Produkt, Rückwirkungen zwischen den Gliedern bleiben
//! unberücksichtigt.

use std::f64::consts::PI;

use tube_dsp::tolerance::Jitter;

use crate::biquad::{Biquad, prewarp};

/// Zeitkonstanten in Sekunden (Bass, Mitte, Höhen).
pub const TAU: [f64; 3] = [3180e-6, 318e-6, 75e-6];
/// Bezugsfrequenz der Normierung.
pub const REFERENCE_HZ: f64 = 1000.0;

const R_SIGMA: f64 = 0.01;
const C_SIGMA: f64 = 0.03;

/// Bauteile des Entzerrers: je Zeitkonstante ein Widerstand (Ω) und ein Kondensator (F).
#[derive(Debug, Clone, Copy, PartialEq)]
pub struct RiaaParts {
    pub r: [f64; 3],
    pub c: [f64; 3],
}

impl RiaaParts {
    /// Nennwerte: alle Kondensatoren 10 nF, Widerstände 318 kΩ, 31,8 kΩ und 7,5 kΩ.
    pub fn nominal() -> Self {
        let c = 10e-9;
        Self { r: [TAU[0] / c, TAU[1] / c, TAU[2] / c], c: [c; 3] }
    }

    /// Zeitkonstanten aus den Bauteilen.
    pub fn taus(&self) -> [f64; 3] {
        [self.r[0] * self.c[0], self.r[1] * self.c[1], self.r[2] * self.c[2]]
    }

    /// Mit Bauteilstreuung. Zieht immer sechs Zufallszahlen.
    pub fn jittered(&self, j: &mut Jitter) -> Self {
        let mut out = *self;
        for i in 0..3 {
            out.r[i] *= j.factor(R_SIGMA);
            out.c[i] *= j.factor(C_SIGMA);
        }
        out
    }
}

/// Wiedergabe-Entzerrung als drei Glieder (Bass-Tiefpass, Höhen-Tiefpass, Mitten-Nullstelle), bei 1 kHz 0 dB.
pub fn playback(taus: [f64; 3], fs: f64) -> [Biquad; 3] {
    let corner = |tau: f64| prewarp(1.0 / (2.0 * PI * tau), fs);
    let mut sections = [
        Biquad::from_analog([1.0, 0.0, 0.0], [1.0, taus[0], 0.0], corner(taus[0])),
        Biquad::from_analog([1.0, 0.0, 0.0], [1.0, taus[2], 0.0], corner(taus[2])),
        Biquad::from_analog([1.0, taus[1], 0.0], [1.0, 0.0, 0.0], corner(taus[1])),
    ];
    // Alle Wurzeln bei z = -1 (Nullstellen der Tiefpässe, Pol der Mittenstufe) wandern leicht ins Innere, siehe
    // `Biquad::damp_nyquist`; die Schneidkennlinie als Umkehrung erbt das, und beide kürzen sich weiter exakt.
    sections.iter_mut().for_each(|s| s.damp_nyquist(NYQUIST_RADIUS));
    let gain: f64 = sections.iter().map(|s| s.magnitude(REFERENCE_HZ, fs)).product();
    sections[0].scale(1.0 / gain);
    sections
}

/// Lage der ehemals bei z = -1 liegenden Wurzeln: z = -ρ, Abklingzeit 1/(1-ρ) Abtastwerte (2,6 ms bei 384 kHz). Im Hörbereich
/// ändert das den Frequenzgang um weniger als 0,02 dB.
const NYQUIST_RADIUS: f64 = 0.999;

/// Schneidkennlinie (Vorverzerrung): Umkehrung der Wiedergabe mit Nennwerten.
pub fn cutting(fs: f64) -> [Biquad; 3] {
    let p = playback(TAU, fs);
    [p[0].inverse(), p[1].inverse(), p[2].inverse()]
}

/// Betrag der Wiedergabe-Entzerrung in dB bei `f` (digital, bei Abtastrate `fs`).
pub fn playback_db(sections: &[Biquad; 3], f: f64, fs: f64) -> f64 {
    20.0 * sections.iter().map(|s| s.magnitude(f, fs)).product::<f64>().log10()
}

/// Sollwert der Wiedergabe-Entzerrung in dB, analog und auf 1 kHz bezogen (Referenz für Tests und Anzeige).
pub fn ideal_playback_db(f: f64) -> f64 {
    let mag = |f: f64| {
        let w = 2.0 * PI * f;
        (1.0 + (w * TAU[1]).powi(2)).sqrt() / (((1.0 + (w * TAU[0]).powi(2)) * (1.0 + (w * TAU[2]).powi(2))).sqrt())
    };
    20.0 * (mag(f) / mag(REFERENCE_HZ)).log10()
}

#[cfg(test)]
mod tests {
    use super::*;

    const FS: f64 = 384_000.0;

    /// Bekannte Stützpunkte der RIAA-Kennlinie (Wiedergabe, auf 1 kHz bezogen).
    #[test]
    fn analytic_reference_matches_published_points() {
        for (f, expected) in [(20.0, 19.27), (100.0, 13.09), (1000.0, 0.0), (10_000.0, -13.73), (20_000.0, -19.62)] {
            let d = ideal_playback_db(f);
            assert!((d - expected).abs() < 0.05, "{f} Hz: {d} dB, erwartet {expected}");
        }
    }

    #[test]
    fn digital_playback_follows_the_analog_curve_within_a_tenth_of_a_db() {
        let sections = playback(TAU, FS);
        let mut worst = 0.0f64;
        for i in 0..200 {
            let f = 20.0 * 1000f64.powf(i as f64 / 199.0);
            let e = playback_db(&sections, f, FS) - ideal_playback_db(f);
            worst = worst.max(e.abs());
        }
        assert!(worst < 0.1, "größte Abweichung {worst} dB");
        assert!(playback_db(&sections, REFERENCE_HZ, FS).abs() < 1e-9);
    }

    #[test]
    fn cutting_and_playback_cancel_to_flat() {
        let (cut, play) = (cutting(FS), playback(TAU, FS));
        for i in 0..100 {
            let f = 20.0 * 1000f64.powf(i as f64 / 99.0);
            let sum = 20.0 * (cut.iter().chain(play.iter()).map(|s| s.magnitude(f, FS)).product::<f64>()).log10();
            assert!(sum.abs() < 1e-9, "{f} Hz: {sum} dB");
        }
    }

    #[test]
    fn pre_emphasis_lifts_the_treble_by_about_twenty_db() {
        let cut = cutting(FS);
        let db = |f: f64| 20.0 * cut.iter().map(|s| s.magnitude(f, FS)).product::<f64>().log10();
        assert!((db(20_000.0) - 19.6).abs() < 0.2, "{}", db(20_000.0));
        assert!((db(20.0) + 19.3).abs() < 0.1, "{}", db(20.0));
    }

    #[test]
    fn nominal_parts_give_the_nominal_time_constants() {
        let t = RiaaParts::nominal().taus();
        for i in 0..3 {
            assert!((t[i] / TAU[i] - 1.0).abs() < 1e-12);
        }
    }

    #[test]
    fn part_tolerance_moves_the_curve_by_tenths_of_a_db() {
        let mut j = Jitter::new(tube_dsp::Tolerance::new(1.0, 3), 0);
        let parts = RiaaParts::nominal().jittered(&mut j);
        let (cut, play) = (cutting(FS), playback(parts.taus(), FS));
        let mut worst = 0.0f64;
        for i in 0..100 {
            let f = 20.0 * 1000f64.powf(i as f64 / 99.0);
            let sum = 20.0 * (cut.iter().chain(play.iter()).map(|s| s.magnitude(f, FS)).product::<f64>()).log10();
            worst = worst.max(sum.abs());
        }
        assert!(worst > 0.02 && worst < 1.0, "Abweichung {worst} dB");
    }
}
