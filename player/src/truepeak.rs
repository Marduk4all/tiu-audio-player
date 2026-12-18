//! True-Peak-Limiter am Ausgang des Players (Stereo, mit Vorausschau).
//!
//! Aus dem TIU Audio Leveler übernommen (derselbe Autor, MIT OR Apache-2.0) und auf Stereo mit
//! verschachtelten Abtastwerten und Verarbeitung im selben Puffer zugeschnitten.
//!
//! Gain-Pfad pro Abtastwert:
//! 1. `r[t]`: benötigter Gain für das Intervall `(t, t+1)` (8-fach interpolierte Zwischenwerte plus die beiden
//!    Stützwerte), `min(1, Grenze / Spitze)`.
//! 2. `m[t] = min(r[t ..= t+L])` (gleitendes Minimum über L+1 Werte).
//! 3. Freigabe: sofortiges Absenken, Erholung über einen Ein-Pol-Filter.
//! 4. `G[t]` = Mittelwert der letzten L Werte aus 3.
//!
//! Jeder gemittelte Wert enthält `r[t]` und `r[t+1]`, also gilt `G[t] <= min(r[t], r[t+1])`: der Gain erreicht den
//! Zielwert vor der Spitze. Das Signal wird um [`TruePeakLimiter::latency`] Abtastwerte verzögert (auch wenn der
//! Limiter ausgeschaltet ist, damit sich die Verzögerung beim Umschalten nicht ändert).

use std::collections::VecDeque;

use std::f64::consts::PI;

struct PeakOversampler {
    factor: usize,
    taps: usize,
    /// Koeffizienten je Phase, zeitlich umgekehrt (ältestes Sample zuerst).
    phases: Vec<Vec<f32>>,
    /// Doppelt geführter Verlauf, damit das Fenster zusammenhängend ist.
    hist: Vec<f32>,
    pos: usize,
    /// Obere Schranke max_p Σ|h_p|: |y| ≤ bound · max|x| im Fenster.
    bound: f32,
}

/// Modifizierte Besselfunktion 0. Ordnung (Reihenentwicklung) für das Kaiser-Fenster.
fn bessel_i0(x: f64) -> f64 {
    let mut sum = 1.0;
    let mut term = 1.0;
    let q = x * x / 4.0;
    for k in 1..50 {
        term *= q / (k * k) as f64;
        sum += term;
        if term < 1e-17 * sum {
            break;
        }
    }
    sum
}

impl PeakOversampler {
    /// `factor`: Oversampling-Faktor (z. B. 4), `taps`: Taps pro Phase.
    fn new(factor: usize, taps: usize) -> Self {
        assert!(factor >= 1 && taps >= 2);
        let n = factor * taps;
        let beta = 7.0;
        let center = (n as f64 - 1.0) / 2.0;
        let i0b = bessel_i0(beta);
        let mut h: Vec<f64> = (0..n)
            .map(|i| {
                let t = (i as f64 - center) / factor as f64;
                let sinc = if t.abs() < 1e-12 {
                    1.0
                } else {
                    (PI * t).sin() / (PI * t)
                };
                let r = (i as f64 - center) / (center + 0.5);
                let w = bessel_i0(beta * (1.0 - r * r).max(0.0).sqrt()) / i0b;
                sinc * w
            })
            .collect();
        // Gleichanteil jeder Phase ≈ 1: Gesamtsumme auf `factor` normieren.
        let sum: f64 = h.iter().sum();
        h.iter_mut().for_each(|v| *v *= factor as f64 / sum);

        let phases = (0..factor)
            .map(|p| {
                let mut c: Vec<f32> = (0..taps).map(|k| h[p + k * factor] as f32).collect();
                c.reverse();
                c
            })
            .collect::<Vec<Vec<f32>>>();
        // Kleiner Aufschlag deckt Rundungsfehler der f32-Summation ab.
        let bound = phases
            .iter()
            .map(|c| c.iter().map(|v| v.abs()).sum::<f32>())
            .fold(0f32, f32::max)
            * 1.0001;
        PeakOversampler {
            factor,
            taps,
            phases,
            hist: vec![0.0; 2 * taps],
            pos: 0,
            bound,
        }
    }

    /// Verzögerung (in Eingangssamples), ab der der zurückgegebene Spitzenwert
    /// das Intervall `(n - delay, n - delay + 1)` beschreibt.
    fn delay(&self) -> usize {
        self.taps / 2
    }

    fn factor(&self) -> usize {
        self.factor
    }

    fn reset(&mut self) {
        self.hist.iter_mut().for_each(|v| *v = 0.0);
        self.pos = 0;
    }

    /// Schiebt ein Sample ein und liefert max |y| über alle Phasen.
    #[inline]
    fn push_peak(&mut self, x: f32) -> f32 {
        self.push(x);
        self.current_peak()
    }

    /// Schiebt ein Sample ein und liefert max |y|, sofern dieser `threshold`
    /// überschreiten *kann*. Sonst wird ohne Interpolation ein Wert
    /// `<= threshold` geliefert. Für Vergleiche mit `threshold` ist das
    /// Ergebnis daher identisch mit [`push_peak`](Self::push_peak), aber
    /// deutlich schneller bei leisen Signalen.
    #[inline]
    fn push_peak_above(&mut self, x: f32, threshold: f32) -> f32 {
        self.push(x);
        let t = self.taps;
        let window = &self.hist[self.pos..self.pos + t];
        let max_abs = window.iter().fold(0f32, |m, v| m.max(v.abs()));
        if max_abs * self.bound <= threshold {
            return 0.0;
        }
        self.current_peak()
    }

    #[inline]
    fn push(&mut self, x: f32) {
        let t = self.taps;
        self.hist[self.pos] = x;
        self.hist[self.pos + t] = x;
        self.pos += 1;
        if self.pos == t {
            self.pos = 0;
        }
    }

    #[inline]
    fn current_peak(&self) -> f32 {
        let window = &self.hist[self.pos..self.pos + self.taps];
        let mut peak = 0f32;
        for c in &self.phases {
            peak = peak.max(dot(window, c).abs());
        }
        peak
    }
}

/// Skalarprodukt mit fester Summationsreihenfolge (8 Teilsummen) – schnell
/// und auf allen Plattformen bitidentisch.
#[inline]
fn dot(a: &[f32], b: &[f32]) -> f32 {
    let mut acc = [0f32; 8];
    let chunks = a.len() / 8;
    for i in 0..chunks {
        for l in 0..8 {
            acc[l] += a[i * 8 + l] * b[i * 8 + l];
        }
    }
    let mut s = ((acc[0] + acc[1]) + (acc[2] + acc[3])) + ((acc[4] + acc[5]) + (acc[6] + acc[7]));
    for i in chunks * 8..a.len() {
        s += a[i] * b[i];
    }
    s
}


/// Obergrenze der wahren Spitze in dBTP. Etwas unter 0, damit auch Wandler mit wenig Reserve nicht übersteuern.
pub const CEILING_DBTP: f64 = -0.5;
const LOOKAHEAD_MS: f64 = 5.0;
const RELEASE_MS: f64 = 100.0;
/// Grundwert der Freigabezeit in ms (für die Einstellung am Streifen).
pub const RELEASE_MS_DEFAULT: f32 = RELEASE_MS as f32;
const OVERSAMPLING: usize = 8;
const TAPS_PER_PHASE: usize = 16;
/// Interne Sicherheitsmarge unter der Grenze (Detektionsungenauigkeit, Rekonstruktion unter wechselndem Gain).
const SAFETY_DB: f64 = 0.1;
/// Ab dieser Absenkung in dB gilt der Limiter als „arbeitet hörbar“ (für die Warnlampe).
pub const WARN_REDUCTION_DB: f32 = 0.1;

pub struct TruePeakLimiter {
    os: [PeakOversampler; 2],
    ceiling: f32,
    rate: u32,
    look: usize,
    det_delay: usize,
    delay: [Vec<f32>; 2],
    dpos: usize,
    minq: VecDeque<(u64, f32)>,
    t: u64,
    rel_coeff: f64,
    rel_state: f64,
    avg: Vec<f64>,
    apos: usize,
    asum: f64,
}

impl TruePeakLimiter {
    pub fn new(sample_rate: u32) -> Self {
        let os = [PeakOversampler::new(OVERSAMPLING, TAPS_PER_PHASE), PeakOversampler::new(OVERSAMPLING, TAPS_PER_PHASE)];
        let det_delay = os[0].delay();
        let look = ((LOOKAHEAD_MS / 1000.0 * sample_rate as f64).round() as usize).max(1);
        let rel_coeff = (-1.0 / (RELEASE_MS / 1000.0 * sample_rate as f64)).exp();
        let len = det_delay + look + 1;
        Self {
            os,
            ceiling: 10f64.powf((CEILING_DBTP - SAFETY_DB) / 20.0) as f32,
            rate: sample_rate,
            look,
            det_delay,
            delay: [vec![0.0; len], vec![0.0; len]],
            dpos: 0,
            minq: VecDeque::with_capacity(look + 2),
            t: 0,
            rel_coeff,
            rel_state: 1.0,
            avg: vec![1.0; look],
            apos: 0,
            asum: look as f64,
        }
    }

    /// Grenze (dBTP, −6 bis 0) und Freigabezeit (ms, 10 bis 1000) einstellen; wirkt sofort, ohne Knacken im Signal.
    pub fn set_params(&mut self, ceiling_dbtp: f64, release_ms: f64) {
        let ceiling_dbtp = ceiling_dbtp.clamp(-6.0, 0.0);
        let release_ms = release_ms.clamp(10.0, 1000.0);
        self.ceiling = 10f64.powf((ceiling_dbtp - SAFETY_DB) / 20.0) as f32;
        self.rel_coeff = (-1.0 / (release_ms / 1000.0 * self.rate as f64)).exp();
    }

    /// Verzögerung in Abtastwerten (Frames).
    pub fn latency(&self) -> usize {
        self.det_delay + self.look
    }

    /// Zustand löschen (neuer Titel).
    pub fn reset(&mut self) {
        self.os.iter_mut().for_each(PeakOversampler::reset);
        self.delay.iter_mut().for_each(|d| d.iter_mut().for_each(|v| *v = 0.0));
        self.dpos = 0;
        self.minq.clear();
        self.t = 0;
        self.rel_state = 1.0;
        self.avg.iter_mut().for_each(|v| *v = 1.0);
        self.apos = 0;
        self.asum = self.look as f64;
    }

    /// Verarbeitet verschachtelte Stereo-Frames im selben Puffer (verzögert um [`latency`](Self::latency)).
    /// `active == false`: nur verzögern, Gain 1. Rückgabe: größte Absenkung in dB (positiv, 0 = keine).
    pub fn process(&mut self, io: &mut [f32], active: bool) -> f32 {
        let dlen = self.delay[0].len();
        let w = (self.look + 1) as u64;
        let mut min_gain = 1.0f64;
        for frame in io.chunks_exact_mut(2) {
            let mut peak = 0f32;
            if active {
                for c in 0..2 {
                    let x = frame[c];
                    self.delay[c][self.dpos] = x;
                    peak = peak.max(self.os[c].push_peak_above(x, self.ceiling));
                    let i_t = (self.dpos + dlen - self.det_delay) % dlen;
                    let i_t1 = (i_t + 1) % dlen;
                    peak = peak.max(self.delay[c][i_t].abs()).max(self.delay[c][i_t1].abs());
                }
            } else {
                for c in 0..2 {
                    self.delay[c][self.dpos] = frame[c];
                }
            }
            let r = if peak > self.ceiling { self.ceiling / peak } else { 1.0 };

            while let Some(&(_, v)) = self.minq.back() {
                if v >= r { self.minq.pop_back(); } else { break; }
            }
            self.minq.push_back((self.t, r));
            while let Some(&(i, _)) = self.minq.front() {
                if i + w <= self.t { self.minq.pop_front(); } else { break; }
            }
            self.t += 1;
            let m = self.minq.front().map_or(1.0, |&(_, v)| v) as f64;

            self.rel_state = if m < self.rel_state {
                m
            } else {
                let s = m + (self.rel_state - m) * self.rel_coeff;
                if m - s < 1e-9 { m } else { s }
            };

            self.asum += self.rel_state - self.avg[self.apos];
            self.avg[self.apos] = self.rel_state;
            self.apos = (self.apos + 1) % self.look;
            let g = (self.asum / self.look as f64).min(1.0);

            let out_idx = (self.dpos + 1) % dlen;
            for c in 0..2 {
                frame[c] = self.delay[c][out_idx] * g as f32;
            }
            self.dpos = out_idx;
            min_gain = min_gain.min(g);
        }
        if min_gain < 1.0 { (-20.0 * min_gain.log10()) as f32 } else { 0.0 }
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    fn tone(n: usize, amp: f32, f: f32) -> Vec<f32> {
        (0..n).flat_map(|i| { let x = amp * (i as f32 * 2.0 * std::f32::consts::PI * f / 48000.0).sin(); [x, x] }).collect()
    }

    #[test]
    fn a_lower_ceiling_keeps_the_true_peak_below_it() {
        let mut lim = TruePeakLimiter::new(48000);
        lim.set_params(-3.0, 50.0);
        let mut x = tone(48000, 1.0, 1000.0);
        lim.process(&mut x, true);
        let limit = 10f64.powf(-3.0 / 20.0);
        assert!(true_peak(&x) <= limit + 1e-3, "{} > {limit}", true_peak(&x));
        // Werte außerhalb des Bereichs werden begrenzt, nichts bricht
        lim.set_params(5.0, 0.0);
        lim.set_params(-60.0, 1.0e9);
    }

    /// Wahre Spitze der Ausgabe mit 16-facher Sinc-Interpolation (unabhängig vom Limiter).
    fn true_peak(x: &[f32]) -> f64 {
        let ch: Vec<f64> = x.iter().step_by(2).map(|&v| v as f64).collect();
        let mut peak = 0f64;
        for i in 64..ch.len() - 64 {
            for p in 0..16 {
                let t = p as f64 / 16.0;
                let mut s = 0.0;
                for k in -48i32..=48 {
                    let d = t - k as f64;
                    let sinc = if d.abs() < 1e-12 { 1.0 } else { (std::f64::consts::PI * d).sin() / (std::f64::consts::PI * d) };
                    let win = 0.5 + 0.5 * (std::f64::consts::PI * d / 49.0).cos();
                    s += ch[(i as i32 + k) as usize] * sinc * win;
                }
                peak = peak.max(s.abs());
            }
        }
        peak
    }

    #[test]
    fn quiet_material_passes_unchanged_after_the_delay() {
        let mut l = TruePeakLimiter::new(48000);
        let input = tone(9600, 0.5, 440.0);
        let mut out = input.clone();
        let red = l.process(&mut out, true);
        assert_eq!(red, 0.0);
        let lat = l.latency();
        assert_eq!(&out[2 * lat..2 * lat + 2000], &input[..2000]);
    }

    #[test]
    fn loud_material_stays_below_the_ceiling_even_between_samples() {
        let mut l = TruePeakLimiter::new(48000);
        // 11 kHz mit 1,6: die Zwischenwerte liegen deutlich über den Abtastwerten
        let mut out = tone(48000, 1.6, 11025.0);
        let red = l.process(&mut out, true);
        assert!(red > 3.0, "Absenkung {red} dB");
        let lat = l.latency();
        let ceiling = 10f64.powf(CEILING_DBTP / 20.0);
        let peak = true_peak(&out[2 * (lat + 2400)..]);
        assert!(peak <= ceiling + 1e-3, "wahre Spitze {peak} > {ceiling}");
    }

    #[test]
    fn switched_off_it_only_delays() {
        let mut l = TruePeakLimiter::new(48000);
        let input = tone(9600, 1.8, 440.0);
        let mut out = input.clone();
        assert_eq!(l.process(&mut out, false), 0.0);
        let lat = l.latency();
        assert_eq!(&out[2 * lat..2 * lat + 2000], &input[..2000]);
    }

    #[test]
    fn it_lets_go_again_after_a_peak() {
        let mut l = TruePeakLimiter::new(48000);
        let mut x = tone(4800, 0.3, 440.0);
        x.extend(tone(480, 2.0, 440.0));
        x.extend(tone(48000, 0.3, 440.0));
        let n = x.len();
        l.process(&mut x, true);
        let tail = &x[n - 4800..];
        let peak = tail.iter().fold(0f32, |a, v| a.max(v.abs()));
        assert!((peak - 0.3).abs() < 0.005, "nach 1 s noch bei {peak}");
    }
}
