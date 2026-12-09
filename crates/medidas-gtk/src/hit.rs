//! Qué hay bajo el cursor: tiradores (puntos) y cuerpos (trazos) de
//! medidas y referencias. Función pura sobre el modelo del núcleo.

use medidas_core::{GuideId, MeasurementId, Point, ReferenceId, ReferenceImage};

use crate::shapes::outline;
use crate::view::View;

/// Radio (px de pantalla) para atrapar un tirador.
pub const HANDLE_RADIUS: f64 = 9.0;
/// Distancia (px de pantalla) para atrapar un trazo.
pub const BODY_RADIUS: f64 = 6.0;

/// Elemento dibujado sobre la imagen: sirve también como selección.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum Owner {
    Measurement(MeasurementId),
    Reference(ReferenceId),
    Guide(GuideId),
}

#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum Target {
    /// Punto `índice` del elemento.
    Handle(Owner, usize),
    /// Un trazo del elemento (pero no un punto).
    Body(Owner),
}

impl Target {
    pub fn owner(self) -> Owner {
        match self {
            Target::Handle(o, _) | Target::Body(o) => o,
        }
    }
}

/// Distancia de `p` al segmento `a`–`b`.
pub fn segment_distance(p: (f64, f64), a: (f64, f64), b: (f64, f64)) -> f64 {
    let (dx, dy) = (b.0 - a.0, b.1 - a.1);
    let len2 = dx * dx + dy * dy;
    let t = if len2 == 0.0 {
        0.0
    } else {
        (((p.0 - a.0) * dx + (p.1 - a.1) * dy) / len2).clamp(0.0, 1.0)
    };
    (p.0 - (a.0 + t * dx)).hypot(p.1 - (a.1 + t * dy))
}

/// Elementos de la imagen en orden de pintado (el último queda encima).
fn items(image: &ReferenceImage) -> Vec<(Owner, Vec<Point>, Vec<crate::shapes::Stroke>)> {
    let mut out = Vec::new();
    for r in image.references() {
        let pts = r.points().to_vec();
        let stroke = crate::shapes::Stroke {
            points: pts.clone(),
            guide: false,
            closed: false,
        };
        out.push((Owner::Reference(r.id()), pts, vec![stroke]));
    }
    for m in image.measurements() {
        out.push((
            Owner::Measurement(m.id()),
            m.shape().points().to_vec(),
            outline(m.shape()),
        ));
    }
    out
}

/// Busca lo que hay bajo `cursor` (coordenadas de pantalla). Prioridad:
/// tiradores del elemento seleccionado, tiradores de cualquiera (el de
/// encima primero) y por último trazos.
pub fn pick(
    image: &ReferenceImage,
    view: &View,
    cursor: (f64, f64),
    selected: Option<Owner>,
) -> Option<Target> {
    let items = items(image);
    let nearest_handle = |only: Option<Owner>| {
        let mut best: Option<(f64, Target)> = None;
        for (owner, points, _) in items.iter().rev() {
            if only.is_some_and(|o| o != *owner) {
                continue;
            }
            for (i, p) in points.iter().enumerate() {
                let d = view.to_screen(*p);
                let dist = (d.0 - cursor.0).hypot(d.1 - cursor.1);
                if dist <= HANDLE_RADIUS && best.is_none_or(|(b, _)| dist < b) {
                    best = Some((dist, Target::Handle(*owner, i)));
                }
            }
        }
        best.map(|(_, t)| t)
    };
    if let Some(sel) = selected {
        if let Some(t) = nearest_handle(Some(sel)) {
            return Some(t);
        }
    }
    if let Some(t) = nearest_handle(None) {
        return Some(t);
    }
    let mut best: Option<(f64, Target)> = None;
    for (owner, _, strokes) in items.iter().rev() {
        for stroke in strokes.iter().filter(|s| !s.guide) {
            let pts: Vec<(f64, f64)> = stroke.points.iter().map(|p| view.to_screen(*p)).collect();
            let mut segments: Vec<((f64, f64), (f64, f64))> =
                pts.windows(2).map(|w| (w[0], w[1])).collect();
            if stroke.closed && pts.len() > 2 {
                segments.push((pts[pts.len() - 1], pts[0]));
            }
            for (a, b) in segments {
                let d = segment_distance(cursor, a, b);
                if d <= BODY_RADIUS && best.is_none_or(|(bd, _)| d < bd) {
                    best = Some((d, Target::Body(*owner)));
                }
            }
        }
    }
    best.map(|(_, t)| t).or_else(|| {
        let point = view.to_image(cursor.0, cursor.1);
        if !(0.0..=f64::from(image.width())).contains(&point.x)
            || !(0.0..=f64::from(image.height())).contains(&point.y)
        {
            return None;
        }
        image
            .guides()
            .iter()
            .filter_map(|guide| {
                let (coordinate, offset) = match guide.orientation() {
                    medidas_core::GuideOrientation::Horizontal => (cursor.1, view.offset_y),
                    medidas_core::GuideOrientation::Vertical => (cursor.0, view.offset_x),
                };
                let distance = (coordinate - (guide.position() * view.zoom + offset)).abs();
                (distance <= BODY_RADIUS)
                    .then_some((distance, Target::Body(Owner::Guide(guide.id()))))
            })
            .min_by(|a, b| a.0.total_cmp(&b.0))
            .map(|(_, t)| t)
    })
}

/// Variante para elegir solo medidas (herramienta Proporción).
pub fn pick_measurement(
    image: &ReferenceImage,
    view: &View,
    cursor: (f64, f64),
) -> Option<MeasurementId> {
    match pick(image, view, cursor, None)?.owner() {
        Owner::Measurement(id) => Some(id),
        Owner::Reference(_) | Owner::Guide(_) => None,
    }
}

#[cfg(test)]
mod tests {
    use super::*;
    use medidas_core::{Editor, ImageId, Shape, ToolKind};

    fn setup() -> (Editor, ImageId) {
        let mut ed = Editor::new();
        let img = ed.add_image("x", vec![0u8; 4], 1000, 1000).unwrap();
        (ed, img)
    }

    fn add(ed: &mut Editor, img: ImageId, kind: ToolKind, pts: &[(f64, f64)]) -> MeasurementId {
        let shape =
            Shape::from_points(kind, pts.iter().map(|&(x, y)| Point::new(x, y)).collect()).unwrap();
        ed.add_measurement(img, shape).unwrap()
    }

    #[test]
    fn segment_distance_cases() {
        assert_eq!(segment_distance((5.0, 3.0), (0.0, 0.0), (10.0, 0.0)), 3.0);
        assert_eq!(segment_distance((-3.0, 4.0), (0.0, 0.0), (10.0, 0.0)), 5.0);
        assert_eq!(segment_distance((3.0, 4.0), (0.0, 0.0), (0.0, 0.0)), 5.0);
    }

    #[test]
    fn handle_beats_body_and_respects_zoom() {
        let (mut ed, img) = setup();
        let m = add(
            &mut ed,
            img,
            ToolKind::Distance,
            &[(100.0, 100.0), (300.0, 100.0)],
        );
        let image = ed.document().image(img).unwrap();
        let view = View {
            zoom: 0.5,
            offset_x: 10.0,
            offset_y: 0.0,
        };
        // El punto 0 está en pantalla en (60, 50).
        assert_eq!(
            pick(image, &view, (63.0, 52.0), None),
            Some(Target::Handle(Owner::Measurement(m), 0))
        );
        // A mitad de la línea: cuerpo.
        assert_eq!(
            pick(image, &view, (110.0, 53.0), None),
            Some(Target::Body(Owner::Measurement(m)))
        );
        // Lejos: nada.
        assert_eq!(pick(image, &view, (110.0, 80.0), None), None);
    }

    #[test]
    fn selected_handle_wins_on_overlap() {
        let (mut ed, img) = setup();
        let a = add(
            &mut ed,
            img,
            ToolKind::Distance,
            &[(100.0, 100.0), (300.0, 100.0)],
        );
        let b = add(
            &mut ed,
            img,
            ToolKind::Distance,
            &[(102.0, 100.0), (300.0, 400.0)],
        );
        let image = ed.document().image(img).unwrap();
        let view = View::default();
        // Sin selección gana el más cercano, que es el de `a`.
        assert_eq!(
            pick(image, &view, (100.5, 100.0), None),
            Some(Target::Handle(Owner::Measurement(a), 0))
        );
        // Con `b` seleccionado, sus tiradores tienen prioridad.
        assert_eq!(
            pick(image, &view, (100.5, 100.0), Some(Owner::Measurement(b))),
            Some(Target::Handle(Owner::Measurement(b), 0))
        );
    }

    #[test]
    fn rectangle_edges_are_hit_including_closing_edge() {
        let (mut ed, img) = setup();
        let r = add(
            &mut ed,
            img,
            ToolKind::Rectangle,
            &[(100.0, 100.0), (300.0, 200.0)],
        );
        let image = ed.document().image(img).unwrap();
        let view = View::default();
        // Arista izquierda (la que cierra el trazo).
        assert_eq!(
            pick(image, &view, (101.0, 150.0), None),
            Some(Target::Body(Owner::Measurement(r)))
        );
        // El interior no cuenta.
        assert_eq!(pick(image, &view, (200.0, 150.0), None), None);
    }

    #[test]
    fn guide_strokes_are_not_selectable() {
        let (mut ed, img) = setup();
        add(
            &mut ed,
            img,
            ToolKind::Height,
            &[(100.0, 100.0), (300.0, 400.0)],
        );
        let image = ed.document().image(img).unwrap();
        // La guía va de (100,400) a (300,400).
        assert_eq!(pick(image, &View::default(), (200.0, 400.0), None), None);
        assert!(pick(image, &View::default(), (100.0, 250.0), None).is_some());
    }

    #[test]
    fn head_ruler_axis_and_marks_are_selectable_but_not_the_guide() {
        let (mut ed, img) = setup();
        // Mentón desplazado 40 px del eje: guía horizontal a y = 150.
        let m = add(
            &mut ed,
            img,
            ToolKind::HeadRuler,
            &[(100.0, 100.0), (140.0, 150.0), (100.0, 500.0)],
        );
        let image = ed.document().image(img).unwrap();
        let view = View::default();
        // Eje.
        assert_eq!(
            pick(image, &view, (100.0, 300.0), None),
            Some(Target::Body(Owner::Measurement(m)))
        );
        // Marca de la primera cabeza (y = 150, semilongitud 12,5), fuera del eje.
        assert_eq!(
            pick(image, &view, (108.0, 150.0), None),
            Some(Target::Body(Owner::Measurement(m)))
        );
        // Guía: entre la marca y el mentón.
        assert_eq!(pick(image, &view, (125.0, 150.0), None), None);
    }

    #[test]
    fn every_sheet_point_is_a_handle_and_can_be_moved() {
        use medidas_core::Landmark;
        let (mut ed, img) = setup();
        let pairs = [
            (Landmark::Crown, Point::new(100.0, 100.0)),
            (Landmark::Ground, Point::new(100.0, 500.0)),
            (Landmark::Waist, Point::new(160.0, 300.0)),
        ];
        let m = ed
            .add_measurement(img, Shape::sheet(&pairs).unwrap())
            .unwrap();
        let view = View::default();
        let image = ed.document().image(img).unwrap();
        for (i, (_, p)) in pairs.iter().enumerate() {
            assert_eq!(
                pick(image, &view, (p.x + 2.0, p.y - 2.0), None),
                Some(Target::Handle(Owner::Measurement(m), i))
            );
        }
        // El eje es un cuerpo seleccionable.
        assert_eq!(
            pick(image, &view, (100.0, 200.0), None),
            Some(Target::Body(Owner::Measurement(m)))
        );
        ed.move_point(img, m, 2, Point::new(170.0, 320.0)).unwrap();
        let image = ed.document().image(img).unwrap();
        assert_eq!(
            pick(image, &view, (170.0, 320.0), None),
            Some(Target::Handle(Owner::Measurement(m), 2))
        );
    }

    #[test]
    fn ratio_has_no_geometry() {
        let (mut ed, img) = setup();
        let a = add(
            &mut ed,
            img,
            ToolKind::Distance,
            &[(0.0, 0.0), (100.0, 0.0)],
        );
        let b = add(
            &mut ed,
            img,
            ToolKind::Distance,
            &[(0.0, 50.0), (50.0, 50.0)],
        );
        ed.add_measurement(img, Shape::ratio(a, b)).unwrap();
        let image = ed.document().image(img).unwrap();
        assert_eq!(
            pick_measurement(image, &View::default(), (50.0, 50.0)),
            Some(b)
        );
    }
}
