//! Capa de aplicación: casos de uso sobre un documento con deshacer/rehacer
//! y el puerto de persistencia.

mod change;
mod editor;
mod history;
mod ports;

pub use editor::{Editor, SaveError, DEFAULT_HISTORY_LIMIT};
pub use ports::DocumentStore;
