use std::collections::HashSet;
use std::path::{Path, PathBuf};
use std::sync::atomic::{AtomicBool, Ordering};
use std::sync::{Arc, Mutex};
use std::time::Duration;

use player::abx::{self, Abx, Is, Listen};
use player::curves::{self, WindowMeter};
use player::engine::{Engine, Event};
use tube_dsp::{Catalog, Feature, Slot, Tolerance};
use player::library::{is_audio_file, scan_folder, Track};
use player::presets::{self, Preset};
use player::settings::{self, Values};
use player::waveform::{self, Waveform};

struct App {
    engine: Result<Engine, String>,
    /// Klang-Presets: mitgelieferte, eigene, zuletzt geladenes, Eingaben zum Speichern und letzte Meldung.
    presets_factory: Vec<Preset>,
    presets_user: Vec<Preset>,
    preset_current: Option<String>,
    preset_saving: bool,
    preset_name: String,
    preset_desc: String,
    preset_note: String,
    /// Letzte bekannte Fenstergröße (innen) und Lage (außen) in Punkten, für die Einstellungsdatei.
    window: Option<([f32; 2], [f32; 2])>,
    /// Zuletzt gespielter Titel: in der Liste markiert, bei Play wird er gestartet; `scroll_to_last` rückt ihn einmal ins Bild.
    last_track: Option<usize>,
    scroll_to_last: bool,
    folder: Option<PathBuf>,
    tracks: Vec<Track>,
    current: Option<usize>,
    failed: HashSet<usize>,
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
    /// Rechtes Klang-Panel: sichtbar? Welcher Reiter?
    show_side: bool,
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
    show_help: bool,
    /// Wünsche der Oberfläche, die am Bildende umgesetzt werden (Schaltung neu bauen).
    pending_circuit: bool,
    pending_preamp: bool,
}

#[derive(Clone, Copy, PartialEq, Eq)]
enum Tab {
    Sound,
    Details,
    Test,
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
struct AbxRun {
    session: Abx,
    listen: Listen,
    /// Bypass-Einstellung vor dem Test, wird danach wiederhergestellt.
    restore_bypass: bool,
}

impl App {
    fn new(folder: Option<PathBuf>) -> Self {
        let mut status = String::new();
        let mut catalog = Catalog::builtin();
        // Eigene Röhren und Schaltungen: Ordner in der Umgebungsvariablen TUBE_PRESETS.
        if let Some(dir) = std::env::var_os("TUBE_PRESETS") {
            if let Err(e) = catalog.add_dir(std::path::Path::new(&dir)) {
                status = format!("Eigene Presets: {e}");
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
            tracks: Vec::new(),
            current: None,
            presets_factory: presets::factory(),
            presets_user: presets::load_user(),
            preset_current: None,
            preset_saving: false,
            preset_name: String::new(),
            preset_desc: String::new(),
            preset_note: String::new(),
            window: None,
            last_track: None,
            scroll_to_last: false,
            failed: HashSet::new(),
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
            show_side: true,
            tab: Tab::Sound,
            wave_for: None,
            wave_job: None,
            waveform: None,
            drag: None,
            seek_hold: None,
            wave_h: 64.0,
            graph_h: 150.0,
            show_graphs: true,
            show_help: true,
            pending_circuit: false,
            pending_preamp: false,
        };
        match &app.engine {
            Err(e) => app.status = e.clone(),
            Ok(engine) => {
                // Startwerte der Feinheiten übernehmen: Bauteilstreuung 50 %, Brummen und Rauschen -80 dBFS.
                engine.set_interference(app.hum_db, app.noise_db, app.mains_hz);
                // Vorstufe 4 dB über ihrem Standardpegel, Lautsprecher-Mix 80 %, Dynamik an (Modellstandard).
                let default = engine.catalog().section(Slot::Preamp, &app.preamp).map_or(0.0, |p| p.default_drive_db);
                engine.set_tube_drive_db(default as f32 + 4.0);
                engine.set_speaker_mix(0.8);
                app.pending_circuit = true;
            }
        }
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
        self.last_track = None;
        self.failed.clear();
        match scan_folder(&folder) {
            Ok(tracks) => {
                self.status = if tracks.is_empty() {
                    "Keine Audiodateien im Ordner (MP3, M4A, FLAC, Ogg, WAV, AIFF)".into()
                } else {
                    format!("{} Titel", tracks.len())
                };
                self.tracks = tracks;
            }
            Err(e) => {
                self.tracks.clear();
                self.status = format!("Ordner nicht lesbar: {e}");
            }
        }
        self.folder = Some(folder);
    }

    /// Markiert den zuletzt gespielten Titel (ohne ihn zu starten), wenn er in der geladenen Liste steht.
    fn restore_last_track(&mut self, path: Option<&str>) {
        let Some(path) = path.map(Path::new) else { return };
        self.last_track = self.tracks.iter().position(|t| t.path == path);
        self.scroll_to_last = self.last_track.is_some();
    }

    /// Nächster abspielbarer Titel nach `from` (defekte werden übersprungen).
    fn next_playable(&self, from: usize) -> Option<usize> {
        (from + 1..self.tracks.len()).find(|i| !self.failed.contains(i))
    }

    fn prev_playable(&self, from: usize) -> Option<usize> {
        (0..from).rev().find(|i| !self.failed.contains(i))
    }

    fn start_track(&mut self, index: usize) {
        let Ok(engine) = &self.engine else { return };
        self.generation += 1;
        self.current = Some(index);
        self.last_track = Some(index);
        engine.set_paused(false);
        engine.play(self.tracks[index].path.clone(), self.generation);
    }

    fn play_pause(&mut self) {
        match (&self.engine, self.current) {
            (Ok(engine), Some(_)) => engine.set_paused(!engine.is_paused()),
            (Ok(_), None) => {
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
        let Ok(engine) = &self.engine else { return };
        match self.next_playable(finished) {
            Some(i) => {
                self.generation += 1;
                self.current = Some(i);
                self.last_track = Some(i);
                engine.play_next_gapless(self.tracks[i].path.clone(), self.generation);
            }
            None => {
                self.current = None;
                self.status = "Ende der Titelliste".into();
            }
        }
    }

    /// Fenster des Blindtests; stellt den Bypass nach der gewählten Variante ein.
    fn abx_window(&mut self, ctx: &egui::Context) {
        let (Ok(engine), Some(run)) = (&self.engine, self.abx.as_mut()) else { return };
        let mut close = false;
        let mut open = true;
        egui::Window::new("Hörvergleich (ABX)").open(&mut open).collapsible(false).resizable(false).show(ctx, |ui| {
            if run.session.finished() {
                let (k, n, p) = (run.session.correct(), run.session.done(), run.session.p_value());
                ui.heading(format!("{k} von {n} richtig"));
                ui.label(format!("Wahrscheinlichkeit, so viele Treffer durch Raten zu erreichen: {:.1} %", p * 100.0));
                ui.label(abx::verdict(p));
                ui.weak(run.session.history().iter().map(|&h| if h { "✓" } else { "✗" }).collect::<Vec<_>>().join(" "));
                if ui.button("Schließen").clicked() {
                    close = true;
                }
                // Nach dem Test wieder offen hören: ohne Verstellung der Zuordnung.
                return;
            }
            ui.label(format!("Durchgang {} von {}", run.session.done() + 1, run.session.trials()));
            ui.label("A ist ohne, B mit Röhrenmodell. X ist eines von beiden. Wechsle beliebig und rate dann, was X ist.");
            ui.horizontal(|ui| {
                for (label, l) in [("A", Listen::A), ("B", Listen::B), ("X", Listen::X)] {
                    if ui.add_sized([60.0, 30.0], egui::Button::new(label).selected(run.listen == l)).clicked() {
                        run.listen = l;
                    }
                }
            });
            ui.horizontal(|ui| {
                if ui.button("X ist A").clicked() {
                    run.session.answer(Is::A);
                }
                if ui.button("X ist B").clicked() {
                    run.session.answer(Is::B);
                }
            });
            ui.weak("Das Ergebnis siehst du erst am Ende. Tipp: Gleiche Lautstärke, kurze Abschnitte wiederholen.");
            if ui.button("Abbrechen").clicked() {
                close = true;
            }
        });
        if !run.session.finished() {
            engine.set_tube_bypass(!run.session.plays_b(run.listen));
        }
        if close || !open {
            engine.set_tube_bypass(run.restore_bypass);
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
    ui.scope(|ui| {
        ui.spacing_mut().slider_width = (ui.available_width() - 80.0).max(80.0);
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
    response.on_hover_text("Ziehen, um die Höhe zu ändern");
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
    /// Datei oder Ordner öffnen. Bei einer Datei: ihren Ordner laden und die Datei abspielen.
    fn open_path(&mut self, path: &Path) {
        if path.is_dir() {
            self.load_folder(path.to_path_buf());
        } else if is_audio_file(path) {
            if let Some(dir) = path.parent() {
                if self.folder.as_deref() != Some(dir) {
                    self.load_folder(dir.to_path_buf());
                }
            }
            if let Some(i) = self.tracks.iter().position(|t| t.path == path) {
                self.start_track(i);
            }
        } else {
            self.status = format!("{}: Format wird nicht unterstützt", path.display());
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
        self.generation += 1;
        self.seek_hold = Some((secs.max(0.0), std::time::Instant::now()));
        engine.play_from(self.tracks[i].path.clone(), self.generation, secs.max(0.0));
    }

    /// Hält die Wellenform zum laufenden Titel aktuell und holt fertige Ergebnisse ab.
    fn update_waveform(&mut self) {
        if self.current != self.wave_for {
            if let Some(job) = self.wave_job.take() {
                job.cancel.store(true, Ordering::Relaxed);
            }
            self.waveform = None;
            self.drag = None;
            self.wave_for = self.current;
            if let Some(i) = self.current {
                self.wave_job = Some(WaveJob::start(self.tracks[i].path.clone()));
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
        let Ok(engine) = &self.engine else { return };
        if let Some(x) = v.num("oversampling") { engine.set_oversampling(x as usize); }
        if let Some(x) = v.num("mains_hz") { self.mains_hz = (x as f32).clamp(40.0, 70.0); }
        if let Some(x) = v.num("integration_s") { self.integration_s = x.clamp(0.05, 10.0); }
        if let Some(x) = v.num("abx_trials") { self.abx_trials = (x as usize).clamp(4, 100); }
        if let Some(x) = v.flag("show_side") { self.show_side = x; }
        if let Some(x) = v.flag("show_graphs") { self.show_graphs = x; }
        if let Some(x) = v.flag("show_help") { self.show_help = x; }
        if let Some(x) = v.num("wave_h") { self.wave_h = (x as f32).clamp(24.0, 400.0); }
        if let Some(x) = v.num("graph_h") { self.graph_h = (x as f32).clamp(60.0, 600.0); }
        match v.text("tab") {
            Some("sound") => self.tab = Tab::Sound,
            Some("details") => self.tab = Tab::Details,
            Some("test") => self.tab = Tab::Test,
            _ => {}
        }
        self.preset_current = v.text("preset").map(str::to_string);
        self.apply_sound(v);
        if let Some(x) = v.flag("tube_on") {
            if let Ok(engine) = &self.engine {
                engine.set_tube_bypass(!x);
            }
        }
    }

    /// Setzt alles, was den Klang bestimmt (Bausteine, Pegel, Schalter, Streuung, Störungen): beim Start aus den
    /// Einstellungen und beim Laden eines Klang-Presets. Fehlende oder ungültige Werte bleiben unverändert.
    fn apply_sound(&mut self, v: &Values) {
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
        let tolerance = Tolerance::new(self.tolerance, self.seed).with_age(self.age);
        self.status = match engine.set_circuit(&self.preamp, &self.output, &self.speaker, tolerance) {
            Ok(()) => format!("{} + {} an {}", self.preamp, self.output, self.speaker),
            Err(e) => e,
        };
        self.pending_circuit = false;
        self.pending_preamp = false;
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
        ]
    }

    /// Ob die aktuellen Klangwerte vom Preset `name` abweichen (Zahlen auf drei Stellen genau, sonst als Text).
    fn preset_changed(&self, name: &str) -> bool {
        let (Ok(engine), Some(p)) = (&self.engine, self.presets_factory.iter().chain(self.presets_user.iter()).find(|p| p.name == name)) else { return false };
        let v = Values::parse(&p.text);
        self.sound_pairs(engine).iter().any(|(k, now)| match v.text(k) {
            None => false,
            Some(saved) => match (saved.parse::<f64>(), now.parse::<f64>()) {
                (Ok(a), Ok(b)) => (a - b).abs() > 1e-3 && !(k == &"seed"),
                _ => saved != now,
            },
        } || (*k == "seed" && v.text(k).is_some_and(|s| s != now)))
    }

    /// Lädt das Klang-Preset `name` (mitgeliefert oder eigen).
    fn load_preset(&mut self, name: &str) {
        let found = self.presets_factory.iter().chain(self.presets_user.iter()).find(|p| p.name == name).cloned();
        let Some(p) = found else { return };
        let v = Values::parse(&p.text);
        self.apply_sound(&v);
        self.preset_current = Some(p.name.clone());
        self.preset_note = format!("Preset „{}“ geladen", p.name);
    }

    /// Speichert die aktuellen Klangeinstellungen als eigenes Preset.
    fn save_preset(&mut self) {
        let Ok(engine) = &self.engine else { return };
        let name = self.preset_name.trim().to_string();
        if self.presets_factory.iter().any(|p| p.name == name) {
            self.preset_note = "Der Name gehört zu einem mitgelieferten Preset; bitte einen anderen wählen".into();
            return;
        }
        let pairs = self.sound_pairs(engine);
        let description = self.preset_desc.clone();
        let result = match presets::user_dir() {
            Some(dir) => presets::save_user_to(&dir, &name, &description, &pairs),
            None => Err("Kein Ordner für Einstellungen gefunden".into()),
        };
        match result {
            Ok(_) => {
                self.presets_user = presets::load_user();
                self.preset_current = Some(name.clone());
                self.preset_note = format!("Preset „{name}“ gespeichert");
                self.preset_saving = false;
            }
            Err(e) => self.preset_note = e,
        }
    }

    fn delete_preset(&mut self, name: &str) {
        let result = match presets::user_dir() {
            Some(dir) => presets::delete_user_from(&dir, name),
            None => Err("Kein Ordner für Einstellungen gefunden".into()),
        };
        self.preset_note = match result {
            Ok(()) => {
                self.presets_user = presets::load_user();
                if self.preset_current.as_deref() == Some(name) {
                    self.preset_current = None;
                }
                format!("Preset „{name}“ gelöscht")
            }
            Err(e) => e,
        };
    }

    /// Schreibt die Einstellungen; Fehler werden nur gemeldet, das Beenden hält das nicht auf.
    fn save_settings(&self) {
        let Ok(engine) = &self.engine else { return };
        // Läuft gerade ein Blindtest, gilt die Einstellung von vorher.
        let bypass = self.abx.as_ref().map_or_else(|| engine.tube_bypass(), |a| a.restore_bypass);
        let tab = match self.tab { Tab::Sound => "sound", Tab::Details => "details", Tab::Test => "test" };
        let mut pairs = self.sound_pairs(engine);
        pairs.extend([
            ("oversampling", engine.oversampling().to_string()),
            ("mains_hz", self.mains_hz.to_string()),
            ("integration_s", self.integration_s.to_string()),
            ("abx_trials", self.abx_trials.to_string()),
            ("tube_on", (!bypass).to_string()),
            ("show_side", self.show_side.to_string()),
            ("show_graphs", self.show_graphs.to_string()),
            ("show_help", self.show_help.to_string()),
            ("wave_h", self.wave_h.to_string()),
            ("graph_h", self.graph_h.to_string()),
            ("tab", tab.to_string()),
            ("preset", self.preset_current.clone().unwrap_or_default()),
            ("folder", self.folder.as_ref().map_or(String::new(), |f| f.to_string_lossy().to_string())),
            ("last_track", self.last_track.and_then(|i| self.tracks.get(i)).map_or(String::new(), |t| t.path.to_string_lossy().to_string())),
        ]);
        if let Some((size, pos)) = self.window {
            pairs.extend([("win_w", size[0].to_string()), ("win_h", size[1].to_string()), ("win_x", pos[0].to_string()), ("win_y", pos[1].to_string())]);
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
            let tolerance = Tolerance::new(self.tolerance, self.seed).with_age(self.age);
            self.status = match engine.set_circuit(&self.preamp, &self.output, &self.speaker, tolerance) {
                Ok(()) => format!("{} + {} an {}", self.preamp, self.output, self.speaker),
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
        egui::Panel::top("top").show(ui, |ui| {
            ui.add_space(2.0);
            ui.columns(3, |cols| {
                // Links
                cols[0].horizontal(|ui| {
                    if ui.button("Ordner öffnen …").on_hover_text("Einen Ordner mit Musik laden (oder einfach ins Fenster ziehen)").clicked() {
                        if let Some(folder) = rfd::FileDialog::new().pick_folder() {
                            self.load_folder(folder);
                        }
                    }
                    if ui.button("Datei öffnen …").on_hover_text("Eine einzelne Datei abspielen").clicked() {
                        if let Some(file) = rfd::FileDialog::new().add_filter("Audio", player::library::EXTENSIONS).pick_file() {
                            self.open_path(&file);
                        }
                    }
                });
                // Mitte
                { let w = cols[1].available_width(); cols[1].allocate_ui_with_layout(egui::vec2(w, 26.0), egui::Layout::left_to_right(egui::Align::Center), |ui| {
                    ui.add_space(((ui.available_width() - 290.0) / 2.0).max(0.0));
                    if let Ok(engine) = &self.engine {
                        let blind = self.abx.is_some();
                        let on = !engine.tube_bypass();
                        ui.add_enabled_ui(!blind, |ui| {
                            let text = egui::RichText::new(if on { "Röhrenklang: an" } else { "Röhrenklang: aus" }).strong().size(15.0);
                            let tip = "Ein (gedrückt): Das Signal läuft durch das Röhrenmodell. Aus: unverändert (Bypass), zum Vergleichen. Während eines Blindtests gesperrt.";
                            if ui.add_sized([170.0, 26.0], egui::Button::new(text).selected(on)).on_hover_text(tip).clicked() {
                                engine.set_tube_bypass(on);
                            }
                        });
                    }
                    let help = ui.add_sized([26.0, 24.0], egui::Button::new(egui::RichText::new("?").strong()).selected(self.show_help));
                    if help.on_hover_text("Hilfe- und Beschreibungstexte ein- oder ausblenden").clicked() {
                        self.show_help = !self.show_help;
                    }
                    if let Ok(engine) = &self.engine {
                        let (text, load) = match engine.cpu_load_percent() {
                            Some(p) => (format!("CPU {:.0} %", p), p),
                            None => ("CPU – %".to_string(), 0.0),
                        };
                        let color = if load >= 80.0 { player::theme::ERROR } else if load >= 50.0 { player::theme::WARN } else { ui.visuals().weak_text_color() };
                        ui.add_sized([70.0, 24.0], egui::Label::new(egui::RichText::new(text).color(color).monospace()))
                            .on_hover_text(
                                "Rechenlast des Röhrenklangs\n\
                                 Gemessen wird, wie viel Zeit das Röhrenmodell braucht, um die Musik zu berechnen, im Verhältnis zur Dauer der Musik. Bezogen auf einen einzelnen Prozessorkern: 33 % heißt, ein Drittel der verfügbaren Zeit ist belegt.\n\
                                 Wichtig ist nur: Über 100 % kommt die Berechnung nicht mehr hinterher, dann knackt oder stockt der Ton. Bis etwa 80 % ist alles sicher (grau, ab 50 % orange, ab 80 % rot).\n\
                                 Die Aktivitätsanzeige des Computers nennt andere Zahlen: Sie zeigt den ganzen Player samt Oberfläche, und die Gesamtauslastung ist ein Mittel über alle Kerne.\n\
                                 Mehr Last verursachen: Gegentakt-Endstufe, starke Gegenkopplung, zwei Vorstufen und das 8-fache Oversampling (Feinheiten, Rechengenauigkeit). „CPU – %“: gerade keine Wiedergabe."
                            );
                    }
                }); }
                // Rechts
                { let w = cols[2].available_width(); cols[2].allocate_ui_with_layout(egui::vec2(w, 26.0), egui::Layout::right_to_left(egui::Align::Center), |ui| {
                    let label = if self.show_side { "Klang-Panel ausblenden" } else { "Klang-Panel einblenden" };
                    if ui.selectable_label(self.show_side, label).on_hover_text("Röhren, Regler und Hörtest").clicked() {
                        self.show_side = !self.show_side;
                    }
                }); }
            });
            ui.add_space(2.0);
        });
    }

    /// Unten: Wellenform mit Position, Steuerung, Status.
    fn transport_bar(&mut self, ui: &mut egui::Ui) {
        let limit = ui.ctx().content_rect().height() * 0.4;
        egui::Panel::bottom("transport").show(ui, |ui| {
            grip(ui, &mut self.wave_h, 28.0, limit.max(60.0));
            let duration = self.duration();
            let position = self.position();
            let size = egui::vec2(ui.available_width(), self.wave_h);
            let mut drag = self.drag;
            let jump = waveform::seek_bar(ui, size, self.waveform.as_ref(), duration, position, &mut drag);
            self.drag = drag;
            if let Some(secs) = jump {
                self.seek_to(secs);
            }
            ui.add_space(4.0);
            ui.horizontal_wrapped(|ui| {
                let has_tracks = !self.tracks.is_empty();
                ui.add_enabled_ui(has_tracks, |ui| {
                    if ui.add_sized([70.0, 28.0], egui::Button::new("Zurück")).on_hover_text("Vorheriger Titel").clicked() {
                        self.prev();
                    }
                    let paused = self.engine.as_ref().is_ok_and(|e| e.is_paused());
                    let playing = self.current.is_some() && !paused;
                    let label = if playing { "Pause" } else { "Play" };
                    if ui.add_sized([80.0, 28.0], egui::Button::new(egui::RichText::new(label).strong())).on_hover_text("Leertaste").clicked() {
                        self.play_pause();
                    }
                    if ui.add_sized([70.0, 28.0], egui::Button::new("Weiter")).on_hover_text("Nächster Titel").clicked() {
                        self.next();
                    }
                });
                let shown = self.drag.unwrap_or(position);
                ui.monospace(format!("{} / {}", waveform::format_time(shown), if duration > 0.0 { waveform::format_time(duration) } else { "--:--".into() }));
                ui.separator();
                if self.abx.is_some() {
                    ui.weak("Blindtest läuft");
                }
                match self.current {
                    Some(i) => {
                        let t = &self.tracks[i];
                        let text = match &t.artist {
                            Some(a) => format!("{}  –  {a}", t.display_title()),
                            None => t.display_title().to_string(),
                        };
                        ui.add(egui::Label::new(egui::RichText::new(text).strong()).truncate());
                    }
                    None => {
                        ui.weak("Kein Titel läuft");
                    }
                }
            });
            ui.horizontal(|ui| {
                ui.with_layout(egui::Layout::right_to_left(egui::Align::Center), |ui| {
                    let label = if self.show_graphs { "Grafiken ausblenden" } else { "Grafiken einblenden" };
                    if ui.selectable_label(self.show_graphs, label).on_hover_text("Kennlinie, Frequenzgang und Oberwellen").clicked() {
                        self.show_graphs = !self.show_graphs;
                    }
                    ui.with_layout(egui::Layout::left_to_right(egui::Align::Center), |ui| {
                        ui.add(egui::Label::new(egui::RichText::new(&self.status).weak().small()).truncate());
                    });
                });
            });
            ui.add_space(2.0);
        });
    }

    /// Über der Wellenform: Kennlinie, Frequenzgang und Oberwellen, immer sichtbar; die Höhe ist per Ziehen am Rand einstellbar.
    fn graph_panel(&mut self, ui: &mut egui::Ui) {
        let Ok(engine) = &self.engine else { return };
        if !self.show_graphs {
            return;
        }
        let limit = ui.ctx().content_rect().height() * 0.5;
        let active = !engine.tube_bypass();
        // Oberwellen für den Spitzenpegel des letzten Messfensters, auf ganze dB gerundet. Ohne Signal: Testton mit -12 dBFS.
        let (level, label) = match self.meter.level_db() {
            Some(avg) => {
                let level = avg.clamp(-60.0, 0.0).round();
                self.harmonics_level = Some(level);
                (level, format!("Fenster {:.0} ms", self.integration_s * 1000.0))
            }
            None => (-12.0, "Testton".to_string()),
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
            let level_text = self.meter.level_db().map_or(String::new(), |avg| format!(" Spitzenpegel {avg:.1} dBFS."));
            ui.columns(3, |cols| {
                let (transfer, response) = (engine.transfer_curve(0, 257), engine.frequency_response());
                let right = engine.transfer_curve(1, 257);
                beside(
                    &mut cols[0],
                    height,
                    "Wie die Schaltung den Pegel verformt: je weiter die Kurve von der gestrichelten Diagonale (ohne Röhre) abweicht, desto mehr Verzerrung.\nOrange = links, violett = rechts. Blau = Pegelspitzen am Eingang.",
                    |ui, size| curves::transfer_plot(ui, size, &transfer, &right, peaks, active),
                );
                beside(
                    &mut cols[1],
                    height,
                    "Welche Töne betont oder gedämpft werden, bezogen auf 1 kHz. Hier wirken Endstufe, Lautsprecher und Lautsprecher-Mix.",
                    |ui, size| curves::response_plot(ui, size, &response, active),
                );
                if let Some((_, h, thd)) = &self.harmonics {
                    let text = format!("Zusätzliche Töne (H2 bis H9) im Verhältnis zur Grundwelle, berechnet für den Spitzenpegel des Messfensters. Klirr = Summe daraus.{level_text}");
                    beside(&mut cols[2], height, &text, |ui, size| curves::harmonics_plot(ui, size, h, *thd, &format!("{level:+.0} dBFS ({label})"), active));
                }
            });
        });
    }

    /// Mitte: Titelliste, oder beim ersten Start eine kurze Anleitung.
    fn central(&mut self, ui: &mut egui::Ui) {
        egui::CentralPanel::default().show(ui, |ui| {
            if self.tracks.is_empty() {
                ui.vertical_centered(|ui| {
                    ui.add_space((ui.available_height() * 0.18).min(80.0));
                    ui.heading("TIU Audio Player");
                    ui.add_space(6.0);
                    ui.label("Musik hören und dabei den Klang einer Röhrenschaltung formen.");
                    ui.add_space(16.0);
                    if ui.add_sized([240.0, 36.0], egui::Button::new(egui::RichText::new("Ordner mit Musik öffnen …").strong())).clicked() {
                        if let Some(folder) = rfd::FileDialog::new().pick_folder() {
                            self.load_folder(folder);
                        }
                    }
                    ui.add_space(4.0);
                    hint(ui, "oder einen Ordner bzw. eine Datei ins Fenster ziehen");
                    ui.add_space(16.0);
                    ui.group(|ui| {
                        ui.set_max_width(420.0);
                        player::theme::heading(ui, "So geht's");
                        ui.label("1.  Ordner öffnen und einen Titel anklicken (oder Play).");
                        ui.label("2.  Oben „Röhrenklang“ an- und ausschalten und vergleichen.");
                        ui.label("3.  Rechts im Klang-Panel Röhren wählen und Pegel verändern.");
                        ui.label("4.  Im Reiter „Hörtest“ prüfen, ob du den Unterschied wirklich hörst.");
                    });
                    ui.add_space(8.0);
                    hint(ui, "Formate: MP3, M4A (AAC/ALAC), FLAC, Ogg Vorbis, WAV, AIFF");
                });
                return;
            }
            let wide = ui.available_width() > 560.0;
            let mid = ui.available_width() > 400.0;
            let mut start = None;
            egui::ScrollArea::vertical().auto_shrink(false).show(ui, |ui| {
                egui::Grid::new("tracks").striped(true).min_col_width(24.0).show(ui, |ui| {
                    ui.strong("Nr.");
                    ui.strong("Titel");
                    if mid {
                        ui.strong("Interpret");
                    }
                    if wide {
                        ui.strong("Album");
                    }
                    ui.strong("Dauer");
                    ui.end_row();
                    for (i, t) in self.tracks.iter().enumerate() {
                        let broken = self.failed.contains(&i);
                        let current = self.current == Some(i) || (self.current.is_none() && self.last_track == Some(i));
                        ui.label(t.track.map(|n| n.to_string()).unwrap_or_default());
                        let title = if broken { format!("[defekt] {}", t.display_title()) } else { t.display_title().to_string() };
                        let row = ui.selectable_label(current, title);
                        if self.scroll_to_last && self.last_track == Some(i) {
                            row.scroll_to_me(Some(egui::Align::Center));
                            self.scroll_to_last = false;
                        }
                        if row.clicked() && !broken {
                            start = Some(i);
                        }
                        if mid {
                            ui.label(t.artist.as_deref().unwrap_or(""));
                        }
                        if wide {
                            ui.label(t.album.as_deref().unwrap_or(""));
                        }
                        ui.label(t.duration_s.map(waveform::format_time).unwrap_or_default());
                        ui.end_row();
                    }
                });
            });
            if let Some(i) = start {
                self.start_track(i);
            }
        });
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
            ui.horizontal_wrapped(|ui| {
                for (tab, label) in [(Tab::Sound, "Klang"), (Tab::Details, "Feinheiten"), (Tab::Test, "Hörtest")] {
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

    /// Klang-Presets laden, speichern und löschen (oben im Reiter Klang).
    fn preset_block(&mut self, ui: &mut egui::Ui) {
        if self.engine.is_err() {
            return;
        }
        player::theme::heading(ui, "Klang-Preset");
        hint(ui, "Fasst alle Klangeinstellungen unter einem Namen zusammen: Bausteine, Pegel, Schalter, Streuung, Alter, Kabel, Störungen. Die mitgelieferten sind Annäherungen an bekannte Bauarten, keine Nachbildungen bestimmter Geräte.");
        let mut load: Option<String> = None;
        let mut delete: Option<String> = None;
        let current = self.preset_current.clone();
        let changed = current.as_ref().is_some_and(|c| self.preset_changed(c));
        let selected = match &current {
            Some(c) if changed => format!("{c} (geändert)"),
            Some(c) => c.clone(),
            None => "(eigene Einstellung)".to_string(),
        };
        egui::ComboBox::from_id_salt("preset").selected_text(selected).width(ui.available_width() - 8.0).show_ui(ui, |ui| {
            for p in &self.presets_factory {
                let r = ui.selectable_label(current.as_deref() == Some(p.name.as_str()), &p.name);
                if r.clicked() {
                    load = Some(p.name.clone());
                }
                r.on_hover_text(&p.description);
            }
            if !self.presets_user.is_empty() {
                ui.separator();
                ui.weak("Eigene");
                for p in &self.presets_user {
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
            if let Some(p) = self.presets_factory.iter().chain(self.presets_user.iter()).find(|p| &p.name == cur) {
                if !p.description.is_empty() {
                    hint(ui, &p.description);
                }
            }
        }
        ui.horizontal(|ui| {
            if ui.button("Speichern unter …").on_hover_text("Die aktuellen Klangeinstellungen als eigenes Preset ablegen").clicked() {
                self.preset_saving = !self.preset_saving;
                if self.preset_saving && self.preset_name.is_empty() {
                    self.preset_name = current.clone().filter(|c| self.presets_user.iter().any(|p| &p.name == c)).unwrap_or_default();
                }
            }
            let own = current.as_ref().is_some_and(|c| self.presets_user.iter().any(|p| &p.name == c));
            ui.add_enabled_ui(own, |ui| {
                if ui.button("Löschen").on_hover_text("Das gewählte eigene Preset löschen (mitgelieferte lassen sich nicht löschen)").clicked() {
                    delete = current.clone();
                }
            });
        });
        let mut save = false;
        if self.preset_saving {
            ui.horizontal(|ui| {
                ui.label("Name");
                let r = ui.add(egui::TextEdit::singleline(&mut self.preset_name).desired_width(ui.available_width() - 8.0).hint_text("z. B. Abendklang"));
                save = r.lost_focus() && ui.input(|i| i.key_pressed(egui::Key::Enter));
            });
            ui.add(egui::TextEdit::singleline(&mut self.preset_desc).desired_width(ui.available_width() - 8.0).hint_text("Beschreibung (freiwillig)"));
            ui.horizontal(|ui| {
                if ui.button("Speichern").clicked() {
                    save = true;
                }
                if ui.button("Abbrechen").clicked() {
                    self.preset_saving = false;
                }
            });
        }
        if let Some(n) = load {
            self.load_preset(&n);
        }
        if let Some(n) = delete {
            self.delete_preset(&n);
        }
        if save {
            self.save_preset();
        }
        if !self.preset_note.is_empty() {
            hint(ui, &self.preset_note.clone());
        }
        ui.add_space(8.0);
        ui.separator();
    }

    fn tab_sound(&mut self, ui: &mut egui::Ui) {
        self.preset_block(ui);
        let Ok(engine) = &self.engine else { return };
        let mut speaker_mix_changed = None;
        if engine.tube_bypass() {
            ui.colored_label(ui.visuals().warn_fg_color, "Röhrenklang ist aus. Oben einschalten, um etwas zu hören.");
            ui.add_space(4.0);
        }
        hint(ui, "Der Weg des Signals: Vorstufe, Endstufe, Lautsprecher.");
        for (label, slot) in [("Vorstufe", Slot::Preamp), ("Endstufe", Slot::Output), ("Lautsprecher", Slot::Speaker)] {
            ui.add_space(6.0);
            ui.strong(label);
            let selected = match slot {
                Slot::Preamp => &mut self.preamp,
                Slot::Output => &mut self.output,
                Slot::Speaker => &mut self.speaker,
            };
            egui::ComboBox::from_id_salt(label).selected_text(selected.as_str()).width(ui.available_width() - 8.0).show_ui(ui, |ui| {
                for section in engine.catalog().sections(slot) {
                    let r = ui.selectable_value(selected, section.name.clone(), &section.name);
                    if r.changed() {
                        self.pending_circuit = true;
                        if slot == Slot::Preamp {
                            self.pending_preamp = true;
                        }
                    }
                    let mut tip = section.description.clone();
                    if slot == Slot::Output {
                        tip.push_str(&format!("\nAusgangswiderstand: {} Ω", section.output_resistance));
                    }
                    r.on_hover_text(tip);
                }
            });
            if let Some(sec) = engine.catalog().section(slot, selected) {
                hint(ui, &sec.description);
            }
            if slot == Slot::Speaker {
                ui.add_space(4.0);
                ui.label("Lautsprecher-Mix");
                let mut mix = engine.speaker_mix() * 100.0;
                let slider = egui::Slider::new(&mut mix, 0.0..=100.0).custom_formatter(|v, _| format!("{v:.0} %"));
                let r = wide_slider(ui, slider).on_hover_text("0 % = Signal ohne Lautsprecherkurve, 100 % = voller Lautsprecher (Standard). Dazwischen wird übergeblendet, so hörst du, was der Lautsprecher zum Klang beiträgt");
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
        player::theme::heading(ui, "Pegel");
        hint(ui, "Mehr Pegel = mehr Sättigung = mehr Röhrenklang (und Klirr). 0 dB ist sauber.");
        ui.add_enabled_ui(!engine.tube_bypass(), |ui| {
            // Relativ zum Standard der gewählten Vorstufe (0 dB = etwa 0,5 % Klirr bei -6 dBFS).
            let default = engine.catalog().section(Slot::Preamp, &self.preamp).map_or(0.0, |p| p.default_drive_db) as f32;
            ui.label("Vorstufe");
            let mut rel = engine.tube_drive_db() - default;
            let r = wide_slider(ui, egui::Slider::new(&mut rel, -30.0..=30.0).suffix(" dB"));
            if r.on_hover_text("Eingangspegel der Vorstufe relativ zum Standard. Mehr Pegel, mehr Sättigung der Vorstufenröhren").changed() {
                engine.set_tube_drive_db(rel + default);
            }
            ui.label("Endstufe");
            let mut stage = engine.tube_stage_db();
            let r = wide_slider(ui, egui::Slider::new(&mut stage, -30.0..=30.0).suffix(" dB"));
            if r.on_hover_text("Ansteuerung der Endstufe: mehr Pegel, mehr Sättigung der Endröhren").changed() {
                engine.set_tube_stage_db(stage);
            }
            if ui.button("Pegel zurücksetzen").clicked() {
                engine.set_tube_drive_db(default);
                engine.set_tube_stage_db(0.0);
            }
        });
    }

    /// Eine Eigenschaft der Schaltung mit Schalter und Erklärung.
    fn feature_box(ui: &mut egui::Ui, engine: &Engine, feature: Feature, label: &str, tip: &str, text: &str) {
        let mut on = engine.feature(feature);
        if ui.checkbox(&mut on, label).on_hover_text(tip).changed() {
            engine.set_feature(feature, on);
        }
        hint(ui, text);
    }

    /// Reiter „Feinheiten“: alle Eigenheiten echter Geräte, von oben nach unten in Signalreihenfolge,
    /// jede einzeln abschaltbar. Die Bauteilstreuung gilt für alle Teile.
    fn tab_details(&mut self, ui: &mut egui::Ui) {
        let Ok(engine) = &self.engine else { return };
        hint(ui, "Eigenheiten echter Geräte, in der Reihenfolge des Signals. Jede lässt sich einzeln ausschalten; die Grundeinstellung klingt sauber.");
        ui.add_space(6.0);

        player::theme::heading(ui, "Rechengenauigkeit");
        let mut eight = engine.oversampling() == 8;
        if ui
            .checkbox(&mut eight, "8-faches Oversampling (statt 4-fach)")
            .on_hover_text("Rechnet die Röhrenstufen mit 384 statt 192 kHz bei 48 kHz Wiedergabe. Weniger Aliasing bei harter Übersteuerung, etwa der Gegentakt-Endstufe nahe Vollaussteuerung. Doppelter Rechenaufwand; die Verzögerung bleibt gleich. Die Schaltung wird dafür neu gebaut.")
            .changed()
        {
            engine.set_oversampling(if eight { 8 } else { 4 });
            self.pending_circuit = true;
        }
        hint(ui, "Bei normalen Pegeln kein hörbarer Unterschied; nur bei lauter Übersteuerung mit hohen Tönen kommen weniger Störlinien.");
        ui.add_space(4.0);

        player::theme::heading(ui, "Bauteilstreuung (alle Teile)");
        hint(ui, "Jeder Kanal bekommt leicht andere Röhren und Bauteilwerte (Röhren, Widerstände, Kondensatoren, Übertrager), wie bei echten Geräten. 0 % = alle Teile genau gleich.");
        let slider = wide_slider(ui, egui::Slider::new(&mut self.tolerance, 0.0..=1.0).custom_formatter(|v, _| format!("{:.0} %", v * 100.0)));
        slider.clone().on_hover_text("Streuung der Bauteile");
        // Neu bauen erst beim Loslassen, damit das Ziehen nicht ständig Kennlinien rechnet.
        if slider.drag_stopped() || (slider.changed() && !slider.dragged()) {
            self.pending_circuit = true;
        }
        if ui.button("Würfeln").on_hover_text("Anderer Satz Röhren und Bauteile").clicked() {
            self.seed = self.seed.wrapping_mul(6364136223846793005).wrapping_add(1442695040888963407);
            self.pending_circuit = true;
        }

        ui.add_space(4.0);
        player::theme::heading(ui, "Röhrenzustand");
        hint(ui, "Alter: Emission und Steilheit der Röhren lassen nach (weniger Verstärkung und Strom, jede Röhre anders, bis zu 6 dB mehr Rauschen). Gilt wie die Streuung nach dem Loslassen. 0 % = alle Röhren neu.");
        let age = wide_slider(ui, egui::Slider::new(&mut self.age, 0.0..=1.0).custom_formatter(|v, _| format!("{:.0} %", v * 100.0)));
        age.clone().on_hover_text("Röhrenalter: 0 % neu, 100 % am Ende der Lebensdauer");
        if age.drag_stopped() || (age.changed() && !age.dragged()) {
            self.pending_circuit = true;
        }
        Self::feature_box(
            ui,
            engine,
            Feature::WarmUp,
            "Aufwärmphase nach dem Start",
            "Nach dem Start steigen Pegel und Verstärkung langsam an (etwa 25 Sekunden), wie bei Röhren, die erst warm werden müssen. Aus: sofort betriebsbereit",
            "Der Ton beginnt leise und kommt dann herauf. Zählt ab dem Start des Players oder ab „Neu aufwärmen“.",
        );
        ui.add_enabled_ui(engine.feature(Feature::WarmUp), |ui| {
            if ui.button("Neu aufwärmen").on_hover_text("Röhren wieder kalt: Die Aufwärmphase beginnt von vorn").clicked() {
                engine.restart_warmup();
            }
        });

        ui.separator();
        player::theme::heading(ui, "1  Quelle und Eingang");
        Self::feature_box(
            ui,
            engine,
            Feature::InputNetwork,
            "Eingangsnetzwerk (Röhrenkapazität)",
            "Quellwiderstand gegen Eingangs- und Millerkapazität der Röhre: ein Tiefpass vor jeder Röhrenstufe",
            "Je höher der Quellwiderstand und die Verstärkung der Stufe, desto früher fallen die Höhen ab.",
        );
        ui.add_enabled_ui(engine.feature(Feature::InputNetwork), |ui| {
            ui.label("Quellwiderstand");
            let mut ohm = engine.source_ohm().max(100.0);
            let r = wide_slider(ui, egui::Slider::new(&mut ohm, 100.0..=1.0e6).logarithmic(true).custom_formatter(|v, _| {
                if v >= 1000.0 { format!("{:.0} kΩ", v / 1000.0) } else { format!("{v:.0} Ω") }
            }));
            if r.on_hover_text("Widerstand vor der ersten Röhre, zum Beispiel ein Lautstärkesteller. Niedrig: Höhen bleiben. Sehr hoch (hunderte kΩ): Höhen fallen hörbar ab, am stärksten bei der ECC83.").changed() {
                engine.set_source_ohm(ohm);
            }
        });

        ui.separator();
        player::theme::heading(ui, "2  Vorstufe");
        Self::feature_box(
            ui,
            engine,
            Feature::CathodeCap,
            "Kathodenkondensator (wandernder Arbeitspunkt)",
            "Der Arbeitspunkt wandert mit dem mittleren Pegel und fängt sich nach Pegelsprüngen mit einigen 10 ms wieder",
            "Die Röhren reagieren leicht auf den Pegelverlauf der Musik.",
        );
        Self::feature_box(
            ui,
            engine,
            Feature::HeaterHum,
            "Heizungsbrummen der Eingangsröhre",
            "Die Wechselstromheizung koppelt etwas Netzbrummen (Netzfrequenz selbst, nicht die doppelte) auf das Gitter der ersten Röhre",
            "Sehr leises Brummen mit 50 oder 60 Hz, besonders mit hochverstärkenden Röhren (ECC83).",
        );
        Self::feature_box(
            ui,
            engine,
            Feature::Microphonics,
            "Mikrofonie der Eingangsröhre",
            "Der Schall der Box lässt die Röhre bei etwa 600 Hz mitschwingen; das Signal gelangt als kleine Spannung an das Gitter zurück",
            "Töne um 600 Hz klingen etwas nach, bei hoher Stärke wird ein Klingeln hörbar. Die Schleife bleibt stabil.",
        );
        ui.add_enabled_ui(engine.feature(Feature::Microphonics), |ui| {
            ui.label("Stärke der Mikrofonie");
            let mut micro = engine.microphonics();
            let r = wide_slider(ui, egui::Slider::new(&mut micro, 0.0..=1.0).custom_formatter(|v, _| format!("{:.0} %", v * 100.0)));
            if r.on_hover_text("Kopplung vom Schall zurück zum Gitter. 100 % klingelt hörbar nach lauten Tönen um 600 Hz.").changed() {
                engine.set_microphonics(micro);
            }
        });

        ui.separator();
        player::theme::heading(ui, "3  Phasenumkehr");
        Self::feature_box(
            ui,
            engine,
            Feature::PhaseInverter,
            "Phasenumkehrstufe (Röhre und Widerstände)",
            "Teilt das Signal für die Gegentakt-Endröhren in zwei Phasen: Differenzstufe oder Kathodynstufe, je nach Endstufe. Aus: ideale gegenphasige Ansteuerung",
            "Eigene Verzerrung und leicht ungleiche Phasen (Widerstände und Röhren streuen mit der Bauteilstreuung). Wirkt nur bei Gegentakt-Endstufen mit Phasenumkehr.",
        );

        ui.separator();
        player::theme::heading(ui, "4  Endstufe und Netzteil");
        Self::feature_box(
            ui,
            engine,
            Feature::Sag,
            "Netzteil-Einbruch (Sag)",
            "Starker Strom lässt die Betriebsspannung der Endstufe absinken, danach erholt sie sich in einigen 10 ms",
            "Laute Spitzen werden etwas weicher. Wirkt bei Endstufen mit Netzteil-Widerstand (Eintakt, Klasse AB).",
        );
        Self::feature_box(
            ui,
            engine,
            Feature::SupplyRipple,
            "Brummen aus dem Netzteil (Restwelligkeit)",
            "Hinter Ladekondensator und Siebglied bleibt eine Restwelligkeit mit der doppelten Netzfrequenz auf der Betriebsspannung; sie erscheint als leises Brummen am Ausgang",
            "Eintakt brummt deutlich mehr als Gegentakt (dort heben sich die Anteile auf). Unabhängig vom Regler Brummen unter Störungen, der Einstreuung von außen.",
        );
        ui.add_enabled_ui(engine.feature(Feature::Sag), |ui| {
            let mut shared = engine.shared_supply();
            if ui.checkbox(&mut shared, "Gemeinsames Netzteil für beide Kanäle").on_hover_text("Ein lauter Kanal zieht die Betriebsspannung auch für den anderen herunter, wie bei einem Stereoverstärker mit einem Netzteil. Aus: jeder Kanal hat sein eigenes.").changed() {
                engine.set_shared_supply(shared);
            }
            hint(ui, "Vor allem bei lauten Bässen hörbar.");
        });

        ui.separator();
        player::theme::heading(ui, "5  Ausgangsübertrager");
        Self::feature_box(
            ui,
            engine,
            Feature::CoreSaturation,
            "Kernsättigung und Vormagnetisierung",
            "Bei tiefen Tönen und großer Aussteuerung sättigt der Eisenkern; beim Eintakt magnetisiert der Anodenstrom ihn vor",
            "Mehr Klirr im Bass bei hohem Endstufenpegel, beim Eintakt vor allem zweite Oberwelle.",
        );
        Self::feature_box(
            ui,
            engine,
            Feature::Resonance,
            "Höhenresonanz (Streuinduktivität, Wicklungskapazität)",
            "Eine leichte Überhöhung vor dem Höhenabfall des Übertragers; aus: glatter Abfall",
            "Sehr fein; am deutlichsten beim kleinen Übertrager.",
        );

        ui.separator();
        player::theme::heading(ui, "6  Gegenkopplung");
        Self::feature_box(
            ui,
            engine,
            Feature::Feedback,
            "Gegenkopplung (vom Ausgang zurück zur Endstufe)",
            "Ein Teil der Ausgangsspannung wird gegenphasig an den Eingang der Endstufe zurückgeführt. Aus: offene Endstufe",
            "Weniger Verzerrung, flacherer Frequenzgang, niedriger Ausgangswiderstand (der Lautsprecher klingt straffer, die Impedanzspitzen färben weniger). Der Pegel bleibt gleich.",
        );
        ui.add_enabled_ui(engine.feature(Feature::Feedback), |ui| {
            ui.label("Stärke");
            let mut db = engine.feedback_db();
            let r = wide_slider(ui, egui::Slider::new(&mut db, 0.0..=24.0).suffix(" dB").fixed_decimals(0));
            if r.on_hover_text("Stärke der Gegenkopplung. 0 dB: keine. Röhrenverstärker mit wenig (3 bis 8 dB) klingen weicher und gefärbter, mit viel (15 bis 20 dB) sauberer und kontrollierter. Bei Eintaktverstärkern über 10 dB kann der Bass überschwingen.").changed() {
                engine.set_feedback_db(Some(db));
            }
            ui.label("Presence");
            let mut presence = engine.presence();
            let r = wide_slider(ui, egui::Slider::new(&mut presence, 0.0..=1.0).custom_formatter(|v, _| if v < 0.005 { "aus".to_string() } else { format!("{:.0} %", v * 100.0) }));
            if r.on_hover_text("Schwächt die Gegenkopplung oberhalb von etwa 4 kHz ab: Die Höhen kommen kräftiger und lebendiger, mit etwas mehr Verzerrung. Bei 100 % bleibt im Hochton ein Fünftel der Gegenkopplung. Wirkt nur bei eingeschalteter Gegenkopplung.").changed() {
                engine.set_presence(presence);
            }
            ui.add_enabled_ui(!engine.feedback_is_preset(), |ui| {
                if ui.button("Wert der Endstufe").on_hover_text("Zurück auf die Gegenkopplung, mit der die gewählte Endstufe gebaut ist").clicked() {
                    engine.set_feedback_db(None);
                }
            });
        });

        ui.separator();
        player::theme::heading(ui, "7  Lautsprecher");
        hint(ui, "Die Lautsprecherkurve ist im Reiter „Klang“ über den Lautsprecher-Mix einstellbar (0 % = aus). Die Zweiwege-Box hat eine Frequenzweiche; beide Kanäle sind nie ganz gleich (Bauteilstreuung).");
        Self::feature_box(
            ui,
            engine,
            Feature::SpeakerCable,
            "Lautsprecherkabel",
            "Das Kabel liegt in Reihe zur Box: Sein Widerstand bildet mit der Impedanz der Box einen weiteren Spannungsteiler, seine Induktivität und Kapazität wirken im Hochton",
            "Bei dickem, kurzem Kabel kaum zu hören; dünn oder lang verändert es Bass und Höhen. Das Netzwerk wird gerechnet, nicht der Klang des Kupfers.",
        );
        ui.add_enabled_ui(engine.feature(Feature::SpeakerCable), |ui| {
            let list = &tube_dsp::speaker::CABLES;
            let mut sel = engine.cable();
            egui::ComboBox::from_id_salt("cable").selected_text(list[sel].0).width(ui.available_width() - 8.0).show_ui(ui, |ui| {
                for (i, (name, _)) in list.iter().enumerate() {
                    ui.selectable_value(&mut sel, i, *name);
                }
            });
            if sel != engine.cable() {
                engine.set_cable(sel);
            }
        });

        ui.separator();
        player::theme::heading(ui, "8  Störungen");
        hint(ui, "Brummen und Rauschen gibt es nur mit Röhrenklang. Ganz links = aus.");
        let mut changed = false;
        let off = player::engine::OFF_DB;
        for (label, value, tip) in [
            ("Brummen", &mut self.hum_db, "Netzbrummen (doppelte Netzfrequenz dominiert), beide Kanäle fast gleich"),
            ("Rauschen", &mut self.noise_db, "Röhrenrauschen aus weißem und rosa Anteil, je Kanal unabhängig"),
        ] {
            ui.label(label);
            let mut v = *value;
            let slider = egui::Slider::new(&mut v, off..=-40.0)
                .custom_formatter(move |x, _| if x as f32 <= off + 0.5 { "aus".to_string() } else { format!("{x:.0} dBFS") })
                .custom_parser(|t| t.trim().trim_end_matches("dBFS").trim().parse::<f64>().ok());
            if wide_slider(ui, slider).on_hover_text(tip).changed() {
                *value = v;
                changed = true;
            }
        }
        ui.horizontal(|ui| {
            ui.label("Netzfrequenz");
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

        ui.separator();
        player::theme::heading(ui, "Anzeige");
        hint(ui, "Am schmalen Griff über den Grafiken und über der Wellenform lässt sich die Höhe ziehen.");
        ui.horizontal(|ui| {
            ui.label("Messfenster");
            ui.add(egui::DragValue::new(&mut self.integration_s).range(0.1..=1.0).speed(0.01).fixed_decimals(2).suffix(" s"))
                .on_hover_text("Länge des Messfensters: Pegelmarken, Spitzenpegel und Klirranzeige werden einmal je Fenster aktualisiert und gelten für die größte Spitze darin");
        });
        if let Some(avg) = self.meter.level_db() {
            hint(ui, &format!("Spitzenpegel {avg:.1} dBFS"));
        }
    }

    fn tab_test(&mut self, ui: &mut egui::Ui) {
        let Ok(engine) = &self.engine else { return };
        player::theme::heading(ui, "Hörst du den Unterschied?");
        hint(ui, "Blindtest: Du hörst abwechselnd ohne (A) und mit (B) Röhrenmodell. X ist zufällig eines von beiden; sag, welches. Nach mehreren Durchgängen zeigt der Test, ob du besser als Raten warst.");
        ui.add_space(8.0);
        if self.abx.is_some() {
            ui.label("Der Test läuft; sein Fenster ist offen.");
            return;
        }
        if self.current.is_none() {
            ui.colored_label(ui.visuals().warn_fg_color, "Starte zuerst einen Titel, den du gut kennst.");
        }
        ui.horizontal(|ui| {
            ui.label("Durchgänge");
            ui.add(egui::DragValue::new(&mut self.abx_trials).range(4..=40)).on_hover_text("Mehr Durchgänge machen das Ergebnis aussagekräftiger: 12 von 16 reichen für p unter 5 %");
        });
        if ui.add_sized([ui.available_width() - 8.0, 32.0], egui::Button::new(egui::RichText::new("Hörvergleich starten").strong())).clicked() {
            self.abx = Some(AbxRun { session: Abx::new(self.abx_trials, abx_seed()), listen: Listen::A, restore_bypass: engine.tube_bypass() });
        }
        ui.add_space(8.0);
        hint(ui, "Tipp: Erhöhe vorher im Reiter „Klang“ die Pegel, bis du einen Unterschied zu hören glaubst, und prüfe dann, ob der Test das bestätigt.");
    }
}

impl eframe::App for App {
    fn logic(&mut self, ctx: &egui::Context, _frame: &mut eframe::Frame) {
        self.handle_events();
        self.handle_drops(ctx);
        self.handle_shortcuts(ctx);
        self.update_waveform();
        // Fenstergröße und Lage merken (nur im Normalzustand, nicht minimiert oder im Vollbild)
        let (inner, outer, minimized, full) = ctx.input(|i| {
            let v = i.viewport();
            (v.inner_rect, v.outer_rect, v.minimized.unwrap_or(false), v.fullscreen.unwrap_or(false))
        });
        if let (Some(i), Some(o), false, false) = (inner, outer, minimized, full) {
            self.window = Some(([i.width(), i.height()], [o.min.x, o.min.y]));
        }
        if let Ok(engine) = &self.engine {
            let (pos, neg) = engine.take_peaks();
            let dt = ctx.input(|i| i.stable_dt) as f64;
            self.meter.update(pos, neg, dt, self.integration_s);
        }
        // Meldungen des Decoder-Threads wecken die Oberfläche nicht von selbst; Positionsanzeige und
        // Pegelmarken brauchen etwa 30 Bilder pro Sekunde.
        // Spielt etwas, genügt mit sichtbaren Grafiken etwa 30 Bilder pro Sekunde, ohne sie 20; in der Pause oder ohne
        // Titel reichen 5 (Eingaben wecken die Oberfläche ohnehin sofort). Das spart Rechenzeit der Oberfläche.
        let playing = self.current.is_some() && self.engine.as_ref().is_ok_and(|e| !e.is_paused());
        let wait = match (playing, self.show_graphs) {
            (true, true) => 33,
            (true, false) => 50,
            (false, _) => 200,
        };
        ctx.request_repaint_after(Duration::from_millis(wait));
    }

    fn on_exit(&mut self) {
        self.save_settings();
    }

    fn ui(&mut self, ui: &mut egui::Ui, _frame: &mut eframe::Frame) {
        HELP.store(self.show_help, Ordering::Relaxed);
        // Ohne Hilfe auch keine Hinweise beim Überfahren.
        let delay = if self.show_help { 0.5 } else { 1.0e9 };
        ui.ctx().global_style_mut(|st| st.interaction.tooltip_delay = delay);
        self.top_bar(ui);
        self.transport_bar(ui);
        self.graph_panel(ui);
        self.side_panel(ui);
        self.abx_window(ui.ctx());
        self.central(ui);
        self.apply_pending();
    }
}

/// Zufallsstartwert aus der Uhr (jeder Test eine neue Reihe).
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
    let mut viewport = egui::ViewportBuilder::default().with_inner_size(size.unwrap_or([1000.0, 680.0])).with_min_inner_size([560.0, 380.0]);
    if let Some(p) = pos {
        viewport = viewport.with_position(p);
    }
    // Fenstersymbol (Linux und Windows; unter macOS kommt das Symbol aus der App-Hülle)
    if let Ok(icon) = eframe::icon_data::from_png_bytes(include_bytes!("../assets/icon-256.png")) {
        viewport = viewport.with_icon(icon);
    }
    eframe::run_native(
        "TIU Audio Player",
        eframe::NativeOptions { viewport, ..Default::default() },
        Box::new(move |cc| {
            // Helle Oberfläche im Stil der TIU-Audioprogramme, unabhängig vom Erscheinungsbild des Systems
            cc.egui_ctx.set_theme(egui::ThemePreference::Light);
            cc.egui_ctx.set_visuals_of(egui::Theme::Light, player::theme::visuals());
            let mut app = App::new(None);
            app.apply_settings(&saved);
            if let Some(path) = arg {
                app.open_path(&path);
            } else if let Some(folder) = saved.text("folder").map(PathBuf::from).filter(|f| f.is_dir()) {
                // Zuletzt geöffneten Ordner wieder laden (fehlt er, bleibt die Willkommensseite)
                app.load_folder(folder);
                app.restore_last_track(saved.text("last_track"));
            }
            Ok(Box::new(app))
        }),
    )
}

#[cfg(test)]
mod tests {
    use super::*;

    /// Die Leisten dürfen von Bild zu Bild nicht wachsen (Fehler: obere Zeile wurde nach dem Start immer höher).
    #[test]
    fn bars_keep_their_height_over_many_frames() {
        let ctx = egui::Context::default();
        let mut app = App::new(None);
        let mut tops = Vec::new();
        let mut bottoms = Vec::new();
        for frame in 0..12 {
            let mut input = egui::RawInput::default();
            input.screen_rect = Some(egui::Rect::from_min_size(egui::Pos2::ZERO, egui::vec2(1000.0, 700.0)));
            input.time = Some(frame as f64 * 0.033);
            let (mut top, mut bottom) = (0.0, 0.0);
            ctx.run_ui(input, |ui| {
                app.top_bar(ui);
                top = ui.available_rect_before_wrap().top();
                app.transport_bar(ui);
                app.graph_panel(ui);
                bottom = ui.available_rect_before_wrap().bottom();
            });
            tops.push(top);
            bottoms.push(bottom);
        }
        assert!(tops[0] > 10.0 && tops[0] < 60.0, "obere Zeile {:?}", tops);
        assert!(tops[1..].iter().all(|t| (t - tops[3]).abs() < 0.5), "obere Zeile wächst: {tops:?}");
        assert!(bottoms[1..].iter().all(|b| (b - bottoms[3]).abs() < 0.5), "untere Leisten wachsen: {bottoms:?}");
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
        let names: Vec<String> = app.presets_factory.iter().map(|p| p.name.clone()).collect();
        for name in &names {
            app.load_preset(name);
            assert!(!app.preset_changed(name), "{name} direkt nach dem Laden");
        }
        let name = names[1].clone();
        app.load_preset(&name);
        if let Ok(engine) = &app.engine {
            engine.set_tube_stage_db(engine.tube_stage_db() + 3.0);
        }
        assert!(app.preset_changed(&name));
        app.load_preset(&name);
        app.tolerance = (app.tolerance + 0.2).min(1.0);
        assert!(app.preset_changed(&name), "Streuung geändert");
    }

    /// Jedes mitgelieferte Preset lässt sich laden, und die Werte kommen genau an (inklusive Kabel, Gegenkopplung, Schalter).
    #[test]
    fn every_factory_preset_loads_and_sets_what_it_says() {
        let mut app = App::new(None);
        let Ok(_) = &app.engine else { return };
        let names: Vec<String> = app.presets_factory.iter().map(|p| p.name.clone()).collect();
        assert!(names.len() >= 9);
        for name in names {
            app.load_preset(&name);
            let text = app.presets_factory.iter().find(|p| p.name == name).unwrap().text.clone();
            let v = Values::parse(&text);
            let Ok(engine) = &app.engine else { return };
            assert!(!app.status.is_empty() && !app.status.contains("Unbekannt"), "{name}: {}", app.status);
            assert_eq!(app.preamp, v.text("preamp").unwrap(), "{name}");
            assert_eq!(app.output, v.text("output").unwrap(), "{name}");
            assert_eq!(app.speaker, v.text("speaker").unwrap(), "{name}");
            assert_eq!(app.preset_current.as_deref(), Some(name.as_str()));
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
}
