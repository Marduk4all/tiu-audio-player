//! Das Phonomodell: Stereo, Block für Block, mit weichem Bypass.
//!
//! Signalweg (bei 8-facher Rate, beide Kanäle gemeinsam): Mastering-Limiter → Schneidkennlinie (RIAA-
//! Vorverzerrung) → Bassmono und Vertikalbegrenzung → Abtastverzerrung der Nadel → Übersprechen → Klirr des
//! Tonabnehmers → Resonanz des Tonabnehmers mit Last → Tonarmresonanz → MC-Übertrager (nur MC, wählbar) →
//! RIAA-Entzerrung. Ohne Verzerrung und bei
//! Nennwerten heben sich Vorverzerrung und Entzerrung auf, übrig bleibt der Frequenzgang des Tonabnehmers;
//! Bauteilstreuung verschiebt die Entzerrung gegen die Schneidkennlinie. Die Verzerrungen sitzen zwischen
//! Vorverzerrung und Entzerrung, deshalb trifft die Abtastverzerrung die angehobenen Höhen.
//!
//! Der Bypass läuft um die Verzögerung des Oversamplers verzögert mit, damit die Gesamtverzögerung unabhängig
//! vom Schalter gleich bleibt.

/// Glättung der gemessenen Leistung und des Zusatzgains beim Lautheitsabgleich (Sekunden).
const ADAPT_POWER_S: f64 = 4.0;
const ADAPT_GAIN_S: f64 = 2.0;
/// Der Zusatzgain bleibt in diesem Bereich (±3 dB) und ruht bei leiser Musik (Rauschen würde sonst mitgemessen).
const ADAPT_LIMIT: f64 = 1.4125;
const ADAPT_MIN_POWER: f64 = 3.2e-5; // −45 dBFS effektiv

use tube_dsp::oversample::{LATENCY, MAX_FACTOR, Oversampler};
use tube_dsp::tolerance::Jitter;
use tube_dsp::Tolerance;

use crate::arm::{self, ARM_Q};
use crate::biquad::Biquad;
use crate::cartridge::{CartridgeParts, CartridgeSpec, Kind, cartridges, filter as cartridge_filter};
use crate::disturb::{Disturbance, Wow};
use crate::cutside::{CutStereo, Crosstalk, Limiter, leak_from_db, separation_db};
use crate::groove::{self, CartridgeDistortion, StylusSpec, Tracing, styli};
use crate::preamp::{self, PhonoPreamp, PreampParts, TubePreamp};
use crate::riaa::{self, RiaaParts};
use crate::sut::{StepUp, SutParts, SutSource, Transformer};

/// Zeit des Überblendens beim Umschalten in Sekunden.
const FADE_S: f64 = 0.02;

/// Streubreiten (1 σ bei 100 % Bauteilstreuung) für Nadelradius (Fertigung und Verschleiß) und Klirr des
/// Generators (Annahmen).
const STYLUS_SIGMA: f64 = 0.08;
const DISTORTION_SIGMA: f64 = 0.15;
/// Streuung des Übersprechens je Kanal (Annahme).
const LEAK_SIGMA: f64 = 0.2;
/// Streuung von Rumpeln und Rillenrauschen je Kanal (Annahmen).
const RUMBLE_SIGMA: f64 = 0.2;
const NOISE_SIGMA: f64 = 0.1;
/// Streuung von effektiver Armmasse und Nachgiebigkeit der Nadel (Annahmen).
const ARM_MASS_SIGMA: f64 = 0.05;
const COMPLIANCE_SIGMA: f64 = 0.15;

/// Zufallsreihe der Phonostrecke: unabhängig von der der Röhrenstrecke, aber an denselben Startwert gebunden.
const SEED_SALT: u64 = 0x5048_4F4E_4F5F_5631;

/// Einzeln schaltbare Eigenschaften der Phonostrecke, in Signalreihenfolge.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum PhonoFeature {
    /// Mastering: Spitzenbegrenzer vor dem Schneiden.
    MasteringLimiter,
    /// Mastering: Differenzsignal (L−R) unterhalb einer Grenzfrequenz abgeschwächt.
    BassMono,
    /// Schneiden: Auslenkung der Vertikalkomponente (L−R) begrenzt.
    VerticalLimit,
    /// Nadel in der Rille: Abtastverzerrung durch den Nadelradius (hängt von Plattenposition und Pegel ab).
    TracingDistortion,
    /// Tonabnehmer: Übersprechen zwischen den Kanälen (begrenzte Kanaltrennung).
    Crosstalk,
    /// Tonabnehmer: Klirr des Generators (gerade oder ungerade Oberwellen je nach Typ).
    CartridgeDistortion,
    /// Tonabnehmer: Induktivität gegen Last und Kabelkapazität (Höhenresonanz).
    CartridgeResonance,
    /// Tonarm: Resonanz der Armmasse gegen die Nadelaufhängung (Hochpass bei etwa 10 Hz mit Überhöhung).
    TonearmResonance,
    /// MC-Übertrager: untere und obere Bandgrenze.
    TransformerResponse,
    /// MC-Übertrager: Verzerrung durch den Kern.
    TransformerCore,
    /// Röhrenvorstufe: Eingangskapazität (Miller) zusätzlich zur Last des Tonabnehmers.
    InputCapacitance,
    /// Röhrenvorstufe: Eingangsrauschen.
    PreampNoise,
    /// Röhrenvorstufe: nichtlineare Kennlinie der Röhren.
    PreampDistortion,
    /// Phonovorstufe: Toleranz der Bauteile der RIAA-Entzerrung (und der Röhren).
    RiaaTolerance,
    /// Störung: Plattenschlag (Welligkeit der Platte, sehr tief).
    Warp,
    /// Störung: Rumpeln des Laufwerks (tiefes Rauschen, von der Entzerrung angehoben).
    Rumble,
    /// Störung: Gleichlaufschwankung (Wow und Flutter), schwankende Tonhöhe.
    WowFlutter,
    /// Störung: Knistern (zufällige Impulse).
    Crackle,
    /// Störung: Rillenrauschen.
    GrooveNoise,
}

/// Einstellbare Werte (Pegel der Störungen, Tonarm).
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum PhonoLevel {
    /// Rumpeln, Effektivwert in dB (Vollaussteuerung = 0 dB), vor der Entzerrung.
    RumbleDb,
    /// Gleichlauf: Spitzenabweichung der Geschwindigkeit in Prozent.
    WowPercent,
    /// Knistern: mittlere Zahl der Impulse je Sekunde.
    CracklePerSecond,
    /// Rillenrauschen, Effektivwert in dB, vor der Entzerrung.
    NoiseDb,
    /// Plattenschlag: Höhe der Grundwelle in mm.
    WarpMm,
    /// Effektive Masse von Tonarm und Tonabnehmer in g.
    ArmMassG,
    /// Nachgiebigkeit der Nadelaufhängung in µm/mN.
    Compliance,
}

impl PhonoLevel {
    pub const ALL: [PhonoLevel; 7] = [PhonoLevel::RumbleDb, PhonoLevel::WowPercent, PhonoLevel::CracklePerSecond, PhonoLevel::NoiseDb, PhonoLevel::WarpMm, PhonoLevel::ArmMassG, PhonoLevel::Compliance];
    pub const COUNT: usize = Self::ALL.len();

    pub const fn index(self) -> usize {
        self as usize
    }

    /// Kleinster und größter Wert.
    pub const fn range(self) -> (f32, f32) {
        match self {
            PhonoLevel::RumbleDb => (-80.0, -30.0),
            PhonoLevel::WowPercent => (0.0, 0.3),
            PhonoLevel::CracklePerSecond => (0.0, 40.0),
            PhonoLevel::NoiseDb => (-80.0, -40.0),
            PhonoLevel::WarpMm => (0.0, 2.0),
            PhonoLevel::ArmMassG | PhonoLevel::Compliance => (5.0, 35.0),
        }
    }

    pub const fn default_value(self) -> f32 {
        match self {
            PhonoLevel::RumbleDb => -60.0,
            PhonoLevel::WowPercent => 0.1,
            PhonoLevel::CracklePerSecond => 4.0,
            PhonoLevel::NoiseDb => -62.0,
            PhonoLevel::WarpMm => 0.5,
            PhonoLevel::ArmMassG => 18.0,
            PhonoLevel::Compliance => 15.0,
        }
    }

    pub fn clamp(self, v: f32) -> f32 {
        let (lo, hi) = self.range();
        v.clamp(lo, hi)
    }
}

impl PhonoFeature {
    pub const ALL: [PhonoFeature; 19] = [
        PhonoFeature::MasteringLimiter,
        PhonoFeature::BassMono,
        PhonoFeature::VerticalLimit,
        PhonoFeature::TracingDistortion,
        PhonoFeature::Crosstalk,
        PhonoFeature::CartridgeDistortion,
        PhonoFeature::CartridgeResonance,
        PhonoFeature::TonearmResonance,
        PhonoFeature::TransformerResponse,
        PhonoFeature::TransformerCore,
        PhonoFeature::InputCapacitance,
        PhonoFeature::PreampNoise,
        PhonoFeature::PreampDistortion,
        PhonoFeature::RiaaTolerance,
        PhonoFeature::Warp,
        PhonoFeature::Rumble,
        PhonoFeature::WowFlutter,
        PhonoFeature::Crackle,
        PhonoFeature::GrooveNoise,
    ];

    pub const fn index(self) -> usize {
        self as usize
    }

    /// Alle Eigenschaften eingeschaltet (ein Bit je Eigenschaft).
    pub const ALL_MASK: u32 = (1 << Self::ALL.len()) - 1;

    /// Die Störungen (Plattenschlag, Rumpeln, Gleichlauf, Knistern, Rauschen).
    pub const DISTURBANCE_MASK: u32 = (1 << Self::Warp.index()) | (1 << Self::Rumble.index()) | (1 << Self::WowFlutter.index()) | (1 << Self::Crackle.index()) | (1 << Self::GrooveNoise.index());

    /// Beim ersten Einschalten: alles an, auch die Störungen (auf Wunsch des Nutzers; sie lassen sich einzeln ausschalten).
    pub const DEFAULT_MASK: u32 = Self::ALL_MASK;
}

/// Alle Einstellungen der Phonostrecke auf einmal.
#[derive(Debug, Clone, Copy)]
pub struct PhonoSettings<'a> {
    pub cartridge: &'a CartridgeSpec,
    /// Lastwiderstand in Ω und Lastkapazität in pF.
    pub load_ohm: f64,
    pub load_pf: f64,
    pub stylus: &'a StylusSpec,
    /// Bauart der Phonovorstufe.
    pub preamp: PhonoPreamp,
    /// MC-Übertrager; wirkt nur bei einem MC-Tonabnehmer.
    pub step_up: StepUp,
    /// Plattenposition: 0 = äußerste Rille, 1 = innerste.
    pub position: f64,
    /// Schwelle des Mastering-Limiters in dBFS und Grenzfrequenz des Bassmonos in Hz.
    pub limiter_db: f64,
    pub bass_mono_hz: f64,
    /// Pegel der Störungen (siehe [`PhonoLevel`]), in der Reihenfolge von `PhonoLevel::ALL`.
    pub levels: [f32; PhonoLevel::COUNT],
    pub tolerance: Tolerance,
    /// Bitmaske der eingeschalteten Eigenschaften (`PhonoFeature::index`).
    pub features: u32,
}

/// Standard der Limiter-Schwelle (dBFS) und der Bassmono-Grenzfrequenz (Hz).
pub const DEFAULT_LIMITER_DB: f64 = -3.0;
pub const DEFAULT_BASS_MONO_HZ: f64 = 150.0;

impl<'a> PhonoSettings<'a> {
    /// Last des Tonabnehmers wie voreingestellt, elliptische Nadel, äußerste Rille, keine Streuung, alles an.
    pub fn defaults(cartridge: &'a CartridgeSpec) -> Self {
        Self { cartridge, load_ohm: cartridge.load_ohm, load_pf: cartridge.load_pf, stylus: &styli()[1], preamp: PhonoPreamp::Ideal, step_up: StepUp::None, position: 0.0, limiter_db: DEFAULT_LIMITER_DB, bass_mono_hz: DEFAULT_BASS_MONO_HZ, levels: PhonoLevel::ALL.map(PhonoLevel::default_value), tolerance: Tolerance::NONE, features: PhonoFeature::DEFAULT_MASK }
    }
}

struct Channel {
    os: Oversampler,
    cut: [Biquad; 3],
    trace: Tracing,
    cartd: CartridgeDistortion,
    play: [Biquad; 3],
    pre: TubePreamp,
    /// Zustand des Rauschgenerators der Röhrenvorstufe.
    noise_state: u64,
    cart: Biquad,
    arm: Biquad,
    sut: Transformer,
    /// Verzögerter Direktweg für den Bypass.
    delay: Vec<f32>,
    pos: usize,
}

pub struct PhonoModel {
    fs: f64,
    /// Rechenrate der Filter (Abtastrate mal Oversampling).
    fs_os: f64,
    channels: [Channel; 2],
    cartridge: CartridgeSpec,
    load_ohm: f64,
    load_pf: f64,
    stylus: StylusSpec,
    preamp: PhonoPreamp,
    step_up: StepUp,
    /// Signal hinter dem Übertrager, bezogen auf die Vollaussteuerung am Eingang der Vorstufe.
    sut_level: f64,
    /// Amplitude des Vorstufenrauschens (gleichverteilt, in Vollaussteuerung) je Abtastwert.
    preamp_noise: f64,
    position: f64,
    limiter_db: f64,
    bass_mono_hz: f64,
    limiter: Limiter,
    cut_stereo: CutStereo,
    crosstalk: Crosstalk,
    wow: Wow,
    disturb: Disturbance,
    levels: [f32; PhonoLevel::COUNT],
    /// Gesamtverzögerung der Strecke (Oversampler plus Grundverzögerung des Gleichlaufs).
    latency: usize,
    /// Übersprechen je Zielkanal (Amplitudenfaktor bei 1 kHz und bei 10 kHz), für die Anzeige.
    leak: ([f64; 2], [f64; 2]),
    tolerance: Tolerance,
    features: u32,
    bypass: bool,
    /// 1 = umgangen, 0 = Strecke wirkt voll; läuft weich auf den Zielwert zu.
    mix: f64,
    mix_coef: f64,
    /// Lautheitsabgleich der Strecke (linear): Sollwert aus dem Frequenzgang, und der weich nachgeführte Istwert.
    makeup_target: f64,
    makeup: f64,
    /// Langsame Nachführung für Pegelunterschiede, die vom Programm abhängen (Bassmono, Übersprechen):
    /// geglättete Leistung von Eingang und Ausgang (je Frame) und der daraus folgende Zusatzgain.
    adapt_in: f64,
    adapt_out: f64,
    adapt: f64,
    adapt_coef: f64,
    adapt_slew: f64,
    /// Aus für Messungen des reinen Frequenz- und Pegelverhaltens (Tests).
    adapt_enabled: bool,
}

impl PhonoModel {
    /// Modell mit 8-fachem Oversampling; startet umgangen, mit dem ersten Tonabnehmer des Katalogs.
    ///
    /// Bei 8× (384 kHz bei 48 kHz Wiedergabe) bleibt der Fehler der bilinearen Transformation bei 20 kHz unter
    /// 0,1 dB (bei 4× etwa 0,3 dB). Die Phonostrecke ist schlank, der doppelte Aufwand fällt kaum ins Gewicht.
    pub fn new(sample_rate: f32) -> Self {
        Self::with_factor(sample_rate, 8)
    }

    /// `factor` ist 4 oder 8.
    pub fn with_factor(sample_rate: f32, factor: usize) -> Self {
        let fs = sample_rate.max(1.0) as f64;
        let fs_os = fs * factor as f64;
        let coef = 1.0 - (-1.0 / (FADE_S * fs)).exp();
        let spec = cartridges()[0].clone();
        let latency = LATENCY + Wow::new(fs).base();
        let channel = || Channel {
            os: Oversampler::with_factor(factor),
            cut: riaa::cutting(fs_os),
            trace: Tracing::new(),
            cartd: CartridgeDistortion::new(fs_os),
            play: riaa::playback(riaa::TAU, fs_os),
            pre: TubePreamp::new(fs_os),
            noise_state: 0x2545_F491_4F6C_DD1D,
            cart: Biquad::identity(),
            arm: Biquad::identity(),
            sut: Transformer::new(fs_os),
            delay: vec![0.0; latency],
            pos: 0,
        };
        let mut second = channel();
        second.noise_state = 0x9E37_79B9_7F4A_7C15;
        let mut m = Self {
            fs,
            fs_os,
            channels: [channel(), second],
            load_ohm: spec.load_ohm,
            load_pf: spec.load_pf,
            cartridge: spec,
            stylus: styli()[1].clone(),
            preamp: PhonoPreamp::Ideal,
            step_up: StepUp::None,
            sut_level: 1.0,
            preamp_noise: 0.0,
            position: 0.0,
            limiter_db: DEFAULT_LIMITER_DB,
            bass_mono_hz: DEFAULT_BASS_MONO_HZ,
            limiter: Limiter::new(fs_os),
            cut_stereo: CutStereo::new(fs_os),
            crosstalk: Crosstalk::new(fs_os),
            wow: Wow::new(fs),
            disturb: Disturbance::new(fs),
            levels: PhonoLevel::ALL.map(PhonoLevel::default_value),
            latency: LATENCY + Wow::new(fs).base(),
            leak: ([0.0; 2], [0.0; 2]),
            tolerance: Tolerance::NONE,
            features: PhonoFeature::DEFAULT_MASK,
            bypass: true,
            mix: 1.0,
            mix_coef: coef,
            makeup_target: 1.0,
            makeup: 1.0,
            adapt_in: 0.0,
            adapt_out: 0.0,
            adapt: 1.0,
            adapt_coef: 1.0 - (-1.0 / (ADAPT_POWER_S * fs as f64)).exp(),
            adapt_slew: 1.0 - (-1.0 / (ADAPT_GAIN_S * fs as f64)).exp(),
            adapt_enabled: true,
        };
        m.rebuild();
        m.makeup = m.makeup_target;
        m
    }

    pub fn sample_rate(&self) -> f64 {
        self.fs
    }

    /// Strecke umgehen (weich übergeblendet). Beim Einschalten starten die Filter leer.
    pub fn set_bypass(&mut self, bypass: bool) {
        if self.bypass && !bypass {
            self.reset();
        }
        self.bypass = bypass;
    }

    pub fn bypass(&self) -> bool {
        self.bypass
    }

    /// Verzögerung der Strecke in Abtastwerten der Grundrate. Der Bypass gleicht sie aus.
    pub fn latency_samples(&self) -> usize {
        self.latency
    }

    /// Filterzustände löschen (neuer Titel).
    pub fn reset(&mut self) {
        (self.adapt_in, self.adapt_out, self.adapt) = (0.0, 0.0, 1.0);
        for ch in &mut self.channels {
            ch.os.reset();
            ch.cut.iter_mut().chain(ch.play.iter_mut()).for_each(Biquad::reset);
            ch.cart.reset();
            ch.arm.reset();
            ch.sut.reset();
            ch.pre.reset();
            ch.trace.reset();
            ch.cartd.reset();
        }
        self.limiter.reset();
        self.cut_stereo.reset();
        self.crosstalk.reset();
        self.wow.reset();
        self.disturb.reset();
    }

    /// Alles auf einmal einstellen (ein Neuaufbau der Filter).
    pub fn configure(&mut self, settings: &PhonoSettings) {
        self.cartridge = settings.cartridge.clone();
        self.load_ohm = settings.load_ohm;
        self.load_pf = settings.load_pf;
        self.stylus = settings.stylus.clone();
        self.preamp = settings.preamp;
        self.step_up = settings.step_up;
        self.position = settings.position.clamp(0.0, 1.0);
        self.limiter_db = settings.limiter_db;
        self.bass_mono_hz = settings.bass_mono_hz;
        self.levels = settings.levels;
        self.tolerance = settings.tolerance;
        self.features = settings.features;
        self.rebuild();
    }

    pub fn stylus(&self) -> &StylusSpec {
        &self.stylus
    }

    pub fn feature(&self, f: PhonoFeature) -> bool {
        self.features & (1 << f.index()) != 0
    }

    pub fn cartridge(&self) -> &CartridgeSpec {
        &self.cartridge
    }

    /// Ob der MC-Übertrager im Signalweg liegt.
    pub fn transformer_active(&self) -> bool {
        self.step_up != StepUp::None && self.cartridge.kind == Kind::Mc
    }

    /// Filter neu berechnen, Zustände bleiben (Regler beim Abspielen).
    fn rebuild(&mut self) {
        let tol = Tolerance { seed: self.tolerance.seed ^ SEED_SALT, ..self.tolerance };
        let on = |f: PhonoFeature| self.features & (1 << f.index()) != 0;
        let speed = groove::groove_speed(self.position);
        let extra_pf = if on(PhonoFeature::InputCapacitance) { self.preamp.input_capacitance_pf() } else { 0.0 };
        // Gleichverteiltes weißes Rauschen: Effektivwert = Amplitude / √3, verteilt bis zur halben Rechenrate.
        self.preamp_noise = if self.preamp != PhonoPreamp::Ideal && on(PhonoFeature::PreampNoise) {
            self.preamp.noise_v() / preamp::FULL_SCALE_V * (3.0 * self.fs_os / 2.0 / 20_000.0).sqrt()
        } else {
            0.0
        };
        let level = |l: PhonoLevel| self.levels[l.index()];
        let sut_active = self.transformer_active();
        // 5 cm/s → Vollaussteuerung 20 cm/s
        let primary_v = 4.0 * self.cartridge.output_mv * 1e-3;
        self.sut_level = if sut_active { self.step_up.ratio() * primary_v / preamp::FULL_SCALE_V } else { 1.0 };
        // Ein Arm für beide Kanäle: die Streuung kommt aus der ersten Zufallsreihe (am Ende gezogen).
        let mut arm_f0 = 0.0;
        let (mut lo, mut hi) = ([0.0; 2], [0.0; 2]);
        let (mut rumble_amp, mut noise_amp) = ([0.0; 2], [0.0; 2]);
        for (i, ch) in self.channels.iter_mut().enumerate() {
            let mut j = Jitter::new(tol, i);
            // Reihenfolge der Zufallszahlen ist fest, egal welche Eigenschaften an sind.
            let riaa_parts = RiaaParts::nominal().jittered(&mut j);
            let cart_parts = CartridgeParts::new(&self.cartridge, self.load_pf + extra_pf, &mut j);
            let (radius_factor, h2_factor, h3_factor) = (j.factor(STYLUS_SIGMA), j.factor(DISTORTION_SIGMA), j.factor(DISTORTION_SIGMA));
            let leak_factor = j.factor(LEAK_SIGMA);
            let (rumble_factor, noise_factor) = (j.factor(RUMBLE_SIGMA), j.factor(NOISE_SIGMA));
            rumble_amp[i] = rumble_factor;
            noise_amp[i] = noise_factor;
            let (mass_factor, compliance_factor) = (j.factor(ARM_MASS_SIGMA), j.factor(COMPLIANCE_SIGMA));
            let pre_parts = PreampParts::jittered(&mut j);
            let pre_parts = if on(PhonoFeature::RiaaTolerance) { pre_parts } else { PreampParts::NOMINAL };
            ch.pre.set(self.preamp, pre_parts, on(PhonoFeature::PreampDistortion));
            if i == 0 {
                arm_f0 = arm::resonance_hz(level(PhonoLevel::ArmMassG) as f64 * mass_factor, level(PhonoLevel::Compliance) as f64 * compliance_factor);
            }
            let sut_parts = SutParts::jittered(&mut j);
            let sut_parts = if on(PhonoFeature::RiaaTolerance) { sut_parts } else { SutParts::NOMINAL };
            if sut_active {
                let cart_l = if on(PhonoFeature::CartridgeResonance) { cart_parts.l } else { 0.0 };
                let source = SutSource { cart_l, cart_r: cart_parts.r, load_c: cart_parts.c, full_scale_v: primary_v };
                ch.sut.set(self.step_up, sut_parts, source, on(PhonoFeature::TransformerResponse), on(PhonoFeature::TransformerCore));
            }
            let tonearm = if on(PhonoFeature::TonearmResonance) { arm::filter(arm_f0, ARM_Q, self.fs_os) } else { Biquad::identity() };
            ch.arm.set_coeffs(&tonearm);
            lo[i] = leak_from_db(self.cartridge.separation_db) * leak_factor;
            hi[i] = leak_from_db(self.cartridge.separation_hf_db) * leak_factor;
            let taus = if on(PhonoFeature::RiaaTolerance) { riaa_parts.taus() } else { riaa::TAU };
            for (s, new) in ch.play.iter_mut().zip(riaa::playback(taus, self.fs_os)) {
                s.set_coeffs(&new);
            }
            // Mit Übertrager rechnet dieser die Spule und die Kapazitäten selbst
            let cart = if on(PhonoFeature::CartridgeResonance) && !sut_active { cartridge_filter(&cart_parts, self.load_ohm, self.fs_os) } else { Biquad::identity() };
            ch.cart.set_coeffs(&cart);
            let radius = if on(PhonoFeature::TracingDistortion) { self.stylus.radius_um * 1e-6 * radius_factor } else { 0.0 };
            ch.trace.set(radius, speed, self.fs_os);
            if on(PhonoFeature::CartridgeDistortion) {
                ch.cartd.set(self.cartridge.h2_percent / 100.0 * h2_factor, self.cartridge.h3_percent / 100.0 * h3_factor, self.cartridge.h3_knee_cm_s);
            } else {
                ch.cartd.set(0.0, 0.0, 0.0);
            }
        }
        self.leak = (lo, hi);
        let db = |db: f32| 10f64.powf(db as f64 / 20.0);
        let rumble = if on(PhonoFeature::Rumble) { db(level(PhonoLevel::RumbleDb)) } else { 0.0 };
        let noise = if on(PhonoFeature::GrooveNoise) { db(level(PhonoLevel::NoiseDb)) } else { 0.0 };
        let clicks = if on(PhonoFeature::Crackle) { level(PhonoLevel::CracklePerSecond) as f64 } else { 0.0 };
        self.disturb.set([rumble * rumble_amp[0], rumble * rumble_amp[1]], [noise * noise_amp[0], noise * noise_amp[1]], clicks, tol.seed);
        self.disturb.set_warp(if on(PhonoFeature::Warp) { level(PhonoLevel::WarpMm) as f64 } else { 0.0 });
        self.wow.set(if on(PhonoFeature::WowFlutter) { level(PhonoLevel::WowPercent) as f64 } else { 0.0 }, tol.seed);
        if on(PhonoFeature::Crosstalk) {
            self.crosstalk.set(lo, hi);
        } else {
            self.crosstalk.set([0.0; 2], [0.0; 2]);
        }
        self.limiter.set(on(PhonoFeature::MasteringLimiter).then_some(self.limiter_db));
        self.cut_stereo.set(on(PhonoFeature::BassMono).then_some(self.bass_mono_hz), on(PhonoFeature::VerticalLimit));
        self.makeup_target = self.loudness_makeup();
    }

    /// Kanaltrennung des Zielkanals `channel` bei `f` in dB (Verhältnis des Direktanteils zum Übersprechen);
    /// unendlich, wenn das Übersprechen ausgeschaltet ist.
    pub fn separation_db(&self, channel: usize, f: f64) -> f64 {
        if !self.feature(PhonoFeature::Crosstalk) {
            return f64::INFINITY;
        }
        let c = channel.min(1);
        separation_db(self.leak.0[c], self.leak.1[c], f)
    }

    /// Frequenzgang der ganzen Strecke (Schneiden, Tonabnehmer, Tonarm, Entzerrung) für `channel` bei `f` in dB.
    pub fn response_db(&self, channel: usize, f: f64) -> f64 {
        let ch = &self.channels[channel.min(1)];
        let eq = if self.preamp == PhonoPreamp::Ideal { ch.play.iter().map(|s| s.magnitude(f, self.fs_os)).product() } else { ch.pre.magnitude(f) };
        let m: f64 = ch.cut.iter().map(|s| s.magnitude(f, self.fs_os)).product::<f64>() * eq * ch.cart.magnitude(f, self.fs_os) * ch.arm.magnitude(f, self.fs_os);
        let sut = if self.transformer_active() { ch.sut.magnitude(f) } else { 1.0 };
        20.0 * (m * sut).log10()
    }

    /// Lautheitsabgleich: Verstärkung (linear), die den Effektivwert von Musik (gleiche Energie je Oktave, 60 Hz bis
    /// 10 kHz) durch die Strecke wieder auf den Wert des Originals bringt. Wie beim Röhrenmodell gilt der Abgleich für
    /// den Bypass: Strecke an und aus sind bei gleicher Lautstärke vergleichbar. Verzerrung und Störgeräusche bleiben
    /// unberücksichtigt (bei −20 dBFS vernachlässigbar).
    fn loudness_makeup(&self) -> f64 {
        const POINTS: usize = 80;
        let mut power = 0.0;
        for ch in 0..2 {
            for i in 0..POINTS {
                let f = 60.0 * (10_000.0f64 / 60.0).powf(i as f64 / (POINTS - 1) as f64);
                power += 10f64.powf(self.response_db(ch, f) / 10.0);
            }
        }
        let rms = (power / (2 * POINTS) as f64).sqrt();
        if rms > 1e-6 { 1.0 / rms } else { 1.0 }
    }

    /// Sollwert des Lautheitsabgleichs (linear), für Tests und Anzeige.
    pub fn makeup_gain(&self) -> f64 {
        self.makeup_target
    }

    /// Verarbeitet Stereo-Daten (L, R, L, R, …) an Ort und Stelle.
    pub fn process_interleaved(&mut self, samples: &mut [f32]) {
        let target = if self.bypass { 1.0 } else { 0.0 };
        let factor = self.channels[0].os.factor();
        let latency = self.latency;
        let (sut_active, sut_level) = (self.transformer_active(), self.sut_level);
        for frame in samples.chunks_exact_mut(2) {
            self.mix += (target - self.mix) * self.mix_coef;
            self.makeup += (self.makeup_target - self.makeup) * self.mix_coef;
            if (self.mix - target).abs() < 1e-9 {
                self.mix = target;
            }
            let m = self.mix;
            let wet_needed = !(self.bypass && m == 1.0);
            let mut dry = [0.0f32; 2];
            for (ch, (x, d)) in self.channels.iter_mut().zip(frame.iter().zip(dry.iter_mut())) {
                *d = ch.delay[ch.pos];
                ch.delay[ch.pos] = *x;
                ch.pos = (ch.pos + 1) % latency;
            }
            if !wet_needed {
                frame.copy_from_slice(&dry);
                continue;
            }
            let (wl, wr) = self.wow.process(frame[0] as f64, frame[1] as f64);
            let up_l = self.channels[0].os.upsample(wl);
            let up_r = self.channels[1].os.upsample(wr);
            let dist = self.disturb.next_frame();
            let (mut buf_l, mut buf_r) = ([0.0; MAX_FACTOR], [0.0; MAX_FACTOR]);
            for i in 0..factor {
                let (mut l, mut r) = self.limiter.process(up_l[i], up_r[i]);
                for ch_i in 0..2 {
                    let y = if ch_i == 0 { &mut l } else { &mut r };
                    for s in self.channels[ch_i].cut.iter_mut() {
                        *y = s.process(*y);
                    }
                }
                (l, r) = self.cut_stereo.process(l, r);
                l = self.channels[0].trace.process(l);
                r = self.channels[1].trace.process(r);
                (l, r) = self.crosstalk.process(l, r);
                for (ch_i, (ch, y)) in self.channels.iter_mut().zip([&mut l, &mut r]).enumerate() {
                    *y = ch.cartd.process(*y);
                    *y = ch.cart.process(*y);
                    // Störungen entstehen in der Rille und vor der Entzerrung: Rumpeln stetig, Impulse einmal je Bild
                    *y += dist.rumble[ch_i] + dist.warp[ch_i];
                    if i == 0 {
                        *y += dist.impulse[ch_i] * factor as f64;
                    }
                    // Der Arm wirkt auf alles, was die Nadel abtastet (Musik und Störungen)
                    *y = ch.arm.process(*y);
                    if sut_active {
                        *y = ch.sut.process(*y);
                    }
                    if self.preamp == PhonoPreamp::Ideal {
                        for s in ch.play.iter_mut() {
                            *y = s.process(*y);
                        }
                    } else {
                        // Die Vorstufe sieht die hochtransformierte Spannung: Rauschen und Aussteuerung hängen davon ab
                        *y *= sut_level;
                        if self.preamp_noise > 0.0 {
                            ch.noise_state ^= ch.noise_state << 13;
                            ch.noise_state ^= ch.noise_state >> 7;
                            ch.noise_state ^= ch.noise_state << 17;
                            // Beide Kanäle haben eigene Folgen (verschiedene Startwerte)
                            *y += ((ch.noise_state >> 11) as f64 / (1u64 << 52) as f64 - 1.0) * self.preamp_noise;
                        }
                        *y = ch.pre.process(*y) / sut_level;
                    }
                }
                buf_l[i] = l;
                buf_r[i] = r;
            }
            let wet = [self.channels[0].os.downsample(buf_l), self.channels[1].os.downsample(buf_r)];
            if self.mix < 1e-3 {
                // Programmabhängiger Rest des Lautheitsabgleichs: Ausgangsleistung gegen Eingangsleistung.
                let (pin, pout) = (0.5 * (dry[0] as f64).powi(2) + 0.5 * (dry[1] as f64).powi(2), 0.5 * (wet[0] * self.makeup).powi(2) + 0.5 * (wet[1] * self.makeup).powi(2));
                self.adapt_in += (pin - self.adapt_in) * self.adapt_coef;
                self.adapt_out += (pout - self.adapt_out) * self.adapt_coef;
                if self.adapt_enabled && self.adapt_in > ADAPT_MIN_POWER && self.adapt_out > 1e-12 {
                    let target = (self.adapt_in / self.adapt_out).sqrt().clamp(1.0 / ADAPT_LIMIT, ADAPT_LIMIT);
                    self.adapt += (target - self.adapt) * self.adapt_slew;
                }
            }
            let gain = self.makeup * self.adapt;
            for ((x, w), d) in frame.iter_mut().zip(wet).zip(dry) {
                *x = (m * d as f64 + (1.0 - m) * w * gain) as f32;
            }
        }
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    const FS: f32 = 48_000.0;

    /// Modell ohne die langsame Pegelnachführung, damit Messungen mit kurzen Tönen das reine Verhalten zeigen.
    fn test_model() -> PhonoModel {
        let mut m = PhonoModel::new(FS);
        m.adapt_enabled = false;
        m
    }

    fn tone(freq: f64, n: usize, amp: f32) -> Vec<f32> {
        (0..n).flat_map(|i| {
            let x = amp * (2.0 * std::f64::consts::PI * freq * i as f64 / FS as f64).sin() as f32;
            [x, x]
        }).collect()
    }

    /// Pegel (Effektivwert) des linken Kanals in der zweiten Hälfte, in dB.
    fn level_db(x: &[f32]) -> f64 {
        let half = x.len() / 4 * 2;
        let body: Vec<f64> = x[half..].iter().step_by(2).map(|&v| v as f64).collect();
        10.0 * (body.iter().map(|v| v * v).sum::<f64>() / body.len() as f64).log10()
    }

    /// Pegelunterschied durch die Strecke bei `freq` (Eingang 0,1).
    fn run(model: &mut PhonoModel, freq: f64) -> f64 {
        model.reset();
        let input = tone(freq, 24_000, 0.1);
        let mut out = input.clone();
        model.process_interleaved(&mut out);
        level_db(&out) - level_db(&input)
    }

    /// Anteil der Oberwelle `n` an der Grundwelle (linker Kanal, zweite Hälfte, ganze Perioden: `freq` so wählen,
    /// dass 12 000 Abtastwerte ganze Perioden enthalten, also ein Vielfaches von 4 Hz).
    fn harmonic(model: &mut PhonoModel, freq: f64, amp: f32, n: usize) -> f64 {
        model.reset();
        let input = tone(freq, 24_000, amp);
        let mut out = input.clone();
        model.process_interleaved(&mut out);
        let body: Vec<f64> = out[24_000..].iter().step_by(2).map(|&v| v as f64).collect();
        let coeff = |k: usize| {
            let (mut s, mut c) = (0.0, 0.0);
            for (i, &y) in body.iter().enumerate() {
                let th = 2.0 * std::f64::consts::PI * k as f64 * freq * i as f64 / FS as f64;
                s += y * th.sin();
                c += y * th.cos();
            }
            (s * s + c * c).sqrt() * 2.0 / body.len() as f64
        };
        coeff(n) / coeff(1)
    }

    fn first(kind: Kind) -> CartridgeSpec {
        cartridges().iter().find(|c| c.kind == kind).expect("Typ im Katalog").clone()
    }

    /// Eingeschaltetes Modell, Überblendung durchlaufen.
    fn on_with(f: impl FnOnce(&mut PhonoSettings)) -> PhonoModel {
        let spec = first(Kind::Mm);
        on_with_spec(&spec, f)
    }

    fn on_with_spec(spec: &CartridgeSpec, f: impl FnOnce(&mut PhonoSettings)) -> PhonoModel {
        let mut m = test_model();
        let mut settings = PhonoSettings::defaults(spec);
        f(&mut settings);
        m.configure(&settings);
        m.set_bypass(false);
        let mut warm = tone(1000.0, 4800, 0.1);
        m.process_interleaved(&mut warm);
        m
    }

    /// Nur die Frequenzgang-Bausteine: Verzerrungen aus (für Messungen des linearen Verhaltens).
    const LINEAR: u32 = (1 << PhonoFeature::CartridgeResonance.index()) | (1 << PhonoFeature::RiaaTolerance.index());

    #[test]
    fn tonearm_resonance_lifts_at_its_frequency_and_cuts_below() {
        let spec = first(Kind::Mc);
        let only = 1 << PhonoFeature::TonearmResonance.index();
        let with = on_with_spec(&spec, |s| s.features = only);
        // 18 g und 15 µm/mN: etwa 9,7 Hz
        assert!(with.response_db(0, 9.7) > 6.0, "{}", with.response_db(0, 9.7));
        assert!(with.response_db(0, 2.0) < -20.0 && with.response_db(0, 1000.0).abs() < 0.01);
        let without = on_with_spec(&spec, |s| s.features = 0);
        assert!(without.response_db(0, 9.7).abs() < 0.01);
    }

    #[test]
    fn warp_makes_a_very_low_mostly_vertical_signal_and_the_switch_removes_it() {
        let spec = first(Kind::Mc);
        let run = |features: u32, mm: f32| {
            let mut m = on_with_spec(&spec, |s| {
                s.features = features;
                s.levels[PhonoLevel::WarpMm.index()] = mm;
            });
            let mut x = vec![0.0f32; 48_000 * 8];
            m.process_interleaved(&mut x);
            let rms = |f: &dyn Fn(&[f32]) -> f32| (x.chunks_exact(2).skip(48_000).map(|c| (f(c) as f64).powi(2)).sum::<f64>() / (x.len() / 2 - 48_000) as f64).sqrt();
            (rms(&|c| (c[0] - c[1]) * 0.5), rms(&|c| (c[0] + c[1]) * 0.5))
        };
        let warp = 1 << PhonoFeature::Warp.index();
        let (vertical, lateral) = run(warp, 0.5);
        assert!(vertical > 1e-4 && vertical > 3.0 * lateral, "senkrecht {vertical}, waagerecht {lateral}");
        assert!(run(warp, 1.5).0 > 2.5 * vertical, "höherer Schlag, mehr Signal");
        assert!(run(0, 1.5).0 < 1e-9);
        // Der Arm dämpft die ganz tiefen Anteile
        assert!(run(warp | (1 << PhonoFeature::TonearmResonance.index()), 0.5).0 < vertical);
    }

    #[test]
    fn bypass_is_the_input_delayed_by_the_latency_bit_for_bit() {
        let input = tone(440.0, 4800, 0.3);
        let mut m = test_model();
        let mut out = input.clone();
        m.process_interleaved(&mut out);
        let d = m.latency_samples() * 2;
        assert!(out[..d].iter().all(|&v| v == 0.0));
        assert_eq!(&out[d..], &input[..input.len() - d]);
    }

    #[test]
    fn starts_bypassed() {
        assert!(PhonoModel::new(44_100.0).bypass());
    }

    /// Gemessen am Ausgang des echten Modells (Sinus durch die ganze Strecke): bei Nennwerten gleicht der
    /// Pegel dem Frequenzgang des Tonabnehmers, Vor- und Entzerrung heben sich auf.
    #[test]
    fn measured_response_matches_the_cartridge_curve_at_nominal_values() {
        let spec = first(Kind::Mm);
        let mut m = on_with(|s| s.features = LINEAR);
        let parts = CartridgeParts { l: spec.inductance_h, r: spec.resistance_ohm, c: spec.load_pf * 1e-12 };
        for f in [100.0, 1000.0, 5000.0, 10_000.0, 15_000.0] {
            let measured = run(&mut m, f);
            let expected = crate::cartridge::analog_db(&parts, spec.load_ohm, f);
            assert!((measured - expected).abs() < 0.15, "{f} Hz: gemessen {measured}, erwartet {expected}");
        }
    }

    #[test]
    fn mc_is_flat_through_the_whole_chain() {
        let spec = first(Kind::Mc);
        let mut m = on_with_spec(&spec, |s| s.features = LINEAR);
        for f in [50.0, 1000.0, 10_000.0, 18_000.0] {
            let db = run(&mut m, f);
            assert!(db.abs() < 0.15, "{f} Hz: {db} dB");
        }
    }

    #[test]
    fn switching_off_the_resonance_flattens_the_mm_treble() {
        let spec = cartridges()[1].clone();
        let mut m = on_with_spec(&spec, |s| { s.load_pf = 500.0; s.features = LINEAR });
        let with = run(&mut m, 7000.0);
        let mut s = PhonoSettings::defaults(&spec);
        (s.load_pf, s.features) = (500.0, LINEAR & !(1 << PhonoFeature::CartridgeResonance.index()));
        m.configure(&s);
        let without = run(&mut m, 7000.0);
        assert!(with > 1.5 && without.abs() < 0.15, "mit {with}, ohne {without}");
    }

    #[test]
    fn analytic_response_agrees_with_the_measured_one_and_shows_channel_differences() {
        let mut m = on_with(|s| { s.tolerance = Tolerance::new(1.0, 1); s.features = LINEAR });
        for f in [200.0, 4000.0, 12_000.0] {
            let measured = run(&mut m, f);
            let analytic = m.response_db(0, f);
            assert!((measured - analytic).abs() < 0.15, "{f}: {measured} / {analytic}");
        }
        let diff = |m: &PhonoModel| (0..60).map(|i| (m.response_db(0, 20.0 * 1000f64.powf(i as f64 / 59.0)) - m.response_db(1, 20.0 * 1000f64.powf(i as f64 / 59.0))).abs()).fold(0.0, f64::max);
        assert!(diff(&m) > 0.02 && diff(&m) < 2.0, "{}", diff(&m));
        assert!(diff(&on_with(|s| s.features = LINEAR)) < 1e-9);
    }

    #[test]
    fn riaa_tolerance_alone_changes_the_curve_and_the_switch_removes_it() {
        let spec = first(Kind::Mc); // MC: Tonabnehmer flach, nur RIAA zählt
        let mut m = test_model();
        let mut s = PhonoSettings::defaults(&spec);
        s.tolerance = Tolerance::new(1.0, 9);
        s.features &= !(1 << PhonoFeature::TonearmResonance.index()); // hebt den Tiefbass
        m.configure(&s);
        let worst = |m: &PhonoModel| (0..80).map(|i| m.response_db(0, 20.0 * 1000f64.powf(i as f64 / 79.0)).abs()).fold(0.0, f64::max);
        let a = worst(&m);
        s.features &= !(1 << PhonoFeature::RiaaTolerance.index());
        m.configure(&s);
        let b = worst(&m);
        assert!(a > 0.02 && b < 1e-6, "mit Streuung {a}, ohne {b}");
    }

    #[test]
    fn changing_the_load_while_playing_leaves_no_click() {
        let spec = first(Kind::Mm);
        let mut m = on_with(|_| {});
        let input = tone(1000.0, 9600, 0.2);
        let mut out = input.clone();
        for (i, block) in out.chunks_mut(480).enumerate() {
            let mut s = PhonoSettings::defaults(&spec);
            s.features &= !PhonoFeature::DISTURBANCE_MASK;
            s.load_pf = if i % 2 == 0 { 100.0 } else { 600.0 };
            m.configure(&s);
            m.process_interleaved(block);
        }
        let jump = out.chunks_exact(2).map(|f| f[0]).collect::<Vec<_>>().windows(2).map(|w| (w[1] - w[0]).abs()).fold(0.0f32, f32::max);
        // 1 kHz mit Amplitude 0,2 steigt höchstens um 0,2·2π/48 ≈ 0,026 je Abtastwert
        assert!(jump < 0.05, "Sprung {jump}");
    }

    #[test]
    fn switching_on_and_off_is_click_free() {
        let input = tone(1000.0, 9600, 0.2);
        let mut m = test_model();
        // Ohne Störungen: ein Knistern wäre selbst ein Sprung
        let spec = first(Kind::Mm);
        let mut s = PhonoSettings::defaults(&spec);
        s.features &= !PhonoFeature::DISTURBANCE_MASK;
        m.configure(&s);
        let mut out = input.clone();
        for (i, block) in out.chunks_mut(960).enumerate() {
            m.set_bypass(i % 2 == 0);
            m.process_interleaved(block);
        }
        let jump = out.chunks_exact(2).map(|f| f[0]).collect::<Vec<_>>().windows(2).map(|w| (w[1] - w[0]).abs()).fold(0.0f32, f32::max);
        assert!(jump < 0.06, "Sprung {jump}");
    }

    // --- P2: Verzerrung durch die ganze Strecke ---

    /// Abtastverzerrung durch die ganze Strecke (nur Nadel, MC flach, keine Klirr- und Resonanzanteile): wächst mit
    /// Frequenz und Pegel und zur Plattenmitte, und ist überwiegend zweite Oberwelle.
    #[test]
    fn tracing_distortion_through_the_chain_rises_with_frequency_level_and_position() {
        let mc = first(Kind::Mc);
        let only_tracing = 1 << PhonoFeature::TracingDistortion.index();
        let at = |pos: f64| on_with_spec(&mc, |s| { s.position = pos; s.features = only_tracing; });
        let (mut outer, mut inner) = (at(0.0), at(1.0));
        let h2 = |m: &mut PhonoModel, f, a| harmonic(m, f, a, 2);
        // 4 kHz, 8 kHz (beide Vielfache von 4 Hz)
        let (a, b) = (h2(&mut outer, 2000.0, 0.1), h2(&mut outer, 4000.0, 0.1));
        assert!(b > 1.5 * a, "Frequenz: {a} → {b}");
        let c = h2(&mut outer, 2000.0, 0.2);
        assert!(c > 1.6 * a, "Pegel: {a} → {c}");
        let d = h2(&mut inner, 2000.0, 0.1);
        assert!(d > 3.0 * a, "Plattenposition: außen {a}, innen {d}");
        assert!(harmonic(&mut outer, 2000.0, 0.1, 2) > 8.0 * harmonic(&mut outer, 2000.0, 0.1, 3), "H2 überwiegt");
    }

    /// Eine elliptische Nadel verzerrt weniger als eine sphärische (Radius 8 gegen 18 µm).
    #[test]
    fn a_sharper_stylus_distorts_less() {
        let mc = first(Kind::Mc);
        let only_tracing = 1 << PhonoFeature::TracingDistortion.index();
        let with = |i: usize| {
            let mut m = on_with_spec(&mc, |s| { s.stylus = &styli()[i]; s.features = only_tracing; });
            harmonic(&mut m, 3000.0, 0.15, 2)
        };
        let (sph, ell, line) = (with(0), with(1), with(2));
        assert!(sph > 1.8 * ell && ell > 1.6 * line, "{sph} / {ell} / {line}");
    }

    /// Hi-Fi World: etwa 1 % Klirr bei normalem Pegel, zweite Oberwelle vorn. Bei 1 kHz, −12 dBFS, äußerer
    /// Rille, elliptischer Nadel und dem Standard-MM liegt die Summe in dieser Größe.
    #[test]
    fn typical_setup_gives_about_one_percent_second_harmonic_at_the_reference_level() {
        let mut m = on_with(|s| s.features &= !(1 << PhonoFeature::CartridgeResonance.index()));
        let amp = 10f32.powf(-12.0 / 20.0);
        let (h2, h3) = (harmonic(&mut m, 1000.0, amp, 2), harmonic(&mut m, 1000.0, amp, 3));
        assert!(h2 > 0.004 && h2 < 0.016, "H2 {h2}");
        assert!(h2 > 5.0 * h3, "H2 {h2} gegen H3 {h3}");
    }

    /// Stereophile: Beim Tonabnehmer mit ungeradem Klirr treten dritte Oberwellen ab etwa 10 cm/s auf, der
    /// Anteil der zweiten bleibt klein.
    #[test]
    fn the_odd_cartridge_makes_third_harmonics_only_when_driven_hard() {
        let spec = cartridges().iter().find(|c| c.h3_percent > 0.0).expect("Typ mit ungeradem Klirr").clone();
        let mut m = on_with_spec(&spec, |s| s.features = (1 << PhonoFeature::CartridgeDistortion.index()) | (1 << PhonoFeature::RiaaTolerance.index()));
        let quiet = harmonic(&mut m, 1000.0, 0.25, 3); // 5 cm/s
        let loud = harmonic(&mut m, 1000.0, 1.0, 3); // 20 cm/s
        let loud2 = harmonic(&mut m, 1000.0, 1.0, 2);
        assert!(loud > 20.0 * quiet, "leise {quiet}, laut {loud}");
        assert!(loud > 0.008 && loud < 0.03, "{loud}");
        assert!(loud2 < loud / 3.0, "H2 {loud2} gegen H3 {loud}");
    }

    #[test]
    fn distortion_switches_remove_their_part() {
        let mc = first(Kind::Mc);
        let amp = 0.2;
        let mut all = on_with_spec(&mc, |_| {});
        let mut none = on_with_spec(&mc, |s| s.features = LINEAR);
        let with = harmonic(&mut all, 2000.0, amp, 2);
        let without = harmonic(&mut none, 2000.0, amp, 2);
        assert!(with > 1e-3 && without < 1e-5, "mit {with}, ohne {without}");
        let mut no_cart = on_with_spec(&mc, |s| s.features &= !(1 << PhonoFeature::CartridgeDistortion.index()));
        let mut no_trace = on_with_spec(&mc, |s| s.features &= !(1 << PhonoFeature::TracingDistortion.index()));
        let (a, b) = (harmonic(&mut no_cart, 2000.0, amp, 2), harmonic(&mut no_trace, 2000.0, amp, 2));
        assert!(a < with && b < with && a > 1e-5 && b > 1e-5, "alles {with}, ohne Klirr {a}, ohne Nadel {b}");
    }

    #[test]
    fn tolerance_gives_the_two_channels_slightly_different_distortion() {
        let mut m = on_with(|s| s.tolerance = Tolerance::new(1.0, 3));
        m.reset();
        let input = tone(2000.0, 24_000, 0.2);
        let mut out = input.clone();
        m.process_interleaved(&mut out);
        let diff = out[24_000..].chunks_exact(2).map(|f| (f[0] - f[1]).abs()).fold(0.0f32, f32::max);
        assert!(diff > 1e-4, "Kanäle unterscheiden sich nicht ({diff})");
    }

    // --- P3: Schneidseite und Kanaltrennung durch die ganze Strecke ---

    /// Sinus mit getrennten Amplituden für links und rechts (`anti`: rechts gegenphasig).
    fn stereo_tone(freq: f64, n: usize, left: f32, right: f32) -> Vec<f32> {
        (0..n).flat_map(|i| {
            let x = (2.0 * std::f64::consts::PI * freq * i as f64 / FS as f64).sin() as f32;
            [left * x, right * x]
        }).collect()
    }

    /// Effektivwerte (links, rechts) über die zweite Hälfte.
    fn stereo_rms(out: &[f32]) -> (f64, f64) {
        let half = out.len() / 4 * 2;
        let n = (out.len() - half) / 2;
        let (mut l, mut r) = (0.0, 0.0);
        for f in out[half..].chunks_exact(2) {
            l += (f[0] as f64).powi(2);
            r += (f[1] as f64).powi(2);
        }
        ((l / n as f64).sqrt(), (r / n as f64).sqrt())
    }

    fn run_stereo(m: &mut PhonoModel, input: &[f32]) -> Vec<f32> {
        m.reset();
        let mut out = input.to_vec();
        m.process_interleaved(&mut out);
        out
    }

    fn only(features: &[PhonoFeature]) -> u32 {
        features.iter().fold(0, |a, f| a | (1 << f.index()))
    }

    /// Kanaltrennung: Nur links gespielt, rechts kommt höchstens die Kanaltrennung der Spezifikation an
    /// (Quelle: phys.org, Schallplatte höchstens etwa 30 dB), zu hohen Tönen hin mehr.
    #[test]
    fn channel_separation_matches_the_cartridge_specification() {
        for spec in cartridges() {
            let mut m = on_with_spec(spec, |s| s.features = only(&[PhonoFeature::Crosstalk, PhonoFeature::RiaaTolerance]));
            for (f, expected, tol) in [(1000.0, spec.separation_db, 1.5), (8000.0, spec.separation_hf_db, 3.0)] {
                let out = run_stereo(&mut m, &stereo_tone(f, 24_000, 0.2, 0.0));
                let (l, r) = stereo_rms(&out);
                let measured = 20.0 * (l / r).log10();
                assert!((measured - expected).abs() < tol, "{} bei {f} Hz: gemessen {measured} dB, Spezifikation {expected} dB", spec.name);
                let analytic = m.separation_db(0, f).min(m.separation_db(1, f));
                assert!(analytic.is_finite());
            }
        }
        // Ausgeschaltet: rechts bleibt still
        let spec = cartridges()[0].clone();
        let mut m = on_with_spec(&spec, |s| s.features = only(&[PhonoFeature::RiaaTolerance]));
        let out = run_stereo(&mut m, &stereo_tone(1000.0, 24_000, 0.2, 0.0));
        assert!(stereo_rms(&out).1 < 1e-6);
        assert!(m.separation_db(0, 1000.0).is_infinite());
    }

    #[test]
    fn analytic_separation_agrees_with_the_measurement_for_both_channels() {
        let spec = cartridges()[0].clone();
        let mut m = on_with_spec(&spec, |s| { s.tolerance = Tolerance::new(1.0, 4); s.features = only(&[PhonoFeature::Crosstalk, PhonoFeature::RiaaTolerance]) });
        for f in [500.0, 2000.0, 8000.0] {
            let left_in = run_stereo(&mut m, &stereo_tone(f, 24_000, 0.2, 0.0));
            let (l, r) = stereo_rms(&left_in);
            // links gespielt: Zielkanal rechts
            assert!((20.0 * (l / r).log10() - m.separation_db(1, f)).abs() < 1.5, "{f}: gemessen {}, berechnet {}", 20.0 * (l / r).log10(), m.separation_db(1, f));
            let right_in = run_stereo(&mut m, &stereo_tone(f, 24_000, 0.0, 0.2));
            let (l, r) = stereo_rms(&right_in);
            assert!((20.0 * (r / l).log10() - m.separation_db(0, f)).abs() < 1.5, "{f}: rechts {}, berechnet {}", 20.0 * (r / l).log10(), m.separation_db(0, f));
        }
    }

    /// Monosignale bleiben von der Schneidseite unberührt: Pegel und Gleichheit beider Kanäle (Bassmono,
    /// Vertikalbegrenzung, Übersprechen).
    #[test]
    fn mono_content_passes_the_stereo_stages_without_a_level_change() {
        let spec = cartridges()[2].clone();
        let mut m = on_with_spec(&spec, |s| s.features = only(&[PhonoFeature::BassMono, PhonoFeature::VerticalLimit, PhonoFeature::Crosstalk, PhonoFeature::RiaaTolerance]));
        for f in [60.0, 100.0, 1000.0] {
            let out = run_stereo(&mut m, &stereo_tone(f, 24_000, 0.3, 0.3));
            let (l, r) = stereo_rms(&out);
            let (reference, _) = stereo_rms(&stereo_tone(f, 24_000, 0.3, 0.3));
            assert!((20.0 * (l / reference).log10()).abs() < 0.3, "{f} Hz: {} dB", 20.0 * (l / reference).log10());
            assert!((l - r).abs() / l < 1e-6, "Kanäle gleich: {l} / {r}");
        }
    }

    #[test]
    fn bass_mono_through_the_chain_removes_the_low_difference_only() {
        let spec = cartridges()[2].clone();
        let mut m = on_with_spec(&spec, |s| s.features = only(&[PhonoFeature::BassMono, PhonoFeature::RiaaTolerance]));
        let diff_rms = |out: &[f32]| {
            let d: Vec<f32> = out.chunks_exact(2).flat_map(|f| [f[0] - f[1], 0.0]).collect();
            stereo_rms(&d).0
        };
        let reference = diff_rms(&stereo_tone(2000.0, 24_000, 0.2, -0.2));
        let low = diff_rms(&run_stereo(&mut m, &stereo_tone(48.0, 24_000, 0.2, -0.2)));
        let low_ref = diff_rms(&stereo_tone(48.0, 24_000, 0.2, -0.2));
        let high = diff_rms(&run_stereo(&mut m, &stereo_tone(2000.0, 24_000, 0.2, -0.2)));
        assert!(20.0 * (low / low_ref).log10() < -25.0, "tief: {} dB", 20.0 * (low / low_ref).log10());
        assert!((20.0 * (high / reference).log10()).abs() < 0.5, "hoch: {} dB", 20.0 * (high / reference).log10());
    }

    #[test]
    fn the_mastering_limiter_holds_peaks_at_its_threshold_and_ignores_quiet_music() {
        let spec = cartridges()[2].clone();
        let mut m = on_with_spec(&spec, |s| { s.limiter_db = -6.0; s.features = only(&[PhonoFeature::MasteringLimiter, PhonoFeature::RiaaTolerance]); });
        let loud = run_stereo(&mut m, &stereo_tone(1000.0, 24_000, 1.0, 1.0));
        let peak = loud[loud.len() / 2..].iter().fold(0.0f32, |a, &b| a.max(b.abs()));
        let ceiling = 10f32.powf(-6.0 / 20.0);
        assert!(peak > ceiling * 0.9 && peak < ceiling * 1.08, "Spitze {peak}, Schwelle {ceiling}");
        let quiet_in = stereo_tone(1000.0, 24_000, 0.2, 0.2);
        let quiet = run_stereo(&mut m, &quiet_in);
        let (a, b) = (stereo_rms(&quiet).0, stereo_rms(&quiet_in).0);
        assert!((20.0 * (a / b).log10()).abs() < 0.2, "{} dB", 20.0 * (a / b).log10());
    }

    #[test]
    fn the_vertical_limit_bends_loud_antiphase_bass_through_the_chain() {
        let spec = cartridges()[2].clone();
        let mut m = on_with_spec(&spec, |s| s.features = only(&[PhonoFeature::VerticalLimit, PhonoFeature::RiaaTolerance]));
        let diff_rms = |out: &[f32]| {
            let d: Vec<f32> = out.chunks_exact(2).flat_map(|f| [f[0] - f[1], 0.0]).collect();
            stereo_rms(&d).0
        };
        let loud_in = stereo_tone(60.0, 48_000, 0.7, -0.7);
        let loud = diff_rms(&run_stereo(&mut m, &loud_in)) / diff_rms(&loud_in);
        let quiet_in = stereo_tone(60.0, 48_000, 0.004, -0.004);
        let quiet = diff_rms(&run_stereo(&mut m, &quiet_in)) / diff_rms(&quiet_in);
        assert!(loud < 0.8 && quiet > 0.97, "laut {loud}, leise {quiet}");
    }

    // --- P4: Störungen durch die ganze Strecke ---

    fn with_feature(f: PhonoFeature, tune: impl FnOnce(&mut PhonoSettings)) -> PhonoModel {
        let spec = cartridges()[2].clone();
        on_with_spec(&spec, |s| {
            s.features = (1 << f.index()) | (1 << PhonoFeature::RiaaTolerance.index());
            tune(s);
        })
    }

    fn silence(n: usize) -> Vec<f32> {
        vec![0.0; n * 2]
    }

    /// Effektivwert in dB und größte Spitze der Ausgabe eines stillen Eingangs (zweite Hälfte).
    fn silent_output(m: &mut PhonoModel, seconds: f64) -> (f64, f64, Vec<f32>) {
        m.reset();
        let mut out = silence((FS as f64 * seconds) as usize);
        m.process_interleaved(&mut out);
        let half = &out[out.len() / 2..];
        let rms = (half.iter().map(|&x| (x as f64).powi(2)).sum::<f64>() / half.len() as f64).sqrt();
        let peak = half.iter().fold(0.0f64, |a, &b| a.max((b as f64).abs()));
        (20.0 * rms.max(1e-12).log10(), peak, out)
    }

    #[test]
    fn disturbances_are_on_by_default_can_be_switched_off_and_silence_stays_silent_without_them() {
        assert_eq!(PhonoFeature::DEFAULT_MASK & PhonoFeature::DISTURBANCE_MASK, PhonoFeature::DISTURBANCE_MASK);
        let spec = cartridges()[0].clone();
        // Standard: Störungen an, also nicht still
        let mut m = on_with_spec(&spec, |_| {});
        let (db, _, _) = silent_output(&mut m, 3.0);
        assert!(db > -80.0, "mit Störungen nicht still: {db} dB");
        // Ohne die Störungen bleibt Stille still
        let mut m = on_with_spec(&spec, |s| s.features &= !PhonoFeature::DISTURBANCE_MASK);
        let (_, peak, _) = silent_output(&mut m, 2.0);
        assert!(peak < 1e-9, "Stille bleibt still: {peak}");
        // Alle Störungen an, Pegel auf Anschlag nach unten: sehr leise (Rumpeln −80 dB, von der Entzerrung um etwa
        // 19 dB angehoben)
        let mut quiet = on_with_spec(&spec, |s| {
            s.features = PhonoFeature::ALL_MASK;
            s.levels = [PhonoLevel::RumbleDb.range().0, 0.0, 0.0, PhonoLevel::NoiseDb.range().0, 0.0, 18.0, 15.0];
        });
        let (db, _, _) = silent_output(&mut quiet, 2.0);
        assert!(db < -55.0 && db > -70.0, "{db} dB");
    }

    #[test]
    fn rumble_noise_and_clicks_reach_the_output_at_plausible_levels() {
        // Rumpeln: tiefes Rauschen, von der Entzerrung angehoben, deutlich über dem Pegel vor der Entzerrung
        let mut m = with_feature(PhonoFeature::Rumble, |s| s.levels[PhonoLevel::RumbleDb.index()] = -60.0);
        let (db, _, out) = silent_output(&mut m, 8.0);
        eprintln!("Rumpeln −60 dB vor der Entzerrung: {db:.1} dB am Ausgang");
        assert!(db > -60.0 && db < -35.0, "Rumpeln {db} dB");
        // Tief: ein Hochpass bei 300 Hz lässt kaum etwas übrig
        let tail: Vec<f64> = out[out.len() / 2..].chunks_exact(2).map(|f| f[0] as f64).collect();
        let mut hp = [tube_dsp::filters::Biquad::highpass(FS as f64, 300.0, 0.7071), tube_dsp::filters::Biquad::highpass(FS as f64, 300.0, 0.7071)];
        let high: Vec<f64> = tail.iter().map(|&x| { let y = hp[0].process(x); hp[1].process(y) }).collect();
        let r = |v: &[f64]| (v.iter().map(|x| x * x).sum::<f64>() / v.len() as f64).sqrt();
        assert!(20.0 * (r(&high) / r(&tail)).log10() < -20.0, "Rumpeln bleibt unter 300 Hz");

        // Rillenrauschen: vor der Entzerrung weiß, danach dunkel
        let mut m = with_feature(PhonoFeature::GrooveNoise, |s| s.levels[PhonoLevel::NoiseDb.index()] = -62.0);
        let (db, _, out) = silent_output(&mut m, 4.0);
        eprintln!("Rauschen −62 dB vor der Entzerrung: {db:.1} dB am Ausgang");
        assert!(db > -85.0 && db < -50.0, "Rauschen {db} dB");
        let tail: Vec<f64> = out[out.len() / 2..].chunks_exact(2).map(|f| f[0] as f64).collect();
        let mut lp = [tube_dsp::filters::Biquad::lowpass(FS as f64, 3000.0, 0.7071), tube_dsp::filters::Biquad::lowpass(FS as f64, 3000.0, 0.7071)];
        let low: Vec<f64> = tail.iter().map(|&x| { let y = lp[0].process(x); lp[1].process(y) }).collect();
        let mut hp = [tube_dsp::filters::Biquad::highpass(FS as f64, 6000.0, 0.7071), tube_dsp::filters::Biquad::highpass(FS as f64, 6000.0, 0.7071)];
        let high: Vec<f64> = tail.iter().map(|&x| { let y = hp[0].process(x); hp[1].process(y) }).collect();
        assert!(r(&low) > 2.0 * r(&high), "dunkler als weiß: tief {} gegen hoch {}", r(&low), r(&high));

        // Knistern: Spitzen entstehen, einzeln und weich, keine Dauerstörung
        let mut m = with_feature(PhonoFeature::Crackle, |s| s.levels[PhonoLevel::CracklePerSecond.index()] = 10.0);
        let (db, peak, out) = silent_output(&mut m, 10.0);
        eprintln!("Knistern 10/s: Spitze {:.1} dBFS, Effektivwert {db:.1} dB", 20.0 * peak.log10());
        let frames: Vec<f32> = out.chunks_exact(2).map(|f| f[0].abs().max(f[1].abs())).collect();
        let loud = frames.iter().filter(|&&x| x as f64 > peak * 0.3).count();
        assert!(peak > 1e-3 && peak < 0.3, "Spitze {peak}");
        // Die Mehrzahl der Zeit ist still (zwischen den Impulsen)
        let quiet = frames.iter().filter(|&&x| (x as f64) < peak * 0.01).count();
        assert!(quiet > frames.len() / 3, "ruhig {quiet} von {}", frames.len());
        assert!(loud < frames.len() / 20, "laut {loud}");
    }

    #[test]
    fn wow_changes_the_pitch_over_time_but_not_the_level_and_off_it_is_just_a_delay() {
        let n = FS as usize * 6;
        let input = tone(1000.0, n, 0.3);
        // Ohne Gleichlauf: gleiche Kurve wie mit allen anderen Schaltern aus
        let mut flat = with_feature(PhonoFeature::RiaaTolerance, |_| {});
        let mut a = input.clone();
        flat.process_interleaved(&mut a);
        // Mit 0,2 %: gleicher Pegel, aber ein anderer Phasenverlauf
        let mut wobbly = with_feature(PhonoFeature::WowFlutter, |s| s.levels[PhonoLevel::WowPercent.index()] = 0.2);
        let mut b = input.clone();
        wobbly.process_interleaved(&mut b);
        let rms = |v: &[f32]| (v[v.len() / 2..].iter().map(|&x| (x as f64).powi(2)).sum::<f64>() / (v.len() / 2) as f64).sqrt();
        assert!((20.0 * (rms(&b) / rms(&a)).log10()).abs() < 0.4, "Pegel ändert sich: {} dB", 20.0 * (rms(&b) / rms(&a)).log10());
        let diff: Vec<f32> = a.iter().zip(&b).map(|(x, y)| x - y).collect();
        assert!(rms(&diff) > 0.3 * rms(&a), "Tonhöhenschwankung muss sichtbar sein: Differenz {} gegen {}", rms(&diff), rms(&a));
        // Momentane Frequenz: Nulldurchgänge zählen, die Abstände schwanken um etwa ± Betrag
        let left: Vec<f32> = b.chunks_exact(2).map(|f| f[0]).collect();
        let mut times = Vec::new();
        for i in 1..left.len() {
            if left[i - 1] < 0.0 && left[i] >= 0.0 {
                times.push(i as f64 - left[i] as f64 / (left[i] - left[i - 1]) as f64);
            }
        }
        let periods: Vec<f64> = times.windows(2).skip(500).map(|w| w[1] - w[0]).collect();
        let nominal = FS as f64 / 1000.0;
        let swing = periods.iter().map(|p| ((p / nominal) - 1.0).abs()).fold(0.0, f64::max);
        assert!(swing > 0.001 && swing < 0.006, "Periodenabweichung {swing}");
    }

    #[test]
    fn the_latency_includes_the_wow_delay_and_the_bypass_matches_it() {
        let spec = cartridges()[0].clone();
        let mut m = test_model();
        m.configure(&PhonoSettings::defaults(&spec));
        let latency = m.latency_samples();
        assert!(latency > 48 + 50 && latency < 48 + 200, "{latency}");
        // Der umgangene Weg ist genau um die Latenz verzögert
        let input = tone(500.0, 4000, 0.3);
        let mut out = input.clone();
        m.process_interleaved(&mut out);
        assert!(out[latency * 2..].iter().zip(&input).all(|(a, b)| a == b), "Bypass = verzögerte Kopie");
    }

    /// Rechenaufwand (nur von Hand: `cargo test --release -p phono-dsp cpu -- --ignored --nocapture`).
    #[test]
    #[ignore]
    fn cpu_cost_of_ten_seconds_of_music() {
        let mut m = on_with(|_| {});
        let mut block = tone(1000.0, 4800, 0.3);
        let start = std::time::Instant::now();
        for _ in 0..100 {
            m.process_interleaved(&mut block);
        }
        let used = start.elapsed().as_secs_f64();
        eprintln!("10 s Stereo in {used:.3} s = {:.1} % eines Kerns", used / 10.0 * 100.0);
    }

    /// Mischsignal: tiefe und mittlere Töne und etwas Rauschen, ordentlich laut.
    fn music(n: usize, amp: f32) -> Vec<f32> {
        let mut rng = 12345u64;
        (0..n).flat_map(|i| {
            rng ^= rng << 13;
            rng ^= rng >> 7;
            rng ^= rng << 17;
            let noise = ((rng >> 40) as f32 / (1u64 << 24) as f32 - 0.5) * 0.2;
            let t = i as f64 / FS as f64;
            let tau = 2.0 * std::f64::consts::PI;
            let x = amp * (0.5 * (tau * 70.0 * t).sin() + 0.4 * (tau * 1000.0 * t).sin() + 0.2 * (tau * 6000.0 * t).sin()) as f32 + amp * noise;
            [x, x * 0.9]
        }).collect()
    }

    fn tail_peak(m: &mut PhonoModel, seconds: f64, amp: f32) -> f32 {
        let mut x = music((seconds * FS as f64) as usize, amp);
        m.process_interleaved(&mut x);
        x[x.len() * 2 / 3..].iter().fold(0.0f32, |a, v| a.max(v.abs()))
    }

    /// Fehler: Ein Wechsel der Einstellungen beim Abspielen (Gesamt-Preset von „Küchenradio“ auf „gealterte Anlage“)
    /// machte die Platte dauerhaft viel zu laut. Ursache: Die Schneidkennlinie (Umkehrung der Entzerrung) hatte einen
    /// Pol genau bei z = -1, der nie abklingt; Sprünge im Signal (Limiter, neue Schwelle) regten dort eine Schwingung
    /// an, die für immer blieb. Jetzt ist der Pol leicht gedämpft.
    #[test]
    fn switching_settings_while_playing_is_as_loud_as_starting_fresh() {
        let cart = |name: &str| -> &'static CartridgeSpec { Box::leak(Box::new(cartridges().iter().find(|c| c.name == name).expect("Tonabnehmer").clone())) };
        let stylus = |i: usize| -> &'static StylusSpec { Box::leak(Box::new(crate::groove::styli()[i].clone())) };
        let mk = |c: &'static CartridgeSpec, st: &'static StylusSpec, pos: f64, lim: f64, bass: f64, lv: [f32; PhonoLevel::COUNT]| {
            let mut s = PhonoSettings::defaults(c);
            s.stylus = st;
            s.position = pos;
            s.limiter_db = lim;
            s.bass_mono_hz = bass;
            s.levels = lv;
            s
        };
        // „Alte Pressung, Innenrille“ (Küchenradio) und „Klirrender Tonabnehmer“ (gealterte Anlage)
        let worn = mk(cart("MM, hochinduktiv"), stylus(0), 0.9, -6.0, 250.0, [-52.0, 0.16, 9.0, -56.0, 1.0, 25.0, 20.0]);
        let odd = mk(cart("MM, ungerade Oberwellen"), stylus(1), 0.0, -3.0, 150.0, [-60.0, 0.1, 4.0, -62.0, 0.5, 18.0, 15.0]);
        for (from, to) in [(&worn, &odd), (&odd, &worn)] {
            let mut fresh = test_model();
            fresh.configure(to);
            fresh.set_bypass(false);
            tail_peak(&mut fresh, 1.0, 0.8);
            let reference = tail_peak(&mut fresh, 2.0, 0.8);
            let mut m = test_model();
            m.configure(from);
            m.set_bypass(false);
            tail_peak(&mut m, 2.0, 0.8);
            m.configure(to);
            tail_peak(&mut m, 1.0, 0.8);
            let after = tail_peak(&mut m, 2.0, 0.8);
            assert!(after < reference * 1.3 + 0.05, "nach dem Wechsel {after}, frisch {reference}");
        }
    }

    #[test]
    fn a_step_in_the_signal_leaves_no_ringing_behind() {
        // Ohne Tonarm: seine Resonanz bei 10 Hz klingt nach einem Sprung von selbst länger aus (so soll es sein)
        let mut m = on_with(|s| s.features &= !(PhonoFeature::DISTURBANCE_MASK | (1 << PhonoFeature::TonearmResonance.index())));
        let mut x = vec![0.0f32; 2 * 4800];
        x.extend(std::iter::repeat(0.5f32).take(2 * 2400)); // Sprung
        x.extend(std::iter::repeat(0.0f32).take(2 * 48_000)); // danach Stille
        m.process_interleaved(&mut x);
        let tail = &x[x.len() - 2 * 24_000..];
        let peak = tail.iter().fold(0.0f32, |a, v| a.max(v.abs()));
        assert!(peak < 1e-3, "Nachschwingen {peak}");
    }

    /// Mit gleicher Energie je Oktave klingt die Strecke so laut wie das Original (Lautheitsabgleich).
    #[test]
    fn loudness_is_matched_to_the_bypass_for_every_cartridge() {
        let freqs: Vec<f64> = (0..40).map(|i| 60.0 * (10_000.0f64 / 60.0).powf(i as f64 / 39.0)).collect();
        let n = 48_000 * 3;
        let signal: Vec<f32> = (0..n).flat_map(|i| {
            let x: f64 = freqs.iter().enumerate().map(|(k, f)| (2.0 * std::f64::consts::PI * f * i as f64 / FS as f64 + k as f64 * 1.7).sin()).sum::<f64>() / (freqs.len() as f64).sqrt() * 0.1;
            [x as f32, x as f32]
        }).collect();
        let rms = |v: &[f32]| (v.iter().map(|a| (*a as f64) * (*a as f64)).sum::<f64>() / v.len() as f64).sqrt();
        for c in cartridges() {
            let mut s = PhonoSettings::defaults(c);
            s.features = LINEAR;
            let mut m = test_model();
            m.configure(&s);
            m.set_bypass(false);
            let mut out = signal.clone();
            m.process_interleaved(&mut out);
            let diff = 20.0 * (rms(&out[48_000..]) / rms(&signal[48_000..])).log10();
            assert!(diff.abs() < 0.3, "{}: {diff:.2} dB Lautheitsunterschied", c.name);
        }
    }

    /// Bassmono und Übersprechen nehmen bei breiten Bässen Pegel; die langsame Nachführung gleicht das aus.
    #[test]
    fn loudness_follows_program_dependent_losses() {
        let n = 48_000 * 24;
        let signal: Vec<f32> = (0..n).flat_map(|i| {
            let t = i as f64 / FS as f64;
            let tau = 2.0 * std::f64::consts::PI;
            let bass = 0.03 * (tau * 70.0 * t).sin(); // gegenphasig: Differenzsignal
            let mid = 0.06 * (tau * 800.0 * t).sin() + 0.03 * (tau * 3000.0 * t).sin();
            [(mid + bass) as f32, (mid - bass) as f32]
        }).collect();
        let rms = |v: &[f32]| (v.iter().map(|a| (*a as f64) * (*a as f64)).sum::<f64>() / v.len() as f64).sqrt();
        let mut m = PhonoModel::new(FS);
        let mut s = PhonoSettings::defaults(&cartridges()[0]);
        s.features = (1 << PhonoFeature::MasteringLimiter.index()) | (1 << PhonoFeature::BassMono.index()) | (1 << PhonoFeature::Crosstalk.index());
        m.configure(&s);
        m.set_bypass(false);
        let mut out = signal.clone();
        m.process_interleaved(&mut out);
        let tail = out.len() - 2 * 48_000 * 4;
        let diff = 20.0 * (rms(&out[tail..]) / rms(&signal[tail..])).log10();
        assert!(diff.abs() < 0.3, "Lautheitsunterschied {diff:.2} dB");
    }
    #[test]
    fn tube_preamp_types_keep_level_and_curve_and_lower_the_resonance() {
        let spec = cartridges()[0].clone();
        let run = |preamp: PhonoPreamp, features: u32| {
            let mut s = PhonoSettings::defaults(&spec);
            s.preamp = preamp;
            s.features = features;
            let mut m = test_model();
            m.configure(&s);
            m.set_bypass(false);
            m
        };
        let base = only(&[PhonoFeature::CartridgeResonance, PhonoFeature::RiaaTolerance]);
        for preamp in [PhonoPreamp::TubePassive, PhonoPreamp::TubeFeedback, PhonoPreamp::Transistor] {
            let (ideal, tube) = (run(PhonoPreamp::Ideal, base), run(preamp, base));
            for f in [100.0, 1000.0, 5000.0] {
                let d = tube.response_db(0, f) - ideal.response_db(0, f);
                assert!(d.abs() < 1.0, "{preamp:?} {f} Hz: {d} dB");
            }
            // Millerkapazität: die Höhenresonanz sinkt, bei 15 kHz bleibt weniger übrig
            let miller = run(preamp, base | only(&[PhonoFeature::InputCapacitance]));
            if preamp != PhonoPreamp::Transistor {
                assert!(miller.response_db(0, 18_000.0) < tube.response_db(0, 18_000.0) - 0.3, "{preamp:?}");
            }
            // Ein Ton kommt mit etwa dem Pegel der idealen Entzerrung heraus
            let mut all = run(preamp, PhonoFeature::ALL_MASK & !PhonoFeature::DISTURBANCE_MASK);
            let mut x = tone(1000.0, 48_000, 0.2);
            all.process_interleaved(&mut x);
            assert!((level_db(&x) - level_db(&tone(1000.0, 48_000, 0.2))).abs() < 1.0, "{preamp:?}: {}", level_db(&x));
        }
    }

    #[test]
    fn mc_transformer_loads_the_cartridge_only_for_mc_and_keeps_the_level() {
        for spec in cartridges() {
            let make = |step_up: StepUp, preamp: PhonoPreamp| {
                let mut s = PhonoSettings::defaults(spec);
                (s.step_up, s.preamp) = (step_up, preamp);
                s.features &= !PhonoFeature::DISTURBANCE_MASK;
                let mut m = test_model();
                m.configure(&s);
                m.set_bypass(false);
                m
            };
            for step_up in [StepUp::R10, StepUp::R30] {
                for preamp in PhonoPreamp::ALL {
                    let (mut with, mut without) = (make(step_up, preamp), make(StepUp::None, preamp));
                    assert_eq!(with.transformer_active(), spec.kind == Kind::Mc);
                    let (mut a, mut b) = (tone(1000.0, 24_000, 0.2), tone(1000.0, 24_000, 0.2));
                    with.process_interleaved(&mut a);
                    without.process_interleaved(&mut b);
                    let d = level_db(&a) - level_db(&b);
                    assert!(d.abs() < 0.3, "{} {step_up:?} {preamp:?}: {d} dB", spec.name);
                    if spec.kind == Kind::Mm {
                        assert_eq!(a, b);
                    }
                }
            }
        }
    }

    #[test]
    fn a_higher_ratio_lowers_the_preamp_noise() {
        let spec = first(Kind::Mc);
        let noise = |step_up: StepUp| {
            let mut s = PhonoSettings::defaults(&spec);
            (s.step_up, s.preamp) = (step_up, PhonoPreamp::TubePassive);
            s.features = 1 << PhonoFeature::PreampNoise.index();
            let mut m = test_model();
            m.configure(&s);
            m.set_bypass(false);
            let mut x = vec![0.0f32; 96_000];
            m.process_interleaved(&mut x);
            level_db(&x)
        };
        let (low, high) = (noise(StepUp::R10), noise(StepUp::R30));
        assert!(low - high > 8.0, "1:10 {low}, 1:30 {high}");
    }

    #[test]
    fn preamp_noise_is_low_and_has_its_own_switch() {
        let spec = cartridges()[0].clone();
        let noise = |features: u32| {
            let mut s = PhonoSettings::defaults(&spec);
            s.preamp = PhonoPreamp::TubePassive;
            s.features = features;
            let mut m = test_model();
            m.configure(&s);
            m.set_bypass(false);
            let mut x = vec![0.0f32; 96_000];
            m.process_interleaved(&mut x);
            level_db(&x)
        };
        let on = noise(only(&[PhonoFeature::PreampNoise]));
        assert!(on > -90.0 && on < -55.0, "{on} dB");
        assert!(noise(0) < -150.0);
    }
}
