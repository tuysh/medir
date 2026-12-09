use crate::adapters::atomic::temp_path;
use std::fs;
use std::path::PathBuf;

use super::crc::Crc32;
use super::*;
use crate::app::Editor;
use crate::domain::presets::find_preset;
use crate::domain::{
    ImageId, LengthUnit, Point, RealLength, ReferenceSource, Shape, ToolKind, Unit,
};

fn p(x: f64, y: f64) -> Point {
    Point::new(x, y)
}

/// Documento que usa todas las variantes que el formato debe conservar.
fn full_document() -> Document {
    document(FORMAT_VERSION)
}

/// Documento con todas las variantes que caben en la versión `version` del
/// formato: v1 sin regla de cabezas ni ficha, v2 con regla y sin ficha, v3
/// con las dos, v4 con la ficha usando además punto más alto y planta, v5
/// con dos contornos (uno enlazado con la primera distancia y otro con la
/// profundidad supuesta), v6 con una comparativa (ficha, altura, una
/// entrada pendiente cuya medida se borró y la regla de cabezas), v7 con
/// guías (en la primera imagen, dos horizontales, una de ellas el suelo, y
/// una vertical renombrada; en la segunda, una vertical sin suelo; y una
/// guía borrada). Con 1 a 6 reproduce exactamente lo que escribía la app
/// publicada de cada versión (ver los archivos de `tests/fixtures`).
fn document(version: u16) -> Document {
    let mut ed = Editor::new();
    ed.set_marking_error(2.25).unwrap();
    let a = ed
        .add_image(
            "Heroína",
            vec![0x89, b'P', b'N', b'G', 1, 2, 3, 4],
            1920,
            1080,
        )
        .unwrap();
    let b = ed
        .add_image("Espada", (0..=255u8).collect::<Vec<_>>(), 64, 32)
        .unwrap();

    let cm = |v| RealLength::new(v, LengthUnit::Centimeter).unwrap();
    ed.add_reference(
        a,
        ReferenceSource::CharacterHeight,
        vec![p(0.0, 0.0), p(0.0, 340.0)],
        cm(170.0),
    )
    .unwrap();
    ed.add_reference(
        a,
        ReferenceSource::Object {
            name: "puerta".into(),
        },
        vec![p(1.0, 2.0), p(3.5, 200.25), p(4.0, 410.0)],
        RealLength::with_tolerance(203.0, 5.0, LengthUnit::Centimeter).unwrap(),
    )
    .unwrap();
    ed.add_preset_reference(
        a,
        find_preset("card-id1-width").unwrap(),
        vec![p(5.0, 5.0), p(48.0, 5.0)],
        None,
    )
    .unwrap();
    let heads = ed
        .add_custom_unit(a, "cabezas", p(0.0, 0.0), p(0.0, 45.0))
        .unwrap();
    ed.set_display_unit(a, Unit::Custom(heads)).unwrap();
    ed.set_display_unit(b, Unit::Length(LengthUnit::Inch))
        .unwrap();

    let mut ids = Vec::new();
    for kind in ToolKind::ALL {
        let pts = match kind {
            ToolKind::Ratio => continue,
            ToolKind::Circle | ToolKind::Ellipse | ToolKind::Division if version < 8 => continue,
            ToolKind::HeadRuler if version < 2 => continue,
            ToolKind::Sheet if version < 3 => continue,
            ToolKind::Girth if version < 5 => continue,
            ToolKind::Girth => {
                use crate::domain::GirthZone;
                let linked =
                    Shape::girth(p(7.5, 300.25), p(96.0, 301.0), GirthZone::Hip, Some(ids[0]))
                        .unwrap();
                ids.push(ed.add_measurement(a, linked).unwrap());
                let assumed =
                    Shape::girth(p(12.0, 200.5), p(88.125, 199.0), GirthZone::Bust, None).unwrap();
                ids.push(ed.add_measurement(a, assumed).unwrap());
                continue;
            }
            ToolKind::Sheet => {
                let sheet = if version < 4 {
                    sample_sheet()
                } else {
                    sample_sheet_with_extras()
                };
                ids.push(ed.add_measurement(a, sheet).unwrap());
                continue;
            }
            ToolKind::Angle => vec![p(10.0, 0.0), p(0.0, 0.0), p(0.0, 10.0)],
            ToolKind::HeadRuler => vec![p(3.0, 1.0), p(4.5, 30.25), p(2.0, 240.0)],
            ToolKind::Polyline => vec![p(0.0, 0.0), p(1.0, 1.0), p(2.0, 0.5), p(-3.0, 7.0)],
            _ => vec![p(1.5, 2.5), p(100.0, -20.0)],
        };
        ids.push(
            ed.add_measurement(a, Shape::from_points(kind, pts).unwrap())
                .unwrap(),
        );
    }
    ed.rename_measurement(a, ids[0], "Pierna «izquierda»")
        .unwrap();
    ed.add_measurement(a, Shape::ratio(ids[0], ids[3])).unwrap();
    ed.transfer_scale(a, ids[0], b, vec![p(0.0, 0.0), p(10.0, 10.0)])
        .unwrap();
    if version >= 6 {
        let gone = ed
            .add_measurement(
                b,
                Shape::from_points(ToolKind::Distance, vec![p(1.0, 1.0), p(1.0, 30.0)]).unwrap(),
            )
            .unwrap();
        for id in [ids[7], ids[3], gone, ids[6]] {
            ed.add_to_lineup(id).unwrap();
        }
        ed.remove_measurement(b, gone).unwrap();
    }
    if version >= 7 {
        use crate::domain::GuideOrientation::{Horizontal, Vertical};
        let eyes = ed.add_guide(a, Horizontal, 300.25).unwrap();
        ed.rename_guide(a, eyes, "Ojos «altos»").unwrap();
        let ground = ed.add_guide(a, Horizontal, 1000.5).unwrap();
        let gone = ed.add_guide(a, Vertical, 3.0).unwrap();
        ed.add_guide(a, Vertical, 1920.0).unwrap();
        ed.remove_guide(a, gone).unwrap();
        ed.set_ground(a, Some(ground)).unwrap();
        ed.add_guide(b, Vertical, 10.125).unwrap();
    }
    ed.document().clone()
}

/// Ficha con algunos opcionales saltados (máscara no trivial) y
/// coordenadas fraccionarias.
fn sample_sheet() -> Shape {
    use crate::domain::Landmark::*;
    Shape::sheet(&[
        (Crown, p(50.5, 3.25)),
        (Ground, p(52.0, 803.75)),
        (Chin, p(50.0, 104.5)),
        (ShoulderB, p(91.125, 150.0)),
        (Wrist, p(95.0, 421.0)),
        (Crotch, p(51.0, 402.5)),
        (Knee, p(60.0, 601.0)),
    ])
    .unwrap()
}

/// [`sample_sheet`] con punto más alto y planta (necesita v4).
fn sample_sheet_with_extras() -> Shape {
    use crate::domain::Landmark::*;
    Shape::sheet(&[
        (Crown, p(50.5, 3.25)),
        (Ground, p(52.0, 803.75)),
        (Chin, p(50.0, 104.5)),
        (ShoulderB, p(91.125, 150.0)),
        (Wrist, p(95.0, 421.0)),
        (Crotch, p(51.0, 402.5)),
        (Knee, p(60.0, 601.0)),
        (Top, p(49.75, -40.5)),
        (Sole, p(51.875, 790.125)),
    ])
    .unwrap()
}

fn encode(doc: &Document) -> Vec<u8> {
    write(Vec::new(), doc).unwrap()
}

fn decode(bytes: &[u8]) -> Result<Document, LumError> {
    read(bytes, bytes.len() as u64)
}

/// Sustituye los 4 últimos bytes por el CRC correcto del resto.
fn fix_crc(mut bytes: Vec<u8>) -> Vec<u8> {
    let body = bytes.len() - 4;
    let mut crc = Crc32::new();
    crc.update(&bytes[..body]);
    bytes[body..].copy_from_slice(&crc.finish().to_le_bytes());
    bytes
}

/// Cabecera de la versión dada + next_id + error de marcado, sin CRC.
fn header(version: u16) -> Vec<u8> {
    let mut v = MAGIC.to_vec();
    v.extend_from_slice(&version.to_le_bytes());
    v.extend_from_slice(&0u16.to_le_bytes());
    v.extend_from_slice(&100u64.to_le_bytes());
    v.extend_from_slice(&1.5f64.to_le_bytes());
    v
}

fn with_trailer(mut v: Vec<u8>) -> Vec<u8> {
    v.extend_from_slice(&[0; 4]);
    fix_crc(v)
}

/// Una imagen mínima hasta justo antes de sus referencias.
fn image_prefix(v: &mut Vec<u8>, name_len: u32) {
    v.extend_from_slice(&1u32.to_le_bytes()); // una imagen
    v.extend_from_slice(&1u64.to_le_bytes()); // id
    v.extend_from_slice(&name_len.to_le_bytes());
}

#[test]
fn round_trip_preserves_everything() {
    let doc = full_document();
    let bytes = encode(&doc);
    assert_eq!(&bytes[..8], &MAGIC);
    let back = decode(&bytes).unwrap();
    assert_eq!(back, doc);
    // Mismas lecturas tras la ida y vuelta.
    for img in doc.images() {
        for m in img.measurements() {
            assert_eq!(
                back.evaluate(img.id(), m.id()).map(|r| r.to_string()),
                doc.evaluate(img.id(), m.id()).map(|r| r.to_string())
            );
        }
    }
    // Determinista: volver a escribir da los mismos bytes.
    assert_eq!(encode(&back), bytes);
}

#[test]
fn empty_document_round_trips() {
    let doc = Document::new();
    assert_eq!(decode(&encode(&doc)).unwrap(), doc);
}

#[test]
fn every_truncation_is_an_error() {
    let bytes = encode(&full_document());
    for len in 0..bytes.len() {
        let r = decode(&bytes[..len]);
        assert!(r.is_err(), "longitud {len} aceptada");
    }
    // Lector más corto de lo que dice el tamaño declarado.
    assert!(matches!(
        read(&bytes[..bytes.len() - 10], bytes.len() as u64),
        Err(LumError::Truncated)
    ));
}

#[test]
fn every_bit_flip_is_detected() {
    let bytes = encode(&full_document());
    for i in 0..bytes.len() {
        for bit in [0u8, 3, 7] {
            let mut damaged = bytes.clone();
            damaged[i] ^= 1 << bit;
            assert!(decode(&damaged).is_err(), "byte {i} bit {bit} no detectado");
        }
    }
}

#[test]
fn not_a_lum_file() {
    assert!(matches!(
        decode(b"\x89PNG\r\n\x1a\n...."),
        Err(LumError::NotLum)
    ));
    assert!(matches!(decode(b"hola"), Err(LumError::NotLum)));
    assert!(matches!(decode(&MAGIC[..5]), Err(LumError::Truncated)));
    assert!(matches!(decode(&MAGIC), Err(LumError::Truncated)));
}

#[test]
fn future_version_is_rejected() {
    let bytes = with_trailer(header(FORMAT_VERSION + 1));
    match decode(&bytes) {
        Err(LumError::UnsupportedVersion { found, newest }) => {
            assert_eq!(found, FORMAT_VERSION + 1);
            assert_eq!(newest, FORMAT_VERSION);
        }
        other => panic!("{other:?}"),
    }
    assert!(matches!(
        decode(&with_trailer(header(0))),
        Err(LumError::Corrupt(_))
    ));
}

#[test]
fn absurd_declared_sizes_fail_without_allocating() {
    // Nombre de 4 GiB (con relleno para superar la comprobación del
    // recuento de imágenes y llegar al campo de longitud).
    let mut v = header(1);
    image_prefix(&mut v, u32::MAX);
    v.extend_from_slice(&[0; 64]);
    assert!(matches!(
        decode(&with_trailer(v)),
        Err(LumError::Corrupt(_))
    ));

    // Nombre que no cabe en lo que queda.
    let mut v = header(1);
    image_prefix(&mut v, 1000);
    v.extend_from_slice(&[0; 64]);
    assert!(matches!(decode(&with_trailer(v)), Err(LumError::Truncated)));

    // Recuento de imágenes desorbitado y recuento que no cabe.
    let mut v = header(1);
    v.extend_from_slice(&u32::MAX.to_le_bytes());
    assert!(matches!(
        decode(&with_trailer(v)),
        Err(LumError::Corrupt(_))
    ));
    let mut v = header(1);
    v.extend_from_slice(&5000u32.to_le_bytes());
    assert!(matches!(decode(&with_trailer(v)), Err(LumError::Truncated)));
}

/// Documento de una imagen con nombre «a», sin referencias ni unidades, con
/// los registros de medida dados y bytes de imagen `[7, 7]`.
fn one_image(measurements: &[u8], count: u32, image_len: u64) -> Vec<u8> {
    one_image_v(1, measurements, count, image_len)
}

/// Como [`one_image`], declarando la versión `version`.
fn one_image_v(version: u16, measurements: &[u8], count: u32, image_len: u64) -> Vec<u8> {
    let mut v = header(version);
    image_prefix(&mut v, 1);
    v.push(b'a');
    v.extend_from_slice(&10u32.to_le_bytes());
    v.extend_from_slice(&10u32.to_le_bytes());
    v.push(0); // unidad: px
    v.extend_from_slice(&0u32.to_le_bytes()); // referencias
    v.extend_from_slice(&0u32.to_le_bytes()); // unidades
    v.extend_from_slice(&count.to_le_bytes());
    v.extend_from_slice(measurements);
    v.extend_from_slice(&image_len.to_le_bytes());
    v.extend_from_slice(&[7, 7]);
    with_trailer(v)
}

fn measurement_record(tag: u8, declared_len: u32, payload: &[u8]) -> Vec<u8> {
    let mut v = 2u64.to_le_bytes().to_vec();
    v.extend_from_slice(&1u32.to_le_bytes());
    v.push(b'm');
    v.push(tag);
    v.extend_from_slice(&declared_len.to_le_bytes());
    v.extend_from_slice(payload);
    v
}

fn points(pts: &[f64]) -> Vec<u8> {
    pts.iter().flat_map(|x| x.to_le_bytes()).collect()
}

#[test]
fn handcrafted_minimal_file_is_valid() {
    let rec = measurement_record(0, 32, &points(&[0.0, 0.0, 3.0, 4.0]));
    let doc = decode(&one_image(&rec, 1, 2)).unwrap();
    let img = doc.image(ImageId::from_raw(1)).unwrap();
    assert_eq!(img.bytes().as_slice(), &[7, 7]);
    assert_eq!(img.measurements().len(), 1);
}

#[test]
fn malformed_records_are_typed_errors() {
    let good = points(&[0.0, 0.0, 3.0, 4.0]);

    let unknown = measurement_record(200, 32, &good);
    assert!(matches!(
        decode(&one_image(&unknown, 1, 2)),
        Err(LumError::UnsupportedFeature(_))
    ));

    let wrong_len = measurement_record(0, 40, &[good.clone(), vec![0; 8]].concat());
    assert!(matches!(
        decode(&one_image(&wrong_len, 1, 2)),
        Err(LumError::Corrupt(_))
    ));

    let nan = measurement_record(0, 32, &points(&[f64::NAN, 0.0, 3.0, 4.0]));
    assert!(matches!(
        decode(&one_image(&nan, 1, 2)),
        Err(LumError::Invalid(DomainError::InvalidPoint))
    ));

    let rec = measurement_record(0, 32, &good);
    assert!(matches!(
        decode(&one_image(&rec, 1, u64::MAX)),
        Err(LumError::Truncated)
    ));
    assert!(matches!(
        decode(&one_image(&rec, 1, 1)),
        Err(LumError::Corrupt(_))
    ));
}

fn declared_version(bytes: &[u8]) -> u16 {
    u16::from_le_bytes([bytes[8], bytes[9]])
}

/// Se escribe la menor versión que representa el documento: v1 sin reglas
/// de cabezas ni fichas (lo abren las versiones anteriores de la app), v2
/// con alguna regla, v3 con alguna ficha, v4 si alguna ficha usa el punto
/// más alto o la planta.
#[test]
fn writes_the_minimum_version() {
    assert_eq!(FORMAT_VERSION, 8);
    assert_eq!(declared_version(&encode(&Document::new())), 1);
    assert_eq!(declared_version(&encode(&document(1))), 1);
    assert_eq!(declared_version(&encode(&document(2))), 2);
    assert_eq!(declared_version(&encode(&document(3))), 3);
    assert_eq!(declared_version(&encode(&document(4))), 4);
    assert_eq!(declared_version(&encode(&document(5))), 5);
    assert_eq!(declared_version(&encode(&document(6))), 6);
    assert_eq!(declared_version(&encode(&document(7))), 7);
    assert_eq!(declared_version(&encode(&full_document())), 8);
    // Borrar la única regla vuelve a v1.
    let mut ed = Editor::new();
    let img = ed.add_image("a", vec![1], 10, 10).unwrap();
    let pts = vec![p(0.0, 0.0), p(0.0, 2.0), p(0.0, 9.0)];
    let id = ed
        .add_measurement(img, Shape::from_points(ToolKind::HeadRuler, pts).unwrap())
        .unwrap();
    assert_eq!(declared_version(&encode(ed.document())), 2);
    // Una ficha sube a v3; borrarla vuelve a v2, y quitar la regla a v1.
    let sheet = ed.add_measurement(img, sample_sheet()).unwrap();
    assert_eq!(declared_version(&encode(ed.document())), 3);
    ed.remove_measurement(img, sheet).unwrap();
    assert_eq!(declared_version(&encode(ed.document())), 2);
    ed.remove_measurement(img, id).unwrap();
    assert_eq!(declared_version(&encode(ed.document())), 1);
    // Solo una ficha, sin regla: v3.
    let sheet = ed.add_measurement(img, sample_sheet()).unwrap();
    assert_eq!(declared_version(&encode(ed.document())), 3);

    // La versión depende de los puntos de la ficha: con punto más alto o
    // planta, v4; al quitarlos (o la ficha) vuelve a v3 (o a v1).
    use crate::domain::Landmark::{Crown, Ground, Sole, Top};
    let base = [(Crown, p(0.0, 0.0)), (Ground, p(0.0, 9.0))];
    for extra in [(Top, p(0.0, -1.0)), (Sole, p(0.0, 8.0))] {
        let with = Shape::sheet(&[base[0], base[1], extra]).unwrap();
        ed.set_shape(img, sheet, with).unwrap();
        assert_eq!(declared_version(&encode(ed.document())), 4, "{extra:?}");
        ed.set_shape(img, sheet, Shape::sheet(&base).unwrap())
            .unwrap();
        assert_eq!(declared_version(&encode(ed.document())), 3);
    }
    let v4 = ed.add_measurement(img, sample_sheet_with_extras()).unwrap();
    assert_eq!(declared_version(&encode(ed.document())), 4);
    ed.remove_measurement(img, v4).unwrap();
    assert_eq!(declared_version(&encode(ed.document())), 3);
    ed.remove_measurement(img, sheet).unwrap();
    assert_eq!(declared_version(&encode(ed.document())), 1);

    // Un contorno sube a v5, con o sin enlace; quitarlo vuelve a v1.
    let girth = ed
        .add_measurement(
            img,
            Shape::from_points(ToolKind::Girth, vec![p(0.0, 5.0), p(4.0, 5.0)]).unwrap(),
        )
        .unwrap();
    assert_eq!(declared_version(&encode(ed.document())), 5);
    let d = ed
        .add_measurement(
            img,
            Shape::from_points(ToolKind::Distance, vec![p(0.0, 0.0), p(0.0, 3.0)]).unwrap(),
        )
        .unwrap();
    ed.set_girth_depth(img, girth, Some(d)).unwrap();
    assert_eq!(declared_version(&encode(ed.document())), 5);
    ed.remove_measurement(img, girth).unwrap();
    assert_eq!(declared_version(&encode(ed.document())), 1);

    // Una comparativa no vacía sube a v6, también si su única entrada está
    // pendiente; vaciarla vuelve a la versión de las formas.
    ed.add_to_lineup(d).unwrap();
    assert_eq!(declared_version(&encode(ed.document())), 6);
    ed.remove_measurement(img, d).unwrap();
    assert_eq!(declared_version(&encode(ed.document())), 6);
    ed.remove_from_lineup(d).unwrap();
    assert_eq!(declared_version(&encode(ed.document())), 1);

    // Una guía sube a v7, con o sin suelo y con o sin comparativa; quitarla
    // vuelve a la versión anterior.
    use crate::domain::GuideOrientation::Horizontal;
    let g = ed.add_guide(img, Horizontal, 5.0).unwrap();
    assert_eq!(declared_version(&encode(ed.document())), 7);
    ed.set_ground(img, Some(g)).unwrap();
    assert_eq!(declared_version(&encode(ed.document())), 7);
    let d = ed
        .add_measurement(
            img,
            Shape::from_points(ToolKind::Distance, vec![p(0.0, 0.0), p(0.0, 3.0)]).unwrap(),
        )
        .unwrap();
    ed.add_to_lineup(d).unwrap();
    assert_eq!(declared_version(&encode(ed.document())), 7);
    ed.remove_guide(img, g).unwrap();
    assert_eq!(declared_version(&encode(ed.document())), 6);
    ed.remove_from_lineup(d).unwrap();
    assert_eq!(declared_version(&encode(ed.document())), 1);
}

#[test]
fn head_ruler_round_trips_in_v2() {
    let mut ed = Editor::new();
    let img = ed.add_image("a", vec![1, 2, 3], 100, 300).unwrap();
    let pts = vec![p(10.0, 5.5), p(12.25, 40.0), p(9.0, 290.0)];
    let id = ed
        .add_measurement(
            img,
            Shape::from_points(ToolKind::HeadRuler, pts.clone()).unwrap(),
        )
        .unwrap();
    let doc = ed.document().clone();
    let back = decode(&encode(&doc)).unwrap();
    assert_eq!(back, doc);
    let m = back.image(img).unwrap().measurement(id).unwrap();
    assert_eq!(m.shape().kind(), ToolKind::HeadRuler);
    assert_eq!(m.shape().points(), &pts[..]);
    assert_eq!(back.evaluate(img, id), doc.evaluate(img, id));

    // Registro hecho a mano: tipo 6, 48 bytes, tres puntos.
    let rec = measurement_record(6, 48, &points(&[0.0, 0.0, 0.0, 25.0, 0.0, 200.0]));
    let doc = decode(&one_image_v(2, &rec, 1, 2)).unwrap();
    let img = doc.image(ImageId::from_raw(1)).unwrap();
    assert_eq!(img.measurements()[0].shape().kind(), ToolKind::HeadRuler);
}

#[test]
fn v1_file_with_head_ruler_record_is_rejected() {
    let rec = measurement_record(6, 48, &points(&[0.0, 0.0, 0.0, 25.0, 0.0, 200.0]));
    assert!(matches!(
        decode(&one_image_v(1, &rec, 1, 2)),
        Err(LumError::UnsupportedFeature(_))
    ));
}

/// Archivo v1 auténtico, escrito por la versión publicada (commit d2c9491)
/// con `encode(&full_document())` de entonces: todas las herramientas de
/// v1, las cuatro clases de referencia, una unidad personalizada y
/// transferencia de escala. Detecta cualquier cambio accidental de la
/// disposición del cuerpo.
const V1_FIXTURE: &[u8] = include_bytes!("../../../tests/fixtures/v1-completo.lum");

#[test]
fn real_v1_file_opens_and_saves_back_identically() {
    assert_eq!(declared_version(V1_FIXTURE), 1);
    let doc = decode(V1_FIXTURE).unwrap();

    let [a, b] = doc.images() else {
        panic!("se esperaban dos imágenes");
    };
    assert_eq!((a.name(), a.width(), a.height()), ("Heroína", 1920, 1080));
    assert_eq!(a.references().len(), 3);
    assert_eq!(a.custom_units().len(), 1);
    assert_eq!(a.custom_units()[0].name(), "cabezas");
    assert_eq!(a.display_unit(), Unit::Custom(a.custom_units()[0].id()));
    let kinds: Vec<ToolKind> = a.measurements().iter().map(|m| m.shape().kind()).collect();
    assert_eq!(
        kinds,
        [
            ToolKind::Distance,
            ToolKind::Polyline,
            ToolKind::Angle,
            ToolKind::Height,
            ToolKind::Width,
            ToolKind::Rectangle,
            ToolKind::Ratio,
        ]
    );
    assert_eq!(a.measurements()[0].name(), "Pierna «izquierda»");
    assert_eq!((b.name(), b.width(), b.height()), ("Espada", 64, 32));
    assert_eq!(b.display_unit(), Unit::Length(LengthUnit::Inch));
    assert!(b.measurements().is_empty());
    assert!(matches!(
        b.references()[..],
        [ref r] if matches!(r.source(), ReferenceSource::Transferred { .. })
    ));
    assert_eq!(b.bytes().as_slice(), &(0..=255u8).collect::<Vec<_>>()[..]);

    // Es el mismo documento que se construye hoy sin la regla de cabezas, y
    // al volver a guardarlo sale idéntico byte a byte (sigue siendo v1).
    assert_eq!(doc, document(1));
    assert_eq!(encode(&doc), V1_FIXTURE);
}

#[test]
fn malformed_head_ruler_records_are_typed_errors() {
    let good = points(&[0.0, 0.0, 0.0, 25.0, 0.0, 200.0]);
    // Longitud declarada corta: el lector de 3 puntos se sale del registro.
    let short = measurement_record(6, 40, &good);
    assert!(matches!(
        decode(&one_image_v(2, &short, 1, 2)),
        Err(LumError::Corrupt(_))
    ));
    // Longitud declarada larga.
    let long = measurement_record(6, 56, &[good.clone(), vec![0; 8]].concat());
    assert!(matches!(
        decode(&one_image_v(2, &long, 1, 2)),
        Err(LumError::Corrupt(_))
    ));
    // Carga truncada al final del archivo.
    let cut = measurement_record(6, 48, &good[..24]);
    assert!(decode(&one_image_v(2, &cut, 1, 2)).is_err());
    // Punto no finito.
    let nan = measurement_record(6, 48, &points(&[0.0, 0.0, f64::NAN, 25.0, 0.0, 200.0]));
    assert!(matches!(
        decode(&one_image_v(2, &nan, 1, 2)),
        Err(LumError::Invalid(DomainError::InvalidPoint))
    ));
    // Regla degenerada (mentón bajo el suelo): se abre, como al arrastrar.
    let degenerate = measurement_record(6, 48, &points(&[0.0, 0.0, 0.0, 300.0, 0.0, 200.0]));
    assert!(decode(&one_image_v(2, &degenerate, 1, 2)).is_ok());
    // El registro de la ficha (7) aún no existe en v2.
    let unknown = measurement_record(7, 48, &good);
    assert!(matches!(
        decode(&one_image_v(2, &unknown, 1, 2)),
        Err(LumError::UnsupportedFeature(_))
    ));
}

/// Archivo v2 auténtico, escrito por la versión publicada (commit f89697e)
/// con `encode(&full_document())` de entonces: lo de v1 más una regla de
/// cabezas.
const V2_FIXTURE: &[u8] = include_bytes!("../../../tests/fixtures/v2-completo.lum");

#[test]
fn real_v2_file_opens_and_saves_back_identically() {
    assert_eq!(declared_version(V2_FIXTURE), 2);
    let doc = decode(V2_FIXTURE).unwrap();
    let [a, b] = doc.images() else {
        panic!("se esperaban dos imágenes");
    };
    assert_eq!((a.name(), a.width(), a.height()), ("Heroína", 1920, 1080));
    assert_eq!(a.references().len(), 3);
    assert_eq!(a.custom_units().len(), 1);
    let kinds: Vec<ToolKind> = a.measurements().iter().map(|m| m.shape().kind()).collect();
    assert_eq!(
        kinds,
        [
            ToolKind::Distance,
            ToolKind::Polyline,
            ToolKind::Angle,
            ToolKind::Height,
            ToolKind::Width,
            ToolKind::Rectangle,
            ToolKind::HeadRuler,
            ToolKind::Ratio,
        ]
    );
    let ruler = &a.measurements()[6];
    assert_eq!(ruler.name(), "Regla de cabezas 1");
    assert_eq!(
        ruler.shape().points(),
        &[p(3.0, 1.0), p(4.5, 30.25), p(2.0, 240.0)]
    );
    assert_eq!(
        (b.name(), b.display_unit()),
        ("Espada", Unit::Length(LengthUnit::Inch))
    );

    // Es el mismo documento que se construye hoy sin ficha, y al volver a
    // guardarlo sale idéntico byte a byte (sigue siendo v2).
    assert_eq!(doc, document(2));
    assert_eq!(encode(&doc), V2_FIXTURE);
}

#[test]
fn sheet_round_trips_in_v3() {
    let doc = document(3);
    let bytes = encode(&doc);
    assert_eq!(declared_version(&bytes), 3);
    let back = decode(&bytes).unwrap();
    assert_eq!(back, doc);
    let img = &back.images()[0];
    let m = img
        .measurements()
        .iter()
        .find(|m| m.shape().kind() == ToolKind::Sheet)
        .unwrap();
    assert_eq!(m.shape(), &sample_sheet());
    assert_eq!(
        back.evaluate(img.id(), m.id()),
        doc.evaluate(img.id(), m.id())
    );

    // Registro hecho a mano: solo coronilla y suelo.
    let mut payload = 0b11u16.to_le_bytes().to_vec();
    payload.extend(points(&[0.0, 0.0, 0.0, 200.0]));
    let rec = measurement_record(7, 34, &payload);
    let doc = decode(&one_image_v(3, &rec, 1, 2)).unwrap();
    let shape = doc.image(ImageId::from_raw(1)).unwrap().measurements()[0].shape();
    assert_eq!(shape.kind(), ToolKind::Sheet);
    assert_eq!(shape.points(), &[p(0.0, 0.0), p(0.0, 200.0)]);
}

#[test]
fn sheet_with_extras_round_trips_in_v4() {
    use crate::domain::Landmark;
    let doc = document(4);
    let bytes = encode(&doc);
    assert_eq!(declared_version(&bytes), 4);
    let back = decode(&bytes).unwrap();
    assert_eq!(back, doc);
    let img = &back.images()[0];
    let m = img
        .measurements()
        .iter()
        .find(|m| m.shape().kind() == ToolKind::Sheet)
        .unwrap();
    assert_eq!(m.shape(), &sample_sheet_with_extras());
    let Shape::Sheet(sheet) = m.shape() else {
        unreachable!()
    };
    assert_eq!(sheet.point(Landmark::Top), Some(p(49.75, -40.5)));
    assert_eq!(sheet.base(), p(51.875, 790.125));
    assert_eq!(
        back.evaluate(img.id(), m.id()),
        doc.evaluate(img.id(), m.id())
    );
    assert_eq!(encode(&back), bytes);

    // Registro hecho a mano: coronilla, suelo, punto más alto y planta
    // (bits 0, 1, 10, 11), puntos en orden de bit.
    let mask = 0b1100_0000_0011;
    let coords = [0.0, 0.0, 0.0, 210.0, 0.0, -15.0, 0.0, 200.0];
    let doc = decode(&one_image_v(4, &sheet_record(mask, &coords, 66), 1, 2)).unwrap();
    let Shape::Sheet(sheet) = doc.images()[0].measurements()[0].shape() else {
        panic!("se esperaba una ficha");
    };
    assert_eq!(sheet.mask(), mask);
    assert_eq!(sheet.point(Landmark::Top), Some(p(0.0, -15.0)));
    assert_eq!(sheet.point(Landmark::Sole), Some(p(0.0, 200.0)));
    assert_eq!(sheet.ground(), p(0.0, 210.0));
    // La ficha de v3 también se lee en un archivo v4.
    let rec = sheet_record(0b11, &[0.0, 0.0, 0.0, 200.0], 34);
    assert!(decode(&one_image_v(4, &rec, 1, 2)).is_ok());
}

/// Un lector v3 no entiende los puntos de v4: un archivo que se declara v3
/// (o anterior) y los usa está mal formado.
#[test]
fn v3_file_with_v4_landmarks_is_rejected() {
    let only_top = sheet_record(0b0100_0000_0011, &[0.0, 0.0, 0.0, 200.0, 0.0, -5.0], 50);
    let only_sole = sheet_record(0b1000_0000_0011, &[0.0, 0.0, 0.0, 200.0, 0.0, 190.0], 50);
    for rec in [&only_top, &only_sole] {
        assert!(matches!(
            decode(&one_image_v(3, rec, 1, 2)),
            Err(LumError::UnsupportedFeature(_))
        ));
        for version in [1, 2] {
            assert!(matches!(
                decode(&one_image_v(version, rec, 1, 2)),
                Err(LumError::UnsupportedFeature(_))
            ));
        }
        assert!(decode(&one_image_v(4, rec, 1, 2)).is_ok());
    }
}

/// Archivo v3 auténtico, escrito por la versión publicada (commit 680b80f)
/// con `encode(&full_document())` de entonces: lo de v2 más una ficha.
const V3_FIXTURE: &[u8] = include_bytes!("../../../tests/fixtures/v3-completo.lum");

#[test]
fn real_v3_file_opens_and_saves_back_identically() {
    use crate::domain::Landmark;
    assert_eq!(declared_version(V3_FIXTURE), 3);
    let doc = decode(V3_FIXTURE).unwrap();
    let [a, b] = doc.images() else {
        panic!("se esperaban dos imágenes");
    };
    assert_eq!((a.name(), a.width(), a.height()), ("Heroína", 1920, 1080));
    assert_eq!(a.references().len(), 3);
    assert_eq!(a.custom_units().len(), 1);
    let kinds: Vec<ToolKind> = a.measurements().iter().map(|m| m.shape().kind()).collect();
    assert_eq!(
        kinds,
        [
            ToolKind::Distance,
            ToolKind::Polyline,
            ToolKind::Angle,
            ToolKind::Height,
            ToolKind::Width,
            ToolKind::Rectangle,
            ToolKind::HeadRuler,
            ToolKind::Sheet,
            ToolKind::Ratio,
        ]
    );
    let sheet = &a.measurements()[7];
    assert_eq!(sheet.name(), "Ficha 1");
    let Shape::Sheet(s) = sheet.shape() else {
        unreachable!()
    };
    assert_eq!(
        s.landmarks().collect::<Vec<_>>(),
        [
            Landmark::Crown,
            Landmark::Ground,
            Landmark::Chin,
            Landmark::ShoulderB,
            Landmark::Wrist,
            Landmark::Crotch,
            Landmark::Knee,
        ]
    );
    assert_eq!(s.crown(), p(50.5, 3.25));
    assert_eq!(s.base(), p(52.0, 803.75));
    assert_eq!(
        (b.name(), b.display_unit()),
        ("Espada", Unit::Length(LengthUnit::Inch))
    );

    // Es el mismo documento que se construye hoy sin los puntos de v4, y al
    // volver a guardarlo sale idéntico byte a byte (sigue siendo v3).
    assert_eq!(doc, document(3));
    assert_eq!(encode(&doc), V3_FIXTURE);
}

/// Registro de ficha: máscara + carga, con longitud declarada `len`.
fn sheet_record(mask: u16, coords: &[f64], len: u32) -> Vec<u8> {
    let mut payload = mask.to_le_bytes().to_vec();
    payload.extend(points(coords));
    measurement_record(7, len, &payload)
}

#[test]
fn malformed_sheet_records_are_typed_errors() {
    use crate::domain::Landmark;
    let v3 = |rec: &[u8]| decode(&one_image_v(3, rec, 1, 2));
    // Coronilla, suelo y rodilla: válido.
    let mask = 0b10_0000_0011;
    let coords = [0.0, 0.0, 0.0, 200.0, 0.0, 150.0];
    let shape_of = |doc: Document| doc.images()[0].measurements()[0].shape().clone();
    let shape = shape_of(v3(&sheet_record(mask, &coords, 50)).unwrap());
    let Shape::Sheet(sheet) = &shape else {
        panic!("se esperaba una ficha");
    };
    assert_eq!(sheet.point(Landmark::Knee), Some(p(0.0, 150.0)));

    // Bit desconocido para v3 (el 10 es de v4) o para toda versión (del 12
    // en adelante).
    let unknown = sheet_record(mask | 1 << 10, &coords, 50);
    assert!(matches!(v3(&unknown), Err(LumError::UnsupportedFeature(_))));
    let v4 = |rec: &[u8]| decode(&one_image_v(4, rec, 1, 2));
    for bit in [12, 13, 15] {
        let unknown = sheet_record(0b11 | 1 << bit, &[0.0, 0.0, 0.0, 200.0, 0.0, 1.0], 50);
        assert!(matches!(v3(&unknown), Err(LumError::UnsupportedFeature(_))));
        assert!(matches!(v4(&unknown), Err(LumError::UnsupportedFeature(_))));
    }
    // En v4, con los puntos nuevos y longitud incoherente: dañado.
    let v4_mask = 0b1100_0000_0011;
    let v4_coords = [0.0, 0.0, 0.0, 210.0, 0.0, -15.0, 0.0, 200.0];
    assert!(matches!(
        v4(&sheet_record(v4_mask, &v4_coords, 50)),
        Err(LumError::Corrupt(_))
    ));
    assert!(v4(&sheet_record(v4_mask, &v4_coords[..6], 66)).is_err());
    // Planta en la coronilla: eje degenerado, se abre como al arrastrar.
    let degenerate = [0.0, 0.0, 0.0, 210.0, 0.0, -15.0, 0.0, 0.0];
    assert!(v4(&sheet_record(v4_mask, &degenerate, 66)).is_ok());
    // Falta un obligatorio.
    let no_ground = sheet_record(0b10_0000_0001, &[0.0, 0.0, 0.0, 150.0], 34);
    assert!(matches!(
        v3(&no_ground),
        Err(LumError::Invalid(DomainError::MissingLandmark(
            Landmark::Ground
        )))
    ));
    let none = sheet_record(0, &[], 2);
    assert!(matches!(
        v3(&none),
        Err(LumError::Invalid(DomainError::MissingLandmark(
            Landmark::Crown
        )))
    ));
    // Longitud incoherente con la máscara: más corta, más larga, o la carga
    // de otra máscara.
    assert!(matches!(
        v3(&sheet_record(mask, &coords, 34)),
        Err(LumError::Corrupt(_))
    ));
    assert!(matches!(
        v3(&sheet_record(
            mask,
            &[&coords[..], &[0.0, 0.0]].concat(),
            66
        )),
        Err(LumError::Corrupt(_))
    ));
    assert!(matches!(
        v3(&sheet_record(0b11, &coords, 50)),
        Err(LumError::Corrupt(_))
    ));
    // Registro más corto que la propia máscara.
    assert!(v3(&measurement_record(7, 1, &[3])).is_err());
    // Carga truncada al final del archivo.
    assert!(v3(&sheet_record(mask, &coords[..4], 50)).is_err());
    // Punto no finito.
    let nan = sheet_record(mask, &[0.0, 0.0, 0.0, f64::NAN, 0.0, 150.0], 50);
    assert!(matches!(
        v3(&nan),
        Err(LumError::Invalid(DomainError::InvalidPoint))
    ));
    // Ficha degenerada (coronilla = suelo): se abre, como al arrastrar.
    assert!(v3(&sheet_record(0b11, &[5.0, 5.0, 5.0, 5.0], 34)).is_ok());
    // Tipo de registro desconocido también en v3.
    let unknown = measurement_record(8, 34, &[0; 34]);
    assert!(matches!(v3(&unknown), Err(LumError::UnsupportedFeature(_))));
}

#[test]
fn v2_file_with_sheet_record_is_rejected() {
    let rec = sheet_record(0b11, &[0.0, 0.0, 0.0, 200.0], 34);
    for version in [1, 2] {
        assert!(matches!(
            decode(&one_image_v(version, &rec, 1, 2)),
            Err(LumError::UnsupportedFeature(_))
        ));
    }
}

#[test]
fn trailing_garbage_is_rejected() {
    let mut bytes = encode(&full_document());
    let crc_at = bytes.len() - 4;
    bytes.splice(crc_at..crc_at, [1, 2, 3]);
    assert!(matches!(decode(&fix_crc(bytes)), Err(LumError::Corrupt(_))));
}

#[test]
fn duplicated_ids_are_invalid() {
    let rec = [
        measurement_record(0, 32, &points(&[0.0, 0.0, 3.0, 4.0])),
        measurement_record(0, 32, &points(&[0.0, 0.0, 3.0, 4.0])),
    ]
    .concat();
    assert!(matches!(
        decode(&one_image(&rec, 2, 2)),
        Err(LumError::Invalid(DomainError::DuplicateId(2)))
    ));
}

/// Carpeta temporal propia del test, borrada al terminar.
struct TempDir(PathBuf);

impl TempDir {
    fn new(name: &str) -> Self {
        let dir = std::env::temp_dir().join(format!("medidas-core-{}-{name}", std::process::id()));
        let _ = fs::remove_dir_all(&dir);
        fs::create_dir_all(&dir).unwrap();
        Self(dir)
    }
}

impl Drop for TempDir {
    fn drop(&mut self) {
        let _ = fs::remove_dir_all(&self.0);
    }
}

#[test]
fn atomic_save_and_load_through_the_editor() {
    let dir = TempDir::new("guardar");
    let path = dir.0.join("personaje.lum");
    let doc = full_document();

    save(&path, &doc).unwrap();
    assert_eq!(load(&path).unwrap(), doc);

    // Sobrescribir un archivo existente (camino de Windows incluido).
    let mut ed = Editor::open(&LumStore, &path).unwrap();
    let img = ed.document().images()[0].id();
    ed.rename_image(img, "Renombrada").unwrap();
    assert!(ed.is_modified());
    ed.save(&LumStore).unwrap();
    assert!(!ed.is_modified());

    let reopened = Editor::open(&LumStore, &path).unwrap();
    assert_eq!(reopened.document().image(img).unwrap().name(), "Renombrada");

    // No quedan temporales.
    let names: Vec<_> = fs::read_dir(&dir.0)
        .unwrap()
        .map(|e| e.unwrap().file_name())
        .collect();
    assert_eq!(names, vec![std::ffi::OsString::from("personaje.lum")]);
}

#[test]
fn failed_save_keeps_previous_file() {
    let dir = TempDir::new("fallo");
    let path = dir.0.join("doc.lum");
    save(&path, &Document::new()).unwrap();
    // Guardar en una carpeta inexistente falla sin tocar nada.
    let bad = dir.0.join("no-existe").join("doc.lum");
    assert!(matches!(save(&bad, &full_document()), Err(LumError::Io(_))));
    assert_eq!(load(&path).unwrap(), Document::new());
    assert!(matches!(
        load(&dir.0.join("nada.lum")),
        Err(LumError::Io(_))
    ));
}

// ------------------------------------------------------------------------
// Tests añadidos por la verificación.

use crate::domain::{CustomUnit, ImageBytes, ImageParts, ReferenceImage, UnitId, MAX_COORDINATE};

fn image_with_units(n: usize) -> ReferenceImage {
    let units = (0..n)
        .map(|i| {
            CustomUnit::new(
                UnitId::from_raw(2 + i as u64),
                "u".into(),
                p(0.0, 0.0),
                p(0.0, 1.0),
            )
            .unwrap()
        })
        .collect();
    ReferenceImage::restore(ImageParts {
        id: ImageId::from_raw(1),
        name: "img".into(),
        bytes: ImageBytes::new(vec![1]),
        width: 1,
        height: 1,
        display_unit: Unit::Pixel,
        references: Vec::new(),
        custom_units: units,
        measurements: Vec::new(),
    })
    .unwrap()
}

/// Lo que el escritor acepta, el lector debe poder abrirlo: si no, el
/// usuario guarda sin error un archivo que luego no puede abrir.
#[test]
fn writer_and_reader_agree_on_count_limits() {
    let n = 10_001; // MAX_UNITS + 1; el dominio no impone ese tope
    let doc = Document::restore(n as u64 + 2, 1.0, vec![image_with_units(n)]).unwrap();
    match write(Vec::new(), &doc) {
        Err(LumError::TooLarge) => {}
        Err(e) => panic!("error inesperado al escribir: {e}"),
        Ok(bytes) => {
            let back = decode(&bytes);
            assert!(
                back.is_ok(),
                "se guardó sin error un documento que no se puede abrir: {:?}",
                back.err()
            );
        }
    }
}

/// Un documento abierto con el contador en su máximo admitido sigue
/// pudiendo editarse; tras asignar un id debe poder guardarse y reabrirse.
#[test]
fn id_counter_near_limit_still_round_trips() {
    let mut doc = Document::restore(u64::MAX / 2, 1.0, Vec::new()).unwrap();
    assert_eq!(doc.alloc_id(), Err(DomainError::IdSpaceExhausted));
    let bytes = encode(&doc);
    let back = decode(&bytes);
    assert!(
        back.is_ok(),
        "next_id {} guardado pero ilegible: {:?}",
        doc.next_id(),
        back.err()
    );
}

/// Valores extremos pero válidos (coordenadas en el borde, -0,0, tolerancias
/// pequeñísimas, error de marcado 0) sobreviven bit a bit.
#[test]
fn extreme_valid_values_round_trip_bit_exact() {
    let mut ed = Editor::new();
    ed.set_marking_error(0.0).unwrap();
    let img = ed.add_image("x", vec![0u8; 3], u32::MAX, 1).unwrap();
    let max = MAX_COORDINATE;
    ed.add_reference(
        img,
        ReferenceSource::Preset {
            key: "k".into(),
            name: "ñ 名前".into(),
        },
        vec![p(-max, -0.0), p(max, max)],
        RealLength::with_tolerance(1.0e12, 1.0e-300, LengthUnit::Foot).unwrap(),
    )
    .unwrap();
    ed.add_measurement(
        img,
        Shape::from_points(ToolKind::Distance, vec![p(-0.0, 0.1), p(1.0e-300, max)]).unwrap(),
    )
    .unwrap();
    let doc = ed.document().clone();
    let back = decode(&encode(&doc)).unwrap();
    assert_eq!(back, doc);
    let pts = back.images()[0].references()[0].points();
    assert!(pts[0].y.is_sign_negative(), "se perdió el signo de -0,0");
    assert_eq!(back.marking_error_px(), 0.0);
}

/// Estados colgantes alcanzables editando se guardan y se reabren: unidad
/// de visualización borrada, proporción cuya medida se borró y referencia
/// transferida cuya imagen de origen se borró.
#[test]
fn dangling_states_round_trip() {
    let mut ed = Editor::new();
    let a = ed.add_image("a", vec![1u8], 100, 100).unwrap();
    let b = ed.add_image("b", vec![2u8], 100, 100).unwrap();
    ed.add_reference(
        a,
        ReferenceSource::CharacterHeight,
        vec![p(0.0, 0.0), p(0.0, 50.0)],
        RealLength::new(170.0, LengthUnit::Centimeter).unwrap(),
    )
    .unwrap();
    let ma = ed
        .add_measurement(
            a,
            Shape::from_points(ToolKind::Distance, vec![p(0.0, 0.0), p(0.0, 20.0)]).unwrap(),
        )
        .unwrap();
    ed.transfer_scale(a, ma, b, vec![p(0.0, 0.0), p(10.0, 0.0)])
        .unwrap();
    let mb = ed
        .add_measurement(
            b,
            Shape::from_points(ToolKind::Distance, vec![p(0.0, 0.0), p(5.0, 0.0)]).unwrap(),
        )
        .unwrap();
    let mb2 = ed
        .add_measurement(
            b,
            Shape::from_points(ToolKind::Distance, vec![p(0.0, 0.0), p(7.0, 0.0)]).unwrap(),
        )
        .unwrap();
    let ratio = ed.add_measurement(b, Shape::ratio(mb, mb2)).unwrap();
    let heads = ed
        .add_custom_unit(b, "cabezas", p(0.0, 0.0), p(0.0, 3.0))
        .unwrap();
    ed.set_display_unit(b, Unit::Custom(heads)).unwrap();

    ed.remove_custom_unit(b, heads).unwrap();
    ed.remove_measurement(b, mb2).unwrap();
    ed.remove_image(a).unwrap();

    let doc = ed.document().clone();
    let back = decode(&encode(&doc)).unwrap();
    assert_eq!(back, doc);
    assert_eq!(back.image(b).unwrap().display_unit(), Unit::Custom(heads));
    assert_eq!(
        back.evaluate(b, ratio),
        Err(DomainError::MissingReference(mb2))
    );
    // La referencia transferida sigue calibrando aunque su origen no exista.
    assert!(back.calibration(b).is_some());
    let Ok(crate::domain::Reading::Length(q)) =
        back.evaluate_in(b, mb, Unit::Length(LengthUnit::Centimeter))
    else {
        panic!("se esperaba una longitud");
    };
    assert_eq!(q.unit, Unit::Length(LengthUnit::Centimeter));
    // La unidad de visualización colgante cae a píxeles.
    let Ok(crate::domain::Reading::Length(q)) = back.evaluate(b, mb) else {
        panic!("se esperaba una longitud");
    };
    assert_eq!(q.unit, Unit::Pixel);
}

/// Guardar sobre una ruta relativa sin carpeta (temporal en el directorio
/// actual) y sobre una ruta sin nombre de archivo.
#[test]
fn save_rejects_paths_without_file_name() {
    assert!(matches!(
        save(std::path::Path::new("/"), &Document::new()),
        Err(LumError::Io(_))
    ));
    assert!(matches!(
        save(std::path::Path::new(".."), &Document::new()),
        Err(LumError::Io(_))
    ));
}

/// Recuento de puntos de polilínea por encima del máximo del dominio: error
/// tipado, sin reservar 16 bytes × 4 G.
#[test]
fn oversized_polyline_count_is_rejected() {
    let mut payload = u32::MAX.to_le_bytes().to_vec();
    payload.extend_from_slice(&[0; 64]);
    let rec = measurement_record(1, payload.len() as u32, &payload);
    assert!(matches!(
        decode(&one_image(&rec, 1, 2)),
        Err(LumError::Corrupt(_))
    ));
    // Recuento admitido pero que no cabe en lo que queda.
    let mut payload = 1000u32.to_le_bytes().to_vec();
    payload.extend_from_slice(&[0; 64]);
    let rec = measurement_record(1, payload.len() as u32, &payload);
    assert!(matches!(
        decode(&one_image(&rec, 1, 2)),
        Err(LumError::Truncated)
    ));
}

/// Longitud de registro que apunta más allá del final: error, no pánico.
#[test]
fn record_length_past_end_is_truncated() {
    let rec = measurement_record(0, u32::MAX, &points(&[0.0, 0.0, 3.0, 4.0]));
    assert!(matches!(
        decode(&one_image(&rec, 1, 2)),
        Err(LumError::Truncated)
    ));
}

/// Mutaciones pseudoaleatorias de un archivo válido (con CRC corregido para
/// llegar al analizador): nunca un pánico.
#[test]
fn random_mutations_with_fixed_crc_never_panic() {
    let bytes = encode(&full_document());
    let mut state = 0x2545_F491_4F6C_DD1Du64;
    let mut next = || {
        state ^= state << 13;
        state ^= state >> 7;
        state ^= state << 17;
        state
    };
    for _ in 0..3000 {
        let mut damaged = bytes.clone();
        for _ in 0..(1 + next() % 4) {
            let i = 12 + (next() as usize) % (damaged.len() - 16);
            damaged[i] = next() as u8;
        }
        let damaged = fix_crc(damaged);
        let _ = decode(&damaged);
    }
}

#[test]
fn every_save_uses_a_distinct_temp_name() {
    let path = Path::new("carpeta").join("doc.lum");
    let a = temp_path(&path).unwrap();
    let b = temp_path(&path).unwrap();
    assert_ne!(a, b);
    assert_eq!(a.parent(), path.parent());
}

#[cfg(unix)]
#[test]
fn saving_through_a_symlink_writes_the_real_file() {
    let dir = TempDir::new("enlace");
    let real = dir.0.join("real.lum");
    let link = dir.0.join("enlace.lum");
    save(&real, &Document::new()).unwrap();
    std::os::unix::fs::symlink("real.lum", &link).unwrap();

    let doc = full_document();
    save(&link, &doc).unwrap();
    assert!(fs::symlink_metadata(&link)
        .unwrap()
        .file_type()
        .is_symlink());
    assert_eq!(load(&real).unwrap(), doc);
    let mut names: Vec<_> = fs::read_dir(&dir.0)
        .unwrap()
        .map(|e| e.unwrap().file_name())
        .collect();
    names.sort();
    assert_eq!(names, vec!["enlace.lum", "real.lum"]);
}

/// Archivo v4 auténtico, escrito con el código del commit ed83820 (antes de
/// los contornos) con `encode(&document(4))`, que entonces era
/// `full_document()`: lo de v3 con la ficha usando punto más alto y planta.
const V4_FIXTURE: &[u8] = include_bytes!("../../../tests/fixtures/v4-completo.lum");

#[test]
fn real_v4_file_opens_and_saves_back_identically() {
    use crate::domain::Landmark;
    assert_eq!(declared_version(V4_FIXTURE), 4);
    let doc = decode(V4_FIXTURE).unwrap();
    let [a, b] = doc.images() else {
        panic!("se esperaban dos imágenes");
    };
    assert_eq!((a.name(), a.width(), a.height()), ("Heroína", 1920, 1080));
    assert_eq!(a.references().len(), 3);
    assert_eq!(a.custom_units().len(), 1);
    let kinds: Vec<ToolKind> = a.measurements().iter().map(|m| m.shape().kind()).collect();
    assert_eq!(
        kinds,
        [
            ToolKind::Distance,
            ToolKind::Polyline,
            ToolKind::Angle,
            ToolKind::Height,
            ToolKind::Width,
            ToolKind::Rectangle,
            ToolKind::HeadRuler,
            ToolKind::Sheet,
            ToolKind::Ratio,
        ]
    );
    let Shape::Sheet(s) = a.measurements()[7].shape() else {
        unreachable!()
    };
    assert_eq!(s.point(Landmark::Top), Some(p(49.75, -40.5)));
    assert_eq!(s.base(), p(51.875, 790.125));
    assert_eq!(
        (b.name(), b.display_unit()),
        ("Espada", Unit::Length(LengthUnit::Inch))
    );
    // Es el documento que se construye hoy sin contornos, y al volver a
    // guardarlo sale idéntico byte a byte (sigue siendo v4).
    assert_eq!(doc, document(4));
    assert_eq!(encode(&doc), V4_FIXTURE);
}

/// Registro de contorno hecho a mano: dos puntos, zona, bandera e id, con
/// longitud declarada `len`.
fn girth_record(coords: &[f64], zone: u8, flag: u8, id: u64, len: u32) -> Vec<u8> {
    let mut payload = points(coords);
    payload.push(zone);
    payload.push(flag);
    payload.extend_from_slice(&id.to_le_bytes());
    measurement_record(8, len, &payload)
}

#[test]
fn girth_round_trips_in_v5() {
    use crate::domain::GirthZone;
    let doc = document(5);
    let bytes = encode(&doc);
    assert_eq!(declared_version(&bytes), 5);
    let back = decode(&bytes).unwrap();
    assert_eq!(back, doc);
    let img = &back.images()[0];
    let girths: Vec<_> = img
        .measurements()
        .iter()
        .filter_map(|m| match m.shape() {
            Shape::Girth(g) => Some(g.clone()),
            _ => None,
        })
        .collect();
    let [linked, assumed] = &girths[..] else {
        panic!("se esperaban dos contornos");
    };
    assert_eq!(linked.zone(), GirthZone::Hip);
    assert_eq!(linked.depth(), Some(img.measurements()[0].id()));
    assert_eq!(linked.points(), &[p(7.5, 300.25), p(96.0, 301.0)]);
    assert_eq!((assumed.zone(), assumed.depth()), (GirthZone::Bust, None));
    assert_eq!(encode(&back), bytes);

    // Hechos a mano: cada zona, con y sin enlace.
    for (code, zone) in [
        (0, GirthZone::Bust),
        (1, GirthZone::Waist),
        (2, GirthZone::Hip),
        (3, GirthZone::Limb),
    ] {
        for (flag, id, depth) in [(0, 0, None), (1, 42, Some(42))] {
            let rec = girth_record(&[0.0, 0.0, 30.0, 0.0], code, flag, id, 42);
            let doc = decode(&one_image_v(5, &rec, 1, 2)).unwrap();
            let Shape::Girth(g) = doc.images()[0].measurements()[0].shape() else {
                panic!("se esperaba un contorno");
            };
            assert_eq!(g.zone(), zone);
            assert_eq!(g.depth().map(|d| d.raw()), depth);
            assert_eq!(g.width_px(), 30.0);
        }
    }
}

#[test]
fn malformed_girth_records_are_typed_errors() {
    let v5 = |rec: &[u8]| decode(&one_image_v(5, rec, 1, 2));
    let coords = [0.0, 0.0, 30.0, 0.0];
    assert!(v5(&girth_record(&coords, 1, 0, 0, 42)).is_ok());
    // Zona desconocida.
    for zone in [4, 200, 255] {
        assert!(matches!(
            v5(&girth_record(&coords, zone, 0, 0, 42)),
            Err(LumError::UnsupportedFeature(_))
        ));
    }
    // Bandera desconocida o id sin bandera.
    for (flag, id) in [(2, 0), (255, 7), (0, 7)] {
        assert!(matches!(
            v5(&girth_record(&coords, 1, flag, id, 42)),
            Err(LumError::Corrupt(_))
        ));
    }
    // Longitud incoherente (más o menos de lo que ocupa la carga).
    for len in [0, 34, 41, 43, 50] {
        let r = v5(&girth_record(&coords, 1, 0, 0, len));
        assert!(
            matches!(r, Err(LumError::Corrupt(_) | LumError::Truncated)),
            "{len}: {r:?}"
        );
    }
    // Punto no válido.
    assert!(matches!(
        v5(&girth_record(&[f64::NAN, 0.0, 30.0, 0.0], 1, 0, 0, 42)),
        Err(LumError::Invalid(DomainError::InvalidPoint))
    ));
    // Puntos coincidentes: se abre (como al arrastrar) y la lectura lo dice.
    let doc = v5(&girth_record(&[5.0, 5.0, 5.0, 5.0], 1, 0, 0, 42)).unwrap();
    let img = &doc.images()[0];
    assert_eq!(
        doc.evaluate(img.id(), img.measurements()[0].id()),
        Err(DomainError::DegenerateGirth)
    );
    // Un archivo que se declara anterior a v5 no puede traer contornos.
    for version in 1..=4 {
        assert!(matches!(
            decode(&one_image_v(
                version,
                &girth_record(&coords, 1, 0, 0, 42),
                1,
                2
            )),
            Err(LumError::UnsupportedFeature(_))
        ));
    }
}

/// Un contorno enlazado con una medida que ya no existe se guarda y se
/// reabre (como una proporción): queda pendiente hasta que se deshaga.
#[test]
fn girth_with_dangling_depth_round_trips() {
    let mut ed = Editor::new();
    let img = ed.add_image("a", vec![1u8], 100, 100).unwrap();
    let d = ed
        .add_measurement(
            img,
            Shape::from_points(ToolKind::Distance, vec![p(0.0, 0.0), p(0.0, 20.0)]).unwrap(),
        )
        .unwrap();
    let g = ed
        .add_measurement(
            img,
            Shape::from_points(ToolKind::Girth, vec![p(0.0, 0.0), p(30.0, 0.0)]).unwrap(),
        )
        .unwrap();
    ed.set_girth_depth(img, g, Some(d)).unwrap();
    ed.remove_measurement(img, d).unwrap();
    let doc = ed.document().clone();
    let back = decode(&encode(&doc)).unwrap();
    assert_eq!(back, doc);
    assert_eq!(back.evaluate(img, g), Err(DomainError::MissingReference(d)));
    // Y a mano, con un id que nunca existió.
    let rec = girth_record(&[0.0, 0.0, 30.0, 0.0], 2, 1, 77, 42);
    let doc = decode(&one_image_v(5, &rec, 1, 2)).unwrap();
    let img = &doc.images()[0];
    assert_eq!(
        doc.evaluate(img.id(), img.measurements()[0].id()),
        Err(DomainError::MissingReference(
            crate::domain::MeasurementId::from_raw(77)
        ))
    );
}

/// (Verificador) El formato reserva el id 0 para «sin enlace»: un registro
/// con la bandera de enlace y el id 0 no lo puede haber escrito la app.
#[test]
fn girth_link_flag_with_id_zero_is_corrupt() {
    let rec = girth_record(&[0.0, 0.0, 30.0, 0.0], 1, 1, 0, 42);
    let r = decode(&one_image_v(5, &rec, 1, 2));
    assert!(matches!(r, Err(LumError::Corrupt(_))), "{r:?}");
}

/// Archivo v5 auténtico, escrito con el código del commit 5cc9127 (antes de
/// la comparativa) con `encode(&document(5))`, que entonces era
/// `full_document()`: lo de v4 más dos contornos.
const V5_FIXTURE: &[u8] = include_bytes!("../../../tests/fixtures/v5-completo.lum");

#[test]
fn real_v5_file_opens_and_saves_back_identically() {
    assert_eq!(declared_version(V5_FIXTURE), 5);
    let doc = decode(V5_FIXTURE).unwrap();
    let [a, _] = doc.images() else {
        panic!("se esperaban dos imágenes");
    };
    let girths = a
        .measurements()
        .iter()
        .filter(|m| m.shape().kind() == ToolKind::Girth)
        .count();
    assert_eq!(girths, 2);
    assert!(doc.lineup().is_empty());
    // Es el documento que se construye hoy sin comparativa, y al volver a
    // guardarlo sale idéntico byte a byte (sigue siendo v5).
    assert_eq!(doc, document(5));
    assert_eq!(encode(&doc), V5_FIXTURE);
}

#[test]
fn lineup_round_trips_in_v6() {
    use crate::domain::MeasurementId;
    let doc = document(6);
    let bytes = encode(&doc);
    assert_eq!(declared_version(&bytes), 6);
    let back = decode(&bytes).unwrap();
    assert_eq!(back, doc);
    assert_eq!(back.lineup().len(), 4);
    let a = &back.images()[0];
    let ms = a.measurements();
    assert_eq!(back.lineup()[0], ms[7].id()); // la ficha, referencia
    assert_eq!(back.lineup()[1], ms[3].id());
    assert_eq!(back.lineup()[3], ms[6].id());
    // La entrada pendiente sobrevive y su fila sigue dando error.
    let gone = back.lineup()[2];
    assert!(back.find_measurement(gone).is_none());
    assert_eq!(
        back.compare().rows[2].result,
        Err(DomainError::UnknownMeasurement(gone))
    );
    assert_eq!(back.compare(), doc.compare());
    assert_eq!(encode(&back), bytes);

    // A mano: un registro con un id que nunca existió (< next_id) se abre.
    let doc = decode(&v6_file(&[lineup_record(&[2, 99], 20)], 1)).unwrap();
    assert_eq!(
        doc.lineup(),
        &[MeasurementId::from_raw(2), MeasurementId::from_raw(99)]
    );
    // Sin registros de documento (o con la comparativa vacía): lista vacía.
    assert!(decode(&v6_file(&[], 0)).unwrap().lineup().is_empty());
    let empty = decode(&v6_file(&[lineup_record(&[], 4)], 1)).unwrap();
    assert!(empty.lineup().is_empty());
}

/// Registro de documento de la comparativa con los ids dados y longitud
/// declarada `len`.
fn lineup_record(ids: &[u64], len: u32) -> Vec<u8> {
    let mut v = vec![0u8];
    v.extend_from_slice(&len.to_le_bytes());
    v.extend_from_slice(&(ids.len() as u32).to_le_bytes());
    for id in ids {
        v.extend_from_slice(&id.to_le_bytes());
    }
    v
}

/// Archivo v6 de una imagen con una distancia (id 2) y `count` registros
/// de documento (`records`, concatenados). `next_id` = 100.
fn v6_file(records: &[Vec<u8>], count: u32) -> Vec<u8> {
    doc_records_file(6, records, count)
}

/// Como [`v6_file`], declarando la versión `version` (≥ 6).
fn doc_records_file(version: u16, records: &[Vec<u8>], count: u32) -> Vec<u8> {
    let rec = measurement_record(0, 32, &points(&[0.0, 0.0, 3.0, 4.0]));
    let mut v = one_image_v(version, &rec, 1, 2);
    v.truncate(v.len() - 4); // sin CRC
    v.extend_from_slice(&count.to_le_bytes());
    for r in records {
        v.extend_from_slice(r);
    }
    with_trailer(v)
}

#[test]
fn malformed_document_records_are_typed_errors() {
    let ok = |r: Result<Document, LumError>| r.unwrap();
    ok(decode(&v6_file(&[lineup_record(&[2], 12)], 1)));
    // Un archivo v6 debe traer el recuento de registros de documento.
    let rec = measurement_record(0, 32, &points(&[0.0, 0.0, 3.0, 4.0]));
    assert!(matches!(
        decode(&one_image_v(6, &rec, 1, 2)),
        Err(LumError::Truncated)
    ));
    // Recuentos desorbitados o que no caben.
    for count in [u32::MAX, 257] {
        assert!(matches!(
            decode(&v6_file(&[], count)),
            Err(LumError::Corrupt(_))
        ));
    }
    assert!(matches!(decode(&v6_file(&[], 3)), Err(LumError::Truncated)));
    let mut huge = vec![0u8];
    huge.extend_from_slice(&4u32.to_le_bytes());
    huge.extend_from_slice(&u32::MAX.to_le_bytes());
    let r = decode(&v6_file(&[huge], 1));
    assert!(matches!(r, Err(LumError::Corrupt(_))), "{r:?}");
    let mut wide = vec![0u8];
    wide.extend_from_slice(&4u32.to_le_bytes());
    wide.extend_from_slice(&1000u32.to_le_bytes());
    let r = decode(&v6_file(&[wide], 1));
    assert!(matches!(r, Err(LumError::Truncated)), "{r:?}");
    // Longitud declarada incoherente con el recuento.
    for len in [0, 4, 11, 13, 20] {
        let r = decode(&v6_file(&[lineup_record(&[2], len)], 1));
        assert!(
            matches!(r, Err(LumError::Corrupt(_) | LumError::Truncated)),
            "{len}: {r:?}"
        );
    }
    // Registro repetido o de tipo desconocido.
    let r = decode(&v6_file(
        &[lineup_record(&[2], 12), lineup_record(&[3], 12)],
        2,
    ));
    assert!(matches!(r, Err(LumError::Corrupt(_))), "{r:?}");
    let mut unknown = lineup_record(&[2], 12);
    unknown[0] = 9;
    assert!(matches!(
        decode(&v6_file(&[unknown], 1)),
        Err(LumError::UnsupportedFeature(_))
    ));
    // Ids que el documento no admite: repetido, 0 o ≥ next_id.
    assert!(matches!(
        decode(&v6_file(&[lineup_record(&[2, 2], 20)], 1)),
        Err(LumError::Invalid(DomainError::AlreadyInLineup(_)))
    ));
    for id in [0, 100, u64::MAX] {
        assert!(matches!(
            decode(&v6_file(&[lineup_record(&[id], 12)], 1)),
            Err(LumError::Invalid(DomainError::InvalidIdCounter))
        ));
    }
    // Datos sobrantes tras los registros.
    let mut extra = v6_file(&[lineup_record(&[2], 12)], 1);
    extra.splice(extra.len() - 4..extra.len() - 4, [0u8; 3]);
    assert!(matches!(decode(&fix_crc(extra)), Err(LumError::Corrupt(_))));
    // Hasta v5 no hay registros de documento: lo que siga a la última
    // imagen sobra.
    let mut v5 = v6_file(&[lineup_record(&[2], 12)], 1);
    v5[8..10].copy_from_slice(&5u16.to_le_bytes());
    assert!(matches!(decode(&fix_crc(v5)), Err(LumError::Corrupt(_))));
}

// Daños con el CRC corregido, para que lleguen al
// lector del cuerpo (el CRC tapa los de `every_bit_flip_is_detected`).
// Nunca pánico; si algo se acepta, debe volver a guardarse y abrirse igual.
#[test]
fn damaged_bodies_with_valid_crc_never_panic() {
    let bytes = encode(&full_document());
    assert_eq!(declared_version(&bytes), FORMAT_VERSION);
    let body = bytes.len() - 4;
    for i in 8..body {
        for v in [0x00u8, 0x01, 0x7F, 0x80, 0xFF, bytes[i] ^ 0x10] {
            if v == bytes[i] {
                continue;
            }
            let mut damaged = bytes.clone();
            damaged[i] = v;
            let damaged = fix_crc(damaged);
            if let Ok(doc) = decode(&damaged) {
                let again = encode(&doc);
                assert_eq!(decode(&again).unwrap(), doc, "byte {i} = {v:#x}");
            }
        }
    }
    // Truncados con CRC válido en toda la cola (registros de documento).
    for cut in (body - 64)..body {
        let mut t = bytes[..cut].to_vec();
        t.extend_from_slice(&[0; 4]);
        assert!(decode(&fix_crc(t)).is_err(), "corte {cut} aceptado");
    }
}

// Un v6 con la comparativa apuntando a ids de imagen, unidad o
// referencia (mismo contador) se abre, y sus filas dan error sin pánico.
#[test]
fn lineup_ids_of_other_kinds_read_as_pending() {
    let doc = full_document();
    let img = doc.images()[0].id();
    let mut ids = vec![crate::domain::MeasurementId::from_raw(img.raw())];
    if let Some(r) = doc.images()[0].references().first() {
        ids.push(crate::domain::MeasurementId::from_raw(r.id().raw()));
    }
    let doc = Document::restore(doc.next_id(), doc.marking_error_px(), doc.images().to_vec())
        .unwrap()
        .with_lineup(ids.clone())
        .unwrap();
    let back = decode(&encode(&doc)).unwrap();
    assert_eq!(back.lineup(), &ids[..]);
    for row in back.compare().rows {
        assert!(matches!(
            row.result,
            Err(DomainError::UnknownMeasurement(_))
        ));
    }
}

#[test]
fn lineup_count_above_the_maximum_is_corrupt() {
    // El recuento se rechaza antes de reservar o leer ids.
    let mut rec = vec![0u8];
    let n = crate::domain::MAX_LINEUP as u32 + 1;
    rec.extend_from_slice(&4u32.to_le_bytes());
    rec.extend_from_slice(&n.to_le_bytes());
    let r = decode(&v6_file(&[rec], 1));
    assert!(matches!(r, Err(LumError::Corrupt(_))), "{r:?}");
}

/// Archivo v6 auténtico, escrito con el código del commit 32911be (antes de
/// las guías) con `encode(&document(6))`, que entonces era
/// `full_document()`: lo de v5 más una comparativa con una entrada
/// pendiente.
const V6_FIXTURE: &[u8] = include_bytes!("../../../tests/fixtures/v6-completo.lum");

#[test]
fn real_v6_file_opens_and_saves_back_identically() {
    assert_eq!(declared_version(V6_FIXTURE), 6);
    let doc = decode(V6_FIXTURE).unwrap();
    assert_eq!(doc.lineup().len(), 4);
    assert!(doc
        .images()
        .iter()
        .all(|img| img.guides().is_empty() && img.ground().is_none()));
    // Es el documento que se construye hoy sin guías, y al volver a
    // guardarlo sale idéntico byte a byte (sigue siendo v6).
    assert_eq!(doc, document(6));
    assert_eq!(encode(&doc), V6_FIXTURE);
}

#[test]
fn guides_round_trip_in_v7() {
    use crate::domain::{GuideLevel, GuideOrientation};
    let doc = document(7);
    let bytes = encode(&doc);
    assert_eq!(declared_version(&bytes), 7);
    let back = decode(&bytes).unwrap();
    assert_eq!(back, doc);
    assert_eq!(encode(&back), bytes);

    let [a, b] = back.images() else {
        panic!("se esperaban dos imágenes");
    };
    let guides: Vec<_> = a
        .guides()
        .iter()
        .map(|g| (g.name(), g.orientation(), g.position()))
        .collect();
    assert_eq!(
        guides,
        [
            ("Ojos «altos»", GuideOrientation::Horizontal, 300.25),
            ("Guía 2", GuideOrientation::Horizontal, 1000.5),
            ("Guía 4", GuideOrientation::Vertical, 1920.0),
        ]
    );
    assert_eq!(a.ground(), Some(a.guides()[1].id()));
    assert_eq!(b.guides().len(), 1);
    assert_eq!(b.guides()[0].orientation(), GuideOrientation::Vertical);
    assert_eq!(b.guides()[0].position(), 10.125);
    assert_eq!(b.ground(), None);
    // Mismos niveles tras la ida y vuelta.
    for img in [a, b] {
        for g in img.guides() {
            assert_eq!(
                back.guide_level(img.id(), g.id()),
                doc.guide_level(img.id(), g.id())
            );
        }
    }
    assert_eq!(
        back.guide_level(a.id(), a.guides()[1].id()),
        Ok(GuideLevel::Ground)
    );

    // Un documento solo con guías (sin comparativa) también es v7 y vuelve
    // igual.
    let mut ed = Editor::new();
    let img = ed.add_image("a", vec![1], 10, 20).unwrap();
    let g = ed
        .add_guide(img, GuideOrientation::Horizontal, 20.0)
        .unwrap();
    ed.add_guide(img, GuideOrientation::Vertical, 0.0).unwrap();
    ed.set_ground(img, Some(g)).unwrap();
    let bytes = encode(ed.document());
    assert_eq!(declared_version(&bytes), 7);
    assert_eq!(&decode(&bytes).unwrap(), ed.document());
}

/// Guía a mano: id, orientación, posición y nombre.
fn guide_bytes(id: u64, orientation: u8, position: f64, name: &str) -> Vec<u8> {
    let mut v = id.to_le_bytes().to_vec();
    v.push(orientation);
    v.extend_from_slice(&position.to_le_bytes());
    v.extend_from_slice(&(name.len() as u32).to_le_bytes());
    v.extend_from_slice(name.as_bytes());
    v
}

/// Entrada de una imagen del registro de guías.
fn guide_image(image: u64, ground: u64, guides: &[Vec<u8>]) -> Vec<u8> {
    let mut v = image.to_le_bytes().to_vec();
    v.extend_from_slice(&ground.to_le_bytes());
    v.extend_from_slice(&(guides.len() as u32).to_le_bytes());
    for g in guides {
        v.extend_from_slice(g);
    }
    v
}

/// Registro de documento de las guías con las entradas dadas; longitud
/// declarada `len` o, sin ella, la correcta.
fn guides_record(entries: &[Vec<u8>], len: Option<u32>) -> Vec<u8> {
    let payload: usize = 4 + entries.iter().map(Vec::len).sum::<usize>();
    let mut v = vec![1u8];
    v.extend_from_slice(&len.unwrap_or(payload as u32).to_le_bytes());
    v.extend_from_slice(&(entries.len() as u32).to_le_bytes());
    for e in entries {
        v.extend_from_slice(e);
    }
    v
}

/// Archivo v7 de una imagen 10×10 (id 1) con una distancia (id 2) y el
/// registro de guías dado. `next_id` = 100.
fn v7_guides(entries: &[Vec<u8>]) -> Vec<u8> {
    doc_records_file(7, &[guides_record(entries, None)], 1)
}

#[test]
fn handcrafted_guides_record_is_valid() {
    use crate::domain::{GuideId, GuideOrientation};
    let doc = decode(&v7_guides(&[guide_image(
        1,
        5,
        &[
            guide_bytes(5, 0, 10.0, "suelo"),
            guide_bytes(6, 1, 0.0, "eje"),
        ],
    )]))
    .unwrap();
    let img = &doc.images()[0];
    assert_eq!(img.ground(), Some(GuideId::from_raw(5)));
    assert_eq!(img.guides().len(), 2);
    assert_eq!(img.guides()[1].orientation(), GuideOrientation::Vertical);
    assert_eq!(img.guides()[1].name(), "eje");
    // Con comparativa y guías, en cualquier orden.
    let lineup = lineup_record(&[2], 12);
    let guides = guides_record(&[guide_image(1, 0, &[guide_bytes(5, 0, 1.0, "g")])], None);
    for records in [
        [lineup.clone(), guides.clone()],
        [guides.clone(), lineup.clone()],
    ] {
        let doc = decode(&doc_records_file(7, &records, 2)).unwrap();
        assert_eq!(doc.lineup().len(), 1);
        assert_eq!(doc.images()[0].guides().len(), 1);
    }
}

#[test]
fn malformed_guides_records_are_typed_errors() {
    use crate::domain::GuideId;
    let g = |id, o, pos| guide_bytes(id, o, pos, "g");
    let invalid = |entries: &[Vec<u8>]| match decode(&v7_guides(entries)) {
        Err(LumError::Invalid(e)) => e,
        other => panic!("se esperaba Invalid: {other:?}"),
    };
    let corrupt = |bytes: Vec<u8>| {
        let r = decode(&bytes);
        assert!(matches!(r, Err(LumError::Corrupt(_))), "{r:?}");
    };
    // Imagen inexistente.
    assert_eq!(
        invalid(&[guide_image(7, 0, &[g(5, 0, 1.0)])]),
        DomainError::UnknownImage(ImageId::from_raw(7))
    );
    // Suelo que no es una guía de la imagen, o es vertical.
    assert_eq!(
        invalid(&[guide_image(1, 9, &[g(5, 0, 1.0)])]),
        DomainError::UnknownGuide(GuideId::from_raw(9))
    );
    assert_eq!(
        invalid(&[guide_image(1, 5, &[g(5, 1, 1.0)])]),
        DomainError::GroundNotHorizontal
    );
    // Posición no finita o fuera de la imagen (10×10).
    for pos in [f64::NAN, f64::INFINITY, -0.5, 10.5] {
        for o in [0, 1] {
            assert_eq!(
                invalid(&[guide_image(1, 0, &[g(5, o, pos)])]),
                DomainError::GuideOutsideImage,
                "{o} {pos}"
            );
        }
    }
    // Ids: 0, ≥ next_id, repetidos entre guías o con otro elemento.
    for id in [0, 100, u64::MAX] {
        assert_eq!(
            invalid(&[guide_image(1, 0, &[g(id, 0, 1.0)])]),
            DomainError::InvalidIdCounter
        );
    }
    assert_eq!(
        invalid(&[guide_image(1, 0, &[g(5, 0, 1.0), g(5, 1, 1.0)])]),
        DomainError::DuplicateId(5)
    );
    for other in [1, 2] {
        assert_eq!(
            invalid(&[guide_image(1, 0, &[g(other, 0, 1.0)])]),
            DomainError::DuplicateId(other)
        );
    }
    // Nombre vacío.
    assert_eq!(
        invalid(&[guide_image(1, 0, &[guide_bytes(5, 0, 1.0, " ")])]),
        DomainError::EmptyName
    );
    // Orientación desconocida, imagen repetida o sin guías.
    corrupt(v7_guides(&[guide_image(1, 0, &[g(5, 2, 1.0)])]));
    corrupt(v7_guides(&[
        guide_image(1, 0, &[g(5, 0, 1.0)]),
        guide_image(1, 0, &[g(6, 0, 1.0)]),
    ]));
    corrupt(v7_guides(&[guide_image(1, 0, &[])]));
    // Registro de guías repetido.
    let rec = guides_record(&[guide_image(1, 0, &[g(5, 0, 1.0)])], None);
    corrupt(doc_records_file(7, &[rec.clone(), rec.clone()], 2));
    // Longitud declarada incoherente.
    let len = rec.len() as u32 - 5;
    for bad in [0, 4, len - 1, len + 1, len + 100] {
        let mut r = rec.clone();
        r[1..5].copy_from_slice(&bad.to_le_bytes());
        let res = decode(&doc_records_file(7, &[r], 1));
        assert!(
            matches!(res, Err(LumError::Corrupt(_) | LumError::Truncated)),
            "{bad}: {res:?}"
        );
    }
    // Recuentos desorbitados o que no caben, antes de reservar nada.
    let mut many_images = vec![1u8];
    many_images.extend_from_slice(&4u32.to_le_bytes());
    many_images.extend_from_slice(&u32::MAX.to_le_bytes());
    corrupt(doc_records_file(7, &[many_images], 1));
    let mut wide = vec![1u8];
    wide.extend_from_slice(&4u32.to_le_bytes());
    wide.extend_from_slice(&1000u32.to_le_bytes());
    let r = decode(&doc_records_file(7, &[wide], 1));
    assert!(matches!(r, Err(LumError::Truncated)), "{r:?}");
    let mut too_many = guide_image(1, 0, &[]);
    let n = crate::domain::MAX_GUIDES as u32 + 1;
    too_many[16..20].copy_from_slice(&n.to_le_bytes());
    corrupt(v7_guides(&[too_many]));
    let mut overflow = guide_image(1, 0, &[]);
    overflow[16..20].copy_from_slice(&50u32.to_le_bytes());
    let r = decode(&v7_guides(&[overflow]));
    assert!(matches!(r, Err(LumError::Truncated)), "{r:?}");
    // Datos truncados dentro de una guía.
    let mut cut = guide_image(1, 0, &[g(5, 0, 1.0)]);
    cut.truncate(cut.len() - 1);
    let r = decode(&v7_guides(&[cut]));
    assert!(
        matches!(r, Err(LumError::Truncated | LumError::Corrupt(_))),
        "{r:?}"
    );
    // Datos sobrantes tras el registro.
    let mut extra = v7_guides(&[guide_image(1, 0, &[g(5, 0, 1.0)])]);
    extra.splice(extra.len() - 4..extra.len() - 4, [0u8; 3]);
    corrupt(fix_crc(extra));
}

#[test]
fn v6_file_with_guides_record_is_rejected() {
    let rec = guides_record(&[guide_image(1, 0, &[guide_bytes(5, 0, 1.0, "g")])], None);
    let r = decode(&doc_records_file(6, &[rec], 1));
    assert!(matches!(r, Err(LumError::UnsupportedFeature(_))), "{r:?}");
    // Hasta v5 no hay registros de documento.
    let mut v5 = v7_guides(&[guide_image(1, 0, &[guide_bytes(5, 0, 1.0, "g")])]);
    v5[8..10].copy_from_slice(&5u16.to_le_bytes());
    assert!(matches!(decode(&fix_crc(v5)), Err(LumError::Corrupt(_))));
}

#[test]
fn writer_rejects_nothing_the_reader_accepts_for_guides() {
    // Una imagen con el máximo de guías se guarda y se vuelve a abrir.
    use crate::domain::{Guide, GuideId, GuideOrientation, MAX_GUIDES};
    let doc = full_document();
    let mut images = doc.images().to_vec();
    let base = doc.next_id();
    let guides = (0..MAX_GUIDES as u64)
        .map(|i| {
            Guide::new(
                GuideId::from_raw(base + i),
                format!("g{i}"),
                GuideOrientation::Horizontal,
                (i % 1080) as f64,
            )
            .unwrap()
        })
        .collect();
    images[0] = images[0]
        .clone()
        .with_guides(guides, Some(GuideId::from_raw(base)))
        .unwrap();
    let doc = Document::restore(base + MAX_GUIDES as u64, doc.marking_error_px(), images)
        .unwrap()
        .with_lineup(doc.lineup().to_vec())
        .unwrap();
    let back = decode(&encode(&doc)).unwrap();
    assert_eq!(back, doc);
    assert_eq!(back.images()[0].guides().len(), MAX_GUIDES);
}

#[test]
fn real_v7_file_round_trips_without_upgrade() {
    let bytes = include_bytes!("../../../tests/fixtures/v7-completo.lum");
    let doc = decode(bytes).unwrap();
    assert_eq!(doc, document(7));
    assert_eq!(encode(&doc), bytes);
}

#[test]
fn v8_measurements_require_v8() {
    let payload = [vec![0], points(&[0.0, 0.0, 10.0, 20.0])].concat();
    let record = measurement_record(9, 33, &payload);
    assert!(matches!(
        decode(&one_image_v(7, &record, 1, 2)),
        Err(LumError::UnsupportedFeature(_))
    ));
}
