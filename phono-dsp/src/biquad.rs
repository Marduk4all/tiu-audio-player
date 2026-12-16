//! Filter zweiter Ordnung (Direct Form I) mit Entwurf aus analogen Polynomen (bilineare Transformation).

use std::f64::consts::PI;

#[derive(Debug, Clone)]
pub struct Biquad {
    b: [f64; 3],
    a: [f64; 2],
    x: [f64; 2],
    y: [f64; 2],
}

impl Biquad {
    /// Durchlässig (Verstärkung 1).
    pub fn identity() -> Self {
        Self { b: [1.0, 0.0, 0.0], a: [0.0, 0.0], x: [0.0; 2], y: [0.0; 2] }
    }

    /// Aus dem analogen Übertragungsverhalten `n(s)/d(s)` (Koeffizienten in aufsteigenden Potenzen von s) mit
    /// `s = k (1 − z⁻¹)/(1 + z⁻¹)`. `k = 2·fs` ist die einfache bilineare Transformation; mit [`prewarp`] wird
    /// eine gewählte Frequenz exakt getroffen.
    pub fn from_analog(n: [f64; 3], d: [f64; 3], k: f64) -> Self {
        let poly = |p: [f64; 3]| [p[0] + p[1] * k + p[2] * k * k, 2.0 * (p[0] - p[2] * k * k), p[0] - p[1] * k + p[2] * k * k];
        let (nb, db) = (poly(n), poly(d));
        Self { b: [nb[0] / db[0], nb[1] / db[0], nb[2] / db[0]], a: [db[1] / db[0], db[2] / db[0]], x: [0.0; 2], y: [0.0; 2] }
    }

    /// Neue Koeffizienten übernehmen, ohne den Filterzustand zu löschen (Regler beim Abspielen).
    pub fn set_coeffs(&mut self, other: &Biquad) {
        self.b = other.b;
        self.a = other.a;
    }

    /// Wurzeln genau bei z = -1 (halbe Rechenrate) ein Stück ins Innere des Einheitskreises ziehen, in Zähler und
    /// Nenner. Ein Pol bei z = -1 klingt nie ab: Jeder Sprung im Signal regt dort eine Schwingung an, die für immer
    /// bleibt. (Die Schneidkennlinie als Umkehrung der Entzerrung hat zwangsläufig so einen Pol.) Nullstelle und Pol
    /// wandern gemeinsam, so dass sich eine Kette und ihre Umkehrung weiter exakt aufheben.
    pub fn damp_nyquist(&mut self, rho: f64) {
        fn damp(p: [f64; 3], rho: f64) -> [f64; 3] {
            // p(u) = c0 + c1·u + c2·u² mit u = 1/z; Wurzel bei z = -1 heißt p(-1) = 0, dann p = (1 + u)(c0 + c2·u).
            if (p[0] - p[1] + p[2]).abs() > 1e-9 * (p[0].abs() + p[1].abs() + p[2].abs()) {
                return p;
            }
            if (p[2] - p[0]).abs() < 1e-9 * p[0].abs() {
                return [p[0], 2.0 * rho * p[0], rho * rho * p[0]]; // doppelte Wurzel bei -1
            }
            [p[0], rho * p[0] + p[2], rho * p[2]]
        }
        self.b = damp(self.b, rho);
        let a = damp([1.0, self.a[0], self.a[1]], rho);
        self.a = [a[1], a[2]];
    }

    /// Verstärkung `g` hinzurechnen.
    pub fn scale(&mut self, g: f64) {
        self.b.iter_mut().for_each(|v| *v *= g);
    }

    /// Umkehrfilter (Zähler und Nenner getauscht). Nur sinnvoll, wenn `b[0]` nicht null ist und die Nullstellen
    /// im Einheitskreis liegen; hier immer der Fall.
    pub fn inverse(&self) -> Self {
        let b0 = self.b[0];
        Self { b: [1.0 / b0, self.a[0] / b0, self.a[1] / b0], a: [self.b[1] / b0, self.b[2] / b0], x: [0.0; 2], y: [0.0; 2] }
    }

    #[inline]
    pub fn process(&mut self, x: f64) -> f64 {
        let y = self.b[0] * x + self.b[1] * self.x[0] + self.b[2] * self.x[1] - self.a[0] * self.y[0] - self.a[1] * self.y[1];
        self.x[1] = self.x[0];
        self.x[0] = x;
        self.y[1] = self.y[0];
        self.y[0] = y;
        y
    }

    pub fn reset(&mut self) {
        self.x = [0.0; 2];
        self.y = [0.0; 2];
    }

    /// Komplexer Frequenzgang (Real-, Imaginärteil) bei `f` Hz für Abtastrate `fs`.
    pub fn response(&self, f: f64, fs: f64) -> (f64, f64) {
        let w = 2.0 * PI * f / fs;
        let (c1, s1, c2, s2) = (w.cos(), w.sin(), (2.0 * w).cos(), (2.0 * w).sin());
        let (nr, ni) = (self.b[0] + self.b[1] * c1 + self.b[2] * c2, -(self.b[1] * s1 + self.b[2] * s2));
        let (dr, di) = (1.0 + self.a[0] * c1 + self.a[1] * c2, -(self.a[0] * s1 + self.a[1] * s2));
        let q = dr * dr + di * di;
        ((nr * dr + ni * di) / q, (ni * dr - nr * di) / q)
    }

    /// Aufteilung für implizite Rechnung: Der nächste Ausgang ist `b0·x + rest`.
    #[inline]
    pub fn split(&self) -> (f64, f64) {
        (self.b[0], self.b[1] * self.x[0] + self.b[2] * self.x[1] - self.a[0] * self.y[0] - self.a[1] * self.y[1])
    }

    /// Betrag des Frequenzgangs bei `f` Hz für Abtastrate `fs`.
    pub fn magnitude(&self, f: f64, fs: f64) -> f64 {
        let w = 2.0 * PI * f / fs;
        let (c1, s1, c2, s2) = (w.cos(), w.sin(), (2.0 * w).cos(), (2.0 * w).sin());
        let num = ((self.b[0] + self.b[1] * c1 + self.b[2] * c2).powi(2) + (self.b[1] * s1 + self.b[2] * s2).powi(2)).sqrt();
        let den = ((1.0 + self.a[0] * c1 + self.a[1] * c2).powi(2) + (self.a[0] * s1 + self.a[1] * s2).powi(2)).sqrt();
        num / den
    }
}

/// Konstante `k` der bilinearen Transformation, bei der die analoge Frequenz `f` (Hz) exakt abgebildet wird.
pub fn prewarp(f: f64, fs: f64) -> f64 {
    let w = 2.0 * PI * f;
    w / (w / (2.0 * fs)).tan()
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn prewarped_first_order_lowpass_is_3db_down_at_its_corner() {
        let fs = 192_000.0;
        let tau = 75e-6;
        let fc = 1.0 / (2.0 * PI * tau);
        let f = Biquad::from_analog([1.0, 0.0, 0.0], [1.0, tau, 0.0], prewarp(fc, fs));
        let db = 20.0 * f.magnitude(fc, fs).log10();
        assert!((db + 3.0103).abs() < 1e-6, "{db}");
        assert!((f.magnitude(10.0, fs) - 1.0).abs() < 1e-4);
    }

    #[test]
    fn inverse_cancels_exactly() {
        let fs = 192_000.0;
        let f = Biquad::from_analog([1.0, 3.18e-4, 0.0], [1.0, 0.0, 0.0], prewarp(500.0, fs));
        let inv = f.inverse();
        for freq in [20.0, 500.0, 5000.0, 20000.0, 70000.0] {
            let p = f.magnitude(freq, fs) * inv.magnitude(freq, fs);
            assert!((p - 1.0).abs() < 1e-9, "{freq}: {p}");
        }
        // Zeitbereich: Hintereinanderschaltung gibt den Eingang zurück
        let (mut a, mut b) = (f.clone(), inv);
        for i in 0..2000 {
            let x = (i as f64 * 0.05).sin();
            let y = b.process(a.process(x));
            assert!((y - x).abs() < 1e-9, "{i}");
        }
    }
}
