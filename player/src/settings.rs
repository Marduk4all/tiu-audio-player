//! Einstellungen als einfache Textdatei (`schlüssel = wert`, eine Zeile je Wert), ohne Zusatzbibliothek.
//! Unbekannte oder fehlerhafte Zeilen werden übersprungen, damit eine alte oder beschädigte Datei nie am Start hindert.

use std::collections::HashMap;
use std::path::PathBuf;

/// Ort der Datei: Anwendungsordner des Betriebssystems, sonst `None`.
pub fn default_path() -> Option<PathBuf> {
    let dir = if cfg!(target_os = "macos") {
        PathBuf::from(std::env::var_os("HOME")?).join("Library/Application Support")
    } else if cfg!(windows) {
        PathBuf::from(std::env::var_os("APPDATA")?)
    } else {
        match std::env::var_os("XDG_CONFIG_HOME") {
            Some(d) if !d.is_empty() => PathBuf::from(d),
            _ => PathBuf::from(std::env::var_os("HOME")?).join(".config"),
        }
    };
    Some(dir.join("AudioTubePlayer").join("settings.txt"))
}

/// Gelesene Werte; Zugriff mit Typumwandlung.
#[derive(Default, Debug)]
pub struct Values(HashMap<String, String>);

impl Values {
    pub fn parse(text: &str) -> Self {
        let mut map = HashMap::new();
        for line in text.lines() {
            let line = line.trim();
            if line.is_empty() || line.starts_with('#') {
                continue;
            }
            if let Some((k, v)) = line.split_once('=') {
                map.insert(k.trim().to_string(), v.trim().to_string());
            }
        }
        Self(map)
    }
    pub fn text(&self, key: &str) -> Option<&str> {
        self.0.get(key).map(String::as_str).filter(|s| !s.is_empty())
    }
    /// Endliche Zahl, sonst `None` (NaN und unendlich aus kaputten Dateien werden abgewiesen).
    pub fn num(&self, key: &str) -> Option<f64> {
        self.text(key)?.parse::<f64>().ok().filter(|v| v.is_finite())
    }
    pub fn flag(&self, key: &str) -> Option<bool> {
        self.text(key)?.parse().ok()
    }
}

/// Baut den Dateitext aus Schlüssel/Wert-Paaren.
pub fn render(pairs: &[(&str, String)]) -> String {
    let mut s = String::from("# TIU Audio Player: Einstellungen (wird beim Beenden überschrieben)\n");
    for (k, v) in pairs {
        s.push_str(&format!("{k} = {v}\n"));
    }
    s
}

pub fn load() -> Values {
    default_path().and_then(|p| std::fs::read_to_string(p).ok()).map(|t| Values::parse(&t)).unwrap_or_default()
}

pub fn save(text: &str) -> std::io::Result<()> {
    let Some(path) = default_path() else { return Ok(()) };
    if let Some(dir) = path.parent() {
        std::fs::create_dir_all(dir)?;
    }
    // Erst in eine Nebendatei schreiben, damit ein Abbruch die alte Datei nicht halb überschreibt.
    let tmp = path.with_extension("tmp");
    std::fs::write(&tmp, text)?;
    std::fs::rename(&tmp, &path)
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn roundtrip_keeps_values_including_umlauts_and_commas() {
        let text = render(&[("preamp", "ECC83, zwei Stufen".into()), ("speaker", "Regalbox 8 Ω".into()), ("tolerance", "0.5".into()), ("help", "false".into())]);
        let v = Values::parse(&text);
        assert_eq!(v.text("preamp"), Some("ECC83, zwei Stufen"));
        assert_eq!(v.text("speaker"), Some("Regalbox 8 Ω"));
        assert_eq!(v.num("tolerance"), Some(0.5));
        assert_eq!(v.flag("help"), Some(false));
    }

    #[test]
    fn broken_lines_and_values_are_ignored() {
        let v = Values::parse("müll ohne gleichheitszeichen\nx = abc\ny = NaN\nz = inf\n# kommentar\n= leer\nok = 3");
        assert_eq!(v.num("x"), None);
        assert_eq!(v.num("y"), None);
        assert_eq!(v.num("z"), None);
        assert_eq!(v.flag("x"), None);
        assert_eq!(v.num("ok"), Some(3.0));
        assert_eq!(v.num("fehlt"), None);
    }
}
