use std::fmt;
use std::sync::Arc;

use super::calibration::{self, path_sigma};
use super::units::scale_estimate;
use super::{
    normalize_name, Calibration, CustomUnit, Dimension, DomainError, Estimate, ImageId, LengthUnit,
    Measurement, MeasurementId, Quantity, Reference, ReferenceId, Unit, UnitId,
};

/// Bytes codificados (PNG, JPEG…) de una imagen, tal como se importaron. El
/// núcleo nunca los decodifica.
///
/// Se comparten por referencia: clonar es barato y no copia los datos, de
/// modo que el historial de deshacer y la UI pueden retenerlos sin
/// duplicarlos. Implementa `AsRef<[u8]> + Send + Sync + 'static`, así que se
/// puede entregar a `glib::Bytes::from_owned` sin copiar.
#[derive(Clone)]
pub struct ImageBytes(Arc<Vec<u8>>);

impl ImageBytes {
    /// Toma posesión del `Vec` sin copiarlo.
    pub fn new(bytes: Vec<u8>) -> Self {
        Self(Arc::new(bytes))
    }

    pub fn as_slice(&self) -> &[u8] {
        &self.0
    }

    pub fn len(&self) -> usize {
        self.0.len()
    }

    pub fn is_empty(&self) -> bool {
        self.0.is_empty()
    }

    /// `true` si ambos comparten el mismo búfer en memoria.
    pub fn shares_buffer_with(&self, other: &ImageBytes) -> bool {
        Arc::ptr_eq(&self.0, &other.0)
    }
}

impl From<Vec<u8>> for ImageBytes {
    fn from(bytes: Vec<u8>) -> Self {
        Self::new(bytes)
    }
}

impl AsRef<[u8]> for ImageBytes {
    fn as_ref(&self) -> &[u8] {
        &self.0
    }
}

impl PartialEq for ImageBytes {
    fn eq(&self, other: &Self) -> bool {
        self.shares_buffer_with(other) || self.0 == other.0
    }
}

impl Eq for ImageBytes {}

impl fmt::Debug for ImageBytes {
    fn fmt(&self, f: &mut fmt::Formatter<'_>) -> fmt::Result {
        write!(f, "ImageBytes({} bytes)", self.0.len())
    }
}

/// Piezas para reconstruir una imagen (usado por la persistencia).
#[derive(Debug)]
pub struct ImageParts {
    pub id: ImageId,
    pub name: String,
    pub bytes: ImageBytes,
    pub width: u32,
    pub height: u32,
    pub display_unit: Unit,
    pub references: Vec<Reference>,
    pub custom_units: Vec<CustomUnit>,
    pub measurements: Vec<Measurement>,
}

/// Imagen de referencia del documento, con su calibración propia (cada
/// imagen tiene su escala de píxel), sus unidades personalizadas y sus
/// medidas.
#[derive(Debug, Clone, PartialEq)]
pub struct ReferenceImage {
    id: ImageId,
    name: String,
    bytes: ImageBytes,
    width: u32,
    height: u32,
    display_unit: Unit,
    references: Vec<Reference>,
    custom_units: Vec<CustomUnit>,
    measurements: Vec<Measurement>,
}

impl ReferenceImage {
    pub(crate) fn new(
        id: ImageId,
        name: String,
        bytes: ImageBytes,
        width: u32,
        height: u32,
    ) -> Result<Self, DomainError> {
        Self::restore(ImageParts {
            id,
            name,
            bytes,
            width,
            height,
            display_unit: Unit::Pixel,
            references: Vec::new(),
            custom_units: Vec::new(),
            measurements: Vec::new(),
        })
    }

    /// Reconstruye una imagen validando nombre y tamaño. La unicidad de ids
    /// la comprueba [`super::Document::restore`]. Se toleran una unidad de
    /// visualización que ya no existe (se muestra en píxeles) y proporciones
    /// cuya medida se borró: ambos estados son alcanzables editando.
    pub fn restore(parts: ImageParts) -> Result<Self, DomainError> {
        if parts.width == 0 || parts.height == 0 {
            return Err(DomainError::InvalidImageSize);
        }
        Ok(Self {
            id: parts.id,
            name: normalize_name(parts.name)?,
            bytes: parts.bytes,
            width: parts.width,
            height: parts.height,
            display_unit: parts.display_unit,
            references: parts.references,
            custom_units: parts.custom_units,
            measurements: parts.measurements,
        })
    }

    pub fn id(&self) -> ImageId {
        self.id
    }

    pub fn name(&self) -> &str {
        &self.name
    }

    pub fn bytes(&self) -> &ImageBytes {
        &self.bytes
    }

    /// Ancho en píxeles, tal como lo indicó quien importó la imagen.
    pub fn width(&self) -> u32 {
        self.width
    }

    pub fn height(&self) -> u32 {
        self.height
    }

    /// Unidad en la que se muestran los resultados de esta imagen.
    pub fn display_unit(&self) -> Unit {
        self.display_unit
    }

    pub fn references(&self) -> &[Reference] {
        &self.references
    }

    pub fn reference(&self, id: ReferenceId) -> Option<&Reference> {
        self.references.iter().find(|r| r.id() == id)
    }

    pub fn custom_units(&self) -> &[CustomUnit] {
        &self.custom_units
    }

    pub fn custom_unit(&self, id: UnitId) -> Option<&CustomUnit> {
        self.custom_units.iter().find(|u| u.id() == id)
    }

    pub fn measurements(&self) -> &[Measurement] {
        &self.measurements
    }

    pub fn measurement(&self, id: MeasurementId) -> Option<&Measurement> {
        self.measurements.iter().find(|m| m.id() == id)
    }

    /// Calibración combinada de las referencias, o `None` sin referencias.
    /// Prefiere [`super::Document::calibration`], que aplica el error de
    /// marcado del documento.
    pub fn calibration(&self, marking_error_px: f64) -> Option<Calibration> {
        Calibration::from_references(&self.references, marking_error_px)
    }

    /// Unidades en las que se pueden expresar resultados ahora mismo:
    /// píxeles, las reales si hay calibración y las personalizadas.
    pub fn available_units(&self) -> impl Iterator<Item = Unit> + '_ {
        let real: &[LengthUnit] = if self.references.is_empty() {
            &[]
        } else {
            &LengthUnit::ALL
        };
        std::iter::once(Unit::Pixel)
            .chain(real.iter().map(|&u| Unit::Length(u)))
            .chain(self.custom_units.iter().map(|u| Unit::Custom(u.id())))
    }

    /// Factor unidad/píxel, su incertidumbre relativa y el símbolo.
    pub(crate) fn unit_factor(
        &self,
        unit: Unit,
        marking_error_px: f64,
    ) -> Result<(f64, f64, &str), DomainError> {
        match unit {
            Unit::Pixel => Ok((1.0, 0.0, "px")),
            Unit::Length(u) => match self.calibration(marking_error_px) {
                Some(Calibration::Uniform(s)) => Ok((
                    s.meters_per_pixel() / u.meters(),
                    s.relative_uncertainty(),
                    u.symbol(),
                )),
                None => Err(DomainError::NotCalibrated),
            },
            Unit::Custom(id) => {
                let cu = self.custom_unit(id).ok_or(DomainError::UnknownUnit(id))?;
                let h = cu.pixels_per_unit();
                Ok((1.0 / h, path_sigma(marking_error_px, 2) / h, cu.name()))
            }
        }
    }

    /// Convierte un valor en píxeles a `preferred`; si no se puede, lo deja
    /// en píxeles (la UI lo detecta mirando `Quantity::unit`).
    pub(crate) fn quantity(
        &self,
        px: Estimate,
        dimension: Dimension,
        preferred: Unit,
        marking_error_px: f64,
    ) -> Quantity<'_> {
        let (unit, (factor, rel, symbol)) = match self.unit_factor(preferred, marking_error_px) {
            Ok(f) => (preferred, f),
            Err(_) => (Unit::Pixel, (1.0, 0.0, "px")),
        };
        let e = scale_estimate(px.value, px.margin, factor, rel, dimension);
        Quantity {
            value: e.value,
            margin: e.margin,
            unit,
            symbol,
            dimension,
        }
    }

    pub(crate) fn deviations(&self, marking_error_px: f64) -> Vec<(ReferenceId, f64)> {
        calibration::deviations(&self.references, marking_error_px)
    }

    // --- Mutadores: solo los usa la capa de aplicación (con deshacer). ---

    pub(crate) fn replace_name(&mut self, name: String) -> String {
        std::mem::replace(&mut self.name, name)
    }

    pub(crate) fn replace_display_unit(&mut self, unit: Unit) -> Unit {
        std::mem::replace(&mut self.display_unit, unit)
    }

    pub(crate) fn replace_references(&mut self, refs: Vec<Reference>) -> Vec<Reference> {
        std::mem::replace(&mut self.references, refs)
    }

    pub(crate) fn reference_mut(&mut self, id: ReferenceId) -> Result<&mut Reference, DomainError> {
        self.references
            .iter_mut()
            .find(|r| r.id() == id)
            .ok_or(DomainError::UnknownReference(id))
    }

    pub(crate) fn insert_unit(&mut self, index: usize, unit: CustomUnit) {
        let index = index.min(self.custom_units.len());
        self.custom_units.insert(index, unit);
    }

    pub(crate) fn remove_unit(&mut self, id: UnitId) -> Result<(usize, CustomUnit), DomainError> {
        let index = self
            .custom_units
            .iter()
            .position(|u| u.id() == id)
            .ok_or(DomainError::UnknownUnit(id))?;
        Ok((index, self.custom_units.remove(index)))
    }

    pub(crate) fn insert_measurement(&mut self, index: usize, m: Measurement) {
        let index = index.min(self.measurements.len());
        self.measurements.insert(index, m);
    }

    pub(crate) fn remove_measurement(
        &mut self,
        id: MeasurementId,
    ) -> Result<(usize, Measurement), DomainError> {
        let index = self
            .measurements
            .iter()
            .position(|m| m.id() == id)
            .ok_or(DomainError::UnknownMeasurement(id))?;
        Ok((index, self.measurements.remove(index)))
    }

    pub(crate) fn measurement_mut(
        &mut self,
        id: MeasurementId,
    ) -> Result<&mut Measurement, DomainError> {
        self.measurements
            .iter_mut()
            .find(|m| m.id() == id)
            .ok_or(DomainError::UnknownMeasurement(id))
    }
}
