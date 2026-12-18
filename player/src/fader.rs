//! Der Lautstärke-Streifen: vertikaler Fader im Stil einer Mischpultkonsole mit Stereo-Pegelanzeige, Mute und
//! Balance. Die Höhe richtet sich nach dem verfügbaren Platz, die Breite ist fest. Doppelklick auf Fader oder
//! Balance setzt auf die Grundwerte zurück.

use egui::{pos2, vec2, Color32, CursorIcon, Mesh, Rect, Sense, Shape, Stroke, StrokeKind, Ui};

use crate::engine::{VOLUME_MAX_DB, VOLUME_MIN_DB};
use crate::i18n::t;

/// Breite des Streifens in Punkten.
pub const WIDTH: f32 = 104.0;
/// Höhe, unter der Skalenzahlen und Beschriftungen wegfallen.
const COMPACT: f32 = 230.0;

pub(crate) const PANEL: Color32 = Color32::from_rgb(0xFA, 0xFA, 0xFD);
pub(crate) const EDGE: Color32 = Color32::from_rgb(0xCF, 0xCD, 0xE6);
pub(crate) const SLOT: Color32 = Color32::from_rgb(0xDA, 0xD9, 0xEA);
pub(crate) const SLOT_EDGE: Color32 = Color32::from_rgb(0xB7, 0xB5, 0xD3);
pub(crate) const WELL: Color32 = Color32::from_rgb(0xE3, 0xE2, 0xF0);
pub(crate) const KEY: Color32 = Color32::from_rgb(0xEF, 0xEE, 0xF8);
pub(crate) const KNOB_EDGE: Color32 = Color32::from_rgb(0x8E, 0x8B, 0xB0);
pub(crate) const TICK: Color32 = Color32::from_rgb(0x9A, 0x98, 0xB5);
pub(crate) const TEXT: Color32 = Color32::from_rgb(0x44, 0x44, 0x44);
pub(crate) const TEXT_SOFT: Color32 = Color32::from_rgb(0x6B, 0x69, 0x90);
pub(crate) const PURPLE: Color32 = Color32::from_rgb(0x7F, 0x77, 0xDD);
pub(crate) const PURPLE_DARK: Color32 = Color32::from_rgb(0x53, 0x4A, 0xB7);
pub(crate) const PURPLE_DEEP: Color32 = Color32::from_rgb(0x3C, 0x34, 0x89);
pub(crate) const TEAL_DARK: Color32 = Color32::from_rgb(0x0F, 0x6E, 0x56);
pub(crate) const RIB: Color32 = Color32::from_rgb(0xC3, 0xC1, 0xDA);

/// Teilung der Skala: (dB, Anteil der Fahrstrecke von oben). Nicht linear, wie bei einem Mischpult.
const LAW: [(f32, f32); 7] = [(10.0, 0.0), (0.0, 0.2), (-10.0, 0.4), (-20.0, 0.58), (-30.0, 0.72), (-40.0, 0.84), (VOLUME_MIN_DB, 1.0)];
/// Beschriftete Marken der Skala.
const MARKS: [(&str, f32); 7] = [("+10", 10.0), ("0", 0.0), ("-10", -10.0), ("-20", -20.0), ("-30", -30.0), ("-40", -40.0), ("−∞", VOLUME_MIN_DB)];

/// Farbverlauf des Pegels von unten nach oben (Anteil 0 bis 1 der Höhe): Türkis, Lila, Rosa.
const GRADIENT: [(f32, Color32); 4] = [
    (0.0, Color32::from_rgb(0x1D, 0x9E, 0x75)),
    (0.45, Color32::from_rgb(0x5D, 0xCA, 0xA5)),
    (0.72, Color32::from_rgb(0x7F, 0x77, 0xDD)),
    (1.0, Color32::from_rgb(0xED, 0x93, 0xB1)),
];

/// Anteil der Fahrstrecke von oben (0 = +10 dB, 1 = −∞) zu einem dB-Wert.
pub fn fraction_of_db(db: f32) -> f32 {
    let db = db.clamp(VOLUME_MIN_DB, VOLUME_MAX_DB);
    for w in LAW.windows(2) {
        let ((d0, f0), (d1, f1)) = (w[0], w[1]);
        if db <= d0 && db >= d1 {
            return f0 + (f1 - f0) * (d0 - db) / (d0 - d1);
        }
    }
    1.0
}

/// Umkehrung: dB-Wert zu einem Anteil der Fahrstrecke; ganz unten gilt als −∞ (`VOLUME_MIN_DB`).
pub fn db_of_fraction(fraction: f32) -> f32 {
    let f = fraction.clamp(0.0, 1.0);
    for w in LAW.windows(2) {
        let ((d0, f0), (d1, f1)) = (w[0], w[1]);
        if f >= f0 && f <= f1 {
            let db = d0 + (d1 - d0) * (f - f0) / (f1 - f0);
            // Das letzte Stück vor dem Anschlag springt auf −∞, sonst bliebe die Lautstärke bei −70 dB hängen
            return if db < -60.0 && f > 0.985 { VOLUME_MIN_DB } else { db };
        }
    }
    VOLUME_MIN_DB
}

/// Text der Anzeige.
pub fn db_text(db: f32) -> String {
    if db <= VOLUME_MIN_DB { "−∞ dB".to_string() } else { format!("{:.1} dB", db).replace('-', "−") }
}

/// Pegel in dBFS aus einem linearen Spitzenwert.
fn to_db(peak: f32) -> f32 {
    if peak <= 1e-4 { VOLUME_MIN_DB } else { (20.0 * peak.log10()).clamp(VOLUME_MIN_DB, VOLUME_MAX_DB) }
}

/// Geglätteter Ausgangspegel für die Anzeige: schnell hoch, langsam zurück, dazu eine Spitzenmarke.
#[derive(Default, Clone, Copy)]
pub struct Meter {
    level: [f32; 2],
    hold: [f32; 2],
    age: [f32; 2],
    /// Sekunden seit dem letzten Spitzenwert bei Vollaussteuerung.
    clip_age: f32,
    /// Größte Absenkung des Limiters in dB, solange er eingreift (sonst `None`).
    pub limiting: Option<f32>,
}

/// Ab diesem Spitzenwert (linear) gilt der Ausgang als voll ausgesteuert.
const CLIP_LEVEL: f32 = 0.995;
/// So lange (s) bleibt die Lampe nach einer Übersteuerung an.
const CLIP_HOLD_S: f32 = 1.5;

impl Meter {
    /// Spitzen seit dem letzten Aufruf (linear, links und rechts) und vergangene Zeit.
    pub fn update(&mut self, peaks: (f32, f32), dt: f32) {
        self.clip_age = if peaks.0.max(peaks.1) >= CLIP_LEVEL { 0.0 } else { self.clip_age + dt };
        for (i, peak) in [peaks.0, peaks.1].into_iter().enumerate() {
            let db = to_db(peak);
            self.level[i] = if db > self.level[i] { db } else { (self.level[i] - 24.0 * dt).max(db).max(VOLUME_MIN_DB) };
            self.age[i] += dt;
            if self.level[i] >= self.hold[i] {
                (self.hold[i], self.age[i]) = (self.level[i], 0.0);
            } else if self.age[i] > 1.2 {
                self.hold[i] = (self.hold[i] - 20.0 * dt).max(self.level[i]);
            }
        }
    }

    /// Geglättete Pegel (dBFS, links und rechts).
    pub fn levels(&self) -> [f32; 2] {
        self.level
    }

    /// Auf null, etwa bei Pause oder Stopp.
    pub fn reset(&mut self) {
        *self = Self { limiting: self.limiting, ..Self::default() };
        self.clip_age = CLIP_HOLD_S;
        self.level = [VOLUME_MIN_DB; 2];
        self.hold = [VOLUME_MIN_DB; 2];
    }
}

/// Werte des Streifens.
#[derive(Clone, Copy, PartialEq)]
pub struct State {
    pub db: f32,
    pub muted: bool,
    pub balance: f32,
}

impl Default for State {
    fn default() -> Self {
        Self { db: 0.0, muted: false, balance: 0.0 }
    }
}

pub(crate) fn gradient_at(f: f32) -> Color32 {
    for w in GRADIENT.windows(2) {
        let ((a, ca), (b, cb)) = (w[0], w[1]);
        if f >= a && f <= b {
            let k = (f - a) / (b - a);
            return Color32::from_rgb((ca.r() as f32 + (cb.r() as f32 - ca.r() as f32) * k) as u8, (ca.g() as f32 + (cb.g() as f32 - ca.g() as f32) * k) as u8, (ca.b() as f32 + (cb.b() as f32 - ca.b() as f32) * k) as u8);
        }
    }
    GRADIENT[GRADIENT.len() - 1].1
}

/// Ein Pegelbalken von unten bis `top` (y-Wert) mit durchgehendem Verlauf über die ganze Fahrstrecke.
pub(crate) fn bar(painter: &egui::Painter, rect: Rect, top: f32) {
    if top >= rect.bottom() {
        return;
    }
    let mut mesh = Mesh::default();
    let steps = 24;
    let full = rect.height();
    for i in 0..=steps {
        let y = rect.bottom() - (rect.bottom() - top) * i as f32 / steps as f32;
        let color = gradient_at((rect.bottom() - y) / full);
        let n = mesh.vertices.len() as u32;
        mesh.colored_vertex(pos2(rect.left(), y), color);
        mesh.colored_vertex(pos2(rect.right(), y), color);
        if i > 0 {
            mesh.add_triangle(n - 2, n - 1, n);
            mesh.add_triangle(n - 1, n, n + 1);
        }
    }
    painter.add(Shape::mesh(mesh));
}

/// Zeichnet den Streifen in der verfügbaren Höhe und bearbeitet die Eingaben. `true`, wenn sich ein Wert geändert hat.
pub fn show(ui: &mut Ui, state: &mut State, meter: &Meter) -> bool {
    let height = ui.available_height().max(60.0);
    let (rect, _) = ui.allocate_exact_size(vec2(WIDTH, height), Sense::hover());
    let painter = ui.painter_at(rect);
    let compact = height < COMPACT;
    let before = *state;
    let id = ui.id().with("fader_strip");
    // Oben steht die Überschrift; alles andere rückt um `dy` nach unten
    let dy = 16.0;
    let at = |x: f32, y: f32| pos2(rect.left() + x, rect.top() + y + dy);

    painter.rect(rect.shrink(0.5), 6.0, PANEL, Stroke::new(1.0, EDGE), StrokeKind::Inside);
    painter.rect_filled(Rect::from_min_size(rect.min + vec2(6.0, 6.0), vec2(WIDTH - 12.0, 3.0)), 1.5, PURPLE);
    crate::strips::bold_text(&painter, rect.min + vec2(10.0, 22.0), egui::Align2::LEFT_CENTER, t("LAUTSTÄRKE", "VOLUME"), 12.0, PURPLE_DARK);

    // Balance: Drehregler oben. Ziehen (waagerecht oder senkrecht) dreht, Doppelklick stellt die Mitte ein.
    let knob = at(52.0, if compact { 30.0 } else { 40.0 });
    let radius = if compact { 12.0 } else { 15.0 };
    for i in 0..=10 {
        let a = (-135.0 + i as f32 * 27.0).to_radians();
        let (r1, r2) = (radius + 5.0, radius + if i % 5 == 0 { 10.0 } else { 8.0 });
        let dir = vec2(a.sin(), -a.cos());
        painter.line_segment([knob + dir * r1, knob + dir * r2], Stroke::new(1.2, if i == 5 { PURPLE_DARK } else { TICK }));
    }
    let knob_hit = Rect::from_center_size(knob, vec2(radius * 2.0 + 20.0, radius * 2.0 + 20.0));
    let response = ui.interact(knob_hit, id.with("balance"), Sense::click_and_drag()).on_hover_text(t("Balance. Ziehen zum Drehen, Doppelklick: Mitte", "Balance. Drag to turn, double-click: centre"));
    if response.hovered() || response.dragged() {
        ui.ctx().set_cursor_icon(CursorIcon::Grab);
    }
    if response.double_clicked() {
        state.balance = 0.0;
    } else if response.dragged() {
        let d = response.drag_delta();
        state.balance = (state.balance + (d.x - d.y) / 70.0).clamp(-1.0, 1.0);
        if state.balance.abs() < 0.02 {
            state.balance = 0.0;
        }
    }
    painter.circle(knob, radius, KEY, Stroke::new(1.0, KNOB_EDGE));
    let a = (state.balance * 135.0).to_radians();
    painter.line_segment([knob, knob + vec2(a.sin(), -a.cos()) * (radius - 2.0)], Stroke::new(2.5, PURPLE_DARK));
    if !compact {
        let font = egui::FontId::proportional(11.0);
        painter.text(at(12.0, 66.0), egui::Align2::LEFT_CENTER, "L", font.clone(), TEXT);
        painter.text(at(92.0, 66.0), egui::Align2::RIGHT_CENTER, "R", font.clone(), TEXT);
        painter.text(at(52.0, 68.0), egui::Align2::CENTER_CENTER, "BAL", font, TEXT_SOFT);
    }

    // Mute
    let mute_y = if compact { 56.0 } else { 78.0 };
    let mute = Rect::from_min_size(at(22.0, mute_y + 3.0), vec2(60.0, 20.0));
    let response = ui.interact(mute, id.with("mute"), Sense::click()).on_hover_text(t("Stumm schalten (der Fader bleibt stehen)", "Mute (the fader stays where it is)"));
    if response.clicked() {
        state.muted = !state.muted;
    }
    let on = state.muted;
    painter.rect(mute, 3.0, if on { PURPLE_DARK } else { KEY }, Stroke::new(1.0, if on { PURPLE_DEEP } else { SLOT_EDGE }), StrokeKind::Inside);
    painter.circle_filled(mute.left_center() + vec2(10.0, 0.0), 3.3, if on { Color32::WHITE } else { RIB });
    painter.text(mute.center() + vec2(5.0, 0.0), egui::Align2::CENTER_CENTER, "MUTE", egui::FontId::proportional(10.5), if on { Color32::WHITE } else { TEXT });

    // Anzeige unten
    let display = Rect::from_min_size(at(16.0, height - 32.0 - dy), vec2(72.0, 24.0));
    painter.rect(display, 3.0, Color32::WHITE, Stroke::new(1.0, EDGE), StrokeKind::Inside);
    let shown = db_text(state.db);
    painter.text(display.center(), egui::Align2::CENTER_CENTER, shown, egui::FontId::monospace(13.0), if on || state.db <= VOLUME_MIN_DB { Color32::from_rgb(0x87, 0x87, 0x87) } else { TEAL_DARK });

    // Fahrstrecke
    let top = rect.top() + mute_y + 40.0 + dy;
    let bottom = rect.bottom() - 46.0;
    let travel = (bottom - top).max(20.0);
    let y_of = |f: f32| top + f * travel;
    let to_fraction = |y: f32| ((y - top) / travel).clamp(0.0, 1.0);

    // Übersteuerung: die Lampe über den Balken leuchtet, wenn der Limiter eingreift oder der Ausgang voll ausgesteuert ist
    let clipped = !state.muted && (meter.limiting.is_some() || meter.clip_age < CLIP_HOLD_S);
    let lamp = Rect::from_min_size(pos2(rect.left() + 8.0, top - 12.0), vec2(19.0, 7.0));
    painter.rect(lamp, 2.0, if clipped { Color32::from_rgb(0xE2, 0x4B, 0x4A) } else { WELL }, Stroke::new(1.0, if clipped { Color32::from_rgb(0xA3, 0x2D, 0x2D) } else { EDGE }), StrokeKind::Inside);
    let tip = match meter.limiting {
        Some(db) if clipped => crate::tf!("Der Limiter senkt um {db:.1} dB ab: zu laut", "The limiter is turning down by {db:.1} dB: too loud"),
        _ if clipped => t("Voll ausgesteuert (Übersteuerung)", "Full scale (clipping)").to_string(),
        _ => t("Leuchtet bei Übersteuerung oder wenn der Limiter eingreift", "Lights up on clipping or when the limiter acts").to_string(),
    };
    ui.interact(lamp.expand(2.0), id.with("clip"), Sense::hover()).on_hover_text(tip);

    // Pegel: zwei durchgehende Balken, nach Fader und Limiter gemessen
    for c in 0..2 {
        let well = Rect::from_min_max(pos2(rect.left() + 8.0 + c as f32 * 11.0, top), pos2(rect.left() + 16.0 + c as f32 * 11.0, top + travel));
        painter.rect(well, 2.0, WELL, Stroke::new(1.0, EDGE), StrokeKind::Inside);
        if !state.muted {
            let level = meter.level[c];
            let inner = well.shrink2(vec2(0.5, 0.0));
            if level > VOLUME_MIN_DB {
                bar(&painter, inner, y_of(fraction_of_db(level)));
            }
            if meter.hold[c] > VOLUME_MIN_DB + 3.0 {
                let y = y_of(fraction_of_db(meter.hold[c])).clamp(top, top + travel - 2.0);
                painter.rect_filled(Rect::from_min_size(pos2(well.left(), y), vec2(8.0, 2.0)), 0.0, PURPLE_DEEP);
            }
        }
    }

    // Skala
    if !compact {
        let font = egui::FontId::proportional(11.0);
        for (label, db) in MARKS {
            let y = y_of(fraction_of_db(db));
            painter.line_segment([pos2(rect.left() + 31.0, y), pos2(rect.left() + 36.0, y)], Stroke::new(1.0, TICK));
            let zero = label == "0";
            painter.text(pos2(rect.left() + 39.0, y), egui::Align2::LEFT_CENTER, label, font.clone(), if zero { PURPLE_DEEP } else { TEXT_SOFT });
        }
    } else {
        let y = y_of(fraction_of_db(0.0));
        painter.line_segment([pos2(rect.left() + 31.0, y), pos2(rect.left() + 38.0, y)], Stroke::new(1.5, PURPLE_DEEP));
    }

    // Fader: Schlitz und Kappe
    let slot = Rect::from_min_max(pos2(rect.left() + 75.0, top - 2.0), pos2(rect.left() + 81.0, top + travel + 2.0));
    painter.rect(slot, 3.0, SLOT, Stroke::new(1.0, SLOT_EDGE), StrokeKind::Inside);
    let cap_y = y_of(fraction_of_db(state.db));
    let hit = Rect::from_min_max(pos2(rect.left() + 56.0, top - 24.0), pos2(rect.left() + 100.0, top + travel + 24.0));
    let response = ui.interact(hit, id.with("fader"), Sense::click_and_drag()).on_hover_text(t("Lautstärke. Ziehen oder Mausrad, Doppelklick: 0 dB", "Volume. Drag or scroll, double-click: 0 dB"));
    if response.hovered() || response.dragged() {
        ui.ctx().set_cursor_icon(CursorIcon::ResizeVertical);
    }
    if response.double_clicked() {
        state.db = 0.0;
    } else if response.dragged() {
        if let Some(p) = response.interact_pointer_pos() {
            state.db = db_of_fraction(to_fraction(p.y));
        }
    } else if response.hovered() {
        let scroll = ui.input(|i| i.smooth_scroll_delta.y);
        if scroll != 0.0 {
            state.db = db_of_fraction(to_fraction(cap_y - scroll));
        }
    }
    let cap_y = y_of(fraction_of_db(state.db));
    let cap = Rect::from_center_size(pos2(rect.left() + 78.0, cap_y), vec2(32.0, 44.0));
    painter.rect(cap, 3.0, Color32::from_rgb(0xF4, 0xF3, 0xFA), Stroke::new(1.0, KNOB_EDGE), StrokeKind::Inside);
    for i in 0..4 {
        for y in [cap.top() + 4.0 + i as f32 * 4.0, cap.bottom() - 15.0 + i as f32 * 4.0] {
            painter.line_segment([pos2(cap.left() + 3.0, y), pos2(cap.right() - 3.0, y)], Stroke::new(1.5, RIB));
        }
    }
    painter.rect_filled(Rect::from_center_size(cap.center(), vec2(32.0, 8.0)), 0.0, PURPLE);
    painter.line_segment([pos2(cap.left(), cap.center().y), pos2(cap.right(), cap.center().y)], Stroke::new(1.5, Color32::WHITE));

    *state != before
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn the_fader_law_is_monotonic_and_round_trips() {
        assert_eq!(fraction_of_db(10.0), 0.0);
        assert!((fraction_of_db(0.0) - 0.2).abs() < 1e-6);
        assert_eq!(fraction_of_db(VOLUME_MIN_DB), 1.0);
        let mut last = -1.0;
        for db in (-80..=10).rev() {
            let f = fraction_of_db(db as f32);
            assert!(f >= last, "{db} dB");
            last = f;
        }
        for db in [6.0f32, 0.0, -6.0, -25.0, -45.0] {
            assert!((db_of_fraction(fraction_of_db(db)) - db).abs() < 0.01, "{db}");
        }
        // Ganz unten ist die Lautstärke aus
        assert_eq!(db_of_fraction(1.0), VOLUME_MIN_DB);
        assert_eq!(db_of_fraction(0.99), VOLUME_MIN_DB);
        assert_eq!(db_text(VOLUME_MIN_DB), "−∞ dB");
        assert_eq!(db_text(-6.0), "−6.0 dB");
    }

    #[test]
    fn the_clip_lamp_stays_on_for_a_moment_after_full_scale() {
        let mut m = Meter::default();
        m.reset();
        assert!(m.clip_age >= CLIP_HOLD_S);
        m.update((1.0, 0.2), 0.03);
        assert!(m.clip_age < CLIP_HOLD_S);
        m.update((0.5, 0.2), 1.0);
        assert!(m.clip_age < CLIP_HOLD_S);
        m.update((0.5, 0.2), 1.0);
        assert!(m.clip_age >= CLIP_HOLD_S);
    }

    #[test]
    fn the_meter_rises_fast_falls_slowly_and_holds_a_peak() {
        let mut m = Meter::default();
        m.reset();
        m.update((0.5, 0.0), 0.03);
        assert!((m.level[0] - to_db(0.5)).abs() < 0.01 && m.level[1] <= VOLUME_MIN_DB + 0.01);
        m.update((0.0, 0.0), 0.1);
        assert!(m.level[0] < to_db(0.5) && m.level[0] > to_db(0.5) - 3.0);
        assert!((m.hold[0] - to_db(0.5)).abs() < 0.01);
    }
}
