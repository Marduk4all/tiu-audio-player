//! Sprache der Oberfläche: Deutsch oder Englisch.
//!
//! Beim ersten Start gilt Deutsch, wenn die Systemsprache Deutsch ist, sonst Englisch; die Wahl über die
//! Flaggen wird in `settings.txt` gemerkt. Bausteinnamen (Röhren, Schaltungen, Kabel, Presets) bleiben in den
//! Dateien deutsch, weil sie als Schlüssel dienen; angezeigt wird ihre englische Entsprechung (`name`, `text`).

use std::sync::atomic::{AtomicU8, Ordering};

#[derive(Debug, Clone, Copy, PartialEq, Eq, Default)]
pub enum Lang {
    #[default]
    En,
    De,
}

#[cfg_attr(test, allow(dead_code))]
static LANG: AtomicU8 = AtomicU8::new(0);

// In Tests gilt die Sprache je Thread (Tests laufen parallel und dürfen einander nicht beeinflussen).
#[cfg(test)]
thread_local! {
    static TEST_LANG: std::cell::Cell<Lang> = const { std::cell::Cell::new(Lang::En) };
}

#[cfg(not(test))]
pub fn set(lang: Lang) {
    LANG.store(if lang == Lang::De { 1 } else { 0 }, Ordering::Relaxed);
}

#[cfg(not(test))]
pub fn get() -> Lang {
    if LANG.load(Ordering::Relaxed) == 1 { Lang::De } else { Lang::En }
}

#[cfg(test)]
pub fn set(lang: Lang) {
    TEST_LANG.with(|l| l.set(lang));
}

#[cfg(test)]
pub fn get() -> Lang {
    TEST_LANG.with(|l| l.get())
}

pub fn is_en() -> bool {
    get() == Lang::En
}

/// Text in der gewählten Sprache.
pub fn t(de: &'static str, en: &'static str) -> &'static str {
    if is_en() { en } else { de }
}

/// Wie `format!`, mit deutschem und englischem Formattext (`tf!("{} Titel", "{} tracks", n)`).
#[macro_export]
macro_rules! tf {
    ($de:literal, $en:literal $(, $arg:expr)* $(,)?) => {
        if $crate::i18n::is_en() { format!($en $(, $arg)*) } else { format!($de $(, $arg)*) }
    };
}

/// Zahl mit Dezimalkomma (Deutsch) bzw. -punkt (Englisch).
pub fn num(v: f64, decimals: usize) -> String {
    let s = format!("{v:.decimals$}");
    if is_en() { s } else { s.replace('.', ",") }
}

/// Sprache aus einem Gebietsschema-Namen wie „de-DE“ oder „en_US“.
pub fn from_locale(locale: &str) -> Lang {
    if locale.trim().to_ascii_lowercase().starts_with("de") { Lang::De } else { Lang::En }
}

/// Systemsprache: Deutsch, wenn das System auf Deutsch steht, sonst Englisch.
pub fn detect() -> Lang {
    sys_locale::get_locale().map_or(Lang::En, |l| from_locale(&l))
}

/// Schlüssel für `settings.txt`.
pub fn key(lang: Lang) -> &'static str {
    if lang == Lang::De { "de" } else { "en" }
}

pub fn from_key(s: &str) -> Option<Lang> {
    match s {
        "de" => Some(Lang::De),
        "en" => Some(Lang::En),
        _ => None,
    }
}

/// (deutscher Name, englischer Name, englische Beschreibung); Beschreibung leer, wenn es keine gibt.
const NAMES: &[(&str, &str, &str)] = &[
    ("ECC81, eine Stufe", "ECC81, single stage", "A common-cathode stage with a medium to high gain factor."),
    ("ECC82, eine Stufe", "ECC82, single stage", "A common-cathode stage with a medium gain factor, softer and more linear."),
    ("ECC83, eine Stufe", "ECC83, single stage", "A common-cathode stage with a high gain factor, strong second harmonic."),
    ("ECC83, zwei Stufen", "ECC83, two stages", "Two common-cathode stages with a level divider between them: very clean at low levels, the second harmonics partly cancel, at high levels the third dominates."),
    ("ECC83, Kathodenfolger", "ECC83, cathode follower", "Buffer stage without voltage gain, very low distortion."),
    ("Direkt, ohne Übertrager", "Direct, no transformer", "No transformer in the signal path."),
    ("Übertrager, klein", "Transformer, small", "Small transformer: 80 Hz to 12 kHz, much narrower bandwidth."),
    ("Übertrager, vollbandig", "Transformer, full range", "Good output transformer: 25 Hz to 30 kHz."),
    ("EL34 Eintakt, Übertrager", "EL34 single-ended, transformer", "One EL34 pentode in single-ended operation (class A, 350 V, 60 mA, 3.5 kΩ load) with an output transformer, 40 Hz to 20 kHz (DC magnetisation and core saturation in the bass, slight treble resonance). Typical: mostly H2, asymmetric limiting. Power supply: tube rectifier, reservoir capacitor, choke and second capacitor (sag on loud bass, residual hum at twice the mains frequency). Parameters after Koren, operating point computed by the model, with light feedback of 3 dB."),
    ("EL34 Gegentakt, Übertrager", "EL34 push-pull, transformer", "Two EL34 pentodes in push-pull (high quiescent current: 35 mA per tube, class AB with a large class A region, 350 V, 8 kΩ plate to plate) with an output transformer, 25 Hz to 30 kHz (the core saturates only at large drive below about 22 Hz, slight treble resonance). Even harmonics cancel, H3 remains. Second tube 2 % different (pair tolerance). Before it a long-tailed pair as phase inverter (tubes and resistors vary with the component tolerance). Feedback of 6 dB from the transformer output (lowers distortion and output resistance, damps the speaker). Parameters after Koren."),
    ("EL34 Gegentakt, Klasse AB", "EL34 push-pull, class AB", "Two EL34 in push-pull with low quiescent current (12 mA per tube, class AB, 350 V, 8 kΩ plate to plate), transformer 25 Hz to 30 kHz (core saturation below about 22 Hz at large drive, slight treble resonance). At small levels both tubes work together (slight crossover distortion), at large levels one takes over alternately. Current rises with level: the supply (150 Ω, 100 µF, tube rectifier) sags, loud peaks get a little softer. Second tube 2 % different. Before it a cathodyne as phase inverter (resistors vary with the component tolerance, unequal values make the two phases unequal). 10 dB of feedback from the transformer output (reduces crossover distortion, lowers output resistance). Parameters after Koren."),
    ("EL34 Gegentakt, ideales Paar", "EL34 push-pull, matched pair", "Like “EL34 push-pull, transformer”, but with perfectly matched tubes: the even harmonics disappear completely. For comparison and listening tests; real pairs do not exist."),
    ("Ideal (konstante Last)", "Ideal (constant load)", "No speaker: the load is constant, the output resistance of the power stage has no effect."),
    ("Regalbox 8 Ω", "Bookshelf 8 Ω", "Small closed box: resonance at 55 Hz, impedance between 6.5 and 35 Ω. Simplified: one resonant circuit plus voice-coil inductance, no crossover."),
    ("Breitbänder 8 Ω", "Full-range 8 Ω", "Single full-range driver: high resonance at 90 Hz, very large impedance swing (6.8 to 45 Ω). Reacts most strongly to the output resistance."),
    ("Standbox 4 Ω", "Floorstander 4 Ω", "Large floorstanding speaker: resonance at 35 Hz, low impedance (5.5 to 25 Ω) and larger inductance. Loads the amplifier more."),
    ("Zweiwege-Standbox 4 Ω", "Two-way floorstander 4 Ω", "Two-way speaker with a second-order crossover at about 2.5 kHz: 17 cm woofer (resonance 40 Hz, 5.8 Ω) and tweeter (5.5 Ω). The crossover makes the impedance ripple above 1 kHz and loads the amplifier differently from a single driver. Only the voltage at the speaker is computed, not the sound."),
    // Kabel
    ("Ideal (kein Kabel)", "Ideal (no cable)", ""),
    ("Lautsprecherkabel 2,5 mm², 3 m", "Speaker cable 2.5 mm², 3 m", ""),
    ("Klingeldraht 0,75 mm², 5 m", "Bell wire 0.75 mm², 5 m", ""),
    ("Dünnes Kabel 0,2 mm², 10 m", "Thin cable 0.2 mm², 10 m", ""),
    ("Schlechtes Kabel (oxidiert, 8 m)", "Bad cable (oxidised, 8 m)", ""),
    // Klang-Presets
    ("Start-Preset (Willkommen!)", "Start preset (Welcome!)", "The setting at the first start of the player: ECC83 with two stages, EL34 in push-pull with transformer (6 dB feedback), small bookshelf speaker. Preamp level +4 dB above the default, speaker mix 80 %, component tolerance 50 %, hum and noise at −80 dBFS, all details on (except warm-up). The starting point at which everything built so far could be checked; the +4 dB is an estimate."),
    ("Eintakt-Hi-Fi (Klasse A)", "Single-ended hi-fi (class A)", "The classic single-ended hi-fi: soft preamp, one EL34 in class A single-ended operation with a tube rectifier and choke supply, little feedback, full-range speaker. A lot of second harmonic, soft bass, a little hum. An approximation of devices of this type, not a copy of a specific model."),
    ("Gegentakt-Hi-Fi (Williamson-Art)", "Push-pull hi-fi (Williamson style)", "Classic 1950s push-pull hi-fi amplifier: two preamp tubes, EL34 in push-pull (large class A region), strong feedback, good two-way speaker. Clean, calm, little distortion; the tubes colour the sound mainly at high levels. An approximation of the design type, not a specific model."),
    ("Gegentakt Klasse AB (Hi-Fi der 1960er)", "Push-pull class AB (1960s hi-fi)", "Powerful class AB push-pull amplifier: low quiescent current, supply with tube rectifier (noticeable sag on loud passages), 10 dB feedback. Tight, dynamic, slight crossover distortion at small levels, more distortion at volume. An approximation of the design type."),
    ("Gitarren-Combo-Art (Gegentakt, ohne Gegenkopplung)", "Guitar combo style (push-pull, no feedback)", "Design of a tube combo: a high-gain preamp, push-pull power stage without any feedback, full-range speaker, high level. Strong saturation, lively sound, more hum, noise and microphonics than hi-fi. For listening to music as a stylistic device; not a guitar amplifier model with tone controls."),
    ("Kleines Röhrenradio", "Small tube radio", "A simple post-war tube radio: small preamp, small output transformer with a narrow frequency range (80 Hz to 12 kHz), small full-range speaker, cheap cable, light ageing, audible hum. Mid-range heavy, without bass and sparkle."),
    ("Röhrenvorstufe, sauber (vor Transistor-Endstufe)", "Tube preamp, clean (before a transistor power amp)", "Only a tube preamp (two triode stages) in front of a neutral power stage without transformer and without speaker influence: the light colouration of a tube preamp, otherwise clear. A good starting point for listening comparisons."),
    ("Warm und gesättigt (Eintakt, stark angefahren)", "Warm and saturated (single-ended, driven hard)", "Single-ended amplifier run at its limit: high level, no feedback, bookshelf speaker with resonance. Soft saturation with a lot of second and third harmonic, compression on loud passages. Deliberately exaggerates so the tube colouration is clearly audible."),
    ("Gealterter Hi-Fi-Verstärker", "Aged hi-fi amplifier", "An old push-pull amplifier with tired tubes: strong ageing (less gain and current), large component tolerance, noticeable hum and noise, audible microphonics, bookshelf speaker, oxidised cable. Duller and more restless than when new."),
    ("Neutral (kaum Färbung)", "Neutral (hardly any colouration)", "Almost unchanged signal: a cathode follower as buffer stage, no transformer, ideal load, all components exactly equal. A reference for comparing; the other presets show what changes against it."),
];

/// Anzeigename eines Bausteins oder Presets: der englische, wenn Englisch gewählt ist und es einen gibt.
pub fn name(de: &str) -> String {
    if is_en() {
        if let Some((_, en, _)) = NAMES.iter().find(|(d, _, _)| *d == de) {
            return en.to_string();
        }
    }
    de.to_string()
}

/// Beschreibung eines Bausteins oder Presets: die englische, wenn Englisch gewählt ist, sonst `de_text`.
pub fn text(de_name: &str, de_text: &str) -> String {
    if is_en() {
        if let Some((_, _, en)) = NAMES.iter().find(|(d, _, e)| *d == de_name && !e.is_empty()) {
            return en.to_string();
        }
    }
    de_text.to_string()
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn locale_names_map_to_languages() {
        assert_eq!(from_locale("de-DE"), Lang::De);
        assert_eq!(from_locale("de_AT"), Lang::De);
        assert_eq!(from_locale("DE"), Lang::De);
        assert_eq!(from_locale("en-US"), Lang::En);
        assert_eq!(from_locale("fr-FR"), Lang::En);
        assert_eq!(from_locale(""), Lang::En);
    }

    #[test]
    fn every_catalog_and_factory_name_has_a_translation() {
        let catalog = tube_dsp::Catalog::builtin();
        for slot in [tube_dsp::Slot::Preamp, tube_dsp::Slot::Output, tube_dsp::Slot::Speaker] {
            for s in catalog.sections(slot) {
                let row = NAMES.iter().find(|(d, _, _)| *d == s.name);
                assert!(row.is_some_and(|r| !r.2.is_empty()), "keine englische Fassung für {}", s.name);
            }
        }
        for (name, _, _) in tube_dsp::speaker::CABLES.iter().map(|(n, c)| (*n, c, ())) {
            assert!(NAMES.iter().any(|(d, _, _)| *d == name), "kein englischer Name für Kabel {name}");
        }
        for p in crate::presets::factory() {
            let row = NAMES.iter().find(|(d, _, _)| *d == p.name);
            assert!(row.is_some_and(|r| !r.2.is_empty()), "keine englische Fassung für Preset {}", p.name);
        }
    }

    #[test]
    fn switching_the_language_changes_texts() {
        set(Lang::En);
        assert_eq!(t("Hallo", "Hello"), "Hello");
        assert_eq!(name("Regalbox 8 Ω"), "Bookshelf 8 Ω");
        assert_eq!(num(1.5, 1), "1.5");
        set(Lang::De);
        assert_eq!(t("Hallo", "Hello"), "Hallo");
        assert_eq!(name("Regalbox 8 Ω"), "Regalbox 8 Ω");
        assert_eq!(num(1.5, 1), "1,5");
        set(Lang::En);
    }
}
