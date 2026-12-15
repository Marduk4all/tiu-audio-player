//! Katalog aus Röhren und Schaltungen. Alles ist Daten (TOML) und lässt sich
//! ohne Neukompilieren erweitern.
//!
//! Ein Verstärker besteht aus zwei Steckplätzen: **Vorstufe** und **Endstufe**
//! (Ausgangsübertrager). Jeder Steckplatz ist eine Liste von Stufen.

use std::collections::HashMap;
use std::path::Path;
use std::sync::Arc;

use serde::Deserialize;

use crate::supply::SupplyChainParams;
use crate::stage::{
    Attenuator, CathodeFollower, CommonCathode, CoreSaturation, CouplingCap, FollowerTable, GridLimit, MillerInput, Stage, Transformer,
};
use crate::phase::{PhaseInverter, PhaseKind, PhaseParams};
use crate::power::{PentodeParams, PentodeTube, PowerCurve, PushPull, SingleEnded};
use crate::speaker::{Crossover, SpeakerLoad, SpeakerParams};
use crate::tolerance::Jitter;
use crate::triode::{StageParams, TriodeStage, UG_MAX};
use crate::tube::{KorenParams, Tube};

/// Phasenumkehrstufe vor dem Gegentakt (`kind` = `split_load` oder `long_tailed`), aus Röhre und Widerständen gelöst.
#[derive(Debug, Clone, PartialEq, Deserialize)]
pub struct PhaseSpec {
    pub kind: String,
    pub tube: String,
    pub supply: f64,
    /// Anodenwiderstand in Ω.
    pub plate_ohm: f64,
    /// Kathodyn: Kathodenwiderstand in Ω.
    #[serde(default)]
    pub cathode_ohm: f64,
    /// Differenzstufe: gemeinsamer Kathodenwiderstand in Ω und Betrag der negativen Fußpunktspannung in V.
    #[serde(default)]
    pub tail_ohm: f64,
    #[serde(default)]
    pub tail_supply: f64,
    /// Ruhestrom je Röhre in mA.
    pub quiescent_ma: f64,
}

/// Eine Stufe im Signalweg, wie sie in den Preset-Dateien steht.
#[derive(Debug, Clone, PartialEq, Deserialize)]
#[serde(tag = "type", rename_all = "snake_case")]
pub enum StageSpec {
    CommonCathode {
        tube: String,
        supply: f64,
        load: f64,
        bias: f64,
        /// Obere Grenze der Gitterspannung (Gitterstrom) in Volt.
        #[serde(default = "default_grid_limit_v")]
        grid_limit_v: f64,
        /// Breite der weichen Gitterbegrenzung in Volt; 0 schaltet sie ab.
        #[serde(default = "default_grid_limit_soft")]
        grid_limit_soft: f64,
        /// Kathodenkondensator in µF; 0 = Kathode fest (kein wandernder Arbeitspunkt).
        #[serde(default)]
        cathode_cap_uf: f64,
        /// Brummspannung der Wechselstromheizung, auf das Gitter bezogen, in µV (Spitze); 0 = keine.
        #[serde(default)]
        heater_hum_uv: f64,
        /// Eingangsnetzwerk: Quellwiderstand (Ω) und Röhrenkapazitäten (pF, Gitter–Kathode und Gitter–Anode);
        /// 0 schaltet den Tiefpass aus. Werte typisch nach Datenblatt, nicht gegen eines geprüft.
        #[serde(default)]
        source_ohm: f64,
        #[serde(default)]
        cgk_pf: f64,
        #[serde(default)]
        cga_pf: f64,
    },
    /// Eintakt-Endstufe mit einer Pentode und Übertrager als Last.
    SingleEndedPower {
        tube: String,
        supply: f64,
        /// Schirmgitterspannung; 0 bedeutet: gleich der Betriebsspannung.
        #[serde(default)]
        screen: f64,
        /// Lastwiderstand der Anode in Ohm (vom Übertrager transformiert).
        load: f64,
        quiescent_ma: f64,
        #[serde(default = "default_power_limit_v")]
        grid_limit_v: f64,
        #[serde(default = "default_power_limit_soft")]
        grid_limit_soft: f64,
        /// Kathodenkondensator in µF; 0 = Kathode fest.
        #[serde(default)]
        cathode_cap_uf: f64,
        /// Innenwiderstand des Netzteils in Ω und Ladekondensator in µF (Sag); 0 = steife Spannung.
        #[serde(default)]
        supply_ohm: f64,
        #[serde(default)]
        supply_cap_uf: f64,
        /// Netzteil aus einzelnen Bauteilen; ersetzt `supply_ohm` und `supply_cap_uf`.
        #[serde(default)]
        supply_chain: Option<SupplySpec>,
        /// Eingangsnetzwerk: Quellwiderstand (Ω) und Röhrenkapazitäten (pF, Gitter–Kathode und Gitter–Anode);
        /// 0 schaltet den Tiefpass aus. Werte typisch nach Datenblatt, nicht gegen eines geprüft.
        #[serde(default)]
        source_ohm: f64,
        #[serde(default)]
        cgk_pf: f64,
        #[serde(default)]
        cga_pf: f64,
    },
    /// Gegentakt-Endstufe mit zwei Pentoden; `load` ist die Last von Anode zu Anode.
    PushPullPower {
        tube: String,
        supply: f64,
        #[serde(default)]
        screen: f64,
        load: f64,
        /// Ruhestrom je Röhre in mA.
        quiescent_ma: f64,
        /// Unsymmetrie der zweiten Röhre (relativer Unterschied der Steilheit); 0 = ideales Paar.
        #[serde(default = "default_imbalance")]
        imbalance: f64,
        #[serde(default = "default_power_limit_v")]
        grid_limit_v: f64,
        #[serde(default = "default_power_limit_soft")]
        grid_limit_soft: f64,
        /// Innenwiderstand des Netzteils in Ω und Ladekondensator in µF (Sag); 0 = steife Spannung.
        #[serde(default)]
        supply_ohm: f64,
        #[serde(default)]
        supply_cap_uf: f64,
        /// Netzteil aus einzelnen Bauteilen; ersetzt `supply_ohm` und `supply_cap_uf`.
        #[serde(default)]
        supply_chain: Option<SupplySpec>,
        /// Echte Phasenumkehrstufe vor den Endröhren; ohne Angabe ideale gegenphasige Ansteuerung.
        #[serde(default)]
        phase_inverter: Option<PhaseSpec>,
        /// Eingangsnetzwerk: Quellwiderstand (Ω) und Röhrenkapazitäten (pF, Gitter–Kathode und Gitter–Anode);
        /// 0 schaltet den Tiefpass aus. Werte typisch nach Datenblatt, nicht gegen eines geprüft.
        #[serde(default)]
        source_ohm: f64,
        #[serde(default)]
        cgk_pf: f64,
        #[serde(default)]
        cga_pf: f64,
    },
    CathodeFollower {
        tube: String,
        supply: f64,
        cathode_resistor: f64,
        grid_dc: f64,
        /// Eingangsnetzwerk: Quellwiderstand (Ω) und Röhrenkapazitäten (pF, Gitter–Kathode und Gitter–Anode);
        /// 0 schaltet den Tiefpass aus. Werte typisch nach Datenblatt, nicht gegen eines geprüft.
        #[serde(default)]
        source_ohm: f64,
        #[serde(default)]
        cgk_pf: f64,
        #[serde(default)]
        cga_pf: f64,
    },
    Attenuator { db: f64 },
    CouplingCap { corner_hz: f64 },
    /// Ausgangsübertrager. `high_q`: Güte der oberen Resonanz (0 = 0,707, glatter Abfall).
    /// `sat_hz` und `swing_v` schalten die Kernsättigung ein (siehe `CoreSaturation`), `dc_bias`
    /// ist die Vormagnetisierung beim Eintakt (0 bis 0,9 der Sättigungsgrenze).
    Transformer {
        low_hz: f64,
        high_hz: f64,
        #[serde(default)]
        high_q: f64,
        #[serde(default)]
        sat_hz: f64,
        #[serde(default)]
        swing_v: f64,
        #[serde(default)]
        dc_bias: f64,
    },
    /// Lautsprecher als Last; wirkt zusammen mit dem Ausgangswiderstand der Endstufe.
    Speaker {
        re: f64,
        le_mh: f64,
        fs_hz: f64,
        qms: f64,
        zmax: f64,
        /// Zweiwege-Weiche; ohne sie hängt der Treiber direkt am Kabel.
        #[serde(default)]
        crossover: Option<CrossoverSpec>,
    },
}

/// Weiche eines Lautsprecher-Presets (siehe [`crate::speaker::Crossover`]).
#[derive(Debug, Clone, Copy, PartialEq, Deserialize)]
#[serde(deny_unknown_fields)]
pub struct CrossoverSpec {
    pub woofer_series_mh: f64,
    pub woofer_shunt_uf: f64,
    pub tweeter_re: f64,
    #[serde(default)]
    pub tweeter_le_uh: f64,
    pub tweeter_series_uf: f64,
    pub tweeter_shunt_mh: f64,
}

/// Eingangsnetzwerk der Stufe: (Quellwiderstand in Ω, Cgk in pF, Cga in pF, Kathodenfolger?).
fn input_network(s: &StageSpec) -> Option<(f64, f64, f64, bool)> {
    match s {
        StageSpec::CommonCathode { source_ohm, cgk_pf, cga_pf, .. }
        | StageSpec::SingleEndedPower { source_ohm, cgk_pf, cga_pf, .. }
        | StageSpec::PushPullPower { source_ohm, cgk_pf, cga_pf, .. } => Some((*source_ohm, *cgk_pf, *cga_pf, false)),
        StageSpec::CathodeFollower { source_ohm, cgk_pf, cga_pf, .. } => Some((*source_ohm, *cgk_pf, *cga_pf, true)),
        _ => None,
    }
}

fn default_power_limit_v() -> f64 {
    0.0
}

fn default_power_limit_soft() -> f64 {
    0.5
}

fn default_imbalance() -> f64 {
    0.02
}

fn default_grid_limit_v() -> f64 {
    0.6
}

fn default_grid_limit_soft() -> f64 {
    0.35
}

/// Netzteil einer Endstufe aus Bauteilen (siehe [`crate::supply`]).
#[derive(Debug, Clone, PartialEq, Deserialize)]
pub struct SupplySpec {
    /// "tube" (Röhrengleichrichter) oder "diode".
    pub rectifier: String,
    /// Spannungsabfall am Gleichrichter beim Ruhestrom in V.
    pub rectifier_drop_v: f64,
    /// Widerstand der Hochspannungswicklung in Ω.
    #[serde(default)]
    pub winding_ohm: f64,
    /// Ladekondensator in µF.
    pub reservoir_uf: f64,
    /// Siebwiderstand oder Gleichstromwiderstand der Drossel in Ω.
    #[serde(default)]
    pub filter_ohm: f64,
    /// Induktivität der Drossel in H; 0 oder fehlend = Siebwiderstand.
    #[serde(default)]
    pub filter_henry: f64,
    /// Kondensator hinter dem Siebglied in µF.
    pub filter_uf: f64,
    /// Anteil der Brummspannung auf der Betriebsspannung, der am Ausgang erscheint.
    #[serde(default = "default_ripple_coupling")]
    pub ripple_coupling: f64,
}

fn default_ripple_coupling() -> f64 {
    0.02
}

/// Ein Steckplatz-Inhalt: benannte Liste von Stufen.
#[derive(Debug, Clone, PartialEq, Deserialize)]
pub struct SectionSpec {
    pub name: String,
    #[serde(default)]
    pub description: String,
    /// Ausgangswiderstand der Endstufe in Ohm (nur bei Endstufen; Eintakt-Röhren 2 bis 5 Ω, Transistor unter 0,1 Ω).
    #[serde(default)]
    pub output_resistance: f64,
    /// Gegenkopplung der Endstufe in dB (20·log10(1 + Schleifenverstärkung)); 0 = keine. Nur bei Endstufen.
    #[serde(default)]
    pub feedback_db: f64,
    /// Voreingestellter Eingangspegel der Vorstufe in dB (nur bei Vorstufen), damit Musik bei
    /// Normalpegel noch sauber bleibt und die Sättigung erst über dem Regler kommt.
    #[serde(default)]
    pub default_drive_db: f64,
    #[serde(default)]
    pub stage: Vec<StageSpec>,
}

#[derive(Deserialize)]
struct TubeFile {
    tube: Vec<TubeEntry>,
}

#[derive(Deserialize)]
struct TubeEntry {
    name: String,
    model: String,
    #[serde(default)]
    note: String,
    #[serde(default)]
    mu: f64,
    #[serde(default)]
    ex: f64,
    #[serde(default)]
    kg1: f64,
    #[serde(default)]
    kg2: f64,
    #[serde(default)]
    kp: f64,
    #[serde(default)]
    kvb: f64,
}

#[derive(Clone, Copy, PartialEq, Eq, Debug)]
pub enum Slot {
    Preamp,
    Output,
    Speaker,
}

#[derive(Clone)]
pub struct Catalog {
    tubes: HashMap<String, Arc<dyn Tube>>,
    koren: HashMap<String, KorenParams>,
    pentodes: HashMap<String, PentodeParams>,
    tube_notes: Vec<(String, String)>,
    preamps: Vec<SectionSpec>,
    outputs: Vec<SectionSpec>,
    speakers: Vec<SectionSpec>,
}

macro_rules! builtin {
    ($path:literal) => {
        include_str!(concat!("../presets/", $path))
    };
}

impl Catalog {
    pub fn empty() -> Self {
        Self { tubes: HashMap::new(), koren: HashMap::new(), pentodes: HashMap::new(), tube_notes: Vec::new(), preamps: Vec::new(), outputs: Vec::new(), speakers: Vec::new() }
    }

    /// Mitgelieferte Röhren und Schaltungen.
    pub fn builtin() -> Self {
        let mut c = Self::empty();
        c.add_tubes(builtin!("tubes.toml")).expect("tubes.toml");
        for text in [
            builtin!("preamp/ecc83_single.toml"),
            builtin!("preamp/ecc82_single.toml"),
            builtin!("preamp/ecc81_single.toml"),
            builtin!("preamp/ecc83_double.toml"),
            builtin!("preamp/ecc83_follower.toml"),
        ] {
            c.add_section(Slot::Preamp, text).expect("preamp preset");
        }
        for text in [
            builtin!("output/transformer_full.toml"),
            builtin!("output/transformer_small.toml"),
            builtin!("output/direct.toml"),
            builtin!("output/el34_single_ended.toml"),
            builtin!("output/el34_push_pull.toml"),
            builtin!("output/el34_push_pull_matched.toml"),
            builtin!("output/el34_push_pull_ab.toml"),
        ] {
            c.add_section(Slot::Output, text).expect("output preset");
        }
        for text in [
            builtin!("speaker/ideal.toml"),
            builtin!("speaker/bookshelf.toml"),
            builtin!("speaker/fullrange.toml"),
            builtin!("speaker/floorstander.toml"),
            builtin!("speaker/two_way.toml"),
        ] {
            c.add_section(Slot::Speaker, text).expect("speaker preset");
        }
        c
    }

    /// Liest zusätzliche Dateien aus einem Ordner: `tubes.toml`, `preamp/*.toml`, `output/*.toml`.
    /// Gleichnamige Einträge ersetzen die mitgelieferten.
    pub fn add_dir(&mut self, dir: &Path) -> Result<(), String> {
        let read = |p: &Path| std::fs::read_to_string(p).map_err(|e| format!("{}: {e}", p.display()));
        let tubes = dir.join("tubes.toml");
        if tubes.is_file() {
            self.add_tubes(&read(&tubes)?).map_err(|e| format!("{}: {e}", tubes.display()))?;
        }
        for (sub, slot) in [("preamp", Slot::Preamp), ("output", Slot::Output), ("speaker", Slot::Speaker)] {
            let Ok(entries) = std::fs::read_dir(dir.join(sub)) else { continue };
            let mut files: Vec<_> = entries.flatten().map(|e| e.path()).collect();
            files.sort();
            for path in files.into_iter().filter(|p| p.extension().is_some_and(|e| e == "toml")) {
                self.add_section(slot, &read(&path)?).map_err(|e| format!("{}: {e}", path.display()))?;
            }
        }
        Ok(())
    }

    pub fn add_tubes(&mut self, text: &str) -> Result<(), String> {
        let file: TubeFile = toml::from_str(text).map_err(|e| e.to_string())?;
        for t in file.tube {
            let tube: Arc<dyn Tube> = match t.model.as_str() {
                "koren_triode" => {
                    if t.mu <= 0.0 || t.ex <= 0.0 || t.kg1 <= 0.0 || t.kp <= 0.0 || t.kvb <= 0.0 {
                        return Err(format!("Röhre {}: mu, ex, kg1, kp und kvb müssen größer als 0 sein", t.name));
                    }
                    let p = KorenParams { mu: t.mu, ex: t.ex, kg1: t.kg1, kp: t.kp, kvb: t.kvb };
                    self.koren.insert(t.name.clone(), p);
                    Arc::new(p)
                }
                "koren_pentode" => {
                    if [t.mu, t.ex, t.kg1, t.kg2, t.kp, t.kvb].iter().any(|v| !(*v > 0.0)) {
                        return Err(format!("Röhre {}: mu, ex, kg1, kg2, kp und kvb müssen größer als 0 sein", t.name));
                    }
                    self.pentodes.insert(t.name.clone(), PentodeParams { mu: t.mu, ex: t.ex, kg1: t.kg1, kg2: t.kg2, kp: t.kp, kvb: t.kvb });
                    self.tube_notes.retain(|(n, _)| *n != t.name);
                    self.tube_notes.push((t.name.clone(), t.note));
                    continue;
                }
                other => return Err(format!("Röhre {}: unbekanntes Modell \"{other}\"", t.name)),
            };
            self.tube_notes.retain(|(n, _)| *n != t.name);
            self.tube_notes.push((t.name.clone(), t.note));
            self.tubes.insert(t.name, tube);
        }
        Ok(())
    }

    pub fn add_section(&mut self, slot: Slot, text: &str) -> Result<(), String> {
        let spec: SectionSpec = toml::from_str(text).map_err(|e| e.to_string())?;
        let list = match slot {
            Slot::Preamp => &mut self.preamps,
            Slot::Output => &mut self.outputs,
            Slot::Speaker => &mut self.speakers,
        };
        match list.iter_mut().find(|s| s.name == spec.name) {
            Some(existing) => *existing = spec,
            None => list.push(spec),
        }
        Ok(())
    }

    pub fn sections(&self, slot: Slot) -> &[SectionSpec] {
        match slot {
            Slot::Preamp => &self.preamps,
            Slot::Output => &self.outputs,
            Slot::Speaker => &self.speakers,
        }
    }

    pub fn section(&self, slot: Slot, name: &str) -> Option<&SectionSpec> {
        self.sections(slot).iter().find(|s| s.name == name)
    }

    pub fn tube_names(&self) -> Vec<&str> {
        self.tube_notes.iter().map(|(n, _)| n.as_str()).collect()
    }

    /// Koren-Parameter einer Röhre (für die Bauteilstreuung); `None` bei unbekannten Röhren.
    pub fn tube_params(&self, name: &str) -> Option<KorenParams> {
        self.koren.get(name).copied()
    }

    /// Pentodenparameter einer Röhre.
    pub fn pentode(&self, name: &str) -> Result<PentodeParams, String> {
        self.pentodes.get(name).copied().ok_or_else(|| format!("Unbekannte Pentode \"{name}\""))
    }

    pub fn tube(&self, name: &str) -> Result<Arc<dyn Tube>, String> {
        self.tubes.get(name).cloned().ok_or_else(|| format!("Unbekannte Röhre \"{name}\""))
    }
}

/// Merkt sich gelöste Kennlinien, damit sie für beide Kanäle und bei jedem
/// Wechsel nur einmal berechnet werden.
#[derive(Default)]
pub struct TableCache {
    triodes: HashMap<String, Arc<TriodeStage>>,
    followers: HashMap<String, Arc<FollowerTable>>,
    power: HashMap<String, Arc<PowerCurve>>,
}

fn positive(name: &str, value: f64) -> Result<f64, String> {
    if value.is_finite() && value > 0.0 { Ok(value) } else { Err(format!("{name} muss größer als 0 sein")) }
}

/// Baut die Stufen eines Steckplatzes. `fs4` ist die Abtastrate, bei der die Stufen laufen.
pub fn build_stages(
    spec: &SectionSpec,
    catalog: &Catalog,
    fs4: f64,
    r_out: f64,
    jitter: &mut Jitter,
    cache: &mut TableCache,
) -> Result<Vec<Box<dyn Stage>>, String> {
    let mut stages: Vec<Box<dyn Stage>> = Vec::new();
    for s in &spec.stage {
        let stage: Box<dyn Stage> = match s {
            StageSpec::CommonCathode { tube, supply, load, bias, grid_limit_v, grid_limit_soft, cathode_cap_uf, heater_hum_uv, .. } => {
                positive("supply", *supply)?;
                positive("load", *load)?;
                if *grid_limit_soft < 0.0 || (*grid_limit_soft > 0.0 && grid_limit_v + 6.0 * grid_limit_soft > UG_MAX) {
                    return Err(format!(
                        "Gitterbegrenzung {grid_limit_v} V (Breite {grid_limit_soft} V) reicht über den Tabellenbereich bis {UG_MAX} V hinaus"
                    ));
                }
                // Bauteilstreuung: bei Toleranz 0 sind alle Faktoren genau 1 und die Tabellen werden geteilt.
                let (f_mu, f_kg, f_sup, f_load, f_bias) =
                    (jitter.factor(0.04), jitter.factor(0.08), jitter.factor(0.025), jitter.factor(0.025), jitter.factor(0.05));
                let f_cap = jitter.factor(0.20);
                let (a_mu, a_kg, _) = jitter.aging();
                let (f_mu, f_kg) = (f_mu * a_mu, f_kg * a_kg);
                let (supply, load, bias) = (supply * f_sup, load * f_load, bias * f_bias);
                let key = format!("{tube}|{f_mu:.9}|{f_kg:.9}|{supply:.9}|{load:.9}|{bias:.9}");
                let table = match cache.triodes.get(&key) {
                    Some(t) => t.clone(),
                    None => {
                        let tube_arc: Arc<dyn Tube> = match catalog.tube_params(tube) {
                            Some(p) => Arc::new(KorenParams { mu: p.mu * f_mu, kg1: p.kg1 * f_kg, ..p }),
                            None => catalog.tube(tube)?,
                        };
                        let params = StageParams { tube: tube_arc, supply, load, bias };
                        let t = Arc::new(TriodeStage::new(params));
                        cache.triodes.insert(key, t.clone());
                        t
                    }
                };
                let mut stage = CommonCathode::new(table, GridLimit { ug_max: *grid_limit_v, soft: *grid_limit_soft }, fs4, cathode_cap_uf * f_cap);
                if *heater_hum_uv < 0.0 {
                    return Err("heater_hum_uv darf nicht negativ sein".into());
                }
                if *heater_hum_uv > 0.0 {
                    // Brummen der Heizung: Stärke und Phase streuen je Röhre
                    stage.set_heater_hum(fs4, heater_hum_uv * 1e-6 * jitter.factor(0.30).max(0.1), jitter.offset(0.5));
                }
                Box::new(stage)
            }
            StageSpec::SingleEndedPower { tube, supply, screen, load, quiescent_ma, grid_limit_v, grid_limit_soft, .. }
            | StageSpec::PushPullPower { tube, supply, screen, load, quiescent_ma, grid_limit_v, grid_limit_soft, .. } => {
                positive("supply", *supply)?;
                positive("load", *load)?;
                positive("quiescent_ma", *quiescent_ma)?;
                if *screen < 0.0 || *grid_limit_soft < 0.0 {
                    return Err("screen und grid_limit_soft dürfen nicht negativ sein".into());
                }
                let push_pull = matches!(s, StageSpec::PushPullPower { .. });
                let (f_mu, f_kg, f_sup, f_load, f_q) =
                    (jitter.factor(0.04), jitter.factor(0.08), jitter.factor(0.025), jitter.factor(0.025), jitter.factor(0.05));
                let (a_mu, a_kg, a_q) = jitter.aging();
                let (f_mu, f_kg, f_q) = (f_mu * a_mu, f_kg * a_kg, f_q * a_q);
                let (cathode_cap, supply_ohm, supply_cap) = match s {
                    StageSpec::SingleEndedPower { cathode_cap_uf, supply_ohm, supply_cap_uf, .. } => {
                        (cathode_cap_uf * jitter.factor(0.20), supply_ohm * jitter.factor(0.10), supply_cap_uf * jitter.factor(0.20))
                    }
                    StageSpec::PushPullPower { supply_ohm, supply_cap_uf, .. } => {
                        (0.0, supply_ohm * jitter.factor(0.10), supply_cap_uf * jitter.factor(0.20))
                    }
                    _ => (0.0, 0.0, 0.0),
                };
                let imbalance = match s {
                    StageSpec::PushPullPower { imbalance, .. } => (imbalance + jitter.offset(0.01)).max(-0.5),
                    _ => 0.0,
                };
                let supply_v = supply * f_sup;
                let screen_v = if *screen == 0.0 { supply_v } else { screen * f_sup };
                let (load_v, quiescent) = (load * f_load, quiescent_ma * 1e-3 * f_q);
                let limit = GridLimit { ug_max: *grid_limit_v, soft: *grid_limit_soft };
                let base = catalog.pentode(tube)?;
                let params = PentodeParams { mu: base.mu * f_mu, kg1: base.kg1 * f_kg, ..base };
                let key = format!("{push_pull}|{tube}|{f_mu:.9}|{f_kg:.9}|{supply_v:.9}|{screen_v:.9}|{load_v:.9}|{quiescent:.9}|{imbalance:.9}|{grid_limit_v}|{grid_limit_soft}");
                let curve = match cache.power.get(&key) {
                    Some(c) => c.clone(),
                    None => {
                        let tube1 = PentodeTube { params, screen: screen_v };
                        let c = if push_pull {
                            let tube2 = PentodeTube { params: PentodeParams { kg1: params.kg1 * (1.0 + imbalance), ..params }, screen: screen_v };
                            PushPull::curve(&tube1, &tube2, supply_v, load_v, quiescent, limit)?
                        } else {
                            SingleEnded::curve(&tube1, supply_v, load_v, quiescent, limit)?
                        };
                        let c = Arc::new(c);
                        cache.power.insert(key.clone(), c.clone());
                        c
                    }
                };
                // Phasenumkehrstufe: eigene Bauteile (Widerstände, Röhren) mit Streuung; Zufallszüge nur, wenn angegeben.
                let phased = match s {
                    StageSpec::PushPullPower { phase_inverter: Some(ph), .. } => {
                        let kind = match ph.kind.as_str() {
                            "split_load" => PhaseKind::SplitLoad,
                            "long_tailed" => PhaseKind::LongTailed,
                            other => return Err(format!("Phasenumkehr: unbekannte Art \"{other}\" (split_load oder long_tailed)")),
                        };
                        let (f_sup, f_ra, f_rk, f_rt) = (jitter.factor(0.025), jitter.factor(0.025), jitter.factor(0.025), jitter.factor(0.025));
                        let (m1, k1, m2, k2) = (jitter.factor(0.04), jitter.factor(0.08), jitter.factor(0.04), jitter.factor(0.08));
                        let (ag1, ag2) = (jitter.aging(), jitter.aging());
                        let (m1, k1, m2, k2) = (m1 * ag1.0, k1 * ag1.1, m2 * ag2.0, k2 * ag2.1);
                        let koren = catalog.tube_params(&ph.tube).ok_or(format!("Phasenumkehr: unbekannte Röhre \"{}\"", ph.tube))?;
                        let tubes: [Arc<dyn Tube>; 2] = [
                            Arc::new(KorenParams { mu: koren.mu * m1, kg1: koren.kg1 * k1, ..koren }),
                            Arc::new(KorenParams { mu: koren.mu * m2, kg1: koren.kg1 * k2, ..koren }),
                        ];
                        let pp = PhaseParams {
                            kind,
                            supply: ph.supply * f_sup,
                            plate_ohm: ph.plate_ohm * f_ra,
                            cathode_ohm: ph.cathode_ohm * f_rk,
                            tail_ohm: ph.tail_ohm * f_rt,
                            tail_supply: ph.tail_supply,
                            quiescent: ph.quiescent_ma * 1e-3,
                        };
                        let pkey = format!("{key}|PI|{:?}|{}|{m1:.9}|{k1:.9}|{m2:.9}|{k2:.9}|{:?}", pp.kind, ph.tube, (pp.supply, pp.plate_ohm, pp.cathode_ohm, pp.tail_ohm, pp.tail_supply, pp.quiescent));
                        match cache.power.get(&pkey) {
                            Some(c) => Some(c.clone()),
                            None => {
                                let inverter = PhaseInverter::new(tubes[0].clone(), tubes[1].clone(), pp, GridLimit { ug_max: default_grid_limit_v(), soft: default_grid_limit_soft() })?;
                                let tube1 = PentodeTube { params, screen: screen_v };
                                let tube2 = PentodeTube { params: PentodeParams { kg1: params.kg1 * (1.0 + imbalance), ..params }, screen: screen_v };
                                let c = Arc::new(PushPull::curve_with_phase(&tube1, &tube2, supply_v, load_v, quiescent, limit, Some(&inverter))?);
                                cache.power.insert(pkey, c.clone());
                                Some(c)
                            }
                        }
                    }
                    _ => None,
                };
                let mut power: Box<dyn Stage> = if push_pull {
                    Box::new(PushPull::new(curve, phased, fs4, supply_ohm, supply_cap))
                } else {
                    Box::new(SingleEnded::new(curve, limit, fs4, cathode_cap, supply_ohm, supply_cap))
                };
                let chain = match s {
                    StageSpec::SingleEndedPower { supply_chain, .. } | StageSpec::PushPullPower { supply_chain, .. } => supply_chain.as_ref(),
                    _ => None,
                };
                if let Some(sc) = chain {
                    let tube_rectifier = match sc.rectifier.as_str() {
                        "tube" => true,
                        "diode" => false,
                        other => return Err(format!("Unbekannter Gleichrichter \"{other}\" (erlaubt: \"tube\", \"diode\")")),
                    };
                    if !(0.0..=1.0).contains(&sc.ripple_coupling) {
                        return Err("Netzteil: ripple_coupling liegt zwischen 0 und 1".into());
                    }
                    // Bauteilstreuung: Gleichrichter, Wicklung, beide Kondensatoren, Siebglied, Brummsymmetrie
                    let params = SupplyChainParams {
                        tube_rectifier,
                        drop_v: sc.rectifier_drop_v * jitter.factor(0.15),
                        winding_ohm: sc.winding_ohm * jitter.factor(0.10),
                        reservoir_uf: sc.reservoir_uf * jitter.factor(0.20),
                        filter_ohm: sc.filter_ohm * jitter.factor(0.10),
                        filter_henry: sc.filter_henry * jitter.factor(0.15),
                        filter_uf: sc.filter_uf * jitter.factor(0.20),
                        coupling: (sc.ripple_coupling * if push_pull { jitter.factor(0.8).max(0.2) } else { jitter.factor(0.1) }).clamp(0.0, 1.0),
                    };
                    params.validate()?;
                    power.set_supply_chain(params);
                }
                power
            }
            StageSpec::CathodeFollower { tube, supply, cathode_resistor, grid_dc, .. } => {
                positive("supply", *supply)?;
                positive("cathode_resistor", *cathode_resistor)?;
                let (f_mu, f_kg, f_sup, f_rk) =
                    (jitter.factor(0.04), jitter.factor(0.08), jitter.factor(0.025), jitter.factor(0.025));
                let (a_mu, a_kg, _) = jitter.aging();
                let (f_mu, f_kg) = (f_mu * a_mu, f_kg * a_kg);
                let (supply, cathode_resistor) = (supply * f_sup, cathode_resistor * f_rk);
                let key = format!("{tube}|{f_mu:.9}|{f_kg:.9}|{supply:.9}|{cathode_resistor:.9}|{grid_dc}");
                let table = match cache.followers.get(&key) {
                    Some(t) => t.clone(),
                    None => {
                        let tube_arc: Arc<dyn Tube> = match catalog.tube_params(tube) {
                            Some(p) => Arc::new(KorenParams { mu: p.mu * f_mu, kg1: p.kg1 * f_kg, ..p }),
                            None => catalog.tube(tube)?,
                        };
                        let t = Arc::new(FollowerTable::new(&tube_arc, supply, cathode_resistor, *grid_dc));
                        cache.followers.insert(key, t.clone());
                        t
                    }
                };
                Box::new(CathodeFollower::new(table))
            }
            StageSpec::Attenuator { db } => Box::new(Attenuator::new(*db + jitter.offset(0.1))),
            StageSpec::CouplingCap { corner_hz } => {
                if !(*corner_hz > 0.0 && *corner_hz < fs4 / 2.0) {
                    return Err(format!("corner_hz {corner_hz} liegt außerhalb des gültigen Bereichs"));
                }
                Box::new(CouplingCap::new(fs4, corner_hz * jitter.factor(0.10)))
            }
            StageSpec::Transformer { low_hz, high_hz, high_q, sat_hz, swing_v, dc_bias } => {
                if !(*low_hz > 0.0 && low_hz < high_hz && *high_hz < fs4 / 2.0) {
                    return Err(format!("Übertrager {low_hz} Hz bis {high_hz} Hz ist ungültig"));
                }
                if !(*high_q == 0.0 || (0.3..=5.0).contains(high_q)) {
                    return Err(format!("Übertrager: high_q {high_q} liegt außerhalb von 0,3 bis 5"));
                }
                if *sat_hz != 0.0 || *swing_v != 0.0 {
                    if !(*sat_hz > 0.0 && *swing_v > 0.0) {
                        return Err("Übertrager: sat_hz und swing_v müssen beide größer als 0 sein".to_string());
                    }
                    if !(0.0..=0.9).contains(dc_bias) {
                        return Err(format!("Übertrager: dc_bias {dc_bias} liegt außerhalb von 0 bis 0,9"));
                    }
                } else if *dc_bias != 0.0 {
                    return Err("Übertrager: dc_bias braucht sat_hz und swing_v".to_string());
                }
                let (f_lo, f_hi) = (jitter.factor(0.08), jitter.factor(0.08));
                // Weitere Streuung nur, wenn die neuen Felder benutzt werden: ältere Presets behalten ihre Zufallsreihe.
                let q = if *high_q == 0.0 { std::f64::consts::FRAC_1_SQRT_2 } else { high_q * jitter.factor(0.05) };
                let sat = (*sat_hz > 0.0).then(|| CoreSaturation { sat_hz: sat_hz * jitter.factor(0.10), swing_v: *swing_v, dc_bias: *dc_bias });
                Box::new(Transformer::with(fs4, low_hz * f_lo, high_hz * f_hi, q, sat))
            }
            StageSpec::Speaker { re, le_mh, fs_hz, qms, zmax, crossover } => {
                // Die beiden Kanäle sind nie ganz gleiche Lautsprecher: Widerstand, Resonanz, Güte, Weichenteile streuen.
                let r = r_out * jitter.factor(0.05);
                let (fre, ffs, fq) = (jitter.factor(0.03), jitter.factor(0.04), jitter.factor(0.08));
                let params = SpeakerParams { re: re * fre, le_mh: *le_mh * jitter.factor(0.05), fs_hz: fs_hz * ffs, qms: qms * fq, zmax: re * fre + (zmax - re) * jitter.factor(0.05) };
                let cross = crossover.as_ref().map(|x| Crossover {
                    woofer_series_mh: x.woofer_series_mh * jitter.factor(0.05),
                    woofer_shunt_uf: x.woofer_shunt_uf * jitter.factor(0.10),
                    tweeter_re: x.tweeter_re * jitter.factor(0.03),
                    tweeter_le_uh: x.tweeter_le_uh,
                    tweeter_series_uf: x.tweeter_series_uf * jitter.factor(0.10),
                    tweeter_shunt_mh: x.tweeter_shunt_mh * jitter.factor(0.05),
                });
                Box::new(SpeakerLoad::with_crossover(fs4, params, cross, r)?)
            }
        };
        // Eingangsnetzwerk (Quellwiderstand gegen Röhren- und Millerkapazität). Zufallszüge nur bei benutzten Feldern,
        // damit Presets ohne diese Felder dieselbe Streuung behalten.
        let stage = match input_network(s) {
            Some((source_ohm, cgk, cga, follower)) if source_ohm > 0.0 && (cgk > 0.0 || cga > 0.0) => {
                if cgk < 0.0 || cga < 0.0 {
                    return Err("Röhrenkapazitäten dürfen nicht negativ sein".into());
                }
                let (f_r, f_c) = (jitter.factor(0.025), jitter.factor(0.05));
                Box::new(MillerInput::new(stage, fs4, source_ohm, f_r, cgk * f_c, cga * f_c, follower)) as Box<dyn Stage>
            }
            Some((source_ohm, cgk, cga, _)) if source_ohm < 0.0 || cgk < 0.0 || cga < 0.0 => {
                return Err("source_ohm und Röhrenkapazitäten dürfen nicht negativ sein".into());
            }
            _ => stage,
        };
        stages.push(stage);
    }
    Ok(stages)
}
