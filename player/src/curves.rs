//! Anzeige der Korrekturkurven: Kennlinie (live mit Pegelmarken) und Frequenzgang.
//!
//! Die Abbildung von Messwerten auf Bildschirmpunkte steckt in [`Axis`], damit sie ohne
//! Oberfläche getestet werden kann. Gezeichnet wird von Hand mit dem egui-Painter.

use egui::{Align2, Color32, FontId, Pos2, Rect, Sense, Shape, Stroke, StrokeKind, Ui, Vec2};

/// Abbildung eines Wertebereichs auf eine Strecke (linear oder logarithmisch).
#[derive(Debug, Clone, Copy)]
pub struct Axis {
    pub min: f64,
    pub max: f64,
    pub log: bool,
}

impl Axis {
    pub fn linear(min: f64, max: f64) -> Self {
        Self { min, max, log: false }
    }

    pub fn log(min: f64, max: f64) -> Self {
        Self { min, max, log: true }
    }

    /// Position von `v` im Bereich 0 bis 1 (außerhalb wird begrenzt).
    pub fn unit(&self, v: f64) -> f64 {
        let t = if self.log {
            (v.max(self.min).ln() - self.min.ln()) / (self.max.ln() - self.min.ln())
        } else {
            (v - self.min) / (self.max - self.min)
        };
        t.clamp(0.0, 1.0)
    }
}

/// Positive und negative Eingangsspitze (Betrag, linear).
#[derive(Debug, Default, Clone, Copy, PartialEq)]
pub struct PeakHold {
    pub pos: f32,
    pub neg: f32,
}

/// Messfenster: sammelt die größten Pegelspitzen über `window` Sekunden und zeigt das Ergebnis
/// bis zum Ende des nächsten Fensters unverändert an. Alle Anzeigen (Marken, Pegel, Klirr)
/// ändern sich so genau einmal je Fenster.
#[derive(Debug, Default, Clone, Copy)]
pub struct WindowMeter {
    acc_pos: f32,
    acc_neg: f32,
    elapsed: f64,
    shown: PeakHold,
    level_db: Option<f64>,
}

impl WindowMeter {
    /// Nimmt die Spitzen eines Bildes auf. `dt` ist die Zeit seit dem letzten Aufruf in Sekunden.
    /// Gibt `true` zurück, wenn ein Fenster zu Ende ging und die Anzeige neu ist.
    pub fn update(&mut self, pos: f32, neg: f32, dt: f64, window: f64) -> bool {
        self.acc_pos = self.acc_pos.max(pos);
        self.acc_neg = self.acc_neg.max(neg);
        self.elapsed += dt;
        // kleine Toleranz, damit Rundungsfehler beim Aufsummieren kein Fenster um ein Bild verlängern
        if self.elapsed + 1e-9 < window {
            return false;
        }
        self.shown = PeakHold { pos: self.acc_pos, neg: self.acc_neg };
        // Stille lässt den Pegelwert stehen, damit er in Pausen nicht verschwindet.
        if let Some(db) = peak_to_dbfs(self.acc_pos.max(self.acc_neg)) {
            self.level_db = Some(db);
        }
        self.acc_pos = 0.0;
        self.acc_neg = 0.0;
        self.elapsed = 0.0;
        true
    }

    /// Spitzen des letzten abgeschlossenen Fensters (null bei Stille).
    pub fn peaks(&self) -> PeakHold {
        self.shown
    }

    /// Spitzenpegel des letzten Fensters mit Signal in dBFS.
    pub fn level_db(&self) -> Option<f64> {
        self.level_db
    }
}

struct Plot {
    rect: Rect,
    x: Axis,
    y: Axis,
}

impl Plot {
    fn point(&self, x: f64, y: f64) -> Pos2 {
        Pos2::new(
            self.rect.left() + self.x.unit(x) as f32 * self.rect.width(),
            self.rect.bottom() - self.y.unit(y) as f32 * self.rect.height(),
        )
    }
}

struct Colors {
    frame: Color32,
    grid: Color32,
    text: Color32,
    curve: Color32,
    reference: Color32,
    marker: Color32,
}

fn colors(ui: &Ui, active: bool) -> Colors {
    let v = ui.visuals();
    Colors {
        frame: v.widgets.noninteractive.fg_stroke.color.gamma_multiply(0.6),
        grid: v.widgets.noninteractive.bg_stroke.color,
        text: v.weak_text_color(),
        curve: if active { crate::theme::ACCENT } else { v.weak_text_color() },
        reference: v.widgets.noninteractive.fg_stroke.color.gamma_multiply(0.45),
        marker: crate::theme::GOLD,
    }
}

fn frame(ui: &mut Ui, size: Vec2, title: &str, c: &Colors) -> (Rect, egui::Painter) {
    ui.label(egui::RichText::new(title).strong());
    let (response, painter) = ui.allocate_painter(size, Sense::hover());
    painter.rect_stroke(response.rect, 2.0, Stroke::new(1.0, c.frame), StrokeKind::Inside);
    (response.rect, painter)
}

/// Kennlinie: Eingang gegen Ausgang (beide auf Vollaussteuerung 1,0 bezogen).
///
/// `curve` sind Punkte (Eingang, Ausgang). Die gestrichelte Diagonale ist die Referenz ohne
/// Röhre. `right` ist die Kennlinie des rechten Kanals (türkis), `curve` die des linken. `peaks` (positiv, negativ als Betrag) zeigen, wo sich das Signal gerade bewegt.
pub fn transfer_plot(ui: &mut Ui, size: Vec2, curve: &[[f64; 2]], right: &[[f64; 2]], peaks: PeakHold, active: bool) {
    let c = colors(ui, active);
    let (rect, painter) = frame(ui, size, crate::i18n::t("Kennlinie (Eingang → Ausgang)", "Transfer curve (input → output)"), &c);
    let plot = Plot { rect, x: Axis::linear(-1.0, 1.0), y: Axis::linear(-1.0, 1.0) };
    let font = FontId::monospace(10.0);

    for g in [-0.5, 0.0, 0.5] {
        let (h0, h1) = (plot.point(-1.0, g), plot.point(1.0, g));
        let (v0, v1) = (plot.point(g, -1.0), plot.point(g, 1.0));
        let stroke = Stroke::new(if g == 0.0 { 1.0 } else { 0.5 }, c.grid);
        painter.line_segment([h0, h1], stroke);
        painter.line_segment([v0, v1], stroke);
    }
    painter.extend(Shape::dashed_line(&[plot.point(-1.0, -1.0), plot.point(1.0, 1.0)], Stroke::new(1.0, c.reference), 5.0, 4.0));

    // Pegelmarken: senkrechte Linie bei der Eingangsspitze, Punkt auf der Kennlinie
    let eval = |x: f64| -> Option<f64> {
        let i = curve.iter().position(|p| p[0] >= x)?;
        if i == 0 {
            return Some(curve[0][1]);
        }
        let (a, b) = (curve[i - 1], curve[i]);
        let t = (x - a[0]) / (b[0] - a[0]);
        Some(a[1] + t * (b[1] - a[1]))
    };
    for x in [peaks.pos as f64, -(peaks.neg as f64)] {
        if x.abs() < 1e-4 {
            continue;
        }
        let (x, ok) = (x.clamp(-1.0, 1.0), true);
        if let (true, Some(y)) = (ok, eval(x)) {
            painter.line_segment([plot.point(x, -1.0), plot.point(x, y.clamp(-1.0, 1.0))], Stroke::new(1.0, c.marker.gamma_multiply(0.6)));
            painter.circle_filled(plot.point(x, y.clamp(-1.0, 1.0)), 3.5, c.marker);
        }
    }

    // rechter Kanal (Bauteilabweichungen) dünn dahinter, linker Kanal darüber
    let violet = crate::theme::TEAL;
    let right_points: Vec<Pos2> = right.iter().map(|p| plot.point(p[0], p[1])).collect();
    painter.add(Shape::line(right_points, Stroke::new(1.5, if active { violet } else { c.reference })));
    let points: Vec<Pos2> = curve.iter().map(|p| plot.point(p[0], p[1])).collect();
    painter.add(Shape::line(points, Stroke::new(2.0, c.curve)));

    painter.text(rect.left_bottom() + Vec2::new(4.0, -3.0), Align2::LEFT_BOTTOM, "-1", font.clone(), c.text);
    painter.text(rect.right_bottom() + Vec2::new(-4.0, -3.0), Align2::RIGHT_BOTTOM, "+1", font.clone(), c.text);
    if !active {
        painter.text(rect.center_top() + Vec2::new(0.0, 6.0), Align2::CENTER_TOP, crate::i18n::t("Röhrenmodell aus", "Tube model off"), font, c.text);
    }
}

/// Frequenzgang: Pegel in dB über der Frequenz (logarithmisch, 20 Hz bis 20 kHz).
pub fn response_plot(ui: &mut Ui, size: Vec2, response: &[[f64; 2]], active: bool) {
    let c = colors(ui, active);
    let (rect, painter) = frame(ui, size, crate::i18n::t("Frequenzgang (bei 1 kHz = 0 dB)", "Frequency response (at 1 kHz = 0 dB)"), &c);
    let plot = Plot { rect, x: Axis::log(20.0, 20_000.0), y: Axis::linear(-24.0, 6.0) };
    let font = FontId::monospace(10.0);

    for f in [100.0, 1000.0, 10_000.0] {
        painter.line_segment([plot.point(f, -24.0), plot.point(f, 6.0)], Stroke::new(0.5, c.grid));
        let label = if f >= 1000.0 { format!("{} k", f / 1000.0) } else { format!("{f}") };
        painter.text(plot.point(f, -24.0) + Vec2::new(3.0, -2.0), Align2::LEFT_BOTTOM, label, font.clone(), c.text);
    }
    for d in [-18.0, -12.0, -6.0, 0.0] {
        let stroke = Stroke::new(if d == 0.0 { 1.0 } else { 0.5 }, c.grid);
        painter.line_segment([plot.point(20.0, d), plot.point(20_000.0, d)], stroke);
        painter.text(plot.point(20.0, d) + Vec2::new(3.0, -1.0), Align2::LEFT_BOTTOM, format!("{d:+}"), font.clone(), c.text);
    }

    let points: Vec<Pos2> = response.iter().map(|p| plot.point(p[0], p[1])).collect();
    painter.add(Shape::line(points, Stroke::new(2.0, c.curve)));
}

/// Frequenzgang der Phonostrecke (Schneiden, Tonabnehmer, Entzerrung), bezogen auf 1 kHz: linker Kanal indigo,
/// rechter türkis.
pub fn phono_response_plot(ui: &mut Ui, size: Vec2, left: &[[f64; 2]], right: &[[f64; 2]], active: bool) {
    const LO: f64 = -18.0;
    const HI: f64 = 12.0;
    let c = colors(ui, active);
    let (rect, painter) = frame(ui, size, crate::i18n::t("Frequenzgang der Platte (bei 1 kHz = 0 dB)", "Frequency response of the record (at 1 kHz = 0 dB)"), &c);
    let plot = Plot { rect, x: Axis::log(20.0, 20_000.0), y: Axis::linear(LO, HI) };
    let font = FontId::monospace(10.0);
    for f in [100.0, 1000.0, 10_000.0] {
        painter.line_segment([plot.point(f, LO), plot.point(f, HI)], Stroke::new(0.5, c.grid));
        let label = if f >= 1000.0 { format!("{} k", f / 1000.0) } else { format!("{f}") };
        painter.text(plot.point(f, LO) + Vec2::new(3.0, -2.0), Align2::LEFT_BOTTOM, label, font.clone(), c.text);
    }
    for d in [-12.0, -6.0, 0.0, 6.0] {
        let stroke = Stroke::new(if d == 0.0 { 1.0 } else { 0.5 }, c.grid);
        painter.line_segment([plot.point(20.0, d), plot.point(20_000.0, d)], stroke);
        painter.text(plot.point(20.0, d) + Vec2::new(3.0, -1.0), Align2::LEFT_BOTTOM, format!("{d:+}"), font.clone(), c.text);
    }
    let line = |curve: &[[f64; 2]]| -> Vec<Pos2> { curve.iter().map(|p| plot.point(p[0], p[1].clamp(LO, HI))).collect() };
    painter.add(Shape::line(line(right), Stroke::new(1.5, if active { crate::theme::TEAL } else { c.reference })));
    painter.add(Shape::line(line(left), Stroke::new(2.0, if active { crate::theme::ACCENT } else { c.curve })));
    if !active {
        painter.text(rect.center_top() + Vec2::new(0.0, 6.0), Align2::CENTER_TOP, crate::i18n::t("Platte aus", "Vinyl off"), font, c.text);
    }
}

/// Abtastverzerrung (zweite Oberwelle in %) über der Plattenposition, eine Linie je Frequenz; die senkrechte Linie
/// zeigt die eingestellte Position. Waagerecht: 0 = äußerste Rille, 1 = innerste; senkrecht logarithmisch.
pub fn tracing_plot(ui: &mut Ui, size: Vec2, series: &[(String, Vec<[f64; 2]>)], position: f64, active: bool) {
    const LO: f64 = 0.01;
    const HI: f64 = 100.0;
    let c = colors(ui, active);
    let (rect, painter) = frame(ui, size, crate::i18n::t("Abtastverzerrung (H2) über der Plattenposition", "Tracing distortion (H2) over record position"), &c);
    let plot = Plot { rect, x: Axis::linear(0.0, 1.0), y: Axis::log(LO, HI) };
    let font = FontId::monospace(10.0);
    for d in [0.1, 1.0, 10.0] {
        painter.line_segment([plot.point(0.0, d), plot.point(1.0, d)], Stroke::new(0.5, c.grid));
        painter.text(plot.point(0.0, d) + Vec2::new(3.0, -1.0), Align2::LEFT_BOTTOM, format!("{d} %"), font.clone(), c.text);
    }
    painter.text(plot.point(1.0, LO) + Vec2::new(-3.0, -2.0), Align2::RIGHT_BOTTOM, crate::i18n::t("innen", "inner"), font.clone(), c.text);
    painter.text(plot.point(0.5, LO) + Vec2::new(0.0, -2.0), Align2::CENTER_BOTTOM, crate::i18n::t("außen", "outer"), font.clone(), c.text);
    painter.line_segment([plot.point(position, LO), plot.point(position, HI)], Stroke::new(1.0, c.marker));
    let palette = [crate::theme::ACCENT, crate::theme::TEAL, crate::theme::GOLD];
    for (i, (label, curve)) in series.iter().enumerate() {
        let color = if active { palette[i % palette.len()] } else { c.reference };
        let points: Vec<Pos2> = curve.iter().map(|p| plot.point(p[0], p[1].clamp(LO, HI))).collect();
        painter.add(Shape::line(points, Stroke::new(2.0, color)));
        painter.text(rect.right_top() + Vec2::new(-5.0, 4.0 + 12.0 * i as f32), Align2::RIGHT_TOP, label, font.clone(), color);
    }
    if !active {
        painter.text(rect.center_top() + Vec2::new(0.0, 6.0), Align2::CENTER_TOP, crate::i18n::t("Platte aus", "Vinyl off"), font, c.text);
    }
}

/// Kanaltrennung (dB) über der Frequenz für beide Zielkanäle; je höher, desto besser getrennt.
pub fn separation_plot(ui: &mut Ui, size: Vec2, left: &[[f64; 2]], right: &[[f64; 2]], active: bool) {
    const LO: f64 = 0.0;
    const HI: f64 = 60.0;
    let c = colors(ui, active);
    let (rect, painter) = frame(ui, size, crate::i18n::t("Kanaltrennung (dB)", "Channel separation (dB)"), &c);
    let plot = Plot { rect, x: Axis::log(20.0, 20_000.0), y: Axis::linear(LO, HI) };
    let font = FontId::monospace(10.0);
    for f in [100.0, 1000.0, 10_000.0] {
        painter.line_segment([plot.point(f, LO), plot.point(f, HI)], Stroke::new(0.5, c.grid));
        let label = if f >= 1000.0 { format!("{} k", f / 1000.0) } else { format!("{f}") };
        painter.text(plot.point(f, LO) + Vec2::new(3.0, -2.0), Align2::LEFT_BOTTOM, label, font.clone(), c.text);
    }
    for d in [10.0, 20.0, 30.0, 40.0, 50.0] {
        painter.line_segment([plot.point(20.0, d), plot.point(20_000.0, d)], Stroke::new(0.5, c.grid));
        painter.text(plot.point(20.0, d) + Vec2::new(3.0, -1.0), Align2::LEFT_BOTTOM, format!("{d:.0}"), font.clone(), c.text);
    }
    let line = |curve: &[[f64; 2]]| -> Vec<Pos2> { curve.iter().map(|p| plot.point(p[0], p[1].clamp(LO, HI))).collect() };
    painter.add(Shape::line(line(right), Stroke::new(1.5, if active { crate::theme::TEAL } else { c.reference })));
    painter.add(Shape::line(line(left), Stroke::new(2.0, if active { crate::theme::ACCENT } else { c.curve })));
    if !active {
        painter.text(rect.center_top() + Vec2::new(0.0, 6.0), Align2::CENTER_TOP, crate::i18n::t("Platte aus", "Vinyl off"), font, c.text);
    }
}

/// Pegel in dB für eine Spitze (linear); 0 ergibt `None`.
pub fn peak_to_dbfs(peak: f32) -> Option<f64> {
    (peak > 1e-4).then(|| 20.0 * (peak as f64).log10())
}

/// Balkenanzeige der Oberwellen H2 bis H9 in dBc (0 dBc = Grundwelle, unten -100 dBc).
pub fn harmonics_plot(ui: &mut Ui, size: Vec2, harmonics: &[f64; 8], thd: f64, label: &str, active: bool) {
    const FLOOR: f64 = -100.0;
    let c = colors(ui, active);
    let (rect, painter) = frame(ui, size, crate::i18n::t("Oberwellen (zugefügt)", "Harmonics (added)"), &c);
    let plot = Plot { rect, x: Axis::linear(0.0, 8.0), y: Axis::linear(FLOOR, 0.0) };
    let font = FontId::monospace(10.0);

    for d in [-20.0, -40.0, -60.0, -80.0] {
        painter.line_segment([plot.point(0.0, d), plot.point(8.0, d)], Stroke::new(0.5, c.grid));
        painter.text(plot.point(8.0, d) + Vec2::new(-3.0, -1.0), Align2::RIGHT_BOTTOM, format!("{d}"), font.clone(), c.text);
    }
    for (i, &h) in harmonics.iter().enumerate() {
        let (x0, x1) = (i as f64 + 0.15, i as f64 + 0.85);
        let top = plot.point(x0, h.max(FLOOR));
        let bottom = plot.point(x1, FLOOR);
        painter.rect_filled(Rect::from_two_pos(top, bottom), 1.0, c.curve);
        // Auf dem Balken weiß (Kontrast), darunter in der normalen Textfarbe; Balkenhöhe in Pixeln entscheidet.
        let on_bar = (bottom.y - top.y) >= font.size + 4.0;
        let color = if on_bar { Color32::WHITE } else { c.text };
        painter.text(plot.point(i as f64 + 0.5, FLOOR) + Vec2::new(0.0, -2.0), Align2::CENTER_BOTTOM, format!("H{}", i + 2), font.clone(), color);
    }
    let thd_text = crate::tf!("Klirr {:.2} % bei {label}", "Distortion {:.2} % at {label}", thd * 100.0);
    painter.text(rect.left_top() + Vec2::new(5.0, 4.0), Align2::LEFT_TOP, thd_text, font, c.text);
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn log_axis_puts_one_kilohertz_at_the_decade_middle() {
        let a = Axis::log(20.0, 20_000.0);
        assert!((a.unit(20.0)).abs() < 1e-12);
        assert!((a.unit(20_000.0) - 1.0).abs() < 1e-12);
        assert!((a.unit(632.455_532) - 0.5).abs() < 1e-6);
    }

    #[test]
    fn axes_clamp_values_outside_the_range() {
        let a = Axis::linear(-1.0, 1.0);
        assert_eq!(a.unit(5.0), 1.0);
        assert_eq!(a.unit(-5.0), 0.0);
        assert!((a.unit(0.0) - 0.5).abs() < 1e-12);
        assert_eq!(Axis::log(20.0, 20_000.0).unit(1.0), 0.0);
    }

    #[test]
    fn peak_conversion_to_db() {
        assert_eq!(peak_to_dbfs(0.0), None);
        assert!((peak_to_dbfs(1.0).unwrap()).abs() < 1e-9);
        assert!((peak_to_dbfs(0.5).unwrap() + 6.0206).abs() < 1e-3);
    }

    #[test]
    fn window_meter_updates_once_per_window_and_holds_in_between() {
        let mut m = WindowMeter::default();
        assert_eq!(m.peaks(), PeakHold::default());
        // 33-ms-Bilder bei 100-ms-Fenster: erst das vierte Bild schließt das Fenster
        assert!(!m.update(0.2, 0.1, 0.033, 0.1));
        assert!(!m.update(0.8, 0.3, 0.033, 0.1));
        assert!(!m.update(0.1, 0.1, 0.033, 0.1));
        assert_eq!(m.peaks(), PeakHold::default(), "innerhalb des Fensters ändert sich nichts");
        assert!(m.update(0.1, 0.1, 0.033, 0.1));
        assert_eq!(m.peaks(), PeakHold { pos: 0.8, neg: 0.3 }, "größte Spitze des Fensters");
        assert!((m.level_db().unwrap() + 1.938).abs() < 0.01);
        // nächstes Fenster mit leiseren Werten: bis zum Fensterende bleibt die Anzeige stehen
        for _ in 0..3 {
            assert!(!m.update(0.05, 0.05, 0.033, 0.1));
            assert_eq!(m.peaks(), PeakHold { pos: 0.8, neg: 0.3 });
        }
        assert!(m.update(0.05, 0.05, 0.033, 0.1));
        assert_eq!(m.peaks(), PeakHold { pos: 0.05, neg: 0.05 });
    }

    #[test]
    fn window_meter_follows_the_window_length() {
        let count = |window: f64| {
            let mut m = WindowMeter::default();
            (0..300).filter(|_| m.update(0.5, 0.5, 0.01, window)).count()
        };
        // 300 × 10 ms = 3 s
        assert!((28..=31).contains(&count(0.1)), "{}", count(0.1));
        assert!((2..=3).contains(&count(1.0)), "{}", count(1.0));
    }

    #[test]
    fn silence_clears_the_markers_but_keeps_the_level_reading() {
        let mut m = WindowMeter::default();
        m.update(0.5, 0.4, 0.2, 0.1);
        let level = m.level_db();
        assert!(level.is_some());
        m.update(0.0, 0.0, 0.2, 0.1);
        assert_eq!(m.peaks(), PeakHold::default(), "ohne Signal verschwinden die Marken");
        assert_eq!(m.level_db(), level, "der Pegelwert bleibt stehen");
    }
}
