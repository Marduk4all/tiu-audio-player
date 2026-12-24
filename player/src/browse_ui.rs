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
use player::subsonic::{Cache, Client, Login, Subsonic};
use player::library::Track;
use player::{tf, waveform};

use super::App;

const SCROLL_FRAMES: u8 = 10;

/// Inhalt der drei Spalten zu einer Auswahl.
struct Loaded {
    genres: Vec<String>,
    groups: Vec<String>,
    subs: Vec<String>,
    deeps: Vec<String>,
    tracks: Vec<Track>,
}

pub struct Browser {
    source: Arc<dyn MediaSource>,
    /// Gewähltes Genre; nur mit `with_genre` (vierte Spalte vorn) von Bedeutung.
    genre: Option<String>,
    genres: Vec<String>,
    with_genre: bool,
    group: Option<String>,
    sub: Option<String>,
    groups: Vec<String>,
    subs: Vec<String>,
    /// Dritte Ebene bei Dateien: Unterordner des gewählten Unterordners.
    deeps: Vec<String>,
    /// Ordner, den die Dateien-Spalten zeigen (nur bei Dateien).
    root: Option<PathBuf>,
    pub list: Vec<Track>,
    /// Suchtext für Spalte 1.
    filter: String,
    /// Suchtext für Spalte 2 (Album).
    filter_sub: String,
    /// Suchtext für die Titelliste.
    filter_tracks: String,
    /// Zuletzt gespielte Datei, nach dem Start in Spalte 3 markiert.
    mark: Option<PathBuf>,
    /// Noch so viele Bilder lang die Auswahl und `mark` ins Bild rücken, sobald alles gelesen ist: in den ersten
    /// Bildern nach dem Start stehen die Höhen der Leisten noch nicht fest.
    scroll: u8,
    job: Option<(Arc<AtomicBool>, Receiver<Loaded>)>,
}

impl Browser {
    pub fn files(root: PathBuf) -> Self {
        let mut b = Self::new(Arc::new(Files { root: root.clone() }));
        b.root = Some(root);
        b
    }

    /// Ob es oberhalb des gezeigten Ordners weitergeht.
    fn can_back(&self) -> bool {
        self.root.as_ref().is_some_and(|r| r.parent().is_some() && r.file_name().is_some())
    }

    /// Eine Ordnerebene tiefer: der Ordner der dritten Spalte wird zum Unterordner, die Spalten rücken nach links.
    fn descend(&mut self, name: String) {
        let (Some(root), Some(group)) = (self.root.clone(), self.group.clone()) else { return };
        let root = root.join(group);
        self.source = Arc::new(Files { root: root.clone() });
        (self.root, self.group, self.sub) = (Some(root), self.sub.take(), Some(name));
        self.mark_keep_and_reload();
    }

    /// Eine Ordnerebene zurück: die Spalten rücken nach rechts, der bisherige Ordner steht in der ersten Spalte gewählt.
    fn back(&mut self) {
        if !self.can_back() {
            return;
        }
        let Some(root) = self.root.clone() else { return };
        let (Some(parent), Some(name)) = (root.parent(), root.file_name()) else { return };
        self.source = Arc::new(Files { root: parent.to_path_buf() });
        (self.sub, self.group) = (self.group.take(), Some(name.to_string_lossy().into_owned()));
        self.root = Some(parent.to_path_buf());
        self.mark_keep_and_reload();
    }

    /// Vierte Spalte „Genre“ vorn ein- oder ausschalten. Künstler und Album bleiben gewählt (auch die, die beim Start
    /// gemerkt wurden), das Genre steht auf „Alle“.
    fn set_genre_mode(&mut self, on: bool) {
        self.with_genre = on;
        self.genre = None;
        self.genres.clear();
        self.reload();
    }

    fn mark_keep_and_reload(&mut self) {
        self.filter.clear();
        self.filter_sub.clear();
        self.filter_tracks.clear();
        self.scroll = SCROLL_FRAMES;
        self.reload();
    }

    fn new(source: Arc<dyn MediaSource>) -> Self {
        let mut b = Self { source, genre: None, genres: Vec::new(), with_genre: false, group: None, sub: None, groups: Vec::new(), subs: Vec::new(), deeps: Vec::new(), root: None, list: Vec::new(), filter: String::new(), filter_sub: String::new(), filter_tracks: String::new(), mark: None, scroll: 0, job: None };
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
        let genre_mode = self.with_genre;
        let genre = self.genre.clone();
        std::thread::spawn(move || {
            let (genres, groups, subs, tracks);
            if genre_mode {
                genres = source.genres();
                groups = source.groups_in(genre.as_deref());
                subs = source.subgroups_in(genre.as_deref(), group.as_deref());
                tracks = source.tracks_in(genre.as_deref(), group.as_deref(), sub.as_deref(), &stop);
            } else {
                genres = Vec::new();
                groups = source.groups();
                subs = source.subgroups(group.as_deref());
                tracks = source.tracks(group.as_deref(), sub.as_deref(), &stop);
            }
            let deeps = source.deeper(group.as_deref(), sub.as_deref());
            let _ = send.send(Loaded { genres, groups, subs, deeps, tracks });
        });
        self.job = Some((cancel, receive));
    }

    /// Die Spalten dorthin stellen, wo die Datei steht; ohne Fund bleibt alles, wie es ist.
    fn reveal(&mut self, path: &Path) {
        if let Some((group, sub)) = self.source.locate(path) {
            (self.genre, self.group, self.sub) = (None, group, sub);
            (self.mark, self.scroll) = (Some(path.to_path_buf()), SCROLL_FRAMES);
            self.reload();
        }
    }

    /// Ergebnis abholen; `true`, solange noch gelesen wird.
    pub fn poll(&mut self) -> bool {
        if let Some((_, receive)) = &self.job {
            match receive.try_recv() {
                Ok(l) => {
                    (self.genres, self.groups, self.subs, self.deeps, self.list) = (l.genres, l.groups, l.subs, l.deeps, l.tracks);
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
    Server,
    Cd,
}

impl SourceKind {
    /// Schlüssel in den Einstellungen.
    pub fn key(self) -> &'static str {
        match self {
            SourceKind::Files => "files",
            SourceKind::Library => "library",
            SourceKind::Server => "server",
            SourceKind::Cd => "cd",
        }
    }

    pub fn from_key(key: &str) -> Option<Self> {
        [SourceKind::Files, SourceKind::Library, SourceKind::Server, SourceKind::Cd].into_iter().find(|s| s.key() == key)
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

/// Ein Titel vom Server wird geladen; sobald er da ist, startet er (`gapless`: an den laufenden anhängen).
pub struct Waiting {
    pub id: String,
    pub generation: u64,
    pub gapless: bool,
}

/// Der Subsonic-Server: Zugangsdaten, Spalten, Formular und laufende Ladevorgänge.
#[derive(Default)]
pub struct ServerState {
    pub login: Option<Login>,
    pub client: Option<Arc<Client>>,
    browser: Option<Browser>,
    pub cache: Option<Cache>,
    /// Adresse, Benutzer und Passwort im Formular. Das Passwort bleibt nur hier, bis es zum Token wurde.
    form: (String, String, String),
    error: Option<String>,
    connecting: Option<Receiver<Result<Login, String>>>,
    /// Laufende Ladevorgänge: Kennung des Titels und Empfänger.
    pub downloads: Vec<(String, Receiver<Result<PathBuf, String>>)>,
    pub waiting: Option<Waiting>,
    /// CD-Titel, die schon abspielbar sind, obwohl sie noch ausgelesen werden: Kennung und Empfänger des Pfads.
    pub early: Vec<(String, Receiver<PathBuf>)>,
    /// Wo der zuletzt aus den Spalten gespielte Titel steht: Künstler und Album (beim Server lassen sie sich nicht
    /// aus dem Titel ableiten wie bei Dateien und Bibliothek).
    pub played: Option<(Option<String>, Option<String>)>,
}

impl ServerState {
    /// Mit gemerkten oder neu geprüften Zugangsdaten verbinden; die Spalten laden im Hintergrund.
    pub fn use_login(&mut self, login: Login, cache_dir: Option<PathBuf>) {
        let client = Arc::new(Client::new(login.clone()));
        self.cache = cache_dir.map(|d| Cache::new(d, &login));
        self.browser = Some(Browser::new(Arc::new(Subsonic::new(client.clone()))));
        (self.client, self.login, self.error) = (Some(client), Some(login), None);
        self.downloads.clear();
        self.waiting = None;
    }

    /// Stellt die Spalten auf Künstler und Album und markiert den Titel (nach dem Start).
    pub fn restore_selection(&mut self, group: Option<String>, sub: Option<String>, track: PathBuf) {
        if let Some(browser) = self.browser.as_mut() {
            (browser.group, browser.sub) = (group.clone(), sub.clone());
            (browser.mark, browser.scroll) = (Some(track), SCROLL_FRAMES);
            browser.reload();
            self.played = Some((group, sub));
        }
    }

    fn sign_out(&mut self) {
        let cache = self.cache.take();
        *self = Self::default();
        if let Some(cache) = cache {
            cache.clean(0);
        }
    }

    /// Prüft die Eingaben im Formular im Hintergrund.
    fn connect(&mut self) {
        let (url, user, password) = self.form.clone();
        let (send, receive) = channel();
        std::thread::spawn(move || {
            let result = Login::candidates(&url, &user, &password).and_then(|candidates| {
                let mut failures = Vec::new();
                for login in candidates {
                    match Client::new(login.clone()).ping() {
                        Ok(()) => return Ok(login),
                        Err(e) => failures.push((login.url, e)),
                    }
                }
                // Eine Adresse: ihr Fehler; zwei (http und https): beide, damit man sieht, was jeweils fehlte
                Err(match failures.as_slice() {
                    [(_, e)] => e.clone(),
                    _ => failures.iter().map(|(url, e)| format!("{url}: {e}")).collect::<Vec<_>>().join("\n"),
                })
            });
            let _ = send.send(result);
        });
        (self.connecting, self.error) = (Some(receive), None);
    }

    /// Ergebnisse abholen; `true`, solange gearbeitet wird.
    pub fn poll(&mut self, cache_dir: Option<PathBuf>) -> bool {
        if let Some(receive) = &self.connecting {
            match receive.try_recv() {
                Ok(Ok(login)) => {
                    self.connecting = None;
                    self.form.2.clear();
                    self.use_login(login, cache_dir);
                }
                Ok(Err(e)) => {
                    self.connecting = None;
                    self.error = Some(e);
                }
                Err(std::sync::mpsc::TryRecvError::Disconnected) => self.connecting = None,
                Err(std::sync::mpsc::TryRecvError::Empty) => {}
            }
        }
        let reading = self.browser.as_mut().is_some_and(Browser::poll);
        reading || self.connecting.is_some() || !self.downloads.is_empty()
    }
}

/// Die eingelegten CDs: werden beim ersten Öffnen und auf Knopfdruck gesucht (Laufwerk und Netz im Hintergrund).
#[derive(Default)]
pub struct CdState {
    browser: Option<Browser>,
    scan: Option<Receiver<Vec<player::cd::Disc>>>,
    searched: bool,
    eject: Option<Receiver<Result<(), String>>>,
}

/// Wie ein Titel geholt wird, wenn er nicht direkt spielbar ist: vom Server oder von der CD (auch wenn er als Datei
/// auf dem CD-Volume ankam).
fn remote_of(track: &Track) -> Option<player::library::Remote> {
    track.remote.clone().or_else(|| player::cd::remote_for_file(&track.path))
}

/// Zwischenordner für ausgelesene CD-Titel, getrennt vom Server, damit sich beide nicht gegenseitig aufräumen.
fn cd_cache() -> Option<Cache> {
    super::cache_dir().map(|d| Cache::plain(d.join("cd"), "cd"))
}

impl CdState {
    /// CD auswerfen (im Hintergrund, das dauert einen Moment); danach ist die Suche leer.
    fn eject(&mut self) {
        let (send, receive) = channel();
        std::thread::spawn(move || {
            let _ = send.send(player::cd::eject_all());
        });
        self.eject = Some(receive);
    }

    /// Meldung nach dem Auswerfen, sobald es fertig ist.
    fn poll_eject(&mut self) -> Option<String> {
        let result = self.eject.as_ref()?.try_recv().ok()?;
        self.eject = None;
        self.browser = None;
        Some(match result {
            Ok(()) => t("CD ausgeworfen", "CD ejected").to_string(),
            Err(e) => format!("{}: {e}", t("Auswerfen fehlgeschlagen", "Eject failed")),
        })
    }

    fn search(&mut self) {
        if !self.searched {
            // Reste eines früheren Starts (halb gelesene Titel) wegräumen
            if let Some(cache) = cd_cache() {
                cache.clean(0);
            }
        }
        let (send, receive) = channel();
        std::thread::spawn(move || {
            let _ = send.send(player::cd::find_discs());
        });
        (self.scan, self.searched) = (Some(receive), true);
    }

    /// Ergebnis der Suche abholen; `true`, solange gesucht wird.
    pub fn poll(&mut self) -> bool {
        if let Some(receive) = &self.scan {
            match receive.try_recv() {
                Ok(discs) => {
                    self.scan = None;
                    let have = !discs.is_empty();
                    self.browser = have.then(|| Browser::new(Arc::new(player::cd::CdSource { discs })));
                }
                Err(std::sync::mpsc::TryRecvError::Disconnected) => self.scan = None,
                Err(std::sync::mpsc::TryRecvError::Empty) => {}
            }
        }
        let reading = self.browser.as_mut().is_some_and(Browser::poll);
        reading || self.scan.is_some()
    }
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
    /// Titel der Warteschlange verschieben: von Stelle, auf Stelle (Stelle nach dem Verschieben).
    Move(usize, usize),
    Clear,
    Save,
    Open,
}

/// Kopfzeile einer Spalte, in allen drei gleich hoch (auch mit Knopf darin). Gibt die Unterkante zurück.
fn heading(ui: &mut egui::Ui, title: &str, extra: impl FnOnce(&mut egui::Ui)) -> f32 {
    let size = egui::vec2(ui.available_width(), ui.spacing().interact_size.y);
    ui.allocate_ui_with_layout(size, egui::Layout::left_to_right(egui::Align::Center), |ui| {
        ui.set_min_size(size);
        player::theme::bold(ui, title);
        extra(ui);
    });
    ui.separator();
    ui.cursor().top()
}

/// Ob `name` zum (klein geschriebenen) Suchtext passt.
fn matches(name: &str, needle: &str) -> bool {
    needle.is_empty() || name.to_lowercase().contains(needle)
}

/// Ob ein Titel zum (klein geschriebenen) Suchtext passt: Titel oder Künstler.
fn track_matches(track: &Track, needle: &str) -> bool {
    needle.is_empty() || track.display_title().to_lowercase().contains(needle) || track.artist.as_deref().is_some_and(|a| a.to_lowercase().contains(needle))
}

/// Suchfeld in einer Kopfzeile, mit Knopf zum Leeren; so flach, dass die Zeile nicht höher wird.
fn search_field(ui: &mut egui::Ui, text: &mut String) {
    let clear = if text.is_empty() { 0.0 } else { 24.0 };
    // Nur halb so breit wie die Spalte, damit daneben Platz bleibt.
    let width = ((ui.available_width() - 24.0) * 0.5 - clear).max(20.0);
    ui.add(egui::TextEdit::singleline(text).hint_text(t("Suchen …", "Search …")).desired_width(width).margin(egui::Margin::symmetric(4, 0)).min_size(egui::vec2(20.0, 0.0)));
    if !text.is_empty() && ui.small_button("×").on_hover_text(t("Suche leeren", "Clear search")).clicked() {
        text.clear();
    }
}

/// Eine Spalte mit „Alle“ vorn; gibt die neue Auswahl zurück, wenn geklickt wurde.
/// Die Titelliste einer Quelle: Kopf mit „Alle anhängen“, darunter die Zeilen.
fn track_list(ui: &mut egui::Ui, browser: &Browser, filter: Option<&mut String>, marked: Option<&Path>, at: Option<usize>, scroll: bool, action: &mut Option<Action>) {
    let needle = filter.as_ref().map(|f| f.to_lowercase()).unwrap_or_default();
    heading(ui, t("Titel", "Tracks"), |ui| {
        if let Some(filter) = filter {
            search_field(ui, filter);
        }
        // Spinner und Knopf rechtsbündig
        ui.with_layout(egui::Layout::right_to_left(egui::Align::Center), |ui| {
            if browser.loading() {
                ui.spinner();
            } else if ui.small_button(t("Alle anhängen", "Append all")).on_hover_text(t("Alle angezeigten Titel an die Warteschlange hängen", "Append all shown tracks to the queue")).clicked() {
                *action = Some(Action::AppendAll);
            }
        });
    });
    let height = ui.spacing().interact_size.y;
    // Zeilen, die zur Suche passen; die Aktionen bekommen weiter die Stelle in der ganzen Liste.
    let visible: Vec<usize> = (0..browser.list.len()).filter(|&i| track_matches(&browser.list[i], &needle)).collect();
    let at = at.and_then(|a| visible.iter().position(|&v| v == a));
    let mut area = egui::ScrollArea::vertical().id_salt("col_tracks").auto_shrink(false);
    if let Some(i) = at.filter(|_| scroll) {
        // Nur sichtbare Zeilen werden gezeichnet, deshalb die Stelle ausrechnen (zwei Zeilen Vorlauf)
        area = area.vertical_scroll_offset(i.saturating_sub(2) as f32 * (height + ui.spacing().item_spacing.y));
    }
    area.show_rows(ui, height, visible.len(), |ui, rows| {
        for i in rows.map(|r| visible[r]) {
            let track = &browser.list[i];
            let time = track.duration_s.map(waveform::format_time).unwrap_or_default();
            let mut row = ui.add(egui::Button::selectable(marked == Some(track.path.as_path()), track.display_title()).right_text(time).truncate());
            if let Some(a) = &track.artist {
                row = row.on_hover_text(a);
            }
            if row.double_clicked() {
                *action = Some(Action::PlayFrom(i));
            }
            row.context_menu(|ui| {
                if ui.button(t("Abspielen", "Play")).clicked() {
                    *action = Some(Action::PlayFrom(i));
                }
                if ui.button(t("Als Nächstes spielen", "Play next")).clicked() {
                    *action = Some(Action::PlayNext(i));
                }
                if ui.button(t("An die Warteschlange", "Add to queue")).clicked() {
                    *action = Some(Action::Append(i));
                }
            });
        }
    });
}

/// Anteile gleich breiter Spalten.
pub fn equal_weights<const N: usize>() -> [f32; N] {
    [1.0 / N as f32; N]
}

/// Schmalste Spalte als Anteil der Gesamtbreite.
const MIN_WEIGHT: f32 = 0.08;

/// Wie `Ui::columns`, aber mit ziehbaren Trennern. `weights` sind die Anteile der Spalten (Summe 1); ein Doppelklick
/// auf einen Trenner verteilt alle wieder gleich. Die neue Breite gilt ab dem nächsten Bild.
fn columns_resizable<R>(ui: &mut egui::Ui, id: &str, weights: &mut [f32], add: impl FnOnce(&mut [egui::Ui]) -> R) -> R {
    let n = weights.len();
    let sum: f32 = weights.iter().sum();
    if !sum.is_finite() || sum <= 0.0 || weights.iter().any(|w| !w.is_finite() || *w <= 0.0) {
        weights.fill(1.0 / n as f32);
    } else {
        weights.iter_mut().for_each(|w| *w /= sum);
    }
    let spacing = ui.spacing().item_spacing.x.max(8.0);
    let total = (ui.available_width() - spacing * (n as f32 - 1.0)).max(n as f32 * 20.0);
    let top_left = ui.cursor().min;
    let bottom = ui.max_rect().bottom();
    let widths: Vec<f32> = weights.iter().map(|w| w * total).collect();
    let mut x = top_left.x;
    let mut columns: Vec<egui::Ui> = widths
        .iter()
        .map(|w| {
            let rect = egui::Rect::from_min_max(egui::pos2(x, top_left.y), egui::pos2(x + w, bottom));
            x += w + spacing;
            let mut column = ui.new_child(egui::UiBuilder::new().max_rect(rect).layout(egui::Layout::top_down_justified(egui::Align::LEFT)));
            column.set_width(*w);
            column
        })
        .collect();
    let result = add(&mut columns);
    let height = columns.iter().map(|c| c.min_size().y).fold(0.0, f32::max);
    for i in 0..n - 1 {
        let at = top_left.x + widths[..=i].iter().sum::<f32>() + spacing * i as f32;
        let gap = egui::Rect::from_min_size(egui::pos2(at, top_left.y), egui::vec2(spacing, height));
        let response = ui.interact(gap, ui.id().with((id, i)), egui::Sense::click_and_drag()).on_hover_text(t("Ziehen: Breite ändern. Doppelklick: alle gleich breit", "Drag: change width. Double-click: all equal"));
        if response.hovered() || response.dragged() {
            ui.ctx().set_cursor_icon(egui::CursorIcon::ResizeHorizontal);
            ui.painter().vline(gap.center().x, gap.y_range(), egui::Stroke::new(1.5, ui.visuals().widgets.hovered.bg_stroke.color));
        }
        if response.double_clicked() {
            weights.fill(1.0 / n as f32);
        } else if response.dragged() {
            let delta = response.drag_delta().x / total;
            let delta = delta.clamp(MIN_WEIGHT - weights[i], weights[i + 1] - MIN_WEIGHT);
            weights[i] += delta;
            weights[i + 1] -= delta;
            ui.ctx().request_repaint();
        }
    }
    let size = egui::vec2(ui.available_width(), height);
    ui.advance_cursor_after_rect(egui::Rect::from_min_size(top_left, size));
    result
}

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
    /// Neben dem Umschalter beim Server: wer angemeldet ist, neu laden, abmelden.
    fn server_bar(&mut self, ui: &mut egui::Ui) {
        let Some(login) = self.server.login.clone() else {
            ui.weak(t("Nicht verbunden", "Not connected"));
            return;
        };
        ui.label(login.label());
        if ui.button(t("Neu laden", "Reload")).on_hover_text(t("Künstler, Alben und Titel vom Server neu lesen", "Read artists, albums and tracks from the server again")).clicked() {
            let dir = super::cache_dir();
            self.server.use_login(login, dir);
        }
        if ui.button(t("Abmelden", "Sign out")).on_hover_text(t("Zugangsdaten vergessen und geladene Titel löschen", "Forget the login and delete downloaded tracks")).clicked() {
            self.server.sign_out();
        }
        if self.server.browser.as_ref().is_some_and(Browser::loading) {
            ui.spinner();
        }
    }

    /// Anmeldeformular, solange kein Server verbunden ist.
    fn server_form(&mut self, ui: &mut egui::Ui) {
        ui.add_space(8.0);
        ui.heading(t("Mit einem Subsonic-Server verbinden", "Connect to a Subsonic server"));
        ui.weak(t("Die Adresse darf ohne http:// stehen; die App probiert dann http:// und https://.", "The address may omit http://; the app then tries http:// and https://."));
        ui.weak(t(
            "Navidrome, Airsonic, Gonic und andere. Das Passwort wird nur für die Anmeldung gebraucht: Gespeichert werden Adresse, Benutzer und ein Token, nicht das Passwort.",
            "Navidrome, Airsonic, Gonic and others. The password is only used to sign in: the address, user and a token are stored, not the password.",
        ));
        ui.add_space(6.0);
        let state = &mut self.server;
        let busy = state.connecting.is_some();
        let mut go = false;
        egui::Grid::new("server_form").num_columns(2).spacing([8.0, 6.0]).show(ui, |ui| {
            ui.label(t("Adresse", "Address"));
            go |= ui.add(egui::TextEdit::singleline(&mut state.form.0).hint_text("http://192.168.1.10:4533").desired_width(300.0)).lost_focus() && ui.input(|i| i.key_pressed(egui::Key::Enter));
            ui.end_row();
            ui.label(t("Benutzer", "User"));
            go |= ui.add(egui::TextEdit::singleline(&mut state.form.1).desired_width(300.0)).lost_focus() && ui.input(|i| i.key_pressed(egui::Key::Enter));
            ui.end_row();
            ui.label(t("Passwort", "Password"));
            go |= ui.add(egui::TextEdit::singleline(&mut state.form.2).password(true).desired_width(300.0)).lost_focus() && ui.input(|i| i.key_pressed(egui::Key::Enter));
            ui.end_row();
        });
        ui.add_space(6.0);
        ui.horizontal(|ui| {
            let ready = !state.form.0.trim().is_empty() && !state.form.1.trim().is_empty();
            if ui.add_enabled(ready && !busy, egui::Button::new(t("Verbinden", "Connect"))).clicked() || (go && ready && !busy) {
                state.connect();
            }
            if busy {
                ui.spinner();
                ui.weak(t("Verbinde …", "Connecting …"));
            }
        });
        // Fehler bleiben stehen, bis der nächste Versuch beginnt
        if let Some(e) = &state.error {
            ui.add_space(6.0);
            egui::Frame::group(ui.style()).stroke(egui::Stroke::new(1.0, player::theme::ERROR)).show(ui, |ui| {
                ui.colored_label(player::theme::ERROR, egui::RichText::new(t("Verbindung fehlgeschlagen", "Connection failed")).strong());
                ui.label(e);
            });
        }
    }

    /// Spalten der gewählten Quelle.
    fn shown(&self) -> Option<&Browser> {
        match self.source {
            SourceKind::Files => self.browser.as_ref(),
            SourceKind::Library => self.library.browser.as_ref(),
            SourceKind::Server => self.server.browser.as_ref(),
            SourceKind::Cd => self.cd.browser.as_ref(),
        }
    }

    pub(super) fn shown_tracks(&self) -> Vec<Track> {
        self.shown().map(|b| b.list.clone()).unwrap_or_default()
    }

    /// Die Titel, die die Suche in der Titelliste übrig lässt.
    fn visible_tracks(&self) -> Vec<Track> {
        let Some(b) = self.shown() else { return Vec::new() };
        let needle = b.filter_tracks.to_lowercase();
        b.list.iter().filter(|t| track_matches(t, &needle)).cloned().collect()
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

    fn eject_button(&mut self, ui: &mut egui::Ui) {
        let busy = self.cd.eject.is_some();
        if ui.add_enabled(!busy, egui::Button::new("⏏")).on_hover_text(t("CD auswerfen", "Eject the CD")).clicked() {
            self.cd.eject();
        }
    }

    /// Umschalter zwischen den Quellen, bei der Bibliothek mit ihrer Verwaltung.
    pub(super) fn source_bar(&mut self, ui: &mut egui::Ui) {
        ui.horizontal(|ui| {
            // Die ganze Zeile in etwas größerer Schrift, davor „Quelle“ fett
            let size = 15.5;
            for style in [egui::TextStyle::Body, egui::TextStyle::Button, egui::TextStyle::Small] {
                if let Some(f) = ui.style_mut().text_styles.get_mut(&style) {
                    f.size = size;
                }
            }
            player::theme::bold_sized(ui, t("Quelle", "Source"), size + 1.0);
            ui.add_space(4.0);
            ui.selectable_value(&mut self.source, SourceKind::Files, t("Dateien", "Files"));
            ui.selectable_value(&mut self.source, SourceKind::Cd, "CD");
            ui.selectable_value(&mut self.source, SourceKind::Library, t("Bibliothek", "Library"));
            ui.selectable_value(&mut self.source, SourceKind::Server, t("Server", "Server"));
            ui.separator();
            if self.source == SourceKind::Files {
                self.open_menu(ui);
                if self.browser.as_ref().and_then(|b| b.root.as_deref()).is_some_and(player::cd_sys::on_cd) {
                    self.eject_button(ui);
                }
                let can = self.browser.as_ref().is_some_and(Browser::can_back);
                if ui.add_enabled(can, egui::Button::new(t("‹ Zurück", "‹ Back"))).on_hover_text(t("Eine Ordnerebene nach oben", "Up one folder level")).clicked() {
                    if let Some(b) = self.browser.as_mut() {
                        b.back();
                    }
                }
                return;
            }
            if self.source == SourceKind::Server {
                self.server_bar(ui);
                return;
            }
            if self.source == SourceKind::Cd {
                if ui.button(t("Neu suchen", "Search again")).on_hover_text(t("Nach einer eingelegten Audio-CD suchen", "Look for an inserted audio CD")).clicked() {
                    self.cd.search();
                }
                self.eject_button(ui);
                if self.cd.scan.is_some() {
                    ui.spinner();
                    ui.weak(t("Suche CD …", "Looking for a CD …"));
                }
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
            SourceKind::Library | SourceKind::Server | SourceKind::Cd => (t("Künstler", "Artist"), "Album"),
        };
        let files = self.source == SourceKind::Files;
        let search = !files;
        if self.source == SourceKind::Server && self.server.browser.is_none() {
            self.server_form(ui);
            return None;
        }
        if self.source == SourceKind::Cd && !self.cd.searched {
            self.cd.search();
        }
        let want_genre = self.genre_column && matches!(self.source, SourceKind::Library | SourceKind::Server);
        let shown = match self.source {
            SourceKind::Files => self.browser.as_mut(),
            SourceKind::Library => self.library.browser.as_mut(),
            SourceKind::Server => self.server.browser.as_mut(),
            SourceKind::Cd => self.cd.browser.as_mut(),
        };
        let Some(browser) = shown else {
            ui.label(match self.source {
                SourceKind::Cd if self.cd.scan.is_some() => "",
                SourceKind::Cd => t("Keine Audio-CD gefunden. CD einlegen und „Neu suchen“ drücken.", "No audio CD found. Insert one and press “Search again”."),
                SourceKind::Files => t("Über „Öffnen … → Ordner“ einen Ordner wählen.", "Choose a folder via “Open … → Folder”."),
                SourceKind::Server => "",
                SourceKind::Library => t("Die Bibliothek ist leer. „Ordner hinzufügen“ liest die Tags aller Titel darunter.", "The library is empty. “Add folder” reads the tags of all tracks below it."),
            });
            return None;
        };
        if browser.with_genre != want_genre {
            browser.set_genre_mode(want_genre);
        }
        let scroll = browser.scroll > 0 && !browser.loading();
        // Markiert: der laufende Titel, nach dem Start der zuletzt gespielte
        let marked = self.current.and_then(|i| self.tracks.get(i)).map(|t| t.path.as_path()).or(browser.mark.as_deref());
        let at = marked.and_then(|p| browser.list.iter().position(|t| t.path == p));
        let marked = marked.map(Path::to_path_buf);
        if let Some(message) = browser.source.status() {
            ui.colored_label(player::theme::ERROR, message);
        }
        let mut action = None;
        let mut deeper = None;
        let four = browser.with_genre;
        let weights: &mut [f32] = if four { &mut self.col_weights4 } else { &mut self.col_weights3 };
        columns_resizable(ui, if four { "cols4" } else { "cols3" }, weights, |cols| {
            let cols = if four {
                if let Some(g) = column(&mut cols[0], "col_genre", "Genre", &browser.genres, &browser.genre, None, scroll) {
                    (browser.genre, browser.group, browser.sub) = (g, None, None);
                    (browser.groups, browser.subs) = (Vec::new(), Vec::new());
                    browser.reload();
                }
                &mut cols[1..]
            } else {
                &mut cols[..]
            };
            if let Some(g) = column(&mut cols[0], "col_group", first, &browser.groups, &browser.group, search.then_some(&mut browser.filter), scroll) {
                (browser.group, browser.sub) = (g, None);
                browser.subs.clear();
                browser.reload();
            }
            if let Some(s) = column(&mut cols[1], "col_sub", second, &browser.subs, &browser.sub, search.then_some(&mut browser.filter_sub), scroll) {
                browser.sub = s;
                browser.reload();
            }
            let ui = &mut cols[2];
            if files {
                heading(ui, t("Unter-Unterordner", "Sub-subfolder"), |_| {});
                egui::ScrollArea::vertical().id_salt("col_deep").auto_shrink(false).show(ui, |ui| {
                    for name in &browser.deeps {
                        if ui.add(egui::Button::selectable(false, name).truncate()).on_hover_text(t("Eine Ebene tiefer", "One level deeper")).clicked() {
                            deeper = Some(name.clone());
                        }
                    }
                });
                return;
            }
            let mut filter = std::mem::take(&mut browser.filter_tracks);
            track_list(ui, browser, search.then_some(&mut filter), marked.as_deref(), at, scroll, &mut action);
            browser.filter_tracks = filter;
        });
        if let Some(name) = deeper {
            browser.descend(name);
        }
        if scroll {
            browser.scroll -= 1;
            ui.ctx().request_repaint();
        }
        action
    }

    /// Bei Dateien stehen die Titel unten neben der Warteschlange: die drei Spalten oben zeigen nur Ordner.
    pub(super) fn files_tracks(&self, ui: &mut egui::Ui) -> Option<Action> {
        let browser = self.browser.as_ref()?;
        let scroll = browser.scroll > 0 && !browser.loading();
        let marked = self.current.and_then(|i| self.tracks.get(i)).map(|t| t.path.as_path()).or(browser.mark.as_deref());
        let at = marked.and_then(|p| browser.list.iter().position(|t| t.path == p));
        let mut action = None;
        track_list(ui, browser, None, marked, at, scroll, &mut action);
        action
    }

    /// Die Datei zu einem Titel: bei Dateien der Pfad, bei Titeln vom Server die geladene Kopie (sonst `None`).
    pub(super) fn local_path(&self, index: usize) -> Option<PathBuf> {
        let track = self.tracks.get(index)?;
        match remote_of(track) {
            None => Some(track.path.clone()),
            Some(remote) => self.cache_for(&remote)?.ready(&remote),
        }
    }

    /// Wo ein Titel mit dieser Kennung zwischengespeichert wird: CD-Titel im eigenen Ordner, der Rest beim Server.
    fn cache_for(&self, remote: &player::library::Remote) -> Option<Cache> {
        if remote.id.starts_with("cd:") {
            cd_cache()
        } else {
            self.server.cache.clone()
        }
    }

    fn request_download(&mut self, index: usize) {
        let Some(remote) = self.tracks.get(index).and_then(remote_of) else { return };
        let Some(cache) = self.cache_for(&remote) else { return };
        if cache.ready(&remote).is_some() || self.server.downloads.iter().any(|(id, _)| *id == remote.id) {
            return;
        }
        let receive = if remote.id.starts_with("cd:") {
            let (id, target) = (remote.id.clone(), cache.ready_path(&remote));
            let (send, early) = channel();
            self.server.early.push((remote.id.clone(), early));
            cache.fetch_with(&remote, Box::new(move |part| player::cd::rip(&id, part, &target, Some(send))))
        } else {
            let Some(client) = self.server.client.clone() else { return };
            cache.fetch(client, remote.clone())
        };
        self.server.downloads.push((remote.id, receive));
    }

    /// Übergibt den Titel `index` dem Player: sofort, oder (Titel vom Server) sobald er geladen ist. `gapless` hängt
    /// ihn an den laufenden an, sonst ersetzt er ihn. Danach wird der nächste vom Server schon vorgeladen.
    pub(super) fn dispatch(&mut self, index: usize, gapless: bool) {
        let generation = self.generation;
        if let Some(path) = self.local_path(index) {
            if let Ok(engine) = &self.engine {
                if gapless {
                    engine.play_next_gapless(path, generation);
                } else {
                    engine.play(path, generation);
                }
            }
        } else if let Some(remote) = remote_of(&self.tracks[index]) {
            let is_cd = remote.id.starts_with("cd:");
            if (!is_cd && self.server.client.is_none()) || self.cache_for(&remote).is_none() {
                self.failed.insert(index);
                self.status = if is_cd { t("Kein Zwischenordner für die CD", "No temporary folder for the CD") } else { t("Nicht mit dem Server verbunden", "Not connected to the server") }.into();
                if gapless {
                    self.advance_after(index);
                }
                return;
            }
            if !gapless {
                if let Ok(engine) = &self.engine {
                    engine.stop();
                }
                if is_cd {
                    // Was noch von der CD gelesen wird, gehört zu einem Titel, den niemand mehr hören will
                    player::cd::cancel_all();
                    self.server.downloads.retain(|(id, _)| !id.starts_with("cd:"));
                    self.server.early.retain(|(id, _)| !id.starts_with("cd:"));
                }
            }
            self.request_download(index);
            self.server.waiting = Some(Waiting { id: remote.id, generation, gapless });
            self.status = if is_cd { tf!("Lese „{}“ von der CD …", "Reading “{}” from the CD …", self.tracks[index].display_title()) } else { tf!("Lade „{}“ …", "Loading “{}” …", self.tracks[index].display_title()) };
        }
        // CD-Titel werden erst vorgeladen, wenn der laufende fertig ist (siehe `poll_server`): zwei Aufträge zugleich
        // lassen den Lesekopf springen
        if let Some(next) = self.next_playable(index).filter(|n| !remote_of(&self.tracks[*n]).is_some_and(|r| r.id.starts_with("cd:"))) {
            self.request_download(next);
        }
    }

    /// Server und Ladevorgänge weiterbringen; ein fertiger Titel, auf den gewartet wird, startet.
    pub(super) fn poll_server(&mut self) {
        self.server.poll(super::cache_dir());
        self.cd.poll();
        if let Some(message) = self.cd.poll_eject() {
            self.status = message;
        }
        let mut done = Vec::new();
        self.server.downloads.retain(|(id, receive)| match receive.try_recv() {
            Ok(result) => {
                done.push((id.clone(), result));
                false
            }
            Err(std::sync::mpsc::TryRecvError::Empty) => true,
            Err(std::sync::mpsc::TryRecvError::Disconnected) => {
                done.push((id.clone(), Err(t("Laden abgebrochen", "Download interrupted").into())));
                false
            }
        });
        let mut ready = Vec::new();
        self.server.early.retain(|(id, receive)| match receive.try_recv() {
            Ok(path) => {
                ready.push((id.clone(), path));
                false
            }
            Err(std::sync::mpsc::TryRecvError::Empty) => true,
            Err(std::sync::mpsc::TryRecvError::Disconnected) => false,
        });
        for (id, path) in ready {
            // Der Titel ist schon abspielbar, der Rest wird noch gelesen
            if self.server.waiting.as_ref().is_some_and(|w| w.id == id && w.generation == self.generation && !w.gapless) {
                let waiting = self.server.waiting.take().expect("geprüft");
                self.status.clear();
                if let Ok(engine) = &self.engine {
                    engine.play(path, waiting.generation);
                }
            }
        }
        for (id, result) in done {
            if id.starts_with("cd:") && result.is_ok() {
                // Der laufende CD-Titel ist ganz da: jetzt den nächsten lesen
                if let Some(next) = self.current.and_then(|c| self.next_playable(c)) {
                    self.request_download(next);
                }
            }
            if id.starts_with("cd:") {
                if let Some(cache) = cd_cache() {
                    // Ein ausgelesener Titel ist groß (rund 40 MB): nur die letzten drei bleiben
                    cache.clean(3);
                }
            } else if let Some(cache) = &self.server.cache {
                cache.clean(12);
            }
            let Some(waiting) = self.server.waiting.take_if(|w| w.id == id && w.generation == self.generation) else { continue };
            let Some(current) = self.current else { continue };
            match result {
                Ok(path) => {
                    self.status.clear();
                    if let Ok(engine) = &self.engine {
                        if waiting.gapless {
                            engine.play_next_gapless(path, waiting.generation);
                        } else {
                            engine.play(path, waiting.generation);
                        }
                    }
                }
                Err(e) => {
                    self.failed.insert(current);
                    self.status = format!("{}: {e}", self.tracks[current].display_title());
                    self.advance_after(current);
                }
            }
        }
    }

    /// Stelle des zuletzt gespielten Titels in der angezeigten Liste, falls er darin steht.
    pub(super) fn mark_position(&self) -> Option<usize> {
        let browser = self.shown()?;
        let mark = browser.mark.as_deref()?;
        browser.list.iter().position(|t| t.path == mark)
    }

    pub(super) fn column_mark(&self) -> Option<&Path> {
        self.shown().and_then(|b| b.mark.as_deref())
    }

    /// Nach dem Start: die Spalten der gewählten Quelle zeigen, wo der zuletzt gespielte Titel steht.
    pub(super) fn reveal_in_columns(&mut self, path: &Path) {
        let browser = match self.source {
            SourceKind::Files => self.browser.as_mut(),
            SourceKind::Library => self.library.browser.as_mut(),
            SourceKind::Server => self.server.browser.as_mut(),
            SourceKind::Cd => self.cd.browser.as_mut(),
        };
        if let Some(browser) = browser {
            browser.reveal(path);
        }
    }

    pub(super) fn run_action(&mut self, action: Action) {
        let listed = |i: usize| self.shown().and_then(|b| b.list.get(i).cloned());
        match action {
            Action::PlayFrom(i) => {
                if self.source == SourceKind::Server {
                    self.server.played = self.server.browser.as_ref().map(|b| (b.group.clone(), b.sub.clone()));
                }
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
                let list = self.visible_tracks();
                self.tracks.extend(list);
                self.status.clear();
            }
            Action::Remove(i) => self.remove_track(i),
            Action::Move(from, to) => self.move_track(from, to),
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

    /// Einen Titel der Warteschlange an eine andere Stelle setzen. Wiedergabe und Markierungen folgen dem Titel.
    pub(super) fn move_track(&mut self, from: usize, to: usize) {
        if from >= self.tracks.len() || to >= self.tracks.len() || from == to {
            return;
        }
        let track = self.tracks.remove(from);
        self.tracks.insert(to, track);
        let moved = |i: usize| browse::after_move(i, from, to);
        self.current = self.current.map(moved);
        self.last_track = self.last_track.map(moved);
        self.wave_for = self.wave_for.map(moved);
        self.failed = self.failed.iter().map(|&i| moved(i)).collect();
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
        Track { path: PathBuf::from(name), file_name: name.into(), title: None, artist: None, album: None, disc: None, track: None, genre: None, year: None, duration_s: None, remote: None }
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
            ctx.run_ui(input, |ui| app.central(ui)).textures_delta.clear();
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
        }).textures_delta.clear();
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
            ctx.run_ui(egui::RawInput::default(), |ui| app.central(ui)).textures_delta.clear();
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
            ctx.run_ui(egui::RawInput::default(), |ui| app.central(ui)).textures_delta.clear();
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

    /// Ein Titel vom Server ohne Verbindung: kein Absturz, der Titel gilt als defekt, die Meldung sagt warum.
    #[test]
    fn a_server_track_without_a_connection_is_marked_failed() {
        let mut app = App::new(None);
        if app.engine.is_err() {
            return;
        }
        let mut t = track("subsonic/1.mp3");
        t.remote = Some(player::library::Remote { id: "1".into(), suffix: "mp3".into(), bitrate: None, channels: None });
        app.tracks = vec![t];
        app.start_track(0);
        assert!(app.failed.contains(&0) && !app.status.is_empty());
    }

    /// Ein Ladefehler (Server weg) macht den Titel defekt und geht zum nächsten, ohne dass die Oberfläche wartet.
    #[test]
    fn a_failed_download_marks_the_track_and_moves_on() {
        let mut app = App::new(None);
        if app.engine.is_err() {
            return;
        }
        let login = Login::new("http://127.0.0.1:1", "u", "p").unwrap();
        let dir = std::env::temp_dir().join(format!("tiu-dl-{}", std::process::id()));
        app.server.use_login(login, Some(dir.clone()));
        let remote = |id: &str| {
            let mut t = track(&format!("subsonic/{id}.mp3"));
            t.remote = Some(player::library::Remote { id: id.into(), suffix: "mp3".into(), bitrate: None, channels: None });
            t
        };
        app.tracks = vec![remote("1"), remote("2")];
        app.start_track(0);
        assert!(app.server.waiting.is_some());
        for _ in 0..400 {
            app.poll_server();
            if app.failed.len() == 2 {
                break;
            }
            std::thread::sleep(std::time::Duration::from_millis(10));
        }
        assert_eq!(app.failed.len(), 2, "{:?}", app.status);
        let _ = std::fs::remove_dir_all(&dir);
    }

    /// Die Server-Ansicht (Anmeldeformular, dann Spalten mit Fehlermeldung) zeichnet ohne Absturz.
    #[test]
    fn the_server_view_draws_the_form_and_then_the_columns() {
        let mut app = App::new(None);
        app.source = SourceKind::Server;
        let ctx = egui::Context::default();
        let mut frame = |app: &mut App| ctx.run_ui(egui::RawInput::default(), |ui| app.central(ui)).textures_delta.clear();
        frame(&mut app);
        app.server.use_login(Login::new("http://127.0.0.1:1", "u", "p").unwrap(), None);
        for _ in 0..1500 {
            frame(&mut app);
            if !app.server.poll(None) {
                break;
            }
            std::thread::sleep(std::time::Duration::from_millis(10));
        }
        assert!(app.server.browser.as_ref().is_some_and(|b| b.source.status().is_some()));
        app.server.sign_out();
        assert!(app.server.login.is_none() && app.server.browser.is_none());
    }

    /// Künstler, Album und Titel vom Server stehen nach dem Neustart wieder in den Spalten.
    #[test]
    fn the_server_columns_return_to_the_last_played_track() {
        let mut app = App::new(None);
        app.server.use_login(Login::new("http://127.0.0.1:1", "u", "p").unwrap(), None);
        let path = PathBuf::from("subsonic/6GNU.mp3");
        app.server.restore_selection(Some("Kilar".into()), Some("Dracula".into()), path.clone());
        let b = app.server.browser.as_ref().unwrap();
        assert_eq!((b.group.as_deref(), b.sub.as_deref(), b.mark.as_ref()), (Some("Kilar"), Some("Dracula"), Some(&path)));
        assert_eq!(app.server.played, Some((Some("Kilar".into()), Some("Dracula".into()))));
        // Die Genre-Spalte beim Start (Einstellung) darf die gemerkte Auswahl nicht löschen
        let b = app.server.browser.as_mut().unwrap();
        b.set_genre_mode(true);
        assert_eq!((b.group.as_deref(), b.sub.as_deref(), b.mark.as_ref()), (Some("Kilar"), Some("Dracula"), Some(&path)));
        // Ohne Verbindung zeigt der Titel nirgends hin, das stört nichts
        app.source = SourceKind::Server;
        assert_eq!(app.mark_position(), None);
    }

    fn settle(b: &mut Browser) {
        for _ in 0..400 {
            if !b.poll() {
                break;
            }
            std::thread::sleep(std::time::Duration::from_millis(5));
        }
    }

    /// Ein Klick auf einen Ordner der dritten Spalte rückt alle Spalten eine Ebene tiefer, „Zurück“ wieder hinauf.
    #[test]
    fn the_third_folder_column_goes_one_level_deeper_and_back() {
        let root = std::env::temp_dir().join(format!("tiu-deeper-{}", std::process::id()));
        let _ = std::fs::remove_dir_all(&root);
        for f in ["Jazz/Miles/CD1/a.mp3", "Jazz/Miles/CD2/b.mp3", "Jazz/Miles/c.mp3", "Jazz/Trane/d.mp3"] {
            std::fs::create_dir_all(root.join(f).parent().unwrap()).unwrap();
            std::fs::write(root.join(f), b"").unwrap();
        }
        let mut b = Browser::files(root.clone());
        settle(&mut b);
        assert_eq!(b.groups, ["Jazz"]);
        (b.group, b.sub) = (Some("Jazz".into()), Some("Miles".into()));
        b.reload();
        settle(&mut b);
        assert_eq!((b.subs.clone(), b.deeps.clone()), (vec!["Miles".to_string(), "Trane".to_string()], vec!["CD1".to_string(), "CD2".to_string()]));
        assert_eq!(b.list.len(), 3);
        // Eine Ebene tiefer: Jazz fällt weg, Miles steht in der ersten Spalte, CD1 ist gewählt und zeigt seine Titel
        b.descend("CD1".into());
        settle(&mut b);
        assert_eq!((b.group.as_deref(), b.sub.as_deref()), (Some("Miles"), Some("CD1")));
        assert_eq!((b.groups.clone(), b.list.len()), (vec!["Miles".to_string(), "Trane".to_string()], 1));
        assert_eq!(b.subs, ["CD1", "CD2"]);
        assert!(b.deeps.is_empty());
        // Zurück: wieder wie vorher
        assert!(b.can_back());
        b.back();
        settle(&mut b);
        assert_eq!((b.group.as_deref(), b.sub.as_deref()), (Some("Jazz"), Some("Miles")));
        assert_eq!((b.groups.clone(), b.deeps.clone(), b.list.len()), (vec!["Jazz".to_string()], vec!["CD1".to_string(), "CD2".to_string()], 3));
        // Und über den geöffneten Ordner hinaus, bis zur Wurzel des Dateisystems
        b.back();
        settle(&mut b);
        assert_eq!(b.group.as_deref(), root.file_name().and_then(|n| n.to_str()));
        assert!(b.groups.contains(&root.file_name().unwrap().to_string_lossy().into_owned()));
        std::fs::remove_dir_all(&root).unwrap();
    }
}
