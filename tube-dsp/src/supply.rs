//! Netzteil einer Endstufe aus einzelnen Bauteilen: Gleichrichter (Röhre oder Diode), Wicklung,
//! Ladekondensator, Siebglied (Drossel oder Widerstand) und zweiter Kondensator.
//!
//! Gerechnet wird das gemittelte Netzteil (ohne die einzelnen Ladeimpulse) mit einem kleinen
//! Differentialgleichungssystem, das alle paar Abtastwerte mit dem mittleren Laststrom weiterläuft.
//! Daraus kommen der Spannungseinbruch bei Last (Sag, mit zwei Zeitkonstanten statt einer) und
//! die Brummspannung auf der Betriebsspannung: Der Ladekondensator lässt eine Sägezahn-Restwelligkeit
//! mit der doppelten Netzfrequenz, das Siebglied dämpft sie.

use std::f64::consts::PI;

/// Bauteile des Netzteils einer Endstufe.
#[derive(Debug, Clone, Copy, PartialEq)]
pub struct SupplyChainParams {
    /// Röhrengleichrichter (Spannungsabfall wächst mit I^(2/3), Raumladungsgesetz) oder Diode (fast konstant).
    pub tube_rectifier: bool,
    /// Spannungsabfall am Gleichrichter beim Ruhestrom der Endstufe in V.
    pub drop_v: f64,
    /// Widerstand der Hochspannungswicklung des Netztransformators und Zuleitung in Ω.
    pub winding_ohm: f64,
    /// Ladekondensator in µF.
    pub reservoir_uf: f64,
    /// Gleichstromwiderstand der Drossel oder Siebwiderstand in Ω.
    pub filter_ohm: f64,
    /// Induktivität der Drossel in H; 0 = Siebwiderstand statt Drossel.
    pub filter_henry: f64,
    /// Zweiter Kondensator hinter dem Siebglied in µF.
    pub filter_uf: f64,
    /// Anteil der Brummspannung auf der Betriebsspannung, der am Ausgang der Stufe erscheint
    /// (Eintaktpentode etwa 0,1; Gegentakt hebt die Gleichtaktbrummen weitgehend auf, etwa 0,01).
    pub coupling: f64,
}

impl SupplyChainParams {
    pub fn validate(&self) -> Result<(), String> {
        let ok = |v: f64| v.is_finite() && v >= 0.0;
        if !(ok(self.drop_v) && ok(self.winding_ohm) && ok(self.filter_ohm) && ok(self.filter_henry)) {
            return Err("Netzteil: Abfall, Widerstände und Induktivität dürfen nicht negativ sein".into());
        }
        if !(self.reservoir_uf > 0.0 && self.filter_uf > 0.0 && self.reservoir_uf.is_finite() && self.filter_uf.is_finite()) {
            return Err("Netzteil: Lade- und Siebkondensator müssen größer als 0 sein".into());
        }
        if self.filter_henry == 0.0 && self.filter_ohm == 0.0 {
            return Err("Netzteil: Siebglied braucht einen Widerstand oder eine Drossel".into());
        }
        if !(0.0..=1.0).contains(&self.coupling) {
            return Err("Netzteil: Brummkopplung liegt zwischen 0 und 1".into());
        }
        Ok(())
    }
}

/// Schritt der Netzteilrechnung in Abtastwerten der Stufe.
const STEP: usize = 16;

/// Zustand des Netzteils. Beim Ruhestrom `i0` stellt sich die Betriebsspannung `supply` ein.
#[derive(Debug, Clone)]
pub struct SupplyChain {
    p: SupplyChainParams,
    i0: f64,
    exponent: f64,
    dt: f64,
    /// Leerlaufspannung hinter dem Transformator, so gewählt, dass im Ruhezustand `supply` ankommt.
    vopen: f64,
    v1: f64,
    v2: f64,
    il: f64,
    supply: f64,
    rest: (f64, f64, f64),
    acc: f64,
    n: usize,
    /// Ausgang der Rechnung: gerade geltender Mittelstrom des Gleichrichters (für die Brummspannung).
    ir: f64,
    ripple_amp: f64,
    phase: f64,
    dphase: f64,
    fs: f64,
    mains: f64,
}

impl SupplyChain {
    pub fn new(fs: f64, supply: f64, i0: f64, p: SupplyChainParams) -> Self {
        let exponent = if p.tube_rectifier { 2.0 / 3.0 } else { 0.15 };
        let drop0 = p.winding_ohm * i0 + p.drop_v;
        let v1 = supply + p.filter_ohm * i0;
        let vopen = v1 + drop0;
        let mut c = Self {
            p,
            i0,
            exponent,
            dt: STEP as f64 / fs,
            vopen,
            v1,
            v2: supply,
            il: i0,
            supply,
            rest: (v1, supply, i0),
            acc: 0.0,
            n: 0,
            ir: i0,
            ripple_amp: 0.0,
            phase: 0.0,
            dphase: 0.0,
            fs,
            mains: 50.0,
        };
        c.set_mains(50.0);
        c.update_ripple();
        c
    }

    /// Netzfrequenz in Hz (50 oder 60); die Brummspannung hat die doppelte Frequenz.
    pub fn set_mains(&mut self, hz: f64) {
        self.mains = hz.clamp(40.0, 70.0);
        self.dphase = 2.0 * PI * 2.0 * self.mains / self.fs;
        self.update_ripple();
    }

    pub fn reset(&mut self) {
        (self.v1, self.v2, self.il) = self.rest;
        self.ir = self.i0;
        self.acc = 0.0;
        self.n = 0;
        self.update_ripple();
    }

    /// Spannung am Ausgang des Siebglieds im Verhältnis zur Ruhespannung.
    pub fn voltage_ratio(&self) -> f64 {
        self.v2 / self.supply
    }

    /// Gleichrichterstrom (Mittelwert) bei dem gerade berechneten Zustand.
    pub fn rectifier_current(&self) -> f64 {
        self.ir
    }

    /// Meldet den Strom der Endstufe in einem Abtastwert. Alle `STEP` Werte läuft das Netzteil weiter;
    /// `load` liefert dann den Mittelstrom, den das Netzteil trägt (bei gemeinsamem Netzteil das Mittel beider Kanäle).
    /// Gibt `true` zurück, wenn gerechnet wurde.
    #[inline]
    pub fn accumulate(&mut self, i: f64) -> Option<f64> {
        self.acc += i;
        self.n += 1;
        if self.n >= STEP {
            let mean = self.acc / self.n as f64;
            self.acc = 0.0;
            self.n = 0;
            Some(mean)
        } else {
            None
        }
    }

    /// Rechnet einen Schritt mit dem Laststrom `load` (A).
    pub fn step(&mut self, load: f64) {
        let p = &self.p;
        // Gleichrichter: gap = Rw·I + drop·(I/i0)^e nach I auflösen (monoton, Bisektion)
        let gap = self.vopen - self.v1;
        self.ir = if gap <= 0.0 {
            0.0
        } else {
            let g = |i: f64| p.winding_ohm * i + p.drop_v * (i / self.i0).powf(self.exponent);
            let (mut lo, mut hi) = (0.0, 4.0 * self.i0 + gap / p.winding_ohm.max(1.0));
            for _ in 0..28 {
                let mid = 0.5 * (lo + hi);
                if g(mid) < gap { lo = mid } else { hi = mid }
            }
            0.5 * (lo + hi)
        };
        let dt = self.dt;
        let c1 = p.reservoir_uf * 1e-6;
        let c2 = p.filter_uf * 1e-6;
        if p.filter_henry > 0.0 {
            self.il = (self.il + dt / p.filter_henry * (self.v1 - self.v2 - p.filter_ohm * self.il)).max(0.0);
        } else {
            self.il = ((self.v1 - self.v2) / p.filter_ohm).max(0.0);
        }
        self.v2 += dt / c2 * (self.il - load);
        self.v1 += dt / c1 * (self.ir - self.il);
        let top = 2.0 * self.vopen;
        self.v1 = self.v1.clamp(0.0, top);
        self.v2 = self.v2.clamp(0.0, top);
        self.update_ripple();
    }

    fn update_ripple(&mut self) {
        let p = &self.p;
        // Sägezahn auf dem Ladekondensator: ΔU = I / (2·f_netz·C1) von Spitze zu Spitze; als Sinus mit halber Spannweite
        let a1 = 0.5 * self.ir.max(0.0) / (2.0 * self.mains * p.reservoir_uf * 1e-6);
        let w = 2.0 * PI * 2.0 * self.mains;
        let c2 = p.filter_uf * 1e-6;
        let (re, im) = (1.0 - w * w * p.filter_henry * c2, w * p.filter_ohm * c2);
        let h = 1.0 / re.hypot(im).max(1e-9);
        self.ripple_amp = a1 * h * p.coupling;
    }

    /// Brummspannung am Ausgang der Stufe in V für den nächsten Abtastwert.
    #[inline]
    pub fn ripple(&mut self) -> f64 {
        self.phase += self.dphase;
        if self.phase > 2.0 * PI {
            self.phase -= 2.0 * PI;
        }
        self.ripple_amp * self.phase.sin()
    }

    /// Amplitude der Brummspannung am Ausgang der Stufe (V), gerade gültig.
    pub fn ripple_amplitude(&self) -> f64 {
        self.ripple_amp
    }

    pub fn params(&self) -> &SupplyChainParams {
        &self.p
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    fn params(tube: bool) -> SupplyChainParams {
        SupplyChainParams { tube_rectifier: tube, drop_v: if tube { 22.0 } else { 1.4 }, winding_ohm: 60.0, reservoir_uf: 47.0, filter_ohm: 150.0, filter_henry: 0.0, filter_uf: 47.0, coupling: 0.1 }
    }

    fn settle(c: &mut SupplyChain, load: f64, seconds: f64) {
        for _ in 0..(seconds * 192_000.0 / STEP as f64) as usize {
            c.step(load);
        }
    }

    #[test]
    fn rest_state_stays_at_the_nominal_supply() {
        let mut c = SupplyChain::new(192_000.0, 350.0, 0.065, params(true));
        settle(&mut c, 0.065, 0.3);
        assert!((c.voltage_ratio() - 1.0).abs() < 1e-3, "{}", c.voltage_ratio());
    }

    #[test]
    fn load_makes_the_supply_sag_and_it_recovers() {
        let mut c = SupplyChain::new(192_000.0, 350.0, 0.065, params(true));
        settle(&mut c, 0.130, 0.5);
        let low = c.voltage_ratio();
        assert!(low < 0.97, "{low}");
        settle(&mut c, 0.065, 0.8);
        assert!((c.voltage_ratio() - 1.0).abs() < 2e-3, "{}", c.voltage_ratio());
    }

    #[test]
    fn tube_rectifier_sags_more_than_a_diode_at_the_same_load() {
        let sag = |tube: bool| {
            let mut c = SupplyChain::new(192_000.0, 350.0, 0.065, params(tube));
            settle(&mut c, 0.130, 0.6);
            1.0 - c.voltage_ratio()
        };
        let (t, d) = (sag(true), sag(false));
        assert!(t > d * 1.3, "Röhre {t}, Diode {d}");
    }

    #[test]
    fn ripple_falls_with_a_bigger_reservoir_and_with_a_choke() {
        let amp = |p: SupplyChainParams| SupplyChain::new(192_000.0, 350.0, 0.065, p).ripple_amplitude();
        let base = amp(params(true));
        assert!(amp(SupplyChainParams { reservoir_uf: 94.0, ..params(true) }) < base * 0.6);
        assert!(amp(SupplyChainParams { filter_henry: 5.0, ..params(true) }) < base * 0.2);
        assert!(base > 0.0);
    }

    #[test]
    fn invalid_values_are_rejected() {
        assert!(params(true).validate().is_ok());
        assert!(SupplyChainParams { reservoir_uf: 0.0, ..params(true) }.validate().is_err());
        assert!(SupplyChainParams { filter_ohm: 0.0, ..params(true) }.validate().is_err());
        assert!(SupplyChainParams { coupling: 2.0, ..params(true) }.validate().is_err());
        assert!(SupplyChainParams { drop_v: -1.0, ..params(true) }.validate().is_err());
    }
}
