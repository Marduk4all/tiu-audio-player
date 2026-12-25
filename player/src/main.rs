// Windows (Release): GUI-Programm ohne Konsolenfenster; im Debug-Build bleibt die Konsole für `eprintln!`.
#![cfg_attr(all(windows, not(debug_assertions)), windows_subsystem = "windows")]

use std::collections::HashSet;
use std::path::{Path, PathBuf};
use std::sync::atomic::{AtomicBool, Ordering};
use std::sync::{Arc, Mutex};
use std::time::Duration;

use player::abx::{self, Abx, Is, Listen};
use player::curves::{self, WindowMeter};
use player::engine::{Engine, Event};
use player::i18n::{self, t};
use player::tf;
use phono_dsp::{PhonoFeature, PhonoLevel, PhonoPreamp, StepUp};
use tube_dsp::{Catalog, Feature, Slot, Tolerance};
mod browse_ui;
mod room_ui;

use player::browse;
use player::subsonic::Login;
use player::library::{is_audio_file, scan_folder, Track};
use player::presets::{self, Kind as PresetKind, Preset};
use player::settings::{self, Values};
use player::waveform::{self, Waveform};

/// Breite der Schalterreihe in der Titelzeile (Platte, Röhre, Pure Direct, Hilfe, CPU, Limiter).
const STAGE_BUTTONS_WIDTH: f32 = 770.0;
/// Breite der Mitte der Kopfzeile, wenn die Streifen die Schalter ersetzen (Gesamt-Preset, Optionen, Hilfe).
const HEADER_SLIM_WIDTH: f32 = 700.0;

/// Ab dieser Fensterbreite stehen die Wiedergabeknöpfe in der Zeile des Gesamt-Presets.
const TRANSPORT_IN_PRESET_ROW: f32 = 800.0;

/// Schrift im Hintergrund der Wellenform: „Interpret - Titel“.
fn watermark(track: &Track) -> String {
    match &track.artist {
        Some(artist) => format!("{artist} - {}", track.display_title()),
        None => track.display_title().to_string(),
    }
}

/// Presets einer Art mit Auswahl und Eingabefeldern zum Speichern.
#[derive(Default)]
struct PresetBank {
    factory: Vec<Preset>,
    user: Vec<Preset>,
    current: Option<String>,
    saving: bool,
    name: String,
    desc: String,
    note: String,
    /// Name eines eigenen Presets, das beim nächsten Speichern überschrieben würde (nach der Warnung).
    overwrite: Option<String>,
}

struct App {
    engine: Result<Engine, String>,
    /// Klang-Presets: mitgelieferte, eigene, zuletzt geladenes, Eingaben zum Speichern und letzte Meldung.
    /// Presets der Röhre, der Platte und beider zusammen (Index `PresetKind::index`).
    banks: [PresetBank; 3],
    /// Zustand von Platte, Röhre, EQ und Loudness vor „Pure Direct“ (zum Zurückschalten).
    direct_saved: Option<[bool; 4]>,
    /// Läuft gerade das rosa Rauschen?
    noise_on: bool,
    /// Letzte bekannte Fenstergröße (innen) und Lage (außen) in Punkten, für die Einstellungsdatei.
    window: Option<([f32; 2], [f32; 2])>,
    /// Zuletzt gespielter Titel: in der Liste markiert, bei Play wird er gestartet; `scroll_to_last` rückt ihn einmal ins Bild.
    last_track: Option<usize>,
    scroll_to_last: bool,
    folder: Option<PathBuf>,
    /// Die drei Spalten über der Warteschlange.
    browser: Option<browse_ui::Browser>,
    library: browse_ui::LibraryState,
    server: browse_ui::ServerState,
    cd: browse_ui::CdState,
    source: browse_ui::SourceKind,
    tracks: Vec<Track>,
    current: Option<usize>,
    failed: HashSet<usize>,
    queue_state: player::queue_monitor::QueueState,
    /// Zählt jeden Titelstart, damit verspätete Meldungen des Decoders ignoriert werden.
    generation: u64,
    status: String,
    preamp: String,
    output: String,
    speaker: String,
    /// Bauteilstreuung 0 bis 1 und Startwert für die Zufallsreihe.
    tolerance: f64,
    /// Röhrenalter 0 (neu) bis 1 (verbraucht); wirkt über den Neuaufbau der Schaltung.
    age: f64,
    /// Störungen: Pegel in dBFS (Effektivwert); `OFF_DB` = aus.
    hum_db: f32,
    noise_db: f32,
    mains_hz: f32,
    seed: u64,
    /// Messfenster: Marken, Pegel und Klirr ändern sich einmal je Fenster.
    meter: WindowMeter,
    /// Länge des Messfensters in Sekunden.
    integration_s: f64,
    /// Pegel, für den die Oberwellen gerade berechnet sind (ganze dB).
    harmonics_level: Option<f64>,
    /// Zwischenspeicher der Oberwellenmessung: (Schlüssel, Oberwellen, Klirrfaktor).
    harmonics: Option<(String, [f64; 8], f64)>,
    /// Laufender ABX-Blindtest und Anzahl der Durchgänge für den nächsten.
    abx: Option<AbxRun>,
    abx_trials: usize,
    abx_scope: AbxScope,
    /// Rechtes Klang-Panel: sichtbar? Welcher Reiter?
    show_side: bool,
    route: Route,
    tab: Tab,
    /// Wellenform des laufenden Titels (Analyse im Hintergrund) und Ziehstelle der Positionsleiste.
    wave_for: Option<usize>,
    wave_job: Option<WaveJob>,
    waveform: Option<Waveform>,
    drag: Option<f64>,
    /// Kurz nach einem Sprung zeigt die Leiste die Zielstelle, bis der Decoder-Thread nachgezogen hat.
    seek_hold: Option<(f64, std::time::Instant)>,
    /// Höhe der Wellenform und der Grafiken in Punkt; einstellbar über die Griffe oberhalb.
    wave_h: f32,
    graph_h: f32,
    show_graphs: bool,
    /// Bibliothek und Server zeigen vorn eine Spalte „Genre“ (vier statt drei Spalten).
    genre_column: bool,
    /// Erscheinungsbild: hell, dunkel oder nach dem System.
    appearance: player::theme::Appearance,
    /// Lautstärke-Streifen: Werte (zum Engine-Stand abgeglichen) und geglätteter Ausgangspegel.
    fader: player::fader::State,
    out_meter: player::fader::Meter,
    /// Streifen neben der Warteschlange: Wiederholen, Zufall und geglättete Anzeigen des Limiters.
    repeat: player::strips::Repeat,
    shuffle: bool,
    limiter_gr: f32,
    /// Oberwellen für die Klirranzeige der Röhre: (Schlüssel, Oberwellen, Klirrfaktor).
    strip_harmonics: Option<(String, [f64; 8], f64)>,
    limiter_over_at: Option<std::time::Instant>,
    /// Wann „Referenz setzen“ zuletzt gedrückt wurde (die Taste blinkt grün auf).
    loud_flash_at: Option<std::time::Instant>,
    /// Welche Streifen bei der letzten Breite sichtbar waren (wird unten bei der Warteschlange neu berechnet).
    plan: player::strips::Plan,
    /// `plan` ist schon aus dem unteren Bereich berechnet (davor gilt die Fensterbreite als Schätzung).
    plan_set: bool,
    /// Standard-Ausgabegerät für die Anzeige unten, und wann es zuletzt abgefragt wurde.
    output_info: Option<player::output::Output>,
    output_checked: Option<std::time::Instant>,
    /// Alle Ausgabegeräte (Kennung, Name) für die Auswahl unten.
    outputs: Vec<(String, String)>,
    /// Gewünschtes Gerät (gespeichert); `None` folgt dem System. Fehlt es gerade, spielt das Standardgerät.
    output_choice: Option<String>,
    /// Das gewünschte Gerät ließ sich nicht öffnen: erst nach erneutem Anstecken wieder versuchen.
    output_failed: bool,
    rng: u64,
    /// Oberkante der Warteschlangen-Zeile (letztes Bild) und gewünschte Höhe nach Doppelklick auf den Trenner.
    queue_top: f32,
    queue_reset: Option<f32>,
    /// Letzte Messung der Prozess-CPU (Zeitpunkt, Rechenzeit) und der geglättete Wert in Prozent eines Kerns.
    /// Quelle und Qualität des laufenden Titels, gemerkt je Titel: (Pfad, Kurzangabe, ausführlich).
    track_info: Option<(std::path::PathBuf, Option<(String, String, Option<u8>)>)>,
    proc_cpu: (std::time::Instant, f64, Option<f32>),
    /// Mittlerer Takt des Programms in GHz: (Zyklen bei der letzten Messung, Rechenzeit dort, geglätteter Wert).
    proc_clock: (f64, f64, Option<f32>),
    /// Breitenanteile der Spalten (drei bzw. vier Spalten), per Ziehen einstellbar und gemerkt.
    col_weights3: [f32; 3],
    col_weights4: [f32; 4],
    show_help: bool,
    album: AlbumState,
    /// Kabel vom Album-Streifen zum Transport und die Rechtecke der beiden Streifen im laufenden Bild.
    cables: player::cables::Cables,
    album_rect: Option<egui::Rect>,
    transport_rect: Option<egui::Rect>,
    /// Bilder der Kopfzeile (Symbol, Flaggen).
    header_images: player::header::Images,
    /// Wünsche der Oberfläche, die am Bildende umgesetzt werden (Schaltung neu bauen).
    pending_circuit: bool,
    pending_preamp: bool,
    /// Nur beim Start: Klangwerte setzen, die Schaltung aber nicht bauen; das geschieht einmal danach in
    /// `apply_settings` (mit den gespeicherten Namen), sonst würde die Start-Schaltung umsonst gerechnet.
    defer_circuit: bool,
}

/// Strecke im Seitenfeld: Schallplatte (vorn im Signalweg) oder Röhre.
#[derive(Clone, Copy, PartialEq, Eq)]
enum Route {
    Phono,
    Tube,
    Eq,
    Loudness,
    /// Manuelle Raumkorrektur, am Ende der Kette.
    Room,
}

#[derive(Clone, Copy, PartialEq, Eq)]
enum Tab {
    Sound,
    Details,
    Test,
}

/// Cover und Angaben zum Album des laufenden Titels (Album-Streifen).
#[derive(Default)]
struct AlbumState {
    /// Woran das Album erkannt wird; ändert es sich, wird neu gesucht.
    key: Option<String>,
    job: Option<player::cover::Job>,
    cover: Option<egui::TextureHandle>,
    summary: player::cover::Summary,
    /// Die Suche lief schon mit einer lokalen Datei (sonst wird neu gesucht, sobald ein Titel vom Server geladen ist).
    had_file: bool,
}

/// Laufende Wellenform-Analyse eines Titels.
struct WaveJob {
    cancel: Arc<AtomicBool>,
    result: Arc<Mutex<Option<Result<Waveform, String>>>>,
}

impl WaveJob {
    fn start(path: PathBuf) -> Self {
        let cancel = Arc::new(AtomicBool::new(false));
        let result = Arc::new(Mutex::new(None));
        let (c, r) = (cancel.clone(), result.clone());
        std::thread::spawn(move || {
            let out = waveform::analyze(&path, &c);
            if !c.load(Ordering::Relaxed) {
                *r.lock().unwrap() = Some(out);
            }
        });
        Self { cancel, result }
    }
}

/// Schlüssel der Eigenschaftsschalter in der Einstellungsdatei.
/// Schlüssel der Phono-Eigenschaftsschalter in der Einstellungsdatei.
const PHONO_LEVEL_KEYS: [(&str, PhonoLevel); 7] = [
    ("phono_rumble_db", PhonoLevel::RumbleDb),
    ("phono_wow_pct", PhonoLevel::WowPercent),
    ("phono_crackle_rate", PhonoLevel::CracklePerSecond),
    ("phono_noise_db", PhonoLevel::NoiseDb),
    ("phono_warp_mm", PhonoLevel::WarpMm),
    ("phono_arm_mass", PhonoLevel::ArmMassG),
    ("phono_compliance", PhonoLevel::Compliance),
];

const PHONO_FEATURE_KEYS: [(&str, PhonoFeature); 19] = [
    ("phono_feat_sutband", PhonoFeature::TransformerResponse),
    ("phono_feat_sutcore", PhonoFeature::TransformerCore),
    ("phono_feat_incap", PhonoFeature::InputCapacitance),
    ("phono_feat_prenoise", PhonoFeature::PreampNoise),
    ("phono_feat_predist", PhonoFeature::PreampDistortion),
    ("phono_feat_arm", PhonoFeature::TonearmResonance),
    ("phono_feat_warp", PhonoFeature::Warp),
    ("phono_feat_rumble", PhonoFeature::Rumble),
    ("phono_feat_wow", PhonoFeature::WowFlutter),
    ("phono_feat_crackle", PhonoFeature::Crackle),
    ("phono_feat_noise", PhonoFeature::GrooveNoise),
    ("phono_feat_limiter", PhonoFeature::MasteringLimiter),
    ("phono_feat_bassmono", PhonoFeature::BassMono),
    ("phono_feat_vertical", PhonoFeature::VerticalLimit),
    ("phono_feat_crosstalk", PhonoFeature::Crosstalk),
    ("phono_feat_tracing", PhonoFeature::TracingDistortion),
    ("phono_feat_cartridge", PhonoFeature::CartridgeDistortion),
    ("phono_feat_resonance", PhonoFeature::CartridgeResonance),
    ("phono_feat_riaa", PhonoFeature::RiaaTolerance),
];

const FEATURE_KEYS: [(&str, Feature); 12] = [
    ("feat_cable", Feature::SpeakerCable),
    ("feat_heater", Feature::HeaterHum),
    ("feat_micro", Feature::Microphonics),
    ("feat_warm", Feature::WarmUp),
    ("feat_ripple", Feature::SupplyRipple),
    ("feat_feedback", Feature::Feedback),
    ("feat_phase", Feature::PhaseInverter),
    ("feat_input", Feature::InputNetwork),
    ("feat_cathode", Feature::CathodeCap),
    ("feat_sag", Feature::Sag),
    ("feat_core", Feature::CoreSaturation),
    ("feat_resonance", Feature::Resonance),
];

/// Zustand eines laufenden Blindtests.
/// Was der Hörvergleich ein- und ausschaltet.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
enum AbxScope {
    Phono,
    Tube,
    Both,
}

impl AbxScope {
    fn label(self) -> &'static str {
        match self {
            AbxScope::Phono => t("Platte", "Vinyl"),
            AbxScope::Tube => t("Röhre", "Tube"),
            AbxScope::Both => t("Platte und Röhre", "Vinyl and tube"),
        }
    }

    fn key(self) -> &'static str {
        match self {
            AbxScope::Phono => "phono",
            AbxScope::Tube => "tube",
            AbxScope::Both => "both",
        }
    }
}

/// Namen der Start-Presets („Willkommen!“) je Art.
const START_TUBE: &str = "Start-Preset Röhre (Willkommen!)";
/// So hieß das Start-Preset der Röhre bis 0.9.2; steht noch in Einstellungsdateien.
const START_TUBE_OLD: &str = "Start-Preset (Willkommen!)";
const START_PHONO: &str = "Start-Preset Vinyl (Willkommen!)";
const START_TOTAL: &str = "Start-Preset Gesamt (Willkommen!)";

struct AbxRun {
    session: Abx,
    listen: Listen,
    scope: AbxScope,
    /// Bypass-Einstellung (Platte, Röhre) vor dem Test, wird danach wiederhergestellt.
    restore: (bool, bool),
}

impl App {
    fn new(folder: Option<PathBuf>) -> Self {
        Self::with_circuit(folder, true)
    }

    /// `build_circuit` false: die Start-Schaltung wird nicht gebaut; der Aufrufer muss danach `apply_settings`
    /// (oder `apply_sound`) aufrufen, das sie einmal baut.
    fn with_circuit(folder: Option<PathBuf>, build_circuit: bool) -> Self {
        let mut status = String::new();
        let mut catalog = Catalog::builtin();
        // Eigene Röhren und Schaltungen: Ordner in der Umgebungsvariablen TUBE_PRESETS.
        if let Some(dir) = std::env::var_os("TUBE_PRESETS") {
            if let Err(e) = catalog.add_dir(std::path::Path::new(&dir)) {
                status = crate::tf!("Eigene Presets: {e}", "Own presets: {e}");
            }
        }
        let first = |slot| catalog.sections(slot).first().map(|s| s.name.clone()).unwrap_or_default();
        // Start-Preset: wenn vorhanden, diese Vorstufe, Endstufe und Box; sonst jeweils der erste Eintrag.
        let pick = |slot, wanted: &str| {
            if catalog.section(slot, wanted).is_some() { wanted.to_string() } else { first(slot) }
        };
        let (preamp, output, speaker) = (
            pick(Slot::Preamp, "ECC83, zwei Stufen"),
            pick(Slot::Output, "EL34 Gegentakt, Übertrager"),
            pick(Slot::Speaker, "Regalbox 8 Ω"),
        );
        let mut app = Self {
            engine: Engine::new(catalog),
            folder: None,
            browser: None,
            library: Default::default(),
            server: Default::default(),
            cd: Default::default(),
            source: Default::default(),
            tracks: Vec::new(),
            current: None,
            banks: PresetKind::ALL.map(|k| PresetBank { factory: presets::factory(k), user: presets::load_user(k), ..Default::default() }),
            direct_saved: None,
            noise_on: false,
            window: None,
            last_track: None,
            scroll_to_last: false,
            failed: HashSet::new(),
            queue_state: Default::default(),
            generation: 0,
            status,
            preamp,
            output,
            speaker,
            tolerance: 0.5,
            age: 0.0,
            hum_db: -80.0,
            noise_db: -80.0,
            mains_hz: 50.0,
            seed: 1,
            meter: WindowMeter::default(),
            integration_s: 0.5,
            harmonics_level: None,
            harmonics: None,
            abx: None,
            abx_trials: 12,
            abx_scope: AbxScope::Both,
            show_side: false,
            route: Route::Tube,
            tab: Tab::Sound,
            wave_for: None,
            wave_job: None,
            waveform: None,
            drag: None,
            seek_hold: None,
            wave_h: 64.0,
            graph_h: 150.0,
            show_graphs: false,
            genre_column: false,
            appearance: player::theme::Appearance::System,
            fader: Default::default(),
            out_meter: Default::default(),
            repeat: Default::default(),
            shuffle: false,
            limiter_gr: 0.0,
            strip_harmonics: None,
            limiter_over_at: None,
            loud_flash_at: None,
            plan: player::strips::Plan::FULL,
            plan_set: false,
            output_info: None,
            output_checked: None,
            outputs: Vec::new(),
            output_choice: None,
            output_failed: false,
            rng: abx_seed() | 1,
            queue_top: f32::NAN,
            queue_reset: None,
            track_info: None,
            proc_cpu: (std::time::Instant::now(), process_cpu_seconds().unwrap_or(0.0), None),
            proc_clock: (process_cycles().unwrap_or(0.0), process_cpu_seconds().unwrap_or(0.0), None),
            col_weights3: browse_ui::equal_weights(),
            col_weights4: browse_ui::equal_weights(),
            show_help: false,
            album: AlbumState::default(),
            cables: Default::default(),
            album_rect: None,
            transport_rect: None,
            header_images: Default::default(),
            pending_circuit: false,
            pending_preamp: false,
            defer_circuit: !build_circuit,
        };
        match &app.engine {
            Err(e) => app.status = e.clone(),
            Ok(engine) => {
                // Startwerte der Feinheiten übernehmen: Bauteilstreuung 50 %, Brummen und Rauschen -80 dBFS.
                engine.set_interference(app.hum_db, app.noise_db, app.mains_hz);
                // Vorstufe auf ihrem Standardpegel, Lautsprecher-Mix 80 %, Dynamik an (Modellstandard).
                let default = engine.catalog().section(Slot::Preamp, &app.preamp).map_or(0.0, |p| p.default_drive_db);
                engine.set_tube_drive_db(default as f32);
                engine.set_speaker_mix(0.8);
                app.pending_circuit = true;
                // Beim ersten Start sind Vinyl Stage und Tube Stage an, und alle drei Presets stehen auf „Willkommen!“
                engine.set_phono_bypass(false);
                engine.set_tube_bypass(false);
            }
        }
        if app.engine.is_ok() {
            for (kind, name) in [(PresetKind::Tube, START_TUBE), (PresetKind::Phono, START_PHONO)] {
                app.load_preset(kind, name);
            }
            app.banks[PresetKind::Total.index()].current = Some(START_TOTAL.to_string());
            for bank in &mut app.banks {
                bank.note.clear();
            }
        }
        app.defer_circuit = false;
        if let Some(folder) = folder {
            app.load_folder(folder);
        }
        app
    }

    fn load_folder(&mut self, folder: PathBuf) {
        if let Ok(engine) = &self.engine {
            engine.stop();
        }
        self.current = None;
        self.noise_on = false;
        self.last_track = None;
        self.failed.clear();
        match scan_folder(&folder) {
            Ok(tracks) => {
                // Keine Meldung, wenn hier nichts liegt: die Titel stehen oft in Unterordnern, die Spalten zeigen sie
                self.status.clear();
                self.tracks = tracks;
            }
            Err(e) => {
                self.tracks.clear();
                self.status = tf!("Ordner nicht lesbar: {e}", "Folder cannot be read: {e}");
            }
        }
        self.source = browse_ui::SourceKind::Files;
        self.browser = Some(browse_ui::Browser::files(folder.clone()));
        self.folder = Some(folder);
    }

    /// Markiert den zuletzt gespielten Titel (ohne ihn zu starten), wenn er in der geladenen Liste steht.
    fn restore_last_track(&mut self, path: Option<&str>) {
        let Some(path) = path.map(Path::new) else { return };
        self.last_track = self.tracks.iter().position(|t| t.path == path);
        self.scroll_to_last = self.last_track.is_some();
    }

    /// Nächster abspielbarer Titel nach `from` (defekte werden übersprungen). Mit Zufall ein beliebiger anderer
    /// Titel; mit „Alle wiederholen“ geht es am Ende der Liste von vorn los.
    fn next_playable(&mut self, from: usize) -> Option<usize> {
        let playable: Vec<usize> = (0..self.tracks.len()).filter(|i| !self.failed.contains(i)).collect();
        pick_next(&playable, from, self.shuffle, self.repeat == player::strips::Repeat::All, &mut self.rng)
    }

    fn prev_playable(&self, from: usize) -> Option<usize> {
        (0..from).rev().find(|i| !self.failed.contains(i))
    }

    fn start_track(&mut self, index: usize) {
        let Ok(engine) = &self.engine else { return };
        self.generation += 1;
        self.noise_on = false;
        self.current = Some(index);
        self.last_track = Some(index);
        engine.set_paused(false);
        self.dispatch(index, false);
    }

    fn play_pause(&mut self) {
        match (&self.engine, self.current) {
            (Ok(engine), Some(_)) => engine.set_paused(!engine.is_paused()),
            (Ok(_), None) => {
                if self.tracks.is_empty() {
                    self.tracks = self.shown_tracks();
                    // Ohne gemerkte Warteschlange (Server): ab dem zuletzt gespielten Titel, den die Spalten markieren
                    if self.last_track.is_none() {
                        self.last_track = self.mark_position();
                    }
                }
                let resume = self.last_track.filter(|i| *i < self.tracks.len() && !self.failed.contains(i));
                if let Some(first) = resume.or_else(|| (0..self.tracks.len()).find(|i| !self.failed.contains(i))) {
                    self.start_track(first);
                }
            }
            _ => {}
        }
    }

    fn next(&mut self) {
        if let Some(i) = self.current.and_then(|c| self.next_playable(c)) {
            self.start_track(i);
        }
    }

    fn prev(&mut self) {
        if let Some(i) = self.current.and_then(|c| self.prev_playable(c)) {
            self.start_track(i);
        }
    }

    /// Titel zu Ende oder defekt: nahtlos den nächsten anhängen.
    fn advance_after(&mut self, finished: usize) {
        if self.engine.is_err() {
            return;
        }
        let next = if self.repeat == player::strips::Repeat::One && !self.failed.contains(&finished) { Some(finished) } else { self.next_playable(finished) };
        match next {
            Some(i) => {
                self.generation += 1;
                self.current = Some(i);
                self.last_track = Some(i);
                self.dispatch(i, true);
            }
            None => {
                self.current = None;
                self.status = t("Ende der Titelliste", "End of the track list").into();
            }
        }
    }

    /// Fenster des Blindtests; stellt den Bypass nach der gewählten Variante ein.
    fn abx_window(&mut self, ctx: &egui::Context) {
        let (Ok(engine), Some(run)) = (&self.engine, self.abx.as_mut()) else { return };
        let mut close = false;
        let mut open = true;
        egui::Window::new(t("Hörvergleich (ABX)", "Listening comparison (ABX)")).open(&mut open).collapsible(false).resizable(false).show(ctx, |ui| {
            if run.session.finished() {
                let (k, n, p) = (run.session.correct(), run.session.done(), run.session.p_value());
                ui.heading(tf!("{k} von {n} richtig", "{k} of {n} correct"));
                ui.label(tf!("Wahrscheinlichkeit, so viele Treffer durch Raten zu erreichen: {:.1} %", "Probability of getting this many hits by guessing: {:.1} %", p * 100.0));
                ui.label(abx::verdict(p));
                ui.weak(run.session.history().iter().map(|&h| if h { "✓" } else { "✗" }).collect::<Vec<_>>().join(" "));
                if ui.button(t("Schließen", "Close")).clicked() {
                    close = true;
                }
                // Nach dem Test wieder offen hören: ohne Verstellung der Zuordnung.
                return;
            }
            ui.label(tf!("Durchgang {} von {}", "Round {} of {}", run.session.done() + 1, run.session.trials()));
            ui.label(tf!("A ist ohne, B mit {}. X ist eines von beiden. Wechsle beliebig und rate dann, was X ist.", "A is without, B with {}. X is one of the two. Switch freely and then guess what X is.", run.scope.label()));
            ui.horizontal(|ui| {
                for (label, l) in [("A", Listen::A), ("B", Listen::B), ("X", Listen::X)] {
                    if ui.add_sized([60.0, 30.0], egui::Button::new(label).selected(run.listen == l)).clicked() {
                        run.listen = l;
                    }
                }
            });
            ui.horizontal(|ui| {
                if ui.button(t("X ist A", "X is A")).clicked() {
                    run.session.answer(Is::A);
                }
                if ui.button(t("X ist B", "X is B")).clicked() {
                    run.session.answer(Is::B);
                }
            });
            ui.weak(t("Das Ergebnis siehst du erst am Ende. Tipp: Gleiche Lautstärke, kurze Abschnitte wiederholen.", "You only see the result at the end. Tip: equal loudness, repeat short passages."));
            if ui.button(t("Abbrechen", "Cancel")).clicked() {
                close = true;
            }
        });
        if !run.session.finished() {
            // Nur die gewählten Strecken wechseln; die andere bleibt, wie sie war.
            abx_apply(engine, run.scope, !run.session.plays_b(run.listen));
        }
        if close || !open {
            engine.set_phono_bypass(run.restore.0);
            engine.set_tube_bypass(run.restore.1);
            self.abx = None;
        }
    }

    fn handle_events(&mut self) {
        let events: Vec<Event> = match &self.engine {
            Ok(engine) => engine.events().collect(),
            Err(_) => return,
        };
        for event in events {
            let Some(current) = self.current else { continue };
            match event {
                Event::Finished { generation } if generation == self.generation => {
                    self.advance_after(current);
                }
                Event::Failed { generation, message } if generation == self.generation => {
                    self.failed.insert(current);
                    self.status = format!("{}: {message}", self.tracks[current].file_name);
                    self.advance_after(current);
                }
                _ => {}
            }
        }
    }
}


/// Erklärtexte sichtbar? Der Knopf „?“ oben schaltet sie samt den Hinweisen beim Überfahren ab.
static HELP: AtomicBool = AtomicBool::new(true);

/// Kleiner, abgeschwächter Erklärtext (bricht um).
fn hint(ui: &mut egui::Ui, text: &str) {
    if !HELP.load(Ordering::Relaxed) {
        return;
    }
    ui.add(egui::Label::new(egui::RichText::new(text).weak().small()).wrap());
}

/// Regler über die ganze Breite des Panels, Wert rechts daneben.
fn wide_slider<'a>(ui: &mut egui::Ui, slider: egui::Slider<'a>) -> egui::Response {
    slider_with_room(ui, slider, 80.0)
}

/// Wie `wide_slider`, mit eigenem Platz für den Wert. Reicht der nicht (lange Einheit), wächst das Panel mit jedem Bild.
fn slider_with_room<'a>(ui: &mut egui::Ui, slider: egui::Slider<'a>, room: f32) -> egui::Response {
    ui.scope(|ui| {
        ui.spacing_mut().slider_width = (ui.available_width() - room).max(80.0);
        ui.add(slider)
    })
    .inner
}

/// Griff zum Höhe-Einstellen: nach oben ziehen macht den Bereich darunter höher.
fn grip(ui: &mut egui::Ui, value: &mut f32, min: f32, max: f32) {
    let (rect, response) = ui.allocate_exact_size(egui::vec2(ui.available_width(), 10.0), egui::Sense::drag());
    let active = response.hovered() || response.dragged();
    if active {
        ui.ctx().set_cursor_icon(egui::CursorIcon::ResizeVertical);
    }
    if response.dragged() {
        *value = (*value - response.drag_delta().y).clamp(min, max);
    }
    let color = if active { ui.visuals().strong_text_color() } else { ui.visuals().weak_text_color() };
    let bar = egui::Rect::from_center_size(rect.center(), egui::vec2(48.0, 3.0));
    ui.painter().rect_filled(bar, 1.5, color);
    response.on_hover_text(t("Ziehen, um die Höhe zu ändern", "Drag to change the height"));
}

/// Diagramm links, erklärender Text rechts daneben (am Rand abgeschnitten, wenn die Zeile zu niedrig ist).
fn beside(ui: &mut egui::Ui, height: f32, text: &str, plot: impl FnOnce(&mut egui::Ui, egui::Vec2)) {
    let total = ui.available_width();
    if !HELP.load(Ordering::Relaxed) {
        ui.vertical(|ui| plot(ui, egui::vec2(total, height)));
        return;
    }
    let text_w = (total * 0.36).clamp(70.0, 220.0);
    let plot_w = (total - text_w - 8.0).max(60.0);
    ui.horizontal_top(|ui| {
        ui.vertical(|ui| plot(ui, egui::vec2(plot_w, height)));
        // Text bündig am unteren Rand des Diagramms.
        ui.allocate_ui_with_layout(egui::vec2(text_w, height + 22.0), egui::Layout::bottom_up(egui::Align::Min), |ui| {
            ui.set_clip_rect(ui.max_rect());
            hint(ui, text);
        });
    });
}

impl App {
    /// Datei, Ordner oder Playlist öffnen. Eine Datei kommt allein in die Warteschlange, ein Ordner in die Spalten.
    fn open_path(&mut self, path: &Path) {
        if browse::is_playlist(path) {
            self.open_playlist(path);
        } else if path.is_dir() {
            self.load_folder(path.to_path_buf());
        } else if is_audio_file(path) {
            self.open_file(path);
        } else {
            self.status = tf!("{}: Format wird nicht unterstützt", "{}: format not supported", path.display());
        }
    }

    /// Länge des laufenden Titels: aus der Analyse, sonst aus dem Dateikopf.
    fn duration(&self) -> f64 {
        self.waveform
            .as_ref()
            .map(|w| w.duration_s)
            .or_else(|| self.current.and_then(|i| self.tracks[i].duration_s))
            .unwrap_or(0.0)
    }

    fn position(&self) -> f64 {
        if let Some((target, at)) = self.seek_hold {
            if at.elapsed() < Duration::from_millis(200) {
                return target;
            }
        }
        match (&self.engine, self.current) {
            (Ok(e), Some(_)) => e.position_s().min(self.duration().max(0.0)),
            _ => 0.0,
        }
    }

    /// Springt im laufenden Titel an eine Stelle; Pause bleibt erhalten.
    fn seek_to(&mut self, secs: f64) {
        let (Ok(engine), Some(i)) = (&self.engine, self.current) else { return };
        let duration = self.duration();
        if duration > 0.0 && secs >= duration - 0.2 {
            self.next();
            return;
        }
        // Ein Titel vom Server, der noch lädt, lässt sich noch nicht anspringen
        let Some(path) = self.local_path(i) else { return };
        self.generation += 1;
        self.seek_hold = Some((secs.max(0.0), std::time::Instant::now()));
        engine.play_from(path, self.generation, secs.max(0.0));
    }

    /// Hält Cover und Angaben des Album-Streifens zum laufenden Titel aktuell.
    fn update_album(&mut self, ctx: &egui::Context) {
        let Some((index, track)) = self.current.and_then(|i| self.tracks.get(i).map(|t| (i, t.clone()))) else {
            if self.album.key.is_some() {
                self.album = AlbumState::default();
            }
            return;
        };
        let local = self.local_path(index);
        let place = match &track.remote {
            None => track.path.parent().map(|p| p.display().to_string()).unwrap_or_default(),
            Some(r) if track.album.is_none() => format!("server/{}", r.id),
            Some(_) => "server".to_string(),
        };
        let key = format!("{place}|{}|{}", track.album.as_deref().unwrap_or("").to_lowercase(), track.artist.as_deref().unwrap_or("").to_lowercase());
        let source = |local: Option<PathBuf>| player::cover::Source {
            file: local,
            server: match (&track.remote, &self.server.client) {
                (Some(r), Some(client)) if !r.id.starts_with("cd:") => Some((client.clone(), r.id.clone())),
                _ => None,
            },
        };
        if self.album.key.as_deref() != Some(key.as_str()) {
            let entry = self.library.index.entries.iter().find(|e| e.track.path == track.path);
            let album_artist = entry.and_then(|e| e.album_artist.as_deref());
            let mut known: Vec<(&Track, String)> = self.library.index.entries.iter().map(|e| (&e.track, player::cover::group_of(&e.track, e.album_artist.as_deref()))).collect();
            known.extend(self.tracks.iter().map(|t| (t, player::cover::group_of(t, None))));
            let summary = player::cover::summarize(&track, album_artist, &known);
            self.album = AlbumState {
                key: Some(key),
                job: Some(player::cover::Job::start(source(local.clone()))),
                cover: None,
                summary,
                had_file: local.is_some(),
            };
        } else if self.album.job.is_none() && self.album.cover.is_none() && !self.album.had_file && local.is_some() {
            // Ein Titel vom Server ist inzwischen geladen: die Datei kann ein eingebettetes Cover haben
            self.album.had_file = true;
            self.album.job = Some(player::cover::Job::start(source(local)));
        }
        if let Some(done) = self.album.job.as_ref().and_then(|j| j.take()) {
            self.album.job = None;
            self.album.cover = done.map(|img| ctx.load_texture("album_cover", img, egui::TextureOptions::LINEAR));
        }
    }

    /// Hält die Wellenform zum laufenden Titel aktuell und holt fertige Ergebnisse ab.
    fn update_waveform(&mut self) {
        if self.current != self.wave_for {
            // Ein Titel vom Server hat erst eine Datei, wenn er geladen ist: bis dahin jedes Bild neu versuchen
            let path = self.current.and_then(|i| self.local_path(i));
            if self.current.is_none() || path.is_some() {
                if let Some(job) = self.wave_job.take() {
                    job.cancel.store(true, Ordering::Relaxed);
                }
                self.waveform = None;
                self.drag = None;
                self.wave_for = self.current;
                self.wave_job = path.map(WaveJob::start);
            }
        }
        let finished = self.wave_job.as_ref().and_then(|j| j.result.lock().unwrap().take());
        match finished {
            Some(Ok(w)) => {
                self.waveform = Some(w);
                self.wave_job = None;
            }
            Some(Err(_)) => self.wave_job = None, // die Leiste arbeitet auch ohne Wellenform
            None => {}
        }
    }

    /// Übernimmt gespeicherte Einstellungen über die Startwerte; fehlende oder ungültige Werte bleiben beim Startwert.
    fn apply_settings(&mut self, v: &Values) {
        if let Some(a) = v.text("theme").and_then(player::theme::Appearance::from_key) { self.appearance = a; }
        let Ok(engine) = &self.engine else { return };
        engine.set_room(room_ui::read(v, engine.room()));
        if let Some(x) = v.num("eco") { engine.set_eco(x as u32); }
        if let Some(x) = v.num("oversampling") { engine.set_oversampling(x as usize); }
        if let Some(x) = v.num("mains_hz") { self.mains_hz = (x as f32).clamp(40.0, 70.0); }
        if let Some(x) = v.num("integration_s") { self.integration_s = x.clamp(0.05, 10.0); }
        if let Some(x) = v.num("abx_trials") { self.abx_trials = (x as usize).clamp(4, 100); }
        match v.text("abx_scope") {
            Some("phono") => self.abx_scope = AbxScope::Phono,
            Some("tube") => self.abx_scope = AbxScope::Tube,
            Some("both") => self.abx_scope = AbxScope::Both,
            _ => {}
        }
        if let Some(x) = v.flag("show_side") { self.show_side = x; }
        if let Some(x) = v.flag("show_graphs") { self.show_graphs = x; }
        if let Some(x) = v.flag("genre_column") { self.genre_column = x; }
        let weights = |key: &str, out: &mut [f32]| {
            let got: Vec<f32> = v.text(key).unwrap_or("").split(',').filter_map(|s| s.trim().parse().ok()).collect();
            if got.len() == out.len() && got.iter().all(|w| w.is_finite() && *w > 0.0) {
                out.copy_from_slice(&got);
            }
        };
        weights("col_w3", &mut self.col_weights3);
        weights("col_w4", &mut self.col_weights4);
        if let Some(x) = v.flag("show_help") { self.show_help = x; }
        if let Some(x) = v.num("wave_h") { self.wave_h = (x as f32).clamp(24.0, 400.0); }
        if let Some(x) = v.num("graph_h") { self.graph_h = (x as f32).clamp(60.0, 600.0); }
        match v.text("route") {
            Some("phono") => self.route = Route::Phono,
            Some("tube") => self.route = Route::Tube,
            Some("eq") => self.route = Route::Eq,
            Some("loudness") => self.route = Route::Loudness,
            Some("room") => self.route = Route::Room,
            _ => {}
        }
        match v.text("tab") {
            Some("sound") => self.tab = Tab::Sound,
            Some("details") => self.tab = Tab::Details,
            Some("test") => self.tab = Tab::Test,
            _ => {}
        }
        for (kind, key) in [(PresetKind::Tube, "preset"), (PresetKind::Phono, "preset_phono"), (PresetKind::Total, "preset_total")] {
            // Fehlt der Schlüssel (erster Start, alte Datei), bleibt das Start-Preset stehen
            if let Some(name) = v.text(key) {
                let name = if name == START_TUBE_OLD { START_TUBE } else { name };
                self.banks[kind.index()].current = Some(name.to_string()).filter(|n| !n.is_empty());
            }
        }
        self.apply_sound(v);
        self.apply_strips(v);
    }

    /// Setzt alles, was den Klang bestimmt (Bausteine, Pegel, Schalter, Streuung, Störungen): beim Start aus den
    /// Einstellungen und beim Laden eines Klang-Presets. Fehlende oder ungültige Werte bleiben unverändert.
    fn apply_sound(&mut self, v: &Values) {
        self.apply_tube_sound(v);
        self.apply_phono_sound(v);
    }

    /// Der Röhrenteil von [`Self::apply_sound`].
    fn apply_tube_sound(&mut self, v: &Values) {
        let Ok(engine) = &self.engine else { return };
        let known = |slot, name: Option<&str>| name.filter(|n| engine.catalog().section(slot, n).is_some()).map(str::to_string);
        if let Some(n) = known(Slot::Preamp, v.text("preamp")) { self.preamp = n; }
        if let Some(n) = known(Slot::Output, v.text("output")) { self.output = n; }
        if let Some(n) = known(Slot::Speaker, v.text("speaker")) { self.speaker = n; }
        if let Some(x) = v.num("tolerance") { self.tolerance = x.clamp(0.0, 1.0); }
        if let Some(x) = v.num("age") { self.age = x.clamp(0.0, 1.0); }
        if let Some(x) = v.num("micro") { engine.set_microphonics((x as f32).clamp(0.0, 1.0)); }
        if let Some(x) = v.num("presence") { engine.set_presence(x as f32); }
        if let Some(name) = v.text("cable") {
            if let Some(i) = tube_dsp::speaker::CABLES.iter().position(|(n, _)| *n == name) {
                engine.set_cable(i);
            }
        }
        // Die Zufallsreihe als ganze Zahl lesen: über eine Gleitkommazahl ginge die Genauigkeit verloren.
        if let Some(x) = v.text("seed").and_then(|t| t.parse::<u64>().ok()) { self.seed = x; }
        if let Some(x) = v.num("hum_db") { self.hum_db = (x as f32).clamp(player::engine::OFF_DB, -40.0); }
        if let Some(x) = v.num("noise_db") { self.noise_db = (x as f32).clamp(player::engine::OFF_DB, -40.0); }
        engine.set_interference(self.hum_db, self.noise_db, self.mains_hz);
        // Schaltung mit den geladenen Namen neu bauen; Pegel danach, weil sie auf die Vorstufe bezogen sind.
        if !self.defer_circuit {
            let tolerance = Tolerance::new(self.tolerance, self.seed).with_age(self.age);
            self.status = match engine.set_circuit(&self.preamp, &self.output, &self.speaker, tolerance) {
                Ok(()) => String::new(),
                Err(e) => e,
            };
            self.pending_circuit = false;
            self.pending_preamp = false;
        }
        let default = engine.catalog().section(Slot::Preamp, &self.preamp).map_or(0.0, |p| p.default_drive_db) as f32;
        if let Some(x) = v.num("drive_rel_db") { engine.set_tube_drive_db(default + (x as f32).clamp(-30.0, 30.0)); }
        if let Some(x) = v.num("stage_db") { engine.set_tube_stage_db((x as f32).clamp(-30.0, 30.0)); }
        if let Some(x) = v.num("speaker_mix") { engine.set_speaker_mix((x as f32).clamp(0.0, 1.0)); }
        if let Some(x) = v.flag("dynamics") { engine.set_tube_dynamics(x); } // ältere Dateien
        for (key, f) in FEATURE_KEYS {
            if let Some(x) = v.flag(key) { engine.set_feature(f, x); }
        }
        if let Some(x) = v.flag("shared_supply") { engine.set_shared_supply(x); }
        if let Some(x) = v.num("feedback_db") { engine.set_feedback_db((x >= 0.0).then(|| x as f32)); }
        if let Some(x) = v.num("source_ohm") { engine.set_source_ohm((x as f32).clamp(100.0, 1.0e6)); }
    }

    /// Der Phonoteil von [`Self::apply_sound`].
    fn apply_phono_sound(&mut self, v: &Values) {
        let Ok(engine) = &self.engine else { return };
        // Phonostrecke: erst der Tonabnehmer (setzt seine Last), dann gespeicherte Last und Schalter.
        if let Some(i) = v.text("phono_cart").and_then(|n| phono_dsp::cartridges().iter().position(|c| c.name == n)) {
            engine.set_phono_cartridge(i);
        }
        if let Some(i) = v.text("phono_stylus").and_then(|n| phono_dsp::styli().iter().position(|c| c.name == n)) {
            engine.set_phono_stylus(i);
        }
        if let Some(x) = v.text("phono_preamp").and_then(PhonoPreamp::from_key) { engine.set_phono_preamp(x); }
        if let Some(x) = v.text("phono_sut").and_then(StepUp::from_key) { engine.set_phono_step_up(x); }
        if let Some(x) = v.num("phono_pos") { engine.set_phono_position(x as f32); }
        if let Some(x) = v.num("phono_limiter") { engine.set_phono_limiter(x as f32); }
        if let Some(x) = v.num("phono_bassmono") { engine.set_phono_bass_mono(x as f32); }
        let (mut ohm, mut pf) = engine.phono_load();
        if let Some(x) = v.num("phono_load_ohm") { ohm = x as f32; }
        if let Some(x) = v.num("phono_load_pf") { pf = x as f32; }
        engine.set_phono_load(ohm, pf);
        for (key, f) in PHONO_FEATURE_KEYS {
            if let Some(x) = v.flag(key) { engine.set_phono_feature(f, x); }
        }
        for (key, l) in PHONO_LEVEL_KEYS {
            if let Some(x) = v.num(key) { engine.set_phono_level(l, x as f32); }
        }
        engine.set_phono_tolerance(self.tolerance, self.seed);
    }

    /// Die Stellungen der Streifen: Schalter (Platte, Röhre, EQ, Loudness, Limiter), Regler (EQ, Loudness, Limiter,
    /// Ausgangsreserve) und der Lautstärke-Streifen (Fader, Balance, Stumm). Für das Gesamt-Preset und die Einstellungsdatei.
    fn strip_pairs(&self, engine: &Engine) -> Vec<(&'static str, String)> {
        // Während eines ABX-Tests stehen die Schalter anders: gespeichert wird der Stand davor
        let (phono_bypass, bypass) = self.abx.as_ref().map_or_else(|| (engine.phono_bypass(), engine.tube_bypass()), |a| a.restore);
        let eq = engine.eq().settings;
        let loud = engine.loudness();
        vec![
            ("tube_on", (!bypass).to_string()),
            ("phono_on", (!phono_bypass).to_string()),
            ("eq_on", eq.on.to_string()),
            ("eq_bass", eq.bass_db.to_string()),
            ("eq_treble", eq.treble_db.to_string()),
            ("eq_bass_hz", eq.bass_hz.to_string()),
            ("eq_treble_hz", eq.treble_hz.to_string()),
            ("eq_air", eq.air_db.to_string()),
            ("eq_air_hz", eq.air_hz.to_string()),
            ("loudness_on", engine.loudness_on().to_string()),
            ("loudness_strength", loud.strength.to_string()),
            ("loudness_cap", loud.cap_db.to_string()),
            ("loudness_ref", loud.ref_db.to_string()),
            ("loudness_offset", loud.offset_db.to_string()),
            ("loudness_smooth", loud.smooth_s.to_string()),
            ("out_limiter", engine.out_limiter().to_string()),
            ("limiter_ceiling", engine.limiter_ceiling().to_string()),
            ("limiter_release", engine.limiter_release().to_string()),
            ("out_trim_db", engine.out_trim_db().to_string()),
            ("volume_db", engine.volume_db().to_string()),
            ("balance", engine.balance().to_string()),
            ("muted", engine.muted().to_string()),
        ]
    }

    /// Setzt die Stellungen der Streifen (siehe [`Self::strip_pairs`]); fehlende Werte bleiben unverändert.
    fn apply_strips(&self, v: &Values) {
        let Ok(engine) = &self.engine else { return };
        if let Some(x) = v.flag("tube_on") { engine.set_tube_bypass(!x); }
        if let Some(x) = v.flag("phono_on") { engine.set_phono_bypass(!x); }
        if let Some(x) = v.flag("eq_on") { engine.set_eq_on(x); }
        if let Some(x) = v.num("eq_bass") { engine.set_eq_bass(x as f32); }
        if let Some(x) = v.num("eq_treble") { engine.set_eq_treble(x as f32); }
        if let Some(x) = v.num("eq_bass_hz") { engine.set_eq_bass_hz(x as f32); }
        if let Some(x) = v.num("eq_treble_hz") { engine.set_eq_treble_hz(x as f32); }
        if let Some(x) = v.num("eq_air") { engine.set_eq_air(x as f32); }
        if let Some(x) = v.num("eq_air_hz") { engine.set_eq_air_hz(x as f32); }
        if let Some(x) = v.flag("loudness_on") { engine.set_loudness_on(x); }
        if let Some(x) = v.num("loudness_strength") { engine.set_loudness_strength(x as f32); }
        if let Some(x) = v.num("loudness_cap") { engine.set_loudness_cap(x as f32); }
        if let Some(x) = v.num("loudness_ref") { engine.set_loudness_ref(x as f32); }
        if let Some(x) = v.num("loudness_offset") { engine.set_loudness_offset(x as f32); }
        if let Some(x) = v.num("loudness_smooth") { engine.set_loudness_smooth(x as f32); }
        if let Some(x) = v.flag("out_limiter") { engine.set_out_limiter(x); }
        if let Some(x) = v.num("limiter_ceiling") { engine.set_limiter_ceiling(x as f32); }
        if let Some(x) = v.num("limiter_release") { engine.set_limiter_release(x as f32); }
        if let Some(x) = v.num("out_trim_db") { engine.set_out_trim_db(x as f32); }
        if let Some(x) = v.num("volume_db") { engine.set_volume_db(x as f32); }
        if let Some(x) = v.num("balance") { engine.set_balance(x as f32); }
        if let Some(x) = v.flag("muted") { engine.set_muted(x); }
    }

    /// Alle Werte, die den Klang bestimmen (für Klang-Presets und die Einstellungsdatei).
    fn sound_pairs(&self, engine: &Engine) -> Vec<(&'static str, String)> {
        let default = engine.catalog().section(Slot::Preamp, &self.preamp).map_or(0.0, |p| p.default_drive_db) as f32;
        vec![
            ("preamp", self.preamp.clone()),
            ("output", self.output.clone()),
            ("speaker", self.speaker.clone()),
            ("cable", tube_dsp::speaker::CABLES[engine.cable()].0.to_string()),
            ("tolerance", self.tolerance.to_string()),
            ("age", self.age.to_string()),
            ("seed", self.seed.to_string()),
            ("drive_rel_db", (engine.tube_drive_db() - default).to_string()),
            ("stage_db", engine.tube_stage_db().to_string()),
            ("speaker_mix", engine.speaker_mix().to_string()),
            ("source_ohm", engine.source_ohm().to_string()),
            ("feedback_db", if engine.feedback_is_preset() { "-1".to_string() } else { engine.feedback_db().to_string() }),
            ("shared_supply", engine.shared_supply().to_string()),
            ("micro", engine.microphonics().to_string()),
            ("presence", engine.presence().to_string()),
            ("hum_db", self.hum_db.to_string()),
            ("noise_db", self.noise_db.to_string()),
            ("feat_input", engine.feature(Feature::InputNetwork).to_string()),
            ("feat_cathode", engine.feature(Feature::CathodeCap).to_string()),
            ("feat_phase", engine.feature(Feature::PhaseInverter).to_string()),
            ("feat_feedback", engine.feature(Feature::Feedback).to_string()),
            ("feat_ripple", engine.feature(Feature::SupplyRipple).to_string()),
            ("feat_heater", engine.feature(Feature::HeaterHum).to_string()),
            ("feat_micro", engine.feature(Feature::Microphonics).to_string()),
            ("feat_warm", engine.feature(Feature::WarmUp).to_string()),
            ("feat_sag", engine.feature(Feature::Sag).to_string()),
            ("feat_core", engine.feature(Feature::CoreSaturation).to_string()),
            ("feat_resonance", engine.feature(Feature::Resonance).to_string()),
            ("feat_cable", engine.feature(Feature::SpeakerCable).to_string()),
            ("phono_cart", engine.phono_cartridge().name.clone()),
            ("phono_load_ohm", engine.phono_load().0.to_string()),
            ("phono_load_pf", engine.phono_load().1.to_string()),
            ("phono_stylus", engine.phono_stylus().name.clone()),
            ("phono_pos", engine.phono_position().to_string()),
            ("phono_preamp", engine.phono_preamp().key().to_string()),
            ("phono_sut", engine.phono_step_up().key().to_string()),
            ("phono_feat_sutband", engine.phono_feature(PhonoFeature::TransformerResponse).to_string()),
            ("phono_feat_sutcore", engine.phono_feature(PhonoFeature::TransformerCore).to_string()),
            ("phono_feat_incap", engine.phono_feature(PhonoFeature::InputCapacitance).to_string()),
            ("phono_feat_prenoise", engine.phono_feature(PhonoFeature::PreampNoise).to_string()),
            ("phono_feat_predist", engine.phono_feature(PhonoFeature::PreampDistortion).to_string()),
            ("phono_limiter", engine.phono_limiter().to_string()),
            ("phono_bassmono", engine.phono_bass_mono().to_string()),
            ("phono_feat_limiter", engine.phono_feature(PhonoFeature::MasteringLimiter).to_string()),
            ("phono_feat_bassmono", engine.phono_feature(PhonoFeature::BassMono).to_string()),
            ("phono_feat_vertical", engine.phono_feature(PhonoFeature::VerticalLimit).to_string()),
            ("phono_feat_crosstalk", engine.phono_feature(PhonoFeature::Crosstalk).to_string()),
            ("phono_feat_tracing", engine.phono_feature(PhonoFeature::TracingDistortion).to_string()),
            ("phono_feat_cartridge", engine.phono_feature(PhonoFeature::CartridgeDistortion).to_string()),
            ("phono_feat_resonance", engine.phono_feature(PhonoFeature::CartridgeResonance).to_string()),
            ("phono_feat_arm", engine.phono_feature(PhonoFeature::TonearmResonance).to_string()),
            ("phono_arm_mass", engine.phono_level(PhonoLevel::ArmMassG).to_string()),
            ("phono_compliance", engine.phono_level(PhonoLevel::Compliance).to_string()),
            ("phono_feat_riaa", engine.phono_feature(PhonoFeature::RiaaTolerance).to_string()),
            ("phono_feat_warp", engine.phono_feature(PhonoFeature::Warp).to_string()),
            ("phono_warp_mm", engine.phono_level(PhonoLevel::WarpMm).to_string()),
            ("phono_feat_rumble", engine.phono_feature(PhonoFeature::Rumble).to_string()),
            ("phono_feat_wow", engine.phono_feature(PhonoFeature::WowFlutter).to_string()),
            ("phono_feat_crackle", engine.phono_feature(PhonoFeature::Crackle).to_string()),
            ("phono_feat_noise", engine.phono_feature(PhonoFeature::GrooveNoise).to_string()),
            ("phono_rumble_db", engine.phono_level(PhonoLevel::RumbleDb).to_string()),
            ("phono_wow_pct", engine.phono_level(PhonoLevel::WowPercent).to_string()),
            ("phono_crackle_rate", engine.phono_level(PhonoLevel::CracklePerSecond).to_string()),
            ("phono_noise_db", engine.phono_level(PhonoLevel::NoiseDb).to_string()),
        ]
    }

    /// Die Werte einer Preset-Art (Röhre, Platte oder beide).
    fn kind_pairs(&self, kind: PresetKind, engine: &Engine) -> Vec<(&'static str, String)> {
        let mut pairs = self.sound_pairs(engine);
        if matches!(kind, PresetKind::Total) {
            pairs.extend(self.strip_pairs(engine));
        }
        pairs.into_iter().filter(|(k, _)| kind.owns(k)).collect()
    }

    /// Ob die aktuellen Klangwerte vom Preset `name` abweichen (Zahlen auf drei Stellen genau, sonst als Text).
    fn preset_changed(&self, kind: PresetKind, name: &str) -> bool {
        let bank = &self.banks[kind.index()];
        let (Ok(engine), Some(p)) = (&self.engine, bank.factory.iter().chain(bank.user.iter()).find(|p| p.name == name)) else { return false };
        let v = Values::parse(&p.text);
        self.kind_pairs(kind, engine).iter().any(|(k, now)| match v.text(k) {
            None => false,
            Some(saved) => match (saved.parse::<f64>(), now.parse::<f64>()) {
                (Ok(a), Ok(b)) => (a - b).abs() > 1e-3 && !(k == &"seed"),
                _ => saved != now,
            },
        } || (*k == "seed" && v.text(k).is_some_and(|s| s != now)))
    }

    /// Lädt das Preset `name` der Art `kind` (mitgeliefert oder eigen). Ein Röhrenpreset berührt die Platte nicht und
    /// umgekehrt; ein Gesamt-Preset setzt beide.
    fn load_preset(&mut self, kind: PresetKind, name: &str) {
        let bank = &self.banks[kind.index()];
        let found = bank.factory.iter().chain(bank.user.iter()).find(|p| p.name == name).cloned();
        let Some(p) = found else { return };
        let v = Values::parse(&p.text);
        match kind {
            PresetKind::Tube => self.apply_tube_sound(&v),
            PresetKind::Phono => self.apply_phono_sound(&v),
            PresetKind::Total => {
                self.apply_sound(&v);
                self.apply_strips(&v);
            }
        }
        let bank = &mut self.banks[kind.index()];
        bank.current = Some(p.name.clone());
        // Keine Erfolgsmeldung: die Auswahl zeigt den Namen. Eine ältere Meldung verschwindet.
        bank.note.clear();
        // Ein Gesamt-Preset ersetzt die Einzelpresets, ein Einzelpreset macht das Gesamt-Preset zur eigenen Einstellung.
        match kind {
            PresetKind::Total => {
                self.banks[0].current = None;
                self.banks[1].current = None;
            }
            _ => self.banks[2].current = None,
        }
    }

    /// Speichert die aktuellen Werte als eigenes Preset der Art `kind`. Gibt es schon ein eigenes Preset mit dem
    /// Namen, wird erst gewarnt; erst das zweite Speichern mit demselben Namen überschreibt. Gibt `true` zurück,
    /// wenn gespeichert wurde.
    fn save_preset(&mut self, kind: PresetKind) -> bool {
        let Ok(engine) = &self.engine else { return false };
        let i = kind.index();
        let name = self.banks[i].name.trim().to_string();
        if name.is_empty() {
            self.banks[i].note = t("Bitte einen Namen eingeben", "Please enter a name").into();
            return false;
        }
        if self.banks[i].factory.iter().any(|p| p.name == name) {
            self.banks[i].note = t("Der Name gehört zu einem mitgelieferten Preset; bitte einen anderen wählen", "This name belongs to a built-in preset; please choose another").into();
            return false;
        }
        if self.banks[i].user.iter().any(|p| p.name == name) && self.banks[i].overwrite.as_deref() != Some(name.as_str()) {
            self.banks[i].overwrite = Some(name.clone());
            self.banks[i].note = tf!("Achtung: „{name}“ gibt es schon. Noch einmal auf „Überschreiben“ drücken, um es zu ersetzen", "Warning: “{name}” already exists. Press “Overwrite” once more to replace it");
            return false;
        }
        self.banks[i].overwrite = None;
        let pairs = self.kind_pairs(kind, engine);
        let description = self.banks[i].desc.clone();
        let result = match presets::user_dir(kind) {
            Some(dir) => presets::save_user_to(&dir, &name, &description, &pairs),
            None => Err(t("Kein Ordner für Einstellungen gefunden", "No folder for settings found").into()),
        };
        let bank = &mut self.banks[i];
        match result {
            Ok(_) => {
                bank.user = presets::load_user(kind);
                bank.current = Some(name.clone());
                bank.note = tf!("Preset „{name}“ gespeichert", "Preset “{name}” saved");
                bank.saving = false;
                true
            }
            Err(e) => {
                bank.note = e;
                false
            }
        }
    }

    /// Beschriftung der Speichern-Taste: „Überschreiben“, sobald der Name auf ein eigenes Preset zeigt und die Warnung kam.
    fn save_label(&self, kind: PresetKind) -> &'static str {
        let bank = &self.banks[kind.index()];
        if bank.overwrite.as_deref().is_some_and(|o| o == bank.name.trim()) { t("Überschreiben", "Overwrite") } else { t("Speichern", "Save") }
    }

    fn delete_preset(&mut self, kind: PresetKind, name: &str) {
        let result = match presets::user_dir(kind) {
            Some(dir) => presets::delete_user_from(&dir, name),
            None => Err(t("Kein Ordner für Einstellungen gefunden", "No folder for settings found").into()),
        };
        let bank = &mut self.banks[kind.index()];
        bank.note = match result {
            Ok(()) => {
                bank.user = presets::load_user(kind);
                if bank.current.as_deref() == Some(name) {
                    bank.current = None;
                }
                tf!("Preset „{name}“ gelöscht", "Preset “{name}” deleted")
            }
            Err(e) => e,
        };
    }

    /// Schreibt die Einstellungen; Fehler werden nur gemeldet, das Beenden hält das nicht auf.
    fn save_settings(&self) {
        let Ok(engine) = &self.engine else { return };
        // Läuft gerade ein Blindtest, gilt die Einstellung von vorher.
        let route = match self.route { Route::Phono => "phono", Route::Tube => "tube", Route::Eq => "eq", Route::Loudness => "loudness", Route::Room => "room" };
        let tab = match self.tab { Tab::Sound => "sound", Tab::Details => "details", Tab::Test => "test" };
        let mut pairs = self.sound_pairs(engine);
        pairs.extend(self.strip_pairs(engine));
        // Die Raumkorrektur gehört zum Raum, nicht zum Klang: nur in den Einstellungen, in keinem Preset
        pairs.extend(room_ui::pairs(&engine.room()));
        pairs.push(("source", self.source.key().to_string()));
        pairs.push(("lang", i18n::key(i18n::get()).to_string()));
        pairs.extend([
            ("eco", engine.eco().to_string()),
            ("oversampling", engine.oversampling().to_string()),
            ("mains_hz", self.mains_hz.to_string()),
            ("integration_s", self.integration_s.to_string()),
            ("abx_trials", self.abx_trials.to_string()),
            ("abx_scope", self.abx_scope.key().to_string()),
            ("route", route.to_string()),
            ("show_side", self.show_side.to_string()),
            ("show_graphs", self.show_graphs.to_string()),
            ("genre_column", self.genre_column.to_string()),
            ("theme", self.appearance.key().to_string()),
            ("col_w3", self.col_weights3.iter().map(|w| format!("{w:.4}")).collect::<Vec<_>>().join(",")),
            ("col_w4", self.col_weights4.iter().map(|w| format!("{w:.4}")).collect::<Vec<_>>().join(",")),
            ("show_help", self.show_help.to_string()),
            ("wave_h", self.wave_h.to_string()),
            ("graph_h", self.graph_h.to_string()),
            ("tab", tab.to_string()),
            ("preset", self.banks[0].current.clone().unwrap_or_default()),
            ("preset_phono", self.banks[1].current.clone().unwrap_or_default()),
            ("preset_total", self.banks[2].current.clone().unwrap_or_default()),
            ("subsonic_url", self.server.login.as_ref().map_or(String::new(), |l| l.url.clone())),
            ("subsonic_user", self.server.login.as_ref().map_or(String::new(), |l| l.user.clone())),
            ("subsonic_salt", self.server.login.as_ref().map_or(String::new(), |l| l.salt.clone())),
            ("subsonic_token", self.server.login.as_ref().map_or(String::new(), |l| l.token.clone())),
            ("server_group", self.server.played.as_ref().and_then(|p| p.0.clone()).unwrap_or_default()),
            ("server_sub", self.server.played.as_ref().and_then(|p| p.1.clone()).unwrap_or_default()),
            ("folder", self.folder.as_ref().map_or(String::new(), |f| f.to_string_lossy().to_string())),
            // In dieser Sitzung nichts gespielt: die Marke in den Spalten behält den Titel von vorher
            ("audio_device", self.output_choice.clone().unwrap_or_default()),
            ("last_track", self.last_track.and_then(|i| self.tracks.get(i)).map(|t| t.path.as_path()).or_else(|| self.column_mark()).map_or(String::new(), |p| p.to_string_lossy().to_string())),
        ]);
        if let Some((size, pos)) = self.window {
            pairs.extend([("win_w", size[0].to_string()), ("win_h", size[1].to_string()), ("win_x", pos[0].to_string()), ("win_y", pos[1].to_string())]);
        }
        if let Some(path) = queue_path() {
            if let Err(e) = path.parent().map_or(Ok(()), std::fs::create_dir_all).and_then(|()| std::fs::write(&path, browse::render_m3u(&self.tracks))) {
                eprintln!("Warteschlange konnte nicht gespeichert werden: {e}");
            }
        }
        let text = settings::render(&pairs);
        if let Err(e) = settings::save(&text) {
            eprintln!("Einstellungen konnten nicht gespeichert werden: {e}");
        }
    }

    /// Setzt Wünsche der Oberfläche um: Schaltung neu bauen, Standardpegel der neuen Vorstufe.
    fn apply_pending(&mut self) {
        let Ok(engine) = &self.engine else { return };
        if self.pending_preamp {
            // Jede Vorstufe hat einen eigenen Standard-Eingangspegel, damit Musik bei Normalpegel sauber bleibt.
            if let Some(p) = engine.catalog().section(Slot::Preamp, &self.preamp) {
                engine.set_tube_drive_db(p.default_drive_db as f32);
            }
        }
        if self.pending_circuit {
            engine.set_phono_tolerance(self.tolerance, self.seed);
            let tolerance = Tolerance::new(self.tolerance, self.seed).with_age(self.age);
            self.status = match engine.set_circuit(&self.preamp, &self.output, &self.speaker, tolerance) {
                Ok(()) => String::new(),
                Err(e) => e,
            };
        }
        self.pending_circuit = false;
        self.pending_preamp = false;
    }

    fn handle_shortcuts(&mut self, ctx: &egui::Context) {
        if ctx.egui_wants_keyboard_input() {
            return;
        }
        let (space, left, right) = ctx.input(|i| (i.key_pressed(egui::Key::Space), i.key_pressed(egui::Key::ArrowLeft), i.key_pressed(egui::Key::ArrowRight)));
        if space {
            self.play_pause();
        }
        if (left || right) && self.current.is_some() {
            let target = self.position() + if right { 5.0 } else { -5.0 };
            self.seek_to(target.max(0.0));
        }
    }

    fn handle_drops(&mut self, ctx: &egui::Context) {
        let dropped: Vec<PathBuf> = ctx.input(|i| i.raw.dropped_files.iter().map(|f| f.path().to_path_buf()).collect());
        if let Some(first) = dropped.first() {
            self.open_path(first);
        }
    }

    // ------------------------------------------------------------ Oberfläche

    /// Oben: links Öffnen, in der Mitte der Röhrenschalter mit Hilfe-Knopf, rechts der Schalter für das Klang-Panel.
    fn top_bar(&mut self, ui: &mut egui::Ui) {
        if self.use_strips(ui.ctx()) && self.plan(ui.ctx()).vinyl_tube {
            return;
        }
        egui::Panel::top("top").show(ui, |ui| {
            ui.add_space(2.0);
            let strips = self.use_strips(ui.ctx());
            let narrow = ui.ctx().content_rect().width() < TRANSPORT_IN_PRESET_ROW;
            self.total_row(ui, !narrow && !strips);
            if narrow && !strips {
                ui.horizontal(|ui| {
                    self.transport_buttons(ui);
                    self.now_playing(ui);
                });
            }
            ui.add_space(2.0);
        });
    }

    /// In der Titelzeile: Platte, Röhre, Pure Direct, Hilfe, Rechenlast und Limiter-Lampe.
    fn stage_buttons(&mut self, ui: &mut egui::Ui) {
        let mut toggle_direct = false;
        let strips = self.use_strips(ui.ctx());
        if let Some(engine) = self.engine.as_ref().ok().filter(|_| !strips || !self.plan(ui.ctx()).vinyl_tube) {
            let blind = self.abx.is_some();
            // Schallplatte steht links von der Röhre, wie im Signalweg.
            let phono_on = !engine.phono_bypass();
            ui.add_enabled_ui(!blind, |ui| {
                let label = if phono_on { t("Vinyl Stage: an", "Vinyl Stage: on") } else { t("Vinyl Stage: aus", "Vinyl Stage: off") };
                let text = egui::RichText::new(label).strong().size(15.0);
                let button = if phono_on {
                    egui::Button::new(text.color(player::theme::on_fill())).fill(player::theme::teal())
                } else {
                    egui::Button::new(text)
                };
                let tip = t("Ein: Das Signal läuft durch die Phonostrecke (Schallplatte), noch vor dem Röhrenmodell. Aus: unverändert. Während eines Blindtests gesperrt.", "On: the signal runs through the phono chain (vinyl record), ahead of the tube model. Off: unchanged. Locked during a blind test.");
                if ui.add_sized([150.0, 26.0], button).on_hover_text(tip).clicked() {
                    engine.set_phono_bypass(phono_on);
                }
            });
            let on = !engine.tube_bypass();
            ui.add_enabled_ui(!blind, |ui| {
                let text = egui::RichText::new(if on { t("Tube Stage: an", "Tube Stage: on") } else { t("Tube Stage: aus", "Tube Stage: off") }).strong().size(15.0);
                let tip = t("Ein (gedrückt): Das Signal läuft durch das Röhrenmodell. Aus: unverändert (Bypass), zum Vergleichen. Während eines Blindtests gesperrt.", "On (pressed): the signal runs through the tube model. Off: unchanged (bypass), for comparing. Locked during a blind test.");
                // Gleiche Farbe wie der Punkt des Röhre-Reiters
                let button = if on {
                    egui::Button::new(text.color(player::theme::on_fill())).fill(player::theme::accent())
                } else {
                    egui::Button::new(text)
                };
                if ui.add_sized([150.0, 26.0], button).on_hover_text(tip).clicked() {
                    engine.set_tube_bypass(on);
                }
            });
            ui.add_enabled_ui(!blind, |ui| {
                let all_off = !phono_on && !on && !engine.eq().settings.on && !engine.loudness_on();
                let text = egui::RichText::new("Pure Direct").strong().size(15.0);
                let button = if all_off { egui::Button::new(text.color(player::theme::on_fill())).fill(player::theme::warn()) } else { egui::Button::new(text) };
                let tip = t("Schaltet Vinyl, Röhre, EQ und Loudness zusammen aus: das Signal bleibt unverändert, zum Vergleichen mit dem Original. Noch einmal drücken stellt den Zustand von vorher wieder her. Während eines Blindtests gesperrt.", "Switches vinyl, tube, EQ and loudness off together: the signal stays unchanged, for comparing with the original. Press again to restore the previous state. Locked during a blind test.");
                if ui.add_sized([110.0, 26.0], button).on_hover_text(tip).clicked() {
                    toggle_direct = true;
                }
            });
        }
        // Fehlen Vinyl und Röhre als Streifen, stehen ihre Schalter oben und das Gesamt-Preset in einer eigenen Zeile darunter
        if strips && self.plan(ui.ctx()).vinyl_tube {
            self.total_inline(ui);
        }
        ui.menu_button(egui::RichText::new(t("⚙ Optionen", "⚙ Options")).strong(), |ui| self.global_options(ui))
            .response
            .on_hover_text(t("Einstellungen für das ganze Programm: Rechengenauigkeit, Anzeige, Ausgang", "Settings for the whole program: calculation accuracy, display, output"));
        let help = ui.add_sized([26.0, 24.0], egui::Button::new(egui::RichText::new("?").strong()).selected(self.show_help));
        if help.on_hover_text(t("Hilfe- und Beschreibungstexte ein- oder ausblenden", "Show or hide help and description texts")).clicked() {
            self.show_help = !self.show_help;
        }
        if let Some(engine) = self.engine.as_ref().ok().filter(|_| !strips) {
            let (text, load) = match self.proc_cpu.2.or_else(|| engine.cpu_load_percent()) {
                Some(p) => (format!("CPU {:.0} %", p), p),
                None => ("CPU – %".to_string(), 0.0),
            };
            let text = match engine.eco() {
                0 => text,
                1 => format!("{text} ECO"),
                _ => format!("{text} ECO+"),
            };
            let color = if load >= 80.0 { player::theme::error() } else if load >= 50.0 { player::theme::warn() } else { ui.visuals().weak_text_color() };
            ui.add_sized([if engine.eco() > 0 { 110.0 } else { 70.0 }, 24.0], egui::Label::new(egui::RichText::new(text).color(color).monospace()))
                .on_hover_text(
                    t("Rechenlast des Players\n\
                     Gemessen wird die Rechenzeit des ganzen Programms (Klang, Dekodieren und Oberfläche), wie in der Aktivitätsanzeige: 100 % ist ein voller Prozessorkern.\n\
                     Für den Klang gilt: Kommt die Berechnung nicht mehr hinterher, knackt oder stockt der Ton. Bis etwa 80 % ist alles sicher (grau, ab 50 % orange, ab 80 % rot).\n\
                     Mehr Last verursachen: Gegentakt-Endstufe, starke Gegenkopplung, zwei Vorstufen und das 8-fache Oversampling (Optionen, Rechengenauigkeit). „CPU – %“: noch keine Messung.",
                    "Load of the player\n\
                     This is the processing time of the whole program (sound, decoding and window), as in the activity monitor: 100 % is one full processor core.\n\
                     For the sound: if the computation cannot keep up, it crackles or stutters. Up to about 80 % everything is safe (grey, orange from 50 %, red from 80 %).\n\
                     More load comes from: push-pull output stage, strong feedback, two preamp stages and 8× oversampling (Options, Calculation accuracy). “CPU – %”: no measurement yet.")
                );
            // Warnlampe des Ausgangs-Limiters: leuchtet rot, solange er eingreift (und 1,5 s danach).
            // Unsichtbar, solange er nicht arbeitet (der Platz bleibt frei, damit nichts springt).
            match engine.limiter_active(1500).filter(|_| engine.out_limiter()) {
                Some(db) => {
                    let tip = tf!("Warnung: Der Ausgangs-Limiter greift ein (bis zu {db:.1} dB Absenkung). Ohne ihn ginge das Signal über die digitale Vollaussteuerung hinaus und würde verzerren. Pegel senken (Aussteuerung, Pegelsteller, Ausgangsreserve) oder die Lautstärke der Quelle prüfen.", "Warning: the output limiter is working (up to {db:.1} dB of reduction). Without it the signal would go past digital full scale and distort. Lower the level (drive, level control, output headroom) or check the source level.");
                    ui.add_sized([110.0, 24.0], egui::Button::new(egui::RichText::new(format!("LIMIT {:.1} dB", db)).color(player::theme::on_fill()).monospace().size(12.0)).fill(player::theme::error()).sense(egui::Sense::hover()))
                        .on_hover_text(tip);
                }
                None => { ui.add_space(110.0 + ui.spacing().item_spacing.x); }
            }
        }
        if toggle_direct {
            self.toggle_pure_direct();
        }
    }

    /// Pure Direct: Platte, Röhre, EQ und Loudness zusammen aus; noch einmal stellt den Zustand von vorher wieder her.
    fn toggle_pure_direct(&mut self) {
        let Ok(engine) = &self.engine else { return };
        let now = [!engine.phono_bypass(), !engine.tube_bypass(), engine.eq().settings.on, engine.loudness_on()];
        let next = if now.contains(&true) {
            self.direct_saved = Some(now);
            [false; 4]
        } else {
            // Ohne gemerkten Zustand (etwa nach dem Start): Platte und Röhre an, EQ und Loudness bleiben aus
            self.direct_saved.take().unwrap_or([true, true, false, false])
        };
        let [phono, tube, eq, loud] = next;
        engine.set_phono_bypass(!phono);
        engine.set_tube_bypass(!tube);
        engine.set_eq_on(eq);
        engine.set_loudness_on(loud);
    }

    /// Menü „Speichern …“ des Gesamt-Presets. Es bleibt offen, solange man darin klickt oder tippt (sonst schlösse schon
    /// der Klick ins Namensfeld es); geschlossen wird beim Speichern, beim Löschen und mit einem Klick daneben.
    fn total_save_menu(&mut self, ui: &mut egui::Ui, current: &Option<String>, delete: &mut Option<String>) {
        let config = egui::containers::menu::MenuConfig::new().close_behavior(egui::PopupCloseBehavior::CloseOnClickOutside);
        egui::containers::menu::MenuButton::new(t("Speichern …", "Save …")).config(config).ui(ui, |ui| {
            ui.set_width(260.0);
            ui.label(t("Alles als Gesamt-Preset speichern: Platte, Röhre, EQ, Loudness, Limiter, Lautstärke, Balance und alle Schalter der Streifen", "Save everything as an overall preset: record, tube, EQ, loudness, limiter, volume, balance and all strip switches"));
            let name = ui.add(egui::TextEdit::singleline(&mut self.banks[2].name).desired_width(250.0).hint_text(t("Name, z. B. Abendklang", "Name, e.g. Evening sound")));
            if name.changed() {
                // Anderer Name: die Warnung gilt nicht mehr
                self.banks[2].overwrite = None;
                self.banks[2].note.clear();
            }
            ui.add(egui::TextEdit::singleline(&mut self.banks[2].desc).desired_width(250.0).hint_text(t("Beschreibung (freiwillig)", "Description (optional)")));
            let enter = name.lost_focus() && ui.input(|i| i.key_pressed(egui::Key::Enter));
            if ui.button(self.save_label(PresetKind::Total)).clicked() || enter {
                if self.save_preset(PresetKind::Total) {
                    ui.close();
                }
            }
            if !self.banks[2].note.is_empty() {
                ui.label(egui::RichText::new(self.banks[2].note.clone()).small().color(if self.banks[2].overwrite.is_some() { player::theme::pal().amber } else { ui.visuals().weak_text_color() }));
            }
            let own = current.as_ref().is_some_and(|c| self.banks[2].user.iter().any(|p| &p.name == c));
            ui.add_enabled_ui(own, |ui| {
                if ui.button(t("Gewähltes eigenes Preset löschen", "Delete selected own preset")).clicked() {
                    *delete = current.clone();
                    ui.close();
                }
            });
        });
    }

    /// Auswahlfeld des Gesamt-Presets.
    fn total_combo(&mut self, ui: &mut egui::Ui, width: f32, selected: String, current: &Option<String>, load: &mut Option<String>) {
        egui::ComboBox::from_id_salt("total_preset").selected_text(selected).width(width).show_ui(ui, |ui| {
            for p in &self.banks[2].factory {
                let r = ui.selectable_label(current.as_deref() == Some(p.name.as_str()), i18n::name(&p.name));
                if r.clicked() {
                    *load = Some(p.name.clone());
                }
                r.on_hover_text(i18n::text(&p.name, &p.description));
            }
            if !self.banks[2].user.is_empty() {
                ui.separator();
                ui.weak(t("Eigene", "Own"));
                for p in &self.banks[2].user {
                    let r = ui.selectable_label(current.as_deref() == Some(p.name.as_str()), &p.name);
                    if r.clicked() {
                        *load = Some(p.name.clone());
                    }
                    if !p.description.is_empty() {
                        r.on_hover_text(&p.description);
                    }
                }
            }
        });
    }

    /// Gesamt-Preset für die Titelzeile: Name, Auswahl und Speichern von links nach rechts, mittig vor den Optionen.
    fn total_inline(&mut self, ui: &mut egui::Ui) {
        if self.engine.is_err() {
            return;
        }
        let kind = PresetKind::Total;
        let mut load: Option<String> = None;
        let mut delete: Option<String> = None;
        let current = self.banks[2].current.clone();
        let changed = current.as_ref().is_some_and(|c| self.preset_changed(kind, c));
        let selected = match &current {
            Some(c) if changed => tf!("{} (geändert)", "{} (changed)", i18n::name(c)),
            Some(c) => i18n::name(c),
            None => t("(eigene Einstellung)", "(own setting)").to_string(),
        };
        total_label(ui);
        self.total_combo(ui, 300.0, selected, &current, &mut load);
        self.total_save_menu(ui, &current, &mut delete);
        if let Some(n) = load {
            self.load_preset(kind, &n);
        }
        if let Some(n) = delete {
            self.delete_preset(kind, &n);
        }
    }

    /// Zweite Zeile oben: Gesamt-Preset (Platte und Röhre zusammen) und Bypass für beide Strecken.
    fn total_row(&mut self, ui: &mut egui::Ui, with_transport: bool) {
        if self.engine.is_err() {
            return;
        }
        let kind = PresetKind::Total;
        let mut load: Option<String> = None;
        let mut delete: Option<String> = None;
        let current = self.banks[2].current.clone();
        let changed = current.as_ref().is_some_and(|c| self.preset_changed(kind, c));
        let selected = match &current {
            Some(c) if changed => tf!("{} (geändert)", "{} (changed)", i18n::name(c)),
            Some(c) => i18n::name(c),
            None => t("(eigene Einstellung)", "(own setting)").to_string(),
        };
        // Rechtsbündig: von rechts nach links Speichern, Auswahl, Name; ganz links eine Meldung
        // Feste Höhe: ein Layout über die ganze verbleibende Höhe ließe die Leiste mit jedem Bild wachsen.
        // Nicht breiter als das Fenster: available_width() war hier größer als der sichtbare Bereich, die rechte
        // Gruppe (Speichern, Auswahl) rutschte aus dem Fenster.
        let room = ui.ctx().content_rect().right() - ui.cursor().left() - 8.0;
        let row = egui::vec2(ui.available_width().min(room).max(200.0), 24.0);
        ui.allocate_ui_with_layout(row, egui::Layout::left_to_right(egui::Align::Center), |ui| {
            if !self.banks[2].note.is_empty() {
                ui.weak(self.banks[2].note.clone());
            }
            // Rechts davon, von rechts nach links: Speichern, Auswahl, Name
            ui.with_layout(egui::Layout::right_to_left(egui::Align::Center), |ui| {
                self.total_save_menu(ui, &current, &mut delete);
                let width = (ui.available_width() - 150.0).clamp(160.0, 380.0);
                self.total_combo(ui, width, selected, &current, &mut load);
                total_label(ui);
                if with_transport {
                    ui.separator();
                    ui.with_layout(egui::Layout::left_to_right(egui::Align::Center), |ui| {
                        self.transport_buttons(ui);
                        ui.separator();
                        self.now_playing(ui);
                    });
                }
            });
        });
        if let Some(n) = load {
            self.load_preset(kind, &n);
        }
        if let Some(n) = delete {
            self.delete_preset(kind, &n);
        }
    }

    /// Zurück, Play/Pause, Weiter und die Zeit (oben, in der Zeile des Gesamt-Presets).
    fn transport_buttons(&mut self, ui: &mut egui::Ui) {
        let has_tracks = !self.tracks.is_empty() || !self.shown_tracks().is_empty();
        ui.add_enabled_ui(has_tracks, |ui| {
            if ui.add_sized([64.0, 24.0], egui::Button::new(t("Zurück", "Back"))).on_hover_text(t("Vorheriger Titel", "Previous track")).clicked() {
                self.prev();
            }
            let paused = self.engine.as_ref().is_ok_and(|e| e.is_paused());
            let playing = self.current.is_some() && !paused;
            let label = if playing { "Pause" } else { "Play" };
            if ui.add_sized([72.0, 24.0], egui::Button::new(egui::RichText::new(label).strong())).on_hover_text(t("Leertaste", "Space bar")).clicked() {
                self.play_pause();
            }
            if ui.add_sized([64.0, 24.0], egui::Button::new(t("Weiter", "Next"))).on_hover_text(t("Nächster Titel", "Next track")).clicked() {
                self.next();
            }
        });
        let duration = self.duration();
        let shown = self.drag.unwrap_or_else(|| self.position());
        ui.monospace(format!("{} / {}", waveform::format_time(shown), if duration > 0.0 { waveform::format_time(duration) } else { "--:--".into() }));
    }

    /// Was gerade läuft (oben, hinter den Wiedergabeknöpfen); lange Angaben werden gekürzt.
    fn now_playing(&self, ui: &mut egui::Ui) {
        if self.abx.is_some() {
            ui.weak(t("Blindtest läuft", "Blind test running"));
        }
        match self.current.and_then(|i| self.tracks.get(i)) {
            Some(track) => {
                let text = match &track.artist {
                    Some(a) => format!("{}  –  {a}", track.display_title()),
                    None => track.display_title().to_string(),
                };
                ui.add(egui::Label::new(egui::RichText::new(text).strong()).truncate());
            }
            None => {
                ui.weak(t("Kein Titel läuft", "Nothing playing"));
            }
        }
    }

    /// Fragt Geräte und Ausgabeweg alle zwei Sekunden neu ab und folgt dem Abziehen und Anstecken.
    /// Unter Linux nur nach einem Wechsel, weil die Abfrage dort die Geräte öffnet.
    fn refresh_output(&mut self, ctx: &egui::Context) {
        const EVERY: std::time::Duration = std::time::Duration::from_secs(2);
        let live = cfg!(any(target_os = "macos", windows));
        let lost = self.engine.as_ref().is_ok_and(|e| e.take_output_lost());
        if lost || self.output_checked.is_none_or(|at| live && at.elapsed() >= EVERY) {
            self.outputs = player::output::list();
            if let Ok(engine) = &mut self.engine {
                let present = self.output_choice.as_ref().is_some_and(|c| self.outputs.iter().any(|(id, _)| id == c));
                self.output_failed &= present;
                if lost || (engine.output_device().is_some() && !present) {
                    if let Err(e) = engine.set_output(None) {
                        self.status = e;
                    }
                } else if present && !self.output_failed && engine.output_device() != self.output_choice.as_deref() {
                    if let Err(e) = engine.set_output(self.output_choice.as_deref()) {
                        self.status = e;
                        self.output_failed = true;
                    }
                }
            }
            let active = self.engine.as_ref().ok().and_then(|e| e.output_device());
            self.output_info = player::output::current(active);
            self.output_checked = Some(std::time::Instant::now());
        }
        if live {
            ctx.request_repaint_after(EVERY);
        }
    }

    /// Auswahl in der Liste: sofort umschalten und merken.
    fn choose_output(&mut self, choice: Option<String>) {
        self.output_choice = choice;
        self.output_failed = false;
        if let Ok(engine) = &mut self.engine {
            if let Err(e) = engine.set_output(self.output_choice.as_deref()) {
                self.status = e;
                self.output_failed = true;
            }
        }
        self.output_checked = None;
    }

    /// Unten: Wellenform mit Position und Status.
    fn transport_bar(&mut self, ui: &mut egui::Ui) {
        let limit = ui.ctx().content_rect().height() * 0.4;
        self.refresh_output(ui.ctx());
        egui::Panel::bottom("transport").show(ui, |ui| {
            grip(ui, &mut self.wave_h, 28.0, limit.max(60.0));
            let duration = self.duration();
            let position = self.position();
            let size = egui::vec2(ui.available_width(), self.wave_h);
            let mut drag = self.drag;
            let title = self.current.and_then(|i| self.tracks.get(i)).map(watermark);
            let jump = waveform::seek_bar(ui, size, self.waveform.as_ref(), duration, position, &mut drag, title.as_deref());
            self.drag = drag;
            if let Some(secs) = jump {
                self.seek_to(secs);
            }
            ui.add_space(4.0);
            // Links die Grafiken, rechts das Klang-Panel, dazwischen Meldungen (Fehler, Ende der Liste)
            ui.horizontal(|ui| {
                let row = ui.max_rect();
                let label = if self.show_graphs { t("Grafiken ausblenden", "Hide graphs") } else { t("Grafiken einblenden", "Show graphs") };
                if ui.selectable_label(self.show_graphs, label).on_hover_text(t("Kennlinie, Frequenzgang und Oberwellen", "Transfer curve, frequency response and harmonics")).clicked() {
                    self.show_graphs = !self.show_graphs;
                }
                ui.with_layout(egui::Layout::right_to_left(egui::Align::Center), |ui| {
                    let label = if self.show_side { t("Klang-Panel ausblenden", "Hide sound panel") } else { t("Klang-Panel einblenden", "Show sound panel") };
                    if ui.selectable_label(self.show_side, label).on_hover_text(t("Röhren, Regler und Hörtest", "Tubes, controls and listening test")).clicked() {
                        self.show_side = !self.show_side;
                    }
                    ui.with_layout(egui::Layout::left_to_right(egui::Align::Center), |ui| {
                        self.status_and_output(ui, row.center().x);
                    });
                });
            });
            ui.add_space(2.0);
        });
    }

    /// Zwischen den beiden Panel-Schaltern: links die Meldung, in der Fenstermitte der Ausgabeweg.
    fn status_and_output(&mut self, ui: &mut egui::Ui, middle: f32) {
        let free = ui.available_rect_before_wrap();
        let gap = ui.spacing().item_spacing.x * 2.0;
        let mut status_right = free.right();
        if let Some(out) = self.output_info.clone() {
            let prefix = format!("{}:", t("Audioausgang", "Audio output"));
            let text = out.summary();
            let font = egui::TextStyle::Body.resolve(ui.style());
            let measure = |s: &str| ui.painter().layout_no_wrap(s.to_string(), font.clone(), ui.visuals().text_color()).size().x;
            let prefix_w = measure(&prefix) + ui.spacing().item_spacing.x;
            // Platz für den Pfeil und die Ränder der Auswahl
            let extra = ui.spacing().icon_width + ui.spacing().icon_spacing + 2.0 * ui.spacing().button_padding.x + 4.0;
            // Mittig im Fenster; wird es eng, rückt die Anzeige in den freien Platz und wird gekürzt.
            let width = (prefix_w + measure(&text) + extra).min(free.width());
            let left = (middle - width / 2.0).min(free.right() - width).max(free.left());
            let rect = egui::Rect::from_min_size(egui::pos2(left, free.top()), egui::vec2(width, free.height()));
            let mut tip = t("Ausgabegerät wählen. Dahinter stehen Verbindungsart und Abtastrate.", "Choose the output device. Connection type and sample rate follow its name.").to_string();
            if let (Ok(engine), Some(rate)) = (&self.engine, out.rate)
                && engine.out_rate() != rate
            {
                let (app, device) = (player::output::khz(engine.out_rate()), player::output::khz(rate));
                tip += &tf!("\nDie App rechnet mit {app}, der Ton wird auf {device} umgewandelt.", "\nThe app runs at {app}, the sound is converted to {device}.");
            }
            if out.link == Some(player::output::Link::Bluetooth) {
                tip += t("\nBluetooth überträgt in der Regel verlustbehaftet.", "\nBluetooth usually transmits lossy.");
            }
            let mut choice = self.output_choice.clone();
            let mut row = ui.new_child(egui::UiBuilder::new().max_rect(rect).layout(egui::Layout::left_to_right(egui::Align::Center)));
            row.label(prefix);
            egui::ComboBox::from_id_salt("audio_output")
                .selected_text(text)
                .width((width - prefix_w).max(40.0))
                .truncate()
                .show_ui(&mut row, |ui| {
                    ui.selectable_value(&mut choice, None, t("Systemstandard", "System default"));
                    for (id, name) in &self.outputs {
                        ui.selectable_value(&mut choice, Some(id.clone()), name);
                    }
                })
                .response
                .on_hover_text(tip);
            if choice != self.output_choice {
                self.choose_output(choice);
            }
            status_right = rect.left() - gap;
        }
        if status_right - free.left() > 20.0 && !self.status.is_empty() {
            let rect = egui::Rect::from_min_max(free.min, egui::pos2(status_right, free.bottom()));
            let mut left = ui.new_child(egui::UiBuilder::new().max_rect(rect).layout(egui::Layout::left_to_right(egui::Align::Center)));
            left.add(egui::Label::new(egui::RichText::new(&self.status).weak().small()).truncate());
        }
    }

    /// Über der Wellenform: Kennlinie, Frequenzgang und Oberwellen, immer sichtbar; die Höhe ist per Ziehen am Rand einstellbar.
    fn graph_panel(&mut self, ui: &mut egui::Ui) {
        let Ok(engine) = &self.engine else { return };
        if !self.show_graphs {
            return;
        }
        let limit = ui.ctx().content_rect().height() * 0.5;
        if self.route == Route::Phono {
            let (left, right) = engine.phono_response();
            let active = !engine.phono_bypass();
            // Abtastverzerrung (zweite Oberwelle, Nennradius) für drei Frequenzen bei 5 cm/s über der Plattenposition
            let radius = engine.phono_stylus().radius_um * 1e-6;
            let series: Vec<(String, Vec<[f64; 2]>)> = [(1000.0, "1 kHz"), (5000.0, "5 kHz"), (10_000.0, "10 kHz")]
                .iter()
                .map(|&(f, label)| {
                    let curve = (0..=40).map(|i| {
                        let pos = i as f64 / 40.0;
                        [pos, 100.0 * phono_dsp::groove::tracing_hd2(radius, phono_dsp::groove::CART_REF_VELOCITY, f, phono_dsp::groove::groove_speed(pos))]
                    }).collect();
                    (label.to_string(), curve)
                })
                .collect();
            let position = engine.phono_position() as f64;
            let (mut sep_l, mut sep_r) = (Vec::new(), Vec::new());
            for i in 0..=60 {
                let f = 20.0 * 1000f64.powf(i as f64 / 60.0);
                let (a, b) = engine.phono_separation(f);
                sep_l.push([f, a.min(60.0)]);
                sep_r.push([f, b.min(60.0)]);
            }
            egui::Panel::bottom("graphs").show(ui, |ui| {
                grip(ui, &mut self.graph_h, 40.0, limit.max(80.0));
                let height = self.graph_h;
                ui.columns(3, |cols| {
                    beside(
                        &mut cols[0],
                        height,
                        t("Wie Schneidkennlinie, Tonabnehmer und Entzerrung zusammen die Töne betonen oder dämpfen, bezogen auf 1 kHz. Ohne Bauteilstreuung heben sich Vorverzerrung und Entzerrung auf; übrig bleibt der Frequenzgang des Tonabnehmers mit seiner Last. Indigo = links, türkis = rechts.", "How cutting curve, cartridge and equalisation together boost or attenuate tones, relative to 1 kHz. Without component tolerance the pre-emphasis and the equalisation cancel; what remains is the frequency response of the cartridge with its load. Indigo = left, teal = right."),
                        |ui, size| curves::phono_response_plot(ui, size, &left, &right, active),
                    );
                    beside(
                        &mut cols[1],
                        height,
                        t("Zweite Oberwelle durch die Rundung der Nadel bei 5 cm/s Rillengeschwindigkeit (−12 dBFS bei 1 kHz): wächst mit der Frequenz und zur Plattenmitte, weil dort die Rille langsamer läuft. Die senkrechte Linie ist die eingestellte Position. Nur Nadel, ohne den Klirr des Tonabnehmers.", "Second harmonic from the rounding of the stylus at 5 cm/s groove velocity (−12 dBFS at 1 kHz): grows with frequency and towards the record centre, where the groove moves slower. The vertical line is the set position. Stylus only, without the cartridge distortion."),
                        |ui, size| curves::tracing_plot(ui, size, &series, position, active),
                    );
                    beside(
                        &mut cols[2],
                        height,
                        t("Wie viel vom einen Kanal im anderen ankommt: je höher die Linie, desto besser getrennt. Eine Schallplatte erreicht höchstens etwa 30 dB (phys.org), zu hohen Tönen hin weniger; eine CD über 90 dB. Indigo = linker Kanal als Ziel, türkis = rechter.", "How much of one channel arrives in the other: the higher the line, the better the separation. A record reaches about 30 dB at best (phys.org), less towards high tones; a CD over 90 dB. Indigo = left channel as target, teal = right."),
                        |ui, size| curves::separation_plot(ui, size, &sep_l, &sep_r, active),
                    );
                });
            });
            return;
        }
        let active = !engine.tube_bypass();
        // Oberwellen für den Spitzenpegel des letzten Messfensters, auf ganze dB gerundet. Ohne Signal: Testton mit -12 dBFS.
        let (level, label) = match self.meter.level_db() {
            Some(avg) => {
                let level = avg.clamp(-60.0, 0.0).round();
                self.harmonics_level = Some(level);
                (level, tf!("Fenster {:.0} ms", "Window {:.0} ms", self.integration_s * 1000.0))
            }
            None => (-12.0, t("Testton", "Test tone").to_string()),
        };
        let key = format!("{level}|{}|{}|{}|{}|{}", engine.tube_drive_db(), engine.tube_stage_db(), self.preamp, self.output, label);
        if self.harmonics.as_ref().is_none_or(|(k, _, _)| *k != key) {
            let (h, thd) = engine.harmonics(level);
            self.harmonics = Some((key, h, thd));
        }
        let peaks = self.meter.peaks();
        egui::Panel::bottom("graphs").show(ui, |ui| {
            grip(ui, &mut self.graph_h, 40.0, limit.max(80.0));
            let height = self.graph_h;
            let level_text = self.meter.level_db().map_or(String::new(), |avg| tf!(" Spitzenpegel {avg:.1} dBFS.", " Peak level {avg:.1} dBFS."));
            ui.columns(3, |cols| {
                let (transfer, response) = (engine.transfer_curve(0, 257), engine.frequency_response());
                let right = engine.transfer_curve(1, 257);
                beside(
                    &mut cols[0],
                    height,
                    t("Wie die Schaltung den Pegel verformt: je weiter die Kurve von der gestrichelten Diagonale (ohne Röhre) abweicht, desto mehr Verzerrung.\nIndigo = links, türkis = rechts. Gold = Pegelspitzen am Eingang.", "How the circuit shapes the level: the further the curve departs from the dashed diagonal (no tube), the more distortion.\nIndigo = left, teal = right. Gold = level peaks at the input."),
                    |ui, size| curves::transfer_plot(ui, size, &transfer, &right, peaks, active),
                );
                beside(
                    &mut cols[1],
                    height,
                    t("Welche Töne betont oder gedämpft werden, bezogen auf 1 kHz. Hier wirken Endstufe, Lautsprecher und Lautsprecher-Mix.", "Which tones are boosted or attenuated, relative to 1 kHz. Output stage, speaker and speaker mix act here."),
                    |ui, size| curves::response_plot(ui, size, &response, active),
                );
                if let Some((_, h, thd)) = &self.harmonics {
                    let text = tf!("Zusätzliche Töne (H2 bis H9) im Verhältnis zur Grundwelle, berechnet für den Spitzenpegel des Messfensters. Klirr = Summe daraus.{level_text}", "Added tones (H2 to H9) relative to the fundamental, computed for the peak level of the measuring window. Distortion = their sum.{level_text}");
                    beside(&mut cols[2], height, &text, |ui, size| curves::harmonics_plot(ui, size, h, *thd, &format!("{level:+.0} dBFS ({label})"), active));
                }
            });
        });
    }

    /// Noch nichts geöffnet, keine Bibliothek und keine andere Quelle gewählt.
    fn first_start(&self) -> bool {
        self.tracks.is_empty() && self.browser.is_none() && self.source == browse_ui::SourceKind::Files && self.library.index.roots.is_empty()
    }

    /// Begrüßung an der Stelle der Spalten: die Quellenzeile und je ein Knopf für jede Quelle.
    /// Warteschlange und Streifen darunter bleiben bedienbar.
    fn welcome(&mut self, ui: &mut egui::Ui) {
        use browse_ui::SourceKind;
        self.source_bar(ui);
        egui::ScrollArea::vertical().auto_shrink(false).show(ui, |ui| {
            ui.vertical_centered(|ui| {
                ui.add_space((ui.available_height() * 0.08).min(40.0));
                ui.heading("TIU Audio Player");
                ui.label(t("Woher soll die Musik kommen?", "Where should the music come from?"));
                ui.add_space(10.0);
                let button = |ui: &mut egui::Ui, label: &str, tip: &str| ui.add_sized([280.0, 30.0], egui::Button::new(egui::RichText::new(label).strong())).on_hover_text(tip).clicked();
                if button(ui, t("Ordner mit Musik öffnen …", "Open a music folder …"), t("Die Ordner so durchblättern, wie sie auf der Platte liegen", "Browse the folders as they are on disk"))
                    && let Some(folder) = rfd::FileDialog::new().pick_folder()
                {
                    self.load_folder(folder);
                }
                if button(ui, t("Bibliothek anlegen …", "Create a library …"), t("Alle Titel eines Ordners nach Künstler und Album sortieren", "Sort all tracks of a folder by artist and album"))
                    && let Some(folder) = rfd::FileDialog::new().pick_folder()
                {
                    self.source = SourceKind::Library;
                    self.library.add_folder(folder);
                }
                if button(ui, t("Musikserver einrichten …", "Set up a music server …"), t("Navidrome, Airsonic, Gonic und andere Subsonic-Server", "Navidrome, Airsonic, Gonic and other Subsonic servers")) {
                    self.source = SourceKind::Server;
                }
                if button(ui, t("Audio-CD abspielen", "Play an audio CD"), t("Die eingelegte CD suchen", "Look for the inserted CD")) {
                    self.source = SourceKind::Cd;
                }
                ui.add_space(4.0);
                hint(ui, t("oder einen Ordner bzw. eine Datei ins Fenster ziehen", "or drop a folder or a file onto the window"));
                ui.add_space(12.0);
                ui.group(|ui| {
                    ui.set_max_width(460.0);
                    player::theme::heading(ui, t("So geht's", "How it works"));
                    ui.label(t("1.  Quelle wählen und einen Titel anklicken (oder Play).", "1.  Choose a source and click a track (or Play)."));
                    ui.label(t("2.  Vinyl und Röhre an- und ausschalten und vergleichen.", "2.  Switch vinyl and tube on and off and compare."));
                    ui.label(t("3.  Im Klang-Panel Röhren wählen und Pegel verändern.", "3.  In the sound panel, choose tubes and change levels."));
                    ui.label(t("4.  Ganz unten den Audioausgang wählen.", "4.  Choose the audio output at the very bottom."));
                });
                ui.add_space(6.0);
                hint(ui, t("Formate: MP3, M4A (AAC/ALAC), FLAC, Ogg Vorbis, WAV, AIFF", "Formats: MP3, M4A (AAC/ALAC), FLAC, Ogg Vorbis, WAV, AIFF"));
            });
        });
    }

    /// Mitte: Titelliste, oder beim ersten Start eine kurze Anleitung.
    fn central(&mut self, ui: &mut egui::Ui) {
        let reading = self.browser.as_mut().is_some_and(|b| b.poll());
        if self.library.poll() || reading {
            ui.ctx().request_repaint_after(std::time::Duration::from_millis(100));
        }
        egui::CentralPanel::default().show(ui, |ui| {
            let mut action = None;
            let height = ui.available_height();
            let strips_on = self.use_strips(ui.ctx());
            // Doppelklick auf den Trenner über der Zeile: Höhe so, dass die Streifen ganz sichtbar sind
            if strips_on {
                let (double, pos) = ui.input(|i| (i.pointer.button_double_clicked(egui::PointerButton::Primary), i.pointer.latest_pos()));
                if double && pos.is_some_and(|p| (p.y - self.queue_top).abs() <= 6.0) {
                    self.queue_reset = Some(player::strips::HEIGHT + 9.0);
                }
            }
            let panel = egui::Panel::bottom("queue").resizable(true).default_size(if strips_on { player::strips::HEIGHT + 9.0 } else { height * 0.4 }).size_range(80.0..=(height * 0.75).max(100.0));
            // Mit Streifen schmale Ränder rechts und unten, damit sie den Platz bis zum Rand nutzen
            let panel = if strips_on {
                panel.frame(egui::Frame::side_top_panel(ui.style()).inner_margin(egui::Margin { left: 8, right: 2, top: 4, bottom: 2 }))
            } else {
                panel
            };
            let panel = match self.queue_reset.take() {
                Some(h) => panel.exact_size(h),
                None => panel,
            };
            (self.album_rect, self.transport_rect) = (None, None);
            let shown = panel.show(ui, |ui| {
                // Welche Streifen bei dieser Breite passen: Album, Limiter, Vinyl und Röhre, Loudness und EQ fallen der Reihe nach weg
                let plan = player::strips::Plan::for_width(ui.available_width());
                if plan != self.plan || !self.plan_set {
                    self.plan = plan;
                    self.plan_set = true;
                    ui.ctx().request_repaint();
                }
                // Rechts am Rand der Warteschlange: der Lautstärke-Streifen in voller Höhe
                let strips = self.use_strips(ui.ctx());
                let width = if strips { self.strips_width() } else { player::fader::WIDTH + 8.0 };
                let strip_panel = egui::Panel::right("volume_strip").resizable(false).exact_size(width).show_separator_line(false);
                // Mit Streifen ohne eigenen Rand: so nutzen sie die Breite bis zum Fensterrand
                let strip_panel = if strips { strip_panel.frame(egui::Frame::NONE) } else { strip_panel };
                strip_panel.show(ui, |ui| {
                    if !strips {
                        ui.add_space(2.0);
                    }
                    if strips {
                        self.strip_row(ui);
                    } else {
                        self.volume_strip(ui);
                    }
                });
                if self.source == browse_ui::SourceKind::Files && self.browser.is_some() {
                    // Die Spalten oben zeigen nur Ordner: die Titel des gewählten Ordners stehen links neben der Warteschlange
                    ui.columns(2, |cols| {
                        let tracks = self.files_tracks(&mut cols[0]);
                        action = self.queue_list(&mut cols[1]).or(tracks);
                    });
                } else {
                    action = self.queue_list(ui);
                }
            });
            self.queue_top = shown.response.rect.top();
            if let (Some(album), Some(transport)) = (self.album_rect, self.transport_rect) {
                if self.cables.show(ui.ctx(), shown.response.rect, album, transport) {
                    ui.ctx().request_repaint();
                }
            }
            egui::CentralPanel::default().show(ui, |ui| {
                if self.first_start() {
                    self.welcome(ui);
                } else if let Some(a) = self.browser_columns(ui) {
                    action = Some(a);
                }
            });
            if let Some(a) = action {
                self.run_action(a);
            }
        });
    }

    /// Streifen statt der Knöpfe oben, wenn Transport und Lautstärke neben die Warteschlange passen.
    fn use_strips(&self, ctx: &egui::Context) -> bool {
        self.engine.is_ok() && self.plan(ctx).strips
    }

    /// Die sichtbaren Streifen: aus dem unteren Bereich berechnet, vor dem ersten Bild geschätzt aus der Fensterbreite.
    fn plan(&self, ctx: &egui::Context) -> player::strips::Plan {
        if self.plan_set { self.plan } else { player::strips::Plan::for_width(ctx.content_rect().width()) }
    }

    /// Der Album-Streifen rechts neben der Warteschlange: nur wenn Platz bleibt (er fällt als erster weg).
    fn use_album(&self, ctx: &egui::Context) -> bool {
        self.use_strips(ctx) && self.plan(ctx).album
    }

    /// Breite der Streifenreihe: nur die sichtbaren Streifen und die Abstände.
    fn strips_width(&self) -> f32 {
        self.plan.row_width() + 2.0
    }

    /// Transport, Vinyl, Röhre, Lautstärke, Loudness und Limiter nebeneinander, in der Höhe der Warteschlange.
    fn strip_row(&mut self, ui: &mut egui::Ui) {
        use player::strips::{self as strips, Kind, KnobView, StageView, TransportAct, TransportView};
        let height = strips::HEIGHT;
        let blind = self.abx.is_some();
        let time = ui.input(|i| i.time);
        let playing = self.current.is_some() && self.engine.as_ref().is_ok_and(|e| !e.is_paused());
        let mut transport_act = None;
        let mut edit = None;

        egui::ScrollArea::vertical().auto_shrink([false, false]).show(ui, |ui| {
            let plan = self.plan;
            let (row, _) = ui.allocate_exact_size(egui::vec2(plan.row_width(), height), egui::Sense::hover());
            self.transport_rect = Some(egui::Rect::from_min_size(row.min, egui::vec2(player::strips::WIDE, height)));
            // Jeder Streifen bekommt seinen festen Platz in der Reihe
            let mut x = row.left();
            let mut slot = |ui: &mut egui::Ui, width: f32| {
                let r = egui::Rect::from_min_size(egui::pos2(x, row.top()), egui::vec2(width, height));
                x += width + player::strips::GAP;
                ui.new_child(egui::UiBuilder::new().max_rect(r).layout(egui::Layout::top_down(egui::Align::Min)))
            };
            {
                // Transport
                {
                    let Ok(engine) = &self.engine else { return };
                    let track = self.current.and_then(|i| self.tracks.get(i));
                    let info = track.and_then(|t| {
                        if self.track_info.as_ref().is_none_or(|(p, _)| *p != t.path) {
                            let roots = &self.library.index.roots;
                            self.track_info = Some((t.path.clone(), track_quality(t, roots)));
                        }
                        self.track_info.as_ref().and_then(|(_, i)| i.clone())
                    });
                    let view = TransportView {
                        info,
                        title: track.map(|t| t.display_title().to_string()),
                        artist: track.and_then(|t| t.artist.clone()),
                        position: self.drag.unwrap_or_else(|| self.position()),
                        duration: self.duration(),
                        playing,
                        has_tracks: !self.tracks.is_empty() || !self.shown_tracks().is_empty(),
                        repeat: self.repeat,
                        shuffle: self.shuffle,
                        pure_direct: engine.phono_bypass() && engine.tube_bypass() && !engine.eq().settings.on && !engine.loudness_on(),
                        locked: blind,
                        cpu: self.proc_cpu.2.or_else(|| engine.cpu_load_percent()),
                        ghz: self.proc_clock.2,
                        eco: engine.eco(),
                        blind,
                        time,
                    };
                    transport_act = strips::transport(&mut slot(ui, player::strips::WIDE), height, &view);
                }
                if plan.vinyl_tube {
                // Vinyl
                if let Ok(engine) = &self.engine {
                    let (lim_db, pos) = (engine.phono_limiter(), engine.phono_position());
                    let bank = &self.banks[PresetKind::Phono.index()];
                    let factory: Vec<String> = bank.factory.iter().map(|p| p.name.clone()).collect();
                    let user: Vec<String> = bank.user.iter().map(|p| p.name.clone()).collect();
                    let changed = bank.current.as_ref().is_some_and(|c| self.preset_changed(PresetKind::Phono, c));
                    let current = match &bank.current {
                        Some(c) if changed => tf!("{} (geändert)", "{} (changed)", i18n::name(c)),
                        Some(c) => i18n::name(c),
                        None => t("(eigene Einstellung)", "(own setting)").to_string(),
                    };
                    let (cart, stylus) = (engine.phono_cartridge().name.clone(), engine.phono_stylus().name.clone());
                    let view = StageView {
                        on: !engine.phono_bypass(),
                        enabled: !blind,
                        preset: current,
                        factory: &factory,
                        user: &user,
                        knobs: [
                            KnobView { label: t("Position", "Position"), value: pos, min: 0.0, max: 1.0, default: 0.5, unit: "", decimals: 2, tip: t("Plattenposition: 0 = äußerste Rille, 1 = innerste. Der Tonarm folgt.", "Record position: 0 = outermost groove, 1 = innermost. The tonearm follows.") },
                            KnobView { label: t("Mastering", "Mastering"), value: lim_db, min: -12.0, max: 0.0, default: -3.0, unit: " dB", decimals: 1, tip: t("Schwelle des Mastering-Limiters der Platte (dBFS)", "Threshold of the record's mastering limiter (dBFS)") },
                        ],
                        kind: Kind::Vinyl { spinning: playing && !engine.phono_bypass(), position: pos, lines: [cart, stylus] },
                        editing: self.show_side && self.route == Route::Phono,
                        time,
                    };
                    let out = strips::stage(&mut slot(ui, player::strips::WIDE), height, &view);
                    if out.toggled && !blind {
                        engine.set_phono_bypass(!engine.phono_bypass());
                    }
                    if let Some(v) = out.knobs[0] {
                        engine.set_phono_position(v);
                    }
                    if let Some(v) = out.knobs[1] {
                        engine.set_phono_limiter(v);
                    }
                    if out.edit {
                        edit = Some(Route::Phono);
                    }
                    if let Some(name) = out.preset {
                        self.load_preset(PresetKind::Phono, &name);
                    }
                }
                }
                if plan.vinyl_tube {
                // Röhre
                if let Ok(engine) = &self.engine {
                    let default = engine.catalog().section(Slot::Preamp, &self.preamp).map_or(0.0, |p| p.default_drive_db) as f32;
                    let (drive, stage) = (engine.tube_drive_db() - default, engine.tube_stage_db());
                    let bank = &self.banks[PresetKind::Tube.index()];
                    let factory: Vec<String> = bank.factory.iter().map(|p| p.name.clone()).collect();
                    let user: Vec<String> = bank.user.iter().map(|p| p.name.clone()).collect();
                    let changed = bank.current.as_ref().is_some_and(|c| self.preset_changed(PresetKind::Tube, c));
                    let current = match &bank.current {
                        Some(c) if changed => tf!("{} (geändert)", "{} (changed)", i18n::name(c)),
                        Some(c) => i18n::name(c),
                        None => t("(eigene Einstellung)", "(own setting)").to_string(),
                    };
                    // Klirrfaktor wie in den Grafiken: für den Spitzenpegel des Messfensters, sonst Testton mit −12 dBFS
                    let level = match self.meter.level_db() {
                        Some(avg) => avg.clamp(-60.0, 0.0).round(),
                        None => -12.0,
                    };
                    let key = format!("strip|{level}|{}|{}|{}|{}", engine.tube_drive_db(), engine.tube_stage_db(), self.preamp, self.output);
                    if self.strip_harmonics.as_ref().is_none_or(|(k, _, _)| *k != key) {
                        let (h, thd) = engine.harmonics(level);
                        self.strip_harmonics = Some((key, h, thd));
                    }
                    let (harm, thd) = self.strip_harmonics.as_ref().map_or(([0.0; 8], None), |(_, h, d)| (*h, Some(*d)));
                    let short = |s: &str| s.split([' ', ',']).next().unwrap_or("").to_string();
                    let glow = ((self.out_meter.levels()[0].max(self.out_meter.levels()[1]) + 50.0) / 50.0).clamp(0.15, 1.0);
                    let view = StageView {
                        on: !engine.tube_bypass(),
                        enabled: !blind,
                        preset: current,
                        factory: &factory,
                        user: &user,
                        knobs: [
                            KnobView { label: t("Vorstufe", "Preamp"), value: drive, min: -30.0, max: 30.0, default: 0.0, unit: " dB", decimals: 1, tip: t("Eingangspegel der Vorstufe relativ zum Standard. Mehr Pegel, mehr Sättigung. Doppelklick: 0 dB", "Input level of the preamp relative to the default. More level, more saturation. Double-click: 0 dB") },
                            KnobView { label: t("Endstufe", "Amp"), value: stage, min: -30.0, max: 30.0, default: 0.0, unit: " dB", decimals: 1, tip: t("Ansteuerung der Endstufe: mehr Pegel, mehr Sättigung. Doppelklick: 0 dB", "Drive of the output stage: more level, more saturation. Double-click: 0 dB") },
                        ],
                        kind: Kind::Tube { names: [short(&self.preamp), short(&self.output)], glow, thd: thd.map(|d| d), harmonics: harm },
                        editing: self.show_side && self.route == Route::Tube,
                        time,
                    };
                    let out = strips::stage(&mut slot(ui, player::strips::WIDE), height, &view);
                    if out.toggled && !blind {
                        engine.set_tube_bypass(!engine.tube_bypass());
                    }
                    if let Some(v) = out.knobs[0] {
                        engine.set_tube_drive_db(v + default);
                    }
                    if let Some(v) = out.knobs[1] {
                        engine.set_tube_stage_db(v);
                    }
                    if out.edit {
                        edit = Some(Route::Tube);
                    }
                    if let Some(name) = out.preset {
                        self.load_preset(PresetKind::Tube, &name);
                    }
                }
                }
                if plan.loud_eq {
                // EQ (Bass und Höhen) hinter der Röhre, vor der Lautstärke
                if let Ok(engine) = &self.engine {
                    let e = engine.eq();
                    let view = strips::EqView { settings: e.settings, enabled: !blind, rate: e.rate, editing: self.show_side && self.route == Route::Eq };
                    let out = strips::eq(&mut slot(ui, player::strips::NARROW), height, &view);
                    if out.toggled && !blind {
                        engine.set_eq_on(!e.settings.on);
                    }
                    if let Some(x) = out.bass {
                        engine.set_eq_bass(x);
                    }
                    if let Some(x) = out.treble {
                        engine.set_eq_treble(x);
                    }
                    if let Some(x) = out.air {
                        engine.set_eq_air(x);
                    }
                    if out.edit {
                        edit = Some(Route::Eq);
                    }
                }
                }
                // Lautstärke (wie bisher)
                self.volume_strip(&mut slot(ui, player::fader::WIDTH));
                if plan.loud_eq {
                // Loudness hinter der Lautstärke
                if let Ok(engine) = &self.engine {
                    let l = engine.loudness();
                    let view = strips::LoudView {
                        on: l.on,
                        enabled: !blind,
                        level_db: l.level_db,
                        ref_db: l.ref_db + l.offset_db,
                        offset_db: l.offset_db,
                        strength: l.strength,
                        cap_db: l.cap_db,
                        gains: l.gains,
                        rate: l.rate,
                        flash: self.loud_flash_at.is_some_and(|t| t.elapsed().as_secs_f32() < 0.6),
                        editing: self.show_side && self.route == Route::Loudness,
                    };
                    let out = strips::loudness(&mut slot(ui, player::strips::LOUD_WIDTH), height, &view);
                    if out.toggled && !blind {
                        engine.set_loudness_on(!l.on);
                    }
                    if let Some(x) = out.strength {
                        engine.set_loudness_strength(x);
                    }
                    if let Some(x) = out.cap {
                        engine.set_loudness_cap(x);
                    }
                    if let Some(x) = out.offset {
                        engine.set_loudness_offset(x);
                    }
                    if out.reference {
                        engine.request_loudness_reference();
                        self.loud_flash_at = Some(std::time::Instant::now());
                    }
                    if self.loud_flash_at.is_some_and(|t| t.elapsed().as_secs_f32() < 0.6) {
                        ui.ctx().request_repaint_after(std::time::Duration::from_millis(50));
                    }
                    if out.edit {
                        edit = Some(Route::Loudness);
                    }
                }
                }
                if plan.limiter {
                // Limiter hinter der Lautstärke
                if let Ok(engine) = &self.engine {
                    let on = engine.out_limiter();
                    let levels = self.out_meter.levels();
                    let view = strips::LimiterView {
                        on,
                        reduction: self.limiter_gr,
                        levels,
                        overs: self.limiter_over_at.is_some_and(|t| t.elapsed().as_secs_f32() < 1.5),
                        ceiling: engine.limiter_ceiling(),
                        release: engine.limiter_release(),
                    };
                    let out = strips::limiter(&mut slot(ui, player::strips::NARROW), height, &view);
                    if out.toggled {
                        engine.set_out_limiter(!on);
                    }
                    if let Some(c) = out.ceiling {
                        engine.set_limiter_ceiling((c * 10.0).round() / 10.0);
                    }
                    if let Some(r) = out.release {
                        engine.set_limiter_release(r.round());
                    }
                }
                }
            }
        });
        if let Some(route) = edit {
            // Gleicher Reiter schon offen: noch einmal klappt das Klang-Panel ein
            if self.show_side && self.route == route && self.tab == Tab::Sound {
                self.show_side = false;
            } else {
                self.show_side = true;
                self.route = route;
                self.tab = Tab::Sound;
            }
        }
        match transport_act {
            Some(TransportAct::Prev) => self.prev(),
            Some(TransportAct::PlayPause) => self.play_pause(),
            Some(TransportAct::Next) => self.next(),
            Some(TransportAct::Repeat) => self.repeat = self.repeat.next(),
            Some(TransportAct::Shuffle) => self.shuffle = !self.shuffle,
            Some(TransportAct::PureDirect) => self.toggle_pure_direct(),
            None => {}
        }
    }

    /// Lautstärke, Mute und Balance mit Stereo-Pegel.
    fn volume_strip(&mut self, ui: &mut egui::Ui) {
        let Ok(engine) = &self.engine else { return };
        let mut state = player::fader::State { db: engine.volume_db(), muted: engine.muted(), balance: engine.balance() };
        if player::fader::show(ui, &mut state, &self.out_meter) {
            engine.set_volume_db(state.db);
            engine.set_muted(state.muted);
            engine.set_balance(state.balance);
        }
        self.fader = state;
    }

    /// Unten: die Warteschlange, also die Titel, die nacheinander gespielt werden.
    fn queue_list(&mut self, ui: &mut egui::Ui) -> Option<browse_ui::Action> {
        use browse_ui::Action;
        use player::queue_monitor::{queue, QueueAct, QueueView};
        let playing = self.current.is_some() && self.engine.as_ref().is_ok_and(|e| !e.is_paused());
        let album_on = self.use_album(ui.ctx());
        let view = QueueView {
            tracks: &self.tracks,
            current: self.current,
            marked: self.last_track,
            failed: &self.failed,
            scroll_to: if self.scroll_to_last { self.last_track } else { None },
            playing,
            current_left: if self.current.is_some() { (self.duration() - self.position()).max(0.0) } else { 0.0 },
            reserve: if album_on { player::strips::ALBUM_WIDTH + player::strips::GAP } else { 0.0 },
        };
        let act = queue(ui, &view, &mut self.queue_state);
        // Der Album-Streifen steht rechts neben der Warteschlange, bündig mit deren Oberkante
        if let (true, Some(q)) = (album_on, self.queue_state.rect) {
            let at = egui::Rect::from_min_size(egui::pos2(q.right() + player::strips::GAP, q.top()), egui::vec2(player::strips::ALBUM_WIDTH, player::strips::HEIGHT));
            let view = player::strips::AlbumView { cover: self.album.cover.as_ref(), loading: self.album.job.is_some(), summary: &self.album.summary };
            player::strips::album(&mut ui.new_child(egui::UiBuilder::new().max_rect(at)), player::strips::HEIGHT, &view);
            self.album_rect = Some(at);
        }
        if self.scroll_to_last && (self.last_track.is_none() || !self.tracks.is_empty()) {
            self.scroll_to_last = false;
        }
        match act? {
            QueueAct::Start(i) => {
                self.start_track(i);
                None
            }
            QueueAct::Remove(i) => Some(Action::Remove(i)),
            QueueAct::Move(from, to) => Some(Action::Move(from, to)),
            QueueAct::Open => Some(Action::Open),
            QueueAct::Save => Some(Action::Save),
            QueueAct::Clear => Some(Action::Clear),
        }
    }

    /// Rechts: Klang in drei Reitern.
    fn side_panel(&mut self, ui: &mut egui::Ui) {
        if !self.show_side || self.engine.is_err() {
            return;
        }
        let total = ui.ctx().content_rect().width();
        let default = (total * 0.32).clamp(260.0, 360.0);
        egui::Panel::right("sound").default_size(default).size_range(240.0..=(total * 0.6).max(260.0)).show(ui, |ui| {
            ui.add_space(4.0);
            self.route_switch(ui);
            ui.add_space(4.0);
            ui.horizontal_wrapped(|ui| {
                for (tab, label) in [(Tab::Sound, t("Klang", "Sound")), (Tab::Details, t("Feinheiten", "Details")), (Tab::Test, t("Hörtest", "Listening test"))] {
                    if ui.selectable_label(self.tab == tab, label).clicked() {
                        self.tab = tab;
                    }
                }
            });
            ui.separator();
            egui::ScrollArea::vertical().auto_shrink(false).show(ui, |ui| match self.tab {
                Tab::Sound => self.tab_sound(ui),
                Tab::Details => self.tab_details(ui),
                Tab::Test => self.tab_test(ui),
            });
        });
    }

    /// Umschalter der Strecke über den Reitern: Platte (vorn im Signalweg) oder Röhre. Der Punkt zeigt, ob die
    /// Strecke eingeschaltet ist, die Farbe gehört zur Strecke (Platte türkis, Röhre indigo).
    fn route_switch(&mut self, ui: &mut egui::Ui) {
        let Ok(engine) = &self.engine else { return };
        let entries = [
            (Route::Phono, t("Platte", "Vinyl"), !engine.phono_bypass(), player::theme::teal()),
            (Route::Tube, t("Röhre", "Tube"), !engine.tube_bypass(), player::theme::accent()),
            (Route::Eq, "EQ", engine.eq().settings.on, player::theme::coral()),
            (Route::Loudness, "Loudness", engine.loudness_on(), player::theme::gold()),
        ];
        // Vier nebeneinander brauchen Platz; im schmalen Panel zwei Reihen zu zweit, sonst ragt alles rechts hinaus
        let per_row = if ui.available_width() < 320.0 { 2 } else { 4 };
        let width = (ui.available_width() - (per_row - 1) as f32 * ui.spacing().item_spacing.x) / per_row as f32;
        for row in entries.chunks(per_row) {
            ui.horizontal(|ui| {
                for &(route, label, on, color) in row {
                    let selected = self.route == route;
                    let mut job = egui::text::LayoutJob::default();
                    let dot = if on { color } else { ui.visuals().weak_text_color() };
                    let font = egui::FontId::proportional(15.0);
                    job.append("● ", 0.0, egui::TextFormat { font_id: font.clone(), color: dot, ..Default::default() });
                    let text_color = if selected { ui.visuals().strong_text_color() } else { ui.visuals().text_color() };
                    job.append(label, 0.0, egui::TextFormat { font_id: font, color: text_color, ..Default::default() });
                    let tip = match route {
                        Route::Phono => t("Einstellungen der Phonostrecke (Schallplatte). Sie sitzt im Signalweg vor der Röhre. Der Punkt: an oder aus.", "Settings of the phono chain (vinyl record). It sits ahead of the tube in the signal path. The dot: on or off."),
                        Route::Tube => t("Einstellungen der Röhrenstrecke: Vorstufe, Endstufe, Lautsprecher. Der Punkt: an oder aus.", "Settings of the tube chain: preamp, output stage, speaker. The dot: on or off."),
                        Route::Eq => t("Klangregler mit Bass und Höhen, hinter der Röhre und vor der Lautstärke. Der Punkt: an oder aus.", "Tone control with bass and treble, after the tube and before the volume. The dot: on or off."),
                        Route::Loudness => t("Adaptive Loudness hinter der Lautstärke: hebt Bass und Höhen an, wenn es leiser ist als bei der Referenz. Der Punkt: an oder aus.", "Adaptive loudness after the volume: raises bass and treble when it is quieter than at the reference. The dot: on or off."),
                        // Steht in der Zeile darunter
                        Route::Room => "",
                    };
                    let mut button = egui::Button::new(job).selected(selected);
                    if selected {
                        button = button.stroke(egui::Stroke::new(2.0, color));
                    }
                    if ui.add_sized([width, 28.0], button).on_hover_text(tip).clicked() {
                        self.route = route;
                    }
                }
            });
        }
        // Die Raumkorrektur in eigener Zeile: fünf Tasten nebeneinander wären zu eng
        let room_on = engine.room().on;
        let selected = self.route == Route::Room;
        let color = player::theme::teal();
        let dot = if room_on { color } else { ui.visuals().weak_text_color() };
        let text_color = if selected { ui.visuals().strong_text_color() } else { ui.visuals().text_color() };
        let mut job = egui::text::LayoutJob::default();
        let font = egui::FontId::proportional(15.0);
        job.append("● ", 0.0, egui::TextFormat { font_id: font.clone(), color: dot, ..Default::default() });
        job.append(t("Raumkorrektur", "Room correction"), 0.0, egui::TextFormat { font_id: font, color: text_color, ..Default::default() });
        let mut button = egui::Button::new(job).selected(selected);
        if selected {
            button = button.stroke(egui::Stroke::new(2.0, color));
        }
        let tip = t("Fünf Filter gegen Raumresonanzen, am Ende der Kette, dazu rosa Rauschen zum Suchen. Der Punkt: an oder aus.", "Five filters against room resonances, at the end of the chain, plus pink noise for finding them. The dot: on or off.");
        if ui.add_sized([ui.available_width(), 28.0], button).on_hover_text(tip).clicked() {
            self.route = Route::Room;
        }
        ui.add_space(2.0);
        let color = match self.route { Route::Phono => player::theme::teal(), Route::Tube => player::theme::accent(), Route::Eq => player::theme::coral(), Route::Loudness => player::theme::gold(), Route::Room => player::theme::teal() };
        let (rect, _) = ui.allocate_exact_size(egui::vec2(ui.available_width(), 2.0), egui::Sense::hover());
        ui.painter().rect_filled(rect, 1.0, color);
    }

    /// Reiter Klang: Preset-Block der gewählten Strecke, darunter die Regler.
    fn tab_sound(&mut self, ui: &mut egui::Ui) {
        match self.route {
            Route::Phono => self.preset_block(ui, PresetKind::Phono),
            Route::Tube => self.preset_block(ui, PresetKind::Tube),
            Route::Eq | Route::Loudness | Route::Room => {}
        }
        match self.route {
            Route::Tube => self.tab_sound_tube(ui),
            Route::Phono => self.tab_sound_phono(ui),
            Route::Eq => self.tab_sound_eq(ui),
            Route::Loudness => self.tab_sound_loudness(ui),
            Route::Room => self.tab_sound_room(ui),
        }
    }

    /// Reiter Feinheiten der gewählten Strecke.
    fn tab_details(&mut self, ui: &mut egui::Ui) {
        match self.route {
            Route::Tube => self.tab_details_tube(ui),
            Route::Phono => self.tab_details_phono(ui),
            Route::Eq => self.tab_details_eq(ui),
            Route::Loudness => self.tab_details_loudness(ui),
            Route::Room => self.tab_details_room(ui),
        }
    }

    /// EQ, Reiter Klang: Bass, Höhen und die Eckfrequenzen.
    fn tab_sound_eq(&mut self, ui: &mut egui::Ui) {
        let Ok(engine) = &self.engine else { return };
        let e = engine.eq().settings;
        ui.add_space(6.0);
        if !e.on {
            ui.colored_label(ui.visuals().warn_fg_color, t("Der EQ ist aus. Oben im Streifen einschalten.", "The EQ is off. Switch it on in the strip."));
            ui.add_space(4.0);
        }
        hint(ui, t(
            "Ein einfacher Klangregler wie bei einem Stereo-Vollverstärker: Bass und Höhen, jeweils bis ±10 dB mit sanfter Flanke. In der Mitte oder bei Aus geht das Signal unverändert durch.",
            "A simple tone control like on a stereo integrated amplifier: bass and treble, each up to ±10 dB with a gentle slope. At the centre or when off the signal passes unchanged.",
        ));
        ui.add_space(6.0);
        player::theme::heading(ui, t("Regler", "Controls"));
        ui.label(t("Bass", "Bass"));
        let mut bass = e.bass_db;
        if wide_slider(ui, egui::Slider::new(&mut bass, -player::eq::RANGE_DB..=player::eq::RANGE_DB).suffix(" dB").fixed_decimals(1)).on_hover_text(t("Tiefen anheben oder absenken. 0 dB: gerade", "Raise or lower the lows. 0 dB: flat")).changed() {
            engine.set_eq_bass(bass);
        }
        ui.label(t("Höhen", "Treble"));
        let mut treble = e.treble_db;
        if wide_slider(ui, egui::Slider::new(&mut treble, -player::eq::RANGE_DB..=player::eq::RANGE_DB).suffix(" dB").fixed_decimals(1)).on_hover_text(t("Höhen anheben oder absenken. 0 dB: gerade", "Raise or lower the highs. 0 dB: flat")).changed() {
            engine.set_eq_treble(treble);
        }
        ui.label("Air");
        let mut air = e.air_db;
        if wide_slider(ui, egui::Slider::new(&mut air, 0.0..=player::eq::AIR_MAX_DB).suffix(" dB").fixed_decimals(1))
            .on_hover_text(t("Sehr flache Höhenanhebung nach dem Vorbild des Air Bands vom Maag EQ4, nur anheben, bis +17 dB. 0 dB: aus", "Very gentle treble lift modelled on the Air Band of the Maag EQ4, boost only, up to +17 dB. 0 dB: off"))
            .changed()
        {
            engine.set_eq_air(air);
        }
        ui.horizontal(|ui| {
            ui.label(t("Air-Ecke", "Air corner"));
            egui::ComboBox::from_id_salt("air_corner")
                .selected_text(format!("{} kHz", e.air_hz / 1000.0))
                .show_ui(ui, |ui| {
                    for c in player::eq::AIR_CORNERS {
                        if ui.selectable_label(c == e.air_hz, format!("{} kHz", c / 1000.0)).clicked() {
                            engine.set_eq_air_hz(c);
                        }
                    }
                });
        });
        ui.add_space(8.0);
        player::theme::heading(ui, t("Eckfrequenzen", "Corner frequencies"));
        hint(ui, t(
            "Ab wo der Bass anhebt oder absenkt, und ab wo die Höhen. Vorbild sind die Angaben der Harman-Kardon-Verstärker (Bass 200 oder 400 Hz, Höhen 2 oder 6 kHz); hier stufenlos.",
            "From where the bass lifts or cuts, and from where the treble does. The figures of Harman Kardon amplifiers (bass 200 or 400 Hz, treble 2 or 6 kHz) are the model; here continuously adjustable.",
        ));
        ui.label(t("Bass ab", "Bass from"));
        let mut bass_hz = e.bass_hz;
        if wide_slider(ui, egui::Slider::new(&mut bass_hz, player::eq::BASS_HZ_RANGE.0..=player::eq::BASS_HZ_RANGE.1).suffix(" Hz").fixed_decimals(0)).on_hover_text(t("Eckfrequenz des Basses. Standard 200 Hz", "Corner frequency of the bass. Default 200 Hz")).changed() {
            engine.set_eq_bass_hz(bass_hz);
        }
        ui.label(t("Höhen ab", "Treble from"));
        let mut treble_hz = e.treble_hz;
        if wide_slider(ui, egui::Slider::new(&mut treble_hz, player::eq::TREBLE_HZ_RANGE.0..=player::eq::TREBLE_HZ_RANGE.1).suffix(" Hz").fixed_decimals(0)).on_hover_text(t("Eckfrequenz der Höhen. Standard 6000 Hz", "Corner frequency of the treble. Default 6000 Hz")).changed() {
            engine.set_eq_treble_hz(treble_hz);
        }
        ui.add_space(6.0);
        if ui.button(t("Zurücksetzen", "Reset")).on_hover_text(t("Bass, Höhen und Air auf 0 dB, Eckfrequenzen auf 200 Hz, 6 kHz und 40 kHz (Air)", "Bass, treble and air to 0 dB, corner frequencies to 200 Hz, 6 kHz and 40 kHz (air)")).clicked() {
            engine.set_eq_bass(0.0);
            engine.set_eq_treble(0.0);
            engine.set_eq_air(0.0);
            engine.set_eq_air_hz(player::eq::DEFAULT_AIR_HZ);
            engine.set_eq_bass_hz(player::eq::DEFAULT_BASS_HZ);
            engine.set_eq_treble_hz(player::eq::DEFAULT_TREBLE_HZ);
        }
    }

    /// EQ, Reiter Feinheiten.
    fn tab_details_eq(&mut self, ui: &mut egui::Ui) {
        let Ok(engine) = &self.engine else { return };
        let e = engine.eq().settings;
        hint(ui, t("Der EQ sitzt hinter der Röhre und vor der Lautstärke, wie der Klangregler eines Verstärkers.", "The EQ sits after the tube and before the volume, like the tone control of an amplifier."));
        ui.add_space(6.0);
        player::theme::heading(ui, t("Ausgang", "Output"));
        let mut on = e.on;
        if ui.checkbox(&mut on, "EQ").on_hover_text(t("Bass und Höhen. Aus: unverändert.", "Bass and treble. Off: unchanged.")).changed() {
            engine.set_eq_on(on);
        }
        ui.add_space(6.0);
        hint(ui, &tf!(
            "Filter: Tiefen-Shelf {} Hz ({} dB), Höhen-Shelf {} Hz ({} dB), Güte 0,5. Air: vier flache Höhenfilter, zusammen eine sehr sanfte Anhebung bis zur Ecke.",
            "Filters: low shelf {} Hz ({} dB), high shelf {} Hz ({} dB), Q 0.5. Air: four gentle high shelves, together a very soft lift up to the corner.",
            format!("{:.0}", e.bass_hz),
            format!("{:+.1}", e.bass_db).replace('-', "−"),
            format!("{:.0}", e.treble_hz),
            format!("{:+.1}", e.treble_db).replace('-', "−")
        ));
    }

    /// Loudness, Reiter Klang: Referenz, Stärke, Grenze und Glättung.
    fn tab_sound_loudness(&mut self, ui: &mut egui::Ui) {
        let Ok(engine) = &self.engine else { return };
        let l = engine.loudness();
        ui.add_space(6.0);
        if !l.on {
            ui.colored_label(ui.visuals().warn_fg_color, t("Loudness ist aus. Oben im Streifen einschalten.", "Loudness is off. Switch it on in the strip."));
            ui.add_space(4.0);
        }
        hint(ui, t(
            "Bei leiser Wiedergabe hört das Ohr Bass und hohe Höhen schwächer. Diese Stufe misst den Pegel hinter der Lautstärke und hebt beides gerade so an, dass der Klang wie bei der Referenz bleibt (Kurven gleicher Lautstärke, ISO 226). Lauter als die Referenz bleibt sie neutral.",
            "At low volume the ear hears bass and high treble weaker. This stage measures the level after the volume and raises both just enough that the sound stays as it is at the reference (equal-loudness contours, ISO 226). Louder than the reference it stays neutral.",
        ));
        ui.add_space(6.0);
        player::theme::heading(ui, t("Referenz", "Reference"));
        hint(ui, t(
            "Stell die Lautstärke ein, bei der es für dich richtig klingt, und drück den Knopf, während Musik läuft. Dieser Pegel gilt als 80 phon.",
            "Set the volume where it sounds right to you and press the button while music is playing. That level counts as 80 phon.",
        ));
        ui.horizontal(|ui| {
            if ui.add_enabled(l.level_db.is_some(), egui::Button::new(t("Referenz setzen", "Set reference"))).on_hover_text(t("Der jetzt gemessene Pegel wird zur Referenz", "The level measured now becomes the reference")).clicked() {
                engine.request_loudness_reference();
                self.loud_flash_at = Some(std::time::Instant::now());
            }
            if ui.button(t("Zurücksetzen", "Reset")).on_hover_text(t("Referenz auf −24 dBFS (Standard), Offset auf 0", "Reference to −24 dBFS (default), offset to 0")).clicked() {
                engine.set_loudness_ref(player::loudness::DEFAULT_REF_DB);
                engine.set_loudness_offset(0.0);
            }
        });
        let measured = l.level_db.map_or("–".to_string(), |x| format!("{x:.1}").replace('-', "−"));
        let phon = l.level_db.map_or("–".to_string(), |x| format!("{:.0}", (player::loudness::REF_PHON + (x - l.ref_db - l.offset_db).min(0.0)).max(player::loudness::MIN_PHON)));
        ui.label(tf!(
            "Referenz {} dBFS · gemessen {} dBFS · am Ohr {} phon",
            "Reference {} dBFS · measured {} dBFS · at the ear {} phon",
            format!("{:.1}", l.ref_db).replace('-', "−"),
            measured,
            phon
        ));
        ui.add_space(8.0);
        player::theme::heading(ui, t("Wirkung", "Effect"));
        ui.label(t("Stärke", "Strength"));
        let mut strength = l.strength * 100.0;
        if wide_slider(ui, egui::Slider::new(&mut strength, 0.0..=150.0).suffix(" %").fixed_decimals(0))
            .on_hover_text(t("100 % folgt den Kurven gleicher Lautstärke ganz. Für Musik sind sie nur eine Näherung; darunter wirkt es dezenter, darüber kräftiger.", "100 % follows the equal-loudness contours fully. For music they are only an approximation; below it acts more subtly, above it more strongly."))
            .changed()
        {
            engine.set_loudness_strength(strength / 100.0);
        }
        ui.label(t("Grenze der Basswinkung", "Limit of the bass boost"));
        let mut cap = l.cap_db;
        if wide_slider(ui, egui::Slider::new(&mut cap, player::loudness::CAP_RANGE.0..=player::loudness::CAP_RANGE.1).suffix(" dB").fixed_decimals(0))
            .on_hover_text(t("Die Kurven verlangen bei sehr leisem Pegel sehr viel Bass. Hier wird die Anhebung gedeckelt; die Höhen bekommen höchstens knapp die Hälfte.", "At very low levels the contours ask for a lot of bass. The boost is capped here; the treble gets at most about half."))
            .changed()
        {
            engine.set_loudness_cap(cap);
        }
        ui.label(t("Offset (von Hand)", "Offset (manual)"));
        let mut offset = l.offset_db;
        let (omin, omax) = player::loudness::OFFSET_RANGE;
        if wide_slider(ui, egui::Slider::new(&mut offset, omin..=omax).suffix(" dB").fixed_decimals(1))
            .on_hover_text(t("Verschiebt die Referenz von Hand, statt sie mit „Referenz setzen“ zu messen. Positiv: schon leise Stücke werden mehr angehoben; negativ: weniger. „Referenz setzen“ stellt den Offset auf 0 zurück.", "Shifts the reference by hand instead of measuring it with “Set reference”. Positive: pieces that are already quiet are raised more; negative: less. “Set reference” resets the offset to 0."))
            .changed()
        {
            engine.set_loudness_offset(offset);
        }
        ui.label(t("Glättung der Pegelmessung", "Smoothing of the level measurement"));
        let mut smooth = l.smooth_s;
        if wide_slider(ui, egui::Slider::new(&mut smooth, player::loudness::SMOOTH_RANGE.0..=player::loudness::SMOOTH_RANGE.1).logarithmic(true).suffix(" s").fixed_decimals(0))
            .on_hover_text(t("Zeitkonstante der Messung. Kurz: folgt schnell, kann bei leisen Stellen pumpen. Lang: ruhig, braucht nach einem Titelwechsel länger.", "Time constant of the measurement. Short: follows quickly, may pump on quiet passages. Long: calm, takes longer after a track change."))
            .changed()
        {
            engine.set_loudness_smooth(smooth);
        }
        ui.add_space(6.0);
        hint(ui, t(
            "Die Kurven gelten für reine Töne und junge Hörer; für Musik sind sie eine Näherung, im Bass streuen die Messungen stark. Darum gibt es Stärke und Grenze. Ob es dir besser gefällt, zeigt der Vergleich: Stufe an und aus bei gleicher Lautstärke.",
            "The contours apply to pure tones and young listeners; for music they are an approximation, and the measurements scatter strongly in the bass. That is why there are strength and limit. Whether you like it better shows in the comparison: stage on and off at the same volume.",
        ));
    }

    /// Loudness, Reiter Feinheiten: Schalter in Signalreihenfolge.
    fn tab_details_loudness(&mut self, ui: &mut egui::Ui) {
        let Ok(engine) = &self.engine else { return };
        let l = engine.loudness();
        hint(ui, t("Die Loudness sitzt am Ende der Kette: hinter Platte, Röhre, Lautsprecher und Lautstärke, vor dem Limiter.", "The loudness sits at the end of the chain: after vinyl, tube, speaker and volume, ahead of the limiter."));
        ui.add_space(6.0);
        player::theme::heading(ui, t("Ausgang", "Output"));
        let mut on = l.on;
        if ui.checkbox(&mut on, t("Adaptive Loudness", "Adaptive loudness")).on_hover_text(t("Tiefen- und Höhenanhebung nach dem gemessenen Pegel. Aus: unverändert.", "Bass and treble boost according to the measured level. Off: unchanged.")).changed() {
            engine.set_loudness_on(on);
        }
        ui.add_space(6.0);
        hint(ui, &tf!(
            "Filter: Tiefen-Shelf 120 Hz ({} dB), Glocke 3,5 kHz ({} dB), Höhen-Shelf 7 kHz ({} dB).",
            "Filters: low shelf 120 Hz ({} dB), bell 3.5 kHz ({} dB), high shelf 7 kHz ({} dB).",
            format!("{:+.1}", l.gains.low).replace('-', "−"),
            format!("{:+.1}", l.gains.mid).replace('-', "−"),
            format!("{:+.1}", l.gains.high).replace('-', "−")
        ));
    }

    /// Phonostrecke, Reiter Klang: Tonabnehmer und sein Abschluss (Last).
    fn tab_sound_phono(&mut self, ui: &mut egui::Ui) {
        let Ok(engine) = &self.engine else { return };
        ui.add_space(6.0);
        if engine.phono_bypass() {
            ui.colored_label(ui.visuals().warn_fg_color, t("Vinyl Stage ist aus. Oben einschalten, um etwas zu hören.", "Vinyl Stage is off. Switch it on at the top to hear something."));
            ui.add_space(4.0);
        }
        hint(ui, t("Die Datei gilt als digitaler Master. Die Strecke bildet nach, was bei einer Schallplatte dazwischen passiert, und sitzt vor der Röhre. Hier stehen die beiden Grundentscheidungen, alles Weitere (Mastering, Plattenposition, Abschluss, Eigenheiten) im Reiter Feinheiten.", "The file counts as the digital master. The chain models what happens in between on a record, ahead of the tube. The two basic choices are here; everything else (mastering, record position, termination, quirks) is in the Details tab."));
        ui.add_space(6.0);
        player::theme::heading(ui, t("Tonabnehmer", "Cartridge"));
        let mut index = engine.phono_cartridge_index();
        let list = phono_dsp::cartridges();
        egui::ComboBox::from_id_salt("cartridge").selected_text(i18n::name(&list[index].name)).width(ui.available_width() - 8.0).show_ui(ui, |ui| {
            for (i, c) in list.iter().enumerate() {
                ui.selectable_value(&mut index, i, i18n::name(&c.name)).on_hover_text(i18n::text(&c.name, &c.description));
            }
        });
        if index != engine.phono_cartridge_index() {
            engine.set_phono_cartridge(index);
        }
        let spec = engine.phono_cartridge();
        hint(ui, &i18n::text(&spec.name, &spec.description));

        ui.add_space(8.0);
        player::theme::heading(ui, t("Nadel und Rille", "Stylus and groove"));
        let mut stylus = engine.phono_stylus_index();
        egui::ComboBox::from_id_salt("stylus").selected_text(i18n::name(&phono_dsp::styli()[stylus].name)).width(ui.available_width() - 8.0).show_ui(ui, |ui| {
            for (i, st) in phono_dsp::styli().iter().enumerate() {
                ui.selectable_value(&mut stylus, i, i18n::name(&st.name)).on_hover_text(i18n::text(&st.name, &st.description));
            }
        });
        if stylus != engine.phono_stylus_index() {
            engine.set_phono_stylus(stylus);
        }
        let st = engine.phono_stylus();
        hint(ui, &i18n::text(&st.name, &st.description));
    }

    /// Schwelle des Mastering-Limiters (Reiter Feinheiten, unter dem Schalter).
    fn phono_limiter_control(ui: &mut egui::Ui, engine: &Engine) {
        ui.add_enabled_ui(engine.phono_feature(PhonoFeature::MasteringLimiter), |ui| {
            ui.label(t("Limiter-Schwelle", "Limiter threshold"));
            let mut lim = engine.phono_limiter();
            if wide_slider(ui, egui::Slider::new(&mut lim, -12.0..=0.0).suffix(" dB").fixed_decimals(1))
                .on_hover_text(t("Ab dieser Spitzenhöhe wird das Signal vor dem Schneiden begrenzt. Eine Schallplatte hat etwa 70 dB Dynamik, die CD über 90 dB.", "From this peak level the signal is limited before cutting. A record has about 70 dB of dynamic range, a CD over 90 dB."))
                .changed()
            {
                engine.set_phono_limiter(lim);
            }
        });
    }

    /// Regler für den Pegel einer Störung (Reiter Feinheiten, unter dem Schalter; grau, wenn der Schalter aus ist).
    fn phono_level_control(ui: &mut egui::Ui, engine: &Engine, feature: PhonoFeature, level: PhonoLevel, label: &str, tip: &str) {
        ui.add_enabled_ui(engine.phono_feature(feature), |ui| {
            ui.label(label);
            let (lo, hi) = level.range();
            let mut v = engine.phono_level(level);
            let slider = egui::Slider::new(&mut v, lo..=hi);
            let slider = match level {
                PhonoLevel::RumbleDb | PhonoLevel::NoiseDb => slider.suffix(" dB").fixed_decimals(0),
                PhonoLevel::WowPercent => slider.suffix(" %").fixed_decimals(2),
                PhonoLevel::CracklePerSecond => slider.suffix(" /s").fixed_decimals(1),
                PhonoLevel::WarpMm => slider.suffix(" mm").fixed_decimals(1),
                PhonoLevel::ArmMassG => slider.suffix(" g").fixed_decimals(0),
                PhonoLevel::Compliance => slider.suffix(" µm/mN").fixed_decimals(0),
            };
            let room = if level == PhonoLevel::Compliance { 120.0 } else { 80.0 };
            if slider_with_room(ui, slider, room).on_hover_text(tip).changed() {
                engine.set_phono_level(level, v);
            }
        });
    }

    /// Grenzfrequenz des Bassmonos (Reiter Feinheiten, unter dem Schalter).
    fn phono_bass_control(ui: &mut egui::Ui, engine: &Engine) {
        ui.add_enabled_ui(engine.phono_feature(PhonoFeature::BassMono), |ui| {
            ui.label(t("Bass mono unterhalb von", "Bass mono below"));
            let mut bass = engine.phono_bass_mono();
            if wide_slider(ui, egui::Slider::new(&mut bass, 60.0..=300.0).suffix(" Hz").fixed_decimals(0))
                .on_hover_text(t("Unter dieser Frequenz wird nur noch das Gleichtaktsignal geschnitten, denn gegenphasiger Bass lenkt die Nadel senkrecht aus.", "Below this frequency only the common-mode signal is cut, because anti-phase bass moves the stylus vertically."))
                .changed()
            {
                engine.set_phono_bass_mono(bass);
            }
        });
    }

    /// Plattenposition (Reiter Feinheiten, unter der Abtastverzerrung).
    fn phono_position_control(ui: &mut egui::Ui, engine: &Engine) {
        let st = engine.phono_stylus();
        ui.label(t("Plattenposition", "Record position"));
        let mut pos = engine.phono_position();
        // Kurzer Wert im Regler (breiter als etwa 80 Punkte würde das Panel aufweiten); Einzelheiten stehen darunter.
        let fmt_pos = |v: f64, _: std::ops::RangeInclusive<usize>| format!("{:.0} mm", phono_dsp::groove::groove_radius_mm(v));
        let r = wide_slider(ui, egui::Slider::new(&mut pos, 0.0..=1.0).custom_formatter(fmt_pos));
        if r.on_hover_text(t("Wo die Nadel auf der Platte läuft: außen läuft die Rille schnell (etwa 51 cm/s), innen langsam (etwa 21 cm/s). Innen verzerrt die Nadel stärker, besonders bei hohen Tönen.", "Where the stylus runs on the record: the groove moves fast on the outside (about 51 cm/s) and slowly on the inside (about 21 cm/s). The stylus distorts more on the inside, especially at high tones.")).changed() {
            engine.set_phono_position(pos);
        }
        let side = if pos < 0.02 { t(" (äußerste Rille)", " (outermost groove)") } else if pos > 0.98 { t(" (innerste Rille)", " (innermost groove)") } else { "" };
        hint(ui, &tf!("Rillenradius {} mm, Bahngeschwindigkeit {} cm/s{side}.", "Groove radius {} mm, groove speed {} cm/s{side}.", i18n::num(phono_dsp::groove::groove_radius_mm(pos as f64), 0), i18n::num(phono_dsp::groove::groove_speed(pos as f64) * 100.0, 0)));
        let hd2 = phono_dsp::groove::tracing_hd2(st.radius_um * 1e-6, phono_dsp::groove::CART_REF_VELOCITY, 5000.0, phono_dsp::groove::groove_speed(engine.phono_position() as f64)) * 100.0;
        hint(ui, &tf!("Abtastverzerrung (zweite Oberwelle) bei 5 kHz und 5 cm/s: etwa {} %.", "Tracing distortion (second harmonic) at 5 kHz and 5 cm/s: about {} %.", i18n::num(hd2, if hd2 < 1.0 { 2 } else { 1 })));
    }

    /// Eingangskapazität der Röhrenvorstufe in pF, die zur eingestellten Last dazukommt.
    fn preamp_pf(engine: &Engine) -> f64 {
        if engine.phono_feature(PhonoFeature::InputCapacitance) { engine.phono_preamp().input_capacitance_pf() } else { 0.0 }
    }

    /// Ob der MC-Übertrager im Signalweg liegt.
    fn transformer_active(engine: &Engine) -> bool {
        engine.phono_step_up() != StepUp::None && engine.phono_cartridge().kind == phono_dsp::Kind::Mc
    }

    /// MC-Übertrager: Verhältnis und, wenn er wirkt, seine Eigenheiten (Reiter Feinheiten).
    fn phono_transformer_controls(ui: &mut egui::Ui, engine: &Engine) {
        let name = |s: StepUp| match s {
            StepUp::None => t("Ideal (ohne Nachbildung)", "Ideal (not modelled)").to_string(),
            s => format!("1:{:.0}", s.ratio()),
        };
        let spec = engine.phono_cartridge();
        let mc = spec.kind == phono_dsp::Kind::Mc;
        let mut step_up = engine.phono_step_up();
        ui.add_enabled_ui(mc, |ui| {
            egui::ComboBox::from_id_salt("phono_sut").selected_text(name(step_up)).width(ui.available_width() - 8.0).show_ui(ui, |ui| {
                for s in StepUp::ALL {
                    ui.selectable_value(&mut step_up, s, name(s));
                }
            });
        });
        if step_up != engine.phono_step_up() {
            engine.set_phono_step_up(step_up);
        }
        if !mc {
            hint(ui, t("Nur für MC-Tonabnehmer. Ein MM braucht keinen Übertrager.", "For MC cartridges only. An MM cartridge needs no transformer."));
            return;
        }
        if step_up == StepUp::None {
            hint(ui, t("Der MC wird so gerechnet, als säße ein idealer Übertrager vor der Vorstufe.", "The MC cartridge is computed as if an ideal transformer sat in front of the phono stage."));
            return;
        }
        let ohm = step_up.reflected_ohm();
        hint(ui, &tf!("Er hebt die kleine MC-Spannung auf das Niveau eines MM-Eingangs. Der Tonabnehmer sieht als Abschluss 47 kΩ/n², hier {} Ω; der Regler „Lastwiderstand“ ruht. Ein größeres Verhältnis bringt weniger Rauschen, aber mehr Aussteuerung und Kernverzerrung.", "It raises the small MC voltage to the level of an MM input. The cartridge sees 47 kΩ/n² as its load, here {} Ω; the “load resistance” slider rests. A higher ratio gives less noise but more drive and core distortion.", i18n::num(ohm, 0)));
        ui.add_space(2.0);
        Self::phono_feature_box(
            ui,
            engine,
            PhonoFeature::TransformerResponse,
            t("Bandgrenzen des Übertragers", "Bandwidth of the transformer"),
            t("Abfall im Tiefbass und Verhalten an der oberen Grenze", "Roll-off in the deep bass and behaviour at the upper limit"),
            t("Unten begrenzt die Induktivität der Primärwicklung, oben Streuinduktivität und Kapazitäten. Ein niederohmiger Tonabnehmer hebt die Höhen leicht an, ein hochohmiger an 1:30 verliert sie (Werte angenommen).", "The inductance of the primary winding limits the bottom, leakage inductance and capacitances the top. A low-impedance cartridge lifts the treble slightly, a high-impedance one at 1:30 loses it (assumed values)."),
        );
        Self::phono_feature_box(
            ui,
            engine,
            PhonoFeature::TransformerCore,
            t("Kernverzerrung", "Core distortion"),
            t("Der Eisenkern ist bei tiefen Tönen nicht linear", "The iron core is not linear at low notes"),
            t("Ungerade Oberwellen, die zu tiefen Frequenzen, hohen Pegeln und großem Verhältnis stark zunehmen. Oberhalb von 100 Hz praktisch unhörbar.", "Odd harmonics that grow strongly towards low frequencies, high levels and a high ratio. Practically inaudible above 100 Hz."),
        );
    }

    /// Bauart der Phonovorstufe und, bei Röhren, ihre Eigenheiten (Reiter Feinheiten).
    fn phono_preamp_controls(ui: &mut egui::Ui, engine: &Engine) {
        let name = |p: PhonoPreamp| match p {
            PhonoPreamp::Ideal => t("Ideal (rechnerisch)", "Ideal (mathematical)"),
            PhonoPreamp::TubePassive => t("Röhre, passive RIAA", "Tube, passive RIAA"),
            PhonoPreamp::TubeFeedback => t("Röhre, RIAA in der Gegenkopplung", "Tube, RIAA in the feedback"),
            PhonoPreamp::Transistor => t("Transistor", "Transistor"),
        };
        let mut preamp = engine.phono_preamp();
        egui::ComboBox::from_id_salt("phono_preamp").selected_text(name(preamp)).width(ui.available_width() - 8.0).show_ui(ui, |ui| {
            for p in PhonoPreamp::ALL {
                ui.selectable_value(&mut preamp, p, name(p));
            }
        });
        if preamp != engine.phono_preamp() {
            engine.set_phono_preamp(preamp);
        }
        hint(ui, match preamp {
            PhonoPreamp::Ideal => t("Die Entzerrung wird genau gerechnet, ohne Verstärkerstufen.", "The equalisation is computed exactly, without amplifier stages."),
            PhonoPreamp::TubePassive => t("Zwei Trioden, dazwischen das Entzerrnetzwerk aus Widerständen und Kondensatoren mit Normwerten. Die Kurve liegt wenige Zehntel dB neben RIAA.", "Two triodes with the equalisation network of standard-value resistors and capacitors between them. The curve is a few tenths of a dB off RIAA."),
            PhonoPreamp::TubeFeedback => t("Das Netzwerk führt vom Ausgang auf die erste Röhre zurück. Das senkt den Klirr, die Kurve fällt aber im Tiefbass etwas ab (etwa −0,7 dB bei 40 Hz).", "The network feeds back from the output to the first tube. This lowers distortion, but the curve drops a little in the deep bass (about −0.7 dB at 40 Hz)."),
            PhonoPreamp::Transistor => t("Zwei Transistoren an 24 V mit der Entzerrung in der Gegenkopplung. Sehr nah an RIAA und fast ohne Klirr, dafür weniger Aussteuerungsreserve: etwa das Zehnfache der Vollaussteuerung, laute Knackser werden beschnitten.", "Two transistors on 24 V with the equalisation in the feedback. Very close to RIAA with almost no distortion, but less headroom: about ten times full scale, loud clicks get clipped."),
        });
        if preamp == PhonoPreamp::Ideal {
            return;
        }
        let transistor = preamp == PhonoPreamp::Transistor;
        ui.add_space(2.0);
        Self::phono_feature_box(
            ui,
            engine,
            PhonoFeature::InputCapacitance,
            t("Eingangskapazität der Vorstufe", "Input capacitance of the preamp"),
            t("Die erste Stufe belastet den Tonabnehmer zusätzlich", "The first stage loads the cartridge in addition"),
            &tf!("Die erste Stufe wirkt wie ein weiterer Kondensator am Tonabnehmer, hier {} pF zusätzlich zur eingestellten Lastkapazität. Beim MM sinkt dadurch die Höhenresonanz, bei der Röhre deutlich, beim Transistor kaum.", "The first stage acts like another capacitor on the cartridge, here {} pF on top of the set load capacitance. With MM this lowers the treble resonance, clearly with tubes, hardly with transistors.", i18n::num(preamp.input_capacitance_pf(), 0)),
        );
        Self::phono_feature_box(
            ui,
            engine,
            PhonoFeature::PreampNoise,
            t("Rauschen der Vorstufe", "Preamp noise"),
            t("Rauschen der ersten Stufe", "Noise of the first stage"),
            if transistor { t("Etwa 0,8 µV am Eingang (Annahme), rund 88 dB unter Vollaussteuerung. Die Entzerrung hebt den tiefen Anteil an.", "About 0.8 µV at the input (assumption), some 88 dB below full scale. The equalisation lifts the low part.") } else { t("Etwa 1,5 µV am Eingang (Annahme), rund 80 dB unter Vollaussteuerung. Die Entzerrung hebt den tiefen Anteil an.", "About 1.5 µV at the input (assumption), some 80 dB below full scale. The equalisation lifts the low part.") },
        );
        Self::phono_feature_box(
            ui,
            engine,
            PhonoFeature::PreampDistortion,
            t("Verzerrung der Vorstufe", "Preamp distortion"),
            t("Gekrümmte Kennlinie und Aussteuerungsgrenze", "Curved characteristic and overload limit"),
            if transistor { t("Bei normalen Pegeln praktisch keine Oberwellen; weit darüber begrenzt die Versorgungsspannung hart. Aus: die Stufen verstärken gerade und unbegrenzt.", "Practically no harmonics at normal levels; far above them the supply voltage limits hard. Off: the stages amplify linearly without limit.") } else { t("Vor allem die zweite Oberwelle, bei normalen Pegeln unter 1 %. Aus: die Röhren verstärken gerade.", "Mainly the second harmonic, below 1 % at normal levels. Off: the tubes amplify linearly.") },
        );
    }

    /// Abschluss mit Last (Reiter Feinheiten, unter der Resonanz).
    fn phono_load_controls(ui: &mut egui::Ui, engine: &Engine) {
        let spec = engine.phono_cartridge();
        let index = engine.phono_cartridge_index();

        let mc = spec.kind == phono_dsp::Kind::Mc;
        hint(
            ui,
            if mc {
                t("Beim MC wirkt die Last praktisch nur auf den Pegel, der hier auf 1 kHz abgeglichen wird; der Frequenzgang bleibt flach.", "With an MC cartridge the load practically only affects the level, which is matched at 1 kHz here; the frequency response stays flat.")
            } else {
                t("Beim MM bilden Spule und Kabelkapazität einen Schwingkreis: mehr Kapazität senkt die Resonanz und hebt sie an, ein kleinerer Lastwiderstand dämpft sie.", "With an MM cartridge the coil and the cable capacitance form a resonant circuit: more capacitance lowers and strengthens the resonance, a smaller load resistance damps it.")
            },
        );
        let (mut ohm, mut pf) = engine.phono_load();
        let (o, p) = (spec.load_ohm_range(), spec.load_pf_range());
        let fmt_ohm = |v: f64, _: std::ops::RangeInclusive<usize>| if v >= 1000.0 { format!("{} kΩ", i18n::num(v / 1000.0, if v >= 10_000.0 { 0 } else { 1 })) } else { format!("{v:.0} Ω") };
        let transformer = Self::transformer_active(engine);
        ui.add_enabled_ui(!transformer, |ui| {
            ui.label(t("Lastwiderstand", "Load resistance"));
            let r_ohm = wide_slider(ui, egui::Slider::new(&mut ohm, o.0 as f32..=o.1 as f32).logarithmic(true).custom_formatter(fmt_ohm));
            r_ohm.on_hover_text(t("Widerstand am Eingang der Phonovorstufe. MM üblich 47 kΩ", "Resistance at the input of the phono stage. Usual for MM: 47 kΩ"));
        });
        let mut cap_changed = false;
        ui.add_enabled_ui(!mc, |ui| {
            ui.label(t("Lastkapazität (Kabel und Eingang)", "Load capacitance (cable and input)"));
            let r = wide_slider(ui, egui::Slider::new(&mut pf, p.0 as f32..=p.1 as f32).logarithmic(true).suffix(" pF"));
            cap_changed = r.on_hover_text(t("Kapazität von Kabel und Eingang zusammen. Üblich 100 bis 300 pF", "Capacitance of cable and input together. Usual: 100 to 300 pF")).changed();
        });
        let (o_now, p_now) = engine.phono_load();
        if ohm != o_now || (cap_changed && pf != p_now) {
            engine.set_phono_load(ohm, if cap_changed { pf } else { p_now });
        }
        if ui.button(t("Standard-Last", "Default load")).clicked() {
            engine.set_phono_cartridge(index);
        }
        // Berechnete Resonanz (Nennwerte, ohne Streuung)
        let parts = phono_dsp::cartridge::CartridgeParts { l: spec.inductance_h, r: spec.resistance_ohm, c: (engine.phono_load().1 as f64 + Self::preamp_pf(engine)) * 1e-12 };
        let load = engine.phono_load().0 as f64;
        let text = if transformer {
            tf!("Mit Übertrager ist der Abschluss {} Ω.", "With the transformer the load is {} Ω.", i18n::num(engine.phono_step_up().reflected_ohm(), 0))
        } else if mc {
            t("Resonanz weit über dem Hörbereich.", "Resonance far above the audible range.").to_string()
        } else {
            match phono_dsp::cartridge::peak_hz(&parts, load) {
                Some(hz) => tf!("Resonanz mit Überhöhung bei {} kHz.", "Resonance peak at {} kHz.", i18n::num(hz / 1000.0, 1)),
                None => tf!("Keine Überhöhung; Eigenfrequenz {} kHz, gedämpft.", "No peak; natural frequency {} kHz, damped.", i18n::num(phono_dsp::cartridge::resonance_hz(&parts, load) / 1000.0, 1)),
            }
        };
        hint(ui, &text);
    }

    /// Phonostrecke, Reiter Feinheiten: Eigenheiten in Signalreihenfolge, jede einzeln abschaltbar.
    fn tab_details_phono(&mut self, ui: &mut egui::Ui) {
        let Ok(engine) = &self.engine else { return };
        hint(ui, t("Eigenheiten einer Schallplatte, in der Reihenfolge des Signals. Jede lässt sich einzeln ausschalten. Zuletzt kommen die Störungen.", "Quirks of a record, in signal order. Each can be switched off individually. Disturbances come last."));
        ui.add_space(6.0);

        player::theme::heading(ui, t("Bauteilstreuung (alle Teile)", "Component tolerance (all parts)"));
        hint(ui, t("Gilt für beide Strecken: Jeder Kanal bekommt leicht andere Werte, bei der Platte für Spule, Kabelkapazität und die Bauteile der Entzerrung. 0 % = alle Teile genau gleich.", "Applies to both chains: each channel gets slightly different values, on the record side for coil, cable capacitance and the parts of the equalisation. 0 % = all parts exactly equal."));
        Self::tolerance_controls(ui, &mut self.tolerance, &mut self.seed, &mut self.pending_circuit);
        ui.add_space(4.0);

        player::theme::heading(ui, t("Schneiden (Mastering)", "Cutting (mastering)"));
        Self::phono_feature_box(
            ui,
            engine,
            PhonoFeature::MasteringLimiter,
            t("Limiter vor dem Schneiden", "Limiter before cutting"),
            t("Spitzen werden auf die Schwelle begrenzt (Reiter Klang)", "Peaks are limited to the threshold (Sound tab)"),
            t("Beim Mastering einer Platte werden Spitzen begrenzt, damit die Nadel in der Rille bleibt; die Dynamik liegt bei etwa 70 dB (phys.org, Sound on Sound). Aus: keine Begrenzung.", "When a record is mastered, peaks are limited so that the stylus stays in the groove; the dynamic range is about 70 dB (phys.org, Sound on Sound). Off: no limiting."),
        );
        Self::phono_limiter_control(ui, engine);
        Self::phono_feature_box(
            ui,
            engine,
            PhonoFeature::BassMono,
            t("Bass mono", "Bass mono"),
            t("Gegenphasiger Bass unter der Grenzfrequenz wird entfernt", "Anti-phase bass below the cut-off is removed"),
            t("Gegenphasiger Bass lenkt die Nadel senkrecht aus und kostet viel Platz in der Rille; deshalb wird er beim Schneiden meist mono gemacht (Grenzfrequenz im Reiter Klang, Standard 150 Hz als Annahme). Aus: der Bass bleibt stereo.", "Anti-phase bass moves the stylus vertically and uses a lot of room in the groove; it is therefore usually made mono when cutting (cut-off in the Sound tab, default 150 Hz as an assumption). Off: the bass stays stereo."),
        );
        Self::phono_bass_control(ui, engine);
        Self::phono_feature_box(
            ui,
            engine,
            PhonoFeature::VerticalLimit,
            t("Begrenzung der senkrechten Auslenkung", "Vertical displacement limit"),
            t("Gegenphasige Anteile werden weich begrenzt, wenn die Auslenkung zu groß wird", "Anti-phase content is softly limited when the displacement gets too large"),
            t("Der Unterschied beider Kanäle lenkt die Nadel senkrecht aus; der senkrechte Schneidwinkel begrenzt den Pegel (Frayne und Davis, Bastiaans). Hier wird die Auslenkung weich auf 30 µm begrenzt (Annahme). Betrifft vor allem lauten, tiefen Gegenphasen-Bass. Aus: keine Begrenzung.", "The difference between the channels moves the stylus vertically; the vertical cutting angle limits the level (Frayne and Davis, Bastiaans). Here the displacement is softly limited to 30 µm (assumption). Mostly affects loud, deep anti-phase bass. Off: no limit."),
        );
        ui.add_space(4.0);

        player::theme::heading(ui, t("Rille und Nadel", "Groove and stylus"));
        Self::phono_feature_box(
            ui,
            engine,
            PhonoFeature::TracingDistortion,
            t("Abtastverzerrung", "Tracing distortion"),
            t("Die Rundung der Nadel kann sehr feinen Rillenwellen nicht ganz folgen", "The rounding of the stylus cannot follow very fine groove waves exactly"),
            t("Die Nadel hat einen Radius und folgt der Rille nicht Punkt für Punkt. Das ergibt vor allem zweite Oberwellen und Mischtöne, wächst mit Frequenz und Pegel und ist zur Plattenmitte hin stärker (Plattenposition, Nadelform im Reiter Klang). Aus: die Nadel folgt der Rille ideal.", "The stylus has a radius and does not follow the groove point by point. This mostly gives second harmonics and intermodulation, grows with frequency and level and is stronger towards the record centre (record position and stylus shape in the Sound tab). Off: the stylus follows the groove ideally."),
        );
        Self::phono_position_control(ui, engine);
        ui.add_space(4.0);

        player::theme::heading(ui, t("Tonabnehmer", "Cartridge"));
        Self::phono_feature_box(
            ui,
            engine,
            PhonoFeature::Crosstalk,
            t("Übersprechen", "Crosstalk"),
            t("Ein Teil jedes Kanals gelangt in den anderen (Grafik rechts unten)", "Part of each channel reaches the other (graph at the bottom right)"),
            t("Die Kanäle der Schallplatte sind nur bis etwa 30 dB getrennt (phys.org), zu hohen Tönen hin weniger. Die Werte stehen im Tonabnehmer (Annahmen für 1 kHz und 10 kHz). Aus: perfekte Trennung.", "The channels of a record are only separated by about 30 dB (phys.org), less towards high tones. The values are set per cartridge (assumptions for 1 kHz and 10 kHz). Off: perfect separation."),
        );
        Self::phono_feature_box(
            ui,
            engine,
            PhonoFeature::CartridgeDistortion,
            t("Klirr des Tonabnehmers", "Cartridge distortion"),
            t("Verzerrung im Generator selbst, gerade oder ungerade Oberwellen je nach Typ", "Distortion in the generator itself, even or odd harmonics depending on the type"),
            t("Die meisten Tonabnehmer erzeugen etwa ein halbes Prozent, vor allem zweite Oberwelle (Hi-Fi World misst insgesamt etwa 1 %). Der Typ „MM, ungerade Oberwellen“ klirrt dagegen erst oberhalb von etwa 10 cm/s, mit dritter Oberwelle (Stereophile). Aus: der Generator ist linear.", "Most cartridges produce about half a percent, mainly second harmonic (Hi-Fi World measures about 1 % in total). The type “MM, odd harmonics”, on the other hand, only distorts above about 10 cm/s, with third harmonic (Stereophile). Off: the generator is linear."),
        );
        Self::phono_feature_box(
            ui,
            engine,
            PhonoFeature::CartridgeResonance,
            t("Resonanz mit Last", "Resonance with load"),
            t("Induktivität der Spule gegen Lastwiderstand und Kabelkapazität", "Coil inductance against load resistance and cable capacitance"),
            t("Die Spule des MM-Tonabnehmers bildet mit Lastwiderstand und Kapazität ein Tiefpassfilter mit Resonanz: eine Anhebung im oberen Bereich und darüber ein Abfall. Aus: Frequenzgang des Tonabnehmers flach.", "The coil of an MM cartridge forms a low-pass with resonance together with the load resistance and capacitance: a lift in the upper range and a fall above it. Off: the cartridge frequency response is flat."),
        );
        Self::phono_load_controls(ui, engine);
        Self::phono_feature_box(
            ui,
            engine,
            PhonoFeature::TonearmResonance,
            t("Tonarmresonanz", "Tonearm resonance"),
            t("Arm und Nadelaufhängung schwingen als Feder und Masse, meist um 10 Hz", "Arm and stylus suspension swing as spring and mass, usually around 10 Hz"),
            t("Die Masse von Arm und Tonabnehmer federt auf der Nadelaufhängung. An der Resonanz wird alles sehr Tiefe (Plattenschlag, Rumpeln) verstärkt, darunter folgt der Arm der Rille und das Signal fällt ab. Zu hören ist davon kaum etwas, der Infraschall läuft aber in die Röhrenstrecke und belastet dort den Ausgangsübertrager. Die Dämpfung (Güte 2,5) ist eine Annahme. Aus: idealer Arm.", "The mass of arm and cartridge rests on the spring of the stylus suspension. At the resonance everything very low (warp, rumble) is amplified, below it the arm follows the groove and the signal falls off. Hardly any of it is audible, but the infrasound goes into the tube chain and loads the output transformer there. The damping (Q 2.5) is an assumption. Off: ideal arm."),
        );
        Self::phono_level_control(ui, engine, PhonoFeature::TonearmResonance, PhonoLevel::ArmMassG, t("Effektive Masse (Arm und Tonabnehmer)", "Effective mass (arm and cartridge)"), t("Leichte Arme etwa 8 bis 12 g, schwere über 20 g", "Light arms about 8 to 12 g, heavy ones over 20 g"));
        Self::phono_level_control(ui, engine, PhonoFeature::TonearmResonance, PhonoLevel::Compliance, t("Nachgiebigkeit der Nadel", "Stylus compliance"), t("Weich (hoch) oder hart (niedrig) aufgehängte Nadel; übliche Werte 8 bis 30 µm/mN", "Softly (high) or stiffly (low) suspended stylus; usual values 8 to 30 µm/mN"));
        if engine.phono_feature(PhonoFeature::TonearmResonance) {
            let f0 = phono_dsp::arm::resonance_hz(engine.phono_level(PhonoLevel::ArmMassG) as f64, engine.phono_level(PhonoLevel::Compliance) as f64);
            ui.label(egui::RichText::new(tf!("Resonanz bei etwa {f0:.1} Hz", "Resonance at about {f0:.1} Hz")).weak());
        }
        ui.add_space(4.0);

        player::theme::heading(ui, t("Laufwerk und Rille (Störungen)", "Turntable and groove (disturbances)"));
        hint(ui, t("Diese Störungen sind anfangs an und lassen sich einzeln ausschalten. Sie werden vor der Entzerrung eingespeist, wie in der Rille, deshalb hebt die Entzerrung Tiefes an und dämpft Höhen. Pegel und Dichte sind Annahmen.", "These disturbances are on at first and can be switched off individually. They are fed in before the equalisation, as in the groove, so the equalisation lifts the lows and attenuates the highs. Levels and density are assumptions."));
        Self::phono_feature_box(
            ui,
            engine,
            PhonoFeature::Warp,
            t("Plattenschlag", "Record warp"),
            t("Die Platte ist wellig, die Nadel hebt und senkt sich mit der Drehung", "The record is warped, the stylus rises and falls with the rotation"),
            t("Keine Platte liegt ganz eben. Das ergibt sehr tiefe Signale (ab 0,56 Hz), vor allem senkrecht, also gegenphasig in den Kanälen. Hörbar ist das kaum; die Tonarmresonanz verstärkt die Anteile nahe 10 Hz, und die Membranen der Tieftöner würden sich sichtbar bewegen. Die Form der Welle hängt am Startwert. Die Höhe ist eine Annahme.", "No record is perfectly flat. This gives very low signals (from 0.56 Hz), mainly vertical, that is, out of phase between the channels. It is hardly audible; the tonearm resonance amplifies the parts near 10 Hz, and woofer cones would visibly move. The shape of the wave depends on the seed. The height is an assumption."),
        );
        Self::phono_level_control(ui, engine, PhonoFeature::Warp, PhonoLevel::WarpMm, t("Höhe der Welle", "Height of the warp"), t("Höhe der Grundwelle, eine sichtbar wellige Platte hat etwa 1 mm", "Height of the fundamental wave, a visibly warped record has about 1 mm"));
        Self::phono_feature_box(
            ui,
            engine,
            PhonoFeature::Rumble,
            t("Rumpeln", "Rumble"),
            t("Tiefes Rauschen von Lager und Motor", "Low noise from bearing and motor"),
            t("Das Laufwerk überträgt tiefe Geräusche in die Nadel. Sie liegen unter etwa 40 Hz, werden von der Entzerrung um bis zu 19 dB angehoben und sind oft mehr zu fühlen als zu hören. Etwa ein Drittel ist in beiden Kanälen gleich. Der Pegel ist vor der Entzerrung angegeben.", "The turntable passes low noises into the stylus. They lie below about 40 Hz, are lifted by up to 19 dB by the equalisation and are often felt more than heard. About a third is the same in both channels. The level is given before the equalisation."),
        );
        Self::phono_level_control(ui, engine, PhonoFeature::Rumble, PhonoLevel::RumbleDb, t("Rumpelpegel", "Rumble level"), t("Effektivwert vor der Entzerrung, 0 dB = Vollaussteuerung", "RMS before the equalisation, 0 dB = full scale"));
        Self::phono_feature_box(
            ui,
            engine,
            PhonoFeature::WowFlutter,
            t("Gleichlauf (Wow und Flutter)", "Speed stability (wow and flutter)"),
            t("Die Geschwindigkeit des Plattentellers schwankt, und mit ihr die Tonhöhe", "The platter speed varies, and with it the pitch"),
            t("Wow ist das langsame Schwanken im Takt der Drehung (0,56 Hz bei 33⅓ min⁻¹, dazu die Exzentrizität der Platte), Flutter ein schnelleres, zufälliges Zittern um 8 Hz. Der Betrag ist die größte Abweichung der Geschwindigkeit; übliche Plattenspieler liegen bei 0,05 bis 0,2 %. Beide Kanäle schwanken gleich.", "Wow is the slow variation in time with the rotation (0.56 Hz at 33⅓ rpm, plus the eccentricity of the record), flutter a faster, random tremor around 8 Hz. The amount is the largest deviation of speed; typical turntables are at 0.05 to 0.2 %. Both channels vary alike."),
        );
        Self::phono_level_control(ui, engine, PhonoFeature::WowFlutter, PhonoLevel::WowPercent, t("Abweichung", "Deviation"), t("Größte Abweichung der Geschwindigkeit", "Largest deviation of speed"));
        Self::phono_feature_box(
            ui,
            engine,
            PhonoFeature::Crackle,
            t("Knistern", "Crackle"),
            t("Zufällige Impulse durch Staub und Kratzer", "Random impulses from dust and scratches"),
            t("Einzelne Impulse mit sehr unterschiedlicher Lautstärke (30 dB Spanne), mal links, mal rechts, mal in beiden Kanälen. Sie entstehen vor der Entzerrung; daher bleibt ein weicher Schlag statt eines hellen Knackens. Die Zufallsfolge hängt am Startwert („Würfeln“ in der Bauteilstreuung).", "Single impulses with very different loudness (30 dB range), sometimes left, sometimes right, sometimes in both channels. They arise before the equalisation, so a soft thump remains instead of a bright click. The random sequence depends on the seed (“Re-roll” in the component tolerance)."),
        );
        Self::phono_level_control(ui, engine, PhonoFeature::Crackle, PhonoLevel::CracklePerSecond, t("Dichte (Impulse je Sekunde)", "Density (impulses per second)"), t("Mittlere Zahl der Impulse je Sekunde", "Average number of impulses per second"));
        Self::phono_feature_box(
            ui,
            engine,
            PhonoFeature::GrooveNoise,
            t("Rillenrauschen", "Groove noise"),
            t("Das Rauschen der Rille selbst", "The noise of the groove itself"),
            t("Auch eine saubere Platte rauscht, weil die Nadel die Oberfläche der Rille abtastet. Das Rauschen ist vor der Entzerrung weiß und klingt danach dunkler; die Platte erreicht etwa 70 dB Dynamik (phys.org). Zu etwa 30 % in beiden Kanälen gleich.", "Even a clean record hisses because the stylus follows the surface of the groove. The noise is white before the equalisation and sounds darker afterwards; a record reaches about 70 dB of dynamic range (phys.org). About 30 % is the same in both channels."),
        );
        Self::phono_level_control(ui, engine, PhonoFeature::GrooveNoise, PhonoLevel::NoiseDb, t("Rauschpegel", "Noise level"), t("Effektivwert vor der Entzerrung, 0 dB = Vollaussteuerung", "RMS before the equalisation, 0 dB = full scale"));
        ui.add_space(4.0);

        player::theme::heading(ui, t("MC-Übertrager", "MC step-up transformer"));
        Self::phono_transformer_controls(ui, engine);
        ui.add_space(4.0);

        player::theme::heading(ui, t("Phonovorstufe (RIAA)", "Phono stage (RIAA)"));
        Self::phono_preamp_controls(ui, engine);
        Self::phono_feature_box(
            ui,
            engine,
            PhonoFeature::RiaaTolerance,
            t("Abweichung der Entzerrung", "Equalisation deviation"),
            t("Toleranz der Widerstände und Kondensatoren der RIAA-Entzerrung, in den gebauten Vorstufen auch der Röhren oder Transistoren", "Tolerance of the resistors and capacitors of the RIAA equalisation, in the built preamps also of the tubes or transistors"),
            t("Die Schneidkennlinie ist genau, die Entzerrung besteht aus Bauteilen mit Toleranz (Annahme: Widerstände 1 %, Kondensatoren 3 %). Dadurch bleibt eine kleine Abweichung von der Gegenkurve, je Kanal anders. Aus: Entzerrung exakt.", "The cutting curve is exact, the equalisation consists of parts with tolerance (assumption: resistors 1 %, capacitors 3 %). A small deviation from the counter-curve remains, different per channel. Off: exact equalisation."),
        );
    }

    /// Klang-Presets laden, speichern und löschen (oben im Reiter Klang).
    fn preset_block(&mut self, ui: &mut egui::Ui, kind: PresetKind) {
        let k = kind.index();
        if self.engine.is_err() {
            return;
        }
        player::theme::heading(ui, if kind == PresetKind::Phono { t("Platten-Preset", "Vinyl preset") } else { t("Röhren-Preset", "Tube preset") });
        hint(ui, if kind == PresetKind::Phono { t("Fasst die Einstellungen der Platte unter einem Namen zusammen: Tonabnehmer, Nadel, Last, Mastering, Schalter. Die Röhre bleibt unberührt. Die mitgelieferten sind typische Aufbauten, keine Nachbildungen bestimmter Geräte.", "Combines the settings of the record under one name: cartridge, stylus, load, mastering, switches. The tube stays untouched. The built-in ones are typical set-ups, not copies of specific devices.") } else { t("Fasst alle Einstellungen der Röhre unter einem Namen zusammen: Bausteine, Pegel, Schalter, Streuung, Alter, Kabel, Störungen. Die Platte bleibt unberührt. Die mitgelieferten sind Annäherungen an bekannte Bauarten, keine Nachbildungen bestimmter Geräte.", "Combines all settings of the tube under one name: components, levels, switches, tolerance, age, cable, interference. The record stays untouched. The built-in ones approximate well-known design types, they are not copies of specific devices.") });
        let mut load: Option<String> = None;
        let mut delete: Option<String> = None;
        let current = self.banks[k].current.clone();
        let changed = current.as_ref().is_some_and(|c| self.preset_changed(kind, c));
        let selected = match &current {
            Some(c) if changed => tf!("{} (geändert)", "{} (changed)", i18n::name(c)),
            Some(c) => i18n::name(c),
            None => t("(eigene Einstellung)", "(own setting)").to_string(),
        };
        egui::ComboBox::from_id_salt(("preset", k)).selected_text(selected).width(ui.available_width() - 8.0).show_ui(ui, |ui| {
            for p in &self.banks[k].factory {
                let r = ui.selectable_label(current.as_deref() == Some(p.name.as_str()), i18n::name(&p.name));
                if r.clicked() {
                    load = Some(p.name.clone());
                }
                r.on_hover_text(i18n::text(&p.name, &p.description));
            }
            if !self.banks[k].user.is_empty() {
                ui.separator();
                ui.weak(t("Eigene", "Own"));
                for p in &self.banks[k].user {
                    let r = ui.selectable_label(current.as_deref() == Some(p.name.as_str()), &p.name);
                    if r.clicked() {
                        load = Some(p.name.clone());
                    }
                    if !p.description.is_empty() {
                        r.on_hover_text(&p.description);
                    }
                }
            }
        });
        if let Some(cur) = &current {
            if let Some(p) = self.banks[k].factory.iter().chain(self.banks[k].user.iter()).find(|p| &p.name == cur) {
                let d = i18n::text(&p.name, &p.description);
                if !d.is_empty() {
                    hint(ui, &d);
                }
            }
        }
        ui.horizontal(|ui| {
            if ui.button(t("Speichern unter …", "Save as …")).on_hover_text(t("Die aktuellen Einstellungen dieser Strecke als eigenes Preset ablegen", "Store the current settings of this chain as your own preset")).clicked() {
                self.banks[k].saving = !self.banks[k].saving;
                if self.banks[k].saving && self.banks[k].name.is_empty() {
                    self.banks[k].name = current.clone().filter(|c| self.banks[k].user.iter().any(|p| &p.name == c)).unwrap_or_default();
                }
            }
            let own = current.as_ref().is_some_and(|c| self.banks[k].user.iter().any(|p| &p.name == c));
            ui.add_enabled_ui(own, |ui| {
                if ui.button(t("Löschen", "Delete")).on_hover_text(t("Das gewählte eigene Preset löschen (mitgelieferte lassen sich nicht löschen)", "Delete the selected own preset (built-in ones cannot be deleted)")).clicked() {
                    delete = current.clone();
                }
            });
        });
        let mut save = false;
        if self.banks[k].saving {
            ui.horizontal(|ui| {
                ui.label("Name");
                let r = ui.add(egui::TextEdit::singleline(&mut self.banks[k].name).desired_width(ui.available_width() - 8.0).hint_text(t("z. B. Abendklang", "e.g. Evening sound")));
                if r.changed() {
                    self.banks[k].overwrite = None;
                    self.banks[k].note.clear();
                }
                save = r.lost_focus() && ui.input(|i| i.key_pressed(egui::Key::Enter));
            });
            ui.add(egui::TextEdit::singleline(&mut self.banks[k].desc).desired_width(ui.available_width() - 8.0).hint_text(t("Beschreibung (freiwillig)", "Description (optional)")));
            ui.horizontal(|ui| {
                if ui.button(self.save_label(kind)).clicked() {
                    save = true;
                }
                if ui.button(t("Abbrechen", "Cancel")).clicked() {
                    self.banks[k].saving = false;
                }
            });
        }
        if let Some(n) = load {
            self.load_preset(kind, &n);
        }
        if let Some(n) = delete {
            self.delete_preset(kind, &n);
        }
        if save {
            self.save_preset(kind);
        }
        if !self.banks[k].note.is_empty() {
            hint(ui, &self.banks[k].note.clone());
        }
        ui.add_space(8.0);
        ui.separator();
    }

    fn tab_sound_tube(&mut self, ui: &mut egui::Ui) {
        let Ok(engine) = &self.engine else { return };
        let mut speaker_mix_changed = None;
        if engine.tube_bypass() {
            ui.colored_label(ui.visuals().warn_fg_color, t("Tube Stage ist aus. Oben einschalten, um etwas zu hören.", "Tube Stage is off. Switch it on at the top to hear something."));
            ui.add_space(4.0);
        }
        hint(ui, t("Der Weg des Signals: Vorstufe, Endstufe, Lautsprecher.", "The signal path: preamp, output stage, speaker."));
        for (label, slot) in [(t("Vorstufe", "Preamp"), Slot::Preamp), (t("Endstufe", "Output stage"), Slot::Output), (t("Lautsprecher", "Speaker"), Slot::Speaker)] {
            ui.add_space(6.0);
            ui.strong(label);
            let selected = match slot {
                Slot::Preamp => &mut self.preamp,
                Slot::Output => &mut self.output,
                Slot::Speaker => &mut self.speaker,
            };
            egui::ComboBox::from_id_salt(label).selected_text(i18n::name(selected.as_str())).width(ui.available_width() - 8.0).show_ui(ui, |ui| {
                for section in engine.catalog().sections(slot) {
                    let r = ui.selectable_value(selected, section.name.clone(), i18n::name(&section.name));
                    if r.changed() {
                        self.pending_circuit = true;
                        if slot == Slot::Preamp {
                            self.pending_preamp = true;
                        }
                    }
                    let mut tip = i18n::text(&section.name, &section.description);
                    if slot == Slot::Output {
                        tip.push_str(&tf!("\nAusgangswiderstand: {} Ω", "\nOutput resistance: {} Ω", section.output_resistance));
                    }
                    r.on_hover_text(tip);
                }
            });
            if let Some(sec) = engine.catalog().section(slot, selected) {
                hint(ui, &i18n::text(&sec.name, &sec.description));
            }
            if slot == Slot::Speaker {
                ui.add_space(4.0);
                ui.label(t("Lautsprecher-Mix", "Speaker mix"));
                let mut mix = engine.speaker_mix() * 100.0;
                let slider = egui::Slider::new(&mut mix, 0.0..=100.0).custom_formatter(|v, _| format!("{v:.0} %"));
                let r = wide_slider(ui, slider).on_hover_text(t("0 % = Signal ohne Lautsprecherkurve, 100 % = voller Lautsprecher (Standard). Dazwischen wird übergeblendet, so hörst du, was der Lautsprecher zum Klang beiträgt", "0 % = signal without the speaker curve, 100 % = full speaker (default). In between it is cross-faded, so you hear what the speaker contributes to the sound"));
                if r.changed() {
                    speaker_mix_changed = Some(mix / 100.0);
                }
            }
        }
        if let Some(m) = speaker_mix_changed {
            engine.set_speaker_mix(m);
        }
        ui.add_space(10.0);
        ui.separator();
        player::theme::heading(ui, t("Pegel", "Level"));
        hint(ui, t("Mehr Pegel = mehr Sättigung = mehr Röhrenklang (und Klirr). 0 dB ist sauber.", "More level = more saturation = more tube sound (and distortion). 0 dB is clean."));
        ui.add_enabled_ui(!engine.tube_bypass(), |ui| {
            // Relativ zum Standard der gewählten Vorstufe (0 dB = etwa 0,5 % Klirr bei -6 dBFS).
            let default = engine.catalog().section(Slot::Preamp, &self.preamp).map_or(0.0, |p| p.default_drive_db) as f32;
            ui.label(t("Vorstufe", "Preamp"));
            let mut rel = engine.tube_drive_db() - default;
            let r = wide_slider(ui, egui::Slider::new(&mut rel, -30.0..=30.0).suffix(" dB"));
            if r.on_hover_text(t("Eingangspegel der Vorstufe relativ zum Standard. Mehr Pegel, mehr Sättigung der Vorstufenröhren", "Input level of the preamp relative to the default. More level, more saturation of the preamp tubes")).changed() {
                engine.set_tube_drive_db(rel + default);
            }
            ui.label(t("Endstufe", "Output stage"));
            let mut stage = engine.tube_stage_db();
            let r = wide_slider(ui, egui::Slider::new(&mut stage, -30.0..=30.0).suffix(" dB"));
            if r.on_hover_text(t("Ansteuerung der Endstufe: mehr Pegel, mehr Sättigung der Endröhren", "Drive of the output stage: more level, more saturation of the output tubes")).changed() {
                engine.set_tube_stage_db(stage);
            }
            if ui.button(t("Pegel zurücksetzen", "Reset levels")).clicked() {
                engine.set_tube_drive_db(default);
                engine.set_tube_stage_db(0.0);
            }
        });
    }

    /// Regler der Bauteilstreuung und Knopf „Würfeln“: ein Wert für beide Strecken, sie erscheinen in beiden
    /// Feinheiten-Reitern.
    fn tolerance_controls(ui: &mut egui::Ui, tolerance: &mut f64, seed: &mut u64, pending: &mut bool) {
        let slider = wide_slider(ui, egui::Slider::new(tolerance, 0.0..=1.0).custom_formatter(|v, _| format!("{:.0} %", v * 100.0)));
        slider.clone().on_hover_text(t("Streuung der Bauteile", "Spread of the components"));
        // Neu bauen erst beim Loslassen, damit das Ziehen nicht ständig Kennlinien rechnet.
        if slider.drag_stopped() || (slider.changed() && !slider.dragged()) {
            *pending = true;
        }
        if ui.button(t("Würfeln", "Re-roll")).on_hover_text(t("Anderer Satz Bauteile (Röhren, Widerstände, Kondensatoren, Spulen)", "A different set of components (tubes, resistors, capacitors, coils)")).clicked() {
            *seed = seed.wrapping_mul(6364136223846793005).wrapping_add(1442695040888963407);
            *pending = true;
        }
    }

    /// Eine Eigenschaft der Phonostrecke mit Schalter und Erklärung.
    fn phono_feature_box(ui: &mut egui::Ui, engine: &Engine, feature: PhonoFeature, label: &str, tip: &str, text: &str) {
        let mut on = engine.phono_feature(feature);
        if ui.checkbox(&mut on, label).on_hover_text(tip).changed() {
            engine.set_phono_feature(feature, on);
        }
        hint(ui, text);
    }

    /// Eine Eigenschaft der Schaltung mit Schalter und Erklärung.
    fn feature_box(ui: &mut egui::Ui, engine: &Engine, feature: Feature, label: &str, tip: &str, text: &str) {
        let mut on = engine.feature(feature);
        if ui.checkbox(&mut on, label).on_hover_text(tip).changed() {
            engine.set_feature(feature, on);
        }
        hint(ui, text);
    }

    /// Menü „Optionen“ ganz oben: alles, was für das ganze Programm gilt und in keinem Reiter einer Strecke steht.
    fn global_options(&mut self, ui: &mut egui::Ui) {
        let Ok(engine) = &self.engine else { return };
        ui.set_min_width(360.0);
        player::theme::heading(ui, t("Sparmodus", "Eco mode"));
        let mut eco = engine.eco();
        ui.horizontal(|ui| {
            for (level, de, en, tip_de, tip_en) in [
                (0, "Aus", "Off", "Volle Rechengenauigkeit.", "Full accuracy."),
                (1, "Eco", "Eco", "Die Platte rechnet mit 4× statt 8× Oversampling, die Röhre immer mit 4×. Aus sind Brummen, Mikrofonie und Netzteil-Welligkeit der Röhre sowie die Störungen der Platte (Knistern, Rumpeln, Gleichlauf, Rillenrauschen, Plattenschlag). Spart etwa ein Viertel bis ein Drittel der Rechenlast; der Grundklang bleibt.", "The vinyl stage computes at 4× instead of 8× oversampling, the tube always at 4×. Off are hum, microphonics and supply ripple of the tube and the disturbances of the record (crackle, rumble, wow and flutter, groove noise, warp). Saves about a quarter to a third of the load; the basic sound stays."),
                (2, "Eco+", "Eco+", "Wie Eco, dazu ohne Gegenkopplung der Röhre. Spart noch einmal etwa ein Sechstel, klingt aber hörbar anders: mehr Klirr, weniger Dämpfung des Lautsprechers.", "Like Eco, and also without the tube's negative feedback. Saves another sixth or so, but sounds audibly different: more distortion, less damping of the speaker."),
            ] {
                if ui.selectable_value(&mut eco, level, t(de, en)).on_hover_text(t(tip_de, tip_en)).changed() {
                    engine.set_eco(eco);
                    self.pending_circuit = true;
                }
            }
        });
        hint(ui, t("Schont die CPU (Laptop, Akku): gemessen etwa ein Drittel weniger Rechenschritte bei Eco, knapp die Hälfte bei Eco+. Die Prozentanzeige sinkt dabei kaum, weil der Prozessor dann langsamer taktet; der Gewinn zeigt sich im Stromverbrauch. Die Wahl der Eigenschaften bleibt erhalten und gilt wieder, wenn du den Sparmodus ausschaltest.", "Saves CPU (laptop, battery): measured about a third fewer computing steps with Eco, almost half with Eco+. The percentage display barely drops because the processor then clocks lower; the gain shows in power use. Your choice of features is kept and applies again when you switch eco mode off."));
        ui.add_space(4.0);
        ui.separator();
        player::theme::heading(ui, t("Rechengenauigkeit", "Calculation accuracy"));
        let mut eight = engine.oversampling() == 8;
        let changed = ui
            .add_enabled_ui(eco == 0, |ui| {
                ui.checkbox(&mut eight, t("8-faches Oversampling (statt 4-fach)", "8× oversampling (instead of 4×)"))
                    .on_hover_text(t("Rechnet die Röhrenstufen mit 384 statt 192 kHz bei 48 kHz Wiedergabe. Weniger Aliasing bei harter Übersteuerung, etwa der Gegentakt-Endstufe nahe Vollaussteuerung. Doppelter Rechenaufwand; die Verzögerung bleibt gleich. Die Schaltung wird dafür neu gebaut. Im Sparmodus immer 4-fach.", "Computes the tube stages at 384 instead of 192 kHz for 48 kHz playback. Less aliasing at hard overdrive, for example the push-pull output stage near full scale. Twice the computing effort; the delay stays the same. The circuit is rebuilt for this. Always 4× in eco mode."))
                    .changed()
            })
            .inner;
        if changed {
            engine.set_oversampling(if eight { 8 } else { 4 });
            self.pending_circuit = true;
        }
        hint(ui, t("Bei normalen Pegeln kein hörbarer Unterschied; nur bei lauter Übersteuerung mit hohen Tönen kommen weniger Störlinien.", "No audible difference at normal levels; only with loud overdrive and high tones are there fewer spurious lines."));
        ui.add_space(4.0);

        ui.separator();
        player::theme::heading(ui, t("Anzeige", "Display"));
        hint(ui, t("Am schmalen Griff über den Grafiken und über der Wellenform lässt sich die Höhe ziehen.", "Drag the narrow handle above the graphs and above the waveform to change the height."));
        ui.horizontal(|ui| {
            ui.label(t("Messfenster", "Measuring window"));
            ui.add(egui::DragValue::new(&mut self.integration_s).range(0.1..=1.0).speed(0.01).fixed_decimals(2).suffix(" s"))
                .on_hover_text(t("Länge des Messfensters: Pegelmarken, Spitzenpegel und Klirranzeige werden einmal je Fenster aktualisiert und gelten für die größte Spitze darin", "Length of the measuring window: level marks, peak level and distortion display are updated once per window and apply to the largest peak in it"));
        });
        if let Some(avg) = self.meter.level_db() {
            hint(ui, &tf!("Spitzenpegel {avg:.1} dBFS", "Peak level {avg:.1} dBFS"));
        }

        ui.add_space(4.0);
        ui.horizontal(|ui| {
            use player::theme::Appearance;
            ui.label(t("Erscheinungsbild", "Appearance"));
            for (a, de, en) in [(Appearance::Light, "Hell", "Light"), (Appearance::Dark, "Dunkel", "Dark"), (Appearance::System, "System", "System")] {
                ui.selectable_value(&mut self.appearance, a, t(de, en));
            }
        })
        .response
        .on_hover_text(t("Hell im Stil der TIU-Programme, Dunkel im Stil der ersten Winamp-Version, System folgt der Einstellung des Betriebssystems", "Light in the style of the TIU programs, dark in the style of the first Winamp, System follows the operating system setting"));
        ui.add_space(4.0);
        ui.checkbox(&mut self.genre_column, t("Genre als zusätzliche Spalte (Bibliothek, Server)", "Genre as an extra column (library, server)"))
            .on_hover_text(t("Zeigt statt dreier vier Spalten: Genre, Künstler, Album, Titel. Das Genre kommt aus den Tags der Dateien bzw. vom Server.", "Shows four columns instead of three: genre, artist, album, track. The genre comes from the files' tags or from the server."));

        ui.separator();
        player::theme::heading(ui, t("Ausgang", "Output"));
        let mut trim = engine.out_trim_db();
        let slider = wide_slider(ui, egui::Slider::new(&mut trim, -12.0..=0.0).custom_formatter(|v, _| format!("{:.1} dB", v)));
        slider.clone().on_hover_text(t("Feste Reserve am Ausgang, hinter beiden Strecken und auch im Bypass: so bleibt der Vergleich bei gleicher Lautstärke, und der Limiter muss nie eingreifen.", "Fixed headroom at the output, after both chains and also in bypass: the comparison stays at equal loudness and the limiter never has to work."));
        if slider.changed() {
            engine.set_out_trim_db(trim);
        }
        hint(ui, t("Ausgangsreserve. Gilt für alles gleich (auch Bypass); −5 dB ist die Grundeinstellung. Nur der Gesamtpegel ändert sich, nicht der Klang.", "Output headroom. Applies equally to everything (also bypass); −5 dB is the default. Only the overall level changes, not the sound."));
        ui.add_space(4.0);
        let mut limiter = engine.out_limiter();
        if ui
            .checkbox(&mut limiter, t("True-Peak-Limiter (−0,5 dBTP)", "True-peak limiter (−0.5 dBTP)"))
            .on_hover_text(t("Letzte Stufe vor der Soundkarte. Hält auch die Spitzen zwischen den Abtastwerten unter −0,5 dB, sodass nichts digital übersteuert. Die Lampe oben leuchtet rot, wenn er eingreift. Verzögert den Ton um etwa 5 ms.", "Last stage before the sound card. Keeps even the peaks between the samples below −0.5 dB so that nothing clips digitally. The lamp at the top turns red when it works. Delays the sound by about 5 ms."))
            .changed()
        {
            engine.set_out_limiter(limiter);
        }
        hint(ui, t("Bei normalen Pegeln ohne Wirkung. Nur ausschalten, um das ungebremste Signal zu hören oder zu messen.", "No effect at normal levels. Switch off only to hear or measure the unrestrained signal."));
    }

    /// Reiter „Feinheiten“: alle Eigenheiten echter Geräte, von oben nach unten in Signalreihenfolge,
    /// jede einzeln abschaltbar. Die Bauteilstreuung gilt für alle Teile.
    fn tab_details_tube(&mut self, ui: &mut egui::Ui) {
        let Ok(engine) = &self.engine else { return };
        hint(ui, t("Eigenheiten echter Geräte, in der Reihenfolge des Signals. Jede lässt sich einzeln ausschalten; die Grundeinstellung klingt sauber.", "Quirks of real devices, in signal order. Each can be switched off individually; the default setting sounds clean."));
        ui.add_space(6.0);

        player::theme::heading(ui, t("Bauteilstreuung (alle Teile)", "Component tolerance (all parts)"));
        hint(ui, t("Jeder Kanal bekommt leicht andere Röhren und Bauteilwerte (Röhren, Widerstände, Kondensatoren, Übertrager), wie bei echten Geräten. 0 % = alle Teile genau gleich.", "Each channel gets slightly different tubes and component values (tubes, resistors, capacitors, transformer), as in real devices. 0 % = all parts exactly equal."));
        Self::tolerance_controls(ui, &mut self.tolerance, &mut self.seed, &mut self.pending_circuit);

        ui.add_space(4.0);
        player::theme::heading(ui, t("Röhrenzustand", "Tube condition"));
        hint(ui, t("Alter: Emission und Steilheit der Röhren lassen nach (weniger Verstärkung und Strom, jede Röhre anders, bis zu 6 dB mehr Rauschen). Gilt wie die Streuung nach dem Loslassen. 0 % = alle Röhren neu.", "Age: emission and transconductance of the tubes decline (less gain and current, each tube different, up to 6 dB more noise). Applies after letting go, like the tolerance. 0 % = all tubes new."));
        let age = wide_slider(ui, egui::Slider::new(&mut self.age, 0.0..=1.0).custom_formatter(|v, _| format!("{:.0} %", v * 100.0)));
        age.clone().on_hover_text(t("Röhrenalter: 0 % neu, 100 % am Ende der Lebensdauer", "Tube age: 0 % new, 100 % at the end of life"));
        if age.drag_stopped() || (age.changed() && !age.dragged()) {
            self.pending_circuit = true;
        }
        Self::feature_box(
            ui,
            engine,
            Feature::WarmUp,
            t("Aufwärmphase nach dem Start", "Warm-up after start"),
            t("Nach dem Start steigen Pegel und Verstärkung langsam an (etwa 25 Sekunden), wie bei Röhren, die erst warm werden müssen. Aus: sofort betriebsbereit", "After the start, level and gain rise slowly (about 25 seconds), as with tubes that first have to warm up. Off: ready at once"),
            t("Der Ton beginnt leise und kommt dann herauf. Zählt ab dem Start des Players oder ab „Neu aufwärmen“.", "The sound starts quietly and then comes up. Counts from the start of the player or from “Warm up again”."),
        );
        ui.add_enabled_ui(engine.feature(Feature::WarmUp), |ui| {
            if ui.button(t("Neu aufwärmen", "Warm up again")).on_hover_text(t("Röhren wieder kalt: Die Aufwärmphase beginnt von vorn", "Tubes cold again: the warm-up starts over")).clicked() {
                engine.restart_warmup();
            }
        });

        ui.separator();
        player::theme::heading(ui, t("1  Quelle und Eingang", "1  Source and input"));
        Self::feature_box(
            ui,
            engine,
            Feature::InputNetwork,
            t("Eingangsnetzwerk (Röhrenkapazität)", "Input network (tube capacitance)"),
            t("Quellwiderstand gegen Eingangs- und Millerkapazität der Röhre: ein Tiefpass vor jeder Röhrenstufe", "Source resistance against the input and Miller capacitance of the tube: a low-pass before each tube stage"),
            t("Je höher der Quellwiderstand und die Verstärkung der Stufe, desto früher fallen die Höhen ab.", "The higher the source resistance and the gain of the stage, the earlier the treble rolls off."),
        );
        ui.add_enabled_ui(engine.feature(Feature::InputNetwork), |ui| {
            ui.label(t("Quellwiderstand", "Source resistance"));
            let mut ohm = engine.source_ohm().max(100.0);
            let r = wide_slider(ui, egui::Slider::new(&mut ohm, 100.0..=1.0e6).logarithmic(true).custom_formatter(|v, _| {
                if v >= 1000.0 { format!("{:.0} kΩ", v / 1000.0) } else { format!("{v:.0} Ω") }
            }));
            if r.on_hover_text(t("Widerstand vor der ersten Röhre, zum Beispiel ein Lautstärkesteller. Niedrig: Höhen bleiben. Sehr hoch (hunderte kΩ): Höhen fallen hörbar ab, am stärksten bei der ECC83.", "Resistance in front of the first tube, for example a volume control. Low: the treble stays. Very high (hundreds of kΩ): the treble audibly rolls off, most strongly with the ECC83.")).changed() {
                engine.set_source_ohm(ohm);
            }
        });

        ui.separator();
        player::theme::heading(ui, t("2  Vorstufe", "2  Preamp"));
        Self::feature_box(
            ui,
            engine,
            Feature::CathodeCap,
            t("Kathodenkondensator (wandernder Arbeitspunkt)", "Cathode capacitor (moving operating point)"),
            t("Der Arbeitspunkt wandert mit dem mittleren Pegel und fängt sich nach Pegelsprüngen mit einigen 10 ms wieder", "The operating point moves with the mean level and settles again within some 10 ms after level jumps"),
            t("Die Röhren reagieren leicht auf den Pegelverlauf der Musik.", "The tubes react slightly to the level progression of the music."),
        );
        Self::feature_box(
            ui,
            engine,
            Feature::HeaterHum,
            t("Heizungsbrummen der Eingangsröhre", "Heater hum of the input tube"),
            t("Die Wechselstromheizung koppelt etwas Netzbrummen (Netzfrequenz selbst, nicht die doppelte) auf das Gitter der ersten Röhre", "The AC heater couples some mains hum (the mains frequency itself, not double) onto the grid of the first tube"),
            t("Sehr leises Brummen mit 50 oder 60 Hz, besonders mit hochverstärkenden Röhren (ECC83).", "Very quiet hum at 50 or 60 Hz, especially with high-gain tubes (ECC83)."),
        );
        Self::feature_box(
            ui,
            engine,
            Feature::Microphonics,
            t("Mikrofonie der Eingangsröhre", "Microphonics of the input tube"),
            t("Der Schall der Box lässt die Röhre bei etwa 600 Hz mitschwingen; das Signal gelangt als kleine Spannung an das Gitter zurück", "The sound of the speaker makes the tube vibrate at about 600 Hz; the signal returns to the grid as a small voltage"),
            t("Töne um 600 Hz klingen etwas nach, bei hoher Stärke wird ein Klingeln hörbar. Die Schleife bleibt stabil.", "Tones around 600 Hz ring on a little; at high strength a ringing becomes audible. The loop stays stable."),
        );
        ui.add_enabled_ui(engine.feature(Feature::Microphonics), |ui| {
            ui.label(t("Stärke der Mikrofonie", "Microphonics strength"));
            let mut micro = engine.microphonics();
            let r = wide_slider(ui, egui::Slider::new(&mut micro, 0.0..=1.0).custom_formatter(|v, _| format!("{:.0} %", v * 100.0)));
            if r.on_hover_text(t("Kopplung vom Schall zurück zum Gitter. 100 % klingelt hörbar nach lauten Tönen um 600 Hz.", "Coupling from the sound back to the grid. At 100 % it audibly rings after loud tones around 600 Hz.")).changed() {
                engine.set_microphonics(micro);
            }
        });

        ui.separator();
        player::theme::heading(ui, t("3  Phasenumkehr", "3  Phase inverter"));
        Self::feature_box(
            ui,
            engine,
            Feature::PhaseInverter,
            t("Phasenumkehrstufe (Röhre und Widerstände)", "Phase inverter stage (tube and resistors)"),
            t("Teilt das Signal für die Gegentakt-Endröhren in zwei Phasen: Differenzstufe oder Kathodynstufe, je nach Endstufe. Aus: ideale gegenphasige Ansteuerung", "Splits the signal into two phases for the push-pull output tubes: long-tailed pair or cathodyne, depending on the output stage. Off: ideal anti-phase drive"),
            t("Eigene Verzerrung und leicht ungleiche Phasen (Widerstände und Röhren streuen mit der Bauteilstreuung). Wirkt nur bei Gegentakt-Endstufen mit Phasenumkehr.", "Its own distortion and slightly unequal phases (resistors and tubes vary with the component tolerance). Only acts on push-pull output stages with a phase inverter."),
        );

        ui.separator();
        player::theme::heading(ui, t("4  Endstufe und Netzteil", "4  Output stage and power supply"));
        Self::feature_box(
            ui,
            engine,
            Feature::Sag,
            t("Netzteil-Einbruch (Sag)", "Supply sag"),
            t("Starker Strom lässt die Betriebsspannung der Endstufe absinken, danach erholt sie sich in einigen 10 ms", "Heavy current makes the operating voltage of the output stage drop, then it recovers within some 10 ms"),
            t("Laute Spitzen werden etwas weicher. Wirkt bei Endstufen mit Netzteil-Widerstand (Eintakt, Klasse AB).", "Loud peaks get a little softer. Acts on output stages with a supply resistance (single-ended, class AB)."),
        );
        Self::feature_box(
            ui,
            engine,
            Feature::SupplyRipple,
            t("Brummen aus dem Netzteil (Restwelligkeit)", "Hum from the power supply (ripple)"),
            t("Hinter Ladekondensator und Siebglied bleibt eine Restwelligkeit mit der doppelten Netzfrequenz auf der Betriebsspannung; sie erscheint als leises Brummen am Ausgang", "After the reservoir capacitor and filter a ripple at twice the mains frequency remains on the operating voltage; it appears as a quiet hum at the output"),
            t("Eintakt brummt deutlich mehr als Gegentakt (dort heben sich die Anteile auf). Unabhängig vom Regler Brummen unter Störungen, der Einstreuung von außen.", "Single-ended hums clearly more than push-pull (where the parts cancel). Independent of the Hum control under Interference, which is pickup from outside."),
        );
        ui.add_enabled_ui(engine.feature(Feature::Sag), |ui| {
            let mut shared = engine.shared_supply();
            if ui.checkbox(&mut shared, t("Gemeinsames Netzteil für beide Kanäle", "Shared power supply for both channels")).on_hover_text(t("Ein lauter Kanal zieht die Betriebsspannung auch für den anderen herunter, wie bei einem Stereoverstärker mit einem Netzteil. Aus: jeder Kanal hat sein eigenes.", "A loud channel also pulls down the operating voltage for the other, as in a stereo amplifier with one power supply. Off: each channel has its own.")).changed() {
                engine.set_shared_supply(shared);
            }
            hint(ui, t("Vor allem bei lauten Bässen hörbar.", "Mainly audible with loud bass."));
        });

        ui.separator();
        player::theme::heading(ui, t("5  Ausgangsübertrager", "5  Output transformer"));
        Self::feature_box(
            ui,
            engine,
            Feature::CoreSaturation,
            t("Kernsättigung und Vormagnetisierung", "Core saturation and DC magnetisation"),
            t("Bei tiefen Tönen und großer Aussteuerung sättigt der Eisenkern; beim Eintakt magnetisiert der Anodenstrom ihn vor", "With low tones and large drive the iron core saturates; in single-ended stages the plate current premagnetises it"),
            t("Mehr Klirr im Bass bei hohem Endstufenpegel, beim Eintakt vor allem zweite Oberwelle.", "More distortion in the bass at a high output-stage level, mostly second harmonic in single-ended stages."),
        );
        Self::feature_box(
            ui,
            engine,
            Feature::Resonance,
            t("Höhenresonanz (Streuinduktivität, Wicklungskapazität)", "Treble resonance (leakage inductance, winding capacitance)"),
            t("Eine leichte Überhöhung vor dem Höhenabfall des Übertragers; aus: glatter Abfall", "A slight peak before the treble roll-off of the transformer; off: smooth roll-off"),
            t("Sehr fein; am deutlichsten beim kleinen Übertrager.", "Very subtle; most noticeable with the small transformer."),
        );

        ui.separator();
        player::theme::heading(ui, t("6  Gegenkopplung", "6  Negative feedback"));
        Self::feature_box(
            ui,
            engine,
            Feature::Feedback,
            t("Gegenkopplung (vom Ausgang zurück zur Endstufe)", "Negative feedback (from the output back to the output stage)"),
            t("Ein Teil der Ausgangsspannung wird gegenphasig an den Eingang der Endstufe zurückgeführt. Aus: offene Endstufe", "Part of the output voltage is fed back in anti-phase to the input of the output stage. Off: open-loop output stage"),
            t("Weniger Verzerrung, flacherer Frequenzgang, niedriger Ausgangswiderstand (der Lautsprecher klingt straffer, die Impedanzspitzen färben weniger). Der Pegel bleibt gleich.", "Less distortion, flatter frequency response, lower output resistance (the speaker sounds tighter, impedance peaks colour less). The level stays the same."),
        );
        ui.add_enabled_ui(engine.feature(Feature::Feedback), |ui| {
            ui.label(t("Stärke", "Strength"));
            let mut db = engine.feedback_db();
            let r = wide_slider(ui, egui::Slider::new(&mut db, 0.0..=24.0).suffix(" dB").fixed_decimals(0));
            if r.on_hover_text(t("Stärke der Gegenkopplung. 0 dB: keine. Röhrenverstärker mit wenig (3 bis 8 dB) klingen weicher und gefärbter, mit viel (15 bis 20 dB) sauberer und kontrollierter. Bei Eintaktverstärkern über 10 dB kann der Bass überschwingen.", "Strength of the feedback. 0 dB: none. Tube amplifiers with little (3 to 8 dB) sound softer and more coloured, with a lot (15 to 20 dB) cleaner and more controlled. With single-ended amplifiers above 10 dB the bass can overshoot.")).changed() {
                engine.set_feedback_db(Some(db));
            }
            ui.label(t("Presence", "Presence"));
            let mut presence = engine.presence();
            let r = wide_slider(ui, egui::Slider::new(&mut presence, 0.0..=1.0).custom_formatter(|v, _| if v < 0.005 { t("aus", "off").to_string() } else { format!("{:.0} %", v * 100.0) }));
            if r.on_hover_text(t("Schwächt die Gegenkopplung oberhalb von etwa 4 kHz ab: Die Höhen kommen kräftiger und lebendiger, mit etwas mehr Verzerrung. Bei 100 % bleibt im Hochton ein Fünftel der Gegenkopplung. Wirkt nur bei eingeschalteter Gegenkopplung.", "Weakens the feedback above about 4 kHz: the treble comes through stronger and livelier, with a little more distortion. At 100 % one fifth of the feedback remains in the treble. Only acts when feedback is switched on.")).changed() {
                engine.set_presence(presence);
            }
            ui.add_enabled_ui(!engine.feedback_is_preset(), |ui| {
                if ui.button(t("Wert der Endstufe", "Output stage value")).on_hover_text(t("Zurück auf die Gegenkopplung, mit der die gewählte Endstufe gebaut ist", "Back to the feedback the chosen output stage is built with")).clicked() {
                    engine.set_feedback_db(None);
                }
            });
        });

        ui.separator();
        player::theme::heading(ui, t("7  Lautsprecher", "7  Speaker"));
        hint(ui, t("Die Lautsprecherkurve ist im Reiter „Klang“ über den Lautsprecher-Mix einstellbar (0 % = aus). Die Zweiwege-Box hat eine Frequenzweiche; beide Kanäle sind nie ganz gleich (Bauteilstreuung).", "The speaker curve can be set in the “Sound” tab via the speaker mix (0 % = off). The two-way speaker has a crossover; the two channels are never quite equal (component tolerance)."));
        Self::feature_box(
            ui,
            engine,
            Feature::SpeakerCable,
            t("Lautsprecherkabel", "Speaker cable"),
            t("Das Kabel liegt in Reihe zur Box: Sein Widerstand bildet mit der Impedanz der Box einen weiteren Spannungsteiler, seine Induktivität und Kapazität wirken im Hochton", "The cable is in series with the speaker: its resistance forms another voltage divider with the impedance of the speaker, its inductance and capacitance act in the treble"),
            t("Bei dickem, kurzem Kabel kaum zu hören; dünn oder lang verändert es Bass und Höhen. Das Netzwerk wird gerechnet, nicht der Klang des Kupfers.", "With a thick, short cable hardly audible; thin or long it changes bass and treble. The network is calculated, not the sound of the copper."),
        );
        ui.add_enabled_ui(engine.feature(Feature::SpeakerCable), |ui| {
            let list = &tube_dsp::speaker::CABLES;
            let mut sel = engine.cable();
            egui::ComboBox::from_id_salt("cable").selected_text(i18n::name(list[sel].0)).width(ui.available_width() - 8.0).show_ui(ui, |ui| {
                for (i, (name, _)) in list.iter().enumerate() {
                    ui.selectable_value(&mut sel, i, i18n::name(name));
                }
            });
            if sel != engine.cable() {
                engine.set_cable(sel);
            }
        });

        ui.separator();
        player::theme::heading(ui, t("8  Störungen", "8  Interference"));
        hint(ui, t("Brummen und Rauschen gibt es nur mit Röhrenklang. Ganz links = aus.", "Hum and noise only exist with tube sound. Far left = off."));
        let mut changed = false;
        let off = player::engine::OFF_DB;
        for (label, value, tip) in [
            (t("Brummen", "Hum"), &mut self.hum_db, t("Netzbrummen (doppelte Netzfrequenz dominiert), beide Kanäle fast gleich", "Mains hum (twice the mains frequency dominates), both channels almost equal")),
            (t("Rauschen", "Noise"), &mut self.noise_db, t("Röhrenrauschen aus weißem und rosa Anteil, je Kanal unabhängig", "Tube noise from a white and a pink part, independent per channel")),
        ] {
            ui.label(label);
            let mut v = *value;
            let slider = egui::Slider::new(&mut v, off..=-40.0)
                .custom_formatter(move |x, _| if x as f32 <= off + 0.5 { t("aus", "off").to_string() } else { format!("{x:.0} dBFS") })
                .custom_parser(|t| t.trim().trim_end_matches("dBFS").trim().parse::<f64>().ok());
            if wide_slider(ui, slider).on_hover_text(tip).changed() {
                *value = v;
                changed = true;
            }
        }
        ui.horizontal(|ui| {
            ui.label(t("Netzfrequenz", "Mains frequency"));
            for hz in [50.0f32, 60.0] {
                if ui.selectable_label(self.mains_hz == hz, format!("{hz:.0} Hz")).clicked() {
                    self.mains_hz = hz;
                    changed = true;
                }
            }
        });
        if changed {
            engine.set_interference(self.hum_db, self.noise_db, self.mains_hz);
        }
    }

    fn tab_test(&mut self, ui: &mut egui::Ui) {
        let Ok(engine) = &self.engine else { return };
        player::theme::heading(ui, t("Hörst du den Unterschied?", "Do you hear the difference?"));
        hint(ui, t("Blindtest: Du hörst abwechselnd ohne (A) und mit (B) die gewählte Strecke. X ist zufällig eines von beiden; sag, welches. Nach mehreren Durchgängen zeigt der Test, ob du besser als Raten warst.", "Blind test: you listen alternately without (A) and with (B) the chosen chain. X is one of the two at random; say which. After several rounds the test shows whether you did better than guessing."));
        ui.add_space(8.0);
        if self.abx.is_some() {
            ui.label(t("Der Test läuft; sein Fenster ist offen.", "The test is running; its window is open."));
            return;
        }
        if self.current.is_none() {
            ui.colored_label(ui.visuals().warn_fg_color, t("Starte zuerst einen Titel, den du gut kennst.", "First start a track you know well."));
        }
        ui.label(t("Was wird verglichen?", "What is compared?"));
        ui.horizontal_wrapped(|ui| {
            for scope in [AbxScope::Phono, AbxScope::Tube, AbxScope::Both] {
                ui.selectable_value(&mut self.abx_scope, scope, scope.label());
            }
        });
        hint(ui, t("A ist die gewählte Strecke aus, B an. Die andere Strecke bleibt so, wie du sie eingestellt hast: Mit „Platte“ allein hörst du den Unterschied durch die Platte bei laufender Röhre.", "A is the chosen chain off, B on. The other chain stays as you set it: with “Vinyl” alone you hear the difference made by the record while the tube keeps running."));
        ui.horizontal(|ui| {
            ui.label(t("Durchgänge", "Rounds"));
            ui.add(egui::DragValue::new(&mut self.abx_trials).range(4..=40)).on_hover_text(t("Mehr Durchgänge machen das Ergebnis aussagekräftiger: 12 von 16 reichen für p unter 5 %", "More rounds make the result more meaningful: 12 of 16 are enough for p below 5 %"));
        });
        if ui.add_sized([ui.available_width() - 8.0, 32.0], egui::Button::new(egui::RichText::new(t("Hörvergleich starten", "Start listening comparison")).strong())).clicked() {
            self.abx = Some(AbxRun { session: Abx::new(self.abx_trials, abx_seed()), listen: Listen::A, scope: self.abx_scope, restore: (engine.phono_bypass(), engine.tube_bypass()) });
        }
        ui.add_space(8.0);
        hint(ui, t("Tipp: Erhöhe vorher im Reiter „Klang“ die Pegel, bis du einen Unterschied zu hören glaubst, und prüfe dann, ob der Test das bestätigt.", "Tip: first raise the levels in the “Sound” tab until you think you hear a difference, then check whether the test confirms it."));
    }
}

impl eframe::App for App {
    fn logic(&mut self, ctx: &egui::Context, _frame: &mut eframe::Frame) {
        // Das Rauschen läuft nur, solange seine Taste zu sehen ist
        if self.noise_on && (!self.show_side || self.route != Route::Room || self.abx.is_some()) {
            self.set_noise(false);
        }
        self.handle_events();
        self.poll_server();
        self.handle_drops(ctx);
        self.handle_shortcuts(ctx);
        self.update_waveform();
        self.update_album(ctx);
        // Fenstergröße und Lage merken (nur im Normalzustand, nicht minimiert, maximiert oder im Vollbild): der Player
        // startet maximiert, die gemerkte Größe ist die, auf die das Fenster beim Verkleinern zurückgeht.
        let (inner, outer, minimized, full) = ctx.input(|i| {
            let v = i.viewport();
            (v.inner_rect, v.outer_rect, v.minimized.unwrap_or(false), v.fullscreen.unwrap_or(false) || v.maximized.unwrap_or(false))
        });
        if let (Some(i), Some(o), false, false) = (inner, outer, minimized, full) {
            self.window = Some(([i.width(), i.height()], [o.min.x, o.min.y]));
        }
        if let Ok(engine) = &self.engine {
            let (pos, neg) = engine.take_peaks();
            let dt = ctx.input(|i| i.stable_dt) as f64;
            self.meter.update(pos, neg, dt, self.integration_s);
            let playing = self.current.is_some() && !engine.is_paused();
            let out = engine.take_out_peaks();
            self.out_meter.limiting = if playing && engine.out_limiter() { engine.limiter_peek(1000) } else { None };
            let gr = if playing && engine.out_limiter() { engine.limiter_peek(120).unwrap_or(0.0) } else { 0.0 };
            self.limiter_gr = if gr > self.limiter_gr { gr } else { (self.limiter_gr - 12.0 * dt as f32).max(gr) };
            if gr > 0.0 {
                self.limiter_over_at = Some(std::time::Instant::now());
            }
            self.out_meter.update(if playing { out } else { (0.0, 0.0) }, dt as f32);
        }
        // Meldungen des Decoder-Threads wecken die Oberfläche nicht von selbst; Positionsanzeige und
        // Pegelmarken brauchen etwa 30 Bilder pro Sekunde.
        // Spielt etwas, genügt mit sichtbaren Grafiken etwa 30 Bilder pro Sekunde, ohne sie 20; in der Pause oder ohne
        // Titel reichen 5 (Eingaben wecken die Oberfläche ohnehin sofort). Das spart Rechenzeit der Oberfläche.
        let playing = self.current.is_some() && self.engine.as_ref().is_ok_and(|e| !e.is_paused());
        // Prozess-CPU alle halbe Sekunde messen (wie die Aktivitätsanzeige: 100 % = ein Kern), leicht geglättet
        if self.proc_cpu.0.elapsed().as_secs_f64() >= 0.5 {
            if let Some(cpu) = process_cpu_seconds() {
                let dt = self.proc_cpu.0.elapsed().as_secs_f64();
                let now = ((cpu - self.proc_cpu.1) / dt * 100.0) as f32;
                // Mittlerer Takt: verbrauchte Zyklen je Sekunde Rechenzeit (nur sinnvoll, wenn genug gerechnet wurde)
                if let Some(cyc) = process_cycles() {
                    let busy = cpu - self.proc_clock.1;
                    let ghz = if busy > 0.02 { Some(((cyc - self.proc_clock.0) / busy / 1e9) as f32).filter(|g| (0.1..8.0).contains(g)) } else { None };
                    let smooth = ghz.map(|g| self.proc_clock.2.map_or(g, |o| o + (g - o) * 0.3)).or(self.proc_clock.2);
                    self.proc_clock = (cyc, cpu, smooth);
                }
                self.proc_cpu = (std::time::Instant::now(), cpu, Some(self.proc_cpu.2.map_or(now, |o| o + (now - o) * 0.5)));
            }
        }
        let eco = self.engine.as_ref().is_ok_and(|e| e.eco() > 0);
        let wait = match (playing, self.show_graphs) {
            (true, true) => if eco { 90 } else { 40 },
            (true, false) => if eco { 120 } else { 60 },
            (false, _) => 500,
        };
        ctx.request_repaint_after(Duration::from_millis(wait));
    }

    fn on_exit(&mut self, _gl: Option<&eframe::glow::Context>) {
        self.save_settings();
    }

    fn ui(&mut self, ui: &mut egui::Ui, _frame: &mut eframe::Frame) {
        HELP.store(self.show_help, Ordering::Relaxed);
        player::theme::apply(ui.ctx(), self.appearance, ui.ctx().system_theme() == Some(egui::Theme::Dark));
        // Ohne Hilfe auch keine Hinweise beim Überfahren.
        let delay = if self.show_help { 0.5 } else { 1.0e9 };
        ui.ctx().global_style_mut(|st| st.interaction.tooltip_delay = delay);
        let mut images = std::mem::take(&mut self.header_images);
        if let Some(lang) = player::header::header(ui, &mut images, if self.use_strips(ui.ctx()) && self.plan(ui.ctx()).vinyl_tube { HEADER_SLIM_WIDTH } else { STAGE_BUTTONS_WIDTH }, |ui| self.stage_buttons(ui)) {
            i18n::set(lang);
        }
        self.header_images = images;
        self.top_bar(ui);
        self.transport_bar(ui);
        self.graph_panel(ui);
        self.side_panel(ui);
        self.abx_window(ui.ctx());
        self.central(ui);
        self.apply_pending();
    }
}

/// Datei, in der die Warteschlange zwischen zwei Programmläufen liegt.
/// Ordner für Titel, die vom Server geladen wurden.
fn cache_dir() -> Option<PathBuf> {
    settings::default_path().and_then(|p| p.parent().map(|d| d.join("cache")))
}

fn queue_path() -> Option<PathBuf> {
    settings::default_path().and_then(|p| p.parent().map(|d| d.join("queue.m3u")))
}

/// Zufallsstartwert aus der Uhr (jeder Test eine neue Reihe).
/// Hörvergleich: schaltet die gewählten Strecken aus (`off`) oder ein; die andere bleibt unverändert.
fn abx_apply(engine: &Engine, scope: AbxScope, off: bool) {
    if scope != AbxScope::Tube {
        engine.set_phono_bypass(off);
    }
    if scope != AbxScope::Phono {
        engine.set_tube_bypass(off);
    }
}

/// Beschriftung vor dem Gesamt-Preset.
fn total_label(ui: &mut egui::Ui) {
    ui.label(t("Gesamt-Preset", "Overall preset")).on_hover_text(t("Eine Kombination aus Platte und Röhre. Die Einzelpresets stehen im Reiter Klang der jeweiligen Strecke.", "A combination of record and tube. The individual presets are in the Sound tab of each chain."));
}

/// Wählt den nächsten Titel aus den abspielbaren Indizes `playable` (aufsteigend): mit `shuffle` zufällig (nicht der
/// gleiche, wenn es noch einen anderen gibt), sonst der folgende; am Ende `wrap` = von vorn.
/// Quelle und Qualität eines Titels: Kurzangabe („Library · FLAC · 912 kbps“) und eine ausführliche für den Tooltip.
fn track_quality(track: &player::library::Track, roots: &[std::path::PathBuf]) -> Option<(String, String, Option<u8>)> {
    use lofty::prelude::*;
    let source = if track.remote.as_ref().is_some_and(|r| r.id.starts_with("cd:")) || player::cd_sys::on_cd(&track.path) {
        "CD"
    } else if track.remote.is_some() {
        "Server"
    } else if roots.iter().any(|r| track.path.starts_with(r)) {
        t("Bibliothek", "Library")
    } else {
        t("Datei", "File")
    };
    let ext = |p: &std::path::Path| p.extension().map(|e| e.to_string_lossy().to_uppercase());
    let mut format = track.remote.as_ref().map(|r| r.suffix.to_uppercase()).or_else(|| ext(&track.path)).unwrap_or_default();
    let mut channels = if source == "CD" { Some(2u8) } else { track.remote.as_ref().and_then(|r| r.channels) };
    let (mut bitrate, mut detail) = (track.remote.as_ref().and_then(|r| r.bitrate), Vec::new());
    if track.remote.is_none() {
        if let Ok(tagged) = lofty::read_from_path(&track.path) {
            let p = tagged.properties();
            bitrate = p.audio_bitrate().filter(|b| *b > 0).or_else(|| {
                // Ohne Angabe im Dateikopf: Dateigröße durch Laufzeit
                let size = std::fs::metadata(&track.path).ok()?.len() as f64;
                let secs = track.duration_s.filter(|d| *d > 0.0)?;
                Some((size * 8.0 / secs / 1000.0).round() as u32)
            });
            if let Some(r) = p.sample_rate() {
                detail.push(format!("{:.1} kHz", r as f64 / 1000.0));
            }
            if let Some(b) = p.bit_depth() {
                detail.push(format!("{b} bit"));
            }
            if let Some(c) = p.channels() {
                channels = Some(c);
                detail.push(if c == 2 { "Stereo".to_string() } else { format!("{c} ch") });
            }
        }
    }
    if format == "AIFF" || format == "AIF" {
        format = "AIFF".into();
    }
    let mut short = vec![source.to_string()];
    if !format.is_empty() {
        short.push(format.clone());
    }
    if let Some(b) = bitrate {
        short.push(format!("{b} kbps"));
    }
    let mut long = vec![tf!("Quelle: {}", "Source: {}", source), tf!("Format: {}", "Format: {}", if format.is_empty() { "?".into() } else { format })];
    if let Some(b) = bitrate {
        long.push(tf!("Datenrate: {} kbps", "Bit rate: {} kbps", b));
    }
    if !detail.is_empty() {
        long.push(detail.join(", "));
    }
    Some((short.join(" · "), long.join("\n"), channels))
}

/// Rechenzeit des ganzen Prozesses (Benutzer + System) in Sekunden; `None`, wo sie nicht gelesen werden kann.
#[cfg(unix)]
fn process_cpu_seconds() -> Option<f64> {
    let mut u = std::mem::MaybeUninit::<libc::rusage>::zeroed();
    // SAFETY: getrusage füllt die übergebene Struktur vollständig, wenn es 0 liefert.
    if unsafe { libc::getrusage(libc::RUSAGE_SELF, u.as_mut_ptr()) } != 0 {
        return None;
    }
    let u = unsafe { u.assume_init() };
    let tv = |t: libc::timeval| t.tv_sec as f64 + t.tv_usec as f64 * 1e-6;
    Some(tv(u.ru_utime) + tv(u.ru_stime))
}
/// Vom Programm bisher verbrauchte Prozessortakte (Zyklen); nur unter macOS lesbar.
#[cfg(target_os = "macos")]
fn process_cycles() -> Option<f64> {
    // rusage_info_v4 als 64-Bit-Wörter: 2 Wörter UUID, dann Zähler; ri_cycles steht an Wort 32.
    let mut buf = [0u64; 128];
    // SAFETY: proc_pid_rusage schreibt höchstens die Größe der Struktur (v4) in den Puffer, der größer ist.
    let r = unsafe { libc::proc_pid_rusage(libc::getpid(), 4, buf.as_mut_ptr() as *mut libc::rusage_info_t) };
    (r == 0 && buf[32] > 0).then_some(buf[32] as f64)
}
#[cfg(not(target_os = "macos"))]
fn process_cycles() -> Option<f64> {
    None
}
#[cfg(not(unix))]
fn process_cpu_seconds() -> Option<f64> {
    None
}

fn pick_next(playable: &[usize], from: usize, shuffle: bool, wrap: bool, rng: &mut u64) -> Option<usize> {
    if playable.is_empty() {
        return None;
    }
    if shuffle {
        let others: Vec<usize> = playable.iter().copied().filter(|i| *i != from).collect();
        if others.is_empty() {
            return wrap.then_some(from).filter(|i| playable.contains(i));
        }
        *rng ^= *rng << 13;
        *rng ^= *rng >> 7;
        *rng ^= *rng << 17;
        return Some(others[(*rng % others.len() as u64) as usize]);
    }
    playable.iter().copied().find(|i| *i > from).or_else(|| wrap.then(|| playable[0]))
}

fn abx_seed() -> u64 {
    std::time::SystemTime::now().duration_since(std::time::UNIX_EPOCH).map_or(1, |d| d.as_nanos() as u64)
}

/// Fenstergröße (innen) und Lage (außen) aus den Einstellungen. Unsinnige Werte (kaputte Datei, abgesteckter Bildschirm)
/// werden verworfen oder begrenzt: Die Größe bleibt zwischen Mindest- und Höchstmaß, die Lage innerhalb eines Bereichs,
/// der auf üblichen Bildschirmen sichtbar ist.
fn window_from_settings(v: &Values) -> (Option<[f32; 2]>, Option<[f32; 2]>) {
    let size = match (v.num("win_w"), v.num("win_h")) {
        (Some(w), Some(h)) => Some([(w as f32).clamp(560.0, 6000.0), (h as f32).clamp(380.0, 4000.0)]),
        _ => None,
    };
    let pos = match (v.num("win_x"), v.num("win_y")) {
        (Some(x), Some(y)) if (-200.0..=5000.0).contains(&x) && (0.0..=3000.0).contains(&y) => Some([x as f32, y as f32]),
        _ => None,
    };
    (size, pos)
}

fn main() -> eframe::Result {
    // Optional: Ordner oder Datei als Argument übergeben (`player <Ordner>`).
    let arg = std::env::args_os().nth(1).map(PathBuf::from);
    let saved = settings::load();
    let (size, pos) = window_from_settings(&saved);
    // App-ID: Linux-Starter ordnen das Fenster damit der .desktop-Datei (und ihrem Symbol) zu
    // Immer maximiert starten; Größe und Lage unten gelten für das Verkleinern des Fensters
    let mut viewport = egui::ViewportBuilder::default().with_app_id("tiu-audio-player").with_maximized(true).with_inner_size(size.unwrap_or([1000.0, 680.0])).with_min_inner_size([560.0, 380.0]);
    if let Some(p) = pos {
        viewport = viewport.with_position(p);
    }
    // Fenstersymbol (Linux und Windows; unter macOS kommt das Symbol aus der App-Hülle)
    if let Ok(icon) = eframe::icon_data::from_png_bytes(include_bytes!("../assets/icon-256.png")) {
        viewport = viewport.with_icon(icon);
    }
    eframe::run_native(
        "TIU Audio Player",
        eframe::NativeOptions {
            viewport,
            // Windows: OpenGL statt wgpu/Vulkan; der Intel-Vulkan-Treiber (igvk64.dll) stürzt beim Start ab.
            #[cfg(windows)]
            renderer: eframe::Renderer::Glow,
            ..Default::default()
        },
        Box::new(move |cc| {
            // Sprache: gemerkte Wahl, sonst die Systemsprache (Deutsch, wenn das System deutsch ist, sonst Englisch)
            i18n::set(saved.text("lang").and_then(i18n::from_key).unwrap_or_else(i18n::detect));
            // Hell (TIU-Stil) oder dunkel (Winamp-Stil); gewählt wird in den Optionen, nicht vom System erzwungen
            player::theme::install(&cc.egui_ctx);
            // Schaltung nur einmal bauen, mit den gespeicherten Namen (nicht erst die Start-Schaltung, dann diese)
            let mut app = App::with_circuit(None, false);
            app.apply_settings(&saved);
            if let Some(file) = settings::default_path().and_then(|p| p.parent().map(|d| d.join("library.tsv"))) {
                app.library.load(file);
            }
            // Server: gemerkte Zugangsdaten (ohne Passwort); geladene Titel vom letzten Mal sind überholt
            let field = |key: &str| saved.text(key).filter(|v| !v.is_empty()).map(str::to_string);
            if let (Some(url), Some(user), Some(salt), Some(token)) = (field("subsonic_url"), field("subsonic_user"), field("subsonic_salt"), field("subsonic_token")) {
                app.server.use_login(Login { url, user, salt, token }, cache_dir());
                if let Some(cache) = &app.server.cache {
                    cache.clean(0);
                }
            }
            if let Some(path) = arg {
                app.open_path(&path);
            } else {
                // Zuletzt geöffneten Ordner wieder laden (fehlt er, bleibt die Willkommensseite)
                if let Some(folder) = saved.text("folder").map(PathBuf::from).filter(|f| f.is_dir()) {
                    app.load_folder(folder);
                }
                // Die Warteschlange vom letzten Mal ersetzt die Titel des Ordners; es gibt sie auch ohne Ordner (Bibliothek)
                if let Some(queue) = queue_path().and_then(|p| browse::load_m3u(&p).ok()).filter(|q| !q.is_empty()) {
                    app.tracks = queue;
                }
                app.restore_last_track(saved.text("last_track"));
            }
            // Gewähltes Ausgabegerät: die erste Abfrage schaltet dorthin um
            app.output_choice = saved.text("audio_device").filter(|v| !v.is_empty()).map(str::to_string);
            // Zuletzt gewählte Quelle (nach dem Ordner, der auf „Dateien“ stellt)
            if let Some(source) = saved.text("source").and_then(browse_ui::SourceKind::from_key) {
                app.source = source;
            }
            if let Some(last) = saved.text("last_track") {
                app.reveal_in_columns(Path::new(last));
                // Beim Server stehen Künstler und Album in den Einstellungen, der Titel ist nur eine Kennung
                if Path::new(last).starts_with("subsonic") {
                    app.server.restore_selection(field("server_group"), field("server_sub"), PathBuf::from(last));
                }
            }
            Ok(Box::new(app))
        }),
    )
}

#[cfg(test)]
mod tests {
    use super::*;

    /// Die Leisten dürfen von Bild zu Bild nicht wachsen (Fehler: obere Zeile wurde nach dem Start immer höher).
    /// Schmales Fenster ohne Streifen: dort stehen die Knöpfe oben.
    #[test]
    fn bars_keep_their_height_over_many_frames() {
        let ctx = egui::Context::default();
        let mut app = App::new(None);
        let mut tops = Vec::new();
        let mut bottoms = Vec::new();
        for frame in 0..12 {
            let mut input = egui::RawInput::default();
            input.screen_rect = Some(egui::Rect::from_min_size(egui::Pos2::ZERO, egui::vec2(580.0, 700.0)));
            input.time = Some(frame as f64 * 0.033);
            let (mut top, mut bottom) = (0.0, 0.0);
            ctx.run_ui(input, |ui| {
                app.top_bar(ui);
                top = ui.available_rect_before_wrap().top();
                app.transport_bar(ui);
                app.graph_panel(ui);
                bottom = ui.available_rect_before_wrap().bottom();
            }).textures_delta.clear();
            tops.push(top);
            bottoms.push(bottom);
        }
        // Eine Zeile (Gesamt-Preset) mit Audiogerät, ohne eine weniger
        assert!(tops[0] > 10.0 && tops[0] < 90.0, "obere Zeile {:?}", tops);
        assert!(tops[1..].iter().all(|t| (t - tops[3]).abs() < 0.5), "obere Zeile wächst: {tops:?}");
        assert!(bottoms[1..].iter().all(|b| (b - bottoms[3]).abs() < 0.5), "untere Leisten wachsen: {bottoms:?}");
    }

    /// Beim ersten Start bleiben Warteschlange und Streifen unter der Begrüßung bedienbar.
    #[test]
    fn first_start_keeps_the_strips() {
        let ctx = egui::Context::default();
        let mut app = App::new(None);
        assert!(app.first_start());
        for _ in 0..3 {
            let mut input = egui::RawInput::default();
            input.screen_rect = Some(egui::Rect::from_min_size(egui::Pos2::ZERO, egui::vec2(1600.0, 900.0)));
            ctx.run_ui(input, |ui| app.central(ui)).textures_delta.clear();
        }
        if app.engine.is_ok() {
            assert!(app.transport_rect.is_some(), "der Transport-Streifen fehlt");
        }
    }

    /// Die Schalter stehen bei breitem Fenster in der Titelzeile, sonst darunter; die Kopfzeile wächst nicht.
    #[test]
    fn next_track_follows_the_queue_and_wraps_only_when_asked() {
        let mut rng = 12345u64;
        let playable = [0usize, 1, 3, 4];
        assert_eq!(pick_next(&playable, 1, false, false, &mut rng), Some(3), "defekte Titel werden übersprungen");
        assert_eq!(pick_next(&playable, 4, false, false, &mut rng), None, "Ende der Liste");
        assert_eq!(pick_next(&playable, 4, false, true, &mut rng), Some(0), "Alle wiederholen: von vorn");
        assert_eq!(pick_next(&[], 0, false, true, &mut rng), None);
    }

    #[test]
    fn shuffle_never_repeats_the_same_track_while_others_exist() {
        let mut rng = 987654321u64;
        let playable = [0usize, 1, 2, 3];
        for _ in 0..200 {
            let n = pick_next(&playable, 2, true, false, &mut rng).unwrap();
            assert!(n != 2 && playable.contains(&n));
        }
        // Ein einziger Titel: nur mit Wiederholen noch einmal
        assert_eq!(pick_next(&[5], 5, true, false, &mut rng), None);
        assert_eq!(pick_next(&[5], 5, true, true, &mut rng), Some(5));
    }

    #[test]
    fn stage_buttons_share_the_title_row_when_there_is_room() {
        let height = |width: f32| {
            let ctx = egui::Context::default();
            let mut app = App::new(None);
            let mut tops = Vec::new();
            for _ in 0..6 {
                let mut input = egui::RawInput::default();
                input.screen_rect = Some(egui::Rect::from_min_size(egui::Pos2::ZERO, egui::vec2(width, 700.0)));
                ctx.run_ui(input, |ui| {
                    let mut images = Default::default();
                    player::header::header(ui, &mut images, STAGE_BUTTONS_WIDTH, |ui| app.stage_buttons(ui));
                    tops.push(ui.available_rect_before_wrap().top());
                }).textures_delta.clear();
            }
            assert!((tops[5] - tops[3]).abs() < 0.5, "{width}: {tops:?}");
            tops[5]
        };
        let (wide, narrow) = (height(1920.0), height(700.0));
        assert!(wide < 70.0 && narrow > wide + 20.0, "breit {wide}, schmal {narrow}");
    }

    /// Der Klangbereich rechts darf beim Wechsel der Strecke und über viele Bilder nicht breiter werden.
    /// Im schmalsten Panel darf nichts breiter werden als der Platz, sonst wandern die Regler rechts aus dem Bild.
    #[test]
    fn nothing_sticks_out_of_the_narrowest_side_panel() {
        let ctx = egui::Context::default();
        let mut app = App::new(None);
        if app.engine.is_err() {
            return;
        }
        const WIDTH: f32 = 224.0;
        for lang in [i18n::Lang::De, i18n::Lang::En] {
            i18n::set(lang);
            for part in 0..3 {
                for _ in 0..3 {
                    let mut input = egui::RawInput::default();
                    input.screen_rect = Some(egui::Rect::from_min_size(egui::Pos2::ZERO, egui::vec2(1400.0, 3000.0)));
                    let mut used = 0.0;
                    ctx.run_ui(input, |ui| {
                        let rect = egui::Rect::from_min_size(egui::Pos2::ZERO, egui::vec2(WIDTH, 3000.0));
                        let mut child = ui.new_child(egui::UiBuilder::new().max_rect(rect));
                        match part {
                            0 => app.route_switch(&mut child),
                            1 => app.tab_sound_room(&mut child),
                            _ => app.tab_details_room(&mut child),
                        }
                        used = child.min_rect().width();
                    }).textures_delta.clear();
                    assert!(used <= WIDTH + 1.0, "Teil {part}: {used}");
                }
            }
        }
    }

    #[test]
    fn side_panel_keeps_its_width_on_every_route_and_tab() {
        let ctx = egui::Context::default();
        let mut app = App::new(None);
        if app.engine.is_err() {
            return;
        }
        let mut frame = 0;
        let mut seen = Vec::new();
        for lang in [i18n::Lang::De, i18n::Lang::En] {
            i18n::set(lang);
            for tab in [Tab::Sound, Tab::Details, Tab::Test] {
                for (route, preamp) in [(Route::Eq, PhonoPreamp::Ideal), (Route::Room, PhonoPreamp::Ideal), (Route::Loudness, PhonoPreamp::Ideal), (Route::Tube, PhonoPreamp::Ideal), (Route::Phono, PhonoPreamp::Ideal), (Route::Phono, PhonoPreamp::TubeFeedback), (Route::Phono, PhonoPreamp::Transistor), (Route::Tube, PhonoPreamp::Ideal)] {
                    if let Ok(engine) = &app.engine {
                        engine.set_phono_preamp(preamp);
                        if preamp == PhonoPreamp::TubeFeedback {
                            engine.set_phono_cartridge(2);
                            engine.set_phono_step_up(StepUp::R30);
                        }
                    }
                    app.tab = tab;
                    app.route = route;
                    let mut widths = Vec::new();
                    for _ in 0..8 {
                        let mut input = egui::RawInput::default();
                        input.screen_rect = Some(egui::Rect::from_min_size(egui::Pos2::ZERO, egui::vec2(1400.0, 800.0)));
                        input.time = Some(frame as f64 * 0.033);
                        frame += 1;
                        let mut width = 0.0;
                        ctx.run_ui(input, |ui| {
                            app.side_panel(ui);
                            width = 1400.0 - ui.available_rect_before_wrap().right();
                        }).textures_delta.clear();
                        widths.push(width.round());
                    }
                    seen.push((tab == Tab::Sound, tab == Tab::Details, route == Route::Phono, widths));
                }
            }
        }
        let first = seen[0].3[7];
        assert!(seen.iter().all(|s| s.3.iter().all(|w| (w - first).abs() < 1.5)), "Breite ändert sich: {seen:#?}");
    }

    #[test]
    fn last_track_is_marked_found_by_path_and_played_by_play() {
        let mut app = App::new(None);
        let dir = std::env::temp_dir().join(format!("atp_last_{}", std::process::id()));
        let _ = std::fs::remove_dir_all(&dir);
        std::fs::create_dir_all(&dir).unwrap();
        for n in ["a.wav", "b.wav", "c.wav"] {
            std::fs::write(dir.join(n), b"x").unwrap();
        }
        app.load_folder(dir.clone());
        assert_eq!(app.tracks.len(), 3);
        let second = app.tracks[1].path.to_string_lossy().to_string();
        app.restore_last_track(Some(&second));
        assert_eq!(app.last_track, Some(1));
        assert!(app.scroll_to_last);
        assert_eq!(app.current, None, "nur markiert, nicht gestartet");
        app.restore_last_track(Some("/gibt/es/nicht.wav"));
        assert_eq!(app.last_track, None);
        app.restore_last_track(None);
        assert_eq!(app.last_track, None);
        let _ = std::fs::remove_dir_all(&dir);
    }

    #[test]
    fn window_settings_are_clamped_and_nonsense_is_dropped() {
        let v = Values::parse("win_w = 1234\nwin_h = 700\nwin_x = 40\nwin_y = 60\n");
        assert_eq!(window_from_settings(&v), (Some([1234.0, 700.0]), Some([40.0, 60.0])));
        let v = Values::parse("win_w = 10\nwin_h = 999999\nwin_x = 99999\nwin_y = 5\n");
        assert_eq!(window_from_settings(&v), (Some([560.0, 4000.0]), None));
        let v = Values::parse("win_w = abc\nwin_h = 700\nwin_x = nan\n");
        assert_eq!(window_from_settings(&v), (None, None));
        assert_eq!(window_from_settings(&Values::default()), (None, None));
    }

    /// Direkt nach dem Laden gilt ein Preset als unverändert; ein verstelltes Preset wird als geändert erkannt.
    #[test]
    fn a_loaded_preset_is_unchanged_until_something_is_moved() {
        let mut app = App::new(None);
        let Ok(_) = &app.engine else { return };
        let names: Vec<String> = app.banks[0].factory.iter().map(|p| p.name.clone()).collect();
        for name in &names {
            app.load_preset(PresetKind::Tube, name);
            assert!(!app.preset_changed(PresetKind::Tube, name), "{name} direkt nach dem Laden");
        }
        let name = names[1].clone();
        app.load_preset(PresetKind::Tube, &name);
        if let Ok(engine) = &app.engine {
            engine.set_tube_stage_db(engine.tube_stage_db() + 3.0);
        }
        assert!(app.preset_changed(PresetKind::Tube, &name));
        app.load_preset(PresetKind::Tube, &name);
        app.tolerance = (app.tolerance + 0.2).min(1.0);
        assert!(app.preset_changed(PresetKind::Tube, &name), "Streuung geändert");
    }

    /// Ein vorhandener Name wird erst nach einer Warnung überschrieben; leere und mitgelieferte Namen gehen nie.
    #[test]
    fn saving_over_an_existing_preset_needs_a_warning_first() {
        let mut app = App::new(None);
        if app.engine.is_err() {
            return;
        }
        let k = PresetKind::Total.index();
        app.banks[k].user.push(Preset { name: "Mein Test".into(), description: String::new(), text: String::new(), user: true });
        app.banks[k].name = "Mein Test".into();
        assert_eq!(app.save_label(PresetKind::Total), t("Speichern", "Save"));
        assert!(!app.save_preset(PresetKind::Total), "erst die Warnung");
        assert_eq!(app.banks[k].overwrite.as_deref(), Some("Mein Test"));
        assert_eq!(app.save_label(PresetKind::Total), t("Überschreiben", "Overwrite"));
        assert!(app.banks[k].note.contains("Mein Test"));
        // Anderer Name: keine Überschreib-Beschriftung mehr
        app.banks[k].name = "Anderer".into();
        assert_eq!(app.save_label(PresetKind::Total), t("Speichern", "Save"));
        // Leer und mitgeliefert: nie speichern
        app.banks[k].name = "  ".into();
        assert!(!app.save_preset(PresetKind::Total));
        app.banks[k].name = app.banks[k].factory[0].name.clone();
        assert!(!app.save_preset(PresetKind::Total));
    }

    /// Das Gesamt-Preset nimmt auch die Streifen auf (Schalter, Regler, Fader); Röhren- und Platten-Presets nicht.
    #[test]
    fn the_total_preset_keeps_the_strips() {
        let mut app = App::new(None);
        let Ok(engine) = &app.engine else { return };
        engine.set_eq_on(true);
        engine.set_eq_bass(4.0);
        engine.set_eq_air(6.0);
        engine.set_loudness_on(true);
        engine.set_loudness_offset(5.0);
        engine.set_out_limiter(false);
        engine.set_limiter_ceiling(-2.0);
        engine.set_limiter_release(300.0);
        engine.set_volume_db(-17.0);
        engine.set_balance(0.4);
        engine.set_muted(true);
        engine.set_tube_bypass(true);
        engine.set_phono_bypass(false);
        let saved = settings::render(&app.kind_pairs(PresetKind::Total, engine));
        for kind in [PresetKind::Tube, PresetKind::Phono] {
            assert!(app.kind_pairs(kind, engine).iter().all(|(k, _)| !k.starts_with("eq_") && *k != "volume_db" && *k != "tube_on"), "{kind:?} bleibt ohne Streifen");
        }
        // Alles verstellen, dann laden
        engine.set_eq_on(false);
        engine.set_eq_bass(-3.0);
        engine.set_eq_air(0.0);
        engine.set_loudness_on(false);
        engine.set_loudness_offset(0.0);
        engine.set_out_limiter(true);
        engine.set_limiter_ceiling(-0.5);
        engine.set_limiter_release(100.0);
        engine.set_volume_db(-3.0);
        engine.set_balance(0.0);
        engine.set_muted(false);
        engine.set_tube_bypass(false);
        engine.set_phono_bypass(true);
        app.apply_strips(&Values::parse(&saved));
        let Ok(engine) = &app.engine else { return };
        let eq = engine.eq().settings;
        assert!(eq.on && eq.bass_db == 4.0 && eq.air_db == 6.0);
        assert!(engine.loudness_on() && engine.loudness().offset_db == 5.0);
        assert!(!engine.out_limiter() && engine.limiter_ceiling() == -2.0 && engine.limiter_release() == 300.0);
        assert!(engine.volume_db() == -17.0 && engine.balance() == 0.4 && engine.muted());
        assert!(engine.tube_bypass() && !engine.phono_bypass());
    }

    /// Platten-, Röhren- und Gesamt-Presets: jedes berührt nur seine Strecke, das Gesamt-Preset beide.
    #[test]
    fn phono_tube_and_total_presets_touch_only_their_own_chain() {
        let mut app = App::new(None);
        let Ok(_) = &app.engine else { return };
        // Platte: alle mitgelieferten laden, Röhre bleibt
        let tube_before = (app.preamp.clone(), app.output.clone(), app.speaker.clone(), app.tolerance);
        let names: Vec<String> = app.banks[1].factory.iter().map(|p| p.name.clone()).collect();
        assert!(names.len() >= 5);
        for name in &names {
            app.load_preset(PresetKind::Phono, name);
            assert!(!app.preset_changed(PresetKind::Phono, name), "{name} direkt nach dem Laden");
            let text = app.banks[1].factory.iter().find(|p| &p.name == name).unwrap().text.clone();
            let v = Values::parse(&text);
            let Ok(engine) = &app.engine else { return };
            assert_eq!(engine.phono_cartridge().name, v.text("phono_cart").unwrap(), "{name}");
            assert_eq!(engine.phono_stylus().name, v.text("phono_stylus").unwrap(), "{name}");
            assert_eq!(engine.phono_feature(PhonoFeature::Crosstalk), v.flag("phono_feat_crosstalk").unwrap(), "{name}");
            assert_eq!(tube_before, (app.preamp.clone(), app.output.clone(), app.speaker.clone(), app.tolerance), "{name} änderte die Röhre");
        }
        // Röhre: ein Röhrenpreset lässt die Platte stehen
        app.load_preset(PresetKind::Phono, &names[3]);
        let phono_name = |app: &App| app.engine.as_ref().map(|e| (e.phono_cartridge().name.clone(), e.phono_position())).ok();
        let before = phono_name(&app);
        let tube_names: Vec<String> = app.banks[0].factory.iter().map(|p| p.name.clone()).collect();
        app.load_preset(PresetKind::Tube, &tube_names[4]);
        assert_eq!(before, phono_name(&app), "Röhrenpreset änderte die Platte");
        // Gesamt: beide Teile kommen an, die Einzelpresets gelten dann nicht mehr als gewählt
        let total: Vec<(String, String)> = app.banks[2].factory.iter().map(|p| (p.name.clone(), p.text.clone())).collect();
        assert!(total.len() >= 5);
        for (name, text) in &total {
            app.load_preset(PresetKind::Total, name);
            let v = Values::parse(text);
            let Ok(engine) = &app.engine else { return };
            assert_eq!(app.preamp, v.text("preamp").unwrap(), "{name}");
            assert_eq!(engine.phono_cartridge().name, v.text("phono_cart").unwrap(), "{name}");
            assert!((engine.phono_position() as f64 - v.num("phono_pos").unwrap()).abs() < 1e-6, "{name}");
            assert!(!app.preset_changed(PresetKind::Total, name), "{name} direkt nach dem Laden");
            assert_eq!(app.banks[2].current.as_deref(), Some(name.as_str()));
            assert!(app.banks[0].current.is_none() && app.banks[1].current.is_none());
        }
        // Ein Einzelpreset danach macht das Gesamt-Preset zur eigenen Einstellung
        app.load_preset(PresetKind::Phono, &names[0]);
        assert!(app.banks[2].current.is_none());
        // Verstellen einer Platten-Einstellung gilt für das Platten-Preset als Änderung, nicht für das der Röhre
        app.load_preset(PresetKind::Tube, &tube_names[4]);
        if let Ok(engine) = &app.engine {
            engine.set_phono_position(0.77);
        }
        assert!(app.preset_changed(PresetKind::Phono, &names[1]) || app.preset_changed(PresetKind::Phono, &names[0]));
        assert!(!app.preset_changed(PresetKind::Tube, &tube_names[4]));
    }

    /// Der Hörvergleich wechselt nur die gewählte Strecke; die andere bleibt, und danach gilt der Zustand von vorher.
    #[test]
    fn the_listening_comparison_switches_only_the_chosen_chain() {
        let app = App::new(None);
        let Ok(engine) = &app.engine else { return };
        let state = || (!engine.phono_bypass(), !engine.tube_bypass());
        engine.set_phono_bypass(false);
        engine.set_tube_bypass(false);
        abx_apply(engine, AbxScope::Phono, true);
        assert_eq!(state(), (false, true), "Platte aus, Röhre bleibt an");
        abx_apply(engine, AbxScope::Phono, false);
        assert_eq!(state(), (true, true));
        abx_apply(engine, AbxScope::Tube, true);
        assert_eq!(state(), (true, false), "Röhre aus, Platte bleibt an");
        abx_apply(engine, AbxScope::Both, true);
        assert_eq!(state(), (false, false));
        abx_apply(engine, AbxScope::Both, false);
        assert_eq!(state(), (true, true));
        // Einstellung bleibt als Text erhalten
        for scope in [AbxScope::Phono, AbxScope::Tube, AbxScope::Both] {
            let mut app = App::new(None);
            app.apply_settings(&Values::parse(&format!("abx_scope = {}\n", scope.key())));
            assert_eq!(app.abx_scope, scope);
        }
    }

    /// Beim ersten Start: Vinyl Stage und Tube Stage an, alle drei Presets auf „Willkommen!“ und unverändert.
    #[test]
    fn the_first_start_has_both_stages_on_and_the_welcome_presets_selected() {
        let app = App::new(None);
        let Ok(engine) = &app.engine else { return };
        assert!(!engine.phono_bypass() && !engine.tube_bypass());
        for (kind, name) in [(PresetKind::Tube, START_TUBE), (PresetKind::Phono, START_PHONO), (PresetKind::Total, START_TOTAL)] {
            assert_eq!(app.banks[kind.index()].current.as_deref(), Some(name), "{kind:?}");
            assert!(app.banks[kind.index()].factory.iter().any(|p| p.name == name), "{name} fehlt");
        }
        // Die (hier leere) Einstellungsdatei darf die Start-Presets nicht löschen
        let mut app = app;
        app.apply_settings(&Values::parse(""));
        for (kind, name) in [(PresetKind::Tube, START_TUBE), (PresetKind::Phono, START_PHONO), (PresetKind::Total, START_TOTAL)] {
            assert_eq!(app.banks[kind.index()].current.as_deref(), Some(name), "nach leeren Einstellungen: {kind:?}");
        }
        assert!(!app.preset_changed(PresetKind::Tube, START_TUBE));
        assert!(!app.preset_changed(PresetKind::Phono, START_PHONO));
        assert!(!app.preset_changed(PresetKind::Total, START_TOTAL), "Gesamt-Start passt zu Platte und Röhre");
    }

    /// Der Gesamt-Bypass schaltet beide Strecken aus und stellt den Zustand von vorher wieder her.
    /// Das Rauschen ersetzt die Wiedergabe; die Raumkorrektur bleibt bei Pure Direct an, steht in keinem Preset und
    /// übersteht den Weg durch die Einstellungsdatei.
    #[test]
    fn room_correction_stays_out_of_presets_and_pure_direct() {
        let mut app = App::new(None);
        let Ok(engine) = &app.engine else { return };
        let mut room = engine.room();
        room.on = true;
        room.bands[1].gain_db = -6.5;
        room.bands[3].on = false;
        engine.set_room(room);
        let saved = settings::render(&room_ui::pairs(&engine.room()));
        assert_eq!(room_ui::read(&Values::parse(&saved), Default::default()), room);
        assert!(app.kind_pairs(PresetKind::Total, engine).iter().all(|(k, _)| !k.starts_with("room")));
        app.toggle_pure_direct();
        assert_eq!(app.engine.as_ref().map(|e| e.room()).ok(), Some(room));
        app.set_noise(true);
        assert!(app.noise_on && app.current.is_none());
        app.set_noise(false);
        assert!(!app.noise_on);
    }

    #[test]
    fn pure_direct_restores_the_previous_state() {
        let mut app = App::new(None);
        let Ok(_) = &app.engine else { return };
        let state = |app: &App| app.engine.as_ref().map(|e| (!e.phono_bypass(), !e.tube_bypass())).unwrap();
        // nur die Röhre an
        if let Ok(e) = &app.engine {
            e.set_phono_bypass(true);
            e.set_tube_bypass(false);
        }
        app.toggle_pure_direct();
        assert_eq!(state(&app), (false, false));
        app.toggle_pure_direct();
        assert_eq!(state(&app), (false, true), "Zustand von vorher");
        // beide an, aus, an
        if let Ok(e) = &app.engine {
            e.set_phono_bypass(false);
        }
        app.toggle_pure_direct();
        assert_eq!(state(&app), (false, false));
        app.toggle_pure_direct();
        assert_eq!(state(&app), (true, true));
        // Beide aus ohne gemerkten Zustand (etwa nach dem Start): zurück heißt beide an
        if let Ok(e) = &app.engine {
            e.set_phono_bypass(true);
            e.set_tube_bypass(true);
        }
        app.direct_saved = None;
        app.toggle_pure_direct();
        assert_eq!(state(&app), (true, true));
        // EQ und Loudness gehen mit aus und kommen genau so wieder
        let filters = |a: &App| a.engine.as_ref().map(|e| (e.eq().settings.on, e.loudness_on())).unwrap_or_default();
        for (eq, loud) in [(true, false), (false, true), (true, true)] {
            if let Ok(e) = &app.engine {
                e.set_eq_on(eq);
                e.set_loudness_on(loud);
            }
            app.toggle_pure_direct();
            assert_eq!((state(&app), filters(&app)), ((false, false), (false, false)));
            app.toggle_pure_direct();
            assert_eq!((state(&app), filters(&app)), ((true, true), (eq, loud)));
        }
    }

    /// Jedes mitgelieferte Preset lässt sich laden, und die Werte kommen genau an (inklusive Kabel, Gegenkopplung, Schalter).
    #[test]
    fn every_factory_preset_loads_and_sets_what_it_says() {
        let mut app = App::new(None);
        let Ok(_) = &app.engine else { return };
        let names: Vec<String> = app.banks[0].factory.iter().map(|p| p.name.clone()).collect();
        assert!(names.len() >= 9);
        for name in names {
            app.load_preset(PresetKind::Tube, &name);
            let text = app.banks[0].factory.iter().find(|p| p.name == name).unwrap().text.clone();
            let v = Values::parse(&text);
            let Ok(engine) = &app.engine else { return };
            assert!(app.status.is_empty(), "{name}: {}", app.status);
            assert_eq!(app.preamp, v.text("preamp").unwrap(), "{name}");
            assert_eq!(app.output, v.text("output").unwrap(), "{name}");
            assert_eq!(app.speaker, v.text("speaker").unwrap(), "{name}");
            assert_eq!(app.banks[0].current.as_deref(), Some(name.as_str()));
            assert!((app.tolerance - v.num("tolerance").unwrap()).abs() < 1e-9, "{name}");
            assert!((app.age - v.num("age").unwrap()).abs() < 1e-9, "{name}");
            assert_eq!(tube_dsp::speaker::CABLES[engine.cable()].0, v.text("cable").unwrap(), "{name}");
            let fb = v.num("feedback_db").unwrap();
            assert_eq!(engine.feedback_is_preset(), fb < 0.0, "{name}");
            if fb >= 0.0 {
                assert!((engine.feedback_db() - fb as f32).abs() < 1e-6, "{name}");
            }
            for (key, f) in FEATURE_KEYS {
                if let Some(x) = v.flag(key) {
                    assert_eq!(engine.feature(f), x, "{name}: {key}");
                }
            }
            // Gespeichert und wieder gelesen ergibt dieselben Klangwerte
            let pairs = app.sound_pairs(engine);
            let again = Values::parse(&settings::render(&pairs));
            assert_eq!(again.text("preamp"), v.text("preamp"));
            assert_eq!(again.text("cable"), v.text("cable"));
            assert!((again.num("drive_rel_db").unwrap() - v.num("drive_rel_db").unwrap()).abs() < 1e-4, "{name}");
        }
    }

    /// Die Zufallsreihe wird ohne Genauigkeitsverlust gespeichert und gelesen (große Zahlen, keine Gleitkomma-Rundung).
    #[test]
    fn the_random_seed_survives_a_save_and_load_exactly() {
        let mut app = App::new(None);
        let Ok(_) = &app.engine else { return };
        app.seed = 13454012140627197951;
        let Ok(engine) = &app.engine else { return };
        let v = Values::parse(&settings::render(&app.sound_pairs(engine)));
        app.seed = 5;
        app.apply_sound(&v);
        assert_eq!(app.seed, 13454012140627197951);
    }

    /// Gespeicherte Werte kommen im Programm an; ungültige Namen und Zahlen ändern nichts.
    #[test]
    fn saved_settings_are_applied_and_bad_ones_ignored() {
        let mut app = App::new(None);
        let Ok(_) = &app.engine else { return };
        let v = Values::parse("preamp = Gibt es nicht\noutput = EL34 Gegentakt, Klasse AB\ntolerance = 0.2\nspeaker_mix = 0.3\nhum_db = abc\nshow_help = false\ntab = details\nwave_h = 99999\ndrive_rel_db = 2\ntube_on = false\nsource_ohm = 300000\nshared_supply = false\nfeat_resonance = false\nfeat_core = false\nfeat_phase = false\nfeat_feedback = false\nfeat_ripple = false\nfeat_cable = false\ncable = Klingeldraht 0,75 mm², 5 m\nfeat_heater = false\nfeat_micro = false\nfeat_warm = true\nage = 0.4\noversampling = 8\nmicro = 0.7\nfeedback_db = 11\n");
        let (preamp_before, hum_before) = (app.preamp.clone(), app.hum_db);
        app.apply_settings(&v);
        let Ok(engine) = &app.engine else { return };
        assert_eq!(app.preamp, preamp_before);
        assert_eq!(app.hum_db, hum_before);
        assert!(app.output.contains("Klasse AB"));
        assert_eq!(app.tolerance, 0.2);
        assert!((engine.speaker_mix() - 0.3).abs() < 1e-6);
        assert!(!app.show_help);
        assert!(app.tab == Tab::Details);
        assert_eq!(app.wave_h, 400.0);
        assert!(engine.tube_bypass());
        assert_eq!(engine.source_ohm(), 300000.0);
        assert!(!engine.shared_supply());
        assert!(!engine.feature(Feature::Resonance) && !engine.feature(Feature::CoreSaturation));
        assert!(!engine.feature(Feature::PhaseInverter));
        assert!(!engine.feature(Feature::Feedback));
        assert!(!engine.feature(Feature::SupplyRipple));
        assert!(!engine.feature(Feature::HeaterHum) && !engine.feature(Feature::Microphonics));
        assert!(engine.feature(Feature::WarmUp));
        assert!(!engine.feature(Feature::SpeakerCable));
        assert_eq!(engine.cable(), 2);
        assert_eq!(app.age, 0.4);
        assert_eq!(engine.oversampling(), 8);
        assert!((engine.microphonics() - 0.7).abs() < 1e-6);
        assert_eq!(engine.feedback_db(), 11.0);
        assert!(!engine.feedback_is_preset());
        assert!(engine.feature(Feature::InputNetwork) && engine.tube_dynamics());
        let default = engine.catalog().section(Slot::Preamp, &app.preamp).map_or(0.0, |p| p.default_drive_db) as f32;
        assert!((engine.tube_drive_db() - default - 2.0).abs() < 1e-5);
    }

    /// Die Phonostrecke startet an, Schalter und gewählte Strecke bleiben über die Einstellungsdatei erhalten.
    #[test]
    fn phono_switch_and_route_survive_the_settings_file() {
        let mut app = App::new(None);
        let Ok(engine) = &app.engine else { return };
        assert!(!engine.phono_bypass(), "startet an");
        assert!(app.route == Route::Tube);
        app.apply_settings(&Values::parse("phono_on = false\n"));
        let Ok(engine) = &app.engine else { return };
        assert!(engine.phono_bypass());
        app.apply_settings(&Values::parse("phono_on = true\nroute = phono\n"));
        let Ok(engine) = &app.engine else { return };
        assert!(!engine.phono_bypass());
        assert!(app.route == Route::Phono);
        let saved = settings::render(&[("phono_on", (!engine.phono_bypass()).to_string()), ("route", "phono".to_string())]);
        assert!(saved.contains("phono_on = true") && saved.contains("route = phono"), "{saved}");
        app.apply_settings(&Values::parse("phono_on = false\nroute = unsinn\n"));
        let Ok(engine) = &app.engine else { return };
        assert!(engine.phono_bypass());
        assert!(app.route == Route::Phono, "ungültiger Wert ändert nichts");
    }

    /// Die Loudness-Einstellungen und der Reiter bleiben über die Einstellungsdatei erhalten; ungültige Werte werden begrenzt.
    #[test]
    fn loudness_settings_survive_the_settings_file() {
        let mut app = App::new(None);
        let Ok(engine) = &app.engine else { return };
        assert!(!engine.loudness_on(), "startet aus");
        app.apply_settings(&Values::parse("loudness_on = true\nloudness_strength = 0.8\nloudness_cap = 15\nloudness_ref = -30\nloudness_offset = 4\nloudness_smooth = 6\nroute = loudness\n"));
        let Ok(engine) = &app.engine else { return };
        let l = engine.loudness();
        assert!(l.on && (l.strength - 0.8).abs() < 1e-6 && l.cap_db == 15.0 && l.ref_db == -30.0 && l.offset_db == 4.0 && l.smooth_s == 6.0);
        assert!(app.route == Route::Loudness);
        app.apply_settings(&Values::parse("loudness_strength = 9\nloudness_cap = 99\nloudness_ref = 5\nloudness_smooth = 0\n"));
        let Ok(engine) = &app.engine else { return };
        let l = engine.loudness();
        assert_eq!(l.strength, player::loudness::STRENGTH_MAX);
        assert_eq!(l.cap_db, player::loudness::CAP_RANGE.1);
        assert_eq!(l.ref_db, 0.0);
        assert_eq!(l.smooth_s, player::loudness::SMOOTH_RANGE.0);
    }

    /// Die Streifenreihe mit der Loudness zeichnet ohne Absturz, auch eingeschaltet und mit den Tasten.
    #[test]
    fn eq_settings_survive_the_settings_file() {
        let mut app = App::new(None);
        let Ok(engine) = &app.engine else { return };
        assert!(!engine.eq().settings.on, "startet aus");
        app.apply_settings(&Values::parse("eq_on = true\neq_bass = 5\neq_treble = -3\neq_bass_hz = 300\neq_treble_hz = 4000\neq_air = 6\neq_air_hz = 20000\nroute = eq\n"));
        let Ok(engine) = &app.engine else { return };
        let e = engine.eq().settings;
        assert!(e.on && e.bass_db == 5.0 && e.treble_db == -3.0 && e.bass_hz == 300.0 && e.treble_hz == 4000.0 && e.air_db == 6.0 && e.air_hz == 20000.0);
        assert!(app.route == Route::Eq);
        // Werte außerhalb des Bereichs werden begrenzt
        app.apply_settings(&Values::parse("eq_bass = 99\neq_bass_hz = 5\n"));
        let Ok(engine) = &app.engine else { return };
        assert!(engine.eq().settings.bass_db == 10.0 && engine.eq().settings.bass_hz == 100.0);
    }

    #[test]
    fn the_strip_row_with_loudness_renders() {
        let ctx = egui::Context::default();
        let mut app = App::new(None);
        let Ok(engine) = &app.engine else { return };
        engine.set_loudness_on(true);
        engine.set_eq_on(true);
        engine.set_eq_bass(4.0);
        for lang in [i18n::Lang::De, i18n::Lang::En] {
            i18n::set(lang);
            for frame in 0..3 {
                let mut input = egui::RawInput::default();
                input.screen_rect = Some(egui::Rect::from_min_size(egui::Pos2::ZERO, egui::vec2(1700.0, 700.0)));
                input.time = Some(frame as f64 * 0.033);
                ctx.run_ui(input, |ui| app.strip_row(ui)).textures_delta.clear();
            }
        }
        assert!((player::strips::ROW_WIDTH - player::strips::Plan::FULL.row_width()).abs() < 0.01);
    }

    /// Tonabnehmer, Last und Phono-Schalter gehören zu den Klangwerten (Presets, Einstellungsdatei) und kommen
    /// beim Laden zurück; alte Dateien ohne diese Schlüssel lassen sie unverändert.
    #[test]
    fn phono_cartridge_load_and_switches_round_trip_through_sound_values() {
        let mut app = App::new(None);
        let Ok(engine) = &app.engine else { return };
        let before = engine.phono_load();
        app.apply_sound(&Values::parse("tolerance = 0.3\n"));
        let Ok(engine) = &app.engine else { return };
        assert_eq!(engine.phono_load(), before, "ohne Schlüssel unverändert");
        app.apply_sound(&Values::parse("phono_cart = MM, hochinduktiv\nphono_load_ohm = 22000\nphono_load_pf = 450\nphono_feat_riaa = false\n"));
        let Ok(engine) = &app.engine else { return };
        assert_eq!(engine.phono_cartridge().name, "MM, hochinduktiv");
        assert_eq!(engine.phono_load(), (22000.0, 450.0));
        assert!(!engine.phono_feature(PhonoFeature::RiaaTolerance) && engine.phono_feature(PhonoFeature::CartridgeResonance));
        let text = settings::render(&app.sound_pairs(engine));
        assert!(text.contains("phono_cart = MM, hochinduktiv") && text.contains("phono_load_ohm = 22000") && text.contains("phono_feat_riaa = false"), "{text}");
        // Nadel, Plattenposition und die Schalter der Verzerrungen
        app.apply_sound(&Values::parse("phono_stylus = Sphärisch 18 µm\nphono_pos = 0.7\nphono_feat_tracing = false\nphono_feat_cartridge = false\n"));
        let Ok(engine) = &app.engine else { return };
        assert_eq!(engine.phono_stylus().name, "Sphärisch 18 µm");
        assert!((engine.phono_position() - 0.7).abs() < 1e-6);
        assert!(!engine.phono_feature(PhonoFeature::TracingDistortion) && !engine.phono_feature(PhonoFeature::CartridgeDistortion));
        let text = settings::render(&app.sound_pairs(engine));
        assert!(text.contains("phono_stylus = Sphärisch 18 µm") && text.contains("phono_pos = 0.7") && text.contains("phono_feat_tracing = false"), "{text}");
        app.apply_sound(&Values::parse("phono_stylus = Gibt es nicht\nphono_pos = 5\n"));
        let Ok(engine) = &app.engine else { return };
        assert_eq!(engine.phono_stylus().name, "Sphärisch 18 µm");
        assert_eq!(engine.phono_position(), 1.0, "auf den Bereich begrenzt");
        // Störungen: anfangs an, Pegel und Schalter laufen durch die Einstellungsdatei
        {
            let Ok(engine) = &app.engine else { return };
            for f in [PhonoFeature::Rumble, PhonoFeature::WowFlutter, PhonoFeature::Crackle, PhonoFeature::GrooveNoise] {
                assert!(engine.phono_feature(f), "{f:?} ist anfangs an");
            }
            assert_eq!(engine.phono_level(PhonoLevel::WowPercent), PhonoLevel::WowPercent.default_value());
        }
        app.apply_sound(&Values::parse("phono_feat_noise = false\nphono_feat_wow = false\nphono_rumble_db = -45\nphono_wow_pct = 9\nphono_crackle_rate = 12\n"));
        let Ok(engine) = &app.engine else { return };
        assert!(engine.phono_feature(PhonoFeature::Rumble) && engine.phono_feature(PhonoFeature::Crackle) && !engine.phono_feature(PhonoFeature::GrooveNoise));
        assert_eq!(engine.phono_level(PhonoLevel::RumbleDb), -45.0);
        assert_eq!(engine.phono_level(PhonoLevel::WowPercent), PhonoLevel::WowPercent.range().1, "auf den Bereich begrenzt");
        let text = settings::render(&app.sound_pairs(engine));
        assert!(text.contains("phono_feat_rumble = true") && text.contains("phono_crackle_rate = 12") && text.contains("phono_feat_wow = false") && text.contains("phono_feat_noise = false"), "{text}");
        // Schneidseite: Schwelle, Grenzfrequenz und Schalter
        app.apply_sound(&Values::parse("phono_limiter = -8\nphono_bassmono = 220\nphono_feat_limiter = false\nphono_feat_crosstalk = false\n"));
        let Ok(engine) = &app.engine else { return };
        assert_eq!(engine.phono_limiter(), -8.0);
        assert_eq!(engine.phono_bass_mono(), 220.0);
        assert!(!engine.phono_feature(PhonoFeature::MasteringLimiter) && !engine.phono_feature(PhonoFeature::Crosstalk));
        assert!(engine.phono_feature(PhonoFeature::BassMono) && engine.phono_feature(PhonoFeature::VerticalLimit));
        assert!(engine.phono_separation(1000.0).0.is_infinite(), "ohne Übersprechen unendlich");
        let text = settings::render(&app.sound_pairs(engine));
        assert!(text.contains("phono_limiter = -8") && text.contains("phono_bassmono = 220") && text.contains("phono_feat_crosstalk = false"), "{text}");
        app.apply_sound(&Values::parse("phono_limiter = -50\nphono_bassmono = 5\nphono_feat_crosstalk = true\n"));
        let Ok(engine) = &app.engine else { return };
        assert_eq!((engine.phono_limiter(), engine.phono_bass_mono()), (-12.0, 60.0), "auf den Bereich begrenzt");
        let sep = engine.phono_separation(1000.0).0;
        assert!(sep > 20.0 && sep < 40.0, "Kanaltrennung bei 1 kHz {sep} dB");
        // MC: Last wird auf den Bereich des Tonabnehmers begrenzt, unbekannter Tonabnehmer ändert nichts
        app.apply_sound(&Values::parse("phono_cart = Gibt es nicht\n"));
        let Ok(engine) = &app.engine else { return };
        assert_eq!(engine.phono_cartridge().name, "MM, hochinduktiv");
        app.apply_sound(&Values::parse("phono_cart = MC, niedrige Impedanz\nphono_load_ohm = 47000\n"));
        let Ok(engine) = &app.engine else { return };
        assert_eq!(engine.phono_load().0, 1000.0, "auf den MC-Bereich begrenzt");
    }
}
