//! Verstärkerstufe in Kathodenbasisschaltung mit vorab gelöster Arbeitsgerade.
//!
//! Die Arbeitsgerade `Ia = (B+ - Ua) / RL` wird für viele Gitterspannungen
//! gelöst und als Tabelle abgelegt. Zur Laufzeit wird nur nachgeschlagen.
//! Die Stufe arbeitet mit jeder Röhre, die das Trait [`Tube`] erfüllt.

use std::sync::Arc;

use crate::table::Table1D;
pub use crate::tube::{KorenParams, Tube};

#[derive(Clone)]
pub struct StageParams {
    pub tube: Arc<dyn Tube>,
    /// Versorgungsspannung B+ in Volt.
    pub supply: f64,
    /// Anodenwiderstand in Ohm.
    pub load: f64,
    /// Gittervorspannung (Arbeitspunkt) in Volt, negativ.
    pub bias: f64,
}

impl StageParams {
    /// Generische Vorstufe: 250 V, 100 kΩ, −1,5 V Gittervorspannung.
    pub fn generic() -> Self {
        Self { tube: Arc::new(KorenParams::GENERIC_HIGH_MU), supply: 250.0, load: 100_000.0, bias: -1.5 }
    }
}

/// Obere Grenze der Tabelle (Gitterspannung in Volt). Darüber wirkt die Gitterstrom-Begrenzung.
pub const UG_MAX: f64 = 3.0;
/// Abstand der Tabellenpunkte in Volt.
const TABLE_STEP: f64 = 0.008;
/// Unterhalb dieser Anodenspannungsabweichung von B+ gilt die Röhre als gesperrt (Volt).
const CUTOFF_TOLERANCE: f64 = 1e-4;

pub struct TriodeStage {
    params: StageParams,
    table: Table1D,
    /// Anodenspannung im Arbeitspunkt (genau gelöst).
    pub quiescent_ua: f64,
    /// Kleinsignalverstärkung dUa/dUg im Arbeitspunkt (negativ: die Stufe invertiert).
    pub gain: f64,
}

impl TriodeStage {
    pub fn new(params: StageParams) -> Self {
        let ug_min = Self::cutoff_voltage(&params) - 2.0;
        let len = ((UG_MAX - ug_min) / TABLE_STEP).ceil() as usize + 1;
        let table = Table1D::build(ug_min, UG_MAX, len, |ug| Self::solve_exact(&params, ug));
        let quiescent_ua = Self::solve_exact(&params, params.bias);
        let h = 0.01;
        let gain = (Self::solve_exact(&params, params.bias + h) - Self::solve_exact(&params, params.bias - h))
            / (2.0 * h);
        Self { params, table, quiescent_ua, gain }
    }

    pub fn params(&self) -> &StageParams {
        &self.params
    }

    /// Gitterspannung, ab der die Röhre gesperrt ist (Anodenspannung = B+). Die Tabelle
    /// beginnt knapp darunter, damit sie nicht mitten im Übergang endet und einen Knick erzeugt.
    fn cutoff_voltage(p: &StageParams) -> f64 {
        let mut ug = p.bias.min(0.0) - 1.0;
        while ug > -500.0 && p.supply - Self::solve_exact(p, ug) > CUTOFF_TOLERANCE {
            ug -= 1.0;
        }
        ug
    }

    /// Löst `Ia(Ua, Ug) = (B+ - Ua) / RL` für Ua durch Bisektion (die Differenz steigt mit Ua).
    fn solve_exact(p: &StageParams, ug: f64) -> f64 {
        let f = |ua: f64| p.tube.plate_current(ua, ug) - (p.supply - ua) / p.load;
        let (mut lo, mut hi) = (0.0, p.supply);
        for _ in 0..50 {
            let mid = 0.5 * (lo + hi);
            if f(mid) < 0.0 { lo = mid } else { hi = mid }
        }
        0.5 * (lo + hi)
    }

    /// Genaue Anodenspannung (langsam, für Tests und Tabellenaufbau).
    pub fn plate_voltage_exact(&self, ug: f64) -> f64 {
        Self::solve_exact(&self.params, ug)
    }

    /// Anodenspannung aus der Tabelle. Außerhalb des Bereichs wird der Randwert gehalten.
    pub fn plate_voltage(&self, ug: f64) -> f64 {
        self.table.lookup(ug)
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn plate_current_is_zero_without_plate_voltage_and_rises_with_grid() {
        let t = KorenParams::GENERIC_HIGH_MU;
        assert_eq!(t.plate_current(0.0, 0.0), 0.0);
        let low = t.plate_current(200.0, -3.0);
        let high = t.plate_current(200.0, -1.0);
        assert!(high > low && low > 0.0);
    }

    /// Typische Daten: etwa 1 mA bei 250 V und −2 V Gitterspannung.
    #[test]
    fn plate_current_matches_datasheet_order_of_magnitude() {
        let ia = KorenParams::GENERIC_HIGH_MU.plate_current(250.0, -2.0);
        assert!((ia - 0.00095).abs() < 0.0002, "{ia}");
    }

    #[test]
    fn working_point_lies_on_the_load_line() {
        let s = TriodeStage::new(StageParams::generic());
        let p = s.params();
        let ia = p.tube.plate_current(s.quiescent_ua, p.bias);
        let line = (p.supply - s.quiescent_ua) / p.load;
        assert!((ia - line).abs() < 1e-9, "{ia} gegen {line}");
        assert!(s.quiescent_ua > 50.0 && s.quiescent_ua < 220.0, "{}", s.quiescent_ua);
    }

    #[test]
    fn stage_inverts_and_amplifies() {
        let s = TriodeStage::new(StageParams::generic());
        assert!(s.gain < -30.0 && s.gain > -100.0, "{}", s.gain);
    }

    #[test]
    fn table_agrees_with_exact_solution() {
        let s = TriodeStage::new(StageParams::generic());
        let mut worst = 0.0f64;
        for i in 0..2000 {
            let ug = -6.0 + 7.0 * (i as f64 + 0.37) / 2000.0;
            worst = worst.max((s.plate_voltage(ug) - s.plate_voltage_exact(ug)).abs());
        }
        assert!(worst < 1e-4, "{worst} V Abweichung");
    }
}
