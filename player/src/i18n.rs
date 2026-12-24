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
    // Tonabnehmer
    ("MM, Standard", "MM, standard", "Moving-magnet cartridge with medium inductance (500 mH, 1.2 kΩ). At the usual termination of 47 kΩ and 200 pF (cable and input) the treble resonance around 10 kHz lifts the level by about 0.8 dB, and above it the level falls (about −3 dB at 20 kHz). More cable capacitance strengthens the resonance and moves it down. A generic type, not a specific model; the values are assumptions, the curve follows from the equivalent circuit."),
    ("MM, hochinduktiv", "MM, high inductance", "Moving-magnet cartridge with high inductance (700 mH, 1.8 kΩ). Reacts more strongly to cable capacitance: at 47 kΩ and 300 pF about +1 dB at 7.5 kHz, then falling steeply (about −9 dB at 20 kHz). A generic type, the values are assumptions, the curve follows from the equivalent circuit."),
    ("MC, niedrige Impedanz", "MC, low impedance", "Moving-coil cartridge with a very small coil (15 µH, 6 Ω). The resonance is far above the audible range, the frequency response is flat, and the load hardly changes it (Stereophile, MC measurement, 100 to 5 Ω); in the model the level at 20 kHz drops by about 0.1 dB at 5 Ω. The load mainly changes the level, which is matched at 1 kHz here. A generic type, the values are assumptions."),
    ("MM, ungerade Oberwellen", "MM, odd harmonics", "Moving-magnet cartridge with the same electrical design as “MM, standard”, but different distortion: hardly any second harmonic, instead odd harmonics that increase clearly above about 10 cm/s groove velocity (1.5 % third harmonic at 20 cm/s). Modelled after a Stereophile measurement of a cartridge with this behaviour; the values are assumptions. It shows that “vinyl = even harmonics” does not hold for every cartridge."),
    ("Sphärisch 18 µm", "Spherical 18 µm", "Spherical stylus (about 0.7 mil): fills the groove most coarsely and follows fine waves worst, the tracing distortion is greatest. The radius is a usual value for this type, not a measurement of a specific model."),
    ("Elliptisch 8 µm", "Elliptical 8 µm", "Elliptically ground stylus: its radius along the groove is small (8 µm here), it follows the waves better and distorts much less than a spherical one. A usual value for this type, not a measurement of a specific model."),
    ("Linienkontakt 4 µm", "Line contact 4 µm", "Stylus with line contact (Shibata or fine-line type): the radius along the groove is very small (4 µm here), the tracing distortion is the smallest. A usual value for this type, not a measurement of a specific model."),
    ("MC, mittlere Impedanz", "MC, medium impedance", "Moving-coil cartridge with a somewhat larger coil (100 µH, 40 Ω). Flat frequency response like any MC, the load only affects the level. A generic type, the values are assumptions."),
    // Kabel
    ("Ideal (kein Kabel)", "Ideal (no cable)", ""),
    ("Lautsprecherkabel 2,5 mm², 3 m", "Speaker cable 2.5 mm², 3 m", ""),
    ("Klingeldraht 0,75 mm², 5 m", "Bell wire 0.75 mm², 5 m", ""),
    ("Dünnes Kabel 0,2 mm², 10 m", "Thin cable 0.2 mm², 10 m", ""),
    ("Schlechtes Kabel (oxidiert, 8 m)", "Bad cable (oxidised, 8 m)", ""),
    // Klang-Presets
    ("Start-Preset Röhre (Willkommen!)", "Start preset tube (Welcome!)", "The setting at the first start of the player: ECC83 with two stages, EL34 in push-pull with transformer (6 dB feedback), small bookshelf speaker. Preamp level at the default, speaker mix 80 %, component tolerance 50 %, hum and noise at −80 dBFS, all details on (except warm-up). The starting point at which everything built so far could be checked; the values are estimates."),
    ("Eintakt-Hi-Fi (Klasse A)", "Single-ended hi-fi (class A)", "The classic single-ended hi-fi: soft preamp, one EL34 in class A single-ended operation with a tube rectifier and choke supply, little feedback, full-range speaker. A lot of second harmonic, soft bass, a little hum. An approximation of devices of this type, not a copy of a specific model."),
    ("Gegentakt-Hi-Fi (Williamson-Art)", "Push-pull hi-fi (Williamson style)", "Classic 1950s push-pull hi-fi amplifier: two preamp tubes, EL34 in push-pull (large class A region), strong feedback, good two-way speaker. Clean, calm, little distortion; the tubes colour the sound mainly at high levels. An approximation of the design type, not a specific model."),
    ("Gegentakt Klasse AB (Hi-Fi der 1960er)", "Push-pull class AB (1960s hi-fi)", "Powerful class AB push-pull amplifier: low quiescent current, supply with tube rectifier (noticeable sag on loud passages), 10 dB feedback. Tight, dynamic, slight crossover distortion at small levels, more distortion at volume. An approximation of the design type."),
    ("Gitarren-Combo-Art (Gegentakt, ohne Gegenkopplung)", "Guitar combo style (push-pull, no feedback)", "Design of a tube combo: a high-gain preamp, push-pull power stage without any feedback, full-range speaker, high level. Strong saturation, lively sound, more hum, noise and microphonics than hi-fi. For listening to music as a stylistic device; not a guitar amplifier model with tone controls."),
    ("Kleines Röhrenradio", "Small tube radio", "A simple post-war tube radio: small preamp, small output transformer with a narrow frequency range (80 Hz to 12 kHz), small full-range speaker, cheap cable, light ageing, audible hum. Mid-range heavy, without bass and sparkle."),
    ("Röhrenvorstufe, sauber (vor Transistor-Endstufe)", "Tube preamp, clean (before a transistor power amp)", "Only a tube preamp (two triode stages) in front of a neutral power stage without transformer and without speaker influence: the light colouration of a tube preamp, otherwise clear. A good starting point for listening comparisons."),
    ("Warm und gesättigt (Eintakt, stark angefahren)", "Warm and saturated (single-ended, driven hard)", "Single-ended amplifier run at its limit: high level, no feedback, bookshelf speaker with resonance. Soft saturation with a lot of second and third harmonic, compression on loud passages. Deliberately exaggerates so the tube colouration is clearly audible."),
    ("Gealterter Hi-Fi-Verstärker", "Aged hi-fi amplifier", "An old push-pull amplifier with tired tubes: strong ageing (less gain and current), large component tolerance, noticeable hum and noise, audible microphonics, bookshelf speaker, oxidised cable. Duller and more restless than when new."),
    ("Neutral (kaum Färbung)", "Neutral (hardly any colouration)", "Almost unchanged signal: a cathode follower as buffer stage, no transformer, ideal load, all components exactly equal. A reference for comparing; the other presets show what changes against it."),
    ("Start-Preset Vinyl (Willkommen!)", "Start preset vinyl (Welcome!)", "The setting of the record at the first start: MM cartridge at 47 kΩ and 200 pF, elliptical stylus, outermost groove, limiter at −3 dB, bass below 150 Hz mono, all quirks and all disturbances on (rumble −60 dB, speed variation 0.1 %, crackle 4 impulses per second, groove noise −62 dB). The starting point for checking everything that was built; all numbers are assumptions."),
    ("Start-Preset Gesamt (Willkommen!)", "Start preset overall (Welcome!)", "The setting at the first start, record and tube together: the tube start preset (ECC83 with two stages, EL34 push-pull, small bookshelf speaker) behind the record start preset (MM cartridge, elliptical stylus, all quirks and disturbances on). The starting point for checking everything that was built."),
    ("Platte neutral (kaum Färbung)", "Vinyl neutral (hardly any colouration)", "All quirks of the record switched off: no limiter, no bass mono, no distortion, no crosstalk, exact equalisation. Only the flat frequency response of an MC cartridge remains. A reference for comparing."),
    ("Typisches MM-System, elliptische Nadel", "Typical MM cartridge, elliptical stylus", "The normal case: MM cartridge at 47 kΩ and 200 pF, elliptical stylus, middle of the record. All quirks on: about 1 % second harmonic at moderate level, slight treble lift from the resonance, channel separation around 28 dB, bass below 150 Hz mono. Plus the disturbances of an ordinary turntable: faint rumble, 0.1 % speed variation, occasional crackle, fine hiss."),
    ("Feines MC-System, Linienkontakt", "Fine MC cartridge, line-contact stylus", "A high-quality setup: MC cartridge with a line-contact stylus, on the outside of the record. Flat frequency response, little distortion, good channel separation, disturbances of a good turntable (faint rumble, 0.05 % speed variation, rare crackle, little hiss). Limiter and bass mono stay, they belong to the record."),
    ("Alte Pressung, Innenrille", "Old pressing, inner groove", "A plain MM cartridge with a spherical stylus, on the inside of the record: audible distortion of the treble, a resonance with lift, weaker channel separation. Limiter at −6 dB, bass mono up to 250 Hz (small pressing). Rumble, speed variation (0.16 %), crackle and groove noise are on."),
    ("Klirrender Tonabnehmer, laut gespielt", "Distorting cartridge, played loud", "The cartridge with odd harmonics (Stereophile measurement): only from about 10 cm/s, that is at loud music, a third harmonic is added. Elliptical stylus, middle of the record, with the disturbances of an ordinary turntable."),
    ("MM an Röhren-Phono (passiv)", "MM on tube phono stage (passive)", "A typical MM cartridge on a tube phono stage with a passive RIAA network: two triode stages with the equalisation between them. The input capacitance of the tube (Miller) loads the cartridge, plus some tube noise and second harmonic. The classic tube sound of the record; all numbers are assumptions."),
    ("MM an Transistor-Phono (nüchtern)", "MM on transistor phono stage (sober)", "A typical MM cartridge on a transistor phono stage with the equalisation in the feedback: two directly coupled stages, little noise, low input capacitance and low distortion. The sober combination found in many systems of the 1970s; all numbers are assumptions."),
    ("MC mit Übertrager 1:30", "MC with step-up transformer 1:30", "A low-impedance MC cartridge with a very small output voltage on a 1:30 step-up transformer in front of a transistor stage. The transformer limits the band a little and colours mainly low frequencies at high level through its core (third harmonic). Line-contact stylus, outer groove, disturbances of a good turntable."),
    ("MC mit Übertrager 1:20 an Röhre", "MC with step-up transformer 1:20 on tube", "A high-end setup: a medium-impedance MC cartridge on a 1:20 transformer, followed by the tube phono stage with equalisation in the feedback. The transformer raises the voltage without noise, the tube colours softly. Line-contact stylus, outer groove, quiet turntable."),
    ("Verzogene Platte, schwerer Arm", "Warped record, heavy arm", "A deliberate extreme case: a heavy tonearm (30 g) on a very soft cartridge (compliance 30), so the arm resonance is at about 5 Hz, right in the range a warped record (1.5 mm) excites. The bass pumps, the rumble rises. High-inductance MM cartridge, spherical stylus, inner groove."),
    ("Digital pur (kaum Färbung)", "Pure digital (hardly any colouration)", "Both chains at reference: neutral record and neutral tube. For comparing with the other combinations."),
    ("Hi-Fi-Anlage der 1960er mit Platte", "1960s hi-fi system with a record", "Push-pull class AB amplifier with a typical MM cartridge: the classic set-up of turntable and tube amplifier."),
    ("Warmer Plattenabend", "Warm record evening", "Single-ended amplifier driven hard, with a fine MC cartridge: soft and warm, but with little distortion from the record."),
    ("Küchenradio mit alter Platte", "Kitchen radio with an old record", "Small tube radio with a worn pressing and a spherical stylus on the inner groove, with rumble, wavering pitch, crackle and noise."),
    ("Gealterte Anlage", "Aged system", "Aged hi-fi amplifier with a distorting cartridge: everything that is audible on old systems, together."),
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
        for c in phono_dsp::cartridges() {
            let row = NAMES.iter().find(|(d, _, _)| *d == c.name);
            assert!(row.is_some_and(|r| !r.2.is_empty()), "keine englische Fassung für Tonabnehmer {}", c.name);
        }
        for st in phono_dsp::styli() {
            let row = NAMES.iter().find(|(d, _, _)| *d == st.name);
            assert!(row.is_some_and(|r| !r.2.is_empty()), "keine englische Fassung für Nadel {}", st.name);
        }
        for (name, _, _) in tube_dsp::speaker::CABLES.iter().map(|(n, c)| (*n, c, ())) {
            assert!(NAMES.iter().any(|(d, _, _)| *d == name), "kein englischer Name für Kabel {name}");
        }
        for p in crate::presets::Kind::ALL.into_iter().flat_map(crate::presets::factory) {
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
