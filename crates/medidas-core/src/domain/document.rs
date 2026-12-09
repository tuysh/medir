use super::calibration::{path_sigma, DEFAULT_MARKING_ERROR_PX, MAX_MARKING_ERROR_PX};
use super::presets::stature_from_head;
use super::tools::{Ratio, RawReading, ToolKind};
use super::{
    Bwh, Calibration, Canon, Dimension, DomainError, Estimate, GirthReading, GirthZone, GuideLevel,
    GuideOrientation, LengthUnit, Measurement, Quantity, Reading, RealLength, ReferenceImage,
    Shape, SheetReading, Unit, MAX_LINEUP,
};

macro_rules! id_type {
    ($(#[$doc:meta])* $name:ident) => {
        $(#[$doc])*
        #[derive(Debug, Clone, Copy, PartialEq, Eq, Hash, PartialOrd, Ord)]
        pub struct $name(u64);

        impl $name {
            /// Construye el id a partir de su valor numérico (persistencia).
            pub const fn from_raw(raw: u64) -> Self {
                Self(raw)
            }

            pub const fn raw(self) -> u64 {
                self.0
            }
        }
    };
}

id_type!(
    /// Id estable de una imagen dentro del documento.
    ImageId
);
id_type!(
    /// Id estable de una medida. Único en todo el documento.
    MeasurementId
);
id_type!(
    /// Id estable de una unidad personalizada.
    UnitId
);
id_type!(
    /// Id estable de una referencia de calibración.
    ReferenceId
);
id_type!(
    /// Id estable de una línea guía.
    GuideId
);

/// Valor máximo admitido del contador de ids al reconstruir un documento:
/// deja margen de sobra para que `alloc_id` nunca desborde.
const MAX_NEXT_ID: u64 = u64::MAX / 2;

/// Documento: varias imágenes de referencia, cada una con su calibración y
/// sus medidas y sus guías, y la comparativa entre personajes. Los ids de
/// imágenes, medidas, unidades, referencias y guías salen de un único
/// contador y nunca se reutilizan.
#[derive(Debug, Clone, PartialEq)]
pub struct Document {
    images: Vec<ReferenceImage>,
    next_id: u64,
    marking_error_px: f64,
    /// Comparativa: medidas de longitud en orden, sin repetidos; la primera
    /// es la referencia. Puede contener ids de medidas borradas (entradas
    /// pendientes, ver [`Document::compare`]).
    lineup: Vec<MeasurementId>,
}

impl Default for Document {
    fn default() -> Self {
        Self::new()
    }
}

impl Document {
    pub fn new() -> Self {
        Self {
            images: Vec::new(),
            next_id: 1,
            marking_error_px: DEFAULT_MARKING_ERROR_PX,
            lineup: Vec::new(),
        }
    }

    /// Reconstruye un documento comprobando que los ids son únicos y menores
    /// que `next_id` y que el error de marcado es válido.
    pub fn restore(
        next_id: u64,
        marking_error_px: f64,
        images: Vec<ReferenceImage>,
    ) -> Result<Self, DomainError> {
        validate_marking_error(marking_error_px)?;
        if next_id == 0 || next_id > MAX_NEXT_ID {
            return Err(DomainError::InvalidIdCounter);
        }
        let mut ids: Vec<u64> = Vec::new();
        for img in &images {
            ids.push(img.id().raw());
            ids.extend(img.references().iter().map(|r| r.id().raw()));
            ids.extend(img.custom_units().iter().map(|u| u.id().raw()));
            ids.extend(img.measurements().iter().map(|m| m.id().raw()));
            ids.extend(img.guides().iter().map(|g| g.id().raw()));
        }
        ids.sort_unstable();
        if let Some(w) = ids.windows(2).find(|w| w[0] == w[1]) {
            return Err(DomainError::DuplicateId(w[0]));
        }
        if ids.last().is_some_and(|&max| max >= next_id) || ids.first() == Some(&0) {
            return Err(DomainError::InvalidIdCounter);
        }
        Ok(Self {
            images,
            next_id,
            marking_error_px,
            lineup: Vec::new(),
        })
    }

    /// Completa un documento reconstruido con [`Document::restore`] con su
    /// comparativa (persistencia). Rechaza ids repetidos
    /// ([`DomainError::AlreadyInLineup`]), más de [`MAX_LINEUP`] entradas
    /// ([`DomainError::LineupFull`]) y los que el contador no pudo
    /// asignar, 0 o ≥ `next_id` ([`DomainError::InvalidIdCounter`]). Admite
    /// ids de medidas que ya no existen: una entrada cuya medida se borró es
    /// un estado válido que debe sobrevivir a guardar y abrir.
    pub fn with_lineup(mut self, lineup: Vec<MeasurementId>) -> Result<Self, DomainError> {
        if lineup.len() > MAX_LINEUP {
            return Err(DomainError::LineupFull);
        }
        if lineup
            .iter()
            .any(|id| id.raw() == 0 || id.raw() >= self.next_id)
        {
            return Err(DomainError::InvalidIdCounter);
        }
        let mut sorted = lineup.clone();
        sorted.sort_unstable();
        if let Some(w) = sorted.windows(2).find(|w| w[0] == w[1]) {
            return Err(DomainError::AlreadyInLineup(w[0]));
        }
        self.lineup = lineup;
        Ok(self)
    }

    pub fn images(&self) -> &[ReferenceImage] {
        &self.images
    }

    pub fn image(&self, id: ImageId) -> Option<&ReferenceImage> {
        self.images.iter().find(|i| i.id() == id)
    }

    /// Comparativa entre personajes: medidas en orden, la primera es la
    /// referencia. Puede incluir ids de medidas borradas (entradas
    /// pendientes); [`Document::compare`] da la lectura de cada una.
    pub fn lineup(&self) -> &[MeasurementId] {
        &self.lineup
    }

    /// Siguiente id que se asignará (persistencia).
    pub fn next_id(&self) -> u64 {
        self.next_id
    }

    /// Error de marcado estimado por punto, en píxeles de imagen.
    pub fn marking_error_px(&self) -> f64 {
        self.marking_error_px
    }

    /// Busca una medida en cualquier imagen.
    pub fn find_measurement(&self, id: MeasurementId) -> Option<(&ReferenceImage, &Measurement)> {
        self.images
            .iter()
            .find_map(|img| img.measurement(id).map(|m| (img, m)))
    }

    /// Calibración efectiva de la imagen (`None` si no está calibrada o no
    /// existe).
    pub fn calibration(&self, image: ImageId) -> Option<Calibration> {
        self.image(image)?.calibration(self.marking_error_px)
    }

    /// Desviación relativa de cada referencia frente a la escala combinada
    /// (+0,04 = esa referencia sugiere una escala un 4 % mayor).
    pub fn reference_deviations(&self, image: ImageId) -> Vec<(ReferenceId, f64)> {
        self.image(image)
            .map(|img| img.deviations(self.marking_error_px))
            .unwrap_or_default()
    }

    /// Evalúa una medida en la unidad de visualización de su imagen.
    pub fn evaluate(&self, image: ImageId, id: MeasurementId) -> Result<Reading<'_>, DomainError> {
        let img = self.image(image).ok_or(DomainError::UnknownImage(image))?;
        self.evaluate_in(image, id, img.display_unit())
    }

    /// Evalúa una medida en `unit`. Si la unidad no está disponible (p. ej.
    /// cm sin calibrar) el resultado sale en píxeles.
    pub fn evaluate_in(
        &self,
        image: ImageId,
        id: MeasurementId,
        unit: Unit,
    ) -> Result<Reading<'_>, DomainError> {
        let img = self.image(image).ok_or(DomainError::UnknownImage(image))?;
        let m = img
            .measurement(id)
            .ok_or(DomainError::UnknownMeasurement(id))?;
        let e = self.marking_error_px;
        let length = |estimate| img.quantity(estimate, Dimension::Length, unit, e);
        Ok(match m.shape().raw(self, image)? {
            RawReading::Length { px, sigma } => {
                Reading::Length(img.quantity(Estimate::new(px, sigma), Dimension::Length, unit, e))
            }
            RawReading::Angle(deg) => Reading::Angle(deg),
            RawReading::Rectangle {
                width,
                height,
                sigma,
            } => Reading::Rectangle {
                width: img.quantity(Estimate::new(width, sigma), Dimension::Length, unit, e),
                height: img.quantity(Estimate::new(height, sigma), Dimension::Length, unit, e),
                area: img.quantity(
                    Estimate::new(width * height, sigma * width.hypot(height)),
                    Dimension::Area,
                    unit,
                    e,
                ),
            },
            RawReading::Ellipse {
                x,
                y,
                perimeter,
                area,
            } => Reading::Ellipse {
                x: length(x),
                y: length(y),
                perimeter: length(perimeter),
                area: img.quantity(area, Dimension::Area, unit, e),
            },
            RawReading::Division { total, parts } => Reading::Division {
                total: length(total),
                step: length(Estimate::new(
                    total.value / f64::from(parts),
                    total.margin / f64::from(parts),
                )),
                parts,
            },
            RawReading::HeadRuler {
                stature,
                head,
                heads,
            } => Reading::HeadRuler {
                // Misma imagen: la escala se cancela en el cociente.
                heads,
                stature: img.quantity(stature, Dimension::Length, unit, e),
                head: img.quantity(head, Dimension::Length, unit, e),
            },
            // Misma imagen: las proporciones no llevan la escala.
            RawReading::Sheet(raw) => Reading::Sheet(SheetReading::from_estimates(&raw, |est| {
                img.quantity(est, Dimension::Length, unit, e)
            })),
            // El perímetro, el ancho y la profundidad salen en px de esta
            // imagen y se convierten una sola vez con su escala (ver
            // `Girth::estimates` para la profundidad de otra imagen).
            RawReading::Girth(g) => {
                let len = |est| img.quantity(est, Dimension::Length, unit, e);
                Reading::Girth(GirthReading {
                    zone: g.zone,
                    perimeter: len(g.perimeter),
                    width: len(g.width),
                    depth: len(g.depth),
                    depth_assumed: g.depth_assumed,
                })
            }
            RawReading::Ratio(r) => Reading::Ratio(r),
        })
    }

    /// Lo que se muestra junto a una guía:
    ///
    /// - la guía suelo: [`GuideLevel::Ground`];
    /// - otra horizontal de una imagen con suelo: [`GuideLevel::Height`],
    ///   su altura sobre el suelo (`y_suelo − y`: positiva hacia arriba,
    ///   negativa por debajo) en la unidad de visualización de la imagen, o
    ///   en píxeles si no está disponible (como [`Document::evaluate_in`]).
    ///   Margen: las dos guías se colocan a mano, cada una con el error de
    ///   marcado `e` del documento en su eje; la diferencia de dos
    ///   posiciones independientes tiene σ = e·√2, como la altura proyectada
    ///   entre dos puntos. A eso se suma la incertidumbre de la escala;
    /// - horizontal sin suelo, o vertical: [`GuideLevel::Position`], su
    ///   `y` o su `x` en píxeles sin margen.
    pub fn guide_level(&self, image: ImageId, id: GuideId) -> Result<GuideLevel<'_>, DomainError> {
        let img = self.image(image).ok_or(DomainError::UnknownImage(image))?;
        let guide = img.guide(id).ok_or(DomainError::UnknownGuide(id))?;
        let ground = match (guide.orientation(), img.ground()) {
            (_, Some(g)) if g == id => return Ok(GuideLevel::Ground),
            (GuideOrientation::Horizontal, Some(g)) => img.guide(g),
            _ => None,
        };
        let e = self.marking_error_px;
        Ok(match ground {
            Some(ground) => GuideLevel::Height(img.quantity(
                Estimate::new(ground.position() - guide.position(), path_sigma(e, 2)),
                Dimension::Length,
                img.display_unit(),
                e,
            )),
            None => GuideLevel::Position(img.quantity(
                Estimate::exact(guide.position()),
                Dimension::Length,
                Unit::Pixel,
                e,
            )),
        })
    }

    /// Resumen B-C-C (busto-cintura-cadera) de la imagen: el perímetro del
    /// primer contorno de cada zona, en el orden de las medidas, ya en la
    /// unidad de visualización. Un contorno que no se puede evaluar (p. ej.
    /// con su medida de profundidad borrada) deja su hueco en `None`; no se
    /// pasa al siguiente de la misma zona.
    pub fn bwh(&self, image: ImageId) -> Result<Bwh<'_>, DomainError> {
        let img = self.image(image).ok_or(DomainError::UnknownImage(image))?;
        let perimeter = |zone: GirthZone| {
            let m = img
                .measurements()
                .iter()
                .find(|m| matches!(m.shape(), Shape::Girth(g) if g.zone() == zone))?;
            match self.evaluate(image, m.id()) {
                Ok(Reading::Girth(g)) => Some(g.perimeter),
                _ => None,
            }
        };
        Ok(Bwh {
            bust: perimeter(GirthZone::Bust),
            waist: perimeter(GirthZone::Waist),
            hip: perimeter(GirthZone::Hip),
        })
    }

    /// Longitud de una medida de tipo longitud (distancia, polilínea,
    /// altura/anchura o estatura de una regla de cabezas o una ficha) en
    /// `unit`. Un contorno no es una longitud recta: da
    /// [`DomainError::NotALength`].
    pub fn length_in(
        &self,
        image: ImageId,
        id: MeasurementId,
        unit: Unit,
    ) -> Result<Quantity<'_>, DomainError> {
        let img = self.image(image).ok_or(DomainError::UnknownImage(image))?;
        let m = img
            .measurement(id)
            .ok_or(DomainError::UnknownMeasurement(id))?;
        let (px, sigma) = m
            .shape()
            .length_px(self.marking_error_px)
            .ok_or(DomainError::NotALength)?;
        Ok(img.quantity(
            Estimate::new(px, sigma),
            Dimension::Length,
            unit,
            self.marking_error_px,
        ))
    }

    /// Longitud real (con su margen como tolerancia) de una medida de una
    /// imagen calibrada. Base para transferir escala a otra imagen.
    pub fn measured_real_length(
        &self,
        image: ImageId,
        id: MeasurementId,
    ) -> Result<RealLength, DomainError> {
        let img = self.image(image).ok_or(DomainError::UnknownImage(image))?;
        let unit = match img.display_unit() {
            Unit::Length(u) => u,
            _ => LengthUnit::Centimeter,
        };
        let q = self.length_in(image, id, Unit::Length(unit))?;
        if q.unit != Unit::Length(unit) {
            return Err(DomainError::NotCalibrated);
        }
        RealLength::with_tolerance(q.value, q.margin, unit)
    }

    /// Alto de cabeza que aporta la medida `id` en `unit`: una regla de
    /// cabezas o una ficha da su cabeza (error si es degenerada o, en la
    /// ficha, si falta el mentón); cualquier otra longitud, su longitud.
    fn head_length_in(
        &self,
        image: ImageId,
        id: MeasurementId,
        unit: Unit,
    ) -> Result<Quantity<'_>, DomainError> {
        let img = self.image(image).ok_or(DomainError::UnknownImage(image))?;
        let m = img
            .measurement(id)
            .ok_or(DomainError::UnknownMeasurement(id))?;
        let e = self.marking_error_px;
        match m.shape().head_estimates(e) {
            Some(estimates) => Ok(img.quantity(estimates?[1], Dimension::Length, unit, e)),
            None => self.length_in(image, id, unit),
        }
    }

    /// Estatura estimada a partir de una medida del alto de cabeza y un
    /// canon, en la unidad de visualización de la imagen. Una regla de
    /// cabezas o una ficha aporta su alto de cabeza, no su estatura.
    pub fn estimate_stature(
        &self,
        image: ImageId,
        head: MeasurementId,
        canon: Canon,
    ) -> Result<Quantity<'_>, DomainError> {
        let img = self.image(image).ok_or(DomainError::UnknownImage(image))?;
        let q = self.head_length_in(image, head, img.display_unit())?;
        let s = stature_from_head(q.estimate(), canon)?;
        Ok(Quantity {
            value: s.value,
            margin: s.margin,
            ..q
        })
    }

    /// Cuántas cabezas mide un personaje: medida de estatura / medida de
    /// cabeza (pueden estar en imágenes distintas si ambas están calibradas).
    /// Una regla de cabezas o una ficha aporta su estatura como `stature` y
    /// su alto de cabeza como `head`; la misma en ambos da sus propias
    /// cabezas.
    pub fn height_in_heads(
        &self,
        stature: MeasurementId,
        head: MeasurementId,
    ) -> Result<Estimate, DomainError> {
        for id in [stature, head] {
            let (_, m) = self
                .find_measurement(id)
                .ok_or(DomainError::UnknownMeasurement(id))?;
            if m.shape().length_px(self.marking_error_px).is_none() {
                return Err(DomainError::NotALength);
            }
        }
        Ratio::new(stature, head).evaluate_heads(self)
    }

    /// Nombre por defecto para una medida nueva: «Distancia 3».
    pub fn suggest_measurement_name(&self, image: ImageId, kind: ToolKind) -> String {
        let Some(img) = self.image(image) else {
            return format!("{} 1", kind.name());
        };
        let used = img
            .measurements()
            .iter()
            .filter(|m| m.shape().kind() == kind)
            .count();
        (used + 1..)
            .map(|n| format!("{} {n}", kind.name()))
            .find(|name| img.measurements().iter().all(|m| m.name() != name))
            .unwrap_or_else(|| kind.name().to_owned())
    }

    // --- Mutadores: solo los usa la capa de aplicación (con deshacer). ---

    /// Asigna un id nuevo. Nunca deja `next_id` por encima de lo que
    /// [`Document::restore`] acepta: así todo documento editado se puede
    /// guardar y reabrir.
    pub(crate) fn alloc_id(&mut self) -> Result<u64, DomainError> {
        if self.next_id >= MAX_NEXT_ID {
            return Err(DomainError::IdSpaceExhausted);
        }
        let id = self.next_id;
        self.next_id += 1;
        Ok(id)
    }

    pub(crate) fn replace_marking_error(&mut self, px: f64) -> f64 {
        std::mem::replace(&mut self.marking_error_px, px)
    }

    pub(crate) fn image_mut(&mut self, id: ImageId) -> Result<&mut ReferenceImage, DomainError> {
        self.images
            .iter_mut()
            .find(|i| i.id() == id)
            .ok_or(DomainError::UnknownImage(id))
    }

    pub(crate) fn insert_image(&mut self, index: usize, image: ReferenceImage) {
        let index = index.min(self.images.len());
        self.images.insert(index, image);
    }

    pub(crate) fn remove_image(
        &mut self,
        id: ImageId,
    ) -> Result<(usize, ReferenceImage), DomainError> {
        let index = self
            .images
            .iter()
            .position(|i| i.id() == id)
            .ok_or(DomainError::UnknownImage(id))?;
        Ok((index, self.images.remove(index)))
    }

    fn lineup_position(&self, id: MeasurementId) -> Result<usize, DomainError> {
        self.lineup
            .iter()
            .position(|&e| e == id)
            .ok_or(DomainError::NotInLineup(id))
    }

    /// Inserta `id` en la comparativa en `index` (recortado al final). No
    /// comprueba que la medida exista: deshacer una baja puede devolver una
    /// entrada pendiente.
    pub(crate) fn insert_into_lineup(
        &mut self,
        index: usize,
        id: MeasurementId,
    ) -> Result<(), DomainError> {
        if self.lineup.contains(&id) {
            return Err(DomainError::AlreadyInLineup(id));
        }
        let index = index.min(self.lineup.len());
        self.lineup.insert(index, id);
        Ok(())
    }

    /// Quita `id` de la comparativa y devuelve la posición que ocupaba.
    pub(crate) fn remove_from_lineup(&mut self, id: MeasurementId) -> Result<usize, DomainError> {
        let index = self.lineup_position(id)?;
        self.lineup.remove(index);
        Ok(index)
    }

    /// Lleva `id` a la posición `index` (recortada a la última) y devuelve
    /// la que ocupaba.
    pub(crate) fn move_in_lineup(
        &mut self,
        id: MeasurementId,
        index: usize,
    ) -> Result<usize, DomainError> {
        let from = self.lineup_position(id)?;
        let to = index.min(self.lineup.len() - 1);
        let entry = self.lineup.remove(from);
        self.lineup.insert(to, entry);
        Ok(from)
    }
}

pub(crate) fn validate_marking_error(px: f64) -> Result<(), DomainError> {
    if px.is_finite() && (0.0..=MAX_MARKING_ERROR_PX).contains(&px) {
        Ok(())
    } else {
        Err(DomainError::InvalidMarkingError)
    }
}

#[cfg(test)]
mod tests {
    use super::*;
    use crate::domain::{
        CustomUnit, ImageBytes, ImageParts, Point, Reference, ReferenceSource, Shape,
    };

    fn p(x: f64, y: f64) -> Point {
        Point::new(x, y)
    }

    fn cm(v: f64) -> RealLength {
        RealLength::new(v, LengthUnit::Centimeter).unwrap()
    }

    fn measurement(id: u64, kind: ToolKind, pts: Vec<Point>) -> Measurement {
        Measurement::new(
            MeasurementId::from_raw(id),
            format!("m{id}"),
            Shape::from_points(kind, pts).unwrap(),
        )
        .unwrap()
    }

    fn image(
        id: u64,
        refs: Vec<Reference>,
        units: Vec<CustomUnit>,
        ms: Vec<Measurement>,
    ) -> ReferenceImage {
        ReferenceImage::restore(ImageParts {
            id: ImageId::from_raw(id),
            name: format!("img{id}"),
            bytes: ImageBytes::new(vec![1, 2, 3]),
            width: 1000,
            height: 1000,
            display_unit: Unit::Length(LengthUnit::Centimeter),
            references: refs,
            custom_units: units,
            measurements: ms,
        })
        .unwrap()
    }

    fn height_ref(id: u64, px: f64, length: RealLength) -> Reference {
        Reference::length(
            ReferenceId::from_raw(id),
            ReferenceSource::CharacterHeight,
            vec![p(0.0, 0.0), p(0.0, px)],
            length,
        )
        .unwrap()
    }

    /// Imagen 1 calibrada (170 cm = 340 px → 0,5 cm/px) y con unidad
    /// «cabezas» de 40 px; imagen 2 sin calibrar.
    fn sample(marking: f64) -> Document {
        let heads = CustomUnit::new(
            UnitId::from_raw(3),
            "cabezas".into(),
            p(0.0, 0.0),
            p(0.0, 40.0),
        )
        .unwrap();
        let img1 = image(
            1,
            vec![height_ref(2, 340.0, cm(170.0))],
            vec![heads],
            vec![
                measurement(10, ToolKind::Distance, vec![p(0.0, 0.0), p(0.0, 300.0)]),
                measurement(11, ToolKind::Height, vec![p(5.0, 0.0), p(50.0, 150.0)]),
                measurement(12, ToolKind::Rectangle, vec![p(0.0, 0.0), p(20.0, 40.0)]),
                measurement(
                    13,
                    ToolKind::Angle,
                    vec![p(10.0, 0.0), p(0.0, 0.0), p(0.0, 10.0)],
                ),
                measurement(14, ToolKind::Distance, vec![p(0.0, 0.0), p(0.0, 40.0)]),
                Measurement::new(
                    MeasurementId::from_raw(15),
                    "prop".into(),
                    Shape::ratio(MeasurementId::from_raw(11), MeasurementId::from_raw(10)),
                )
                .unwrap(),
            ],
        );
        let img2 = image(
            20,
            vec![],
            vec![],
            vec![measurement(
                21,
                ToolKind::Distance,
                vec![p(0.0, 0.0), p(0.0, 100.0)],
            )],
        );
        Document::restore(100, marking, vec![img1, img2]).unwrap()
    }

    fn id(raw: u64) -> MeasurementId {
        MeasurementId::from_raw(raw)
    }

    const I1: ImageId = ImageId::from_raw(1);
    const I2: ImageId = ImageId::from_raw(20);

    #[test]
    fn lengths_convert_with_calibration() {
        let doc = sample(0.0);
        let Reading::Length(q) = doc.evaluate(I1, id(10)).unwrap() else {
            panic!()
        };
        assert!((q.value - 150.0).abs() < 1e-9);
        assert_eq!(q.unit, Unit::Length(LengthUnit::Centimeter));
        assert_eq!(q.to_string(), "150,0 cm");

        let Reading::Length(q) = doc
            .evaluate_in(I1, id(10), Unit::Length(LengthUnit::Inch))
            .unwrap()
        else {
            panic!()
        };
        assert!((q.value - 150.0 / 2.54).abs() < 1e-9);

        let Reading::Length(q) = doc.evaluate(I1, id(11)).unwrap() else {
            panic!()
        };
        assert!((q.value - 75.0).abs() < 1e-9);
    }

    #[test]
    fn rectangle_area_uses_squared_scale() {
        let doc = sample(0.0);
        let Reading::Rectangle {
            width,
            height,
            area,
        } = doc.evaluate(I1, id(12)).unwrap()
        else {
            panic!()
        };
        assert!((width.value - 10.0).abs() < 1e-9);
        assert!((height.value - 20.0).abs() < 1e-9);
        assert!((area.value - 200.0).abs() < 1e-9);
        assert_eq!(area.dimension, Dimension::Area);
        assert!(area.to_string().ends_with("cm²"), "{area}");
    }

    #[test]
    fn angle_ignores_units() {
        let doc = sample(0.0);
        let Reading::Angle(a) = doc.evaluate(I1, id(13)).unwrap() else {
            panic!()
        };
        assert!((a.value - 90.0).abs() < 1e-9);
    }

    #[test]
    fn uncalibrated_falls_back_to_pixels() {
        let doc = sample(0.0);
        let Reading::Length(q) = doc.evaluate(I2, id(21)).unwrap() else {
            panic!()
        };
        assert_eq!(q.unit, Unit::Pixel);
        assert_eq!(q.value, 100.0);
        assert_eq!(q.symbol, "px");
        assert!(doc.calibration(I2).is_none());
        assert_eq!(doc.image(I2).unwrap().available_units().count(), 1);
    }

    #[test]
    fn custom_heads_unit() {
        let doc = sample(0.0);
        let heads = Unit::Custom(UnitId::from_raw(3));
        let Reading::Length(q) = doc.evaluate_in(I1, id(10), heads).unwrap() else {
            panic!()
        };
        assert!((q.value - 7.5).abs() < 1e-12);
        assert_eq!(q.to_string(), "7,50 cabezas");
        // Unidad inexistente: se muestra en píxeles.
        let Reading::Length(q) = doc
            .evaluate_in(I1, id(10), Unit::Custom(UnitId::from_raw(999)))
            .unwrap()
        else {
            panic!()
        };
        assert_eq!(q.unit, Unit::Pixel);
        assert_eq!(doc.image(I1).unwrap().available_units().count(), 7);
    }

    #[test]
    fn ratio_same_image() {
        let doc = sample(0.0);
        let Reading::Ratio(r) = doc.evaluate(I1, id(15)).unwrap() else {
            panic!()
        };
        assert!((r.value - 0.5).abs() < 1e-12);
    }

    fn with_ratio(doc: &Document, image: ImageId, ratio: Shape) -> Document {
        let mut images = doc.images().to_vec();
        let img = images.iter_mut().find(|i| i.id() == image).unwrap();
        img.insert_measurement(99, Measurement::new(id(90), "r".into(), ratio).unwrap());
        Document::restore(doc.next_id(), doc.marking_error_px(), images).unwrap()
    }

    #[test]
    fn ratio_errors() {
        let doc = sample(0.0);
        let cases = [
            (Shape::ratio(id(10), id(15)), DomainError::NestedRatio),
            (Shape::ratio(id(10), id(12)), DomainError::DimensionMismatch),
            (
                Shape::ratio(id(10), id(777)),
                DomainError::MissingReference(id(777)),
            ),
            // Imagen 2 sin calibrar: no se puede comparar con la 1.
            (
                Shape::ratio(id(10), id(21)),
                DomainError::IncomparableScales,
            ),
        ];
        for (shape, expected) in cases {
            let d = with_ratio(&doc, I1, shape);
            assert_eq!(d.evaluate(I1, id(90)), Err(expected));
        }
        let zero = Measurement::new(
            id(30),
            "cero".into(),
            Shape::from_points(ToolKind::Distance, vec![p(1.0, 1.0), p(1.0, 1.0)]).unwrap(),
        )
        .unwrap();
        let mut images = doc.images().to_vec();
        images[0].insert_measurement(99, zero);
        images[0].insert_measurement(
            99,
            Measurement::new(id(31), "r".into(), Shape::ratio(id(10), id(30))).unwrap(),
        );
        let d = Document::restore(100, 0.0, images).unwrap();
        assert_eq!(d.evaluate(I1, id(31)), Err(DomainError::DivisionByZero));
    }

    #[test]
    fn ratio_across_calibrated_images() {
        let doc = sample(0.0);
        let mut images = doc.images().to_vec();
        // Imagen 2: 100 px = 25 cm → la medida 21 vale 25 cm.
        images[1] = image(
            20,
            vec![height_ref(40, 100.0, cm(25.0))],
            vec![],
            images[1].measurements().to_vec(),
        );
        images[0].insert_measurement(
            99,
            Measurement::new(id(90), "r".into(), Shape::ratio(id(10), id(21))).unwrap(),
        );
        let d = Document::restore(100, 0.0, images).unwrap();
        let Reading::Ratio(r) = d.evaluate(I1, id(90)).unwrap() else {
            panic!()
        };
        assert!((r.value - 6.0).abs() < 1e-9);
    }

    #[test]
    fn uncertainty_propagates_to_readings() {
        let doc = sample(1.5);
        let Reading::Length(q) = doc.evaluate(I1, id(10)).unwrap() else {
            panic!()
        };
        // Medida: 300 px ± 1,5·√2; escala: ±(1,5·√2 / 340).
        let rel_m = 1.5 * 2f64.sqrt() / 300.0;
        let rel_s = 1.5 * 2f64.sqrt() / 340.0;
        let expected = 150.0 * rel_m.hypot(rel_s);
        assert!(
            (q.margin - expected).abs() < 1e-9,
            "{} vs {expected}",
            q.margin
        );
        assert!(q.to_string().contains(" ± "), "{q}");

        // Sin calibrar: margen en píxeles = error de marcado de la medida.
        let Reading::Length(q) = doc.evaluate(I2, id(21)).unwrap() else {
            panic!()
        };
        assert!((q.margin - 1.5 * 2f64.sqrt()).abs() < 1e-12);
    }

    #[test]
    fn estimated_reference_tolerance_widens_margin() {
        let doc = sample(0.0);
        let mut images = doc.images().to_vec();
        let loose = height_ref(
            2,
            340.0,
            RealLength::with_tolerance(170.0, 8.5, LengthUnit::Centimeter).unwrap(),
        );
        images[0].replace_references(vec![loose]);
        let d = Document::restore(100, 0.0, images).unwrap();
        let Reading::Length(q) = d.evaluate(I1, id(10)).unwrap() else {
            panic!()
        };
        assert!((q.margin - 7.5).abs() < 1e-9); // 5 % de 150 cm
        assert_eq!(q.to_string(), "150 cm ± 8");
    }

    #[test]
    fn stature_by_canon_and_heads_count() {
        let doc = sample(0.0);
        // Medida 14: cabeza de 40 px = 20 cm.
        let s = doc.estimate_stature(I1, id(14), Canon::Realistic).unwrap();
        assert!((s.value - 150.0).abs() < 1e-9);
        assert_eq!(s.symbol, "cm");
        assert!((s.margin - 5.0).abs() < 1e-9); // 20 · 0,25
        let h = doc.height_in_heads(id(10), id(14)).unwrap();
        assert!((h.value - 7.5).abs() < 1e-12);
        assert_eq!(
            doc.height_in_heads(id(10), id(12)),
            Err(DomainError::NotALength)
        );
    }

    #[test]
    fn measured_real_length_requires_calibration() {
        let doc = sample(0.0);
        let len = doc.measured_real_length(I1, id(14)).unwrap();
        assert!((len.value() - 20.0).abs() < 1e-9);
        assert_eq!(len.unit(), LengthUnit::Centimeter);
        assert_eq!(
            doc.measured_real_length(I2, id(21)),
            Err(DomainError::NotCalibrated)
        );
    }

    #[test]
    fn restore_rejects_bad_ids() {
        let img = || {
            image(
                1,
                vec![],
                vec![],
                vec![measurement(
                    1,
                    ToolKind::Distance,
                    vec![p(0.0, 0.0), p(1.0, 1.0)],
                )],
            )
        };
        assert_eq!(
            Document::restore(10, 1.0, vec![img()]),
            Err(DomainError::DuplicateId(1))
        );
        let ok = || image(1, vec![], vec![], vec![]);
        assert_eq!(
            Document::restore(1, 1.0, vec![ok()]),
            Err(DomainError::InvalidIdCounter)
        );
        assert_eq!(
            Document::restore(u64::MAX, 1.0, vec![]),
            Err(DomainError::InvalidIdCounter)
        );
        assert_eq!(
            Document::restore(5, f64::NAN, vec![]),
            Err(DomainError::InvalidMarkingError)
        );
        assert_eq!(
            Document::restore(5, -1.0, vec![]),
            Err(DomainError::InvalidMarkingError)
        );
        assert!(Document::restore(2, 1.0, vec![ok()]).is_ok());
    }

    #[test]
    fn alloc_id_stops_at_the_limit_restore_accepts() {
        let mut doc = Document::restore(MAX_NEXT_ID - 1, 1.0, Vec::new()).unwrap();
        assert_eq!(doc.alloc_id(), Ok(MAX_NEXT_ID - 1));
        assert_eq!(doc.alloc_id(), Err(DomainError::IdSpaceExhausted));
        assert_eq!(doc.next_id(), MAX_NEXT_ID);
        assert!(Document::restore(doc.next_id(), 1.0, Vec::new()).is_ok());
    }

    #[test]
    fn suggested_names_skip_existing() {
        let doc = sample(0.0);
        // Hay 2 distancias (m10, m14) con nombres que no chocan.
        assert_eq!(
            doc.suggest_measurement_name(I1, ToolKind::Distance),
            "Distancia 3"
        );
        assert_eq!(
            doc.suggest_measurement_name(I2, ToolKind::Angle),
            "Ángulo 1"
        );
    }
}
