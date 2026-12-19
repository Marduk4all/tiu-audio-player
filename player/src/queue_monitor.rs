//! Die Warteschlange als Monitor im Stil der Streifen: Kopf mit Rippe, LCD-Fenster mit einer Zeile je Titel,
//! Übersichtsleiste statt Scrollbalken, Tasten unten. Die Höhe ist frei; sichtbar ist, was hineinpasst. Alles ist
//! gemalt; der Monitor hält nur Bildlauf und Ziehzustand und meldet Eingaben zurück.

use std::collections::HashSet;

use egui::{pos2, vec2, Align2, Color32, CursorIcon, FontId, Rect, Sense, Stroke, StrokeKind, Ui};

use crate::i18n::t;
use crate::tf;
use crate::library::Track;
use crate::strips::{clip, frame, lcd, rib, title};
use crate::theme::pal;
use crate::waveform::format_time;

/// Feste Zeilenhöhe: Aus ihr ergibt sich, wie viele Titel in die Höhe passen.
pub const ROW: f32 = 22.0;
const MAP_W: f32 = 12.0;
/// Höhe der Spaltenüberschriften über der Liste.
const HEADER: f32 = 18.0;
/// Schmalste Breite: Kopf mit Titelzahl und Tasten muss hineinpassen.
const MIN_WIDTH: f32 = 430.0;
/// Rand links und rechts des LCD-Fensters, Übersichtsleiste mit Abstand: feste Anteile der Zeilenbreite.
const FIXED: f32 = 20.0 + MAP_W + 8.0;
/// Abstände: Titel–Interpret, Interpret–Album, letzte Textspalte–rechte Spalten.
const GAP_TITLE: f32 = 10.0;
const GAP_ALBUM: f32 = 12.0;
const GAP_RIGHT: f32 = 12.0;
/// Breite der Titelspalte, die der Pegelsäulen-Anzeige am laufenden Titel Platz lässt.
const BARS_W: f32 = 14.0;

/// Rechte Kante der Nummer und Anfang des Titels (von der Listenkante aus): die Nummernspalte richtet sich nach der
/// Stellenzahl der höchsten Nummer, mindestens zwei Stellen.
fn number_cols(n: usize) -> (f32, f32) {
    let digits = n.max(10).to_string().len() as f32;
    let right = 11.0 + 7.0 * digits;
    (right, right + 8.0)
}

/// Gemessene Breiten der Spalten, nach dem tatsächlichen Text.
struct Widths {
    title: f32,
    artist: f32,
    album: f32,
    year: f32,
    length: f32,
}

impl Widths {
    /// Rechter Block: Jahr (nur wenn vorhanden) und Dauer samt Rand rechts.
    fn right(&self) -> f32 {
        6.0 + self.length + if self.year > 0.0 { 10.0 + self.year } else { 0.0 }
    }
}

/// Breite des breitesten Textes: nur die Kandidaten mit den meisten Zeichen werden gemessen.
fn widest<'a>(ui: &Ui, texts: impl Iterator<Item = &'a str> + Clone, font: &FontId) -> f32 {
    let longest = texts.clone().map(|s| s.chars().count()).max().unwrap_or(0);
    texts
        .filter(|s| s.chars().count() * 10 >= longest * 8)
        .take(40)
        .map(|s| ui.painter().layout_no_wrap(s.to_string(), font.clone(), Color32::BLACK).size().x)
        .fold(0.0, f32::max)
}

fn column_widths(ui: &Ui, tracks: &[Track]) -> Widths {
    let (title_font, small) = (FontId::proportional(12.0), FontId::proportional(10.5));
    let title_names: Vec<String> = tracks.iter().map(|t| t.display_title().to_string()).collect();
    let title = (widest(ui, title_names.iter().map(String::as_str), &title_font) + BARS_W + 4.0).max(60.0);
    let artist = widest(ui, tracks.iter().filter_map(|t| t.artist.as_deref()), &small);
    let album = widest(ui, tracks.iter().filter_map(|t| t.album.as_deref()), &small);
    let years: Vec<String> = tracks.iter().filter_map(|t| t.year.map(|y| y.to_string())).collect();
    let year = widest(ui, years.iter().map(String::as_str), &small);
    let durations: Vec<String> = tracks.iter().filter_map(|t| t.duration_s).map(format_time).collect();
    let length = widest(ui, durations.iter().map(String::as_str), &small);
    // Die Spaltenköpfe „Jahr“ und „Dauer“ müssen auch hineinpassen
    let head = FontId::proportional(10.0);
    let head_w = |label: &str| ui.painter().layout_no_wrap(label.to_string(), head.clone(), Color32::BLACK).size().x;
    Widths {
        title,
        artist: if artist > 0.0 { artist.max(head_w(t("Interpret", "Artist"))) } else { 0.0 },
        album: if album > 0.0 { album.max(head_w("Album")) } else { 0.0 },
        year: if year > 0.0 { year.max(head_w(t("Jahr", "Year"))) } else { 0.0 },
        length: length.max(head_w(t("Dauer", "Length"))),
    }
}

/// Was der Monitor anzeigt.
pub struct QueueView<'a> {
    pub tracks: &'a [Track],
    /// Laufender Titel.
    pub current: Option<usize>,
    /// Zuletzt gespielter Titel (markiert, solange nichts läuft).
    pub marked: Option<usize>,
    pub failed: &'a HashSet<usize>,
    /// Einmal in die Mitte rücken.
    pub scroll_to: Option<usize>,
    pub playing: bool,
    /// Breite am rechten Rand des freien Platzes, die der Monitor nicht nehmen darf (Album-Streifen daneben).
    pub reserve: f32,
    /// Was vom laufenden Titel noch zu spielen ist (Sekunden); 0, wenn nichts läuft.
    pub current_left: f64,
}

/// Eingaben des Monitors.
#[derive(Debug, Clone, PartialEq)]
pub enum QueueAct {
    Start(usize),
    Remove(usize),
    /// Von Stelle, auf Stelle (Stelle nach dem Verschieben).
    Move(usize, usize),
    Open,
    Save,
    Clear,
}

/// Zustand zwischen den Bildern.
#[derive(Default)]
pub struct QueueState {
    /// Fläche des Monitors im letzten Bild (der Album-Streifen steht rechts daneben).
    pub rect: Option<Rect>,
    offset: f32,
    jump: Option<f32>,
    last_current: Option<usize>,
}

fn total_text(secs: f64) -> String {
    format_time(secs)
}

/// Gesamtdauer der Titel mit bekannter Länge.
pub fn total_seconds(tracks: &[Track]) -> f64 {
    tracks.iter().filter_map(|t| t.duration_s).sum()
}

/// Versatz, der die Zeile `index` in die Mitte eines Fensters der Höhe `view` rückt.
fn centered(index: usize, view: f32) -> f32 {
    (index as f32 * ROW - (view - ROW) / 2.0).max(0.0)
}

fn button(ui: &mut Ui, painter: &egui::Painter, rect: Rect, id: egui::Id, label: &str, enabled: bool, tip: &str) -> bool {
    let response = ui.interact(rect, id, if enabled { Sense::click() } else { Sense::hover() }).on_hover_text(tip);
    let hot = enabled && response.hovered();
    painter.rect(rect, 4.0, if hot { pal().hot } else { pal().key }, Stroke::new(1.0, if hot { pal().purple_dark } else { pal().knob_edge }), StrokeKind::Inside);
    painter.text(rect.center(), Align2::CENTER_CENTER, label, FontId::proportional(10.5), if enabled { pal().text_soft } else { pal().tick });
    enabled && response.clicked()
}

pub fn queue(ui: &mut Ui, v: &QueueView, st: &mut QueueState) -> Option<QueueAct> {
    // Breite nach Inhalt (linksbündig), höchstens der freie Platz; die Höhe füllt den Platz
    let mut avail = ui.available_size();
    avail.x = (avail.x - v.reserve).max(0.0);
    let w = column_widths(ui, v.tracks);
    let gaps = GAP_TITLE + if w.album > 0.0 { GAP_ALBUM } else { 0.0 } + GAP_RIGHT;
    let wanted = (FIXED + number_cols(v.tracks.len()).1 + w.title + w.artist + w.album + gaps + w.right()).max(MIN_WIDTH);
    let (rect, _) = ui.allocate_exact_size(vec2(wanted.min(avail.x).max(MIN_WIDTH.min(avail.x)), avail.y.max(90.0)), Sense::hover());
    st.rect = Some(rect);
    let painter = ui.painter_at(rect);
    let id = egui::Id::new("queue_monitor");
    let mut act = None;
    let n = v.tracks.len();
    let (num_r, title_x) = number_cols(n);
    frame(&painter, rect, true);
    title(&painter, rect, "QUEUE");
    rib(&painter, rect, 36.0);

    // Kopf: die noch offene Spielzeit der Warteschlange als LCD, dahinter die Tasten
    let total = total_seconds(v.tracks);
    let rest: f64 = v.current_left + v.tracks.iter().enumerate().filter(|(i, _)| v.current.is_none_or(|c| *i > c)).filter_map(|(_, t)| t.duration_s).sum::<f64>();
    let info = format!("{} {}", t("noch", "left"), total_text(rest));
    let font = FontId::monospace(10.5);
    let info_w = painter.layout_no_wrap(info.clone(), font.clone(), Color32::BLACK).size().x + 14.0;
    // Wie der Ein/Aus-Schalter der Streifen: 18 Punkte hoch, 13 unter dem Rand, 6 vom rechten Rand
    let mut right = rect.right() - 6.0;
    let keys: [(&str, &str, QueueAct, bool); 3] = [
        (t("Öffnen", "Open"), t("Playlist (M3U) öffnen", "Open a playlist (M3U)"), QueueAct::Open, true),
        (t("Speichern", "Save"), t("Als M3U-Playlist speichern", "Save as an M3U playlist"), QueueAct::Save, n > 0),
        (t("Leeren", "Clear"), t("Warteschlange leeren", "Clear the queue"), QueueAct::Clear, n > 0),
    ];
    for (i, (label, tip, what, enabled)) in keys.into_iter().enumerate().rev() {
        let w = painter.layout_no_wrap(label.to_string(), FontId::proportional(10.5), Color32::BLACK).size().x + 16.0;
        let r = Rect::from_min_size(pos2(right - w, rect.top() + 13.0), vec2(w, 18.0));
        if button(ui, &painter, r, id.with(("head_key", i)), label, enabled, tip) {
            act = Some(what);
        }
        right -= w + 4.0;
    }
    right -= 4.0;
    let info_rect = Rect::from_min_size(pos2(right - info_w, rect.top() + 13.0), vec2(info_w, 18.0));
    lcd(&painter, info_rect);
    painter.text(info_rect.center(), Align2::CENTER_CENTER, &info, font, pal().title);
    ui.interact(info_rect, id.with("info"), Sense::hover()).on_hover_text(format!(
        "{} {} · {} {}",
        t("Noch zu spielen:", "Still to play:"),
        total_text(rest),
        tf!("{} Titel, gesamt", "{} tracks, total", n),
        total_text(total)
    ));

    // LCD-Fenster mit Liste und Übersichtsleiste
    let screen = Rect::from_min_max(pos2(rect.left() + 10.0, rect.top() + 42.0), pos2(rect.right() - 10.0, rect.bottom() - 10.0));
    lcd(&painter, screen);
    let map = Rect::from_min_max(pos2(screen.right() - MAP_W - 3.0, screen.top() + HEADER + 3.0), pos2(screen.right() - 3.0, screen.bottom() - 3.0));
    let list = Rect::from_min_max(screen.min + vec2(1.0, 1.0 + HEADER), pos2(map.left() - 3.0, screen.bottom() - 1.0));
    let view_h = list.height();

    // Verlangte Sprünge: gezielt (Markierung), beim Wechsel des laufenden Titels, über die Übersichtsleiste
    if let Some(i) = v.scroll_to.filter(|i| *i < n) {
        st.jump = Some(centered(i, view_h));
    }
    if v.current != st.last_current {
        if let Some(c) = v.current.filter(|c| *c < n) {
            let (top, bottom) = (c as f32 * ROW, c as f32 * ROW + ROW);
            if top < st.offset || bottom > st.offset + view_h {
                st.jump = Some(centered(c, view_h));
            }
        }
        st.last_current = v.current;
    }

    let highlight = v.current.or(v.marked);
    let dragging = egui::DragAndDrop::has_payload_of_type::<usize>(ui.ctx());
    let time = ui.input(|i| i.time) as f32;
    let width = list.width();
    // Spaltenbreiten: nach Inhalt, bei zu wenig Platz anteilig kleiner; ohne Platz entfällt das Album
    let show_album = w.album > 0.0;
    let flex = w.title + w.artist + w.album;
    let room = (width - (title_x + gaps + w.right())).max(120.0);
    let f = (room / flex.max(1.0)).min(1.0);
    let (col_title, col_artist) = (w.title * f, w.artist * f);
    // Rechte Kanten von Jahr und Dauer, vom Listenrand aus
    let year_off = 6.0 + w.length + 10.0;
    // Spaltenüberschriften über der Liste, an denselben Stellen wie die Zeilen
    {
        let (head_font, y) = (FontId::proportional(10.0), screen.top() + 1.0 + HEADER / 2.0);
        let artist_x = list.left() + title_x + col_title + GAP_TITLE;
        let album_x = artist_x + col_artist + GAP_ALBUM;
        painter.text(pos2(list.left() + num_r, y), Align2::RIGHT_CENTER, t("Nr.", "No."), head_font.clone(), pal().text_soft);
        painter.text(pos2(list.left() + title_x, y), Align2::LEFT_CENTER, t("Titel", "Title"), head_font.clone(), pal().text_soft);
        painter.text(pos2(artist_x, y), Align2::LEFT_CENTER, t("Interpret", "Artist"), head_font.clone(), pal().text_soft);
        if show_album {
            painter.text(pos2(album_x, y), Align2::LEFT_CENTER, "Album", head_font.clone(), pal().text_soft);
        }
        painter.text(pos2(list.right() - year_off, y), Align2::RIGHT_CENTER, t("Jahr", "Year"), head_font.clone(), pal().text_soft);
        painter.text(pos2(list.right() - 6.0, y), Align2::RIGHT_CENTER, t("Dauer", "Length"), head_font, pal().text_soft);
        painter.line_segment([pos2(screen.left() + 1.0, screen.top() + HEADER), pos2(screen.right() - 1.0, screen.top() + HEADER)], Stroke::new(1.0, pal().lcd_edge));
    }
    let mut scroll = egui::ScrollArea::vertical().id_salt(id.with("scroll")).auto_shrink(false).scroll_bar_visibility(egui::scroll_area::ScrollBarVisibility::AlwaysHidden);
    if let Some(off) = st.jump.take() {
        scroll = scroll.vertical_scroll_offset(off);
    }
    let out = ui.scope_builder(egui::UiBuilder::new().max_rect(list), |ui| {
        ui.spacing_mut().item_spacing.y = 0.0;
        ui.set_clip_rect(list.intersect(ui.clip_rect()));
        scroll.show_rows(ui, ROW, n, |ui, range| {
            for i in range {
                let track = &v.tracks[i];
                let (r, response) = ui.allocate_exact_size(vec2(width, ROW), Sense::click_and_drag());
                let p = ui.painter_at(r);
                // Auf ganze Bildpunkte gelegt: Text zwischen zwei Pixelzeilen wirkt unscharf
                let ppp = ui.ctx().pixels_per_point();
                let cy = (r.center().y * ppp).round() / ppp;
                let broken = v.failed.contains(&i);
                let is_hi = highlight == Some(i);
                let played = v.current.is_some_and(|c| i < c);
                if is_hi {
                    p.rect_filled(r, 0.0, pal().purple_deep);
                } else if i % 2 == 1 {
                    p.rect_filled(r, 0.0, pal().cream);
                }
                if dragging && egui::DragAndDrop::payload::<usize>(ui.ctx()).is_some_and(|d| *d == i) {
                    p.rect_filled(r.shrink2(vec2(2.0, 1.0)), 2.0, pal().purple_dark.gamma_multiply(0.2));
                }
                let ink = if is_hi { Color32::WHITE } else if broken { pal().red_dark } else if played { pal().title.gamma_multiply(0.55) } else { pal().title };
                let soft = if is_hi { Color32::WHITE.gamma_multiply(0.85) } else if played { pal().text_soft.gamma_multiply(0.7) } else { pal().text_soft };
                // Griff links, nur beim Darüberfahren
                if response.hovered() || response.dragged() {
                    for dx in [0.0, 3.5] {
                        for dy in [-4.0, 0.0, 4.0] {
                            p.circle_filled(pos2(r.left() + 5.0 + dx, cy + dy), 1.0, soft);
                        }
                    }
                    ui.ctx().set_cursor_icon(if response.dragged() { CursorIcon::Grabbing } else { CursorIcon::Grab });
                }
                // Nummer (laut Tag, sonst Stelle), Titel mit Interpret, Jahr, Dauer
                let small = FontId::proportional(10.5);
                let num = track.track.map_or_else(|| (i + 1).to_string(), |n| n.to_string());
                p.text(pos2(r.left() + num_r, cy), Align2::RIGHT_CENTER, num, small.clone(), soft);
                p.text(pos2(r.right() - 6.0, cy), Align2::RIGHT_CENTER, track.duration_s.map(format_time).unwrap_or_default(), small.clone(), soft);
                p.text(pos2(r.right() - year_off, cy), Align2::RIGHT_CENTER, track.year.map(|y| y.to_string()).unwrap_or_default(), small.clone(), soft);
                let mut x = r.left() + title_x;
                if v.current == Some(i) {
                    // Pegelsäulen am laufenden Titel
                    for k in 0..3 {
                        let h = if v.playing { 3.0 + 7.0 * ((time * (5.0 + k as f32 * 1.7) + k as f32 * 2.0).sin() * 0.5 + 0.5) } else { 4.0 };
                        let base = cy + 5.0;
                        p.rect_filled(Rect::from_min_max(pos2(x + k as f32 * 3.0, base - h), pos2(x + k as f32 * 3.0 + 2.0, base)), 0.0, ink);
                    }
                    x += 14.0;
                }
                let artist_x = r.left() + title_x + col_title + GAP_TITLE;
                let album_x = artist_x + col_artist + GAP_ALBUM;
                let name = if broken { format!("[{}] {}", t("defekt", "broken"), track.display_title()) } else { track.display_title().to_string() };
                let font = FontId::proportional(12.0);
                let shown = clip(ui, &p, &name, &font, (artist_x - 8.0 - x).max(10.0));
                let name_w = p.layout_no_wrap(shown.clone(), font.clone(), ink).size().x;
                p.text(pos2(x, cy), Align2::LEFT_CENTER, &shown, font, ink);
                if broken {
                    p.line_segment([pos2(x, cy), pos2(x + name_w, cy)], Stroke::new(1.0, ink));
                }
                if let Some(artist) = track.artist.as_deref().filter(|a| !a.is_empty()) {
                    let a = clip(ui, &p, artist, &small, (col_artist).max(10.0));
                    p.text(pos2(artist_x, cy), Align2::LEFT_CENTER, a, small.clone(), soft);
                }
                if show_album {
                    if let Some(album) = track.album.as_deref().filter(|a| !a.is_empty()) {
                        let a = clip(ui, &p, album, &small, (r.right() - w.right() - GAP_RIGHT - album_x).max(10.0));
                        p.text(pos2(album_x, cy), Align2::LEFT_CENTER, a, small.clone(), soft);
                    }
                }
                let tip = [track.artist.as_deref(), track.album.as_deref()].into_iter().flatten().collect::<Vec<_>>().join(" – ");
                let response = if tip.is_empty() { response } else { response.on_hover_text(tip) };
                if response.drag_started() {
                    response.dnd_set_drag_payload(i);
                }
                if response.clicked() && !broken {
                    act = Some(QueueAct::Start(i));
                }
                response.context_menu(|ui| {
                    if ui.button(t("Aus der Warteschlange entfernen", "Remove from queue")).clicked() {
                        act = Some(QueueAct::Remove(i));
                        ui.close();
                    }
                });
                // Einfügemarke: eine leuchtende Linie über oder unter der Zeile unter dem Zeiger
                if let Some(from) = response.dnd_hover_payload::<usize>().map(|f| *f) {
                    let below = ui.input(|inp| inp.pointer.interact_pos()).is_some_and(|q| q.y > cy);
                    let slot = if below { i + 1 } else { i };
                    let y = if below { r.bottom() - 1.0 } else { r.top() + 1.0 };
                    p.line_segment([pos2(r.left(), y), pos2(r.right(), y)], Stroke::new(2.0, pal().purple_dark));
                    if let Some(released) = response.dnd_release_payload::<usize>() {
                        let to = if slot > *released { slot - 1 } else { slot };
                        if to != from {
                            act = Some(QueueAct::Move(*released, to));
                        }
                    }
                }
            }
        })
    });
    let out = out.inner;
    st.offset = out.state.offset().y;
    // Beim Ziehen am oberen oder unteren Rand rollt die Liste mit
    if dragging {
        if let Some(pos) = ui.input(|i| i.pointer.interact_pos()).filter(|p| list.x_range().contains(p.x)) {
            let speed = if pos.y < list.top() + 28.0 && pos.y > list.top() - 40.0 { 10.0 } else if pos.y > list.bottom() - 28.0 && pos.y < list.bottom() + 40.0 { -10.0 } else { 0.0 };
            if speed != 0.0 {
                st.jump = Some((st.offset - speed).max(0.0));
                ui.ctx().request_repaint();
            }
        }
    }

    // Übersichtsleiste: ganze Warteschlange, gespielter Teil abgedunkelt, Marke für den laufenden Titel, Rahmen für den Ausschnitt
    painter.rect_filled(map, 2.0, pal().slot);
    if n > 0 {
        let content = n as f32 * ROW;
        let at = |row: f32| map.top() + map.height() * (row * ROW / content).clamp(0.0, 1.0);
        if let Some(c) = v.current.filter(|c| *c < n) {
            painter.rect_filled(Rect::from_min_max(map.min, pos2(map.right(), at(c as f32))), 2.0, pal().text_soft.gamma_multiply(0.35));
            let y = at(c as f32);
            painter.rect_filled(Rect::from_min_max(pos2(map.left() - 1.0, y - 1.0), pos2(map.right() + 1.0, y + 2.0)), 0.0, pal().purple_dark);
        }
        let view_top = map.top() + map.height() * (st.offset / content).clamp(0.0, 1.0);
        let view_bottom = (map.top() + map.height() * ((st.offset + view_h) / content).clamp(0.0, 1.0)).max(view_top + 4.0);
        painter.rect_stroke(Rect::from_min_max(pos2(map.left() + 1.0, view_top), pos2(map.right() - 1.0, view_bottom.min(map.bottom()))), 2.0, Stroke::new(1.0, pal().purple_dark), StrokeKind::Inside);
        let hit = ui.interact(map, id.with("map"), Sense::click_and_drag()).on_hover_text(t("Übersicht: klicken oder ziehen, um durch die Liste zu springen", "Overview: click or drag to jump through the list"));
        if hit.clicked() || hit.dragged() {
            if let Some(p) = hit.interact_pointer_pos() {
                let f = ((p.y - map.top()) / map.height()).clamp(0.0, 1.0);
                st.jump = Some((f * content - view_h / 2.0).max(0.0));
                ui.ctx().request_repaint();
            }
        }
    }
    act
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn a_row_is_centered_but_never_above_the_top() {
        assert_eq!(centered(0, 200.0), 0.0);
        assert_eq!(centered(2, 200.0), 0.0);
        assert!((centered(20, 220.0) - (20.0 * ROW - (220.0 - ROW) / 2.0)).abs() < 1e-3);
    }

    #[test]
    fn the_total_counts_only_known_lengths() {
        let mut a = crate::library::read_track(std::path::Path::new("/nonexistent/a.mp3"));
        let mut b = a.clone();
        a.duration_s = Some(60.0);
        b.duration_s = None;
        assert_eq!(total_seconds(&[a.clone(), b, a]), 120.0);
    }
}
