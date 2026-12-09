//! Contorno estimado a través del `Editor`: alta, zona, enlace de
//! profundidad, deshacer, borrado de la medida enlazada, proporciones,
//! usos prohibidos y resumen B-C-C.

use super::*;
use crate::domain::{Estimate, GirthZone, LengthUnit, Reading, ToolKind, GIRTH_MODEL_UNCERTAINTY};

fn p(x: f64, y: f64) -> Point {
    Point::new(x, y)
}

fn cm(v: f64) -> RealLength {
    RealLength::new(v, LengthUnit::Centimeter).unwrap()
}

/// Imagen calibrada a 0,5 cm/px sin margen (340 px = 170 cm, error de
/// marcado 0), en centímetros.
fn calibrated() -> (Editor, ImageId) {
    let mut ed = Editor::new();
    let img = ed.add_image("frente", vec![1, 2, 3], 1000, 1000).unwrap();
    ed.set_marking_error(0.0).unwrap();
    ed.add_reference(
        img,
        ReferenceSource::CharacterHeight,
        vec![p(900.0, 0.0), p(900.0, 340.0)],
        cm(170.0),
    )
    .unwrap();
    ed.set_display_unit(img, Unit::Length(LengthUnit::Centimeter))
        .unwrap();
    (ed, img)
}

fn girth(ed: &mut Editor, img: ImageId, w: f64) -> MeasurementId {
    let shape = Shape::from_points(ToolKind::Girth, vec![p(0.0, 400.0), p(w, 400.0)]).unwrap();
    ed.add_measurement(img, shape).unwrap()
}

fn distance(ed: &mut Editor, img: ImageId, len: f64) -> MeasurementId {
    let shape = Shape::from_points(ToolKind::Distance, vec![p(0.0, 0.0), p(0.0, len)]).unwrap();
    ed.add_measurement(img, shape).unwrap()
}

fn girth_shape(ed: &Editor, img: ImageId, id: MeasurementId) -> crate::domain::Girth {
    match ed
        .document()
        .image(img)
        .unwrap()
        .measurement(id)
        .unwrap()
        .shape()
    {
        Shape::Girth(g) => g.clone(),
        other => panic!("se esperaba un contorno: {other:?}"),
    }
}

fn reading(ed: &Editor, img: ImageId, id: MeasurementId) -> crate::domain::GirthReading<'_> {
    match ed.document().evaluate(img, id) {
        Ok(Reading::Girth(g)) => g,
        other => panic!("se esperaba un contorno: {other:?}"),
    }
}

#[test]
fn create_change_zone_and_undo() {
    let (mut ed, img) = calibrated();
    let id = girth(&mut ed, img, 120.0);
    let m = ed.document().image(img).unwrap().measurement(id).unwrap();
    assert_eq!(m.name(), "Contorno 1");
    assert_eq!(girth_shape(&ed, img, id).zone(), GirthZone::Waist);
    let undo_len = ed.history().undo_len();

    ed.set_girth_zone(img, id, GirthZone::Hip).unwrap();
    assert_eq!(ed.history().undo_len(), undo_len + 1);
    assert_eq!(girth_shape(&ed, img, id).zone(), GirthZone::Hip);
    assert_eq!(reading(&ed, img, id).zone, GirthZone::Hip);
    // La misma zona no crea un paso de deshacer.
    ed.set_girth_zone(img, id, GirthZone::Hip).unwrap();
    assert_eq!(ed.history().undo_len(), undo_len + 1);

    assert!(ed.undo().unwrap());
    assert_eq!(girth_shape(&ed, img, id).zone(), GirthZone::Waist);
    assert!(ed.redo().unwrap());
    assert_eq!(girth_shape(&ed, img, id).zone(), GirthZone::Hip);

    // Solo para contornos.
    let d = distance(&mut ed, img, 50.0);
    assert_eq!(
        ed.set_girth_zone(img, d, GirthZone::Bust),
        Err(DomainError::NotAGirth)
    );
    assert_eq!(
        ed.set_girth_depth(img, d, None),
        Err(DomainError::NotAGirth)
    );
    assert_eq!(
        ed.set_girth_zone(img, MeasurementId::from_raw(9999), GirthZone::Bust),
        Err(DomainError::UnknownMeasurement(MeasurementId::from_raw(
            9999
        )))
    );
}

#[test]
fn link_and_unlink_depth_with_undo() {
    let (mut ed, img) = calibrated();
    let id = girth(&mut ed, img, 120.0);
    let depth = distance(&mut ed, img, 80.0);
    assert!(reading(&ed, img, id).depth_assumed);
    let assumed_margin = reading(&ed, img, id).perimeter.margin;

    ed.set_girth_depth(img, id, Some(depth)).unwrap();
    assert_eq!(girth_shape(&ed, img, id).depth(), Some(depth));
    let linked = reading(&ed, img, id);
    assert!(!linked.depth_assumed);
    assert!((linked.depth.value - 40.0).abs() < 1e-9); // 80 px = 40 cm
    assert!((linked.width.value - 60.0).abs() < 1e-9);
    // Sin márgenes de marcado ni de escala, solo el del modelo.
    let model = GIRTH_MODEL_UNCERTAINTY * linked.perimeter.value;
    assert!((linked.perimeter.margin - model).abs() < 1e-9);
    assert!(assumed_margin > linked.perimeter.margin);

    let len = ed.history().undo_len();
    ed.set_girth_depth(img, id, Some(depth)).unwrap();
    assert_eq!(ed.history().undo_len(), len, "sin cambio, sin paso");
    ed.set_girth_depth(img, id, None).unwrap();
    assert!(reading(&ed, img, id).depth_assumed);
    assert!(ed.undo().unwrap());
    assert_eq!(girth_shape(&ed, img, id).depth(), Some(depth));
    assert!(ed.undo().unwrap());
    assert_eq!(girth_shape(&ed, img, id).depth(), None);
    assert!(ed.redo().unwrap());
    assert_eq!(girth_shape(&ed, img, id).depth(), Some(depth));
    assert!(ed.redo().unwrap());
    assert_eq!(girth_shape(&ed, img, id).depth(), None);
}

#[test]
fn invalid_depth_links_are_rejected() {
    let (mut ed, img) = calibrated();
    let id = girth(&mut ed, img, 120.0);
    let other = girth(&mut ed, img, 100.0);
    let d1 = distance(&mut ed, img, 50.0);
    let d2 = distance(&mut ed, img, 60.0);
    let ratio = ed.add_measurement(img, Shape::ratio(d1, d2)).unwrap();
    let angle = ed
        .add_measurement(
            img,
            Shape::from_points(
                ToolKind::Angle,
                vec![p(10.0, 0.0), p(0.0, 0.0), p(0.0, 10.0)],
            )
            .unwrap(),
        )
        .unwrap();
    let rect = ed
        .add_measurement(
            img,
            Shape::from_points(ToolKind::Rectangle, vec![p(0.0, 0.0), p(5.0, 5.0)]).unwrap(),
        )
        .unwrap();
    let before = ed.document().clone();
    let len = ed.history().undo_len();
    for bad in [id, other, ratio, angle, rect] {
        assert_eq!(
            ed.set_girth_depth(img, id, Some(bad)),
            Err(DomainError::InvalidGirthDepth),
            "{bad:?}"
        );
    }
    let missing = MeasurementId::from_raw(9999);
    assert_eq!(
        ed.set_girth_depth(img, id, Some(missing)),
        Err(DomainError::UnknownMeasurement(missing))
    );
    // Lo mismo al crear o al sustituir la forma entera.
    let pts = (p(0.0, 0.0), p(10.0, 0.0));
    let with = |depth| Shape::girth(pts.0, pts.1, GirthZone::Bust, Some(depth)).unwrap();
    assert_eq!(
        ed.add_measurement(img, with(ratio)),
        Err(DomainError::InvalidGirthDepth)
    );
    assert_eq!(
        ed.add_measurement(img, with(missing)),
        Err(DomainError::UnknownMeasurement(missing))
    );
    assert_eq!(
        ed.set_shape(img, id, with(id)),
        Err(DomainError::InvalidGirthDepth)
    );
    assert_eq!(
        ed.set_shape(img, id, with(other)),
        Err(DomainError::InvalidGirthDepth)
    );
    assert_eq!(ed.document(), &before);
    assert_eq!(ed.history().undo_len(), len);
    // Una regla de cabezas o una ficha sí valen (su estatura).
    let ruler = ed
        .add_measurement(
            img,
            Shape::from_points(
                ToolKind::HeadRuler,
                vec![p(0.0, 0.0), p(0.0, 10.0), p(0.0, 80.0)],
            )
            .unwrap(),
        )
        .unwrap();
    ed.set_girth_depth(img, id, Some(ruler)).unwrap();
    ed.set_shape(img, other, with(d1)).unwrap();
}

#[test]
fn removing_the_linked_measurement_leaves_the_girth_pending() {
    let (mut ed, img) = calibrated();
    let depth = distance(&mut ed, img, 80.0);
    let id = girth(&mut ed, img, 120.0);
    ed.set_girth_depth(img, id, Some(depth)).unwrap();
    let ok = reading(&ed, img, id).to_string();

    ed.remove_measurement(img, depth).unwrap();
    assert!(ed.document().image(img).unwrap().measurement(id).is_some());
    assert_eq!(
        ed.document().evaluate(img, id),
        Err(DomainError::MissingReference(depth))
    );
    assert!(ed.undo().unwrap());
    assert_eq!(reading(&ed, img, id).to_string(), ok);

    // Si la medida enlazada deja de ser una longitud, el contorno lo dice.
    let rect = Shape::from_points(ToolKind::Rectangle, vec![p(0.0, 0.0), p(5.0, 5.0)]).unwrap();
    ed.set_shape(img, depth, rect).unwrap();
    assert_eq!(
        ed.document().evaluate(img, id),
        Err(DomainError::InvalidGirthDepth)
    );
}

#[test]
fn display_says_it_is_an_estimate() {
    let (mut ed, img) = calibrated();
    // 100 px = 50 cm de ancho, con profundidad supuesta.
    let id = girth(&mut ed, img, 100.0);
    let text = reading(&ed, img, id).to_string();
    assert!(text.starts_with("Cintura ≈ "), "{text}");
    assert!(text.ends_with(" (profundidad supuesta)"), "{text}");
    assert!(text.contains(" cm ± "), "{text}");
    let depth = distance(&mut ed, img, 76.0);
    ed.set_girth_depth(img, id, Some(depth)).unwrap();
    ed.set_girth_zone(img, id, GirthZone::Bust).unwrap();
    let text = ed.document().evaluate(img, id).unwrap().to_string();
    assert!(text.starts_with("Busto ≈ "), "{text}");
    assert!(!text.contains("supuesta"), "{text}");
}

#[test]
fn waist_to_hip_ratio() {
    let (mut ed, img) = calibrated();
    let waist = girth(&mut ed, img, 100.0);
    let hip = girth(&mut ed, img, 140.0);
    ed.set_girth_zone(img, hip, GirthZone::Hip).unwrap();
    let r = ed.add_measurement(img, Shape::ratio(waist, hip)).unwrap();
    let Reading::Ratio(v) = ed.document().evaluate(img, r).unwrap() else {
        panic!("se esperaba una proporción");
    };
    let pw = reading(&ed, img, waist).perimeter;
    let ph = reading(&ed, img, hip).perimeter;
    assert!((v.value - pw.value / ph.value).abs() < 1e-12);
    // Los márgenes relativos se suman en cuadratura.
    let rel = (pw.margin / pw.value).hypot(ph.margin / ph.value);
    assert!((v.margin - v.value * rel).abs() < 1e-12);
    // Contorno frente a una longitud: también vale (misma dimensión).
    let d = distance(&mut ed, img, 50.0);
    assert!(ed.add_measurement(img, Shape::ratio(waist, d)).is_ok());
    // Contorno de otra imagen calibrada.
    let other = ed.add_image("otra", vec![4], 100, 100).unwrap();
    ed.add_reference(
        other,
        ReferenceSource::CharacterHeight,
        vec![p(0.0, 0.0), p(0.0, 170.0)],
        cm(170.0),
    )
    .unwrap();
    let r2 = ed.add_measurement(other, Shape::ratio(waist, hip)).unwrap();
    let Reading::Ratio(v2) = ed.document().evaluate(other, r2).unwrap() else {
        panic!("se esperaba una proporción");
    };
    assert!((v2.value - v.value).abs() < 1e-12);
}

#[test]
fn a_girth_is_not_a_straight_length() {
    let (mut ed, img) = calibrated();
    let id = girth(&mut ed, img, 100.0);
    let other = ed.add_image("otra", vec![4], 100, 100).unwrap();
    assert_eq!(
        ed.add_reference_from_measurement(img, id, ReferenceSource::CharacterHeight, cm(80.0)),
        Err(DomainError::NotALength)
    );
    assert_eq!(
        ed.transfer_scale(img, id, other, vec![p(0.0, 0.0), p(1.0, 1.0)]),
        Err(DomainError::NotALength)
    );
    let doc = ed.document();
    assert_eq!(
        doc.length_in(img, id, Unit::Pixel),
        Err(DomainError::NotALength)
    );
    assert_eq!(
        doc.measured_real_length(img, id),
        Err(DomainError::NotALength)
    );
    assert_eq!(
        doc.estimate_stature(img, id, crate::domain::Canon::Realistic),
        Err(DomainError::NotALength)
    );
    let d = distance(&mut ed, img, 50.0);
    assert_eq!(
        ed.document().height_in_heads(d, id),
        Err(DomainError::NotALength)
    );
    assert_eq!(
        ed.document().height_in_heads(id, d),
        Err(DomainError::NotALength)
    );
}

#[test]
fn bwh_summary() {
    let (mut ed, img) = calibrated();
    let bwh = ed.document().bwh(img).unwrap();
    assert!(bwh.is_empty() && !bwh.is_complete());
    let bad = ImageId::from_raw(9999);
    assert_eq!(ed.document().bwh(bad), Err(DomainError::UnknownImage(bad)));

    let waist = girth(&mut ed, img, 100.0);
    let bwh = ed.document().bwh(img).unwrap();
    assert_eq!((bwh.bust, bwh.hip), (None, None));
    assert_eq!(bwh.waist, Some(reading(&ed, img, waist).perimeter));
    assert!(!bwh.is_empty());
    assert!(bwh.to_string().starts_with("?-"), "{bwh}");
    assert!(bwh.to_string().ends_with("-? cm"), "{bwh}");

    let bust = girth(&mut ed, img, 130.0);
    ed.set_girth_zone(img, bust, GirthZone::Bust).unwrap();
    let hip = girth(&mut ed, img, 140.0);
    ed.set_girth_zone(img, hip, GirthZone::Hip).unwrap();
    // Un segundo contorno de cintura no cuenta: vale el primero.
    let _second_waist = girth(&mut ed, img, 50.0);
    // Una extremidad tampoco.
    let limb = girth(&mut ed, img, 30.0);
    ed.set_girth_zone(img, limb, GirthZone::Limb).unwrap();
    let bwh = ed.document().bwh(img).unwrap();
    assert!(bwh.is_complete());
    assert_eq!(bwh.bust, Some(reading(&ed, img, bust).perimeter));
    assert_eq!(bwh.waist, Some(reading(&ed, img, waist).perimeter));
    assert_eq!(bwh.hip, Some(reading(&ed, img, hip).perimeter));
    let fmt = |q: crate::domain::Quantity| {
        crate::domain::format_number(q.value, crate::domain::decimals_for(q.value, q.margin))
    };
    assert_eq!(
        bwh.to_string(),
        format!(
            "{}-{}-{} cm",
            fmt(bwh.bust.unwrap()),
            fmt(bwh.waist.unwrap()),
            fmt(bwh.hip.unwrap())
        )
    );

    // Un contorno que no se puede evaluar deja su hueco.
    let depth = distance(&mut ed, img, 70.0);
    ed.set_girth_depth(img, waist, Some(depth)).unwrap();
    ed.remove_measurement(img, depth).unwrap();
    let bwh = ed.document().bwh(img).unwrap();
    assert_eq!(bwh.waist, None);
    assert!(bwh.bust.is_some() && bwh.hip.is_some());
    assert!(ed.undo().unwrap());
    assert!(ed.document().bwh(img).unwrap().is_complete());
}

#[test]
fn girth_reading_estimates_are_consistent() {
    let (mut ed, img) = calibrated();
    let id = girth(&mut ed, img, 100.0);
    let r = reading(&ed, img, id);
    // 100 px = 50 cm; profundidad supuesta 0,76 × 50 cm.
    assert!((r.width.value - 50.0).abs() < 1e-9);
    assert!((r.depth.value - 38.0).abs() < 1e-9);
    assert_eq!(r.perimeter.unit, Unit::Length(LengthUnit::Centimeter));
    // Sin calibrar, en píxeles.
    ed.clear_calibration(img).unwrap();
    let r = reading(&ed, img, id);
    assert_eq!(r.perimeter.unit, Unit::Pixel);
    assert_eq!(r.width.estimate(), Estimate::exact(100.0));
}
