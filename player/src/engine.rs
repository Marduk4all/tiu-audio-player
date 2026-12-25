//! Wiedergabe: Decoder-Thread -> Ringpuffer -> Audio-Callback.
//!
//! * Der Decoder-Thread dekodiert MP3, M4A, FLAC, Ogg, WAV, AIFF (symphonia), wandelt auf Stereo und die
//!   Abtastrate des Ausgabegeräts (rubato) und füllt den Puffer (rtrb).
//! * Der Audio-Callback (cpal) liest nur aus dem Puffer: keine Sperren, keine
//!   Speicheranforderungen, keine Dateizugriffe.
//!
//! Der Puffer ist absichtlich klein (ca. 200 ms), damit später Regler des
//! Röhrenmodells schnell hörbar wirken.

use crate::eq::{self, Eq};
use crate::roomeq::{self, PinkNoise, RoomEq};
use crate::loudness::{self, Loudness};
use crate::truepeak::{TruePeakLimiter, WARN_REDUCTION_DB};
use std::cell::{Cell, RefCell};
use std::path::{Path, PathBuf};
use std::sync::Mutex;
use std::sync::atomic::{AtomicBool, AtomicU32, AtomicU64, Ordering};
use std::sync::mpsc::{self, Receiver, Sender, TryRecvError};
use std::sync::Arc;
use std::thread::{self, JoinHandle};
use std::time::{Duration, Instant};

use audioadapter_buffers::direct::InterleavedSlice;
use cpal::traits::{DeviceTrait, StreamTrait};
use cpal::{FromSample, SampleFormat, SizedSample, Stream, StreamConfig};
use rtrb::{Consumer, Producer, RingBuffer};
use rubato::{Fft, FixedSync, Resampler};
use symphonia::core::errors::Error as SymError;
use crate::source::Source;
use phono_dsp::{CartridgeSpec, PhonoFeature, PhonoLevel, PhonoModel, PhonoPreamp, PhonoSettings, StepUp, StylusSpec};
use tube_dsp::{Catalog, Feature, Slot, TableCache, Tolerance, TubeModel};

/// Rückmeldungen des Decoder-Threads. `generation` gehört zum `play`-Aufruf.
#[derive(Debug, Clone)]
pub enum Event {
    /// Der Titel ist vollständig dekodiert (der Puffer spielt noch den Rest).
    Finished { generation: u64 },
    /// Die Datei ließ sich nicht abspielen (defekt oder nicht lesbar).
    Failed { generation: u64, message: String },
}

enum Cmd {
    Play { path: PathBuf, generation: u64, flush: bool, start_s: f64 },
    Stop,
    /// Rosa Rauschen zum Einmessen, bis ein anderer Befehl kommt.
    Noise,
    Quit,
}

/// Zustand, den Decoder-Thread und Audio-Callback teilen.
struct Shared {
    paused: AtomicBool,
    /// Zähler: Decoder bittet den Callback, den Puffer zu leeren.
    flush_request: AtomicU64,
    /// Der Callback bestätigt hier die erledigte Anforderung.
    flush_ack: AtomicU64,
    /// Röhrenmodell umgehen (Bypass).
    tube_bypass: AtomicBool,
    /// Phonostrecke umgehen (Bypass); sie startet umgangen.
    phono_bypass: AtomicBool,
    /// Index des Tonabnehmers im Katalog, Lastwiderstand (Ω) und Lastkapazität (pF) als f32-Bits.
    phono_cart: AtomicU32,
    phono_load_ohm: AtomicU32,
    phono_load_pf: AtomicU32,
    /// Index der Nadelform im Katalog und Plattenposition (0 = außen, 1 = innen, f32-Bits).
    phono_stylus: AtomicU32,
    /// Bauart der Phonovorstufe (Index in `PhonoPreamp::ALL`).
    phono_preamp: AtomicU32,
    /// MC-Übertrager (Index in `StepUp::ALL`).
    phono_sut: AtomicU32,
    phono_pos: AtomicU32,
    phono_limiter: AtomicU32,
    phono_bass: AtomicU32,
    phono_levels: [AtomicU32; PhonoLevel::COUNT],
    /// Bitmaske der eingeschalteten Phono-Eigenschaften (`PhonoFeature::index`).
    phono_features: AtomicU32,
    /// Bauteilstreuung (0 bis 1, f32-Bits) und Startwert der Zufallsreihe.
    phono_tol: AtomicU32,
    phono_seed: AtomicU64,
    /// Kathodenkondensatoren aktiv (wandernder Arbeitspunkt).
    /// Bitmaske der eingeschalteten Eigenschaften (`tube_dsp::Feature::index`), Standard alle an.
    features: AtomicU32,
    /// Sparmodus: 0 aus, 1 Eco, 2 Eco+ (siehe `eco_tube_mask`).
    eco: AtomicU32,
    shared_supply: AtomicBool,
    source_ohm: AtomicU32,
    /// Gegenkopplung in dB; negativ = Wert der Endstufen-Voreinstellung.
    feedback_db: AtomicU32,
    /// Stärke der Mikrofonie (0 bis 1) und Zähler, der die Aufwärmphase neu startet.
    microphonics: AtomicU32,
    warm_gen: AtomicU32,
    /// Index in `tube_dsp::speaker::CABLES`.
    cable: AtomicU32,
    /// Presence der Gegenkopplung (0 bis 1, f32-Bits).
    presence: AtomicU32,
    /// Rechenlast des Audio-Threads: Rechenzeit durch Audiodauer, geglättet (f32-Bits, 1,0 = 100 %).
    cpu_load: AtomicU32,
    /// Zeitpunkt (ms seit dem Start) der letzten Messung, damit stehende Werte als leer gelten.
    cpu_stamp: AtomicU32,
    /// Brumm- und Rauschpegel (dBFS, Effektivwert) und Netzfrequenz; `OFF_DB` oder weniger = aus.
    hum_db: AtomicU32,
    noise_db: AtomicU32,
    mains_hz: AtomicU32,
    /// Aussteuerung des Röhrenmodells in dB (als f32-Bits).
    tube_drive_db: AtomicU32,
    /// Pegelsteller zwischen Vorstufe und Endstufe in dB (als f32-Bits).
    tube_stage_db: AtomicU32,
    /// Mischung vor/nach der Lautsprecherkurve (0 bis 1, als f32-Bits).
    speaker_mix: AtomicU32,
    /// Feste Reserve am Ausgang in dB (≤ 0, als f32-Bits); gilt für alles, auch für den Bypass.
    out_trim_db: AtomicU32,
    /// Lautstärke des Faders in dB (−∞ bis +10, als f32-Bits; ≤ `VOLUME_MIN_DB` heißt stumm).
    volume_db: AtomicU32,
    /// Stumm geschaltet (der Fader bleibt dabei stehen).
    muted: AtomicBool,
    /// Balance von −1 (links) bis +1 (rechts), als f32-Bits.
    balance: AtomicU32,
    /// Größte Ausgangspegel links und rechts seit dem letzten Abholen (f32-Bits, nicht negativ), nach allen Stufen.
    out_peak_l: AtomicU32,
    out_peak_r: AtomicU32,
    /// Ausgangs-Limiter (True Peak) eingeschaltet.
    out_limiter: AtomicBool,
    /// Grenze (dBTP) und Freigabezeit (ms) des Limiters, als f32-Bits.
    limiter_ceiling: AtomicU32,
    limiter_release: AtomicU32,
    /// Adaptive Loudness (hinter dem Fader, vor dem Limiter): ein, Stärke, Grenze (dB), Referenzpegel (dBFS),
    /// Glättung (s), Messung anhalten, nur den Unterschied hören; `loud_cal` fordert „Referenz setzen“ an.
    loud_on: AtomicBool,
    loud_strength: AtomicU32,
    loud_cap: AtomicU32,
    loud_ref: AtomicU32,
    /// Handeinstellung: Verschiebung des Referenzpegels in dB (wird von „Referenz setzen“ auf null gestellt).
    loud_offset: AtomicU32,
    loud_smooth: AtomicU32,
    loud_hold: AtomicBool,
    loud_delta: AtomicBool,
    loud_cal: AtomicBool,
    /// Vom Audio-Thread gemeldet: gemessener Pegel (dBFS, −200 = noch nichts) und die drei Verstärkungen.
    loud_level: AtomicU32,
    loud_gains: [AtomicU32; 3],
    /// EQ (Bass und Höhen, vor dem Fader): ein, Bass und Höhen in dB, Eckfrequenzen in Hz.
    eq_on: AtomicBool,
    eq_bass: AtomicU32,
    eq_treble: AtomicU32,
    eq_bass_hz: AtomicU32,
    eq_treble_hz: AtomicU32,
    eq_air: AtomicU32,
    eq_air_hz: AtomicU32,
    /// Raumkorrektur (nur Oberfläche und Decoder-Thread greifen zu, nie der Audio-Callback).
    room: Mutex<roomeq::Settings>,
    /// Zeitstempel (ms) des letzten hörbaren Eingriffs des Limiters, 0 = noch nie.
    limit_stamp: AtomicU32,
    /// Größte Absenkung des Limiters in dB seit dem letzten Abholen (f32-Bits, nicht negativ).
    limit_db: AtomicU32,
    /// Größte positive und negative Eingangsspitze seit dem letzten Abholen (f32-Bits, nicht negativ).
    peak_pos: AtomicU32,
    peak_neg: AtomicU32,
    /// Vom Callback gespielte Frames (zählt nur, wenn wirklich Daten gespielt wurden).
    consumed: AtomicU64,
    /// Das Ausgabegerät ist verschwunden oder der Stream unbrauchbar.
    output_lost: AtomicBool,
    /// Stand von `consumed`, bei dem der aktuelle Titel (ab `start_s`) beginnt.
    track_base: AtomicU64,
    /// Stelle im Titel (Sekunden, f64-Bits), an der die Wiedergabe begann (nach einem Sprung).
    start_s: AtomicU64,
}

/// Röhrenmodell im Decoder-Thread: liest die Regler und rechnet Stereo-Blöcke.
/// Ein neues Modell (Schaltungswechsel) kommt über einen Kanal und wird übergeblendet.
struct Dsp {
    /// Phonostrecke: sitzt im Signalweg vor dem Röhrenmodell.
    phono: PhonoModel,
    /// Oversampling der Platte (8, im Sparmodus 4); ein Wechsel baut das Modell neu.
    phono_factor: usize,
    phono_bypass: bool,
    phono_cfg: PhonoCfg,
    /// Eingang nach der Phonostrecke (Quelle für `model` und das einblendende Modell).
    staged: Vec<f32>,
    model: TubeModel,
    incoming: Option<Box<TubeModel>>,
    models: Receiver<Box<TubeModel>>,
    shared: Arc<Shared>,
    scratch: Vec<f32>,
    scratch_new: Vec<f32>,
    /// Letzte Stufe: True-Peak-Limiter vor der Soundkarte.
    limiter: TruePeakLimiter,
    /// Adaptive Loudness vor dem Limiter.
    loud: Loudness,
    /// EQ vor dem Fader.
    eq: Eq,
    /// Raumkorrektur vor dem Limiter, und das rosa Rauschen zum Einmessen.
    room: RoomEq,
    noise: PinkNoise,
    /// Zuletzt angewendeter Ausgangsgain (linear), wird weich auf den Sollwert geführt.
    trim_gain: f32,
    /// Aktuelle Verstärkung links und rechts durch Fader, Mute und Balance (wird je Block sanft nachgeführt).
    fader_gain: [f32; 2],
    fade_pos: usize,
    fade_len: usize,
    rate: u32,
    drive_db: f32,
    stage_db: f32,
    speaker_mix: f32,
    bypass: bool,
    features: u32,
    shared_supply: bool,
    source_ohm: f32,
    feedback_db: f32,
    microphonics: f32,
    presence: f32,
    cable: u32,
    warm_gen: u32,
    /// Frames seit dem Start der Aufwärmphase.
    warm_frames: u64,
    interference: [f32; 3],
    /// An den Puffer übergebene Frames (für die Positionsanzeige).
    pushed: u64,
}

/// Einstellungen der Phonostrecke, wie der Audio-Thread sie aus `Shared` liest.
#[derive(Clone, Copy, PartialEq)]
struct PhonoCfg {
    cart: u32,
    load_ohm: u32,
    load_pf: u32,
    stylus: u32,
    preamp: u32,
    sut: u32,
    pos: u32,
    limiter: u32,
    bass: u32,
    levels: [u32; PhonoLevel::COUNT],
    features: u32,
    tol: u32,
    seed: u64,
}

impl PhonoCfg {
    fn read(shared: &Shared) -> Self {
        Self {
            cart: shared.phono_cart.load(Ordering::Relaxed),
            load_ohm: shared.phono_load_ohm.load(Ordering::Relaxed),
            load_pf: shared.phono_load_pf.load(Ordering::Relaxed),
            stylus: shared.phono_stylus.load(Ordering::Relaxed),
            preamp: shared.phono_preamp.load(Ordering::Relaxed),
            sut: shared.phono_sut.load(Ordering::Relaxed),
            pos: shared.phono_pos.load(Ordering::Relaxed),
            limiter: shared.phono_limiter.load(Ordering::Relaxed),
            bass: shared.phono_bass.load(Ordering::Relaxed),
            levels: std::array::from_fn(|i| shared.phono_levels[i].load(Ordering::Relaxed)),
            features: shared.phono_features.load(Ordering::Relaxed) & !eco_phono_mask(shared.eco.load(Ordering::Relaxed)),
            tol: shared.phono_tol.load(Ordering::Relaxed),
            seed: shared.phono_seed.load(Ordering::Relaxed),
        }
    }

    /// Stellt `model` auf diese Einstellungen (ein Neuaufbau der Filter).
    fn apply(&self, model: &mut PhonoModel) {
        let list = phono_dsp::cartridges();
        let spec = &list[(self.cart as usize).min(list.len() - 1)];
        let styli = phono_dsp::styli();
        model.configure(&PhonoSettings {
            cartridge: spec,
            load_ohm: f32::from_bits(self.load_ohm) as f64,
            load_pf: f32::from_bits(self.load_pf) as f64,
            stylus: &styli[(self.stylus as usize).min(styli.len() - 1)],
            preamp: PhonoPreamp::ALL[(self.preamp as usize).min(PhonoPreamp::ALL.len() - 1)],
            step_up: StepUp::ALL[(self.sut as usize).min(StepUp::ALL.len() - 1)],
            position: f32::from_bits(self.pos) as f64,
            limiter_db: f32::from_bits(self.limiter) as f64,
            bass_mono_hz: f32::from_bits(self.bass) as f64,
            levels: self.levels.map(f32::from_bits),
            tolerance: Tolerance::new(f32::from_bits(self.tol) as f64, self.seed),
            features: self.features,
        });
    }
}

/// Pegel, ab dem eine Störung als ausgeschaltet gilt.
pub const OFF_DB: f32 = -100.0;

/// Alle Eigenschaften eingeschaltet (ein Bit je `Feature`).
const ALL_FEATURES: u32 = (1 << Feature::ALL.len()) - 1;

/// Beim Start eingeschaltet: alles außer der Aufwärmphase (die würde jeden Start leise beginnen lassen).
const DEFAULT_FEATURES: u32 = ALL_FEATURES & !(1 << Feature::WarmUp.index());

/// Zeitkonstante der Aufwärmphase in Sekunden (95 % nach dem Dreifachen).
const WARMUP_SECONDS: f64 = 8.0;

/// Setzt das gewählte Kabel (Index wird auf die Liste begrenzt).
fn apply_cable(m: &mut TubeModel, index: u32) {
    let list = &tube_dsp::speaker::CABLES;
    m.set_cable(list[(index as usize).min(list.len() - 1)].1);
}

/// Röhren-Eigenschaften, die der Sparmodus abschaltet: Eco die Brumm- und Mikrofonie-Anteile, Eco+ dazu die Gegenkopplung.
fn eco_tube_mask(eco: u32) -> u32 {
    let small = (1 << Feature::HeaterHum.index()) | (1 << Feature::Microphonics.index()) | (1 << Feature::SupplyRipple.index());
    match eco {
        0 => 0,
        1 => small,
        _ => small | (1 << Feature::Feedback.index()),
    }
}

/// Platten-Eigenschaften, die der Sparmodus abschaltet: die Störungen (Knistern, Rumpeln, Gleichlauf, Rauschen, Plattenschlag).
fn eco_phono_mask(eco: u32) -> u32 {
    if eco == 0 { 0 } else { PhonoFeature::DISTURBANCE_MASK }
}

/// Oversampling der Platte: 8× normal, 4× im Sparmodus.
fn phono_factor(eco: u32) -> usize {
    if eco == 0 { 8 } else { 4 }
}

/// Eigenschaften der Röhre, wie sie wirken: Wahl des Nutzers ohne das, was der Sparmodus abschaltet.
fn effective_features(shared: &Shared) -> u32 {
    shared.features.load(Ordering::Relaxed) & !eco_tube_mask(shared.eco.load(Ordering::Relaxed))
}

fn apply_features(m: &mut TubeModel, mask: u32) {
    for f in Feature::ALL {
        m.set_feature(f, mask & (1 << f.index()) != 0);
    }
}

/// Negativer Wert: die Gegenkopplung bleibt bei der Voreinstellung der Endstufe.
fn apply_feedback(m: &mut TubeModel, db: f32) {
    if db >= 0.0 {
        m.set_feedback_db(db as f64);
    }
}

fn apply_interference(m: &mut TubeModel, v: [f32; 3]) {
    let on = |d: f32| (d > OFF_DB).then_some(d as f64);
    m.set_interference(on(v[0]), on(v[1]), v[2] as f64);
}

impl Dsp {
    fn new(sample_rate: u32, shared: Arc<Shared>, mut model: TubeModel, models: Receiver<Box<TubeModel>>) -> Self {
        let shared_trim_bits = shared.out_trim_db.load(Ordering::Relaxed);
        let fader_gain = fader_target(&shared);
        let bypass = shared.tube_bypass.load(Ordering::Relaxed);
        let drive_db = f32::from_bits(shared.tube_drive_db.load(Ordering::Relaxed));
        let stage_db = f32::from_bits(shared.tube_stage_db.load(Ordering::Relaxed));
        let speaker_mix = f32::from_bits(shared.speaker_mix.load(Ordering::Relaxed));
        let features = effective_features(&shared);
        let shared_supply = shared.shared_supply.load(Ordering::Relaxed);
        let source_ohm = f32::from_bits(shared.source_ohm.load(Ordering::Relaxed));
        let feedback_db = f32::from_bits(shared.feedback_db.load(Ordering::Relaxed));
        let microphonics = f32::from_bits(shared.microphonics.load(Ordering::Relaxed));
        let cable = shared.cable.load(Ordering::Relaxed);
        let presence = f32::from_bits(shared.presence.load(Ordering::Relaxed));
        let warm_gen = shared.warm_gen.load(Ordering::Relaxed);
        let interference = Self::read_interference(&shared);
        apply_interference(&mut model, interference);
        model.set_bypass(bypass);
        apply_features(&mut model, features);
        model.set_shared_supply(shared_supply);
        model.set_source_ohm(source_ohm as f64);
        apply_feedback(&mut model, feedback_db);
        model.set_microphonics(microphonics as f64);
        apply_cable(&mut model, cable);
        model.set_presence(presence as f64);
        model.set_warmth(0.0);
        model.set_drive_db(drive_db as f64);
        model.set_stage_drive_db(stage_db as f64);
        model.set_speaker_mix(speaker_mix as f64);
        model.reset();
        let phono_bypass = shared.phono_bypass.load(Ordering::Relaxed);
        let phono_factor = phono_factor(shared.eco.load(Ordering::Relaxed));
        let mut phono = PhonoModel::with_factor(sample_rate as f32, phono_factor);
        let phono_cfg = PhonoCfg::read(&shared);
        phono_cfg.apply(&mut phono);
        phono.set_bypass(phono_bypass);
        Self {
            phono,
            phono_factor,
            phono_bypass,
            phono_cfg,
            staged: Vec::new(),
            model,
            incoming: None,
            models,
            shared,
            scratch: Vec::new(),
            scratch_new: Vec::new(),
            limiter: TruePeakLimiter::new(sample_rate),
            loud: Loudness::new(sample_rate),
            eq: Eq::new(sample_rate),
            room: RoomEq::new(sample_rate),
            noise: PinkNoise::default(),
            trim_gain: 10f32.powf(f32::from_bits(shared_trim_bits) / 20.0),
            fader_gain,
            fade_pos: 0,
            fade_len: (sample_rate as usize / 50).max(64), // 20 ms
            rate: sample_rate,
            drive_db,
            stage_db,
            speaker_mix,
            bypass,
            features,
            shared_supply,
            source_ohm,
            feedback_db,
            microphonics,
            presence,
            cable,
            warm_gen,
            warm_frames: 0,
            interference,
            pushed: 0,
        }
    }

    /// Aufwärmgrad 0 bis 1 seit dem Start der Aufwärmphase.
    fn warmth(&self) -> f64 {
        1.0 - (-(self.warm_frames as f64) / (self.rate as f64 * WARMUP_SECONDS)).exp()
    }

    fn read_interference(shared: &Shared) -> [f32; 3] {
        let f = |a: &AtomicU32| f32::from_bits(a.load(Ordering::Relaxed));
        [f(&shared.hum_db), f(&shared.noise_db), f(&shared.mains_hz)]
    }

    /// Nur für Tests: Modell mit fester Einstellung, dazu der Sender für Schaltungswechsel.
    #[cfg(test)]
    fn with(sample_rate: u32, bypass: bool, drive_db: f32) -> (Self, Sender<Box<TubeModel>>) {
        let shared = Arc::new(Shared {
            paused: AtomicBool::new(false),
            flush_request: AtomicU64::new(0),
            flush_ack: AtomicU64::new(0),
            tube_bypass: AtomicBool::new(bypass),
            phono_bypass: AtomicBool::new(true),
            phono_cart: AtomicU32::new(0),
            phono_load_ohm: AtomicU32::new((phono_dsp::cartridges()[0].load_ohm as f32).to_bits()),
            phono_load_pf: AtomicU32::new((phono_dsp::cartridges()[0].load_pf as f32).to_bits()),
            phono_stylus: AtomicU32::new(1),
            phono_preamp: AtomicU32::new(0),
            phono_sut: AtomicU32::new(0),
            phono_pos: AtomicU32::new(0.0f32.to_bits()),
            phono_limiter: AtomicU32::new((phono_dsp::model::DEFAULT_LIMITER_DB as f32).to_bits()),
            phono_bass: AtomicU32::new((phono_dsp::model::DEFAULT_BASS_MONO_HZ as f32).to_bits()),
            phono_levels: PhonoLevel::ALL.map(|l| AtomicU32::new(l.default_value().to_bits())),
            phono_features: AtomicU32::new(PhonoFeature::DEFAULT_MASK),
            phono_tol: AtomicU32::new(0.0f32.to_bits()),
            phono_seed: AtomicU64::new(1),
            features: AtomicU32::new(DEFAULT_FEATURES),
            eco: AtomicU32::new(0),
            shared_supply: AtomicBool::new(true),
            source_ohm: AtomicU32::new((tube_dsp::model::DEFAULT_SOURCE_OHM as f32).to_bits()),
            feedback_db: AtomicU32::new((-1.0f32).to_bits()),
            microphonics: AtomicU32::new((tube_dsp::model::DEFAULT_MICROPHONICS as f32).to_bits()),
            warm_gen: AtomicU32::new(0),
            cable: AtomicU32::new(0),
            presence: AtomicU32::new(0),
            cpu_load: AtomicU32::new(0),
            cpu_stamp: AtomicU32::new(0),
            hum_db: AtomicU32::new(OFF_DB.to_bits()),
            noise_db: AtomicU32::new(OFF_DB.to_bits()),
            mains_hz: AtomicU32::new(50.0f32.to_bits()),
            tube_drive_db: AtomicU32::new(drive_db.to_bits()),
            tube_stage_db: AtomicU32::new(0.0f32.to_bits()),
            speaker_mix: AtomicU32::new(1.0f32.to_bits()),
            out_trim_db: AtomicU32::new(0.0f32.to_bits()),
            volume_db: AtomicU32::new(0.0f32.to_bits()),
            muted: AtomicBool::new(false),
            balance: AtomicU32::new(0.0f32.to_bits()),
            out_peak_l: AtomicU32::new(0),
            out_peak_r: AtomicU32::new(0),
            out_limiter: AtomicBool::new(true),
            limiter_ceiling: AtomicU32::new((crate::truepeak::CEILING_DBTP as f32).to_bits()),
            limiter_release: AtomicU32::new(crate::truepeak::RELEASE_MS_DEFAULT.to_bits()),
            loud_on: AtomicBool::new(false),
            loud_strength: AtomicU32::new(crate::loudness::DEFAULT_STRENGTH.to_bits()),
            loud_cap: AtomicU32::new(crate::loudness::DEFAULT_CAP_DB.to_bits()),
            loud_ref: AtomicU32::new(crate::loudness::DEFAULT_REF_DB.to_bits()),
            loud_offset: AtomicU32::new(0f32.to_bits()),
            loud_smooth: AtomicU32::new(crate::loudness::DEFAULT_SMOOTH_S.to_bits()),
            loud_hold: AtomicBool::new(false),
            loud_delta: AtomicBool::new(false),
            loud_cal: AtomicBool::new(false),
            loud_level: AtomicU32::new(NO_LEVEL.to_bits()),
            loud_gains: [AtomicU32::new(0), AtomicU32::new(0), AtomicU32::new(0)],
            eq_on: AtomicBool::new(false),
            room: Mutex::new(roomeq::Settings::default()),
            eq_bass: AtomicU32::new(0f32.to_bits()),
            eq_treble: AtomicU32::new(0f32.to_bits()),
            eq_bass_hz: AtomicU32::new(crate::eq::DEFAULT_BASS_HZ.to_bits()),
            eq_treble_hz: AtomicU32::new(crate::eq::DEFAULT_TREBLE_HZ.to_bits()),
            eq_air: AtomicU32::new(0f32.to_bits()),
            eq_air_hz: AtomicU32::new(crate::eq::DEFAULT_AIR_HZ.to_bits()),
            limit_stamp: AtomicU32::new(0),
            limit_db: AtomicU32::new(0),
            peak_pos: AtomicU32::new(0),
            peak_neg: AtomicU32::new(0),
            consumed: AtomicU64::new(0),
            track_base: AtomicU64::new(0),
            start_s: AtomicU64::new(0),
            output_lost: AtomicBool::new(false),
        });
        let (tx, rx) = mpsc::channel();
        (Self::new(sample_rate, shared, TubeModel::new(sample_rate as f32), rx), tx)
    }

    /// Nur für Tests: Bypass, Ausgang = Eingang (um die Modelllatenz verzögert).
    #[cfg(test)]
    fn bypassed(sample_rate: u32) -> Self {
        Self::with(sample_rate, true, 0.0).0
    }

    fn sample_rate(&self) -> u32 {
        self.rate
    }

    /// Neuer Titel mit leerem Puffer: Filterzustände löschen.
    fn reset(&mut self) {
        self.phono.reset();
        self.limiter.reset();
        self.loud.reset();
        self.eq.reset();
        self.room.reset();
        self.model.reset();
        if let Some(m) = self.incoming.as_mut() {
            m.reset();
        }
    }

    fn now_ms() -> u32 {
        use std::sync::OnceLock;
        static T0: OnceLock<Instant> = OnceLock::new();
        T0.get_or_init(Instant::now).elapsed().as_millis() as u32
    }

    fn process_chunk(&mut self, input: &[f32]) -> &[f32] {
        self.pushed += (input.len() / 2) as u64;
        // Eingangsspitzen für die Anzeige. Bei nicht negativen Gleitkommazahlen ordnen die Bits wie die Werte.
        let (mut pos, mut neg) = (0.0f32, 0.0f32);
        for &v in input {
            pos = pos.max(v);
            neg = neg.max(-v);
        }
        self.shared.peak_pos.fetch_max(pos.to_bits(), Ordering::Relaxed);
        self.shared.peak_neg.fetch_max(neg.to_bits(), Ordering::Relaxed);

        // Neuestes Modell übernehmen und mit dem Überblenden beginnen.
        while let Ok(mut m) = self.models.try_recv() {
            // Der aktuelle Schalter, nicht der zuletzt gesehene: ein neues Modell im Bypass (Start der App mit gemerkter
            // Einstellung, Reglerbewegung) soll gar nicht erst rechnen
            m.set_bypass(self.shared.tube_bypass.load(Ordering::Relaxed));
            apply_features(&mut m, self.features);
            m.set_shared_supply(self.shared_supply);
            m.set_source_ohm(self.source_ohm as f64);
            apply_feedback(&mut m, self.feedback_db);
            m.set_microphonics(self.microphonics as f64);
            apply_cable(&mut m, self.cable);
            m.set_presence(self.presence as f64);
            m.set_warmth(self.warmth());
            apply_interference(&mut m, self.interference);
            m.set_drive_db(self.drive_db as f64);
            m.set_stage_drive_db(self.stage_db as f64);
            m.set_speaker_mix(self.speaker_mix as f64);
            m.reset();
            self.incoming = Some(m);
            self.fade_pos = 0;
        }
        let bypass = self.shared.tube_bypass.load(Ordering::Relaxed);
        if bypass != self.bypass {
            self.bypass = bypass;
            self.model.set_bypass(bypass);
            if let Some(m) = self.incoming.as_mut() {
                m.set_bypass(bypass);
            }
            // Schon vor dem ersten Ton im Bypass (gemerkt vom letzten Mal): das Modell muss gar nicht erst anlaufen
            if self.pushed <= (input.len() / 2) as u64 {
                self.model.reset();
                if let Some(m) = self.incoming.as_mut() {
                    m.reset();
                }
            }
        }
        let features = effective_features(&self.shared);
        if features != self.features {
            self.features = features;
            apply_features(&mut self.model, features);
            if let Some(m) = self.incoming.as_mut() {
                apply_features(m, features);
            }
        }
        let interference = Self::read_interference(&self.shared);
        if interference != self.interference {
            self.interference = interference;
            apply_interference(&mut self.model, interference);
            if let Some(m) = self.incoming.as_mut() {
                apply_interference(m, interference);
            }
        }
        let drive_db = f32::from_bits(self.shared.tube_drive_db.load(Ordering::Relaxed));
        if drive_db != self.drive_db {
            self.drive_db = drive_db;
            self.model.set_drive_db(drive_db as f64);
            if let Some(m) = self.incoming.as_mut() {
                m.set_drive_db(drive_db as f64);
            }
        }

        let stage_db = f32::from_bits(self.shared.tube_stage_db.load(Ordering::Relaxed));
        if stage_db != self.stage_db {
            self.stage_db = stage_db;
            self.model.set_stage_drive_db(stage_db as f64);
            if let Some(m) = self.incoming.as_mut() {
                m.set_stage_drive_db(stage_db as f64);
            }
        }

        let source_ohm = f32::from_bits(self.shared.source_ohm.load(Ordering::Relaxed));
        if source_ohm != self.source_ohm {
            self.source_ohm = source_ohm;
            self.model.set_source_ohm(source_ohm as f64);
            if let Some(m) = self.incoming.as_mut() {
                m.set_source_ohm(source_ohm as f64);
            }
        }

        let microphonics = f32::from_bits(self.shared.microphonics.load(Ordering::Relaxed));
        if microphonics != self.microphonics {
            self.microphonics = microphonics;
            self.model.set_microphonics(microphonics as f64);
            if let Some(m) = self.incoming.as_mut() {
                m.set_microphonics(microphonics as f64);
            }
        }

        let presence = f32::from_bits(self.shared.presence.load(Ordering::Relaxed));
        if presence != self.presence {
            self.presence = presence;
            self.model.set_presence(presence as f64);
            if let Some(m) = self.incoming.as_mut() {
                m.set_presence(presence as f64);
            }
        }

        let cable = self.shared.cable.load(Ordering::Relaxed);
        if cable != self.cable {
            self.cable = cable;
            apply_cable(&mut self.model, cable);
            if let Some(m) = self.incoming.as_mut() {
                apply_cable(m, cable);
            }
        }

        // Aufwärmphase: Neustart auf Knopfdruck, sonst läuft die Zeit mit der Musik
        let warm_gen = self.shared.warm_gen.load(Ordering::Relaxed);
        if warm_gen != self.warm_gen {
            self.warm_gen = warm_gen;
            self.warm_frames = 0;
        }
        self.warm_frames += (input.len() / 2) as u64;
        let warmth = self.warmth();
        self.model.set_warmth(warmth);
        if let Some(m) = self.incoming.as_mut() {
            m.set_warmth(warmth);
        }

        let feedback_db = f32::from_bits(self.shared.feedback_db.load(Ordering::Relaxed));
        if feedback_db != self.feedback_db {
            self.feedback_db = feedback_db;
            apply_feedback(&mut self.model, feedback_db);
            if let Some(m) = self.incoming.as_mut() {
                apply_feedback(m, feedback_db);
            }
        }

        let shared_supply = self.shared.shared_supply.load(Ordering::Relaxed);
        if shared_supply != self.shared_supply {
            self.shared_supply = shared_supply;
            self.model.set_shared_supply(shared_supply);
            if let Some(m) = self.incoming.as_mut() {
                m.set_shared_supply(shared_supply);
            }
        }

        let speaker_mix = f32::from_bits(self.shared.speaker_mix.load(Ordering::Relaxed));
        if speaker_mix != self.speaker_mix {
            self.speaker_mix = speaker_mix;
            self.model.set_speaker_mix(speaker_mix as f64);
            if let Some(m) = self.incoming.as_mut() {
                m.set_speaker_mix(speaker_mix as f64);
            }
        }

        let started = Instant::now();
        // Phonostrecke zuerst, dann das Röhrenmodell.
        let phono_bypass = self.shared.phono_bypass.load(Ordering::Relaxed);
        if phono_bypass != self.phono_bypass {
            self.phono_bypass = phono_bypass;
            self.phono.set_bypass(phono_bypass);
        }
        let factor = phono_factor(self.shared.eco.load(Ordering::Relaxed));
        let phono_cfg = PhonoCfg::read(&self.shared);
        if factor != self.phono_factor {
            self.phono_factor = factor;
            self.phono = PhonoModel::with_factor(self.rate as f32, factor);
            self.phono.set_bypass(phono_bypass);
            phono_cfg.apply(&mut self.phono);
            self.phono_cfg = phono_cfg;
        }
        if phono_cfg != self.phono_cfg {
            self.phono_cfg = phono_cfg;
            phono_cfg.apply(&mut self.phono);
        }
        let mut staged = std::mem::take(&mut self.staged);
        staged.clear();
        staged.extend_from_slice(input);
        self.phono.process_interleaved(&mut staged);
        let input: &[f32] = &staged;

        self.scratch.clear();
        self.scratch.extend_from_slice(input);
        self.model.process_interleaved(&mut self.scratch);

        if let Some(new) = self.incoming.as_mut() {
            self.scratch_new.clear();
            self.scratch_new.extend_from_slice(input);
            new.process_interleaved(&mut self.scratch_new);
            for (f, (old, new)) in self.scratch.chunks_exact_mut(2).zip(self.scratch_new.chunks_exact(2)).enumerate() {
                let t = ((self.fade_pos + f) as f32 / self.fade_len as f32).min(1.0);
                old[0] = old[0] * (1.0 - t) + new[0] * t;
                old[1] = old[1] * (1.0 - t) + new[1] * t;
            }
            self.fade_pos += input.len() / 2;
            if self.fade_pos >= self.fade_len {
                if let Some(done) = self.incoming.take() {
                    self.model = *done;
                }
            }
        }
        // Feste Reserve am Ausgang: derselbe Gain für Platte, Röhre und Bypass, damit A/B bei gleicher Lautstärke geht.
        let target = 10f32.powf(f32::from_bits(self.shared.out_trim_db.load(Ordering::Relaxed)) / 20.0);
        let frames = (self.scratch.len() / 2).max(1);
        let step = (target - self.trim_gain) / frames as f32;
        for frame in self.scratch.chunks_exact_mut(2) {
            self.trim_gain += step;
            frame[0] *= self.trim_gain;
            frame[1] *= self.trim_gain;
        }
        self.trim_gain = target;
        // EQ (Bass und Höhen): wie der Klangregler eines Verstärkers hinter der Röhre und vor dem Lautstärkesteller
        let eq_cfg = eq::Settings {
            on: self.shared.eq_on.load(Ordering::Relaxed),
            bass_db: f32::from_bits(self.shared.eq_bass.load(Ordering::Relaxed)),
            treble_db: f32::from_bits(self.shared.eq_treble.load(Ordering::Relaxed)),
            bass_hz: f32::from_bits(self.shared.eq_bass_hz.load(Ordering::Relaxed)),
            treble_hz: f32::from_bits(self.shared.eq_treble_hz.load(Ordering::Relaxed)),
            air_db: f32::from_bits(self.shared.eq_air.load(Ordering::Relaxed)),
            air_hz: f32::from_bits(self.shared.eq_air_hz.load(Ordering::Relaxed)),
        };
        self.eq.process(&mut self.scratch, &eq_cfg);
        // Fader, Mute und Balance: sanft nachgeführt, damit es nicht knackt
        let goal = fader_target(&self.shared);
        for ch in 0..2 {
            let step = (goal[ch] - self.fader_gain[ch]) / frames as f32;
            let mut g = self.fader_gain[ch];
            for frame in self.scratch.chunks_exact_mut(2) {
                g += step;
                frame[ch] *= g;
            }
            self.fader_gain[ch] = goal[ch];
        }
        // Adaptive Loudness: hinter dem Fader, denn dort kennt man den Pegel, der ankommt; vor dem Limiter
        let mut loud_cfg = loudness::Settings {
            on: self.shared.loud_on.load(Ordering::Relaxed),
            strength: f32::from_bits(self.shared.loud_strength.load(Ordering::Relaxed)),
            cap_db: f32::from_bits(self.shared.loud_cap.load(Ordering::Relaxed)),
            ref_db: f32::from_bits(self.shared.loud_ref.load(Ordering::Relaxed)) + f32::from_bits(self.shared.loud_offset.load(Ordering::Relaxed)),
            smooth_s: f32::from_bits(self.shared.loud_smooth.load(Ordering::Relaxed)),
            hold: self.shared.loud_hold.load(Ordering::Relaxed),
            delta: self.shared.loud_delta.load(Ordering::Relaxed),
        };
        if self.shared.loud_cal.swap(false, Ordering::Relaxed) {
            if let Some(level) = self.loud.level_db() {
                // Neue Referenz: die Handeinstellung beginnt wieder bei null
                loud_cfg.ref_db = level;
                self.shared.loud_ref.store(level.to_bits(), Ordering::Relaxed);
                self.shared.loud_offset.store(0f32.to_bits(), Ordering::Relaxed);
            }
        }
        let report = self.loud.process(&mut self.scratch, &loud_cfg);
        self.shared.loud_level.store(report.level_db.unwrap_or(NO_LEVEL).to_bits(), Ordering::Relaxed);
        for (slot, g) in self.shared.loud_gains.iter().zip([report.gains.low, report.gains.mid, report.gains.high]) {
            slot.store(g.to_bits(), Ordering::Relaxed);
        }
        self.finish_output();
        // Rechenlast: Rechenzeit dieses Blocks durch seine Audiodauer, geglättet über etwa eine Sekunde Audio
        let audio_s = (input.len() / 2) as f64 / self.rate as f64;
        if audio_s > 0.0 {
            let load = (started.elapsed().as_secs_f64() / audio_s) as f32;
            let k = (audio_s / 1.0).min(1.0) as f32;
            let old = f32::from_bits(self.shared.cpu_load.load(Ordering::Relaxed));
            self.shared.cpu_load.store((old + (load - old) * k).to_bits(), Ordering::Relaxed);
            self.shared.cpu_stamp.store(Self::now_ms(), Ordering::Relaxed);
        }
        self.staged = staged;
        &self.scratch
    }

    /// Ende der Kette, auch für das Rauschen: Raumkorrektur, Limiter und Ausgangspegel.
    fn finish_output(&mut self) {
        let room = *self.shared.room.lock().unwrap_or_else(|e| e.into_inner());
        self.room.process(&mut self.scratch, &room);
        // Letzte Stufe: True-Peak-Limiter. Er läuft auch bei ausgeschalteten Strecken (Schutz vor Übersteuern).
        let limit_on = self.shared.out_limiter.load(Ordering::Relaxed);
        self.limiter.set_params(f32::from_bits(self.shared.limiter_ceiling.load(Ordering::Relaxed)) as f64, f32::from_bits(self.shared.limiter_release.load(Ordering::Relaxed)) as f64);
        let reduction = self.limiter.process(&mut self.scratch, limit_on);
        if reduction >= WARN_REDUCTION_DB {
            self.shared.limit_stamp.store(Self::now_ms().max(1), Ordering::Relaxed);
            self.shared.limit_db.fetch_max(reduction.to_bits(), Ordering::Relaxed);
        }
        // Ausgangspegel für die Anzeige (hinter Fader und Limiter)
        let (mut left, mut right) = (0.0f32, 0.0f32);
        for frame in self.scratch.chunks_exact(2) {
            left = left.max(frame[0].abs());
            right = right.max(frame[1].abs());
        }
        self.shared.out_peak_l.fetch_max(left.to_bits(), Ordering::Relaxed);
        self.shared.out_peak_r.fetch_max(right.to_bits(), Ordering::Relaxed);
    }

    /// Ein Block rosa Rauschen. Es geht nur durch Lautstärke, Raumkorrektur und Limiter: nichts soll das Messsignal färben.
    fn noise_block(&mut self, frames: usize) -> &[f32] {
        self.scratch.clear();
        self.scratch.resize(frames * 2, 0.0);
        self.noise.fill(&mut self.scratch);
        let goal = fader_target(&self.shared);
        for ch in 0..2 {
            let step = (goal[ch] - self.fader_gain[ch]) / frames.max(1) as f32;
            let mut g = self.fader_gain[ch];
            for frame in self.scratch.chunks_exact_mut(2) {
                g += step;
                frame[ch] *= g;
            }
            self.fader_gain[ch] = goal[ch];
        }
        self.finish_output();
        &self.scratch
    }
}

/// Meldewert „noch kein Pegel gemessen“.
const NO_LEVEL: f32 = -200.0;

/// Stand des EQ für die Oberfläche.
#[derive(Clone, Copy, Debug)]
pub struct EqView {
    pub settings: eq::Settings,
    pub rate: f32,
}

/// Stand der Loudness für die Oberfläche.
#[derive(Clone, Copy, Debug)]
pub struct LoudnessView {
    pub on: bool,
    pub strength: f32,
    pub cap_db: f32,
    pub ref_db: f32,
    /// Handeinstellung: Verschiebung der Referenz in dB.
    pub offset_db: f32,
    pub smooth_s: f32,
    pub hold: bool,
    pub delta: bool,
    /// Gemessener Pegel (dBFS, Effektivwert hinter dem Fader), `None` solange nichts gespielt wurde.
    pub level_db: Option<f32>,
    pub gains: loudness::Gains,
    pub rate: f32,
}

/// Unterhalb dieses Werts gilt der Fader als ganz unten (−∞ dB, stumm).
pub const VOLUME_MIN_DB: f32 = -80.0;
/// Obere Grenze des Faders.
pub const VOLUME_MAX_DB: f32 = 10.0;

/// Verstärkung links und rechts aus Fader, Mute und Balance. Balance dämpft nur die Seite, von der weg gedreht wird.
fn fader_target(shared: &Shared) -> [f32; 2] {
    let db = f32::from_bits(shared.volume_db.load(Ordering::Relaxed));
    let volume = if shared.muted.load(Ordering::Relaxed) || db <= VOLUME_MIN_DB { 0.0 } else { 10f32.powf(db.min(VOLUME_MAX_DB) / 20.0) };
    let balance = f32::from_bits(shared.balance.load(Ordering::Relaxed)).clamp(-1.0, 1.0);
    [volume * (1.0 - balance.max(0.0)), volume * (1.0 + balance.min(0.0))]
}

/// Grundeinstellung der festen Reserve am Ausgang.
pub const DEFAULT_OUT_TRIM_DB: f32 = -5.0;

pub struct Engine {
    // Muss am Leben bleiben; das Stream-Objekt ist nicht `Send`, also bleibt die Engine im GUI-Thread.
    stream: Option<Stream>,
    /// Ende des Puffers zum Audio-Callback; überdauert den Wechsel des Ausgabegeräts.
    consumer: Arc<Mutex<Consumer<f32>>>,
    /// Gewähltes Ausgabegerät; `None` folgt dem Standardgerät des Systems.
    device: Option<String>,
    cmd_tx: Sender<Cmd>,
    event_rx: Receiver<Event>,
    shared: Arc<Shared>,
    thread: Option<JoinHandle<()>>,
    catalog: Catalog,
    cache: RefCell<TableCache>,
    /// Oversampling-Faktor (4 oder 8) für die nächsten Aufbauten der Schaltung.
    oversampling: Cell<usize>,
    model_tx: Sender<Box<TubeModel>>,
    out_rate: u32,
    /// Zweite Instanz nur für die Anzeige (Kennlinie und Frequenzgang), läuft im GUI-Thread.
    curve_model: RefCell<TubeModel>,
    response: RefCell<Vec<[f64; 2]>>,
    /// Der Frequenzgang ist veraltet und wird erst gemessen, wenn ihn jemand liest (`frequency_response`):
    /// beim Laden der Einstellungen ändern Dutzende Setter das Modell, eine Messung genügt am Ende.
    response_dirty: Cell<bool>,
    /// Zweite Instanz der Phonostrecke nur für die Anzeige (Frequenzgang), läuft im GUI-Thread.
    phono_curve: RefCell<PhonoModel>,
}

impl Engine {
    /// Startet die Wiedergabe mit der ersten Vorstufe und der ersten Endstufe des Katalogs.
    pub fn new(catalog: Catalog) -> Result<Self, String> {
        let supported = crate::output::device(None)
            .ok_or(crate::i18n::t("Kein Audio-Ausgabegerät gefunden", "No audio output device found"))?
            .default_output_config()
            .map_err(|e| crate::tf!("Ausgabeformat nicht lesbar: {e}", "Output format unreadable: {e}"))?;
        // Mit dieser Rate rechnet die App; andere Geräte bekommen umgewandelten Ton.
        let out_rate = supported.sample_rate();

        // ca. 200 ms Stereo.
        let frames = (out_rate as usize / 5).max(2048);
        let (producer, consumer) = RingBuffer::<f32>::new(frames * 2);

        let shared = Arc::new(Shared {
            paused: AtomicBool::new(false),
            flush_request: AtomicU64::new(0),
            flush_ack: AtomicU64::new(0),
            tube_bypass: AtomicBool::new(false),
            phono_bypass: AtomicBool::new(true),
            phono_cart: AtomicU32::new(0),
            phono_load_ohm: AtomicU32::new((phono_dsp::cartridges()[0].load_ohm as f32).to_bits()),
            phono_load_pf: AtomicU32::new((phono_dsp::cartridges()[0].load_pf as f32).to_bits()),
            phono_stylus: AtomicU32::new(1),
            phono_preamp: AtomicU32::new(0),
            phono_sut: AtomicU32::new(0),
            phono_pos: AtomicU32::new(0.0f32.to_bits()),
            phono_limiter: AtomicU32::new((phono_dsp::model::DEFAULT_LIMITER_DB as f32).to_bits()),
            phono_bass: AtomicU32::new((phono_dsp::model::DEFAULT_BASS_MONO_HZ as f32).to_bits()),
            phono_levels: PhonoLevel::ALL.map(|l| AtomicU32::new(l.default_value().to_bits())),
            phono_features: AtomicU32::new(PhonoFeature::DEFAULT_MASK),
            phono_tol: AtomicU32::new(0.0f32.to_bits()),
            phono_seed: AtomicU64::new(1),
            features: AtomicU32::new(DEFAULT_FEATURES),
            eco: AtomicU32::new(0),
            shared_supply: AtomicBool::new(true),
            source_ohm: AtomicU32::new((tube_dsp::model::DEFAULT_SOURCE_OHM as f32).to_bits()),
            feedback_db: AtomicU32::new((-1.0f32).to_bits()),
            microphonics: AtomicU32::new((tube_dsp::model::DEFAULT_MICROPHONICS as f32).to_bits()),
            warm_gen: AtomicU32::new(0),
            cable: AtomicU32::new(0),
            presence: AtomicU32::new(0),
            cpu_load: AtomicU32::new(0),
            cpu_stamp: AtomicU32::new(0),
            hum_db: AtomicU32::new(OFF_DB.to_bits()),
            noise_db: AtomicU32::new(OFF_DB.to_bits()),
            mains_hz: AtomicU32::new(50.0f32.to_bits()),
            tube_drive_db: AtomicU32::new(0.0f32.to_bits()),
            tube_stage_db: AtomicU32::new(0.0f32.to_bits()),
            speaker_mix: AtomicU32::new(1.0f32.to_bits()),
            out_trim_db: AtomicU32::new(DEFAULT_OUT_TRIM_DB.to_bits()),
            volume_db: AtomicU32::new(0.0f32.to_bits()),
            muted: AtomicBool::new(false),
            balance: AtomicU32::new(0.0f32.to_bits()),
            out_peak_l: AtomicU32::new(0),
            out_peak_r: AtomicU32::new(0),
            out_limiter: AtomicBool::new(true),
            limiter_ceiling: AtomicU32::new((crate::truepeak::CEILING_DBTP as f32).to_bits()),
            limiter_release: AtomicU32::new(crate::truepeak::RELEASE_MS_DEFAULT.to_bits()),
            loud_on: AtomicBool::new(false),
            loud_strength: AtomicU32::new(crate::loudness::DEFAULT_STRENGTH.to_bits()),
            loud_cap: AtomicU32::new(crate::loudness::DEFAULT_CAP_DB.to_bits()),
            loud_ref: AtomicU32::new(crate::loudness::DEFAULT_REF_DB.to_bits()),
            loud_offset: AtomicU32::new(0f32.to_bits()),
            loud_smooth: AtomicU32::new(crate::loudness::DEFAULT_SMOOTH_S.to_bits()),
            loud_hold: AtomicBool::new(false),
            loud_delta: AtomicBool::new(false),
            loud_cal: AtomicBool::new(false),
            loud_level: AtomicU32::new(NO_LEVEL.to_bits()),
            loud_gains: [AtomicU32::new(0), AtomicU32::new(0), AtomicU32::new(0)],
            eq_on: AtomicBool::new(false),
            room: Mutex::new(roomeq::Settings::default()),
            eq_bass: AtomicU32::new(0f32.to_bits()),
            eq_treble: AtomicU32::new(0f32.to_bits()),
            eq_bass_hz: AtomicU32::new(crate::eq::DEFAULT_BASS_HZ.to_bits()),
            eq_treble_hz: AtomicU32::new(crate::eq::DEFAULT_TREBLE_HZ.to_bits()),
            eq_air: AtomicU32::new(0f32.to_bits()),
            eq_air_hz: AtomicU32::new(crate::eq::DEFAULT_AIR_HZ.to_bits()),
            limit_stamp: AtomicU32::new(0),
            limit_db: AtomicU32::new(0),
            peak_pos: AtomicU32::new(0),
            peak_neg: AtomicU32::new(0),
            consumed: AtomicU64::new(0),
            track_base: AtomicU64::new(0),
            start_s: AtomicU64::new(0),
            output_lost: AtomicBool::new(false),
        });

        let consumer = Arc::new(Mutex::new(consumer));
        let stream = open_output(None, out_rate, consumer.clone(), shared.clone())?;

        let mut cache = TableCache::default();
        let first = |slot| catalog.sections(slot).first().map(|s| s.name.clone());
        let (Some(preamp), Some(output)) = (first(Slot::Preamp), first(Slot::Output)) else {
            return Err(crate::i18n::t("Der Katalog enthält keine Vorstufe oder keine Endstufe", "The catalog contains no preamp or no output stage").into());
        };
        let speaker = first(Slot::Speaker);
        let default_drive = catalog.section(Slot::Preamp, &preamp).map_or(0.0, |p| p.default_drive_db) as f32;
        shared.tube_drive_db.store(default_drive.to_bits(), Ordering::Relaxed);
        let model = TubeModel::build_with_speaker(out_rate as f32, &catalog, &preamp, &output, speaker.as_deref(), &mut cache)?;
        let mut curve_model =
            TubeModel::build_with_speaker(out_rate as f32, &catalog, &preamp, &output, speaker.as_deref(), &mut cache)?;
        curve_model.set_drive_db(default_drive as f64);

        let mut phono_curve = PhonoModel::new(out_rate as f32);
        PhonoCfg::read(&shared).apply(&mut phono_curve);

        let (cmd_tx, cmd_rx) = mpsc::channel();
        let (event_tx, event_rx) = mpsc::channel();
        let (model_tx, model_rx) = mpsc::channel();
        let thread = {
            let shared = shared.clone();
            thread::Builder::new()
                .name("decoder".into())
                .spawn(move || {
                    let dsp = Dsp::new(out_rate, shared.clone(), model, model_rx);
                    decoder_thread(cmd_rx, event_tx, producer, shared, dsp)
                })
                .map_err(|e| crate::tf!("Decoder-Thread startet nicht: {e}", "Decoder thread does not start: {e}"))?
        };

        Ok(Self {
            stream: Some(stream),
            consumer,
            device: None,
            cmd_tx,
            event_rx,
            shared,
            thread: Some(thread),
            catalog,
            cache: RefCell::new(cache),
            oversampling: Cell::new(4),
            model_tx,
            out_rate,
            curve_model: RefCell::new(curve_model),
            response: RefCell::new(Vec::new()),
            response_dirty: Cell::new(true),
            phono_curve: RefCell::new(phono_curve),
        })
    }

    /// Abtastrate, mit der die App rechnet und ans System ausgibt (beim Start festgelegt).
    pub fn out_rate(&self) -> u32 {
        self.out_rate
    }

    /// Gewähltes Ausgabegerät; `None` folgt dem Standardgerät des Systems.
    pub fn output_device(&self) -> Option<&str> {
        self.device.as_deref()
    }

    /// Wechselt das Ausgabegerät. Gelingt das nicht, spielt wieder das bisherige (sonst das Standardgerät).
    pub fn set_output(&mut self, id: Option<&str>) -> Result<(), String> {
        // Erst schließen: der alte Callback darf nicht mehr aus dem Puffer lesen.
        self.stream = None;
        self.shared.output_lost.store(false, Ordering::Relaxed);
        match open_output(id, self.out_rate, self.consumer.clone(), self.shared.clone()) {
            Ok(stream) => {
                self.stream = Some(stream);
                self.device = id.map(str::to_string);
                Ok(())
            }
            Err(message) => {
                self.stream = open_output(self.device.as_deref(), self.out_rate, self.consumer.clone(), self.shared.clone()).ok();
                if self.stream.is_none() {
                    self.device = None;
                    self.stream = open_output(None, self.out_rate, self.consumer.clone(), self.shared.clone()).ok();
                }
                Err(message)
            }
        }
    }

    /// Meldet einmal, dass die Ausgabe verloren ging.
    pub fn take_output_lost(&self) -> bool {
        self.shared.output_lost.swap(false, Ordering::Relaxed)
    }

    pub fn catalog(&self) -> &Catalog {
        &self.catalog
    }

    /// Wechselt Vorstufe und Endstufe. Das neue Modell wird hier gebaut und im
    /// Decoder-Thread weich übergeblendet.
    pub fn set_circuit(&self, preamp: &str, output: &str, speaker: &str, tolerance: Tolerance) -> Result<(), String> {
        let mut cache = self.cache.borrow_mut();
        let build = |cache: &mut TableCache| {
            TubeModel::build_oversampled(self.out_rate as f32, &self.catalog, preamp, output, Some(speaker), tolerance, self.effective_oversampling(), cache)
        };
        let model = build(&mut cache)?;
        let mut curve = build(&mut cache)?;
        curve.set_drive_db(self.tube_drive_db() as f64);
        curve.set_stage_drive_db(self.tube_stage_db() as f64);
        curve.set_speaker_mix(self.speaker_mix() as f64);
        curve.set_source_ohm(self.source_ohm() as f64);
        apply_feedback(&mut curve, f32::from_bits(self.shared.feedback_db.load(Ordering::Relaxed)));
        apply_features(&mut curve, effective_features(&self.shared));
        apply_cable(&mut curve, self.shared.cable.load(Ordering::Relaxed));
        curve.set_presence(f32::from_bits(self.shared.presence.load(Ordering::Relaxed)) as f64);
        *self.curve_model.borrow_mut() = curve;
        self.response_dirty.set(true);
        self.model_tx.send(Box::new(model)).map_err(|_| crate::i18n::t("Decoder-Thread läuft nicht mehr", "Decoder thread is no longer running").to_string())
    }

    /// Kennlinie eines Kanals (0 = links, 1 = rechts) des gewählten Aufbaus: Punkte (Eingang, Ausgang) für Eingänge von -1 bis +1,
    /// mit Aussteuerung und Lautheitsabgleich. Eine Gerade durch den Ursprung (Steigung 1) wäre der Bypass.
    pub fn transfer_curve(&self, channel: usize, points: usize) -> Vec<[f64; 2]> {
        let m = self.curve_model.borrow();
        let makeup = m.makeup_gain();
        (0..points)
            .map(|i| {
                let x = -1.0 + 2.0 * i as f64 / (points - 1) as f64;
                [x, m.static_transfer_channel(channel, x) * makeup]
            })
            .collect()
    }

    /// Oberwellen H2 bis H9 (dBc) und Klirrfaktor für einen 1-kHz-Sinus mit `level_dbfs`.
    pub fn harmonics(&self, level_dbfs: f64) -> ([f64; 8], f64) {
        self.curve_model.borrow_mut().harmonics_at(level_dbfs, 1000.0)
    }

    /// Frequenzgang des gewählten Aufbaus (Frequenz in Hz, Pegel in dB, 1 kHz = 0 dB).
    pub fn frequency_response(&self) -> Vec<[f64; 2]> {
        if self.response_dirty.replace(false) {
            let measured = measure_response(&mut self.curve_model.borrow_mut());
            *self.response.borrow_mut() = measured;
        }
        self.response.borrow().clone()
    }

    /// Rechenlast des Röhrenmodells im Decoder-Thread in Prozent eines Kerns (Rechenzeit durch Audiodauer, über etwa
    /// eine Sekunde geglättet). `None`, wenn lange nichts berechnet wurde (Pause, Stille am Ende).
    pub fn cpu_load_percent(&self) -> Option<f32> {
        let age = Dsp::now_ms().wrapping_sub(self.shared.cpu_stamp.load(Ordering::Relaxed));
        (age < 1500 && self.shared.cpu_stamp.load(Ordering::Relaxed) != 0).then(|| f32::from_bits(self.shared.cpu_load.load(Ordering::Relaxed)) * 100.0)
    }

    /// Feste Reserve am Ausgang in dB (−12 bis 0).
    pub fn set_out_trim_db(&self, db: f32) {
        self.shared.out_trim_db.store(db.clamp(-12.0, 0.0).to_bits(), Ordering::Relaxed);
    }

    pub fn out_trim_db(&self) -> f32 {
        f32::from_bits(self.shared.out_trim_db.load(Ordering::Relaxed))
    }

    /// Ausgangs-Limiter (True Peak) ein- oder ausschalten.
    pub fn set_out_limiter(&self, on: bool) {
        self.shared.out_limiter.store(on, Ordering::Relaxed);
    }

    /// Grenze des Limiters in dBTP (−6 bis 0).
    pub fn set_limiter_ceiling(&self, db: f32) {
        self.shared.limiter_ceiling.store(db.clamp(-6.0, 0.0).to_bits(), Ordering::Relaxed);
    }

    pub fn limiter_ceiling(&self) -> f32 {
        f32::from_bits(self.shared.limiter_ceiling.load(Ordering::Relaxed))
    }

    /// Freigabezeit des Limiters in ms (10 bis 1000).
    pub fn set_limiter_release(&self, ms: f32) {
        self.shared.limiter_release.store(ms.clamp(10.0, 1000.0).to_bits(), Ordering::Relaxed);
    }

    pub fn limiter_release(&self) -> f32 {
        f32::from_bits(self.shared.limiter_release.load(Ordering::Relaxed))
    }

    /// EQ ein- oder ausschalten.
    pub fn set_eq_on(&self, on: bool) {
        self.shared.eq_on.store(on, Ordering::Relaxed);
    }

    /// Bass in dB (−10 bis +10).
    pub fn set_eq_bass(&self, db: f32) {
        self.shared.eq_bass.store(db.clamp(-eq::RANGE_DB, eq::RANGE_DB).to_bits(), Ordering::Relaxed);
    }

    /// Höhen in dB (−10 bis +10).
    pub fn set_eq_treble(&self, db: f32) {
        self.shared.eq_treble.store(db.clamp(-eq::RANGE_DB, eq::RANGE_DB).to_bits(), Ordering::Relaxed);
    }

    /// Air in dB (0 bis +17).
    pub fn set_eq_air(&self, db: f32) {
        self.shared.eq_air.store(db.clamp(0.0, eq::AIR_MAX_DB).to_bits(), Ordering::Relaxed);
    }

    /// Eckfrequenz von Air in Hz (rastet auf die nächste Wahl 2,5 bis 40 kHz).
    pub fn set_eq_air_hz(&self, hz: f32) {
        self.shared.eq_air_hz.store(eq::snap_air_hz(hz).to_bits(), Ordering::Relaxed);
    }

    /// Eckfrequenzen in Hz.
    pub fn set_eq_bass_hz(&self, hz: f32) {
        self.shared.eq_bass_hz.store(hz.clamp(eq::BASS_HZ_RANGE.0, eq::BASS_HZ_RANGE.1).to_bits(), Ordering::Relaxed);
    }

    pub fn set_eq_treble_hz(&self, hz: f32) {
        self.shared.eq_treble_hz.store(hz.clamp(eq::TREBLE_HZ_RANGE.0, eq::TREBLE_HZ_RANGE.1).to_bits(), Ordering::Relaxed);
    }

    /// Einstellungen des EQ für die Oberfläche.
    pub fn eq(&self) -> EqView {
        let f = |a: &AtomicU32| f32::from_bits(a.load(Ordering::Relaxed));
        EqView {
            settings: eq::Settings {
                on: self.shared.eq_on.load(Ordering::Relaxed),
                bass_db: f(&self.shared.eq_bass),
                treble_db: f(&self.shared.eq_treble),
                bass_hz: f(&self.shared.eq_bass_hz),
                treble_hz: f(&self.shared.eq_treble_hz),
                air_db: f(&self.shared.eq_air),
                air_hz: f(&self.shared.eq_air_hz),
            },
            rate: self.out_rate as f32,
        }
    }

    /// Adaptive Loudness ein- oder ausschalten.
    pub fn set_loudness_on(&self, on: bool) {
        self.shared.loud_on.store(on, Ordering::Relaxed);
    }

    pub fn loudness_on(&self) -> bool {
        self.shared.loud_on.load(Ordering::Relaxed)
    }

    /// Stärke 0 bis 1,5 (1 = die Kurven gleicher Lautstärke ganz).
    pub fn set_loudness_strength(&self, x: f32) {
        self.shared.loud_strength.store(x.clamp(0.0, loudness::STRENGTH_MAX).to_bits(), Ordering::Relaxed);
    }

    /// Größte Anhebung des Basses in dB (6 bis 18).
    pub fn set_loudness_cap(&self, db: f32) {
        self.shared.loud_cap.store(db.clamp(loudness::CAP_RANGE.0, loudness::CAP_RANGE.1).to_bits(), Ordering::Relaxed);
    }

    /// Zeitkonstante der Pegelmessung in Sekunden.
    pub fn set_loudness_smooth(&self, s: f32) {
        self.shared.loud_smooth.store(s.clamp(loudness::SMOOTH_RANGE.0, loudness::SMOOTH_RANGE.1).to_bits(), Ordering::Relaxed);
    }

    /// Referenzpegel (gemessener Pegel in dBFS, bei dem die Stufe nichts tut) setzen, z. B. aus den Einstellungen.
    pub fn set_loudness_ref(&self, db: f32) {
        self.shared.loud_ref.store(db.clamp(-80.0, 0.0).to_bits(), Ordering::Relaxed);
    }

    /// Handeinstellung: Referenz um `db` verschieben (−12 bis +12), mehr Anhebung bei leisen Stücken, wenn positiv.
    pub fn set_loudness_offset(&self, db: f32) {
        self.shared.loud_offset.store(db.clamp(loudness::OFFSET_RANGE.0, loudness::OFFSET_RANGE.1).to_bits(), Ordering::Relaxed);
    }

    /// „Referenz setzen“: der Audio-Thread übernimmt den aktuell gemessenen Pegel als Referenz.
    pub fn request_loudness_reference(&self) {
        self.shared.loud_cal.store(true, Ordering::Relaxed);
    }

    pub fn set_loudness_hold(&self, on: bool) {
        self.shared.loud_hold.store(on, Ordering::Relaxed);
    }

    pub fn set_loudness_delta(&self, on: bool) {
        self.shared.loud_delta.store(on, Ordering::Relaxed);
    }

    /// Einstellungen und Messwerte der Loudness für die Oberfläche.
    pub fn loudness(&self) -> LoudnessView {
        let f = |a: &AtomicU32| f32::from_bits(a.load(Ordering::Relaxed));
        let level = f(&self.shared.loud_level);
        LoudnessView {
            on: self.shared.loud_on.load(Ordering::Relaxed),
            strength: f(&self.shared.loud_strength),
            cap_db: f(&self.shared.loud_cap),
            ref_db: f(&self.shared.loud_ref),
            offset_db: f(&self.shared.loud_offset),
            smooth_s: f(&self.shared.loud_smooth),
            hold: self.shared.loud_hold.load(Ordering::Relaxed),
            delta: self.shared.loud_delta.load(Ordering::Relaxed),
            level_db: (level > NO_LEVEL + 1.0).then_some(level),
            gains: loudness::Gains { low: f(&self.shared.loud_gains[0]), mid: f(&self.shared.loud_gains[1]), high: f(&self.shared.loud_gains[2]) },
            rate: self.out_rate as f32,
        }
    }

    pub fn out_limiter(&self) -> bool {
        self.shared.out_limiter.load(Ordering::Relaxed)
    }

    /// Hat der Ausgangs-Limiter in den letzten `hold_ms` Millisekunden hörbar abgesenkt? Liefert die größte Absenkung
    /// in dB seit dem letzten Abholen (für die Anzeige).
    pub fn limiter_active(&self, hold_ms: u32) -> Option<f32> {
        let stamp = self.shared.limit_stamp.load(Ordering::Relaxed);
        let recent = stamp != 0 && Dsp::now_ms().wrapping_sub(stamp) < hold_ms;
        let db = f32::from_bits(self.shared.limit_db.load(Ordering::Relaxed));
        if recent {
            Some(db)
        } else {
            self.shared.limit_db.store(0, Ordering::Relaxed);
            None
        }
    }

    /// Wie `limiter_active`, nur ohne die Anzeige der Lampe an anderer Stelle zurückzusetzen.
    pub fn limiter_peek(&self, hold_ms: u32) -> Option<f32> {
        let stamp = self.shared.limit_stamp.load(Ordering::Relaxed);
        let recent = stamp != 0 && Dsp::now_ms().wrapping_sub(stamp) < hold_ms;
        recent.then(|| f32::from_bits(self.shared.limit_db.load(Ordering::Relaxed)))
    }

    pub fn set_volume_db(&self, db: f32) {
        self.shared.volume_db.store(db.clamp(VOLUME_MIN_DB, VOLUME_MAX_DB).to_bits(), Ordering::Relaxed);
    }

    pub fn volume_db(&self) -> f32 {
        f32::from_bits(self.shared.volume_db.load(Ordering::Relaxed))
    }

    pub fn set_muted(&self, muted: bool) {
        self.shared.muted.store(muted, Ordering::Relaxed);
    }

    pub fn muted(&self) -> bool {
        self.shared.muted.load(Ordering::Relaxed)
    }

    pub fn set_balance(&self, balance: f32) {
        self.shared.balance.store(balance.clamp(-1.0, 1.0).to_bits(), Ordering::Relaxed);
    }

    pub fn balance(&self) -> f32 {
        f32::from_bits(self.shared.balance.load(Ordering::Relaxed))
    }

    /// Größte Ausgangspegel (links, rechts; linear) seit dem letzten Aufruf.
    pub fn take_out_peaks(&self) -> (f32, f32) {
        (f32::from_bits(self.shared.out_peak_l.swap(0, Ordering::Relaxed)), f32::from_bits(self.shared.out_peak_r.swap(0, Ordering::Relaxed)))
    }

    /// Größte positive und negative Eingangsspitze (Betrag, linear) seit dem letzten Aufruf.
    pub fn take_peaks(&self) -> (f32, f32) {
        let pos = f32::from_bits(self.shared.peak_pos.swap(0, Ordering::Relaxed));
        let neg = f32::from_bits(self.shared.peak_neg.swap(0, Ordering::Relaxed));
        (pos, neg)
    }

    /// Startet einen Titel sofort (leert den Puffer).
    pub fn play(&self, path: PathBuf, generation: u64) {
        self.play_from(path, generation, 0.0);
    }

    /// Startet einen Titel sofort ab `start_s` Sekunden (Sprung in einem Titel).
    pub fn play_from(&self, path: PathBuf, generation: u64, start_s: f64) {
        let _ = self.cmd_tx.send(Cmd::Play { path, generation, flush: true, start_s });
    }

    /// Abspielposition im aktuellen Titel in Sekunden.
    pub fn position_s(&self) -> f64 {
        let played = self.shared.consumed.load(Ordering::Relaxed).saturating_sub(self.shared.track_base.load(Ordering::Relaxed));
        f64::from_bits(self.shared.start_s.load(Ordering::Relaxed)) + played as f64 / self.out_rate as f64
    }

    /// Hängt den nächsten Titel ohne Pause an (der Puffer wird nicht geleert).
    pub fn play_next_gapless(&self, path: PathBuf, generation: u64) {
        let _ = self.cmd_tx.send(Cmd::Play { path, generation, flush: false, start_s: 0.0 });
    }

    pub fn stop(&self) {
        let _ = self.cmd_tx.send(Cmd::Stop);
    }

    /// Startet das rosa Rauschen; es läuft, bis [`Self::stop`] oder ein Titel folgt.
    pub fn start_noise(&self) {
        self.set_paused(false);
        let _ = self.cmd_tx.send(Cmd::Noise);
    }

    /// Einstellungen der Raumkorrektur.
    pub fn room(&self) -> roomeq::Settings {
        *self.shared.room.lock().unwrap_or_else(|e| e.into_inner())
    }

    pub fn set_room(&self, settings: roomeq::Settings) {
        let mut s = settings;
        s.bands = s.bands.map(roomeq::Band::clamped);
        *self.shared.room.lock().unwrap_or_else(|e| e.into_inner()) = s;
    }

    pub fn set_paused(&self, paused: bool) {
        self.shared.paused.store(paused, Ordering::Relaxed);
    }

    pub fn is_paused(&self) -> bool {
        self.shared.paused.load(Ordering::Relaxed)
    }

    /// Röhrenmodell umgehen (weich übergeblendet, Lautheit abgeglichen).
    pub fn set_tube_bypass(&self, bypass: bool) {
        self.shared.tube_bypass.store(bypass, Ordering::Relaxed);
    }

    /// Phonostrecke umgehen (weich übergeblendet). Sie sitzt vor dem Röhrenmodell und ist von ihm unabhängig.
    pub fn set_phono_bypass(&self, bypass: bool) {
        self.shared.phono_bypass.store(bypass, Ordering::Relaxed);
    }

    pub fn phono_bypass(&self) -> bool {
        self.shared.phono_bypass.load(Ordering::Relaxed)
    }

    /// Die Anzeige-Instanz auf die Einstellungen im gemeinsamen Zustand bringen.
    fn sync_phono_curve(&self) {
        PhonoCfg::read(&self.shared).apply(&mut self.phono_curve.borrow_mut());
    }

    /// Tonabnehmer wählen (Index im Katalog `phono_dsp::cartridges`); Last auf dessen Voreinstellung.
    pub fn set_phono_cartridge(&self, index: usize) {
        let list = phono_dsp::cartridges();
        let index = index.min(list.len() - 1);
        self.shared.phono_cart.store(index as u32, Ordering::Relaxed);
        self.shared.phono_load_ohm.store((list[index].load_ohm as f32).to_bits(), Ordering::Relaxed);
        self.shared.phono_load_pf.store((list[index].load_pf as f32).to_bits(), Ordering::Relaxed);
        self.sync_phono_curve();
    }

    pub fn phono_cartridge_index(&self) -> usize {
        (self.shared.phono_cart.load(Ordering::Relaxed) as usize).min(phono_dsp::cartridges().len() - 1)
    }

    pub fn phono_cartridge(&self) -> &'static CartridgeSpec {
        &phono_dsp::cartridges()[self.phono_cartridge_index()]
    }

    /// Last des Tonabnehmers: Widerstand in Ω und Kapazität (Kabel und Eingang) in pF, auf den Bereich des
    /// gewählten Tonabnehmers begrenzt.
    pub fn set_phono_load(&self, ohm: f32, pf: f32) {
        let spec = self.phono_cartridge();
        let (o, p) = (spec.load_ohm_range(), spec.load_pf_range());
        self.shared.phono_load_ohm.store(ohm.clamp(o.0 as f32, o.1 as f32).to_bits(), Ordering::Relaxed);
        self.shared.phono_load_pf.store(pf.clamp(p.0 as f32, p.1 as f32).to_bits(), Ordering::Relaxed);
        self.sync_phono_curve();
    }

    pub fn phono_load(&self) -> (f32, f32) {
        (f32::from_bits(self.shared.phono_load_ohm.load(Ordering::Relaxed)), f32::from_bits(self.shared.phono_load_pf.load(Ordering::Relaxed)))
    }

    /// Nadelform wählen (Index im Katalog `phono_dsp::styli`).
    pub fn set_phono_stylus(&self, index: usize) {
        self.shared.phono_stylus.store(index.min(phono_dsp::styli().len() - 1) as u32, Ordering::Relaxed);
        self.sync_phono_curve();
    }

    pub fn set_phono_preamp(&self, preamp: PhonoPreamp) {
        self.shared.phono_preamp.store(preamp as u32, Ordering::Relaxed);
        self.sync_phono_curve();
    }

    pub fn phono_preamp(&self) -> PhonoPreamp {
        PhonoPreamp::ALL[(self.shared.phono_preamp.load(Ordering::Relaxed) as usize).min(PhonoPreamp::ALL.len() - 1)]
    }

    pub fn set_phono_step_up(&self, step_up: StepUp) {
        self.shared.phono_sut.store(step_up as u32, Ordering::Relaxed);
        self.sync_phono_curve();
    }

    pub fn phono_step_up(&self) -> StepUp {
        StepUp::ALL[(self.shared.phono_sut.load(Ordering::Relaxed) as usize).min(StepUp::ALL.len() - 1)]
    }

    pub fn phono_stylus_index(&self) -> usize {
        (self.shared.phono_stylus.load(Ordering::Relaxed) as usize).min(phono_dsp::styli().len() - 1)
    }

    pub fn phono_stylus(&self) -> &'static StylusSpec {
        &phono_dsp::styli()[self.phono_stylus_index()]
    }

    /// Plattenposition: 0 = äußerste Rille, 1 = innerste.
    pub fn set_phono_position(&self, position: f32) {
        self.shared.phono_pos.store(position.clamp(0.0, 1.0).to_bits(), Ordering::Relaxed);
        self.sync_phono_curve();
    }

    pub fn phono_position(&self) -> f32 {
        f32::from_bits(self.shared.phono_pos.load(Ordering::Relaxed))
    }

    /// Schwelle des Mastering-Limiters in dBFS (−12 bis 0).
    pub fn set_phono_limiter(&self, db: f32) {
        self.shared.phono_limiter.store(db.clamp(-12.0, 0.0).to_bits(), Ordering::Relaxed);
        self.sync_phono_curve();
    }

    pub fn phono_limiter(&self) -> f32 {
        f32::from_bits(self.shared.phono_limiter.load(Ordering::Relaxed))
    }

    /// Grenzfrequenz des Bassmonos in Hz (60 bis 300).
    pub fn set_phono_bass_mono(&self, hz: f32) {
        self.shared.phono_bass.store(hz.clamp(60.0, 300.0).to_bits(), Ordering::Relaxed);
        self.sync_phono_curve();
    }

    pub fn phono_bass_mono(&self) -> f32 {
        f32::from_bits(self.shared.phono_bass.load(Ordering::Relaxed))
    }

    /// Einstellbarer Wert (Störpegel, Tonarm; Bereich je nach Art, siehe [`PhonoLevel::range`]).
    pub fn set_phono_level(&self, level: PhonoLevel, value: f32) {
        self.shared.phono_levels[level.index()].store(level.clamp(value).to_bits(), Ordering::Relaxed);
        self.sync_phono_curve();
    }

    pub fn phono_level(&self, level: PhonoLevel) -> f32 {
        f32::from_bits(self.shared.phono_levels[level.index()].load(Ordering::Relaxed))
    }

    /// Kanaltrennung beider Zielkanäle bei `f`, in dB (unendlich, wenn das Übersprechen aus ist).
    pub fn phono_separation(&self, f: f64) -> (f64, f64) {
        let c = self.phono_curve.borrow();
        (c.separation_db(0, f), c.separation_db(1, f))
    }

    pub fn set_phono_feature(&self, feature: PhonoFeature, on: bool) {
        let bit = 1u32 << feature.index();
        if on {
            self.shared.phono_features.fetch_or(bit, Ordering::Relaxed);
        } else {
            self.shared.phono_features.fetch_and(!bit, Ordering::Relaxed);
        }
        self.sync_phono_curve();
    }

    pub fn phono_feature(&self, feature: PhonoFeature) -> bool {
        self.shared.phono_features.load(Ordering::Relaxed) & (1 << feature.index()) != 0
    }

    /// Bauteilstreuung (0 bis 1) und Startwert: dieselben Werte wie für die Röhrenstrecke.
    pub fn set_phono_tolerance(&self, amount: f64, seed: u64) {
        self.shared.phono_tol.store((amount.clamp(0.0, 1.0) as f32).to_bits(), Ordering::Relaxed);
        self.shared.phono_seed.store(seed, Ordering::Relaxed);
        self.sync_phono_curve();
    }

    /// Frequenzgang der Phonostrecke (linker und rechter Kanal) auf den Frequenzen von [`response_frequencies`], in dB.
    pub fn phono_response(&self) -> (Vec<[f64; 2]>, Vec<[f64; 2]>) {
        let model = self.phono_curve.borrow();
        let freqs = response_frequencies();
        let curve = |ch: usize| freqs.iter().map(|&f| [f, model.response_db(ch, f)]).collect();
        (curve(0), curve(1))
    }

    /// Kathodenkondensatoren ein- oder ausschalten (Gedächtnis der Röhrenstufen).
    pub fn set_tube_dynamics(&self, on: bool) {
        self.set_feature(Feature::CathodeCap, on);
        self.set_feature(Feature::Sag, on);
    }

    /// Schaltet eine einzelne Eigenschaft der Schaltung ein oder aus. Die angezeigten Kurven folgen mit.
    pub fn set_feature(&self, feature: Feature, on: bool) {
        let bit = 1u32 << feature.index();
        if on {
            self.shared.features.fetch_or(bit, Ordering::Relaxed);
        } else {
            self.shared.features.fetch_and(!bit, Ordering::Relaxed);
        }
        let mut curve = self.curve_model.borrow_mut();
        curve.set_feature(feature, on);
        self.response_dirty.set(true);
    }

    pub fn feature(&self, feature: Feature) -> bool {
        self.shared.features.load(Ordering::Relaxed) & (1 << feature.index()) != 0
    }

    /// Brumm- und Rauschpegel in dBFS (Effektivwert); `OFF_DB` oder weniger schaltet ab. `mains_hz`: 50 oder 60.
    pub fn set_interference(&self, hum_db: f32, noise_db: f32, mains_hz: f32) {
        self.shared.hum_db.store(hum_db.to_bits(), Ordering::Relaxed);
        self.shared.noise_db.store(noise_db.to_bits(), Ordering::Relaxed);
        self.shared.mains_hz.store(mains_hz.to_bits(), Ordering::Relaxed);
    }

    pub fn tube_dynamics(&self) -> bool {
        self.feature(Feature::CathodeCap) && self.feature(Feature::Sag)
    }

    pub fn tube_bypass(&self) -> bool {
        self.shared.tube_bypass.load(Ordering::Relaxed)
    }

    pub fn set_tube_drive_db(&self, drive_db: f32) {
        self.shared.tube_drive_db.store(drive_db.to_bits(), Ordering::Relaxed);
        self.curve_model.borrow_mut().set_drive_db(drive_db as f64);
    }

    /// Pegelsteller zwischen Vorstufe und Endstufe in dB.
    pub fn set_tube_stage_db(&self, stage_db: f32) {
        self.shared.tube_stage_db.store(stage_db.to_bits(), Ordering::Relaxed);
        self.curve_model.borrow_mut().set_stage_drive_db(stage_db as f64);
    }

    /// Mischung hinter dem Lautsprecher: 0 = Signal vor der Lautsprecherkurve, 1 = danach (Standard).
    /// Der angezeigte Frequenzgang folgt mit.
    pub fn set_speaker_mix(&self, mix: f32) {
        let mix = mix.clamp(0.0, 1.0);
        self.shared.speaker_mix.store(mix.to_bits(), Ordering::Relaxed);
        let mut curve = self.curve_model.borrow_mut();
        curve.set_speaker_mix(mix as f64);
        self.response_dirty.set(true);
    }

    /// Quellwiderstand (Ω) vor der ersten Röhre. Hohe Werte dämpfen mit der Eingangskapazität die Höhen.
    /// Der angezeigte Frequenzgang folgt mit.
    pub fn set_source_ohm(&self, ohm: f32) {
        let ohm = ohm.clamp(0.0, 10.0e6);
        self.shared.source_ohm.store(ohm.to_bits(), Ordering::Relaxed);
        let mut curve = self.curve_model.borrow_mut();
        curve.set_source_ohm(ohm as f64);
        self.response_dirty.set(true);
    }

    pub fn source_ohm(&self) -> f32 {
        f32::from_bits(self.shared.source_ohm.load(Ordering::Relaxed))
    }

    /// Oversampling-Faktor 4 oder 8; gilt ab dem nächsten Aufbau der Schaltung (`set_circuit`).
    pub fn set_oversampling(&self, factor: usize) {
        self.oversampling.set(if factor >= 8 { 8 } else { 4 });
    }

    /// Oversampling der Röhre, wie es gebaut wird: im Sparmodus immer 4×.
    fn effective_oversampling(&self) -> usize {
        if self.shared.eco.load(Ordering::Relaxed) > 0 { 4 } else { self.oversampling.get() }
    }

    /// Sparmodus: 0 aus, 1 Eco, 2 Eco+. Die Röhre braucht danach einen Neuaufbau (`set_circuit`), wenn sich ihr Oversampling ändert.
    pub fn set_eco(&self, level: u32) {
        self.shared.eco.store(level.min(2), Ordering::Relaxed);
    }

    pub fn eco(&self) -> u32 {
        self.shared.eco.load(Ordering::Relaxed)
    }

    pub fn oversampling(&self) -> usize {
        self.oversampling.get()
    }

    /// Presence der Gegenkopplung (0 bis 1); der angezeigte Frequenzgang folgt mit.
    pub fn set_presence(&self, amount: f32) {
        let amount = amount.clamp(0.0, 1.0);
        self.shared.presence.store(amount.to_bits(), Ordering::Relaxed);
        let mut curve = self.curve_model.borrow_mut();
        curve.set_presence(amount as f64);
        self.response_dirty.set(true);
    }

    pub fn presence(&self) -> f32 {
        f32::from_bits(self.shared.presence.load(Ordering::Relaxed))
    }

    /// Wählt das Lautsprecherkabel (Index in `tube_dsp::speaker::CABLES`); der angezeigte Frequenzgang folgt mit.
    pub fn set_cable(&self, index: usize) {
        let index = index.min(tube_dsp::speaker::CABLES.len() - 1);
        self.shared.cable.store(index as u32, Ordering::Relaxed);
        let mut curve = self.curve_model.borrow_mut();
        apply_cable(&mut curve, index as u32);
        self.response_dirty.set(true);
    }

    pub fn cable(&self) -> usize {
        self.shared.cable.load(Ordering::Relaxed) as usize
    }

    /// Stärke der Mikrofonie (0 bis 1).
    pub fn set_microphonics(&self, amount: f32) {
        self.shared.microphonics.store(amount.clamp(0.0, 1.0).to_bits(), Ordering::Relaxed);
    }

    pub fn microphonics(&self) -> f32 {
        f32::from_bits(self.shared.microphonics.load(Ordering::Relaxed))
    }

    /// Startet die Aufwärmphase neu (wirkt nur bei eingeschalteter Aufwärmphase): Die Röhren sind wieder kalt.
    pub fn restart_warmup(&self) {
        self.shared.warm_gen.fetch_add(1, Ordering::Relaxed);
    }

    /// Gegenkopplung der Endstufe in dB. `None`: Wert der Voreinstellung der gewählten Endstufe.
    pub fn set_feedback_db(&self, db: Option<f32>) {
        let v = db.map_or(-1.0, |d| d.clamp(0.0, 40.0));
        self.shared.feedback_db.store(v.to_bits(), Ordering::Relaxed);
        let mut curve = self.curve_model.borrow_mut();
        match db {
            Some(d) => curve.set_feedback_db(d.clamp(0.0, 40.0) as f64),
            None => {
                let preset = curve.feedback_preset_db();
                curve.set_feedback_db(preset);
            }
        }
        self.response_dirty.set(true);
    }

    /// Wirksame Gegenkopplung in dB (gewählter Wert oder Voreinstellung der Endstufe).
    pub fn feedback_db(&self) -> f32 {
        let v = f32::from_bits(self.shared.feedback_db.load(Ordering::Relaxed));
        if v >= 0.0 { v } else { self.curve_model.borrow().feedback_preset_db() as f32 }
    }

    /// Ob die Gegenkopplung bei der Voreinstellung der Endstufe steht.
    pub fn feedback_is_preset(&self) -> bool {
        f32::from_bits(self.shared.feedback_db.load(Ordering::Relaxed)) < 0.0
    }

    /// Gemeinsames Netzteil für beide Kanäle (Standard) oder je ein eigenes.
    pub fn set_shared_supply(&self, shared: bool) {
        self.shared.shared_supply.store(shared, Ordering::Relaxed);
    }

    pub fn shared_supply(&self) -> bool {
        self.shared.shared_supply.load(Ordering::Relaxed)
    }

    pub fn speaker_mix(&self) -> f32 {
        f32::from_bits(self.shared.speaker_mix.load(Ordering::Relaxed))
    }

    pub fn tube_stage_db(&self) -> f32 {
        f32::from_bits(self.shared.tube_stage_db.load(Ordering::Relaxed))
    }

    pub fn tube_drive_db(&self) -> f32 {
        f32::from_bits(self.shared.tube_drive_db.load(Ordering::Relaxed))
    }

    pub fn events(&self) -> impl Iterator<Item = Event> + '_ {
        self.event_rx.try_iter()
    }
}

impl Drop for Engine {
    fn drop(&mut self) {
        let _ = self.cmd_tx.send(Cmd::Quit);
        if let Some(t) = self.thread.take() {
            let _ = t.join();
        }
    }
}

/// Frequenzen (Hz) der Anzeige: logarithmisch von 20 Hz bis 20 kHz.
pub fn response_frequencies() -> Vec<f64> {
    const N: usize = 160;
    (0..N).map(|i| 20.0 * 1000f64.powf(i as f64 / (N - 1) as f64)).collect()
}

fn measure_response(model: &mut TubeModel) -> Vec<[f64; 2]> {
    let freqs = response_frequencies();
    let db = model.small_signal_response_db(&freqs);
    freqs.iter().zip(db).map(|(&f, d)| [f, d]).collect()
}

// ---------------------------------------------------------------- Audio-Callback

/// Öffnet den Stream zum Gerät `id` (`None`: Standardgerät) in dessen eigenem Format.
fn open_output(id: Option<&str>, engine_rate: u32, consumer: Arc<Mutex<Consumer<f32>>>, shared: Arc<Shared>) -> Result<Stream, String> {
    let device = crate::output::device(id)
        .ok_or(crate::i18n::t("Kein Audio-Ausgabegerät gefunden", "No audio output device found"))?;
    let supported = device
        .default_output_config()
        .map_err(|e| crate::tf!("Ausgabeformat nicht lesbar: {e}", "Output format unreadable: {e}"))?;
    let format = supported.sample_format();
    let config: StreamConfig = supported.into();
    let feed = Feed::new(engine_rate, config.sample_rate)?;
    let stream = match format {
        SampleFormat::F32 => build_stream::<f32>(&device, config, consumer, shared, feed),
        SampleFormat::I16 => build_stream::<i16>(&device, config, consumer, shared, feed),
        SampleFormat::I32 => build_stream::<i32>(&device, config, consumer, shared, feed),
        SampleFormat::U16 => build_stream::<u16>(&device, config, consumer, shared, feed),
        SampleFormat::F64 => build_stream::<f64>(&device, config, consumer, shared, feed),
        other => return Err(crate::tf!("Nicht unterstütztes Ausgabeformat: {other}", "Unsupported output format: {other}")),
    }?;
    stream
        .play()
        .map_err(|e| crate::tf!("Audioausgabe startet nicht: {e}", "Audio output does not start: {e}"))?;
    Ok(stream)
}

/// Holt Stereo-Frames aus dem Puffer und wandelt sie, falls das Gerät eine andere Rate hat.
/// Alle Puffer werden vorher angelegt, im Callback wird nichts reserviert.
struct Feed {
    convert: Option<Box<Convert>>,
}

struct Convert {
    fft: Fft<f32>,
    input: Vec<f32>,
    output: Vec<f32>,
    /// Nächstes und Anzahl der fertigen Frames in `output`.
    pos: usize,
    len: usize,
}

impl Feed {
    fn new(in_rate: u32, out_rate: u32) -> Result<Self, String> {
        if in_rate == out_rate {
            return Ok(Self { convert: None });
        }
        let fft = Fft::<f32>::new(in_rate as usize, out_rate as usize, 1024, 2, FixedSync::Input)
            .map_err(|e| format!("Resampler: {e}"))?;
        let input = vec![0.0; fft.input_frames_next() * 2];
        let output = vec![0.0; fft.output_frames_max() * 2];
        Ok(Self { convert: Some(Box::new(Convert { fft, input, output, pos: 0, len: 0 })) })
    }

    /// Verwirft schon Gewandeltes (Titelwechsel).
    fn reset(&mut self) {
        if let Some(c) = &mut self.convert {
            c.fft.reset();
            c.pos = 0;
            c.len = 0;
        }
    }

    /// Nächstes Frame in Geräterate; `consumed` zählt die aus dem Puffer genommenen Frames.
    fn next(&mut self, consumer: &mut Consumer<f32>, consumed: &AtomicU64) -> (f32, f32) {
        // Der Decoder schreibt immer ganze Stereo-Frames. Unterlauf: Stille.
        let mut pop = || match (consumer.pop(), consumer.pop()) {
            (Ok(l), Ok(r)) => {
                consumed.fetch_add(1, Ordering::Relaxed);
                (l, r)
            }
            _ => (0.0, 0.0),
        };
        let Some(c) = &mut self.convert else { return pop() };
        if c.pos >= c.len {
            for frame in c.input.chunks_exact_mut(2) {
                (frame[0], frame[1]) = pop();
            }
            let need = c.input.len() / 2;
            let cap = c.output.len() / 2;
            let input = InterleavedSlice::new(&c.input[..], 2, need).expect("Eingabepuffer");
            let mut output = InterleavedSlice::new_mut(&mut c.output[..], 2, cap).expect("Ausgabepuffer");
            c.len = c.fft.process_into_buffer(&input, &mut output, None).map_or(0, |(_, written)| written);
            c.pos = 0;
            if c.len == 0 {
                return (0.0, 0.0);
            }
        }
        let frame = (c.output[c.pos * 2], c.output[c.pos * 2 + 1]);
        c.pos += 1;
        frame
    }
}

fn build_stream<T>(
    device: &cpal::Device,
    config: StreamConfig,
    consumer: Arc<Mutex<Consumer<f32>>>,
    shared: Arc<Shared>,
    mut feed: Feed,
) -> Result<Stream, String>
where
    T: SizedSample + FromSample<f32>,
{
    let channels = config.channels as usize;
    let mut seen_flush = shared.flush_ack.load(Ordering::Acquire);
    let errors = shared.clone();

    device
        .build_output_stream(
            config,
            move |data: &mut [T], _| {
                // Nur während eines Gerätewechsels kann die Sperre belegt sein.
                let Ok(mut consumer) = consumer.try_lock() else {
                    data.fill(T::from_sample(0.0f32));
                    return;
                };
                // Puffer auf Wunsch des Decoders leeren (Titelwechsel).
                let request = shared.flush_request.load(Ordering::Acquire);
                if request != seen_flush {
                    while consumer.pop().is_ok() {}
                    feed.reset();
                    seen_flush = request;
                    shared.flush_ack.store(request, Ordering::Release);
                }
                let paused = shared.paused.load(Ordering::Relaxed);
                for frame in data.chunks_mut(channels) {
                    let (l, r) = if paused { (0.0, 0.0) } else { feed.next(&mut consumer, &shared.consumed) };
                    match frame {
                        [mono] => *mono = T::from_sample((l + r) * 0.5),
                        [left, right, rest @ ..] => {
                            *left = T::from_sample(l);
                            *right = T::from_sample(r);
                            rest.fill(T::from_sample(0.0f32));
                        }
                        [] => {}
                    }
                }
            },
            move |err| {
                eprintln!("Audio-Fehler: {err}");
                if matches!(err.kind(), cpal::ErrorKind::DeviceNotAvailable | cpal::ErrorKind::StreamInvalidated) {
                    errors.output_lost.store(true, Ordering::Relaxed);
                }
            },
            None,
        )
        .map_err(|e| crate::tf!("Audioausgabe nicht verfügbar: {e}", "Audio output not available: {e}"))
}

// ---------------------------------------------------------------- Decoder-Thread

enum Outcome {
    Finished,
    Interrupted(Cmd),
}

fn decoder_thread(
    cmd_rx: Receiver<Cmd>,
    event_tx: Sender<Event>,
    mut producer: Producer<f32>,
    shared: Arc<Shared>,
    mut dsp: Dsp,
) {
    let out_rate = dsp.sample_rate();
    let mut next: Option<Cmd> = None;
    loop {
        let cmd = match next.take() {
            Some(c) => c,
            None => match cmd_rx.recv() {
                Ok(c) => c,
                Err(_) => return,
            },
        };
        match cmd {
            Cmd::Quit => return,
            Cmd::Stop => flush(&shared),
            Cmd::Noise => {
                flush(&shared);
                dsp.reset();
                // Bis ein anderer Befehl kommt (Stopp oder ein Titel)
                loop {
                    let block = dsp.noise_block(1024);
                    if let Err(c) = push_samples(&mut producer, block, &cmd_rx) {
                        next = Some(c);
                        break;
                    }
                }
                flush(&shared);
            }
            Cmd::Play { path, generation, flush: do_flush, start_s } => {
                if do_flush {
                    flush(&shared);
                    dsp.reset();
                    // Der Puffer ist leer: alles Übergebene ist gespielt oder verworfen.
                    dsp.pushed = shared.consumed.load(Ordering::Acquire);
                }
                shared.track_base.store(dsp.pushed, Ordering::Release);
                shared.start_s.store(start_s.max(0.0).to_bits(), Ordering::Release);
                match decode_file(&path, start_s, &shared, &cmd_rx, &mut producer, out_rate, &mut dsp) {
                    Ok(Outcome::Finished) => {
                        let _ = event_tx.send(Event::Finished { generation });
                    }
                    Ok(Outcome::Interrupted(c)) => next = Some(c),
                    Err(message) => {
                        let _ = event_tx.send(Event::Failed { generation, message });
                    }
                }
            }
        }
    }
}

/// Lässt den Callback den Puffer leeren und wartet kurz auf die Bestätigung.
fn flush(shared: &Shared) {
    let request = shared.flush_request.fetch_add(1, Ordering::AcqRel) + 1;
    let start = Instant::now();
    while shared.flush_ack.load(Ordering::Acquire) != request
        && start.elapsed() < Duration::from_millis(250)
    {
        thread::sleep(Duration::from_millis(1));
    }
}

/// Schreibt Stereo-Samples in den Puffer. Bei vollem Puffer wird gewartet; ein
/// eintreffender Befehl bricht ab und wird zurückgegeben.
fn push_samples(
    producer: &mut Producer<f32>,
    mut samples: &[f32],
    cmd_rx: &Receiver<Cmd>,
) -> Result<(), Cmd> {
    while !samples.is_empty() {
        // Nur ganze Stereo-Frames schreiben.
        let n = (producer.slots().min(samples.len())) & !1;
        if n == 0 {
            match cmd_rx.try_recv() {
                Ok(cmd) => return Err(cmd),
                Err(TryRecvError::Empty) => thread::sleep(Duration::from_millis(2)),
                Err(TryRecvError::Disconnected) => return Err(Cmd::Quit),
            }
            continue;
        }
        if let Ok(chunk) = producer.write_chunk_uninit(n) {
            chunk.fill_from_iter(samples[..n].iter().copied());
        }
        samples = &samples[n..];
    }
    // Auch bei freiem Puffer auf neue Befehle reagieren.
    match cmd_rx.try_recv() {
        Ok(cmd) => Err(cmd),
        Err(TryRecvError::Empty) => Ok(()),
        Err(TryRecvError::Disconnected) => Err(Cmd::Quit),
    }
}

/// Wandelt auf die Ausgaberate. Verarbeitet Stereo-Interleaved-Daten in Blöcken.
struct Resample {
    fft: Fft<f32>,
    pending: Vec<f32>,
    out: Vec<f32>,
    skip: usize,
    in_frames: u64,
    out_frames: u64,
    limit: u64,
    ratio: f64,
}

type Sink<'a> = dyn FnMut(&[f32]) -> Result<(), Cmd> + 'a;

impl Resample {
    fn new(in_rate: u32, out_rate: u32) -> Result<Self, String> {
        let fft = Fft::<f32>::new(in_rate as usize, out_rate as usize, 1024, 2, FixedSync::Input)
            .map_err(|e| format!("Resampler: {e}"))?;
        let out = vec![0.0; fft.output_frames_max() * 2];
        let skip = fft.output_delay();
        Ok(Self {
            fft,
            pending: Vec::new(),
            out,
            skip,
            in_frames: 0,
            out_frames: 0,
            limit: u64::MAX,
            ratio: out_rate as f64 / in_rate as f64,
        })
    }

    fn run_chunk(&mut self, sink: &mut Sink) -> Result<(), Cmd> {
        let need = self.fft.input_frames_next();
        let cap = self.out.len() / 2;
        let input = InterleavedSlice::new(&self.pending[..need * 2], 2, need).expect("Eingabepuffer");
        let mut output = InterleavedSlice::new_mut(&mut self.out, 2, cap).expect("Ausgabepuffer");
        let written = match self.fft.process_into_buffer(&input, &mut output, None) {
            Ok((_, written)) => written,
            Err(e) => {
                eprintln!("Resampler-Fehler: {e}");
                0
            }
        };
        self.pending.drain(..need * 2);

        let mut start = 0;
        if self.skip > 0 {
            start = self.skip.min(written);
            self.skip -= start;
        }
        let end = start + (written - start).min(self.limit.saturating_sub(self.out_frames) as usize);
        self.out_frames += (end - start) as u64;
        if end > start {
            sink(&self.out[start * 2..end * 2])?;
        }
        Ok(())
    }

    fn feed(&mut self, stereo: &[f32], sink: &mut Sink) -> Result<(), Cmd> {
        self.in_frames += (stereo.len() / 2) as u64;
        self.pending.extend_from_slice(stereo);
        while self.pending.len() >= self.fft.input_frames_next() * 2 {
            self.run_chunk(sink)?;
        }
        Ok(())
    }

    /// Spült den Rest samt Filterverzögerung, damit das Titelende nicht fehlt.
    fn finish(&mut self, sink: &mut Sink) -> Result<(), Cmd> {
        self.limit = (self.in_frames as f64 * self.ratio).ceil() as u64;
        while self.out_frames < self.limit {
            let need = self.fft.input_frames_next() * 2;
            if self.pending.len() < need {
                self.pending.resize(need, 0.0);
            }
            self.run_chunk(sink)?;
        }
        Ok(())
    }
}

fn decode_file(
    path: &Path,
    start_s: f64,
    shared: &Shared,
    cmd_rx: &Receiver<Cmd>,
    producer: &mut Producer<f32>,
    out_rate: u32,
    dsp: &mut Dsp,
) -> Result<Outcome, String> {
    let mut source = Source::open(path)?;
    if start_s > 0.0 {
        // Springt etwas vor die Wunschstelle; die tatsächliche Stelle geht in die Positionsanzeige.
        match source.seek(start_s) {
            Ok(actual) => shared.start_s.store(actual.to_bits(), Ordering::Release),
            Err(e) => return Err(e),
        }
    }
    let Source { mut format, mut decoder, track_id, .. } = source;

    let mut resampler: Option<Resample> = None;
    let mut resampler_rate = 0u32;
    let mut interleaved: Vec<f32> = Vec::new();
    let mut stereo: Vec<f32> = Vec::new();
    let mut decoded_any = false;
    let mut interrupted: Option<Cmd> = None;

    macro_rules! sink {
        () => {
            &mut |s: &[f32]| {
                let out = dsp.process_chunk(s);
                push_samples(producer, out, cmd_rx)
            }
        };
    }

    loop {
        let packet = match format.next_packet() {
            Ok(Some(p)) => p,
            Ok(None) => break,
            Err(e) => {
                if decoded_any {
                    break; // Dateiende oder abgeschnittener Datenstrom
                }
                return Err(crate::tf!("Lesefehler: {e}", "Read error: {e}"));
            }
        };
        if packet.track_id != track_id {
            continue;
        }
        let audio = match decoder.decode(&packet) {
            Ok(a) => a,
            Err(SymError::DecodeError(_)) => continue, // defektes Paket überspringen
            Err(e) => {
                if decoded_any {
                    break;
                }
                return Err(crate::tf!("Dekodierfehler: {e}", "Decoding error: {e}"));
            }
        };
        decoded_any = true;

        let spec = audio.spec();
        let in_rate = spec.rate();
        let channels = spec.channels().count();
        if channels == 0 {
            continue;
        }
        interleaved.resize(audio.samples_interleaved(), 0.0);
        audio.copy_to_slice_interleaved(&mut interleaved);

        // Auf Stereo bringen (Mono doppeln, Mehrkanal: die ersten zwei Kanäle).
        stereo.clear();
        match channels {
            1 => stereo.extend(interleaved.iter().flat_map(|&s| [s, s])),
            2 => stereo.extend_from_slice(&interleaved),
            n => stereo.extend(interleaved.chunks_exact(n).flat_map(|f| [f[0], f[1]])),
        }

        let result = if in_rate == out_rate {
            let out = dsp.process_chunk(&stereo);
            push_samples(producer, out, cmd_rx)
        } else {
            if resampler.is_none() || resampler_rate != in_rate {
                resampler = Some(Resample::new(in_rate, out_rate)?);
                resampler_rate = in_rate;
            }
            resampler.as_mut().expect("Resampler").feed(&stereo, sink!())
        };
        if let Err(cmd) = result {
            interrupted = Some(cmd);
            break;
        }
    }

    if interrupted.is_none() {
        if let Some(r) = resampler.as_mut() {
            if let Err(cmd) = r.finish(sink!()) {
                interrupted = Some(cmd);
            }
        }
    }
    if !decoded_any {
        return Err(crate::i18n::t("Keine Audiodaten dekodiert", "No audio data decoded").into());
    }
    Ok(match interrupted {
        Some(cmd) => Outcome::Interrupted(cmd),
        None => Outcome::Finished,
    })
}

#[cfg(test)]
mod tests {
    #[test]
    fn cpu_load_is_measured_per_block_and_smoothed() {
        let mut dsp = Dsp::bypassed(48000);
        assert_eq!(dsp.shared.cpu_stamp.load(Ordering::Relaxed), 0, "vor dem ersten Block gibt es keinen Wert");
        let block = vec![0.1f32; 4800 * 2]; // 0,1 s
        for _ in 0..30 {
            dsp.process_chunk(&block);
        }
        let load = f32::from_bits(dsp.shared.cpu_load.load(Ordering::Relaxed));
        assert!(load.is_finite() && load > 0.0 && load < 1.0, "Last {load}");
        assert!(dsp.shared.cpu_stamp.load(Ordering::Relaxed) != 0);
    }

    use super::*;
    use std::process::Command;

    #[test]
    fn feed_converts_to_the_device_rate_and_counts_engine_frames() {
        for (from, to) in [(48_000u32, 44_100u32), (44_100, 96_000), (48_000, 48_000)] {
            let (mut prod, mut cons) = RingBuffer::<f32>::new(from as usize * 4);
            for _ in 0..from * 2 {
                prod.push(0.25).unwrap();
            }
            let consumed = AtomicU64::new(0);
            let mut feed = Feed::new(from, to).unwrap();
            let out: Vec<(f32, f32)> = (0..to / 2).map(|_| feed.next(&mut cons, &consumed)).collect();
            // eine halbe Sekunde Ausgabe verbraucht eine halbe Sekunde Eingabe (bis auf einen Block)
            let used = consumed.load(Ordering::Relaxed) as i64;
            assert!((used - i64::from(from / 2)).abs() < 3000, "{from}->{to}: {used}");
            let (l, r) = out[out.len() - 100];
            assert!((l - 0.25).abs() < 0.01 && (r - 0.25).abs() < 0.01, "{from}->{to}: {l} {r}");
        }
    }

    /// Erzeugt mit ffmpeg eine 1-s-Sinus-MP3 (1 kHz, Amplitude 0,5).
    fn make_mp3(dir: &Path, name: &str, rate: u32, channels: u32) -> Option<PathBuf> {
        let path = dir.join(name);
        // Kanäle direkt erzeugen: ein Upmix durch ffmpeg würde den Pegel dämpfen.
        let one = "0.5*sin(2*PI*1000*t)";
        let expr = if channels == 1 { one.to_string() } else { format!("{one}|{one}") };
        let status = Command::new("ffmpeg")
            .args(["-y", "-loglevel", "error", "-f", "lavfi", "-i"])
            .arg(format!("aevalsrc={expr}:s={rate}:d=1"))
            .arg(&path)
            .status()
            .ok()?;
        status.success().then_some(path)
    }

    fn decode_test(path: &Path, rx: &Receiver<Cmd>, prod: &mut Producer<f32>, rate: u32, dsp: &mut Dsp) -> Result<Outcome, String> {
        let shared = dsp.shared.clone();
        decode_file(path, 0.0, &shared, rx, prod, rate, dsp)
    }

    /// Dekodiert eine Datei komplett in einen großen Puffer.
    fn decode_all(path: &Path, out_rate: u32) -> Vec<f32> {
        let (mut prod, mut cons) = RingBuffer::<f32>::new(out_rate as usize * 4 * 2);
        let (_tx, rx) = mpsc::channel::<Cmd>();
        match decode_test(path, &rx, &mut prod, out_rate, &mut Dsp::bypassed(out_rate)).expect("decode") {
            Outcome::Finished => {}
            Outcome::Interrupted(_) => panic!("unterbrochen"),
        }
        let mut v = Vec::new();
        while let Ok(s) = cons.pop() {
            v.push(s);
        }
        v
    }

    fn check(out: &[f32], out_rate: u32, expect_stereo_same: bool) {
        let frames = out.len() / 2;
        // 1 s Ton; MP3-Füllsamples erlauben einige tausend Frames Toleranz.
        let diff = (frames as i64 - out_rate as i64).abs();
        assert!(diff < 3000, "{frames} Frames bei {out_rate} Hz (Abweichung {diff})");
        let mid = &out[(frames / 2 - 2000) * 2..(frames / 2 + 2000) * 2];
        let left: Vec<f32> = mid.iter().step_by(2).copied().collect();
        let peak = left.iter().fold(0.0f32, |m, s| m.max(s.abs()));
        assert!((peak - 0.5).abs() < 0.03, "Spitzenpegel {peak} bei {out_rate} Hz");
        let crossings = left.windows(2).filter(|w| w[0] <= 0.0 && w[1] > 0.0).count();
        let seconds = left.len() as f32 / out_rate as f32;
        let freq = crossings as f32 / seconds;
        assert!((freq - 1000.0).abs() < 40.0, "Frequenz {freq} Hz");
        if expect_stereo_same {
            let same = mid.chunks_exact(2).all(|f| (f[0] - f[1]).abs() < 1e-4);
            assert!(same, "linker und rechter Kanal sollten gleich sein");
        }
    }

    #[test]
    fn decodes_with_and_without_resampling() {
        let dir = std::env::temp_dir().join("tube-player-engine-test");
        std::fs::create_dir_all(&dir).unwrap();
        let Some(stereo44) = make_mp3(&dir, "s44.mp3", 44100, 2) else {
            eprintln!("ffmpeg fehlt – Test übersprungen");
            return;
        };
        let mono48 = make_mp3(&dir, "m48.mp3", 48000, 1).unwrap();
        let stereo32 = make_mp3(&dir, "s32.mp3", 32000, 2).unwrap();

        check(&decode_all(&stereo44, 44100), 44100, true); // ohne Resampling
        check(&decode_all(&stereo44, 48000), 48000, true); // 44,1 -> 48 kHz
        check(&decode_all(&mono48, 48000), 48000, true); // Mono wird verdoppelt
        check(&decode_all(&mono48, 44100), 44100, true); // 48 -> 44,1 kHz
        check(&decode_all(&stereo32, 48000), 48000, true); // 32 -> 48 kHz
    }

    #[test]
    fn broken_file_reports_error() {
        let dir = std::env::temp_dir().join("tube-player-engine-test");
        std::fs::create_dir_all(&dir).unwrap();
        let bad = dir.join("bad.mp3");
        std::fs::write(&bad, b"das ist keine mp3 datei, nur text").unwrap();
        let (mut prod, _cons) = RingBuffer::<f32>::new(1024);
        let (_tx, rx) = mpsc::channel::<Cmd>();
        assert!(decode_test(&bad, &rx, &mut prod, 48000, &mut Dsp::bypassed(48000)).is_err());
    }

    #[test]
    fn new_command_interrupts_decoding() {
        let dir = std::env::temp_dir().join("tube-player-engine-test");
        std::fs::create_dir_all(&dir).unwrap();
        let Some(path) = make_mp3(&dir, "int.mp3", 44100, 2) else { return };
        // Kleiner Puffer: der Decoder muss warten und sieht den Befehl.
        let (mut prod, _cons) = RingBuffer::<f32>::new(4096);
        let (tx, rx) = mpsc::channel::<Cmd>();
        tx.send(Cmd::Stop).unwrap();
        assert!(matches!(
            decode_test(&path, &rx, &mut prod, 44100, &mut Dsp::bypassed(44100)),
            Ok(Outcome::Interrupted(Cmd::Stop))
        ));
    }

    /// Ganze Kette mit echtem Ausgabegerät: Finished-Meldung, defekte Datei, Unterbrechung.
    #[test]
    fn engine_plays_and_reports_events() {
        let dir = std::env::temp_dir().join("tube-player-engine-test");
        std::fs::create_dir_all(&dir).unwrap();
        let Some(good) = make_mp3(&dir, "play.mp3", 44100, 2) else { return };
        let bad = dir.join("bad2.mp3");
        std::fs::write(&bad, b"kein mp3").unwrap();
        let Ok(engine) = Engine::new(Catalog::builtin()) else {
            eprintln!("kein Audiogerät – Test übersprungen");
            return;
        };
        engine.set_paused(true); // stumm testen; der Puffer läuft nicht leer
        engine.play(good.clone(), 1);
        // Pausiert wird nicht verbraucht: Titel (1 s) passt nicht komplett in den 200-ms-Puffer.
        std::thread::sleep(Duration::from_millis(500));
        assert_eq!(engine.events().count(), 0, "Titel kann pausiert nicht fertig werden");
        engine.set_paused(false);
        let wait = |id: u64| {
            let start = Instant::now();
            while start.elapsed() < Duration::from_secs(5) {
                for e in engine.events() {
                    match e {
                        Event::Finished { generation } if generation == id => return "finished".to_string(),
                        Event::Failed { generation, .. } if generation == id => return "failed".to_string(),
                        _ => {}
                    }
                }
                std::thread::sleep(Duration::from_millis(10));
            }
            "timeout".to_string()
        };
        assert_eq!(wait(1), "finished");
        engine.play_next_gapless(bad, 2);
        assert_eq!(wait(2), "failed");
        // Neuer Start unterbricht einen laufenden Titel.
        engine.play(good.clone(), 3);
        engine.play(good, 4);
        assert_eq!(wait(4), "finished");
    }

    #[test]
    fn decoding_can_start_in_the_middle() {
        use crate::source::test_wav;
        // Wert = 0,4 * t: der erste Abtastwert verrät, wo die Wiedergabe beginnt (Bypass, Rate unverändert).
        let path = test_wav("engine-seek", 44100, 1, 2.0, |t| t * 0.4);
        let (mut prod, mut cons) = RingBuffer::<f32>::new(44100 * 4 * 2);
        let (_tx, rx) = mpsc::channel::<Cmd>();
        let mut dsp = Dsp::bypassed(44100);
        let shared = dsp.shared.clone();
        assert!(matches!(decode_file(&path, 1.0, &shared, &rx, &mut prod, 44100, &mut dsp), Ok(Outcome::Finished)));
        let start = f64::from_bits(shared.start_s.load(Ordering::Relaxed));
        assert!((start - 1.0).abs() < 0.05, "Startstelle {start}");
        let mut v = Vec::new();
        while let Ok(x) = cons.pop() {
            v.push(x);
        }
        let frames = v.len() / 2;
        assert!((frames as f64 / 44100.0 - (2.0 - start)).abs() < 0.1, "{frames} Frames ab {start} s");
        // Hinter der Modelllatenz steigt der Wert weiter: der Rest endet bei etwa 0,8.
        let last = v[v.len() - 2];
        assert!((last - 0.8).abs() < 0.03, "letzter Wert {last}");
    }

    #[test]
    fn position_follows_seek_and_playback_silently() {
        use crate::source::test_wav;
        let path = test_wav("engine-pos", 44100, 2, 3.0, |_| 0.0); // Stille: nichts zu hören
        let Ok(engine) = Engine::new(Catalog::builtin()) else {
            eprintln!("kein Audiogerät – Test übersprungen");
            return;
        };
        engine.set_paused(true);
        engine.play_from(path.clone(), 1, 1.5);
        std::thread::sleep(Duration::from_millis(400));
        let p = engine.position_s();
        assert!((p - 1.5).abs() < 0.1, "pausiert bei {p}");
        engine.set_paused(false);
        std::thread::sleep(Duration::from_millis(800));
        let p = engine.position_s();
        assert!(p > 2.0 && p < 2.6, "nach 0,8 s Wiedergabe bei {p}");
        engine.play(path, 2);
        std::thread::sleep(Duration::from_millis(300));
        let p = engine.position_s();
        assert!(p < 0.6, "nach neuem Start bei {p}");
    }

    /// Pegel einer Frequenz (einzelne DFT-Zeile über ganze Perioden), als Amplitude.
    fn tone_level(x: &[f32], f: f64, rate: f64) -> f64 {
        let (mut re, mut im) = (0.0f64, 0.0f64);
        for (n, v) in x.iter().enumerate() {
            let w = 2.0 * std::f64::consts::PI * f * n as f64 / rate;
            re += *v as f64 * w.cos();
            im += *v as f64 * w.sin();
        }
        2.0 * (re * re + im * im).sqrt() / x.len() as f64
    }

    /// Ganze Kette: MP3 -> Decoder -> Resampler -> Röhrenmodell. Das Modell muss
    /// die zweite Oberwelle erzeugen, der Bypass nicht.
    #[test]
    fn tube_model_adds_second_harmonic_through_the_whole_chain() {
        let dir = std::env::temp_dir().join("tube-player-engine-test");
        std::fs::create_dir_all(&dir).unwrap();
        let Some(path) = make_mp3(&dir, "tube.mp3", 44100, 2) else { return };
        let left_mid = |dsp: &mut Dsp| {
            let (mut prod, mut cons) = RingBuffer::<f32>::new(48000 * 4 * 2);
            let (_tx, rx) = mpsc::channel::<Cmd>();
            decode_test(&path, &rx, &mut prod, 48000, dsp).expect("decode");
            let mut all = Vec::new();
            while let Ok(s) = cons.pop() {
                all.push(s);
            }
            // Mitte, 4800 Frames = 100 Perioden bei 1 kHz
            let start = (all.len() / 2 / 2 - 2400) * 2;
            all[start..start + 9600].iter().step_by(2).copied().collect::<Vec<f32>>()
        };
        let modelled = left_mid(&mut Dsp::with(48000, false, 0.0).0);
        let h1 = tone_level(&modelled, 1000.0, 48000.0);
        let h2 = tone_level(&modelled, 2000.0, 48000.0);
        let h2_dbc = 20.0 * (h2 / h1).log10();
        // Eingang -6 dBFS Spitze, 0 dB Aussteuerung: etwa -24 dBc
        assert!(h2_dbc > -30.0 && h2_dbc < -18.0, "H2 {h2_dbc} dBc");
        assert!((20.0 * (h1 / 0.5).log10()).abs() < 1.5, "Grundwelle {h1} weicht stark vom Eingang ab");

        let bypassed = left_mid(&mut Dsp::bypassed(48000));
        let b1 = tone_level(&bypassed, 1000.0, 48000.0);
        let b2 = tone_level(&bypassed, 2000.0, 48000.0);
        assert!(20.0 * (b2 / b1).log10() < -60.0, "Bypass darf nicht verzerren");
    }

    /// Phonostrecke und Röhre umgangen: Die Ausgabe ist das Eingangssignal, nur verzögert (Bit für Bit gleich),
    /// und zwar um mindestens die Verzögerung der Phonostrecke.
    #[test]
    fn bypassed_chains_only_delay_the_signal() {
        let input: Vec<f32> = (0..9600).flat_map(|i| { let x = (i as f32 * 0.13).sin() * 0.4; [x, x * 0.7] }).collect();
        let (mut dsp, _tx) = Dsp::with(48000, true, 0.0);
        let mut out = Vec::new();
        for block in input.chunks(960) {
            out.extend_from_slice(dsp.process_chunk(block));
        }
        let latency = dsp.phono.latency_samples();
        let shift = (0..800).find(|&k| out[2 * k..2 * k + 2000] == input[..2000]).expect("verzögerte Kopie");
        assert!(shift >= latency, "Verzögerung {shift} Frames, Phonostrecke allein {latency}");
    }

    /// Der Ausgangs-Limiter hält die Ausgabe unter der Grenze und meldet seinen Eingriff für die Warnlampe.
    #[test]
    fn the_output_limiter_catches_overs_and_raises_the_warning() {
        let (mut dsp, _tx) = Dsp::with(48000, true, 0.0);
        let loud: Vec<f32> = (0..9600).flat_map(|i| { let x = (i as f32 * 0.2).sin() * 1.8; [x, x] }).collect();
        let mut peak = 0f32;
        for block in loud.chunks(960) {
            peak = dsp.process_chunk(block).iter().fold(peak, |a, v| a.max(v.abs()));
        }
        assert!(peak < 1.0, "Ausgabespitze {peak}");
        assert_ne!(dsp.shared.limit_stamp.load(Ordering::Relaxed), 0, "Lampe nicht gesetzt");
        assert!(f32::from_bits(dsp.shared.limit_db.load(Ordering::Relaxed)) > 3.0);
        // Ausgeschaltet: keine Absenkung, die Spitze bleibt.
        let (mut dsp, _tx) = Dsp::with(48000, true, 0.0);
        dsp.shared.out_limiter.store(false, Ordering::Relaxed);
        let mut peak = 0f32;
        for block in loud.chunks(960) {
            peak = dsp.process_chunk(block).iter().fold(peak, |a, v| a.max(v.abs()));
        }
        assert!(peak > 1.7, "Spitze ohne Limiter {peak}");
        assert_eq!(dsp.shared.limit_stamp.load(Ordering::Relaxed), 0);
    }

    /// Alle vier Kombinationen von Platte und Röhre (an/aus) klingen bei Musikpegel gleich laut.
    #[test]
    fn all_bypass_combinations_have_the_same_loudness() {
        let freqs: Vec<f64> = (0..40).map(|i| 60.0 * (10_000.0f64 / 60.0).powf(i as f64 / 39.0)).collect();
        let n = 48_000 * 3;
        let k = 10f64.powf(-20.0 / 20.0) * std::f64::consts::SQRT_2 / (freqs.len() as f64).sqrt() * 1.0; // Spitze eines −20-dBFS-Sinus je Anteil
        let signal: Vec<f32> = (0..n).flat_map(|i| {
            let x: f64 = freqs.iter().enumerate().map(|(j, f)| (2.0 * std::f64::consts::PI * f * i as f64 / 48_000.0 + j as f64 * 1.7).sin()).sum::<f64>() * k / std::f64::consts::SQRT_2;
            [x as f32, x as f32]
        }).collect();
        let level = |tube_bypass: bool, phono_bypass: bool| {
            let (mut dsp, _tx) = Dsp::with(48000, tube_bypass, 0.0);
            dsp.shared.phono_bypass.store(phono_bypass, Ordering::Relaxed);
            let mut out = Vec::new();
            for block in signal.chunks(960) {
                out.extend_from_slice(dsp.process_chunk(block));
            }
            let body = &out[2 * 48_000..];
            10.0 * (body.iter().map(|&v| (v as f64) * (v as f64)).sum::<f64>() / body.len() as f64).log10()
        };
        let reference = level(true, true);
        for (tb, pb) in [(false, true), (true, false), (false, false)] {
            let diff = level(tb, pb) - reference;
            eprintln!("Röhre {} Platte {}: {diff:+.2} dB", if tb { "aus" } else { "an" }, if pb { "aus" } else { "an" });
            assert!(diff.abs() < 1.0, "Röhre aus={tb}, Platte aus={pb}: {diff:.2} dB");
        }
    }

    /// Lange im Bypass schläft das Röhrenmodell (spart Rechenzeit) und wacht beim Zurückschalten wieder auf.
    #[test]
    fn the_tube_model_sleeps_in_a_long_bypass_and_wakes_up_again() {
        let (mut dsp, _tx) = Dsp::with(48000, true, 0.0);
        let block = vec![0.1f32; 2 * 4800];
        for _ in 0..105 {
            dsp.process_chunk(&block);
        }
        assert!(dsp.model.is_asleep(), "nach über 10 s Bypass schläft das Modell");
        dsp.shared.tube_bypass.store(false, Ordering::Relaxed);
        for _ in 0..10 {
            dsp.process_chunk(&block);
        }
        assert!(!dsp.model.is_asleep() && !dsp.model.is_bypass());
    }

    /// Beim Start ersetzt die gemerkte Schaltung das Modell: auch das neue Modell schläft, wenn der Bypass steht.
    #[test]
    fn a_replacement_model_in_bypass_sleeps_too() {
        let (mut dsp, tx) = Dsp::with(48000, false, 0.0);
        dsp.shared.tube_bypass.store(true, Ordering::Relaxed);
        tx.send(Box::new(TubeModel::new(48000.0))).unwrap();
        let block = vec![0.1f32; 2 * 4800];
        dsp.process_chunk(&block);
        dsp.process_chunk(&block);
        assert!(dsp.incoming.is_none() && dsp.model.is_asleep());
        // Auch eine Reglerbewegung im Bypass: neues Modell, schläft gleich
        tx.send(Box::new(TubeModel::new(48000.0))).unwrap();
        dsp.process_chunk(&block);
        dsp.process_chunk(&block);
        assert!(dsp.model.is_asleep());
    }

    /// Steht der Bypass schon beim ersten Ton (so gemerkt), schläft das Modell von Anfang an.
    #[test]
    fn the_model_sleeps_from_the_first_sound_when_the_app_starts_in_bypass() {
        let (mut dsp, _tx) = Dsp::with(48000, false, 0.0);
        // Die Einstellung kommt nach dem Aufbau, vor dem ersten Ton
        dsp.shared.tube_bypass.store(true, Ordering::Relaxed);
        dsp.process_chunk(&vec![0.1f32; 2 * 4800]);
        assert!(dsp.model.is_asleep());
        // Bypass erst während der Wiedergabe: wach bis zum Ablauf der zehn Sekunden
        let (mut dsp, _tx) = Dsp::with(48000, false, 0.0);
        dsp.process_chunk(&vec![0.1f32; 2 * 4800]);
        dsp.shared.tube_bypass.store(true, Ordering::Relaxed);
        dsp.process_chunk(&vec![0.1f32; 2 * 4800]);
        assert!(!dsp.model.is_asleep());
    }

    /// Fader, Mute und Balance wirken auf den Ausgang; die Anzeige misst dahinter.
    #[test]
    fn the_fader_mute_and_balance_shape_the_output_and_the_meter_follows() {
        let input: Vec<f32> = (0..9600).flat_map(|i| { let x = (i as f32 * 0.13).sin() * 0.4; [x, x] }).collect();
        let run = |set: &dyn Fn(&Shared)| {
            let (mut dsp, _tx) = Dsp::with(48000, true, 0.0);
            set(&dsp.shared);
            dsp.fader_gain = fader_target(&dsp.shared);
            let mut out = Vec::new();
            for block in input.chunks(960) {
                out.extend_from_slice(dsp.process_chunk(block));
            }
            let peak = |ch: usize| out[4000..].chunks_exact(2).fold(0f32, |a, f| a.max(f[ch].abs()));
            let metered = (f32::from_bits(dsp.shared.out_peak_l.load(Ordering::Relaxed)), f32::from_bits(dsp.shared.out_peak_r.load(Ordering::Relaxed)));
            (peak(0), peak(1), metered)
        };
        let (l0, r0, _) = run(&|_| {});
        let (l6, _, _) = run(&|s| s.volume_db.store((-6.0f32).to_bits(), Ordering::Relaxed));
        assert!((l6 / l0 - 0.501).abs() < 0.01, "{}", l6 / l0);
        let (lm, rm, meter) = run(&|s| s.muted.store(true, Ordering::Relaxed));
        assert!(lm == 0.0 && rm == 0.0 && meter == (0.0, 0.0));
        let (lb, rb, meter) = run(&|s| s.balance.store(1.0f32.to_bits(), Ordering::Relaxed));
        assert!(lb == 0.0 && (rb / r0 - 1.0).abs() < 0.01 && meter.0 == 0.0 && meter.1 > 0.0);
        // Ganz unten am Fader (−∞) ist es still
        let (lz, _, _) = run(&|s| s.volume_db.store(VOLUME_MIN_DB.to_bits(), Ordering::Relaxed));
        assert_eq!(lz, 0.0);
        assert!(l0 > 0.05);
    }

    /// Die feste Reserve wirkt gleich auf Bypass und Kette, damit A/B bei gleicher Lautstärke geht.
    #[test]
    fn the_output_headroom_applies_the_same_gain_to_everything() {
        let input: Vec<f32> = (0..9600).flat_map(|i| { let x = (i as f32 * 0.13).sin() * 0.4; [x, x] }).collect();
        let peak_with = |trim: f32| {
            let (mut dsp, _tx) = Dsp::with(48000, true, 0.0);
            dsp.shared.out_trim_db.store(trim.to_bits(), Ordering::Relaxed);
            dsp.trim_gain = 10f32.powf(trim / 20.0);
            let mut out = Vec::new();
            for block in input.chunks(960) {
                out.extend_from_slice(dsp.process_chunk(block));
            }
            out[4000..].iter().fold(0f32, |a, v| a.max(v.abs()))
        };
        let ratio = peak_with(-6.0) / peak_with(0.0);
        assert!((ratio - 0.501).abs() < 0.005, "Verhältnis {ratio}");
    }

    /// Die adaptive Loudness hebt den Bass nur bei leisem Pegel an, lässt 1 kHz stehen und übernimmt auf Wunsch
    /// den gemessenen Pegel als Referenz.
    #[test]
    fn the_adaptive_loudness_lifts_the_bass_only_when_it_is_quiet() {
        let tone = |f: f32, amp: f32| -> Vec<f32> { (0..48000 * 4).flat_map(|i| { let x = (i as f32 * 2.0 * std::f32::consts::PI * f / 48000.0).sin() * amp; [x, x] }).collect() };
        let gain = |f: f32, amp: f32, on: bool| {
            let (mut dsp, _tx) = Dsp::with(48000, true, 0.0);
            dsp.shared.loud_on.store(on, Ordering::Relaxed);
            let mut out = Vec::new();
            for block in tone(f, amp).chunks(960) {
                out.extend_from_slice(dsp.process_chunk(block));
            }
            let peak = out[out.len() - 9600..].iter().fold(0f32, |a, v| a.max(v.abs()));
            let level = f32::from_bits(dsp.shared.loud_level.load(Ordering::Relaxed));
            (20.0 * (peak / amp).log10(), level)
        };
        let (off_bass, _) = gain(100.0, 0.004, false);
        let (on_bass, level) = gain(100.0, 0.004, true);
        let (off_mid, _) = gain(1000.0, 0.004, false);
        let (on_mid, _) = gain(1000.0, 0.004, true);
        assert!(level < -50.0 && level > -90.0, "gemessen {level}");
        assert!(on_bass - off_bass > 3.0, "Bass nur {} dB mehr", on_bass - off_bass);
        assert!((on_mid - off_mid).abs() < 1.0, "1 kHz ändert sich um {} dB", on_mid - off_mid);
        // Laut: nichts
        let (off_loud, _) = gain(100.0, 0.5, false);
        let (on_loud, _) = gain(100.0, 0.5, true);
        assert!((on_loud - off_loud).abs() < 0.3, "{}", on_loud - off_loud);
        // Referenz setzen: der gemessene Pegel wird übernommen, danach wirkt es dort nicht mehr
        let (mut dsp, _tx) = Dsp::with(48000, true, 0.0);
        dsp.shared.loud_on.store(true, Ordering::Relaxed);
        let t = tone(100.0, 0.004);
        for block in t.chunks(960).take(100) {
            dsp.process_chunk(block);
        }
        dsp.shared.loud_cal.store(true, Ordering::Relaxed);
        dsp.process_chunk(&t[..1920]);
        let measured = f32::from_bits(dsp.shared.loud_level.load(Ordering::Relaxed));
        let reference = f32::from_bits(dsp.shared.loud_ref.load(Ordering::Relaxed));
        assert!((measured - reference).abs() < 0.5, "Messung {measured}, Referenz {reference}");
        assert!(!dsp.shared.loud_cal.load(Ordering::Relaxed));
        for block in t.chunks(960).take(60) {
            dsp.process_chunk(block);
        }
        let g = f32::from_bits(dsp.shared.loud_gains[0].load(Ordering::Relaxed));
        assert!(g < 0.5, "bei der Referenz kaum Anhebung, ist {g}");
        // Offset von Hand: die Referenz wandert nach oben, derselbe Pegel liegt nun darunter und wird angehoben
        dsp.shared.loud_offset.store(8f32.to_bits(), Ordering::Relaxed);
        for block in t.chunks(960).take(60) {
            dsp.process_chunk(block);
        }
        let g2 = f32::from_bits(dsp.shared.loud_gains[0].load(Ordering::Relaxed));
        assert!(g2 > g + 1.0, "mit Offset mehr Anhebung: {g} -> {g2}");
        // „Referenz setzen“ stellt den Offset wieder auf null
        dsp.shared.loud_cal.store(true, Ordering::Relaxed);
        dsp.process_chunk(&t[..1920]);
        assert_eq!(f32::from_bits(dsp.shared.loud_offset.load(Ordering::Relaxed)), 0.0);
    }

    /// Mit der Phonostrecke an und einem Tonabnehmer mit Resonanz klingt es anders; im Bypass nicht.
    #[test]
    fn phono_chain_on_changes_the_treble_and_off_does_not() {
        let tone = |f: f32| -> Vec<f32> { (0..24000).flat_map(|i| { let x = (i as f32 * 2.0 * std::f32::consts::PI * f / 48000.0).sin() * 0.1; [x, x] }).collect() };
        let level = |dsp: &mut Dsp, f: f32| {
            let mut out = Vec::new();
            for block in tone(f).chunks(960) {
                out.extend_from_slice(dsp.process_chunk(block));
            }
            let body: Vec<f64> = out[24000..].iter().step_by(2).map(|&v| v as f64).collect();
            10.0 * (body.iter().map(|v| v * v).sum::<f64>() / body.len() as f64).log10()
        };
        let (mut dsp, _tx) = Dsp::with(48000, true, 0.0);
        dsp.shared.phono_cart.store(1, Ordering::Relaxed);
        dsp.shared.phono_load_pf.store(500.0f32.to_bits(), Ordering::Relaxed);
        let off = level(&mut dsp, 7000.0) - level(&mut dsp, 1000.0);
        dsp.shared.phono_bypass.store(false, Ordering::Relaxed);
        let on = level(&mut dsp, 7000.0) - level(&mut dsp, 1000.0);
        assert!(off.abs() < 0.05, "aus: {off} dB");
        assert!(on > 1.5, "an: {on} dB");
    }

    /// Der Frequenzgang wird erst beim Lesen gemessen (`response_dirty`). Das ist dasselbe wie Messen nach jedem
    /// Setter, wenn die Messung das Modell nicht verändert. Vom Pegel hängt sie ein wenig ab (gemessen: 0,15 dB bei
    /// +12 dB Vorstufe und +6 dB Pegelsteller); die späte Messung zeigt dann den aktuellen Pegel.
    /// Das rosa Rauschen geht durch Lautstärke und Raumkorrektur, sonst durch nichts.
    #[test]
    fn noise_passes_only_volume_room_correction_and_limiter() {
        let level = |room: roomeq::Settings| {
            let (mut dsp, _tx) = Dsp::with(48000, false, 0.0);
            dsp.shared.eq_on.store(true, Ordering::Relaxed);
            *dsp.shared.room.lock().unwrap() = room;
            let mut sum = 0.0f32;
            for _ in 0..100 {
                sum += dsp.noise_block(1024).iter().map(|x| x * x).sum::<f32>();
            }
            assert_eq!(dsp.pushed, 0, "das Rauschen zählt nicht zum Titel");
            sum
        };
        let flat = level(Default::default());
        let mut cut = roomeq::Settings { on: true, ..Default::default() };
        for b in &mut cut.bands {
            b.gain_db = -15.0;
            b.bw_oct = 3.0;
        }
        assert!(flat > 1.0 && level(cut) < flat * 0.7);
    }

    #[test]
    fn measuring_the_response_leaves_the_model_unchanged() {
        let catalog = Catalog::builtin();
        let mut m = TubeModel::build(48000.0, &catalog, "ECC83, zwei Stufen", "Übertrager, vollbandig", &mut TableCache::default()).unwrap();
        let first = measure_response(&mut m);
        assert_eq!(first, measure_response(&mut m), "zweite Messung weicht von der ersten ab");
        m.set_drive_db(12.0);
        m.set_stage_drive_db(6.0);
        let driven = measure_response(&mut m);
        let worst = first.iter().zip(&driven).map(|(a, b)| (a[1] - b[1]).abs()).fold(0.0, f64::max);
        assert!(worst < 0.5, "Frequenzgang ändert sich mit dem Pegel um bis zu {worst} dB");
    }

    /// Schaltungswechsel mitten im Signal: kein Knacken, danach gilt die neue Schaltung.
    #[test]
    fn switching_the_circuit_crossfades_without_clicks() {
        let rate = 48000u32;
        let (mut dsp, tx) = Dsp::with(rate, false, 0.0);
        let catalog = Catalog::builtin();
        let double = TubeModel::build(
            rate as f32,
            &catalog,
            "ECC83, zwei Stufen",
            "Übertrager, vollbandig",
            &mut TableCache::default(),
        )
        .unwrap();

        // 1 kHz, -6 dBFS Spitze, 3 s, in Blöcken von 1000 Frames
        let total = rate as usize * 3;
        let signal: Vec<f32> = (0..total)
            .flat_map(|n| {
                let v = (0.5 * (2.0 * std::f64::consts::PI * 1000.0 * n as f64 / rate as f64).sin()) as f32;
                [v, v]
            })
            .collect();
        let mut out = Vec::new();
        let mut double = Some(Box::new(double));
        for (i, block) in signal.chunks(2000).enumerate() {
            if i == 70 {
                tx.send(double.take().unwrap()).unwrap();
            }
            out.extend_from_slice(dsp.process_chunk(block));
        }
        let left: Vec<f32> = out.iter().step_by(2).copied().collect();
        assert!(left.iter().all(|v| v.is_finite()));

        let h2_dbc = |from: usize| {
            let w = &left[from..from + 4800];
            20.0 * (tone_level(w, 2000.0, rate as f64) / tone_level(w, 1000.0, rate as f64)).log10()
        };
        let before = h2_dbc(20000); // einstufige ECC83: etwa -24 dBc
        let after = h2_dbc(left.len() - 4800); // zweistufig: H2 hebt sich weitgehend auf
        assert!(before > -30.0 && before < -18.0, "vorher H2 {before:.1} dBc");
        assert!(after < before - 20.0, "nachher H2 {after:.1} dBc");

        // Kein Sprung beim Übergang: größter Schritt bleibt nahe dem eines reinen 1-kHz-Tons
        let max_step = left.windows(2).map(|w| (w[1] - w[0]).abs()).fold(0.0, f32::max);
        let normal = 2.0 * std::f32::consts::PI * 1000.0 / rate as f32 * 0.5;
        assert!(max_step < normal * 1.5, "Sprung {max_step} gegen normal {normal}");
    }
}
