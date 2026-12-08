use std::fmt;

use super::units::write_estimate;
use super::{normalize_name, DomainError, Estimate, MeasurementId, Quantity, Shape};

/// Medida colocada sobre una imagen: id estable, nombre editable y forma.
#[derive(Debug, Clone, PartialEq)]
pub struct Measurement {
    id: MeasurementId,
    name: String,
    shape: Shape,
}

impl Measurement {
    pub fn new(id: MeasurementId, name: String, shape: Shape) -> Result<Self, DomainError> {
        Ok(Self {
            id,
            name: normalize_name(name)?,
            shape,
        })
    }

    pub fn id(&self) -> MeasurementId {
        self.id
    }

    pub fn name(&self) -> &str {
        &self.name
    }

    pub fn shape(&self) -> &Shape {
        &self.shape
    }

    /// `name` debe venir ya normalizado.
    pub(crate) fn replace_name(&mut self, name: String) -> String {
        std::mem::replace(&mut self.name, name)
    }

    pub(crate) fn replace_shape(&mut self, shape: Shape) -> Shape {
        std::mem::replace(&mut self.shape, shape)
    }

    pub(crate) fn shape_mut(&mut self) -> &mut Shape {
        &mut self.shape
    }
}

/// Resultado de evaluar una medida, ya en la unidad de visualización y con
/// su margen. Toma prestados los símbolos del documento: se calcula, se
/// muestra y se descarta.
#[derive(Debug, Clone, Copy, PartialEq)]
pub enum Reading<'a> {
    Length(Quantity<'a>),
    /// Grados.
    Angle(Estimate),
    Rectangle {
        width: Quantity<'a>,
        height: Quantity<'a>,
        area: Quantity<'a>,
    },
    /// Cociente adimensional.
    Ratio(Estimate),
}

/// Formatos: `172 cm ± 4`, `90,0° ± 1,1`, `30 cm × 40 cm · 1200 cm²`,
/// `0,482 ± 0,006`.
impl fmt::Display for Reading<'_> {
    fn fmt(&self, f: &mut fmt::Formatter<'_>) -> fmt::Result {
        match self {
            Reading::Length(q) => q.fmt(f),
            Reading::Angle(e) => write_estimate(f, e.value, e.margin, "°"),
            Reading::Rectangle {
                width,
                height,
                area,
            } => write!(f, "{width} × {height} · {area}"),
            Reading::Ratio(e) => e.fmt(f),
        }
    }
}
