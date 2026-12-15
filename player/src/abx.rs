//! ABX-Blindtest: A und B sind zwei Varianten (hier: ohne und mit Röhrenmodell), X ist bei jedem
//! Durchgang zufällig eine davon. Die Testperson darf beliebig zwischen A, B und X wechseln und
//! muss am Ende raten, ob X gleich A oder gleich B ist. Erst nach der Auswertung wird gezeigt, was
//! richtig war. Aus der Trefferzahl folgt, wie wahrscheinlich sie durch reines Raten entstanden wäre.

/// Variante, die gerade zu hören ist.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum Listen {
    A,
    B,
    X,
}

/// Was X in einem Durchgang ist.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum Is {
    A,
    B,
}

/// Kleiner Zufallsgenerator (xorshift64*), damit kein weiteres Paket nötig ist.
#[derive(Debug, Clone)]
struct Rng(u64);

impl Rng {
    fn next(&mut self) -> u64 {
        self.0 ^= self.0 >> 12;
        self.0 ^= self.0 << 25;
        self.0 ^= self.0 >> 27;
        self.0.wrapping_mul(0x2545_F491_4F6C_DD1D)
    }
}

#[derive(Debug, Clone)]
pub struct Abx {
    trials: usize,
    done: usize,
    correct: usize,
    x: Is,
    rng: Rng,
    /// Verlauf der Antworten (richtig oder falsch); erst nach dem Ende sichtbar.
    history: Vec<bool>,
}

impl Abx {
    /// `trials` Durchgänge; `seed` bestimmt die Zufallsreihe (im Programm aus der Uhr).
    pub fn new(trials: usize, seed: u64) -> Self {
        let mut rng = Rng(seed | 1);
        for _ in 0..4 {
            rng.next();
        }
        let x = Self::draw(&mut rng);
        Self { trials: trials.max(1), done: 0, correct: 0, x, rng, history: Vec::new() }
    }

    fn draw(rng: &mut Rng) -> Is {
        if rng.next() >> 63 == 0 { Is::A } else { Is::B }
    }

    pub fn trials(&self) -> usize {
        self.trials
    }

    pub fn done(&self) -> usize {
        self.done
    }

    pub fn finished(&self) -> bool {
        self.done >= self.trials
    }

    /// Welche Variante bei `listen` tatsächlich spielt (`false` = A, `true` = B).
    pub fn plays_b(&self, listen: Listen) -> bool {
        match listen {
            Listen::A => false,
            Listen::B => true,
            Listen::X => self.x == Is::B,
        }
    }

    /// Antwort der Testperson; startet danach den nächsten Durchgang mit neu gezogenem X.
    /// Nach dem Ende ändert sich nichts mehr.
    pub fn answer(&mut self, guess: Is) {
        if self.finished() {
            return;
        }
        let ok = guess == self.x;
        self.correct += ok as usize;
        self.history.push(ok);
        self.done += 1;
        self.x = Self::draw(&mut self.rng);
    }

    /// Richtige Antworten bisher (erst nach dem Ende anzeigen).
    pub fn correct(&self) -> usize {
        self.correct
    }

    pub fn history(&self) -> &[bool] {
        &self.history
    }

    /// Wahrscheinlichkeit, bei reinem Raten mindestens so viele Treffer zu haben (einseitig).
    pub fn p_value(&self) -> f64 {
        p_value(self.correct, self.done)
    }
}

/// Einseitiger Binomialtest: P(X ≥ k) bei n Versuchen mit Trefferwahrscheinlichkeit ½.
pub fn p_value(k: usize, n: usize) -> f64 {
    if n == 0 || k == 0 {
        return 1.0;
    }
    let mut sum = 0.0;
    let mut c = 1.0f64; // C(n, 0)
    for i in 0..=n {
        if i >= k {
            sum += c;
        }
        c = c * (n - i) as f64 / (i + 1) as f64;
    }
    sum / 2f64.powi(n as i32)
}

/// Einordnung für die Anzeige.
pub fn verdict(p: f64) -> &'static str {
    if p < 0.01 {
        crate::i18n::t("Sehr deutlich: Du hörst den Unterschied (p unter 1 %).", "Very clear: you hear the difference (p below 1 %).")
    } else if p < 0.05 {
        crate::i18n::t("Wahrscheinlich hörbar (p unter 5 %).", "Probably audible (p below 5 %).")
    } else if p < 0.2 {
        crate::i18n::t("Unklar: Das Ergebnis liegt nahe am Raten. Mehr Durchgänge würden helfen.", "Unclear: the result is close to guessing. More rounds would help.")
    } else {
        crate::i18n::t("Kein hörbarer Unterschied nachgewiesen: Das Ergebnis ist von Raten nicht zu unterscheiden.", "No audible difference shown: the result cannot be told from guessing.")
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn p_value_matches_known_binomial_tails() {
        assert!((p_value(10, 10) - 1.0 / 1024.0).abs() < 1e-12);
        assert!((p_value(16, 16) - 1.0 / 65536.0).abs() < 1e-15);
        // 12 von 16 Treffern: (1820 + 560 + 120 + 16 + 1) / 65536
        assert!((p_value(12, 16) - 2517.0 / 65536.0).abs() < 1e-9, "{}", p_value(12, 16));
        assert_eq!(p_value(0, 8), 1.0);
        assert!((p_value(4, 8) - 163.0 / 256.0).abs() < 1e-12);
        assert_eq!(p_value(0, 0), 1.0);
    }

    #[test]
    fn listening_maps_a_b_and_x() {
        let mut a = Abx::new(5, 7);
        assert!(!a.plays_b(Listen::A));
        assert!(a.plays_b(Listen::B));
        let x_is_b = a.plays_b(Listen::X);
        // X bleibt innerhalb eines Durchgangs gleich
        for _ in 0..10 {
            assert_eq!(a.plays_b(Listen::X), x_is_b);
        }
        a.answer(Is::A);
        assert_eq!(a.done(), 1);
    }

    #[test]
    fn answers_are_scored_against_the_hidden_x() {
        let mut a = Abx::new(20, 42);
        for _ in 0..20 {
            let truth = if a.plays_b(Listen::X) { Is::B } else { Is::A };
            a.answer(truth);
        }
        assert!(a.finished());
        assert_eq!(a.correct(), 20);
        assert!(a.history().iter().all(|&h| h));
        assert!(a.p_value() < 1e-5);
        // nach dem Ende zählt nichts mehr
        a.answer(Is::A);
        assert_eq!(a.done(), 20);
        assert_eq!(a.correct(), 20);
    }

    #[test]
    fn always_guessing_a_scores_near_half_and_x_is_balanced() {
        let mut a = Abx::new(2000, 123456789);
        let mut x_is_b = 0;
        for _ in 0..2000 {
            x_is_b += a.plays_b(Listen::X) as usize;
            a.answer(Is::A);
        }
        let frac = a.correct() as f64 / 2000.0;
        assert!((frac - 0.5).abs() < 0.05, "{frac}");
        assert!((x_is_b as f64 / 2000.0 - 0.5).abs() < 0.05);
    }

    #[test]
    fn different_seeds_give_different_sequences() {
        let seq = |seed| {
            let mut a = Abx::new(32, seed);
            (0..32).map(|_| {
                let b = a.plays_b(Listen::X);
                a.answer(Is::A);
                b
            }).collect::<Vec<_>>()
        };
        assert_ne!(seq(1), seq(2));
        assert_eq!(seq(5), seq(5));
    }

    #[test]
    fn verdict_thresholds() {
        crate::i18n::set(crate::i18n::Lang::De);
        assert!(verdict(0.001).contains("Sehr deutlich"));
        assert!(verdict(0.03).contains("Wahrscheinlich"));
        assert!(verdict(0.1).contains("Unklar"));
        assert!(verdict(0.5).contains("Kein hörbarer"));
        crate::i18n::set(crate::i18n::Lang::En);
        assert!(verdict(0.001).contains("Very clear"));
        assert!(verdict(0.5).contains("No audible"));
    }
}
