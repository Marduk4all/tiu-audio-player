//! Röhrenmodell: Oversampling, eine Liste austauschbarer Stufen (Vorstufe, dann
//! Endstufe/Übertrager), Bypass und Lautheitsabgleich.
//!
//! Signalweg je Kanal: Aussteuerung → 4× hoch → Stufen der Vorstufe → Stufen der
//! Endstufe → 4× herunter → Lautheitsabgleich. Die Gesamtverstärkung im Mittenbereich
//! wird auf +1 normiert (Polarität wiederhergestellt). Welche Röhren und Schaltungen
//! die Stufen bilden, steht im [`Catalog`](crate::circuit::Catalog).
//!
//! Noch nicht enthalten (kommt in M3/M4): Leistungsröhre und Lautsprecher-Impedanz,
//! Kathodenkondensator, Netzteil-Sag, Brumm, Rauschen.

use crate::analysis::{amplitude_spectrum, coherent_frequency, db, fft, harmonics_dbc};
use crate::circuit::{build_stages, Catalog, Slot, TableCache};
use crate::tolerance::{Jitter, Tolerance};
use crate::filters::Biquad;
use crate::oversample::{Oversampler, LATENCY, MAX_FACTOR};
use std::sync::Arc;

use crate::stage::{Feature, Stage, SupplyNode};

/// Spannung in Volt am Eingang der ersten Stufe, die einem Vollausschlag (±1) bei 0 dB Aussteuerung entspricht.
pub const FULL_SCALE_GRID_VOLTS: f64 = 1.5;

/// Quellwiderstand am Eingang, mit dem das Modell startet (Ω): ein Lautstärkesteller etwa in Mittelstellung.
pub const DEFAULT_SOURCE_OHM: f64 = 10_000.0;
/// Stärke der Mikrofonie, mit der das Modell startet (0 bis 1).
/// Eckfrequenz der Presence-Schaltung in Hz.
const PRESENCE_HZ: f64 = 4000.0;
/// Größte Absenkung der Gegenkopplung im Hochton bei Presence 1.
const PRESENCE_DEPTH: f64 = 0.8;
pub const DEFAULT_MICROPHONICS: f64 = 0.3;
/// Pegel, bei dem Modell und Bypass gleich laut abgeglichen werden (Spitzenwert, ca. −20 dBFS).
pub const REFERENCE_PEAK: f64 = 0.1;
const FADE_SECONDS: f64 = 0.010;
/// So lange im Bypass, dann hört das Modell auf zu rechnen (spart Rechenzeit). Kürzere Pausen lassen es warm,
/// damit schnelles Umschalten beim Vergleichen ohne Anlaufen bleibt.
pub const SLEEP_AFTER_S: f64 = 10.0;
/// Nach dem Aufwecken läuft das Modell so lange noch unhörbar mit, bevor es eingeblendet wird (Filter und Kopplungen
/// stellen sich ein).
const WAKE_HOLD_S: f64 = 0.12;
/// Güte der mechanischen Resonanz der Eingangsröhre (Ausschwingzeit etwa Q/(π·f)).
const MIC_Q: f64 = 25.0;

pub use crate::oversample::LATENCY as LATENCY_SAMPLES;

struct Channel {
    os: Oversampler,
    stages: Vec<Box<dyn Stage>>,
    /// Verzögerungsleitung, damit der Bypass phasengleich zum Modell liegt.
    dry: [f64; LATENCY],
    dry_pos: usize,
    /// Letzter Eingang der Endstufe im Gegenkopplungskreis (Startwert der Lösung) und Abweichung des
    /// Rückkopplungsteilers (Bauteilstreuung).
    fb_e: f64,
    fb_factor: f64,
    /// Presence: Zustand und Koeffizient des Tiefpasses im Rückkopplungszweig (Grenzfrequenz streut mit den Bauteilen).
    pres_z: f64,
    pres_c: f64,
    /// Mikrofonie: mechanische Resonanz der Eingangsröhre (Bandpass), zuletzt gefilterter Ausgang und Kopplung dieser Röhre.
    mic: Biquad,
    mic_y: f64,
    mic_k: f64,
}

impl Channel {
    fn reset(&mut self) {
        self.os.reset();
        self.stages.iter_mut().for_each(|s| s.reset());
        self.dry = [0.0; LATENCY];
        self.dry_pos = 0;
        self.fb_e = 0.0;
        self.pres_z = 0.0;
        self.mic.reset();
        self.mic_y = 0.0;
    }
}

pub struct TubeModel {
    sample_rate: f64,
    channels: [Channel; 2],
    /// Kette mit Nennwerten (ohne Streuung) für Normierung, Lautheitsabgleich und Anzeige.
    reference: Vec<Box<dyn Stage>>,
    tolerance: Tolerance,
    /// Schalter je Eigenschaft (Index nach `Feature::index`).
    features: [bool; Feature::ALL.len()],
    interference: crate::interference::Interference,
    /// Index der ersten Lautsprecherstufe (gleich der Stufenzahl ohne Lautsprecher, wenn keiner gewählt ist).
    speaker_start: usize,
    /// Mischung hinter dem Lautsprecher: 0 = Signal vor der Lautsprecherkurve, 1 = danach. Zielwert und weich nachgeführter Wert.
    speaker_mix: f64,
    speaker_mix_now: f64,
    /// Gemeinsame Netzteilknoten der Endstufen beider Kanäle (je Stufe mit Sag einer).
    supply_nodes: Vec<Arc<SupplyNode>>,
    /// Quellwiderstand am Eingang der ersten Stufe in Ω.
    source_ohm: f64,
    shared_supply: bool,
    /// Gegenkopplung: Voreinstellung der Endstufe und gewählter Wert in dB, Kleinsignalverstärkung der Endstufe offen
    /// und die weich nachgeführte Schleifenverstärkung.
    feedback_preset_db: f64,
    feedback_db: f64,
    /// Stärke der Mikrofonie (0 bis 1) und Aufwärmgrad (0 = kalt, 1 = warm), Ziel und weich nachgeführter Wert.
    mic_amount: f64,
    /// Presence (0 bis 1) von Hand und weich nachgeführt.
    presence: f64,
    presence_now: f64,
    warmth: f64,
    warmth_now: f64,
    cable: crate::speaker::Cable,
    fb_open_gain: f64,
    fb_t_now: f64,
    /// Anzahl der Stufen der Vorstufe; dahinter sitzt der Pegelsteller zur Endstufe.
    pre_len: usize,
    /// Ausgleich der Vorstufenverstärkung (1/|Verstärkung|): Die Endstufe bekommt bei gleichem Gitterpegel
    /// immer dieselbe Spannung, egal welche Vorstufe davor sitzt.
    boundary: f64,
    /// Pegelsteller „Endstufe“ in dB, Zielwert und weich nachgeführter Wert.
    stage_db: f64,
    stage_gain: f64,
    stage_gain_now: f64,
    preamp_name: String,
    output_name: String,
    speaker_name: Option<String>,
    /// Normierung, damit die Kleinsignalverstärkung bei 0 dB Aussteuerung genau 1 ist.
    norm: f64,
    drive_db: f64,
    /// Zielwerte; die wirksamen Werte folgen ihnen weich, damit Reglerbewegungen nicht knacken.
    drive_gain: f64,
    makeup: f64,
    drive_gain_now: f64,
    makeup_now: f64,
    bypass: bool,
    /// 1 = nur Bypass, 0 = nur Modell; wird weich übergeblendet.
    mix: f64,
    mix_coef: f64,
    /// Bilder, die der Bypass schon vollständig durchgeschaltet ist.
    bypass_frames: u64,
    /// Schläft: Bypass seit [`SLEEP_AFTER_S`]; das Modell rechnet nicht mit, die Eingabe läuft nur durch die Verzögerung.
    asleep: bool,
    /// Bilder, die das aufgeweckte Modell noch unhörbar mitläuft.
    hold: u32,
}

impl TubeModel {
    /// Standardaufbau: erste Vorstufe und erste Endstufe des mitgelieferten Katalogs.
    pub fn new(sample_rate: f32) -> Self {
        let catalog = Catalog::builtin();
        let preamp = catalog.sections(Slot::Preamp)[0].name.clone();
        let output = catalog.sections(Slot::Output)[0].name.clone();
        Self::build(sample_rate, &catalog, &preamp, &output, &mut TableCache::default())
            .expect("mitgelieferte Presets sind gültig")
    }

    /// Baut ein Modell aus einer Vorstufe und einer Endstufe des Katalogs.
    pub fn build(
        sample_rate: f32,
        catalog: &Catalog,
        preamp: &str,
        output: &str,
        cache: &mut TableCache,
    ) -> Result<Self, String> {
        Self::build_full(sample_rate, catalog, preamp, output, None, Tolerance::NONE, cache)
    }

    /// Wie [`TubeModel::build`], zusätzlich mit einem Lautsprecher als Last der Endstufe.
    pub fn build_with_speaker(
        sample_rate: f32,
        catalog: &Catalog,
        preamp: &str,
        output: &str,
        speaker: Option<&str>,
        cache: &mut TableCache,
    ) -> Result<Self, String> {
        Self::build_full(sample_rate, catalog, preamp, output, speaker, Tolerance::NONE, cache)
    }

    /// Voller Aufbau mit Lautsprecher und Bauteiltoleranz. Jeder Kanal bekommt eigene, leicht
    /// abweichende Bauteilwerte; Lautheitsabgleich und Normierung beziehen sich auf die Nennwerte,
    /// damit die Abweichungen zwischen den Kanälen erhalten bleiben.
    pub fn build_full(
        sample_rate: f32,
        catalog: &Catalog,
        preamp: &str,
        output: &str,
        speaker: Option<&str>,
        tolerance: Tolerance,
        cache: &mut TableCache,
    ) -> Result<Self, String> {
        Self::build_oversampled(sample_rate, catalog, preamp, output, speaker, tolerance, 4, cache)
    }

    /// Wie [`TubeModel::build_full`], mit wählbarem Oversampling-Faktor (4 oder 8). Bei 8 rechnen die Stufen mit
    /// der achtfachen Abtastrate: Aliasing bei harter Übersteuerung sinkt, der Rechenaufwand verdoppelt sich. Die
    /// Verzögerung bleibt gleich.
    #[allow(clippy::too_many_arguments)]
    pub fn build_oversampled(
        sample_rate: f32,
        catalog: &Catalog,
        preamp: &str,
        output: &str,
        speaker: Option<&str>,
        tolerance: Tolerance,
        factor: usize,
        cache: &mut TableCache,
    ) -> Result<Self, String> {
        if factor != 4 && factor != 8 {
            return Err("Oversampling-Faktor muss 4 oder 8 sein".into());
        }
        let fs = sample_rate as f64;
        let fs4 = fs * factor as f64;
        let pre = catalog.section(Slot::Preamp, preamp).ok_or(format!("Unbekannte Vorstufe \"{preamp}\""))?;
        let out = catalog.section(Slot::Output, output).ok_or(format!("Unbekannte Endstufe \"{output}\""))?;

        let spk = match speaker {
            Some(name) => Some(catalog.section(Slot::Speaker, name).ok_or(format!("Unbekannter Lautsprecher \"{name}\""))?),
            None => None,
        };
        let r_out = out.output_resistance;
        let mut build_chain = |jitter: &mut Jitter| -> Result<(Vec<Box<dyn Stage>>, usize), String> {
            let mut stages = build_stages(pre, catalog, fs4, r_out, jitter, cache)?;
            stages.extend(build_stages(out, catalog, fs4, r_out, jitter, cache)?);
            let speaker_start = stages.len();
            if let Some(spk) = spk {
                stages.extend(build_stages(spk, catalog, fs4, r_out, jitter, cache)?);
            }
            Ok((stages, speaker_start))
        };
        // Nennwerte: Bezug für Normierung, Lautheitsabgleich und Anzeige
        let (reference, speaker_start) = build_chain(&mut Jitter::off())?;
        let pre_len = pre.stage.len(); // jede Angabe der Vorstufe ergibt genau eine Stufe
        let mut make_channel = |ch: usize| -> Result<Channel, String> {
            let mut jitter = Jitter::new(tolerance, ch);
            let (stages, _) = build_chain(&mut jitter)?;
            // Spannungsteiler der Rückkopplung (zwei Widerstände): nur gezogen, wenn die Endstufe eine hat
            let fb_factor = if out.feedback_db > 0.0 { jitter.factor(0.025) * jitter.factor(0.025) } else { 1.0 };
            // Mikrofonie: Resonanz der Röhre um 600 Hz (streut je Röhre) und Stärke der Kopplung
            let mic_f = 600.0 * jitter.factor(0.10);
            let mic_k = jitter.factor(0.30).max(0.2);
            // Presence: Eckfrequenz des RC-Glieds im Rückkopplungszweig (zwei Teile, je 5 %); zuletzt gezogen, damit andere Reihen gleich bleiben
            let pres_fc = PRESENCE_HZ * jitter.factor(0.05) * jitter.factor(0.05);
            Ok(Channel {
                os: Oversampler::with_factor(factor),
                stages,
                dry: [0.0; LATENCY],
                dry_pos: 0,
                fb_e: 0.0,
                fb_factor,
                pres_z: 0.0,
                pres_c: 1.0 - (-2.0 * std::f64::consts::PI * pres_fc / fs4).exp(),
                mic: Biquad::bandpass(fs, mic_f.clamp(200.0, 2000.0), MIC_Q),
                mic_y: 0.0,
                mic_k,
            })
        };
        let mut channels = [make_channel(0)?, make_channel(1)?];
        // Beide Kanäle hängen an einem Netzteil: je Stufe mit einbrechender Versorgung ein gemeinsamer Knoten.
        let mut supply_nodes = Vec::new();
        {
            let [left, right] = &mut channels;
            for (a, b) in left.stages.iter_mut().zip(right.stages.iter_mut()) {
                if let (Some(i0), Some(_)) = (a.supply_idle_current(), b.supply_idle_current()) {
                    let node = Arc::new(SupplyNode::new(i0));
                    a.attach_supply(node.clone(), 0);
                    b.attach_supply(node.clone(), 1);
                    supply_nodes.push(node);
                }
            }
        }

        if !(0.0..=40.0).contains(&out.feedback_db) {
            return Err(format!("Gegenkopplung {} dB der Endstufe \"{output}\" liegt außerhalb von 0 bis 40 dB", out.feedback_db));
        }
        let fb_open_gain: f64 = reference[pre_len..speaker_start].iter().map(|s| s.gain()).product();
        let pre_gain: f64 = reference[..pre_len].iter().map(|s| s.gain()).product();
        if !pre_gain.is_finite() || pre_gain.abs() < 1e-9 {
            return Err(format!("Vorstufe \"{preamp}\" hat keine Verstärkung"));
        }
        let boundary = 1.0 / pre_gain.abs();
        let total_gain: f64 = reference.iter().map(|s| s.gain()).product::<f64>() * boundary;
        if !total_gain.is_finite() || total_gain.abs() < 1e-9 {
            return Err(format!("Schaltung \"{preamp}\" + \"{output}\" hat keine Verstärkung"));
        }
        let mut model = Self {
            sample_rate: fs,
            channels,
            reference,
            tolerance,
            features: [true; Feature::ALL.len()],
            interference: crate::interference::Interference::new(fs as f64),
            speaker_start,
            speaker_mix: 1.0,
            speaker_mix_now: 1.0,
            supply_nodes,
            source_ohm: DEFAULT_SOURCE_OHM,
            shared_supply: true,
            feedback_preset_db: out.feedback_db,
            feedback_db: out.feedback_db,
            mic_amount: DEFAULT_MICROPHONICS,
            presence: 0.0,
            presence_now: 0.0,
            warmth: 1.0,
            warmth_now: 1.0,
            cable: crate::speaker::Cable::IDEAL,
            fb_open_gain,
            fb_t_now: 0.0,
            pre_len,
            boundary,
            stage_db: 0.0,
            stage_gain: 1.0,
            stage_gain_now: 1.0,
            preamp_name: preamp.to_string(),
            output_name: output.to_string(),
            speaker_name: speaker.map(str::to_string),
            norm: 1.0 / (total_gain * FULL_SCALE_GRID_VOLTS),
            drive_db: 0.0,
            drive_gain: 1.0,
            makeup: 1.0,
            drive_gain_now: 1.0,
            makeup_now: 1.0,
            bypass: false,
            mix: 0.0,
            mix_coef: 1.0 - (-1.0 / (FADE_SECONDS * fs)).exp(),
            bypass_frames: 0,
            asleep: false,
            hold: 0,
        };
        model.set_source_ohm(DEFAULT_SOURCE_OHM);
        model.set_drive_db(0.0);
        model.features[Feature::WarmUp.index()] = false;
        // Alte Röhren rauschen mehr: bis +6 dB bei vollem Alter
        model.interference.set_noise_gain(1.0 + tolerance.age.clamp(0.0, 1.0));
        model.fb_t_now = model.feedback_t();
        model.apply_feedback_damping();
        model.drive_gain_now = model.drive_gain;
        model.makeup_now = model.makeup;
        model.stage_gain_now = model.stage_gain;
        Ok(model)
    }

    pub fn speaker_name(&self) -> Option<&str> {
        self.speaker_name.as_deref()
    }

    pub fn preamp_name(&self) -> &str {
        &self.preamp_name
    }

    pub fn output_name(&self) -> &str {
        &self.output_name
    }

    /// Aussteuerung in dB (0 dB: ±1 am Eingang entspricht ±1,5 V an der ersten Stufe).
    pub fn set_drive_db(&mut self, drive_db: f64) {
        self.drive_db = drive_db;
        self.drive_gain = 10f64.powf(drive_db / 20.0);
        self.makeup = self.loudness_makeup();
    }

    pub fn drive_db(&self) -> f64 {
        self.drive_db
    }

    /// Pegelsteller zwischen Vorstufe und Endstufe in dB (0 = Nennansteuerung der Endstufe).
    pub fn set_stage_drive_db(&mut self, stage_db: f64) {
        self.stage_db = stage_db;
        self.stage_gain = 10f64.powf(stage_db / 20.0);
        self.makeup = self.loudness_makeup();
    }

    pub fn stage_drive_db(&self) -> f64 {
        self.stage_db
    }

    /// Schaltet das Gedächtnis der Schaltung (Kathodenkondensatoren und Netzteil-Einbruch) zusammen ein oder aus.
    pub fn set_dynamics(&mut self, on: bool) {
        self.set_feature(Feature::CathodeCap, on);
        self.set_feature(Feature::Sag, on);
    }

    pub fn dynamics(&self) -> bool {
        self.feature(Feature::CathodeCap) && self.feature(Feature::Sag)
    }

    /// Schaltet eine einzelne Eigenschaft der Schaltung ein oder aus (siehe [`Feature`]).
    pub fn set_feature(&mut self, feature: Feature, on: bool) {
        self.features[feature.index()] = on;
        for ch in &mut self.channels {
            ch.stages.iter_mut().for_each(|s| s.set_feature(feature, on));
        }
        if feature == Feature::Feedback {
            self.apply_feedback_damping();
        }
    }

    /// Wählt das Lautsprecherkabel (Schalter [`Feature::SpeakerCable`] schaltet es ein oder aus).
    pub fn set_cable(&mut self, cable: crate::speaker::Cable) {
        self.cable = cable;
        let start = self.speaker_start;
        for ch in &mut self.channels {
            for s in ch.stages[start..].iter_mut() {
                s.set_cable(cable);
            }
        }
    }

    pub fn cable(&self) -> crate::speaker::Cable {
        self.cable
    }

    pub fn feature(&self, feature: Feature) -> bool {
        self.features[feature.index()]
    }

    /// Brumm- und Rauschpegel (dBFS, Effektivwert; `None` = aus) und Netzfrequenz (50 oder 60 Hz).
    /// Beides wird nur zum Röhrenanteil addiert und verschwindet mit dem Bypass.
    pub fn set_interference(&mut self, hum_db: Option<f64>, noise_db: Option<f64>, mains_hz: f64) {
        self.interference.set(hum_db, noise_db, mains_hz);
        for ch in &mut self.channels {
            ch.stages.iter_mut().for_each(|s| s.set_mains_hz(mains_hz));
        }
    }

    pub fn set_bypass(&mut self, bypass: bool) {
        self.bypass = bypass;
    }

    /// Mischung hinter dem Lautsprecher: 0 = Signal vor der Lautsprecherkurve, 1 = danach (Standard).
    /// Ohne gewählten Lautsprecher ist der Wert wirkungslos.
    pub fn set_speaker_mix(&mut self, mix: f64) {
        self.speaker_mix = mix.clamp(0.0, 1.0);
    }

    pub fn speaker_mix(&self) -> f64 {
        self.speaker_mix
    }

    /// Gemeinsames Netzteil für beide Kanäle (Standard) oder je ein eigenes. Wirkt nur bei Endstufen mit Sag
    /// und nur bei eingeschalteter Dynamik.
    pub fn set_shared_supply(&mut self, shared: bool) {
        self.shared_supply = shared;
        for n in &self.supply_nodes {
            n.set_shared(shared);
        }
    }

    /// Quellwiderstand (Ω) am Eingang der Vorstufe. Mit der Eingangskapazität der ersten Röhre bildet er
    /// einen Tiefpass: hochohmige Quellen dämpfen die Höhen. Wirkt nur, wenn die erste Stufe Röhrenkapazitäten angibt.
    /// Presence von 0 (aus) bis 1: Die Gegenkopplung wird oberhalb von etwa 4 kHz schwächer (bis auf 20 % bei 1),
    /// die Höhen kommen dadurch kräftiger und mit etwas mehr Verzerrung und höherem Ausgangswiderstand.
    pub fn set_presence(&mut self, amount: f64) {
        self.presence = amount.clamp(0.0, 1.0);
    }

    pub fn presence(&self) -> f64 {
        self.presence
    }

    /// Stärke der Mikrofonie von 0 (keine Kopplung) bis 1 (stark, die Schleife bleibt stabil).
    pub fn set_microphonics(&mut self, amount: f64) {
        self.mic_amount = amount.clamp(0.0, 1.0);
    }

    pub fn microphonics(&self) -> f64 {
        self.mic_amount
    }

    /// Aufwärmgrad von 0 (kalt) bis 1 (warm); wirkt nur bei eingeschalteter Aufwärmphase.
    pub fn set_warmth(&mut self, warmth: f64) {
        self.warmth = warmth.clamp(0.0, 1.0);
    }

    /// Schleifenverstärkung T der Gegenkopplung (0 = aus). `20·log10(1 + T)` ist der eingestellte Wert in dB.
    fn feedback_t(&self) -> f64 {
        if !self.feature(Feature::Feedback) || self.feedback_db <= 0.0 || self.fb_open_gain.abs() < 1e-9 {
            0.0
        } else {
            10f64.powf(self.feedback_db / 20.0) - 1.0
        }
    }

    /// Gegenkopplung der Endstufe in dB (Wert der Voreinstellung, bis er geändert wird).
    pub fn set_feedback_db(&mut self, db: f64) {
        self.feedback_db = db.clamp(0.0, 40.0);
        self.apply_feedback_damping();
        self.makeup = self.loudness_makeup();
    }

    /// Der Dämpfungsfaktor am Lautsprecher folgt der Gegenkopplung: Ausgangswiderstand durch (1 + T).
    fn apply_feedback_damping(&mut self) {
        let factor = 1.0 + self.feedback_t();
        let start = self.speaker_start;
        for ch in &mut self.channels {
            for s in ch.stages[start..].iter_mut() {
                s.set_feedback_damping(factor);
            }
        }
    }

    pub fn feedback_db(&self) -> f64 {
        self.feedback_db
    }

    /// Gegenkopplung, mit der die gewählte Endstufe gebaut ist.
    pub fn feedback_preset_db(&self) -> f64 {
        self.feedback_preset_db
    }

    pub fn set_source_ohm(&mut self, ohm: f64) {
        self.source_ohm = ohm.clamp(0.0, 10.0e6);
        for ch in self.channels.iter_mut() {
            if let Some(first) = ch.stages.first_mut() {
                first.set_source_ohm(self.source_ohm);
            }
        }
    }

    pub fn source_ohm(&self) -> f64 {
        self.source_ohm
    }

    pub fn shared_supply(&self) -> bool {
        self.shared_supply
    }

    pub fn is_bypass(&self) -> bool {
        self.bypass
    }

    /// Ob das Modell gerade schläft (lange im Bypass, rechnet nicht mit).
    pub fn is_asleep(&self) -> bool {
        self.asleep
    }

    /// Weckt das Modell: Zustände leeren, die Verzögerung der Eingabe aber behalten (sie läuft im Bypass weiter
    /// und darf nicht springen), und noch kurz unhörbar mitrechnen lassen.
    fn wake(&mut self) {
        let dry: Vec<_> = self.channels.iter().map(|c| (c.dry, c.dry_pos)).collect();
        let mix = self.mix;
        self.reset();
        for (c, (d, p)) in self.channels.iter_mut().zip(dry) {
            (c.dry, c.dry_pos) = (d, p);
        }
        self.mix = mix;
        self.hold = (WAKE_HOLD_S * self.sample_rate) as u32;
    }

    /// Verstärkung, mit der das Modell dem Bypass bei [`REFERENCE_PEAK`] gleich laut gemacht wird.
    pub fn makeup_gain(&self) -> f64 {
        self.makeup
    }

    pub fn reset(&mut self) {
        self.channels.iter_mut().for_each(Channel::reset);
        self.mix = if self.bypass { 1.0 } else { 0.0 };
        self.drive_gain_now = self.drive_gain;
        self.makeup_now = self.makeup;
        self.stage_gain_now = self.stage_gain;
        self.speaker_mix_now = self.speaker_mix;
        self.warmth_now = if self.feature(Feature::WarmUp) { self.warmth } else { 1.0 };
        // Weich nachgeführte Werte starten auf ihrem Ziel (sonst zählt die Messung nach einem Schalter noch die Anlaufkurve mit)
        self.fb_t_now = self.feedback_t();
        self.presence_now = self.presence;
        self.interference.reset();
        // Ein Neubeginn im Bypass (Start der App, neuer Titel) braucht das Modell nicht: es schläft gleich
        (self.asleep, self.hold) = (self.bypass, 0);
        self.bypass_frames = if self.bypass { (SLEEP_AFTER_S * self.sample_rate) as u64 } else { 0 };
    }

    /// Statische Übertragungskennlinie ohne Filter: Eingang (±1) → Ausgang, mit
    /// Aussteuerung, ohne Lautheitsabgleich.
    pub fn static_transfer(&self, x: f64) -> f64 {
        self.chain_transfer(&self.reference, x, 1.0)
    }

    /// Kennlinie einer Kette mit dem Pegelsteller hinter der Vorstufe. `fb_factor` ist die Abweichung des
    /// Rückkopplungsteilers (1 = Nennwert).
    fn chain_transfer(&self, stages: &[Box<dyn Stage>], x: f64, fb_factor: f64) -> f64 {
        let mut v = FULL_SCALE_GRID_VOLTS * self.drive_gain * x;
        let t = self.feedback_t();
        let mut i = 0;
        while i < stages.len() {
            if i == self.pre_len {
                v *= self.boundary * self.stage_gain;
                if t > 0.0 {
                    // Endstufe im Gegenkopplungskreis: e + β·F(e) = (1 + T)·v lösen, F = Kennlinie der Endstufe
                    let amp = &stages[self.pre_len..self.speaker_start.min(stages.len())];
                    v = solve_feedback(amp, v, t, t / self.fb_open_gain * fb_factor);
                    i = self.speaker_start.min(stages.len());
                    continue;
                }
            }
            v = stages[i].static_transfer(v);
            i += 1;
        }
        if stages.len() == self.pre_len {
            v *= self.boundary * self.stage_gain;
        }
        v * self.norm
    }

    /// Wie [`TubeModel::static_transfer`], aber für die tatsächliche Kette eines Kanals
    /// (0 = links, 1 = rechts) mit ihren Bauteilabweichungen.
    pub fn static_transfer_channel(&self, channel: usize, x: f64) -> f64 {
        {
            let ch = &self.channels[channel.min(1)];
            self.chain_transfer(&ch.stages, x, ch.fb_factor)
        }
    }

    pub fn tolerance(&self) -> Tolerance {
        self.tolerance
    }

    /// RMS-Abgleich über eine Periode eines Sinus mit Spitzenwert [`REFERENCE_PEAK`].
    fn loudness_makeup(&self) -> f64 {
        const N: usize = 2048;
        let ys: Vec<f64> = (0..N)
            .map(|i| self.static_transfer(REFERENCE_PEAK * (2.0 * std::f64::consts::PI * i as f64 / N as f64).sin()))
            .collect();
        let mean = ys.iter().sum::<f64>() / N as f64;
        let rms_out = (ys.iter().map(|y| (y - mean) * (y - mean)).sum::<f64>() / N as f64).sqrt();
        let rms_in = REFERENCE_PEAK / std::f64::consts::SQRT_2;
        if rms_out > 1e-12 { rms_in / rms_out } else { 1.0 }
    }

    /// Frequenzgang des linearen Kleinsignalverhaltens in dB, bezogen auf 1 kHz.
    ///
    /// Gemessen über die Impulsantwort der Kette (Bypass aus, sehr kleiner Impuls, daher
    /// ohne Sättigung). Verändert den Zustand: danach ist das Modell zurückgesetzt.
    /// Gedacht für eine Anzeige, nicht für den Audio-Thread.
    pub fn small_signal_response_db(&mut self, freqs: &[f64]) -> Vec<f64> {
        self.small_signal_response_db_channel(0, freqs)
    }

    /// Wie [`TubeModel::small_signal_response_db`] für den Kanal `ch` (0 links, 1 rechts).
    pub fn small_signal_response_db_channel(&mut self, ch: usize, freqs: &[f64]) -> Vec<f64> {
        const N: usize = 32768;
        let was_bypass = self.bypass;
        self.bypass = false;
        // Das Netzbrummen würde die Messung des Impulses im Bass überlagern
        let (ripple, heater) = (self.feature(Feature::SupplyRipple), self.feature(Feature::HeaterHum));
        self.set_feature(Feature::SupplyRipple, false);
        self.set_feature(Feature::HeaterHum, false);
        self.reset();
        let mut buf = vec![0.0f32; N * 2];
        buf[0] = 1e-4;
        buf[1] = 1e-4;
        self.process_interleaved(&mut buf);
        self.bypass = was_bypass;
        self.set_feature(Feature::SupplyRipple, ripple);
        self.set_feature(Feature::HeaterHum, heater);
        self.reset();

        let mut re: Vec<f64> = buf.iter().skip(ch.min(1)).step_by(2).map(|&v| v as f64).collect();
        let mut im = vec![0.0; N];
        fft(&mut re, &mut im);
        let mag: Vec<f64> = (0..N / 2).map(|k| (re[k] * re[k] + im[k] * im[k]).sqrt()).collect();
        let at = |f: f64| {
            let pos = (f * N as f64 / self.sample_rate).clamp(0.0, (N / 2 - 1) as f64 - 1e-9);
            let (i, t) = (pos as usize, pos.fract());
            mag[i] * (1.0 - t) + mag[i + 1] * t
        };
        let reference = at(1000.0);
        freqs.iter().map(|&f| db(at(f) / reference)).collect()
    }

    /// Oberwellen H2 bis H9 (in dBc) und Klirrfaktor (linear, 0,01 = 1 %) für einen Sinus
    /// mit `level_dbfs` Spitzenpegel, bei der aktuellen Aussteuerung. Die Bypass-Einstellung
    /// bleibt erhalten, ist für die Messung aber aus. Verändert den Zustand (danach zurückgesetzt);
    /// gedacht für eine Anzeige, nicht für den Audio-Thread.
    pub fn harmonics_at(&mut self, level_dbfs: f64, freq: f64) -> ([f64; 8], f64) {
        const WARMUP: usize = 4096;
        const N: usize = 16384;
        let (bin, f) = coherent_frequency(freq, self.sample_rate, N);
        let amp = 10f64.powf(level_dbfs / 20.0);
        let was_bypass = self.bypass;
        self.bypass = false;
        let (ripple, heater) = (self.feature(Feature::SupplyRipple), self.feature(Feature::HeaterHum));
        self.set_feature(Feature::SupplyRipple, false);
        self.set_feature(Feature::HeaterHum, false);
        self.reset();
        let mut buf = Vec::with_capacity((WARMUP + N) * 2);
        for n in 0..WARMUP + N {
            let v = (amp * (2.0 * std::f64::consts::PI * f * n as f64 / self.sample_rate).sin()) as f32;
            buf.push(v);
            buf.push(v);
        }
        self.process_interleaved(&mut buf);
        self.bypass = was_bypass;
        self.set_feature(Feature::SupplyRipple, ripple);
        self.set_feature(Feature::HeaterHum, heater);
        self.reset();
        let y: Vec<f64> = buf[WARMUP * 2..].iter().step_by(2).map(|&v| v as f64).collect();
        let spectrum = amplitude_spectrum(&y);
        let (hs, thd) = harmonics_dbc(&spectrum, bin, 8);
        let mut out = [-200.0; 8];
        for (o, h) in out.iter_mut().zip(hs) {
            *o = h;
        }
        (out, thd)
    }

    /// Verarbeitet Stereo-Daten (L, R, L, R, …) an Ort und Stelle.
    pub fn process_interleaved(&mut self, samples: &mut [f32]) {
        let norm = self.norm;
        let factor = self.channels[0].os.factor();
        let sleep_frames = (SLEEP_AFTER_S * self.sample_rate) as u64;
        for frame in samples.chunks_exact_mut(2) {
            if self.asleep {
                if self.bypass {
                    // Nur die Verzögerung, genau wie bei voll durchgeschaltetem Bypass
                    for (c, s) in frame.iter_mut().enumerate() {
                        let ch = &mut self.channels[c];
                        let dry = ch.dry[ch.dry_pos];
                        ch.dry[ch.dry_pos] = *s as f64;
                        ch.dry_pos = (ch.dry_pos + 1) % LATENCY;
                        *s = dry as f32;
                    }
                    continue;
                }
                self.wake();
            }
            // Nach dem Aufwecken bleibt der Bypass noch kurz stehen, während das Modell einschwingt
            let target = if self.bypass || self.hold > 0 { 1.0 } else { 0.0 };
            self.hold = self.hold.saturating_sub(1);
            self.mix += (target - self.mix) * self.mix_coef;
            if self.bypass && self.mix > 1.0 - 1e-6 {
                self.bypass_frames += 1;
                if self.bypass_frames >= sleep_frames {
                    (self.asleep, self.mix) = (true, 1.0);
                }
            } else {
                self.bypass_frames = 0;
            }
            let m = self.mix;
            // Aussteuerung und Lautheitsabgleich laufen weich auf ihre Zielwerte zu (Zippern vermeiden).
            self.drive_gain_now += (self.drive_gain - self.drive_gain_now) * self.mix_coef;
            self.makeup_now += (self.makeup - self.makeup_now) * self.mix_coef;
            self.stage_gain_now += (self.stage_gain - self.stage_gain_now) * self.mix_coef;
            self.speaker_mix_now += (self.speaker_mix - self.speaker_mix_now) * self.mix_coef;
            let (input_scale, makeup) = (FULL_SCALE_GRID_VOLTS * self.drive_gain_now, self.makeup_now);
            let (pre_len, between) = (self.pre_len, self.boundary * self.stage_gain_now);
            let (speaker_start, spk_mix) = (self.speaker_start, self.speaker_mix_now);
            let warm_target = if self.features[Feature::WarmUp.index()] { self.warmth } else { 1.0 };
            self.warmth_now += (warm_target - self.warmth_now) * self.mix_coef;
            let warm_gain = self.warmth_now.max(0.0).powf(1.5);
            let mic_on = self.features[Feature::Microphonics.index()] && self.mic_amount > 0.0;
            let mic_strength = (0.5 * self.mic_amount * self.mic_amount).min(0.6);
            self.presence_now += (self.presence - self.presence_now) * self.mix_coef;
            let pres_p = PRESENCE_DEPTH * self.presence_now;
            let fb_target = self.feedback_t();
            self.fb_t_now += (fb_target - self.fb_t_now) * self.mix_coef;
            let (fb_t, fb_open) = (if self.fb_t_now < 1e-6 && fb_target == 0.0 { 0.0 } else { self.fb_t_now }, if self.fb_open_gain.abs() < 1e-9 { 1.0 } else { self.fb_open_gain });
            let noise = if self.interference.is_active() { self.interference.next() } else { [0.0; 2] };
            for (c, s) in frame.iter_mut().enumerate() {
                let x = *s as f64;
                let ch = &mut self.channels[c];

                let up = ch.os.upsample(x);
                let mut shaped = [0.0; MAX_FACTOR];
                // Mikrofonie: gefilterter Schall der Box als zusätzliche Gitterspannung der Eingangsröhre
                let mic = if mic_on { mic_strength * ch.mic_k * FULL_SCALE_GRID_VOLTS * ch.mic_y } else { 0.0 };
                for (o, u) in shaped.iter_mut().zip(up).take(factor) {
                    let mut v = input_scale * u + mic;
                    let (pre, post) = ch.stages.split_at_mut(pre_len);
                    for stage in pre.iter_mut() {
                        v = stage.process(v);
                    }
                    v *= between;
                    // Die Lautsprecherstufen laufen immer mit, damit ihr Zustand beim Blenden nicht springt.
                    let (amp, spk) = post.split_at_mut(speaker_start - pre_len);
                    if fb_t > 0.0 {
                        // Gegenkopplung ohne Verzögerung: e + β·Endstufe(e) = (1 + T)·v, Endstufe über `peek` (Zustand bleibt)
                        let beta = fb_t / fb_open * ch.fb_factor;
                        let target = (1.0 + fb_t) * v;
                        // Presence: im Rückkopplungszweig F(x) = (1−p)·x + p·Tiefpass(x). Tiefpass-Ausgang: (1−c)·z + c·x;
                        // F ist also linear in x mit Anteil `fa` und Zustand `fz` (keine Verzögerung in der Schleife).
                        let c = ch.pres_c;
                        let (fa, fz) = (1.0 - pres_p + pres_p * c, pres_p * (1.0 - c) * ch.pres_z);
                        let mut e = ch.fb_e;
                        for _ in 0..4 {
                            let out = |e: f64| fa * amp.iter().fold(e, |x, s| s.peek(x)) + fz;
                            let h = 1e-4 * (1.0 + e.abs());
                            let y0 = out(e);
                            let g = e + beta * y0 - target;
                            if g.abs() < 1e-9 * (1.0 + target.abs()) {
                                break;
                            }
                            let slope = ((out(e + h) - y0) / h * beta).max(0.0);
                            e -= g / (1.0 + slope);
                        }
                        ch.fb_e = e;
                        v = e;
                        for stage in amp.iter_mut() {
                            v = stage.process(v);
                        }
                        ch.pres_z = (1.0 - c) * ch.pres_z + c * v;
                    } else {
                        ch.fb_e = v;
                        for stage in amp.iter_mut() {
                            v = stage.process(v);
                        }
                    }
                    let before = v;
                    for stage in spk.iter_mut() {
                        v = stage.process(v);
                    }
                    *o = (before + (v - before) * spk_mix) * norm;
                }
                let w0 = ch.os.downsample(shaped) * makeup * warm_gain;
                ch.mic_y = if mic_on { ch.mic.process(w0) } else { 0.0 };
                let wet = w0 + noise[c];

                let dry = ch.dry[ch.dry_pos];
                ch.dry[ch.dry_pos] = x;
                ch.dry_pos = (ch.dry_pos + 1) % LATENCY;

                *s = (m * dry + (1.0 - m) * wet) as f32;
            }
        }
    }
}

/// Kennlinie der Endstufe `amp` im Gegenkopplungskreis: löst `e + β·F(e) = (1 + T)·u` nach `e`
/// (Newton mit Schrittbegrenzung; die linke Seite steigt mit mindestens Steigung 1, weil β·F′ ≥ 0)
/// und gibt `F(e)` zurück.
fn solve_feedback(amp: &[Box<dyn Stage>], u: f64, t: f64, beta: f64) -> f64 {
    let f = |e: f64| amp.iter().fold(e, |v, s| s.static_transfer(v));
    let target = (1.0 + t) * u;
    let mut e = u;
    for _ in 0..60 {
        let h = 1e-6 * (1.0 + e.abs());
        let slope = (((f(e + h) - f(e - h)) / (2.0 * h)) * beta).max(0.0);
        let g = e + beta * f(e) - target;
        let step = (g / (1.0 + slope.max(0.0))).clamp(-(1.0 + e.abs()), 1.0 + e.abs());
        e -= step;
        if step.abs() < 1e-10 * (1.0 + e.abs()) {
            break;
        }
    }
    f(e)
}

#[cfg(test)]
mod tests {
    use super::*;
    use crate::analysis::{amplitude_spectrum, coherent_frequency, db, harmonics_dbc};
    use std::f64::consts::PI;

    const FS: f64 = 48000.0;
    const N: usize = 65536;
    const WARMUP: usize = 24000;

    fn sine(target: f64, level_db: f64, len: usize) -> (Vec<f64>, usize) {
        let (bin, f) = coherent_frequency(target, FS, N);
        let amp = 10f64.powf(level_db / 20.0);
        ((0..len).map(|n| amp * (2.0 * PI * f * n as f64 / FS).sin()).collect(), bin)
    }

    fn run(model: &mut TubeModel, x: &[f64]) -> Vec<f64> {
        let mut buf: Vec<f32> = x.iter().flat_map(|&v| [v as f32, v as f32]).collect();
        model.process_interleaved(&mut buf);
        buf.chunks_exact(2).map(|f| f[0] as f64).collect()
    }

    fn model(drive: f64) -> TubeModel {
        let mut m = TubeModel::new(FS as f32);
        // Diese Tests prüfen die Röhrenkette; Heizungsbrummen und Mikrofonie haben eigene Tests.
        m.set_feature(Feature::HeaterHum, false);
        m.set_feature(Feature::Microphonics, false);
        m.set_drive_db(drive);
        m
    }

    fn spectrum_of(drive: f64, freq: f64, level: f64) -> (Vec<f64>, usize) {
        let mut m = model(drive);
        let (x, bin) = sine(freq, level, WARMUP + N);
        let y = run(&mut m, &x);
        (amplitude_spectrum(&y[WARMUP..]), bin)
    }

    #[test]
    fn one_khz_sine_shows_triode_harmonics() {
        // Single-Ended-Triode: zweite Oberwelle dominiert, höhere fallen schnell ab.
        let (s, bin) = spectrum_of(0.0, 1000.0, -12.0);
        let (h, _) = harmonics_dbc(&s, bin, 6);
        assert!(h[0] > -36.0 && h[0] < -24.0, "H2 {} dBc", h[0]);
        assert!(h[0] - h[1] > 20.0, "H2 {} gegen H3 {}", h[0], h[1]);
        assert!(h[1] > h[2] + 20.0, "H3 soll deutlich über H4 liegen: {h:?}");
        assert!(h[2] < -80.0 && h[3] < -80.0, "höhere Oberwellen sollen sehr klein sein: {h:?}");
    }

    #[test]
    fn harmonic_levels_follow_the_expected_slopes() {
        // Quadratischer Anteil: H2 steigt 1 dB je dB Pegel; kubischer Anteil: H3 2 dB je dB.
        let (a, bin) = spectrum_of(0.0, 1000.0, -30.0);
        let (b, _) = spectrum_of(0.0, 1000.0, -18.0);
        let (ha, _) = harmonics_dbc(&a, bin, 3);
        let (hb, _) = harmonics_dbc(&b, bin, 3);
        assert!(((hb[0] - ha[0]) - 12.0).abs() < 1.0, "H2 Steigung {}", hb[0] - ha[0]);
        assert!(((hb[1] - ha[1]) - 24.0).abs() < 2.0, "H3 Steigung {}", hb[1] - ha[1]);
    }

    #[test]
    fn small_signals_stay_clean() {
        let (s, bin) = spectrum_of(0.0, 1000.0, -60.0);
        let (h, _) = harmonics_dbc(&s, bin, 6);
        assert!(h[0] < -60.0, "H2 {} dBc bei -60 dBFS", h[0]);
    }

    #[test]
    fn silence_stays_silent_without_dc() {
        let mut m = model(6.0);
        let y = run(&mut m, &vec![0.0; 30000]);
        assert!(y[20000..].iter().all(|v| v.abs() < 1e-6));
    }

    #[test]
    fn frequency_response_is_a_bandpass() {
        let gain = |f: f64| {
            let (s, bin) = spectrum_of(0.0, f, -40.0);
            db(s[bin]) + 40.0
        };
        assert!(gain(1000.0).abs() < 0.2, "1 kHz: {}", gain(1000.0));
        assert!(gain(20.0) < -4.0 && gain(20.0) > -12.0, "20 Hz: {}", gain(20.0));
        assert!(gain(10.0) < -15.0, "10 Hz: {}", gain(10.0));
        // leichte Resonanz des Übertragers (Güte 0,8) hebt die Höhen knapp unter der Grenze etwas an
        assert!(gain(20000.0) < 1.0 && gain(20000.0) > -2.0, "20 kHz: {}", gain(20000.0));
    }

    #[test]
    fn loudness_is_matched_to_bypass() {
        for drive in [-6.0, 0.0, 12.0] {
            let mut m = model(drive);
            let (x, _) = sine(1000.0, db_to_peak(REFERENCE_PEAK), WARMUP + N);
            let y = run(&mut m, &x);
            let rms = |v: &[f64]| (v.iter().map(|a| a * a).sum::<f64>() / v.len() as f64).sqrt();
            let diff = 20.0 * (rms(&y[WARMUP..]) / rms(&x[WARMUP..])).log10();
            assert!(diff.abs() < 0.3, "Aussteuerung {drive} dB: {diff} dB Lautheitsunterschied");
        }
    }

    fn db_to_peak(peak: f64) -> f64 {
        20.0 * peak.log10()
    }

    #[test]
    fn bypass_is_the_input_delayed_by_the_model_latency() {
        let mut m = model(6.0);
        m.set_bypass(true);
        m.reset();
        let (x, _) = sine(1000.0, -6.0, 20000);
        let y = run(&mut m, &x);
        for n in LATENCY_SAMPLES..x.len() {
            assert!((y[n] - x[n - LATENCY_SAMPLES]).abs() < 1e-6, "Abweichung bei {n}");
        }
    }

    #[test]
    fn model_and_bypass_are_time_aligned() {
        // Bei sehr kleinem Pegel ist das Modell fast linear: es muss deckungsgleich zum Bypass liegen.
        let (x, _) = sine(1000.0, -50.0, WARMUP + 8192);
        let mut a = model(0.0);
        let wet = run(&mut a, &x);
        let mut b = model(0.0);
        b.set_bypass(true);
        b.reset();
        let dry = run(&mut b, &x);
        let rms = |v: &[f64]| (v.iter().map(|a| a * a).sum::<f64>() / v.len() as f64).sqrt();
        let diff: Vec<f64> = wet[WARMUP..].iter().zip(&dry[WARMUP..]).map(|(a, b)| a - b).collect();
        assert!(rms(&diff) / rms(&dry[WARMUP..]) < 0.05, "relative Abweichung {}", rms(&diff) / rms(&dry[WARMUP..]));
    }

    #[test]
    fn switching_bypass_makes_no_click() {
        let mut m = model(6.0);
        let (x, _) = sine(500.0, -12.0, 40000);
        let mut out = Vec::new();
        for (i, chunk) in x.chunks(1000).enumerate() {
            m.set_bypass(i % 8 >= 4);
            out.extend(run(&mut m, chunk));
        }
        let max_step = out.windows(2).map(|w| (w[1] - w[0]).abs()).fold(0.0, f64::max);
        let normal = 2.0 * PI * 500.0 / FS * 10f64.powf(-12.0 / 20.0);
        assert!(max_step < 2.0 * normal, "Sprung {max_step} gegen normal {normal}");
    }

    /// Nach zehn Sekunden Bypass schläft das Modell; der Ton läuft unverändert weiter, beim Zurückschalten kommt die
    /// Röhre ohne Knacken und mit demselben Klang wie ein Modell, das nie geschlafen hat.
    #[test]
    fn a_long_bypass_puts_the_model_to_sleep_and_it_wakes_without_a_click() {
        let secs = |s: f64| (s * FS) as usize;
        let mut m = model(6.0);
        let mut awake = model(6.0);
        let (x, _) = sine(500.0, -12.0, secs(12.0) + secs(1.0));
        m.set_bypass(true);
        let first = run(&mut m, &x[..secs(9.0)]);
        assert!(!m.is_asleep(), "nach 9 s noch wach (kurze Pausen bleiben warm)");
        let second = run(&mut m, &x[secs(9.0)..secs(12.0)]);
        assert!(m.is_asleep());
        // Schlafend: derselbe Ton wie im Bypass, nur um die Latenz verzögert, ohne Sprung am Übergang
        let both: Vec<f64> = first.iter().chain(&second).copied().collect();
        for n in secs(9.0) - 100..secs(12.0) {
            assert!((both[n] - x[n - LATENCY_SAMPLES]).abs() < 1e-6, "Abweichung bei {n}");
        }
        // Aufwecken
        m.set_bypass(false);
        let woken = run(&mut m, &x[secs(12.0)..]);
        let max_step = woken.windows(2).map(|w| (w[1] - w[0]).abs()).fold(0.0, f64::max);
        let normal = 2.0 * PI * 500.0 / FS * 10f64.powf(-12.0 / 20.0);
        assert!(max_step < 2.0 * normal, "Sprung {max_step} gegen normal {normal}");
        assert!(!m.is_asleep());
        // Nach dem Einschwingen derselbe Pegel wie bei einem Modell, das nie im Bypass war
        let reference = run(&mut awake, &x[secs(12.0)..]);
        let rms = |v: &[f64]| (v.iter().map(|a| a * a).sum::<f64>() / v.len() as f64).sqrt();
        let tail = secs(0.5)..secs(1.0);
        let (a, b) = (rms(&woken[tail.clone()]), rms(&reference[tail]));
        assert!((a / b - 1.0).abs() < 0.03, "Pegel {a} gegen {b}");
    }

    /// Kurzes Umschalten (unter zehn Sekunden) lässt das Modell wach und verhält sich wie vorher.
    #[test]
    fn short_bypass_never_sleeps() {
        let mut m = model(6.0);
        let (x, _) = sine(500.0, -12.0, 60000);
        for (i, chunk) in x.chunks(1000).enumerate() {
            m.set_bypass(i % 8 >= 4);
            run(&mut m, chunk);
            assert!(!m.is_asleep());
        }
        // Ein Neubeginn (reset, etwa ein neuer Titel oder der Start der App): im Bypass schläft das Modell gleich,
        // sonst bleibt es wach
        m.set_bypass(true);
        m.reset();
        assert!(m.is_asleep());
        m.set_bypass(false);
        m.reset();
        assert!(!m.is_asleep());
    }

    #[test]
    fn oversampling_suppresses_aliasing() {
        let (x, bin) = sine(15000.0, -6.0, WARMUP + N);
        let mut m = model(12.0);
        let y = run(&mut m, &x);
        let with_os = amplitude_spectrum(&y[WARMUP..]);
        let mut naive = amplitude_spectrum(&x[WARMUP..].iter().map(|&v| m.static_transfer(v)).collect::<Vec<_>>());
        naive[0] = 0.0;
        let worst = |s: &[f64]| {
            s.iter().enumerate().skip(1).filter(|(k, _)| k % bin != 0).fold(0.0f64, |a, (_, &v)| a.max(v)) / s[bin]
        };
        let (n, o) = (db(worst(&naive)), db(worst(&with_os)));
        assert!(o < n - 30.0, "Alias ohne {n} dBc, mit Oversampling {o} dBc");
    }

    #[test]
    fn channels_are_independent() {
        let mut m = model(6.0);
        let mut buf = Vec::new();
        for n in 0..20000 {
            buf.push(0.0f32);
            buf.push((0.3 * (2.0 * PI * 440.0 * n as f64 / FS).sin()) as f32);
        }
        m.process_interleaved(&mut buf);
        assert!(buf.chunks_exact(2).all(|f| f[0] == 0.0), "linker Kanal muss still bleiben");
        assert!(buf.chunks_exact(2).any(|f| f[1].abs() > 0.1));
    }
}

#[cfg(test)]
mod response_tests {
    use super::*;

    #[test]
    fn response_curve_matches_the_measured_bandpass() {
        let mut m = TubeModel::new(48000.0);
        let freqs = [10.0, 20.0, 100.0, 1000.0, 10000.0, 20000.0];
        let r = m.small_signal_response_db(&freqs);
        assert!(r[3].abs() < 1e-9, "1 kHz ist die Bezugsfrequenz: {}", r[3]);
        // gleiche Größenordnung wie die Sinus-Messung (20 Hz: etwa -7 dB, 20 kHz: etwa -0,7 dB)
        assert!(r[1] < -4.0 && r[1] > -12.0, "20 Hz: {}", r[1]);
        assert!(r[0] < r[1] - 6.0, "10 Hz fällt weiter: {} {}", r[0], r[1]);
        assert!(r[5] < 1.0 && r[5] > -2.0, "20 kHz: {}", r[5]);
        assert!(r[2].abs() < 0.5, "100 Hz: {}", r[2]);
    }

    #[test]
    fn harmonics_at_matches_the_known_triode_spectrum() {
        let mut m = TubeModel::new(48000.0);
        let (h, thd) = m.harmonics_at(-12.0, 1000.0);
        // gleiche Größenordnung wie die CLI-Messung: H2 etwa -30 dBc, H3 etwa -57 dBc
        assert!((h[0] + 30.6).abs() < 1.5, "H2 {}", h[0]);
        assert!((h[1] + 57.0).abs() < 3.0, "H3 {}", h[1]);
        assert!((thd - 0.0297).abs() < 0.004, "THD {thd}");
        m.set_bypass(true);
        let _ = m.harmonics_at(-12.0, 1000.0);
        assert!(m.is_bypass());
    }

    #[test]
    fn measuring_the_response_leaves_the_model_usable() {
        let mut m = TubeModel::new(48000.0);
        m.set_bypass(true);
        let _ = m.small_signal_response_db(&[1000.0]);
        assert!(m.is_bypass(), "Bypass-Zustand muss erhalten bleiben");
        let mut buf = vec![0.0f32; 400];
        m.process_interleaved(&mut buf);
        assert!(buf.iter().all(|v| *v == 0.0), "nach dem Zurücksetzen bleibt Stille still");
    }
}
