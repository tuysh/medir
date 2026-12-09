//! Comparativa entre personajes a través del `Editor`: alta, baja y orden
//! con deshacer, tipos admitidos, lectura (misma imagen e imágenes
//! distintas, con márgenes calculados a mano), unidad común, imagen sin
//! calibrar, medida borrada y referencia rota.

use super::*;
use crate::domain::{Comparison, Contender, Estimate, LengthUnit, Quantity, ToolKind};

fn p(x: f64, y: f64) -> Point {
    Point::new(x, y)
}

fn cm(v: f64) -> RealLength {
    RealLength::new(v, LengthUnit::Centimeter).unwrap()
}

/// Imagen calibrada con una referencia exacta de `ref_px` px = `ref_cm` cm
/// (camino de 2 puntos) y unidad de visualización `unit`.
fn image(ed: &mut Editor, name: &str, ref_px: f64, ref_cm: f64, unit: Unit) -> ImageId {
    let img = ed.add_image(name, vec![1, 2, 3], 1000, 1000).unwrap();
    ed.add_reference(
        img,
        ReferenceSource::CharacterHeight,
        vec![p(900.0, 0.0), p(900.0, ref_px)],
        cm(ref_cm),
    )
    .unwrap();
    ed.set_display_unit(img, unit).unwrap();
    img
}

fn editor(marking: f64) -> Editor {
    let mut ed = Editor::new();
    ed.set_marking_error(marking).unwrap();
    ed
}

const CM: Unit = Unit::Length(LengthUnit::Centimeter);

fn distance(ed: &mut Editor, img: ImageId, len: f64) -> MeasurementId {
    let shape = Shape::from_points(ToolKind::Distance, vec![p(0.0, 0.0), p(0.0, len)]).unwrap();
    ed.add_measurement(img, shape).unwrap()
}

fn lineup(ed: &Editor) -> Vec<MeasurementId> {
    ed.document().lineup().to_vec()
}

fn row(c: &Comparison, i: usize) -> &Contender {
    match &c.rows[i].result {
        Ok(r) => r,
        Err(e) => panic!("fila {i} con error: {e}"),
    }
}

/// Tolerancia 1e-5: con error de marcado 0 la escala conserva un margen
/// relativo ínfimo (no nulo).
fn close(a: f64, b: f64) {
    assert!((a - b).abs() < 1e-5, "{a} frente a {b}");
}

fn close_q(q: &Quantity<'_>, value: f64, margin: f64) {
    close(q.value, value);
    close(q.margin, margin);
}

fn close_e(e: Estimate, value: f64, margin: f64) {
    close(e.value, value);
    close(e.margin, margin);
}

#[test]
fn add_remove_and_move_with_undo_and_redo() {
    let mut ed = editor(0.0);
    let img = image(&mut ed, "a", 340.0, 170.0, CM);
    let [a, b, c] = [100.0, 200.0, 300.0].map(|l| distance(&mut ed, img, l));
    let before = ed.history().undo_len();

    for id in [a, b, c] {
        ed.add_to_lineup(id).unwrap();
    }
    assert_eq!(lineup(&ed), [a, b, c]);
    assert_eq!(ed.history().undo_len(), before + 3);

    // Mover: índice final en la lista; más allá del final, la última.
    ed.move_in_lineup(c, 0).unwrap();
    assert_eq!(lineup(&ed), [c, a, b]);
    ed.move_in_lineup(c, 99).unwrap();
    assert_eq!(lineup(&ed), [a, b, c]);
    ed.move_in_lineup(a, 1).unwrap();
    assert_eq!(lineup(&ed), [b, a, c]);
    // Sin cambio de sitio no hay paso de deshacer.
    let n = ed.history().undo_len();
    ed.move_in_lineup(a, 1).unwrap();
    ed.move_in_lineup(c, 7).unwrap();
    assert_eq!(ed.history().undo_len(), n);

    ed.undo().unwrap();
    assert_eq!(lineup(&ed), [a, b, c]);
    ed.undo().unwrap();
    assert_eq!(lineup(&ed), [c, a, b]);
    ed.redo().unwrap();
    ed.redo().unwrap();
    assert_eq!(lineup(&ed), [b, a, c]);

    // Quitar devuelve la entrada a su sitio al deshacer.
    ed.remove_from_lineup(a).unwrap();
    assert_eq!(lineup(&ed), [b, c]);
    ed.undo().unwrap();
    assert_eq!(lineup(&ed), [b, a, c]);
    ed.redo().unwrap();
    assert_eq!(lineup(&ed), [b, c]);

    // Deshacer todo vacía la lista; rehacer la recompone.
    while ed.can_undo() {
        ed.undo().unwrap();
    }
    assert!(ed.document().lineup().is_empty());
    while ed.can_redo() {
        ed.redo().unwrap();
    }
    assert_eq!(lineup(&ed), [b, c]);
}

#[test]
fn only_existing_lengths_without_repeats() {
    let mut ed = editor(1.0);
    let img = image(&mut ed, "a", 340.0, 170.0, CM);
    let d = distance(&mut ed, img, 100.0);
    let pts = |v: &[(f64, f64)]| v.iter().map(|&(x, y)| p(x, y)).collect::<Vec<_>>();
    let shape = |k, v: &[(f64, f64)]| Shape::from_points(k, pts(v)).unwrap();
    let admitted = [
        shape(ToolKind::Polyline, &[(0.0, 0.0), (1.0, 5.0), (0.0, 9.0)]),
        shape(ToolKind::Height, &[(0.0, 0.0), (3.0, 9.0)]),
        shape(ToolKind::Width, &[(0.0, 0.0), (3.0, 9.0)]),
        shape(ToolKind::HeadRuler, &[(0.0, 0.0), (0.0, 10.0), (0.0, 80.0)]),
        Shape::sheet(&[
            (crate::domain::Landmark::Crown, p(0.0, 0.0)),
            (crate::domain::Landmark::Ground, p(0.0, 80.0)),
        ])
        .unwrap(),
    ];
    ed.add_to_lineup(d).unwrap();
    for s in admitted {
        let id = ed.add_measurement(img, s).unwrap();
        ed.add_to_lineup(id).unwrap();
    }
    let refused = [
        shape(ToolKind::Angle, &[(1.0, 0.0), (0.0, 0.0), (0.0, 1.0)]),
        shape(ToolKind::Rectangle, &[(0.0, 0.0), (3.0, 9.0)]),
        shape(ToolKind::Girth, &[(0.0, 0.0), (30.0, 0.0)]),
        Shape::ratio(d, d),
    ];
    for s in refused {
        let id = ed.add_measurement(img, s).unwrap();
        assert_eq!(ed.add_to_lineup(id), Err(DomainError::NotALength));
    }
    assert_eq!(ed.document().lineup().len(), 6);
    let n = ed.history().undo_len();
    assert_eq!(ed.add_to_lineup(d), Err(DomainError::AlreadyInLineup(d)));
    let ghost = MeasurementId::from_raw(9999);
    assert_eq!(
        ed.add_to_lineup(ghost),
        Err(DomainError::UnknownMeasurement(ghost))
    );
    assert_eq!(
        ed.remove_from_lineup(ghost),
        Err(DomainError::NotInLineup(ghost))
    );
    assert_eq!(
        ed.move_in_lineup(ghost, 0),
        Err(DomainError::NotInLineup(ghost))
    );
    // Los rechazos no tocan la lista ni el historial.
    assert_eq!(ed.history().undo_len(), n);
    assert_eq!(ed.document().lineup().len(), 6);
}

/// Dos medidas de la misma imagen: la escala es común. Error de marcado
/// 1 px ⇒ σ = √2 por medida; escala 0,5 cm/px con ρ = √2/340.
#[test]
fn same_image_shares_the_scale() {
    let mut ed = editor(1.0);
    let img = image(&mut ed, "a", 340.0, 170.0, CM);
    let tall = distance(&mut ed, img, 300.0);
    let short = distance(&mut ed, img, 200.0);
    ed.add_to_lineup(tall).unwrap();
    ed.add_to_lineup(short).unwrap();
    let c = ed.document().compare();
    assert_eq!(c.unit, LengthUnit::Centimeter);
    let s2 = 2f64.sqrt();
    let rho = s2 / 340.0;

    let r0 = row(&c, 0);
    assert_eq!(r0.image, img);
    close_q(&r0.height, 150.0, (s2 * 0.5).hypot(150.0 * rho));
    assert_eq!(r0.height.unit, CM);
    assert_eq!(r0.height.symbol, "cm");
    assert!(r0.head.is_none());
    assert!(r0.difference.is_none() && r0.ratio.is_none());

    let r1 = row(&c, 1);
    close_q(&r1.height, 100.0, (s2 * 0.5).hypot(100.0 * rho));
    // Diferencia: marcado de las dos (√2·√2 = 2 px → 1 cm) y escala solo
    // sobre |Δ| = 50 cm.
    let d = r1.difference.unwrap();
    close_q(&d, -50.0, 1.0f64.hypot(50.0 * rho));
    assert_eq!(d.unit, CM);
    // Razón 200/300 sin error de escala.
    let ratio = r1.ratio.unwrap();
    close_e(ratio, 2.0 / 3.0, 2.0 / 3.0 * (s2 / 200.0).hypot(s2 / 300.0));
    // Es menor que si las escalas fueran independientes.
    let independent = (r0.height.margin).hypot(r1.height.margin);
    assert!(d.margin < independent);
}

/// Imágenes distintas: incertidumbres independientes. A: 0,5 cm/px
/// (ρ = √2/340); B: 0,25 cm/px (200 px = 50 cm, ρ = √2/200).
#[test]
fn different_images_are_independent() {
    let mut ed = editor(1.0);
    let a = image(&mut ed, "a", 340.0, 170.0, CM);
    let b = image(&mut ed, "b", 200.0, 50.0, Unit::Length(LengthUnit::Inch));
    let ma = distance(&mut ed, a, 300.0); // 150 cm
    let mb = distance(&mut ed, b, 400.0); // 100 cm
    ed.add_to_lineup(ma).unwrap();
    ed.add_to_lineup(mb).unwrap();
    let s2 = 2f64.sqrt();
    let margin_a = (s2 * 0.5).hypot(150.0 * s2 / 340.0);
    let margin_b = (s2 * 0.25).hypot(100.0 * s2 / 200.0);

    let c = ed.document().compare();
    assert_eq!(c.unit, LengthUnit::Centimeter);
    close_q(&row(&c, 0).height, 150.0, margin_a);
    let r1 = row(&c, 1);
    assert_eq!(r1.image, b);
    close_q(&r1.height, 100.0, margin_b);
    close_q(&r1.difference.unwrap(), -50.0, margin_a.hypot(margin_b));
    let q = 100.0 / 150.0;
    close_e(
        r1.ratio.unwrap(),
        q,
        q * (margin_a / 150.0).hypot(margin_b / 100.0),
    );

    // Con B de referencia la unidad común es la suya (pulgadas).
    ed.move_in_lineup(mb, 0).unwrap();
    let c = ed.document().compare();
    assert_eq!(c.unit, LengthUnit::Inch);
    let r0 = row(&c, 0);
    close_q(&r0.height, 100.0 / 2.54, margin_b / 2.54);
    assert_eq!(r0.height.symbol, "in");
    let r1 = row(&c, 1);
    close_q(&r1.height, 150.0 / 2.54, margin_a / 2.54);
    close_q(
        &r1.difference.unwrap(),
        50.0 / 2.54,
        margin_a.hypot(margin_b) / 2.54,
    );
    close(r1.ratio.unwrap().value, 1.5);
}

#[test]
fn common_unit_follows_the_reference_image() {
    let mut ed = editor(0.0);
    let a = image(
        &mut ed,
        "a",
        340.0,
        170.0,
        Unit::Length(LengthUnit::Millimeter),
    );
    let m = distance(&mut ed, a, 300.0);
    ed.add_to_lineup(m).unwrap();
    let c = ed.document().compare();
    assert_eq!(c.unit, LengthUnit::Millimeter);
    close_q(&row(&c, 0).height, 1500.0, 0.0);

    // Píxeles o unidad personalizada: centímetros.
    ed.set_display_unit(a, Unit::Pixel).unwrap();
    assert_eq!(ed.document().compare().unit, LengthUnit::Centimeter);
    let heads = ed
        .add_custom_unit(a, "cabezas", p(0.0, 0.0), p(0.0, 40.0))
        .unwrap();
    ed.set_display_unit(a, Unit::Custom(heads)).unwrap();
    let c = ed.document().compare();
    assert_eq!(c.unit, LengthUnit::Centimeter);
    close_q(&row(&c, 0).height, 150.0, 0.0);

    // Referencia rota: centímetros aunque la imagen esté en metros.
    ed.set_display_unit(a, Unit::Length(LengthUnit::Meter))
        .unwrap();
    assert_eq!(ed.document().compare().unit, LengthUnit::Meter);
    ed.remove_measurement(a, m).unwrap();
    assert_eq!(ed.document().compare().unit, LengthUnit::Centimeter);

    // Comparativa vacía: sin filas.
    ed.remove_from_lineup(m).unwrap();
    let c = ed.document().compare();
    assert!(c.rows.is_empty());
    assert_eq!(c.unit, LengthUnit::Centimeter);
}

#[test]
fn uncalibrated_image_cannot_be_compared() {
    let mut ed = editor(0.0);
    let a = image(&mut ed, "a", 340.0, 170.0, CM);
    let raw = ed.add_image("sin calibrar", vec![9], 100, 100).unwrap();
    let ma = distance(&mut ed, a, 300.0);
    let m1 = distance(&mut ed, raw, 50.0);
    let m2 = distance(&mut ed, raw, 80.0);
    for id in [ma, m1, m2] {
        ed.add_to_lineup(id).unwrap();
    }
    let c = ed.document().compare();
    close_q(&row(&c, 0).height, 150.0, 0.0);
    // Aunque las dos sean de la misma imagen, sin escala real no se
    // comparan.
    for i in [1, 2] {
        assert_eq!(c.rows[i].result, Err(DomainError::NotCalibrated));
    }
    assert_eq!(c.rows[1].measurement, m1);

    // Al calibrar, las filas se leen.
    ed.add_reference(
        raw,
        ReferenceSource::CharacterHeight,
        vec![p(0.0, 0.0), p(0.0, 100.0)],
        cm(200.0),
    )
    .unwrap();
    let c = ed.document().compare();
    close_q(&row(&c, 1).height, 100.0, 0.0);
    close_q(&row(&c, 2).difference.unwrap(), 10.0, 0.0);
}

#[test]
fn deleted_measurement_stays_pending_until_undone() {
    let mut ed = editor(0.0);
    let img = image(&mut ed, "a", 340.0, 170.0, CM);
    let other = image(&mut ed, "b", 340.0, 170.0, CM);
    let first = distance(&mut ed, img, 300.0);
    let second = distance(&mut ed, img, 200.0);
    let third = distance(&mut ed, other, 100.0);
    for id in [first, second, third] {
        ed.add_to_lineup(id).unwrap();
    }

    // Borrar una medida que no es la referencia: solo su fila falla.
    ed.remove_measurement(img, second).unwrap();
    assert_eq!(lineup(&ed), [first, second, third]);
    let c = ed.document().compare();
    assert_eq!(
        c.rows[1].result,
        Err(DomainError::UnknownMeasurement(second))
    );
    close_q(&row(&c, 2).difference.unwrap(), -100.0, 0.0);
    ed.undo().unwrap();
    close_q(&row(&ed.document().compare(), 1).height, 100.0, 0.0);

    // Borrar la referencia: las demás dan su altura sin diferencia ni
    // razón.
    let rev_before = ed.revision();
    ed.remove_measurement(img, first).unwrap();
    let rev = ed.revision();
    assert_ne!(rev, rev_before);
    let c = ed.document().compare();
    assert_eq!(
        c.rows[0].result,
        Err(DomainError::UnknownMeasurement(first))
    );
    for i in [1, 2] {
        let r = row(&c, i);
        assert!(r.difference.is_none() && r.ratio.is_none());
    }
    close_q(&row(&c, 1).height, 100.0, 0.0);
    ed.undo().unwrap();
    close_q(
        &row(&ed.document().compare(), 1).difference.unwrap(),
        -50.0,
        0.0,
    );

    // Borrar la imagen entera deja pendientes sus dos entradas; deshacer
    // aunque después se haya reordenado la comparativa.
    ed.remove_image(img).unwrap();
    let rev = ed.revision();
    ed.move_in_lineup(third, 0).unwrap();
    let c = ed.document().compare();
    assert!(c.rows[0].result.is_ok());
    assert_eq!(
        c.rows[1].result,
        Err(DomainError::UnknownMeasurement(first))
    );
    assert_eq!(
        c.rows[2].result,
        Err(DomainError::UnknownMeasurement(second))
    );
    assert!(ed.can_undo_action(rev));
    ed.undo_action(rev).unwrap();
    let c = ed.document().compare();
    assert_eq!(lineup(&ed), [third, first, second]);
    close_q(&row(&c, 1).difference.unwrap(), 100.0, 0.0);

    // Una entrada pendiente se puede quitar, y deshacer la devuelve.
    ed.remove_measurement(img, second).unwrap();
    ed.remove_from_lineup(second).unwrap();
    assert_eq!(lineup(&ed), [third, first]);
    ed.undo().unwrap();
    assert_eq!(lineup(&ed), [third, first, second]);
}

#[test]
fn head_is_reported_when_known() {
    use crate::domain::Landmark::{Chin, Crown, Ground};
    let mut ed = editor(0.0);
    let img = image(&mut ed, "a", 340.0, 170.0, CM);
    let ruler = ed
        .add_measurement(
            img,
            Shape::from_points(
                ToolKind::HeadRuler,
                vec![p(0.0, 0.0), p(0.0, 40.0), p(0.0, 320.0)],
            )
            .unwrap(),
        )
        .unwrap();
    let with_chin = ed
        .add_measurement(
            img,
            Shape::sheet(&[
                (Crown, p(10.0, 20.0)),
                (Chin, p(10.0, 60.0)),
                (Ground, p(10.0, 300.0)),
            ])
            .unwrap(),
        )
        .unwrap();
    let without_chin = ed
        .add_measurement(
            img,
            Shape::sheet(&[(Crown, p(10.0, 0.0)), (Ground, p(10.0, 300.0))]).unwrap(),
        )
        .unwrap();
    for id in [ruler, with_chin, without_chin] {
        ed.add_to_lineup(id).unwrap();
    }
    let c = ed.document().compare();
    let r = row(&c, 0);
    close_q(&r.height, 160.0, 0.0);
    close_q(&r.head.unwrap(), 20.0, 0.0);
    let r = row(&c, 1);
    close_q(&r.height, 140.0, 0.0);
    close_q(&r.head.unwrap(), 20.0, 0.0);
    close_q(&r.difference.unwrap(), -20.0, 0.0);
    close(r.ratio.unwrap().value, 140.0 / 160.0);
    let r = row(&c, 2);
    close_q(&r.height, 150.0, 0.0);
    assert!(r.head.is_none());
}

#[test]
fn degenerate_measurement_reports_the_shape_error() {
    let mut ed = editor(0.0);
    let img = image(&mut ed, "a", 340.0, 170.0, CM);
    let good = distance(&mut ed, img, 300.0);
    let zero = ed
        .add_measurement(
            img,
            Shape::from_points(ToolKind::Distance, vec![p(5.0, 5.0), p(5.0, 5.0)]).unwrap(),
        )
        .unwrap();
    let ruler = ed
        .add_measurement(
            img,
            Shape::from_points(
                ToolKind::HeadRuler,
                vec![p(0.0, 0.0), p(0.0, 40.0), p(0.0, 320.0)],
            )
            .unwrap(),
        )
        .unwrap();
    for id in [zero, good, ruler] {
        ed.add_to_lineup(id).unwrap();
    }
    // El suelo de la regla sobre la coronilla: estatura nula.
    ed.move_point(img, ruler, 2, p(0.0, 0.0)).unwrap();
    ed.finish_gesture();
    let c = ed.document().compare();
    assert_eq!(c.rows[0].result, Err(DomainError::ZeroLength));
    assert_eq!(c.rows[2].result, Err(DomainError::DegenerateHeadRuler));
    // Referencia degenerada: la otra fila se lee, sin diferencia.
    let r = row(&c, 1);
    close_q(&r.height, 150.0, 0.0);
    assert!(r.difference.is_none());
}
