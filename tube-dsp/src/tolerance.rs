//! Bauteiltoleranz: Jeder Kanal bekommt leicht andere Werte, wie bei echten Bauteilen.
//!
//! Die Streuung ist reproduzierbar: Dieselbe Toleranz und derselbe Startwert (`seed`) ergeben
//! dieselben Werte. Ein anderer Startwert entspricht einem anderen Röhren- und Bauteilsatz.
//! Bei Toleranz 0 sind beide Kanäle bitgleich.

/// Stärke der Streuung (0 bis 1) und Startwert des Zufallsgenerators.
///
/// Bei `amount = 1` gelten die typischen Streubreiten (1 σ): Röhren-Verstärkungsfaktor 4 %,
/// Steilheit 8 %, Widerstände und Betriebsspannung 2,5 %, Gittervorspannung 5 %,
/// Koppelkondensatoren 10 %, Übertrager-Eckfrequenzen 8 %, Ausgangswiderstand 5 %.
#[derive(Debug, Clone, Copy, PartialEq)]
pub struct Tolerance {
    pub amount: f64,
    pub seed: u64,
    /// Röhrenalter von 0 (neu) bis 1 (am Ende der Lebensdauer): Emission und Steilheit lassen nach.
    pub age: f64,
}

impl Tolerance {
    /// Keine Streuung: beide Kanäle sind identisch.
    pub const NONE: Self = Self { amount: 0.0, seed: 0, age: 0.0 };

    pub fn new(amount: f64, seed: u64) -> Self {
        Self { amount: amount.clamp(0.0, 1.0), seed, age: 0.0 }
    }

    /// Mit Röhrenalter (0 bis 1).
    pub fn with_age(self, age: f64) -> Self {
        Self { age: age.clamp(0.0, 1.0), ..self }
    }
}

/// Zufallsquelle für die Streuung eines Kanals (SplitMix64, normalverteilt, bei ±2 σ begrenzt).
pub struct Jitter {
    amount: f64,
    state: u64,
    age: f64,
}

impl Jitter {
    /// Streuung für `channel` (0 = links, 1 = rechts).
    pub fn new(tolerance: Tolerance, channel: usize) -> Self {
        let mut j = Self { amount: tolerance.amount.clamp(0.0, 1.0), state: tolerance.seed ^ 0x9E37_79B9_7F4A_7C15u64.wrapping_mul(channel as u64 + 1), age: tolerance.age.clamp(0.0, 1.0) };
        // Einlaufen, damit ähnliche Startwerte unterschiedliche Folgen ergeben
        for _ in 0..4 {
            j.next_u64();
        }
        j
    }

    /// Keine Streuung (Nennwerte).
    pub fn off() -> Self {
        Self::new(Tolerance::NONE, 0)
    }

    fn next_u64(&mut self) -> u64 {
        self.state = self.state.wrapping_add(0x9E37_79B9_7F4A_7C15);
        let mut z = self.state;
        z = (z ^ (z >> 30)).wrapping_mul(0xBF58_476D_1CE4_E5B9);
        z = (z ^ (z >> 27)).wrapping_mul(0x94D0_49BB_1331_11EB);
        z ^ (z >> 31)
    }

    fn uniform(&mut self) -> f64 {
        ((self.next_u64() >> 11) as f64 + 0.5) / (1u64 << 53) as f64
    }

    /// Standardnormalverteilte Zahl, bei ±2 begrenzt. Verbraucht immer zwei Zufallszahlen,
    /// damit die Folge nicht von der Stärke abhängt.
    fn normal(&mut self) -> f64 {
        let (u1, u2) = (self.uniform(), self.uniform());
        ((-2.0 * u1.ln()).sqrt() * (2.0 * std::f64::consts::PI * u2).cos()).clamp(-2.0, 2.0)
    }

    /// Faktor nahe 1 für einen relativen Wert mit Streubreite `sigma` (zum Beispiel 0,05 = 5 %).
    pub fn factor(&mut self, sigma: f64) -> f64 {
        1.0 + self.amount * sigma * self.normal()
    }

    /// Alterung einer Röhre: Faktoren für Verstärkungsfaktor, Steilheitsmaß `kg1` (größer = weniger Strom) und
    /// Ruhestrom. Bei Alter 0 genau 1 und ohne Zufallszahl; sonst altert jede Röhre unterschiedlich schnell.
    pub fn aging(&mut self) -> (f64, f64, f64) {
        if self.age <= 0.0 {
            return (1.0, 1.0, 1.0);
        }
        let w = 0.6 + 0.8 * self.uniform();
        let a = self.age * w;
        (1.0 - 0.05 * a, 1.0 + 0.5 * a, 1.0 - 0.3 * a)
    }

    /// Additive Abweichung mit Streubreite `sigma` (in der Einheit des Werts).
    pub fn offset(&mut self, sigma: f64) -> f64 {
        self.amount * sigma * self.normal()
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn zero_amount_gives_exact_nominal_values() {
        let mut j = Jitter::new(Tolerance::new(0.0, 42), 1);
        for _ in 0..100 {
            assert_eq!(j.factor(0.2), 1.0);
            assert_eq!(j.offset(0.5), 0.0);
        }
    }

    #[test]
    fn same_seed_repeats_and_other_seed_or_channel_differs() {
        let draw = |seed, ch| {
            let mut j = Jitter::new(Tolerance::new(1.0, seed), ch);
            (0..8).map(|_| j.factor(0.1)).collect::<Vec<_>>()
        };
        assert_eq!(draw(7, 0), draw(7, 0));
        assert_ne!(draw(7, 0), draw(8, 0));
        assert_ne!(draw(7, 0), draw(7, 1));
    }

    #[test]
    fn values_are_normal_and_limited_to_two_sigma() {
        let mut j = Jitter::new(Tolerance::new(1.0, 1), 0);
        let xs: Vec<f64> = (0..20000).map(|_| j.factor(0.1) - 1.0).collect();
        let mean = xs.iter().sum::<f64>() / xs.len() as f64;
        let sd = (xs.iter().map(|x| (x - mean).powi(2)).sum::<f64>() / xs.len() as f64).sqrt();
        assert!(mean.abs() < 0.005, "Mittelwert {mean}");
        assert!(sd > 0.08 && sd < 0.1, "Streuung {sd} (Begrenzung bei 2 σ senkt sie leicht unter 0,1)");
        assert!(xs.iter().all(|x| x.abs() <= 0.2 + 1e-12));
    }

    #[test]
    fn amount_scales_the_deviation_linearly() {
        let mut a = Jitter::new(Tolerance::new(1.0, 5), 0);
        let mut b = Jitter::new(Tolerance::new(0.5, 5), 0);
        for _ in 0..50 {
            let (x, y) = (a.factor(0.1) - 1.0, b.factor(0.1) - 1.0);
            assert!((x * 0.5 - y).abs() < 1e-12);
        }
    }
}
