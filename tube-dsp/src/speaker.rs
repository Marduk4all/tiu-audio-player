//! Lautsprecher als Last am Verstärkerausgang.
//!
//! Ein Verstärker mit Ausgangswiderstand `R` und ein Lautsprecher mit der Impedanz `Z(f)` bilden
//! einen Spannungsteiler: Die Spannung am Lautsprecher ist `Z / (Z + R)` mal der Leerlaufspannung.
//! Verläuft `Z` über der Frequenz (Bassresonanz, ansteigende Schwingspulen-Induktivität), ändert
//! sich damit der Frequenzgang. Ein niederohmiger Verstärker (R ≈ 0) merkt davon nichts.
//!
//! Vereinfachtes Lautsprechermodell: Gleichstromwiderstand `Re` in Reihe mit der Schwingspulen-
//! Induktivität `Le` und einem parallelen Resonanzkreis (mechanische Resonanz bei `fs` mit
//! Güte `Qms`). Gehäuse und Abstrahlung sind nicht modelliert.
//!
//! Dazu kommen optional eine Zweiwege-Weiche (Tiefpass vor dem Tieftöner, Hochpass vor dem Hochtöner,
//! beide zweiter Ordnung, parallel an der Box) und ein Lautsprecherkabel (Widerstand und Induktivität in
//! Reihe, Kapazität parallel zur Box). Berechnet wird nur die Spannung an den Klemmen der Box, also der
//! Einfluss der Last auf den Pegel; der Schallweg und das Zusammenspiel der Wege sind nicht modelliert.
//!
//! Das Filter entsteht aus der rationalen Übertragungsfunktion der ganzen Schaltung: Ihre Nullstellen und
//! Pole werden berechnet, mit der Bilinear-Transformation in die z-Ebene abgebildet und als Kette von
//! Biquads aufgebaut (bei hoher Ordnung und Polen dicht bei z = 1 ist eine einzelne Differenzengleichung
//! numerisch nicht brauchbar). Es läuft wie die übrigen Stufen mit der überabgetasteten Rate.

use std::f64::consts::PI;

use crate::stage::Stage;

/// Kennwerte eines Lautsprechers.
#[derive(Debug, Clone, Copy, PartialEq)]
pub struct SpeakerParams {
    /// Gleichstromwiderstand der Schwingspule in Ohm.
    pub re: f64,
    /// Induktivität der Schwingspule in Millihenry.
    pub le_mh: f64,
    /// Resonanzfrequenz in Hz.
    pub fs_hz: f64,
    /// Mechanische Güte der Resonanz.
    pub qms: f64,
    /// Impedanzmaximum bei der Resonanz in Ohm.
    pub zmax: f64,
}

impl SpeakerParams {
    pub fn validate(&self) -> Result<(), String> {
        for (name, v) in [("re", self.re), ("le_mh", self.le_mh), ("fs_hz", self.fs_hz), ("qms", self.qms)] {
            if !(v.is_finite() && v > 0.0) {
                return Err(format!("Lautsprecher: {name} muss größer als 0 sein"));
            }
        }
        if !(self.zmax.is_finite() && self.zmax > self.re) {
            return Err("Lautsprecher: zmax muss größer als re sein".into());
        }
        Ok(())
    }

    /// Ersatzschaltbild des Resonanzkreises: (Rp, L, C).
    fn resonator(&self) -> (f64, f64, f64) {
        let rp = self.zmax - self.re;
        let ws = 2.0 * PI * self.fs_hz;
        let l = rp / (ws * self.qms);
        let c = 1.0 / (ws * ws * l);
        (rp, l, c)
    }

    /// Betrag der Impedanz in Ohm bei `f` Hz.
    pub fn impedance(&self, f: f64) -> f64 {
        let (r, x) = self.impedance_complex(f);
        r.hypot(x)
    }

    /// Impedanz als (Realteil, Imaginärteil) in Ohm bei `f` Hz.
    pub fn impedance_complex(&self, f: f64) -> (f64, f64) {
        let (rp, l, c) = self.resonator();
        let w = 2.0 * PI * f;
        // Y = 1/Rp + 1/(jwL) + jwC  →  Zm = 1/Y
        let (yr, yi) = (1.0 / rp, w * c - 1.0 / (w * l));
        let d = yr * yr + yi * yi;
        let (zr, zi) = (yr / d, -yi / d);
        (self.re + zr, w * self.le_mh * 1e-3 + zi)
    }

    /// Betrag des Spannungsteilers `Z / (Z + R)` in dB bei `f` Hz, bezogen auf 1 kHz.
    pub fn divider_db(&self, f: f64, r_out: f64) -> f64 {
        let at = |f: f64| {
            let (r, x) = self.impedance_complex(f);
            20.0 * (r.hypot(x) / (r + r_out).hypot(x)).log10()
        };
        at(f) - at(1000.0)
    }
}

/// Zweiwege-Weiche: Tieftöner hinter einem Tiefpass (Spule in Reihe, Kondensator parallel zum Treiber),
/// Hochtöner hinter einem Hochpass (Kondensator in Reihe, Spule parallel zum Treiber), beide Wege parallel.
#[derive(Debug, Clone, Copy, PartialEq)]
pub struct Crossover {
    /// Spule in Reihe zum Tieftöner in mH.
    pub woofer_series_mh: f64,
    /// Kondensator parallel zum Tieftöner in µF.
    pub woofer_shunt_uf: f64,
    /// Gleichstromwiderstand des Hochtöners in Ω und Induktivität seiner Schwingspule in µH.
    pub tweeter_re: f64,
    pub tweeter_le_uh: f64,
    /// Kondensator in Reihe zum Hochtöner in µF.
    pub tweeter_series_uf: f64,
    /// Spule parallel zum Hochtöner in mH.
    pub tweeter_shunt_mh: f64,
}

impl Crossover {
    pub fn validate(&self) -> Result<(), String> {
        let ok = |v: f64| v.is_finite() && v >= 0.0;
        if !(ok(self.woofer_series_mh) && ok(self.woofer_shunt_uf) && ok(self.tweeter_le_uh) && ok(self.tweeter_shunt_mh)) {
            return Err("Weiche: Spulen und Kondensatoren dürfen nicht negativ sein".into());
        }
        if !(self.tweeter_re.is_finite() && self.tweeter_re > 0.0 && self.tweeter_series_uf.is_finite() && self.tweeter_series_uf > 0.0) {
            return Err("Weiche: Hochtöner-Widerstand und Kondensator in Reihe müssen größer als 0 sein".into());
        }
        Ok(())
    }
}

/// Lautsprecherkabel: Schleifenwiderstand (Hin- und Rückleiter), Schleifeninduktivität und Kapazität zwischen den Leitern.
#[derive(Debug, Clone, Copy, PartialEq, Default)]
pub struct Cable {
    pub ohm: f64,
    pub uh: f64,
    pub pf: f64,
}

impl Cable {
    pub const IDEAL: Self = Self { ohm: 0.0, uh: 0.0, pf: 0.0 };
}

/// Auswahl an Kabeln mit ungefähren Werten (Kupfer; Induktivität und Kapazität nach üblichen Kabelbelägen).
pub const CABLES: [(&str, Cable); 5] = [
    ("Ideal (kein Kabel)", Cable::IDEAL),
    ("Lautsprecherkabel 2,5 mm², 3 m", Cable { ohm: 0.044, uh: 1.8, pf: 300.0 }),
    ("Klingeldraht 0,75 mm², 5 m", Cable { ohm: 0.25, uh: 3.5, pf: 350.0 }),
    ("Dünnes Kabel 0,2 mm², 10 m", Cable { ohm: 1.8, uh: 8.0, pf: 600.0 }),
    ("Schlechtes Kabel (oxidiert, 8 m)", Cable { ohm: 3.0, uh: 30.0, pf: 2000.0 }),
];

// ---- Komplexe Rechnung: unabhängiger Weg für den Betrag der Last (Anzeige und Gegenprobe) ----

#[derive(Debug, Clone, Copy)]
struct Cx(f64, f64);

impl Cx {
    fn add(self, o: Cx) -> Cx {
        Cx(self.0 + o.0, self.1 + o.1)
    }
    fn mul(self, o: Cx) -> Cx {
        Cx(self.0 * o.0 - self.1 * o.1, self.0 * o.1 + self.1 * o.0)
    }
    fn div(self, o: Cx) -> Cx {
        let d = o.0 * o.0 + o.1 * o.1;
        Cx((self.0 * o.0 + self.1 * o.1) / d, (self.1 * o.0 - self.0 * o.1) / d)
    }
    fn abs(self) -> f64 {
        self.0.hypot(self.1)
    }
    fn par(self, o: Cx) -> Cx {
        self.mul(o).div(self.add(o))
    }
}

/// Alle Bauteile zwischen Verstärkerausgang und Box.
#[derive(Debug, Clone, Copy, PartialEq)]
pub struct LoadNetwork {
    pub speaker: SpeakerParams,
    pub crossover: Option<Crossover>,
    pub cable: Cable,
    /// Ausgangswiderstand des Verstärkers in Ω (nach Gegenkopplung).
    pub r_out: f64,
}

impl LoadNetwork {
    /// Impedanz der Last (Box mit Weiche, mit Kabelkapazität) in Ω bei `f` Hz.
    pub fn load_impedance(&self, f: f64) -> (f64, f64) {
        let w = 2.0 * PI * f;
        let z = self.load_complex(w);
        (z.0, z.1)
    }

    fn load_complex(&self, w: f64) -> Cx {
        let (re, x) = self.speaker.impedance_complex(w / (2.0 * PI));
        let drv = Cx(re, x);
        let mut zl = match &self.crossover {
            None => drv,
            Some(c) => {
                let jw = Cx(0.0, w);
                // Tieftöner: Spule in Reihe, Kondensator parallel zum Treiber
                let mut woofer = drv;
                if c.woofer_shunt_uf > 0.0 {
                    woofer = woofer.par(Cx(1.0, 0.0).div(jw.mul(Cx(c.woofer_shunt_uf * 1e-6, 0.0))));
                }
                woofer = woofer.add(jw.mul(Cx(c.woofer_series_mh * 1e-3, 0.0)));
                // Hochtöner: Kondensator in Reihe, Spule parallel zum Treiber
                let mut tweeter = Cx(c.tweeter_re, w * c.tweeter_le_uh * 1e-6);
                if c.tweeter_shunt_mh > 0.0 {
                    tweeter = tweeter.par(jw.mul(Cx(c.tweeter_shunt_mh * 1e-3, 0.0)));
                }
                tweeter = tweeter.add(Cx(1.0, 0.0).div(jw.mul(Cx(c.tweeter_series_uf * 1e-6, 0.0))));
                woofer.par(tweeter)
            }
        };
        if self.cable.pf > 0.0 {
            zl = zl.par(Cx(1.0, 0.0).div(Cx(0.0, w * self.cable.pf * 1e-12)));
        }
        zl
    }

    /// Spannungsübertragung vom Verstärkerausgang (Leerlauf) zur Box bei `f` Hz als (Re, Im).
    pub fn transfer(&self, f: f64) -> (f64, f64) {
        let w = 2.0 * PI * f;
        let zl = self.load_complex(w);
        let zs = Cx(self.r_out + self.cable.ohm, w * self.cable.uh * 1e-6);
        let h = zl.div(zl.add(zs));
        (h.0, h.1)
    }

    /// Betrag der Übertragung in dB bei `f`, bezogen auf 1 kHz.
    pub fn response_db(&self, f: f64) -> f64 {
        let at = |f: f64| {
            let h = self.transfer(f);
            20.0 * Cx(h.0, h.1).abs().log10()
        };
        at(f) - at(1000.0)
    }

    /// Ob die Last den Pegel überhaupt verändert (Ausgangswiderstand oder Kabelreihenglieder).
    fn is_transparent(&self) -> bool {
        self.r_out <= 0.0 && self.cable.ohm <= 0.0 && self.cable.uh <= 0.0
    }
}

// ---- Rationale Übertragungsfunktion in s und Entwurf der Biquad-Kette ----

type Poly = Vec<f64>;

fn mul(a: &[f64], b: &[f64]) -> Poly {
    let mut out = vec![0.0; a.len() + b.len() - 1];
    for (i, x) in a.iter().enumerate() {
        for (j, y) in b.iter().enumerate() {
            out[i + j] += x * y;
        }
    }
    out
}

fn add(a: &[f64], b: &[f64]) -> Poly {
    let n = a.len().max(b.len());
    (0..n).map(|i| a.get(i).unwrap_or(&0.0) + b.get(i).unwrap_or(&0.0)).collect()
}

/// Rationale Funktion (Zähler, Nenner), beide aufsteigend in s.
type Rat = (Poly, Poly);

fn par(a: &Rat, b: &Rat) -> Rat {
    (mul(&a.0, &b.0), add(&mul(&a.0, &b.1), &mul(&b.0, &a.1)))
}

fn ser(a: &Rat, b: &Rat) -> Rat {
    (add(&mul(&a.0, &b.1), &mul(&b.0, &a.1)), mul(&a.1, &b.1))
}

fn resistor(r: f64) -> Rat {
    (vec![r], vec![1.0])
}
fn inductor(l: f64) -> Rat {
    (vec![0.0, l], vec![1.0])
}
fn capacitor(c: f64) -> Rat {
    (vec![1.0], vec![0.0, c])
}

impl LoadNetwork {
    /// Last als rationale Funktion der komplexen Frequenz `s`.
    fn load_rational(&self) -> Rat {
        let sp = &self.speaker;
        let (rp, l, c) = sp.resonator();
        let ze = [sp.re, sp.le_mh * 1e-3];
        let dm = vec![rp, l, l * c * rp];
        let nm = [0.0, l * rp];
        let drv: Rat = (add(&mul(&ze, &dm), &nm), dm);
        let mut zl = match &self.crossover {
            None => drv,
            Some(x) => {
                let mut woofer = drv;
                if x.woofer_shunt_uf > 0.0 {
                    woofer = par(&woofer, &capacitor(x.woofer_shunt_uf * 1e-6));
                }
                if x.woofer_series_mh > 0.0 {
                    woofer = ser(&inductor(x.woofer_series_mh * 1e-3), &woofer);
                }
                let mut tweeter = ser(&resistor(x.tweeter_re), &inductor(x.tweeter_le_uh * 1e-6));
                if x.tweeter_shunt_mh > 0.0 {
                    tweeter = par(&tweeter, &inductor(x.tweeter_shunt_mh * 1e-3));
                }
                tweeter = ser(&capacitor(x.tweeter_series_uf * 1e-6), &tweeter);
                par(&woofer, &tweeter)
            }
        };
        if self.cable.pf > 0.0 {
            zl = par(&zl, &capacitor(self.cable.pf * 1e-12));
        }
        zl
    }

    /// Übertragung H(s) = Zl / (Zl + Zs) als (Zähler, Nenner).
    fn rational(&self) -> Rat {
        let zl = self.load_rational();
        let zs: Poly = vec![self.r_out + self.cable.ohm, self.cable.uh * 1e-6];
        (zl.0.clone(), add(&zl.0, &mul(&zs, &zl.1)))
    }
}

/// Komplexe Zahl für die Wurzelsuche.
#[derive(Debug, Clone, Copy, PartialEq)]
struct C(f64, f64);

impl C {
    fn add(self, o: C) -> C {
        C(self.0 + o.0, self.1 + o.1)
    }
    fn sub(self, o: C) -> C {
        C(self.0 - o.0, self.1 - o.1)
    }
    fn mul(self, o: C) -> C {
        C(self.0 * o.0 - self.1 * o.1, self.0 * o.1 + self.1 * o.0)
    }
    fn div(self, o: C) -> C {
        let d = o.0 * o.0 + o.1 * o.1;
        C((self.0 * o.0 + self.1 * o.1) / d, (self.1 * o.0 - self.0 * o.1) / d)
    }
    fn abs(self) -> f64 {
        self.0.hypot(self.1)
    }
}

/// Wertet ein Polynom (aufsteigend) bei `x` aus; liefert auch die Ableitung.
fn horner(p: &[f64], x: C) -> (C, C) {
    let (mut v, mut d) = (C(0.0, 0.0), C(0.0, 0.0));
    for &c in p.iter().rev() {
        d = d.mul(x).add(v);
        v = v.mul(x).add(C(c, 0.0));
    }
    (v, d)
}

/// Entfernt Koeffizienten höchster Ordnung, die gegen die übrigen verschwinden.
fn trim(p: &mut Poly) {
    let max = p.iter().fold(0.0f64, |m, c| m.max(c.abs()));
    while p.len() > 1 && p[p.len() - 1].abs() <= 1e-13 * max {
        p.pop();
    }
}

/// Nullstellen eines Polynoms (Durand–Kerner, danach Newton-Nachbesserung).
fn roots(p: &[f64]) -> Vec<C> {
    let n = p.len() - 1;
    if n == 0 {
        return vec![];
    }
    let lead = p[n];
    let a: Vec<f64> = p.iter().map(|c| c / lead).collect();
    let radius = (0..n).map(|i| a[i].abs().powf(1.0 / (n - i) as f64)).fold(0.0f64, f64::max).max(1e-3);
    let mut z: Vec<C> = (0..n)
        .map(|k| {
            let ang = 2.0 * PI * k as f64 / n as f64 + 0.4;
            C(radius * ang.cos(), radius * ang.sin())
        })
        .collect();
    for _ in 0..2000 {
        let mut delta = 0.0f64;
        for i in 0..n {
            let (v, _) = horner(&a, z[i]);
            let mut den = C(1.0, 0.0);
            for j in 0..n {
                if j != i {
                    den = den.mul(z[i].sub(z[j]));
                }
            }
            if den.abs() == 0.0 {
                continue;
            }
            let step = v.div(den);
            z[i] = z[i].sub(step);
            delta = delta.max(step.abs() / (1.0 + z[i].abs()));
        }
        if delta < 1e-14 {
            break;
        }
    }
    for r in z.iter_mut() {
        for _ in 0..4 {
            let (v, d) = horner(&a, *r);
            if d.abs() > 0.0 {
                let step = v.div(d);
                if step.abs() <= 0.1 * (1.0 + r.abs()) {
                    *r = r.sub(step);
                }
            }
        }
    }
    z
}

/// Ein Biquad in direkter Form 2 (transponiert): y = b0·x + s1, mit z⁻¹-Koeffizienten.
#[derive(Debug, Clone, Copy, PartialEq)]
struct Section {
    b: [f64; 3],
    a: [f64; 2],
    s: [f64; 2],
}

impl Section {
    #[inline]
    fn process(&mut self, x: f64) -> f64 {
        let y = self.b[0] * x + self.s[0];
        self.s[0] = self.b[1] * x - self.a[0] * y + self.s[1];
        self.s[1] = self.b[2] * x - self.a[1] * y;
        y
    }

    fn magnitude(&self, w: f64) -> f64 {
        let (c1, s1, c2, s2) = (w.cos(), w.sin(), (2.0 * w).cos(), (2.0 * w).sin());
        let n = C(self.b[0] + self.b[1] * c1 + self.b[2] * c2, -(self.b[1] * s1 + self.b[2] * s2));
        let d = C(1.0 + self.a[0] * c1 + self.a[1] * c2, -(self.a[0] * s1 + self.a[1] * s2));
        n.abs() / d.abs()
    }
}

/// Faktoren 1 + c1·z⁻¹ + c2·z⁻² aus Wurzeln in der z-Ebene; sortiert nach dem Winkel.
fn factors(zs: &[C]) -> Vec<(f64, f64, f64)> {
    let mut out = Vec::new();
    let mut real: Vec<f64> = Vec::new();
    for z in zs {
        if z.1.abs() < 1e-7 * (1.0 + z.0.abs()) {
            real.push(z.0);
        } else if z.1 > 0.0 {
            let angle = z.1.atan2(z.0).abs();
            out.push((-2.0 * z.0, z.0 * z.0 + z.1 * z.1, angle));
        }
    }
    real.sort_by(|a, b| a.partial_cmp(b).unwrap());
    let mut it = real.chunks(2);
    while let Some(ch) = it.next() {
        match ch {
            [x, y] => out.push((-(x + y), x * y, if x + y >= 0.0 { 0.0 } else { PI })),
            [x] => out.push((-x, 0.0, if *x >= 0.0 { 0.0 } else { PI })),
            _ => {}
        }
    }
    out.sort_by(|a, b| a.2.partial_cmp(&b.2).unwrap());
    out
}

/// Baut die Biquad-Kette für `H(s) = num/den` bei der Rate `fs` mit Verstärkung 1 bei 1 kHz.
fn design_cascade(num: &[f64], den: &[f64], fs: f64) -> Result<Vec<Section>, String> {
    // s = ω0·p, damit die Koeffizienten ähnlich groß werden
    let w0 = 2.0 * PI * 1000.0;
    let scale = |p: &[f64]| -> Poly { p.iter().enumerate().map(|(i, c)| c * w0.powi(i as i32)).collect() };
    let (mut n, mut d) = (scale(num), scale(den));
    trim(&mut n);
    trim(&mut d);
    if n.len() > d.len() {
        return Err("Lastnetzwerk: Zähler hat höhere Ordnung als der Nenner".into());
    }
    let k = 2.0 * fs;
    let to_z = |r: C| {
        let s = C(r.0 * w0 / k, r.1 * w0 / k);
        C(1.0, 0.0).add(s).div(C(1.0, 0.0).sub(s))
    };
    let poles: Vec<C> = roots(&d).into_iter().map(to_z).collect();
    if poles.iter().any(|p| p.abs() >= 1.0) {
        return Err("Lastnetzwerk: instabile Pole".into());
    }
    let mut zeros: Vec<C> = roots(&n).into_iter().map(to_z).collect();
    while zeros.len() < poles.len() {
        zeros.push(C(-1.0, 0.0)); // Nullstellen bei s = ∞
    }
    let (pf, zf) = (factors(&poles), factors(&zeros));
    if pf.len() != zf.len() {
        return Err("Lastnetzwerk: Biquad-Zuordnung fehlgeschlagen".into());
    }
    let mut sections: Vec<Section> = pf
        .iter()
        .zip(&zf)
        .map(|(p, z)| Section { b: [1.0, z.0, z.1], a: [p.0, p.1], s: [0.0; 2] })
        .collect();
    let w1 = 2.0 * PI * 1000.0 / fs;
    let total: f64 = sections.iter().map(|s| s.magnitude(w1)).product();
    if !(total.is_finite() && total > 0.0) {
        return Err("Lastnetzwerk: Verstärkung bei 1 kHz nicht berechenbar".into());
    }
    if let Some(first) = sections.first_mut() {
        for v in &mut first.b {
            *v /= total;
        }
    }
    Ok(sections)
}

/// Spannungsteiler aus Verstärker-Ausgangswiderstand und Lautsprecher-Impedanz als Filter.
pub struct SpeakerLoad {
    sections: Vec<Section>,
    active: bool,
    net: LoadNetwork,
    fs: f64,
    /// Ausgangswiderstand des Verstärkers ohne Gegenkopplung.
    r_out: f64,
    /// Kabel gewählt und eingeschaltet.
    cable: Cable,
    cable_on: bool,
}

impl SpeakerLoad {
    /// `fs` ist die Rate, mit der `process` aufgerufen wird. Bei `r_out <= 0` und ohne Kabel bleibt das Signal
    /// unverändert. Der Pegel bei 1 kHz wird auf 1 gesetzt, damit die Lautheit gleich bleibt und nur der
    /// Verlauf über der Frequenz wirkt.
    pub fn new(fs: f64, speaker: SpeakerParams, r_out: f64) -> Result<Self, String> {
        Self::with_crossover(fs, speaker, None, r_out)
    }

    /// Wie [`SpeakerLoad::new`], mit optionaler Zweiwege-Weiche.
    pub fn with_crossover(fs: f64, speaker: SpeakerParams, crossover: Option<Crossover>, r_out: f64) -> Result<Self, String> {
        speaker.validate()?;
        if let Some(c) = &crossover {
            c.validate()?;
        }
        if !(r_out >= 0.0 && r_out.is_finite()) {
            return Err("Ausgangswiderstand darf nicht negativ sein".into());
        }
        let net = LoadNetwork { speaker, crossover, cable: Cable::IDEAL, r_out };
        let mut load = Self { sections: Vec::new(), active: false, net, fs, r_out, cable: Cable::IDEAL, cable_on: true };
        load.design(r_out)?;
        Ok(load)
    }

    /// Berechnet die Filterkette für den Ausgangswiderstand `r`; der Zustand bleibt erhalten, wenn sich
    /// nur Werte ändern.
    fn design(&mut self, r: f64) -> Result<(), String> {
        self.net.r_out = r;
        self.net.cable = if self.cable_on { self.cable } else { Cable::IDEAL };
        if self.net.is_transparent() {
            self.sections.clear();
            self.active = false;
            return Ok(());
        }
        let (num, den) = self.net.rational();
        let new = design_cascade(&num, &den, self.fs)?;
        // Zustand der gleich langen Kette übernehmen, damit Reglerbewegungen nicht knacken
        let old = std::mem::take(&mut self.sections);
        self.sections = new;
        if old.len() == self.sections.len() {
            for (n, o) in self.sections.iter_mut().zip(old) {
                n.s = o.s;
            }
        }
        self.active = true;
        Ok(())
    }

    /// Das Kabel (siehe [`CABLES`]) ändern.
    pub fn set_cable(&mut self, cable: Cable) {
        self.cable = cable;
        let r = self.net.r_out;
        let _ = self.design(r);
    }

    /// Betrag des Filters bei `f` Hz (Abtastrate `fs`).
    pub fn magnitude(&self, f: f64, fs: f64) -> f64 {
        if !self.active {
            return 1.0;
        }
        let w = 2.0 * PI * f / fs;
        self.sections.iter().map(|s| s.magnitude(w)).product()
    }

    /// Das zugrunde liegende Netzwerk (für Gegenproben mit der komplexen Rechnung).
    pub fn network(&self) -> LoadNetwork {
        self.net
    }
}

impl Stage for SpeakerLoad {
    fn process(&mut self, x: f64) -> f64 {
        if !self.active {
            return x;
        }
        self.sections.iter_mut().fold(x, |v, s| s.process(v))
    }
    fn reset(&mut self) {
        for s in &mut self.sections {
            s.s = [0.0; 2];
        }
    }
    /// Gegenkopplung senkt den Ausgangswiderstand um den Faktor `1 + T` (Dämpfungsfaktor steigt entsprechend).
    fn set_feedback_damping(&mut self, factor: f64) {
        let r = self.r_out / factor.max(1.0);
        let _ = self.design(r);
    }
    fn set_cable(&mut self, cable: Cable) {
        SpeakerLoad::set_cable(self, cable);
    }
    fn set_feature(&mut self, feature: crate::stage::Feature, on: bool) {
        if feature == crate::stage::Feature::SpeakerCable {
            self.cable_on = on;
            let r = self.net.r_out;
            let _ = self.design(r);
        }
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    const BOX: SpeakerParams = SpeakerParams { re: 6.5, le_mh: 0.6, fs_hz: 55.0, qms: 4.0, zmax: 35.0 };

    #[test]
    fn impedance_has_resonance_minimum_and_rising_inductance() {
        // bei der Resonanz: Re + Rp = zmax
        assert!((BOX.impedance(55.0) - 35.0).abs() < 0.5, "{}", BOX.impedance(55.0));
        // Gleichstromnähe: nur Re
        assert!((BOX.impedance(1.0) - 6.5).abs() < 0.2);
        // Minimum oberhalb der Resonanz liegt nahe Re
        let min = (200..2000).map(|f| BOX.impedance(f as f64)).fold(f64::MAX, f64::min);
        assert!(min > 6.4 && min < 8.0, "{min}");
        // Induktivität: bei 20 kHz ≈ |Re + jωLe|
        let expect = (6.5f64).hypot(2.0 * PI * 20000.0 * 0.6e-3);
        assert!((BOX.impedance(20_000.0) - expect).abs() / expect < 0.05);
    }

    #[test]
    fn filter_follows_the_voltage_divider() {
        let fs = 192_000.0;
        for r_out in [0.5, 2.0, 5.0] {
            let load = SpeakerLoad::new(fs, BOX, r_out).unwrap();
            for f in [30.0, 55.0, 100.0, 400.0, 2000.0, 8000.0, 16000.0] {
                let expect = BOX.divider_db(f, r_out);
                let got = 20.0 * load.magnitude(f, fs).log10();
                assert!((got - expect).abs() < 0.1, "R={r_out} f={f}: {got:.3} dB, erwartet {expect:.3} dB");
            }
            assert!((load.magnitude(1000.0, fs) - 1.0).abs() < 1e-9, "1 kHz ist die Bezugsfrequenz");
        }
    }

    #[test]
    fn zero_output_resistance_is_transparent() {
        let mut load = SpeakerLoad::new(192_000.0, BOX, 0.0).unwrap();
        assert_eq!(load.process(0.37), 0.37);
        assert_eq!(load.magnitude(50.0, 192_000.0), 1.0);
    }

    #[test]
    fn filter_is_stable_and_resets() {
        let mut load = SpeakerLoad::new(192_000.0, BOX, 3.0).unwrap();
        let mut peak = 0.0f64;
        for n in 0..192_000 {
            let x = if n == 0 { 1.0 } else { 0.0 };
            peak = peak.max(load.process(x).abs());
        }
        assert!(peak < 2.0);
        assert!(load.process(0.0).abs() < 1e-6, "Impulsantwort klingt aus");
        load.process(1.0);
        load.reset();
        assert_eq!(load.process(0.0), 0.0);
    }

    #[test]
    fn invalid_parameters_are_rejected() {
        let bad = SpeakerParams { zmax: 5.0, ..BOX };
        assert!(SpeakerLoad::new(192_000.0, bad, 1.0).is_err());
        assert!(SpeakerLoad::new(192_000.0, BOX, -1.0).is_err());
        assert!(SpeakerLoad::new(192_000.0, SpeakerParams { fs_hz: 0.0, ..BOX }, 1.0).is_err());
    }

    const CROSS: Crossover = Crossover { woofer_series_mh: 0.54, woofer_shunt_uf: 7.5, tweeter_re: 5.5, tweeter_le_uh: 50.0, tweeter_series_uf: 8.2, tweeter_shunt_mh: 0.5 };

    #[test]
    fn crossover_and_cable_filter_matches_the_complex_calculation() {
        let fs = 192_000.0;
        for cable in [Cable::IDEAL, CABLES[2].1, CABLES[4].1] {
            for r_out in [0.0, 1.5, 4.0] {
                for cross in [None, Some(CROSS)] {
                    let mut load = SpeakerLoad::with_crossover(fs, BOX, cross, r_out).unwrap();
                    load.set_cable(cable);
                    let net = load.network();
                    for f in [20.0, 55.0, 150.0, 800.0, 2500.0, 5000.0, 12000.0, 20000.0] {
                        let got = 20.0 * load.magnitude(f, fs).log10();
                        let expect = net.response_db(f);
                        assert!((got - expect).abs() < 0.15, "Kabel {cable:?} R={r_out} Weiche={} f={f}: {got:.3} dB, erwartet {expect:.3} dB", cross.is_some());
                    }
                }
            }
        }
    }

    #[test]
    fn cable_resistance_acts_like_extra_output_resistance() {
        let net = |ohm| LoadNetwork { speaker: BOX, crossover: None, cable: Cable { ohm, uh: 0.0, pf: 0.0 }, r_out: 0.0 };
        let (clean, thin) = (net(0.0), net(1.8));
        assert!(clean.response_db(55.0).abs() < 1e-6 + clean.response_db(55.0).abs() * 0.0);
        // Bei der Resonanz ist die Impedanz hoch: der Verlust im Kabel ist dort klein, bei 400 Hz groß
        assert!(thin.response_db(55.0) > thin.response_db(400.0) + 1.0, "{} {}", thin.response_db(55.0), thin.response_db(400.0));
    }

    #[test]
    fn crossover_makes_the_impedance_rise_and_dip_and_stays_stable() {
        let plain = LoadNetwork { speaker: BOX, crossover: None, cable: Cable::IDEAL, r_out: 0.0 };
        let two = LoadNetwork { crossover: Some(CROSS), ..plain };
        // Hohe Frequenzen: Tieftöner-Spule sperrt, der Hochtöner übernimmt; die Impedanz bleibt endlich und deutlich anders
        let z = |n: &LoadNetwork, f: f64| { let (r, x) = n.load_impedance(f); r.hypot(x) };
        assert!((z(&two, 20_000.0) - z(&plain, 20_000.0)).abs() > 1.0);
        assert!((z(&two, 100.0) - z(&plain, 100.0)).abs() < 3.0, "tief wie ohne Weiche");
        let mut load = SpeakerLoad::with_crossover(192_000.0, BOX, Some(CROSS), 3.0).unwrap();
        let mut peak = 0.0f64;
        for n in 0..192_000 {
            peak = peak.max(load.process(if n == 0 { 1.0 } else { 0.0 }).abs());
        }
        assert!(peak < 3.0 && load.process(0.0).abs() < 1e-6);
    }

    #[test]
    fn cable_feature_switch_bypasses_the_cable() {
        let mut load = SpeakerLoad::new(192_000.0, BOX, 1.0).unwrap();
        let before = load.magnitude(10_000.0, 192_000.0);
        load.set_cable(CABLES[4].1);
        let with = load.magnitude(10_000.0, 192_000.0);
        assert!((with - before).abs() > 0.01);
        load.set_feature(crate::stage::Feature::SpeakerCable, false);
        assert!((load.magnitude(10_000.0, 192_000.0) - before).abs() < 1e-9);
        load.set_feature(crate::stage::Feature::SpeakerCable, true);
        assert!((load.magnitude(10_000.0, 192_000.0) - with).abs() < 1e-9);
    }
}
