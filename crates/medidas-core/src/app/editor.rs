//! Casos de uso sobre un documento abierto.

use std::fmt;
use std::path::{Path, PathBuf};

use super::change::Change;
use super::history::History;
use super::ports::DocumentStore;
use crate::domain::{
    normalize_name, validate_marking_error, Axis, CustomUnit, Document, DomainError, Girth,
    GirthZone, Guide, GuideId, GuideOrientation, ImageBytes, ImageId, Measurement, MeasurementId,
    Point, Preset, RealLength, Reference, ReferenceId, ReferenceImage, ReferenceSource, Shape,
    Unit, UnitId, MAX_GUIDES, MAX_LINEUP,
};

/// Entradas de deshacer que se conservan por defecto. Cada entrada ocupa
/// del orden de 100 bytes (más los datos de lo borrado, con los bytes de
/// imagen compartidos, nunca copiados).
pub const DEFAULT_HISTORY_LIMIT: usize = 200;

/// Error al guardar con [`Editor::save`].
#[derive(Debug)]
pub enum SaveError<E> {
    /// El documento nunca se ha guardado: hay que pedir ruta («Guardar como»).
    NoPath,
    Store(E),
}

impl<E: fmt::Display> fmt::Display for SaveError<E> {
    fn fmt(&self, f: &mut fmt::Formatter<'_>) -> fmt::Result {
        match self {
            SaveError::NoPath => f.write_str("el documento aún no tiene ruta"),
            SaveError::Store(e) => e.fmt(f),
        }
    }
}

impl<E: std::error::Error + 'static> std::error::Error for SaveError<E> {
    fn source(&self) -> Option<&(dyn std::error::Error + 'static)> {
        match self {
            SaveError::NoPath => None,
            SaveError::Store(e) => Some(e),
        }
    }
}

/// Punto o guía que se está arrastrando: los movimientos consecutivos del
/// mismo elemento se fusionan en una sola entrada de deshacer.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
enum Gesture {
    MeasurementPoint(ImageId, MeasurementId, usize),
    ReferencePoint(ImageId, ReferenceId, usize),
    Guide(ImageId, GuideId),
}

/// Documento abierto con su historial y su ruta. Toda modificación pasa por
/// aquí y se puede deshacer; la UI solo lee el documento con
/// [`Editor::document`].
#[derive(Debug)]
pub struct Editor {
    document: Document,
    history: History,
    path: Option<PathBuf>,
    gesture: Option<Gesture>,
}

impl Default for Editor {
    fn default() -> Self {
        Self::new()
    }
}

impl Editor {
    /// Documento nuevo y vacío (sin cambios pendientes).
    pub fn new() -> Self {
        Self::with_history_limit(DEFAULT_HISTORY_LIMIT)
    }

    /// Documento nuevo con un límite de entradas de deshacer propio.
    pub fn with_history_limit(limit: usize) -> Self {
        Self {
            document: Document::new(),
            history: History::new(limit),
            path: None,
            gesture: None,
        }
    }

    /// Abre un documento.
    pub fn open<S: DocumentStore>(store: &S, path: impl Into<PathBuf>) -> Result<Self, S::Error> {
        let path = path.into();
        let document = store.load(&path)?;
        Ok(Self {
            document,
            history: History::new(DEFAULT_HISTORY_LIMIT),
            path: Some(path),
            gesture: None,
        })
    }

    /// Guarda en la ruta actual.
    pub fn save<S: DocumentStore>(&mut self, store: &S) -> Result<(), SaveError<S::Error>> {
        let path = self.path.as_deref().ok_or(SaveError::NoPath)?;
        store.save(path, &self.document).map_err(SaveError::Store)?;
        self.history.mark_saved();
        Ok(())
    }

    /// Guarda en `path`, que pasa a ser la ruta actual si todo va bien.
    pub fn save_as<S: DocumentStore>(
        &mut self,
        store: &S,
        path: impl Into<PathBuf>,
    ) -> Result<(), S::Error> {
        let path = path.into();
        store.save(&path, &self.document)?;
        self.path = Some(path);
        self.history.mark_saved();
        Ok(())
    }

    pub fn document(&self) -> &Document {
        &self.document
    }

    pub fn path(&self) -> Option<&Path> {
        self.path.as_deref()
    }

    /// `true` si hay cambios sin guardar.
    pub fn is_modified(&self) -> bool {
        self.history.is_modified()
    }

    pub fn can_undo(&self) -> bool {
        self.history.can_undo()
    }

    pub fn can_redo(&self) -> bool {
        self.history.can_redo()
    }

    /// Deshace la última operación. `Ok(false)` si no había nada. Dentro de
    /// [`Editor::group`] falla con [`DomainError::GroupInProgress`].
    pub fn undo(&mut self) -> Result<bool, DomainError> {
        self.refuse_in_group()?;
        self.gesture = None;
        self.history.undo(&mut self.document)
    }

    /// Rehace la última operación deshecha. `Ok(false)` si no había nada.
    /// Dentro de [`Editor::group`] falla con [`DomainError::GroupInProgress`].
    pub fn redo(&mut self) -> Result<bool, DomainError> {
        self.refuse_in_group()?;
        self.gesture = None;
        self.history.redo(&mut self.document)
    }

    fn refuse_in_group(&self) -> Result<(), DomainError> {
        if self.history.in_group() {
            Err(DomainError::GroupInProgress)
        } else {
            Ok(())
        }
    }

    /// Identifica el estado actual del documento: cambia con cada
    /// modificación y recupera su valor al deshacer o rehacer. Sirve para
    /// recordar «la acción que acaba de hacerse» (p. ej. en un aviso con
    /// «Deshacer») y deshacer justo esa con [`Editor::undo_action`].
    pub fn revision(&self) -> u64 {
        self.history.current()
    }

    /// ¿Se puede deshacer la acción que dejó el documento en `revision`?
    /// Siempre si fue la última; si hubo cambios después, solo si es una
    /// alta o baja de un elemento entero (imagen, medida, unidad, guía) que no
    /// pisa lo hecho después.
    pub fn can_undo_action(&self, revision: u64) -> bool {
        self.history.can_undo_action(&self.document, revision)
    }

    /// Deshace la acción que dejó el documento en `revision` (ver
    /// [`Editor::can_undo_action`]). Si ya no es la última, se aplica su
    /// inverso como una operación nueva, que también se puede deshacer.
    /// `Ok(false)` si ya no se puede. Dentro de [`Editor::group`] falla con
    /// [`DomainError::GroupInProgress`].
    pub fn undo_action(&mut self, revision: u64) -> Result<bool, DomainError> {
        self.refuse_in_group()?;
        self.gesture = None;
        self.history.undo_action(&mut self.document, revision)
    }

    /// Ejecuta `f` como una sola operación: todo lo que modifique queda en
    /// un único paso de deshacer. Si `f` falla, se deshace lo que hubiera
    /// aplicado y el documento queda como estaba. Dentro de otro grupo, se
    /// suma a él (y si falla, deshace solo lo suyo).
    pub fn group<T>(
        &mut self,
        f: impl FnOnce(&mut Self) -> Result<T, DomainError>,
    ) -> Result<T, DomainError> {
        if let Some(savepoint) = self.history.savepoint() {
            self.gesture = None;
            let result = f(self);
            if result.is_err() {
                self.history.rollback_to(&mut self.document, savepoint);
            }
            self.gesture = None;
            return result;
        }
        self.gesture = None;
        self.history.begin_group();
        let result = f(self);
        match result {
            Ok(_) => self.history.end_group(),
            Err(_) => self.history.abort_group(&mut self.document),
        }
        self.gesture = None;
        result
    }

    /// Aplica un cambio y registra su inverso.
    fn commit(&mut self, change: Change) -> Result<(), DomainError> {
        let inverse = change.apply(&mut self.document)?;
        self.history.record(inverse);
        self.gesture = None;
        Ok(())
    }

    fn image(&self, id: ImageId) -> Result<&ReferenceImage, DomainError> {
        self.document.image(id).ok_or(DomainError::UnknownImage(id))
    }

    fn measurement(&self, image: ImageId, id: MeasurementId) -> Result<&Measurement, DomainError> {
        self.image(image)?
            .measurement(id)
            .ok_or(DomainError::UnknownMeasurement(id))
    }

    // ----- Documento -----

    /// Error de marcado por punto (px) usado para estimar márgenes.
    pub fn set_marking_error(&mut self, px: f64) -> Result<(), DomainError> {
        validate_marking_error(px)?;
        if px == self.document.marking_error_px() {
            return Ok(());
        }
        self.commit(Change::SetMarkingError { px })
    }

    // ----- Imágenes -----

    /// Añade una imagen al final. `bytes` son los datos codificados tal cual
    /// (no se copian); `width`/`height`, sus píxeles según el decodificador
    /// de la UI.
    pub fn add_image(
        &mut self,
        name: impl Into<String>,
        bytes: impl Into<ImageBytes>,
        width: u32,
        height: u32,
    ) -> Result<ImageId, DomainError> {
        let name = normalize_name(name.into())?;
        if width == 0 || height == 0 {
            return Err(DomainError::InvalidImageSize);
        }
        let id = ImageId::from_raw(self.document.alloc_id()?);
        let image = ReferenceImage::new(id, name, bytes.into(), width, height)?;
        self.commit(Change::InsertImage {
            index: usize::MAX,
            image: Box::new(image),
        })?;
        Ok(id)
    }

    pub fn remove_image(&mut self, id: ImageId) -> Result<(), DomainError> {
        self.commit(Change::RemoveImage { id })
    }

    pub fn rename_image(
        &mut self,
        id: ImageId,
        name: impl Into<String>,
    ) -> Result<(), DomainError> {
        let name = normalize_name(name.into())?;
        if self.image(id)?.name() == name {
            return Ok(());
        }
        self.commit(Change::SetImageName { image: id, name })
    }

    /// Unidad en la que se muestran los resultados de la imagen. Las reales
    /// se admiten aunque aún no haya calibración (se verá en píxeles hasta
    /// calibrar); una unidad personalizada debe existir en la imagen.
    pub fn set_display_unit(&mut self, image: ImageId, unit: Unit) -> Result<(), DomainError> {
        let img = self.image(image)?;
        if let Unit::Custom(id) = unit {
            img.custom_unit(id).ok_or(DomainError::UnknownUnit(id))?;
        }
        if img.display_unit() == unit {
            return Ok(());
        }
        self.commit(Change::SetDisplayUnit { image, unit })
    }

    // ----- Calibración -----

    fn push_reference(&mut self, image: ImageId, reference: Reference) -> Result<(), DomainError> {
        let mut references = self.image(image)?.references().to_vec();
        references.push(reference);
        self.commit(Change::SetReferences { image, references })
    }

    /// Añade una referencia de longitud real conocida marcada con un camino
    /// de 2 o más puntos (segmento, o polilínea en poses no rectas). Varias
    /// referencias se combinan; ver [`Document::calibration`].
    pub fn add_reference(
        &mut self,
        image: ImageId,
        source: ReferenceSource,
        path: Vec<Point>,
        length: RealLength,
    ) -> Result<ReferenceId, DomainError> {
        self.image(image)?;
        let id = ReferenceId::from_raw(self.document.alloc_id()?);
        let reference = Reference::length(id, source, path, length)?;
        self.push_reference(image, reference)?;
        Ok(id)
    }

    /// Añade una referencia del catálogo ([`crate::domain::presets`]). Las
    /// antropométricas relativas a la estatura necesitan `stature`.
    pub fn add_preset_reference(
        &mut self,
        image: ImageId,
        preset: &Preset,
        path: Vec<Point>,
        stature: Option<RealLength>,
    ) -> Result<ReferenceId, DomainError> {
        let length = preset.real_length(stature)?;
        self.add_reference(image, preset.source(), path, length)
    }

    /// Usa una medida existente de longitud (distancia, polilínea,
    /// altura/anchura o la estatura de una regla de cabezas o de una ficha,
    /// la del cuerpo sin extras) como
    /// referencia: p. ej. una polilínea «altura del cuerpo» como estatura
    /// del personaje. La medida no se modifica.
    pub fn add_reference_from_measurement(
        &mut self,
        image: ImageId,
        measurement: MeasurementId,
        source: ReferenceSource,
        length: RealLength,
    ) -> Result<ReferenceId, DomainError> {
        let path = length_path(self.measurement(image, measurement)?.shape())?;
        self.add_reference(image, source, path, length)
    }

    /// Transfiere escala entre imágenes: crea en `to_image` una referencia
    /// sobre `path` (el mismo elemento marcado allí) cuyo valor real es lo
    /// que mide `from_measurement` en la imagen calibrada `from_image`. El
    /// margen de esa medida pasa a ser la tolerancia y se conserva el
    /// vínculo de origen. El valor se copia: cambios posteriores en la
    /// imagen de origen no se propagan. Origen y destino deben ser imágenes
    /// distintas ([`DomainError::SameImage`]).
    pub fn transfer_scale(
        &mut self,
        from_image: ImageId,
        from_measurement: MeasurementId,
        to_image: ImageId,
        path: Vec<Point>,
    ) -> Result<ReferenceId, DomainError> {
        if from_image == to_image {
            return Err(DomainError::SameImage);
        }
        let length = self
            .document
            .measured_real_length(from_image, from_measurement)?;
        let source = ReferenceSource::Transferred {
            image: from_image,
            measurement: from_measurement,
        };
        self.add_reference(to_image, source, path, length)
    }

    /// Cambia el valor real de una referencia.
    pub fn set_reference_length(
        &mut self,
        image: ImageId,
        id: ReferenceId,
        length: RealLength,
    ) -> Result<(), DomainError> {
        let mut references = self.image(image)?.references().to_vec();
        let r = references
            .iter_mut()
            .find(|r| r.id() == id)
            .ok_or(DomainError::UnknownReference(id))?;
        if r.real_length() == Some(length) {
            return Ok(());
        }
        r.set_real_length(length);
        self.commit(Change::SetReferences { image, references })
    }

    /// Mueve un punto de una referencia. Movimientos seguidos del mismo
    /// punto se fusionan en un solo paso de deshacer (ver
    /// [`Editor::finish_gesture`]).
    pub fn move_reference_point(
        &mut self,
        image: ImageId,
        id: ReferenceId,
        index: usize,
        point: Point,
    ) -> Result<(), DomainError> {
        let gesture = Gesture::ReferencePoint(image, id, index);
        if self.gesture == Some(gesture) {
            let img = self.document.image_mut(image)?;
            img.reference_mut(id)?.set_point(index, point)?;
            self.history.touch();
            return Ok(());
        }
        let mut references = self.image(image)?.references().to_vec();
        references
            .iter_mut()
            .find(|r| r.id() == id)
            .ok_or(DomainError::UnknownReference(id))?
            .set_point(index, point)?;
        self.commit(Change::SetReferences { image, references })?;
        self.gesture = Some(gesture);
        Ok(())
    }

    pub fn remove_reference(&mut self, image: ImageId, id: ReferenceId) -> Result<(), DomainError> {
        let img = self.image(image)?;
        img.reference(id).ok_or(DomainError::UnknownReference(id))?;
        let references = img
            .references()
            .iter()
            .filter(|r| r.id() != id)
            .cloned()
            .collect();
        self.commit(Change::SetReferences { image, references })
    }

    /// Quita todas las referencias: las medidas vuelven a píxeles (o a las
    /// unidades personalizadas).
    pub fn clear_calibration(&mut self, image: ImageId) -> Result<(), DomainError> {
        if self.image(image)?.references().is_empty() {
            return Ok(());
        }
        self.commit(Change::SetReferences {
            image,
            references: Vec::new(),
        })
    }

    // ----- Unidades personalizadas -----

    /// Define una unidad cuyo valor es el segmento `a`–`b` de la imagen
    /// (p. ej. «cabezas»).
    pub fn add_custom_unit(
        &mut self,
        image: ImageId,
        name: impl Into<String>,
        a: Point,
        b: Point,
    ) -> Result<UnitId, DomainError> {
        self.image(image)?;
        let id = UnitId::from_raw(self.document.alloc_id()?);
        let unit = CustomUnit::new(id, name.into(), a, b)?;
        self.commit(Change::InsertUnit {
            image,
            index: usize::MAX,
            unit,
        })?;
        Ok(id)
    }

    /// Borra una unidad. Si era la de visualización, los resultados pasan a
    /// mostrarse en píxeles (y vuelven a ella al deshacer).
    pub fn remove_custom_unit(&mut self, image: ImageId, id: UnitId) -> Result<(), DomainError> {
        self.commit(Change::RemoveUnit { image, id })
    }

    // ----- Medidas -----

    /// Añade una medida con un nombre por defecto («Distancia 3»). Una
    /// proporción debe referirse a dos medidas existentes que no sean
    /// proporciones; un contorno con profundidad enlazada, a una medida de
    /// longitud existente (ver [`Editor::set_girth_depth`]).
    pub fn add_measurement(
        &mut self,
        image: ImageId,
        shape: Shape,
    ) -> Result<MeasurementId, DomainError> {
        self.image(image)?;
        self.check_shape(&shape)?;
        let name = self.document.suggest_measurement_name(image, shape.kind());
        let id = MeasurementId::from_raw(self.document.alloc_id()?);
        let measurement = Measurement::new(id, name, shape)?;
        self.commit(Change::InsertMeasurement {
            image,
            index: usize::MAX,
            measurement,
        })?;
        Ok(id)
    }

    fn check_shape(&self, shape: &Shape) -> Result<(), DomainError> {
        if let Shape::Girth(g) = shape {
            if let Some(depth) = g.depth() {
                self.check_girth_depth(depth)?;
            }
        }
        if let Shape::Ratio(r) = shape {
            for id in [r.numerator(), r.denominator()] {
                let (_, m) = self
                    .document
                    .find_measurement(id)
                    .ok_or(DomainError::UnknownMeasurement(id))?;
                if matches!(m.shape(), Shape::Ratio(_)) {
                    return Err(DomainError::NestedRatio);
                }
            }
        }
        Ok(())
    }

    /// Sustituye la geometría de una medida (edición completa).
    pub fn set_shape(
        &mut self,
        image: ImageId,
        id: MeasurementId,
        shape: Shape,
    ) -> Result<(), DomainError> {
        if let Shape::Ratio(r) = &shape {
            if r.numerator() == id || r.denominator() == id {
                return Err(DomainError::NestedRatio);
            }
        }
        if let Shape::Girth(g) = &shape {
            if g.depth() == Some(id) {
                return Err(DomainError::InvalidGirthDepth);
            }
        }
        self.check_shape(&shape)?;
        if self.measurement(image, id)?.shape() == &shape {
            return Ok(());
        }
        self.commit(Change::SetShape { image, id, shape })
    }

    /// La medida `depth` puede dar la profundidad de un contorno: existe (en
    /// cualquier imagen) y es una longitud recta (`length_px`), así que no
    /// es otro contorno, una proporción, un ángulo ni un rectángulo.
    fn check_girth_depth(&self, depth: MeasurementId) -> Result<(), DomainError> {
        let (_, m) = self
            .document
            .find_measurement(depth)
            .ok_or(DomainError::UnknownMeasurement(depth))?;
        m.shape()
            .length_px(self.document.marking_error_px())
            .map(drop)
            .ok_or(DomainError::InvalidGirthDepth)
    }

    fn girth(&self, image: ImageId, id: MeasurementId) -> Result<&Girth, DomainError> {
        match self.measurement(image, id)?.shape() {
            Shape::Girth(g) => Ok(g),
            _ => Err(DomainError::NotAGirth),
        }
    }

    /// Cambia la zona de un contorno (y con ella la proporción de
    /// profundidad supuesta). Un paso de deshacer; nada si no cambia.
    pub fn set_girth_zone(
        &mut self,
        image: ImageId,
        id: MeasurementId,
        zone: GirthZone,
    ) -> Result<(), DomainError> {
        let g = self.girth(image, id)?;
        if g.zone() == zone {
            return Ok(());
        }
        let shape = Shape::Girth(g.clone().with_zone(zone));
        self.commit(Change::SetShape { image, id, shape })
    }

    /// Enlaza la profundidad de un contorno con la medida `depth` (de esta
    /// u otra imagen; debe existir y ser una longitud recta) o, con `None`,
    /// vuelve a la profundidad supuesta por la zona. No puede enlazarse
    /// consigo mismo ([`DomainError::InvalidGirthDepth`]). Un paso de
    /// deshacer; nada si no cambia. Borrar después la medida enlazada no
    /// borra el contorno: queda pendiente
    /// ([`DomainError::MissingReference`]) hasta deshacer.
    pub fn set_girth_depth(
        &mut self,
        image: ImageId,
        id: MeasurementId,
        depth: Option<MeasurementId>,
    ) -> Result<(), DomainError> {
        let g = self.girth(image, id)?;
        if g.depth() == depth {
            return Ok(());
        }
        if let Some(d) = depth {
            if d == id {
                return Err(DomainError::InvalidGirthDepth);
            }
            self.check_girth_depth(d)?;
        }
        let shape = Shape::Girth(self.girth(image, id)?.clone().with_depth(depth));
        self.commit(Change::SetShape { image, id, shape })
    }

    /// Mueve un punto de una medida. Los movimientos seguidos del mismo
    /// punto (un arrastre) se fusionan en un solo paso de deshacer hasta que
    /// se llame a [`Editor::finish_gesture`] o se haga otra operación.
    pub fn move_point(
        &mut self,
        image: ImageId,
        id: MeasurementId,
        index: usize,
        point: Point,
    ) -> Result<(), DomainError> {
        let gesture = Gesture::MeasurementPoint(image, id, index);
        if self.gesture == Some(gesture) {
            let m = self.document.image_mut(image)?.measurement_mut(id)?;
            m.shape_mut().set_point(index, point)?;
            self.history.touch();
            return Ok(());
        }
        let mut shape = self.measurement(image, id)?.shape().clone();
        shape.set_point(index, point)?;
        self.commit(Change::SetShape { image, id, shape })?;
        self.gesture = Some(gesture);
        Ok(())
    }

    // ----- Guías -----

    fn guide(&self, image: ImageId, id: GuideId) -> Result<&Guide, DomainError> {
        self.image(image)?
            .guide(id)
            .ok_or(DomainError::UnknownGuide(id))
    }

    /// Añade al final de las guías de la imagen una guía con nombre por
    /// defecto («Guía 3») en `position` (`y` si es horizontal, `x` si es
    /// vertical; píxeles de imagen, dentro de ella:
    /// [`DomainError::GuideOutsideImage`]). Como mucho [`MAX_GUIDES`] por
    /// imagen ([`DomainError::TooManyGuides`]). Un paso de deshacer.
    pub fn add_guide(
        &mut self,
        image: ImageId,
        orientation: GuideOrientation,
        position: f64,
    ) -> Result<GuideId, DomainError> {
        let img = self.image(image)?;
        img.check_guide_position(orientation, position)?;
        if img.guides().len() >= MAX_GUIDES {
            return Err(DomainError::TooManyGuides { max: MAX_GUIDES });
        }
        let name = img.suggest_guide_name();
        let id = GuideId::from_raw(self.document.alloc_id()?);
        let guide = Guide::new(id, name, orientation, position)?;
        self.commit(Change::InsertGuide {
            image,
            index: usize::MAX,
            guide,
            ground: false,
        })?;
        Ok(id)
    }

    /// Lleva una guía a `position` (validada como en
    /// [`Editor::add_guide`]). Los movimientos seguidos de la misma guía
    /// (un arrastre) se fusionan en un solo paso de deshacer hasta que se
    /// llame a [`Editor::finish_gesture`] o se haga otra operación. Nada si
    /// no cambia.
    pub fn move_guide(
        &mut self,
        image: ImageId,
        id: GuideId,
        position: f64,
    ) -> Result<(), DomainError> {
        let g = self.guide(image, id)?;
        self.image(image)?
            .check_guide_position(g.orientation(), position)?;
        if g.position() == position {
            return Ok(());
        }
        let gesture = Gesture::Guide(image, id);
        if self.gesture == Some(gesture) {
            let g = self.document.image_mut(image)?.guide_mut(id)?;
            g.replace_position(position);
            self.history.touch();
            return Ok(());
        }
        self.commit(Change::SetGuidePosition {
            image,
            id,
            position,
        })?;
        self.gesture = Some(gesture);
        Ok(())
    }

    pub fn rename_guide(
        &mut self,
        image: ImageId,
        id: GuideId,
        name: impl Into<String>,
    ) -> Result<(), DomainError> {
        let name = normalize_name(name.into())?;
        if self.guide(image, id)?.name() == name {
            return Ok(());
        }
        self.commit(Change::SetGuideName { image, id, name })
    }

    /// Borra una guía. Si era el suelo, la imagen se queda sin suelo en el
    /// mismo paso de deshacer (deshacer devuelve guía y suelo).
    pub fn remove_guide(&mut self, image: ImageId, id: GuideId) -> Result<(), DomainError> {
        self.commit(Change::RemoveGuide { image, id })
    }

    /// Elige el suelo de la imagen (una guía horizontal suya:
    /// [`DomainError::UnknownGuide`], [`DomainError::GroundNotHorizontal`])
    /// o lo quita con `None`. Un paso de deshacer; nada si no cambia.
    pub fn set_ground(
        &mut self,
        image: ImageId,
        ground: Option<GuideId>,
    ) -> Result<(), DomainError> {
        let img = self.image(image)?;
        if let Some(id) = ground {
            let g = img.guide(id).ok_or(DomainError::UnknownGuide(id))?;
            if g.orientation() != GuideOrientation::Horizontal {
                return Err(DomainError::GroundNotHorizontal);
            }
        }
        if img.ground() == ground {
            return Ok(());
        }
        self.commit(Change::SetGround { image, ground })
    }

    /// Cierra el arrastre en curso: el siguiente movimiento abrirá un paso
    /// de deshacer nuevo. Llamar al soltar el ratón.
    pub fn finish_gesture(&mut self) {
        self.gesture = None;
    }

    pub fn rename_measurement(
        &mut self,
        image: ImageId,
        id: MeasurementId,
        name: impl Into<String>,
    ) -> Result<(), DomainError> {
        let name = normalize_name(name.into())?;
        if self.measurement(image, id)?.name() == name {
            return Ok(());
        }
        self.commit(Change::SetMeasurementName { image, id, name })
    }

    /// Borra una medida. Las proporciones que la usaban quedan pendientes
    /// ([`DomainError::MissingReference`]) hasta deshacer, y su entrada de
    /// la comparativa, si la tiene, sigue en la lista con error
    /// ([`DomainError::UnknownMeasurement`] en [`Document::compare`]).
    pub fn remove_measurement(
        &mut self,
        image: ImageId,
        id: MeasurementId,
    ) -> Result<(), DomainError> {
        self.commit(Change::RemoveMeasurement { image, id })
    }

    // ----- Comparativa -----

    /// Añade una medida al final de la comparativa
    /// ([`Document::lineup`]). Debe existir
    /// ([`DomainError::UnknownMeasurement`]), contar como longitud
    /// (distancia, polilínea, altura/anchura, o la estatura de una regla de
    /// cabezas o de una ficha; si no, [`DomainError::NotALength`]) y no
    /// estar ya ([`DomainError::AlreadyInLineup`]). Un paso de deshacer.
    pub fn add_to_lineup(&mut self, id: MeasurementId) -> Result<(), DomainError> {
        let (_, m) = self
            .document
            .find_measurement(id)
            .ok_or(DomainError::UnknownMeasurement(id))?;
        if m.shape()
            .length_px(self.document.marking_error_px())
            .is_none()
        {
            return Err(DomainError::NotALength);
        }
        if self.document.lineup().len() >= MAX_LINEUP {
            return Err(DomainError::LineupFull);
        }
        self.commit(Change::InsertLineup {
            index: usize::MAX,
            id,
        })
    }

    /// Quita una entrada de la comparativa, también una pendiente (cuya
    /// medida se borró). [`DomainError::NotInLineup`] si no está. Un paso
    /// de deshacer.
    pub fn remove_from_lineup(&mut self, id: MeasurementId) -> Result<(), DomainError> {
        self.commit(Change::RemoveLineup { id })
    }

    /// Lleva una entrada de la comparativa a la posición `index` de la
    /// lista final (0 = referencia); un índice más allá del final la deja
    /// la última. [`DomainError::NotInLineup`] si no está. Un paso de
    /// deshacer; nada si no cambia de sitio.
    pub fn move_in_lineup(&mut self, id: MeasurementId, index: usize) -> Result<(), DomainError> {
        let lineup = self.document.lineup();
        let from = lineup
            .iter()
            .position(|&e| e == id)
            .ok_or(DomainError::NotInLineup(id))?;
        if from == index.min(lineup.len() - 1) {
            return Ok(());
        }
        self.commit(Change::MoveInLineup { id, index })
    }

    #[cfg(test)]
    pub(crate) fn history(&self) -> &History {
        &self.history
    }
}

/// Camino que representa la longitud de una medida.
fn length_path(shape: &Shape) -> Result<Vec<Point>, DomainError> {
    match shape {
        Shape::Distance(_) | Shape::Polyline(_) | Shape::Division(_) => Ok(shape.points().to_vec()),
        Shape::Projected(p) => {
            let [a, b] = [p.points()[0], p.points()[1]];
            let end = match p.axis() {
                Axis::Vertical => Point::new(a.x, b.y),
                Axis::Horizontal => Point::new(b.x, a.y),
            };
            Ok(vec![a, end])
        }
        // La estatura: eje coronilla→suelo; en la ficha, el del cuerpo
        // (coronilla→planta si está marcada), sin extras.
        Shape::HeadRuler(r) => Ok(vec![r.crown(), r.ground()]),
        Shape::Sheet(s) => Ok(vec![s.crown(), s.base()]),
        _ => Err(DomainError::NotALength),
    }
}

#[cfg(test)]
mod girth_tests;
#[cfg(test)]
mod guide_tests;
#[cfg(test)]
mod lineup_tests;
#[cfg(test)]
mod tests;
