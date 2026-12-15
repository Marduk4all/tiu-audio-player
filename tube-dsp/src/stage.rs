//! Austauschbare Stufen. Ein Verstärker ist eine Liste solcher Stufen.
//!
//! Alle Stufen arbeiten mit Spannungen in Volt und bei der vierfachen Abtastrate.
//! Wechselspannungs-Stufen ziehen ihren Arbeitspunkt selbst ab, am Ausgang
//! bleibt nur das Signal.

use std::f64::consts::{FRAC_1_SQRT_2, PI};
use std::sync::atomic::{AtomicBool, AtomicU64, Ordering};
use std::sync::Arc;

use crate::filters::{Biquad, OnePoleHighpass, OnePoleLowpass};
use crate::supply::{SupplyChain, SupplyChainParams};
use crate::table::Table1D;
use crate::triode::TriodeStage;
use crate::tube::Tube;

/// Einzeln abschaltbare Eigenschaften der Schaltung, in Signalreihenfolge. Aus: die Stufe verhält sich wie ohne
/// diese Eigenschaft (der Rest der Schaltung bleibt unverändert).
#[derive(Debug, Clone, Copy, PartialEq, Eq, Hash)]
pub enum Feature {
    /// Eingangsnetzwerk: Quellwiderstand gegen Röhren- und Millerkapazität.
    InputNetwork,
    /// Kathodenkondensator: wandernder Arbeitspunkt.
    CathodeCap,
    /// Netzteil-Einbruch (Sag) der Endstufe.
    Sag,
    /// Kernsättigung und Vormagnetisierung des Übertragers.
    CoreSaturation,
    /// Höhenresonanz des Übertragers (Streuinduktivität, Wicklungskapazität).
    Resonance,
    /// Phasenumkehrstufe vor dem Gegentakt (aus: ideale gegenphasige Ansteuerung).
    PhaseInverter,
    /// Gegenkopplung vom Ausgang des Übertragers zurück an den Eingang der Endstufe.
    Feedback,
    /// Brummspannung des Netzteils (Restwelligkeit hinter Ladekondensator und Siebglied) auf der Betriebsspannung.
    SupplyRipple,
    /// Brummen der Wechselstromheizung am Gitter der Eingangsröhre.
    HeaterHum,
    /// Mikrofonie: Schall der Box lässt die Eingangsröhre mitschwingen.
    Microphonics,
    /// Aufwärmphase nach dem Start: Verstärkung und Betriebsspannung kommen erst nach einigen Sekunden.
    WarmUp,
    /// Lautsprecherkabel zwischen Endstufe und Box (Widerstand, Induktivität, Kapazität).
    SpeakerCable,
}

impl Feature {
    pub const ALL: [Feature; 12] = [
        Feature::InputNetwork,
        Feature::CathodeCap,
        Feature::HeaterHum,
        Feature::Microphonics,
        Feature::PhaseInverter,
        Feature::Sag,
        Feature::SupplyRipple,
        Feature::CoreSaturation,
        Feature::Resonance,
        Feature::Feedback,
        Feature::SpeakerCable,
        Feature::WarmUp,
    ];

    pub const fn index(self) -> usize {
        self as usize
    }
}

pub trait Stage: Send {
    /// Verarbeitet einen Abtastwert (Eingangsspannung → Ausgangsspannung).
    fn process(&mut self, x: f64) -> f64;
    fn reset(&mut self);
    /// Kleinsignalverstärkung im Mittenbereich, mit Vorzeichen.
    fn gain(&self) -> f64 {
        1.0
    }
    /// Gedächtnisloser Anteil der Stufe (Kennlinie ohne Filter). Filter geben den Eingang zurück.
    fn static_transfer(&self, x: f64) -> f64 {
        x
    }
    /// Ausgang für den Eingang `x` mit dem jetzigen Zustand, ohne ihn zu verändern. Gedacht für die
    /// Gegenkopplung, die den Ausgang innerhalb desselben Abtastwerts braucht: langsame Zustände
    /// (Kathodenspannung, Netzteileinbruch) bleiben dabei außer Betracht, schnelle Filter nicht.
    fn peek(&self, x: f64) -> f64 {
        self.static_transfer(x)
    }
    /// Schaltet das Gedächtnis der Stufe (zum Beispiel die Kathodenspannung) ein oder aus.
    /// Aus: die Stufe verhält sich wie ihre statische Kennlinie.
    fn set_dynamics(&mut self, on: bool) {
        self.set_feature(Feature::CathodeCap, on);
        self.set_feature(Feature::Sag, on);
    }
    /// Schaltet eine einzelne Eigenschaft ein oder aus; Stufen ohne diese Eigenschaft ignorieren das.
    fn set_feature(&mut self, _feature: Feature, _on: bool) {}
    /// Ruhestrom (A), wenn die Stufe ein einbrechendes Netzteil hat und gemeinsam versorgt werden kann.
    fn supply_idle_current(&self) -> Option<f64> {
        None
    }
    /// Hängt die Stufe an das gemeinsame Netzteil (nur wirksam bei `supply_idle_current`).
    fn attach_supply(&mut self, _node: Arc<SupplyNode>, _channel: usize) {}
    /// Ersetzt das einfache Netzteil (Innenwiderstand und Kondensator) durch Gleichrichter, Wicklung, Ladekondensator und Siebglied.
    fn set_supply_chain(&mut self, _params: SupplyChainParams) {}
    /// Setzt das Lautsprecherkabel; nur Lastnachbildungen reagieren.
    fn set_cable(&mut self, _cable: crate::speaker::Cable) {}
    /// Netzfrequenz in Hz (für die Brummspannung des Netzteils).
    fn set_mains_hz(&mut self, _hz: f64) {}
    /// Gegenkopplung der Endstufe senkt deren Ausgangswiderstand um diesen Faktor (1 = keine); nur Lastnachbildungen reagieren.
    fn set_feedback_damping(&mut self, _factor: f64) {}
    /// Setzt den Quellwiderstand (Ω) am Eingang der Stufe; nur Stufen mit Eingangskapazität reagieren.
    fn set_source_ohm(&mut self, _ohm: f64) {}
}

/// Kathodenspannung mit Kathodenkondensator: Der mittlere Anodenstrom fließt durch den
/// Kathodenwiderstand `Rk`, der Kondensator `Ck` glättet ihn mit der Zeitkonstante `Rk·Ck`.
/// Steigt der mittlere Strom (zum Beispiel bei lauter Musik und unsymmetrischer Begrenzung),
/// wird die Kathode positiver, das Gitter damit negativer gegen die Kathode: Der Arbeitspunkt
/// wandert, bis der Kondensator nachgeladen ist.
#[derive(Debug, Clone, Copy)]
pub struct CathodeBias {
    rk: f64,
    alpha: f64,
    ik0: f64,
    dev: f64,
    available: bool,
    on: bool,
}

impl CathodeBias {
    /// `fs` ist die Rate, mit der `update` aufgerufen wird. `bias` ist die Gittervorspannung im
    /// Ruhepunkt (negativ), `ik0` der Ruhestrom; daraus folgt `Rk = -bias / ik0`. Ohne Kondensator
    /// (`cap_uf <= 0`) bleibt die Kathode fest.
    pub fn new(fs: f64, bias: f64, ik0: f64, cap_uf: f64) -> Self {
        let available = cap_uf > 0.0 && bias < 0.0 && ik0 > 0.0;
        let rk = if available { -bias / ik0 } else { 0.0 };
        let alpha = if available { 1.0 - (-1.0 / (fs * rk * cap_uf * 1e-6)).exp() } else { 0.0 };
        Self { rk, alpha, ik0, dev: 0.0, available, on: true }
    }

    /// Verschiebung der Kathodenspannung gegen den Ruhepunkt in Volt (nach oben positiv).
    pub fn shift(&self) -> f64 {
        if self.on { self.dev } else { 0.0 }
    }

    /// Meldet den aktuellen Anodenstrom (A).
    pub fn update(&mut self, ik: f64) {
        if self.available && self.on {
            self.dev += self.alpha * ((ik - self.ik0) * self.rk - self.dev);
        }
    }

    pub fn reset(&mut self) {
        self.dev = 0.0;
    }

    pub fn set_on(&mut self, on: bool) {
        self.on = on;
        self.dev = 0.0;
    }

    /// Zeitkonstante `Rk·Ck` in Sekunden (0 ohne Kondensator).
    pub fn time_constant(&self, fs: f64) -> f64 {
        if self.available { -1.0 / (fs * (1.0 - self.alpha).ln()) } else { 0.0 }
    }
}

/// Weiche Begrenzung der Gitterspannung nach oben (Gitterstrom).
///
/// Wird das Gitter positiv, fließt Gitterstrom und zieht das Eingangssignal herunter.
/// Statt einer harten Kante (die breitbandige Störoberwellen erzeugt) begrenzt
/// `ug_max - soft * ln(1 + exp((ug_max - v) / soft))` glatt: unterhalb von `ug_max`
/// bleibt die Spannung praktisch unverändert, darüber nähert sie sich `ug_max`.
#[derive(Debug, Clone, Copy, PartialEq)]
pub struct GridLimit {
    /// Obere Grenze der Gitterspannung in Volt.
    pub ug_max: f64,
    /// Breite des Übergangs in Volt. 0 schaltet die Begrenzung ab.
    pub soft: f64,
}

impl GridLimit {
    pub const NONE: Self = Self { ug_max: 0.0, soft: 0.0 };

    pub fn apply(&self, v: f64) -> f64 {
        if self.soft <= 0.0 {
            return v;
        }
        let a = (self.ug_max - v) / self.soft;
        // softplus(a) = ln(1 + e^a), numerisch stabil
        let softplus = if a > 30.0 { a } else { a.exp().ln_1p() };
        self.ug_max - self.soft * softplus
    }

    /// Steigung der Begrenzung bei `v` (1 weit unterhalb der Grenze).
    pub fn slope(&self, v: f64) -> f64 {
        if self.soft <= 0.0 { 1.0 } else { 1.0 / (1.0 + ((v - self.ug_max) / self.soft).exp()) }
    }
}

/// Gemeinsames Netzteil zweier Kanäle. Jede Stufe veröffentlicht den geglätteten Strom ihres Kanals; bei
/// gemeinsamer Versorgung bestimmt der Mittelwert beider Ströme den Spannungseinbruch. Weil der Glättungsfilter
/// linear ist, entspricht das genau einem Netzteil mit halbem Innenwiderstand und doppelter Kapazität (gleiche
/// Zeitkonstante), an dem beide Kanäle hängen. Sind beide Kanäle gleich belastet, ändert sich nichts gegenüber
/// getrennten Netzteilen; ein lauter Kanal zieht aber den anderen mit herunter.
#[derive(Debug)]
pub struct SupplyNode {
    means: [AtomicU64; 2],
    shared: AtomicBool,
}

impl SupplyNode {
    pub fn new(i0: f64) -> Self {
        Self { means: [AtomicU64::new(i0.to_bits()), AtomicU64::new(i0.to_bits())], shared: AtomicBool::new(true) }
    }
    pub fn set_shared(&self, on: bool) {
        self.shared.store(on, Ordering::Relaxed);
    }
    pub fn shared(&self) -> bool {
        self.shared.load(Ordering::Relaxed)
    }
    fn publish(&self, channel: usize, mean: f64) {
        self.means[channel].store(mean.to_bits(), Ordering::Relaxed);
    }
    fn read(&self, channel: usize) -> f64 {
        f64::from_bits(self.means[channel].load(Ordering::Relaxed))
    }
}

/// Netzteil-Sag: Der Strom der Stufe fließt durch den Innenwiderstand `rs` von Gleichrichter und
/// Drossel; der Ladekondensator `c` glättet ihn mit `rs·c`. Steigt der mittlere Strom, sinkt die
/// Betriebsspannung. Genähert wird das als Pegelfaktor `((U+ΔU)/U)^1,5` auf den Hub der Stufe:
/// Kopfraum und Steilheit wachsen etwa mit der Betriebsspannung.
#[derive(Debug, Clone)]
pub struct SupplySag {
    rs: f64,
    alpha: f64,
    i0: f64,
    supply: f64,
    mean: f64,
    available: bool,
    on: bool,
    /// Gemeinsames Netzteil mit dem anderen Kanal: Knoten und eigener Kanal.
    link: Option<(Arc<SupplyNode>, usize)>,
    fs: f64,
    /// Netzteil aus einzelnen Bauteilen (ersetzt `rs` und den Ladekondensator), mit zuletzt berechnetem Pegelfaktor.
    chain: Option<SupplyChain>,
    level: f64,
    ripple_on: bool,
}

impl SupplySag {
    /// `fs` Rate der Stufe, `supply` Betriebsspannung (V), `i0` Ruhestrom (A), `rs` Ω, `cap_uf` µF.
    pub fn new(fs: f64, supply: f64, i0: f64, rs: f64, cap_uf: f64) -> Self {
        let available = rs > 0.0 && cap_uf > 0.0 && supply > 0.0;
        let alpha = if available { 1.0 - (-1.0 / (fs * rs * cap_uf * 1e-6)).exp() } else { 0.0 };
        Self { rs, alpha, i0, supply, mean: i0, available, on: true, link: None, fs, chain: None, level: 1.0, ripple_on: true }
    }

    /// Netzteil aus Gleichrichter, Wicklung, Ladekondensator und Siebglied statt der einfachen Näherung.
    pub fn use_chain(&mut self, params: SupplyChainParams) {
        self.chain = Some(SupplyChain::new(self.fs, self.supply, self.i0, params));
        self.available = true;
        self.level = 1.0;
    }

    pub fn set_ripple_on(&mut self, on: bool) {
        self.ripple_on = on;
    }

    pub fn set_mains(&mut self, hz: f64) {
        if let Some(c) = self.chain.as_mut() {
            c.set_mains(hz);
        }
    }

    /// Brummspannung des Netzteils am Ausgang der Stufe (V) für den nächsten Abtastwert; 0 ohne Netzteilbauteile.
    #[inline]
    pub fn ripple(&mut self) -> f64 {
        match (&mut self.chain, self.ripple_on) {
            (Some(c), true) => c.ripple(),
            _ => 0.0,
        }
    }

    /// Ob die Stufe überhaupt einbricht (Innenwiderstand und Kapazität angegeben).
    pub fn available(&self) -> bool {
        self.available
    }

    /// Ruhestrom (A), mit dem ein gemeinsamer Knoten startet.
    pub fn idle_current(&self) -> f64 {
        self.i0
    }

    /// Hängt die Stufe an einen gemeinsamen Netzteilknoten (`channel` 0 oder 1).
    pub fn attach(&mut self, node: Arc<SupplyNode>, channel: usize) {
        node.publish(channel, self.mean);
        self.link = Some((node, channel.min(1)));
    }

    /// Meldet den aktuellen Strom (A) und liefert den Pegelfaktor.
    pub fn update(&mut self, i: f64) -> f64 {
        if let Some(chain) = self.chain.as_mut() {
            if let Some(own) = chain.accumulate(i) {
                self.mean = own;
                let load = match &self.link {
                    Some((node, ch)) => {
                        node.publish(*ch, own);
                        if node.shared() { 0.5 * (own + node.read(1 - ch)) } else { own }
                    }
                    None => own,
                };
                chain.step(load);
                self.level = if self.on { chain.voltage_ratio().clamp(0.5, 1.3).powf(1.5) } else { 1.0 };
            }
            return self.level;
        }
        if !(self.available && self.on) {
            return 1.0;
        }
        self.mean += self.alpha * (i - self.mean);
        let mean = match &self.link {
            Some((node, ch)) => {
                node.publish(*ch, self.mean);
                if node.shared() { 0.5 * (self.mean + node.read(1 - ch)) } else { self.mean }
            }
            None => self.mean,
        };
        let droop = -(mean - self.i0) * self.rs;
        ((self.supply + droop) / self.supply).max(0.5).powf(1.5)
    }

    pub fn reset(&mut self) {
        self.mean = self.i0;
        self.level = 1.0;
        if let Some(c) = self.chain.as_mut() {
            c.reset();
        }
        if let Some((node, ch)) = &self.link {
            node.publish(*ch, self.i0);
        }
    }

    pub fn set_on(&mut self, on: bool) {
        self.on = on;
        self.reset();
    }
}

/// Triode in Kathodenbasisschaltung (invertiert, hohe Verstärkung).
pub struct CommonCathode {
    stage: Arc<TriodeStage>,
    bias: f64,
    limit: GridLimit,
    reference: f64,
    cathode: CathodeBias,
    /// Brummen der Heizung: Amplitude (V am Gitter), Phase, Phasenschritt je Abtastwert, eingeschaltet.
    hum: (f64, f64, f64),
    hum_on: bool,
    fs: f64,
}

impl CommonCathode {
    /// `fs` ist die Rate der Stufe, `cathode_cap_uf` der Kathodenkondensator in µF (0 = Kathode fest).
    pub fn new(stage: Arc<TriodeStage>, limit: GridLimit, fs: f64, cathode_cap_uf: f64) -> Self {
        let p = stage.params();
        let bias = p.bias;
        let reference = stage.plate_voltage(limit.apply(bias));
        let ik0 = (p.supply - reference) / p.load;
        let cathode = CathodeBias::new(fs, bias, ik0, cathode_cap_uf);
        Self { stage, bias, limit, reference, cathode, hum: (0.0, 0.0, 0.0), hum_on: true, fs }
    }

    /// Brummen der Wechselstromheizung am Gitter: `amplitude` in V (Spitze), Anfangsphase in rad.
    pub fn set_heater_hum(&mut self, fs: f64, amplitude: f64, phase: f64) {
        self.hum = (amplitude, phase, 2.0 * PI * 50.0 / fs);
        self.fs = fs;
    }

    /// Zeitkonstante des Kathodenglieds in Sekunden.
    pub fn cathode_time_constant(&self, fs: f64) -> f64 {
        self.cathode.time_constant(fs)
    }
}

impl Stage for CommonCathode {
    fn process(&mut self, x: f64) -> f64 {
        let mut x = x;
        if self.hum_on && self.hum.0 != 0.0 {
            self.hum.1 += self.hum.2;
            if self.hum.1 > PI {
                self.hum.1 -= 2.0 * PI;
            }
            x += self.hum.0 * self.hum.1.sin();
        }
        let ug = self.limit.apply(self.bias + x - self.cathode.shift());
        let va = self.stage.plate_voltage(ug);
        let p = self.stage.params();
        self.cathode.update((p.supply - va) / p.load);
        va - self.reference
    }
    fn reset(&mut self) {
        self.cathode.reset();
    }
    fn set_feature(&mut self, feature: Feature, on: bool) {
        match feature {
            Feature::CathodeCap => self.cathode.set_on(on),
            Feature::HeaterHum => self.hum_on = on,
            _ => {}
        }
    }
    fn set_mains_hz(&mut self, hz: f64) {
        self.hum.2 = 2.0 * PI * hz / self.fs;
    }
    fn gain(&self) -> f64 {
        self.stage.gain * self.limit.slope(self.bias)
    }
    fn static_transfer(&self, x: f64) -> f64 {
        self.stage.plate_voltage(self.limit.apply(self.bias + x)) - self.reference
    }
}

const FOLLOWER_RANGE: f64 = 100.0;
const FOLLOWER_TABLE_LEN: usize = 4096;

/// Vorab gelöste Kennlinie eines Kathodenfolgers: Gitterspannung → Kathodenspannung.
pub struct FollowerTable {
    table: Table1D,
    reference: f64,
    gain: f64,
}

impl FollowerTable {
    pub fn new(tube: &Arc<dyn Tube>, supply: f64, cathode_resistor: f64, grid_dc: f64) -> Self {
        // Ia(B+ - Uk, Ug - Uk) = Uk / Rk; die Differenz fällt mit Uk.
        let solve = |vg: f64| {
            let f = |uk: f64| tube.plate_current(supply - uk, vg - uk) - uk / cathode_resistor;
            let (mut lo, mut hi) = (0.0, supply);
            for _ in 0..50 {
                let mid = 0.5 * (lo + hi);
                if f(mid) > 0.0 { lo = mid } else { hi = mid }
            }
            0.5 * (lo + hi)
        };
        let table = Table1D::build(-FOLLOWER_RANGE, FOLLOWER_RANGE, FOLLOWER_TABLE_LEN, |v| solve(grid_dc + v));
        let reference = table.lookup(0.0);
        let h = 0.01;
        let gain = (solve(grid_dc + h) - solve(grid_dc - h)) / (2.0 * h);
        Self { table, reference, gain }
    }

    /// Kathodenspannung im Arbeitspunkt, bezogen auf die Eingangsspannung 0 (Tabellenwert).
    pub fn quiescent_cathode(&self) -> f64 {
        self.reference
    }

    pub fn gain(&self) -> f64 {
        self.gain
    }
}

/// Kathodenfolger: Verstärkung knapp unter 1, nicht invertierend, geringe Verzerrung.
pub struct CathodeFollower {
    table: Arc<FollowerTable>,
}

impl CathodeFollower {
    pub fn new(table: Arc<FollowerTable>) -> Self {
        Self { table }
    }
}

impl Stage for CathodeFollower {
    fn process(&mut self, x: f64) -> f64 {
        self.static_transfer(x)
    }
    fn reset(&mut self) {}
    fn gain(&self) -> f64 {
        self.table.gain
    }
    fn static_transfer(&self, x: f64) -> f64 {
        self.table.table.lookup(x) - self.table.reference
    }
}

/// Pegelteiler (Spannungsteiler oder Lautstärkeregler) zwischen zwei Stufen.
pub struct Attenuator {
    k: f64,
}

impl Attenuator {
    pub fn new(db: f64) -> Self {
        Self { k: 10f64.powf(db / 20.0) }
    }
}

impl Stage for Attenuator {
    fn process(&mut self, x: f64) -> f64 {
        x * self.k
    }
    fn reset(&mut self) {}
    fn gain(&self) -> f64 {
        self.k
    }
    fn static_transfer(&self, x: f64) -> f64 {
        x * self.k
    }
}

/// Koppelkondensator mit Ableitwiderstand: Hochpass erster Ordnung.
pub struct CouplingCap {
    hp: OnePoleHighpass,
}

impl CouplingCap {
    pub fn new(fs: f64, corner_hz: f64) -> Self {
        Self { hp: OnePoleHighpass::new(fs, corner_hz) }
    }
}

impl Stage for CouplingCap {
    fn process(&mut self, x: f64) -> f64 {
        self.hp.process(x)
    }
    fn reset(&mut self) {
        self.hp.reset();
    }
}

/// Kernsättigung und Vormagnetisierung des Übertragers (siehe [`Transformer::with`]).
#[derive(Debug, Clone, Copy, PartialEq)]
pub struct CoreSaturation {
    /// Frequenz in Hz, unter der der Kern bei der Spannung `swing_v` sättigt (Magnetisierungsstrom verdoppelt).
    pub sat_hz: f64,
    /// Spitzenspannung in V, auf die sich `sat_hz` bezieht (Bemessungsaussteuerung des Übertragers).
    pub swing_v: f64,
    /// Gleichstrom-Vormagnetisierung (Eintakt) als Bruchteil der Sättigungsgrenze; 0 = keine.
    pub dc_bias: f64,
}

/// Untere Seite des Übertragers: Hochpass 2. Ordnung (Butterworth) als Zustandsvariablenfilter. Der
/// Magnetisierungsstrom (Bandpassanteil `bp`, proportional zum Kernfluss) wächst mit dem Fluss
/// kubisch; die Vormagnetisierung verschiebt den Arbeitspunkt und erzeugt gerade Oberwellen.
/// Ohne Sättigung ist das Filter linear und gleicht dem Hochpass.
#[derive(Debug, Clone)]
struct CoreHighpass {
    f: f64,
    q: f64,
    /// Fluss, bei dem sich der Magnetisierungsstrom verdoppelt (in Einheiten des Bandpasssignals).
    knee: f64,
    /// Vormagnetisierung im selben Maß.
    offset: f64,
    /// Normierung, damit die Kleinsignalverstärkung des Magnetisierungszweigs 1 bleibt.
    norm: f64,
    bp: f64,
    lp: f64,
    /// Aus: linearer Magnetisierungszweig (ohne Sättigung und Vormagnetisierung).
    saturating: bool,
}

impl CoreHighpass {
    fn new(fs: f64, low_hz: f64, sat: CoreSaturation) -> Self {
        let knee = sat.swing_v * low_hz / sat.sat_hz;
        let offset = sat.dc_bias.clamp(0.0, 0.9) * knee;
        let r = offset / knee;
        Self { f: 2.0 * (PI * low_hz / fs).sin(), q: 2.0_f64.sqrt(), knee, offset, norm: 1.0 / (1.0 + 3.0 * r * r), bp: 0.0, lp: 0.0, saturating: true }
    }

    /// Magnetisierungsstrom als Funktion des Flusses (ungerade Kennlinie, bei Vormagnetisierung verschoben).
    #[inline]
    fn magnetizing(&self, b: f64) -> f64 {
        if !self.saturating {
            return b;
        }
        let g = |u: f64| {
            let r = u / self.knee;
            u * (1.0 + (r * r).min(25.0))
        };
        (g(b + self.offset) - g(self.offset)) * self.norm
    }

    #[inline]
    fn process(&mut self, x: f64) -> f64 {
        let hp = x - self.q * self.magnetizing(self.bp) - self.lp;
        self.bp += self.f * hp;
        self.lp += self.f * self.bp;
        hp
    }

    #[inline]
    fn peek(&self, x: f64) -> f64 {
        x - self.q * self.magnetizing(self.bp) - self.lp
    }

    fn reset(&mut self) {
        self.bp = 0.0;
        self.lp = 0.0;
    }
}

#[derive(Debug, Clone)]
enum LowSide {
    Linear(Biquad),
    Core(CoreHighpass),
}

/// Ausgangsübertrager: untere Grenze durch die Hauptinduktivität (optional mit Kernsättigung und
/// Vormagnetisierung), obere durch Streuinduktivität und Wicklungskapazität. Deren Resonanz bestimmt
/// die Güte `high_q` (0,707 = glatter Abfall, darüber eine Überhöhung vor dem Abfall).
pub struct Transformer {
    high: LowSide,
    low: Biquad,
    fs: f64,
    high_hz: f64,
    high_q: f64,
}

impl Transformer {
    /// Linearer Übertrager mit glattem Abfall (wie bisher).
    pub fn new(fs: f64, low_hz: f64, high_hz: f64) -> Self {
        Self::with(fs, low_hz, high_hz, FRAC_1_SQRT_2, None)
    }

    pub fn with(fs: f64, low_hz: f64, high_hz: f64, high_q: f64, saturation: Option<CoreSaturation>) -> Self {
        let high = match saturation {
            Some(sat) => LowSide::Core(CoreHighpass::new(fs, low_hz, sat)),
            None => LowSide::Linear(Biquad::highpass(fs, low_hz, FRAC_1_SQRT_2)),
        };
        Self { high, low: Biquad::lowpass(fs, high_hz, high_q), fs, high_hz, high_q }
    }
}

impl Stage for Transformer {
    fn process(&mut self, x: f64) -> f64 {
        let y = match &mut self.high {
            LowSide::Linear(b) => b.process(x),
            LowSide::Core(c) => c.process(x),
        };
        self.low.process(y)
    }
    fn peek(&self, x: f64) -> f64 {
        let y = match &self.high {
            LowSide::Linear(b) => b.peek(x),
            LowSide::Core(c) => c.peek(x),
        };
        self.low.peek(y)
    }
    fn reset(&mut self) {
        match &mut self.high {
            LowSide::Linear(b) => b.reset(),
            LowSide::Core(c) => c.reset(),
        }
        self.low.reset();
    }
    fn set_feature(&mut self, feature: Feature, on: bool) {
        match feature {
            Feature::CoreSaturation => {
                if let LowSide::Core(c) = &mut self.high {
                    c.saturating = on;
                }
            }
            Feature::Resonance => {
                // Aus: glatter Abfall (Butterworth) bei gleicher Grenzfrequenz; der Zustand bleibt erhalten.
                let q = if on { self.high_q } else { FRAC_1_SQRT_2 };
                self.low.set_lowpass(self.fs, self.high_hz, q);
            }
            _ => {}
        }
    }
}

/// Eingangsnetzwerk einer Röhrenstufe: Quellwiderstand gegen Röhren- und Millerkapazität als Tiefpass erster
/// Ordnung vor der Stufe. Die Eingangskapazität folgt aus der Kleinsignalverstärkung `A` der Stufe:
/// invertierend (Kathodenbasis, Endröhre) `Cgk + Cga·(1 − A)`, Kathodenfolger `Cga + Cgk·(1 − A)`.
/// Der Pegelverlust durch den Spannungsteiler Quelle/Gitterableitwiderstand ist nicht enthalten
/// (der Lautheitsabgleich hielte ihn ohnehin fest).
pub struct MillerInput {
    inner: Box<dyn Stage>,
    lp: OnePoleLowpass,
    fs: f64,
    source_ohm: f64,
    /// Toleranzfaktor des Quellwiderstands, bleibt beim Ändern des Quellwiderstands erhalten.
    source_factor: f64,
    cgk_pf: f64,
    cga_pf: f64,
    follower: bool,
    enabled: bool,
}

impl MillerInput {
    pub fn new(inner: Box<dyn Stage>, fs: f64, source_ohm: f64, source_factor: f64, cgk_pf: f64, cga_pf: f64, follower: bool) -> Self {
        let mut m = Self { inner, lp: OnePoleLowpass::new(fs, f64::INFINITY), fs, source_ohm, source_factor, cgk_pf, cga_pf, follower, enabled: true };
        m.update_corner();
        m
    }

    /// Eingangskapazität in pF bei der Verstärkung `a` (mit Vorzeichen).
    pub fn input_capacitance_pf(&self, a: f64) -> f64 {
        let miller = (1.0 - a).max(0.0);
        if self.follower { self.cga_pf + self.cgk_pf * miller } else { self.cgk_pf + self.cga_pf * miller }
    }

    /// Obere Grenzfrequenz des Eingangs in Hz (unendlich ohne Quellwiderstand oder Kapazität).
    pub fn corner_hz(&self) -> f64 {
        let c = self.input_capacitance_pf(self.inner.gain()) * 1e-12;
        let r = self.source_ohm * self.source_factor;
        if r > 0.0 && c > 0.0 { 1.0 / (2.0 * PI * r * c) } else { f64::INFINITY }
    }

    fn update_corner(&mut self) {
        let f = self.corner_hz();
        self.lp.set_corner(self.fs, f);
    }
}

impl Stage for MillerInput {
    fn process(&mut self, x: f64) -> f64 {
        let y = if self.enabled { self.lp.process(x) } else { x };
        self.inner.process(y)
    }
    fn peek(&self, x: f64) -> f64 {
        self.inner.peek(if self.enabled { self.lp.peek(x) } else { x })
    }
    fn reset(&mut self) {
        self.lp.reset();
        self.inner.reset();
    }
    fn gain(&self) -> f64 {
        self.inner.gain()
    }
    fn static_transfer(&self, x: f64) -> f64 {
        self.inner.static_transfer(x)
    }
    fn set_feature(&mut self, feature: Feature, on: bool) {
        if feature == Feature::InputNetwork {
            self.enabled = on;
            self.lp.reset();
        }
        self.inner.set_feature(feature, on);
    }
    fn supply_idle_current(&self) -> Option<f64> {
        self.inner.supply_idle_current()
    }
    fn set_supply_chain(&mut self, params: SupplyChainParams) {
        self.inner.set_supply_chain(params);
    }
    fn set_mains_hz(&mut self, hz: f64) {
        self.inner.set_mains_hz(hz);
    }
    fn attach_supply(&mut self, node: Arc<SupplyNode>, channel: usize) {
        self.inner.attach_supply(node, channel);
    }
    fn set_source_ohm(&mut self, ohm: f64) {
        self.source_ohm = ohm.max(0.0);
        self.update_corner();
    }
}

#[cfg(test)]
mod cathode_tests {
    use super::*;

    #[test]
    fn cathode_bias_settles_with_rk_times_ck() {
        let fs = 48_000.0;
        // Rk = 1,5 V / 1 mA = 1,5 kΩ, Ck = 20 µF -> 30 ms
        let mut c = CathodeBias::new(fs, -1.5, 1e-3, 20.0);
        assert!((c.time_constant(fs) - 0.030).abs() < 1e-6);
        // doppelter Strom: Endwert +1,5 V, nach einer Zeitkonstante 63 %
        for _ in 0..(0.030 * fs) as usize {
            c.update(2e-3);
        }
        assert!((c.shift() - 1.5 * 0.632).abs() < 0.02, "{}", c.shift());
        for _ in 0..(0.3 * fs) as usize {
            c.update(2e-3);
        }
        assert!((c.shift() - 1.5).abs() < 0.001);
    }

    #[test]
    fn cathode_bias_without_capacitor_or_when_off_stays_put() {
        let mut c = CathodeBias::new(48_000.0, -1.5, 1e-3, 0.0);
        c.update(5e-3);
        assert_eq!(c.shift(), 0.0);
        let mut c = CathodeBias::new(48_000.0, -1.5, 1e-3, 20.0);
        c.set_on(false);
        c.update(5e-3);
        assert_eq!(c.shift(), 0.0);
    }

    #[test]
    fn supply_sag_follows_the_mean_current_with_rs_times_c() {
        let fs = 48_000.0;
        // 250 Ω, 47 µF -> 11,75 ms; 350 V, Ruhestrom 60 mA
        let mut s = SupplySag::new(fs, 350.0, 0.060, 250.0, 47.0);
        assert_eq!(s.update(0.060), 1.0, "im Ruhepunkt kein Sag");
        // 20 mA mehr Strom: Endwert 5 V weniger -> (345/350)^1,5
        let mut f = 1.0;
        for _ in 0..(0.5 * fs) as usize {
            f = s.update(0.080);
        }
        assert!((f - (345.0f64 / 350.0).powf(1.5)).abs() < 1e-4, "{f}");
        // weniger Strom hebt die Spannung über den Ruhewert
        let mut s = SupplySag::new(fs, 350.0, 0.060, 250.0, 47.0);
        let mut f = 1.0;
        for _ in 0..(0.5 * fs) as usize {
            f = s.update(0.040);
        }
        assert!(f > 1.0);
    }

    #[test]
    fn supply_sag_is_inert_without_parameters_or_when_off() {
        let mut s = SupplySag::new(48_000.0, 350.0, 0.060, 0.0, 47.0);
        assert_eq!(s.update(0.2), 1.0);
        let mut s = SupplySag::new(48_000.0, 350.0, 0.060, 250.0, 47.0);
        s.set_on(false);
        assert_eq!(s.update(0.2), 1.0);
    }
}

#[cfg(test)]
mod transformer_tests {
    use super::*;
    use crate::analysis::{amplitude_spectrum, coherent_frequency, harmonics_dbc};

    const FS: f64 = 192_000.0;
    const N: usize = 1 << 17;

    /// Spektrum nach dem Einschwingen: (Betragsspektrum, Bin der Grundwelle).
    fn spectrum(t: &mut Transformer, freq: f64, amp: f64) -> (Vec<f64>, usize) {
        let (bin, f) = coherent_frequency(freq, FS, N);
        let warm = 100_000;
        let y: Vec<f64> = (0..warm + N).map(|n| t.process(amp * (2.0 * PI * f * n as f64 / FS).sin())).collect();
        (amplitude_spectrum(&y[warm..]), bin)
    }

    fn gain_db(t: &mut Transformer, freq: f64, amp: f64) -> f64 {
        let (s, bin) = spectrum(t, freq, amp);
        20.0 * (s[bin] / amp).log10()
    }

    fn sat(sat_hz: f64, swing_v: f64, dc_bias: f64) -> Option<CoreSaturation> {
        Some(CoreSaturation { sat_hz, swing_v, dc_bias })
    }

    #[test]
    fn core_highpass_is_linear_for_small_signals_and_equals_the_butterworth_highpass() {
        for f in [20.0, 40.0, 80.0, 200.0] {
            let mut lin = Transformer::new(FS, 40.0, 20_000.0);
            let mut core = Transformer::with(FS, 40.0, 20_000.0, FRAC_1_SQRT_2, sat(40.0, 1.0e6, 0.0));
            let (a, b) = (gain_db(&mut lin, f, 1.0), gain_db(&mut core, f, 1.0));
            assert!((a - b).abs() < 0.05, "{f} Hz: linear {a:.3} dB, Kern {b:.3} dB");
            // Vormagnetisierung ändert den Kleinsignalgang nicht (Normierung)
            let mut biased = Transformer::with(FS, 40.0, 20_000.0, FRAC_1_SQRT_2, sat(40.0, 1.0e6, 0.5));
            let c = gain_db(&mut biased, f, 1.0);
            assert!((a - c).abs() < 0.05, "{f} Hz mit Vormagnetisierung: {c:.3} dB gegen {a:.3} dB");
        }
    }

    #[test]
    fn saturation_distorts_the_bass_strongly_but_not_the_treble() {
        // Bemessung: 200 V bei 40 Hz
        let thd = |freq: f64, amp: f64| {
            let mut t = Transformer::with(FS, 40.0, 20_000.0, FRAC_1_SQRT_2, sat(40.0, 200.0, 0.0));
            let (s, bin) = spectrum(&mut t, freq, amp);
            harmonics_dbc(&s, bin, 8).1 * 100.0
        };
        let (low_small, low_big, low_huge) = (thd(25.0, 5.0), thd(25.0, 100.0), thd(25.0, 300.0));
        let treble = thd(1000.0, 300.0);
        assert!(low_small < 0.05, "kleiner Pegel muss sauber bleiben: {low_small:.3} %");
        assert!(low_big > 10.0 * low_small && low_big > 1.0, "{low_small:.3} % -> {low_big:.3} %");
        assert!(low_huge > low_big, "{low_big:.2} % -> {low_huge:.2} %");
        assert!(treble < 0.2, "bei 1 kHz sättigt der Kern nicht: {treble:.3} %");
    }

    #[test]
    fn saturation_gets_stronger_the_lower_the_frequency() {
        // Der Fluss wächst mit 1/f: gleiche Spannung verzerrt im Bass viel stärker
        let thd = |freq: f64| {
            let mut t = Transformer::with(FS, 40.0, 20_000.0, FRAC_1_SQRT_2, sat(40.0, 200.0, 0.0));
            let (s, bin) = spectrum(&mut t, freq, 150.0);
            harmonics_dbc(&s, bin, 8).1 * 100.0
        };
        let (a, b, c) = (thd(50.0), thd(100.0), thd(400.0));
        assert!(a > 1.5 * b && b > 3.0 * c, "50 Hz {a:.2} %, 100 Hz {b:.2} %, 400 Hz {c:.3} %");
    }

    #[test]
    fn dc_bias_creates_even_harmonics_and_symmetric_cores_only_odd() {
        let h = |bias: f64| {
            let mut t = Transformer::with(FS, 40.0, 20_000.0, FRAC_1_SQRT_2, sat(40.0, 200.0, bias));
            let (s, bin) = spectrum(&mut t, 40.0, 100.0);
            let (h, _) = harmonics_dbc(&s, bin, 3);
            (h[0], h[1])
        };
        let (h2_sym, h3_sym) = h(0.0);
        let (h2_bias, _) = h(0.4);
        assert!(h2_sym < -90.0, "H2 ohne Vormagnetisierung: {h2_sym:.1} dBc");
        assert!(h3_sym > h2_sym + 30.0, "H3 {h3_sym:.1} dBc gegen H2 {h2_sym:.1} dBc");
        assert!(h2_bias > -45.0 && h2_bias > h3_sym - 6.0, "H2 mit Vormagnetisierung: {h2_bias:.1} dBc");
    }

    #[test]
    fn single_ended_core_saturates_before_the_push_pull_core() {
        let thd = |sat_hz: f64, swing: f64, bias: f64| {
            let mut t = Transformer::with(FS, 30.0, 20_000.0, FRAC_1_SQRT_2, sat(sat_hz, swing, bias));
            let (s, bin) = spectrum(&mut t, 30.0, 100.0);
            harmonics_dbc(&s, bin, 8).1 * 100.0
        };
        let (single, push_pull) = (thd(40.0, 200.0, 0.25), thd(22.0, 300.0, 0.0));
        assert!(single > 3.0 * push_pull, "Eintakt {single:.2} %, Gegentakt {push_pull:.2} %");
    }

    #[test]
    fn leakage_resonance_peaks_before_the_roll_off_only_with_high_q() {
        let peak = |q: f64| {
            let mut t = Transformer::with(FS, 25.0, 20_000.0, q, None);
            let at = |t: &mut Transformer, f: f64| gain_db(t, f, 1.0);
            let (mid, top) = (at(&mut t, 1000.0), at(&mut t, 20_000.0));
            (mid, top)
        };
        let (mid, smooth) = peak(FRAC_1_SQRT_2);
        assert!((smooth - mid + 3.0).abs() < 0.3, "Butterworth: -3 dB an der Grenze, {smooth:.2} dB");
        let (_, resonant) = peak(1.5);
        assert!(resonant > mid + 3.0, "Q 1,5: Überhöhung {:.2} dB", resonant - mid);
    }

    #[test]
    fn reset_clears_the_core_state() {
        let mut t = Transformer::with(FS, 40.0, 20_000.0, FRAC_1_SQRT_2, sat(40.0, 200.0, 0.3));
        for n in 0..50_000 {
            t.process(300.0 * (2.0 * PI * 30.0 * n as f64 / FS).sin());
        }
        t.reset();
        assert_eq!(t.process(0.0), 0.0);
    }
}

#[cfg(test)]
mod miller_tests {
    use super::*;

    /// Stufe mit fester Verstärkung, nur für die Rechnung.
    struct Flat(f64);
    impl Stage for Flat {
        fn process(&mut self, x: f64) -> f64 {
            x * self.0
        }
        fn reset(&mut self) {}
        fn gain(&self) -> f64 {
            self.0
        }
    }

    #[test]
    fn corner_follows_the_miller_formula_for_inverting_and_follower_stages() {
        // Kathodenbasis, A = -60: C = 1,6 + 1,7·61 = 105,3 pF; 100 kΩ -> 15,1 kHz
        let m = MillerInput::new(Box::new(Flat(-60.0)), 192_000.0, 100_000.0, 1.0, 1.6, 1.7, false);
        assert!((m.input_capacitance_pf(-60.0) - 105.3).abs() < 1e-9);
        assert!((m.corner_hz() - 15_114.0).abs() < 30.0, "{}", m.corner_hz());
        // Kathodenfolger, A = +0,9: C = 1,7 + 1,6·0,1 = 1,86 pF -> 100 kΩ: 856 kHz
        let f = MillerInput::new(Box::new(Flat(0.9)), 192_000.0, 100_000.0, 1.0, 1.6, 1.7, true);
        assert!((f.input_capacitance_pf(0.9) - 1.86).abs() < 1e-9);
        assert!(f.corner_hz() > 800_000.0);
        // ohne Quellwiderstand oder ohne Kapazität kein Filter
        assert!(MillerInput::new(Box::new(Flat(-60.0)), 192_000.0, 0.0, 1.0, 1.6, 1.7, false).corner_hz().is_infinite());
        assert!(MillerInput::new(Box::new(Flat(-60.0)), 192_000.0, 1e5, 1.0, 0.0, 0.0, false).corner_hz().is_infinite());
    }

    #[test]
    fn the_filter_really_attenuates_by_3_db_at_the_corner_and_source_ohm_can_change() {
        let fs = 192_000.0;
        let mut m = MillerInput::new(Box::new(Flat(1.0)), fs, 100_000.0, 1.0, 1.6, 1.7, false);
        // Verstärkung 1: Millerfaktor 0, C = Cgk = 1,6 pF; mit 3 MΩ liegt die Grenze bei 33 kHz
        m.set_source_ohm(3.0e6);
        let fc = m.corner_hz();
        assert!((fc - 1.0 / (2.0 * PI * 3.0e6 * 1.6e-12)).abs() < 1.0);
        let n = 400_000;
        let amp = |m: &mut MillerInput, f: f64| {
            m.reset();
            let mut peak: f64 = 0.0;
            for i in 0..n {
                let y = m.process((2.0 * PI * f * i as f64 / fs).sin());
                if i > n / 2 {
                    peak = peak.max(y.abs());
                }
            }
            peak
        };
        let ratio_db = 20.0 * (amp(&mut m, fc) / amp(&mut m, fc / 20.0)).log10();
        assert!((ratio_db + 3.0).abs() < 0.3, "{ratio_db:.2} dB am Eckpunkt");
        m.set_source_ohm(0.0);
        assert!(m.corner_hz().is_infinite());
    }

    #[test]
    fn peek_predicts_process_without_changing_the_state() {
        let mut tr = Transformer::with(192_000.0, 25.0, 30_000.0, 0.8, Some(CoreSaturation { sat_hz: 22.0, swing_v: 300.0, dc_bias: 0.0 }));
        let mut m = MillerInput::new(Box::new(Attenuator::new(20.0)), 192_000.0, 100_000.0, 1.0, 1.6, 1.7, false);
        for n in 0..500 {
            let x = 40.0 * (n as f64 * 0.05).sin();
            let (p1, p2) = (tr.peek(x), tr.peek(x));
            assert_eq!(p1, p2, "peek verändert den Zustand");
            assert!((tr.process(x) - p1).abs() < 1e-9, "Übertrager, n = {n}");
            let q = m.peek(x * 0.01);
            assert!((m.process(x * 0.01) - q).abs() < 1e-9, "Miller-Eingang, n = {n}");
        }
    }
}
