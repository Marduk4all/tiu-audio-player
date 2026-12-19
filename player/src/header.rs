//! Kopfzeile wie bei den anderen TIU-Programmen (Ducker, Leveler): Symbol, Name mit Version, Untertitel,
//! rechts der Link zur Website und die Sprachumschaltung mit Flaggen.
//! Aufbau nach `tiu-audio-ducker-gui/src/header.rs` (MIT OR Apache-2.0).

use egui::{RichText, vec2};

use crate::i18n::{self, Lang, t};
use crate::theme;

pub const APP_NAME: &str = "TIU Audio Player";
pub const VERSION: &str = env!("CARGO_PKG_VERSION");
/// Projektseite (GitHub Pages); die deutsche Fassung liegt unter `de/`.
pub const WEBSITE: &str = "https://marduk4all.github.io/tiu-audio-player/";

/// Zwischengespeicherte Bilder der Kopfzeile.
#[derive(Default)]
pub struct Images {
    logo: Option<egui::TextureHandle>,
    flags: Option<[egui::TextureHandle; 2]>,
}

/// Platz für die Website und die Flaggen rechts.
const LINKS_WIDTH: f32 = 400.0;
/// Die Dokumentation im Repository auf GitHub (Handbuch, Technik).
const DOCS: &str = "https://github.com/Marduk4all/tiu-audio-player/blob/main/";

/// Zeichnet die Kopfzeile; gibt die neu gewählte Sprache zurück, wenn jemand eine Flagge angeklickt hat.
/// `middle` braucht `width` und steht zwischen Titel und Links; ist das Fenster zu schmal, in einer eigenen Zeile darunter.
pub fn header(ui: &mut egui::Ui, images: &mut Images, width: f32, middle: impl FnOnce(&mut egui::Ui)) -> Option<Lang> {
    let mut middle = Some(middle);
    let lang = i18n::get();
    let mut chosen = None;
    egui::Panel::top("header").show(ui, |ui| {
        ui.horizontal(|ui| {
            const ICON_PT: f32 = 40.0;
            let logo = images.logo.get_or_insert_with(|| {
                let img = match eframe::icon_data::from_png_bytes(include_bytes!("../assets/icon-256.png")) {
                    Ok(d) => egui::ColorImage::from_rgba_unmultiplied([d.width as usize, d.height as usize], &d.rgba),
                    Err(_) => egui::ColorImage::new([1, 1], vec![egui::Color32::TRANSPARENT]),
                };
                ui.ctx().load_texture("app-icon", img, egui::TextureOptions::LINEAR)
            });
            ui.add(egui::Image::new(&*logo).fit_to_exact_size(vec2(ICON_PT, ICON_PT)));
            ui.add_space(2.0);
            ui.vertical(|ui| {
                ui.spacing_mut().item_spacing.y = 0.0;
                ui.horizontal(|ui| {
                    bold_text(ui, APP_NAME, 22.0, theme::accent());
                    ui.label(RichText::new(format!("v{VERSION}")).small().weak())
                        .on_hover_text(t("Programmversion", "Program version"));
                });
                // Der Untertitel bleibt in beiden Sprachen englisch, wie bei den anderen TIU-Programmen.
                ui.label(RichText::new("Modular analog hi-fi chain simulation").size(13.0).strong().color(theme::teal()))
                    .on_hover_text(t(
                        "Simulation einer analogen Hi-Fi-Kette: Röhrenvorstufe und -endstufe, Ausgangsübertrager, Gegenkopplung, Netzteil, Kabel und Lautsprecher (später auch Phono). Jeder Teil lässt sich einzeln abschalten.",
                        "A simulation of an analog hi-fi chain: tube preamp and output stage, output transformer, feedback, power supply, cable and speaker (phono to follow). Every part can be switched off individually.",
                    ));
            });
            let room = ui.available_width() - LINKS_WIDTH;
            if room >= width {
                ui.add_space((room - width) / 2.0);
                if let Some(middle) = middle.take() {
                    middle(ui);
                }
            }
            ui.with_layout(egui::Layout::right_to_left(egui::Align::Center), |ui| {
                let flags = images.flags.get_or_insert_with(|| {
                    let opts = egui::TextureOptions::LINEAR;
                    [
                        ui.ctx().load_texture("flag-de", crate::flags::image(Lang::De, 36), opts),
                        ui.ctx().load_texture("flag-en", crate::flags::image(Lang::En, 36), opts),
                    ]
                });
                for (lg, label, tip, tex) in [(Lang::De, "DE", "Deutsch", &flags[0]), (Lang::En, "EN", "English", &flags[1])] {
                    let h = 12.0;
                    let img = egui::Image::new(&*tex).fit_to_exact_size(vec2(h * crate::flags::aspect(lg), h)).corner_radius(2.0);
                    if ui.add(egui::Button::selectable(lang == lg, (img, label))).on_hover_text(tip).clicked() {
                        chosen = Some(lg);
                    }
                }
                ui.separator();
                let url = if lang == Lang::De { format!("{WEBSITE}de/") } else { WEBSITE.to_string() };
                ui.hyperlink_to(RichText::new("Website").color(theme::accent()), &url).on_hover_text(&url);
                // Links davor (von rechts nach links gebaut): Handbuch, davor die Technik, beide auf GitHub
                let docs = if lang == Lang::De { format!("{DOCS}docs/") } else { format!("{DOCS}docs/en/") };
                let (manual, tech) = if lang == Lang::De { ("bedienung.md", "technik.md") } else { ("usage.md", "technology.md") };
                ui.separator();
                let url = format!("{docs}{manual}");
                ui.hyperlink_to(RichText::new(t("Handbuch", "Manual")).color(theme::accent()), &url).on_hover_text(&url);
                ui.separator();
                let url = format!("{docs}{tech}");
                ui.hyperlink_to(RichText::new(t("Technik", "Technology")).color(theme::accent()), &url).on_hover_text(&url);
            });
        });
        if let Some(middle) = middle.take() {
            // Feste Höhe, sonst wüchse die Zeile mit jedem Bild
            ui.allocate_ui_with_layout(egui::vec2(ui.available_width(), 26.0), egui::Layout::left_to_right(egui::Align::Center), |ui| {
                ui.add_space(((ui.available_width() - width) / 2.0).max(0.0));
                middle(ui);
            });
        }
    });
    chosen
}

/// Fetter Text. Die eingebaute egui-Schrift gibt es nur als „Ubuntu Light“; statt eine weitere Schrift
/// einzubetten, wird der Text mit kleinem waagerechtem Versatz mehrfach gezeichnet (künstliches Fett).
fn bold_text(ui: &mut egui::Ui, text: &str, size: f32, color: egui::Color32) {
    let galley = ui.painter().layout_no_wrap(text.to_string(), egui::FontId::proportional(size), color);
    let extra = size * 0.06;
    let (rect, resp) = ui.allocate_exact_size(galley.size() + vec2(extra, 0.0), egui::Sense::hover());
    let steps = 4;
    for k in 0..=steps {
        let dx = extra * k as f32 / steps as f32;
        ui.painter().galley(rect.min + vec2(dx, 0.0), galley.clone(), color);
    }
    resp.widget_info(|| egui::WidgetInfo::labeled(egui::Role::Label, true, text));
}
