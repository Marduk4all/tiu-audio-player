//! Schneidseite und Kanaltrennung: Mastering-Limiter, Bassmonoisierung, Begrenzung der Vertikalkomponente und
//! Übersprechen zwischen den Kanälen.
//!
//! Alle Stufen arbeiten auf beiden Kanälen zugleich (Stereo). Quellen und Annahmen:
//!
//! * **Dynamik** (phys.org: LP etwa 70 dB gegen über 90 dB bei der CD; Sound on Sound: eigener Vinyl-Master mit
//!   Limiter): ein Spitzenbegrenzer vor dem Schneiden. Schwelle einstellbar; ohne Vorausschau, deshalb mit sehr
//!   kurzer Einschwingzeit (0,2 ms), die Spitzen überschreiten kurz um wenige Prozent.
//! * **Bass mono**: Unter einer Grenzfrequenz wird die Differenz (L−R) abgeschwächt (Butterworth-Hochpass vierter
//!   Ordnung auf der Differenz). Vertikale Auslenkung ist bei tiefen Tönen die Schwäche der Rille; die Grenzfrequenz
//!   (Standard 150 Hz) ist eine Annahme.
//! * **Vertikalbegrenzung** (Frayne & Davis 1959, Bastiaans 1963: Der vertikale Schneidwinkel begrenzt den
//!   Aufzeichnungspegel): Die Differenz (L−R) ist die vertikale Auslenkung der Nadel. Hier wird ihre Auslenkung (das
//!   Zeitintegral der Geschwindigkeit) weich auf 30 µm begrenzt. Die Quellen nennen nur den Zusammenhang, nicht
//!   diese Zahl; sie ist eine Annahme.
//! * **Kanaltrennung** (phys.org: LP höchstens etwa 30 dB, CD über 90 dB): Je Kanal gelangt ein Anteil des anderen
//!   dazu, bei 1 kHz mit dem Wert der Spezifikation des Tonabnehmers, zu hohen Frequenzen hin größer (zweiter
//!   Hochpass bei 6 kHz; der Frequenzverlauf ist eine Annahme). Der Ausgang ist so normiert, dass ein
//!   Monosignal im Tiefen unverändert bleibt.

use std::f64::consts::PI;

use tube_dsp::filters::Biquad;

use crate::groove::REF_VELOCITY;

/// Einschwingzeit und Rückkehrzeit des Begrenzers in Sekunden.
const LIMIT_ATTACK_S: f64 = 0.0002;
const LIMIT_RELEASE_S: f64 = 0.15;
/// Obergrenze der vertikalen Auslenkung in m und Auslaufzeit des Integrators (Eckfrequenz 5 Hz).
const VERTICAL_MAX_M: f64 = 30e-6;
const VERTICAL_LEAK_HZ: f64 = 5.0;
/// Eckfrequenz und Güte des Hochpasses, der den Anstieg des Übersprechens zu hohen Frequenzen bildet.
const XTALK_CORNER_HZ: f64 = 6000.0;
const XTALK_Q: f64 = std::f64::consts::FRAC_1_SQRT_2;

/// Spitzenbegrenzer, beide Kanäle gekoppelt.
#[derive(Debug, Clone)]
pub struct Limiter {
    enabled: bool,
    threshold: f64,
    env: f64,
    gain: f64,
    release: f64,
    attack: f64,
}

impl Limiter {
    pub fn new(fs: f64) -> Self {
        Self { enabled: false, threshold: 1.0, env: 0.0, gain: 1.0, release: (-1.0 / (fs * LIMIT_RELEASE_S)).exp(), attack: 1.0 - (-1.0 / (fs * LIMIT_ATTACK_S)).exp() }
    }

    /// Schwelle in dBFS (kleiner oder gleich 0). `None` schaltet den Begrenzer aus.
    pub fn set(&mut self, threshold_db: Option<f64>) {
        self.enabled = threshold_db.is_some();
        self.threshold = threshold_db.map_or(1.0, |db| 10f64.powf(db.min(0.0) / 20.0));
    }

    #[inline]
    pub fn process(&mut self, l: f64, r: f64) -> (f64, f64) {
        if !self.enabled {
            return (l, r);
        }
        let peak = l.abs().max(r.abs());
        self.env = peak.max(self.env * self.release);
        let target = if self.env > self.threshold { self.threshold / self.env } else { 1.0 };
        // Absenken schnell (aber nicht schlagartig), zurück folgt die Hüllkurve, die langsam abklingt.
        if target < self.gain {
            self.gain += (target - self.gain) * self.attack;
        } else {
            self.gain = target;
        }
        (l * self.gain, r * self.gain)
    }

    pub fn reset(&mut self) {
        self.env = 0.0;
        self.gain = 1.0;
    }
}

/// Bassmonoisierung und Vertikalbegrenzung auf Summe und Differenz.
#[derive(Debug, Clone)]
pub struct CutStereo {
    fs: f64,
    bass_enabled: bool,
    corner: Option<f64>,
    hp: [Biquad; 2],
    vertical_enabled: bool,
    displacement: f64,
    leak: f64,
    /// Obergrenze der Auslenkung in Einheiten des Signals (Vollaussteuerung = 1 = REF_VELOCITY).
    max_disp: f64,
}

impl CutStereo {
    pub fn new(fs: f64) -> Self {
        Self {
            fs,
            bass_enabled: false,
            corner: Some(150.0),
            hp: [Biquad::highpass(fs, 150.0, 0.5412), Biquad::highpass(fs, 150.0, 1.3066)],
            vertical_enabled: false,
            displacement: 0.0,
            leak: 1.0 - 2.0 * PI * VERTICAL_LEAK_HZ / fs,
            max_disp: VERTICAL_MAX_M / REF_VELOCITY,
        }
    }

    /// Bassmono unterhalb von `bass_hz` (`None` = aus) und Vertikalbegrenzung an oder aus. Bei geänderter
    /// Eckfrequenz beginnen die Hochpässe leer (ein kleiner Sprung, nur bei lautem gegenphasigem Bass hörbar).
    pub fn set(&mut self, bass_hz: Option<f64>, vertical: bool) {
        self.bass_enabled = bass_hz.is_some();
        if let Some(f) = bass_hz {
            if self.corner != Some(f) {
                self.hp = [Biquad::highpass(self.fs, f, 0.5412), Biquad::highpass(self.fs, f, 1.3066)];
                self.corner = Some(f);
            }
        }
        self.vertical_enabled = vertical;
    }

    #[inline]
    pub fn process(&mut self, l: f64, r: f64) -> (f64, f64) {
        if !self.bass_enabled && !self.vertical_enabled {
            return (l, r);
        }
        let m = 0.5 * (l + r);
        let mut s = 0.5 * (l - r);
        if self.bass_enabled {
            let stage1 = self.hp[0].process(s);
            s = self.hp[1].process(stage1);
        }
        if self.vertical_enabled {
            self.displacement = self.displacement * self.leak + s / self.fs;
            let t = (self.displacement / self.max_disp).tanh();
            // Ableitung der begrenzten Auslenkung: Geschwindigkeit mal sech²
            s *= 1.0 - t * t;
        }
        (m + s, m - s)
    }

    pub fn reset(&mut self) {
        self.hp.iter_mut().for_each(Biquad::reset);
        self.displacement = 0.0;
    }
}

/// Übersprechen: je Zielkanal ein Anteil des anderen Kanals, bei tiefen Frequenzen `lo`, bei hohen `hi`.
#[derive(Debug, Clone)]
pub struct Crosstalk {
    lo: [f64; 2],
    hi: [f64; 2],
    hp: [Biquad; 2],
}

impl Crosstalk {
    pub fn new(fs: f64) -> Self {
        let hp = || Biquad::highpass(fs, XTALK_CORNER_HZ, XTALK_Q);
        Self { lo: [0.0; 2], hi: [0.0; 2], hp: [hp(), hp()] }
    }

    /// Anteile (Amplitudenfaktoren, 0 = kein Übersprechen) für Ziel Links und Ziel Rechts.
    pub fn set(&mut self, lo: [f64; 2], hi: [f64; 2]) {
        self.lo = lo;
        self.hi = hi;
    }

    #[inline]
    pub fn process(&mut self, l: f64, r: f64) -> (f64, f64) {
        if self.lo == [0.0; 2] && self.hi == [0.0; 2] {
            return (l, r);
        }
        let (hl, hr) = (self.hp[0].process(l), self.hp[1].process(r));
        let out_l = (l + self.lo[0] * r + (self.hi[0] - self.lo[0]) * hr) / (1.0 + self.lo[0]);
        let out_r = (r + self.lo[1] * l + (self.hi[1] - self.lo[1]) * hl) / (1.0 + self.lo[1]);
        (out_l, out_r)
    }

    pub fn reset(&mut self) {
        self.hp.iter_mut().for_each(Biquad::reset);
    }
}

/// Kanaltrennung in dB bei `f` (analytisch): Verhältnis des Direktanteils zum Übersprechanteil für das Ziel mit den
/// Amplitudenfaktoren `lo` und `hi`.
pub fn separation_db(lo: f64, hi: f64, f: f64) -> f64 {
    if lo <= 0.0 && hi <= 0.0 {
        return f64::INFINITY;
    }
    // Hochpass zweiter Ordnung: H = −x² / (1 − x² + j·x/Q) mit x = f / Eckfrequenz
    let x = f / XTALK_CORNER_HZ;
    let (den_re, den_im) = (1.0 - x * x, x / XTALK_Q);
    let norm = den_re * den_re + den_im * den_im;
    let (h_re, h_im) = (-x * x * den_re / norm, x * x * den_im / norm);
    let (re, im) = (lo + (hi - lo) * h_re, (hi - lo) * h_im);
    -20.0 * (re * re + im * im).sqrt().log10()
}

/// Amplitudenfaktor des Übersprechens aus einer Kanaltrennung in dB.
pub fn leak_from_db(separation_db: f64) -> f64 {
    10f64.powf(-separation_db / 20.0)
}

#[cfg(test)]
mod tests {
    use super::*;

    const FS: f64 = 384_000.0;

    fn sine(f: f64, amp: f64, i: usize) -> f64 {
        amp * (2.0 * PI * f * i as f64 / FS).sin()
    }

    /// Effektivwert über die zweite Hälfte (ganze Sekunde-Bruchteile genügen für Verhältnisse).
    fn rms(v: &[f64]) -> f64 {
        let half = &v[v.len() / 2..];
        (half.iter().map(|x| x * x).sum::<f64>() / half.len() as f64).sqrt()
    }

    fn db(x: f64) -> f64 {
        20.0 * x.log10()
    }

    #[test]
    fn limiter_passes_quiet_signals_untouched_and_holds_the_ceiling() {
        let mut lim = Limiter::new(FS);
        lim.set(Some(-6.0));
        for i in 0..20_000 {
            let x = sine(1000.0, 0.4, i);
            assert_eq!(lim.process(x, -x), (x, -x), "unter der Schwelle {i}");
        }
        lim.reset();
        let out: Vec<f64> = (0..100_000).map(|i| lim.process(sine(1000.0, 1.0, i), 0.0).0).collect();
        let late_peak = out[50_000..].iter().fold(0.0f64, |a, &b| a.max(b.abs()));
        let ceiling = 10f64.powf(-6.0 / 20.0);
        assert!(late_peak < ceiling * 1.03 && late_peak > ceiling * 0.9, "Spitze {late_peak}, Ziel {ceiling}");
        // Aus: unverändert
        lim.set(None);
        assert_eq!(lim.process(1.7, 0.2), (1.7, 0.2));
    }

    #[test]
    fn limiter_recovers_after_a_burst() {
        let mut lim = Limiter::new(FS);
        lim.set(Some(-12.0));
        for i in 0..20_000 {
            lim.process(sine(500.0, 1.0, i), 0.0);
        }
        let gain_after = |lim: &mut Limiter, n: usize| {
            for i in 0..n {
                lim.process(sine(500.0, 0.05, i), 0.0);
            }
            lim.process(0.05, 0.0).0 / 0.05
        };
        let early = gain_after(&mut lim.clone(), 1000);
        let late = gain_after(&mut lim, 384_000); // 1 s
        assert!(late > 0.99 && early < late, "früh {early}, spät {late}");
    }

    #[test]
    fn bass_mono_removes_low_antiphase_and_keeps_high_antiphase_and_mono() {
        let mut c = CutStereo::new(FS);
        c.set(Some(150.0), false);
        let diff = |c: &mut CutStereo, f: f64| {
            let (mut dl, mut sums): (Vec<f64>, Vec<f64>) = (Vec::new(), Vec::new());
            for i in 0..200_000 {
                let x = sine(f, 0.5, i);
                let (l, r) = c.process(x, -x);
                dl.push(l - r);
                sums.push(l + r);
            }
            (rms(&dl), rms(&sums))
        };
        let reference = rms(&(0..200_000).map(|i| 2.0 * sine(1000.0, 0.5, i)).collect::<Vec<_>>());
        let (low, low_sum) = diff(&mut c, 50.0);
        assert!(db(low / (reference * 1.0)) < -30.0, "50 Hz gegenphasig bleibt {} dB", db(low / reference));
        assert!(low_sum < 1e-9, "Summe bleibt null");
        c.reset();
        let (high, _) = diff(&mut c, 1000.0);
        assert!((db(high / reference)).abs() < 0.1, "1 kHz gegenphasig: {} dB", db(high / reference));
        // Monosignal: bitgleich, auch bei tiefen Frequenzen
        c.reset();
        for i in 0..5000 {
            let x = sine(40.0, 0.7, i);
            assert_eq!(c.process(x, x), (x, x));
        }
    }

    #[test]
    fn vertical_limit_bends_loud_low_antiphase_but_not_mono_or_quiet_content() {
        let mut c = CutStereo::new(FS);
        c.set(None, true);
        let run = |c: &mut CutStereo, f: f64, amp: f64, anti: bool| {
            c.reset();
            let out: Vec<f64> = (0..400_000).map(|i| {
                let x = sine(f, amp, i);
                let (l, r) = c.process(x, if anti { -x } else { x });
                l - r
            }).collect();
            rms(&out)
        };
        let input = |amp: f64| amp * 2.0 / 2f64.sqrt();
        // Gegenphasig, laut, tief: Auslenkung weit über 30 µm
        let loud = run(&mut c, 60.0, 0.5, true);
        assert!(loud < input(0.5) * 0.6, "laut {loud} gegen {}", input(0.5));
        // Leise: unverändert (innerhalb 1 %)
        let quiet = run(&mut c, 60.0, 0.003, true);
        assert!((quiet / input(0.003) - 1.0).abs() < 0.01, "leise {quiet}");
        // Gleichphasig: nie begrenzt
        let mono = run(&mut c, 60.0, 0.5, false);
        assert!(mono < 1e-12, "{mono}");
        // Hohe Töne gegenphasig: Auslenkung klein, unverändert
        let high = run(&mut c, 5000.0, 0.5, true);
        assert!((high / input(0.5) - 1.0).abs() < 0.01, "hoch {high}");
    }

    #[test]
    fn crosstalk_follows_the_separation_and_leaves_mono_alone() {
        let (sep_lo, sep_hi) = (30.0, 18.0);
        let mut x = Crosstalk::new(FS);
        x.set([leak_from_db(sep_lo); 2], [leak_from_db(sep_hi); 2]);
        let measured = |x: &mut Crosstalk, f: f64| {
            x.reset();
            let (mut a, mut b) = (Vec::new(), Vec::new());
            for i in 0..100_000 {
                let (l, r) = x.process(sine(f, 0.5, i), 0.0);
                a.push(l);
                b.push(r);
            }
            db(rms(&a) / rms(&b))
        };
        let m1 = measured(&mut x, 1000.0);
        let m10 = measured(&mut x, 10_000.0);
        assert!((m1 - sep_lo).abs() < 1.0, "1 kHz: {m1} dB");
        assert!((m10 - sep_hi).abs() < 2.0, "10 kHz: {m10} dB");
        assert!(m10 < m1 - 8.0, "zu hohen Tönen schlechter");
        // Analytische Formel stimmt mit der Messung
        for f in [200.0, 1000.0, 5000.0, 10_000.0] {
            let a = separation_db(leak_from_db(sep_lo), leak_from_db(sep_hi), f);
            assert!((measured(&mut x, f) - a).abs() < 1.0, "{f}: gemessen {} gegen {a}", measured(&mut x, f));
        }
        // Mono bei 1 kHz: Pegel bleibt (Normierung)
        x.reset();
        let out: Vec<f64> = (0..100_000).map(|i| { let s = sine(1000.0, 0.5, i); x.process(s, s).0 }).collect();
        let reference: Vec<f64> = (0..100_000).map(|i| sine(1000.0, 0.5, i)).collect();
        assert!(db(rms(&out) / rms(&reference)).abs() < 0.1, "{}", db(rms(&out) / rms(&reference)));
        // Aus: unverändert
        x.set([0.0; 2], [0.0; 2]);
        assert_eq!(x.process(0.3, -0.2), (0.3, -0.2));
        assert!(separation_db(0.0, 0.0, 1000.0).is_infinite());
    }
}
