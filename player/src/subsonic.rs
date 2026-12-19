//! Client für Subsonic und OpenSubsonic (Navidrome, Airsonic, Gonic …): Anmeldung, Künstler → Album → Titel und das
//! Laden eines Titels zum Abspielen. Ohne Oberfläche; alle Aufrufe blockieren und gehören in einen eigenen Thread.
//!
//! Das Passwort wird nie gespeichert und nie gesendet: Aus ihm entsteht einmal ein Token (MD5 aus Passwort und
//! Salz, wie das Protokoll es vorsieht); gemerkt werden nur Salz und Token.

use std::collections::HashMap;
use std::collections::hash_map::RandomState;
use std::hash::{BuildHasher, Hash, Hasher};
use std::io::Write;
use std::path::{Path, PathBuf};
use std::sync::atomic::{AtomicBool, Ordering};
use std::sync::mpsc::{Receiver, channel};
use std::sync::{Arc, Mutex};
use std::time::Duration;

use md5::{Digest, Md5};
use serde_json::Value;

use crate::browse::MediaSource;
use crate::library::{Remote, Track, sort_tracks};
use crate::{i18n::t, tf};

const API_VERSION: &str = "1.16.1";
const CLIENT_NAME: &str = "tiu-audio-player";

/// Zugangsdaten ohne Passwort.
#[derive(Debug, Clone, PartialEq)]
pub struct Login {
    /// Adresse des Servers ohne Pfad, etwa `http://192.168.1.10:4533`.
    pub url: String,
    pub user: String,
    pub salt: String,
    pub token: String,
}

fn md5_hex(text: &str) -> String {
    Md5::digest(text.as_bytes()).iter().map(|b| format!("{b:02x}")).collect()
}

/// Zufälliges Salz aus dem Zufallsstartwert der Standardbibliothek (mehr braucht ein Salz nicht).
fn random_salt() -> String {
    let mut h = RandomState::new().build_hasher();
    std::time::SystemTime::now().hash(&mut h);
    format!("{:016x}", h.finish())
}

impl Login {
    /// Aus Adresse, Name und Passwort; das Passwort wird nur hier gelesen.
    pub fn new(url: &str, user: &str, password: &str) -> Result<Self, String> {
        let url = url.trim().trim_end_matches('/').to_string();
        if !(url.starts_with("http://") || url.starts_with("https://")) || url.len() < 10 {
            return Err(t("Die Adresse muss mit http:// oder https:// beginnen, etwa http://192.168.1.10:4533", "The address must start with http:// or https://, for example http://192.168.1.10:4533").into());
        }
        if user.trim().is_empty() {
            return Err(t("Benutzername fehlt", "User name missing").into());
        }
        let salt = random_salt();
        let token = md5_hex(&format!("{password}{salt}"));
        Ok(Self { url, user: user.trim().to_string(), salt, token })
    }

    /// Alle Adressen, die der Eingabe nach gemeint sein können: ohne `http://` oder `https://` erst `http://` (im
    /// eigenen Netz üblich), dann `https://`. Aus einer aus dem Browser kopierten Adresse (`…/app/#/album`) wird der
    /// Server, Leerzeichen und ein Schrägstrich am Ende fallen weg.
    pub fn candidates(url: &str, user: &str, password: &str) -> Result<Vec<Self>, String> {
        let mut address = url.trim().to_string();
        let lower = address.to_lowercase();
        let (scheme, rest) = match (lower.starts_with("http://"), lower.starts_with("https://")) {
            (true, _) => (Some("http://"), &address[7..]),
            (_, true) => (Some("https://"), &address[8..]),
            _ => (None, address.as_str()),
        };
        let mut rest = rest.split(['#', '?']).next().unwrap_or("").to_string();
        // Pfade der Weboberfläche und der Schnittstelle gehören nicht zur Adresse des Servers
        for marker in ["/app", "/rest"] {
            if let Some(at) = rest.find(marker) {
                rest.truncate(at);
            }
        }
        let rest = rest.trim_matches('/').to_string();
        if rest.is_empty() {
            return Err(t("Die Adresse fehlt, etwa 192.168.1.10:4533", "The address is missing, for example 192.168.1.10:4533").into());
        }
        let schemes: Vec<&str> = scheme.map_or(vec!["http://", "https://"], |s| vec![s]);
        address.clear();
        let mut out = Vec::new();
        for s in schemes {
            let mut login = Self::new(&format!("{s}{rest}"), user, password)?;
            if let Some(first) = out.first() {
                let first: &Login = first;
                (login.salt, login.token) = (first.salt.clone(), first.token.clone());
            }
            out.push(login);
        }
        Ok(out)
    }

    /// Kurzname für die Anzeige: `benutzer@host`.
    pub fn label(&self) -> String {
        let host = self.url.split("://").nth(1).unwrap_or(&self.url);
        format!("{}@{host}", self.user)
    }
}

#[derive(Debug, Clone, PartialEq)]
pub struct Artist {
    pub id: String,
    pub name: String,
}

#[derive(Debug, Clone, PartialEq)]
pub struct Album {
    pub id: String,
    pub name: String,
}

pub struct Client {
    login: Login,
    agent: ureq::Agent,
}

/// Liste an einem Schlüssel; manche Server schreiben bei einem einzigen Eintrag ein Objekt statt einer Liste.
fn items<'a>(value: &'a Value, key: &str) -> Vec<&'a Value> {
    match value.get(key) {
        Some(Value::Array(a)) => a.iter().collect(),
        Some(v @ Value::Object(_)) => vec![v],
        _ => Vec::new(),
    }
}

fn text(value: &Value, key: &str) -> Option<String> {
    match value.get(key)? {
        Value::String(s) => Some(s.trim().to_string()).filter(|s| !s.is_empty()),
        Value::Number(n) => Some(n.to_string()),
        _ => None,
    }
}

fn number(value: &Value, key: &str) -> Option<u32> {
    value.get(key)?.as_u64().and_then(|n| u32::try_from(n).ok())
}

/// Kennung als Teil eines Dateinamens.
fn safe(id: &str) -> String {
    id.chars().map(|c| if c.is_ascii_alphanumeric() || c == '-' || c == '_' { c } else { '_' }).collect()
}

fn net_error(e: ureq::Error) -> String {
    match e {
        ureq::Error::StatusCode(401 | 403) => t("Der Server lehnt die Anmeldung ab", "The server refuses the login").into(),
        ureq::Error::StatusCode(404) => t("Unter dieser Adresse läuft kein Subsonic-Server", "No Subsonic server answers at this address").into(),
        ureq::Error::StatusCode(code) => tf!("Der Server antwortet mit Fehler {code}", "The server answers with error {code}"),
        other => tf!("Server nicht erreichbar: {other}", "Server not reachable: {other}"),
    }
}

impl Client {
    pub fn new(login: Login) -> Self {
        let config = ureq::Agent::config_builder().timeout_connect(Some(Duration::from_secs(10))).timeout_recv_response(Some(Duration::from_secs(30))).build();
        Self { login, agent: config.into() }
    }

    pub fn login(&self) -> &Login {
        &self.login
    }

    fn get(&self, method: &str, params: &[(&str, &str)]) -> ureq::RequestBuilder<ureq::typestate::WithoutBody> {
        let mut request = self
            .agent
            .get(format!("{}/rest/{method}", self.login.url))
            .query("u", &self.login.user)
            .query("t", &self.login.token)
            .query("s", &self.login.salt)
            .query("v", API_VERSION)
            .query("c", CLIENT_NAME)
            .query("f", "json");
        for (k, v) in params {
            request = request.query(*k, *v);
        }
        request
    }

    /// Ruft eine Methode auf und gibt den Inhalt von `subsonic-response` zurück.
    pub fn call(&self, method: &str, params: &[(&str, &str)]) -> Result<Value, String> {
        let mut response = self.get(method, params).call().map_err(net_error)?;
        let body = response.body_mut().read_to_string().map_err(net_error)?;
        let parsed: Value = serde_json::from_str(&body).map_err(|_| t("Die Antwort ist kein Subsonic-JSON; stimmt die Adresse?", "The answer is not Subsonic JSON; is the address right?").to_string())?;
        let reply = parsed.get("subsonic-response").cloned().ok_or(t("Die Antwort ist kein Subsonic-JSON; stimmt die Adresse?", "The answer is not Subsonic JSON; is the address right?"))?;
        if reply.get("status").and_then(Value::as_str) == Some("ok") {
            return Ok(reply);
        }
        let message = reply.get("error").and_then(|e| text(e, "message")).unwrap_or_else(|| t("unbekannter Fehler", "unknown error").to_string());
        Err(tf!("Server: {message}", "Server: {message}"))
    }

    pub fn ping(&self) -> Result<(), String> {
        self.call("ping", &[]).map(|_| ())
    }

    pub fn artists(&self) -> Result<Vec<Artist>, String> {
        let reply = self.call("getArtists", &[])?;
        let mut out = Vec::new();
        for index in items(reply.get("artists").unwrap_or(&Value::Null), "index") {
            for a in items(index, "artist") {
                if let (Some(id), Some(name)) = (text(a, "id"), text(a, "name")) {
                    out.push(Artist { id, name });
                }
            }
        }
        Ok(out)
    }

    pub fn albums(&self, artist_id: &str) -> Result<Vec<Album>, String> {
        let reply = self.call("getArtist", &[("id", artist_id)])?;
        let artist = reply.get("artist").unwrap_or(&Value::Null);
        Ok(items(artist, "album").into_iter().filter_map(|a| Some(Album { id: text(a, "id")?, name: text(a, "name").unwrap_or_default() })).collect())
    }

    pub fn songs(&self, album_id: &str) -> Result<Vec<Track>, String> {
        let reply = self.call("getAlbum", &[("id", album_id)])?;
        let album = reply.get("album").unwrap_or(&Value::Null);
        Ok(items(album, "song").into_iter().filter_map(song_to_track).collect())
    }

    /// Alle Genres des Servers.
    pub fn genres(&self) -> Result<Vec<String>, String> {
        let reply = self.call("getGenres", &[])?;
        let genres = reply.get("genres").unwrap_or(&Value::Null);
        Ok(items(genres, "genre").into_iter().filter_map(|g| text(g, "value").or_else(|| text(g, "name"))).collect())
    }

    /// Alben eines Genres mit ihrem Künstler (Seiten zu je 500, höchstens 20).
    pub fn genre_albums(&self, genre: &str) -> Result<Vec<(String, Album)>, String> {
        let mut out = Vec::new();
        for page in 0..20 {
            let offset = (page * 500).to_string();
            let reply = self.call("getAlbumList2", &[("type", "byGenre"), ("genre", genre), ("size", "500"), ("offset", &offset)])?;
            let list = reply.get("albumList2").unwrap_or(&Value::Null);
            let found = items(list, "album");
            let n = found.len();
            out.extend(found.into_iter().filter_map(|a| Some((text(a, "artist").unwrap_or_default(), Album { id: text(a, "id")?, name: text(a, "name").or_else(|| text(a, "title")).unwrap_or_default() }))));
            if n < 500 {
                break;
            }
        }
        Ok(out)
    }

    /// Lädt die Originaldatei nach `dest`.
    /// Das Cover zu einer Titel- oder Albumkennung (Bytes der Bilddatei, höchstens 600 Punkt groß).
    pub fn cover_art(&self, id: &str) -> Result<Vec<u8>, String> {
        let response = self.get("getCoverArt", &[("id", id), ("size", "600")]).call().map_err(net_error)?;
        if response.headers().get("content-type").and_then(|v| v.to_str().ok()).is_some_and(|c| !c.starts_with("image/")) {
            return Err(t("Der Server liefert kein Bild", "The server did not send an image").into());
        }
        response.into_body().read_to_vec().map_err(|e| tf!("Laden abgebrochen: {e}", "Download interrupted: {e}"))
    }

    pub fn download(&self, remote: &Remote, dest: &Path) -> Result<(), String> {
        let response = self.get("download", &[("id", &remote.id)]).call().map_err(net_error)?;
        // Fehler kommen bei Subsonic oft als 200 mit JSON; eine Audiodatei ist das nie
        if response.headers().get("content-type").and_then(|v| v.to_str().ok()).is_some_and(|c| c.contains("json") || c.contains("xml")) {
            return Err(t("Der Server liefert keine Audiodatei", "The server did not send an audio file").into());
        }
        let mut file = std::fs::File::create(dest).map_err(|e| tf!("Datei nicht schreibbar: {e}", "Cannot write file: {e}"))?;
        let mut body = response.into_body();
        std::io::copy(&mut body.as_reader(), &mut file).map_err(|e| tf!("Laden abgebrochen: {e}", "Download interrupted: {e}"))?;
        file.flush().map_err(|e| e.to_string())
    }
}

fn song_to_track(song: &Value) -> Option<Track> {
    let id = text(song, "id")?;
    let suffix = text(song, "suffix").unwrap_or_else(|| "mp3".into()).to_lowercase();
    let title = text(song, "title");
    Some(Track {
        path: PathBuf::from(format!("subsonic/{}.{suffix}", safe(&id))),
        file_name: title.clone().unwrap_or_else(|| format!("{id}.{suffix}")),
        title,
        artist: text(song, "artist"),
        album: text(song, "album"),
        disc: number(song, "discNumber"),
        track: number(song, "track"),
        genre: text(song, "genre"),
        year: number(song, "year").filter(|y| *y > 0),
        duration_s: song.get("duration").and_then(Value::as_f64),
        remote: Some(Remote { id, suffix, bitrate: song.get("bitRate").and_then(Value::as_u64).map(|b| b as u32).filter(|b| *b > 0), channels: song.get("channelCount").and_then(Value::as_u64).map(|c| c as u8).filter(|c| *c > 0) }),
    })
}

// ---------------------------------------------------------------- Spalten

/// Der Server als Quelle für die drei Spalten: Künstler, Album, Titel. Alles Gelesene bleibt im Speicher, bis die
/// Quelle neu angelegt wird („Neu laden“).
pub struct Subsonic {
    client: Arc<Client>,
    artists: Mutex<Option<Vec<Artist>>>,
    albums: Mutex<HashMap<String, Vec<Album>>>,
    songs: Mutex<HashMap<String, Vec<Track>>>,
    by_genre: Mutex<HashMap<String, Vec<(String, Album)>>>,
    error: Mutex<Option<String>>,
}

impl Subsonic {
    pub fn new(client: Arc<Client>) -> Self {
        Self { client, artists: Mutex::default(), albums: Mutex::default(), songs: Mutex::default(), by_genre: Mutex::default(), error: Mutex::default() }
    }

    /// Merkt den Fehler zur Anzeige und gibt den Wert oder einen Ersatz zurück.
    fn note<T>(&self, result: Result<T, String>, fallback: T) -> T {
        match result {
            Ok(v) => {
                *self.error.lock().unwrap() = None;
                v
            }
            Err(e) => {
                *self.error.lock().unwrap() = Some(e);
                fallback
            }
        }
    }

    fn artist_list(&self) -> Vec<Artist> {
        if let Some(list) = self.artists.lock().unwrap().clone() {
            return list;
        }
        let list = self.note(self.client.artists(), Vec::new());
        // Eine leere Antwort (Fehler) nicht merken, sonst bliebe sie bis zum Neuladen
        if !list.is_empty() {
            *self.artists.lock().unwrap() = Some(list.clone());
        }
        list
    }

    fn album_list(&self, artist_id: &str) -> Vec<Album> {
        if let Some(list) = self.albums.lock().unwrap().get(artist_id) {
            return list.clone();
        }
        let result = self.client.albums(artist_id);
        let ok = result.is_ok();
        let list = self.note(result, Vec::new());
        if ok {
            self.albums.lock().unwrap().insert(artist_id.to_string(), list.clone());
        }
        list
    }

    fn song_list(&self, album_id: &str) -> Vec<Track> {
        if let Some(list) = self.songs.lock().unwrap().get(album_id) {
            return list.clone();
        }
        let result = self.client.songs(album_id);
        let ok = result.is_ok();
        let list = self.note(result, Vec::new());
        if ok {
            self.songs.lock().unwrap().insert(album_id.to_string(), list.clone());
        }
        list
    }

    fn genre_list(&self, genre: &str) -> Vec<(String, Album)> {
        let key = genre.to_lowercase();
        if let Some(list) = self.by_genre.lock().unwrap().get(&key) {
            return list.clone();
        }
        let result = self.client.genre_albums(genre);
        let ok = result.is_ok();
        let list = self.note(result, Vec::new());
        if ok {
            self.by_genre.lock().unwrap().insert(key, list.clone());
        }
        list
    }

    /// Künstler mit diesem Namen (Groß- und Kleinschreibung zählt nicht).
    fn artists_named(&self, name: &str) -> Vec<Artist> {
        self.artist_list().into_iter().filter(|a| a.name.to_lowercase() == name.to_lowercase()).collect()
    }
}

/// Namen ohne Doppelte, alphabetisch.
fn names(values: impl Iterator<Item = String>) -> Vec<String> {
    let mut map = std::collections::BTreeMap::new();
    for v in values.filter(|v| !v.is_empty()) {
        map.entry(v.to_lowercase()).or_insert(v);
    }
    map.into_values().collect()
}

impl MediaSource for Subsonic {
    fn groups(&self) -> Vec<String> {
        names(self.artist_list().into_iter().map(|a| a.name))
    }

    fn subgroups(&self, group: Option<&str>) -> Vec<String> {
        // Ohne Künstler wären es alle Alben des Servers: zu viele auf einmal
        let Some(group) = group else { return Vec::new() };
        names(self.artists_named(group).iter().flat_map(|a| self.album_list(&a.id)).map(|a| a.name))
    }

    fn tracks(&self, group: Option<&str>, sub: Option<&str>, cancel: &AtomicBool) -> Vec<Track> {
        let Some(group) = group else { return Vec::new() };
        let mut out = Vec::new();
        for artist in self.artists_named(group) {
            for album in self.album_list(&artist.id) {
                if cancel.load(Ordering::Relaxed) {
                    return Vec::new();
                }
                if sub.is_none_or(|s| album.name.to_lowercase() == s.to_lowercase()) {
                    out.extend(self.song_list(&album.id));
                }
            }
        }
        sort_tracks(&mut out);
        out
    }

    fn locate(&self, _path: &Path) -> Option<(Option<String>, Option<String>)> {
        None
    }

    fn genres(&self) -> Vec<String> {
        names(self.note(self.client.genres(), Vec::new()).into_iter())
    }

    fn groups_in(&self, genre: Option<&str>) -> Vec<String> {
        match genre {
            None => self.groups(),
            Some(g) => names(self.genre_list(g).into_iter().map(|(artist, _)| artist)),
        }
    }

    fn subgroups_in(&self, genre: Option<&str>, group: Option<&str>) -> Vec<String> {
        let Some(g) = genre else { return self.subgroups(group) };
        let same = |a: &str| group.is_none_or(|x| a.to_lowercase() == x.to_lowercase());
        names(self.genre_list(g).into_iter().filter(|(artist, _)| same(artist)).map(|(_, album)| album.name))
    }

    fn tracks_in(&self, genre: Option<&str>, group: Option<&str>, sub: Option<&str>, cancel: &AtomicBool) -> Vec<Track> {
        let Some(g) = genre else { return self.tracks(group, sub, cancel) };
        // Wie ohne Genre: ohne Künstler wären es zu viele Titel auf einmal
        let Some(group) = group else { return Vec::new() };
        let mut out = Vec::new();
        for (artist, album) in self.genre_list(g) {
            if cancel.load(Ordering::Relaxed) {
                return Vec::new();
            }
            if artist.to_lowercase() == group.to_lowercase() && sub.is_none_or(|s| album.name.to_lowercase() == s.to_lowercase()) {
                out.extend(self.song_list(&album.id));
            }
        }
        sort_tracks(&mut out);
        out
    }

    fn status(&self) -> Option<String> {
        self.error.lock().unwrap().clone()
    }
}

// ---------------------------------------------------------------- Laden zum Abspielen

/// Ordner für geladene Titel. Der Player spielt Titel vom Server aus einer lokalen Datei; ein Titel wird einmal
/// geladen und bleibt, bis der Ordner aufgeräumt wird.
#[derive(Debug, Clone)]
pub struct Cache {
    dir: PathBuf,
    /// Unterscheidet Server und Benutzer, damit gleiche Kennungen nicht kollidieren.
    tag: String,
}

impl Cache {
    pub fn new(dir: PathBuf, login: &Login) -> Self {
        let tag = md5_hex(&format!("{}\n{}", login.url, login.user))[..8].to_string();
        Self { dir, tag }
    }

    /// Zwischenordner ohne Server, etwa für ausgelesene CD-Titel.
    pub fn plain(dir: PathBuf, tag: &str) -> Self {
        Self { dir, tag: tag.to_string() }
    }

    fn file(&self, remote: &Remote) -> PathBuf {
        self.dir.join(format!("{}-{}.{}", self.tag, safe(&remote.id), safe(&remote.suffix)))
    }

    /// Der Pfad, unter dem der Titel nach dem Laden steht.
    pub fn ready_path(&self, remote: &Remote) -> PathBuf {
        self.file(remote)
    }

    /// Die Datei, wenn der Titel schon geladen ist.
    pub fn ready(&self, remote: &Remote) -> Option<PathBuf> {
        Some(self.file(remote)).filter(|f| f.is_file())
    }

    /// Löscht alles bis auf die `keep` jüngsten Dateien; beim Start mit 0 alles.
    pub fn clean(&self, keep: usize) {
        let Ok(read) = std::fs::read_dir(&self.dir) else { return };
        let mut files: Vec<_> = read.flatten().filter_map(|e| Some((e.metadata().ok()?.modified().ok()?, e.path()))).collect();
        files.sort_by(|a, b| b.0.cmp(&a.0));
        for (_, path) in files.into_iter().skip(keep) {
            let _ = std::fs::remove_file(path);
        }
    }

    /// Lädt den Titel im Hintergrund. Erst eine `.part`-Datei, dann umbenennen: eine halbe Datei gilt nie als fertig.
    pub fn fetch(&self, client: Arc<Client>, remote: Remote) -> Receiver<Result<PathBuf, String>> {
        let target = remote.clone();
        self.fetch_with(&target, Box::new(move |part| client.download(&remote, part)))
    }

    /// Wie `fetch`, mit beliebiger Arbeit, die die Datei schreibt (CD auslesen).
    pub fn fetch_with(&self, remote: &Remote, job: Box<dyn FnOnce(&Path) -> Result<(), String> + Send>) -> Receiver<Result<PathBuf, String>> {
        let (send, receive) = channel();
        let (dir, target) = (self.dir.clone(), self.file(remote));
        std::thread::spawn(move || {
            let result = std::fs::create_dir_all(&dir).map_err(|e| e.to_string()).and_then(|()| {
                // Jeder Versuch hat seine eigene Teildatei: ein abgebrochener alter Auftrag darf die des neuen nicht löschen
                static ATTEMPT: std::sync::atomic::AtomicU64 = std::sync::atomic::AtomicU64::new(0);
                let part = target.with_extension(format!("{}.part", ATTEMPT.fetch_add(1, std::sync::atomic::Ordering::Relaxed)));
                let done = job(&part).and_then(|()| std::fs::rename(&part, &target).map_err(|e| e.to_string()));
                if done.is_err() {
                    let _ = std::fs::remove_file(&part);
                }
                done.map(|()| target.clone())
            });
            let _ = send.send(result);
        });
        receive
    }
}

#[cfg(test)]
mod tests {
    use super::*;
    use std::io::{BufRead, BufReader, Read};
    use std::net::TcpListener;

    const ARTISTS: &str = r#"{"subsonic-response":{"status":"ok","version":"1.16.1","artists":{"index":[{"name":"M","artist":[{"id":"7","name":"Miles Davis","albumCount":1}]},{"name":"S","artist":{"id":"9","name":"Sampler"}}]}}}"#;
    const ARTIST: &str = r#"{"subsonic-response":{"status":"ok","artist":{"id":"7","name":"Miles Davis","album":[{"id":"70","name":"Kind of Blue"},{"id":"71","name":"Bitches Brew"}]}}}"#;
    const ALBUM: &str = r#"{"subsonic-response":{"status":"ok","album":{"id":"70","song":[{"id":"702","title":"Freddie Freeloader","artist":"Miles Davis","album":"Kind of Blue","track":2,"discNumber":1,"duration":589,"suffix":"FLAC"},{"id":"701","title":"So What","artist":"Miles Davis","album":"Kind of Blue","track":1,"duration":545,"suffix":"flac"}]}}}"#;
    const FAILED: &str = r#"{"subsonic-response":{"status":"failed","error":{"code":40,"message":"Wrong username or password"}}}"#;

    /// Ein Scheinserver: antwortet nach dem Methodennamen und merkt sich die Anfragen.
    fn server() -> (String, Arc<Mutex<Vec<String>>>) {
        let listener = TcpListener::bind("127.0.0.1:0").unwrap();
        let url = format!("http://{}", listener.local_addr().unwrap());
        let seen = Arc::new(Mutex::new(Vec::new()));
        let log = seen.clone();
        std::thread::spawn(move || {
            for stream in listener.incoming().flatten() {
                let log = log.clone();
                std::thread::spawn(move || {
                    let mut reader = BufReader::new(stream.try_clone().unwrap());
                    let mut first = String::new();
                    reader.read_line(&mut first).unwrap();
                    loop {
                        let mut line = String::new();
                        if reader.read_line(&mut line).unwrap() <= 2 {
                            break;
                        }
                    }
                    let target = first.split_whitespace().nth(1).unwrap_or("").to_string();
                    log.lock().unwrap().push(target.clone());
                    let (kind, body): (&str, Vec<u8>) = match target.split('?').next().unwrap() {
                        "/rest/ping" => ("application/json", br#"{"subsonic-response":{"status":"ok"}}"#.to_vec()),
                        "/rest/getArtists" => ("application/json", ARTISTS.as_bytes().to_vec()),
                        "/rest/getGenres" => ("application/json", br#"{"subsonic-response":{"status":"ok","genres":{"genre":[{"value":"Jazz","songCount":4,"albumCount":2},{"value":"Pop"}]}}}"#.to_vec()),
                        "/rest/getAlbumList2" if target.contains("genre=Jazz") && target.contains("offset=0") => ("application/json", br#"{"subsonic-response":{"status":"ok","albumList2":{"album":[{"id":"70","name":"Kind of Blue","artist":"Miles Davis"},{"id":"71","title":"Bitches Brew","artist":"Miles Davis"}]}}}"#.to_vec()),
                        "/rest/getAlbumList2" => ("application/json", br#"{"subsonic-response":{"status":"ok","albumList2":{}}}"#.to_vec()),
                        "/rest/getArtist" => ("application/json", ARTIST.as_bytes().to_vec()),
                        "/rest/getAlbum" if target.contains("id=70") => ("application/json", ALBUM.as_bytes().to_vec()),
                        "/rest/getAlbum" => ("application/json", br#"{"subsonic-response":{"status":"ok","album":{"id":"71","song":[]}}}"#.to_vec()),
                        "/rest/download" if target.contains("id=701") => ("audio/flac", b"fLaC-daten".to_vec()),
                        "/rest/download" => ("application/json", FAILED.as_bytes().to_vec()),
                        _ => ("application/json", FAILED.as_bytes().to_vec()),
                    };
                    let mut out = stream;
                    let _ = write!(out, "HTTP/1.1 200 OK\r\nContent-Type: {kind}\r\nContent-Length: {}\r\nConnection: close\r\n\r\n", body.len());
                    let _ = out.write_all(&body);
                    let _ = out.flush();
                    let mut rest = Vec::new();
                    let _ = reader.read_to_end(&mut rest);
                });
            }
        });
        (url, seen)
    }

    fn client(url: &str) -> Arc<Client> {
        Arc::new(Client::new(Login::new(url, "andi", "geheim").unwrap()))
    }

    #[test]
    fn the_token_is_md5_of_password_and_salt_and_the_password_is_not_kept() {
        // Beispiel aus der Subsonic-Dokumentation: Passwort „sesame“, Salz „c19b2d“
        assert_eq!(md5_hex("sesamec19b2d"), "26719a1196d2a940705a59634eb18eab");
        let login = Login::new("http://nas:4533/", " andi ", "geheim").unwrap();
        assert_eq!((login.url.as_str(), login.user.as_str()), ("http://nas:4533", "andi"));
        assert_eq!(login.token, md5_hex(&format!("geheim{}", login.salt)));
        assert!(!format!("{login:?}").contains("geheim"));
        assert!(Login::new("nas:4533", "a", "b").is_err() && Login::new("http://nas:4533", " ", "b").is_err());
        assert_eq!(login.label(), "andi@nas:4533");
    }

    #[test]
    fn addresses_are_read_generously() {
        let urls = |input: &str| Login::candidates(input, "a", "b").map(|v| v.into_iter().map(|l| l.url).collect::<Vec<_>>());
        assert_eq!(urls("192.168.1.10:4533").unwrap(), ["http://192.168.1.10:4533", "https://192.168.1.10:4533"]);
        assert_eq!(urls("  HTTPS://Musik.example.org/ ").unwrap(), ["https://Musik.example.org"]);
        assert_eq!(urls("http://nas:4533/app/#/album/3").unwrap(), ["http://nas:4533"]);
        assert_eq!(urls("nas.tailnet.ts.net:4533/rest/ping.view?u=x").unwrap(), ["http://nas.tailnet.ts.net:4533", "https://nas.tailnet.ts.net:4533"]);
        assert_eq!(urls("https://example.org/navidrome").unwrap(), ["https://example.org/navidrome"]);
        assert!(urls("   ").is_err() && urls("http://").is_err());
        // Beide Kandidaten teilen Salz und Token, das Passwort wird nur einmal verarbeitet
        let both = Login::candidates("nas", "a", "b").unwrap();
        assert_eq!((&both[0].salt, &both[0].token), (&both[1].salt, &both[1].token));
    }

    #[test]
    fn the_columns_follow_artist_album_and_track_from_the_server() {
        let (url, seen) = server();
        let source = Subsonic::new(client(&url));
        let go = AtomicBool::new(false);
        assert_eq!(source.groups(), ["Miles Davis", "Sampler"]);
        assert_eq!(source.subgroups(Some("miles davis")), ["Bitches Brew", "Kind of Blue"]);
        assert!(source.subgroups(None).is_empty());
        let tracks = source.tracks(Some("Miles Davis"), Some("Kind of Blue"), &go);
        let titles: Vec<_> = tracks.iter().map(|t| t.display_title().to_string()).collect();
        assert_eq!(titles, ["So What", "Freddie Freeloader"]);
        assert_eq!(tracks[1].remote, Some(Remote { id: "702".into(), suffix: "flac".into(), bitrate: None, channels: None }));
        assert_eq!((tracks[1].track, tracks[1].disc, tracks[1].duration_s), (Some(2), Some(1), Some(589.0)));
        assert!(tracks[0].path.starts_with("subsonic"));
        // Zweiter Aufruf kommt aus dem Speicher: keine weitere Anfrage nach Künstlern und Alben
        let before = seen.lock().unwrap().len();
        source.groups();
        source.subgroups(Some("Miles Davis"));
        source.tracks(Some("Miles Davis"), Some("Kind of Blue"), &go);
        assert_eq!(seen.lock().unwrap().len(), before);
        // Die Anfragen tragen Token und Salz, nie das Passwort
        let first = seen.lock().unwrap()[0].clone();
        assert!(first.contains("u=andi") && first.contains("t=") && first.contains("s=") && first.contains("f=json") && !first.contains("geheim"), "{first}");
        assert!(source.status().is_none());
    }

    #[test]
    fn the_genre_column_comes_from_the_server() {
        let (url, _) = server();
        let source = Subsonic::new(client(&url));
        let go = AtomicBool::new(false);
        assert_eq!(source.genres(), ["Jazz", "Pop"]);
        assert_eq!(source.groups_in(Some("Jazz")), ["Miles Davis"]);
        assert!(source.groups_in(Some("Pop")).is_empty());
        assert_eq!(source.subgroups_in(Some("jazz"), Some("miles davis")), ["Bitches Brew", "Kind of Blue"]);
        let titles: Vec<_> = source.tracks_in(Some("Jazz"), Some("Miles Davis"), Some("Kind of Blue"), &go).iter().map(|t| t.display_title().to_string()).collect();
        assert_eq!(titles, ["So What", "Freddie Freeloader"]);
        // Ohne Genre wie bisher
        assert_eq!(source.groups_in(None), ["Miles Davis", "Sampler"]);
    }

    #[test]
    fn errors_reach_the_status_and_are_not_remembered() {
        let source = Subsonic::new(client("http://127.0.0.1:1"));
        assert!(source.groups().is_empty());
        assert!(source.status().is_some_and(|s| !s.is_empty()));
        let (url, _) = server();
        let c = client(&url);
        assert!(c.ping().is_ok());
        // Eine Fehlerantwort des Servers wird zur Meldung
        assert!(c.call("gibtEsNicht", &[]).unwrap_err().contains("Wrong username or password"));
    }

    #[test]
    fn a_track_is_downloaded_once_and_half_files_never_count() {
        let (url, seen) = server();
        let c = client(&url);
        let dir = std::env::temp_dir().join(format!("tiu-sub-{}", std::process::id()));
        let _ = std::fs::remove_dir_all(&dir);
        let cache = Cache::new(dir.clone(), c.login());
        let remote = Remote { id: "701".into(), suffix: "flac".into(), bitrate: None, channels: None };
        assert!(cache.ready(&remote).is_none());
        let path = cache.fetch(c.clone(), remote.clone()).recv().unwrap().unwrap();
        assert_eq!(std::fs::read(&path).unwrap(), b"fLaC-daten");
        assert_eq!(cache.ready(&remote), Some(path));
        assert!(seen.lock().unwrap().iter().any(|r| r.contains("/rest/download") && r.contains("id=701")));
        // Ein Titel, den der Server nicht liefert: Fehler, keine Datei, kein Rest
        let bad = Remote { id: "999".into(), suffix: "mp3".into(), bitrate: None, channels: None };
        assert!(cache.fetch(c, bad.clone()).recv().unwrap().is_err());
        assert!(cache.ready(&bad).is_none());
        assert_eq!(std::fs::read_dir(&dir).unwrap().count(), 1);
        cache.clean(0);
        assert_eq!(std::fs::read_dir(&dir).unwrap().count(), 0);
        std::fs::remove_dir_all(&dir).unwrap();
    }
}
