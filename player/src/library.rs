//! Ordner einlesen, ID3-Tags lesen und die Titelliste sortieren.

use std::cmp::Ordering;
use std::path::{Path, PathBuf};

use lofty::prelude::*;

/// Ein Titel auf einem Subsonic-Server: Kennung und Dateiendung, damit der Titel geladen werden kann.
#[derive(Debug, Clone, PartialEq)]
pub struct Remote {
    pub id: String,
    pub suffix: String,
    /// Datenrate in kbit/s, wenn der Server sie nennt.
    pub bitrate: Option<u32>,
    /// Anzahl der Kanäle, wenn der Server sie nennt.
    pub channels: Option<u8>,
}

#[derive(Debug, Clone, PartialEq)]
pub struct Track {
    pub path: PathBuf,
    pub file_name: String,
    pub title: Option<String>,
    pub artist: Option<String>,
    pub album: Option<String>,
    pub disc: Option<u32>,
    pub track: Option<u32>,
    /// Genre laut Tag, falls bekannt.
    pub genre: Option<String>,
    /// Erscheinungsjahr laut Tag, falls bekannt.
    pub year: Option<u32>,
    /// Laufzeit laut Dateikopf (Sekunden), falls bekannt.
    pub duration_s: Option<f64>,
    /// Gesetzt bei Titeln vom Server; `path` ist dann nur eine Kennung, keine Datei.
    pub remote: Option<Remote>,
}

/// Dateiendungen, die der Player öffnet (symphonia: MP3, AAC/ALAC in M4A, FLAC, Ogg Vorbis, WAV, AIFF).
pub const EXTENSIONS: &[&str] = &["mp3", "m4a", "mp4", "aac", "alac", "flac", "ogg", "oga", "wav", "wave", "aif", "aiff", "aifc"];

/// Hat die Datei eine Endung, die wir abspielen können?
pub fn is_audio_file(path: &Path) -> bool {
    path.extension().and_then(|e| e.to_str()).is_some_and(|e| EXTENSIONS.iter().any(|x| e.eq_ignore_ascii_case(x)))
}

impl Track {
    /// Ohne Titel-Tag wird der Dateiname angezeigt, ohne die Endung eines Audioformats.
    pub fn display_title(&self) -> &str {
        self.title.as_deref().unwrap_or_else(|| without_extension(&self.file_name))
    }

    /// Dateien ohne Titel-Tag gelten als „fehlende Tags“ und stehen am Ende.
    pub fn is_tagged(&self) -> bool {
        self.title.is_some()
    }
}

/// Dateiname ohne die Endung, wenn es die eines Audioformats ist („01 Lied.flac“ → „01 Lied“).
fn without_extension(name: &str) -> &str {
    match name.rsplit_once('.') {
        Some((stem, ext)) if !stem.is_empty() && EXTENSIONS.iter().any(|x| ext.eq_ignore_ascii_case(x)) => stem,
        _ => name,
    }
}

/// Vergleicht Texte so, dass Zahlen als Zahlen gelten („2“ vor „10“), Buchstaben ohne Groß-/Kleinschreibung.
pub fn natural_cmp(a: &str, b: &str) -> Ordering {
    let (mut a, mut b) = (a.chars().peekable(), b.chars().peekable());
    loop {
        match (a.peek().copied(), b.peek().copied()) {
            (None, None) => return Ordering::Equal,
            (None, Some(_)) => return Ordering::Less,
            (Some(_), None) => return Ordering::Greater,
            (Some(x), Some(y)) if x.is_ascii_digit() && y.is_ascii_digit() => {
                let mut number = |it: &mut std::iter::Peekable<std::str::Chars>| {
                    let mut digits = String::new();
                    while let Some(c) = it.next_if(char::is_ascii_digit) {
                        digits.push(c);
                    }
                    let trimmed = digits.trim_start_matches('0').to_string();
                    trimmed
                };
                let (na, nb) = (number(&mut a), number(&mut b));
                let order = na.len().cmp(&nb.len()).then_with(|| na.cmp(&nb));
                if order != Ordering::Equal {
                    return order;
                }
            }
            (Some(x), Some(y)) => {
                let order = x.to_lowercase().cmp(y.to_lowercase());
                if order != Ordering::Equal {
                    return order;
                }
                a.next();
                b.next();
            }
        }
    }
}

fn clean(s: Option<impl AsRef<str>>) -> Option<String> {
    let s = s?.as_ref().trim().to_string();
    (!s.is_empty()).then_some(s)
}

/// Liest die Tags einer Datei. Fehlende oder defekte Tags ergeben `None`-Felder.
pub fn read_track(path: &Path) -> Track {
    let file_name = path
        .file_name()
        .map(|n| n.to_string_lossy().into_owned())
        .unwrap_or_default();
    let mut track = Track {
        path: path.to_path_buf(),
        file_name,
        title: None,
        artist: None,
        album: None,
        disc: None,
        track: None,
        duration_s: None,
        genre: None,
        year: None,
        remote: None,
    };
    if let Ok(tagged) = lofty::read_from_path(path) {
        let d = tagged.properties().duration().as_secs_f64();
        track.duration_s = (d > 0.0).then_some(d);
        if let Some(tag) = tagged.primary_tag().or_else(|| tagged.first_tag()) {
            track.title = clean(tag.title());
            track.artist = clean(tag.artist());
            track.album = clean(tag.album());
            track.disc = tag.disk();
            track.track = tag.track();
            track.genre = clean(tag.genre());
            track.year = tag.date().map(|d| u32::from(d.year)).filter(|y| *y > 0);
        }
    }
    track
}

/// Liest alle unterstützten Audiodateien direkt im Ordner (keine Unterordner) und sortiert sie.
pub fn scan_folder(dir: &Path) -> std::io::Result<Vec<Track>> {
    let mut tracks = Vec::new();
    for entry in std::fs::read_dir(dir)? {
        let path = entry?.path();
        let name = path.file_name().map(|n| n.to_string_lossy().into_owned());
        let hidden = name.as_deref().is_some_and(|n| n.starts_with('.'));
        if path.is_file() && is_audio_file(&path) && !hidden {
            tracks.push(read_track(&path));
        }
    }
    sort_tracks(&mut tracks);
    Ok(tracks)
}

fn compare(a: &Track, b: &Track) -> Ordering {
    // Getaggte Titel zuerst, Dateien ohne Tags ans Ende.
    b.is_tagged()
        .cmp(&a.is_tagged())
        .then_with(|| {
            let album = |t: &Track| t.album.as_deref().unwrap_or("").to_lowercase();
            album(a).cmp(&album(b))
        })
        // Zahlen werden als Zahlen verglichen (2 vor 10); fehlende Nummern zuletzt.
        .then_with(|| a.disc.unwrap_or(1).cmp(&b.disc.unwrap_or(1)))
        .then_with(|| a.track.unwrap_or(u32::MAX).cmp(&b.track.unwrap_or(u32::MAX)))
        .then_with(|| natural_cmp(a.display_title(), b.display_title()))
        .then_with(|| natural_cmp(&a.file_name, &b.file_name))
}

pub fn sort_tracks(tracks: &mut [Track]) {
    tracks.sort_by(compare);
}

#[cfg(test)]
mod tests {
    use super::*;

    fn t(file: &str, title: Option<&str>, album: Option<&str>, disc: Option<u32>, track: Option<u32>) -> Track {
        Track {
            path: PathBuf::from(file),
            file_name: file.to_string(),
            title: title.map(String::from),
            artist: None,
            album: album.map(String::from),
            disc,
            track,
            duration_s: None,
            genre: None,
            year: None,
        remote: None,
        }
    }

    fn files(v: &[Track]) -> Vec<&str> {
        v.iter().map(|t| t.file_name.as_str()).collect()
    }

    #[test]
    fn track_numbers_compare_as_numbers() {
        let mut v = vec![
            t("c.mp3", Some("C"), Some("A"), Some(1), Some(10)),
            t("b.mp3", Some("B"), Some("A"), Some(1), Some(2)),
            t("a.mp3", Some("A"), Some("A"), Some(1), Some(1)),
        ];
        sort_tracks(&mut v);
        assert_eq!(files(&v), ["a.mp3", "b.mp3", "c.mp3"]);
    }

    #[test]
    fn disc_comes_before_track() {
        let mut v = vec![
            t("d2t1.mp3", Some("X"), Some("A"), Some(2), Some(1)),
            t("d1t9.mp3", Some("Y"), Some("A"), Some(1), Some(9)),
        ];
        sort_tracks(&mut v);
        assert_eq!(files(&v), ["d1t9.mp3", "d2t1.mp3"]);
    }

    #[test]
    fn numbers_in_names_sort_as_numbers() {
        let mut names = ["10 Zehn", "2 Zwei", "1 Eins", "12 Zwölf", "11 Elf", "02b"];
        names.sort_by(|a, b| natural_cmp(a, b));
        assert_eq!(names, ["1 Eins", "2 Zwei", "02b", "10 Zehn", "11 Elf", "12 Zwölf"]);
        assert_eq!(without_extension("01 Lied.FLAC"), "01 Lied");
        assert_eq!(without_extension("Lied v1.5"), "Lied v1.5");
    }

    #[test]
    fn albums_sorted_case_insensitive_then_tracks() {
        let mut v = vec![
            t("b1.mp3", Some("b1"), Some("beta"), None, Some(1)),
            t("a2.mp3", Some("a2"), Some("Alpha"), None, Some(2)),
            t("a1.mp3", Some("a1"), Some("alpha"), None, Some(1)),
        ];
        sort_tracks(&mut v);
        assert_eq!(files(&v), ["a1.mp3", "a2.mp3", "b1.mp3"]);
    }

    #[test]
    fn untagged_files_go_last_and_show_file_name() {
        let mut v = vec![
            t("zzz.mp3", None, None, None, None),
            t("a.mp3", Some("A"), Some("A"), None, Some(1)),
            t("aaa.mp3", None, None, None, None),
        ];
        sort_tracks(&mut v);
        assert_eq!(files(&v), ["a.mp3", "aaa.mp3", "zzz.mp3"]);
        assert_eq!(v[1].display_title(), "aaa");
    }

    #[test]
    fn ties_resolved_by_title_then_file_name() {
        let mut v = vec![
            t("2.mp3", Some("Same"), Some("A"), None, Some(1)),
            t("1.mp3", Some("Same"), Some("A"), None, Some(1)),
            t("0.mp3", Some("Abc"), Some("A"), None, Some(1)),
        ];
        sort_tracks(&mut v);
        assert_eq!(files(&v), ["0.mp3", "1.mp3", "2.mp3"]);
    }

    #[test]
    fn recognizes_audio_extensions_case_insensitively() {
        for ok in ["a.mp3", "b.M4A", "c.flac", "d.Ogg", "e.WAV", "f.aiff", "g.aif"] {
            assert!(is_audio_file(Path::new(ok)), "{ok}");
        }
        for no in ["a.txt", "b", "c.jpg", "d.mp3.bak"] {
            assert!(!is_audio_file(Path::new(no)), "{no}");
        }
    }

    /// Echte Dateien mit ID3-Tags (benötigt ffmpeg, sonst übersprungen).
    #[test]
    fn scans_real_folder_in_album_order() {
        use std::process::Command;
        let dir = std::env::temp_dir().join("tube-player-library-test");
        let _ = std::fs::remove_dir_all(&dir);
        std::fs::create_dir_all(&dir).unwrap();

        let make = |file: &str, meta: &[&str]| -> bool {
            let mut cmd = Command::new("ffmpeg");
            cmd.args(["-y", "-loglevel", "error", "-f", "lavfi", "-i", "anullsrc=r=44100:cl=mono", "-t", "0.2"]);
            for m in meta {
                cmd.args(["-metadata", m]);
            }
            cmd.arg(dir.join(file)).status().map(|s| s.success()).unwrap_or(false)
        };
        if !make("x_untagged.mp3", &[]) {
            eprintln!("ffmpeg fehlt – Test übersprungen");
            return;
        }
        make("a10.mp3", &["title=Zehn", "album=Album", "track=10", "disc=1"]);
        make("b02.mp3", &["title=Zwei", "album=Album", "track=2", "disc=1"]);
        make("c_cd2.mp3", &["title=Eins auf CD 2", "album=Album", "track=1", "disc=2"]);
        make("d01.mp3", &["title=Eins", "album=Album", "track=1", "disc=1"]);
        make("._a10.mp3", &["title=Versteckt", "album=Album", "track=3"]);
        std::fs::write(dir.join("notiz.txt"), "kein mp3").unwrap();
        std::fs::create_dir_all(dir.join("unterordner")).unwrap();
        std::fs::copy(dir.join("a10.mp3"), dir.join("unterordner").join("tief.mp3")).unwrap();

        let tracks = scan_folder(&dir).unwrap();
        let titles: Vec<&str> = tracks.iter().map(|t| t.display_title()).collect();
        assert_eq!(titles, ["Eins", "Zwei", "Zehn", "Eins auf CD 2", "x_untagged"]);
        assert_eq!(tracks[2].track, Some(10));
        assert_eq!(tracks[3].disc, Some(2));
        assert!(!tracks[4].is_tagged());
    }
}
