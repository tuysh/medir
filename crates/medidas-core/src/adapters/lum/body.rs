//! Cuerpo del formato `.lum`, común a todas las versiones.
//!
//! **Versiones.** La disposición del cuerpo es la misma desde la versión 1;
//! cada versión solo añade tipos de registro (ver [`shape_since`] y
//! [`document_record_since`]), valores nuevos dentro de uno (ver
//! [`sheet_since`]) o, en v6, una lista de registros de documento al final
//! que las anteriores no tienen (ver [`DOCUMENT_RECORDS_SINCE`]; la única
//! rama por versión). Por eso hay un único
//! lector que recibe la versión declarada en la cabecera y rechaza con
//! [`LumError::UnsupportedFeature`] lo posterior a ella (un archivo que se
//! declara v1 y trae una regla de cabezas está mal formado). El escritor
//! declara la menor versión capaz de representar el documento
//! ([`min_version`], que pregunta a cada forma con [`shape_version`]): un
//! documento sin reglas de cabezas ni fichas sale como v1, uno con reglas
//! pero sin fichas como v2, uno con fichas sin los puntos de v4 como v3,
//! uno sin contornos como mucho v4, y lo siguen abriendo las versiones
//! anteriores de la app.
//! Subir de versión por un registro nuevo = constante de tipo + brazo en
//! [`shape_since`] y [`shape_tag`] + lectura y escritura del registro +
//! subir [`super::FORMAT_VERSION`]. Si lo nuevo es un valor dentro de un
//! registro existente (como los puntos de la ficha de v4), la versión que
//! exige va en una función propia, que consultan [`shape_version`] al
//! escribir y el lector del registro al leer. Si algún día una versión
//! cambia la disposición (no solo añade registros o valores), esa parte se
//! ramifica por `version` aquí mismo, o se separa en su propio módulo si la
//! diferencia es grande.
//!
//! Historial:
//!
//! - v1: distancia, polilínea, ángulo, proyección, rectángulo, proporción.
//! - v2: regla de cabezas (registro de medida 6).
//! - v3: ficha del personaje (registro de medida 7).
//! - v4: puntos de la ficha 10 (punto más alto) y 11 (planta del pie); el
//!   registro 7 no cambia de forma.
//! - v5: contorno estimado (registro de medida 8).
//! - v6: lista de registros de documento tras las imágenes, con la
//!   comparativa (registro de documento 0). Solo se escribe v6 si la
//!   comparativa no está vacía; hasta v5 la lista no existe y el cuerpo
//!   acaba en la última imagen.
//! - v7: líneas guía y suelo de cada imagen (registro de documento 1). Solo
//!   se escribe v7 si alguna imagen tiene guías; un archivo v6 con el
//!   registro 1 se rechaza con [`LumError::UnsupportedFeature`].
//!
//! Todos los enteros y `f64` en little-endian. Textos: `u32` longitud +
//! UTF-8. Las referencias y las medidas van como registros
//! `tipo u8 + longitud u32 + carga`, de modo que una versión futura pueda
//! añadir tipos nuevos (calibración por perspectiva, puntos de fuga, datos
//! de cámara, herramientas nuevas…) con una disposición clara; este lector
//! rechaza los tipos que no conoce con [`LumError::UnsupportedFeature`] en
//! vez de interpretarlos mal.
//!
//! ```text
//! next_id u64 · error_marcado f64 · nº imágenes u32 · imagen*
//!             · [desde v6] nº registros de documento u32 · registro_doc*
//! registro_doc: tipo u8 · long u32 · carga; cada tipo como mucho una vez
//!             (repetido ⇒ `Corrupt`; desconocido ⇒ `UnsupportedFeature`)
//!   0 comparativa: nº entradas u32 · id u64 de medida por entrada, en
//!             orden (la primera es la referencia). Longitud ≠ 4 + 8·nº ⇒
//!             `Corrupt`; id 0 o ≥ next_id, o repetido ⇒ `Invalid`. Como en
//!             la proporción, el id puede no existir (medida borrada). Sin
//!             el registro, la comparativa está vacía.
//!   1 guías (desde v7): nº imágenes u32 · imagen_guías*; solo las
//!             imágenes con alguna guía, cada una como mucho una vez.
//!     imagen_guías: id u64 de imagen · id u64 de la guía suelo (0 = sin
//!             suelo) · nº guías u32 (≥ 1) · guía*, en el orden de la imagen
//!     guía:   id u64 · orientación u8 (0 horizontal, 1 vertical; otra ⇒
//!             `Corrupt`) · posición f64 (`y` o `x` en px de imagen) · nombre
//!             Imagen repetida o sin guías, o recuento por encima del tope
//!             (`MAX_GUIDES` por imagen) ⇒ `Corrupt`; imagen inexistente,
//!             posición no finita o fuera de la imagen, suelo que no es una
//!             guía horizontal de esa imagen, id 0, ≥ next_id o repetido
//!             (con cualquier otro id del documento) ⇒ `Invalid`.
//! imagen:     id u64 · nombre · ancho u32 · alto u32 · unidad
//!             · nº refs u32 · referencia* · nº unidades u32 · unidad_pers*
//!             · nº medidas u32 · medida* · nº bytes u64 · bytes
//! unidad:     0 = px | 1 + unidad_long u8 | 2 + id u64
//! referencia: id u64 · origen · tipo u8 · long u32 · carga
//!   origen:   0 estatura | 1 objeto + nombre | 2 preset + clave + nombre
//!             | 3 transferida + imagen u64 + medida u64
//!   tipo 0:   longitud: nº puntos u32 · puntos · valor f64 · tolerancia f64
//!             · unidad_long u8
//! unidad_pers: id u64 · nombre · punto · punto
//! medida:     id u64 · nombre · tipo u8 · long u32 · carga
//!   0 distancia (2 puntos) · 1 polilínea (nº u32 + puntos) · 2 ángulo
//!   (3 puntos) · 3 proyección (eje u8 + 2 puntos) · 4 rectángulo
//!   (2 puntos) · 5 proporción (id u64 + id u64)
//!   · 6 regla de cabezas (3 puntos: coronilla, mentón, suelo; desde v2)
//!   · 7 ficha (máscara u16 + un punto por bit activo, en orden de bit;
//!   desde v3). Bit i = `Landmark::ALL[i]`: 0 coronilla, 1 suelo
//!   (obligatorios), 2 mentón, 3 un hombro, 4 el otro hombro, 5 codo,
//!   6 muñeca, 7 cintura, 8 entrepierna, 9 rodilla, 10 punto más alto
//!   (desde v4), 11 planta del pie (desde v4). Bits que la versión
//!   declarada no tiene (10 y 11 en v3; del 12 en adelante siempre) ⇒
//!   `UnsupportedFeature`; longitud ≠ 2 + 16·nº bits ⇒ `Corrupt`.
//!   · 8 contorno (desde v5; longitud fija 42): 2 puntos (los bordes)
//!   · zona u8 (0 busto, 1 cintura, 2 cadera, 3 extremidad o cuello;
//!   otra ⇒ `UnsupportedFeature`) · enlace u8 (0 profundidad supuesta,
//!   1 enlazada; otro ⇒ `Corrupt`) · id u64 de la medida de profundidad
//!   (0 sin enlace; distinto de 0 sin enlace ⇒ `Corrupt`). Como en la
//!   proporción, el id puede no existir en el archivo (medida borrada).
//!   · 9 elipse (círculo u8: 0 elipse, 1 círculo · 2 puntos; desde v8)
//!   · 10 división (nº de partes u16 · 2 puntos; desde v8)
//! punto:      x f64 · y f64
//! unidad_long: 0 mm · 1 cm · 2 m · 3 in · 4 ft
//! ```

use std::io::{Read, Write};

use super::codec::{Input, Output};
use super::LumError;
use crate::domain::{
    Angle, Axis, CustomUnit, Distance, Division, Document, DomainError, Ellipse, Girth, GirthZone,
    Guide, GuideId, GuideOrientation, HeadRuler, ImageBytes, ImageId, ImageParts, Landmark,
    LengthUnit, Measurement, MeasurementId, Point, Polyline, Projected, Ratio, RealLength,
    Rectangle, Reference, ReferenceId, ReferenceImage, ReferenceKind, ReferenceSource, Shape,
    Sheet, Unit, UnitId, MAX_NAME_BYTES, MAX_PATH_POINTS,
};

// Topes de recuento: los aplican tanto el escritor como el lector, de modo
// que todo lo que se guarda sin error se puede volver a abrir.
const MAX_IMAGES: u32 = 10_000;
const MAX_REFERENCES: u32 = 10_000;
const MAX_UNITS: u32 = 10_000;
const MAX_MEASUREMENTS: u32 = 1_000_000;
const MAX_POINTS: u32 = MAX_PATH_POINTS as u32;
const MAX_LINEUP: u32 = crate::domain::MAX_LINEUP as u32;
const MAX_GUIDES: u32 = crate::domain::MAX_GUIDES as u32;
/// Registros de documento: cada tipo va como mucho una vez, así que bastan
/// muy pocos; el tope solo acota un recuento dañado.
const MAX_DOCUMENT_RECORDS: u32 = 256;

// Tamaños mínimos en bytes de cada elemento (para acotar recuentos).
const MIN_IMAGE: u64 = 8 + 4 + 8 + 1 + 4 + 4 + 4 + 8;
const MIN_RECORD: u64 = 8 + 4 + 1 + 4;
const MIN_UNIT: u64 = 8 + 4 + 32;
const MIN_DOCUMENT_RECORD: u64 = 1 + 4;
const LINEUP_ENTRY: u64 = 8;
const MIN_GUIDE_IMAGE: u64 = 8 + 8 + 4;
/// Guía sin el texto del nombre: id, orientación, posición y longitud.
const GUIDE_FIXED: u64 = 8 + 1 + 8 + 4;
const POINT: u64 = 16;

const REF_LENGTH: u8 = 0;

/// Primera versión con registros de documento tras las imágenes.
const DOCUMENT_RECORDS_SINCE: u16 = 6;
const DOC_LINEUP: u8 = 0;
const DOC_GUIDES: u8 = 1;

/// Primera versión del formato que admite cada tipo de registro de
/// documento; `None` si esta compilación no lo conoce.
const fn document_record_since(tag: u8) -> Option<u16> {
    match tag {
        DOC_LINEUP => Some(DOCUMENT_RECORDS_SINCE),
        DOC_GUIDES => Some(7),
        _ => None,
    }
}

const SHAPE_DISTANCE: u8 = 0;
const SHAPE_POLYLINE: u8 = 1;
const SHAPE_ANGLE: u8 = 2;
const SHAPE_PROJECTED: u8 = 3;
const SHAPE_RECTANGLE: u8 = 4;
const SHAPE_RATIO: u8 = 5;
const SHAPE_HEAD_RULER: u8 = 6;
const SHAPE_SHEET: u8 = 7;
const SHAPE_GIRTH: u8 = 8;
const SHAPE_ELLIPSE: u8 = 9;
const SHAPE_DIVISION: u8 = 10;

/// Carga del registro del contorno: 2 puntos + zona + bandera + id.
const GIRTH_LEN: u64 = 2 * POINT + 1 + 1 + 8;

/// Primera versión del formato que admite cada tipo de registro de medida;
/// `None` si esta compilación no lo conoce.
///
/// La versión mínima que se escribe es el máximo, para las formas
/// presentes, de esta o de lo que exija su contenido ([`shape_version`]). Si una versión futura cambia la disposición
/// del cuerpo (no solo añade registros), todo archivo escrito desde
/// entonces necesita esa versión: la mínima pasa a ser esa, como suelo de
/// [`min_version`], y estas entradas dejan de importar para la escritura.
const fn shape_since(tag: u8) -> Option<u16> {
    match tag {
        SHAPE_DISTANCE..=SHAPE_RATIO => Some(1),
        SHAPE_HEAD_RULER => Some(2),
        SHAPE_SHEET => Some(3),
        SHAPE_GIRTH => Some(5),
        SHAPE_ELLIPSE | SHAPE_DIVISION => Some(8),
        _ => None,
    }
}

/// Tipo de registro de cada forma.
const fn shape_tag(shape: &Shape) -> u8 {
    match shape {
        Shape::Distance(_) => SHAPE_DISTANCE,
        Shape::Polyline(_) => SHAPE_POLYLINE,
        Shape::Angle(_) => SHAPE_ANGLE,
        Shape::Projected(_) => SHAPE_PROJECTED,
        Shape::Rectangle(_) => SHAPE_RECTANGLE,
        Shape::HeadRuler(_) => SHAPE_HEAD_RULER,
        Shape::Sheet(_) => SHAPE_SHEET,
        Shape::Girth(_) => SHAPE_GIRTH,
        Shape::Ellipse(_) => SHAPE_ELLIPSE,
        Shape::Division(_) => SHAPE_DIVISION,
        Shape::Ratio(_) => SHAPE_RATIO,
    }
}

const fn girth_zone_code(zone: GirthZone) -> u8 {
    match zone {
        GirthZone::Bust => 0,
        GirthZone::Waist => 1,
        GirthZone::Hip => 2,
        GirthZone::Limb => 3,
    }
}

/// Puntos de la ficha añadidos en v4.
const SHEET_V4_LANDMARKS: u16 = Landmark::Top.bit() | Landmark::Sole.bit();

/// Primera versión que admite una ficha con los puntos de `mask` (solo
/// bits conocidos).
const fn sheet_since(mask: u16) -> u16 {
    if mask & SHEET_V4_LANDMARKS != 0 {
        4
    } else {
        3
    }
}

/// Menor versión capaz de representar `shape`: la de su tipo de registro
/// o, si su contenido usa algo posterior, la de ese contenido.
fn shape_version(shape: &Shape) -> u16 {
    let since = shape_since(shape_tag(shape)).unwrap_or(super::FORMAT_VERSION);
    match shape {
        Shape::Sheet(s) => since.max(sheet_since(s.mask())),
        _ => since,
    }
}

/// `true` si alguna imagen tiene guías (registro de documento 1).
fn has_guides(doc: &Document) -> bool {
    doc.images().iter().any(|img| !img.guides().is_empty())
}

/// Menor versión del formato capaz de representar `doc`: la de sus formas
/// y la de los registros de documento que necesite (comparativa no vacía,
/// guías).
pub(super) fn min_version(doc: &Document) -> u16 {
    let lineup = if doc.lineup().is_empty() {
        1
    } else {
        DOCUMENT_RECORDS_SINCE
    };
    let guides = if has_guides(doc) {
        document_record_since(DOC_GUIDES).unwrap_or(super::FORMAT_VERSION)
    } else {
        1
    };
    let floor = lineup.max(guides);
    doc.images()
        .iter()
        .flat_map(|img| img.measurements())
        .map(|m| shape_version(m.shape()))
        .fold(floor, u16::max)
}

// ---------------------------------------------------------------- escritura

/// Escribe el cuerpo con la disposición de `version` (la que declara la
/// cabecera, normalmente [`min_version`]).
pub(super) fn write_body<W: Write>(
    out: &mut Output<W>,
    doc: &Document,
    version: u16,
) -> Result<(), LumError> {
    out.u64(doc.next_id())?;
    out.f64(doc.marking_error_px())?;
    out.count_max(doc.images().len(), MAX_IMAGES)?;
    for img in doc.images() {
        out.u64(img.id().raw())?;
        out.string(img.name())?;
        out.u32(img.width())?;
        out.u32(img.height())?;
        write_unit(out, img.display_unit())?;

        out.count_max(img.references().len(), MAX_REFERENCES)?;
        for r in img.references() {
            write_reference(out, r)?;
        }

        out.count_max(img.custom_units().len(), MAX_UNITS)?;
        for u in img.custom_units() {
            out.u64(u.id().raw())?;
            out.string(u.name())?;
            let [a, b] = u.points();
            write_point(out, a)?;
            write_point(out, b)?;
        }

        out.count_max(img.measurements().len(), MAX_MEASUREMENTS)?;
        for m in img.measurements() {
            out.u64(m.id().raw())?;
            out.string(m.name())?;
            write_shape(out, m.shape())?;
        }

        let bytes = img.bytes().as_slice();
        out.u64(bytes.len() as u64)?;
        out.put(bytes)?;
    }
    // `version` ≥ `min_version`: con comparativa siempre es ≥ 6, con guías
    // ≥ 7.
    if version >= DOCUMENT_RECORDS_SINCE {
        write_document_records(out, doc)?;
    }
    Ok(())
}

/// Registros de documento (desde v6). Solo se escriben los no vacíos.
fn write_document_records<W: Write>(out: &mut Output<W>, doc: &Document) -> Result<(), LumError> {
    let lineup = doc.lineup();
    let guides = has_guides(doc);
    out.u32(u32::from(!lineup.is_empty()) + u32::from(guides))?;
    if !lineup.is_empty() {
        if lineup.len() > MAX_LINEUP as usize {
            return Err(LumError::TooLarge);
        }
        out.u8(DOC_LINEUP)?;
        out.u32(payload_len(4 + lineup.len() as u64 * LINEUP_ENTRY)?)?;
        out.count_max(lineup.len(), MAX_LINEUP)?;
        for id in lineup {
            out.u64(id.raw())?;
        }
    }
    if guides {
        write_guides(out, doc)?;
    }
    Ok(())
}

/// Registro de documento de las guías (desde v7): solo las imágenes que
/// tienen alguna.
fn write_guides<W: Write>(out: &mut Output<W>, doc: &Document) -> Result<(), LumError> {
    let guided = || doc.images().iter().filter(|img| !img.guides().is_empty());
    let len = guided().fold(4, |len, img| {
        img.guides().iter().fold(len + MIN_GUIDE_IMAGE, |len, g| {
            len + GUIDE_FIXED + g.name().len() as u64
        })
    });
    out.u8(DOC_GUIDES)?;
    out.u32(payload_len(len)?)?;
    out.count_max(guided().count(), MAX_IMAGES)?;
    for img in guided() {
        out.u64(img.id().raw())?;
        out.u64(img.ground().map_or(0, |id| id.raw()))?;
        out.count_max(img.guides().len(), MAX_GUIDES)?;
        for g in img.guides() {
            out.u64(g.id().raw())?;
            out.u8(match g.orientation() {
                GuideOrientation::Horizontal => 0,
                GuideOrientation::Vertical => 1,
            })?;
            out.f64(g.position())?;
            out.string(g.name())?;
        }
    }
    Ok(())
}

fn write_point<W: Write>(out: &mut Output<W>, p: Point) -> Result<(), LumError> {
    out.f64(p.x)?;
    out.f64(p.y)
}

fn write_points<W: Write>(out: &mut Output<W>, pts: &[Point]) -> Result<(), LumError> {
    pts.iter().try_for_each(|&p| write_point(out, p))
}

fn length_unit_code(u: LengthUnit) -> u8 {
    match u {
        LengthUnit::Millimeter => 0,
        LengthUnit::Centimeter => 1,
        LengthUnit::Meter => 2,
        LengthUnit::Inch => 3,
        LengthUnit::Foot => 4,
    }
}

fn write_unit<W: Write>(out: &mut Output<W>, unit: Unit) -> Result<(), LumError> {
    match unit {
        Unit::Pixel => out.u8(0),
        Unit::Length(u) => {
            out.u8(1)?;
            out.u8(length_unit_code(u))
        }
        Unit::Custom(id) => {
            out.u8(2)?;
            out.u64(id.raw())
        }
    }
}

/// Longitud de la carga de un registro, comprobando que cabe en `u32`.
fn payload_len(n: u64) -> Result<u32, LumError> {
    u32::try_from(n).map_err(|_| LumError::TooLarge)
}

fn write_reference<W: Write>(out: &mut Output<W>, r: &Reference) -> Result<(), LumError> {
    out.u64(r.id().raw())?;
    match r.source() {
        ReferenceSource::CharacterHeight => out.u8(0)?,
        ReferenceSource::Object { name } => {
            out.u8(1)?;
            out.string(name)?;
        }
        ReferenceSource::Preset { key, name } => {
            out.u8(2)?;
            out.string(key)?;
            out.string(name)?;
        }
        ReferenceSource::Transferred { image, measurement } => {
            out.u8(3)?;
            out.u64(image.raw())?;
            out.u64(measurement.raw())?;
        }
    }
    match r.kind() {
        ReferenceKind::Length { path, length } => {
            out.u8(REF_LENGTH)?;
            out.u32(payload_len(4 + path.len() as u64 * POINT + 8 + 8 + 1)?)?;
            out.count_max(path.len(), MAX_POINTS)?;
            write_points(out, path)?;
            out.f64(length.value())?;
            out.f64(length.tolerance())?;
            out.u8(length_unit_code(length.unit()))
        }
    }
}

fn write_shape<W: Write>(out: &mut Output<W>, shape: &Shape) -> Result<(), LumError> {
    let pts = shape.points();
    let points_len = pts.len() as u64 * POINT;
    let len = match shape {
        Shape::Polyline(_) => 4 + points_len,
        Shape::Projected(_) => 1 + points_len,
        Shape::Sheet(_) | Shape::Division(_) => 2 + points_len,
        Shape::Ellipse(_) => 1 + points_len,
        Shape::Girth(_) => GIRTH_LEN,
        Shape::Ratio(_) => 16,
        Shape::Distance(_) | Shape::Angle(_) | Shape::Rectangle(_) | Shape::HeadRuler(_) => {
            points_len
        }
    };
    out.u8(shape_tag(shape))?;
    out.u32(payload_len(len)?)?;
    match shape {
        Shape::Polyline(_) => out.count_max(pts.len(), MAX_POINTS)?,
        Shape::Projected(p) => out.u8(match p.axis() {
            Axis::Vertical => 0,
            Axis::Horizontal => 1,
        })?,
        Shape::Ratio(r) => {
            out.u64(r.numerator().raw())?;
            out.u64(r.denominator().raw())?;
        }
        Shape::Sheet(s) => out.u16(s.mask())?,
        Shape::Ellipse(e) => out.u8(u8::from(e.is_circle()))?,
        Shape::Division(d) => out.u16(d.parts())?,
        Shape::Girth(g) => {
            // A diferencia de los anteriores, los datos van tras los puntos.
            write_points(out, pts)?;
            out.u8(girth_zone_code(g.zone()))?;
            out.u8(u8::from(g.depth().is_some()))?;
            return out.u64(g.depth().map_or(0, |id| id.raw()));
        }
        _ => {}
    }
    write_points(out, pts)
}

// ---------------------------------------------------------------- lectura

/// Lee el cuerpo de un archivo de la versión `version` (ya validada:
/// entre 1 y [`super::FORMAT_VERSION`]).
pub(super) fn read_body<R: Read>(input: &mut Input<R>, version: u16) -> Result<Document, LumError> {
    let next_id = input.u64()?;
    let marking_error = input.f64()?;
    let n_images = input.count(MAX_IMAGES, MIN_IMAGE)?;
    let mut images = Vec::with_capacity(n_images.min(64));
    for _ in 0..n_images {
        images.push(read_image(input, version)?);
    }
    if version < DOCUMENT_RECORDS_SINCE {
        return Ok(Document::restore(next_id, marking_error, images)?);
    }
    let mut lineup = None;
    let mut guides = None;
    let n = input.count(MAX_DOCUMENT_RECORDS, MIN_DOCUMENT_RECORD)?;
    for _ in 0..n {
        record(input, |input, tag, len| {
            if !document_record_since(tag).is_some_and(|since| since <= version) {
                return Err(LumError::UnsupportedFeature("dato del documento"));
            }
            let repeated = || LumError::Corrupt("registro de documento repetido");
            match tag {
                DOC_LINEUP if lineup.is_some() => Err(repeated()),
                DOC_LINEUP => {
                    lineup = Some(read_lineup(input, len)?);
                    Ok(())
                }
                DOC_GUIDES if guides.is_some() => Err(repeated()),
                DOC_GUIDES => {
                    guides = Some(read_guides(input)?);
                    Ok(())
                }
                _ => Err(LumError::UnsupportedFeature("dato del documento")),
            }
        })?;
    }
    // Las guías entran en sus imágenes antes de reconstruir el documento:
    // así `Document::restore` comprueba sus ids con todos los demás.
    let images = match guides {
        Some(guides) => attach_guides(images, guides)?,
        None => images,
    };
    let doc = Document::restore(next_id, marking_error, images)?;
    Ok(doc.with_lineup(lineup.unwrap_or_default())?)
}

/// Guías de una imagen leídas del registro de documento 1.
struct ImageGuides {
    image: ImageId,
    ground: Option<GuideId>,
    /// `None` cuando ya se han entregado a su imagen.
    guides: Option<Vec<Guide>>,
}

/// Carga del registro de las guías. La longitud la comprueba [`record`].
fn read_guides<R: Read>(input: &mut Input<R>) -> Result<Vec<ImageGuides>, LumError> {
    let n = input.count(MAX_IMAGES, MIN_GUIDE_IMAGE)?;
    let mut entries = Vec::with_capacity(n.min(64));
    for _ in 0..n {
        let image = ImageId::from_raw(input.u64()?);
        let ground = match input.u64()? {
            0 => None,
            id => Some(GuideId::from_raw(id)),
        };
        let count = input.count(MAX_GUIDES, GUIDE_FIXED)?;
        if count == 0 {
            return Err(LumError::Corrupt(
                "imagen sin guías en el registro de guías",
            ));
        }
        let mut guides = Vec::with_capacity(count.min(64));
        for _ in 0..count {
            let id = GuideId::from_raw(input.u64()?);
            let orientation = match input.u8()? {
                0 => GuideOrientation::Horizontal,
                1 => GuideOrientation::Vertical,
                _ => return Err(LumError::Corrupt("orientación de guía desconocida")),
            };
            let position = input.f64()?;
            let name = input.string(MAX_NAME_BYTES)?;
            guides.push(Guide::new(id, name, orientation, position)?);
        }
        entries.push(ImageGuides {
            image,
            ground,
            guides: Some(guides),
        });
    }
    entries.sort_unstable_by_key(|e| e.image);
    if entries.windows(2).any(|w| w[0].image == w[1].image) {
        return Err(LumError::Corrupt("imagen repetida en el registro de guías"));
    }
    Ok(entries)
}

/// Pone a cada imagen sus guías (`entries` ordenado por id de imagen, sin
/// repetidos). Una entrada de una imagen que no existe es inválida. Si dos
/// imágenes comparten id, la segunda se queda sin guías y
/// `Document::restore` rechaza el id repetido.
fn attach_guides(
    images: Vec<ReferenceImage>,
    mut entries: Vec<ImageGuides>,
) -> Result<Vec<ReferenceImage>, LumError> {
    let images = images
        .into_iter()
        .map(|img| {
            let Ok(i) = entries.binary_search_by_key(&img.id(), |e| e.image) else {
                return Ok(img);
            };
            let e = &mut entries[i];
            match e.guides.take() {
                Some(guides) => img.with_guides(guides, e.ground),
                None => Ok(img),
            }
        })
        .collect::<Result<Vec<_>, _>>()?;
    if let Some(e) = entries.iter().find(|e| e.guides.is_some()) {
        return Err(DomainError::UnknownImage(e.image).into());
    }
    Ok(images)
}

/// Carga del registro de la comparativa: recuento + ids.
fn read_lineup<R: Read>(input: &mut Input<R>, len: u64) -> Result<Vec<MeasurementId>, LumError> {
    let n = input.count(MAX_LINEUP, LINEUP_ENTRY)?;
    if len != 4 + n as u64 * LINEUP_ENTRY {
        return Err(LumError::Corrupt("longitud de registro incoherente"));
    }
    let mut ids = Vec::with_capacity(n.min(1024));
    for _ in 0..n {
        ids.push(MeasurementId::from_raw(input.u64()?));
    }
    Ok(ids)
}

fn read_image<R: Read>(input: &mut Input<R>, version: u16) -> Result<ReferenceImage, LumError> {
    let id = ImageId::from_raw(input.u64()?);
    let name = input.string(MAX_NAME_BYTES)?;
    let width = input.u32()?;
    let height = input.u32()?;
    let display_unit = read_unit(input)?;

    let n = input.count(MAX_REFERENCES, MIN_RECORD)?;
    let mut references = Vec::with_capacity(n.min(64));
    for _ in 0..n {
        references.push(read_reference(input)?);
    }

    let n = input.count(MAX_UNITS, MIN_UNIT)?;
    let mut custom_units = Vec::with_capacity(n.min(64));
    for _ in 0..n {
        let id = UnitId::from_raw(input.u64()?);
        let name = input.string(MAX_NAME_BYTES)?;
        let a = read_point(input)?;
        let b = read_point(input)?;
        custom_units.push(CustomUnit::new(id, name, a, b)?);
    }

    let n = input.count(MAX_MEASUREMENTS, MIN_RECORD)?;
    let mut measurements = Vec::with_capacity(n.min(1024));
    for _ in 0..n {
        let id = MeasurementId::from_raw(input.u64()?);
        let name = input.string(MAX_NAME_BYTES)?;
        let shape = record(input, |input, tag, len| {
            read_shape(input, tag, len, version)
        })?;
        measurements.push(Measurement::new(id, name, shape)?);
    }

    let len = input.u64()?;
    if len > input.remaining() {
        return Err(LumError::Truncated);
    }
    let bytes = ImageBytes::new(input.bytes(len)?);
    Ok(ReferenceImage::restore(ImageParts {
        id,
        name,
        bytes,
        width,
        height,
        display_unit,
        references,
        custom_units,
        measurements,
    })?)
}

fn read_point<R: Read>(input: &mut Input<R>) -> Result<Point, LumError> {
    Ok(Point::new(input.f64()?, input.f64()?))
}

fn read_points<R: Read>(input: &mut Input<R>, n: usize) -> Result<Vec<Point>, LumError> {
    let mut pts = Vec::with_capacity(n);
    for _ in 0..n {
        pts.push(read_point(input)?);
    }
    Ok(pts)
}

fn read_fixed<R: Read, const N: usize>(input: &mut Input<R>) -> Result<[Point; N], LumError> {
    let mut pts = [Point::default(); N];
    for p in &mut pts {
        *p = read_point(input)?;
    }
    Ok(pts)
}

fn read_length_unit<R: Read>(input: &mut Input<R>) -> Result<LengthUnit, LumError> {
    Ok(match input.u8()? {
        0 => LengthUnit::Millimeter,
        1 => LengthUnit::Centimeter,
        2 => LengthUnit::Meter,
        3 => LengthUnit::Inch,
        4 => LengthUnit::Foot,
        _ => return Err(LumError::Corrupt("unidad desconocida")),
    })
}

fn read_unit<R: Read>(input: &mut Input<R>) -> Result<Unit, LumError> {
    Ok(match input.u8()? {
        0 => Unit::Pixel,
        1 => Unit::Length(read_length_unit(input)?),
        2 => Unit::Custom(UnitId::from_raw(input.u64()?)),
        _ => return Err(LumError::Corrupt("unidad desconocida")),
    })
}

/// Lee un registro `tipo u8 + longitud u32 + carga` y comprueba que el
/// lector de la carga (que recibe el tipo y la longitud declarada) consume
/// exactamente esa longitud.
fn record<R: Read, T>(
    input: &mut Input<R>,
    read: impl FnOnce(&mut Input<R>, u8, u64) -> Result<T, LumError>,
) -> Result<T, LumError> {
    let tag = input.u8()?;
    let len = u64::from(input.u32()?);
    if len > input.remaining() {
        return Err(LumError::Truncated);
    }
    let end = input.remaining() - len;
    let value = read(input, tag, len)?;
    if input.remaining() != end {
        return Err(LumError::Corrupt("longitud de registro incoherente"));
    }
    Ok(value)
}

fn read_reference<R: Read>(input: &mut Input<R>) -> Result<Reference, LumError> {
    let id = ReferenceId::from_raw(input.u64()?);
    let source = match input.u8()? {
        0 => ReferenceSource::CharacterHeight,
        1 => ReferenceSource::Object {
            name: input.string(MAX_NAME_BYTES)?,
        },
        2 => ReferenceSource::Preset {
            key: input.string(MAX_NAME_BYTES)?,
            name: input.string(MAX_NAME_BYTES)?,
        },
        3 => ReferenceSource::Transferred {
            image: ImageId::from_raw(input.u64()?),
            measurement: MeasurementId::from_raw(input.u64()?),
        },
        _ => return Err(LumError::Corrupt("origen de referencia desconocido")),
    };
    record(input, |input, tag, _| match tag {
        REF_LENGTH => {
            let n = input.count(MAX_POINTS, POINT)?;
            let path = read_points(input, n)?;
            let value = input.f64()?;
            let tolerance = input.f64()?;
            let unit = read_length_unit(input)?;
            let length = RealLength::with_tolerance(value, tolerance, unit)?;
            Ok(Reference::length(id, source, path, length)?)
        }
        _ => Err(LumError::UnsupportedFeature("tipo de calibración")),
    })
}

fn read_shape<R: Read>(
    input: &mut Input<R>,
    tag: u8,
    len: u64,
    version: u16,
) -> Result<Shape, LumError> {
    if !shape_since(tag).is_some_and(|since| since <= version) {
        return Err(LumError::UnsupportedFeature("herramienta de medición"));
    }
    Ok(match tag {
        SHAPE_DISTANCE => {
            let [a, b] = read_fixed(input)?;
            Shape::Distance(Distance::new(a, b)?)
        }
        SHAPE_POLYLINE => {
            let n = input.count(MAX_POINTS, POINT)?;
            Shape::Polyline(Polyline::new(read_points(input, n)?)?)
        }
        SHAPE_ANGLE => {
            let [a, v, b] = read_fixed(input)?;
            Shape::Angle(Angle::new(a, v, b)?)
        }
        SHAPE_PROJECTED => {
            let axis = match input.u8()? {
                0 => Axis::Vertical,
                1 => Axis::Horizontal,
                _ => return Err(LumError::Corrupt("eje desconocido")),
            };
            let [a, b] = read_fixed(input)?;
            Shape::Projected(Projected::new(axis, a, b)?)
        }
        SHAPE_RECTANGLE => {
            let [a, b] = read_fixed(input)?;
            Shape::Rectangle(Rectangle::new(a, b)?)
        }
        SHAPE_RATIO => Shape::Ratio(Ratio::new(
            MeasurementId::from_raw(input.u64()?),
            MeasurementId::from_raw(input.u64()?),
        )),
        SHAPE_HEAD_RULER => {
            let [crown, chin, ground] = read_fixed(input)?;
            Shape::HeadRuler(HeadRuler::new(crown, chin, ground)?)
        }
        SHAPE_SHEET => Shape::Sheet(read_sheet(input, len, version)?),
        SHAPE_GIRTH => Shape::Girth(read_girth(input, len)?),
        SHAPE_ELLIPSE => {
            let circle = match input.u8()? {
                0 => false,
                1 => true,
                _ => return Err(LumError::Corrupt("tipo de elipse desconocido")),
            };
            let [a, b] = read_fixed(input)?;
            Shape::Ellipse(Ellipse::new(a, b, circle)?)
        }
        SHAPE_DIVISION => {
            let parts = input.u16()?;
            let [a, b] = read_fixed(input)?;
            Shape::Division(Division::new(a, b, parts)?)
        }

        _ => return Err(LumError::UnsupportedFeature("herramienta de medición")),
    })
}

/// Carga del registro del contorno: puntos, zona y enlace de profundidad.
fn read_girth<R: Read>(input: &mut Input<R>, len: u64) -> Result<Girth, LumError> {
    if len != GIRTH_LEN {
        return Err(LumError::Corrupt("longitud de registro incoherente"));
    }
    let [a, b] = read_fixed(input)?;
    let zone = match input.u8()? {
        0 => GirthZone::Bust,
        1 => GirthZone::Waist,
        2 => GirthZone::Hip,
        3 => GirthZone::Limb,
        _ => return Err(LumError::UnsupportedFeature("tipo de zona de contorno")),
    };
    let flag = input.u8()?;
    let id = input.u64()?;
    let depth = match (flag, id) {
        (0, 0) => None,
        (1, id) if id != 0 => Some(MeasurementId::from_raw(id)),
        _ => return Err(LumError::Corrupt("enlace de profundidad")),
    };
    Ok(Girth::new(a, b, zone, depth)?)
}

/// Carga del registro de la ficha: máscara + puntos presentes. La máscara
/// solo puede usar los puntos que existen en la versión `version`.
fn read_sheet<R: Read>(input: &mut Input<R>, len: u64, version: u16) -> Result<Sheet, LumError> {
    let mask = input.u16()?;
    if mask & !Landmark::KNOWN_MASK != 0 || sheet_since(mask) > version {
        return Err(LumError::UnsupportedFeature("punto de la ficha"));
    }
    if len != 2 + u64::from(mask.count_ones()) * POINT {
        return Err(LumError::Corrupt("longitud de registro incoherente"));
    }
    let mut pairs = [(Landmark::Crown, Point::default()); Landmark::ALL.len()];
    let mut n = 0;
    for landmark in Landmark::ALL {
        if mask & landmark.bit() != 0 {
            pairs[n] = (landmark, read_point(input)?);
            n += 1;
        }
    }
    Ok(Sheet::new(&pairs[..n])?)
}
