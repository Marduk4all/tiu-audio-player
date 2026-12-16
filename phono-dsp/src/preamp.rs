//! Phonovorstufe aus Bauteilen mit der RIAA-Entzerrung als RC-Netzwerk: zwei Trioden (ECC83-ähnlich) oder zwei
//! Transistoren.
//!
//! * **Passiv:** Stufe 1 → Koppelkondensator → Entzerrnetzwerk (R1 längs, R2+C1 und C2 gegen Masse) → Stufe 2.
//! * **Gegenkopplung:** beide Stufen verstärken offen, das Netzwerk (R1‖C1 in Reihe mit R2‖C2) führt vom Ausgang
//!   auf die Kathode der ersten Stufe zurück. Die Schleife wird je Abtastwert implizit gelöst. Weil die endliche
//!   Verstärkung nicht beliebig stark gegenkoppeln kann und der nicht invertierende Aufbau oben nicht unter 1 fällt,
//!   weicht die Kurve im Tiefbass und bei den Höhen etwas ab, wie bei echten Geräten.
//!
//! * **Transistor:** zwei direkt gekoppelte Stufen an 24 V, Netzwerk vom Ausgang auf den Emitter der ersten. Die
//!   Kennlinien sind exponentiell; die hohe offene Verstärkung (etwa 80 dB) hält Klirr und Abweichung klein, die
//!   niedrige Betriebsspannung begrenzt den Ausgang aber schon bei etwa dem Zehnfachen der Vollaussteuerung.
//!
//! Die Eingangsspannung folgt aus der Vollaussteuerung der Rille (20 cm/s Spitze ≙ 20 mV, typisch für MM: 5 mV bei
//! 5 cm/s). MC-Tonabnehmer werden so gerechnet, als säße ein idealer Übertrager davor. Die Kathoden sind für den
//! Arbeitspunkt fest, Gitterströme und die Rückwirkung der zweiten Stufe auf das Netzwerk außer ihren
//! Eingangsgrößen (1 MΩ, Millerkapazität) sind nicht nachgebildet. Alle Bauteilwerte sind Annahmen.

use std::f64::consts::PI;

use tube_dsp::filters::OnePoleHighpass;
use tube_dsp::table::Table1D;
use tube_dsp::tolerance::Jitter;
use tube_dsp::tube::{KorenParams, Tube};

use crate::biquad::{Biquad, prewarp};
use crate::riaa::{REFERENCE_HZ, TAU};

/// Bauart der Phonovorstufe.
#[derive(Debug, Clone, Copy, PartialEq, Eq, Default)]
pub enum PhonoPreamp {
    /// Idealer Entzerrer (nur Toleranz der drei Zeitkonstanten).
    #[default]
    Ideal,
    /// Röhren, Entzerrung passiv zwischen den Stufen.
    TubePassive,
    /// Röhren, Entzerrung in der Gegenkopplung.
    TubeFeedback,
    /// Zwei Transistoren, Entzerrung in der Gegenkopplung.
    Transistor,
}

impl PhonoPreamp {
    pub const ALL: [PhonoPreamp; 4] = [PhonoPreamp::Ideal, PhonoPreamp::TubePassive, PhonoPreamp::TubeFeedback, PhonoPreamp::Transistor];

    /// Schlüssel in Einstellungen und Presets.
    pub const fn key(self) -> &'static str {
        match self {
            PhonoPreamp::Ideal => "ideal",
            PhonoPreamp::TubePassive => "passive",
            PhonoPreamp::TubeFeedback => "feedback",
            PhonoPreamp::Transistor => "transistor",
        }
    }

    pub fn from_key(key: &str) -> Option<Self> {
        Self::ALL.into_iter().find(|p| p.key() == key)
    }

    /// Eingangskapazität der ersten Stufe in pF (bei Röhren Gitter–Kathode plus Millerkapazität), 0 beim idealen Entzerrer.
    pub fn input_capacitance_pf(self) -> f64 {
        match self {
            PhonoPreamp::Ideal => 0.0,
            // Verstärkung der ersten Stufe etwa 60, Kathode überbrückt
            PhonoPreamp::TubePassive => CGK_PF + CGA_PF * 61.0,
            // Kathode mit 2,2 kΩ nicht überbrückt: Verstärkung etwa 27
            PhonoPreamp::TubeFeedback => CGK_PF + CGA_PF * 28.0,
            // Sperrschicht- und Millerkapazität eines Kleinsignaltransistors (Annahme)
            PhonoPreamp::Transistor => 20.0,
        }
    }

    /// Äquivalentes Eingangsrauschen (V effektiv in 20 kHz), 0 beim idealen Entzerrer.
    pub fn noise_v(self) -> f64 {
        match self {
            PhonoPreamp::Ideal => 0.0,
            PhonoPreamp::TubePassive | PhonoPreamp::TubeFeedback => 1.5e-6,
            PhonoPreamp::Transistor => 0.8e-6,
        }
    }
}

const CGK_PF: f64 = 1.6;
const CGA_PF: f64 = 1.7;
/// Spannung am Eingang bei Vollaussteuerung der Rille (V Spitze).
pub const FULL_SCALE_V: f64 = 0.02;

const SUPPLY: f64 = 250.0;
const PLATE_OHM: f64 = 100_000.0;
const BIAS: f64 = -1.5;
/// Gitterableitwiderstand der zweiten Stufe.
const GRID_LEAK: f64 = 1.0e6;

/// Passives Netzwerk (Normwerte): Längswiderstand (dazu kommt der Ausgangswiderstand der ersten Stufe).
const P_R1: f64 = 220_000.0;
const P_R2: f64 = 30_000.0;
const P_C1: f64 = 10.0e-9;
const P_C2: f64 = 3.6e-9;
/// Netzwerk in der Gegenkopplung (Normwerte) und Kathodenwiderstand.
const F_R1: f64 = 1.0e6;
const F_R2: f64 = 82_000.0;
const F_C1: f64 = 3.3e-9;
const F_C2: f64 = 910.0e-12;
const F_RK: f64 = 2_200.0;

/// Transistorstufe: Temperaturspannung, Ruheströme, Kollektorwiderstände, Stromverstärkung der zweiten Stufe.
const VT: f64 = 0.026;
const T_I1: f64 = 100e-6;
const T_I2: f64 = 1.0e-3;
const T_RC1: f64 = 100_000.0;
const T_RC2: f64 = 10_000.0;
const T_HFE: f64 = 300.0;
/// Größter Ausschlag des Ausgangs nach unten (Sättigung), V.
const T_SAT: f64 = 11.0;
/// Netzwerk in der Gegenkopplung (Normwerte) und Emitterwiderstand.
const T_R1: f64 = 180_000.0;
const T_R2: f64 = 15_000.0;
const T_C1: f64 = 18.0e-9;
const T_C2: f64 = 5.0e-9;
const T_RE: f64 = 390.0;

const R_SIGMA: f64 = 0.01;
const C_SIGMA: f64 = 0.03;
const MU_SIGMA: f64 = 0.04;
const KG_SIGMA: f64 = 0.08;

/// Bauteile eines Kanals.
#[derive(Debug, Clone, Copy, PartialEq)]
pub struct PreampParts {
    /// Faktoren auf Längswiderstand, Widerstand 2, Kondensator 1 und 2 des Entzerrnetzwerks.
    pub network: [f64; 4],
    /// Faktoren auf Verstärkungsfaktor und Kennlinienmaß kg1 der beiden Röhren.
    pub tubes: [(f64, f64); 2],
}

impl PreampParts {
    pub const NOMINAL: Self = Self { network: [1.0; 4], tubes: [(1.0, 1.0); 2] };

    /// Mit Bauteilstreuung. Zieht immer acht Zufallszahlen.
    pub fn jittered(j: &mut Jitter) -> Self {
        let network = [j.factor(R_SIGMA), j.factor(R_SIGMA), j.factor(C_SIGMA), j.factor(C_SIGMA)];
        let tubes = [(j.factor(MU_SIGMA), j.factor(KG_SIGMA)), (j.factor(MU_SIGMA), j.factor(KG_SIGMA))];
        Self { network, tubes }
    }
}

/// Eine Triodenstufe: Anodenspannung gegen den Arbeitspunkt als Tabelle über der Gitterspannung.
#[derive(Clone)]
struct Stage {
    table: Table1D,
    gain: f64,
    /// Ausgangswiderstand (ra parallel zum Anodenwiderstand).
    out_ohm: f64,
}

impl Stage {
    fn new(mu: f64, kg: f64) -> Self {
        let tube = KorenParams { mu: KorenParams::GENERIC_HIGH_MU.mu * mu, kg1: KorenParams::GENERIC_HIGH_MU.kg1 * kg, ..KorenParams::GENERIC_HIGH_MU };
        let solve = |ug: f64| {
            let (mut lo, mut hi) = (0.0, SUPPLY);
            for _ in 0..40 {
                let mid = 0.5 * (lo + hi);
                if tube.plate_current(mid, ug) - (SUPPLY - mid) / PLATE_OHM < 0.0 { lo = mid } else { hi = mid }
            }
            0.5 * (lo + hi)
        };
        let q = solve(BIAS);
        let table = Table1D::build(-2.5, 1.5, 512, |x| solve(BIAS + x) - q);
        let h = 0.01;
        let gain = (solve(BIAS + h) - solve(BIAS - h)) / (2.0 * h);
        let ra = 1.0 / ((tube.plate_current(q + 1.0, BIAS) - tube.plate_current(q - 1.0, BIAS)) / 2.0);
        Self { table, gain, out_ohm: ra * PLATE_OHM / (ra + PLATE_OHM) }
    }

    #[inline]
    fn process(&self, x: f64, distort: bool) -> f64 {
        if distort { self.table.lookup(x) } else { self.gain * x }
    }
}

/// Die beiden Transistorstufen mit exponentieller Kennlinie, zusammen nicht invertierend:
/// y = B·(1 − exp(−u/VT)), u = −A·(exp(e/VT) − 1) mit den Vorzeichen so zusammengezogen, dass u und e gleich laufen.
#[derive(Debug, Clone, Copy)]
struct Transistors {
    /// Spannungshub der ersten und der zweiten Stufe (Ruhestrom mal Lastwiderstand), V.
    a: f64,
    b: f64,
}

impl Transistors {
    /// `hfe` und `current` sind Faktoren auf Stromverstärkung und Ruheströme.
    fn new(hfe: (f64, f64), current: (f64, f64)) -> Self {
        let (i1, i2) = (T_I1 * current.0, T_I2 * current.1);
        // Die erste Stufe arbeitet auf ihren Widerstand parallel zum Eingang der zweiten
        let input = T_HFE * hfe.1 * VT / i2;
        let load = T_RC1 * input / (T_RC1 + input);
        Self { a: i1 * load * hfe.0.clamp(0.8, 1.2), b: i2 * T_RC2 }
    }

    fn gains(&self) -> [f64; 2] {
        [self.a / VT, self.b / VT]
    }

    /// Eingangsspannung, die den Ausgang `y` ergibt, und ihre Ableitung.
    fn input_for(&self, y: f64) -> (f64, f64) {
        let rest = 1.0 - y / self.b;
        let inner = 1.0 - VT / self.a * rest.ln();
        (VT * inner.ln(), VT * VT / (self.a * self.b * rest * inner))
    }
}

/// Ein Kanal der Vorstufe aus Bauteilen. Ein- und Ausgang in Vollaussteuerung der Strecke (1 kHz: Verstärkung 1 bei
/// Nennwerten).
pub struct TubePreamp {
    fs: f64,
    kind: PhonoPreamp,
    parts: PreampParts,
    stages: [Stage; 2],
    transistors: Transistors,
    /// Letzter Ausgang der Transistorschaltung (Startwert der nächsten Lösung), V.
    y: f64,
    /// Entzerrnetzwerk: passiv die Übertragung, in der Gegenkopplung der Rückführfaktor β.
    network: Biquad,
    coupling: [OnePoleHighpass; 2],
    distort: bool,
    /// Verstärkung und Ausgangswiderstand einer Nennröhre.
    nominal: (f64, f64),
    /// Verstärkung der Nennschaltung bei 1 kHz.
    norm: f64,
    /// Letzte Gitterspannung der Gegenkopplungsschleife (Startwert der nächsten Lösung).
    e: f64,
}

impl TubePreamp {
    pub fn new(fs: f64) -> Self {
        let stage = Stage::new(1.0, 1.0);
        let coupling = || OnePoleHighpass::new(fs, 1.5);
        let nominal = (stage.gain, stage.out_ohm);
        Self { fs, kind: PhonoPreamp::Ideal, parts: PreampParts::NOMINAL, stages: [stage.clone(), stage], transistors: Transistors::new((1.0, 1.0), (1.0, 1.0)), y: 0.0, network: Biquad::identity(), coupling: [coupling(), coupling()], distort: true, nominal, norm: 1.0, e: 0.0 }
    }

    /// Schaltung einstellen. Die Kennlinien werden nur neu berechnet, wenn sich die Röhren ändern.
    pub fn set(&mut self, kind: PhonoPreamp, parts: PreampParts, distort: bool) {
        if kind != self.kind {
            self.reset();
        }
        self.distort = distort;
        if kind == PhonoPreamp::Ideal {
            self.kind = kind;
            return;
        }
        if kind == PhonoPreamp::Transistor {
            // Dieselben Zufallszahlen wie bei den Röhren: Stromverstärkung streut stärker (Faktor 6)
            let hfe = |f: f64| (1.0 + 6.0 * (f - 1.0)).max(0.3);
            let t = parts.tubes;
            self.transistors = Transistors::new((hfe(t[0].0), hfe(t[1].0)), (t[0].1, t[1].1));
            let nominal = Transistors::new((1.0, 1.0), (1.0, 1.0));
            self.norm = magnitude_of(kind, &design(kind, PreampParts::NOMINAL.network, 0.0, self.fs), nominal.gains(), REFERENCE_HZ, self.fs);
            self.kind = kind;
            self.network.set_coeffs(&design(kind, parts.network, 0.0, self.fs));
            // Die Röhrenkennlinien bleiben, wie sie zuletzt gebaut wurden
            self.parts.network = parts.network;
            return;
        }
        for (i, stage) in self.stages.iter_mut().enumerate() {
            if parts.tubes[i] != self.parts.tubes[i] {
                *stage = Stage::new(parts.tubes[i].0, parts.tubes[i].1);
            }
        }
        self.parts = parts;
        let nominal = design(kind, PreampParts::NOMINAL.network, self.nominal.1, self.fs);
        self.norm = magnitude_of(kind, &nominal, [self.nominal.0; 2], REFERENCE_HZ, self.fs);
        self.kind = kind;
        self.network.set_coeffs(&design(kind, parts.network, self.stages[0].out_ohm, self.fs));
    }

    pub fn reset(&mut self) {
        self.network.reset();
        self.coupling.iter_mut().for_each(OnePoleHighpass::reset);
        self.e = 0.0;
        self.y = 0.0;
    }

    /// Betrag des Kleinsignal-Frequenzgangs bei `f` (bezogen auf die Nennschaltung bei 1 kHz).
    pub fn magnitude(&self, f: f64) -> f64 {
        let hp = f / (f * f + 1.5f64 * 1.5).sqrt();
        let (gains, hp) = match self.kind {
            // Transistor: nur ein Koppelkondensator am Ausgang
            PhonoPreamp::Transistor => (self.transistors.gains(), hp),
            _ => ([self.stages[0].gain, self.stages[1].gain], hp * hp),
        };
        magnitude_of(self.kind, &self.network, gains, f, self.fs) * hp / self.norm
    }

    #[inline]
    pub fn process(&mut self, x: f64) -> f64 {
        let v = x * FULL_SCALE_V;
        let d = self.distort;
        let y = match self.kind {
            PhonoPreamp::Ideal => return x,
            PhonoPreamp::TubePassive => {
                let a = self.coupling[0].process(self.stages[0].process(v, d));
                let b = self.network.process(a);
                self.coupling[1].process(self.stages[1].process(b, d))
            }
            PhonoPreamp::TubeFeedback => {
                // Schleife: e = v − β(y), y = V2(V1(e)). Ohne Verzögerung gelöst; die Gleichung steigt streng in e.
                let (b0, rest) = self.network.split();
                let open = self.stages[0].gain * self.stages[1].gain;
                let amp = |s: &[Stage; 2], e: f64| s[1].process(s[0].process(e, d), d);
                let mut e = self.e;
                // Zwei Schritte genügen: Start beim letzten Wert, die Steigung weicht nur um die Verzerrung ab
                for _ in 0..2 {
                    let h = e + b0 * amp(&self.stages, e) + rest - v;
                    e -= h / (1.0 + b0 * open);
                }
                self.e = e;
                let out = amp(&self.stages, e);
                self.network.process(out);
                self.coupling[1].process(out)
            }
            PhonoPreamp::Transistor => {
                let (b0, rest) = self.network.split();
                let t = self.transistors;
                let y = if d {
                    // Schleife nach dem Ausgang y gelöst: Eingang(y) + β(y) = v, streng steigend in y (Newton)
                    let (low, high) = (-T_SAT, t.b * (1.0 - 1e-9));
                    let mut y = self.y;
                    for _ in 0..4 {
                        let (e, slope) = t.input_for(y);
                        y = (y - (e + b0 * y + rest - v) / (slope + b0)).clamp(low, high);
                    }
                    y
                } else {
                    let [a1, a2] = t.gains();
                    let open = a1 * a2;
                    open * (v - rest) / (1.0 + b0 * open)
                };
                self.y = y;
                self.network.process(y);
                self.coupling[1].process(y)
            }
        };
        y / (self.norm * FULL_SCALE_V)
    }
}

/// Netzwerk als Filter: passiv die Spannungsübertragung, in der Gegenkopplung β = Rk/(Rk + Zf).
fn design(kind: PhonoPreamp, f: [f64; 4], out_ohm: f64, fs: f64) -> Biquad {
    let k = prewarp(1.0 / (2.0 * PI * TAU[2]), fs);
    match kind {
        PhonoPreamp::TubeFeedback | PhonoPreamp::Transistor => {
            let (base, rk) = if kind == PhonoPreamp::Transistor { ([T_R1, T_R2, T_C1, T_C2], T_RE) } else { ([F_R1, F_R2, F_C1, F_C2], F_RK) };
            let (r1, r2, c1, c2) = (base[0] * f[0], base[1] * f[1], base[2] * f[2], base[3] * f[3]);
            let (t1, t3) = (r1 * c1, r2 * c2);
            let d = [rk, rk * (t1 + t3), rk * t1 * t3];
            let den = [d[0] + r1 + r2, d[1] + r1 * t3 + r2 * t1, d[2]];
            Biquad::from_analog(d, den, k)
        }
        _ => {
            let series = out_ohm + P_R1 * f[0];
            let rt = series * GRID_LEAK / (series + GRID_LEAK);
            let gain = GRID_LEAK / (series + GRID_LEAK);
            // Die Millerkapazität der zweiten Röhre liegt parallel zu C2; im Aufbau ist sie dort abgezogen.
            let (r2, c1, c2) = (P_R2 * f[1], P_C1 * f[2], P_C2 * f[3]);
            Biquad::from_analog([gain, gain * r2 * c1, 0.0], [1.0, r2 * c1 + rt * (c1 + c2), rt * r2 * c1 * c2], k)
        }
    }
}

fn magnitude_of(kind: PhonoPreamp, network: &Biquad, gain: [f64; 2], f: f64, fs: f64) -> f64 {
    match kind {
        PhonoPreamp::Ideal => 1.0,
        PhonoPreamp::TubePassive => (gain[0] * gain[1]).abs() * network.magnitude(f, fs),
        PhonoPreamp::TubeFeedback | PhonoPreamp::Transistor => {
            let a = gain[0] * gain[1];
            let (re, im) = network.response(f, fs);
            a.abs() / ((1.0 + a * re).powi(2) + (a * im).powi(2)).sqrt()
        }
    }
}

#[cfg(test)]
mod tests {
    use super::*;
    use crate::riaa::ideal_playback_db;

    const FS: f64 = 384_000.0;
    const TUBE: [PhonoPreamp; 2] = [PhonoPreamp::TubePassive, PhonoPreamp::TubeFeedback];
    const BUILT: [PhonoPreamp; 3] = [PhonoPreamp::TubePassive, PhonoPreamp::TubeFeedback, PhonoPreamp::Transistor];

    fn nominal(kind: PhonoPreamp) -> TubePreamp {
        let mut p = TubePreamp::new(FS);
        p.set(kind, PreampParts::NOMINAL, true);
        p
    }

    /// Amplitude am Ausgang bei `f`, gemessen nach dem Einschwingen über ganze Perioden (Grundwelle und k-te).
    fn harmonic(p: &mut TubePreamp, f: f64, amp: f64, k: f64) -> f64 {
        let settle = (FS * 0.6) as usize;
        let n = (FS / f * (0.2 * f).round()) as usize;
        let (mut re, mut im) = (0.0, 0.0);
        for i in 0..settle + n {
            let t = 2.0 * PI * f * i as f64 / FS;
            let y = p.process(amp * t.sin());
            if i >= settle {
                re += y * (k * t).cos();
                im += y * (k * t).sin();
            }
        }
        2.0 * (re * re + im * im).sqrt() / n as f64
    }

    #[test]
    fn nominal_circuits_stay_close_to_the_riaa_curve() {
        for kind in BUILT {
            let p = nominal(kind);
            let mut worst = 0.0f64;
            for i in 0..100 {
                let f = 40.0 * (16_000.0f64 / 40.0).powf(i as f64 / 99.0);
                let e = 20.0 * p.magnitude(f).log10() - ideal_playback_db(f);
                worst = worst.max(e.abs());
                if i % 9 == 0 {
                    println!("{kind:?} {f:8.0} Hz {e:+.2} dB");
                }
            }
            assert!(worst < 2.0, "{kind:?}: {worst} dB");
            assert!(20.0 * p.magnitude(1000.0).log10().abs() < 0.05);
        }
    }

    #[test]
    fn measured_response_matches_the_computed_one() {
        for kind in BUILT {
            let mut p = nominal(kind);
            for f in [50.0, 1000.0, 10_000.0] {
                let amp = 0.02;
                let measured = harmonic(&mut p, f, amp, 1.0) / amp;
                p.reset();
                let d = 20.0 * (measured / p.magnitude(f)).log10();
                assert!(d.abs() < 0.2, "{kind:?} {f} Hz: {d} dB");
            }
        }
    }

    #[test]
    fn tubes_add_a_second_harmonic_and_feedback_reduces_it() {
        let mut h2 = [0.0; 2];
        for (i, kind) in TUBE.into_iter().enumerate() {
            let mut p = nominal(kind);
            let (h1, second) = (harmonic(&mut p, 1000.0, 0.25, 1.0), { p.reset(); harmonic(&mut p, 1000.0, 0.25, 2.0) });
            h2[i] = second / h1;
            println!("{kind:?}: k2 = {:.3} %", h2[i] * 100.0);
            let mut clean = nominal(kind);
            clean.set(kind, PreampParts::NOMINAL, false);
            let off = harmonic(&mut clean, 1000.0, 0.25, 2.0);
            assert!(off / h1 < 1e-5, "ohne Verzerrung: {}", off / h1);
        }
        assert!(h2[0] > 0.0005 && h2[0] < 0.05, "{h2:?}");
        assert!(h2[1] < h2[0] * 0.5, "{h2:?}");
    }

    #[test]
    fn large_clicks_stay_finite() {
        for kind in BUILT {
            let mut p = nominal(kind);
            for i in 0..40_000 {
                let x = if i % 5000 == 0 { 30.0 } else { 0.0 };
                let y = p.process(x);
                assert!(y.is_finite() && y.abs() < 2000.0, "{kind:?} {i}: {y}");
            }
        }
    }

    #[test]
    fn the_transistor_stage_distorts_little_and_clips_at_its_supply() {
        let mut p = nominal(PhonoPreamp::Transistor);
        let (h1, h2) = (harmonic(&mut p, 1000.0, 0.25, 1.0), { p.reset(); harmonic(&mut p, 1000.0, 0.25, 2.0) });
        println!("Transistor: k2 = {:.4} %", h2 / h1 * 100.0);
        assert!(h2 / h1 < 0.002, "{}", h2 / h1);
        // Weit über der Vollaussteuerung begrenzt der Ausgang (±10 V bei 1 V für Vollaussteuerung)
        let big = |p: &mut TubePreamp, amp: f64| { p.reset(); harmonic(p, 1000.0, amp, 1.0) / amp };
        let (small, large) = (big(&mut p, 1.0), big(&mut p, 40.0));
        println!("Transistor: Verstärkung bei 1x {small:.3}, bei 40x {large:.3}");
        assert!((small - 1.0).abs() < 0.05 && large < 0.6, "{small} {large}");
        let mut clean = nominal(PhonoPreamp::Transistor);
        clean.set(PhonoPreamp::Transistor, PreampParts::NOMINAL, false);
        assert!(harmonic(&mut clean, 1000.0, 1.0, 2.0) < 1e-5);
    }
}
