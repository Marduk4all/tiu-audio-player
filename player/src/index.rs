//! Die Bibliothek: ein Verzeichnis aller Titel unter den gewählten Ordnern, geordnet nach den Tags der Dateien
//! (Künstler → Album → Titel). Gehalten im Speicher, gemerkt in einer Textdatei; unveränderte Dateien werden beim
//! erneuten Einlesen nicht wieder geöffnet. Ohne Datenbank, ohne Oberfläche.

use std::collections::{BTreeMap, HashMap};
use std::path::{Path, PathBuf};
use std::sync::Arc;
use std::sync::atomic::{AtomicBool, AtomicUsize, Ordering};
use std::time::UNIX_EPOCH;

use lofty::prelude::*;
use lofty::tag::ItemKey;

use crate::browse::{self, MediaSource};
use crate::library::{read_track, sort_tracks, Track};

/// Ein Titel samt dem, was zum Wiedererkennen der unveränderten Datei nötig ist.
#[derive(Debug, Clone, PartialEq)]
pub struct Entry {
    pub track: Track,
    /// Albumkünstler: hält Sampler zusammen, wenn er gesetzt ist.
    pub album_artist: Option<String>,
    pub modified: u64,
    pub size: u64,
}

impl Entry {
    /// Unter diesem Namen steht der Titel in Spalte 1 (leer = ohne Angabe).
    fn artist(&self) -> &str {
        self.album_artist.as_deref().or(self.track.artist.as_deref()).unwrap_or("")
    }

    fn album(&self) -> &str {
        self.track.album.as_deref().unwrap_or("")
    }

    fn genre(&self) -> &str {
        self.track.genre.as_deref().unwrap_or("")
    }
}

#[derive(Debug, Clone, Default, PartialEq)]
pub struct Index {
    pub roots: Vec<PathBuf>,
    pub entries: Vec<Entry>,
}

fn stamp(path: &Path) -> (u64, u64) {
    let Ok(meta) = std::fs::metadata(path) else { return (0, 0) };
    let modified = meta.modified().ok().and_then(|m| m.duration_since(UNIX_EPOCH).ok()).map_or(0, |d| d.as_secs());
    (modified, meta.len())
}

fn read_entry(path: &Path, modified: u64, size: u64) -> Entry {
    let album_artist = lofty::read_from_path(path).ok().and_then(|f| {
        let tag = f.primary_tag().or_else(|| f.first_tag())?;
        let name = tag.get_string(ItemKey::AlbumArtist)?.trim().to_string();
        (!name.is_empty()).then_some(name)
    });
    Entry { track: read_track(path), album_artist, modified, size }
}

/// Liest alle Ordner neu ein. `old` erspart das Öffnen unveränderter Dateien, `seen` zählt für die Anzeige mit.
/// Ein nicht erreichbarer Ordner (abgezogene Platte, NAS offline) behält seine alten Einträge.
/// `None`, wenn abgebrochen wurde.
pub fn scan(roots: Vec<PathBuf>, old: &Index, cancel: &AtomicBool, seen: &AtomicUsize) -> Option<Index> {
    let known: HashMap<&Path, &Entry> = old.entries.iter().map(|e| (e.track.path.as_path(), e)).collect();
    let mut entries: BTreeMap<PathBuf, Entry> = BTreeMap::new();
    for root in &roots {
        if std::fs::read_dir(root).is_err() {
            entries.extend(old.entries.iter().filter(|e| e.track.path.starts_with(root)).map(|e| (e.track.path.clone(), e.clone())));
            continue;
        }
        for path in browse::audio_files(root, cancel) {
            if cancel.load(Ordering::Relaxed) {
                return None;
            }
            let (modified, size) = stamp(&path);
            let entry = match known.get(path.as_path()) {
                Some(e) if e.modified == modified && e.size == size => (*e).clone(),
                _ => read_entry(&path, modified, size),
            };
            entries.insert(path, entry);
            seen.fetch_add(1, Ordering::Relaxed);
        }
    }
    (!cancel.load(Ordering::Relaxed)).then(|| Index { roots, entries: entries.into_values().collect() })
}

// ---------------------------------------------------------------- Datei

fn escape(s: &str) -> String {
    s.replace('\\', "\\\\").replace('\t', "\\t").replace('\n', "\\n").replace('\r', "\\r")
}

fn unescape(s: &str) -> String {
    let mut out = String::new();
    let mut chars = s.chars();
    while let Some(c) = chars.next() {
        match (c, c == '\\') {
            (_, true) => match chars.next() {
                Some('t') => out.push('\t'),
                Some('n') => out.push('\n'),
                Some('r') => out.push('\r'),
                Some(other) => out.push(other),
                None => {}
            },
            (c, false) => out.push(c),
        }
    }
    out
}

impl Index {
    pub fn render(&self) -> String {
        let mut text = String::from("tiu-library 3\n");
        for r in &self.roots {
            text.push_str(&format!("R\t{}\n", escape(&r.to_string_lossy())));
        }
        let number = |n: Option<u32>| n.map(|n| n.to_string()).unwrap_or_default();
        for e in &self.entries {
            let t = &e.track;
            let word = |s: &Option<String>| escape(s.as_deref().unwrap_or(""));
            let fields = [
                escape(&t.path.to_string_lossy()),
                e.modified.to_string(),
                e.size.to_string(),
                word(&t.title),
                word(&t.artist),
                word(&e.album_artist),
                word(&t.album),
                number(t.disc),
                number(t.track),
                t.duration_s.map(|d| d.to_string()).unwrap_or_default(),
                word(&t.genre),
                number(t.year),
            ];
            text.push_str(&format!("T\t{}\n", fields.join("\t")));
        }
        text
    }

    /// Unbekannte oder beschädigte Zeilen werden übergangen.
    pub fn parse(text: &str) -> Self {
        let mut index = Index::default();
        // Die älteren Fassungen kannten kein Genre oder kein Jahr: ihre Einträge gelten als veraltet und werden beim nächsten Einlesen
        // neu gelesen
        let old = !text.starts_with("tiu-library 3");
        for line in text.lines() {
            let mut f: Vec<&str> = line.split('\t').collect();
            if f.first() == Some(&"T") && f.len() == 11 {
                f.push("");
            }
            if f.first() == Some(&"T") && f.len() == 12 {
                f.push("");
            }
            match f.as_slice() {
                ["R", root] => index.roots.push(PathBuf::from(unescape(root))),
                ["T", path, modified, size, title, artist, album_artist, album, disc, track, duration, genre, year] => {
                    let path = PathBuf::from(unescape(path));
                    let word = |s: &str| (!s.is_empty()).then(|| unescape(s));
                    let (Ok(modified), Ok(size)) = (modified.parse(), size.parse()) else { continue };
                    index.entries.push(Entry {
                        track: Track {
                            file_name: path.file_name().map(|n| n.to_string_lossy().into_owned()).unwrap_or_default(),
                            path,
                            title: word(title),
                            artist: word(artist),
                            album: word(album),
                            disc: disc.parse().ok(),
                            track: track.parse().ok(),
                            duration_s: duration.parse().ok(),
                            genre: word(genre),
                            year: year.parse().ok(),
                            remote: None,
                        },
                        album_artist: word(album_artist),
                        modified: if old { 0 } else { modified },
                        size,
                    });
                }
                _ => {}
            }
        }
        index
    }
}

// ---------------------------------------------------------------- Spalten

/// Die Bibliothek als Quelle für die drei Spalten. `unknown` steht für fehlende Angaben.
pub struct Library {
    pub index: Arc<Index>,
    pub unknown: String,
}

impl Library {
    fn label<'a>(&'a self, value: &'a str) -> &'a str {
        if value.is_empty() { &self.unknown } else { value }
    }

    /// Namen ohne Doppelte (Groß- und Kleinschreibung zählt nicht), alphabetisch.
    fn names<'a>(&self, values: impl Iterator<Item = &'a str>) -> Vec<String> {
        let mut names = BTreeMap::new();
        for v in values {
            let v = if v.is_empty() { self.unknown.as_str() } else { v };
            names.entry(v.to_lowercase()).or_insert_with(|| v.to_string());
        }
        names.into_values().collect()
    }

    /// Einträge eines Genres (`None` = alle) und Künstlers (`None` = alle).
    fn of_in<'a>(&'a self, genre: Option<&'a str>, group: Option<&'a str>) -> impl Iterator<Item = &'a Entry> {
        self.index.entries.iter().filter(move |e| {
            genre.is_none_or(|g| self.label(e.genre()).to_lowercase() == g.to_lowercase())
                && group.is_none_or(|g| self.label(e.artist()).to_lowercase() == g.to_lowercase())
        })
    }
}

impl MediaSource for Library {
    fn locate(&self, path: &Path) -> Option<(Option<String>, Option<String>)> {
        let entry = self.index.entries.iter().find(|e| e.track.path == path)?;
        // In der Schreibweise, in der die Spalten den Namen zeigen
        let shown = |names: Vec<String>, value: &str| names.into_iter().find(|n| n.to_lowercase() == self.label(value).to_lowercase());
        let artist = shown(self.groups(), entry.artist());
        let album = shown(self.subgroups(artist.as_deref()), entry.album());
        Some((artist, album))
    }

    fn groups(&self) -> Vec<String> {
        self.groups_in(None)
    }

    fn subgroups(&self, group: Option<&str>) -> Vec<String> {
        self.subgroups_in(None, group)
    }

    fn tracks(&self, group: Option<&str>, sub: Option<&str>, cancel: &AtomicBool) -> Vec<Track> {
        self.tracks_in(None, group, sub, cancel)
    }

    fn genres(&self) -> Vec<String> {
        self.names(self.index.entries.iter().map(Entry::genre))
    }

    fn groups_in(&self, genre: Option<&str>) -> Vec<String> {
        self.names(self.of_in(genre, None).map(Entry::artist))
    }

    fn subgroups_in(&self, genre: Option<&str>, group: Option<&str>) -> Vec<String> {
        self.names(self.of_in(genre, group).map(Entry::album))
    }

    fn tracks_in(&self, genre: Option<&str>, group: Option<&str>, sub: Option<&str>, _cancel: &AtomicBool) -> Vec<Track> {
        let chosen: Vec<&Entry> = self.of_in(genre, group).filter(|e| sub.is_none_or(|s| self.label(e.album()).to_lowercase() == s.to_lowercase())).collect();
        // Nach Künstler, darin wie die Titelliste (Album, CD, Nummer)
        let mut by_artist: BTreeMap<String, Vec<Track>> = BTreeMap::new();
        for e in chosen {
            by_artist.entry(e.artist().to_lowercase()).or_default().push(e.track.clone());
        }
        by_artist
            .into_values()
            .flat_map(|mut tracks| {
                sort_tracks(&mut tracks);
                tracks
            })
            .collect()
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    fn entry(path: &str, artist: Option<&str>, album_artist: Option<&str>, album: Option<&str>, number: u32) -> Entry {
        let track = Track { path: path.into(), file_name: path.into(), title: Some(path.into()), artist: artist.map(Into::into), album: album.map(Into::into), disc: None, track: Some(number), genre: None, year: None, duration_s: Some(1.5), remote: None };
        Entry { track, album_artist: album_artist.map(Into::into), modified: 7, size: 9 }
    }

    fn library() -> Library {
        let entries = vec![
            entry("b2", Some("Miles"), None, Some("Blue"), 2),
            entry("b1", Some("miles"), None, Some("Blue"), 1),
            entry("s1", Some("Gast"), Some("Sampler"), Some("Mix"), 1),
            entry("x", None, None, None, 1),
        ];
        Library { index: Arc::new(Index { roots: vec!["/musik".into()], entries }), unknown: "Unbekannt".into() }
    }

    #[test]
    fn columns_follow_artist_and_album_tags() {
        let lib = library();
        let go = AtomicBool::new(false);
        let names = |v: Vec<Track>| v.into_iter().map(|t| t.file_name).collect::<Vec<_>>();
        assert_eq!(lib.groups(), ["Miles", "Sampler", "Unbekannt"]);
        assert_eq!(lib.subgroups(Some("Miles")), ["Blue"]);
        assert_eq!(lib.subgroups(None), ["Blue", "Mix", "Unbekannt"]);
        assert_eq!(names(lib.tracks(Some("Miles"), Some("Blue"), &go)), ["b1", "b2"]);
        assert_eq!(names(lib.tracks(Some("Unbekannt"), None, &go)), ["x"]);
        assert_eq!(names(lib.tracks(None, None, &go)), ["x", "b1", "b2", "s1"]);
        // Auch bei abweichender Schreibweise: der Name, den die Spalte zeigt
        assert_eq!(lib.locate(Path::new("b1")), Some((Some("Miles".into()), Some("Blue".into()))));
        assert_eq!(lib.locate(Path::new("fehlt")), None);
    }

    #[test]
    fn genres_are_a_column_in_front_and_old_files_get_read_again() {
        let mut lib = library();
        let tag = |lib: &mut Library, i: usize, g: &str| Arc::get_mut(&mut lib.index).unwrap().entries[i].track.genre = Some(g.into());
        tag(&mut lib, 0, "Jazz");
        tag(&mut lib, 1, "jazz");
        tag(&mut lib, 2, "Pop");
        let go = AtomicBool::new(false);
        assert_eq!(lib.genres(), ["Jazz", "Pop", "Unbekannt"]);
        assert_eq!(lib.groups_in(Some("Jazz")), ["Miles"]);
        assert_eq!(lib.groups_in(Some("Pop")), ["Sampler"]);
        assert_eq!(lib.subgroups_in(Some("Jazz"), None), ["Blue"]);
        assert_eq!(lib.tracks_in(Some("Jazz"), Some("Miles"), None, &go).len(), 2);
        assert!(lib.tracks_in(Some("Pop"), Some("Miles"), None, &go).is_empty());
        // Das Genre bleibt in der Datei; eine Datei der älteren Fassung hat keins und gilt als veraltet
        let again = Index::parse(&lib.index.render());
        assert_eq!(again, *lib.index);
        let mut dated = (*lib.index).clone();
        dated.entries[0].track.year = Some(1971);
        assert_eq!(Index::parse(&dated.render()).entries[0].track.year, Some(1971), "das Jahr bleibt in der Datei");
        let old = "tiu-library 1\nT\tp\t5\t6\tTitel\tKünstler\t\tAlbum\t\t3\t1.5\n";
        let parsed = Index::parse(old);
        assert_eq!((parsed.entries[0].modified, parsed.entries[0].track.genre.clone()), (0, None));
    }

    #[test]
    fn the_file_round_trips_odd_characters_and_skips_garbage() {
        let mut index = (*library().index).clone();
        index.entries[0].track.title = Some("Tab\there \\ und\nZeile".into());
        let text = index.render() + "T\tkaputt\nirgendwas\n";
        assert_eq!(Index::parse(&text), index);
    }

    #[test]
    fn a_rescan_keeps_unchanged_files_and_an_unreachable_folder() {
        let root = std::env::temp_dir().join(format!("tiu-index-{}", std::process::id()));
        std::fs::create_dir_all(root.join("sub")).unwrap();
        std::fs::write(root.join("sub/a.mp3"), b"").unwrap();
        let (go, seen) = (AtomicBool::new(false), AtomicUsize::new(0));
        let first = scan(vec![root.clone()], &Index::default(), &go, &seen).unwrap();
        assert_eq!((first.entries.len(), seen.load(Ordering::Relaxed)), (1, 1));
        // Unverändert: der gemerkte Eintrag wird übernommen, ohne die Datei zu lesen
        let mut marked = first.clone();
        marked.entries[0].track.artist = Some("gemerkt".into());
        assert_eq!(scan(vec![root.clone()], &marked, &go, &seen).unwrap(), marked);
        std::fs::write(root.join("sub/a.mp3"), b"neu").unwrap();
        assert_eq!(scan(vec![root.clone()], &marked, &go, &seen).unwrap().entries[0].track.artist, None);
        std::fs::remove_dir_all(&root).unwrap();
        assert_eq!(scan(vec![root.clone()], &marked, &go, &seen).unwrap(), marked);
        assert!(scan(vec![root], &marked, &AtomicBool::new(true), &seen).is_none());
    }
}
