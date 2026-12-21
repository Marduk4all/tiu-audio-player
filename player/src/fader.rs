//! Der Lautstärke-Streifen: vertikaler Fader im Stil einer Mischpultkonsole mit Stereo-Pegelanzeige, Mute und
//! Balance (waagerechter Fader). Die Höhe richtet sich nach dem verfügbaren Platz, die Breite ist fest. Doppelklick
//! auf Fader oder Balance setzt auf die Grundwerte zurück.

use egui::{pos2, vec2, Color32, CursorIcon, Mesh, Rect, Sense, Shape, Stroke, StrokeKind, Ui};

use crate::engine::{VOLUME_MAX_DB, VOLUME_MIN_DB};
use crate::i18n::t;
use crate::theme::{on_fill, pal};

/// Breite des Streifens in Punkten.
pub const WIDTH: f32 = 78.0;
/// Höhe, unter der Skalenzahlen und Beschriftungen wegfallen.
const COMPACT: f32 = 230.0;


/// Teilung der Skala: (dB, Anteil der Fahrstrecke von oben). Nicht linear, wie bei einem Mischpult.
const LAW: [(f32, f32); 7] = [(10.0, 0.0), (0.0, 0.2), (-10.0, 0.4), (-20.0, 0.58), (-30.0, 0.72), (-40.0, 0.84), (VOLUME_MIN_DB, 1.0)];
/// Beschriftete Marken der Skala.
const MARKS: [(&str, f32); 7] = [("+10", 10.0), ("0", 0.0), ("-10", -10.0), ("-20", -20.0), ("-30", -30.0), ("-40", -40.0), ("−∞", VOLUME_MIN_DB)];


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
    let gradient = pal().gradient;
    for w in gradient.windows(2) {
        let ((a, ca), (b, cb)) = (w[0], w[1]);
        if f >= a && f <= b {
            let k = (f - a) / (b - a);
            return Color32::from_rgb((ca.r() as f32 + (cb.r() as f32 - ca.r() as f32) * k) as u8, (ca.g() as f32 + (cb.g() as f32 - ca.g() as f32) * k) as u8, (ca.b() as f32 + (cb.b() as f32 - ca.b() as f32) * k) as u8);
        }
    }
    gradient[gradient.len() - 1].1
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
    let at = |x: f32, y: f32| pos2(rect.left() + x, rect.top() + y);

    // Rahmen, Titel und Trennlinie wie bei den anderen Streifen; der Titel wird nur so weit verkleinert, wie der schmale Streifen verlangt
    crate::strips::frame(&painter, rect, true);
    let label = t("LAUTSTÄRKE", "VOLUME");
    let mut size = 12.0;
    while size > 8.0 && painter.layout_no_wrap(label.to_string(), egui::FontId::proportional(size), Color32::BLACK).size().x > WIDTH - 18.0 {
        size -= 0.5;
    }
    crate::strips::bold_text(&painter, rect.min + vec2(10.0, 22.0), egui::Align2::LEFT_CENTER, label, size, pal().purple_dark);
    crate::strips::rib(&painter, rect, 36.0);

    // Balance: waagerechter Fader, braucht nur wenig Höhe. Ziehen setzt die Stellung, Doppelklick die Mitte.
    let track = Rect::from_min_max(at(18.0, 50.0), at(WIDTH - 18.0, 56.0));
    let font = egui::FontId::proportional(10.5);
    painter.text(at(8.0, 53.0), egui::Align2::LEFT_CENTER, "L", font.clone(), pal().text);
    painter.text(at(WIDTH - 8.0, 53.0), egui::Align2::RIGHT_CENTER, "R", font, pal().text);
    painter.rect(track, 3.0, pal().slot, Stroke::new(1.0, pal().slot_edge), StrokeKind::Inside);
    painter.line_segment([pos2(track.center().x, track.bottom() + 2.0), pos2(track.center().x, track.bottom() + 6.0)], Stroke::new(1.2, pal().purple_dark));
    let hit = track.expand2(vec2(10.0, 9.0));
    let response = ui.interact(hit, id.with("balance"), Sense::click_and_drag()).on_hover_text(t("Balance. Ziehen, Doppelklick: Mitte", "Balance. Drag, double-click: centre"));
    if response.hovered() || response.dragged() {
        ui.ctx().set_cursor_icon(CursorIcon::ResizeHorizontal);
    }
    if response.double_clicked() {
        state.balance = 0.0;
    } else if response.dragged() {
        if let Some(p) = response.interact_pointer_pos() {
            let b = ((p.x - track.left()) / track.width() * 2.0 - 1.0).clamp(-1.0, 1.0);
            state.balance = if b.abs() < 0.06 { 0.0 } else { b };
        }
    }
    let bx = track.left() + (state.balance + 1.0) / 2.0 * track.width();
    let handle = Rect::from_center_size(pos2(bx, track.center().y), vec2(9.0, 16.0));
    painter.rect(handle, 3.0, pal().cap, Stroke::new(1.0, pal().knob_edge), StrokeKind::Inside);
    painter.line_segment([pos2(bx, handle.top() + 2.0), pos2(bx, handle.bottom() - 2.0)], Stroke::new(1.5, pal().purple_dark));

    // Mute
    let mute = Rect::from_min_size(at(9.0, 66.0), vec2(WIDTH - 18.0, 20.0));
    let response = ui.interact(mute, id.with("mute"), Sense::click()).on_hover_text(t("Stumm schalten (der Fader bleibt stehen)", "Mute (the fader stays where it is)"));
    if response.clicked() {
        state.muted = !state.muted;
    }
    let on = state.muted;
    painter.rect(mute, 3.0, if on { pal().purple_dark } else { pal().key }, Stroke::new(1.0, if on { pal().purple_deep } else { pal().slot_edge }), StrokeKind::Inside);
    painter.circle_filled(mute.left_center() + vec2(10.0, 0.0), 3.3, if on { on_fill() } else { pal().rib });
    painter.text(mute.center() + vec2(5.0, 0.0), egui::Align2::CENTER_CENTER, "MUTE", egui::FontId::proportional(10.5), if on { on_fill() } else { pal().text });

    // Anzeige unten, in der Höhe der unteren Tasten der anderen Streifen
    let display = Rect::from_min_size(at(6.0, height - 32.0), vec2(WIDTH - 12.0, 24.0));
    painter.rect(display, 3.0, pal().display, Stroke::new(1.0, pal().edge), StrokeKind::Inside);
    let shown = db_text(state.db);
    painter.text(display.center(), egui::Align2::CENTER_CENTER, shown, egui::FontId::monospace(12.0), if on || state.db <= VOLUME_MIN_DB { Color32::from_rgb(0x87, 0x87, 0x87) } else { pal().teal_dark });

    // Fahrstrecke
    let top = rect.top() + 112.0;
    let bottom = rect.bottom() - 46.0;
    let travel = (bottom - top).max(20.0);
    let y_of = |f: f32| top + f * travel;
    let to_fraction = |y: f32| ((y - top) / travel).clamp(0.0, 1.0);

    // Übersteuerung: die Lampe über den Balken leuchtet, wenn der Limiter eingreift oder der Ausgang voll ausgesteuert ist
    let clipped = !state.muted && (meter.limiting.is_some() || meter.clip_age < CLIP_HOLD_S);
    let lamp = Rect::from_min_size(pos2(rect.left() + 8.0, top - 12.0), vec2(19.0, 7.0));
    painter.rect(lamp, 2.0, if clipped { pal().red } else { pal().well }, Stroke::new(1.0, if clipped { pal().red_dark } else { pal().edge }), StrokeKind::Inside);
    let tip = match meter.limiting {
        Some(db) if clipped => crate::tf!("Der Limiter senkt um {db:.1} dB ab: zu laut", "The limiter is turning down by {db:.1} dB: too loud"),
        _ if clipped => t("Voll ausgesteuert (Übersteuerung)", "Full scale (clipping)").to_string(),
        _ => t("Leuchtet bei Übersteuerung oder wenn der Limiter eingreift", "Lights up on clipping or when the limiter acts").to_string(),
    };
    ui.interact(lamp.expand(2.0), id.with("clip"), Sense::hover()).on_hover_text(tip);

    // Pegel: zwei durchgehende Balken, nach Fader und Limiter gemessen
    for c in 0..2 {
        let well = Rect::from_min_max(pos2(rect.left() + 8.0 + c as f32 * 11.0, top), pos2(rect.left() + 16.0 + c as f32 * 11.0, top + travel));
        painter.rect(well, 2.0, pal().well, Stroke::new(1.0, pal().edge), StrokeKind::Inside);
        if !state.muted {
            let level = meter.level[c];
            let inner = well.shrink2(vec2(0.5, 0.0));
            if level > VOLUME_MIN_DB {
                bar(&painter, inner, y_of(fraction_of_db(level)));
            }
            if meter.hold[c] > VOLUME_MIN_DB + 3.0 {
                let y = y_of(fraction_of_db(meter.hold[c])).clamp(top, top + travel - 2.0);
                painter.rect_filled(Rect::from_min_size(pos2(well.left(), y), vec2(8.0, 2.0)), 0.0, pal().purple_deep);
            }
        }
    }

    // Skala
    if !compact {
        let font = egui::FontId::proportional(10.0);
        for (label, db) in MARKS {
            let y = y_of(fraction_of_db(db));
            painter.line_segment([pos2(rect.left() + 29.0, y), pos2(rect.left() + 33.0, y)], Stroke::new(1.0, pal().tick));
            let zero = label == "0";
            painter.text(pos2(rect.left() + 35.0, y), egui::Align2::LEFT_CENTER, label, font.clone(), if zero { pal().purple_deep } else { pal().text_soft });
        }
    } else {
        let y = y_of(fraction_of_db(0.0));
        painter.line_segment([pos2(rect.left() + 29.0, y), pos2(rect.left() + 36.0, y)], Stroke::new(1.5, pal().purple_deep));
    }

    // Fader: Schlitz und Kappe
    let slot = Rect::from_min_max(pos2(rect.left() + 61.0, top - 2.0), pos2(rect.left() + 67.0, top + travel + 2.0));
    painter.rect(slot, 3.0, pal().slot, Stroke::new(1.0, pal().slot_edge), StrokeKind::Inside);
    let cap_y = y_of(fraction_of_db(state.db));
    let hit = Rect::from_min_max(pos2(rect.left() + 48.0, top - 24.0), pos2(rect.right() - 2.0, top + travel + 24.0));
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
    let cap = Rect::from_center_size(pos2(rect.left() + 64.0, cap_y), vec2(24.0, 44.0));
    painter.rect(cap, 3.0, pal().cap, Stroke::new(1.0, pal().knob_edge), StrokeKind::Inside);
    for i in 0..4 {
        for y in [cap.top() + 4.0 + i as f32 * 4.0, cap.bottom() - 15.0 + i as f32 * 4.0] {
            painter.line_segment([pos2(cap.left() + 3.0, y), pos2(cap.right() - 3.0, y)], Stroke::new(1.5, pal().rib));
        }
    }
    painter.rect_filled(Rect::from_center_size(cap.center(), vec2(24.0, 8.0)), 0.0, pal().purple);
    painter.line_segment([pos2(cap.left(), cap.center().y), pos2(cap.right(), cap.center().y)], Stroke::new(1.5, pal().cap_line));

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
