//! Röhrenmodelle. Jede Röhre liefert ihren Anodenstrom aus Anoden- und Gitterspannung.
//!
//! Weitere Röhrentypen (zum Beispiel Pentoden mit fester Schirmgitterspannung)
//! werden als weitere Implementierungen des Traits [`Tube`] ergänzt.

/// Eine Röhre als reine Rechenvorschrift.
pub trait Tube: Send + Sync {
    /// Anodenstrom in Ampere bei Anodenspannung `ua` und Gitterspannung `ug` (Volt gegen Kathode).
    fn plate_current(&self, ua: f64, ug: f64) -> f64;
}

/// Parameter der Koren-Gleichung für Trioden.
#[derive(Debug, Clone, Copy, PartialEq)]
pub struct KorenParams {
    pub mu: f64,
    pub ex: f64,
    pub kg1: f64,
    pub kp: f64,
    pub kvb: f64,
}

impl KorenParams {
    /// Generische Doppeltriode mit hohem Verstärkungsfaktor (Werte wie für 12AX7 üblich).
    pub const GENERIC_HIGH_MU: Self = Self { mu: 100.0, ex: 1.4, kg1: 1060.0, kp: 600.0, kvb: 300.0 };
}

impl Tube for KorenParams {
    fn plate_current(&self, ua: f64, ug: f64) -> f64 {
        let ua = ua.max(0.0);
        let inner = self.kp * (1.0 / self.mu + ug / (self.kvb + ua * ua).sqrt());
        // ln(1 + e^x), numerisch stabil für große x
        let softplus = if inner > 30.0 { inner } else { inner.exp().ln_1p() };
        let e1 = ua / self.kp * softplus;
        if e1 <= 0.0 { 0.0 } else { 2.0 * e1.powf(self.ex) / self.kg1 }
    }
}
