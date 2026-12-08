use super::{RawReading, Shape};
use crate::domain::units::scale_estimate;
use crate::domain::{Calibration, Dimension, Document, DomainError, Estimate, MeasurementId};

/// Proporción entre dos medidas existentes (p. ej. piernas / altura total).
///
/// Las medidas pueden estar en imágenes distintas si ambas están calibradas.
/// Si se borra una de ellas, la proporción queda pendiente y devuelve
/// [`DomainError::MissingReference`] hasta que se deshaga el borrado.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub struct Ratio {
    numerator: MeasurementId,
    denominator: MeasurementId,
}

/// Magnitud comparable de una medida.
#[derive(Clone, Copy, PartialEq)]
enum Magnitude {
    Spatial(Dimension),
    Angle,
}

impl Ratio {
    pub fn new(numerator: MeasurementId, denominator: MeasurementId) -> Self {
        Self {
            numerator,
            denominator,
        }
    }

    pub fn numerator(&self) -> MeasurementId {
        self.numerator
    }

    pub fn denominator(&self) -> MeasurementId {
        self.denominator
    }

    pub(crate) fn evaluate(&self, doc: &Document) -> Result<Estimate, DomainError> {
        let (mag_a, img_a, a) = magnitude(doc, self.numerator)?;
        if self.numerator == self.denominator {
            // x/x = 1 exactamente: los errores de numerador y denominador
            // son el mismo y se cancelan por completo.
            return if a.value > 0.0 {
                Ok(Estimate::exact(1.0))
            } else {
                Err(DomainError::DivisionByZero)
            };
        }
        let (mag_b, img_b, b) = magnitude(doc, self.denominator)?;
        if mag_a != mag_b {
            return Err(DomainError::DimensionMismatch);
        }
        let (a, b) = match mag_a {
            // Misma imagen o ángulos: la escala se cancela.
            Magnitude::Spatial(dim) if img_a != img_b => (
                to_meters(doc, img_a, dim, a)?,
                to_meters(doc, img_b, dim, b)?,
            ),
            _ => (a, b),
        };
        if b.value.is_nan() || b.value <= 0.0 {
            return Err(DomainError::DivisionByZero);
        }
        let value = a.value / b.value;
        let rel = a.relative_margin().hypot(b.relative_margin());
        Ok(Estimate::new(value, value.abs() * rel))
    }
}

fn magnitude(
    doc: &Document,
    id: MeasurementId,
) -> Result<(Magnitude, crate::domain::ImageId, Estimate), DomainError> {
    let (image, m) = doc
        .find_measurement(id)
        .ok_or(DomainError::MissingReference(id))?;
    if matches!(m.shape(), Shape::Ratio(_)) {
        return Err(DomainError::NestedRatio);
    }
    // Las longitudes (incluida la estatura de una regla de cabezas, que no
    // depende del mentón) salen de `length_px`; el resto, de su lectura.
    let raw = match m.shape().length_px(doc.marking_error_px()) {
        Some((px, sigma)) => RawReading::Length { px, sigma },
        None => m.shape().raw(doc)?,
    };
    let (mag, est) = match raw {
        RawReading::Length { px, sigma } => (
            Magnitude::Spatial(Dimension::Length),
            Estimate::new(px, sigma),
        ),
        RawReading::HeadRuler { stature, .. } => (Magnitude::Spatial(Dimension::Length), stature),
        RawReading::Rectangle {
            width,
            height,
            sigma,
        } => (
            Magnitude::Spatial(Dimension::Area),
            Estimate::new(width * height, sigma * width.hypot(height)),
        ),
        RawReading::Angle(e) => (Magnitude::Angle, e),
        RawReading::Ratio(_) => return Err(DomainError::NestedRatio),
    };
    Ok((mag, image.id(), est))
}

fn to_meters(
    doc: &Document,
    image: crate::domain::ImageId,
    dim: Dimension,
    px: Estimate,
) -> Result<Estimate, DomainError> {
    match doc.calibration(image) {
        Some(Calibration::Uniform(s)) => Ok(scale_estimate(
            px.value,
            px.margin,
            s.meters_per_pixel(),
            s.relative_uncertainty(),
            dim,
        )),
        None => Err(DomainError::IncomparableScales),
    }
}
