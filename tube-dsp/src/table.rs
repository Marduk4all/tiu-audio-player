//! Gleichmäßig abgetastete Kennlinientabelle mit kubischer Interpolation.

#[derive(Debug, Clone)]
pub struct Table1D {
    min: f64,
    step: f64,
    values: Vec<f64>,
}

impl Table1D {
    /// Tastet `f` an `len` gleichmäßig verteilten Stellen zwischen `min` und `max` ab.
    pub fn build(min: f64, max: f64, len: usize, f: impl Fn(f64) -> f64) -> Self {
        let step = (max - min) / (len - 1) as f64;
        let values = (0..len).map(|i| f(min + i as f64 * step)).collect();
        Self { min, step, values }
    }

    /// Catmull-Rom-Interpolation; außerhalb des Bereichs wird der Randwert gehalten.
    pub fn lookup(&self, x: f64) -> f64 {
        let len = self.values.len();
        let pos = ((x - self.min) / self.step).clamp(0.0, (len - 1) as f64 - 1e-9);
        let i = pos as usize;
        let t = pos - i as f64;
        let at = |k: isize| self.values[k.clamp(0, len as isize - 1) as usize];
        let (p0, p1, p2, p3) = (at(i as isize - 1), at(i as isize), at(i as isize + 1), at(i as isize + 2));
        p1 + 0.5 * t * ((p2 - p0) + t * ((2.0 * p0 - 5.0 * p1 + 4.0 * p2 - p3) + t * (3.0 * (p1 - p2) + p3 - p0)))
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn interpolates_a_smooth_function_accurately() {
        let t = Table1D::build(-2.0, 2.0, 256, f64::sin);
        for i in 0..1000 {
            let x = -1.9 + 3.8 * i as f64 / 1000.0;
            assert!((t.lookup(x) - x.sin()).abs() < 1e-7, "x={x}");
        }
    }

    #[test]
    fn holds_edge_values_outside_the_range() {
        let t = Table1D::build(0.0, 1.0, 16, |x| x * x);
        assert!((t.lookup(-5.0) - 0.0).abs() < 1e-12);
        assert!((t.lookup(5.0) - 1.0).abs() < 1e-6);
    }
}
