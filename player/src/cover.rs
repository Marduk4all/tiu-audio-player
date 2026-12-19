//! Albumcover für den Album-Streifen: aus den Tags der Datei (eingebettet), sonst aus einer Bilddatei im Ordner,
//! sonst (bei Titeln vom Server) vom Server. Das Laden und Verkleinern läuft in einem eigenen Thread.

use std::path::{Path, PathBuf};
use std::sync::{Arc, Mutex};

use lofty::picture::PictureType;
use lofty::prelude::*;

use crate::library::Track;
use crate::subsonic::Client;

/// Längste Seite des Bildes im Speicher (Punkte); der Streifen zeigt es mit 220 Punkt.
const MAX_SIDE: u32 = 512;

/// Dateinamen, die als Cover im Ordner gelten (ohne Endung, kleingeschrieben), in dieser Reihenfolge.
const FOLDER_NAMES: &[&str] = &["cover", "folder", "front", "album", "albumart", "albumartsmall"];
const FOLDER_EXTENSIONS: &[&str] = &["jpg", "jpeg", "png"];

/// Woher das Bild kommen darf.
pub struct Source {
    /// Lokale Datei des Titels (bei Titeln vom Server die geladene Kopie), falls vorhanden.
    pub file: Option<PathBuf>,
    /// Titel vom Server: Client und Kennung des Titels.
    pub server: Option<(Arc<Client>, String)>,
}

/// Bild aus den Bytes einer Bilddatei, verkleinert; `None`, wenn es sich nicht lesen lässt.
pub fn decode(bytes: &[u8]) -> Option<egui::ColorImage> {
    let img = image::load_from_memory(bytes).ok()?;
    let img = if img.width().max(img.height()) > MAX_SIDE { img.thumbnail(MAX_SIDE, MAX_SIDE) } else { img };
    let rgba = img.to_rgba8();
    Some(egui::ColorImage::from_rgba_unmultiplied([rgba.width() as usize, rgba.height() as usize], rgba.as_raw()))
}

/// Das eingebettete Titelbild der Datei: bevorzugt „Front Cover“, sonst das erste Bild.
fn embedded(path: &Path) -> Option<Vec<u8>> {
    let tagged = lofty::read_from_path(path).ok()?;
    let mut tags = tagged.primary_tag().into_iter().chain(tagged.tags());
    let pictures: Vec<&lofty::picture::Picture> = tags.by_ref().flat_map(|t| t.pictures()).collect();
    let pick = pictures.iter().find(|p| p.pic_type() == PictureType::CoverFront).or_else(|| pictures.first())?;
    Some(pick.data().to_vec())
}

/// Eine Bilddatei im Ordner der Datei, z. B. `cover.jpg` oder `folder.png`.
fn in_folder(path: &Path) -> Option<Vec<u8>> {
    let dir = path.parent()?;
    let mut found: Vec<(usize, PathBuf)> = std::fs::read_dir(dir)
        .ok()?
        .flatten()
        .filter_map(|e| {
            let p = e.path();
            let ext = p.extension()?.to_str()?.to_lowercase();
            let stem = p.file_stem()?.to_str()?.to_lowercase();
            if !FOLDER_EXTENSIONS.contains(&ext.as_str()) {
                return None;
            }
            FOLDER_NAMES.iter().position(|n| *n == stem).map(|rank| (rank, p))
        })
        .collect();
    found.sort();
    std::fs::read(&found.first()?.1).ok()
}

/// Sucht das Cover (blockiert: im Thread aufrufen).
pub fn find(source: &Source) -> Option<egui::ColorImage> {
    if let Some(file) = &source.file {
        if let Some(img) = embedded(file).as_deref().and_then(decode) {
            return Some(img);
        }
        if let Some(img) = in_folder(file).as_deref().and_then(decode) {
            return Some(img);
        }
    }
    let (client, id) = source.server.as_ref()?;
    decode(&client.cover_art(id).ok()?)
}

/// Laufende Suche nach dem Cover eines Albums.
pub struct Job {
    result: Arc<Mutex<Option<Option<egui::ColorImage>>>>,
}

impl Job {
    pub fn start(source: Source) -> Self {
        let result = Arc::new(Mutex::new(None));
        let r = result.clone();
        std::thread::spawn(move || {
            let found = find(&source);
            *r.lock().unwrap() = Some(found);
        });
        Self { result }
    }

    /// `Some(..)`, sobald die Suche fertig ist (einmal); darin das Bild oder `None`, wenn es keins gibt.
    pub fn take(&self) -> Option<Option<egui::ColorImage>> {
        self.result.lock().unwrap().take()
    }
}

/// Angaben zum Album des laufenden Titels.
#[derive(Debug, Clone, Default, PartialEq)]
pub struct Summary {
    pub artist: Option<String>,
    pub album: Option<String>,
    pub year: Option<u32>,
    pub tracks: usize,
    pub seconds: f64,
}

/// Gruppe, unter der ein Titel zu seinem Album gehört: Albuminterpret, sonst Interpret, in Kleinschrift.
pub fn group_of(track: &Track, album_artist: Option<&str>) -> String {
    album_artist.or(track.artist.as_deref()).unwrap_or("").to_lowercase()
}

/// Fasst die Titel des Albums zusammen: Anzahl, Gesamtlänge und Jahr. `tracks` sind die Titel mit ihrer Gruppe
/// ([`group_of`]), die das Programm vom Album kennt (Bibliothek oder Warteschlange); doppelte Pfade zählen einmal, der
/// laufende Titel zählt immer mit.
pub fn summarize(current: &Track, album_artist: Option<&str>, tracks: &[(&Track, String)]) -> Summary {
    let group = group_of(current, album_artist);
    let album = current.album.as_deref().map(str::to_lowercase);
    // Derselbe Titel kann aus Bibliothek und Warteschlange (oder aus zwei Ordnern) kommen, mit anderer Schreibweise des
    // Pfads: darum zählt er über Platte, Nummer und Titel, nur ohne Titel über den Pfad.
    let identity = |t: &Track| match &t.title {
        Some(title) => format!("{:?}|{:?}|{}", t.disc, t.track, title.to_lowercase()),
        None => t.path.display().to_string(),
    };
    let mut seen = std::collections::HashSet::new();
    let mut all: Vec<&Track> = Vec::new();
    seen.insert(identity(current));
    all.push(current);
    for (t, g) in tracks {
        if album.is_some() && t.album.as_deref().map(str::to_lowercase) == album && *g == group && seen.insert(identity(t)) {
            all.push(t);
        }
    }
    Summary {
        artist: album_artist.map(str::to_string).or_else(|| current.artist.clone()),
        album: current.album.clone(),
        year: all.iter().find_map(|t| t.year).or(current.year),
        tracks: all.len(),
        seconds: all.iter().filter_map(|t| t.duration_s).sum(),
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    fn track(path: &str, album: Option<&str>, year: Option<u32>, secs: f64) -> Track {
        Track {
            path: PathBuf::from(path),
            file_name: path.into(),
            title: Some(path.into()),
            artist: Some("A".into()),
            album: album.map(str::to_string),
            disc: None,
            track: None,
            genre: None,
            year,
            duration_s: Some(secs),
            remote: None,
        }
    }

    #[test]
    fn summary_counts_the_tracks_of_the_same_album() {
        let a = track("1.mp3", Some("Wild"), Some(2005), 100.0);
        let b = track("2.mp3", Some("wild"), Some(2005), 200.0);
        let c = track("3.mp3", Some("Other"), Some(1999), 50.0);
        let g = |t: &Track| (t.clone(), group_of(t, None));
        // Derselbe Titel unter anderem Pfad (Bibliothek gegen Warteschlange) zählt einmal
        let mut a2 = a.clone();
        a2.path = PathBuf::from("/anderer/Pfad/1.mp3");
        let owned = [g(&a), g(&b), g(&c), g(&a2)];
        let list: Vec<(&Track, String)> = owned.iter().map(|(t, g)| (t, g.clone())).collect();
        let s = summarize(&a, None, &list);
        assert_eq!((s.tracks, s.seconds, s.year), (2, 300.0, Some(2005)));
        assert_eq!(s.artist.as_deref(), Some("A"));
    }

    #[test]
    fn the_current_track_always_counts() {
        let a = track("1.mp3", Some("Wild"), None, 100.0);
        let s = summarize(&a, Some("Various"), &[]);
        assert_eq!((s.tracks, s.seconds), (1, 100.0));
        assert_eq!(s.artist.as_deref(), Some("Various"));
    }

    #[test]
    fn folder_cover_is_found_and_unreadable_images_are_ignored() {
        let dir = std::env::temp_dir().join(format!("tiu_cover_test_{}", std::process::id()));
        std::fs::create_dir_all(&dir).unwrap();
        let mut png = Vec::new();
        image::DynamicImage::new_rgba8(8, 4).write_to(&mut std::io::Cursor::new(&mut png), image::ImageFormat::Png).unwrap();
        std::fs::write(dir.join("Folder.PNG"), &png).unwrap();
        let img = find(&Source { file: Some(dir.join("song.mp3")), server: None }).expect("cover");
        assert_eq!(img.size(), [8, 4]);
        assert!(decode(b"kein Bild").is_none());
        std::fs::remove_dir_all(&dir).ok();
    }
}
