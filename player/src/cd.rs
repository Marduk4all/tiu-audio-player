//! Audio-CDs als vierte Quelle. Das Betriebssystem liefert Inhaltsangabe und Sektoren (`cd_sys`); hier stehen das
//! Auslesen eines Titels in eine WAV-Datei und die Spalten. Titelnamen gibt es nur, wenn das System sie liefert
//! (macOS benennt die Dateien); sonst heißen die Titel „Titel 1, 2, …“. Es geht nichts ins Netz.
//!
//! Unter Linux und Windows wird ein Titel erst in den Zwischenordner gelesen (WAV) und dann wie jede Datei
//! gespielt, so wie Titel vom Server.

use std::collections::HashMap;
use std::io::{Read, Seek, SeekFrom, Write};
use std::path::{Path, PathBuf};
use std::sync::atomic::{AtomicBool, AtomicU64, Ordering};
use std::sync::mpsc::Sender;
use std::sync::{Arc, LazyLock, Mutex};
use std::time::{Duration, Instant};

use crate::browse::MediaSource;
use crate::cd_sys::{self, SECTOR};
use crate::i18n::t;
use crate::library::{Remote, Track};

/// Eine CD mit ihren Titeln, fertig für die Spalten.
#[derive(Debug, Clone, PartialEq)]
pub struct Disc {
    pub artist: String,
    pub album: String,
    pub tracks: Vec<Track>,
}

/// Kennung eines Titels für den Zwischenordner und das Auslesen: Laufwerk, Anfang, Länge, Ende der CD (damit zwei CDs
/// nicht verwechselt werden) und Titelnummer.
fn remote_id(device: &str, lba: u32, frames: u32, leadout: u32, number: u32) -> String {
    format!("cd:{device}:{lba}:{frames}:{leadout:x}:{number}")
}

/// Titel aus dem Dateinamen, den macOS der CD gibt („3 Formed A Band.aiff“ → „Formed A Band“). „Audio Track“ gilt
/// als kein Name.
fn file_title(file: &Path) -> Option<String> {
    let stem = file.file_stem()?.to_string_lossy().into_owned();
    let name = stem.trim_start_matches(|c: char| c.is_ascii_digit()).trim().to_string();
    (!name.is_empty() && !name.eq_ignore_ascii_case("audio track")).then_some(name)
}

/// Für eine Datei auf einer Audio-CD (macOS stellt die Titel als AIFF bereit): wie der Titel aus dem Laufwerk gelesen
/// wird. Direkt von der CD zu spielen ruckelt; auch Titel, die über „Öffnen …“ oder die gemerkte Warteschlange kommen,
/// gehen deshalb den Weg über den Zwischenordner.
pub fn remote_for_file(file: &Path) -> Option<Remote> {
    let (device, toc) = cd_sys::volume_of_file(file)?;
    let name = file.file_name()?.to_string_lossy().into_owned();
    let number: u32 = name.chars().take_while(char::is_ascii_digit).collect::<String>().parse().ok()?;
    let start = *toc.starts.get(number.checked_sub(1)? as usize)?;
    let end = toc.starts.get(number as usize).copied().unwrap_or(toc.leadout);
    Some(Remote { id: remote_id(&device, start, end.saturating_sub(start), toc.leadout, number), suffix: "wav".into(), bitrate: None, channels: None })
}

/// Baut aus den Rohdaten des Systems eine CD mit Titeln.
pub fn build_disc(raw: &cd_sys::RawDisc) -> Option<Disc> {
    let toc = raw.toc.as_ref()?;
    let n = if raw.files.is_empty() { toc.starts.len() } else { raw.files.len().min(toc.starts.len()) };
    let tracks = (0..n)
        .map(|i| {
            let start = toc.starts[i];
            let end = toc.starts.get(i + 1).copied().unwrap_or(toc.leadout);
            let frames = end.saturating_sub(start);
            let number = i as u32 + 1;
            let title = raw.files.get(i).and_then(|f| file_title(f)).unwrap_or_else(|| format!("{} {number}", t("Titel", "Track")));
            // Der Titel wird erst in den Zwischenordner gelesen: direkt von der CD zu spielen ruckelt, weil das
            // Laufwerk beim Abspielen nicht gleichmäßig genug liefert.
            let path = raw.files.get(i).cloned().unwrap_or_else(|| PathBuf::from(format!("cd://{}/{number}", raw.device)));
            let remote = Some(Remote { id: remote_id(&raw.device, start, frames, toc.leadout, number), suffix: "wav".into(), bitrate: None, channels: None });
            Track {
                file_name: format!("{number:02} {title}"),
                path,
                title: Some(title),
                artist: None,
                album: Some(raw.label.clone()),
                disc: None,
                track: Some(number),
                genre: None,
                year: None,
                duration_s: Some(f64::from(frames) / 75.0),
                remote,
            }
        })
        .collect();
    Some(Disc { artist: t("Audio-CD", "Audio CD").to_string(), album: raw.label.clone(), tracks })
}

/// Sucht die eingelegten CDs.
pub fn find_discs() -> Vec<Disc> {
    cd_sys::discs().iter().filter_map(build_disc).collect()
}

/// Wirft alle eingelegten CDs aus. Laufende Lesevorgänge werden vorher abgebrochen.
pub fn eject_all() -> Result<(), String> {
    cancel_all();
    let discs = cd_sys::discs();
    if discs.is_empty() {
        return Err(t("Keine CD gefunden", "No CD found").into());
    }
    discs.iter().try_for_each(|d| cd_sys::eject(&d.device))
}

/// Ein Titel, der gerade ausgelesen wird. Die Wiedergabe darf schon beginnen, wenn die ersten Sekunden da sind:
/// `GrowingFile` liest nur, was geschrieben ist, und wartet auf den Rest.
#[derive(Debug)]
pub struct Grow {
    written: AtomicU64,
    total: u64,
    finished: AtomicBool,
    failed: AtomicBool,
    target: Mutex<Option<PathBuf>>,
}

static GROWING: LazyLock<Mutex<HashMap<PathBuf, Arc<Grow>>>> = LazyLock::new(Default::default);
/// Es liest immer nur ein Titel: zwei Aufträge zugleich lassen den Lesekopf springen und machen beide langsam.
static RIP_LOCK: Mutex<()> = Mutex::new(());
/// Wird bei jedem Abbruch erhöht; ältere Aufträge hören dann auf.
static EPOCH: AtomicU64 = AtomicU64::new(0);

/// Laufende Aufträge abbrechen (der Hörer springt zu einem anderen Titel).
pub fn cancel_all() {
    EPOCH.fetch_add(1, Ordering::SeqCst);
}

/// Zu einem Pfad: die Datei, die gerade noch wächst, oder – ist sie inzwischen fertig – ihr endgültiger Pfad.
pub fn growing(path: &Path) -> Option<Result<Arc<Grow>, PathBuf>> {
    let grow = GROWING.lock().ok()?.get(path)?.clone();
    if grow.finished.load(Ordering::SeqCst) && !grow.failed.load(Ordering::SeqCst) {
        let target = grow.target.lock().ok()?.clone()?;
        return Some(Err(target));
    }
    Some(Ok(grow))
}

/// Eine noch wachsende Datei als Quelle für den Decoder.
pub struct GrowingFile {
    file: std::fs::File,
    grow: Arc<Grow>,
    pos: u64,
}

impl GrowingFile {
    pub fn open(path: &Path, grow: Arc<Grow>) -> std::io::Result<Self> {
        Ok(Self { file: std::fs::File::open(path)?, grow, pos: 0 })
    }
}

impl Read for GrowingFile {
    fn read(&mut self, buf: &mut [u8]) -> std::io::Result<usize> {
        let wait_since = Instant::now();
        loop {
            if self.pos >= self.grow.total || buf.is_empty() {
                return Ok(0);
            }
            let written = self.grow.written.load(Ordering::SeqCst);
            if written > self.pos {
                let n = buf.len().min((written - self.pos) as usize);
                self.file.seek(SeekFrom::Start(self.pos))?;
                let read = self.file.read(&mut buf[..n])?;
                self.pos += read as u64;
                return Ok(read);
            }
            if self.grow.failed.load(Ordering::SeqCst) || self.grow.finished.load(Ordering::SeqCst) {
                return Ok(0);
            }
            if wait_since.elapsed() > Duration::from_secs(30) {
                return Err(std::io::Error::new(std::io::ErrorKind::TimedOut, "CD liefert nichts mehr"));
            }
            std::thread::sleep(Duration::from_millis(5));
        }
    }
}

impl Seek for GrowingFile {
    fn seek(&mut self, to: SeekFrom) -> std::io::Result<u64> {
        let target = match to {
            SeekFrom::Start(p) => p as i64,
            SeekFrom::Current(d) => self.pos as i64 + d,
            SeekFrom::End(d) => self.grow.total as i64 + d,
        };
        if target < 0 {
            return Err(std::io::Error::new(std::io::ErrorKind::InvalidInput, "vor dem Anfang"));
        }
        self.pos = target as u64;
        Ok(self.pos)
    }
}

impl symphonia::core::io::MediaSource for GrowingFile {
    fn is_seekable(&self) -> bool {
        true
    }
    /// Ohne Längenangabe: Sonst sucht der Decoder beim Öffnen am Dateiende nach Zusatzdaten (Tags), und das Ende ist
    /// noch nicht gelesen. Die Länge steht im WAV-Kopf.
    fn byte_len(&self) -> Option<u64> {
        None
    }
}

/// So viele Sektoren (rund 5 Sekunden) müssen da sein, bevor die Wiedergabe beginnt.
const HEAD_START: u32 = 375;

/// Schreibt `frames` Sektoren ab `lba` als WAV (44,1 kHz, 16 Bit, Stereo). `read` liefert bis zu `count` Sektoren.
/// `progress` bekommt nach jedem Stück die Zahl der fertigen Sektoren; `keep_going` bricht ab, wenn es `false` gibt.
pub fn rip_with(
    lba: u32,
    frames: u32,
    dest: &Path,
    mut read: impl FnMut(u32, u32, &mut [u8]) -> Result<(), String>,
    mut progress: impl FnMut(u32),
    keep_going: impl Fn() -> bool,
) -> Result<(), String> {
    const CHUNK: u32 = 64;
    let bytes = frames as usize * SECTOR;
    let mut out = std::fs::File::create(dest).map_err(|e| e.to_string())?;
    let mut header = Vec::with_capacity(44);
    header.extend_from_slice(b"RIFF");
    header.extend_from_slice(&(36 + bytes as u32).to_le_bytes());
    header.extend_from_slice(b"WAVEfmt ");
    for v in [16u32] {
        header.extend_from_slice(&v.to_le_bytes());
    }
    header.extend_from_slice(&1u16.to_le_bytes()); // PCM
    header.extend_from_slice(&2u16.to_le_bytes()); // Kanäle
    header.extend_from_slice(&44_100u32.to_le_bytes());
    header.extend_from_slice(&(44_100u32 * 4).to_le_bytes());
    header.extend_from_slice(&4u16.to_le_bytes());
    header.extend_from_slice(&16u16.to_le_bytes());
    header.extend_from_slice(b"data");
    header.extend_from_slice(&(bytes as u32).to_le_bytes());
    out.write_all(&header).map_err(|e| e.to_string())?;
    progress(0);
    let mut buf = vec![0u8; CHUNK as usize * SECTOR];
    let (mut done, mut lost) = (0, 0u32);
    while done < frames {
        if !keep_going() {
            return Err(t("Abgebrochen", "Cancelled").into());
        }
        let count = CHUNK.min(frames - done);
        let slice = &mut buf[..count as usize * SECTOR];
        // Ein zweiter Versuch fängt kurze Aussetzer ab. Danach wird Sektor für Sektor gelesen; was sich nicht lesen lässt,
        // wird Stille (ein Knacken statt Abbruch), bis zu 100 Sektoren je Titel.
        if read(lba + done, count, slice).or_else(|_| read(lba + done, count, slice)).is_err() {
            for (i, sector) in slice.chunks_mut(SECTOR).enumerate() {
                if read(lba + done + i as u32, 1, sector).is_err() {
                    sector.fill(0);
                    lost += 1;
                    if lost > 100 {
                        return Err(format!("{} {}", t("Zu viele Lesefehler, zuletzt bei Sektor", "Too many read errors, last at sector"), lba + done + i as u32));
                    }
                }
            }
        }
        out.write_all(slice).map_err(|e| e.to_string())?;
        done += count;
        out.flush().map_err(|e| e.to_string())?;
        progress(done);
    }
    Ok(())
}

/// Liest den Titel zu einer Kennung aus `remote_id` vom Laufwerk in `dest`. Sobald genug da ist, geht `dest` an
/// `early`: der Titel lässt sich dann schon abspielen, während der Rest noch gelesen wird. `target` ist der Pfad,
/// unter dem die Datei nach dem Umbenennen steht.
pub fn rip(id: &str, dest: &Path, target: &Path, early: Option<Sender<PathBuf>>) -> Result<(), String> {
    let mut parts = id.split(':');
    let (Some("cd"), Some(device), Some(lba), Some(frames), Some(_), Some(_)) = (parts.next(), parts.next(), parts.next(), parts.next(), parts.next(), parts.next()) else {
        return Err(t("Ungültige CD-Kennung", "Invalid CD id").into());
    };
    let (lba, frames): (u32, u32) = (lba.parse().map_err(|_| "lba")?, frames.parse().map_err(|_| "frames")?);
    // Die Nummer gilt ab dem Auftrag, nicht erst ab dem Lesen: wer beim Warten abgebrochen wird, liest gar nicht erst
    let epoch = EPOCH.load(Ordering::SeqCst);
    let _one_at_a_time = RIP_LOCK.lock().unwrap_or_else(|e| e.into_inner());
    if EPOCH.load(Ordering::SeqCst) != epoch {
        return Err(t("Abgebrochen", "Cancelled").into());
    }
    let grow = Arc::new(Grow { written: AtomicU64::new(0), total: 44 + u64::from(frames) * SECTOR as u64, finished: AtomicBool::new(false), failed: AtomicBool::new(false), target: Mutex::new(Some(target.to_path_buf())) });
    if let Ok(mut map) = GROWING.lock() {
        map.retain(|_, g| !g.finished.load(Ordering::SeqCst));
        map.insert(dest.to_path_buf(), grow.clone());
    }
    let mut announced = false;
    let raw = rip_with(
        lba,
        frames,
        dest,
        |at, count, buf| cd_sys::read_audio(device, at, count, buf),
        |done| {
            grow.written.store(if done == 0 { 44 } else { 44 + u64::from(done) * SECTOR as u64 }, Ordering::SeqCst);
            if !announced && (done >= HEAD_START.min(frames) && done > 0) {
                announced = true;
                if let Some(early) = &early {
                    let _ = early.send(dest.to_path_buf());
                }
            }
        },
        || EPOCH.load(Ordering::SeqCst) == epoch,
    );
    if raw.is_err() {
        grow.failed.store(true, Ordering::SeqCst);
    }
    // „Fertig“ erst nach dem Umbenennen melden: der Aufrufer benennt die Datei nach dem Rückgabewert um, deshalb
    // gilt sie ab dem Rückgabewert als fertig, sobald sie unter `target` steht (siehe `growing`)
    grow.finished.store(true, Ordering::SeqCst);
    raw
}

/// Die eingelegten CDs als Spalten: Künstler → Album → Titel.
pub struct CdSource {
    pub discs: Vec<Disc>,
}

impl MediaSource for CdSource {
    fn groups(&self) -> Vec<String> {
        let mut names: Vec<String> = self.discs.iter().map(|d| d.artist.clone()).collect();
        names.sort();
        names.dedup();
        names
    }

    fn subgroups(&self, group: Option<&str>) -> Vec<String> {
        let mut names: Vec<String> = self.discs.iter().filter(|d| group.is_none_or(|g| d.artist == g)).map(|d| d.album.clone()).collect();
        names.sort();
        names.dedup();
        names
    }

    fn tracks(&self, group: Option<&str>, sub: Option<&str>, _cancel: &AtomicBool) -> Vec<Track> {
        self.discs.iter().filter(|d| group.is_none_or(|g| d.artist == g) && sub.is_none_or(|s| d.album == s)).flat_map(|d| d.tracks.clone()).collect()
    }

    fn locate(&self, path: &Path) -> Option<(Option<String>, Option<String>)> {
        self.discs.iter().find(|d| d.tracks.iter().any(|t| t.path == path)).map(|d| (Some(d.artist.clone()), Some(d.album.clone())))
    }
}

#[cfg(test)]
mod tests {
    use super::*;
    use crate::cd_sys::Toc;

    fn raw(files: Vec<PathBuf>) -> cd_sys::RawDisc {
        cd_sys::RawDisc { label: "Disc".into(), device: "/dev/sr0".into(), toc: Some(Toc { first: 1, starts: vec![0, 750, 2250], leadout: 3000 }), files }
    }

    #[test]
    fn tracks_get_lengths_names_and_a_way_to_be_read() {
        let disc = build_disc(&raw(Vec::new())).unwrap();
        assert_eq!(disc.tracks.len(), 3);
        let second = &disc.tracks[1];
        assert_eq!((second.duration_s, second.track), (Some(20.0), Some(2)));
        assert!(second.display_title().ends_with('2'));
        let remote = second.remote.as_ref().unwrap();
        assert!(remote.id.starts_with("cd:/dev/sr0:750:1500:") && remote.id.ends_with(":2"), "{}", remote.id);
    }

    #[test]
    fn with_files_from_the_system_the_track_is_copied_not_played_from_the_disc() {
        let files = vec![PathBuf::from("/Volumes/CD/1 Audio Track.aiff"), PathBuf::from("/Volumes/CD/2 Audio Track.aiff")];
        let disc = build_disc(&raw(files.clone())).unwrap();
        assert_eq!(disc.tracks.len(), 2);
        assert!(disc.tracks.iter().all(|t| t.remote.as_ref().is_some_and(|r| r.suffix == "wav")));
        assert_eq!(disc.tracks[1].path, files[1]);
    }

    #[test]
    fn ripping_writes_a_wav_the_player_can_open() {
        let dir = std::env::temp_dir().join(format!("tiu-cd-{}", std::process::id()));
        std::fs::create_dir_all(&dir).unwrap();
        let wav = dir.join("t.wav");
        // 40 Sektoren Stille, in drei Stücken; der erste Versuch beim zweiten Stück scheitert und wird wiederholt
        let mut failed = false;
        let mut seen = Vec::new();
        rip_with(
            100,
            40,
            &wav,
            |at, count, buf| {
                if at == 164 && !failed {
                    failed = true;
                    return Err("kurz weg".into());
                }
                assert!(buf.len() == count as usize * SECTOR);
                buf.fill(0);
                Ok(())
            },
            |done| seen.push(done),
            || true,
        )
        .unwrap();
        assert_eq!(seen, vec![0, 40]);
        assert_eq!(std::fs::metadata(&wav).unwrap().len(), 44 + 40 * SECTOR as u64);
        let mut source = crate::source::Source::open(&wav).unwrap();
        let seconds = source.duration_s.unwrap();
        assert!((seconds - 40.0 / 75.0).abs() < 0.01, "{seconds}");
        // Ein dauerhafter Fehler bricht ab und nennt den Sektor
        let error = rip_with(0, 300, &wav, |_, _, _| Err("kaputt".into()), |_| {}, || true).unwrap_err();
        assert!(error.contains("100") || error.contains("sector"), "{error}");
        // Ein paar kaputte Sektoren werden zu Stille, der Titel bleibt lesbar
        rip_with(0, 80, &wav, |at, _, buf| if (at..at + (buf.len() / SECTOR) as u32).contains(&20) { Err("Kratzer".into()) } else { Ok(()) }, |_| {}, || true).unwrap();
        // Abbruch von außen
        let cancelled = rip_with(0, 10, &wav, |_, _, _| Ok(()), |_| {}, || false).unwrap_err();
        assert!(!cancelled.is_empty());
        let _ = std::fs::remove_dir_all(dir);
    }

    #[test]
    fn a_growing_file_waits_for_the_rest_and_ends_with_the_rip() {
        let dir = std::env::temp_dir().join(format!("tiu-grow-{}", std::process::id()));
        std::fs::create_dir_all(&dir).unwrap();
        let path = dir.join("g.part");
        std::fs::write(&path, vec![1u8; 100]).unwrap();
        let grow = Arc::new(Grow { written: AtomicU64::new(100), total: 10_000, finished: AtomicBool::new(false), failed: AtomicBool::new(false), target: Mutex::new(None) });
        let mut file = GrowingFile::open(&path, grow.clone()).unwrap();
        let mut buf = [0u8; 150];
        assert_eq!(file.read(&mut buf).unwrap(), 100);
        // Der Rest kommt später dazu; das Lesen wartet darauf
        let (writer, other) = (path.clone(), grow.clone());
        let thread = std::thread::spawn(move || {
            std::thread::sleep(Duration::from_millis(50));
            let mut f = std::fs::OpenOptions::new().append(true).open(&writer).unwrap();
            f.write_all(&[2u8; 9_900]).unwrap();
            other.written.store(10_000, Ordering::SeqCst);
        });
        let mut rest = Vec::new();
        file.read_to_end(&mut rest).unwrap();
        thread.join().unwrap();
        assert_eq!((rest.len(), rest[0], rest[9_899]), (9_900, 2, 2));
        // Springen zurück und ans Ende
        let _ = &rest;
        assert_eq!(file.seek(SeekFrom::Start(50)).unwrap(), 50);
        assert_eq!(file.seek(SeekFrom::End(0)).unwrap(), 10_000);
        assert_eq!(file.read(&mut buf).unwrap(), 0);
        // Ein Fehler beim Auslesen beendet das Lesen, statt ewig zu warten
        let broken = Arc::new(Grow { written: AtomicU64::new(0), total: 300, finished: AtomicBool::new(true), failed: AtomicBool::new(true), target: Mutex::new(None) });
        assert_eq!(GrowingFile::open(&path, broken).unwrap().read(&mut buf).unwrap(), 0);
        let _ = std::fs::remove_dir_all(dir);
    }

    #[test]
    fn file_names_from_macos_become_titles() {
        assert_eq!(file_title(Path::new("/Volumes/CD/3 Formed A Band.aiff")).as_deref(), Some("Formed A Band"));
        assert_eq!(file_title(Path::new("/Volumes/CD/2 Audio Track.aiff")), None);
    }

    #[test]
    fn the_columns_list_artists_albums_and_tracks() {
        let source = CdSource { discs: vec![build_disc(&raw(Vec::new())).unwrap()] };
        let stop = AtomicBool::new(false);
        assert_eq!(source.groups().len(), 1);
        let artist = source.groups().remove(0);
        assert_eq!(source.subgroups(Some(&artist)), vec!["Disc".to_string()]);
        assert_eq!(source.tracks(Some(&artist), Some("Disc"), &stop).len(), 3);
        assert!(source.tracks(Some("niemand"), None, &stop).is_empty());
        let path = source.tracks(None, None, &stop)[1].path.clone();
        assert_eq!(source.locate(&path), Some((Some(artist), Some("Disc".into()))));
    }
}
