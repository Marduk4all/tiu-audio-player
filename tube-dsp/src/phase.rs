//! Phasenumkehrstufen vor der Gegentakt-Endstufe, aus einzelnen Bauteilen statisch gelöst.
//!
//! Die Endstufe braucht zwei gegenphasige Gitterspannungen. Die Umkehrstufe liefert sie aus einem Eingang und
//! bringt dabei ihre eigenen Fehler mit: Verzerrung, ungleiche Amplituden (Bauteiltoleranz von Widerständen und
//! Röhren), früheres Übersteuern. Beide Schaltungen werden aus Röhre und Widerständen gelöst, nicht als
//! feste Zahl vorgegeben:
//!
//! * **Kathodyn (Split-Load):** eine Triode, Widerstand `plate_ohm` zur Betriebsspannung und `cathode_ohm`
//!   zur Masse. Anode und Kathode führen denselben Strom und liefern die beiden Phasen. Sind beide Widerstände
//!   gleich, sind die Amplituden gleich; Abweichungen der Widerstände erzeugen die Unsymmetrie.
//! * **Differenzstufe (Long-Tailed-Pair):** zwei Trioden mit gemeinsamem Kathodenwiderstand `tail_ohm`
//!   (optional gegen eine negative Spannung), das zweite Gitter liegt wechselspannungsmäßig an Masse. Der
//!   endliche Schwanzwiderstand und Unterschiede der Röhren erzeugen die Unsymmetrie.
//!
//! Das Ergebnis ist rein statisch (ohne Frequenzabhängigkeit der Streukapazitäten): zwei Gitterspannungen
//! über dem Eingang, in dieselbe Tabelle der Endstufe eingerechnet.

use std::sync::Arc;

use crate::stage::GridLimit;
use crate::table::Table1D;
use crate::tube::Tube;

#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum PhaseKind {
    SplitLoad,
    LongTailed,
}

/// Bauteilwerte einer Phasenumkehrstufe.
#[derive(Debug, Clone, Copy)]
pub struct PhaseParams {
    pub kind: PhaseKind,
    /// Betriebsspannung in V.
    pub supply: f64,
    /// Anodenwiderstand (Ω), bei der Differenzstufe für beide Röhren.
    pub plate_ohm: f64,
    /// Kathodenwiderstand der Kathodynstufe (Ω).
    pub cathode_ohm: f64,
    /// Gemeinsamer Kathodenwiderstand der Differenzstufe (Ω).
    pub tail_ohm: f64,
    /// Betrag der negativen Spannung am Fußpunkt des Schwanzwiderstands (V), 0 = Masse.
    pub tail_supply: f64,
    /// Ruhestrom je Röhre in A.
    pub quiescent: f64,
}

pub struct PhaseInverter {
    t1: Arc<dyn Tube>,
    t2: Arc<dyn Tube>,
    p: PhaseParams,
    limit: GridLimit,
    /// Gleichspannung der Gitter (gegen Masse).
    vg0: f64,
    /// Anodenspannungen (Kathodyn: Anode und Kathode) im Ruhepunkt des Eingangs 0.
    ref1: f64,
    ref2: f64,
    /// Kleinsignalverstärkung, gemittelt über beide Ausgänge (immer positiv).
    gain: f64,
}

fn bisect(mut lo: f64, mut hi: f64, iterations: u32, increasing_residual: impl Fn(f64) -> f64) -> f64 {
    // `increasing_residual(x) > 0` heißt: x ist zu groß
    for _ in 0..iterations {
        let mid = 0.5 * (lo + hi);
        if increasing_residual(mid) > 0.0 { hi = mid } else { lo = mid }
    }
    0.5 * (lo + hi)
}

impl PhaseInverter {
    /// `t1` ist die (erste) Röhre, `t2` die zweite der Differenzstufe (bei der Kathodynstufe ungenutzt).
    /// `limit` ist die weiche Gitterstrombegrenzung des Eingangsgitters.
    pub fn new(t1: Arc<dyn Tube>, t2: Arc<dyn Tube>, p: PhaseParams, limit: GridLimit) -> Result<Self, String> {
        if !(p.supply > 0.0 && p.plate_ohm > 0.0 && p.quiescent > 0.0) {
            return Err("Phasenumkehr: supply, plate_ohm und quiescent_ma müssen größer als 0 sein".into());
        }
        match p.kind {
            PhaseKind::SplitLoad if !(p.cathode_ohm > 0.0) => return Err("Phasenumkehr (Kathodyn): cathode_ohm muss größer als 0 sein".into()),
            PhaseKind::LongTailed if !(p.tail_ohm > 0.0 && p.tail_supply >= 0.0) => {
                return Err("Phasenumkehr (Differenzstufe): tail_ohm muss größer als 0 sein".into());
            }
            _ => {}
        }
        // Ruhepunkt: Gitterspannung (gegen Kathode), bei der die Röhre den Ruhestrom führt
        let (ua0, vk0) = match p.kind {
            PhaseKind::SplitLoad => (p.supply - p.quiescent * (p.plate_ohm + p.cathode_ohm), p.quiescent * p.cathode_ohm),
            PhaseKind::LongTailed => (p.supply - p.quiescent * p.plate_ohm - (2.0 * p.quiescent * p.tail_ohm - p.tail_supply), 2.0 * p.quiescent * p.tail_ohm - p.tail_supply),
        };
        if ua0 <= 5.0 {
            return Err(format!("Phasenumkehr: bei {:.2} mA bleiben nur {ua0:.0} V an der Röhre", p.quiescent * 1e3));
        }
        if t1.plate_current(ua0, 0.5) < p.quiescent {
            return Err(format!("Phasenumkehr: Ruhestrom {:.2} mA ist bei {ua0:.0} V Anodenspannung nicht erreichbar", p.quiescent * 1e3));
        }
        let vgk0 = bisect(-200.0, 0.5, 60, |ug| if t1.plate_current(ua0, ug) > p.quiescent { 1.0 } else { -1.0 });
        let mut pi = Self { t1, t2, p, limit, vg0: vk0 + vgk0, ref1: 0.0, ref2: 0.0, gain: 1.0 };
        let (a, b) = pi.absolute(0.0);
        pi.ref1 = a;
        pi.ref2 = b;
        let h = 0.05;
        let (p1, p2) = (pi.swings(h), pi.swings(-h));
        let gain = ((p1.1 - p2.1) - (p1.0 - p2.0)) / (4.0 * h);
        if !(gain.is_finite() && gain > 1e-3) {
            return Err("Phasenumkehr hat keine Verstärkung".into());
        }
        pi.gain = gain;
        Ok(pi)
    }

    /// Anodenstrom einer Röhre bei gegebener Anoden–Kathoden-Spannung und Gitterspannung gegen die Kathode,
    /// mit der weichen Gitterstrombegrenzung.
    fn current(&self, tube: &dyn Tube, ua: f64, vgk: f64) -> f64 {
        tube.plate_current(ua.max(0.0), self.limit.apply(vgk))
    }

    /// Absolute Spannungen der beiden Ausgänge bei Eingangsspannung `u` (Wechselanteil am Gitter 1).
    fn absolute(&self, u: f64) -> (f64, f64) {
        let p = &self.p;
        match p.kind {
            PhaseKind::SplitLoad => {
                let vg = self.vg0 + u;
                // Anodenstrom ia: Residuum Strom(ia) - ia fällt mit ia
                let upper = p.supply / (p.plate_ohm + p.cathode_ohm);
                let ia = bisect(0.0, upper, 40, |ia| {
                    let ua = p.supply - ia * (p.plate_ohm + p.cathode_ohm);
                    // Strom der Röhre größer als ia: ia ist zu klein
                    ia - self.current(self.t1.as_ref(), ua, vg - ia * p.cathode_ohm)
                });
                (p.supply - ia * p.plate_ohm, ia * p.cathode_ohm)
            }
            PhaseKind::LongTailed => {
                let (g1, g2) = (self.vg0 + u, self.vg0);
                let branch = |tube: &dyn Tube, vg: f64, vk: f64| -> f64 {
                    let upper = ((p.supply - vk) / p.plate_ohm).max(0.0);
                    bisect(0.0, upper, 26, |ia| {
                        let ua = p.supply - vk - ia * p.plate_ohm;
                        -(self.current(tube, ua, vg - vk) - ia)
                    })
                };
                // Kathodenspannung: vk = (i1 + i2)·Rt - Vee, Residuum wächst mit vk
                let vk = bisect(-p.tail_supply, p.supply, 28, |vk| {
                    let i = branch(self.t1.as_ref(), g1, vk) + branch(self.t2.as_ref(), g2, vk);
                    vk - (i * p.tail_ohm - p.tail_supply)
                });
                let (i1, i2) = (branch(self.t1.as_ref(), g1, vk), branch(self.t2.as_ref(), g2, vk));
                (p.supply - i1 * p.plate_ohm, p.supply - i2 * p.plate_ohm)
            }
        }
    }

    /// Änderungen der beiden Ausgangsspannungen gegen den Ruhepunkt: (Ausgang 1, Ausgang 2). Bei positivem
    /// Eingang fällt Ausgang 1 und steigt Ausgang 2.
    pub fn swings(&self, u: f64) -> (f64, f64) {
        let (a, b) = self.absolute(u);
        (a - self.ref1, b - self.ref2)
    }

    /// Mittlere Kleinsignalverstärkung beider Ausgänge.
    pub fn gain(&self) -> f64 {
        self.gain
    }

    /// Gitterspannungsänderungen der Endröhren über der Ansteuerung `x` (so skaliert, dass die Kleinsignal-
    /// verstärkung eins ist): Tabellen für Röhre 1 und Röhre 2 im Bereich `±span`.
    pub fn drive(&self, span: f64) -> PhaseDrive {
        let u_max = span / self.gain;
        let len = 801;
        let both: Vec<(f64, f64)> = (0..len)
            .map(|i| {
                let u = -u_max + 2.0 * u_max * i as f64 / (len - 1) as f64;
                self.swings(u)
            })
            .collect();
        let find = |pick: &dyn Fn(&(f64, f64)) -> f64| {
            Table1D::build(-u_max, u_max, len, |u| {
                let i = (((u + u_max) / (2.0 * u_max)) * (len - 1) as f64).round() as usize;
                pick(&both[i.min(len - 1)])
            })
        };
        PhaseDrive { e1: find(&|s| -s.0), e2: find(&|s| -s.1), gain: self.gain }
    }
}

/// Gitterspannungsänderungen der Endröhren (e1 für Röhre 1, e2 für Röhre 2) über der Ansteuerung.
pub struct PhaseDrive {
    e1: Table1D,
    e2: Table1D,
    gain: f64,
}

impl PhaseDrive {
    /// Idealfall wäre `(x, -x)`.
    pub fn offsets(&self, x: f64) -> (f64, f64) {
        let u = x / self.gain;
        (self.e1.lookup(u), self.e2.lookup(u))
    }
}

#[cfg(test)]
mod tests {
    use super::*;
    use crate::tube::KorenParams;

    fn triode() -> Arc<dyn Tube> {
        Arc::new(KorenParams { mu: 100.0, ex: 1.4, kg1: 1060.0, kp: 600.0, kvb: 300.0, ..GENERIC })
    }
    const GENERIC: KorenParams = KorenParams::GENERIC_HIGH_MU;
    const LIMIT: GridLimit = GridLimit { ug_max: 0.6, soft: 0.35 };

    fn cathodyne(ra: f64, rk: f64) -> PhaseInverter {
        let p = PhaseParams { kind: PhaseKind::SplitLoad, supply: 300.0, plate_ohm: ra, cathode_ohm: rk, tail_ohm: 0.0, tail_supply: 0.0, quiescent: 0.8e-3 };
        PhaseInverter::new(triode(), triode(), p, LIMIT).unwrap()
    }

    fn ltp(rt: f64, vee: f64) -> PhaseInverter {
        let p = PhaseParams { kind: PhaseKind::LongTailed, supply: 300.0, plate_ohm: 100_000.0, cathode_ohm: 0.0, tail_ohm: rt, tail_supply: vee, quiescent: 0.5e-3 };
        PhaseInverter::new(triode(), triode(), p, LIMIT).unwrap()
    }

    /// Verhältnis der Amplituden der beiden Ausgänge bei kleinem Signal.
    fn ratio(pi: &PhaseInverter) -> f64 {
        let u = 0.05;
        let (a, b) = (pi.swings(u), pi.swings(-u));
        ((a.0 - b.0) / (a.1 - b.1)).abs()
    }

    #[test]
    fn cathodyne_with_equal_resistors_is_balanced_and_has_unity_gain() {
        let pi = cathodyne(47_000.0, 47_000.0);
        assert!((ratio(&pi) - 1.0).abs() < 0.03, "Verhältnis {}", ratio(&pi));
        assert!(pi.gain() > 0.85 && pi.gain() < 1.0, "Verstärkung {}", pi.gain());
        // gegenphasig: Anode fällt, Kathode steigt
        let (a, b) = pi.swings(1.0);
        assert!(a < 0.0 && b > 0.0, "{a} {b}");
    }

    #[test]
    fn unequal_cathodyne_resistors_unbalance_the_outputs_by_their_ratio() {
        let pi = cathodyne(47_000.0, 47_000.0 * 0.8);
        // Anodenseite führt denselben Strom über 47 kΩ, Kathodenseite über 37,6 kΩ: Verhältnis etwa 1,25
        assert!((ratio(&pi) - 1.25).abs() < 0.05, "{}", ratio(&pi));
    }

    #[test]
    fn long_tailed_pair_is_balanced_better_with_a_bigger_tail() {
        let small = ratio(&ltp(10_000.0, 0.0));
        let large = ratio(&ltp(100_000.0, 50.0));
        let (e_small, e_large) = ((small - 1.0).abs(), (large - 1.0).abs());
        assert!(e_small > 0.02 && e_large < 0.02 && e_large < e_small / 2.0, "{small} {large}");
        assert!(ltp(100_000.0, 50.0).gain() > 15.0, "Verstärkung {}", ltp(100_000.0, 50.0).gain());
    }

    #[test]
    fn mismatched_tubes_shift_the_balance_but_a_big_tail_hides_most_of_it() {
        let weak: Arc<dyn Tube> = Arc::new(KorenParams { mu: 92.0, kg1: 1060.0 * 1.15, ..GENERIC });
        let params = |rt: f64, vee: f64| PhaseParams { kind: PhaseKind::LongTailed, supply: 300.0, plate_ohm: 100_000.0, cathode_ohm: 0.0, tail_ohm: rt, tail_supply: vee, quiescent: 0.5e-3 };
        let shift = |rt: f64, vee: f64| {
            let matched = ratio(&PhaseInverter::new(triode(), triode(), params(rt, vee), LIMIT).unwrap());
            let mismatched = ratio(&PhaseInverter::new(triode(), weak.clone(), params(rt, vee), LIMIT).unwrap());
            (mismatched - matched).abs()
        };
        let (small_tail, big_tail) = (shift(10_000.0, 0.0), shift(100_000.0, 50.0));
        assert!(small_tail > 0.002, "kleiner Schwanzwiderstand: {small_tail}");
        assert!(big_tail < small_tail, "großer Schwanzwiderstand gleicht aus: {big_tail} gegen {small_tail}");
    }

    #[test]
    fn the_stage_overloads_and_clips_at_large_input() {
        let pi = ltp(100_000.0, 50.0);
        let linear = pi.swings(0.05).1 / 0.05;
        let (low, high) = (pi.swings(-10.0), pi.swings(10.0));
        // weit unter der Linearität: eine Seite sperrt, die andere läuft in die Begrenzung
        assert!(high.0.abs() < 0.6 * linear * 10.0 && low.1.abs() < 0.6 * linear * 10.0, "{low:?} {high:?}");
    }

    #[test]
    fn impossible_circuits_are_rejected() {
        let mut p = PhaseParams { kind: PhaseKind::SplitLoad, supply: 300.0, plate_ohm: 47_000.0, cathode_ohm: 47_000.0, tail_ohm: 0.0, tail_supply: 0.0, quiescent: 0.8e-3 };
        p.quiescent = 5.0e-3; // zieht die Anodenspannung unter 5 V
        assert!(PhaseInverter::new(triode(), triode(), p, LIMIT).is_err());
        p.quiescent = 0.8e-3;
        p.cathode_ohm = 0.0;
        assert!(PhaseInverter::new(triode(), triode(), p, LIMIT).is_err());
    }
}
