//! Leistungsendstufen mit Pentoden: Eintakt und Gegentakt, jeweils mit Übertrager als Last.
//!
//! Die Pentode wird nach Koren modelliert (feste Schirmgitterspannung). Die Last ist die
//! Wechselstromlastgerade durch den Ruhepunkt: Der Übertrager hat praktisch keinen Gleichstromwiderstand,
//! die Anode liegt im Ruhezustand also auf der Betriebsspannung, und das Signal bewegt sie um
//! `-R·ΔI`. Ausgang der Stufen ist die Anodenspannungsänderung (bei Gegentakt die halbe
//! Differenz beider Anoden); der Gleichanteil fehlt wie hinter einem Übertrager.
//!
//! Gegentakt (Klasse A, AB oder fast B, je nach Ruhestrom): beide Röhren teilen sich die Last `Rpp` von Anode zu Anode. Jede Röhre sieht für den
//! Differenzstrom `Rpp/4`. Stimmen beide Röhren überein, löschen sich die geraden Oberwellen
//! aus; eine kleine Unsymmetrie (`imbalance`) lässt einen Rest übrig.

use std::sync::Arc;

use crate::phase::{PhaseDrive, PhaseInverter};
use crate::stage::{CathodeBias, Feature, GridLimit, Stage, SupplyNode, SupplySag};
use crate::supply::SupplyChainParams;
use crate::table::Table1D;
use crate::tube::Tube;

/// Parameter der Koren-Gleichung für Pentoden.
#[derive(Debug, Clone, Copy, PartialEq)]
pub struct PentodeParams {
    pub mu: f64,
    pub ex: f64,
    pub kg1: f64,
    /// Nur für den Schirmgitterstrom; das Modell hält die Schirmgitterspannung fest und braucht ihn nicht.
    pub kg2: f64,
    pub kp: f64,
    pub kvb: f64,
}

/// Pentode bei fester Schirmgitterspannung als [`Tube`].
#[derive(Debug, Clone, Copy)]
pub struct PentodeTube {
    pub params: PentodeParams,
    pub screen: f64,
}

impl Tube for PentodeTube {
    /// Koren-Pentode: `E1 = Eg2/kp · ln(1 + exp(kp·(1/mu + Eg/Eg2)))`,
    /// `Ia = 2·E1^ex / kg1 · atan(Ea/kvb)` (E1 ist immer positiv).
    fn plate_current(&self, ua: f64, ug: f64) -> f64 {
        let p = &self.params;
        let ua = ua.max(0.0);
        let inner = p.kp * (1.0 / p.mu + ug / self.screen);
        let softplus = if inner > 30.0 { inner } else { inner.exp().ln_1p() };
        let e1 = self.screen / p.kp * softplus;
        if e1 <= 0.0 { 0.0 } else { 2.0 * e1.powf(p.ex) / p.kg1 * (ua / p.kvb).atan() }
    }
}

/// Zielauflösung der Kennlinientabellen in Volt Gitterspannung.
const STEP: f64 = 0.01;

/// Gitterspannung, bei der die Röhre den gewünschten Ruhestrom führt (Anode an der Betriebsspannung).
pub fn solve_bias(tube: &dyn Tube, supply: f64, quiescent: f64) -> Result<f64, String> {
    if tube.plate_current(supply, 0.5) < quiescent {
        return Err(format!(
            "Ruhestrom {:.0} mA ist bei {supply} V nicht erreichbar (Röhre liefert bei 0 V Gitterspannung {:.0} mA)",
            quiescent * 1e3,
            tube.plate_current(supply, 0.5) * 1e3
        ));
    }
    let (mut lo, mut hi) = (-400.0, 0.5);
    for _ in 0..80 {
        let mid = 0.5 * (lo + hi);
        if tube.plate_current(supply, mid) < quiescent { lo = mid } else { hi = mid }
    }
    Ok(0.5 * (lo + hi))
}

/// Anodenspannung auf der Lastgeraden `Ia = Ia0 + (B - Ua)/R` für die Gitterspannung `ug`.
fn solve_plate(tube: &dyn Tube, supply: f64, load: f64, ia0: f64, ug: f64) -> f64 {
    let (mut lo, mut hi) = (0.0, supply + load * ia0);
    for _ in 0..60 {
        let mid = 0.5 * (lo + hi);
        let ia = tube.plate_current(mid, ug);
        if ia - (ia0 + (supply - mid) / load) < 0.0 { lo = mid } else { hi = mid }
    }
    0.5 * (lo + hi)
}

/// Gitterspannung, ab der die Röhre auf der Lastgeraden gesperrt ist.
fn cutoff(tube: &dyn Tube, supply: f64, load: f64, ia0: f64, bias: f64) -> f64 {
    let top = supply + load * ia0;
    let mut ug = bias;
    while ug > bias - 400.0 && top - solve_plate(tube, supply, load, ia0, ug) > 1e-3 {
        ug -= 1.0;
    }
    ug - 2.0
}

/// Gemeinsame Kennlinie einer Leistungsstufe (wird zwischen den Kanälen geteilt).
#[derive(Debug)]
pub struct PowerCurve {
    table: Table1D,
    bias: f64,
    reference: f64,
    /// Betriebsspannung, Last und Ruhestrom (nur Eintakt; für die Kathodenspannung).
    supply: f64,
    load: f64,
    ia0: f64,
    /// Gesamter Anodenstrom beider Röhren über der Ansteuerung (nur Gegentakt; für den Sag).
    current: Option<Table1D>,
}

/// Eintakt-Endstufe: eine Röhre, Ausgang ist die Anodenspannungsänderung.
pub struct SingleEnded {
    curve: Arc<PowerCurve>,
    limit: GridLimit,
    gain: f64,
    cathode: CathodeBias,
    sag: SupplySag,
}

impl SingleEnded {
    /// Baut die Kennlinie (Tabelle über die Gitterspannung). `limit` ist die weiche Gitterstrom-Begrenzung.
    pub fn curve(tube: &dyn Tube, supply: f64, load: f64, quiescent: f64, limit: GridLimit) -> Result<PowerCurve, String> {
        let bias = solve_bias(tube, supply, quiescent)?;
        let low = cutoff(tube, supply, load, quiescent, bias);
        let high = limit.ug_max + 6.0 * limit.soft + 0.5;
        if high <= bias {
            return Err("Gitterbegrenzung liegt unter dem Arbeitspunkt".into());
        }
        let len = ((high - low) / STEP).ceil() as usize + 1;
        let table = Table1D::build(low, high, len, |ug| solve_plate(tube, supply, load, quiescent, ug));
        let reference = table.lookup(limit.apply(bias));
        Ok(PowerCurve { table, bias, reference, supply, load, ia0: quiescent, current: None })
    }

    /// `fs` ist die Rate der Stufe, `cathode_cap_uf` der Kathodenkondensator in µF (0 = Kathode fest).
    pub fn new(curve: Arc<PowerCurve>, limit: GridLimit, fs: f64, cathode_cap_uf: f64, supply_ohm: f64, supply_cap_uf: f64) -> Self {
        let cathode = CathodeBias::new(fs, curve.bias, curve.ia0, cathode_cap_uf);
        let sag = SupplySag::new(fs, curve.supply, curve.ia0, supply_ohm, supply_cap_uf);
        let mut s = Self { curve, limit, gain: 1.0, cathode, sag };
        let h = 0.05;
        s.gain = (s.static_transfer(h) - s.static_transfer(-h)) / (2.0 * h);
        s
    }

    /// Ruhegitterspannung in Volt.
    pub fn bias(&self) -> f64 {
        self.curve.bias
    }
}

impl Stage for SingleEnded {
    fn process(&mut self, x: f64) -> f64 {
        let c = &self.curve;
        let va = c.table.lookup(self.limit.apply(c.bias + x - self.cathode.shift()));
        let ia = c.ia0 + (c.supply - va) / c.load;
        self.cathode.update(ia);
        let level = self.sag.update(ia);
        (va - c.reference) * level + self.sag.ripple()
    }
    fn reset(&mut self) {
        self.cathode.reset();
        self.sag.reset();
    }
    fn set_feature(&mut self, feature: Feature, on: bool) {
        match feature {
            Feature::CathodeCap => self.cathode.set_on(on),
            Feature::Sag => self.sag.set_on(on),
            Feature::SupplyRipple => self.sag.set_ripple_on(on),
            _ => {}
        }
    }
    fn supply_idle_current(&self) -> Option<f64> {
        self.sag.available().then(|| self.sag.idle_current())
    }
    fn attach_supply(&mut self, node: Arc<SupplyNode>, channel: usize) {
        self.sag.attach(node, channel);
    }
    fn set_supply_chain(&mut self, params: SupplyChainParams) {
        self.sag.use_chain(params);
    }
    fn set_mains_hz(&mut self, hz: f64) {
        self.sag.set_mains(hz);
    }
    fn gain(&self) -> f64 {
        self.gain
    }
    fn static_transfer(&self, x: f64) -> f64 {
        self.curve.table.lookup(self.limit.apply(self.curve.bias + x)) - self.curve.reference
    }
}

/// Gegentakt-Endstufe (Klasse A oder AB, je nach Ruhestrom).
pub struct PushPull {
    /// Kennlinie mit idealer gegenphasiger Ansteuerung.
    ideal: Arc<PowerCurve>,
    /// Kennlinie mit der echten Phasenumkehrstufe davor (falls angegeben).
    phased: Option<Arc<PowerCurve>>,
    /// Phasenumkehrstufe wirksam (nur mit `phased`).
    phase_on: bool,
    gain_ideal: f64,
    gain_phased: f64,
    sag: SupplySag,
}

impl PushPull {
    /// Baut die Kennlinie über die Gitter-Ansteuerung `x` (Röhre 1 bei `bias + x`, Röhre 2 bei `bias - x`).
    /// `tube2` ist die zweite Röhre, gleich oder leicht abweichend von `tube1`.
    /// `rpp` ist die Last von Anode zu Anode.
    pub fn curve(
        tube1: &dyn Tube,
        tube2: &dyn Tube,
        supply: f64,
        rpp: f64,
        quiescent: f64,
        limit: GridLimit,
    ) -> Result<PowerCurve, String> {
        Self::curve_with_phase(tube1, tube2, supply, rpp, quiescent, limit, None)
    }

    /// Wie [`PushPull::curve`], aber mit den Gitterspannungen einer echten Phasenumkehrstufe statt der idealen
    /// gegenphasigen Ansteuerung (Unsymmetrie, eigene Verzerrung und Übersteuerung der Umkehrstufe).
    pub fn curve_with_phase(
        tube1: &dyn Tube,
        tube2: &dyn Tube,
        supply: f64,
        rpp: f64,
        quiescent: f64,
        limit: GridLimit,
        phase: Option<&PhaseInverter>,
    ) -> Result<PowerCurve, String> {
        let bias = solve_bias(tube1, supply, quiescent)?;
        let k = rpp / 4.0;
        let mut drive: Option<PhaseDrive> = None;
        let solve_with = |drive: &Option<PhaseDrive>, x: f64| -> (f64, f64) {
            let (e1, e2) = match drive {
                Some(d) => d.offsets(x),
                None => (x, -x),
            };
            let (ug1, ug2) = (limit.apply(bias + e1), limit.apply(bias + e2));
            // Differenzstrom di = i1 - i2 auf der gemeinsamen Last bestimmen (streng monoton fallend)
            let bound = supply / k;
            let (mut lo, mut hi) = (-bound, bound);
            for _ in 0..60 {
                let di = 0.5 * (lo + hi);
                let (va1, va2) = ((supply - k * di).max(0.0), (supply + k * di).max(0.0));
                let g = tube1.plate_current(va1, ug1) - tube2.plate_current(va2, ug2) - di;
                if g > 0.0 { lo = di } else { hi = di }
            }
            let di = 0.5 * (lo + hi);
            let (va1, va2) = ((supply - k * di).max(0.0), (supply + k * di).max(0.0));
            // halbe Differenz beider Anoden; wächst x, fällt Va1 (invertierend wie die Eintaktstufe);
            // dazu der Gesamtstrom beider Röhren (Netzteillast)
            ((va1 - va2) * 0.5, tube1.plate_current(va1, ug1) + tube2.plate_current(va2, ug2))
        };
        // Bereich bis zum Sperren einer Röhre plus Reserve
        let span = {
            let probe = |sign: f64| {
                let mut x = 0.0;
                while x < 400.0 {
                    let ug = bias + sign * x;
                    if tube1.plate_current(supply, ug).max(tube2.plate_current(supply, ug)) < 1e-9 {
                        break;
                    }
                    x += 1.0;
                }
                x
            };
            probe(-1.0) + 2.0
        };
        if let Some(ph) = phase {
            drive = Some(ph.drive(span));
        }
        let solve = |x: f64| solve_with(&drive, x);
        let len = ((2.0 * span) / STEP).ceil() as usize + 1;
        let table = Table1D::build(-span, span, len, |x| solve(x).0);
        let current = Table1D::build(-span, span, len, |x| solve(x).1);
        let reference = table.lookup(0.0);
        Ok(PowerCurve { table, bias, reference, supply, load: rpp, ia0: quiescent, current: Some(current) })
    }

    /// `fs` ist die Rate der Stufe; `supply_ohm` und `supply_cap_uf` beschreiben das Netzteil (Sag), 0 = steif.
    /// `phased` ist die Kennlinie mit echter Phasenumkehrstufe; ohne sie gilt immer die ideale Ansteuerung.
    pub fn new(curve: Arc<PowerCurve>, phased: Option<Arc<PowerCurve>>, fs: f64, supply_ohm: f64, supply_cap_uf: f64) -> Self {
        let idle = curve.current.as_ref().map_or(2.0 * curve.ia0, |t| t.lookup(0.0));
        let sag = SupplySag::new(fs, curve.supply, idle, supply_ohm, supply_cap_uf);
        let slope = |c: &PowerCurve| {
            let h = 0.05;
            ((c.table.lookup(h) - c.reference) - (c.table.lookup(-h) - c.reference)) / (2.0 * h)
        };
        let gain_ideal = slope(&curve);
        let gain_phased = phased.as_ref().map_or(gain_ideal, |c| slope(c));
        Self { ideal: curve, phased, phase_on: true, gain_ideal, gain_phased, sag }
    }

    fn active(&self) -> &PowerCurve {
        match (&self.phased, self.phase_on) {
            (Some(c), true) => c,
            _ => &self.ideal,
        }
    }
}

impl Stage for PushPull {
    fn process(&mut self, x: f64) -> f64 {
        let c: &PowerCurve = match (&self.phased, self.phase_on) {
            (Some(c), true) => c,
            _ => &self.ideal,
        };
        let level = match &c.current {
            Some(t) => self.sag.update(t.lookup(x)),
            None => 1.0,
        };
        (c.table.lookup(x) - c.reference) * level + self.sag.ripple()
    }
    fn reset(&mut self) {
        self.sag.reset();
    }
    fn set_feature(&mut self, feature: Feature, on: bool) {
        match feature {
            Feature::Sag => self.sag.set_on(on),
            Feature::SupplyRipple => self.sag.set_ripple_on(on),
            Feature::PhaseInverter => self.phase_on = on,
            _ => {}
        }
    }
    fn supply_idle_current(&self) -> Option<f64> {
        self.sag.available().then(|| self.sag.idle_current())
    }
    fn attach_supply(&mut self, node: Arc<SupplyNode>, channel: usize) {
        self.sag.attach(node, channel);
    }
    fn set_supply_chain(&mut self, params: SupplyChainParams) {
        self.sag.use_chain(params);
    }
    fn set_mains_hz(&mut self, hz: f64) {
        self.sag.set_mains(hz);
    }
    fn gain(&self) -> f64 {
        if self.phase_on && self.phased.is_some() { self.gain_phased } else { self.gain_ideal }
    }
    fn static_transfer(&self, x: f64) -> f64 {
        let c = self.active();
        c.table.lookup(x) - c.reference
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    /// EL34 nach Koren (Korrekturliste zu Table 1: mu 11, ex 1.35, kg1 650, kg2 4200, kp 60, kvb 24).
    fn el34(screen: f64) -> PentodeTube {
        PentodeTube { params: PentodeParams { mu: 11.0, ex: 1.35, kg1: 650.0, kg2: 4200.0, kp: 60.0, kvb: 24.0 }, screen }
    }

    #[test]
    fn plate_current_is_monotonic_and_zero_at_zero_volts() {
        let t = el34(350.0);
        assert_eq!(t.plate_current(0.0, -10.0), 0.0);
        let mut last = 0.0;
        for ua in (0..600).step_by(10) {
            let i = t.plate_current(ua as f64, -15.0);
            assert!(i >= last, "Anodenstrom muss mit der Anodenspannung steigen");
            last = i;
        }
        // höhere (weniger negative) Gitterspannung gibt mehr Strom
        assert!(t.plate_current(350.0, -10.0) > t.plate_current(350.0, -20.0));
    }

    #[test]
    fn pentode_has_a_high_plate_resistance() {
        let t = el34(350.0);
        let ug = solve_bias(&t, 350.0, 0.06).unwrap();
        let rp = 10.0 / (t.plate_current(355.0, ug) - t.plate_current(345.0, ug));
        assert!(rp > 5_000.0, "Pentodenähnlich: hoher Innenwiderstand, hier {rp:.0} Ω");
    }

    #[test]
    fn bias_solver_hits_the_requested_current() {
        let t = el34(350.0);
        let ug = solve_bias(&t, 350.0, 0.06).unwrap();
        assert!((t.plate_current(350.0, ug) - 0.06).abs() < 1e-9);
        assert!(solve_bias(&t, 350.0, 5.0).is_err(), "5 A sind unerreichbar");
    }

    #[test]
    fn single_ended_is_inverting_and_clips_asymmetrically() {
        let t = el34(350.0);
        let limit = GridLimit { ug_max: 0.0, soft: 0.5 };
        let curve = Arc::new(SingleEnded::curve(&t, 350.0, 3500.0, 0.06, limit).unwrap());
        let s = SingleEnded::new(curve, limit, 192_000.0, 0.0, 0.0, 0.0);
        assert!(s.gain() < -5.0, "Verstärkung {}", s.gain());
        assert!(s.static_transfer(0.0).abs() < 1e-9);
        // Eintakt: Spitzen werden unsymmetrisch begrenzt
        let (up, down) = (s.static_transfer(s.bias().abs() * 0.8), s.static_transfer(-s.bias().abs() * 0.8));
        assert!((up + down).abs() > 0.05 * up.abs().max(down.abs()), "Kennlinie soll unsymmetrisch sein: {up:.1} / {down:.1}");
    }

    #[test]
    fn push_pull_is_odd_symmetric_when_the_tubes_match() {
        let t = el34(350.0);
        let limit = GridLimit { ug_max: 0.0, soft: 0.5 };
        let curve = Arc::new(PushPull::curve(&t, &t, 350.0, 8000.0, 0.035, limit).unwrap());
        let s = PushPull::new(curve, None, 192_000.0, 0.0, 0.0);
        for x in [1.0, 4.0, 9.0, 14.0] {
            let (a, b) = (s.static_transfer(x), s.static_transfer(-x));
            assert!((a + b).abs() < 1e-6 * a.abs().max(1.0), "Gegentakt gleicher Röhren muss ungerade sein: {a} {b}");
        }
        assert!(s.gain() < -5.0);
    }
}
