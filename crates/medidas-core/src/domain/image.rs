use std::fmt;
use std::sync::Arc;

use super::calibration::{self, path_sigma};
use super::guide;
use super::units::scale_estimate;
use super::{
    normalize_name, Calibration, CustomUnit, Dimension, DomainError, Estimate, Guide, GuideId,
    GuideOrientation, ImageId, LengthUnit, Measurement, MeasurementId, Point, Quantity, Reference,
    ReferenceId, Unit, UnitId, MAX_GUIDES,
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
/// imagen tiene su escala de píxel), sus unidades personalizadas, sus
/// medidas y sus líneas guía (con el suelo opcional).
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
    guides: Vec<Guide>,
    /// Guía horizontal de `guides` que hace de suelo.
    ground: Option<GuideId>,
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
            guides: Vec::new(),
            ground: None,
        })
    }

    /// Completa una imagen reconstruida con [`ReferenceImage::restore`] con
    /// sus guías y su suelo (persistencia). Rechaza más de [`MAX_GUIDES`]
    /// guías ([`DomainError::TooManyGuides`]), posiciones fuera de la imagen
    /// ([`DomainError::GuideOutsideImage`]) y un suelo que no es una guía de
    /// la lista ([`DomainError::UnknownGuide`]) o no es horizontal
    /// ([`DomainError::GroundNotHorizontal`]). La unicidad de ids la
    /// comprueba [`super::Document::restore`].
    pub fn with_guides(
        mut self,
        guides: Vec<Guide>,
        ground: Option<GuideId>,
    ) -> Result<Self, DomainError> {
        if guides.len() > MAX_GUIDES {
            return Err(DomainError::TooManyGuides { max: MAX_GUIDES });
        }
        for g in &guides {
            self.check_guide_position(g.orientation(), g.position())?;
        }
        if let Some(id) = ground {
            check_ground(&guides, id)?;
        }
        self.guides = guides;
        self.ground = ground;
        Ok(self)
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

    /// Líneas guía de la imagen, en orden de creación.
    pub fn guides(&self) -> &[Guide] {
        &self.guides
    }

    pub fn guide(&self, id: GuideId) -> Option<&Guide> {
        self.guides.iter().find(|g| g.id() == id)
    }

    /// Guía horizontal que hace de suelo, si hay.
    pub fn ground(&self) -> Option<GuideId> {
        self.ground
    }

    /// Nombre por defecto para una guía nueva: «Guía 3».
    pub fn suggest_guide_name(&self) -> String {
        guide::suggest_name(&self.guides)
    }

    /// Comprueba que una guía con esa orientación puede estar en
    /// `position`: finita y dentro de la imagen (`0 ..= alto` si es
    /// horizontal, `0 ..= ancho` si es vertical).
    pub fn check_guide_position(
        &self,
        orientation: GuideOrientation,
        position: f64,
    ) -> Result<(), DomainError> {
        let extent = match orientation {
            GuideOrientation::Horizontal => self.height,
            GuideOrientation::Vertical => self.width,
        };
        // `contains` es falso para NaN; ±∞ quedan fuera del rango.
        if (0.0..=f64::from(extent)).contains(&position) {
            Ok(())
        } else {
            Err(DomainError::GuideOutsideImage)
        }
    }

    /// Ajusta `point` a las guías de la imagen: su `y` pasa a la de la
    /// horizontal más cercana si está a `tolerance_px` o menos (píxeles de
    /// imagen), y su `x` a la de la vertical más cercana con la misma regla;
    /// cada eje por separado, así que un punto puede pegarse a una
    /// horizontal y a una vertical a la vez. A igual distancia gana la
    /// primera de [`ReferenceImage::guides`]. Sin guías, o con una
    /// tolerancia ≤ 0 o no finita, devuelve el punto tal cual.
    pub fn snap_to_guides(&self, point: Point, tolerance_px: f64) -> Point {
        guide::snap(&self.guides, point, tolerance_px)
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

    pub(crate) fn guide_mut(&mut self, id: GuideId) -> Result<&mut Guide, DomainError> {
        self.guides
            .iter_mut()
            .find(|g| g.id() == id)
            .ok_or(DomainError::UnknownGuide(id))
    }

    /// Inserta una guía en `index` (recortado al final) y, con `ground`, la
    /// hace suelo. Falla sin tocar nada si ya hay [`MAX_GUIDES`], si
    /// `ground` y la imagen ya tiene suelo o la guía no es horizontal.
    pub(crate) fn insert_guide(
        &mut self,
        index: usize,
        guide: Guide,
        ground: bool,
    ) -> Result<(), DomainError> {
        if self.guides.len() >= MAX_GUIDES {
            return Err(DomainError::TooManyGuides { max: MAX_GUIDES });
        }
        if ground {
            if self.ground.is_some() {
                return Err(DomainError::GroundAlreadySet);
            }
            if guide.orientation() != GuideOrientation::Horizontal {
                return Err(DomainError::GroundNotHorizontal);
            }
            self.ground = Some(guide.id());
        }
        let index = index.min(self.guides.len());
        self.guides.insert(index, guide);
        Ok(())
    }

    /// Quita una guía; si era el suelo, la imagen se queda sin suelo.
    /// Devuelve su posición en la lista, la guía y si era el suelo.
    pub(crate) fn remove_guide(
        &mut self,
        id: GuideId,
    ) -> Result<(usize, Guide, bool), DomainError> {
        let index = self
            .guides
            .iter()
            .position(|g| g.id() == id)
            .ok_or(DomainError::UnknownGuide(id))?;
        let was_ground = self.ground == Some(id);
        if was_ground {
            self.ground = None;
        }
        Ok((index, self.guides.remove(index), was_ground))
    }

    /// Cambia el suelo (validado: guía horizontal de la imagen) y devuelve
    /// el anterior.
    pub(crate) fn replace_ground(
        &mut self,
        ground: Option<GuideId>,
    ) -> Result<Option<GuideId>, DomainError> {
        if let Some(id) = ground {
            check_ground(&self.guides, id)?;
        }
        Ok(std::mem::replace(&mut self.ground, ground))
    }
}

/// `id` es una guía horizontal de `guides`.
fn check_ground(guides: &[Guide], id: GuideId) -> Result<(), DomainError> {
    let g = guides
        .iter()
        .find(|g| g.id() == id)
        .ok_or(DomainError::UnknownGuide(id))?;
    if g.orientation() == GuideOrientation::Horizontal {
        Ok(())
    } else {
        Err(DomainError::GroundNotHorizontal)
    }
}
