//! Tonarmresonanz: Die effektive Masse von Arm und Tonabnehmer bildet mit der Nachgiebigkeit der Nadelaufhängung
//! ein Feder-Masse-System. Der Tonabnehmer gibt die Bewegung der Nadel **gegen den Arm** ab: oberhalb der Resonanz
//! steht der Arm still (volles Signal), unterhalb folgt er der Rille mit (Abfall mit 12 dB je Oktave), an der
//! Resonanz überhöht sich die Bewegung. Das ist ein Hochpass zweiter Ordnung, `s² / (s² + s·ω₀/Q + ω₀²)`.

use std::f64::consts::PI;

use crate::biquad::{Biquad, prewarp};

/// Güte der Resonanz (Dämpfung durch Nadelträger und Arm, Annahme; übliche Werte etwa 2 bis 5).
pub const ARM_Q: f64 = 2.5;

/// Resonanzfrequenz in Hz aus effektiver Masse (g) und Nachgiebigkeit (µm/mN).
pub fn resonance_hz(mass_g: f64, compliance: f64) -> f64 {
    1000.0 / (2.0 * PI * (mass_g * compliance).max(1e-9).sqrt())
}

/// Hochpass bei der Rechenrate `fs`, die Resonanzfrequenz wird exakt getroffen.
pub fn filter(f0: f64, q: f64, fs: f64) -> Biquad {
    let w = 2.0 * PI * f0;
    Biquad::from_analog([0.0, 0.0, 1.0], [w * w, w / q, 1.0], prewarp(f0, fs))
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn typical_arm_resonates_near_ten_hertz() {
        assert!((resonance_hz(18.0, 15.0) - 9.69).abs() < 0.01);
        assert!(resonance_hz(30.0, 25.0) < resonance_hz(10.0, 10.0));
    }

    #[test]
    fn highpass_peaks_at_resonance_and_falls_below_it() {
        let fs = 384_000.0;
        let f = filter(10.0, ARM_Q, fs);
        assert!((f.magnitude(10.0, fs) - ARM_Q).abs() < 0.01);
        assert!((f.magnitude(1000.0, fs) - 1.0).abs() < 0.001);
        assert!((f.magnitude(1.0, fs) - 0.01).abs() < 0.001, "{}", f.magnitude(1.0, fs));
    }
}
