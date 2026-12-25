//! Bedienfeld der Raumkorrektur im Klang-Panel und ihre Werte in der Einstellungsdatei.

use eframe::egui;
use player::i18n::t;
use player::roomeq::{self, Settings, BANDS, BW_RANGE, FREQ_RANGE, GAIN_RANGE};
use player::settings::Values;
use player::tf;

use super::{hint, wide_slider, App};

/// Schlüssel je Band: ein, Frequenz, Gain, Bandbreite.
const KEYS: [[&str; 4]; BANDS] = [
    ["room1_on", "room1_hz", "room1_db", "room1_oct"],
    ["room2_on", "room2_hz", "room2_db", "room2_oct"],
    ["room3_on", "room3_hz", "room3_db", "room3_oct"],
    ["room4_on", "room4_hz", "room4_db", "room4_oct"],
    ["room5_on", "room5_hz", "room5_db", "room5_oct"],
];

pub(super) fn pairs(s: &Settings) -> Vec<(&'static str, String)> {
    let mut out = vec![("room_on", s.on.to_string())];
    for (b, [on, hz, db, oct]) in s.bands.iter().zip(KEYS) {
        out.extend([(on, b.on.to_string()), (hz, b.freq_hz.to_string()), (db, b.gain_db.to_string()), (oct, b.bw_oct.to_string())]);
    }
    out
}

/// Fehlende Werte bleiben wie in `s`.
pub(super) fn read(v: &Values, mut s: Settings) -> Settings {
    if let Some(x) = v.flag("room_on") {
        s.on = x;
    }
    for (b, [on, hz, db, oct]) in s.bands.iter_mut().zip(KEYS) {
        if let Some(x) = v.flag(on) {
            b.on = x;
        }
        if let Some(x) = v.num(hz) {
            b.freq_hz = x as f32;
        }
        if let Some(x) = v.num(db) {
            b.gain_db = x as f32;
        }
        if let Some(x) = v.num(oct) {
            b.bw_oct = x as f32;
        }
    }
    s
}

/// Frequenzgang von 20 Hz bis 20 kHz, ±20 dB, mit den Nummern der wirksamen Bänder.
fn curve(ui: &mut egui::Ui, s: &Settings, rate: f32) {
    let (rect, _) = ui.allocate_exact_size(egui::vec2(ui.available_width(), 90.0), egui::Sense::hover());
    let painter = ui.painter_at(rect);
    let visuals = ui.visuals();
    painter.rect_filled(rect, 4.0, visuals.extreme_bg_color);
    let grid = egui::Stroke::new(1.0, visuals.weak_text_color().gamma_multiply(0.35));
    let x_of = |f: f32| rect.left() + (f / FREQ_RANGE.0).log10() / 3.0 * rect.width();
    let y_of = |db: f32| rect.center().y - db.clamp(-20.0, 20.0) / 20.0 * (rect.height() / 2.0 - 4.0);
    painter.line_segment([egui::pos2(rect.left(), y_of(0.0)), egui::pos2(rect.right(), y_of(0.0))], grid);
    let font = egui::FontId::proportional(10.0);
    for (f, label) in [(100.0, "100"), (1000.0, "1k"), (10_000.0, "10k")] {
        painter.line_segment([egui::pos2(x_of(f), rect.top()), egui::pos2(x_of(f), rect.bottom())], grid);
        painter.text(egui::pos2(x_of(f) + 3.0, rect.bottom() - 2.0), egui::Align2::LEFT_BOTTOM, label, font.clone(), visuals.weak_text_color());
    }
    let color = if s.on { player::theme::teal() } else { visuals.weak_text_color() };
    let points: Vec<egui::Pos2> = (0..=240)
        .map(|i| {
            let f = FREQ_RANGE.0 * 1000f32.powf(i as f32 / 240.0);
            egui::pos2(x_of(f), y_of(roomeq::curve_db(s, f, rate)))
        })
        .collect();
    painter.add(egui::Shape::line(points, egui::Stroke::new(1.8, color)));
    for (i, b) in s.bands.iter().enumerate().filter(|(_, b)| b.on && b.gain_db != 0.0) {
        let at = egui::pos2(x_of(b.freq_hz), y_of(roomeq::curve_db(s, b.freq_hz, rate)));
        painter.circle_filled(at, 6.0, color);
        painter.text(at, egui::Align2::CENTER_CENTER, i + 1, font.clone(), player::theme::on_fill());
    }
}

impl App {
    /// Rosa Rauschen an oder aus. Es ersetzt die Wiedergabe: ein laufender Titel wird angehalten.
    pub(super) fn set_noise(&mut self, on: bool) {
        let Ok(engine) = &self.engine else { return };
        engine.stop();
        if on {
            // Ein spätes „Titel zu Ende“ des alten Titels zählt nicht mehr
            self.generation += 1;
            self.current = None;
            engine.start_noise();
        }
        self.noise_on = on;
    }

    /// Raumkorrektur, Reiter Klang: Schalter, Rauschen, Kurve und die fünf Bänder.
    pub(super) fn tab_sound_room(&mut self, ui: &mut egui::Ui) {
        let Ok(engine) = &self.engine else { return };
        let before = engine.room();
        let rate = engine.out_rate() as f32;
        let mut s = before;
        ui.add_space(6.0);
        hint(ui, t(
            "Gegen dröhnende Töne im Raum: Rauschen einschalten, ein Band anheben und mit schmaler Bandbreite die Frequenz langsam durchdrehen. Wo es auffällig stärker dröhnt als daneben, das Band absenken. Nur so viele Bänder nutzen wie nötig; am meisten bringt es unterhalb von etwa 300 Hz.",
            "Against booming notes in the room: switch on the noise, boost one band and turn its frequency slowly with a narrow bandwidth. Where it booms clearly more than next to it, cut that band. Use only as many bands as needed; it helps most below about 300 Hz.",
        ));
        ui.add_space(4.0);
        ui.checkbox(&mut s.on, t("Raumkorrektur", "Room correction")).on_hover_text(t("Aus: unverändert. „Pure Direct“ lässt die Raumkorrektur an, sie gleicht den Raum aus.", "Off: unchanged. “Pure Direct” leaves the room correction on, as it compensates for the room."));
        let mut noise = self.noise_on;
        let blind = self.abx.is_some();
        ui.add_enabled_ui(!blind, |ui| {
            let label = if noise { t("Rosa Rauschen: an", "Pink noise: on") } else { t("Rosa Rauschen: aus", "Pink noise: off") };
            if ui.add_sized([ui.available_width(), 28.0], egui::Button::new(label).selected(noise)).on_hover_text(t("Spielt rosa Rauschen statt der Musik (die Wiedergabe hält an). Die Lautstärke regelt der Fader; leise anfangen.", "Plays pink noise instead of the music (playback stops). The volume fader sets its level; start quietly.")).clicked() {
                noise = !noise;
            }
        });
        if noise && !s.on {
            ui.colored_label(ui.visuals().warn_fg_color, t("Die Raumkorrektur ist aus: die Bänder wirken nicht.", "Room correction is off: the bands have no effect."));
        }
        ui.add_space(6.0);
        curve(ui, &s, rate);
        for (i, b) in s.bands.iter_mut().enumerate() {
            ui.add_space(8.0);
            ui.checkbox(&mut b.on, tf!("Band {}", "Band {}", i + 1));
            ui.add_enabled_ui(b.on, |ui| {
                wide_slider(ui, egui::Slider::new(&mut b.freq_hz, FREQ_RANGE.0..=FREQ_RANGE.1).logarithmic(true).suffix(" Hz").fixed_decimals(0)).on_hover_text(t("Frequenz", "Frequency"));
                wide_slider(ui, egui::Slider::new(&mut b.gain_db, GAIN_RANGE.0..=GAIN_RANGE.1).suffix(" dB").fixed_decimals(1)).on_hover_text(t("Gain: nach unten leiser, nach oben lauter", "Gain: down is quieter, up is louder"));
                wide_slider(ui, egui::Slider::new(&mut b.bw_oct, BW_RANGE.0..=BW_RANGE.1).logarithmic(true).suffix(" Okt").fixed_decimals(2)).on_hover_text(t("Bandbreite in Oktaven: klein = schmal", "Bandwidth in octaves: small = narrow"));
            });
        }
        ui.add_space(10.0);
        if ui.button(t("Zurücksetzen", "Reset")).on_hover_text(t("Alle Bänder auf 0 dB und die Startfrequenzen", "All bands to 0 dB and the starting frequencies")).clicked() {
            s.bands = Settings::default().bands;
        }
        if s != before {
            engine.set_room(s);
        }
        if noise != self.noise_on {
            self.set_noise(noise);
        }
    }

    /// Raumkorrektur, Reiter Feinheiten.
    pub(super) fn tab_details_room(&mut self, ui: &mut egui::Ui) {
        ui.add_space(6.0);
        // Die Anleitung steht immer da, auch wenn die Hilfetexte aus sind
        player::theme::heading(ui, t("Schritt für Schritt", "Step by step"));
        ui.add(egui::Label::new(t("Mach das Fenster und das Klang-Panel (am linken Rand ziehen) möglichst breit. Dann sind die Regler länger und lassen sich feiner einstellen.", "Make the window and the sound panel (drag its left edge) as wide as possible. The sliders get longer and allow finer settings.")).wrap());
        ui.add_space(6.0);
        let steps = [
            t("Setz dich an deinen Hörplatz. Lautsprecher und Möbel stehen so, wie du sonst hörst.", "Sit in your listening seat, with speakers and furniture where they normally are."),
            t("Dreh die Lautstärke herunter. Schalte im Reiter Klang die Raumkorrektur und dann das rosa Rauschen ein und regle auf eine angenehme Lautstärke.", "Turn the volume down. In the Sound tab switch on the room correction, then the pink noise, and set a comfortable level."),
            t("Nimm Band 1: Bandbreite auf etwa 0,2 Oktaven, Gain auf +20 dB.", "Take band 1: bandwidth about 0.2 octaves, gain +20 dB."),
            t("Dreh die Frequenz langsam von 20 bis 20000 Hz. Achte auf Stellen, die deutlich stärker dröhnen oder nachklingen als die daneben.", "Turn the frequency slowly from 20 to 20000 Hz. Listen for spots that boom or ring clearly more than their neighbours."),
            t("Bleib auf der Stelle stehen und dreh den Gain ins Minus, zum Anfang −6 dB. Stell den Gain so ein, dass das Dröhnen weg ist, und verringere die Bandbreite so weit wie möglich, solange es weg bleibt.", "Stay on that spot and turn the gain negative, −6 dB to start with. Set the gain so that the boom is gone, then reduce the bandwidth as far as possible while it stays gone."),
            t("Such mit dem nächsten Band die nächste Stelle. Meist reichen zwei oder drei Bänder.", "Use the next band for the next spot. Two or three bands are usually enough."),
            t("Vergleiche zuerst mit rosa Rauschen: Raumkorrektur an und aus. Starte danach Musik, die du gut kennst (das Rauschen geht dabei aus), und vergleiche noch einmal.", "Compare with pink noise first: room correction on and off. Then play music you know well (the noise stops) and compare again."),
        ];
        for (i, step) in steps.iter().enumerate() {
            ui.add(egui::Label::new(format!("{}. {step}", i + 1)).wrap());
            ui.add_space(4.0);
        }
        ui.add_space(2.0);
        ui.add(egui::Label::new(t("Tipp: Schlägt die Limiter-Anzeige aus, ist es zu laut zum Vergleichen; dreh die Lautstärke zurück.", "Tip: if the limiter indicator lights up, it is too loud to compare; turn the volume down.")).wrap());
        ui.add_space(8.0);
        player::theme::heading(ui, t("Hinweis", "Note"));
        ui.add(egui::Label::new(t("Entfernst du zu viele Resonanzen, kann die Wiedergabe leblos klingen. Geh deshalb alles mit Bedacht an.", "Removing too many resonances can make the playback sound lifeless. So go about it all with care.")).wrap());
        ui.add_space(6.0);
        hint(ui, t(
            "Fünf Glockenfilter hinter Lautstärke und Loudness, direkt vor dem Limiter. Sie werden mit den Einstellungen gespeichert, gehören aber zu keinem Preset, denn sie hängen am Raum und nicht am Klang. Das Rauschen läuft nur durch Lautstärke, Raumkorrektur und Limiter. Änderungen hört man nach etwa 0,2 Sekunden.",
            "Five bell filters after volume and loudness, right before the limiter. They are saved with the settings but belong to no preset, as they depend on the room, not on the sound. The noise passes only volume, room correction and limiter. Changes are audible after about 0.2 seconds.",
        ));
    }
}
