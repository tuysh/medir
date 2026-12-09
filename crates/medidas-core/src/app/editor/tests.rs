use std::cell::RefCell;
use std::collections::HashMap;

use super::*;
use crate::domain::presets::find_preset;
use crate::domain::{
    Calibration, Estimate, GirthZone, Landmark, LengthUnit, Reading, SheetReading, SheetValue,
    ToolKind,
};

/// Almacén en memoria para probar abrir/guardar sin E/S.
#[derive(Default)]
struct MemStore {
    files: RefCell<HashMap<PathBuf, Document>>,
}

impl DocumentStore for MemStore {
    type Error = String;

    fn load(&self, path: &Path) -> Result<Document, String> {
        self.files
            .borrow()
            .get(path)
            .cloned()
            .ok_or_else(|| "no existe".to_owned())
    }

    fn save(&self, path: &Path, document: &Document) -> Result<(), String> {
        self.files
            .borrow_mut()
            .insert(path.to_path_buf(), document.clone());
        Ok(())
    }
}

fn p(x: f64, y: f64) -> Point {
    Point::new(x, y)
}

fn cm(v: f64) -> RealLength {
    RealLength::new(v, LengthUnit::Centimeter).unwrap()
}

fn editor_with_image() -> (Editor, ImageId) {
    let mut ed = Editor::new();
    let img = ed.add_image("personaje", vec![9u8; 64], 800, 600).unwrap();
    (ed, img)
}

fn distance(ed: &mut Editor, img: ImageId, a: Point, b: Point) -> MeasurementId {
    let shape = Shape::from_points(ToolKind::Distance, vec![a, b]).unwrap();
    ed.add_measurement(img, shape).unwrap()
}

fn length_cm(ed: &Editor, img: ImageId, m: MeasurementId) -> f64 {
    match ed
        .document()
        .evaluate_in(img, m, Unit::Length(LengthUnit::Centimeter))
        .unwrap()
    {
        Reading::Length(q) => {
            assert_eq!(q.unit, Unit::Length(LengthUnit::Centimeter), "sin calibrar");
            q.value
        }
        other => panic!("{other:?}"),
    }
}

#[test]
fn new_document_is_clean() {
    let ed = Editor::new();
    assert!(!ed.is_modified());
    assert!(!ed.can_undo());
    assert!(!ed.can_redo());
    assert!(ed.document().images().is_empty());
    assert!(ed.path().is_none());
}

#[test]
fn add_image_undo_redo_and_modified_flag() {
    let (mut ed, img) = editor_with_image();
    assert!(ed.is_modified());
    assert!(ed.undo().unwrap());
    assert!(ed.document().images().is_empty());
    assert!(!ed.is_modified());
    assert!(ed.redo().unwrap());
    assert_eq!(ed.document().image(img).unwrap().name(), "personaje");
    assert!(ed.is_modified());
    assert!(!ed.redo().unwrap());
}

#[test]
fn removed_image_keeps_its_buffer_without_copying() {
    let (mut ed, img) = editor_with_image();
    let second = ed.add_image("otra", vec![1u8; 16], 10, 10).unwrap();
    let bytes = ed.document().image(img).unwrap().bytes().clone();
    ed.remove_image(img).unwrap();
    assert!(ed.document().image(img).is_none());
    ed.undo().unwrap();
    let restored = ed.document().image(img).unwrap();
    assert!(restored.bytes().shares_buffer_with(&bytes));
    // Vuelve a su posición original.
    assert_eq!(ed.document().images()[0].id(), img);
    assert_eq!(ed.document().images()[1].id(), second);
}

#[test]
fn invalid_operations_do_not_touch_history() {
    let (mut ed, img) = editor_with_image();
    let before = ed.history().undo_len();
    assert_eq!(
        ed.add_image("x", vec![], 0, 10),
        Err(DomainError::InvalidImageSize)
    );
    assert_eq!(ed.rename_image(img, "  "), Err(DomainError::EmptyName));
    assert!(ed.remove_image(ImageId::from_raw(999)).is_err());
    let bad = Shape::from_points(ToolKind::Distance, vec![p(0.0, 0.0), p(1.0, 1.0)]).unwrap();
    assert!(ed.add_measurement(ImageId::from_raw(999), bad).is_err());
    assert_eq!(ed.history().undo_len(), before);
    // Renombrar con el mismo nombre no crea entrada.
    ed.rename_image(img, " personaje ").unwrap();
    assert_eq!(ed.history().undo_len(), before);
}

#[test]
fn measurements_rename_edit_remove_with_undo() {
    let (mut ed, img) = editor_with_image();
    let m = distance(&mut ed, img, p(0.0, 0.0), p(0.0, 100.0));
    assert_eq!(
        ed.document()
            .image(img)
            .unwrap()
            .measurement(m)
            .unwrap()
            .name(),
        "Distancia 1"
    );

    ed.rename_measurement(img, m, "Pierna").unwrap();
    let new_shape =
        Shape::from_points(ToolKind::Distance, vec![p(0.0, 0.0), p(0.0, 50.0)]).unwrap();
    ed.set_shape(img, m, new_shape.clone()).unwrap();
    ed.remove_measurement(img, m).unwrap();
    assert!(ed.document().find_measurement(m).is_none());

    ed.undo().unwrap();
    let got = ed.document().image(img).unwrap().measurement(m).unwrap();
    assert_eq!(got.shape(), &new_shape);
    ed.undo().unwrap();
    assert_eq!(
        ed.document()
            .image(img)
            .unwrap()
            .measurement(m)
            .unwrap()
            .shape()
            .points()[1],
        p(0.0, 100.0)
    );
    ed.undo().unwrap();
    assert_eq!(
        ed.document()
            .image(img)
            .unwrap()
            .measurement(m)
            .unwrap()
            .name(),
        "Distancia 1"
    );
    ed.redo().unwrap();
    assert_eq!(
        ed.document()
            .image(img)
            .unwrap()
            .measurement(m)
            .unwrap()
            .name(),
        "Pierna"
    );
}

#[test]
fn dragging_a_point_is_a_single_undo_step() {
    let (mut ed, img) = editor_with_image();
    let m = distance(&mut ed, img, p(0.0, 0.0), p(0.0, 100.0));
    let base = ed.history().undo_len();
    for y in [110.0, 120.0, 130.0] {
        ed.move_point(img, m, 1, p(0.0, y)).unwrap();
    }
    assert_eq!(ed.history().undo_len(), base + 1);
    ed.finish_gesture();
    ed.move_point(img, m, 1, p(0.0, 140.0)).unwrap();
    assert_eq!(ed.history().undo_len(), base + 2);

    let point = |ed: &Editor| {
        ed.document()
            .image(img)
            .unwrap()
            .measurement(m)
            .unwrap()
            .shape()
            .points()[1]
    };
    ed.undo().unwrap();
    assert_eq!(point(&ed), p(0.0, 130.0));
    ed.undo().unwrap();
    assert_eq!(point(&ed), p(0.0, 100.0));
    ed.redo().unwrap();
    assert_eq!(point(&ed), p(0.0, 130.0));
    // Un punto inválido no cambia nada.
    assert!(ed.move_point(img, m, 1, p(f64::NAN, 0.0)).is_err());
    assert_eq!(point(&ed), p(0.0, 130.0));
}

#[test]
fn history_is_bounded() {
    let mut ed = Editor::with_history_limit(3);
    let img = ed.add_image("a", vec![0u8; 4], 1, 1).unwrap();
    for i in 0..5 {
        ed.rename_image(img, format!("n{i}")).unwrap();
    }
    assert_eq!(ed.history().undo_len(), 3);
    let mut undone = 0;
    while ed.undo().unwrap() {
        undone += 1;
    }
    assert_eq!(undone, 3);
    assert_eq!(ed.document().image(img).unwrap().name(), "n1");
    // El estado guardado (vacío) ya no es alcanzable: sigue «modificado».
    assert!(ed.is_modified());
}

#[test]
fn modified_flag_tracks_save_point() {
    let store = MemStore::default();
    let (mut ed, img) = editor_with_image();
    assert!(matches!(ed.save(&store), Err(SaveError::NoPath)));
    ed.save_as(&store, "doc.lum").unwrap();
    assert!(!ed.is_modified());
    assert_eq!(ed.path(), Some(Path::new("doc.lum")));

    ed.rename_image(img, "otro").unwrap();
    assert!(ed.is_modified());
    ed.undo().unwrap();
    assert!(!ed.is_modified());
    ed.undo().unwrap(); // quita la imagen: antes del guardado
    assert!(ed.is_modified());
    ed.redo().unwrap();
    assert!(!ed.is_modified());

    ed.rename_image(img, "final").unwrap();
    ed.save(&store).unwrap();
    assert!(!ed.is_modified());

    let reopened = Editor::open(&store, "doc.lum").unwrap();
    assert!(!reopened.is_modified());
    assert_eq!(reopened.document(), ed.document());
}

#[test]
fn calibrate_and_uncalibrate_with_undo() {
    let (mut ed, img) = editor_with_image();
    let m = distance(&mut ed, img, p(0.0, 0.0), p(0.0, 170.0));
    ed.set_marking_error(0.0).unwrap();
    ed.add_reference(
        img,
        ReferenceSource::CharacterHeight,
        vec![p(0.0, 0.0), p(0.0, 340.0)],
        cm(170.0),
    )
    .unwrap();
    assert!((length_cm(&ed, img, m) - 85.0).abs() < 1e-9);

    ed.clear_calibration(img).unwrap();
    assert!(ed.document().calibration(img).is_none());
    ed.undo().unwrap();
    assert!((length_cm(&ed, img, m) - 85.0).abs() < 1e-9);
    ed.undo().unwrap();
    assert!(ed.document().calibration(img).is_none());
    ed.undo().unwrap();
    assert_eq!(
        ed.document().marking_error_px(),
        crate::domain::DEFAULT_MARKING_ERROR_PX
    );
    assert!(ed.set_marking_error(-1.0).is_err());
}

#[test]
fn multiple_references_combine_and_can_be_edited() {
    let (mut ed, img) = editor_with_image();
    ed.set_marking_error(1.0).unwrap();
    let r1 = ed
        .add_reference(
            img,
            ReferenceSource::CharacterHeight,
            vec![p(0.0, 0.0), p(0.0, 340.0)],
            cm(170.0),
        )
        .unwrap();
    let door = find_preset("door-interior").unwrap();
    let r2 = ed
        .add_preset_reference(img, door, vec![p(100.0, 0.0), p(100.0, 380.0)], None)
        .unwrap();
    let cal = ed.document().calibration(img).unwrap();
    assert_eq!(cal.reference_count(), 2);
    // 0,5 cm/px frente a 0,534 cm/px: ~6,6 % de diferencia → aviso.
    assert!(
        cal.discrepancy() > 0.06 && cal.discrepancy() < 0.07,
        "{}",
        cal.discrepancy()
    );
    assert!(cal.should_warn());
    let devs = ed.document().reference_deviations(img);
    assert_eq!(devs.iter().map(|d| d.0).collect::<Vec<_>>(), vec![r1, r2]);

    let refs = ed.document().image(img).unwrap().references();
    assert_eq!(refs[1].describe(), "Puerta interior (alto): 203 cm ± 5");

    ed.set_reference_length(img, r2, cm(190.0)).unwrap();
    ed.move_reference_point(img, r2, 1, p(100.0, 390.0))
        .unwrap();
    ed.move_reference_point(img, r2, 1, p(100.0, 400.0))
        .unwrap();
    let Calibration::Uniform(s) = ed.document().calibration(img).unwrap();
    assert!(s.meters_per_pixel() > 0.0047 && s.meters_per_pixel() < 0.005);
    ed.undo().unwrap(); // todo el arrastre de una vez
    assert_eq!(
        ed.document()
            .image(img)
            .unwrap()
            .reference(r2)
            .unwrap()
            .points()[1],
        p(100.0, 380.0)
    );
    ed.remove_reference(img, r1).unwrap();
    assert_eq!(ed.document().calibration(img).unwrap().reference_count(), 1);
    assert_eq!(
        ed.remove_reference(img, r1),
        Err(DomainError::UnknownReference(r1))
    );
}

#[test]
fn polyline_measurement_as_character_height() {
    let (mut ed, img) = editor_with_image();
    ed.set_marking_error(0.0).unwrap();
    // Pose agachada: tobillo-rodilla-cadera-cabeza = 100 + 100 + 140 px.
    let body = Shape::from_points(
        ToolKind::Polyline,
        vec![p(0.0, 400.0), p(30.0, 320.0), p(0.0, 240.0), p(0.0, 100.0)],
    )
    .unwrap();
    let body_px = 85.44003745317531 * 2.0 + 140.0;
    let body = ed.add_measurement(img, body).unwrap();
    ed.add_reference_from_measurement(img, body, ReferenceSource::CharacterHeight, cm(170.0))
        .unwrap();
    assert!((length_cm(&ed, img, body) - 170.0).abs() < 1e-9);
    let arm = distance(&mut ed, img, p(0.0, 0.0), p(body_px / 2.0, 0.0));
    assert!((length_cm(&ed, img, arm) - 85.0).abs() < 1e-6);

    // Una altura proyectada también sirve de referencia (su componente).
    let h = Shape::from_points(ToolKind::Height, vec![p(0.0, 0.0), p(50.0, 200.0)]).unwrap();
    let h = ed.add_measurement(img, h).unwrap();
    let r = ed
        .add_reference_from_measurement(
            img,
            h,
            ReferenceSource::Object {
                name: "mesa".into(),
            },
            cm(100.0),
        )
        .unwrap();
    let pts = ed
        .document()
        .image(img)
        .unwrap()
        .reference(r)
        .unwrap()
        .points()
        .to_vec();
    assert_eq!(pts, vec![p(0.0, 0.0), p(0.0, 200.0)]);

    let angle =
        Shape::from_points(ToolKind::Angle, vec![p(1.0, 0.0), p(0.0, 0.0), p(0.0, 1.0)]).unwrap();
    let angle = ed.add_measurement(img, angle).unwrap();
    assert_eq!(
        ed.add_reference_from_measurement(img, angle, ReferenceSource::CharacterHeight, cm(1.0)),
        Err(DomainError::NotALength)
    );
}

fn head_ruler(ed: &mut Editor, img: ImageId, pts: [Point; 3]) -> MeasurementId {
    let shape = Shape::from_points(ToolKind::HeadRuler, pts.to_vec()).unwrap();
    ed.add_measurement(img, shape).unwrap()
}

fn head_ruler_reading(ed: &Editor, img: ImageId, m: MeasurementId) -> (Estimate, f64, f64) {
    match ed.document().evaluate(img, m).unwrap() {
        Reading::HeadRuler {
            heads,
            stature,
            head,
        } => (heads, stature.value, head.value),
        other => panic!("{other:?}"),
    }
}

#[test]
fn head_ruler_through_the_editor() {
    let (mut ed, img) = editor_with_image();
    ed.set_marking_error(0.0).unwrap();
    ed.add_reference(
        img,
        ReferenceSource::CharacterHeight,
        vec![p(0.0, 0.0), p(0.0, 400.0)],
        cm(200.0),
    )
    .unwrap();
    let ruler = head_ruler(&mut ed, img, [p(0.0, 0.0), p(0.0, 25.0), p(0.0, 200.0)]);
    let m = ed
        .document()
        .image(img)
        .unwrap()
        .measurement(ruler)
        .unwrap();
    assert_eq!(m.name(), "Regla de cabezas 1");
    ed.set_display_unit(img, Unit::Length(LengthUnit::Centimeter))
        .unwrap();
    let (heads, stature, head) = head_ruler_reading(&ed, img, ruler);
    assert_eq!(heads, Estimate::exact(8.0));
    assert!((stature - 100.0).abs() < 1e-9);
    assert!((head - 12.5).abs() < 1e-9);
    assert_eq!(
        ed.document().evaluate(img, ruler).unwrap().to_string(),
        "8,00 cabezas · 100,0 cm"
    );

    // Mover el suelo es un paso de deshacer; un arrastre por una posición
    // degenerada no falla, la evaluación sí.
    ed.move_point(img, ruler, 2, p(0.0, 10.0)).unwrap();
    assert_eq!(
        ed.document().evaluate(img, ruler),
        Err(DomainError::DegenerateHeadRuler)
    );
    ed.move_point(img, ruler, 2, p(0.0, 100.0)).unwrap();
    ed.finish_gesture();
    assert_eq!(head_ruler_reading(&ed, img, ruler).0, Estimate::exact(4.0));
    ed.undo().unwrap();
    assert_eq!(head_ruler_reading(&ed, img, ruler).0, Estimate::exact(8.0));
    ed.redo().unwrap();
    assert_eq!(head_ruler_reading(&ed, img, ruler).0, Estimate::exact(4.0));
    // Deshacer el movimiento y luego la creación quita la regla.
    ed.undo().unwrap();
    ed.undo().unwrap();
    ed.undo().unwrap();
    assert!(ed
        .document()
        .image(img)
        .unwrap()
        .measurement(ruler)
        .is_none());
    ed.redo().unwrap();
    ed.redo().unwrap();
    assert_eq!(head_ruler_reading(&ed, img, ruler).0, Estimate::exact(8.0));
}

#[test]
fn head_ruler_counts_as_its_stature() {
    let (mut ed, img) = editor_with_image();
    ed.set_marking_error(0.0).unwrap();
    let ruler = head_ruler(&mut ed, img, [p(0.0, 0.0), p(0.0, 25.0), p(0.0, 200.0)]);
    let head = distance(&mut ed, img, p(300.0, 0.0), p(300.0, 25.0));

    // Proporción con la regla como numerador y como denominador.
    let r1 = ed.add_measurement(img, Shape::ratio(ruler, head)).unwrap();
    let r2 = ed.add_measurement(img, Shape::ratio(head, ruler)).unwrap();
    assert_eq!(
        ed.document().evaluate(img, r1).unwrap(),
        Reading::Ratio(Estimate::exact(8.0))
    );
    assert_eq!(
        ed.document().evaluate(img, r2).unwrap(),
        Reading::Ratio(Estimate::exact(0.125))
    );
    assert_eq!(
        ed.document().height_in_heads(ruler, head).unwrap(),
        Estimate::exact(8.0)
    );
    // Como «cabeza», la regla aporta su alto de cabeza (25 px), no su
    // estatura: 25 × 7,5.
    let stature = ed
        .document()
        .estimate_stature(img, ruler, crate::domain::Canon::Realistic)
        .unwrap();
    assert!((stature.value - 187.5).abs() < 1e-9);

    // La estatura no depende del mentón: con el mentón mal colocado la
    // regla no se evalúa, pero sigue valiendo como longitud.
    ed.move_point(img, ruler, 1, p(0.0, -5.0)).unwrap();
    assert_eq!(
        ed.document().evaluate(img, ruler),
        Err(DomainError::DegenerateHeadRuler)
    );
    assert_eq!(
        ed.document().evaluate(img, r1).unwrap(),
        Reading::Ratio(Estimate::exact(8.0))
    );
    let q = ed.document().length_in(img, ruler, Unit::Pixel).unwrap();
    assert_eq!(q.value, 200.0);

    // Como referencia: su eje coronilla→suelo.
    let r = ed
        .add_reference_from_measurement(img, ruler, ReferenceSource::CharacterHeight, cm(170.0))
        .unwrap();
    let pts = ed
        .document()
        .image(img)
        .unwrap()
        .reference(r)
        .unwrap()
        .points()
        .to_vec();
    assert_eq!(pts, vec![p(0.0, 0.0), p(0.0, 200.0)]);
    let q = ed
        .document()
        .length_in(img, ruler, Unit::Length(LengthUnit::Centimeter))
        .unwrap();
    assert!((q.value - 170.0).abs() < 1e-9);

    // Transferencia de escala desde la regla a otra imagen.
    let b = ed.add_image("detalle", vec![1u8; 8], 100, 100).unwrap();
    let t = ed
        .transfer_scale(img, ruler, b, vec![p(0.0, 0.0), p(0.0, 85.0)])
        .unwrap();
    let len = ed
        .document()
        .image(b)
        .unwrap()
        .reference(t)
        .unwrap()
        .real_length()
        .unwrap();
    assert!((len.value() - 170.0).abs() < 1e-9);
}

#[test]
fn head_ruler_as_head_uses_its_head_height() {
    let (mut ed, img) = editor_with_image();
    ed.set_marking_error(1.5).unwrap();
    let ruler = head_ruler(&mut ed, img, [p(0.0, 0.0), p(12.0, 30.0), p(5.0, 240.0)]);
    let body = distance(&mut ed, img, p(300.0, 0.0), p(300.0, 480.0));
    let doc = ed.document();
    let (own, _, head_px) = head_ruler_reading(&ed, img, ruler);

    // La misma regla como estatura y como cabeza: sus propias cabezas, con
    // el margen correlacionado (no el del cociente genérico).
    let same = doc.height_in_heads(ruler, ruler).unwrap();
    assert!((same.value - own.value).abs() < 1e-12);
    assert!((same.margin - own.margin).abs() < 1e-12);

    // Otra medida como estatura, la regla como cabeza.
    let h = doc.height_in_heads(body, ruler).unwrap();
    assert!((h.value - 480.0 / head_px).abs() < 1e-9);
    assert!(h.margin > 0.0);
    // La regla como estatura sigue aportando su estatura.
    let h = doc.height_in_heads(ruler, body).unwrap();
    assert!(
        (h.value - doc.length_in(img, ruler, Unit::Pixel).unwrap().value / 480.0).abs() < 1e-12
    );

    // Estatura estimada: alto de cabeza × canon, con margen.
    let canon = crate::domain::Canon::Heroic;
    let est = doc.estimate_stature(img, ruler, canon).unwrap();
    assert!((est.value - head_px * 8.25).abs() < 1e-9);
    assert!(est.margin > 0.0);

    // Regla degenerada: como cabeza da su error; como estatura, no.
    ed.move_point(img, ruler, 1, p(0.0, -10.0)).unwrap();
    let doc = ed.document();
    assert_eq!(
        doc.estimate_stature(img, ruler, canon),
        Err(DomainError::DegenerateHeadRuler)
    );
    assert_eq!(
        doc.height_in_heads(body, ruler),
        Err(DomainError::DegenerateHeadRuler)
    );
    assert_eq!(
        doc.height_in_heads(ruler, ruler),
        Err(DomainError::DegenerateHeadRuler)
    );
    assert!(doc.height_in_heads(ruler, body).is_ok());
}

#[test]
fn head_ruler_in_custom_units() {
    let (mut ed, img) = editor_with_image();
    ed.set_marking_error(0.0).unwrap();
    let ruler = head_ruler(&mut ed, img, [p(0.0, 0.0), p(0.0, 25.0), p(0.0, 200.0)]);
    let unit = ed
        .add_custom_unit(img, "cabezas", p(0.0, 0.0), p(0.0, 25.0))
        .unwrap();
    ed.set_display_unit(img, Unit::Custom(unit)).unwrap();
    let Reading::HeadRuler { stature, head, .. } = ed.document().evaluate(img, ruler).unwrap()
    else {
        panic!("se esperaba una regla");
    };
    assert_eq!((stature.value, stature.symbol), (8.0, "cabezas"));
    assert_eq!(head.value, 1.0);
}

/// En cm con error de marcado y escala con tolerancia: la estatura y la
/// cabeza llevan la incertidumbre de escala una sola vez (igual que una
/// distancia con los mismos extremos) y las cabezas no la llevan (la escala
/// se cancela en el cociente).
#[test]
fn head_ruler_margins_in_calibrated_units() {
    let (mut ed, img) = editor_with_image();
    ed.set_marking_error(1.5).unwrap();
    ed.add_reference(
        img,
        ReferenceSource::CharacterHeight,
        vec![p(0.0, 0.0), p(0.0, 400.0)],
        RealLength::with_tolerance(200.0, 6.0, LengthUnit::Centimeter).unwrap(),
    )
    .unwrap();
    let ruler = head_ruler(&mut ed, img, [p(10.0, 0.0), p(10.0, 30.0), p(10.0, 240.0)]);
    let stature_d = distance(&mut ed, img, p(10.0, 0.0), p(10.0, 240.0));
    let head_d = distance(&mut ed, img, p(10.0, 0.0), p(10.0, 30.0));
    let px_heads = match ed.document().evaluate(img, ruler).unwrap() {
        Reading::HeadRuler { heads, .. } => heads,
        other => panic!("{other:?}"),
    };
    ed.set_display_unit(img, Unit::Length(LengthUnit::Centimeter))
        .unwrap();
    let doc = ed.document();
    let Reading::HeadRuler {
        heads,
        stature,
        head,
    } = doc.evaluate(img, ruler).unwrap()
    else {
        panic!("se esperaba una regla");
    };
    let Reading::Length(sd) = doc.evaluate(img, stature_d).unwrap() else {
        panic!()
    };
    let Reading::Length(hd) = doc.evaluate(img, head_d).unwrap() else {
        panic!()
    };
    assert_eq!(stature.symbol, "cm");
    assert!((stature.value - sd.value).abs() < 1e-9);
    assert!((stature.margin - sd.margin).abs() < 1e-9);
    assert!((head.value - hd.value).abs() < 1e-9);
    assert!((head.margin - hd.margin).abs() < 1e-9);
    // Las cabezas no cambian al calibrar ni al cambiar de unidad.
    assert_eq!(heads, px_heads);
    assert!((heads.value - 8.0).abs() < 1e-12);
    assert!(heads.margin > 0.0);
}

fn sheet_points() -> Vec<(Landmark, Point)> {
    use Landmark::*;
    vec![
        (Crown, p(100.0, 0.0)),
        (Ground, p(100.0, 800.0)),
        (Chin, p(100.0, 100.0)),
        (ShoulderA, p(60.0, 150.0)),
        (ShoulderB, p(140.0, 150.0)),
        (Elbow, p(140.0, 300.0)),
        (Wrist, p(140.0, 420.0)),
        (Waist, p(100.0, 320.0)),
        (Crotch, p(100.0, 400.0)),
        (Knee, p(110.0, 600.0)),
    ]
}

fn sheet_reading<'a>(ed: &'a Editor, img: ImageId, m: MeasurementId) -> SheetReading<'a> {
    match ed.document().evaluate(img, m).unwrap() {
        Reading::Sheet(s) => s,
        other => panic!("{other:?}"),
    }
}

#[test]
fn sheet_through_the_editor() {
    let (mut ed, img) = editor_with_image();
    ed.set_marking_error(0.0).unwrap();
    // 2 px = 1 cm.
    ed.add_reference(
        img,
        ReferenceSource::CharacterHeight,
        vec![p(500.0, 0.0), p(500.0, 400.0)],
        cm(200.0),
    )
    .unwrap();
    ed.set_display_unit(img, Unit::Length(LengthUnit::Centimeter))
        .unwrap();
    let sheet = ed
        .add_measurement(img, Shape::sheet(&sheet_points()).unwrap())
        .unwrap();
    let m = ed
        .document()
        .image(img)
        .unwrap()
        .measurement(sheet)
        .unwrap();
    assert_eq!(m.name(), "Ficha 1");
    assert_eq!(m.shape().kind(), ToolKind::Sheet);

    let r = sheet_reading(&ed, img, sheet);
    assert_eq!(r.stature.symbol, "cm");
    assert!((r.stature.value - 400.0).abs() < 1e-9);
    assert!((r.head.unwrap().value - 50.0).abs() < 1e-9);
    assert_eq!(r.heads, Some(Estimate::exact(8.0)));
    assert!((r.leg.unwrap().value - 200.0).abs() < 1e-9);
    assert!((r.shin.unwrap().value - 100.0).abs() < 1e-9);
    // Las proporciones no llevan la escala.
    assert_eq!(r.leg_ratio, Some(Estimate::exact(0.5)));
    assert!((r.shoulders_in_heads.unwrap().value - 0.8).abs() < 1e-12);
    assert_eq!(
        ed.document().evaluate(img, sheet).unwrap().to_string(),
        "400,0 cm · 8,00 cabezas"
    );

    // Filas para la tabla: siempre las mismas, en orden.
    let rows = r.rows();
    assert_eq!(rows.len(), SheetReading::ROWS);
    assert_eq!(rows[0].0, "Estatura");
    assert_eq!(rows[0].1.unwrap().to_string(), "400,0 cm");
    // Sin punto más alto ni planta, solo faltan la altura total y los
    // extras.
    const EXTRAS: [&str; 3] = ["Altura total", "Extra de arriba", "Extra de abajo"];
    assert!(rows
        .iter()
        .all(|(label, v)| !label.is_empty() && v.is_some() != EXTRAS.contains(label)));
    let labels: Vec<&str> = rows.iter().map(|(l, _)| *l).collect();
    let mut unique = labels.clone();
    unique.sort_unstable();
    unique.dedup();
    assert_eq!(unique.len(), labels.len());

    // Mover la rodilla (un arrastre = un paso), deshacer y rehacer.
    let knee = match m.shape() {
        Shape::Sheet(s) => s.index_of(Landmark::Knee).unwrap(),
        _ => unreachable!(),
    };
    ed.move_point(img, sheet, knee, p(100.0, 650.0)).unwrap();
    ed.move_point(img, sheet, knee, p(100.0, 700.0)).unwrap();
    ed.finish_gesture();
    assert!((sheet_reading(&ed, img, sheet).shin.unwrap().value - 50.0).abs() < 1e-9);
    // Un arrastre por una posición mala no falla: ese valor sale vacío.
    ed.move_point(img, sheet, knee, p(100.0, 900.0)).unwrap();
    ed.finish_gesture();
    let r = sheet_reading(&ed, img, sheet);
    assert_eq!((r.shin, r.thigh), (None, None));
    assert!(r.leg.is_some());
    assert!(r.rows().iter().any(|(_, v)| v.is_none()));
    ed.undo().unwrap();
    assert!((sheet_reading(&ed, img, sheet).shin.unwrap().value - 50.0).abs() < 1e-9);
    ed.undo().unwrap();
    assert!((sheet_reading(&ed, img, sheet).shin.unwrap().value - 100.0).abs() < 1e-9);
    ed.redo().unwrap();
    assert!((sheet_reading(&ed, img, sheet).shin.unwrap().value - 50.0).abs() < 1e-9);
    // Deshacer hasta antes de crearla la quita; rehacer la devuelve.
    ed.undo().unwrap();
    ed.undo().unwrap();
    assert!(ed
        .document()
        .image(img)
        .unwrap()
        .measurement(sheet)
        .is_none());
    ed.redo().unwrap();
    assert!((sheet_reading(&ed, img, sheet).shin.unwrap().value - 100.0).abs() < 1e-9);

    // Eje degenerado: la ficha entera da error al evaluar.
    ed.move_point(img, sheet, 1, p(100.0, 0.0)).unwrap();
    assert_eq!(
        ed.document().evaluate(img, sheet),
        Err(DomainError::DegenerateSheet)
    );
}

#[test]
fn sheet_without_chin_shows_only_its_stature() {
    let (mut ed, img) = editor_with_image();
    ed.set_marking_error(0.0).unwrap();
    let pts: Vec<_> = sheet_points()
        .into_iter()
        .filter(|(l, _)| *l != Landmark::Chin)
        .collect();
    let sheet = ed
        .add_measurement(img, Shape::sheet(&pts).unwrap())
        .unwrap();
    let reading = ed.document().evaluate(img, sheet).unwrap();
    assert_eq!(reading.to_string(), "800,0 px");
    let Reading::Sheet(r) = reading else { panic!() };
    assert_eq!((r.head, r.heads, r.shoulders_in_heads), (None, None, None));
    // Cabeza, cabezas y hombros en cabezas; altura total y los dos extras.
    assert_eq!(r.rows().iter().filter(|(_, v)| v.is_none()).count(), 6);
}

/// [`sheet_points`] con punto más alto 60 px sobre la coronilla y tacón de
/// 40 px: cuerpo de 800 px (coronilla→planta), altura total 900 px.
fn sheet_points_with_extras() -> Vec<(Landmark, Point)> {
    let mut pts = sheet_points();
    pts[1].1 = p(100.0, 840.0); // suelo
    pts.push((Landmark::Top, p(100.0, -60.0)));
    pts.push((Landmark::Sole, p(100.0, 800.0)));
    pts
}

#[test]
fn sheet_with_extras_through_the_editor() {
    let (mut ed, img) = editor_with_image();
    ed.set_marking_error(0.0).unwrap();
    // 2 px = 1 cm.
    ed.add_reference(
        img,
        ReferenceSource::CharacterHeight,
        vec![p(500.0, 0.0), p(500.0, 400.0)],
        cm(200.0),
    )
    .unwrap();
    ed.set_display_unit(img, Unit::Length(LengthUnit::Centimeter))
        .unwrap();
    let sheet = ed
        .add_measurement(img, Shape::sheet(&sheet_points_with_extras()).unwrap())
        .unwrap();
    let r = sheet_reading(&ed, img, sheet);
    assert!((r.stature.value - 400.0).abs() < 1e-9);
    assert!((r.total_height.unwrap().value - 450.0).abs() < 1e-9);
    assert!((r.top_extra.unwrap().value - 30.0).abs() < 1e-9);
    assert!((r.bottom_extra.unwrap().value - 20.0).abs() < 1e-9);
    // Pierna y cabezas respecto a la planta.
    assert!((r.leg.unwrap().value - 200.0).abs() < 1e-9);
    assert_eq!(r.heads, Some(Estimate::exact(8.0)));
    assert!(r.rows().iter().all(|(_, v)| v.is_some()));
    assert_eq!(
        ed.document().evaluate(img, sheet).unwrap().to_string(),
        "400,0 cm · total 450,0 cm · 8,00 cabezas"
    );

    // Mover el punto más alto (un arrastre = un paso), deshacer y rehacer.
    let top = match ed
        .document()
        .image(img)
        .unwrap()
        .measurement(sheet)
        .unwrap()
        .shape()
    {
        Shape::Sheet(s) => s.index_of(Landmark::Top).unwrap(),
        _ => unreachable!(),
    };
    ed.move_point(img, sheet, top, p(100.0, -40.0)).unwrap();
    ed.move_point(img, sheet, top, p(100.0, -20.0)).unwrap();
    ed.finish_gesture();
    let r = sheet_reading(&ed, img, sheet);
    assert!((r.top_extra.unwrap().value - 10.0).abs() < 1e-9);
    assert!((r.total_height.unwrap().value - 430.0).abs() < 1e-9);
    assert!((r.stature.value - 400.0).abs() < 1e-9);
    // Por debajo de la coronilla: ese extra sale vacío, el resto sigue.
    ed.move_point(img, sheet, top, p(100.0, 50.0)).unwrap();
    ed.finish_gesture();
    let r = sheet_reading(&ed, img, sheet);
    assert_eq!(r.top_extra, None);
    assert!((r.total_height.unwrap().value - 420.0).abs() < 1e-9);
    ed.undo().unwrap();
    assert!((sheet_reading(&ed, img, sheet).top_extra.unwrap().value - 10.0).abs() < 1e-9);
    ed.undo().unwrap();
    assert!((sheet_reading(&ed, img, sheet).top_extra.unwrap().value - 30.0).abs() < 1e-9);
    ed.redo().unwrap();
    assert!((sheet_reading(&ed, img, sheet).top_extra.unwrap().value - 10.0).abs() < 1e-9);
    ed.undo().unwrap();

    // Cuenta como longitud por la estatura del cuerpo.
    let doc = ed.document();
    let q = doc.length_in(img, sheet, Unit::Pixel).unwrap();
    assert_eq!(q.value, 800.0);
    let head = distance(&mut ed, img, p(300.0, 0.0), p(300.0, 100.0));
    let ratio = ed.add_measurement(img, Shape::ratio(sheet, head)).unwrap();
    assert_eq!(
        ed.document().evaluate(img, ratio).unwrap(),
        Reading::Ratio(Estimate::exact(8.0))
    );
    assert_eq!(
        ed.document().height_in_heads(sheet, sheet).unwrap(),
        Estimate::exact(8.0)
    );
    let stature = ed
        .document()
        .estimate_stature(img, sheet, crate::domain::Canon::Realistic)
        .unwrap();
    assert!((stature.value - 375.0).abs() < 1e-9);

    // Como referencia: el eje del cuerpo, coronilla→planta.
    ed.clear_calibration(img).unwrap();
    let r = ed
        .add_reference_from_measurement(img, sheet, ReferenceSource::CharacterHeight, cm(160.0))
        .unwrap();
    let pts = ed
        .document()
        .image(img)
        .unwrap()
        .reference(r)
        .unwrap()
        .points()
        .to_vec();
    assert_eq!(pts, vec![p(100.0, 0.0), p(100.0, 800.0)]);
    let r = sheet_reading(&ed, img, sheet);
    assert!((r.stature.value - 160.0).abs() < 1e-9);
    assert!((r.total_height.unwrap().value - 180.0).abs() < 1e-9);

    // Transferencia de escala: lleva la estatura del cuerpo, no la total.
    let b = ed.add_image("detalle", vec![1u8; 8], 100, 100).unwrap();
    let t = ed
        .transfer_scale(img, sheet, b, vec![p(0.0, 0.0), p(0.0, 80.0)])
        .unwrap();
    let len = ed
        .document()
        .image(b)
        .unwrap()
        .reference(t)
        .unwrap()
        .real_length()
        .unwrap();
    assert!((len.value() - 160.0).abs() < 1e-9);
}

#[test]
fn sheet_counts_as_its_stature() {
    let (mut ed, img) = editor_with_image();
    ed.set_marking_error(0.0).unwrap();
    let sheet = ed
        .add_measurement(img, Shape::sheet(&sheet_points()).unwrap())
        .unwrap();
    let head = distance(&mut ed, img, p(300.0, 0.0), p(300.0, 100.0));

    // Proporción con la ficha como numerador y como denominador.
    let r1 = ed.add_measurement(img, Shape::ratio(sheet, head)).unwrap();
    let r2 = ed.add_measurement(img, Shape::ratio(head, sheet)).unwrap();
    assert_eq!(
        ed.document().evaluate(img, r1).unwrap(),
        Reading::Ratio(Estimate::exact(8.0))
    );
    assert_eq!(
        ed.document().evaluate(img, r2).unwrap(),
        Reading::Ratio(Estimate::exact(0.125))
    );
    let doc = ed.document();
    assert_eq!(
        doc.height_in_heads(sheet, head).unwrap(),
        Estimate::exact(8.0)
    );
    // Como «cabeza», la ficha aporta su cabeza (100 px).
    let body = doc.length_in(img, sheet, Unit::Pixel).unwrap();
    assert_eq!(body.value, 800.0);
    assert_eq!(
        doc.height_in_heads(head, sheet).unwrap(),
        Estimate::exact(1.0)
    );
    assert_eq!(
        doc.height_in_heads(sheet, sheet).unwrap(),
        Estimate::exact(8.0)
    );
    let stature = doc
        .estimate_stature(img, sheet, crate::domain::Canon::Realistic)
        .unwrap();
    assert!((stature.value - 750.0).abs() < 1e-9);

    // Con error de marcado: la misma ficha en ambos lados da sus propias
    // cabezas con el margen correlacionado, igual que una regla.
    ed.set_marking_error(1.5).unwrap();
    let ruler = ed
        .add_measurement(
            img,
            Shape::from_points(
                ToolKind::HeadRuler,
                vec![p(100.0, 0.0), p(100.0, 100.0), p(100.0, 800.0)],
            )
            .unwrap(),
        )
        .unwrap();
    let doc = ed.document();
    assert_eq!(
        doc.height_in_heads(sheet, sheet).unwrap(),
        doc.height_in_heads(ruler, ruler).unwrap()
    );
    assert_eq!(
        doc.height_in_heads(head, sheet).unwrap(),
        doc.height_in_heads(head, ruler).unwrap()
    );
    let canon = crate::domain::Canon::Heroic;
    assert_eq!(
        doc.estimate_stature(img, sheet, canon).unwrap(),
        doc.estimate_stature(img, ruler, canon).unwrap()
    );
    ed.set_marking_error(0.0).unwrap();

    // Mentón mal colocado: como cabeza falla, como estatura no.
    ed.move_point(img, sheet, 2, p(100.0, -5.0)).unwrap();
    let doc = ed.document();
    assert_eq!(
        doc.estimate_stature(img, sheet, canon),
        Err(DomainError::MisplacedLandmark(Landmark::Chin))
    );
    assert_eq!(
        doc.height_in_heads(head, sheet),
        Err(DomainError::MisplacedLandmark(Landmark::Chin))
    );
    assert!(doc.height_in_heads(sheet, head).is_ok());
    assert_eq!(
        doc.evaluate(img, r1).unwrap(),
        Reading::Ratio(Estimate::exact(8.0))
    );
    assert_eq!(sheet_reading(&ed, img, sheet).heads, None);

    // Sin mentón: como cabeza dice qué falta.
    let pts: Vec<_> = sheet_points()
        .into_iter()
        .filter(|(l, _)| *l != Landmark::Chin)
        .collect();
    let no_chin = ed
        .add_measurement(img, Shape::sheet(&pts).unwrap())
        .unwrap();
    assert_eq!(
        ed.document().estimate_stature(img, no_chin, canon),
        Err(DomainError::MissingLandmark(Landmark::Chin))
    );

    // Como referencia: su eje coronilla→suelo.
    let r = ed
        .add_reference_from_measurement(img, sheet, ReferenceSource::CharacterHeight, cm(160.0))
        .unwrap();
    let pts = ed
        .document()
        .image(img)
        .unwrap()
        .reference(r)
        .unwrap()
        .points()
        .to_vec();
    assert_eq!(pts, vec![p(100.0, 0.0), p(100.0, 800.0)]);
    let q = ed
        .document()
        .length_in(img, sheet, Unit::Length(LengthUnit::Centimeter))
        .unwrap();
    assert!((q.value - 160.0).abs() < 1e-9);

    // Transferencia de escala desde la ficha a otra imagen.
    let b = ed.add_image("detalle", vec![1u8; 8], 100, 100).unwrap();
    let t = ed
        .transfer_scale(img, sheet, b, vec![p(0.0, 0.0), p(0.0, 80.0)])
        .unwrap();
    let len = ed
        .document()
        .image(b)
        .unwrap()
        .reference(t)
        .unwrap()
        .real_length()
        .unwrap();
    assert!((len.value() - 160.0).abs() < 1e-9);
}

#[test]
fn transfer_scale_between_images() {
    let (mut ed, a) = editor_with_image();
    ed.set_marking_error(0.0).unwrap();
    ed.add_reference(
        a,
        ReferenceSource::CharacterHeight,
        vec![p(0.0, 0.0), p(0.0, 340.0)],
        cm(170.0),
    )
    .unwrap();
    // La espada mide 200 px en la imagen A → 100 cm.
    let sword_a = distance(&mut ed, a, p(0.0, 0.0), p(200.0, 0.0));
    let b = ed
        .add_image("primer plano", vec![7u8; 8], 400, 400)
        .unwrap();
    // En B la espada mide 50 px.
    let r = ed
        .transfer_scale(a, sword_a, b, vec![p(10.0, 10.0), p(10.0, 60.0)])
        .unwrap();
    let reference = ed.document().image(b).unwrap().reference(r).unwrap();
    assert_eq!(
        reference.source(),
        &ReferenceSource::Transferred {
            image: a,
            measurement: sword_a
        }
    );
    assert!((reference.real_length().unwrap().value() - 100.0).abs() < 1e-9);
    let m = distance(&mut ed, b, p(0.0, 0.0), p(0.0, 25.0));
    assert!((length_cm(&ed, b, m) - 50.0).abs() < 1e-9);

    // Con error de marcado la tolerancia de origen se arrastra.
    ed.set_marking_error(2.0).unwrap();
    let r2 = ed
        .transfer_scale(a, sword_a, b, vec![p(10.0, 10.0), p(10.0, 60.0)])
        .unwrap();
    let tol = ed
        .document()
        .image(b)
        .unwrap()
        .reference(r2)
        .unwrap()
        .real_length()
        .unwrap()
        .tolerance();
    assert!(tol > 0.0);

    // Desde una imagen sin calibrar no se puede.
    let c = ed.add_image("c", vec![1u8], 10, 10).unwrap();
    let mc = distance(&mut ed, c, p(0.0, 0.0), p(1.0, 0.0));
    assert_eq!(
        ed.transfer_scale(c, mc, b, vec![p(0.0, 0.0), p(1.0, 0.0)]),
        Err(DomainError::NotCalibrated)
    );
}

#[test]
fn custom_units_and_display_unit() {
    let (mut ed, img) = editor_with_image();
    ed.set_marking_error(0.0).unwrap();
    let heads = ed
        .add_custom_unit(img, "cabezas", p(0.0, 0.0), p(0.0, 40.0))
        .unwrap();
    let m = distance(&mut ed, img, p(0.0, 0.0), p(0.0, 300.0));
    ed.set_display_unit(img, Unit::Custom(heads)).unwrap();
    assert_eq!(
        ed.document().evaluate(img, m).unwrap().to_string(),
        "7,50 cabezas"
    );

    ed.remove_custom_unit(img, heads).unwrap();
    assert_eq!(
        ed.document().evaluate(img, m).unwrap().to_string(),
        "300,0 px"
    );
    ed.undo().unwrap();
    assert_eq!(
        ed.document().evaluate(img, m).unwrap().to_string(),
        "7,50 cabezas"
    );

    assert_eq!(
        ed.set_display_unit(img, Unit::Custom(UnitId::from_raw(999))),
        Err(DomainError::UnknownUnit(UnitId::from_raw(999)))
    );
    assert_eq!(
        ed.add_custom_unit(img, "nada", p(1.0, 1.0), p(1.0, 1.0)),
        Err(DomainError::ZeroLength)
    );
}

#[test]
fn ratio_measurements_are_validated() {
    let (mut ed, img) = editor_with_image();
    let a = distance(&mut ed, img, p(0.0, 0.0), p(0.0, 50.0));
    let b = distance(&mut ed, img, p(0.0, 0.0), p(0.0, 100.0));
    let r = ed.add_measurement(img, Shape::ratio(a, b)).unwrap();
    let Reading::Ratio(v) = ed.document().evaluate(img, r).unwrap() else {
        panic!()
    };
    assert!((v.value - 0.5).abs() < 1e-12);
    assert_eq!(
        ed.document()
            .image(img)
            .unwrap()
            .measurement(r)
            .unwrap()
            .name(),
        "Proporción 1"
    );

    assert_eq!(
        ed.add_measurement(img, Shape::ratio(r, b)),
        Err(DomainError::NestedRatio)
    );
    let ghost = MeasurementId::from_raw(999);
    assert_eq!(
        ed.add_measurement(img, Shape::ratio(a, ghost)),
        Err(DomainError::UnknownMeasurement(ghost))
    );
    assert_eq!(
        ed.set_shape(img, r, Shape::ratio(r, a)),
        Err(DomainError::NestedRatio)
    );

    // Borrar una medida usada deja la proporción pendiente hasta deshacer.
    ed.remove_measurement(img, b).unwrap();
    assert_eq!(
        ed.document().evaluate(img, r),
        Err(DomainError::MissingReference(b))
    );
    ed.undo().unwrap();
    assert!(ed.document().evaluate(img, r).is_ok());
}

// ---------------------------------------------------------------------------
// Propiedad (añadida por la verificación): secuencias aleatorias deterministas
// de operaciones. Tras cada paso: deshacer devuelve exactamente el estado
// anterior y rehacer el siguiente; el indicador de modificado sigue al punto
// de guardado; el documento cumple sus invariantes (ids únicos y menores que
// el contador); todas las lecturas son finitas; y la ida y vuelta por `.lum`
// no pierde nada.

use crate::domain::presets::PRESETS;
use crate::domain::{ReferenceImage, ToolInput};

struct Lcg(u64);

impl Lcg {
    fn next(&mut self) -> u64 {
        self.0 = self
            .0
            .wrapping_mul(6_364_136_223_846_793_005)
            .wrapping_add(1_442_695_040_888_963_407);
        self.0 >> 33
    }

    fn below(&mut self, n: usize) -> usize {
        if n == 0 {
            0
        } else {
            (self.next() % n as u64) as usize
        }
    }

    fn chance(&mut self, percent: u64) -> bool {
        self.next() % 100 < percent
    }

    fn coord(&mut self) -> f64 {
        (self.next() % 4000) as f64 / 4.0 - 100.0
    }

    fn point(&mut self) -> Point {
        p(self.coord(), self.coord())
    }

    fn pick<T: Copy>(&mut self, items: &[T]) -> Option<T> {
        if items.is_empty() {
            None
        } else {
            Some(items[self.below(items.len())])
        }
    }
}

/// Todo lo observable del documento salvo el contador de ids, que a
/// propósito no retrocede al deshacer (los ids no se reutilizan).
type Content = (Vec<ReferenceImage>, u64);

fn content(doc: &Document) -> Content {
    (doc.images().to_vec(), doc.marking_error_px().to_bits())
}

fn images_of(ed: &Editor) -> Vec<ImageId> {
    ed.document().images().iter().map(|i| i.id()).collect()
}

fn measurements_of(ed: &Editor) -> Vec<(ImageId, MeasurementId, usize)> {
    ed.document()
        .images()
        .iter()
        .flat_map(|i| {
            i.measurements()
                .iter()
                .map(move |m| (i.id(), m.id(), m.shape().points().len()))
        })
        .collect()
}

fn references_of(ed: &Editor) -> Vec<(ImageId, ReferenceId, usize)> {
    ed.document()
        .images()
        .iter()
        .flat_map(|i| {
            i.references()
                .iter()
                .map(move |r| (i.id(), r.id(), r.points().len()))
        })
        .collect()
}

fn units_of(ed: &Editor) -> Vec<(ImageId, UnitId)> {
    ed.document()
        .images()
        .iter()
        .flat_map(|i| i.custom_units().iter().map(move |u| (i.id(), u.id())))
        .collect()
}

fn random_shape(rng: &mut Lcg) -> Shape {
    let kinds = [
        ToolKind::Distance,
        ToolKind::Polyline,
        ToolKind::Angle,
        ToolKind::Height,
        ToolKind::Width,
        ToolKind::Rectangle,
        ToolKind::HeadRuler,
        ToolKind::Sheet,
        ToolKind::Girth,
    ];
    let kind = rng.pick(&kinds).unwrap();
    let ToolInput::Points { min, max } = kind.input() else {
        // Ficha: los obligatorios y cada opcional con probabilidad ½.
        let mut points: Vec<(Landmark, Point)> = Vec::new();
        for l in Landmark::ALL {
            if l.is_required() || rng.chance(50) {
                points.push((l, rng.point()));
            }
        }
        return Shape::sheet(&points).unwrap();
    };
    let n = min + rng.below((max - min).min(4) + 1);
    Shape::from_points(kind, (0..n).map(|_| rng.point()).collect()).unwrap()
}

fn random_length(rng: &mut Lcg) -> RealLength {
    let value = 1.0 + rng.below(3000) as f64 / 10.0;
    let tolerance = if rng.chance(50) {
        0.0
    } else {
        value * rng.below(20) as f64 / 100.0
    };
    let unit = rng.pick(&LengthUnit::ALL).unwrap();
    RealLength::with_tolerance(value, tolerance, unit).unwrap()
}

fn random_path(rng: &mut Lcg) -> Vec<Point> {
    (0..2 + rng.below(3)).map(|_| rng.point()).collect()
}

struct Model {
    undo: Vec<(Content, u64)>,
    redo: Vec<(Content, u64)>,
    token: u64,
    next_token: u64,
    saved: Option<u64>,
}

impl Model {
    fn fresh(&mut self) -> u64 {
        let t = self.next_token;
        self.next_token += 1;
        t
    }
}

enum Step {
    Mutation {
        result: Result<(), DomainError>,
        drag: bool,
    },
    Undo,
    Redo,
    Save,
    /// `Editor::undo_action(rev)`; `can` y `cur` se leen justo antes.
    UndoAction {
        rev: u64,
        effect: Option<Effect>,
        can: bool,
        cur: u64,
        result: Result<bool, DomainError>,
    },
}

/// Alta o baja de un único elemento entero (lo único que `undo_action`
/// admite fuera de orden), deducida comparando el documento antes y después.
#[derive(Debug, Clone, Copy, PartialEq)]
enum Effect {
    AddedImage(ImageId),
    RemovedImage(ImageId),
    AddedMeasurement(ImageId, MeasurementId),
    RemovedMeasurement(ImageId, MeasurementId),
    AddedUnit(ImageId, UnitId),
    RemovedUnit(ImageId, UnitId),
}

fn one_diff<T: Copy + PartialEq>(before: &[T], after: &[T]) -> Option<(bool, T)> {
    let added: Vec<T> = after
        .iter()
        .copied()
        .filter(|x| !before.contains(x))
        .collect();
    let removed: Vec<T> = before
        .iter()
        .copied()
        .filter(|x| !after.contains(x))
        .collect();
    match (added.as_slice(), removed.as_slice()) {
        ([x], []) => Some((true, *x)),
        ([], [x]) => Some((false, *x)),
        _ => None,
    }
}

fn classify(before: &Document, after: &Document) -> Option<Effect> {
    // Solo si es exactamente eso: un grupo que además cambió otras cosas no
    // es un alta o baja simple.
    let e = classify_loose(before, after)?;
    let simple = match e {
        Effect::AddedImage(_) | Effect::AddedMeasurement(..) | Effect::AddedUnit(..) => {
            strip(after, e) == content(before)
        }
        _ => strip(before, e) == content(after),
    };
    simple.then_some(e)
}

fn classify_loose(before: &Document, after: &Document) -> Option<Effect> {
    let imgs = |d: &Document| d.images().iter().map(|i| i.id()).collect::<Vec<_>>();
    let meas = |d: &Document| {
        d.images()
            .iter()
            .flat_map(|i| i.measurements().iter().map(move |m| (i.id(), m.id())))
            .collect::<Vec<_>>()
    };
    let units = |d: &Document| {
        d.images()
            .iter()
            .flat_map(|i| i.custom_units().iter().map(move |u| (i.id(), u.id())))
            .collect::<Vec<_>>()
    };
    let (ib, ia) = (imgs(before), imgs(after));
    if ib != ia {
        return match one_diff(&ib, &ia)? {
            (true, i) => Some(Effect::AddedImage(i)),
            (false, i) => Some(Effect::RemovedImage(i)),
        };
    }
    let (mb, ma) = (meas(before), meas(after));
    if mb != ma {
        return match one_diff(&mb, &ma)? {
            (true, (i, m)) => Some(Effect::AddedMeasurement(i, m)),
            (false, (i, m)) => Some(Effect::RemovedMeasurement(i, m)),
        };
    }
    match one_diff(&units(before), &units(after))? {
        (true, (i, u)) => Some(Effect::AddedUnit(i, u)),
        (false, (i, u)) => Some(Effect::RemovedUnit(i, u)),
    }
}

/// Contenido de `doc` sin el elemento al que se refiere `effect`.
fn strip(doc: &Document, effect: Effect) -> Content {
    let mut d = doc.clone();
    match effect {
        Effect::AddedImage(i) | Effect::RemovedImage(i) => {
            d.remove_image(i).expect("la imagen debería existir");
        }
        Effect::AddedMeasurement(i, m) | Effect::RemovedMeasurement(i, m) => {
            d.image_mut(i)
                .unwrap()
                .remove_measurement(m)
                .expect("la medida debería existir");
        }
        Effect::AddedUnit(i, u) | Effect::RemovedUnit(i, u) => {
            d.image_mut(i)
                .unwrap()
                .remove_unit(u)
                .expect("la unidad debería existir");
        }
    }
    content(&d)
}

fn check_invariants(ed: &Editor, model: &Model, ctx: &str) {
    assert_eq!(ed.can_undo(), !model.undo.is_empty(), "{ctx}: can_undo");
    assert_eq!(ed.can_redo(), !model.redo.is_empty(), "{ctx}: can_redo");
    assert_eq!(
        ed.is_modified(),
        model.saved != Some(model.token),
        "{ctx}: indicador de modificado"
    );
    let doc = ed.document();
    if let Err(e) = Document::restore(doc.next_id(), doc.marking_error_px(), doc.images().to_vec())
    {
        panic!("{ctx}: el documento incumple sus invariantes: {e}");
    }
    for img in doc.images() {
        if let Some(Calibration::Uniform(s)) = doc.calibration(img.id()) {
            assert!(
                s.meters_per_pixel().is_finite() && s.meters_per_pixel() > 0.0,
                "{ctx}: escala {s:?}"
            );
            assert!(s.relative_uncertainty().is_finite(), "{ctx}: {s:?}");
            assert!(s.discrepancy().is_finite(), "{ctx}: {s:?}");
        }
        for m in img.measurements() {
            let Ok(reading) = doc.evaluate(img.id(), m.id()) else {
                continue;
            };
            let finite = match reading {
                Reading::Length(q) => q.value.is_finite() && q.margin.is_finite(),
                Reading::Ellipse {
                    x,
                    y,
                    perimeter,
                    area,
                } => [x, y, perimeter, area]
                    .iter()
                    .all(|q| q.value.is_finite() && q.margin.is_finite()),
                Reading::Division { total, step, .. } => [total, step]
                    .iter()
                    .all(|q| q.value.is_finite() && q.margin.is_finite()),
                Reading::Angle(e) | Reading::Ratio(e) => {
                    e.value.is_finite() && e.margin.is_finite()
                }
                Reading::Rectangle {
                    width,
                    height,
                    area,
                } => [width, height, area]
                    .iter()
                    .all(|q| q.value.is_finite() && q.margin.is_finite()),
                Reading::HeadRuler {
                    heads,
                    stature,
                    head,
                } => {
                    heads.value.is_finite()
                        && heads.margin.is_finite()
                        && [stature, head]
                            .iter()
                            .all(|q| q.value.is_finite() && q.margin.is_finite())
                }
                Reading::Girth(g) => {
                    assert!(
                        g.perimeter.value > 0.0 && g.perimeter.margin > 0.0,
                        "{ctx}: contorno sin perímetro o sin margen del modelo {g:?}"
                    );
                    [g.perimeter, g.width, g.depth]
                        .iter()
                        .all(|q| q.value.is_finite() && q.margin.is_finite())
                }
                Reading::Sheet(s) => {
                    check_sheet_extras(&s, ctx);
                    s.rows().iter().all(|(_, v)| match v {
                        None => true,
                        Some(SheetValue::Length(q)) => q.value.is_finite() && q.margin.is_finite(),
                        Some(SheetValue::Number(e)) => e.value.is_finite() && e.margin.is_finite(),
                    })
                }
            };
            assert!(finite, "{ctx}: lectura no finita {reading:?}");
            let _ = reading.to_string();
        }
    }
}

/// Altura total = estatura + extras válidos (hay total si y solo si hay
/// algún extra); extras no negativos; la altura total es al menos la
/// estatura.
fn check_sheet_extras(s: &SheetReading, ctx: &str) {
    let top = s.top_extra.map_or(0.0, |q| q.value);
    let bottom = s.bottom_extra.map_or(0.0, |q| q.value);
    assert!(top >= 0.0 && bottom >= 0.0, "{ctx}: extra negativo {s:?}");
    match s.total_height {
        None => assert!(
            s.top_extra.is_none() && s.bottom_extra.is_none(),
            "{ctx}: extras sin altura total {s:?}"
        ),
        Some(total) => {
            assert!(
                s.top_extra.is_some() || s.bottom_extra.is_some(),
                "{ctx}: altura total sin extras {s:?}"
            );
            let sum = s.stature.value + top + bottom;
            let tol = 1e-6 * (1.0 + total.value.abs() + sum.abs());
            assert!(
                (total.value - sum).abs() <= tol,
                "{ctx}: altura total {} ≠ {sum}",
                total.value
            );
            assert!(total.margin >= 0.0, "{ctx}: margen {s:?}");
        }
    }
}

/// Arrastres fusionados dentro de grupos en las sesiones aleatorias.
const GROUP_DRAGS: bool = true;

fn run_random_session(seed: u64, steps: usize) -> [usize; 3] {
    // Cobertura: deshacer fuera de orden logrados, grupos aplicados y fallidos.
    let mut stats = [0usize; 3];
    let store = MemStore::default();
    let mut rng = Lcg(seed);
    let mut ed = Editor::with_history_limit(usize::MAX);
    let mut model = Model {
        undo: Vec::new(),
        redo: Vec::new(),
        token: 0,
        next_token: 1,
        saved: Some(0),
    };
    let mut drag: Option<(ImageId, MeasurementId, usize)> = None;
    let mut ref_drag: Option<(ImageId, ReferenceId, usize)> = None;
    let bogus_image = ImageId::from_raw(u64::MAX - 1);
    // Revisiones tras cada acción registrada (con su efecto si es un alta o
    // baja simple), para probar `undo_action` sobre acciones viejas.
    let mut actions: Vec<(u64, Option<Effect>)> = Vec::new();

    for step in 0..steps {
        let ctx = format!("semilla {seed}, paso {step}");
        let before_doc = ed.document().clone();
        let before = content(&before_doc);
        let len_before = ed.history().undo_len();
        let rev_before = ed.revision();
        let image = rng.pick(&images_of(&ed)).unwrap_or(bogus_image);

        let outcome = match rng.below(38) {
            0 | 1 => Step::Mutation {
                result: ed
                    .add_image(
                        format!("img{}", rng.below(4)),
                        vec![rng.below(256) as u8; 1 + rng.below(16)],
                        1 + rng.below(3000) as u32,
                        1 + rng.below(3000) as u32,
                    )
                    .map(drop),
                drag: false,
            },
            2 => Step::Mutation {
                result: ed.remove_image(image),
                drag: false,
            },
            3 => {
                let name = rng.pick(&["a", "b", " a ", "   "]).unwrap();
                Step::Mutation {
                    result: ed.rename_image(image, name),
                    drag: false,
                }
            }
            4 => {
                let unit = match rng.below(3) {
                    0 => Unit::Pixel,
                    1 => Unit::Length(rng.pick(&LengthUnit::ALL).unwrap()),
                    _ => {
                        let units: Vec<UnitId> = units_of(&ed)
                            .into_iter()
                            .filter(|u| u.0 == image)
                            .map(|u| u.1)
                            .collect();
                        Unit::Custom(rng.pick(&units).unwrap_or(UnitId::from_raw(424_242)))
                    }
                };
                Step::Mutation {
                    result: ed.set_display_unit(image, unit),
                    drag: false,
                }
            }
            5 | 6 => {
                let source = if rng.chance(50) {
                    ReferenceSource::CharacterHeight
                } else {
                    ReferenceSource::Object {
                        name: "puerta".into(),
                    }
                };
                let path = random_path(&mut rng);
                let length = random_length(&mut rng);
                Step::Mutation {
                    result: ed.add_reference(image, source, path, length).map(drop),
                    drag: false,
                }
            }
            7 => {
                let preset = rng.pick(&PRESETS.iter().collect::<Vec<_>>()).unwrap();
                let stature = rng.chance(50).then(|| random_length(&mut rng));
                let path = random_path(&mut rng);
                Step::Mutation {
                    result: ed
                        .add_preset_reference(image, preset, path, stature)
                        .map(drop),
                    drag: false,
                }
            }
            8 | 9 => {
                let target = match ref_drag {
                    Some(t) if rng.chance(70) => Some(t),
                    _ => rng
                        .pick(&references_of(&ed))
                        .map(|(i, r, n)| (i, r, rng.below(n))),
                };
                ref_drag = target;
                let Some((i, r, idx)) = target else {
                    continue;
                };
                Step::Mutation {
                    result: ed.move_reference_point(i, r, idx, rng.point()),
                    drag: true,
                }
            }
            10 => {
                let Some((i, r, _)) = rng.pick(&references_of(&ed)) else {
                    continue;
                };
                let length = random_length(&mut rng);
                Step::Mutation {
                    result: ed.set_reference_length(i, r, length),
                    drag: false,
                }
            }
            11 => {
                let Some((i, r, _)) = rng.pick(&references_of(&ed)) else {
                    continue;
                };
                Step::Mutation {
                    result: ed.remove_reference(i, r),
                    drag: false,
                }
            }
            12 => Step::Mutation {
                result: ed.clear_calibration(image),
                drag: false,
            },
            13 => {
                let (a, b) = (rng.point(), rng.point());
                Step::Mutation {
                    result: ed.add_custom_unit(image, "cabezas", a, b).map(drop),
                    drag: false,
                }
            }
            14 => {
                let Some((i, u)) = rng.pick(&units_of(&ed)) else {
                    continue;
                };
                Step::Mutation {
                    result: ed.remove_custom_unit(i, u),
                    drag: false,
                }
            }
            15 | 16 => {
                let shape = random_shape(&mut rng);
                Step::Mutation {
                    result: ed.add_measurement(image, shape).map(drop),
                    drag: false,
                }
            }
            17 => {
                let ms = measurements_of(&ed);
                let (Some(a), Some(b)) = (rng.pick(&ms), rng.pick(&ms)) else {
                    continue;
                };
                Step::Mutation {
                    result: ed.add_measurement(image, Shape::ratio(a.1, b.1)).map(drop),
                    drag: false,
                }
            }
            18..=20 => {
                let target = match drag {
                    Some(t) if rng.chance(70) => Some(t),
                    _ => rng
                        .pick(&measurements_of(&ed))
                        .map(|(i, m, n)| (i, m, rng.below(n.max(1)))),
                };
                drag = target;
                let Some((i, m, idx)) = target else {
                    continue;
                };
                Step::Mutation {
                    result: ed.move_point(i, m, idx, rng.point()),
                    drag: true,
                }
            }
            21 => {
                ed.finish_gesture();
                Step::Mutation {
                    result: Ok(()),
                    drag: false,
                }
            }
            22 => {
                let Some((i, m, _)) = rng.pick(&measurements_of(&ed)) else {
                    continue;
                };
                let name = rng.pick(&["Pierna", "Brazo", " Pierna "]).unwrap();
                Step::Mutation {
                    result: ed.rename_measurement(i, m, name),
                    drag: false,
                }
            }
            23 => {
                let ms = measurements_of(&ed);
                let Some((i, m, _)) = rng.pick(&ms) else {
                    continue;
                };
                let shape = if rng.chance(20) {
                    let (a, b) = (rng.pick(&ms).unwrap(), rng.pick(&ms).unwrap());
                    Shape::ratio(a.1, b.1)
                } else {
                    random_shape(&mut rng)
                };
                Step::Mutation {
                    result: ed.set_shape(i, m, shape),
                    drag: false,
                }
            }
            24 => {
                let Some((i, m, _)) = rng.pick(&measurements_of(&ed)) else {
                    continue;
                };
                Step::Mutation {
                    result: ed.remove_measurement(i, m),
                    drag: false,
                }
            }
            25 => {
                let px = rng.pick(&[0.0, 0.5, 1.5, 3.0]).unwrap();
                Step::Mutation {
                    result: ed.set_marking_error(px),
                    drag: false,
                }
            }
            26 => {
                let Some((from, m, _)) = rng.pick(&measurements_of(&ed)) else {
                    continue;
                };
                let path = random_path(&mut rng);
                Step::Mutation {
                    result: ed.transfer_scale(from, m, image, path).map(drop),
                    drag: false,
                }
            }
            34 => {
                // Zona de un contorno (o de cualquier medida: falla si no
                // lo es).
                let Some((i, m, _)) = rng.pick(&measurements_of(&ed)) else {
                    continue;
                };
                let zone = rng.pick(&GirthZone::ALL).unwrap();
                Step::Mutation {
                    result: ed.set_girth_zone(i, m, zone),
                    drag: false,
                }
            }
            35 => {
                // Enlace de profundidad con cualquier medida (válida o no) o
                // desenlace.
                let ms = measurements_of(&ed);
                let Some((i, m, _)) = rng.pick(&ms) else {
                    continue;
                };
                let depth = if rng.chance(25) {
                    None
                } else {
                    rng.pick(&ms).map(|d| d.1)
                };
                Step::Mutation {
                    result: ed.set_girth_depth(i, m, depth),
                    drag: false,
                }
            }
            27..=29 => Step::Undo,
            30 => Step::Redo,
            31 => Step::Save,
            32 | 33 => {
                // Varias operaciones en un grupo; a veces falla al final (o a
                // mitad, si una operación aleatoria no es válida).
                let fail_at_end = rng.chance(25);
                let n_ops = 1 + rng.below(4);
                let rng = &mut rng;
                let result = ed.group(|ed| {
                    for _ in 0..n_ops {
                        let image = rng.pick(&images_of(ed)).unwrap_or(bogus_image);
                        let op = rng.below(7);
                        // Ver `failed_group_with_merged_drag_keeps_redo`
                        // (`GROUP_DRAGS` permite desactivar los arrastres
                        // dentro de grupos para aislar un fallo).
                        let op = if op == 3 && !GROUP_DRAGS { 0 } else { op };
                        match op {
                            0 => {
                                ed.add_measurement(image, random_shape(rng))?;
                            }
                            1 => {
                                if let Some((i, m, _)) = rng.pick(&measurements_of(ed)) {
                                    ed.remove_measurement(i, m)?;
                                }
                            }
                            2 => {
                                if let Some((i, m, _)) = rng.pick(&measurements_of(ed)) {
                                    let name = rng.pick(&["G1", "G2"]).unwrap();
                                    ed.rename_measurement(i, m, name)?;
                                }
                            }
                            3 => {
                                // Dos movimientos del mismo punto: el segundo
                                // se fusiona (`touch`) dentro del grupo.
                                if let Some((i, m, n)) = rng.pick(&measurements_of(ed)) {
                                    let idx = rng.below(n.max(1));
                                    ed.move_point(i, m, idx, rng.point())?;
                                    ed.move_point(i, m, idx, rng.point())?;
                                }
                            }
                            4 => {
                                let u = ed.add_custom_unit(image, "g", rng.point(), rng.point())?;
                                ed.set_display_unit(image, Unit::Custom(u))?;
                            }
                            5 => ed.remove_image(image)?,
                            _ => {
                                ed.add_image("g", vec![1u8; 4], 10, 10)?;
                            }
                        }
                    }
                    if fail_at_end {
                        ed.remove_image(bogus_image)?;
                    }
                    Ok(())
                });
                stats[if result.is_ok() { 1 } else { 2 }] += 1;
                Step::Mutation {
                    result,
                    drag: false,
                }
            }
            _ => {
                let cur = ed.revision();
                let (rev, effect) = if actions.is_empty() || rng.chance(30) {
                    (cur, None)
                } else {
                    actions[rng.below(actions.len())]
                };
                let can = ed.can_undo_action(rev);
                let result = ed.undo_action(rev);
                Step::UndoAction {
                    rev,
                    effect,
                    can,
                    cur,
                    result,
                }
            }
        };

        match outcome {
            Step::Mutation { result, drag } => {
                let len_after = ed.history().undo_len();
                let after = content(ed.document());
                if len_after == len_before + 1 {
                    assert!(result.is_ok(), "{ctx}: entrada de deshacer tras un error");
                    model.undo.push((before, model.token));
                    model.redo.clear();
                    model.token = model.fresh();
                    actions.push((ed.revision(), classify(&before_doc, ed.document())));
                } else {
                    assert_eq!(len_after, len_before, "{ctx}: historial inesperado");
                    if drag && result.is_ok() {
                        // Arrastre fusionado: misma entrada, estado nuevo.
                        model.redo.clear();
                        model.token = model.fresh();
                    } else {
                        assert!(
                            after == before,
                            "{ctx}: cambio sin entrada de deshacer ({result:?})"
                        );
                        assert_eq!(
                            ed.revision(),
                            rev_before,
                            "{ctx}: la revisión cambió sin cambio ({result:?})"
                        );
                    }
                }
            }
            Step::UndoAction {
                rev,
                effect,
                can,
                cur,
                result,
            } => {
                let after = content(ed.document());
                let len_after = ed.history().undo_len();
                if !can {
                    assert_eq!(result, Ok(false), "{ctx}: undo_action sin poder");
                    assert!(after == before, "{ctx}: undo_action rechazado cambió algo");
                    assert_eq!(len_after, len_before, "{ctx}");
                    assert_eq!(ed.revision(), cur, "{ctx}");
                } else if rev == cur {
                    assert_eq!(result, Ok(true), "{ctx}: undo_action de la última");
                    let (snapshot, token) = model
                        .undo
                        .pop()
                        .unwrap_or_else(|| panic!("{ctx}: se pudo deshacer sin historial"));
                    assert!(after == snapshot, "{ctx}: no equivale a deshacer");
                    model.redo.push((before, model.token));
                    model.token = token;
                } else {
                    assert_eq!(
                        result,
                        Ok(true),
                        "{ctx}: can_undo_action dijo que sí y undo_action no ({effect:?})"
                    );
                    assert_eq!(len_after, len_before + 1, "{ctx}: no es una entrada nueva");
                    assert!(
                        !ed.can_undo_action(rev),
                        "{ctx}: la misma acción se puede deshacer dos veces"
                    );
                    if let Some(e) = effect {
                        let now = ed.document();
                        let ok = match e {
                            // La acción quitó algo: ahora vuelve a estar y lo
                            // demás no cambia.
                            Effect::RemovedImage(_)
                            | Effect::RemovedMeasurement(..)
                            | Effect::RemovedUnit(..) => strip(now, e) == before,
                            Effect::AddedImage(_)
                            | Effect::AddedMeasurement(..)
                            | Effect::AddedUnit(..) => strip(&before_doc, e) == after,
                        };
                        assert!(ok, "{ctx}: undo_action de {e:?} tocó otras cosas");
                    }
                    model.undo.push((before, model.token));
                    model.redo.clear();
                    model.token = model.fresh();
                    actions.push((ed.revision(), classify(&before_doc, ed.document())));
                    stats[0] += 1;
                }
            }
            Step::Undo => {
                let r = ed.undo();
                match model.undo.pop() {
                    None => assert_eq!(r, Ok(false), "{ctx}"),
                    Some((snapshot, token)) => {
                        assert_eq!(r, Ok(true), "{ctx}: deshacer falló");
                        assert!(
                            content(ed.document()) == snapshot,
                            "{ctx}: deshacer no restaura el estado anterior"
                        );
                        model.redo.push((before, model.token));
                        model.token = token;
                    }
                }
            }
            Step::Redo => {
                let r = ed.redo();
                match model.redo.pop() {
                    None => assert_eq!(r, Ok(false), "{ctx}"),
                    Some((snapshot, token)) => {
                        assert_eq!(r, Ok(true), "{ctx}: rehacer falló");
                        assert!(
                            content(ed.document()) == snapshot,
                            "{ctx}: rehacer no restaura el estado siguiente"
                        );
                        model.undo.push((before, model.token));
                        model.token = token;
                    }
                }
            }
            Step::Save => {
                ed.save_as(&store, "p.lum").unwrap();
                model.saved = Some(model.token);
                let bytes = crate::adapters::lum::write(Vec::new(), ed.document()).unwrap();
                let back = crate::adapters::lum::read(&bytes[..], bytes.len() as u64)
                    .unwrap_or_else(|e| panic!("{ctx}: no se reabre lo guardado: {e}"));
                assert!(
                    back == *ed.document(),
                    "{ctx}: la ida y vuelta pierde datos"
                );
            }
        }
        check_invariants(&ed, &model, &ctx);
    }

    // Deshacer todo vuelve al documento vacío; rehacer todo llega al estado
    // más lejano de la pila de rehacer (o al actual si está vacía).
    let furthest = model
        .redo
        .first()
        .map(|(c, _)| c.clone())
        .unwrap_or_else(|| content(ed.document()));
    while ed.undo().unwrap() {}
    assert!(ed.document().images().is_empty(), "semilla {seed}");
    while ed.redo().unwrap() {}
    assert!(
        content(ed.document()) == furthest,
        "semilla {seed}: rehacer todo"
    );
    stats
}

#[test]
fn random_sessions_undo_redo_exactly() {
    let mut total = [0usize; 3];
    for seed in 0..60 {
        let s = run_random_session(seed, 400);
        for (t, v) in total.iter_mut().zip(s) {
            *t += v;
        }
    }
    // Que las sesiones de verdad ejercitan `undo_action` fuera de orden y
    // grupos que se aplican y que fallan.
    assert!(
        total.iter().all(|&n| n >= 20),
        "cobertura insuficiente: {total:?}"
    );
    eprintln!("undo_action fuera de orden, grupos ok, grupos fallidos: {total:?}");
}

/// Con historial acotado el recorte no rompe deshacer/rehacer ni el
/// indicador de modificado.
#[test]
fn bounded_history_with_drags_and_save() {
    let store = MemStore::default();
    let mut ed = Editor::with_history_limit(2);
    let img = ed.add_image("a", vec![1u8], 10, 10).unwrap();
    let m = distance(&mut ed, img, p(0.0, 0.0), p(1.0, 0.0));
    ed.save_as(&store, "x.lum").unwrap();
    for x in 2..6 {
        ed.move_point(img, m, 1, p(x as f64, 0.0)).unwrap();
    }
    ed.finish_gesture();
    ed.rename_measurement(img, m, "uno").unwrap();
    ed.rename_measurement(img, m, "dos").unwrap();
    assert!(ed.undo().unwrap());
    assert!(ed.undo().unwrap());
    assert!(!ed.undo().unwrap());
    // El punto de guardado ya no es alcanzable.
    assert!(ed.is_modified());
    assert_eq!(
        ed.document()
            .image(img)
            .unwrap()
            .measurement(m)
            .unwrap()
            .shape()
            .points()[1],
        p(5.0, 0.0)
    );
    assert!(ed.redo().unwrap());
    assert!(ed.redo().unwrap());
    assert!(!ed.redo().unwrap());
}

/// Los ids no se reutilizan tras deshacer: rehacer tras una operación nueva
/// es imposible (la pila se vacía) y el nuevo elemento recibe un id nuevo.
#[test]
fn ids_are_never_reused_after_undo() {
    let (mut ed, img) = editor_with_image();
    let a = distance(&mut ed, img, p(0.0, 0.0), p(1.0, 0.0));
    ed.undo().unwrap();
    let b = distance(&mut ed, img, p(0.0, 0.0), p(2.0, 0.0));
    assert_ne!(a, b);
    assert!(!ed.can_redo());
}

/// Una proporción puede quedar anidada si después se cambia la forma de una
/// de sus medidas a proporción con `set_shape`: el estado se detecta al
/// evaluar (sin recursión infinita).
#[test]
fn ratio_input_turned_into_ratio_is_reported_not_recursed() {
    let (mut ed, img) = editor_with_image();
    let a = distance(&mut ed, img, p(0.0, 0.0), p(0.0, 50.0));
    let b = distance(&mut ed, img, p(0.0, 0.0), p(0.0, 100.0));
    let c = distance(&mut ed, img, p(0.0, 0.0), p(0.0, 10.0));
    let r = ed.add_measurement(img, Shape::ratio(a, b)).unwrap();
    // `a` pasa a ser una proporción: se acepta (sus entradas no lo son).
    ed.set_shape(img, a, Shape::ratio(b, c)).unwrap();
    assert_eq!(
        ed.document().evaluate(img, r),
        Err(DomainError::NestedRatio)
    );
    // Cerrar un ciclo sí se rechaza.
    assert_eq!(
        ed.set_shape(img, b, Shape::ratio(a, c)),
        Err(DomainError::NestedRatio)
    );
}

#[test]
fn transfer_scale_to_the_same_image_is_rejected() {
    let (mut ed, a) = editor_with_image();
    ed.add_reference(
        a,
        ReferenceSource::CharacterHeight,
        vec![p(0.0, 0.0), p(0.0, 340.0)],
        cm(170.0),
    )
    .unwrap();
    let m = distance(&mut ed, a, p(0.0, 0.0), p(200.0, 0.0));
    let before = ed.document().image(a).unwrap().references().len();
    assert_eq!(
        ed.transfer_scale(a, m, a, vec![p(0.0, 0.0), p(0.0, 50.0)]),
        Err(DomainError::SameImage)
    );
    assert_eq!(ed.document().image(a).unwrap().references().len(), before);
}

#[test]
fn ratio_of_a_measurement_with_itself_is_exactly_one() {
    let (mut ed, img) = editor_with_image();
    let a = distance(&mut ed, img, p(0.0, 0.0), p(0.0, 50.0));
    let r = ed.add_measurement(img, Shape::ratio(a, a)).unwrap();
    let Reading::Ratio(v) = ed.document().evaluate(img, r).unwrap() else {
        panic!()
    };
    assert_eq!(v.value, 1.0);
    assert_eq!(v.margin, 0.0);

    let zero = distance(&mut ed, img, p(3.0, 3.0), p(3.0, 3.0));
    let rz = ed.add_measurement(img, Shape::ratio(zero, zero)).unwrap();
    assert_eq!(
        ed.document().evaluate(img, rz),
        Err(DomainError::DivisionByZero)
    );
}

// ----- Grupos y deshacer una acción concreta -----

#[test]
fn group_is_a_single_undo_step() {
    let (mut ed, img) = editor_with_image();
    let before = ed.history().undo_len();
    let unit = ed
        .group(|ed| {
            let u = ed.add_custom_unit(img, "cabezas", p(0.0, 0.0), p(0.0, 50.0))?;
            ed.set_display_unit(img, Unit::Custom(u))?;
            Ok(u)
        })
        .unwrap();
    assert_eq!(ed.history().undo_len(), before + 1);
    assert_eq!(
        ed.document().image(img).unwrap().display_unit(),
        Unit::Custom(unit)
    );
    assert!(ed.undo().unwrap());
    let i = ed.document().image(img).unwrap();
    assert!(i.custom_units().is_empty());
    assert_eq!(i.display_unit(), Unit::Pixel);
    assert!(ed.redo().unwrap());
    let i = ed.document().image(img).unwrap();
    assert_eq!(i.custom_units().len(), 1);
    assert_eq!(i.display_unit(), Unit::Custom(unit));
}

#[test]
fn failed_group_leaves_document_and_history_untouched() {
    let (mut ed, img) = editor_with_image();
    let m = distance(&mut ed, img, p(0.0, 0.0), p(10.0, 0.0));
    let (revision, undo_len) = (ed.revision(), ed.history().undo_len());
    let content_before = content(ed.document());
    let result: Result<(), _> = ed.group(|ed| {
        ed.rename_measurement(img, m, "nuevo")?;
        ed.remove_image(ImageId::from_raw(999))
    });
    assert!(result.is_err());
    assert_eq!(content(ed.document()), content_before);
    assert_eq!(ed.revision(), revision);
    assert_eq!(ed.history().undo_len(), undo_len);
    // Un grupo vacío no crea entrada.
    ed.group(|_| Ok(())).unwrap();
    assert_eq!(ed.history().undo_len(), undo_len);
}

#[test]
fn undo_action_of_the_last_action_is_a_plain_undo() {
    let (mut ed, img) = editor_with_image();
    let m = distance(&mut ed, img, p(0.0, 0.0), p(10.0, 0.0));
    ed.remove_measurement(img, m).unwrap();
    let rev = ed.revision();
    assert!(ed.can_undo_action(rev));
    assert!(ed.undo_action(rev).unwrap());
    assert!(ed.document().image(img).unwrap().measurement(m).is_some());
    assert!(ed.can_redo(), "un deshacer normal deja rehacer");
    // Ya deshecha: el mismo aviso no puede deshacerla otra vez.
    assert!(!ed.can_undo_action(rev));
    assert!(!ed.undo_action(rev).unwrap());
    // Rehacer devuelve el mismo estado: vuelve a poder deshacerse.
    ed.redo().unwrap();
    assert_eq!(ed.revision(), rev);
    assert!(ed.can_undo_action(rev));
}

#[test]
fn undo_action_restores_an_earlier_removal_keeping_later_changes() {
    let (mut ed, img) = editor_with_image();
    let a = distance(&mut ed, img, p(0.0, 0.0), p(10.0, 0.0));
    ed.remove_measurement(img, a).unwrap();
    let rev = ed.revision();
    let b = distance(&mut ed, img, p(0.0, 5.0), p(10.0, 5.0));
    assert!(ed.can_undo_action(rev));
    assert!(ed.undo_action(rev).unwrap());
    let i = ed.document().image(img).unwrap();
    assert!(
        i.measurement(a).is_some(),
        "no se restauró la medida borrada"
    );
    assert!(i.measurement(b).is_some(), "se perdió la medida posterior");
    assert!(!ed.can_undo_action(rev), "ya no está borrada");
    // El historial sigue siendo lineal: Ctrl+Z quita A, luego B, y luego
    // vuelve a poner A (deshace el borrado original) sin duplicarla.
    ed.undo().unwrap();
    assert!(ed.document().image(img).unwrap().measurement(a).is_none());
    ed.undo().unwrap();
    assert!(ed.document().image(img).unwrap().measurement(b).is_none());
    ed.undo().unwrap();
    let i = ed.document().image(img).unwrap();
    assert_eq!(i.measurements().len(), 1);
    assert!(i.measurement(a).is_some());
}

#[test]
fn undo_action_refuses_value_changes_that_later_edits_would_lose() {
    let (mut ed, img) = editor_with_image();
    let r = ed
        .add_reference(
            img,
            ReferenceSource::CharacterHeight,
            vec![p(0.0, 0.0), p(0.0, 100.0)],
            cm(170.0),
        )
        .unwrap();
    ed.remove_reference(img, r).unwrap();
    let rev = ed.revision();
    distance(&mut ed, img, p(0.0, 0.0), p(10.0, 0.0));
    // Quitar una referencia sustituye la lista entera: no se deshace fuera
    // de orden.
    assert!(!ed.can_undo_action(rev));
    assert!(!ed.undo_action(rev).unwrap());
    assert!(ed.document().image(img).unwrap().references().is_empty());
}

// ----- Verificación: casos límite de `group` y `undo_action` -----

/// Un grupo que falla deja también el historial como estaba, aunque dentro
/// hubiera un arrastre fusionado: la pila de rehacer no debe perderse.
#[test]
fn failed_group_with_merged_drag_keeps_redo() {
    let (mut ed, img) = editor_with_image();
    let m = distance(&mut ed, img, p(0.0, 0.0), p(10.0, 0.0));
    ed.rename_measurement(img, m, "x").unwrap();
    ed.undo().unwrap();
    assert!(ed.can_redo());
    let r: Result<(), _> = ed.group(|ed| {
        ed.move_point(img, m, 1, p(20.0, 0.0))?;
        ed.move_point(img, m, 1, p(30.0, 0.0))?;
        ed.remove_image(ImageId::from_raw(999))
    });
    assert!(r.is_err());
    assert!(ed.can_redo(), "el grupo fallido vació la pila de rehacer");
}

/// Contrato de `group`: «si `f` falla, se deshace lo que hubiera aplicado».
/// Anidado y con el error del grupo interior capturado, no se cumple.
#[test]
fn nested_failed_group_reverts_its_own_changes() {
    let (mut ed, img) = editor_with_image();
    let m = distance(&mut ed, img, p(0.0, 0.0), p(10.0, 0.0));
    ed.group(|ed| {
        ed.rename_measurement(img, m, "fuera")?;
        let inner: Result<(), _> = ed.group(|ed| {
            ed.rename_measurement(img, m, "dentro")?;
            ed.remove_image(ImageId::from_raw(999))
        });
        assert!(inner.is_err());
        Ok(())
    })
    .unwrap();
    let name = ed
        .document()
        .image(img)
        .unwrap()
        .measurement(m)
        .unwrap()
        .name()
        .to_owned();
    assert_eq!(name, "fuera", "el grupo interior fallido dejó su cambio");
}

/// Deshacer dentro de un grupo deja un historial incoherente: el siguiente
/// Ctrl+Z falla y se tira el historial entero. Debería rechazarse.
#[test]
fn undo_inside_group_does_not_corrupt_history() {
    let mut ed = Editor::new();
    let img = ed.add_image("a", vec![1u8], 10, 10).unwrap();
    let _ = ed.group(|ed| {
        let shape = Shape::from_points(ToolKind::Distance, vec![p(0.0, 0.0), p(1.0, 0.0)])?;
        ed.add_measurement(img, shape)?;
        ed.undo()?; // quita la imagen (y la medida recién creada con ella)
        Ok(())
    });
    assert!(ed.undo().is_ok(), "el historial quedó incoherente");
}

/// Rehacer y `undo_action` dentro de un grupo también se rechazan con un
/// error tipado, sin tocar el historial.
#[test]
fn redo_and_undo_action_inside_group_are_refused() {
    use crate::domain::DomainError;
    let (mut ed, img) = editor_with_image();
    let m = distance(&mut ed, img, p(0.0, 0.0), p(10.0, 0.0));
    let rev = ed.revision();
    ed.rename_measurement(img, m, "x").unwrap();
    ed.undo().unwrap();
    let r = ed.group(|ed| {
        assert!(matches!(ed.redo(), Err(DomainError::GroupInProgress)));
        assert!(matches!(
            ed.undo_action(rev),
            Err(DomainError::GroupInProgress)
        ));
        Ok(())
    });
    assert!(r.is_ok());
    assert!(ed.can_redo());
    assert!(ed.redo().unwrap());
}

/// `undo_action` de un borrado de medida cuya imagen se quitó después: no
/// se puede; al recuperar la imagen (Ctrl+Z), sí, y no duplica nada.
#[test]
fn undo_action_of_measurement_removal_after_its_image_was_removed() {
    let (mut ed, img) = editor_with_image();
    let a = distance(&mut ed, img, p(0.0, 0.0), p(10.0, 0.0));
    ed.remove_measurement(img, a).unwrap();
    let rev = ed.revision();
    ed.remove_image(img).unwrap();
    assert!(!ed.can_undo_action(rev));
    assert!(!ed.undo_action(rev).unwrap());
    ed.undo().unwrap(); // vuelve la imagen, sin la medida
    assert!(ed.can_undo_action(rev), "es la última acción otra vez");
    assert!(ed.undo_action(rev).unwrap());
    assert_eq!(ed.document().image(img).unwrap().measurements().len(), 1);
}

/// Una proporción que dependía de la medida borrada vuelve a evaluarse al
/// restaurarla fuera de orden.
#[test]
fn undo_action_restores_measurement_used_by_a_ratio() {
    let (mut ed, img) = editor_with_image();
    let a = distance(&mut ed, img, p(0.0, 0.0), p(10.0, 0.0));
    let b = distance(&mut ed, img, p(0.0, 0.0), p(20.0, 0.0));
    let r = ed.add_measurement(img, Shape::ratio(a, b)).unwrap();
    ed.remove_measurement(img, a).unwrap();
    let rev = ed.revision();
    assert!(ed.document().evaluate(img, r).is_err());
    distance(&mut ed, img, p(5.0, 5.0), p(6.0, 6.0));
    assert!(ed.undo_action(rev).unwrap());
    assert!(ed.document().evaluate(img, r).is_ok());
}

/// Revisión recortada del historial: ya no se puede deshacer esa acción.
#[test]
fn undo_action_of_a_trimmed_revision_is_refused() {
    let mut ed = Editor::with_history_limit(2);
    let img = ed.add_image("a", vec![1u8], 10, 10).unwrap();
    let a = distance(&mut ed, img, p(0.0, 0.0), p(1.0, 0.0));
    ed.remove_measurement(img, a).unwrap();
    let rev = ed.revision();
    distance(&mut ed, img, p(0.0, 1.0), p(1.0, 1.0));
    assert!(ed.can_undo_action(rev));
    distance(&mut ed, img, p(0.0, 2.0), p(1.0, 2.0));
    // La entrada del borrado ya se recortó.
    assert!(!ed.can_undo_action(rev));
    assert!(!ed.undo_action(rev).unwrap());
}

/// Las revisiones se repiten entre documentos distintos: quien guarde una
/// revisión (el aviso de la UI) debe olvidarla al cambiar de documento.
#[test]
fn revisions_restart_in_each_document() {
    let mut a = Editor::new();
    let img = a.add_image("a", vec![1u8], 10, 10).unwrap();
    let rev = a.revision();
    let mut b = Editor::new();
    b.add_image("b", vec![1u8], 10, 10).unwrap();
    assert_eq!(b.revision(), rev);
    assert!(b.can_undo_action(rev), "otro documento acepta la revisión");
    let _ = img;
}
