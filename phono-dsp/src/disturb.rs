//! Störungen einer Schallplatte: Rumpeln, Gleichlaufschwankungen, Knistern und Rillenrauschen.
//!
//! Alle vier sind Annahmen im Pegel, die Art folgt der Physik der Platte:
//!
//! * **Rumpeln** (Lager und Motor des Laufwerks): tieffrequentes Rauschen, hier ein Bandpass von 6 bis 40 Hz, zu
//!   etwa 30 % in beiden Kanälen gleich (waagerechte Bewegung), sonst unabhängig (senkrecht). Es wirkt in der
//!   Rille wie ein Signal, deshalb hebt die Entzerrung es um bis zu 19 dB an.
//! * **Gleichlauf** (Wow und Flutter): Geschwindigkeitsschwankung des Plattentellers. Wow ist die Schwankung
//!   mit der Drehzahl (33⅓ min⁻¹ = 0,556 Hz, dazu ein Anteil der doppelten Frequenz durch Exzentrizität),
//!   Flutter ein schnelleres, zufälliges Schwanken um 8 Hz. Die Geschwindigkeit ändert die Tonhöhe, das ist eine
//!   zeitveränderliche Verzögerung des Signals (kubisch interpoliert), bei beiden Kanälen gleich. Der Betrag ist
//!   die Spitzenabweichung der Geschwindigkeit in Prozent (übliche Plattenspieler 0,05 bis 0,2 %).
//! * **Knistern**: zufällige Impulse (Staub, Kratzer) mit gleichverteiltem Pegel in dB über 30 dB; sie
//!   entstehen vor der Entzerrung, die Höhen werden also gedämpft und ein weicher Schlag bleibt. Zufällig im
//!   linken, im rechten oder in beiden Kanälen.
//! * **Rillenrauschen**: weißes Rauschen, ebenfalls vor der Entzerrung (deshalb klingt es nach der Entzerrung
//!   dunkler); zu 30 % in beiden Kanälen gleich.
//!
//! * **Plattenschlag**: Die Platte liegt nie ganz eben. Die Nadel fährt die Wellen mit der Drehung ab (Grundwelle
//!   0,556 Hz, Oberwellen mit 1/k²), senkrecht, also gegenphasig in den Kanälen, zu 20 % waagerecht. Abgegeben
//!   wird die Geschwindigkeit; hörbar wird davon fast nur, was nahe der Tonarmresonanz liegt.
//!
//! Die Zufallsfolgen hängen am Startwert der Streuung („Würfeln“ ändert sie), Rumpeln und Rauschen bekommen je
//! Kanal eine kleine Streuung.

use std::f64::consts::PI;

use tube_dsp::filters::Biquad;

/// Bandbreite des Rumpelns.
const RUMBLE_HP_HZ: f64 = 6.0;
const RUMBLE_LP_HZ: f64 = 40.0;
/// Anteil der Leistung, der in beiden Kanälen gleich ist.
const COMMON_SHARE: f64 = 0.3;
/// Drehfrequenz des Tellers bei 33⅓ min⁻¹.
const WOW_HZ: f64 = 100.0 / 60.0 / 3.0;
/// Mittenfrequenz des Flutters.
const FLUTTER_HZ: f64 = 8.0;
/// Anteil der Flutter-Spitze an der Wow-Spitze (Standardabweichung der Geschwindigkeit).
const FLUTTER_SHARE: f64 = 0.35;
/// Anteil der doppelten Drehfrequenz (Exzentrizität).
const WOW_SECOND: f64 = 0.3;
/// Lauteste Spitze eines Knisterns (vor der Entzerrung, Vollaussteuerung = 1) und Bereich des Pegels in dB.
pub const CLICK_PEAK: f64 = 0.1;
const CLICK_RANGE_DB: f64 = 30.0;
/// Oberwellen des Plattenschlags (bis etwa 9 Hz), waagerechter Anteil und Spitzengeschwindigkeit bei Vollaussteuerung.
const WARP_HARMONICS: usize = 16;
const WARP_LATERAL: f64 = 0.2;
const FULL_SCALE_CM_S: f64 = 20.0;
/// Zeit, in der der Gleichlauf-Betrag auf einen neuen Wert läuft (verhindert Sprünge der Tonhöhe).
const DEPTH_SMOOTH_S: f64 = 0.04;

/// Kleiner, schneller Zufallsgenerator (xorshift64*), reproduzierbar aus dem Startwert.
#[derive(Debug, Clone)]
pub struct Rng(u64);

impl Rng {
    pub fn new(seed: u64) -> Self {
        let mut r = Self(seed ^ 0x9E37_79B9_7F4A_7C15);
        for _ in 0..4 {
            r.next_u64();
        }
        r
    }

    #[inline]
    pub fn next_u64(&mut self) -> u64 {
        let mut x = self.0.max(1);
        x ^= x >> 12;
        x ^= x << 25;
        x ^= x >> 27;
        self.0 = x;
        x.wrapping_mul(0x2545_F491_4F6C_DD1D)
    }

    /// Gleichverteilt in [0, 1).
    #[inline]
    pub fn uniform(&mut self) -> f64 {
        (self.next_u64() >> 11) as f64 / (1u64 << 53) as f64
    }

    /// Näherung einer Normalverteilung (Mittelwert 0, Standardabweichung 1): Summe von zwölf Gleichverteilten.
    #[inline]
    pub fn gauss(&mut self) -> f64 {
        (0..12).map(|_| self.uniform()).sum::<f64>() - 6.0
    }
}

/// Stärke und Phase der Oberwellen des Plattenschlags, aus dem Startwert (die Grundwelle hat die eingestellte Höhe).
fn warp_parts(seed: u64) -> [(f64, f64); WARP_HARMONICS] {
    let mut rng = Rng::new(seed ^ 0x55);
    std::array::from_fn(|i| {
        let amp = if i == 0 { 1.0 } else { 0.5 + rng.uniform() };
        (amp, 2.0 * PI * rng.uniform())
    })
}

/// Leistungsverstärkung (Summe der quadrierten Impulsantwort) einer Filterkette, damit weißes Rauschen mit
/// Standardabweichung 1 am Ausgang den Effektivwert 1 hat.
fn power_gain(fs: f64, chain: &[Biquad]) -> f64 {
    let mut stages: Vec<Biquad> = chain.to_vec();
    let n = (fs * 2.0) as usize;
    let mut sum = 0.0;
    for i in 0..n {
        let mut y = if i == 0 { 1.0 } else { 0.0 };
        for s in &mut stages {
            y = s.process(y);
        }
        sum += y * y;
    }
    sum.max(1e-30)
}

/// Rumpeln, Rillenrauschen und Knistern in der Grundrate. Jedes Bild liefert je Kanal einen Rumpelwert (vor der
/// Entzerrung addieren) und einen Impuls aus Rauschen und Knistern (einmal je Bild einspeisen).
#[derive(Debug, Clone)]
pub struct Disturbance {
    fs: f64,
    seed: u64,
    rng_ch: [Rng; 2],
    rng_common: Rng,
    rng_click: Rng,
    rumble_hp: [[Biquad; 2]; 3],
    rumble_lp: [[Biquad; 2]; 3],
    rumble_gain: f64,
    rumble: [f64; 2],
    noise: [f64; 2],
    click_p: f64,
    /// Höhe der Grundwelle des Plattenschlags in mm (0 = aus).
    warp_mm: f64,
    warp_phase: f64,
    /// Je Oberwelle: Faktor auf die Höhe und Anfangsphase.
    warp_parts: [(f64, f64); WARP_HARMONICS],
}

/// Ergebnis eines Bildes.
#[derive(Debug, Clone, Copy, Default)]
pub struct Frame {
    pub rumble: [f64; 2],
    pub impulse: [f64; 2],
    /// Plattenschlag: Geschwindigkeit (Vollaussteuerung = 1), wie das Rumpeln stetig.
    pub warp: [f64; 2],
}

impl Disturbance {
    pub fn new(fs: f64) -> Self {
        let hp = || [Biquad::highpass(fs, RUMBLE_HP_HZ, 0.7071), Biquad::highpass(fs, RUMBLE_HP_HZ, 0.7071)];
        let lp = || [Biquad::lowpass(fs, RUMBLE_LP_HZ, 0.7071), Biquad::lowpass(fs, RUMBLE_LP_HZ, 0.7071)];
        // Index 0 und 1: Kanäle, Index 2: gemeinsamer Anteil. Jede Kette = ein Hoch- und ein Tiefpass.
        let one = [hp()[0].clone(), hp()[1].clone(), lp()[0].clone(), lp()[1].clone()];
        Self {
            fs,
            seed: 0,
            rng_ch: [Rng::new(1), Rng::new(2)],
            rng_common: Rng::new(3),
            rng_click: Rng::new(4),
            rumble_hp: [hp(), hp(), hp()],
            rumble_lp: [lp(), lp(), lp()],
            rumble_gain: power_gain(fs, &one).sqrt(),
            rumble: [0.0; 2],
            noise: [0.0; 2],
            click_p: 0.0,
            warp_mm: 0.0,
            warp_phase: 0.0,
            warp_parts: warp_parts(0),
        }
    }

    /// Pegel einstellen: Rumpeln und Rauschen als Effektivwert je Kanal (0 = aus), Knistern als mittlere Zahl
    /// Impulse je Sekunde. Der Startwert ändert die Zufallsfolge nur, wenn er sich ändert.
    pub fn set(&mut self, rumble: [f64; 2], noise: [f64; 2], clicks_per_s: f64, seed: u64) {
        if seed != self.seed {
            self.seed = seed;
            self.rng_ch = [Rng::new(seed ^ 0x11), Rng::new(seed ^ 0x22)];
            self.rng_common = Rng::new(seed ^ 0x33);
            self.rng_click = Rng::new(seed ^ 0x44);
            self.warp_parts = warp_parts(seed);
        }
        self.rumble = rumble;
        self.noise = noise;
        self.click_p = (clicks_per_s / self.fs).clamp(0.0, 1.0);
    }

    /// Höhe des Plattenschlags in mm (Grundwelle, 0 = aus).
    pub fn set_warp(&mut self, mm: f64) {
        self.warp_mm = mm.max(0.0);
    }

    /// Senkrechte Geschwindigkeit der Nadel durch den Schlag im nächsten Bild (Vollaussteuerung = 1).
    fn warp_velocity(&mut self) -> f64 {
        self.warp_phase = (self.warp_phase + 2.0 * PI * WOW_HZ / self.fs) % (2.0 * PI);
        let mut v = 0.0;
        for (i, (amp, phase)) in self.warp_parts.iter().enumerate() {
            let k = (i + 1) as f64;
            // Höhe h/k², Geschwindigkeit also 2π·k·f·h/k²
            v += amp / k * (k * self.warp_phase + phase).cos();
        }
        v * 2.0 * PI * WOW_HZ * (self.warp_mm / 10.0) / FULL_SCALE_CM_S
    }

    fn rumble_noise(&mut self, which: usize, white: f64) -> f64 {
        let mut y = white;
        // Zwei Hochpässe und zwei Tiefpässe (vierte Ordnung je Seite)
        for s in self.rumble_hp[which].iter_mut() {
            y = s.process(y);
        }
        for s in self.rumble_lp[which].iter_mut() {
            y = s.process(y);
        }
        y / self.rumble_gain
    }

    pub fn reset(&mut self) {
        self.warp_phase = 0.0;
        for set in self.rumble_hp.iter_mut().chain(self.rumble_lp.iter_mut()) {
            set.iter_mut().for_each(Biquad::reset);
        }
    }

    pub fn next_frame(&mut self) -> Frame {
        let mut out = Frame::default();
        let any_rumble = self.rumble != [0.0; 2];
        let any_noise = self.noise != [0.0; 2];
        if self.warp_mm > 0.0 {
            let v = self.warp_velocity();
            // Senkrecht ist gegenphasig (L = +v, R = −v), der waagerechte Anteil gleichphasig
            out.warp = [(1.0 + WARP_LATERAL) * v, -(1.0 - WARP_LATERAL) * v];
        }
        if any_rumble {
            let white_common = self.rng_common.gauss();
            let common = self.rumble_noise(2, white_common);
            for c in 0..2 {
                let white = self.rng_ch[c].gauss();
                let own = self.rumble_noise(c, white);
                out.rumble[c] = self.rumble[c] * ((1.0 - COMMON_SHARE).sqrt() * own + COMMON_SHARE.sqrt() * common);
            }
        }
        if any_noise {
            let common = self.rng_common.gauss();
            for c in 0..2 {
                let own = self.rng_ch[c].gauss();
                out.impulse[c] += self.noise[c] * ((1.0 - COMMON_SHARE).sqrt() * own + COMMON_SHARE.sqrt() * common);
            }
        }
        if self.click_p > 0.0 && self.rng_click.uniform() < self.click_p {
            let level_db = -CLICK_RANGE_DB * self.rng_click.uniform();
            let a = CLICK_PEAK * 10f64.powf(level_db / 20.0) * if self.rng_click.uniform() < 0.5 { -1.0 } else { 1.0 };
            match (self.rng_click.uniform() * 5.0) as u32 {
                0 | 1 => out.impulse[0] += a,
                2 | 3 => out.impulse[1] += a,
                _ => {
                    let other = 0.3 + 0.7 * self.rng_click.uniform();
                    out.impulse[0] += a;
                    out.impulse[1] += a * other;
                }
            }
        }
        out
    }
}

/// Gleichlaufschwankung als zeitveränderliche Verzögerung beider Kanäle. Die Grundverzögerung `base()` ist immer
/// da, auch bei Betrag 0, damit das Ein- und Ausschalten keinen Sprung macht und der Bypass sie ausgleichen kann.
#[derive(Debug, Clone)]
pub struct Wow {
    fs: f64,
    buf: [Vec<f64>; 2],
    mask: usize,
    pos: usize,
    base: usize,
    target: f64,
    depth: f64,
    smooth: f64,
    phase: f64,
    rng: Rng,
    seed: u64,
    /// Bandpass um 8 Hz, dahinter ein Tiefpass, damit die Verzögerung glatt bleibt (sonst klingt es nach Rauschen).
    flutter_filter: [Biquad; 2],
    flutter_gain: f64,
}

impl Wow {
    pub fn new(fs: f64) -> Self {
        // 1,8 ms reichen für 0,3 % Spitze mit Exzentrizität und Flutter
        let base = (fs * 0.0018).ceil() as usize;
        let len = (base * 4).next_power_of_two().max(256);
        let filter = [Biquad::bandpass(fs, FLUTTER_HZ, 1.0), Biquad::lowpass(fs, 2.5 * FLUTTER_HZ, 0.7071)];
        Self {
            fs,
            buf: [vec![0.0; len], vec![0.0; len]],
            mask: len - 1,
            pos: 0,
            base,
            target: 0.0,
            depth: 0.0,
            smooth: 1.0 - (-1.0 / (DEPTH_SMOOTH_S * fs)).exp(),
            phase: 0.0,
            rng: Rng::new(7),
            seed: 0,
            flutter_gain: power_gain(fs, &filter).sqrt(),
            flutter_filter: filter,
        }
    }

    /// Feste Verzögerung in Abtastwerten der Grundrate.
    pub fn base(&self) -> usize {
        self.base
    }

    /// Spitzenabweichung der Geschwindigkeit in Prozent (0 = aus). Startwert: Anfangsphase und Flutter.
    pub fn set(&mut self, percent: f64, seed: u64) {
        self.target = (percent / 100.0).clamp(0.0, 0.01);
        if seed != self.seed {
            self.seed = seed;
            self.rng = Rng::new(seed ^ 0x55);
            self.phase = (seed % 1000) as f64 / 1000.0 * 2.0 * PI;
        }
    }

    pub fn reset(&mut self) {
        self.buf.iter_mut().for_each(|b| b.fill(0.0));
        self.flutter_filter.iter_mut().for_each(Biquad::reset);
        self.depth = 0.0;
    }

    #[inline]
    pub fn process(&mut self, l: f64, r: f64) -> (f64, f64) {
        self.buf[0][self.pos & self.mask] = l;
        self.buf[1][self.pos & self.mask] = r;
        self.depth += (self.target - self.depth) * self.smooth;
        let mut delay = self.base as f64;
        if self.depth > 1e-9 {
            self.phase += 2.0 * PI * WOW_HZ / self.fs;
            if self.phase > 2.0 * PI {
                self.phase -= 2.0 * PI;
            }
            // Verzögerung = Integral der Geschwindigkeitsabweichung: Spitze depth / (2π f) in Sekunden
            let wow = (self.phase.sin() + WOW_SECOND * (2.0 * self.phase + 0.7).sin()) / (1.0 + WOW_SECOND);
            let mut d = wow * self.depth * self.fs / (2.0 * PI * WOW_HZ);
            let white = self.rng.gauss();
            let stage = self.flutter_filter[0].process(white);
            let flutter = self.flutter_filter[1].process(stage) / self.flutter_gain;
            d += flutter * FLUTTER_SHARE * self.depth * self.fs / (2.0 * PI * FLUTTER_HZ);
            delay += d;
        } else {
            // Filterzustand ruhig halten
            let stage = self.flutter_filter[0].process(0.0);
            self.flutter_filter[1].process(stage);
        }
        let delay = delay.clamp(2.0, (self.base * 2) as f64 - 2.0);
        let i = delay.floor() as usize;
        let x = delay - i as f64;
        // Kubische Lagrange-Gewichte für die Stützstellen bei Verzögerung i-1, i, i+1, i+2, ausgewertet bei i+x
        // (x = 0 ergibt genau den Wert bei i).
        let w = [
            -x * (x - 1.0) * (x - 2.0) / 6.0,
            (x + 1.0) * (x - 1.0) * (x - 2.0) / 2.0,
            -(x + 1.0) * x * (x - 2.0) / 2.0,
            (x + 1.0) * x * (x - 1.0) / 6.0,
        ];
        let mut res = [0.0; 2];
        for (r, b) in res.iter_mut().zip(self.buf.iter()) {
            let get = |back: usize| b[self.pos.wrapping_sub(back) & self.mask];
            *r = w[0] * get(i - 1) + w[1] * get(i) + w[2] * get(i + 1) + w[3] * get(i + 2);
        }
        self.pos = self.pos.wrapping_add(1);
        (res[0], res[1])
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    const FS: f64 = 48_000.0;

    fn rms(v: &[f64]) -> f64 {
        (v.iter().map(|x| x * x).sum::<f64>() / v.len() as f64).sqrt()
    }

    fn db(x: f64) -> f64 {
        20.0 * x.log10()
    }

    #[test]
    fn the_random_generator_is_reproducible_and_roughly_uniform() {
        let mut a = Rng::new(42);
        let mut b = Rng::new(42);
        let mut c = Rng::new(43);
        let xs: Vec<f64> = (0..10_000).map(|_| a.uniform()).collect();
        assert!(xs.iter().zip((0..10_000).map(|_| b.uniform())).all(|(x, y)| *x == y));
        assert!(xs.iter().zip((0..10_000).map(|_| c.uniform())).any(|(x, y)| *x != y));
        let mean = xs.iter().sum::<f64>() / xs.len() as f64;
        assert!((mean - 0.5).abs() < 0.02 && xs.iter().all(|x| (0.0..1.0).contains(x)), "{mean}");
        let g: Vec<f64> = (0..20_000).map(|_| a.gauss()).collect();
        assert!((rms(&g) - 1.0).abs() < 0.05, "{}", rms(&g));
    }

    #[test]
    fn rumble_has_the_set_level_sits_at_low_frequencies_and_is_partly_common() {
        let mut d = Disturbance::new(FS);
        let level = 10f64.powf(-50.0 / 20.0);
        d.set([level; 2], [0.0; 2], 0.0, 5);
        let frames: Vec<Frame> = (0..FS as usize * 20).map(|_| d.next_frame()).collect();
        let l: Vec<f64> = frames.iter().map(|f| f.rumble[0]).collect();
        let r: Vec<f64> = frames.iter().map(|f| f.rumble[1]).collect();
        assert!((db(rms(&l)) + 50.0).abs() < 1.5, "Pegel {} dB", db(rms(&l)));
        // Tieffrequent: ein Hochpass bei 200 Hz lässt fast nichts übrig
        let mut hp = [Biquad::highpass(FS, 200.0, 0.7071), Biquad::highpass(FS, 200.0, 0.7071)];
        let high: Vec<f64> = l.iter().map(|&x| { let y = hp[0].process(x); hp[1].process(y) }).collect();
        assert!(db(rms(&high) / rms(&l)) < -30.0, "Anteil über 200 Hz {} dB", db(rms(&high) / rms(&l)));
        let corr = l.iter().zip(&r).map(|(a, b)| a * b).sum::<f64>() / (l.len() as f64 * rms(&l) * rms(&r));
        assert!((corr - COMMON_SHARE).abs() < 0.12, "Korrelation {corr}");
        // Aus: genau null
        d.set([0.0; 2], [0.0; 2], 0.0, 5);
        assert!((0..1000).all(|_| { let f = d.next_frame(); f.rumble == [0.0; 2] && f.impulse == [0.0; 2] }));
    }

    #[test]
    fn noise_has_the_set_level() {
        let mut d = Disturbance::new(FS);
        d.set([0.0; 2], [10f64.powf(-60.0 / 20.0); 2], 0.0, 9);
        let l: Vec<f64> = (0..FS as usize * 5).map(|_| d.next_frame().impulse[0]).collect();
        assert!((db(rms(&l)) + 60.0).abs() < 0.5, "{}", db(rms(&l)));
    }

    #[test]
    fn clicks_come_at_the_set_rate_with_a_wide_range_of_levels_and_never_above_the_peak() {
        let mut d = Disturbance::new(FS);
        d.set([0.0; 2], [0.0; 2], 4.0, 21);
        let n = FS as usize * 120;
        let mut amps = Vec::new();
        let mut both = 0;
        for _ in 0..n {
            let f = d.next_frame();
            if f.impulse != [0.0; 2] {
                amps.push(f.impulse[0].abs().max(f.impulse[1].abs()));
                if f.impulse[0] != 0.0 && f.impulse[1] != 0.0 {
                    both += 1;
                }
            }
        }
        let per_s = amps.len() as f64 / 120.0;
        assert!((per_s - 4.0).abs() < 0.8, "{per_s} je Sekunde");
        let max = amps.iter().cloned().fold(0.0, f64::max);
        let min = amps.iter().cloned().fold(1.0, f64::min);
        assert!(max <= CLICK_PEAK + 1e-12 && max > CLICK_PEAK * 0.7, "größter {max}");
        assert!(db(max / min) > 20.0, "Bereich {} dB", db(max / min));
        assert!(both > 0 && both < amps.len() / 2, "in beiden Kanälen: {both} von {}", amps.len());
        // Ein anderer Startwert gibt eine andere Folge
        let mut e = Disturbance::new(FS);
        e.set([0.0; 2], [0.0; 2], 4.0, 22);
        let first = |d: &mut Disturbance| (0..FS as usize * 20).position(|_| d.next_frame().impulse != [0.0; 2]);
        d.set([0.0; 2], [0.0; 2], 4.0, 21);
        let mut f1 = Disturbance::new(FS);
        f1.set([0.0; 2], [0.0; 2], 4.0, 21);
        assert_ne!(first(&mut f1), first(&mut e));
    }

    /// Verzögerung (Abtastwerte) über die Zeit: Eine langsame Rampe läuft durch, die Verschiebung ist ablesbar.
    fn measured_delay(percent: f64, seconds: f64) -> (Vec<f64>, usize) {
        let mut w = Wow::new(FS);
        w.set(percent, 3);
        let slope = 1e-4;
        let n = (FS * seconds) as usize;
        let mut delays = Vec::with_capacity(n);
        for i in 0..n {
            let x = slope * i as f64;
            let (y, _) = w.process(x, x);
            delays.push((x - y) / slope);
        }
        (delays, w.base())
    }

    #[test]
    fn without_wow_the_signal_is_exactly_the_base_delay() {
        let (delays, base) = measured_delay(0.0, 1.0);
        assert!(delays[2 * base..].iter().all(|d| (d - base as f64).abs() < 1e-6), "Abweichung {:?}", delays[2 * base..].iter().cloned().fold(0.0, |a: f64, d| a.max((d - base as f64).abs())));
    }

    #[test]
    fn wow_swings_the_delay_by_the_amount_the_speed_deviation_implies() {
        for percent in [0.05, 0.1, 0.2, 0.3] {
            let (delays, base) = measured_delay(percent, 8.0);
            let settled = &delays[(FS * 1.0) as usize..];
            let peak = settled.iter().map(|d| (d - base as f64).abs()).fold(0.0, f64::max);
            let expected = percent / 100.0 * FS / (2.0 * PI * WOW_HZ);
            // Spitze der Mischung aus Wow, Exzentrizität und Flutter: etwas unter bis etwas über dem Sollwert
            assert!(peak > expected * 0.6 && peak < expected * 1.25, "{percent} %: Spitze {peak}, erwartet {expected}");
            assert!(settled.iter().all(|d| *d > 2.0 && *d < base as f64 * 2.0), "innerhalb des Puffers");
        }
        // Die Geschwindigkeit (Ableitung der Verzögerung) bleibt in der Größenordnung des eingestellten Betrags
        let (delays, _) = measured_delay(0.1, 8.0);
        let settled = &delays[(FS * 1.0) as usize..];
        let max_speed = settled.windows(2).map(|w| (w[1] - w[0]).abs()).fold(0.0, f64::max);

        assert!(max_speed < 0.1 / 100.0 * 4.0, "Geschwindigkeitsabweichung {max_speed}");
    }

    #[test]
    fn switching_wow_on_does_not_jump() {
        let mut w = Wow::new(FS);
        let mut prev = 0.0;
        let mut max_jump: f64 = 0.0;
        for i in 0..FS as usize * 3 {
            if i == FS as usize { w.set(0.3, 1); }
            let x = 0.5 * (2.0 * PI * 200.0 * i as f64 / FS).sin();
            let (y, _) = w.process(x, x);
            max_jump = max_jump.max((y - prev).abs());
            prev = y;
        }
        // Eine Sinus mit 200 Hz und 0,5 hat höchstens diesen Schritt von Wert zu Wert (mit Reserve für die Tonhöhe)
        let natural = 0.5 * 2.0 * PI * 200.0 / FS;
        assert!(max_jump < natural * 1.3, "Sprung {max_jump}, natürlich {natural}");
    }
}
