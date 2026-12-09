//! Líneas guía a través del `Editor`: validación, nombres por defecto,
//! alta, movimiento (un arrastre = un paso), nombre, baja y suelo con
//! deshacer y rehacer, borrar el suelo o la imagen, `undo_action` fuera de
//! orden, niveles con márgenes hechos a mano, ajuste de puntos y tope.

use super::*;
use crate::domain::{Dimension, GuideLevel, LengthUnit, MAX_GUIDES};
use GuideOrientation::{Horizontal as H, Vertical as V};

fn p(x: f64, y: f64) -> Point {
    Point::new(x, y)
}

fn cm(v: f64) -> RealLength {
    RealLength::new(v, LengthUnit::Centimeter).unwrap()
}

const CM: Unit = Unit::Length(LengthUnit::Centimeter);

/// Editor con error de marcado `marking` y una imagen de 800×600 sin
/// calibrar.
fn editor(marking: f64) -> (Editor, ImageId) {
    let mut ed = Editor::new();
    ed.set_marking_error(marking).unwrap();
    let img = ed.add_image("a", vec![1, 2, 3], 800, 600).unwrap();
    (ed, img)
}

/// Calibra la imagen con una referencia exacta de 2 puntos: 400 px =
/// 200 cm (0,5 cm/px), y la muestra en cm.
fn calibrate(ed: &mut Editor, img: ImageId) {
    ed.add_reference(
        img,
        ReferenceSource::CharacterHeight,
        vec![p(0.0, 0.0), p(0.0, 400.0)],
        cm(200.0),
    )
    .unwrap();
    ed.set_display_unit(img, CM).unwrap();
}

fn guides(ed: &Editor, img: ImageId) -> Vec<(String, GuideOrientation, f64)> {
    ed.document()
        .image(img)
        .unwrap()
        .guides()
        .iter()
        .map(|g| (g.name().to_owned(), g.orientation(), g.position()))
        .collect()
}

fn ground(ed: &Editor, img: ImageId) -> Option<GuideId> {
    ed.document().image(img).unwrap().ground()
}

fn close(a: f64, b: f64) {
    assert!((a - b).abs() < 1e-9, "{a} frente a {b}");
}

#[test]
fn positions_are_validated_against_the_image() {
    let (mut ed, img) = editor(1.0);
    // Bordes incluidos: 0 ..= alto (horizontal), 0 ..= ancho (vertical).
    for (o, pos) in [(H, 0.0), (H, 600.0), (V, 0.0), (V, 800.0), (H, 12.5)] {
        ed.add_guide(img, o, pos).unwrap();
    }
    let rev = ed.revision();
    for (o, pos) in [
        (H, -0.1),
        (H, 600.5),
        (V, 800.01),
        (V, -1.0),
        (H, f64::NAN),
        (V, f64::INFINITY),
        (H, f64::NEG_INFINITY),
    ] {
        assert_eq!(
            ed.add_guide(img, o, pos),
            Err(DomainError::GuideOutsideImage),
            "{o:?} {pos}"
        );
    }
    // Una horizontal de 700 no cabe en 600 de alto, una vertical sí.
    assert!(ed.add_guide(img, H, 700.0).is_err());
    assert_eq!(ed.revision(), rev);
    ed.add_guide(img, V, 700.0).unwrap();
    // Imagen inexistente.
    let nope = ImageId::from_raw(999);
    assert_eq!(
        ed.add_guide(nope, H, 1.0),
        Err(DomainError::UnknownImage(nope))
    );
    // Mover también valida, y no crea paso si falla.
    let g = ed.add_guide(img, H, 10.0).unwrap();
    let rev = ed.revision();
    assert_eq!(
        ed.move_guide(img, g, 601.0),
        Err(DomainError::GuideOutsideImage)
    );
    assert_eq!(
        ed.move_guide(img, g, f64::NAN),
        Err(DomainError::GuideOutsideImage)
    );
    assert_eq!(ed.revision(), rev);
    let unknown = GuideId::from_raw(12345);
    assert_eq!(
        ed.move_guide(img, unknown, 1.0),
        Err(DomainError::UnknownGuide(unknown))
    );
}

#[test]
fn default_names_and_renaming() {
    let (mut ed, img) = editor(1.0);
    let a = ed.add_guide(img, H, 10.0).unwrap();
    let b = ed.add_guide(img, V, 10.0).unwrap();
    assert_eq!(guides(&ed, img)[0].0, "Guía 1");
    assert_eq!(guides(&ed, img)[1].0, "Guía 2");
    ed.rename_guide(img, a, "  Ojos ").unwrap();
    assert_eq!(guides(&ed, img)[0].0, "Ojos");
    // Mismo nombre: sin paso de deshacer.
    let rev = ed.revision();
    ed.rename_guide(img, a, "Ojos").unwrap();
    assert_eq!(ed.revision(), rev);
    assert_eq!(ed.rename_guide(img, a, "  "), Err(DomainError::EmptyName));
    assert!(matches!(
        ed.rename_guide(img, a, "x".repeat(crate::domain::MAX_NAME_BYTES + 1)),
        Err(DomainError::NameTooLong { .. })
    ));
    // «Guía 3» es el siguiente libre; tras borrar «Guía 2» sigue sin
    // repetirse.
    ed.add_guide(img, H, 20.0).unwrap();
    assert_eq!(guides(&ed, img)[2].0, "Guía 3");
    ed.remove_guide(img, b).unwrap();
    ed.add_guide(img, H, 30.0).unwrap();
    assert_eq!(guides(&ed, img)[2].0, "Guía 4");
    // Cada imagen numera las suyas.
    let other = ed.add_image("b", vec![1], 10, 10).unwrap();
    ed.add_guide(other, H, 1.0).unwrap();
    assert_eq!(guides(&ed, other)[0].0, "Guía 1");
    ed.undo().unwrap();
    ed.undo().unwrap();
    ed.undo().unwrap();
    ed.undo().unwrap();
    ed.undo().unwrap();
    ed.undo().unwrap();
    assert_eq!(guides(&ed, img)[0].0, "Guía 1");
    ed.redo().unwrap();
    assert_eq!(guides(&ed, img)[0].0, "Ojos");
}

#[test]
fn add_move_remove_with_undo_and_redo() {
    let (mut ed, img) = editor(1.0);
    let g = ed.add_guide(img, H, 100.0).unwrap();
    assert_eq!(guides(&ed, img), [("Guía 1".into(), H, 100.0)]);
    ed.move_guide(img, g, 150.0).unwrap();
    ed.finish_gesture();
    ed.rename_guide(img, g, "Hombros").unwrap();
    ed.remove_guide(img, g).unwrap();
    assert!(guides(&ed, img).is_empty());

    ed.undo().unwrap();
    assert_eq!(guides(&ed, img), [("Hombros".into(), H, 150.0)]);
    ed.undo().unwrap();
    assert_eq!(guides(&ed, img), [("Guía 1".into(), H, 150.0)]);
    ed.undo().unwrap();
    assert_eq!(guides(&ed, img), [("Guía 1".into(), H, 100.0)]);
    ed.undo().unwrap();
    assert!(guides(&ed, img).is_empty());

    for _ in 0..4 {
        ed.redo().unwrap();
    }
    assert!(guides(&ed, img).is_empty());
    for _ in 0..3 {
        ed.undo().unwrap();
    }
    assert_eq!(ed.document().image(img).unwrap().guide(g).unwrap().id(), g);
    // Borrar devuelve la guía a su sitio en la lista.
    let a = ed.add_guide(img, V, 1.0).unwrap();
    let b = ed.add_guide(img, V, 2.0).unwrap();
    ed.remove_guide(img, a).unwrap();
    ed.undo().unwrap();
    let ids: Vec<_> = ed
        .document()
        .image(img)
        .unwrap()
        .guides()
        .iter()
        .map(|g| g.id())
        .collect();
    assert_eq!(ids, [g, a, b]);
    let nope = GuideId::from_raw(999);
    assert_eq!(
        ed.remove_guide(img, nope),
        Err(DomainError::UnknownGuide(nope))
    );
}

#[test]
fn a_drag_is_one_undo_step() {
    let (mut ed, img) = editor(1.0);
    let g = ed.add_guide(img, H, 100.0).unwrap();
    let other = ed.add_guide(img, V, 100.0).unwrap();
    let steps = ed.history().undo_len();
    for y in [110.0, 120.0, 130.0, 140.0] {
        ed.move_guide(img, g, y).unwrap();
    }
    assert_eq!(ed.history().undo_len(), steps + 1);
    // Misma posición: nada.
    let rev = ed.revision();
    ed.move_guide(img, g, 140.0).unwrap();
    assert_eq!(ed.revision(), rev);
    // Cada movimiento cambia la revisión (la UI repinta) y vacía rehacer.
    ed.move_guide(img, g, 141.0).unwrap();
    assert_ne!(ed.revision(), rev);
    ed.finish_gesture();
    ed.move_guide(img, g, 200.0).unwrap();
    // Otra guía abre otro paso aunque no se haya cerrado el gesto.
    ed.move_guide(img, other, 300.0).unwrap();
    ed.move_guide(img, other, 310.0).unwrap();
    assert_eq!(ed.history().undo_len(), steps + 3);

    ed.undo().unwrap();
    assert_eq!(guides(&ed, img)[1].2, 100.0);
    ed.undo().unwrap();
    assert_eq!(guides(&ed, img)[0].2, 141.0);
    ed.undo().unwrap();
    assert_eq!(guides(&ed, img)[0].2, 100.0);
    ed.redo().unwrap();
    assert_eq!(guides(&ed, img)[0].2, 141.0);
    // Tras deshacer, un movimiento nuevo es otro paso.
    ed.move_guide(img, g, 50.0).unwrap();
    ed.undo().unwrap();
    assert_eq!(guides(&ed, img)[0].2, 141.0);
}

#[test]
fn ground_is_a_horizontal_guide_of_the_image() {
    let (mut ed, img) = editor(1.0);
    let h = ed.add_guide(img, H, 500.0).unwrap();
    let v = ed.add_guide(img, V, 10.0).unwrap();
    assert_eq!(ground(&ed, img), None);
    assert_eq!(
        ed.set_ground(img, Some(v)),
        Err(DomainError::GroundNotHorizontal)
    );
    let nope = GuideId::from_raw(999);
    assert_eq!(
        ed.set_ground(img, Some(nope)),
        Err(DomainError::UnknownGuide(nope))
    );
    // Una guía de otra imagen no vale.
    let other = ed.add_image("b", vec![1], 10, 10).unwrap();
    let foreign = ed.add_guide(other, H, 1.0).unwrap();
    assert_eq!(
        ed.set_ground(img, Some(foreign)),
        Err(DomainError::UnknownGuide(foreign))
    );
    // Quitar el suelo cuando no hay: sin paso.
    let rev = ed.revision();
    ed.set_ground(img, None).unwrap();
    assert_eq!(ed.revision(), rev);

    ed.set_ground(img, Some(h)).unwrap();
    assert_eq!(ground(&ed, img), Some(h));
    let rev = ed.revision();
    ed.set_ground(img, Some(h)).unwrap();
    assert_eq!(ed.revision(), rev);
    let h2 = ed.add_guide(img, H, 400.0).unwrap();
    ed.set_ground(img, Some(h2)).unwrap();
    ed.set_ground(img, None).unwrap();
    assert_eq!(ground(&ed, img), None);
    ed.undo().unwrap();
    assert_eq!(ground(&ed, img), Some(h2));
    ed.undo().unwrap();
    assert_eq!(ground(&ed, img), Some(h));
    ed.redo().unwrap();
    assert_eq!(ground(&ed, img), Some(h2));
}

#[test]
fn removing_the_ground_clears_it_in_the_same_step() {
    let (mut ed, img) = editor(1.0);
    let a = ed.add_guide(img, H, 500.0).unwrap();
    let b = ed.add_guide(img, H, 100.0).unwrap();
    ed.set_ground(img, Some(a)).unwrap();
    // Borrar otra guía no toca el suelo.
    ed.remove_guide(img, b).unwrap();
    assert_eq!(ground(&ed, img), Some(a));
    ed.undo().unwrap();

    let steps = ed.history().undo_len();
    ed.remove_guide(img, a).unwrap();
    assert_eq!(ed.history().undo_len(), steps + 1);
    assert_eq!(ground(&ed, img), None);
    assert_eq!(guides(&ed, img).len(), 1);
    ed.undo().unwrap();
    assert_eq!(ground(&ed, img), Some(a));
    assert_eq!(guides(&ed, img)[0].2, 500.0);
    ed.redo().unwrap();
    assert_eq!(ground(&ed, img), None);
    ed.undo().unwrap();
    // Con el suelo devuelto, los niveles vuelven.
    assert_eq!(ed.document().guide_level(img, a), Ok(GuideLevel::Ground));
}

#[test]
fn removing_the_image_takes_its_guides() {
    let (mut ed, img) = editor(1.0);
    let a = ed.add_guide(img, H, 500.0).unwrap();
    ed.add_guide(img, V, 5.0).unwrap();
    ed.set_ground(img, Some(a)).unwrap();
    let before = ed.document().image(img).unwrap().clone();
    ed.remove_image(img).unwrap();
    assert!(ed.document().image(img).is_none());
    ed.undo().unwrap();
    assert_eq!(ed.document().image(img), Some(&before));
    // Las bytes se comparten, no se copian.
    assert!(ed
        .document()
        .image(img)
        .unwrap()
        .bytes()
        .shares_buffer_with(before.bytes()));
}

#[test]
fn undo_action_out_of_order() {
    let (mut ed, img) = editor(1.0);
    // Deshacer un alta ya no última: se quita la guía.
    let g = ed.add_guide(img, H, 100.0).unwrap();
    let rev_add = ed.revision();
    let other = ed.add_guide(img, V, 5.0).unwrap();
    assert!(ed.can_undo_action(rev_add));
    assert!(ed.undo_action(rev_add).unwrap());
    assert!(ed.document().image(img).unwrap().guide(g).is_none());
    assert!(ed.document().image(img).unwrap().guide(other).is_some());
    // Y ese «deshacer» se puede deshacer.
    ed.undo().unwrap();
    assert!(ed.document().image(img).unwrap().guide(g).is_some());

    // Mover, renombrar o elegir suelo no se deshace fuera de orden.
    ed.move_guide(img, g, 120.0).unwrap();
    let rev_move = ed.revision();
    ed.rename_guide(img, g, "x").unwrap();
    let rev_rename = ed.revision();
    ed.set_ground(img, Some(g)).unwrap();
    let rev_ground = ed.revision();
    ed.add_guide(img, V, 6.0).unwrap();
    for rev in [rev_move, rev_rename, rev_ground] {
        assert!(!ed.can_undo_action(rev));
        assert!(!ed.undo_action(rev).unwrap());
    }

    // Deshacer el borrado del suelo fuera de orden devuelve guía y suelo...
    ed.remove_guide(img, g).unwrap();
    let rev_remove = ed.revision();
    ed.add_guide(img, V, 7.0).unwrap();
    assert!(ed.can_undo_action(rev_remove));
    assert!(ed.undo_action(rev_remove).unwrap());
    assert_eq!(ground(&ed, img), Some(g));
    // ...pero no si entretanto se eligió otro suelo.
    ed.remove_guide(img, g).unwrap();
    let rev_remove = ed.revision();
    let h = ed.add_guide(img, H, 300.0).unwrap();
    ed.set_ground(img, Some(h)).unwrap();
    assert!(!ed.can_undo_action(rev_remove));
    assert!(!ed.undo_action(rev_remove).unwrap());
    assert_eq!(ground(&ed, img), Some(h));
    // Sin la imagen, ninguno.
    let rev_h = {
        let k = ed.add_guide(img, H, 1.0).unwrap();
        ed.remove_guide(img, k).unwrap();
        ed.revision()
    };
    ed.remove_image(img).unwrap();
    assert!(!ed.can_undo_action(rev_h));
}

#[test]
fn levels_without_ground_are_positions() {
    let (mut ed, img) = editor(1.5);
    calibrate(&mut ed, img);
    let h = ed.add_guide(img, H, 123.5).unwrap();
    let v = ed.add_guide(img, V, 42.0).unwrap();
    for (id, pos) in [(h, 123.5), (v, 42.0)] {
        let GuideLevel::Position(q) = ed.document().guide_level(img, id).unwrap() else {
            panic!("se esperaba la posición");
        };
        assert_eq!(q.value, pos);
        assert_eq!(q.margin, 0.0);
        assert_eq!(q.unit, Unit::Pixel);
        assert_eq!(q.symbol, "px");
    }
    // Con suelo, la vertical sigue dando su posición.
    let g = ed.add_guide(img, H, 500.0).unwrap();
    ed.set_ground(img, Some(g)).unwrap();
    assert!(matches!(
        ed.document().guide_level(img, v),
        Ok(GuideLevel::Position(q)) if q.value == 42.0
    ));
    let nope = GuideId::from_raw(999);
    assert_eq!(
        ed.document().guide_level(img, nope),
        Err(DomainError::UnknownGuide(nope))
    );
    let no_img = ImageId::from_raw(998);
    assert_eq!(
        ed.document().guide_level(no_img, h),
        Err(DomainError::UnknownImage(no_img))
    );
}

#[test]
fn levels_above_and_below_the_ground_calibrated() {
    let e = 1.5;
    let (mut ed, img) = editor(e);
    calibrate(&mut ed, img);
    let ground_id = ed.add_guide(img, H, 500.0).unwrap();
    let eyes = ed.add_guide(img, H, 300.0).unwrap();
    let below = ed.add_guide(img, H, 560.0).unwrap();
    ed.set_ground(img, Some(ground_id)).unwrap();
    assert_eq!(
        ed.document().guide_level(img, ground_id),
        Ok(GuideLevel::Ground)
    );
    // 0,5 cm/px; escala: referencia exacta de 400 px con 2 puntos →
    // margen relativo e·√2 / 400. Nivel: 2 guías → σ = e·√2 px.
    let rel_scale = e * 2f64.sqrt() / 400.0;
    let sigma_px = e * 2f64.sqrt();
    for (id, px) in [(eyes, 200.0), (below, -60.0)] {
        let GuideLevel::Height(q) = ed.document().guide_level(img, id).unwrap() else {
            panic!("se esperaba la altura");
        };
        let value = px * 0.5;
        close(q.value, value);
        close(q.margin, (sigma_px * 0.5).hypot(value * rel_scale));
        assert_eq!(q.unit, CM);
        assert_eq!(q.dimension, Dimension::Length);
    }
    // En la unidad personalizada de la imagen («cabezas» de 50 px).
    let heads = ed
        .add_custom_unit(img, "cabezas", p(0.0, 0.0), p(0.0, 50.0))
        .unwrap();
    ed.set_display_unit(img, Unit::Custom(heads)).unwrap();
    let GuideLevel::Height(q) = ed.document().guide_level(img, eyes).unwrap() else {
        panic!("se esperaba la altura");
    };
    close(q.value, 4.0);
    close(
        q.margin,
        (sigma_px / 50.0).hypot(4.0 * e * 2f64.sqrt() / 50.0),
    );
    assert_eq!(q.symbol, "cabezas");
    // Mover una guía cambia su nivel.
    ed.move_guide(img, eyes, 100.0).unwrap();
    ed.set_display_unit(img, CM).unwrap();
    let GuideLevel::Height(q) = ed.document().guide_level(img, eyes).unwrap() else {
        panic!("se esperaba la altura");
    };
    close(q.value, 200.0);
}

#[test]
fn levels_uncalibrated_fall_back_to_pixels() {
    let e = 2.0;
    let (mut ed, img) = editor(e);
    // Unidad real elegida pero sin calibrar: sale en px.
    ed.set_display_unit(img, CM).unwrap();
    let g = ed.add_guide(img, H, 400.0).unwrap();
    let up = ed.add_guide(img, H, 150.0).unwrap();
    let down = ed.add_guide(img, H, 420.0).unwrap();
    ed.set_ground(img, Some(g)).unwrap();
    for (id, px) in [(up, 250.0), (down, -20.0)] {
        let GuideLevel::Height(q) = ed.document().guide_level(img, id).unwrap() else {
            panic!("se esperaba la altura");
        };
        assert_eq!(q.unit, Unit::Pixel);
        close(q.value, px);
        close(q.margin, e * 2f64.sqrt());
    }
    // Sin error de marcado, sin margen.
    ed.set_marking_error(0.0).unwrap();
    let GuideLevel::Height(q) = ed.document().guide_level(img, up).unwrap() else {
        panic!("se esperaba la altura");
    };
    assert_eq!(q.margin, 0.0);
    assert_eq!(q.to_string(), "250,0 px");
}

#[test]
fn snapping_uses_the_guides_of_the_image() {
    let (mut ed, img) = editor(1.0);
    let other = ed.add_image("b", vec![1], 800, 600).unwrap();
    ed.add_guide(other, H, 205.0).unwrap();
    let doc_img = |ed: &Editor| ed.document().image(img).unwrap().clone();
    // Sin guías: tal cual.
    assert_eq!(
        doc_img(&ed).snap_to_guides(p(3.0, 204.0), 10.0),
        p(3.0, 204.0)
    );
    ed.add_guide(img, H, 200.0).unwrap();
    ed.add_guide(img, H, 210.0).unwrap();
    ed.add_guide(img, V, 50.0).unwrap();
    let im = doc_img(&ed);
    // Horizontal, vertical, ambas y ninguna.
    assert_eq!(im.snap_to_guides(p(3.0, 203.0), 4.0), p(3.0, 200.0));
    assert_eq!(im.snap_to_guides(p(53.0, 400.0), 4.0), p(50.0, 400.0));
    assert_eq!(im.snap_to_guides(p(47.0, 208.0), 4.0), p(50.0, 210.0));
    assert_eq!(im.snap_to_guides(p(60.0, 190.0), 4.0), p(60.0, 190.0));
    // Empate entre 200 y 210: la primera.
    assert_eq!(im.snap_to_guides(p(0.0, 205.0), 5.0), p(0.0, 200.0));
    // Tolerancia 0 o negativa: tal cual, aunque esté encima.
    assert_eq!(im.snap_to_guides(p(50.5, 200.5), 0.0), p(50.5, 200.5));
    assert_eq!(im.snap_to_guides(p(50.5, 200.5), -3.0), p(50.5, 200.5));
}

#[test]
fn guide_count_is_capped() {
    let (mut ed, img) = editor(1.0);
    for i in 0..MAX_GUIDES {
        ed.add_guide(img, H, (i % 600) as f64).unwrap();
    }
    let rev = ed.revision();
    assert_eq!(
        ed.add_guide(img, V, 1.0),
        Err(DomainError::TooManyGuides { max: MAX_GUIDES })
    );
    assert_eq!(ed.revision(), rev);
    // Con una borrada cabe otra; deshacer el borrado fuera de orden no
    // puede pasar del tope.
    let first = ed.document().image(img).unwrap().guides()[0].id();
    ed.remove_guide(img, first).unwrap();
    let rev_remove = ed.revision();
    ed.add_guide(img, V, 1.0).unwrap();
    assert!(!ed.can_undo_action(rev_remove));
    assert_eq!(ed.document().image(img).unwrap().guides().len(), MAX_GUIDES);
    // Reconstruir con más del tope también falla.
    let im = ed.document().image(img).unwrap().clone();
    let mut list = im.guides().to_vec();
    list.push(list[0].clone());
    assert_eq!(
        im.with_guides(list, None),
        Err(DomainError::TooManyGuides { max: MAX_GUIDES })
    );
}

#[test]
fn restore_checks_guide_ids_and_ground() {
    let (mut ed, img) = editor(1.0);
    let h = ed.add_guide(img, H, 10.0).unwrap();
    let v = ed.add_guide(img, V, 10.0).unwrap();
    let doc = ed.document();
    let im = doc.image(img).unwrap().clone();
    let list = im.guides().to_vec();
    // Suelo vertical o ajeno.
    assert_eq!(
        im.clone().with_guides(list.clone(), Some(v)),
        Err(DomainError::GroundNotHorizontal)
    );
    let nope = GuideId::from_raw(77);
    assert_eq!(
        im.clone().with_guides(list.clone(), Some(nope)),
        Err(DomainError::UnknownGuide(nope))
    );
    // Posición fuera de esta imagen.
    let far = Guide::new(GuideId::from_raw(50), "g".into(), H, 601.0).unwrap();
    assert_eq!(
        im.clone().with_guides(vec![far], None),
        Err(DomainError::GuideOutsideImage)
    );
    // Ids repetidos con otra guía o con la propia imagen, o ≥ next_id.
    let dup = Guide::new(h, "otra".into(), V, 1.0).unwrap();
    let mut with_dup = list.clone();
    with_dup.push(dup);
    let bad = im.clone().with_guides(with_dup, Some(h)).unwrap();
    assert_eq!(
        Document::restore(doc.next_id(), 1.0, vec![bad]),
        Err(DomainError::DuplicateId(h.raw()))
    );
    let same_as_image = Guide::new(GuideId::from_raw(img.raw()), "g".into(), H, 1.0).unwrap();
    let bad = im.clone().with_guides(vec![same_as_image], None).unwrap();
    assert_eq!(
        Document::restore(doc.next_id(), 1.0, vec![bad]),
        Err(DomainError::DuplicateId(img.raw()))
    );
    let late = Guide::new(GuideId::from_raw(doc.next_id()), "g".into(), H, 1.0).unwrap();
    let bad = im.clone().with_guides(vec![late], None).unwrap();
    assert_eq!(
        Document::restore(doc.next_id(), 1.0, vec![bad]),
        Err(DomainError::InvalidIdCounter)
    );
    // Lo válido se reconstruye igual.
    let ok = im.clone().with_guides(list, Some(h)).unwrap();
    let back = Document::restore(doc.next_id(), 1.0, vec![ok]).unwrap();
    assert_eq!(back.image(img).unwrap().ground(), Some(h));
}
