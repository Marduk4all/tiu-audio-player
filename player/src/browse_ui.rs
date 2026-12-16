//! Oberfläche für die drei Spalten und die Warteschlange. Die Warteschlange ist die Titelliste, die gespielt wird
//! (`App::tracks`); die Spalten stöbern davon unabhängig.

use std::path::{Path, PathBuf};
use std::sync::Arc;
use std::sync::atomic::{AtomicBool, AtomicUsize, Ordering};
use std::sync::mpsc::{Receiver, channel};

use eframe::egui;
use player::browse::{self, Files, MediaSource};
use player::i18n::t;
use player::index::{self, Index, Library};
use player::library::Track;
use player::{tf, waveform};

use super::App;

const SCROLL_FRAMES: u8 = 10;

/// Inhalt der drei Spalten zu einer Auswahl.
struct Loaded {
    groups: Vec<String>,
    subs: Vec<String>,
    tracks: Vec<Track>,
}

pub struct Browser {
    source: Arc<dyn MediaSource>,
    group: Option<String>,
    sub: Option<String>,
    groups: Vec<String>,
    subs: Vec<String>,
    pub list: Vec<Track>,
    /// Suchtext für Spalte 1.
    filter: String,
    /// Zuletzt gespielte Datei, nach dem Start in Spalte 3 markiert.
    mark: Option<PathBuf>,
    /// Noch so viele Bilder lang die Auswahl und `mark` ins Bild rücken, sobald alles gelesen ist: in den ersten
    /// Bildern nach dem Start stehen die Höhen der Leisten noch nicht fest.
    scroll: u8,
    job: Option<(Arc<AtomicBool>, Receiver<Loaded>)>,
}

impl Browser {
    pub fn files(root: PathBuf) -> Self {
        Self::new(Arc::new(Files { root }))
    }

    fn new(source: Arc<dyn MediaSource>) -> Self {
        let mut b = Self { source, group: None, sub: None, groups: Vec::new(), subs: Vec::new(), list: Vec::new(), filter: String::new(), mark: None, scroll: 0, job: None };
        b.reload();
        b
    }

    /// Spalten zur aktuellen Auswahl im Hintergrund neu lesen; ein laufender Auftrag wird abgebrochen.
    fn reload(&mut self) {
        if let Some((cancel, _)) = self.job.take() {
            cancel.store(true, Ordering::Relaxed);
        }
        self.list.clear();
        let cancel = Arc::new(AtomicBool::new(false));
        let (send, receive) = channel();
        let (source, group, sub, stop) = (self.source.clone(), self.group.clone(), self.sub.clone(), cancel.clone());
        std::thread::spawn(move || {
            let groups = source.groups();
            let subs = source.subgroups(group.as_deref());
            let tracks = source.tracks(group.as_deref(), sub.as_deref(), &stop);
            let _ = send.send(Loaded { groups, subs, tracks });
        });
        self.job = Some((cancel, receive));
    }

    /// Die Spalten dorthin stellen, wo die Datei steht; ohne Fund bleibt alles, wie es ist.
    fn reveal(&mut self, path: &Path) {
        if let Some((group, sub)) = self.source.locate(path) {
            (self.group, self.sub) = (group, sub);
            (self.mark, self.scroll) = (Some(path.to_path_buf()), SCROLL_FRAMES);
            self.reload();
        }
    }

    /// Ergebnis abholen; `true`, solange noch gelesen wird.
    pub fn poll(&mut self) -> bool {
        if let Some((_, receive)) = &self.job {
            match receive.try_recv() {
                Ok(l) => {
                    (self.groups, self.subs, self.list) = (l.groups, l.subs, l.tracks);
                    self.job = None;
                }
                Err(std::sync::mpsc::TryRecvError::Disconnected) => self.job = None,
                Err(std::sync::mpsc::TryRecvError::Empty) => return true,
            }
        }
        false
    }

    fn loading(&self) -> bool {
        self.job.is_some()
    }
}

/// Welche Quelle die Spalten zeigen.
#[derive(Clone, Copy, PartialEq, Eq, Default)]
pub enum SourceKind {
    #[default]
    Files,
    Library,
}

impl SourceKind {
    /// Schlüssel in den Einstellungen.
    pub fn key(self) -> &'static str {
        match self {
            SourceKind::Files => "files",
            SourceKind::Library => "library",
        }
    }

    pub fn from_key(key: &str) -> Option<Self> {
        [SourceKind::Files, SourceKind::Library].into_iter().find(|s| s.key() == key)
    }
}

/// Laufendes Einlesen der Bibliothek.
struct Scan {
    /// Die Ordner, die gerade eingelesen werden (schon vor dem Ergebnis gültig).
    roots: Vec<PathBuf>,
    cancel: Arc<AtomicBool>,
    seen: Arc<AtomicUsize>,
    result: Receiver<Option<Index>>,
}

/// Die Bibliothek mit eigenen Spalten, damit beide Quellen ihre Auswahl behalten.
#[derive(Default)]
pub struct LibraryState {
    pub index: Arc<Index>,
    browser: Option<Browser>,
    scan: Option<Scan>,
    /// Wo die Bibliothek gemerkt wird; `None` in Tests, damit nichts Fremdes überschrieben wird.
    pub file: Option<PathBuf>,
}

impl LibraryState {
    /// Gemerkte Bibliothek laden.
    pub fn load(&mut self, file: PathBuf) {
        if let Ok(text) = std::fs::read_to_string(&file) {
            self.show(Index::parse(&text));
        }
        self.file = Some(file);
    }

    fn show(&mut self, index: Index) {
        self.index = Arc::new(index);
        let source = Arc::new(Library { index: self.index.clone(), unknown: t("(unbekannt)", "(unknown)").to_string() });
        match &mut self.browser {
            Some(b) => {
                b.source = source;
                b.reload();
            }
            None => self.browser = Some(Browser::new(source)),
        }
    }

    /// Die Ordner `roots` im Hintergrund einlesen; ein laufendes Einlesen wird abgebrochen.
    pub fn rescan(&mut self, roots: Vec<PathBuf>) {
        if let Some(scan) = self.scan.take() {
            scan.cancel.store(true, Ordering::Relaxed);
        }
        let (cancel, seen) = (Arc::new(AtomicBool::new(false)), Arc::new(AtomicUsize::new(0)));
        let (send, result) = channel();
        let (old, stop, count, wanted) = (self.index.clone(), cancel.clone(), seen.clone(), roots.clone());
        std::thread::spawn(move || {
            let _ = send.send(index::scan(wanted, &old, &stop, &count));
        });
        self.scan = Some(Scan { roots, cancel, seen, result });
    }

    /// Gewählte Ordner, auch solche, die noch eingelesen werden.
    fn roots(&self) -> Vec<PathBuf> {
        self.scan.as_ref().map_or_else(|| self.index.roots.clone(), |s| s.roots.clone())
    }

    pub fn add_folder(&mut self, folder: PathBuf) {
        let mut roots = self.roots();
        // Ein Ordner innerhalb eines schon gewählten bringt nichts Neues
        if !roots.iter().any(|r| folder.starts_with(r)) {
            roots.retain(|r| !r.starts_with(&folder));
            roots.push(folder);
        }
        self.rescan(roots);
    }

    fn remove_folder(&mut self, folder: &Path) {
        let mut index = (*self.index).clone();
        index.roots.retain(|r| r != folder);
        index.entries.retain(|e| index.roots.iter().any(|r| e.track.path.starts_with(r)));
        self.save(&index);
        self.show(index);
        // Läuft noch ein Einlesen, beginnt es ohne diesen Ordner von vorn
        if self.scan.is_some() {
            let mut roots = self.roots();
            roots.retain(|r| r != folder);
            self.rescan(roots);
        }
    }

    fn save(&self, index: &Index) {
        let Some(file) = &self.file else { return };
        // Erst daneben schreiben, dann umbenennen: ein Abbruch lässt die alte Datei ganz
        let part = file.with_extension("part");
        let done = file.parent().map_or(Ok(()), std::fs::create_dir_all).and_then(|()| std::fs::write(&part, index.render())).and_then(|()| std::fs::rename(&part, file));
        if let Err(e) = done {
            eprintln!("Bibliothek konnte nicht gespeichert werden: {e}");
        }
    }

    /// Ergebnisse abholen; `true`, solange gearbeitet wird.
    pub fn poll(&mut self) -> bool {
        if let Some(scan) = &self.scan {
            match scan.result.try_recv() {
                Ok(index) => {
                    self.scan = None;
                    if let Some(index) = index {
                        self.save(&index);
                        self.show(index);
                    }
                }
                Err(std::sync::mpsc::TryRecvError::Disconnected) => self.scan = None,
                Err(std::sync::mpsc::TryRecvError::Empty) => {}
            }
        }
        let reading = self.browser.as_mut().is_some_and(Browser::poll);
        reading || self.scan.is_some()
    }
}

/// Was in Spalte 3 oder in der Warteschlange angeklickt wurde.
pub enum Action {
    PlayFrom(usize),
    PlayNext(usize),
    Append(usize),
    AppendAll,
    Remove(usize),
    Clear,
    Save,
    Open,
}

/// Kopfzeile einer Spalte, in allen drei gleich hoch (auch mit Knopf darin). Gibt die Unterkante zurück.
fn heading(ui: &mut egui::Ui, title: &str, extra: impl FnOnce(&mut egui::Ui)) -> f32 {
    let size = egui::vec2(ui.available_width(), ui.spacing().interact_size.y);
    ui.allocate_ui_with_layout(size, egui::Layout::left_to_right(egui::Align::Center), |ui| {
        ui.set_min_size(size);
        ui.strong(title);
        extra(ui);
    });
    ui.separator();
    ui.cursor().top()
}

/// Ob `name` zum (klein geschriebenen) Suchtext passt.
fn matches(name: &str, needle: &str) -> bool {
    needle.is_empty() || name.to_lowercase().contains(needle)
}

/// Suchfeld in einer Kopfzeile, mit Knopf zum Leeren; so flach, dass die Zeile nicht höher wird.
fn search_field(ui: &mut egui::Ui, text: &mut String) {
    let clear = if text.is_empty() { 0.0 } else { 24.0 };
    let width = (ui.available_width() - clear).max(20.0);
    ui.add(egui::TextEdit::singleline(text).hint_text(t("Suchen …", "Search …")).desired_width(width).margin(egui::Margin::symmetric(4, 0)).min_size(egui::vec2(20.0, 0.0)));
    if !text.is_empty() && ui.small_button("×").on_hover_text(t("Suche leeren", "Clear search")).clicked() {
        text.clear();
    }
}

/// Eine Spalte mit „Alle“ vorn; gibt die neue Auswahl zurück, wenn geklickt wurde.
fn column(ui: &mut egui::Ui, id: &str, title: &str, names: &[String], chosen: &Option<String>, filter: Option<&mut String>, scroll: bool) -> Option<Option<String>> {
    let mut picked = None;
    let needle = filter.as_ref().map(|f| f.to_lowercase()).unwrap_or_default();
    heading(ui, title, |ui| {
        if let Some(filter) = filter {
            search_field(ui, filter);
        }
    });
    egui::ScrollArea::vertical().id_salt(id).auto_shrink(false).show(ui, |ui| {
        if ui.add(egui::Button::selectable(chosen.is_none(), t("Alle", "All")).truncate()).clicked() {
            picked = Some(None);
        }
        for name in names.iter().filter(|n| matches(n, &needle)) {
            let on = chosen.as_deref() == Some(name.as_str());
            let row = ui.add(egui::Button::selectable(on, name).truncate());
            if on && scroll {
                row.scroll_to_me(Some(egui::Align::Center));
            }
            if row.clicked() {
                picked = Some(Some(name.clone()));
            }
        }
    });
    picked
}

impl App {
    /// Spalten der gewählten Quelle.
    fn shown(&self) -> Option<&Browser> {
        match self.source {
            SourceKind::Files => self.browser.as_ref(),
            SourceKind::Library => self.library.browser.as_ref(),
        }
    }

    pub(super) fn shown_tracks(&self) -> Vec<Track> {
        self.shown().map(|b| b.list.clone()).unwrap_or_default()
    }

    /// Öffnen von Datei, Ordner oder Playlist.
    pub(super) fn open_menu(&mut self, ui: &mut egui::Ui) {
            // Ein Knopf für alle Systeme: Windows und Linux haben keinen Dialog, der Dateien und Ordner zugleich wählt
            ui.menu_button(t("Öffnen …", "Open …"), |ui| {
                if ui.button(t("Datei …", "File …")).on_hover_text(t("Nur diese Datei abspielen", "Play just this file")).clicked() {
                    ui.close();
                    if let Some(file) = rfd::FileDialog::new().add_filter("Audio", player::library::EXTENSIONS).pick_file() {
                        self.open_path(&file);
                    }
                }
                if ui.button(t("Ordner …", "Folder …")).on_hover_text(t("In die drei Spalten laden", "Load into the three columns")).clicked() {
                    ui.close();
                    if let Some(folder) = rfd::FileDialog::new().pick_folder() {
                        self.load_folder(folder);
                    }
                }
                if ui.button("Playlist …").on_hover_text(t("Eine M3U-Playlist in die Warteschlange laden", "Load an M3U playlist into the queue")).clicked() {
                    ui.close();
                    self.run_action(Action::Open);
                }
            })
            .response
            .on_hover_text(t("Oder einfach ins Fenster ziehen", "Or just drop it onto the window"));
    }

    /// Umschalter zwischen den Quellen, bei der Bibliothek mit ihrer Verwaltung.
    fn source_bar(&mut self, ui: &mut egui::Ui) {
        ui.horizontal(|ui| {
            ui.selectable_value(&mut self.source, SourceKind::Files, t("Dateien", "Files"));
            ui.selectable_value(&mut self.source, SourceKind::Library, t("Bibliothek", "Library"));
            ui.separator();
            if self.source == SourceKind::Files {
                self.open_menu(ui);
                return;
            }
            if ui.button(t("Ordner hinzufügen …", "Add folder …")).on_hover_text(t("Alle Titel darunter nach ihren Tags in die Bibliothek aufnehmen", "Add all tracks below it to the library, sorted by their tags")).clicked() {
                if let Some(folder) = rfd::FileDialog::new().pick_folder() {
                    self.library.add_folder(folder);
                }
            }
            let roots = self.library.roots();
            ui.add_enabled_ui(!roots.is_empty(), |ui| {
                if ui.button(t("Neu einlesen", "Rescan")).clicked() {
                    self.library.rescan(roots.clone());
                }
                ui.menu_button(t("Entfernen", "Remove"), |ui| {
                    for root in &roots {
                        if ui.button(root.display().to_string()).on_hover_text(t("Aus der Bibliothek nehmen; die Dateien bleiben", "Remove from the library; the files stay")).clicked() {
                            ui.close();
                            self.library.remove_folder(root);
                        }
                    }
                });
            });
            match &self.library.scan {
                Some(scan) => {
                    ui.spinner();
                    ui.weak(tf!("{} Dateien gelesen", "{} files read", scan.seen.load(Ordering::Relaxed)));
                }
                None => {
                    ui.weak(tf!("{} Titel", "{} tracks", self.library.index.entries.len()));
                }
            }
        });
        ui.separator();
    }

    /// Die drei Spalten der gewählten Quelle, von grob nach fein.
    pub(super) fn browser_columns(&mut self, ui: &mut egui::Ui) -> Option<Action> {
        self.source_bar(ui);
        let (first, second) = match self.source {
            SourceKind::Files => (t("Ordner", "Folder"), t("Unterordner", "Subfolder")),
            SourceKind::Library => (t("Künstler", "Artist"), "Album"),
        };
        let search = self.source == SourceKind::Library;
        let shown = match self.source {
            SourceKind::Files => self.browser.as_mut(),
            SourceKind::Library => self.library.browser.as_mut(),
        };
        let Some(browser) = shown else {
            ui.label(match self.source {
                SourceKind::Files => t("Über „Öffnen … → Ordner“ einen Ordner wählen.", "Choose a folder via “Open … → Folder”."),
                SourceKind::Library => t("Die Bibliothek ist leer. „Ordner hinzufügen“ liest die Tags aller Titel darunter.", "The library is empty. “Add folder” reads the tags of all tracks below it."),
            });
            return None;
        };
        let scroll = browser.scroll > 0 && !browser.loading();
        // Markiert: der laufende Titel, nach dem Start der zuletzt gespielte
        let marked = self.current.and_then(|i| self.tracks.get(i)).map(|t| t.path.as_path()).or(browser.mark.as_deref());
        let at = marked.and_then(|p| browser.list.iter().position(|t| t.path == p));
        let marked = marked.map(Path::to_path_buf);
        let mut action = None;
        ui.columns(3, |cols| {
            if let Some(g) = column(&mut cols[0], "col_group", first, &browser.groups, &browser.group, search.then_some(&mut browser.filter), scroll) {
                (browser.group, browser.sub) = (g, None);
                browser.subs.clear();
                browser.reload();
            }
            if let Some(s) = column(&mut cols[1], "col_sub", second, &browser.subs, &browser.sub, None, scroll) {
                browser.sub = s;
                browser.reload();
            }
            let ui = &mut cols[2];
            heading(ui, t("Titel", "Tracks"), |ui| {
                if browser.loading() {
                    ui.spinner();
                } else if ui.small_button(t("Alle anhängen", "Append all")).on_hover_text(t("Alle angezeigten Titel an die Warteschlange hängen", "Append all shown tracks to the queue")).clicked() {
                    action = Some(Action::AppendAll);
                }
            });
            let height = ui.spacing().interact_size.y;
            let mut area = egui::ScrollArea::vertical().id_salt("col_tracks").auto_shrink(false);
            if let Some(i) = at.filter(|_| scroll) {
                // Nur sichtbare Zeilen werden gezeichnet, deshalb die Stelle ausrechnen (zwei Zeilen Vorlauf)
                area = area.vertical_scroll_offset(i.saturating_sub(2) as f32 * (height + ui.spacing().item_spacing.y));
            }
            area.show_rows(ui, height, browser.list.len(), |ui, rows| {
                for i in rows {
                    let track = &browser.list[i];
                    let time = track.duration_s.map(waveform::format_time).unwrap_or_default();
                    let text = match &track.artist {
                        Some(a) => format!("{} – {a}", track.display_title()),
                        None => track.display_title().to_string(),
                    };
                    let row = ui.add(egui::Button::selectable(marked.as_deref() == Some(track.path.as_path()), text).right_text(time).truncate());
                    if row.double_clicked() {
                        action = Some(Action::PlayFrom(i));
                    }
                    row.context_menu(|ui| {
                        if ui.button(t("Abspielen", "Play")).clicked() {
                            action = Some(Action::PlayFrom(i));
                        }
                        if ui.button(t("Als Nächstes spielen", "Play next")).clicked() {
                            action = Some(Action::PlayNext(i));
                        }
                        if ui.button(t("An die Warteschlange", "Add to queue")).clicked() {
                            action = Some(Action::Append(i));
                        }
                    });
                }
            });
        });
        if scroll {
            browser.scroll -= 1;
            ui.ctx().request_repaint();
        }
        action
    }

    pub(super) fn column_mark(&self) -> Option<&Path> {
        self.shown().and_then(|b| b.mark.as_deref())
    }

    /// Nach dem Start: die Spalten der gewählten Quelle zeigen, wo der zuletzt gespielte Titel steht.
    pub(super) fn reveal_in_columns(&mut self, path: &Path) {
        let browser = match self.source {
            SourceKind::Files => self.browser.as_mut(),
            SourceKind::Library => self.library.browser.as_mut(),
        };
        if let Some(browser) = browser {
            browser.reveal(path);
        }
    }

    pub(super) fn run_action(&mut self, action: Action) {
        let listed = |i: usize| self.shown().and_then(|b| b.list.get(i).cloned());
        match action {
            Action::PlayFrom(i) => {
                let list = self.shown_tracks();
                if i < list.len() {
                    self.replace_queue(list);
                    self.start_track(i);
                }
            }
            Action::PlayNext(i) => {
                if let Some(track) = listed(i) {
                    let at = self.current.map_or(0, |c| c + 1).min(self.tracks.len());
                    self.insert_track(at, track);
                }
            }
            Action::Append(i) => {
                if let Some(track) = listed(i) {
                    self.insert_track(self.tracks.len(), track);
                }
            }
            Action::AppendAll => {
                let list = self.shown_tracks();
                self.tracks.extend(list);
                self.status.clear();
            }
            Action::Remove(i) => self.remove_track(i),
            Action::Clear => {
                if let Ok(engine) = &self.engine {
                    engine.stop();
                }
                self.replace_queue(Vec::new());
            }
            Action::Save => {
                if let Some(path) = rfd::FileDialog::new().add_filter("M3U", &["m3u8", "m3u"]).set_file_name("playlist.m3u8").save_file() {
                    self.status = match std::fs::write(&path, browse::render_m3u(&self.tracks)) {
                        Ok(()) => String::new(),
                        Err(e) => tf!("Playlist nicht gespeichert: {e}", "Playlist not saved: {e}"),
                    };
                }
            }
            Action::Open => {
                if let Some(path) = rfd::FileDialog::new().add_filter("M3U", &["m3u8", "m3u"]).pick_file() {
                    self.open_playlist(&path);
                }
            }
        }
    }

    /// Neue Warteschlange; Merker zu den alten Stellen verfallen.
    fn replace_queue(&mut self, tracks: Vec<Track>) {
        self.tracks = tracks;
        (self.current, self.last_track, self.wave_for) = (None, None, None);
        self.failed.clear();
        self.status.clear();
    }

    fn insert_track(&mut self, at: usize, track: Track) {
        self.tracks.insert(at, track);
        let moved = |i: usize| browse::after_insert(i, at);
        self.current = self.current.map(moved);
        self.last_track = self.last_track.map(moved);
        self.wave_for = self.wave_for.map(moved);
        self.failed = self.failed.iter().map(|&i| moved(i)).collect();
        self.status.clear();
    }

    pub(super) fn remove_track(&mut self, at: usize) {
        if at >= self.tracks.len() {
            return;
        }
        if self.current == Some(at) {
            if let Ok(engine) = &self.engine {
                engine.stop();
            }
        }
        self.tracks.remove(at);
        let moved = |i: usize| browse::after_remove(i, at);
        self.current = self.current.and_then(moved);
        self.last_track = self.last_track.and_then(moved);
        self.wave_for = self.wave_for.and_then(moved);
        self.failed = self.failed.iter().filter_map(|&i| moved(i)).collect();
    }

    /// Nur diese Datei spielen: Sie ersetzt die Warteschlange, die Spalten bleiben.
    pub(super) fn open_file(&mut self, path: &Path) {
        if let Ok(engine) = &self.engine {
            engine.stop();
        }
        self.replace_queue(vec![player::library::read_track(path)]);
        self.start_track(0);
    }

    /// Playlist als Warteschlange laden und vorn beginnen.
    pub(super) fn open_playlist(&mut self, path: &Path) {
        match browse::load_m3u(path) {
            Ok(tracks) if !tracks.is_empty() => {
                if let Ok(engine) = &self.engine {
                    engine.stop();
                }
                self.replace_queue(tracks);
                self.start_track(0);
            }
            Ok(_) => self.status = t("Die Playlist enthält keine abspielbare Datei", "The playlist contains no playable file").into(),
            Err(e) => self.status = tf!("Playlist nicht lesbar: {e}", "Playlist cannot be read: {e}"),
        }
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    fn track(name: &str) -> Track {
        Track { path: PathBuf::from(name), file_name: name.into(), title: None, artist: None, album: None, disc: None, track: None, duration_s: None }
    }

    #[test]
    fn queue_edits_keep_the_current_track() {
        let mut app = App::new(None);
        app.tracks = vec![track("a"), track("b"), track("c")];
        (app.current, app.last_track) = (Some(1), Some(1));
        app.failed.insert(2);
        app.insert_track(0, track("x"));
        assert_eq!((app.current, app.failed.contains(&3)), (Some(2), true));
        app.remove_track(0);
        app.remove_track(0);
        assert_eq!((app.current, app.tracks[0].file_name.as_str()), (Some(0), "b"));
        app.remove_track(0);
        assert_eq!((app.current, app.last_track, app.tracks.len()), (None, None, 1));
    }

    /// Spalten und Warteschlange laufen über mehrere Bilder ohne Absturz, in kleinen und großen Fenstern.
    #[test]
    fn columns_and_queue_draw_with_real_files() {
        let root = std::env::temp_dir().join(format!("tiu-ui-{}", std::process::id()));
        std::fs::create_dir_all(root.join("Jazz/Miles")).unwrap();
        std::fs::write(root.join("Jazz/Miles/a.mp3"), b"").unwrap();
        let mut app = App::new(None);
        app.load_folder(root.clone());
        let ctx = egui::Context::default();
        for frame in 0..200 {
            let size = if frame % 2 == 0 { egui::vec2(560.0, 300.0) } else { egui::vec2(1400.0, 800.0) };
            let mut input = egui::RawInput::default();
            input.screen_rect = Some(egui::Rect::from_min_size(egui::Pos2::ZERO, size));
            ctx.run_ui(input, |ui| app.central(ui));
            if frame > 5 && !app.browser.as_ref().unwrap().loading() {
                break;
            }
            std::thread::sleep(std::time::Duration::from_millis(5));
        }
        let browser = app.browser.as_ref().unwrap();
        assert_eq!((browser.groups.as_slice(), browser.list.len()), (&["Jazz".to_string()][..], 1));
        // Ohne Warteschlange spielt „Play“ die angezeigten Titel
        assert!(app.tracks.is_empty());
        if app.engine.is_ok() {
            app.play_pause();
            assert_eq!(app.tracks.len(), 1);
        }
        std::fs::remove_dir_all(&root).unwrap();
    }

    /// Die Kopfzeilen der Spalten enden auf einer Höhe, ob mit oder ohne Knopf.
    #[test]
    fn column_headings_are_equally_high() {
        let ctx = egui::Context::default();
        let mut bottoms = Vec::new();
        ctx.run_ui(egui::RawInput::default(), |ui| {
            ui.columns(3, |c| {
                bottoms.push(heading(&mut c[0], "Künstler", |ui| search_field(ui, &mut "abc".to_string())));
                bottoms.push(heading(&mut c[1], "Unterordner", |ui| { ui.spinner(); }));
                bottoms.push(heading(&mut c[2], "Titel", |ui| { let _ = ui.small_button("Alle anhängen"); }));
            });
        });
        assert!(bottoms.len() >= 3 && bottoms.iter().all(|b| (b - bottoms[0]).abs() < 0.1), "{bottoms:?}");
    }

    #[test]
    fn a_library_folder_fills_the_artist_columns() {
        let root = std::env::temp_dir().join(format!("tiu-lib-ui-{}", std::process::id()));
        std::fs::create_dir_all(root.join("a")).unwrap();
        std::fs::write(root.join("a/x.mp3"), b"").unwrap();
        let mut app = App::new(None);
        app.source = SourceKind::Library;
        app.library.add_folder(root.clone());
        app.library.add_folder(root.join("a"));
        let ctx = egui::Context::default();
        for _ in 0..400 {
            ctx.run_ui(egui::RawInput::default(), |ui| app.central(ui));
            if !app.library.poll() {
                break;
            }
            std::thread::sleep(std::time::Duration::from_millis(5));
        }
        assert_eq!((app.library.index.roots.len(), app.library.index.entries.len(), app.shown_tracks().len()), (1, 1, 1));
        app.library.remove_folder(&root);
        assert!(app.library.index.entries.is_empty());
        std::fs::remove_dir_all(&root).unwrap();
    }

    #[test]
    fn the_search_ignores_case() {
        assert!(matches("Miles Davis", "davis") && matches("Ärzte", "ärz") && matches("x", "") && !matches("Miles", "trane"));
    }

    #[test]
    fn the_columns_open_where_the_last_track_is() {
        let root = std::env::temp_dir().join(format!("tiu-reveal-{}", std::process::id()));
        std::fs::create_dir_all(root.join("Jazz/Miles")).unwrap();
        std::fs::write(root.join("Jazz/Miles/a.mp3"), b"").unwrap();
        let mut app = App::new(None);
        app.load_folder(root.clone());
        app.reveal_in_columns(&root.join("Jazz/Miles/a.mp3"));
        let ctx = egui::Context::default();
        for _ in 0..200 {
            ctx.run_ui(egui::RawInput::default(), |ui| app.central(ui));
            let b = app.browser.as_mut().unwrap();
            if !b.poll() && b.scroll == 0 {
                break;
            }
            std::thread::sleep(std::time::Duration::from_millis(5));
        }
        let b = app.browser.as_ref().unwrap();
        assert_eq!((b.group.as_deref(), b.sub.as_deref(), b.list.len(), b.scroll), (Some("Jazz"), Some("Miles"), 1, 0));
        std::fs::remove_dir_all(&root).unwrap();
    }
}
