use super::{RawReading, Shape};
use crate::domain::units::{quotient, scale_estimate};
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
        self.evaluate_as(doc, false)
    }

    /// Cuántas cabezas mide `numerador` si `denominador` es un alto de
    /// cabeza: una regla de cabezas o una ficha como denominador aporta su
    /// cabeza (no su estatura). Con la misma regla (o ficha) en ambos lados se devuelven sus propias
    /// cabezas, con el margen que tiene en cuenta que la coronilla es común
    /// a estatura y cabeza (el cociente genérico los trataría como
    /// independientes y sobrestimaría el margen).
    pub(crate) fn evaluate_heads(&self, doc: &Document) -> Result<Estimate, DomainError> {
        if self.numerator == self.denominator {
            if let Some((_, m)) = doc.find_measurement(self.numerator) {
                if let Some(estimates) = m.shape().head_estimates(doc.marking_error_px()) {
                    return Ok(estimates?[2]);
                }
            }
        }
        self.evaluate_as(doc, true)
    }

    /// `head_denominator`: el denominador se lee como alto de cabeza.
    fn evaluate_as(&self, doc: &Document, head_denominator: bool) -> Result<Estimate, DomainError> {
        let (mag_a, img_a, a) = magnitude(doc, self.numerator, false)?;
        if self.numerator == self.denominator {
            // x/x = 1 exactamente: los errores de numerador y denominador
            // son el mismo y se cancelan por completo.
            return if a.value > 0.0 {
                Ok(Estimate::exact(1.0))
            } else {
                Err(DomainError::DivisionByZero)
            };
        }
        let (mag_b, img_b, b) = magnitude(doc, self.denominator, head_denominator)?;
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
        Ok(quotient(a, b))
    }
}

/// Magnitud de la medida `id`. Con `as_head`, una regla de cabezas o una
/// ficha aporta su alto de cabeza en vez de su estatura.
fn magnitude(
    doc: &Document,
    id: MeasurementId,
    as_head: bool,
) -> Result<(Magnitude, crate::domain::ImageId, Estimate), DomainError> {
    let (image, m) = doc
        .find_measurement(id)
        .ok_or(DomainError::MissingReference(id))?;
    if matches!(m.shape(), Shape::Ratio(_)) {
        return Err(DomainError::NestedRatio);
    }
    // Las longitudes (incluida la estatura de una regla de cabezas o de una
    // ficha, que no depende del resto de puntos) salen de `length_px`; el
    // resto (también el perímetro de un contorno), de su lectura.
    let e = doc.marking_error_px();
    let head = if as_head {
        m.shape().head_estimates(e)
    } else {
        None
    };
    let raw = match (head, m.shape().length_px(e)) {
        (Some(estimates), _) => {
            let [_, head, _] = estimates?;
            RawReading::Length {
                px: head.value,
                sigma: head.margin,
            }
        }
        (None, Some((px, sigma))) => RawReading::Length { px, sigma },
        (None, None) => m.shape().raw(doc, image.id())?,
    };
    let (mag, est) = match raw {
        RawReading::Length { px, sigma } => (
            Magnitude::Spatial(Dimension::Length),
            Estimate::new(px, sigma),
        ),
        // No se alcanza (`length_px` intercepta reglas y fichas); red de
        // seguridad.
        RawReading::HeadRuler { stature, .. } => (Magnitude::Spatial(Dimension::Length), stature),
        RawReading::Sheet(s) => (Magnitude::Spatial(Dimension::Length), s.stature),
        // El contorno cuenta como longitud por su perímetro (cintura/cadera).
        RawReading::Girth(g) => (Magnitude::Spatial(Dimension::Length), g.perimeter),
        RawReading::Rectangle {
            width,
            height,
            sigma,
        } => (
            Magnitude::Spatial(Dimension::Area),
            Estimate::new(width * height, sigma * width.hypot(height)),
        ),
        RawReading::Ellipse { area, .. } => (Magnitude::Spatial(Dimension::Area), area),
        RawReading::Division { total, .. } => (Magnitude::Spatial(Dimension::Length), total),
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
