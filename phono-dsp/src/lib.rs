//! Reine Rechenkerne für die Phonostrecke (Schallplatte), ohne Ein-/Ausgabe.
//!
//! Die Strecke sitzt im Signalweg **vor** dem Röhrenmodell (`tube-dsp`) und bleibt davon getrennt:
//! Datei → Platte (Schneidseite → Rille → Tonabnehmer → RIAA) → Röhre → Lautsprecher.
//!
//! Stand P2: Schneidkennlinie (RIAA-Vorverzerrung), Abtastverzerrung der Nadel, Klirr und Resonanz des
//! Tonabnehmers, RIAA-Entzerrung mit Bauteilstreuung.
//!
//! * [`arm`]: Tonarmresonanz
//! * [`biquad`]: Filter zweiter Ordnung, Entwurf aus analogen Polynomen
//! * [`riaa`]: Vorverzerrung und Entzerrung
//! * [`preamp`]: Röhren-Phonovorstufe aus Bauteilen
//! * [`sut`]: MC-Übertrager
//! * [`cutside`]: Mastering-Limiter, Bassmono, Vertikalbegrenzung, Kanaltrennung
//! * [`groove`]: Nadel in der Rille (Abtastverzerrung) und Klirr des Tonabnehmers
//! * [`cartridge`]: Ersatzschaltbild und Katalog der Tonabnehmer
//! * [`model`]: das Phonomodell mit Bypass, Oversampling und Eigenschaftsschaltern

pub mod arm;
pub mod biquad;
pub mod cartridge;
pub mod cutside;
pub mod disturb;
pub mod groove;
pub mod model;
pub mod preamp;
pub mod riaa;
pub mod sut;

pub use cartridge::{CartridgeSpec, Kind, cartridges};
pub use groove::{StylusSpec, styli};
pub use model::{PhonoFeature, PhonoLevel, PhonoModel, PhonoSettings};
pub use preamp::PhonoPreamp;
pub use sut::StepUp;
