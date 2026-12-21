//! Farben im Stil der TIU-Audioprogramme (Ducker, Leveler): helle Oberfläche, Indigo als Hauptfarbe,
//! Türkis und Gold als Akzente. Werte übernommen aus `tiu-audio-ducker-gui/src/theme.rs`
//! (gleiche Familie, MIT OR Apache-2.0).

use std::sync::atomic::{AtomicBool, Ordering};

use egui::{Color32, CornerRadius, Stroke, Visuals};

/// Indigo (Symbol oben).
pub const ACCENT: Color32 = Color32::from_rgb(0x4C, 0x3B, 0xCF);
/// Türkis (Symbol unten).
pub const TEAL: Color32 = Color32::from_rgb(0x0E, 0x8F, 0x84);
pub const GOLD: Color32 = Color32::from_rgb(0xE8, 0xA3, 0x1A);
/// Orange für Hinweise (kräftiger als Gold).
pub const WARN: Color32 = Color32::from_rgb(0xE8, 0x6A, 0x0C);
pub const ERROR: Color32 = Color32::from_rgb(0xC6, 0x28, 0x28);

/// Farben des dunklen Erscheinungsbilds (Winamp 2: matt-graues Gehäuse, schwarze Anzeigen, grüne Schrift).
pub const DARK_ACCENT: Color32 = Color32::from_rgb(0x00, 0xE0, 0x00);
pub const DARK_TEAL: Color32 = Color32::from_rgb(0x4D, 0xB8, 0xFF);
pub const DARK_GOLD: Color32 = Color32::from_rgb(0xFF, 0xC3, 0x1A);
pub const DARK_WARN: Color32 = Color32::from_rgb(0xFF, 0x8C, 0x1A);
pub const DARK_ERROR: Color32 = Color32::from_rgb(0xFF, 0x45, 0x45);

static DARK: AtomicBool = AtomicBool::new(false);

/// Dunkles Erscheinungsbild aktiv? (Wird vor dem Zeichnen jedes Bildes gesetzt.)
pub fn is_dark() -> bool {
    DARK.load(Ordering::Relaxed)
}
pub fn set_dark(on: bool) {
    DARK.store(on, Ordering::Relaxed);
}

pub fn accent() -> Color32 {
    if is_dark() { DARK_ACCENT } else { ACCENT }
}
pub fn teal() -> Color32 {
    if is_dark() { DARK_TEAL } else { TEAL }
}
pub fn gold() -> Color32 {
    if is_dark() { DARK_GOLD } else { GOLD }
}
/// Farbe der EQ-Strecke (Rosa).
pub fn coral() -> Color32 {
    if is_dark() { Color32::from_rgb(0xED, 0x93, 0xB1) } else { Color32::from_rgb(0xD4, 0x53, 0x7E) }
}
pub fn warn() -> Color32 {
    if is_dark() { DARK_WARN } else { WARN }
}
pub fn error() -> Color32 {
    if is_dark() { DARK_ERROR } else { ERROR }
}
/// Schriftfarbe auf den kräftigen Füllfarben (Schalter, Lampen): hell auf Hell, schwarz auf Dunkel.
pub fn on_fill() -> Color32 {
    if is_dark() { Color32::BLACK } else { Color32::WHITE }
}

/// Farben der gemalten Streifen (Fader, Transport, Vinyl, Röhre, Limiter).
pub struct Pal {
    pub panel: Color32,
    pub edge: Color32,
    pub slot: Color32,
    pub slot_edge: Color32,
    pub well: Color32,
    pub key: Color32,
    pub knob_edge: Color32,
    pub tick: Color32,
    pub text: Color32,
    pub text_soft: Color32,
    pub purple: Color32,
    pub purple_dark: Color32,
    pub purple_deep: Color32,
    pub teal_dark: Color32,
    pub rib: Color32,
    pub cream: Color32,
    pub cream_edge: Color32,
    pub lcd: Color32,
    pub lcd_edge: Color32,
    pub red: Color32,
    pub red_dark: Color32,
    pub amber: Color32,
    /// Anzeigefeld mit Zahl (Lautstärke).
    pub display: Color32,
    /// Griffkappe des Faders und ihre Mittellinie.
    pub cap: Color32,
    pub cap_line: Color32,
    /// Grün der Pegelbalken.
    pub green: Color32,
    pub green_track: Color32,
    pub pink: Color32,
    /// Titel und Interpret im Transport-Fenster.
    pub title: Color32,
    /// Taste unter dem Zeiger.
    pub hot: Color32,
    /// Verlauf der Pegelanzeige von unten nach oben.
    pub gradient: [(f32, Color32); 4],
}

const fn rgb(r: u8, g: u8, b: u8) -> Color32 {
    Color32::from_rgb(r, g, b)
}

static LIGHT_PAL: Pal = Pal {
    panel: rgb(0xFA, 0xFA, 0xFD),
    edge: rgb(0xCF, 0xCD, 0xE6),
    slot: rgb(0xDA, 0xD9, 0xEA),
    slot_edge: rgb(0xB7, 0xB5, 0xD3),
    well: rgb(0xE3, 0xE2, 0xF0),
    key: rgb(0xEF, 0xEE, 0xF8),
    knob_edge: rgb(0x8E, 0x8B, 0xB0),
    tick: rgb(0x9A, 0x98, 0xB5),
    text: rgb(0x44, 0x44, 0x44),
    text_soft: rgb(0x6B, 0x69, 0x90),
    purple: rgb(0x7F, 0x77, 0xDD),
    purple_dark: rgb(0x53, 0x4A, 0xB7),
    purple_deep: rgb(0x3C, 0x34, 0x89),
    teal_dark: rgb(0x0F, 0x6E, 0x56),
    rib: rgb(0xC3, 0xC1, 0xDA),
    cream: rgb(0xF4, 0xF1, 0xE4),
    cream_edge: rgb(0xC9, 0xC3, 0xA4),
    lcd: rgb(0xE8, 0xF3, 0xEF),
    lcd_edge: rgb(0xB9, 0xD8, 0xCE),
    red: rgb(0xE2, 0x4B, 0x4A),
    red_dark: rgb(0xA3, 0x2D, 0x2D),
    amber: rgb(0xD9, 0x74, 0x1A),
    display: Color32::WHITE,
    cap: rgb(0xF4, 0xF3, 0xFA),
    cap_line: Color32::WHITE,
    green: rgb(0x1D, 0x9E, 0x75),
    green_track: rgb(0xC7, 0xE2, 0xD8),
    pink: rgb(0xED, 0x93, 0xB1),
    hot: Color32::WHITE,
    title: rgb(0x3C, 0x34, 0x89),
    gradient: [(0.0, rgb(0x1D, 0x9E, 0x75)), (0.45, rgb(0x5D, 0xCA, 0xA5)), (0.72, rgb(0x7F, 0x77, 0xDD)), (1.0, rgb(0xED, 0x93, 0xB1))],
};

/// Winamp 2: mattgraues Gehäuse mit Facette, schwarze Anzeigen, Grün für Schrift und Leuchtfelder, Pegel grün–gelb–rot.
static DARK_PAL: Pal = Pal {
    panel: rgb(0x2B, 0x2B, 0x37),
    edge: rgb(0x55, 0x55, 0x6C),
    slot: rgb(0x22, 0x22, 0x28),
    slot_edge: rgb(0x60, 0x60, 0x78),
    well: rgb(0x22, 0x23, 0x28),
    key: rgb(0x46, 0x46, 0x58),
    knob_edge: rgb(0xA4, 0xA6, 0xBC),
    tick: rgb(0x7E, 0x80, 0x98),
    text: rgb(0xD4, 0xD5, 0xE0),
    text_soft: rgb(0x9C, 0xA0, 0xB8),
    purple: rgb(0x1E, 0x8E, 0x2A),
    purple_dark: rgb(0x00, 0xE0, 0x00),
    purple_deep: rgb(0x0A, 0x4A, 0x12),
    teal_dark: rgb(0x00, 0xE0, 0x00),
    rib: rgb(0x3E, 0x3E, 0x50),
    cream: rgb(0x1D, 0x1F, 0x1E),
    cream_edge: rgb(0x4A, 0x4A, 0x5E),
    lcd: rgb(0x1A, 0x1A, 0x1A),
    lcd_edge: rgb(0x2A, 0x4A, 0x2C),
    red: rgb(0xFF, 0x45, 0x45),
    red_dark: rgb(0xFF, 0x70, 0x70),
    amber: rgb(0xFF, 0x9A, 0x1A),
    display: rgb(0x1A, 0x1A, 0x1A),
    cap: rgb(0x9A, 0x9C, 0xB0),
    cap_line: rgb(0x20, 0x20, 0x2A),
    green: rgb(0x00, 0xC8, 0x00),
    green_track: rgb(0x1A, 0x3A, 0x1C),
    pink: rgb(0xE0, 0x30, 0x30),
    hot: rgb(0x5C, 0x5C, 0x76),
    title: rgb(0x00, 0xE0, 0x00),
    gradient: [(0.0, rgb(0x00, 0xC8, 0x00)), (0.5, rgb(0x90, 0xD8, 0x00)), (0.75, rgb(0xF0, 0xC0, 0x00)), (1.0, rgb(0xE8, 0x30, 0x20))],
};

pub fn pal() -> &'static Pal {
    if is_dark() { &DARK_PAL } else { &LIGHT_PAL }
}

/// Wahl in den Optionen.
#[derive(Clone, Copy, PartialEq, Eq, Debug, Default)]
pub enum Appearance {
    #[default]
    Light,
    Dark,
    System,
}

impl Appearance {
    pub fn key(self) -> &'static str {
        match self {
            Self::Light => "light",
            Self::Dark => "dark",
            Self::System => "system",
        }
    }
    pub fn from_key(k: &str) -> Option<Self> {
        match k {
            "light" => Some(Self::Light),
            "dark" => Some(Self::Dark),
            "system" => Some(Self::System),
            _ => None,
        }
    }
}

/// Stellt Erscheinungsbild und Streifenfarben ein; `system_dark` ist die Wahl des Betriebssystems.
pub fn apply(ctx: &egui::Context, a: Appearance, system_dark: bool) {
    let dark = match a {
        Appearance::Light => false,
        Appearance::Dark => true,
        Appearance::System => system_dark,
    };
    set_dark(dark);
    ctx.set_theme(if dark { egui::Theme::Dark } else { egui::Theme::Light });
}

/// Beide Visuals anmelden (einmal beim Start).
pub fn install(ctx: &egui::Context) {
    ctx.set_visuals_of(egui::Theme::Light, visuals());
    ctx.set_visuals_of(egui::Theme::Dark, visuals_dark());
}

/// Dunkles Erscheinungsbild im Stil der ersten Winamp-Version.
pub fn visuals_dark() -> Visuals {
    let mut v = Visuals::dark();
    v.panel_fill = Color32::from_rgb(0x2A, 0x2A, 0x35);
    v.window_fill = Color32::from_rgb(0x22, 0x22, 0x2C);
    v.faint_bg_color = Color32::from_rgb(0x30, 0x30, 0x3C);
    v.extreme_bg_color = Color32::from_rgb(0x1D, 0x1E, 0x21);
    v.hyperlink_color = DARK_ACCENT;
    v.error_fg_color = DARK_ERROR;
    v.warn_fg_color = DARK_WARN;
    v.selection.bg_fill = Color32::from_rgb(0x1A, 0x2F, 0x8A);
    v.selection.stroke = Stroke::new(1.0, Color32::WHITE);
    let r = CornerRadius::same(6);
    let w = &mut v.widgets;
    w.noninteractive.fg_stroke = Stroke::new(1.0, Color32::from_rgb(0xB4, 0xB6, 0xC6));
    w.noninteractive.bg_stroke = Stroke::new(1.0, Color32::from_rgb(0x44, 0x44, 0x5A));
    w.inactive.weak_bg_fill = Color32::from_rgb(0x3E, 0x3E, 0x50);
    w.inactive.bg_fill = Color32::from_rgb(0x4A, 0x4A, 0x5E);
    w.inactive.fg_stroke = Stroke::new(1.0, Color32::from_rgb(0xD8, 0xD9, 0xE4));
    w.hovered.weak_bg_fill = Color32::from_rgb(0x4C, 0x4C, 0x62);
    w.hovered.bg_fill = Color32::from_rgb(0x5A, 0x5A, 0x72);
    w.hovered.bg_stroke = Stroke::new(1.0, DARK_ACCENT);
    w.hovered.fg_stroke = Stroke::new(1.5, Color32::WHITE);
    w.active.weak_bg_fill = Color32::from_rgb(0x1E, 0x6E, 0x2A);
    w.active.bg_fill = Color32::from_rgb(0x1E, 0x8E, 0x2A);
    w.active.bg_stroke = Stroke::new(1.0, DARK_ACCENT);
    w.active.fg_stroke = Stroke::new(2.0, Color32::WHITE);
    for s in [&mut w.inactive, &mut w.hovered, &mut w.active, &mut w.open] {
        s.corner_radius = r;
    }
    v.slider_trailing_fill = true;
    v
}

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
    ui.label(egui::RichText::new(text.into()).strong().color(accent()));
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
