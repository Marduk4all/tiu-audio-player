//! 4-faches Oversampling mit einem linearphasigen FIR (Kaiser-Fenster).
//!
//! Hoch- und Herunterrechnen nutzen dasselbe Filter. Die Gesamtverzögerung
//! beträgt genau [`LATENCY`] Abtastwerte der Grundrate.

use std::f64::consts::PI;

/// Standardfaktor. Der Faktor lässt sich beim Bau wählen (4 oder 8); die Verzögerung bleibt gleich.
pub const FACTOR: usize = 4;
/// Größter unterstützter Faktor (Größe der Puffer).
pub const MAX_FACTOR: usize = 8;
/// Verzögerung des Paares aus Hoch- und Herunterrechnen in Abtastwerten der Grundrate (unabhängig vom Faktor).
pub const LATENCY: usize = 48;

fn bessel_i0(x: f64) -> f64 {
    let mut sum = 1.0;
    let mut term = 1.0;
    let q = x * x / 4.0;
    for k in 1..60 {
        term *= q / (k * k) as f64;
        sum += term;
        if term < 1e-18 * sum {
            break;
        }
    }
    sum
}

/// Länge des Filters bei `factor`-facher Rate (Vielfaches des Faktors) und Mitte.
fn taps(factor: usize) -> (usize, usize) {
    (49 * factor, LATENCY * factor / 2)
}

/// Tiefpass mit Grenzfrequenz bei der halben Grundrate, Summe der Koeffizienten = 1.
fn prototype(factor: usize) -> Vec<f64> {
    let (n_taps, center) = taps(factor);
    let beta = 8.0;
    let fc = 0.5 / factor as f64; // Anteil der erhöhten Rate
    let mut h = vec![0.0; n_taps];
    let i0b = bessel_i0(beta);
    for (n, v) in h.iter_mut().enumerate() {
        let m = n as f64 - center as f64;
        let sinc = if m == 0.0 { 2.0 * fc } else { (2.0 * PI * fc * m).sin() / (PI * m) };
        // Fenster über den Bereich -center..center (Taps ab center+1 liegen außerhalb: Null)
        let r = m / center as f64;
        let w = if r.abs() <= 1.0 { bessel_i0(beta * (1.0 - r * r).sqrt()) / i0b } else { 0.0 };
        *v = sinc * w;
    }
    let sum: f64 = h.iter().sum();
    h.iter_mut().for_each(|v| *v /= sum);
    h
}

#[derive(Debug, Clone)]
pub struct Oversampler {
    factor: usize,
    h: Vec<f64>,
    /// Letzte Eingabewerte, neuester vorn.
    up_hist: Vec<f64>,
    /// Letzte Werte bei erhöhter Rate, neuester hinten.
    down_hist: Vec<f64>,
}

impl Default for Oversampler {
    fn default() -> Self {
        Self::new()
    }
}

impl Oversampler {
    pub fn new() -> Self {
        Self::with_factor(FACTOR)
    }

    /// `factor` ist 4 oder 8.
    pub fn with_factor(factor: usize) -> Self {
        assert!(factor == 4 || factor == 8, "Faktor 4 oder 8");
        let (n_taps, _) = taps(factor);
        Self { factor, h: prototype(factor), up_hist: vec![0.0; n_taps / factor], down_hist: vec![0.0; n_taps + factor - 1] }
    }

    pub fn factor(&self) -> usize {
        self.factor
    }

    pub fn reset(&mut self) {
        self.up_hist.iter_mut().for_each(|v| *v = 0.0);
        self.down_hist.iter_mut().for_each(|v| *v = 0.0);
    }

    /// Ein Eingangswert wird zu `factor` Werten bei erhöhter Rate (die ersten `factor` Einträge sind belegt).
    pub fn upsample(&mut self, x: f64) -> [f64; MAX_FACTOR] {
        let per_phase = self.up_hist.len();
        self.up_hist.copy_within(0..per_phase - 1, 1);
        self.up_hist[0] = x;
        let mut out = [0.0; MAX_FACTOR];
        for (k, o) in out.iter_mut().take(self.factor).enumerate() {
            let mut acc = 0.0;
            for m in 0..per_phase {
                acc += self.h[self.factor * m + k] * self.up_hist[m];
            }
            *o = acc * self.factor as f64;
        }
        out
    }

    /// `factor` Werte bei erhöhter Rate werden zu einem Ausgangswert.
    pub fn downsample(&mut self, v: [f64; MAX_FACTOR]) -> f64 {
        let f = self.factor;
        let len = self.down_hist.len();
        self.down_hist.copy_within(f.., 0);
        self.down_hist[len - f..].copy_from_slice(&v[..f]);
        // Ausgabe zum Zeitpunkt des ersten der neuen Werte (Phase 0).
        let newest = len - f;
        let mut acc = 0.0;
        for (j, hj) in self.h.iter().enumerate() {
            acc += hj * self.down_hist[newest - j];
        }
        acc
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn dc_passes_with_unity_gain() {
        let mut os = Oversampler::new();
        let mut last = 0.0;
        for _ in 0..400 {
            let up = os.upsample(1.0);
            last = os.downsample(up);
        }
        assert!((last - 1.0).abs() < 1e-6, "{last}");
    }

    #[test]
    fn impulse_comes_back_after_exactly_the_stated_latency() {
        let mut os = Oversampler::new();
        let mut out = Vec::new();
        for n in 0..200 {
            let x = if n == 0 { 1.0 } else { 0.0 };
            let up = os.upsample(x);
            out.push(os.downsample(up));
        }
        let peak = out.iter().enumerate().max_by(|a, b| a.1.abs().total_cmp(&b.1.abs())).unwrap().0;
        assert_eq!(peak, LATENCY);
        assert!(out[LATENCY] > 0.5, "{}", out[LATENCY]);
    }

    /// Pegel einer Frequenz in einem Signal (einzelne DFT-Zeile), als Amplitude.
    fn tone_level(x: &[f64], f: f64, fs: f64) -> f64 {
        let (mut re, mut im) = (0.0, 0.0);
        for (n, v) in x.iter().enumerate() {
            let w = 2.0 * PI * f * n as f64 / fs;
            re += v * w.cos();
            im += v * w.sin();
        }
        2.0 * (re * re + im * im).sqrt() / x.len() as f64
    }

    #[test]
    fn passband_is_flat_and_images_are_suppressed() {
        // 15 kHz bei 48 kHz: Verstärkung nahe 1; das Spiegelbild bei 33 kHz ist stark gedämpft.
        let fs = 48000.0;
        let f = 15000.0;
        let mut os = Oversampler::new();
        let mut up_signal = Vec::new();
        let mut back = Vec::new();
        for n in 0..6000 {
            let up = os.upsample((2.0 * PI * f * n as f64 / fs).sin());
            if n >= 1000 {
                up_signal.extend_from_slice(&up[..4]);
            }
            let y = os.downsample(up);
            if n >= 1000 {
                back.push(y);
            }
        }
        let wanted = tone_level(&up_signal, f, fs * 4.0);
        let image = tone_level(&up_signal, fs - f, fs * 4.0);
        assert!((wanted - 1.0).abs() < 0.01, "Nutzsignal {wanted}");
        assert!(20.0 * (image / wanted).log10() < -70.0, "Bild {} dB", 20.0 * (image / wanted).log10());
        let round_trip = tone_level(&back, f, fs);
        assert!((round_trip - 1.0).abs() < 0.01, "Hin und zurück {round_trip}");
    }

    #[test]
    fn eightfold_has_the_same_latency_unity_gain_and_flat_passband() {
        let mut os = Oversampler::with_factor(8);
        let mut out = Vec::new();
        for n in 0..200 {
            let up = os.upsample(if n == 0 { 1.0 } else { 0.0 });
            out.push(os.downsample(up));
        }
        let peak = out.iter().enumerate().max_by(|a, b| a.1.abs().total_cmp(&b.1.abs())).unwrap().0;
        assert_eq!(peak, LATENCY);
        let (fs, f) = (48000.0, 15000.0);
        let mut os = Oversampler::with_factor(8);
        let (mut up_signal, mut back) = (Vec::new(), Vec::new());
        for n in 0..6000 {
            let up = os.upsample((2.0 * PI * f * n as f64 / fs).sin());
            if n >= 1000 {
                up_signal.extend_from_slice(&up[..8]);
            }
            let y = os.downsample(up);
            if n >= 1000 {
                back.push(y);
            }
        }
        let wanted = tone_level(&up_signal, f, fs * 8.0);
        let image = tone_level(&up_signal, fs - f, fs * 8.0);
        assert!((wanted - 1.0).abs() < 0.01, "Nutzsignal {wanted}");
        assert!(20.0 * (image / wanted).log10() < -70.0, "Bild {} dB", 20.0 * (image / wanted).log10());
        assert!((tone_level(&back, f, fs) - 1.0).abs() < 0.01);
    }
}
