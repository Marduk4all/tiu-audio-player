//! Farben im Stil der TIU-Audioprogramme (Ducker, Leveler): helle Oberfläche, Indigo als Hauptfarbe,
//! Türkis und Gold als Akzente. Werte übernommen aus `tiu-audio-ducker-gui/src/theme.rs`
//! (gleiche Familie, MIT OR Apache-2.0).

use egui::{Color32, CornerRadius, Stroke, Visuals};

/// Indigo (Symbol oben).
pub const ACCENT: Color32 = Color32::from_rgb(0x4C, 0x3B, 0xCF);
/// Türkis (Symbol unten).
pub const TEAL: Color32 = Color32::from_rgb(0x0E, 0x8F, 0x84);
pub const GOLD: Color32 = Color32::from_rgb(0xE8, 0xA3, 0x1A);
/// Orange für Hinweise (kräftiger als Gold).
pub const WARN: Color32 = Color32::from_rgb(0xE8, 0x6A, 0x0C);
pub const ERROR: Color32 = Color32::from_rgb(0xC6, 0x28, 0x28);

pub fn visuals() -> Visuals {
    let mut v = Visuals::light();
    v.panel_fill = Color32::from_rgb(0xF7, 0xF7, 0xFC);
    v.window_fill = Color32::WHITE;
    v.faint_bg_color = Color32::from_rgb(0xF0, 0xEF, 0xFA);
    v.extreme_bg_color = Color32::WHITE;
    v.hyperlink_color = ACCENT;
    v.error_fg_color = ERROR;
    v.warn_fg_color = WARN;
    v.selection.bg_fill = Color32::from_rgb(0xC9, 0xC3, 0xF5);
    v.selection.stroke = Stroke::new(1.0, ACCENT);
    let r = CornerRadius::same(6);
    let w = &mut v.widgets;
    w.inactive.weak_bg_fill = Color32::from_rgb(0xE6, 0xE4, 0xF7);
    w.inactive.bg_fill = Color32::from_rgb(0xD9, 0xD5, 0xF5);
    w.hovered.weak_bg_fill = Color32::from_rgb(0xD6, 0xD1, 0xF6);
    w.hovered.bg_fill = Color32::from_rgb(0xC9, 0xC3, 0xF5);
    w.hovered.bg_stroke = Stroke::new(1.0, ACCENT);
    w.active.weak_bg_fill = Color32::from_rgb(0xB8, 0xB0, 0xF0);
    w.active.bg_fill = ACCENT;
    w.active.bg_stroke = Stroke::new(1.0, ACCENT);
    for s in [&mut w.inactive, &mut w.hovered, &mut w.active, &mut w.open] {
        s.corner_radius = r;
    }
    v.slider_trailing_fill = true;
    v
}

/// Überschrift eines Abschnitts in Indigo.
pub fn heading(ui: &mut egui::Ui, text: impl Into<String>) {
    ui.label(egui::RichText::new(text.into()).strong().color(ACCENT));
}

/// Fetter Text. Die eingebaute egui-Schrift gibt es nur als „Ubuntu Light“; der Text wird mit kleinem waagerechtem
/// Versatz mehrfach gezeichnet (künstliches Fett), wie in der Kopfzeile.
pub fn bold_sized(ui: &mut egui::Ui, text: &str, size: f32) -> egui::Response {
    // 20 % weniger Schwärzung: die Textfarbe wird um ein Fünftel zum Weiß hin aufgehellt
    let color = ui.visuals().strong_text_color().lerp_to_gamma(egui::Color32::WHITE, 0.2);
    let galley = ui.painter().layout_no_wrap(text.to_string(), egui::FontId::proportional(size), color);
    let extra = size * 0.06;
    let (rect, resp) = ui.allocate_exact_size(galley.size() + egui::vec2(extra, 0.0), egui::Sense::hover());
    let steps = 3;
    for k in 0..=steps {
        ui.painter().galley(rect.min + egui::vec2(extra * k as f32 / steps as f32, 0.0), galley.clone(), color);
    }
    resp.widget_info(|| egui::WidgetInfo::labeled(egui::WidgetType::Label, true, text));
    resp
}

/// Fetter Text in der Größe des normalen Fließtexts (Spaltentitel).
pub fn bold(ui: &mut egui::Ui, text: &str) -> egui::Response {
    let size = egui::TextStyle::Body.resolve(ui.style()).size;
    bold_sized(ui, text, size)
}
