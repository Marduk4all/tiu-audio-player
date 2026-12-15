//! Rille und Abtastung: Abtastverzerrung der Nadel und Klirr des Tonabnehmers.
//!
//! Das Signal nach der Schneidkennlinie gilt als Rillengeschwindigkeit (die Schneidkennlinie ist über weite
//! Bereiche eine Kennlinie konstanter Geschwindigkeit). Bei 0 dBFS und 1 kHz ist die Spitzengeschwindigkeit
//! [`REF_VELOCITY`] (Annahme: 20 cm/s, ein üblicher Spitzenwert einer Schallplatte); −12 dBFS entsprechen den
//! 5 cm/s des Bezugspegels der Messungen.
//!
//! **Abtastverzerrung** (Jovanovic 2023: größte Verzerrungsquelle): Die Nadel ist kein Punkt, sondern eine
//! Rundung mit dem Radius `r`. Ihre Mitte folgt der Parallelkurve der Rille. Für eine Rille mit der Steigung
//! `z'` (= Rillengeschwindigkeit `v` durch Bahngeschwindigkeit `v_x`) gilt in zweiter Näherung
//! `y = z + (r/2)·z'²`. Der Tonabnehmer liefert die Geschwindigkeit, also die Ableitung:
//!
//! `u = v + d/dt [ r·v² / (2·v_x²) ]`
//!
//! Das ergibt für einen Sinus mit Spitzengeschwindigkeit `V` und Kreisfrequenz `ω` die zweite Oberwelle
//! `HD2 = r·V·ω / (2·v_x²)`: sie wächst mit Frequenz und Pegel und fällt mit dem Quadrat der Bahngeschwindigkeit,
//! also zur Plattenmitte hin (Bahngeschwindigkeit außen etwa 51 cm/s, innen 21 cm/s bei 33⅓ Umdrehungen). Die
//! Näherung gilt für kleine Verzerrung; der Zusatz wird weich auf 30 % der Vollaussteuerung begrenzt. Das Springen
//! der Nadel aus der Rille (Fehlspuren) ist nicht nachgebildet.
//!
//! **Klirr des Tonabnehmers**: Hi-Fi World misst etwa 1 % Klirr bei normalem Pegel, vor allem zweite Oberwelle
//! (davon macht hier die Abtastverzerrung schon einen Teil aus); Stereophile fand bei einem Tonabnehmer ab etwa
//! 10 cm/s zunehmend ungeradzahlige Oberwellen. Das Modell: `u = v + c₂·v² + c₃·v·e(v)²`, mit dem Bezugspegel
//! 5 cm/s. Der gerade Anteil ist gleichstromfrei gemacht (Hochpass bei 10 Hz), der ungerade setzt erst oberhalb
//! einer Schwelle ein.

use std::f64::consts::PI;
use std::sync::OnceLock;

use serde::Deserialize;
use tube_dsp::filters::OnePoleHighpass;

/// Spitzengeschwindigkeit der Rille bei 0 dBFS und 1 kHz in m/s (Annahme).
pub const REF_VELOCITY: f64 = 0.20;
/// Bezugsgeschwindigkeit der Klirrangaben in m/s (5 cm/s, bei −12 dBFS).
pub const CART_REF_VELOCITY: f64 = 0.05;
/// Äußerster und innerster Rillenradius einer 30-cm-Platte in mm.
pub const OUTER_RADIUS_MM: f64 = 146.0;
pub const INNER_RADIUS_MM: f64 = 60.0;
/// Umdrehungen je Sekunde bei 33⅓ min⁻¹.
const REV_PER_S: f64 = 100.0 / 3.0 / 60.0;
/// Größe, bis zu der die Abtastverzerrung als Anteil der Vollaussteuerung wachsen darf.
const TRACING_LIMIT: f64 = 0.3;

/// Rillenradius in mm bei Plattenposition `pos` (0 = außen, 1 = innen).
pub fn groove_radius_mm(pos: f64) -> f64 {
    OUTER_RADIUS_MM + pos.clamp(0.0, 1.0) * (INNER_RADIUS_MM - OUTER_RADIUS_MM)
}

/// Bahngeschwindigkeit der Rille unter der Nadel in m/s.
pub fn groove_speed(pos: f64) -> f64 {
    2.0 * PI * groove_radius_mm(pos) * 1e-3 * REV_PER_S
}

/// Eine Nadelform aus dem Katalog.
#[derive(Debug, Clone, Deserialize)]
pub struct StylusSpec {
    pub name: String,
    pub description: String,
    /// Radius in Laufrichtung der Rille in µm.
    pub radius_um: f64,
}

const STYLI: [&str; 3] = [
    include_str!("../presets/stylus/spherical.toml"),
    include_str!("../presets/stylus/elliptical.toml"),
    include_str!("../presets/stylus/line_contact.toml"),
];

/// Mitgelieferte Nadelformen (sphärisch, elliptisch, Linienkontakt).
pub fn styli() -> &'static [StylusSpec] {
    static LIST: OnceLock<Vec<StylusSpec>> = OnceLock::new();
    LIST.get_or_init(|| STYLI.iter().map(|t| toml::from_str(t).expect("Nadel-Preset lesbar")).collect())
}

/// Zweite Oberwelle der Abtastverzerrung (Anteil, 0,01 = 1 %) für einen Sinus mit Spitzengeschwindigkeit
/// `v_peak` (m/s) und Frequenz `f`, Nadelradius `radius_m` und Bahngeschwindigkeit `speed` (m/s).
pub fn tracing_hd2(radius_m: f64, v_peak: f64, f: f64, speed: f64) -> f64 {
    radius_m * v_peak * 2.0 * PI * f / (2.0 * speed * speed)
}

/// Abtastverzerrung der Nadel (ein Kanal).
#[derive(Debug, Clone)]
pub struct Tracing {
    k: f64,
    prev_sq: f64,
}

impl Tracing {
    /// Ohne Wirkung, bis [`Tracing::set`] aufgerufen wird.
    pub fn new() -> Self {
        Self { k: 0.0, prev_sq: 0.0 }
    }

    /// Nadelradius in m, Bahngeschwindigkeit in m/s, Rechenrate in Hz. Radius 0 schaltet die Verzerrung aus.
    pub fn set(&mut self, radius_m: f64, speed: f64, fs: f64) {
        self.k = radius_m * REF_VELOCITY * fs / (speed * speed);
    }

    #[inline]
    pub fn process(&mut self, x: f64) -> f64 {
        let sq = x * x;
        let term = self.k * (sq - self.prev_sq) * 0.5;
        self.prev_sq = sq;
        x + TRACING_LIMIT * (term / TRACING_LIMIT).tanh()
    }

    pub fn reset(&mut self) {
        self.prev_sq = 0.0;
    }
}

impl Default for Tracing {
    fn default() -> Self {
        Self::new()
    }
}

/// Umrechnung auf den Bezugspegel: 1,0 im Signal sind `1 / W_UNIT` Bezugseinheiten.
const W_UNIT: f64 = CART_REF_VELOCITY / REF_VELOCITY;
/// Weichheit der Schwelle des ungeraden Anteils (in Bezugseinheiten).
const KNEE_SOFT: f64 = 0.5;

fn excess(s: f64) -> f64 {
    0.5 * (s + (s * s + KNEE_SOFT * KNEE_SOFT).sqrt())
}

fn odd_shape(w: f64, knee_w: f64) -> f64 {
    let e = excess(w.abs() - knee_w);
    w * e * e
}

/// Klirr des Tonabnehmers (ein Kanal): gerader und ungerader Anteil.
#[derive(Debug, Clone)]
pub struct CartridgeDistortion {
    c2: f64,
    c3: f64,
    knee_w: f64,
    hp: OnePoleHighpass,
}

impl CartridgeDistortion {
    pub fn new(fs: f64) -> Self {
        Self { c2: 0.0, c3: 0.0, knee_w: 0.0, hp: OnePoleHighpass::new(fs, 10.0) }
    }

    /// `h2`: zweite Oberwelle bei 5 cm/s (Anteil, 0,01 = 1 %). `h3`: dritte Oberwelle bei 20 cm/s. `knee_cm_s`:
    /// Schwelle des ungeraden Anteils. 0 schaltet den jeweiligen Anteil aus.
    pub fn set(&mut self, h2: f64, h3: f64, knee_cm_s: f64) {
        self.c2 = 2.0 * h2;
        self.knee_w = knee_cm_s / (CART_REF_VELOCITY * 100.0);
        self.c3 = if h3 > 0.0 { h3 / Self::unit_hd3(self.knee_w) } else { 0.0 };
    }

    /// Dritte Oberwelle (Anteil der Grundwelle) des ungeraden Anteils mit `c₃ = 1` für einen Sinus mit 20 cm/s.
    fn unit_hd3(knee_w: f64) -> f64 {
        const N: usize = 2048;
        let amp = 1.0; // 20 cm/s = Vollaussteuerung
        let mut acc = 0.0;
        for i in 0..N {
            let th = 2.0 * PI * i as f64 / N as f64;
            let w = amp / W_UNIT * th.sin();
            acc += W_UNIT * odd_shape(w, knee_w) * (3.0 * th).sin();
        }
        (2.0 * acc / N as f64).abs() / amp
    }

    #[inline]
    pub fn process(&mut self, x: f64) -> f64 {
        if self.c2 == 0.0 && self.c3 == 0.0 {
            return x;
        }
        let w = x / W_UNIT;
        let even = self.hp.process(W_UNIT * self.c2 * w * w);
        let odd = W_UNIT * self.c3 * odd_shape(w, self.knee_w);
        x + even + odd
    }

    pub fn reset(&mut self) {
        self.hp.reset();
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    const FS: f64 = 384_000.0;

    /// Anteil der Oberwelle `n` (Betrag) an der Grundwelle, für ganze Perioden.
    fn harmonic(out: &[f64], cycles: usize, n: usize) -> f64 {
        let len = out.len() as f64;
        let coeff = |k: usize| {
            let (mut s, mut c) = (0.0, 0.0);
            for (i, &y) in out.iter().enumerate() {
                let th = 2.0 * PI * (k * cycles) as f64 * i as f64 / len;
                s += y * th.sin();
                c += y * th.cos();
            }
            (s * s + c * c).sqrt() * 2.0 / len
        };
        coeff(n) / coeff(1)
    }

    /// Sinus mit Frequenz `f` (ganze Perioden, nach einer Einschwingzeit) durch `step`.
    fn run(f: f64, amp: f64, mut step: impl FnMut(f64) -> f64) -> (Vec<f64>, usize) {
        let cycles = (f * 0.05).round().max(1.0) as usize; // etwa 50 ms
        let n = (cycles as f64 * FS / f).round() as usize;
        let f_exact = cycles as f64 * FS / n as f64;
        let mut out = Vec::new();
        for i in 0..(n * 2) {
            let y = step(amp * (2.0 * PI * f_exact * i as f64 / FS).sin());
            if i >= n {
                out.push(y);
            }
        }
        (out, cycles)
    }

    #[test]
    fn geometry_matches_a_thirty_centimetre_record_at_33_rpm() {
        assert!((groove_speed(0.0) - 0.510).abs() < 0.005, "{}", groove_speed(0.0));
        assert!((groove_speed(1.0) - 0.2105).abs() < 0.005, "{}", groove_speed(1.0));
        assert!((groove_radius_mm(0.5) - 103.0).abs() < 1e-9);
        assert_eq!(groove_radius_mm(7.0), INNER_RADIUS_MM);
    }

    #[test]
    fn catalog_has_three_stylus_shapes_from_blunt_to_sharp() {
        let s = styli();
        assert_eq!(s.len(), 3);
        assert!(s[0].radius_um > s[1].radius_um && s[1].radius_um > s[2].radius_um);
    }

    #[test]
    fn tracing_second_harmonic_follows_the_formula_for_small_distortion() {
        for (r_um, f, v, pos) in [(8.0, 3000.0, 0.05, 0.0), (8.0, 6000.0, 0.03, 0.5), (4.0, 10_000.0, 0.05, 0.3), (18.0, 1000.0, 0.05, 0.0)] {
            let mut t = Tracing::new();
            t.set(r_um * 1e-6, groove_speed(pos), FS);
            let amp = v / REF_VELOCITY;
            let (out, cycles) = run(f, amp, |x| t.process(x));
            let measured = harmonic(&out, cycles, 2);
            let expected = tracing_hd2(r_um * 1e-6, v, f, groove_speed(pos));
            assert!(expected < 0.2, "Testfall zu hart gewählt");
            assert!((measured / expected - 1.0).abs() < 0.08, "r={r_um} f={f} v={v} pos={pos}: gemessen {measured}, erwartet {expected}");
        }
    }

    #[test]
    fn tracing_grows_with_frequency_and_level_and_towards_the_inner_groove() {
        let hd2 = |f: f64, amp: f64, pos: f64| {
            let mut t = Tracing::new();
            t.set(8e-6, groove_speed(pos), FS);
            let (out, c) = run(f, amp, |x| t.process(x));
            harmonic(&out, c, 2)
        };
        assert!(hd2(6000.0, 0.2, 0.0) > 1.8 * hd2(3000.0, 0.2, 0.0));
        assert!(hd2(3000.0, 0.4, 0.0) > 1.8 * hd2(3000.0, 0.2, 0.0));
        assert!(hd2(3000.0, 0.2, 1.0) > 4.0 * hd2(3000.0, 0.2, 0.0), "innen etwa (51/21)² = 5,9-mal mehr");
        // Sauberer ohne Nadelrundung
        let mut off = Tracing::new();
        let (out, c) = run(3000.0, 0.2, |x| off.process(x));
        assert!(harmonic(&out, c, 2) < 1e-9);
    }

    #[test]
    fn tracing_is_dominated_by_the_second_harmonic() {
        let mut t = Tracing::new();
        t.set(8e-6, groove_speed(0.5), FS);
        let (out, c) = run(4000.0, 0.25, |x| t.process(x));
        let (h2, h3) = (harmonic(&out, c, 2), harmonic(&out, c, 3));
        assert!(h2 > 10.0 * h3, "H2 {h2}, H3 {h3}");
    }

    #[test]
    fn tracing_stays_bounded_for_extreme_settings() {
        let mut t = Tracing::new();
        t.set(18e-6, groove_speed(1.0), FS);
        let (out, _) = run(18_000.0, 1.0, |x| t.process(x));
        assert!(out.iter().all(|y| y.is_finite() && y.abs() < 2.0));
    }

    #[test]
    fn cartridge_even_distortion_hits_its_target_and_has_no_dc() {
        let mut c = CartridgeDistortion::new(FS);
        c.set(0.01, 0.0, 0.0);
        let (out, cycles) = run(1000.0, 0.25, |x| c.process(x)); // 5 cm/s
        let (h2, h3) = (harmonic(&out, cycles, 2), harmonic(&out, cycles, 3));
        assert!((h2 / 0.01 - 1.0).abs() < 0.05, "H2 {h2}");
        assert!(h3 < 1e-4, "H3 {h3}");
        let mean = out.iter().sum::<f64>() / out.len() as f64;
        assert!(mean.abs() < 1e-4, "Gleichanteil {mean}");
        // Doppelter Pegel: doppelte zweite Oberwelle
        let mut c2 = CartridgeDistortion::new(FS);
        c2.set(0.01, 0.0, 0.0);
        let (out, cycles) = run(1000.0, 0.5, |x| c2.process(x));
        assert!((harmonic(&out, cycles, 2) / h2 - 2.0).abs() < 0.1);
    }

    /// Stereophile (Decca-Messung): Ungeradzahlige Oberwellen nehmen oberhalb von etwa 10 cm/s zu.
    #[test]
    fn cartridge_odd_distortion_sets_in_above_the_knee() {
        let mut c = CartridgeDistortion::new(FS);
        c.set(0.0, 0.015, 10.0);
        let h3_at = |c: &mut CartridgeDistortion, amp: f64| {
            let mut c = c.clone();
            let (out, cycles) = run(1000.0, amp, |x| c.process(x));
            (harmonic(&out, cycles, 3), harmonic(&out, cycles, 2))
        };
        let (low, _) = h3_at(&mut c, 0.25); // 5 cm/s
        let (mid, _) = h3_at(&mut c, 0.5); // 10 cm/s
        let (high, h2) = h3_at(&mut c, 1.0); // 20 cm/s
        assert!((high / 0.015 - 1.0).abs() < 0.05, "Ziel bei 20 cm/s: {high}");
        assert!(high > 20.0 * low, "unter der Schwelle {low}, darüber {high}");
        assert!(mid < high / 3.0 && mid > low, "bei 10 cm/s {mid}");
        assert!(h2 < 1e-3, "kaum gerade Anteile: {h2}");
    }

    #[test]
    fn switched_off_parts_pass_the_signal_unchanged() {
        let (mut t, mut c) = (Tracing::new(), CartridgeDistortion::new(FS));
        for i in 0..1000 {
            let x = (i as f64 * 0.01).sin() * 0.7;
            assert_eq!(t.process(x), x);
            assert_eq!(c.process(x), x);
        }
    }
}
