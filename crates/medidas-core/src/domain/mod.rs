//! Dominio: imágenes de referencia, calibración, unidades, incertidumbre y
//! herramientas de medición. Rust puro, sin GTK ni E/S.
//!
//! Todas las coordenadas son píxeles de la imagen original
//! ([`Point`]); los resultados salen ya convertidos y formateables
//! ([`Reading`], [`Quantity`]).

mod calibration;
mod document;
mod error;
mod geometry;
mod guide;
mod image;
mod lineup;
mod measurement;
pub mod presets;
mod report;
mod tools;
mod units;

pub use calibration::{
    Calibration, RealLength, Reference, ReferenceKind, ReferenceSource, UniformScale,
    DEFAULT_MARKING_ERROR_PX, DISCREPANCY_WARNING, MAX_MARKING_ERROR_PX, MAX_PATH_POINTS,
    MAX_REAL_LENGTH,
};
pub use document::{Document, GuideId, ImageId, MeasurementId, ReferenceId, UnitId};
pub use error::DomainError;
pub use geometry::{Point, MAX_COORDINATE, MIN_LENGTH_PX};
pub use guide::{Guide, GuideLevel, GuideOrientation, MAX_GUIDES};
pub use image::{ImageBytes, ImageParts, ReferenceImage};
pub use lineup::{Comparison, ComparisonRow, Contender, MAX_LINEUP};
pub use measurement::{Bwh, GirthReading, Measurement, Reading, SheetReading, SheetValue};
pub use presets::{Canon, Preset, PresetFamily, PresetValue};
pub use tools::{
    Angle, Axis, Distance, Division, Ellipse, Girth, GirthZone, HeadRuler, Landmark, Polyline,
    Projected, Ratio, Rectangle, Shape, Sheet, ToolInput, ToolKind, GIRTH_MODEL_UNCERTAINTY,
};
pub use units::{
    decimals_for, decimals_for_value, format_number, CustomUnit, Dimension, Estimate, LengthUnit,
    Quantity, Unit,
};

pub(crate) use document::validate_marking_error;

/// Longitud máxima de cualquier nombre, en bytes UTF-8.
pub const MAX_NAME_BYTES: usize = 1024;

/// Recorta espacios y valida un nombre. Reutiliza la cadena si no hay nada
/// que recortar.
pub(crate) fn normalize_name(name: String) -> Result<String, DomainError> {
    let trimmed = name.trim();
    if trimmed.is_empty() {
        return Err(DomainError::EmptyName);
    }
    if trimmed.len() > MAX_NAME_BYTES {
        return Err(DomainError::NameTooLong {
            max_bytes: MAX_NAME_BYTES,
        });
    }
    if trimmed.len() == name.len() {
        Ok(name)
    } else {
        Ok(trimmed.to_owned())
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn names_are_trimmed_and_bounded() {
        assert_eq!(normalize_name("  Altura ".into()).unwrap(), "Altura");
        assert_eq!(normalize_name(" \t".into()), Err(DomainError::EmptyName));
        assert!(matches!(
            normalize_name("x".repeat(MAX_NAME_BYTES + 1)),
            Err(DomainError::NameTooLong { .. })
        ));
    }
}
