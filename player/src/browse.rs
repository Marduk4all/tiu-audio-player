//! Quellen für die drei Spalten (grob → fein → Titel) und M3U-Playlists. Ohne Oberfläche.

use std::path::{Path, PathBuf};
use std::sync::atomic::{AtomicBool, Ordering};

use crate::library::{is_audio_file, read_track, sort_tracks, Track};

/// Eine Quelle hinter den drei Spalten. Der Eintrag „Alle“ steht in Spalte 1 und 2 vorn und wird von der Oberfläche
/// ergänzt: `None` bedeutet dort „alle“. Die Aufrufe dürfen dauern und laufen deshalb in eigenen Threads.
pub trait MediaSource: Send + Sync {
    /// Spalte 1.
    fn groups(&self) -> Vec<String>;
    /// Spalte 2 zu einer Gruppe.
    fn subgroups(&self, group: Option<&str>) -> Vec<String>;
    /// Spalte 3. Bricht ab, sobald `cancel` gesetzt ist.
    fn tracks(&self, group: Option<&str>, sub: Option<&str>, cancel: &AtomicBool) -> Vec<Track>;
    /// Auswahl in Spalte 1 und 2, unter der die Datei steht; `None`, wenn sie nicht dazugehört.
    fn locate(&self, path: &Path) -> Option<(Option<String>, Option<String>)>;
    /// Ordner in der dritten Ebene (nur bei Dateien): die Unterordner des gewählten Unterordners.
    fn deeper(&self, _group: Option<&str>, _sub: Option<&str>) -> Vec<String> {
        Vec::new()
    }
    /// Genres für die vierte Spalte (nur Bibliothek und Server); die Quelle kennt sie, oder die Liste ist leer.
    fn genres(&self) -> Vec<String> {
        Vec::new()
    }
    /// Spalte „Künstler“, wenn zuerst ein Genre gewählt ist (`None` = alle Genres).
    fn groups_in(&self, _genre: Option<&str>) -> Vec<String> {
        self.groups()
    }
    fn subgroups_in(&self, _genre: Option<&str>, group: Option<&str>) -> Vec<String> {
        self.subgroups(group)
    }
    fn tracks_in(&self, _genre: Option<&str>, group: Option<&str>, sub: Option<&str>, cancel: &AtomicBool) -> Vec<Track> {
        self.tracks(group, sub, cancel)
    }
    /// Meldung zur Quelle (etwa ein Netzfehler), solange sie etwas zu sagen hat.
    fn status(&self) -> Option<String> {
        None
    }
}

/// Dateien unter einem Ordner: Ordner → Unterordner → Titel (tiefere Ebenen zählen zum Unterordner).
pub struct Files {
    pub root: PathBuf,
}

impl Files {
    fn dir(&self, group: Option<&str>, sub: Option<&str>) -> PathBuf {
        let mut d = self.root.clone();
        if let Some(g) = group {
            d.push(g);
            if let Some(s) = sub {
                d.push(s);
            }
        }
        d
    }
}

impl MediaSource for Files {
    fn groups(&self) -> Vec<String> {
        subfolders(&self.root)
    }

    fn subgroups(&self, group: Option<&str>) -> Vec<String> {
        // Ohne gewählten Ordner wäre der Unterordner nicht eindeutig
        group.map_or_else(Vec::new, |g| subfolders(&self.root.join(g)))
    }

    fn deeper(&self, group: Option<&str>, sub: Option<&str>) -> Vec<String> {
        match (group, sub) {
            (Some(g), Some(s)) => subfolders(&self.root.join(g).join(s)),
            _ => Vec::new(),
        }
    }

    fn tracks(&self, group: Option<&str>, sub: Option<&str>, cancel: &AtomicBool) -> Vec<Track> {
        let mut out = Vec::new();
        collect(&self.dir(group, sub), cancel, &mut out);
        out
    }

    fn locate(&self, path: &Path) -> Option<(Option<String>, Option<String>)> {
        let mut dirs = path.strip_prefix(&self.root).ok()?.parent()?.iter().map(|d| d.to_string_lossy().into_owned());
        Some((dirs.next(), dirs.next()))
    }
}

/// Einträge eines Ordners ohne versteckte, getrennt in Ordner und Dateien. Verknüpfte Ordner bleiben außen vor,
/// sonst könnte die Suche im Kreis laufen.
fn entries(dir: &Path) -> (Vec<PathBuf>, Vec<PathBuf>) {
    let (mut dirs, mut files) = (Vec::new(), Vec::new());
    let Ok(read) = std::fs::read_dir(dir) else { return (dirs, files) };
    for entry in read.flatten() {
        let path = entry.path();
        if entry.file_name().to_string_lossy().starts_with('.') {
            continue;
        }
        if entry.file_type().is_ok_and(|t| t.is_dir()) {
            dirs.push(path);
        } else if path.is_file() {
            files.push(path);
        }
    }
    dirs.sort_by(|a, b| crate::library::natural_cmp(&a.to_string_lossy(), &b.to_string_lossy()));
    (dirs, files)
}

/// Alle Audiodateien unter `dir`, ohne sie zu öffnen.
pub fn audio_files(dir: &Path, cancel: &AtomicBool) -> Vec<PathBuf> {
    let (mut out, mut open) = (Vec::new(), vec![dir.to_path_buf()]);
    while let Some(d) = open.pop() {
        if cancel.load(Ordering::Relaxed) {
            break;
        }
        let (dirs, files) = entries(&d);
        out.extend(files.into_iter().filter(|f| is_audio_file(f)));
        open.extend(dirs);
    }
    out
}

/// Namen der Unterordner, alphabetisch.
pub fn subfolders(dir: &Path) -> Vec<String> {
    entries(dir).0.iter().filter_map(|p| p.file_name()).map(|n| n.to_string_lossy().into_owned()).collect()
}

/// Alle Titel unter `dir`: erst die Dateien des Ordners (wie in der Titelliste sortiert), dann die Unterordner.
fn collect(dir: &Path, cancel: &AtomicBool, out: &mut Vec<Track>) {
    let (dirs, files) = entries(dir);
    let mut here = Vec::new();
    for file in files.iter().filter(|f| is_audio_file(f)) {
        if cancel.load(Ordering::Relaxed) {
            return;
        }
        here.push(read_track(file));
    }
    sort_tracks(&mut here);
    out.append(&mut here);
    for d in dirs {
        collect(&d, cancel, out);
    }
}

/// Ob der Pfad eine Playlist ist, die wir lesen.
pub fn is_playlist(path: &Path) -> bool {
    path.extension().and_then(|e| e.to_str()).is_some_and(|e| e.eq_ignore_ascii_case("m3u") || e.eq_ignore_ascii_case("m3u8"))
}

/// Playlist im erweiterten M3U-Format (UTF-8, absolute Pfade).
pub fn render_m3u(tracks: &[Track]) -> String {
    let mut text = String::from("#EXTM3U\n");
    for t in tracks.iter().filter(|t| t.remote.is_none()) {
        let seconds = t.duration_s.map_or(-1, |d| d.round() as i64);
        let name = match &t.artist {
            Some(a) => format!("{a} - {}", t.display_title()),
            None => t.display_title().to_string(),
        };
        text.push_str(&format!("#EXTINF:{seconds},{}\n{}\n", name.replace('\n', " "), t.path.display()));
    }
    text
}

/// Dateipfade einer Playlist; relative Pfade gelten ab `base`. Netzadressen werden übersprungen.
pub fn parse_m3u(text: &str, base: &Path) -> Vec<PathBuf> {
    text.trim_start_matches('\u{feff}')
        .lines()
        .map(str::trim)
        .filter(|l| !l.is_empty() && !l.starts_with('#') && !l.contains("://"))
        .map(|l| base.join(l))
        .collect()
}

/// Liest eine Playlist; fehlende und nicht unterstützte Dateien fallen weg.
pub fn load_m3u(path: &Path) -> std::io::Result<Vec<Track>> {
    // Alte M3U-Dateien sind oft nicht UTF-8: ungültige Zeichen ersetzen statt abzubrechen
    let text = String::from_utf8_lossy(&std::fs::read(path)?).into_owned();
    let base = path.parent().unwrap_or(Path::new(""));
    Ok(parse_m3u(&text, base).iter().filter(|p| is_audio_file(p) && p.is_file()).map(|p| read_track(p)).collect())
}

/// Neue Stelle eines Listeneintrags, nachdem bei `at` ein Eintrag eingefügt wurde.
pub fn after_insert(index: usize, at: usize) -> usize {
    if index >= at { index + 1 } else { index }
}

/// Neue Stelle eines Listeneintrags, nachdem der Eintrag `at` entfernt wurde; `None`, wenn er es selbst war.
pub fn after_remove(index: usize, at: usize) -> Option<usize> {
    match index.cmp(&at) {
        std::cmp::Ordering::Less => Some(index),
        std::cmp::Ordering::Equal => None,
        std::cmp::Ordering::Greater => Some(index - 1),
    }
}

/// Neue Stelle eines Listeneintrags, nachdem der Eintrag `from` herausgenommen und so wieder eingesetzt wurde,
/// dass er danach an Stelle `to` steht.
pub fn after_move(index: usize, from: usize, to: usize) -> usize {
    if index == from {
        return to;
    }
    let without = if index > from { index - 1 } else { index };
    if without >= to { without + 1 } else { without }
}

#[cfg(test)]
mod tests {
    use super::*;

    fn tree(tag: &str) -> PathBuf {
        let root = std::env::temp_dir().join(format!("tiu-browse-{tag}-{}", std::process::id()));
        let _ = std::fs::remove_dir_all(&root);
        for f in ["root.mp3", "Jazz/b.mp3", "Jazz/Miles/a.flac", "Jazz/Miles/CD1/c.mp3", "Klassik/d.wav", ".weg/x.mp3", "Jazz/bild.jpg"] {
            let p = root.join(f);
            std::fs::create_dir_all(p.parent().unwrap()).unwrap();
            std::fs::write(p, b"").unwrap();
        }
        root
    }

    #[test]
    fn files_give_folders_subfolders_and_all_tracks_below() {
        let files = Files { root: tree("cols") };
        let go = AtomicBool::new(false);
        let names = |v: Vec<Track>| v.into_iter().map(|t| t.file_name).collect::<Vec<_>>();
        assert_eq!(files.groups(), ["Jazz", "Klassik"]);
        assert!(files.subgroups(None).is_empty());
        assert_eq!(files.subgroups(Some("Jazz")), ["Miles"]);
        assert_eq!(files.deeper(Some("Jazz"), Some("Miles")), ["CD1"]);
        assert!(files.deeper(Some("Jazz"), None).is_empty() && files.deeper(None, None).is_empty());
        assert_eq!(names(files.tracks(None, None, &go)), ["root.mp3", "b.mp3", "a.flac", "c.mp3", "d.wav"]);
        assert_eq!(names(files.tracks(Some("Jazz"), Some("Miles"), &go)), ["a.flac", "c.mp3"]);
        assert!(files.tracks(None, None, &AtomicBool::new(true)).is_empty());
        let at = |p: &str| files.locate(&files.root.join(p));
        assert_eq!(at("Jazz/Miles/CD1/c.mp3"), Some((Some("Jazz".into()), Some("Miles".into()))));
        assert_eq!(at("root.mp3"), Some((None, None)));
        assert_eq!(files.locate(Path::new("/woanders/x.mp3")), None);
        std::fs::remove_dir_all(&files.root).unwrap();
    }

    #[test]
    fn a_playlist_keeps_order_and_skips_what_is_missing() {
        let root = tree("m3u");
        let go = AtomicBool::new(false);
        let mut tracks = Files { root: root.clone() }.tracks(None, None, &go);
        tracks.reverse();
        let file = root.join("liste.m3u8");
        std::fs::write(&file, render_m3u(&tracks)).unwrap();
        assert_eq!(load_m3u(&file).unwrap(), tracks);
        // Relative Pfade, BOM, Windows-Zeilenenden, Fehlendes und Netzadressen
        std::fs::write(&file, "\u{feff}#EXTM3U\r\nJazz/b.mp3\r\nfehlt.mp3\r\nhttp://example.invalid/a.mp3\r\n\r\nroot.mp3\r\n").unwrap();
        let got: Vec<String> = load_m3u(&file).unwrap().into_iter().map(|t| t.file_name).collect();
        assert_eq!(got, ["b.mp3", "root.mp3"]);
        assert!(is_playlist(&file) && !is_playlist(&root.join("root.mp3")));
        std::fs::remove_dir_all(&root).unwrap();
    }

    #[test]
    fn indices_follow_insertions_and_removals() {
        assert_eq!((after_insert(1, 2), after_insert(2, 2)), (1, 3));
        assert_eq!((after_remove(1, 2), after_remove(2, 2), after_remove(3, 2)), (Some(1), None, Some(2)));
        // Verschieben: die Stellen aller Einträge stimmen mit der wirklich verschobenen Liste überein
        for (n, from, to) in [(6usize, 1usize, 4usize), (6, 4, 1), (6, 0, 5), (6, 5, 0), (6, 2, 2), (2, 0, 1)] {
            let mut list: Vec<usize> = (0..n).collect();
            let item = list.remove(from);
            list.insert(to, item);
            for old in 0..n {
                assert_eq!(list[after_move(old, from, to)], old, "n={n} from={from} to={to} old={old}");
            }
        }
    }
}
