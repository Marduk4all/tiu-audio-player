//! Die Streifen neben der Warteschlange, im Stil des Lautstärke-Streifens (`fader.rs`):
//! Transport, Vinyl, Röhre, die Loudness hinter der Lautstärke und der True-Peak-Limiter. Alles ist gemalt; die Streifen
//! halten keinen Zustand außer der Glättung der Anzeigen. Sie bekommen die Werte und melden Eingaben zurück.

use egui::{pos2, vec2, Align2, Color32, CursorIcon, FontId, Pos2, Rect, Sense, Shape, Stroke, StrokeKind, Ui};

use crate::fader::bar;
use crate::i18n::t;
use crate::tf;
use crate::theme::{on_fill, pal};

/// Breite von Transport, Vinyl und Röhre.
pub const WIDE: f32 = 176.0;
/// Breite des Loudness-Streifens: drei Viertel der breiten Streifen.
pub const LOUD_WIDTH: f32 = WIDE * 0.75;
/// Breite des Limiters.
pub const NARROW: f32 = 78.0;
/// Abstand zwischen den Streifen.
pub const GAP: f32 = 3.0;

/// Gesamtbreite der vollen Reihe: drei breite (Transport, Vinyl, Röhre), Loudness, EQ, Lautstärke, Limiter und die Abstände.
pub const ROW_WIDTH: f32 = 3.0 * WIDE + LOUD_WIDTH + crate::fader::WIDTH + 2.0 * NARROW + 6.0 * GAP;

/// Mindestbreite der Warteschlange: sie bleibt immer sichtbar, die Streifen weichen ihr.
pub const QUEUE_MIN_WIDTH: f32 = 340.0;

/// Welche Streifen bei der verfügbaren Breite zu sehen sind. Transport und Lautstärke bleiben nach Möglichkeit immer;
/// zuerst fällt das Album weg, dann der Limiter, dann Vinyl und Röhre, zuletzt Loudness und EQ.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub struct Plan {
    /// Überhaupt Streifen (Transport und Lautstärke passen neben die Warteschlange); sonst die Knöpfe oben.
    pub strips: bool,
    pub album: bool,
    pub limiter: bool,
    pub vinyl_tube: bool,
    pub loud_eq: bool,
}

impl Plan {
    /// Alles sichtbar.
    pub const FULL: Plan = Plan { strips: true, album: true, limiter: true, vinyl_tube: true, loud_eq: true };

    /// Plan für die Breite des Bereichs unten (Warteschlange und Streifen zusammen).
    pub fn for_width(avail: f32) -> Plan {
        // Ränder und Trenner des Bereichs
        let mut free = avail - QUEUE_MIN_WIDTH - 12.0;
        let base = WIDE + crate::fader::WIDTH + GAP + 2.0;
        if free < base {
            return Plan { strips: false, album: false, limiter: false, vinyl_tube: false, loud_eq: false };
        }
        free -= base;
        let mut plan = Plan { strips: true, album: false, limiter: false, vinyl_tube: false, loud_eq: false };
        // In der Reihenfolge, in der sie zuletzt verschwinden; sobald einer nicht mehr passt, fallen auch die übrigen weg
        let steps = [LOUD_WIDTH + NARROW + 2.0 * GAP, 2.0 * WIDE + 2.0 * GAP, NARROW + GAP, ALBUM_WIDTH + GAP];
        for (i, w) in steps.into_iter().enumerate() {
            if free < w {
                break;
            }
            free -= w;
            match i {
                0 => plan.loud_eq = true,
                1 => plan.vinyl_tube = true,
                2 => plan.limiter = true,
                _ => plan.album = true,
            }
        }
        plan
    }

    /// Breite der Streifenreihe (ohne Album) in Punkt.
    pub fn row_width(&self) -> f32 {
        let mut widths = vec![WIDE, crate::fader::WIDTH];
        if self.vinyl_tube {
            widths.extend([WIDE, WIDE]);
        }
        if self.loud_eq {
            widths.extend([LOUD_WIDTH, NARROW]);
        }
        if self.limiter {
            widths.push(NARROW);
        }
        widths.iter().sum::<f32>() + (widths.len() - 1) as f32 * GAP
    }
}

/// Breite des Album-Streifens: das Cover ist quadratisch und nimmt rund zwei Drittel der Höhe ein.
pub const ALBUM_WIDTH: f32 = 240.0;

/// Feste Höhe aller Streifen. Ist die Zeile darunter niedriger, scrollt die Reihe.
pub const HEIGHT: f32 = 336.0;

/// Fenster der Messinstrumente (wie das Zeigerinstrument): Cremeweiß.

// ------------------------------------------------------------------ gemeinsame Bausteine

pub(crate) fn frame(painter: &egui::Painter, rect: Rect, on: bool) {
    painter.rect(rect.shrink(0.5), 6.0, pal().panel, Stroke::new(1.0, pal().edge), StrokeKind::Inside);
    painter.rect_filled(Rect::from_min_size(rect.min + vec2(6.0, 6.0), vec2(rect.width() - 12.0, 3.0)), 1.5, if on { pal().purple } else { pal().slot_edge });
}

/// Fetter Text: die eingebaute Schrift gibt es nur in einem Schnitt, darum wird der Text wie in der Kopfzeile mit
/// kleinem waagerechtem Versatz mehrfach gezeichnet.
pub(crate) fn bold_text(painter: &egui::Painter, pos: Pos2, align: Align2, text: &str, size: f32, color: Color32) {
    let extra = size * 0.07;
    let steps = 3;
    for k in 0..=steps {
        painter.text(pos + vec2(extra * k as f32 / steps as f32, 0.0), align, text, FontId::proportional(size), color);
    }
}

pub(crate) fn title(painter: &egui::Painter, rect: Rect, text: &str) {
    bold_text(painter, rect.min + vec2(10.0, 22.0), Align2::LEFT_CENTER, text, 12.0, pal().purple_dark);
}

/// Höhe der (oberen) Regler bei allen Streifen, gleich wie beim Treble-Regler des EQ, und Abstand zum zweiten Regler darunter.
const KNOB_Y: f32 = 190.0;
const KNOB_STEP: f32 = 60.0;

/// Größe und Lage des Ein/Aus-Schalters oben rechts; bei allen Streifen gleich.
const POWER: egui::Vec2 = vec2(26.0, 20.0);
fn power_rect(rect: Rect) -> Rect {
    Rect::from_min_size(pos2(rect.right() - POWER.x - 6.0, rect.top() + 13.0), POWER)
}

/// Ein/Aus-Schalter mit dem Ein/Aus-Symbol (Kreisbogen mit Strich), grün, wenn an. Ohne Text.
fn power_key(ui: &mut Ui, painter: &egui::Painter, rect: Rect, id: egui::Id, on: bool, enabled: bool, tip: &str) -> bool {
    let response = ui.interact(rect, id, if enabled { Sense::click() } else { Sense::hover() }).on_hover_text(tip);
    let hot = enabled && response.hovered();
    let green = pal().green;
    let (fill, stroke, ink) = if on { (green.gamma_multiply(0.18), green, green) } else { (if hot { pal().hot } else { pal().key }, if hot { pal().purple_dark } else { pal().knob_edge }, pal().text_soft) };
    painter.rect(rect, 4.0, fill, Stroke::new(1.0, stroke), StrokeKind::Inside);
    let ink = if enabled { ink } else { pal().tick };
    let c = rect.center() + vec2(0.0, 0.5);
    let r = 5.0;
    // Bogen von oben rechts (35°) im Uhrzeigersinn über unten bis oben links (325°); oben bleibt die Lücke für den Strich
    let pts: Vec<Pos2> = (0..=20).map(|i| {
        let a = (35.0 + 290.0 * i as f32 / 20.0).to_radians();
        c + vec2(a.sin(), -a.cos()) * r
    }).collect();
    painter.add(egui::Shape::line(pts, Stroke::new(1.6, ink)));
    painter.line_segment([c + vec2(0.0, -r - 1.0), c + vec2(0.0, -1.0)], Stroke::new(1.6, ink));
    enabled && response.clicked()
}

pub(crate) fn rib(painter: &egui::Painter, rect: Rect, y: f32) {
    painter.line_segment([pos2(rect.left() + 10.0, rect.top() + y), pos2(rect.right() - 10.0, rect.top() + y)], Stroke::new(1.0, pal().edge));
}

pub(crate) fn clip(ui: &Ui, painter: &egui::Painter, text: &str, font: &FontId, max_w: f32) -> String {
    let width = |s: &str| painter.layout_no_wrap(s.to_string(), font.clone(), Color32::BLACK).size().x;
    let _ = ui;
    if width(text) <= max_w {
        return text.to_string();
    }
    let mut s: String = text.to_string();
    while !s.is_empty() && width(&format!("{s}…")) > max_w {
        s.pop();
    }
    format!("{s}…")
}

/// Taste mit Lampe. `lamp` ist die Farbe bei „an“.
fn key(ui: &mut Ui, painter: &egui::Painter, rect: Rect, id: egui::Id, label: &str, on: bool, enabled: bool, lamp: (Color32, Color32), tip: &str) -> bool {
    let response = ui.interact(rect, id, if enabled { Sense::click() } else { Sense::hover() });
    let response = if tip.is_empty() { response } else { response.on_hover_text(tip) };
    let hot = enabled && response.hovered();
    let (fill, stroke, text) = if on { (lamp.1.gamma_multiply(0.18), lamp.0, lamp.0) } else { (if hot { pal().hot } else { pal().key }, if hot { pal().purple_dark } else { pal().knob_edge }, pal().text_soft) };
    painter.rect(rect, 4.0, fill, Stroke::new(1.0, stroke), StrokeKind::Inside);
    let lamp_center = pos2(rect.left() + 9.0, rect.center().y);
    painter.circle(lamp_center, 3.3, if on { lamp.0 } else { pal().rib }, Stroke::new(1.0, if on { lamp.0 } else { pal().slot_edge }));
    painter.text(pos2(rect.center().x + 4.0, rect.center().y), Align2::CENTER_CENTER, label, FontId::proportional(10.5), if enabled { text } else { pal().tick });
    enabled && response.clicked()
}

/// Zeigt `text` als Hinweis am Mauszeiger, wenn die Maus eine Sekunde lang über `rect` verweilt hat.
/// Unabhängig vom Hilfeschalter (der die übrigen Hinweise steuert).
fn hover_help(ui: &mut Ui, rect: Rect, id: egui::Id, text: &str) {
    let now = ui.input(|i| i.time);
    let inside = ui.rect_contains_pointer(rect);
    let since = ui.data_mut(|d| {
        let slot = d.get_temp_mut_or_insert_with::<Option<f64>>(id, || None);
        if !inside {
            *slot = None;
        } else if slot.is_none() {
            *slot = Some(now);
        }
        *slot
    });
    let Some(start) = since else { return };
    if now - start >= 1.0 {
        egui::Tooltip::always_open(ui.ctx().clone(), ui.layer_id(), id, egui::PopupAnchor::Pointer).show(|ui| {
            ui.set_max_width(260.0);
            ui.label(text);
        });
    } else {
        ui.ctx().request_repaint_after(std::time::Duration::from_millis(100));
    }
}

pub(crate) fn lcd(painter: &egui::Painter, rect: Rect) {
    painter.rect(rect, 3.0, pal().lcd, Stroke::new(1.0, pal().lcd_edge), StrokeKind::Inside);
}

fn window(painter: &egui::Painter, rect: Rect) {
    painter.rect(rect, 4.0, pal().cream, Stroke::new(1.0, pal().cream_edge), StrokeKind::Inside);
}

/// Drehregler mit Skala. `norm` 0 bis 1; Ziehen dreht, Doppelklick stellt `default_norm` ein. Gibt den neuen Wert zurück.
#[allow(clippy::too_many_arguments)]
fn knob(ui: &mut Ui, painter: &egui::Painter, center: Pos2, id: egui::Id, label: &str, value_text: &str, norm: f32, default_norm: f32, enabled: bool, compact: bool, tip: &str) -> Option<f32> {
    knob_sized(ui, painter, center, 14.0, id, label, value_text, norm, default_norm, enabled, compact, tip)
}

/// Wie [`knob`], mit wählbarem Radius (kleine Regler: 9 Punkt).
#[allow(clippy::too_many_arguments)]
fn knob_sized(ui: &mut Ui, painter: &egui::Painter, center: Pos2, radius: f32, id: egui::Id, label: &str, value_text: &str, norm: f32, default_norm: f32, enabled: bool, compact: bool, tip: &str) -> Option<f32> {
    for i in 0..=10 {
        let a = (-135.0 + i as f32 * 27.0).to_radians();
        let dir = vec2(a.sin(), -a.cos());
        painter.line_segment([center + dir * (radius + 4.0), center + dir * (radius + if i % 5 == 0 { 8.0 } else { 6.5 })], Stroke::new(1.1, pal().tick));
    }
    let hit = Rect::from_center_size(center, vec2(radius * 2.0 + 18.0, radius * 2.0 + 18.0));
    let response = ui.interact(hit, id, if enabled { Sense::click_and_drag() } else { Sense::hover() }).on_hover_text(tip);
    if enabled && (response.hovered() || response.dragged()) {
        ui.ctx().set_cursor_icon(CursorIcon::Grab);
    }
    let mut out = None;
    if enabled && response.double_clicked() {
        out = Some(default_norm);
    } else if enabled && response.dragged() {
        let d = response.drag_delta();
        out = Some((norm + (d.x - d.y) / 160.0).clamp(0.0, 1.0));
    }
    let shown = out.unwrap_or(norm);
    painter.circle(center, radius, pal().key, Stroke::new(1.0, pal().knob_edge));
    let a = ((shown - 0.5) * 270.0).to_radians();
    painter.line_segment([center, center + vec2(a.sin(), -a.cos()) * (radius - 2.0)], Stroke::new(2.5, if enabled { pal().purple_dark } else { pal().tick }));
    if compact {
        // Beschriftung und Wert in einer Zeile (schmaler Streifen), als Ganzes unter dem Regler zentriert
        let lf = FontId::proportional(10.0);
        let vf = FontId::monospace(10.0);
        let lw = painter.layout_no_wrap(label.to_string(), lf.clone(), pal().text_soft).size().x;
        let vw = painter.layout_no_wrap(value_text.to_string(), vf.clone(), pal().text_soft).size().x;
        let left = center.x - (lw + 4.0 + vw) / 2.0;
        let y = center.y + radius + 15.0;
        painter.text(pos2(left, y), Align2::LEFT_CENTER, label, lf, pal().text_soft);
        painter.text(pos2(left + lw + 4.0, y), Align2::LEFT_CENTER, value_text, vf, if enabled { pal().teal_dark } else { pal().tick });
    } else {
        painter.text(center + vec2(0.0, radius + 14.0), Align2::CENTER_CENTER, label, FontId::proportional(10.0), pal().text_soft);
        painter.text(center + vec2(0.0, radius + 26.0), Align2::CENTER_CENTER, value_text, FontId::monospace(10.5), if enabled { pal().teal_dark } else { pal().tick });
    }
    out
}

fn arc(center: Pos2, radius: f32, from_deg: f32, to_deg: f32) -> Vec<Pos2> {
    let steps = 24;
    (0..=steps)
        .map(|i| {
            let a = (from_deg + (to_deg - from_deg) * i as f32 / steps as f32).to_radians();
            center + vec2(a.sin(), -a.cos()) * radius
        })
        .collect()
}

// ------------------------------------------------------------------ Transport

/// Wiederholung: aus, alle, einer.
#[derive(Clone, Copy, PartialEq, Eq, Default)]
pub enum Repeat {
    #[default]
    Off,
    All,
    One,
}

impl Repeat {
    pub fn next(self) -> Self {
        match self {
            Repeat::Off => Repeat::All,
            Repeat::All => Repeat::One,
            Repeat::One => Repeat::Off,
        }
    }
}

pub struct TransportView {
    pub title: Option<String>,
    pub artist: Option<String>,
    pub position: f64,
    pub duration: f64,
    pub playing: bool,
    pub has_tracks: bool,
    pub repeat: Repeat,
    pub shuffle: bool,
    pub pure_direct: bool,
    /// Bypass und Blindtest: gesperrt.
    pub locked: bool,
    pub cpu: Option<f32>,
    /// Mittlerer Takt des Programms in GHz (macOS).
    pub ghz: Option<f32>,
    /// Sparmodus: 0 aus, 1 Eco, 2 Eco+ (Marke neben der CPU-Anzeige).
    pub eco: u32,
    /// Kurzangabe zu Quelle und Qualität („Library · FLAC · 912 kbps“) und ausführlich für den Tooltip.
    pub info: Option<(String, String, Option<u8>)>,
    pub blind: bool,
    /// Zeit in Sekunden (für den Lauftext).
    pub time: f64,
}

#[derive(Clone, Copy, PartialEq, Eq)]
pub enum TransportAct {
    Prev,
    PlayPause,
    Next,
    Repeat,
    Shuffle,
    PureDirect,
}

fn mmss(secs: f64) -> String {
    let s = secs.max(0.0) as u64;
    format!("{}:{:02}", s / 60, s % 60)
}

/// Eckige Transporttaste mit einem Symbol aus Dreiecken und Balken.
fn square_button(ui: &mut Ui, painter: &egui::Painter, rect: Rect, id: egui::Id, enabled: bool, primary: bool, tip: &str, icon: impl FnOnce(&egui::Painter, Rect, Color32)) -> bool {
    let response = ui.interact(rect, id, if enabled { Sense::click() } else { Sense::hover() }).on_hover_text(tip);
    let hot = enabled && response.hovered();
    let (fill, stroke, ink) = if primary {
        (if hot { pal().purple_dark } else { pal().purple }, pal().purple_deep, on_fill())
    } else {
        (if hot { pal().hot } else { pal().key }, if hot { pal().purple_dark } else { pal().knob_edge }, pal().purple_dark)
    };
    painter.rect(rect, 5.0, fill, Stroke::new(1.0, stroke), StrokeKind::Inside);
    icon(painter, rect, if enabled { ink } else { pal().tick });
    enabled && response.clicked()
}

pub fn transport(ui: &mut Ui, height: f32, v: &TransportView) -> Option<TransportAct> {
    let (rect, _) = ui.allocate_exact_size(vec2(WIDE, height), Sense::hover());
    let painter = ui.painter_at(rect);
    let id = egui::Id::new("strip_transport");
    let at = |x: f32, y: f32| pos2(rect.left() + x, rect.top() + y);
    let mut act = None;
    frame(&painter, rect, true);
    title(&painter, rect, "TRANSPORT");
    rib(&painter, rect, 36.0);

    // CPU: Zeigerinstrument (Oberkante wie die Fenster von Vinyl und Röhre, Unterkante unverändert)
    let vu = Rect::from_min_size(at(10.0, 42.0), vec2(WIDE - 20.0, 88.0));
    window(&painter, vu);
    let pivot = vu.center_bottom() + vec2(0.0, -25.0);
    let r = 46.0;
    painter.add(Shape::line(arc(pivot, r, -50.0, 50.0), Stroke::new(1.2, pal().text_soft)));
    // Warnschwellen wie die Zahl oben: ab 50 % gelb, ab 80 % rot
    painter.add(Shape::line(arc(pivot, r, 0.0, 30.0), Stroke::new(4.0, crate::theme::GOLD)));
    painter.add(Shape::line(arc(pivot, r, 30.0, 50.0), Stroke::new(4.0, pal().red)));
    for i in 0..=10 {
        let a = (-50.0 + i as f32 * 10.0).to_radians();
        let dir = vec2(a.sin(), -a.cos());
        painter.line_segment([pivot + dir * r, pivot + dir * (r + if i % 5 == 0 { 7.0 } else { 4.0 })], Stroke::new(1.2, pal().text_soft));
    }
    let load = v.cpu.unwrap_or(0.0).clamp(0.0, 100.0);
    let a = (-50.0 + load).to_radians();
    painter.line_segment([pivot, pivot + vec2(a.sin(), -a.cos()) * (r - 4.0)], Stroke::new(1.5, pal().purple_deep));
    painter.circle_filled(pivot, 4.0, pal().purple_dark);
    painter.text(vu.left_top() + vec2(8.0, 10.0), Align2::LEFT_CENTER, "CPU", FontId::proportional(10.5), pal().purple_dark);
    if v.eco > 0 {
        // Kleine Marke hinter „CPU“: der Sparmodus ist an
        let label = if v.eco > 1 { "ECO+" } else { "ECO" };
        let pill = Rect::from_min_size(vu.left_top() + vec2(33.0, 3.0), vec2(if v.eco > 1 { 30.0 } else { 26.0 }, 14.0));
        painter.rect(pill, 7.0, pal().purple, Stroke::new(1.0, pal().purple_deep), StrokeKind::Inside);
        painter.text(pill.center(), Align2::CENTER_CENTER, label, FontId::proportional(8.5), on_fill());
    }
    painter.text(vu.center_bottom() + vec2(0.0, -9.0), Align2::CENTER_CENTER, v.cpu.map_or("– %".to_string(), |p| format!("{p:.0} %")), FontId::monospace(13.0), if load >= 80.0 { pal().red_dark } else if load >= 50.0 { crate::theme::warn() } else { pal().teal_dark });
    if let Some(g) = v.ghz {
        painter.text(vu.right_top() + vec2(-8.0, 10.0), Align2::RIGHT_CENTER, format!("{g:.1} GHz"), FontId::monospace(10.0), pal().text_soft);
    }
    ui.interact(vu, id.with("cpu"), Sense::hover()).on_hover_text(t(
        "Rechenlast des Röhrenklangs, bezogen auf einen Prozessorkern. Über 100 % kommt die Berechnung nicht mehr hinterher; bis etwa 80 % ist alles sicher (rot ab 80 %). „– %“: gerade keine Wiedergabe. „ECO“: Sparmodus an (Optionen); die Prozentzahl sinkt dann kaum, weil der Prozessor langsamer taktet, der Stromverbrauch aber schon. „GHz“: mittlerer Takt, mit dem der Player gerade rechnet (verbrauchte Zyklen je Rechenzeit); er fällt im Sparmodus.",
        "Computing load of the tube sound, relative to one processor core. Above 100 % the computation cannot keep up; up to about 80 % everything is safe (red from 80 %). “– %”: nothing playing right now. “ECO”: eco mode on (Options); the percentage then barely drops because the processor clocks lower, but the power use does. “GHz”: average clock the player is computing at (cycles used per processing time); it falls in eco mode.",
    ));

    // Titel und Zeit
    let display = Rect::from_min_size(at(10.0, 136.0), vec2(WIDE - 20.0, 62.0));
    lcd(&painter, display);
    let name = match (&v.title, v.blind) {
        (_, true) => t("Blindtest läuft", "Blind test running").to_string(),
        (Some(title), _) => match &v.artist {
            Some(a) => format!("{a} – {title}"),
            None => title.clone(),
        },
        (None, _) => t("Kein Titel läuft", "Nothing playing").to_string(),
    };
    // Passt der Text nicht in die Anzeige, läuft er durch (Lauftext), sonst steht er in der Mitte
    let font = FontId::proportional(11.5);
    let galley = painter.layout_no_wrap(name, font, pal().title);
    let line = Rect::from_min_max(display.left_top() + vec2(6.0, 1.0), display.right_top() + vec2(-6.0, 21.0));
    let text_painter = painter.with_clip_rect(line);
    let text_y = line.center().y - galley.size().y / 2.0;
    if galley.size().x <= line.width() {
        text_painter.galley(pos2(line.center().x - galley.size().x / 2.0, text_y), galley, pal().title);
    } else {
        let cycle = galley.size().x + 36.0;
        // Kurz stehen bleiben, dann mit etwa 32 Punkt je Sekunde laufen
        let t = v.time % ((cycle as f64) / 32.0 + 1.5);
        let offset = ((t - 1.5).max(0.0) * 32.0) as f32;
        text_painter.galley(pos2(line.left() - offset, text_y), galley.clone(), pal().title);
        text_painter.galley(pos2(line.left() - offset + cycle, text_y), galley, pal().title);
        ui.ctx().request_repaint_after(std::time::Duration::from_millis(33));
    }
    let time = format!("{} / {}", mmss(v.position), if v.duration > 0.0 { mmss(v.duration) } else { "--:--".into() });
    painter.text(display.center_top() + vec2(0.0, 43.0), Align2::CENTER_CENTER, time, FontId::monospace(14.0), pal().teal_dark);
    if let Some((short, long, channels)) = v.info.as_ref().filter(|_| !v.blind) {
        // Kurzangabe, am Ende das Kanalsymbol (gemalt, kein Text): ein Kreis = Mono, zwei überlappende = Stereo
        let galley = painter.layout_no_wrap(short.clone(), FontId::proportional(9.5), pal().text_soft);
        let sym_w = match channels { Some(1) => 6.3, Some(_) => 10.5, None => 0.0 };
        let total = galley.size().x + if sym_w > 0.0 { 5.0 + sym_w } else { 0.0 };
        let left = display.center().x - total / 2.0;
        let cy = display.top() + 27.0;
        let clip = painter.with_clip_rect(display.shrink2(vec2(2.0, 0.0)));
        clip.galley(pos2(left, cy - galley.size().y / 2.0), galley.clone(), pal().text_soft);
        if let Some(n) = channels {
            let x = left + galley.size().x + 5.0;
            let stroke = Stroke::new(1.0, pal().text_soft);
            clip.circle_stroke(pos2(x + 2.8, cy), 2.8, stroke);
            if *n != 1 {
                clip.circle_stroke(pos2(x + 7.7, cy), 2.8, stroke);
            }
        }
        ui.interact(display, id.with("info"), Sense::hover()).on_hover_text(long);
    }
    let track = Rect::from_min_size(display.left_bottom() + vec2(6.0, -8.0), vec2(display.width() - 12.0, 3.0));
    painter.rect_filled(track, 1.5, pal().green_track);
    if v.duration > 0.0 {
        let w = track.width() * (v.position / v.duration).clamp(0.0, 1.0) as f32;
        painter.rect_filled(Rect::from_min_size(track.min, vec2(w, 3.0)), 1.5, pal().green);
    }

    // Tasten: Zurück, Play/Pause, Weiter (eckig)
    // Von unten gerechnet: die Pure-Direct-Taste schließt wie die Tasten der anderen Streifen 8 Punkt über dem Rand ab
    let y = height - 120.0;
    let ink = |painter: &egui::Painter, rect: Rect, color: Color32, kind: u8| {
        let c = rect.center();
        match kind {
            0 => {
                painter.rect_filled(Rect::from_center_size(c + vec2(-6.0, 0.0), vec2(2.5, 12.0)), 0.5, color);
                painter.add(Shape::convex_polygon(vec![c + vec2(7.0, -6.5), c + vec2(-3.0, 0.0), c + vec2(7.0, 6.5)], color, Stroke::NONE));
            }
            1 => {
                painter.rect_filled(Rect::from_center_size(c + vec2(6.0, 0.0), vec2(2.5, 12.0)), 0.5, color);
                painter.add(Shape::convex_polygon(vec![c + vec2(-7.0, -6.5), c + vec2(3.0, 0.0), c + vec2(-7.0, 6.5)], color, Stroke::NONE));
            }
            2 => {
                painter.rect_filled(Rect::from_center_size(c + vec2(-5.0, 0.0), vec2(5.0, 16.0)), 1.0, color);
                painter.rect_filled(Rect::from_center_size(c + vec2(5.0, 0.0), vec2(5.0, 16.0)), 1.0, color);
            }
            _ => {
                painter.add(Shape::convex_polygon(vec![c + vec2(-6.0, -9.0), c + vec2(8.0, 0.0), c + vec2(-6.0, 9.0)], color, Stroke::NONE));
            }
        }
    };
    let prev = Rect::from_min_size(at(12.0, y + 6.0), vec2(36.0, 36.0));
    let play = Rect::from_min_size(at(58.0, y), vec2(60.0, 48.0));
    let next = Rect::from_min_size(at(128.0, y + 6.0), vec2(36.0, 36.0));
    if square_button(ui, &painter, prev, id.with("prev"), v.has_tracks, false, t("Vorheriger Titel", "Previous track"), |p, r, c| ink(p, r, c, 0)) {
        act = Some(TransportAct::Prev);
    }
    let kind = if v.playing { 2 } else { 3 };
    if square_button(ui, &painter, play, id.with("play"), v.has_tracks, true, t("Wiedergabe / Pause (Leertaste)", "Play / pause (space bar)"), |p, r, c| ink(p, r, c, kind)) {
        act = Some(TransportAct::PlayPause);
    }
    if square_button(ui, &painter, next, id.with("next"), v.has_tracks, false, t("Nächster Titel", "Next track"), |p, r, c| ink(p, r, c, 1)) {
        act = Some(TransportAct::Next);
    }

    // Wiederholen und Zufall
    let ky = height - 62.0;
    let purple = (pal().purple_dark, pal().purple);
    let (rep_label, rep_tip) = match v.repeat {
        Repeat::Off => (t("REPEAT", "REPEAT").to_string(), t("Wiederholen: aus. Klick: die ganze Warteschlange wiederholen", "Repeat: off. Click: repeat the whole queue")),
        Repeat::All => (t("REPEAT ALLE", "REPEAT ALL").to_string(), t("Wiederholen: die ganze Warteschlange. Klick: nur diesen Titel", "Repeat: the whole queue. Click: this track only")),
        Repeat::One => (t("REPEAT 1", "REPEAT 1").to_string(), t("Wiederholen: nur dieser Titel. Klick: aus", "Repeat: this track only. Click: off")),
    };
    if key(ui, &painter, Rect::from_min_size(at(10.0, ky), vec2(80.0, 24.0)), id.with("repeat"), &rep_label, v.repeat != Repeat::Off, true, purple, rep_tip) {
        act = Some(TransportAct::Repeat);
    }
    if key(ui, &painter, Rect::from_min_size(at(96.0, ky), vec2(70.0, 24.0)), id.with("shuffle"), "SHUFFLE", v.shuffle, true, purple, t("Zufällige Reihenfolge: der nächste Titel wird aus der Warteschlange gewürfelt", "Random order: the next track is picked at random from the queue")) {
        act = Some(TransportAct::Shuffle);
    }
    // Pure Direct
    let warn = (crate::theme::warn(), crate::theme::warn());
    if key(
        ui,
        &painter,
        Rect::from_min_size(at(10.0, ky + 30.0), vec2(WIDE - 20.0, 24.0)),
        id.with("pure_direct"),
        "PURE DIRECT",
        v.pure_direct,
        !v.locked,
        warn,
        t("Schaltet Vinyl, Röhre, EQ und Loudness zusammen aus: das Signal bleibt unverändert, zum Vergleichen mit dem Original. Noch einmal drücken stellt den Zustand von vorher wieder her. Während eines Blindtests gesperrt.", "Switches vinyl, tube, EQ and loudness off together: the signal stays unchanged, for comparing with the original. Press again to restore the previous state. Locked during a blind test."),
    ) {
        act = Some(TransportAct::PureDirect);
    }
    act
}

// ------------------------------------------------------------------ Vinyl und Röhre

pub struct KnobView {
    pub label: &'static str,
    pub value: f32,
    pub min: f32,
    pub max: f32,
    pub default: f32,
    pub unit: &'static str,
    pub decimals: usize,
    pub tip: &'static str,
}

pub enum Kind {
    Vinyl {
        /// Dreht sich die Platte? (Wiedergabe läuft)
        spinning: bool,
        /// Position der Nadel: 0 = außen, 1 = innen.
        position: f32,
        lines: [String; 2],
    },
    Tube {
        names: [String; 2],
        /// Glühen 0 bis 1 (folgt dem Pegel).
        glow: f32,
        /// Klirrfaktor als Anteil (0,0023 = 0,23 %) und Oberwellen H2 bis H9.
        thd: Option<f64>,
        harmonics: [f64; 8],
    },
}

pub struct StageView<'a> {
    pub on: bool,
    pub enabled: bool,
    /// Angezeigter Presetname und Liste (Werksnamen, eigene Namen).
    pub preset: String,
    pub factory: &'a [String],
    pub user: &'a [String],
    pub knobs: [KnobView; 2],
    pub kind: Kind,
    pub editing: bool,
    pub time: f64,
}

#[derive(Default)]
pub struct StageOut {
    pub toggled: bool,
    pub edit: bool,
    pub preset: Option<String>,
    pub knobs: [Option<f32>; 2],
}

pub fn stage(ui: &mut Ui, height: f32, v: &StageView) -> StageOut {
    let vinyl = matches!(v.kind, Kind::Vinyl { .. });
    let key_id = egui::Id::new(if vinyl { "strip_vinyl" } else { "strip_tube" });
    let (rect, _) = ui.allocate_exact_size(vec2(WIDE, height), Sense::hover());
    let painter = ui.painter_at(rect);
    let at = |x: f32, y: f32| pos2(rect.left() + x, rect.top() + y);
    let mut out = StageOut::default();
    frame(&painter, rect, v.on);
    title(&painter, rect, if vinyl { "VINYL" } else { t("RÖHRE", "TUBE") });
    if power_key(
        ui,
        &painter,
        power_rect(rect),
        key_id.with("power"),
        v.on,
        v.enabled,
        if vinyl {
            t("Ein: Das Signal läuft durch die Phonostrecke (Schallplatte), noch vor dem Röhrenmodell. Aus: unverändert. Während eines Blindtests gesperrt.", "On: the signal runs through the phono chain (vinyl record), ahead of the tube model. Off: unchanged. Locked during a blind test.")
        } else {
            t("Ein: Das Signal läuft durch das Röhrenmodell. Aus: unverändert (Bypass), zum Vergleichen. Während eines Blindtests gesperrt.", "On: the signal runs through the tube model. Off: unchanged (bypass), for comparing. Locked during a blind test.")
        },
    ) {
        out.toggled = true;
    }
    rib(&painter, rect, 36.0);

    // Fenster
    let win = Rect::from_min_size(at(10.0, 42.0), vec2(WIDE - 20.0, 84.0));
    window(&painter, win);
    let dim: f32 = if v.on { 1.0 } else { 0.35 };
    match &v.kind {
        Kind::Vinyl { spinning, position, .. } => {
            let w = painter.with_clip_rect(win.shrink(1.0));
            let c = win.center() + vec2(18.0, 0.0);
            let rad = 38.0;
            let ink = |a: f32| Color32::from_rgb(0x15, 0x13, 0x1F).gamma_multiply(a);
            w.circle(c, rad, ink(dim.max(0.5)), Stroke::new(1.0, Color32::from_rgb(0x3A, 0x35, 0x58)));
            for gr in [31.0, 26.0, 21.0] {
                w.circle_stroke(c, gr, Stroke::new(1.0, Color32::from_rgb(0x2C, 0x28, 0x40)));
            }
            w.circle_filled(c, 12.0, pal().purple);
            w.circle_stroke(c, 12.0, Stroke::new(1.0, pal().purple_dark));
            w.circle_filled(c, 2.0, Color32::from_rgb(0x15, 0x13, 0x1F));
            // Drehmarke auf dem Etikett und Glanzbogen: zeigen, dass sie sich dreht
            let turn = if *spinning { (v.time * (100.0 / 3.0) / 60.0 * std::f64::consts::TAU) as f32 } else { 0.0 };
            let d = vec2(turn.sin(), -turn.cos());
            w.line_segment([c + d * 4.0, c + d * 11.0], Stroke::new(1.5, Color32::from_white_alpha(170)));
            w.add(Shape::line(arc(c, 33.0, (turn.to_degrees()) - 30.0, (turn.to_degrees()) + 10.0), Stroke::new(2.0, Color32::from_white_alpha(45))));
            // Tonarm: Drehpunkt außerhalb oben rechts; die Nadel wandert mit der Position von außen nach innen
            let dir = vec2(0.94, 0.34);
            let r_stylus = rad * 0.92 - (rad * 0.92 - 17.0) * position.clamp(0.0, 1.0);
            let stylus = c + dir * r_stylus;
            let pivot = pos2(win.right() - 14.0, win.top() + 13.0);
            let to_pivot = (pivot - stylus).normalized();
            let head = stylus + to_pivot * 11.0 + vec2(-to_pivot.y, to_pivot.x) * 3.5;
            let behind = pivot - (stylus - pivot).normalized() * 9.0;
            w.line_segment([pivot, behind], Stroke::new(5.0, pal().slot_edge));
            w.line_segment([pivot, head], Stroke::new(3.0, pal().knob_edge));
            w.line_segment([head, stylus], Stroke::new(5.0, pal().purple_dark));
            w.circle(pivot, 6.5, pal().cap, Stroke::new(1.0, pal().text_soft));
            w.circle_filled(pivot, 2.0, pal().text_soft);
            w.circle_filled(stylus, 1.6, pal().purple_deep);
            painter.text(win.left_bottom() + vec2(6.0, -7.0), Align2::LEFT_CENTER, "33⅓ U/min", FontId::monospace(9.0), pal().text_soft);
        }
        Kind::Tube { names, glow, .. } => {
            let w = painter.with_clip_rect(win.shrink(1.0));
            let glow = glow.clamp(0.0, 1.0) * if v.on { 1.0 } else { 0.0 };
            for (i, (cx, scale, name)) in [(win.left() + 50.0, 0.78, &names[0]), (win.left() + 116.0, 1.0, &names[1])].into_iter().enumerate() {
                let base = win.bottom() - 14.0;
                let hh = 54.0 * scale;
                let ww = 12.0 * scale;
                let top = base - hh;
                // Glühen hinter der Röhre
                for k in (1..=4).rev() {
                    let rr = (ww + 6.0 + k as f32 * 7.0 * scale) * (0.6 + 0.4 * glow);
                    w.circle_filled(pos2(cx, base - hh * 0.5), rr, Color32::from_rgba_unmultiplied(0xF0, 0x93, 0x3A, (7.0 + 18.0 * glow) as u8 / k as u8 + 2));
                }
                let glass = Stroke::new(1.2, pal().text_soft);
                w.circle(pos2(cx, top + ww), ww, Color32::from_white_alpha(140), glass);
                w.rect(Rect::from_min_max(pos2(cx - ww, top + ww), pos2(cx + ww, base)), 0.0, Color32::from_white_alpha(140), Stroke::NONE, StrokeKind::Inside);
                w.line_segment([pos2(cx - ww, top + ww), pos2(cx - ww, base)], glass);
                w.line_segment([pos2(cx + ww, top + ww), pos2(cx + ww, base)], glass);
                let plate = Rect::from_min_max(pos2(cx - ww * 0.55, top + ww * 0.9), pos2(cx + ww * 0.55, base - hh * 0.25));
                w.rect_stroke(plate, 2.0, Stroke::new(1.4, pal().amber.gamma_multiply(0.45 + 0.55 * glow.max(if v.on { 0.25 } else { 0.0 }))), StrokeKind::Inside);
                w.line_segment([pos2(cx, plate.top() + 2.0), pos2(cx, plate.bottom() - 2.0)], Stroke::new(1.6, Color32::from_rgb(0xE8, 0x89, 0x2A).gamma_multiply(0.4 + 0.6 * glow)));
                w.rect_filled(Rect::from_min_max(pos2(cx - ww - 1.0, base), pos2(cx + ww + 1.0, base + 6.0)), 1.0, pal().text_soft);
                w.text(pos2(cx, win.top() + 9.0 + (1.0 - scale) * 4.0), Align2::CENTER_CENTER, name, FontId::monospace(8.5), pal().text_soft);
                let _ = i;
            }
        }
    }

    // Preset
    let combo_rect = Rect::from_min_size(at(10.0, 132.0), vec2(WIDE - 20.0, 22.0));
    ui.scope_builder(egui::UiBuilder::new().max_rect(combo_rect), |ui| {
        ui.add_enabled_ui(v.enabled, |ui| {
            egui::ComboBox::from_id_salt(key_id.with("preset")).selected_text(egui::RichText::new(&v.preset).size(11.0)).width(combo_rect.width() - 8.0).wrap_mode(egui::TextWrapMode::Truncate).show_ui(ui, |ui| {
                for name in v.factory.iter().chain(v.user.iter()) {
                    if ui.selectable_label(*name == v.preset, crate::i18n::name(name)).clicked() {
                        out.preset = Some(name.clone());
                    }
                }
            });
        });
    });

    // Regler
    let labels: [String; 2] = std::array::from_fn(|i| {
        let k = &v.knobs[i];
        format!("{:.*}{}", k.decimals, k.value, k.unit)
    });
    for (i, kn) in v.knobs.iter().enumerate() {
        let norm = ((kn.value - kn.min) / (kn.max - kn.min)).clamp(0.0, 1.0);
        let default_norm = ((kn.default - kn.min) / (kn.max - kn.min)).clamp(0.0, 1.0);
        let center = at(if i == 0 { 46.0 } else { 130.0 }, KNOB_Y);
        if let Some(n) = knob(ui, &painter, center, key_id.with(("knob", i)), kn.label, &labels[i].replace('-', "−"), norm, default_norm, v.enabled && v.on, false, kn.tip) {
            out.knobs[i] = Some(kn.min + n * (kn.max - kn.min));
        }
    }

    // Unten: Daten zur Stufe
    let info = Rect::from_min_size(at(10.0, height - 94.0), vec2(WIDE - 20.0, 58.0));
    match &v.kind {
        Kind::Vinyl { lines, .. } => {
            lcd(&painter, info.with_max_y(info.top() + 40.0));
            let font = FontId::proportional(10.5);
            for (i, l) in lines.iter().enumerate() {
                let s = clip(ui, &painter, l, &font, info.width() - 12.0);
                painter.text(info.left_top() + vec2(6.0, 11.0 + i as f32 * 17.0), Align2::LEFT_CENTER, s, font.clone(), pal().teal_dark);
            }
        }
        Kind::Tube { thd, harmonics, .. } => {
            painter.text(info.left_top() + vec2(2.0, 6.0), Align2::LEFT_CENTER, t("Klirr (THD)", "Distortion (THD)"), FontId::proportional(9.5), pal().text_soft);
            painter.text(info.right_top() + vec2(-2.0, 6.0), Align2::RIGHT_CENTER, thd.map_or("– %".to_string(), |x| format!("{:.2} %", x * 100.0)), FontId::monospace(13.0), pal().teal_dark);
            let bars = Rect::from_min_size(info.left_top() + vec2(0.0, 20.0), vec2(info.width(), 22.0));
            // Oberwellen in dBc: −90 dBc ist der Boden, 0 dBc die Grundwelle
            let bw = (bars.width() - 4.0 * 3.0) / 5.0;
            for (i, h) in harmonics.iter().take(5).enumerate() {
                let height = (bars.height() * ((h + 90.0) / 90.0) as f32).clamp(1.0, bars.height());
                let x = bars.left() + i as f32 * (bw + 3.0);
                painter.rect_filled(Rect::from_min_max(pos2(x, bars.bottom() - height), pos2(x + bw, bars.bottom())), 1.0, pal().purple.gamma_multiply(1.0 - i as f32 * 0.14));
                painter.text(pos2(x + bw / 2.0, bars.bottom() + 6.0), Align2::CENTER_CENTER, format!("H{}", i + 2), FontId::proportional(8.0), pal().tick);
            }
            ui.interact(info, key_id.with("thd"), Sense::hover()).on_hover_text(t(
                "Klirrfaktor für den Spitzenpegel der Musik (Messfenster wie in den Grafiken) und die ersten Oberwellen H2 bis H6.",
                "Distortion for the peak level of the music (measuring window as in the graphs) and the first harmonics H2 to H6.",
            ));
        }
    }

    // EDIT: öffnet im Klang-Panel den passenden Reiter
    let edit = Rect::from_min_size(at(10.0, height - 32.0), vec2(WIDE - 20.0, 24.0));
    let resp = ui.interact(edit, key_id.with("edit"), Sense::click()).on_hover_text(if vinyl {
        t("Zeigt im Klang-Panel die Einstellungen der Platte", "Shows the vinyl settings in the sound panel")
    } else {
        t("Zeigt im Klang-Panel die Einstellungen der Röhre", "Shows the tube settings in the sound panel")
    });
    painter.rect(edit, 4.0, if v.editing { pal().purple_deep } else if resp.hovered() { pal().purple_dark } else { pal().purple }, Stroke::new(1.0, pal().purple_deep), StrokeKind::Inside);
    painter.text(edit.center(), Align2::CENTER_CENTER, if vinyl { t("EDIT ▸ Platte", "EDIT ▸ Vinyl") } else { t("EDIT ▸ Röhre", "EDIT ▸ Tube") }, FontId::proportional(11.0), if crate::theme::is_dark() && !v.editing && resp.hovered() { Color32::BLACK } else { Color32::WHITE });
    if resp.clicked() {
        out.edit = true;
    }
    out
}

// ------------------------------------------------------------------ Limiter

pub struct LimiterView {
    pub on: bool,
    /// Aktuelle Absenkung in dB (positiv, 0 = keine), geglättet.
    pub reduction: f32,
    /// Spitzenpegel links und rechts in dBFS (geglättet).
    pub levels: [f32; 2],
    pub overs: bool,
    pub ceiling: f32,
    pub release: f32,
}

#[derive(Default)]
pub struct LimiterOut {
    pub toggled: bool,
    pub ceiling: Option<f32>,
    pub release: Option<f32>,
}

/// Skalenende der Absenkungsanzeige in dB.
const GR_RANGE: f32 = 12.0;

pub fn limiter(ui: &mut Ui, height: f32, v: &LimiterView) -> LimiterOut {
    let (rect, _) = ui.allocate_exact_size(vec2(NARROW, height), Sense::hover());
    let painter = ui.painter_at(rect);
    let id = egui::Id::new("strip_limiter");
    let at = |x: f32, y: f32| pos2(rect.left() + x, rect.top() + y);
    let mut out = LimiterOut::default();
    frame(&painter, rect, v.on);
    // Im schmalen Streifen bleibt für den Titel wenig Platz: Er wird bei Bedarf kleiner
    let power = power_rect(rect);
    let mut size = 10.5;
    while size > 8.0 && painter.layout_no_wrap("LIMITER".to_string(), FontId::proportional(size), Color32::BLACK).size().x > power.left() - rect.left() - 11.0 {
        size -= 0.5;
    }
    bold_text(&painter, rect.min + vec2(8.0, 22.0), Align2::LEFT_CENTER, "LIMITER", size, pal().purple_dark);
    if power_key(
        ui,
        &painter,
        power,
        id.with("power"),
        v.on,
        true,
        t("True-Peak-Limiter am Ausgang, hinter der Lautstärke. Er hält auch hohe Pegel unter der Grenze, damit Wandler und Lautsprecher nicht übersteuern.", "True-peak limiter at the output, after the volume. It keeps even high levels under the ceiling so converters and speakers are not overdriven."),
    ) {
        out.toggled = true;
    }
    rib(&painter, rect, 36.0);

    // Meter
    let top = rect.top() + 54.0;
    let h = 96.0;
    let gr = Rect::from_min_max(pos2(rect.left() + 7.0, top), pos2(rect.left() + 15.0, top + h));
    painter.rect(gr, 2.0, pal().well, Stroke::new(1.0, pal().edge), StrokeKind::Inside);
    if v.on && v.reduction > 0.05 {
        let hh = h * (v.reduction / GR_RANGE).clamp(0.0, 1.0);
        let fill = Rect::from_min_max(pos2(gr.left() + 0.5, top), pos2(gr.right() - 0.5, top + hh));
        painter.rect_filled(fill, 1.0, pal().pink);
        painter.rect_filled(Rect::from_min_size(fill.min, vec2(fill.width(), hh.min(h * 0.5))), 1.0, pal().purple);
    }
    for (i, label) in ["0", "-3", "-6", "-9", "-12"].iter().enumerate() {
        let y = top + h * i as f32 / 4.0;
        painter.line_segment([pos2(rect.left() + 17.0, y), pos2(rect.left() + 20.0, y)], Stroke::new(1.0, pal().tick));
        painter.text(pos2(rect.left() + 22.0, y.clamp(top + 4.0, top + h - 4.0)), Align2::LEFT_CENTER, label, FontId::proportional(9.0), pal().text_soft);
    }
    painter.text(gr.center_bottom() + vec2(0.0, 9.0), Align2::CENTER_CENTER, "GR", FontId::proportional(8.5), pal().text_soft);
    for c in 0..2 {
        let x = rect.left() + 44.0 + c as f32 * 12.0;
        let well = Rect::from_min_max(pos2(x, top), pos2(x + 9.0, top + h));
        painter.rect(well, 2.0, pal().well, Stroke::new(1.0, pal().edge), StrokeKind::Inside);
        let db = v.levels[c];
        if v.on || db > crate::engine::VOLUME_MIN_DB {
            let frac = ((db + 60.0) / 60.0).clamp(0.0, 1.0);
            if frac > 0.0 {
                bar(&painter, well.shrink2(vec2(0.5, 0.0)), top + h * (1.0 - frac));
            }
        }
    }
    painter.text(pos2(rect.left() + 54.5, top + h + 9.0), Align2::CENTER_CENTER, "TRUE PEAK", FontId::proportional(8.0), pal().text_soft);
    // Lampe: Übersteuerung vermieden
    let lamp = Rect::from_min_size(pos2(rect.left() + 44.0, top - 9.0), vec2(21.0, 5.0));
    painter.rect(lamp, 2.0, if v.overs { pal().red } else { pal().well }, Stroke::new(1.0, if v.overs { pal().red_dark } else { pal().edge }), StrokeKind::Inside);

    // Regler übereinander
    let c1 = at(NARROW / 2.0, KNOB_Y);
    let c2 = at(NARROW / 2.0, KNOB_Y + KNOB_STEP);
    let n1 = ((v.ceiling + 6.0) / 6.0).clamp(0.0, 1.0);
    if let Some(n) = knob(ui, &painter, c1, id.with("ceiling"), "Ceiling", &format!("{:.1}", v.ceiling).replace('-', "−"), n1, 5.5 / 6.0, v.on, true, t("Ceiling: Obergrenze der wahren Spitze in dBTP. Doppelklick: −0,5", "Ceiling: upper limit of the true peak in dBTP. Double-click: −0.5")) {
        out.ceiling = Some(-6.0 + n * 6.0);
    }
    // Freigabe 10 bis 1000 ms, logarithmisch
    let n2 = ((v.release / 10.0).ln() / 100f32.ln()).clamp(0.0, 1.0);
    if let Some(n) = knob(ui, &painter, c2, id.with("release"), "Release", &format!("{:.0}", v.release), n2, ((100.0f32 / 10.0).ln() / 100f32.ln()).clamp(0.0, 1.0), v.on, true, t("Release: Freigabezeit in ms, wie schnell der Limiter nach einer Spitze wieder loslässt. Doppelklick: 100 ms", "Release: time in ms, how fast the limiter lets go after a peak. Double-click: 100 ms")) {
        out.release = Some(10.0 * 100f32.powf(n));
    }

    // Anzeige unten: gleiche Höhe wie die unteren Tasten der anderen Streifen (24 Punkt, 8 Punkt über dem Rand)
    let display = Rect::from_min_size(at(8.0, height - 32.0), vec2(NARROW - 16.0, 24.0));
    lcd(&painter, display);
    let tp = v.levels[0].max(v.levels[1]);
    // TP über kurze Zeit mitteln (Zeitkonstante 0,5 s, im dB-Bereich), sonst springt die Zahl zu schnell zum Lesen
    let tp = if tp <= crate::engine::VOLUME_MIN_DB + 1.0 {
        ui.data_mut(|d| d.remove::<f32>(id.with("tp_avg")));
        tp
    } else {
        let dt = ui.input(|i| i.stable_dt).clamp(0.0, 0.25);
        let prev = ui.data(|d| d.get_temp::<f32>(id.with("tp_avg"))).unwrap_or(tp);
        let avg = prev + (tp - prev) * (1.0 - (-dt / 0.5).exp());
        ui.data_mut(|d| d.insert_temp(id.with("tp_avg"), avg));
        avg
    };
    let gr_text = if v.reduction > 0.05 { format!("−{:.1}", v.reduction) } else { "0.0".into() };
    let tp_text = if tp <= crate::engine::VOLUME_MIN_DB + 1.0 { "–".to_string() } else { format!("{tp:.1}").replace('-', "−") };
    painter.text(display.left_center() + vec2(5.0, -5.0), Align2::LEFT_CENTER, "GR", FontId::proportional(8.0), pal().text_soft);
    painter.text(display.left_center() + vec2(5.0, 5.0), Align2::LEFT_CENTER, "TP", FontId::proportional(8.0), pal().text_soft);
    painter.text(display.right_center() + vec2(-5.0, -5.0), Align2::RIGHT_CENTER, gr_text, FontId::monospace(9.5), pal().teal_dark);
    painter.text(display.right_center() + vec2(-5.0, 5.0), Align2::RIGHT_CENTER, tp_text, FontId::monospace(9.5), pal().teal_dark);
    ui.interact(display, id.with("display"), Sense::hover()).on_hover_text(t("GR: aktuelle Absenkung in dB. TP: Spitzenpegel am Ausgang in dBFS.", "GR: current gain reduction in dB. TP: output peak level in dBFS."));
    out
}

// ------------------------------------------------------------------ Loudness

pub struct LoudView {
    pub on: bool,
    pub enabled: bool,
    /// Gemessener Pegel hinter dem Fader (dBFS, Effektivwert); `None`, solange nichts gespielt wurde.
    pub level_db: Option<f32>,
    pub ref_db: f32,
    /// Handeinstellung: Verschiebung der Referenz in dB.
    pub offset_db: f32,
    pub strength: f32,
    pub cap_db: f32,
    /// Aktuell wirkende Verstärkungen der drei Filter.
    pub gains: crate::loudness::Gains,
    pub rate: f32,
    /// Leuchtet grün auf, kurz nachdem die Referenz gesetzt wurde.
    pub flash: bool,
    pub editing: bool,
}

#[derive(Default)]
pub struct LoudOut {
    pub toggled: bool,
    pub edit: bool,
    pub reference: bool,
    pub strength: Option<f32>,
    pub cap: Option<f32>,
    pub offset: Option<f32>,
}

/// Schreibt `−` statt `-` und ein Vorzeichen bei positiven Zahlen.
fn signed(x: f32) -> String {
    format!("{x:+.1}").replace('-', "−")
}

/// Loudness-Streifen: Kurve im Fenster, geschätzter Pegel am Ohr, Stärke und Grenze, Referenz setzen.
/// Die Elemente sitzen wie bei Vinyl und Röhre (Fenster, Anzeige an der Stelle des Presets, Regler, Daten, EDIT).
pub fn loudness(ui: &mut Ui, height: f32, v: &LoudView) -> LoudOut {
    use crate::loudness::{curve_db, Fit, MIN_PHON, REF_PHON};
    let id = egui::Id::new("strip_loudness");
    let (rect, _) = ui.allocate_exact_size(vec2(LOUD_WIDTH, height), Sense::hover());
    let painter = ui.painter_at(rect);
    let at = |x: f32, y: f32| pos2(rect.left() + x, rect.top() + y);
    let mut out = LoudOut::default();
    frame(&painter, rect, v.on);
    title(&painter, rect, "LOUDNESS");
    let green = (pal().green, pal().green);
    if power_key(
        ui,
        &painter,
        power_rect(rect),
        id.with("power"),
        v.on,
        v.enabled,
        t(
            "Adaptive Loudness hinter der Lautstärke: hebt Bass und Höhen an, wenn es leiser ist als bei der Referenz. Aus: unverändert. Während eines Blindtests gesperrt.",
            "Adaptive loudness after the volume: raises bass and treble when it is quieter than at the reference. Off: unchanged. Locked during a blind test.",
        ),
    ) {
        out.toggled = true;
    }
    rib(&painter, rect, 36.0);

    // Abstand zur Referenz in dB (Messung minus Referenz); ohne Messung null
    let delta_db = v.level_db.map_or(0.0, |l| l - v.ref_db);
    let phon = (REF_PHON + delta_db.min(0.0)).max(MIN_PHON);

    // Fenster: Kompensationskurve von 20 Hz bis 20 kHz, durchgezogen die wirkende, gestrichelt die ungebremste
    let win = Rect::from_min_size(at(10.0, 42.0), vec2(LOUD_WIDTH - 20.0, 84.0));
    window(&painter, win);
    let dim: f32 = if v.on { 1.0 } else { 0.35 };
    {
        let w = painter.with_clip_rect(win.shrink(1.0));
        let plot = Rect::from_min_max(win.left_top() + vec2(7.0, 7.0), win.right_bottom() - vec2(7.0, 15.0));
        let x_of = |f: f32| plot.left() + (f.log10() - 20f32.log10()) / 3.0 * plot.width();
        let y_of = |db: f32| plot.top() + (15.0 - db.clamp(-5.0, 15.0)) / 20.0 * plot.height();
        let grid = Stroke::new(1.0, pal().cream_edge);
        for (f, label) in [(100.0, "100"), (1000.0, "1k"), (10000.0, "10k")] {
            w.line_segment([pos2(x_of(f), plot.top()), pos2(x_of(f), plot.bottom())], grid);
            w.text(pos2(x_of(f), win.bottom() - 6.0), Align2::CENTER_CENTER, label, FontId::monospace(8.0), pal().text_soft);
        }
        w.line_segment([pos2(plot.left(), y_of(10.0)), pos2(plot.right(), y_of(10.0))], Stroke::new(1.0, pal().cream_edge.gamma_multiply(0.5)));
        w.add(Shape::dashed_line(&[pos2(plot.left(), y_of(0.0)), pos2(plot.right(), y_of(0.0))], Stroke::new(1.0, pal().tick), 3.0, 3.0));
        let freqs: Vec<f32> = (0..=64).map(|i| 20.0 * 1000f32.powf(i as f32 / 64.0)).collect();
        let strength = v.strength;
        let ideal: Vec<Pos2> = freqs.iter().map(|&f| pos2(x_of(f), y_of(Fit::ideal_db(delta_db, strength, f)))).collect();
        w.extend(Shape::dashed_line(&ideal, Stroke::new(1.0, pal().knob_edge), 2.5, 2.5));
        let real: Vec<Pos2> = freqs.iter().map(|&f| pos2(x_of(f), y_of(curve_db(v.gains, f, v.rate)))).collect();
        let step = plot.width() / 64.0;
        for p in &real {
            w.rect_filled(Rect::from_min_max(pos2(p.x - step / 2.0, p.y.min(y_of(0.0))), pos2(p.x + step / 2.0, p.y.max(y_of(0.0)))), 0.0, pal().purple.gamma_multiply(0.16 * dim));
        }
        w.add(Shape::line(real, Stroke::new(1.8, pal().purple_dark.gamma_multiply(0.35 + 0.65 * dim))));
        w.text(plot.left_top() + vec2(0.0, -1.0), Align2::LEFT_TOP, "+15", FontId::monospace(8.0), pal().text_soft);
        w.text(pos2(plot.left(), y_of(0.0) + 5.0), Align2::LEFT_CENTER, "0", FontId::monospace(8.0), pal().text_soft);
        let (bass, treble) = (curve_db(v.gains, 100.0, v.rate), curve_db(v.gains, 10_000.0, v.rate));
        w.text(win.right_top() + vec2(-6.0, 5.0), Align2::RIGHT_CENTER, format!("100 Hz {}", signed(bass)), FontId::monospace(8.5), pal().teal_dark);
        w.text(win.right_top() + vec2(-6.0, 15.0), Align2::RIGHT_CENTER, format!("10 kHz {}", signed(treble)), FontId::monospace(8.5), pal().teal_dark);
    }
    ui.interact(win, id.with("curve"), Sense::hover()).on_hover_text(t(
        "Kompensation von 20 Hz bis 20 kHz. Durchgezogen: was wirkt (mit Stärke und Grenze). Gestrichelt: was die Kurven gleicher Lautstärke (ISO 226) ohne Grenze verlangen.",
        "Compensation from 20 Hz to 20 kHz. Solid: what is applied (with strength and limit). Dashed: what the equal-loudness contours (ISO 226) ask for without the limit.",
    ));

    // Anzeige an der Stelle des Presets: geschätzter Pegel am Ohr
    let lcd_rect = Rect::from_min_size(at(10.0, 132.0), vec2(LOUD_WIDTH - 20.0, 22.0));
    lcd(&painter, lcd_rect);
    painter.text(lcd_rect.left_center() + vec2(7.0, 0.0), Align2::LEFT_CENTER, t("AM OHR", "AT EAR"), FontId::proportional(8.5), pal().text_soft);
    let shown = match v.level_db {
        Some(_) => format!("{:.0} phon", phon),
        None => "– phon".to_string(),
    };
    painter.text(lcd_rect.right_center() + vec2(-7.0, 0.0), Align2::RIGHT_CENTER, shown, FontId::monospace(12.0), pal().teal_dark);
    ui.interact(lcd_rect, id.with("lcd"), Sense::hover()).on_hover_text(match v.level_db {
        Some(l) => tf!(
            "Geschätzter Pegel am Ohr: {:.0} phon. Gemessen {:.1} dBFS (Effektivwert hinter der Lautstärke, langsam geglättet), Referenz {:.1} dBFS = 80 phon. Jedes dB darunter zählt als ein phon weniger.",
            "Estimated level at the ear: {:.0} phon. Measured {:.1} dBFS (RMS after the volume, slowly smoothed), reference {:.1} dBFS = 80 phon. Each dB below counts as one phon less.",
            phon,
            l,
            v.ref_db
        ),
        None => t("Noch nichts gemessen: Die Stufe wartet auf Musik.", "Nothing measured yet: the stage is waiting for music.").to_string(),
    });

    // Regler: Stärke und Grenze
    let strength_norm = (v.strength / crate::loudness::STRENGTH_MAX).clamp(0.0, 1.0);
    let (cmin, cmax) = crate::loudness::CAP_RANGE;
    let cap_norm = ((v.cap_db - cmin) / (cmax - cmin)).clamp(0.0, 1.0);
    if let Some(n) = knob(
        ui,
        &painter,
        at(LOUD_WIDTH * 0.26, KNOB_Y),
        id.with("strength"),
        t("Stärke", "Strength"),
        &format!("{:.0} %", v.strength * 100.0),
        strength_norm,
        1.0 / crate::loudness::STRENGTH_MAX,
        v.enabled && v.on,
        false,
        t("Stärke: 100 % folgt den Kurven gleicher Lautstärke ganz, darunter weniger, darüber mehr. Doppelklick: 100 %", "Strength: 100 % follows the equal-loudness contours fully, less below, more above. Double-click: 100 %"),
    ) {
        // Nicht runden: sonst gehen kleine Ziehschritte verloren und der Regler hakt
        out.strength = Some(n * crate::loudness::STRENGTH_MAX);
    }
    if let Some(n) = knob(
        ui,
        &painter,
        at(LOUD_WIDTH * 0.74, KNOB_Y),
        id.with("cap"),
        t("Grenze", "Limit"),
        &format!("+{:.0} dB", v.cap_db),
        cap_norm,
        (crate::loudness::DEFAULT_CAP_DB - cmin) / (cmax - cmin),
        v.enabled && v.on,
        false,
        t("Grenze: größte Anhebung des Basses in dB (Höhen höchstens knapp die Hälfte). Doppelklick: +12 dB", "Limit: largest bass boost in dB (treble at most about half). Double-click: +12 dB"),
    ) {
        out.cap = Some(cmin + n * (cmax - cmin));
    }
    // Mini-Regler in der Mitte darunter: Handeinstellung, Referenz verschieben. „Ref. setzen“ stellt ihn auf null zurück.
    let (omin, omax) = crate::loudness::OFFSET_RANGE;
    if let Some(n) = knob_sized(
        ui,
        &painter,
        at(LOUD_WIDTH / 2.0, KNOB_Y + KNOB_STEP),
        9.0,
        id.with("offset"),
        "",
        "",
        ((v.offset_db - omin) / (omax - omin)).clamp(0.0, 1.0),
        0.5,
        v.enabled && v.on,
        true,
        t(
            "Offset: Handeinstellung für die Anhebung bei schon leisen Stücken. Nach rechts liegt der Pegel weiter unter der Referenz, es wird mehr angehoben; nach links weniger. „Ref. setzen“ stellt ihn auf 0 zurück. Doppelklick: 0 dB",
            "Offset: manual setting for the boost on pieces that are already quiet. Turned right, the level counts as further below the reference, so more is raised; left, less. “Set reference” resets it to 0. Double-click: 0 dB",
        ),
    ) {
        let db = omin + n * (omax - omin);
        out.offset = Some(if db.abs() < 0.3 { 0.0 } else { db });
    }
    // Beschriftung und Wert rechts neben dem Mini-Regler (in der Mitte des Streifens), linksbündig mit „Grenze“ darüber
    let limit_w = painter.layout_no_wrap(t("Grenze", "Limit").to_string(), FontId::proportional(10.0), pal().text_soft).size().x;
    let text_x = LOUD_WIDTH * 0.74 - limit_w / 2.0;
    painter.text(at(text_x, KNOB_Y + KNOB_STEP - 6.0), Align2::LEFT_CENTER, "Offset", FontId::proportional(10.0), pal().text_soft);
    painter.text(at(text_x, KNOB_Y + KNOB_STEP + 7.0), Align2::LEFT_CENTER, signed(v.offset_db), FontId::monospace(10.0), if v.enabled && v.on { pal().teal_dark } else { pal().tick });

    // Unten: Referenz setzen; grün aufblinken, solange `flash` gilt. Die Taste sitzt in der Höhe der Shuffle-Taste des Transports.
    let info = Rect::from_min_size(at(10.0, height - 94.0), vec2(LOUD_WIDTH - 20.0, 58.0));
    let purple = (pal().purple_dark, pal().purple);
    let lamp = if v.flash { green } else { purple };
    if key(
        ui,
        &painter,
        Rect::from_min_size(at(10.0, height - 62.0), vec2(info.width(), 24.0)),
        id.with("ref"),
        t("REF. SETZEN", "SET REFERENCE"),
        v.flash,
        v.enabled && v.level_db.is_some(),
        lamp,
        "",
    ) {
        out.reference = true;
    }
    // Hilfetext nach einer Sekunde Warten, auch bei ausgeschalteter Hilfe
    hover_help(
        ui,
        Rect::from_min_size(at(10.0, height - 62.0), vec2(info.width(), 24.0)),
        id.with("ref_help"),
        t(
            "Stell die Lautstärke ein, bei der es für dich richtig klingt, und drück hier. Der jetzt gemessene Pegel gilt als Referenz (80 phon): Dort wirkt die Stufe nicht, leiser wird angehoben. Braucht laufende Musik.",
            "Set the volume where it sounds right to you and press here. The level measured now becomes the reference (80 phon): the stage does nothing there and raises bass and treble when quieter. Needs music playing.",
        ),
    );

    // EDIT: öffnet im Klang-Panel den Reiter Loudness
    let edit = Rect::from_min_size(at(10.0, height - 32.0), vec2(LOUD_WIDTH - 20.0, 24.0));
    let resp = ui.interact(edit, id.with("edit"), Sense::click()).on_hover_text(t("Zeigt im Klang-Panel die Einstellungen der Loudness", "Shows the loudness settings in the sound panel"));
    painter.rect(edit, 4.0, if v.editing { pal().purple_deep } else if resp.hovered() { pal().purple_dark } else { pal().purple }, Stroke::new(1.0, pal().purple_deep), StrokeKind::Inside);
    painter.text(edit.center(), Align2::CENTER_CENTER, t("EDIT ▸ Loudness", "EDIT ▸ Loudness"), FontId::proportional(11.0), if crate::theme::is_dark() && !v.editing && resp.hovered() { Color32::BLACK } else { Color32::WHITE });
    if resp.clicked() {
        out.edit = true;
    }
    out
}

// ------------------------------------------------------------------ EQ

pub struct EqView {
    pub settings: crate::eq::Settings,
    pub enabled: bool,
    pub rate: f32,
    pub editing: bool,
}

#[derive(Default)]
pub struct EqOut {
    pub toggled: bool,
    pub edit: bool,
    pub bass: Option<f32>,
    pub treble: Option<f32>,
    pub air: Option<f32>,
}

/// EQ-Streifen: Kurve im Fenster, darunter Bass und Höhen als zwei Regler übereinander. Sehr schmal.
pub fn eq(ui: &mut Ui, height: f32, v: &EqView) -> EqOut {
    use crate::eq::{curve_db, RANGE_DB};
    let id = egui::Id::new("strip_eq");
    let (rect, _) = ui.allocate_exact_size(vec2(NARROW, height), Sense::hover());
    let painter = ui.painter_at(rect);
    let at = |x: f32, y: f32| pos2(rect.left() + x, rect.top() + y);
    let s = &v.settings;
    let mut out = EqOut::default();
    frame(&painter, rect, s.on);
    title(&painter, rect, "EQ");
    if power_key(
        ui,
        &painter,
        power_rect(rect),
        id.with("power"),
        s.on,
        v.enabled,
        t(
            "Klangregler mit Bass und Höhen, hinter der Röhre und vor der Lautstärke. Aus: unverändert. Während eines Blindtests gesperrt.",
            "Tone control with bass and treble, after the tube and before the volume. Off: unchanged. Locked during a blind test.",
        ),
    ) {
        out.toggled = true;
    }
    rib(&painter, rect, 36.0);

    // Fenster: Frequenzgang von 20 Hz bis 20 kHz, ±10 dB
    let win = Rect::from_min_size(at(8.0, 42.0), vec2(NARROW - 16.0, 56.0));
    window(&painter, win);
    {
        let w = painter.with_clip_rect(win.shrink(1.0));
        let plot = Rect::from_min_max(win.left_top() + vec2(4.0, 5.0), win.right_bottom() - vec2(4.0, 5.0));
        let x_of = |f: f32| plot.left() + (f.log10() - 20f32.log10()) / 3.0 * plot.width();
        let y_of = |db: f32| plot.center().y - db.clamp(-RANGE_DB, RANGE_DB) / (2.0 * RANGE_DB) * plot.height();
        for f in [100.0, 1000.0, 10000.0] {
            w.line_segment([pos2(x_of(f), plot.top()), pos2(x_of(f), plot.bottom())], Stroke::new(1.0, pal().cream_edge));
        }
        w.add(Shape::dashed_line(&[pos2(plot.left(), y_of(0.0)), pos2(plot.right(), y_of(0.0))], Stroke::new(1.0, pal().tick), 3.0, 3.0));
        let dim: f32 = if s.on { 1.0 } else { 0.35 };
        let pts: Vec<Pos2> = (0..=40).map(|i| {
            let f = 20.0 * 1000f32.powf(i as f32 / 40.0);
            pos2(x_of(f), y_of(curve_db(s, f, v.rate)))
        }).collect();
        w.add(Shape::line(pts, Stroke::new(1.8, pal().purple_dark.gamma_multiply(0.35 + 0.65 * dim))));
    }
    ui.interact(win, id.with("curve"), Sense::hover()).on_hover_text(t(
        "Frequenzgang des EQ von 20 Hz bis 20 kHz (±10 dB). Gestrichelt: gerade.",
        "Frequency response of the EQ from 20 Hz to 20 kHz (±10 dB). Dashed: flat.",
    ));

    // Regler übereinander; Mitte ist gerade
    let enabled = v.enabled && s.on;
    let norm = |db: f32| ((db + RANGE_DB) / (2.0 * RANGE_DB)).clamp(0.0, 1.0);
    if let Some(n) = knob(
        ui,
        &painter,
        at(NARROW / 2.0, KNOB_Y - KNOB_STEP),
        id.with("bass"),
        t("Bass", "Bass"),
        &signed(s.bass_db),
        norm(s.bass_db),
        0.5,
        enabled,
        true,
        t("Bass: hebt die Tiefen an oder senkt sie, ±10 dB, Mitte = gerade. Doppelklick: 0 dB", "Bass: raises or lowers the lows, ±10 dB, centre = flat. Double-click: 0 dB"),
    ) {
        // Nicht runden: sonst hakt der Regler. Nahe der Mitte rastet er auf 0 ein.
        let db = n * 2.0 * RANGE_DB - RANGE_DB;
        out.bass = Some(if db.abs() < 0.25 { 0.0 } else { db });
    }
    if let Some(n) = knob(
        ui,
        &painter,
        at(NARROW / 2.0, KNOB_Y),
        id.with("treble"),
        t("Höhen", "Treble"),
        &signed(s.treble_db),
        norm(s.treble_db),
        0.5,
        enabled,
        true,
        t("Höhen: hebt die Höhen an oder senkt sie, ±10 dB, Mitte = gerade. Doppelklick: 0 dB", "Treble: raises or lowers the highs, ±10 dB, centre = flat. Double-click: 0 dB"),
    ) {
        let db = n * 2.0 * RANGE_DB - RANGE_DB;
        out.treble = Some(if db.abs() < 0.25 { 0.0 } else { db });
    }

    // Mini-Regler Air (nach dem Air Band des Maag EQ4): nur Anhebung, 0 bis +17 dB; die Taste unten wählt die Eckfrequenz
    if let Some(n) = knob_sized(
        ui,
        &painter,
        at(NARROW / 2.0, KNOB_Y + KNOB_STEP),
        9.0,
        id.with("air"),
        "Air",
        &format!("{:+.1}", s.air_db),
        (s.air_db / crate::eq::AIR_MAX_DB).clamp(0.0, 1.0),
        0.0,
        enabled,
        true,
        t(
            "Air: sehr flache Höhenanhebung nach dem Vorbild des Air Bands vom Maag EQ4, 0 bis +17 dB. Die Eckfrequenz stellst du im Reiter EQ des Klang-Panels ein. Doppelklick: 0 dB",
            "Air: very gentle treble lift modelled on the Air Band of the Maag EQ4, 0 to +17 dB. Set the corner frequency in the EQ tab of the sound panel. Double-click: 0 dB",
        ),
    ) {
        let db = n * crate::eq::AIR_MAX_DB;
        out.air = Some(if db < 0.3 { 0.0 } else { db });
    }

    // EDIT: öffnet im Klang-Panel den Reiter EQ
    let edit = Rect::from_min_size(at(6.0, height - 32.0), vec2(NARROW - 12.0, 24.0));
    let resp = ui.interact(edit, id.with("edit"), Sense::click()).on_hover_text(t("Zeigt im Klang-Panel die Einstellungen des EQ", "Shows the EQ settings in the sound panel"));
    painter.rect(edit, 4.0, if v.editing { pal().purple_deep } else if resp.hovered() { pal().purple_dark } else { pal().purple }, Stroke::new(1.0, pal().purple_deep), StrokeKind::Inside);
    painter.text(edit.center(), Align2::CENTER_CENTER, "EDIT ▸ EQ", FontId::proportional(10.0), if crate::theme::is_dark() && !v.editing && resp.hovered() { Color32::BLACK } else { Color32::WHITE });
    if resp.clicked() {
        out.edit = true;
    }
    out
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn the_strips_disappear_in_the_agreed_order_and_the_queue_keeps_its_room() {
        // Von breit nach schmal: Album, Limiter, Vinyl und Röhre, Loudness und EQ fallen der Reihe nach weg
        let mut last = Plan::FULL;
        let mut order = Vec::new();
        let mut w = 2000.0;
        while w >= 300.0 {
            let p = Plan::for_width(w);
            for (name, before, after) in [("album", last.album, p.album), ("limiter", last.limiter, p.limiter), ("vinyl_tube", last.vinyl_tube, p.vinyl_tube), ("loud_eq", last.loud_eq, p.loud_eq), ("strips", last.strips, p.strips)] {
                assert!(!(after && !before), "{name} kommt bei {w} wieder");
                if before && !after {
                    order.push(name);
                }
            }
            // Warteschlange behält mindestens ihre Breite
            if p.strips {
                let used = p.row_width() + 2.0 + if p.album { ALBUM_WIDTH + GAP } else { 0.0 };
                assert!(w - used >= QUEUE_MIN_WIDTH, "{w}: Warteschlange nur {}", w - used);
            }
            last = p;
            w -= 5.0;
        }
        assert_eq!(order, ["album", "limiter", "vinyl_tube", "loud_eq", "strips"]);
        assert!(Plan::for_width(2000.0) == Plan::FULL);
    }

    #[test]
    fn repeat_cycles_through_all_modes() {
        assert!(Repeat::Off.next() == Repeat::All && Repeat::All.next() == Repeat::One && Repeat::One.next() == Repeat::Off);
    }

    #[test]
    fn time_is_shown_as_minutes_and_seconds() {
        assert_eq!(mmss(0.0), "0:00");
        assert_eq!(mmss(186.4), "3:06");
        assert_eq!(mmss(-3.0), "0:00");
    }

    #[test]
    fn arcs_start_and_end_at_the_given_angles() {
        let p = arc(pos2(0.0, 0.0), 10.0, -90.0, 90.0);
        assert!((p[0].x + 10.0).abs() < 1e-4 && (p[p.len() - 1].x - 10.0).abs() < 1e-4);
    }
}

// ------------------------------------------------------------------ Album

/// Was der Album-Streifen zeigt.
pub struct AlbumView<'a> {
    pub cover: Option<&'a egui::TextureHandle>,
    /// Das Cover wird noch gesucht.
    pub loading: bool,
    pub summary: &'a crate::cover::Summary,
}

/// Cover und Angaben zum Album des laufenden Titels. Kein Bedienelement: der Streifen zeigt nur an.
pub fn album(ui: &mut Ui, height: f32, v: &AlbumView) {
    let (rect, _) = ui.allocate_exact_size(vec2(ALBUM_WIDTH, height), Sense::hover());
    album_in(ui, rect, v);
}

/// Wie [`album`], aber an einer festen Stelle (für die Reihe der Streifen).
pub fn album_in(ui: &mut Ui, rect: Rect, v: &AlbumView) {
    let painter = ui.painter_at(rect);
    let at = |x: f32, y: f32| pos2(rect.left() + x, rect.top() + y);
    frame(&painter, rect, true);
    title(&painter, rect, "ALBUM");
    rib(&painter, rect, 36.0);

    // Cover: quadratisch, die Mitte des Bildes, nicht verzerrt
    let side = ALBUM_WIDTH - 20.0;
    let cover = Rect::from_min_size(at(10.0, 42.0), vec2(side, side));
    lcd(&painter, cover);
    let inner = cover.shrink(1.0);
    match v.cover {
        Some(tex) => {
            let [w, h] = tex.size();
            let (w, h) = (w.max(1) as f32, h.max(1) as f32);
            let uv = if w > h {
                let d = (1.0 - h / w) / 2.0;
                Rect::from_min_max(pos2(d, 0.0), pos2(1.0 - d, 1.0))
            } else {
                let d = (1.0 - w / h) / 2.0;
                Rect::from_min_max(pos2(0.0, d), pos2(1.0, 1.0 - d))
            };
            painter.image(tex.id(), inner, uv, Color32::WHITE);
        }
        None => {
            // Schallplatte als Platzhalter
            let c = inner.center() + vec2(0.0, -8.0);
            let soft = pal().text_soft;
            painter.circle_stroke(c, 38.0, Stroke::new(1.0, soft.gamma_multiply(0.6)));
            for r in [30.0, 23.0, 16.0] {
                painter.circle_stroke(c, r, Stroke::new(1.0, soft.gamma_multiply(0.25)));
            }
            painter.circle_filled(c, 7.0, soft.gamma_multiply(0.7));
            let label = if v.loading { "…" } else { t("KEIN COVER", "NO COVER") };
            painter.text(c + vec2(0.0, 52.0), Align2::CENTER_CENTER, label, FontId::proportional(10.0), soft);
        }
    }

    // Angaben: Interpret, Album, darunter Jahr, Titelzahl und Lauflänge
    let info = Rect::from_min_size(at(10.0, 268.0), vec2(side, 60.0));
    lcd(&painter, info);
    let s = v.summary;
    let (left, right) = (info.left() + 8.0, info.right() - 8.0);
    let none = "–";
    let artist = s.artist.as_deref().unwrap_or(none);
    let album = s.album.as_deref().unwrap_or(none);
    let artist = clip(ui, &painter, artist, &FontId::proportional(12.5), right - left);
    bold_text(&painter, pos2(left, info.top() + 11.0), Align2::LEFT_CENTER, &artist, 12.5, pal().title);
    let album = clip(ui, &painter, album, &FontId::proportional(11.5), right - left);
    painter.text(pos2(left, info.top() + 26.0), Align2::LEFT_CENTER, album, FontId::proportional(11.5), pal().title);
    let y = info.bottom() - 9.0;
    painter.line_segment([pos2(info.left() + 6.0, y - 8.0), pos2(info.right() - 6.0, y - 8.0)], Stroke::new(1.0, pal().lcd_edge));
    let mono = FontId::monospace(10.5);
    let year = s.year.map_or(none.to_string(), |y| y.to_string());
    let count = if s.tracks > 0 { tf!("{} Titel", "{} tracks", s.tracks) } else { none.to_string() };
    let length = if s.seconds > 0.0 { crate::waveform::format_time(s.seconds) } else { none.to_string() };
    painter.text(pos2(left, y), Align2::LEFT_CENTER, year, mono.clone(), pal().text_soft);
    painter.text(pos2(info.center().x, y), Align2::CENTER_CENTER, count, mono.clone(), pal().text_soft);
    painter.text(pos2(right, y), Align2::RIGHT_CENTER, length, mono, pal().text_soft);
    let tip = [s.artist.as_deref(), s.album.as_deref()].into_iter().flatten().collect::<Vec<_>>().join(" – ");
    if !tip.is_empty() {
        ui.interact(info, egui::Id::new("strip_album_info"), Sense::hover()).on_hover_text(tip);
    }
}
