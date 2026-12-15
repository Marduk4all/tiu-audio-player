//! Einfache Filter in doppelter Genauigkeit.

use std::f64::consts::PI;

/// Biquad (RBJ-Kochbuch), Direct Form I.
#[derive(Debug, Clone)]
pub struct Biquad {
    b0: f64,
    b1: f64,
    b2: f64,
    a1: f64,
    a2: f64,
    x1: f64,
    x2: f64,
    y1: f64,
    y2: f64,
}

impl Biquad {
    fn from_coeffs(b0: f64, b1: f64, b2: f64, a0: f64, a1: f64, a2: f64) -> Self {
        Self { b0: b0 / a0, b1: b1 / a0, b2: b2 / a0, a1: a1 / a0, a2: a2 / a0, x1: 0.0, x2: 0.0, y1: 0.0, y2: 0.0 }
    }

    pub fn highpass(fs: f64, f0: f64, q: f64) -> Self {
        let w = 2.0 * PI * f0 / fs;
        let (s, c) = w.sin_cos();
        let alpha = s / (2.0 * q);
        Self::from_coeffs((1.0 + c) / 2.0, -(1.0 + c), (1.0 + c) / 2.0, 1.0 + alpha, -2.0 * c, 1.0 - alpha)
    }

    /// Bandpass mit Verstärkung 1 bei der Mittenfrequenz `f0` und Güte `q`.
    pub fn bandpass(fs: f64, f0: f64, q: f64) -> Self {
        let w = 2.0 * PI * f0 / fs;
        let (s, c) = w.sin_cos();
        let alpha = s / (2.0 * q);
        Self::from_coeffs(alpha, 0.0, -alpha, 1.0 + alpha, -2.0 * c, 1.0 - alpha)
    }

    /// Ändert Grenzfrequenz und Güte, ohne den Filterzustand zu löschen.
    pub fn set_lowpass(&mut self, fs: f64, f0: f64, q: f64) {
        let new = Self::lowpass(fs, f0, q);
        (self.b0, self.b1, self.b2, self.a1, self.a2) = (new.b0, new.b1, new.b2, new.a1, new.a2);
    }

    pub fn lowpass(fs: f64, f0: f64, q: f64) -> Self {
        let w = 2.0 * PI * f0 / fs;
        let (s, c) = w.sin_cos();
        let alpha = s / (2.0 * q);
        Self::from_coeffs((1.0 - c) / 2.0, 1.0 - c, (1.0 - c) / 2.0, 1.0 + alpha, -2.0 * c, 1.0 - alpha)
    }

    #[inline]
    pub fn process(&mut self, x: f64) -> f64 {
        let y = self.b0 * x + self.b1 * self.x1 + self.b2 * self.x2 - self.a1 * self.y1 - self.a2 * self.y2;
        self.x2 = self.x1;
        self.x1 = x;
        self.y2 = self.y1;
        self.y1 = y;
        y
    }

    /// Ausgang für den Eingang `x`, ohne den Filterzustand zu verändern.
    #[inline]
    pub fn peek(&self, x: f64) -> f64 {
        self.b0 * x + self.b1 * self.x1 + self.b2 * self.x2 - self.a1 * self.y1 - self.a2 * self.y2
    }

    pub fn reset(&mut self) {
        self.x1 = 0.0;
        self.x2 = 0.0;
        self.y1 = 0.0;
        self.y2 = 0.0;
    }
}

/// RC-Hochpass erster Ordnung (Koppelkondensator mit Gitterableitwiderstand).
#[derive(Debug, Clone)]
pub struct OnePoleHighpass {
    alpha: f64,
    x1: f64,
    y1: f64,
}

impl OnePoleHighpass {
    pub fn new(fs: f64, f0: f64) -> Self {
        let rc = 1.0 / (2.0 * PI * f0);
        let dt = 1.0 / fs;
        Self { alpha: rc / (rc + dt), x1: 0.0, y1: 0.0 }
    }

    #[inline]
    pub fn process(&mut self, x: f64) -> f64 {
        let y = self.alpha * (self.y1 + x - self.x1);
        self.x1 = x;
        self.y1 = y;
        y
    }

    pub fn reset(&mut self) {
        self.x1 = 0.0;
        self.y1 = 0.0;
    }
}

/// RC-Tiefpass erster Ordnung (Röhren- und Streukapazität gegen den Quellwiderstand), bilinear mit exakter Grenzfrequenz.
#[derive(Debug, Clone)]
pub struct OnePoleLowpass {
    g: f64,
    s: f64,
}

impl OnePoleLowpass {
    /// Grenzfrequenz `f0` bei Abtastrate `fs`; sehr hohe Grenzen ergeben einen durchlässigen Filter.
    pub fn new(fs: f64, f0: f64) -> Self {
        let mut f = Self { g: 1.0, s: 0.0 };
        f.set_corner(fs, f0);
        f
    }

    pub fn set_corner(&mut self, fs: f64, f0: f64) {
        self.g = if f0.is_finite() && f0 > 0.0 {
            let t = (PI * (f0 / fs).min(0.49)).tan();
            t / (1.0 + t)
        } else {
            1.0
        };
    }

    #[inline]
    pub fn process(&mut self, x: f64) -> f64 {
        let v = (x - self.s) * self.g;
        let y = v + self.s;
        self.s = y + v;
        y
    }

    /// Ausgang für den Eingang `x`, ohne den Filterzustand zu verändern.
    #[inline]
    pub fn peek(&self, x: f64) -> f64 {
        (x - self.s) * self.g + self.s
    }

    pub fn reset(&mut self) {
        self.s = 0.0;
    }
}
