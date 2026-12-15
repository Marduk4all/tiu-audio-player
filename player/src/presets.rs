//! Klang-Presets: alle Einstellungen, die den Klang bestimmen, unter einem Namen.
//!
//! Mitgelieferte Presets stehen im Programm (`presets/*.txt`), eigene liegen als Textdateien im Ordner `presets`
//! neben den Einstellungen. Das Format ist dasselbe wie in `settings.txt` (`schlüssel = wert`), dazu `name` und
//! `description`.

use std::path::PathBuf;

use crate::settings::{self, Values};

/// Ein Preset zum Anzeigen und Laden.
#[derive(Debug, Clone)]
pub struct Preset {
    pub name: String,
    pub description: String,
    /// Dateitext (für `Values::parse`).
    pub text: String,
    /// Eigenes Preset (löschbar) oder mitgeliefertes.
    pub user: bool,
}

const FACTORY: [&str; 10] = [
    include_str!("../presets/00_start.txt"),
    include_str!("../presets/01_single_ended_hifi.txt"),
    include_str!("../presets/02_williamson_style.txt"),
    include_str!("../presets/03_ab_hifi.txt"),
    include_str!("../presets/04_guitar_combo.txt"),
    include_str!("../presets/05_tube_radio.txt"),
    include_str!("../presets/06_tube_preamp_clean.txt"),
    include_str!("../presets/07_warm_saturated.txt"),
    include_str!("../presets/08_vintage_worn.txt"),
    include_str!("../presets/09_neutral.txt"),
];

pub fn factory() -> Vec<Preset> {
    FACTORY
        .iter()
        .map(|text| {
            let v = Values::parse(text);
            Preset { name: v.text("name").unwrap_or("Preset").to_string(), description: v.text("description").unwrap_or("").to_string(), text: text.to_string(), user: false }
        })
        .collect()
}

/// Ordner für eigene Presets.
pub fn user_dir() -> Option<PathBuf> {
    settings::default_path()?.parent().map(|p| p.join("presets"))
}

/// Dateiname aus einem Anzeigenamen: Zeichen, die in Dateinamen Ärger machen, fallen weg.
pub fn file_stem(name: &str) -> String {
    let s: String = name.trim().chars().filter(|c| !matches!(c, '/' | '\\' | ':' | '*' | '?' | '"' | '<' | '>' | '|' | '\n' | '\r' | '\0')).collect();
    s.trim_matches('.').trim().to_string()
}

/// Eigene Presets aus `dir`, nach Namen sortiert. Unlesbare Dateien werden übersprungen.
pub fn load_user_from(dir: &std::path::Path) -> Vec<Preset> {
    let Ok(entries) = std::fs::read_dir(dir) else { return Vec::new() };
    let mut out: Vec<Preset> = entries
        .filter_map(|e| e.ok())
        .filter(|e| e.path().extension().is_some_and(|x| x == "txt"))
        .filter_map(|e| {
            let text = std::fs::read_to_string(e.path()).ok()?;
            let v = Values::parse(&text);
            let name = v.text("name").map(str::to_string).or_else(|| e.path().file_stem().map(|s| s.to_string_lossy().to_string()))?;
            Some(Preset { name, description: v.text("description").unwrap_or("").to_string(), text, user: true })
        })
        .collect();
    out.sort_by(|a, b| a.name.to_lowercase().cmp(&b.name.to_lowercase()));
    out
}

pub fn load_user() -> Vec<Preset> {
    user_dir().map(|d| load_user_from(&d)).unwrap_or_default()
}

/// Schreibt ein eigenes Preset in `dir`. Ein gleichnamiges wird ersetzt. Gibt den Dateipfad zurück.
pub fn save_user_to(dir: &std::path::Path, name: &str, description: &str, pairs: &[(&str, String)]) -> Result<PathBuf, String> {
    let stem = file_stem(name);
    if stem.is_empty() {
        return Err(crate::i18n::t("Bitte einen Namen eingeben", "Please enter a name").into());
    }
    std::fs::create_dir_all(dir).map_err(|e| crate::tf!("Ordner für Presets nicht anlegbar: {e}", "Preset folder cannot be created: {e}"))?;
    let mut all: Vec<(&str, String)> = vec![("name", name.trim().to_string()), ("description", description.trim().to_string())];
    all.extend(pairs.iter().map(|(k, v)| (*k, v.clone())));
    let mut text = String::from("# TIU Audio Player: Klang-Preset\n");
    for (k, v) in all {
        text.push_str(&format!("{k} = {}\n", v.replace(['\n', '\r'], " ")));
    }
    let path = dir.join(format!("{stem}.txt"));
    let tmp = path.with_extension("tmp");
    std::fs::write(&tmp, text).map_err(|e| crate::tf!("Preset nicht speicherbar: {e}", "Preset cannot be saved: {e}"))?;
    std::fs::rename(&tmp, &path).map_err(|e| crate::tf!("Preset nicht speicherbar: {e}", "Preset cannot be saved: {e}"))?;
    Ok(path)
}

pub fn delete_user_from(dir: &std::path::Path, name: &str) -> Result<(), String> {
    // Datei über den Namen im Inhalt finden, falls der Dateiname abweicht
    let path = dir.join(format!("{}.txt", file_stem(name)));
    if path.exists() {
        return std::fs::remove_file(&path).map_err(|e| crate::tf!("Preset nicht löschbar: {e}", "Preset cannot be deleted: {e}"));
    }
    Err(crate::i18n::t("Preset nicht gefunden", "Preset not found").into())
}

#[cfg(test)]
mod tests {
    use super::*;

    fn temp_dir(tag: &str) -> PathBuf {
        let d = std::env::temp_dir().join(format!("atp_presets_{tag}_{}", std::process::id()));
        let _ = std::fs::remove_dir_all(&d);
        d
    }

    #[test]
    fn factory_presets_are_complete_and_named_uniquely() {
        let list = factory();
        assert_eq!(list.len(), FACTORY.len());
        let mut names: Vec<&str> = list.iter().map(|p| p.name.as_str()).collect();
        names.sort();
        names.dedup();
        assert_eq!(names.len(), list.len(), "doppelte Namen");
        for p in &list {
            let v = Values::parse(&p.text);
            for key in ["preamp", "output", "speaker", "tolerance", "age", "drive_rel_db", "stage_db", "speaker_mix", "feedback_db", "hum_db", "noise_db", "cable"] {
                assert!(v.text(key).is_some(), "{}: Schlüssel {key} fehlt", p.name);
            }
            assert!(p.description.len() > 40, "{}: Beschreibung fehlt", p.name);
            assert!(!p.user);
        }
    }

    #[test]
    fn factory_presets_name_only_existing_parts() {
        let catalog = tube_dsp::Catalog::builtin();
        for p in factory() {
            let v = Values::parse(&p.text);
            for (slot, key) in [(tube_dsp::Slot::Preamp, "preamp"), (tube_dsp::Slot::Output, "output"), (tube_dsp::Slot::Speaker, "speaker")] {
                let name = v.text(key).unwrap();
                assert!(catalog.section(slot, name).is_some(), "{}: {key} = {name} gibt es nicht", p.name);
            }
            let cable = v.text("cable").unwrap();
            assert!(tube_dsp::speaker::CABLES.iter().any(|(n, _)| *n == cable), "{}: Kabel {cable} gibt es nicht", p.name);
        }
    }

    #[test]
    fn user_presets_roundtrip_and_can_be_deleted() {
        let dir = temp_dir("rt");
        save_user_to(&dir, "Mein Klang: warm/weich", "Beschreibung", &[("tolerance", "0.3".into()), ("speaker", "Regalbox 8 Ω".into())]).unwrap();
        save_user_to(&dir, "Andere", "", &[("tolerance", "0.9".into())]).unwrap();
        let list = load_user_from(&dir);
        assert_eq!(list.len(), 2);
        assert_eq!(list[0].name, "Andere");
        let mine = &list[1];
        assert_eq!(mine.name, "Mein Klang: warm/weich");
        assert!(mine.user);
        let v = Values::parse(&mine.text);
        assert_eq!(v.num("tolerance"), Some(0.3));
        assert_eq!(v.text("speaker"), Some("Regalbox 8 Ω"));
        // gleichnamig ersetzt
        save_user_to(&dir, "Andere", "", &[("tolerance", "0.1".into())]).unwrap();
        let list = load_user_from(&dir);
        assert_eq!(list.len(), 2);
        assert_eq!(Values::parse(&list[0].text).num("tolerance"), Some(0.1));
        delete_user_from(&dir, "Andere").unwrap();
        assert_eq!(load_user_from(&dir).len(), 1);
        assert!(delete_user_from(&dir, "Gibt es nicht").is_err());
        let _ = std::fs::remove_dir_all(&dir);
    }

    #[test]
    fn empty_or_hostile_names_are_handled() {
        let dir = temp_dir("bad");
        assert!(save_user_to(&dir, "   ", "", &[]).is_err());
        assert!(save_user_to(&dir, "../..", "", &[]).is_err());
        let p = save_user_to(&dir, "a/b\\c", "x\ny", &[("k", "v\nw".into())]).unwrap();
        assert_eq!(p.parent().unwrap(), dir, "kein Ausbrechen aus dem Ordner");
        let text = std::fs::read_to_string(p).unwrap();
        assert_eq!(text.lines().count(), 4, "Zeilenumbrüche in Werten werden entfernt: {text}");
        let _ = std::fs::remove_dir_all(&dir);
    }

    #[test]
    fn missing_folder_gives_an_empty_list() {
        assert!(load_user_from(std::path::Path::new("/nonexistent/presets/x")).is_empty());
    }
}
