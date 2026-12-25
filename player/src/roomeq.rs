//! Manuelle Raumkorrektur: fünf Glockenfilter (Frequenz, Gain, Bandbreite), von Hand eingestellt, und rosa Rauschen
//! zum Suchen der Resonanzen. Die Filter sitzen hinter Lautstärke und Loudness, direkt vor dem Limiter.

use crate::loudness::{Coef, Shape, State};

pub const BANDS: usize = 5;
pub const FREQ_RANGE: (f32, f32) = (20.0, 20_000.0);
/// Stellbereich in dB: viel Absenkung für Resonanzen, die Anhebung zum Aufspüren.
pub const GAIN_RANGE: (f32, f32) = (-15.0, 20.0);
/// Bandbreite in Oktaven.
pub const BW_RANGE: (f32, f32) = (0.05, 3.0);
pub const DEFAULT_BW: f32 = 0.33;
/// Startfrequenzen der Bänder: im Bass, wo Raumresonanzen liegen.
pub const DEFAULT_FREQS: [f32; BANDS] = [40.0, 63.0, 100.0, 160.0, 250.0];

/// Effektivwert des rosa Rauschens (−20 dBFS, wie der Rauschgenerator von Reaper in der Grundeinstellung). Spitzen
/// durch eine starke Anhebung fängt der Limiter ab.
const NOISE_RMS: f32 = 0.1;

#[derive(Clone, Copy, Debug, PartialEq)]
pub struct Band {
    pub on: bool,
    pub freq_hz: f32,
    pub gain_db: f32,
    pub bw_oct: f32,
}

impl Band {
    /// Werte in den Stellbereich holen.
    pub fn clamped(self) -> Band {
        Band {
            on: self.on,
            freq_hz: self.freq_hz.clamp(FREQ_RANGE.0, FREQ_RANGE.1),
            gain_db: self.gain_db.clamp(GAIN_RANGE.0, GAIN_RANGE.1),
            bw_oct: self.bw_oct.clamp(BW_RANGE.0, BW_RANGE.1),
        }
    }
}

#[derive(Clone, Copy, Debug, PartialEq)]
pub struct Settings {
    pub on: bool,
    pub bands: [Band; BANDS],
}

impl Default for Settings {
    fn default() -> Self {
        Self { on: false, bands: DEFAULT_FREQS.map(|freq_hz| Band { on: true, freq_hz, gain_db: 0.0, bw_oct: DEFAULT_BW }) }
    }
}

/// Güte eines Glockenfilters mit der Bandbreite `bw` in Oktaven.
fn q_of(bw: f64) -> f64 {
    let p = 2f64.powf(bw);
    p.sqrt() / (p - 1.0)
}

fn coef(freq: f32, gain: f32, bw: f32, fs: f64) -> Coef {
    if gain.abs() < 1e-3 {
        return Coef::IDENTITY;
    }
    Coef::design(Shape::Peak, (freq as f64).min(0.45 * fs), q_of(bw as f64), gain as f64, fs)
}

/// Frequenzgang aller Bänder in dB bei `f` Hz, für die Anzeige. Der Hauptschalter zählt hier nicht.
pub fn curve_db(s: &Settings, f: f32, fs: f32) -> f32 {
    s.bands.iter().filter(|b| b.on).map(|b| coef(b.freq_hz, b.gain_db, b.bw_oct, fs as f64).magnitude_db(f as f64, fs as f64)).sum::<f64>() as f32
}

pub struct RoomEq {
    fs: f64,
    /// Nachgeführte Werte je Band (Frequenz, Gain, Bandbreite), damit beim Drehen nichts knackt.
    now: [(f32, f32, f32); BANDS],
    state: [[State; BANDS]; 2],
}

impl RoomEq {
    pub fn new(fs: u32) -> Self {
        Self { fs: fs as f64, now: DEFAULT_FREQS.map(|f| (f, 0.0, DEFAULT_BW)), state: [[State::default(); BANDS]; 2] }
    }

    pub fn reset(&mut self) {
        self.state = [[State::default(); BANDS]; 2];
    }

    /// Bearbeitet einen Block (verschachtelt links/rechts) an Ort und Stelle.
    pub fn process(&mut self, buf: &mut [f32], s: &Settings) {
        for (i, band) in s.bands.iter().enumerate() {
            let band = band.clamped();
            let target = if s.on && band.on { band.gain_db } else { 0.0 };
            let (mut freq, mut gain, mut bw) = self.now[i];
            // Ein Band ohne Wirkung springt an seine neue Stelle
            if gain == 0.0 {
                (freq, bw) = (band.freq_hz, band.bw_oct);
            }
            freq *= (band.freq_hz / freq).powf(0.35);
            bw += (band.bw_oct - bw) * 0.35;
            gain = if (target - gain).abs() > 0.01 { gain + (target - gain) * 0.35 } else { target };
            self.now[i] = (freq, gain, bw);
            if gain == 0.0 {
                self.state[0][i] = State::default();
                self.state[1][i] = State::default();
                continue;
            }
            let c = coef(freq, gain, bw, self.fs);
            for frame in buf.chunks_exact_mut(2) {
                for ch in 0..2 {
                    frame[ch] = self.state[ch][i].run(&c, frame[ch] as f64) as f32;
                }
            }
        }
    }
}

/// Rosa Rauschen (gleiche Energie je Oktave): weißes Rauschen durch die Filterkette nach Paul Kellet.
/// Links und rechts sind voneinander unabhängig. Gleiches Signal auf beiden Lautsprechern löscht sich am Hörplatz
/// stellenweise aus und verstärkt sich woanders, und diese Färbung verdeckt die Resonanzen des Raums.
pub struct PinkNoise {
    channels: [Channel; 2],
}

struct Channel {
    seed: u32,
    b: [f32; 7],
}

impl Default for PinkNoise {
    fn default() -> Self {
        Self { channels: [0x9E37_79B9, 0x6C07_8965].map(|seed| Channel { seed, b: [0.0; 7] }) }
    }
}

impl Channel {
    fn sample(&mut self) -> f32 {
        self.seed ^= self.seed << 13;
        self.seed ^= self.seed >> 17;
        self.seed ^= self.seed << 5;
        let w = (self.seed as f32 / u32::MAX as f32) * 2.0 - 1.0;
        let b = &mut self.b;
        b[0] = 0.99886 * b[0] + w * 0.055_517_9;
        b[1] = 0.99332 * b[1] + w * 0.075_075_9;
        b[2] = 0.96900 * b[2] + w * 0.153_852;
        b[3] = 0.86650 * b[3] + w * 0.310_485_6;
        b[4] = 0.55000 * b[4] + w * 0.532_952_2;
        b[5] = -0.7616 * b[5] - w * 0.016_898;
        let pink = b[0] + b[1] + b[2] + b[3] + b[4] + b[5] + b[6] + w * 0.5362;
        b[6] = w * 0.115_926;
        // Die Summe hat bei diesem Rauschen einen Effektivwert von etwa 1,7
        pink * (NOISE_RMS / 1.7)
    }
}

impl PinkNoise {
    pub fn fill(&mut self, stereo: &mut [f32]) {
        for frame in stereo.chunks_exact_mut(2) {
            for (x, channel) in frame.iter_mut().zip(&mut self.channels) {
                *x = channel.sample();
            }
        }
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    fn level_at(s: &Settings, hz: f32) -> f32 {
        let fs = 48_000u32;
        let mut eq = RoomEq::new(fs);
        let mut buf: Vec<f32> = (0..fs).flat_map(|i| { let x = (std::f32::consts::TAU * hz * i as f32 / fs as f32).sin() * 0.1; [x, x] }).collect();
        for block in buf.chunks_mut(960) {
            eq.process(block, s);
        }
        let tail = &buf[buf.len() / 2..];
        let rms = (tail.iter().map(|x| x * x).sum::<f32>() / tail.len() as f32).sqrt();
        20.0 * (rms / (0.1 / 2f32.sqrt())).log10()
    }

    #[test]
    fn a_band_cuts_at_its_frequency_and_leaves_distant_ones_alone() {
        let mut s = Settings { on: true, ..Settings::default() };
        s.bands[2] = Band { on: true, freq_hz: 100.0, gain_db: -9.0, bw_oct: 0.33 };
        assert!((level_at(&s, 100.0) + 9.0).abs() < 0.3);
        assert!(level_at(&s, 1000.0).abs() < 0.2);
        // Die Bandbreite stimmt: an den Rändern der Terz etwa die halbe Absenkung
        let edge = level_at(&s, 100.0 * 2f32.powf(0.33 / 2.0));
        assert!((edge + 4.5).abs() < 0.8, "{edge}");
        assert!((curve_db(&s, 100.0, 48_000.0) + 9.0).abs() < 0.1);
        s.bands[2].on = false;
        assert!(level_at(&s, 100.0).abs() < 0.05);
        s.bands[2].on = true;
        s.on = false;
        assert!(level_at(&s, 100.0).abs() < 0.05);
    }

    #[test]
    fn pink_noise_has_the_expected_level_and_falls_towards_the_treble() {
        let mut noise = PinkNoise::default();
        let mut buf = vec![0.0f32; 96_000 * 4];
        noise.fill(&mut buf);
        let rms = (buf.iter().map(|x| x * x).sum::<f32>() / buf.len() as f32).sqrt();
        assert!((rms / NOISE_RMS - 1.0).abs() < 0.25, "{rms}");
        assert!(buf.iter().all(|x| x.abs() < 0.5));
        // Links und rechts hängen nicht zusammen
        let both = buf.chunks_exact(2).map(|f| f[0] * f[1]).sum::<f32>() / (buf.len() / 2) as f32;
        assert!((both / (rms * rms)).abs() < 0.1, "{}", both / (rms * rms));
        // Benachbarte Werte hängen zusammen (bei weißem Rauschen wäre die Differenz größer als der Wert)
        let diff = buf.chunks_exact(2).map(|f| f[0]).collect::<Vec<_>>().windows(2).map(|w| (w[1] - w[0]).powi(2)).sum::<f32>() / (buf.len() / 2) as f32;
        assert!(diff.sqrt() < rms, "nicht rosa");
    }
}
