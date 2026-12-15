//! Störungen: Netzbrummen und Röhrenrauschen, additiv am Ausgang der Schaltung.
//!
//! Das Brummen besteht aus der Netzfrequenz und ihren Oberwellen, dominiert von der doppelten
//! Frequenz (Zweiweggleichrichter). Es ist auf beiden Kanälen gleich (gemeinsames Netzteil), der rechte
//! Kanal bekommt nur eine kleine Phasenverschiebung. Das Rauschen ist je Kanal unabhängig und
//! mischt weißes Rauschen (Schrotrauschen) mit rosa Rauschen (Funkelrauschen, 1/f).

use std::f64::consts::TAU;

/// Relative Stärke der Brummanteile: Grundwelle, 2., 3. und 4. Oberwelle (vor der Normierung).
const HUM_PARTIALS: [f64; 4] = [0.35, 1.0, 0.25, 0.30];

/// Weißes Rauschen (xorshift64*), gleichverteilt in (-1, 1), Effektivwert 1/√3.
#[derive(Debug, Clone)]
struct White(u64);

impl White {
    fn next(&mut self) -> f64 {
        self.0 ^= self.0 >> 12;
        self.0 ^= self.0 << 25;
        self.0 ^= self.0 >> 27;
        let v = self.0.wrapping_mul(0x2545_F491_4F6C_DD1D);
        ((v >> 11) as f64 / (1u64 << 52) as f64) - 1.0
    }
}

/// Rosa Rauschen nach Paul Kellet (ausreichend genau über das Hörband).
#[derive(Debug, Clone, Default)]
struct Pink {
    b: [f64; 3],
}

impl Pink {
    fn process(&mut self, w: f64) -> f64 {
        self.b[0] = 0.99765 * self.b[0] + w * 0.0990460;
        self.b[1] = 0.96300 * self.b[1] + w * 0.2965164;
        self.b[2] = 0.57000 * self.b[2] + w * 1.0526913;
        self.b[0] + self.b[1] + self.b[2] + w * 0.1848
    }
}

#[derive(Debug, Clone)]
struct ChannelNoise {
    white: White,
    pink: Pink,
}

/// Brumm- und Rauschquelle für zwei Kanäle.
#[derive(Debug, Clone)]
pub struct Interference {
    fs: f64,
    mains_hz: f64,
    phase: f64,
    hum_target: f64,
    hum_now: f64,
    noise_target: f64,
    noise_now: f64,
    /// Faktor auf den Rauschpegel (alte Röhren rauschen mehr); 1 = neu.
    noise_gain: f64,
    smooth: f64,
    channels: [ChannelNoise; 2],
    hum_norm: f64,
    pink_norm: f64,
}

/// dBFS (Effektivwert) → lineare Amplitude; `None` oder sehr leise = aus.
fn amp(db: Option<f64>) -> f64 {
    match db {
        Some(d) if d > -150.0 => 10f64.powf(d / 20.0),
        _ => 0.0,
    }
}

impl Interference {
    pub fn new(fs: f64) -> Self {
        let rms: f64 = (HUM_PARTIALS.iter().map(|a| a * a / 2.0).sum::<f64>()).sqrt();
        // Effektivwert des rosa Rauschens (empirisch aus dem Kellet-Filter) auf 1 normieren.
        let pink_norm = {
            let (mut w, mut p) = (White(0x1234_5678_9ABC_DEF1), Pink::default());
            let n = 200_000;
            let sum: f64 = (0..n).map(|_| p.process(w.next()).powi(2)).sum();
            (sum / n as f64).sqrt().max(1e-9)
        };
        Self {
            fs,
            mains_hz: 50.0,
            phase: 0.0,
            hum_target: 0.0,
            hum_now: 0.0,
            noise_target: 0.0,
            noise_now: 0.0,
            noise_gain: 1.0,
            smooth: 1.0 - (-1.0 / (fs * 0.02)).exp(),
            channels: [
                ChannelNoise { white: White(0x9E37_79B9_7F4A_7C15), pink: Pink::default() },
                ChannelNoise { white: White(0xD1B5_4A32_D192_ED03), pink: Pink::default() },
            ],
            hum_norm: 1.0 / rms,
            pink_norm: 1.0 / pink_norm,
        }
    }

    /// Brummpegel und Rauschpegel in dBFS (Effektivwert); `None` schaltet ab. `mains_hz` 50 oder 60.
    pub fn set(&mut self, hum_db: Option<f64>, noise_db: Option<f64>, mains_hz: f64) {
        self.hum_target = amp(hum_db);
        self.noise_target = amp(noise_db);
        self.mains_hz = mains_hz.clamp(40.0, 70.0);
    }

    /// Rauschfaktor für gealterte Röhren (1 = neu, 2 = doppelte Amplitude = +6 dB).
    pub fn set_noise_gain(&mut self, gain: f64) {
        self.noise_gain = gain.clamp(1.0, 4.0);
    }

    pub fn is_active(&self) -> bool {
        self.hum_target > 0.0 || self.noise_target > 0.0 || self.hum_now > 1e-9 || self.noise_now > 1e-9
    }

    /// Störung für ein Stereo-Sample; wird zum Signal addiert.
    pub fn next(&mut self) -> [f64; 2] {
        self.hum_now += (self.hum_target - self.hum_now) * self.smooth;
        self.noise_now += (self.noise_target * self.noise_gain - self.noise_now) * self.smooth;
        self.phase = (self.phase + TAU * self.mains_hz / self.fs) % TAU;
        let hum = |phase: f64| -> f64 {
            HUM_PARTIALS.iter().enumerate().map(|(k, a)| a * ((k as f64 + 1.0) * phase).sin()).sum::<f64>() * self.hum_norm
        };
        let hums = [hum(self.phase), hum(self.phase + 0.1)];
        let mut out = [0.0; 2];
        for (c, o) in out.iter_mut().enumerate() {
            let ch = &mut self.channels[c];
            let w = ch.white.next() * 3f64.sqrt();
            let pink = ch.pink.process(ch.white.next()) * self.pink_norm;
            // je zur Hälfte weißes und rosa Rauschen, Gesamteffektivwert 1
            let noise = (0.5f64).sqrt() * (w + pink);
            *o = self.hum_now * hums[c] + self.noise_now * noise;
        }
        out
    }

    pub fn reset(&mut self) {
        self.phase = 0.0;
        self.hum_now = self.hum_target;
        self.noise_now = self.noise_target * self.noise_gain;
        self.channels.iter_mut().for_each(|c| c.pink = Pink::default());
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    fn rms(v: &[f64]) -> f64 {
        (v.iter().map(|x| x * x).sum::<f64>() / v.len() as f64).sqrt()
    }

    fn run(i: &mut Interference, n: usize) -> (Vec<f64>, Vec<f64>) {
        (0..n).map(|_| i.next()).map(|[l, r]| (l, r)).unzip()
    }

    fn settled(hum: Option<f64>, noise: Option<f64>) -> Interference {
        let mut i = Interference::new(48_000.0);
        i.set(hum, noise, 50.0);
        i.reset();
        i
    }

    #[test]
    fn off_by_default_and_silent() {
        let mut i = Interference::new(48_000.0);
        assert!(!i.is_active());
        let (l, r) = run(&mut i, 1000);
        assert!(l.iter().chain(&r).all(|&v| v == 0.0));
    }

    #[test]
    fn hum_and_noise_levels_match_the_setting() {
        let mut i = settled(Some(-60.0), None);
        let (l, _) = run(&mut i, 96_000);
        let db = 20.0 * rms(&l).log10();
        assert!((db + 60.0).abs() < 0.3, "Brumm {db}");
        let mut i = settled(None, Some(-70.0));
        let (l, r) = run(&mut i, 192_000);
        for ch in [&l, &r] {
            let db = 20.0 * rms(ch).log10();
            assert!((db + 70.0).abs() < 0.5, "Rauschen {db}");
        }
    }

    #[test]
    fn hum_is_dominated_by_twice_the_mains_frequency_and_equal_on_both_channels() {
        use crate::analysis::{amplitude_spectrum, coherent_frequency};
        let fs = 48_000.0;
        let (bin100, f100) = coherent_frequency(100.0, fs, 65_536);
        let mut i = Interference::new(fs);
        // Netzfrequenz so wählen, dass 2·f ganz in das Raster fällt
        i.set(Some(-50.0), None, f100 / 2.0);
        i.reset();
        let (l, r) = run(&mut i, 65_536);
        let s = amplitude_spectrum(&l);
        let peak = (1..200).max_by(|&a, &b| s[a].total_cmp(&s[b])).unwrap();
        assert_eq!(peak, bin100, "stärkste Linie bei 100 Hz");
        // die Kanäle sind fast gleich (kleine Phasenverschiebung)
        let (rl, rr) = (rms(&l), rms(&r));
        assert!((rl - rr).abs() / rl < 0.02);
    }

    #[test]
    fn noise_is_independent_between_channels_and_reproducible() {
        let mut i = settled(None, Some(-60.0));
        let (l, r) = run(&mut i, 480_000);
        let dot: f64 = l.iter().zip(&r).map(|(a, b)| a * b).sum::<f64>() / (rms(&l) * rms(&r) * l.len() as f64);
        assert!(dot.abs() < 0.02, // rosa Rauschen hat wenige unabhängige Werte, daher längere Messung
             "Korrelation {dot}");
        let mut j = settled(None, Some(-60.0));
        let (l2, _) = run(&mut j, 480_000);
        assert_eq!(l, l2);
    }

    #[test]
    fn level_changes_are_smoothed() {
        let mut i = settled(None, Some(-90.0));
        i.set(None, Some(-40.0), 50.0);
        let first: Vec<f64> = (0..8).map(|_| i.next()[0].abs()).collect();
        assert!(first.iter().all(|&v| v < 10f64.powf(-40.0 / 20.0) * 0.2), "kein Sprung: {first:?}");
    }

    #[test]
    fn pink_noise_has_more_low_than_high_frequency_energy() {
        use crate::analysis::amplitude_spectrum;
        let mut i = settled(None, Some(-50.0));
        // nur Rauschen; Energie unter 1 kHz gegen Energie über 10 kHz je Hz
        let (l, _) = run(&mut i, 65_536);
        let s = amplitude_spectrum(&l);
        let band = |lo: f64, hi: f64| {
            let (a, b) = ((lo / 48_000.0 * 65_536.0) as usize, (hi / 48_000.0 * 65_536.0) as usize);
            s[a..b].iter().map(|v| v * v).sum::<f64>() / (b - a) as f64
        };
        assert!(band(100.0, 1000.0) > band(10_000.0, 20_000.0) * 2.0);
    }
}
