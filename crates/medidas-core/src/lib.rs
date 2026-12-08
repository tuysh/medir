//! Núcleo de la aplicación de medidas de personajes.
//!
//! Capas (la dependencia va siempre hacia dentro):
//!
//! - [`domain`]: medidas, unidades, calibración, incertidumbre y herramientas.
//!   Rust puro, sin E/S.
//! - [`app`]: casos de uso sobre un documento ([`app::Editor`]), con
//!   deshacer/rehacer, y el único puerto necesario ([`app::DocumentStore`]).
//! - [`adapters`]: implementación del puerto de persistencia con el formato
//!   propio `.lum`.
//!
//! El crate no depende de GTK ni de ninguna biblioteca de sistema, y no
//! decodifica imágenes: guarda sus bytes tal cual.

pub mod adapters;
pub mod app;
pub mod domain;

pub use adapters::lum::{LumError, LumStore};
pub use app::{DocumentStore, Editor, SaveError};
pub use domain::*;
