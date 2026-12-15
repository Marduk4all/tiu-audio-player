//! Reine Rechenkerne für das Röhrenmodell, ohne Ein-/Ausgabe.
//!
//! * [`tube`]: Röhren als austauschbare Rechenvorschrift (Trait [`tube::Tube`])
//! * [`triode`]: Kathodenbasisstufe mit vorab gelöster Arbeitsgerade
//! * [`stage`]: austauschbare Stufen (Trait [`stage::Stage`])
//! * [`circuit`]: Katalog aus Röhren und Schaltungen (TOML), Vorstufe und Endstufe als Steckplätze
//! * [`model`]: das Röhrenmodell mit Bypass, Oversampling und Lautheitsabgleich
//! * [`oversample`], [`filters`], [`table`]: Bausteine
//! * [`analysis`]: FFT und Oberwellenmessung für Tests und Kommandozeilenwerkzeug

pub mod analysis;
pub mod circuit;
pub mod filters;
pub mod interference;
pub mod model;
pub mod oversample;
pub mod phase;
pub mod power;
pub mod speaker;
pub mod tolerance;
pub mod stage;
pub mod supply;
pub mod table;
pub mod triode;
pub mod tube;

pub use circuit::{Catalog, Slot, TableCache};
pub use model::TubeModel;
pub use stage::Feature;
pub use tolerance::Tolerance;
