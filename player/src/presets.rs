//! Klang-Presets: alle Einstellungen, die den Klang bestimmen, unter einem Namen.
//!
//! Mitgelieferte Presets stehen im Programm (`presets/*.txt`), eigene liegen als Textdateien im Ordner `presets`
//! neben den Einstellungen. Das Format ist dasselbe wie in `settings.txt` (`schlüssel = wert`), dazu `name` und
//! `description`.

use std::path::PathBuf;

use crate::settings::{self, Values};

/// Art eines Presets: nur die Röhrenstrecke, nur die Phonostrecke oder beide zusammen (Gesamt-Preset).
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum Kind {
    Tube,
    Phono,
    Total,
}

impl Kind {
    pub const ALL: [Kind; 3] = [Kind::Tube, Kind::Phono, Kind::Total];

    pub const fn index(self) -> usize {
        self as usize
    }

    /// Ob ein Schlüssel zu dieser Art gehört (Phono-Schlüssel beginnen mit `phono_`).
    pub fn owns(self, key: &str) -> bool {
        match self {
            Kind::Total => true,
            Kind::Phono => key.starts_with("phono_"),
            Kind::Tube => !key.starts_with("phono_"),
        }
    }

    /// Ordnername für eigene Presets neben den Einstellungen. Röhrenpresets liegen weiter in `presets`, wie vor
    /// den Phonopresets.
    fn dir_name(self) -> &'static str {
        match self {
            Kind::Tube => "presets",
            Kind::Phono => "presets_phono",
            Kind::Total => "presets_total",
        }
    }
}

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

const FACTORY_PHONO: [&str; 11] = [
    include_str!("../presets/phono/09_start.txt"),
    include_str!("../presets/phono/10_neutral.txt"),
    include_str!("../presets/phono/11_mm_typical.txt"),
    include_str!("../presets/phono/12_mc_fine.txt"),
    include_str!("../presets/phono/13_worn.txt"),
    include_str!("../presets/phono/14_odd.txt"),
    include_str!("../presets/phono/15_mm_tube_passive.txt"),
    include_str!("../presets/phono/16_mm_transistor.txt"),
    include_str!("../presets/phono/17_mc_step_up_30.txt"),
    include_str!("../presets/phono/18_mc_step_up_20_tube.txt"),
    include_str!("../presets/phono/19_warped_heavy_arm.txt"),
];

const FACTORY_TOTAL: [&str; 6] = [
    include_str!("../presets/total/19_start.txt"),
    include_str!("../presets/total/20_digital_pure.txt"),
    include_str!("../presets/total/21_hifi_vinyl.txt"),
    include_str!("../presets/total/22_warm_evening.txt"),
    include_str!("../presets/total/23_old_kitchen.txt"),
    include_str!("../presets/total/24_aged_system.txt"),
];

pub fn factory(kind: Kind) -> Vec<Preset> {
    let list: &[&str] = match kind {
        Kind::Tube => &FACTORY,
        Kind::Phono => &FACTORY_PHONO,
        Kind::Total => &FACTORY_TOTAL,
    };
    list
        .iter()
        .map(|text| {
            let v = Values::parse(text);
            Preset { name: v.text("name").unwrap_or("Preset").to_string(), description: v.text("description").unwrap_or("").to_string(), text: text.to_string(), user: false }
        })
        .collect()
}

/// Ordner für eigene Presets.
pub fn user_dir(kind: Kind) -> Option<PathBuf> {
    settings::default_path()?.parent().map(|p| p.join(kind.dir_name()))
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

pub fn load_user(kind: Kind) -> Vec<Preset> {
    user_dir(kind).map(|d| load_user_from(&d)).unwrap_or_default()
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
    #[test]
    fn phono_and_total_presets_have_the_right_keys_and_existing_parts() {
        let carts = phono_dsp::cartridges();
        let styli = phono_dsp::styli();
        let all_keys = ["phono_cart", "phono_stylus", "phono_pos", "phono_limiter", "phono_bassmono", "phono_feat_limiter", "phono_feat_bassmono", "phono_feat_vertical", "phono_feat_crosstalk", "phono_feat_tracing", "phono_feat_cartridge", "phono_feat_resonance", "phono_feat_riaa", "phono_feat_rumble", "phono_feat_wow", "phono_feat_crackle", "phono_feat_noise", "phono_rumble_db", "phono_wow_pct", "phono_crackle_rate", "phono_noise_db", "phono_feat_arm", "phono_feat_warp", "phono_warp_mm", "phono_arm_mass", "phono_compliance", "phono_preamp", "phono_feat_incap", "phono_feat_prenoise", "phono_feat_predist", "phono_sut", "phono_feat_sutband", "phono_feat_sutcore"];
        for kind in [Kind::Phono, Kind::Total] {
            let list = factory(kind);
            assert!(list.len() >= 5);
            let mut names: Vec<&str> = list.iter().map(|p| p.name.as_str()).collect();
            names.sort();
            names.dedup();
            assert_eq!(names.len(), list.len(), "doppelte Namen");
            for p in &list {
                let v = Values::parse(&p.text);
                for k in all_keys {
                    assert!(v.text(k).is_some(), "{}: Schlüssel {k} fehlt", p.name);
                }
                assert!(carts.iter().any(|c| Some(c.name.as_str()) == v.text("phono_cart")), "{}: Tonabnehmer", p.name);
                assert!(styli.iter().any(|c| Some(c.name.as_str()) == v.text("phono_stylus")), "{}: Nadel", p.name);
                assert!(p.description.len() > 40, "{}: Beschreibung", p.name);
            }
        }
        // Reine Phonopresets enthalten nichts von der Röhre, Gesamtpresets beides
        for p in factory(Kind::Phono) {
            let v = Values::parse(&p.text);
            assert!(v.text("preamp").is_none() && v.text("tolerance").is_none(), "{}", p.name);
        }
        for p in factory(Kind::Total) {
            assert!(Values::parse(&p.text).text("preamp").is_some(), "{}", p.name);
        }
        assert!(Kind::Tube.owns("preamp") && !Kind::Tube.owns("phono_cart") && Kind::Phono.owns("phono_cart") && !Kind::Phono.owns("seed") && Kind::Total.owns("anything"));
    }

    use super::*;

    fn temp_dir(tag: &str) -> PathBuf {
        let d = std::env::temp_dir().join(format!("atp_presets_{tag}_{}", std::process::id()));
        let _ = std::fs::remove_dir_all(&d);
        d
    }

    #[test]
    fn factory_presets_are_complete_and_named_uniquely() {
        let list = factory(Kind::Tube);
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
        for p in factory(Kind::Tube).into_iter().chain(factory(Kind::Total)) {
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
