//! Geometría de dibujo de las medidas: qué trazos pintar y dónde poner la
//! etiqueta. Todo en píxeles de imagen; sin GTK.

use medidas_core::{Axis, HeadRuler, Point, Shape};

/// Un trazo de la figura.
#[derive(Debug, Clone, PartialEq)]
pub struct Stroke {
    pub points: Vec<Point>,
    /// Trazo auxiliar (se pinta discontinuo y no se puede seleccionar).
    pub guide: bool,
    pub closed: bool,
}

impl Stroke {
    fn main(points: Vec<Point>) -> Self {
        Self {
            points,
            guide: false,
            closed: false,
        }
    }

    fn guide(points: Vec<Point>) -> Self {
        Self {
            points,
            guide: true,
            closed: false,
        }
    }
}

/// Esquina de una altura/anchura: donde acaba la parte medida.
fn projected_corner(axis: Axis, a: Point, b: Point) -> Point {
    match axis {
        Axis::Vertical => Point::new(a.x, b.y),
        Axis::Horizontal => Point::new(b.x, a.y),
    }
}

pub fn outline(shape: &Shape) -> Vec<Stroke> {
    match shape {
        Shape::Distance(_) | Shape::Polyline(_) | Shape::Angle(_) => {
            vec![Stroke::main(shape.points().to_vec())]
        }
        Shape::Projected(p) => {
            let [a, b] = [p.points()[0], p.points()[1]];
            let corner = projected_corner(p.axis(), a, b);
            vec![
                Stroke::main(vec![a, corner]),
                Stroke::guide(vec![corner, b]),
            ]
        }
        Shape::Rectangle(r) => {
            let [a, b] = [r.points()[0], r.points()[1]];
            vec![Stroke {
                points: vec![a, Point::new(b.x, a.y), b, Point::new(a.x, b.y)],
                guide: false,
                closed: true,
            }]
        }
        Shape::HeadRuler(r) => head_ruler_outline(r),
        // TODO(ficha, UI): trazo provisional, solo el eje coronilla→suelo.
        Shape::Sheet(s) => vec![Stroke::main(vec![s.crown(), s.ground()])],
        Shape::Ratio(_) => Vec::new(),
        // `Shape` no es `non_exhaustive`, pero un trazo vacío es lo seguro
        // si algún día se añade una variante sin puntos.
    }
}

/// Máximo de marcas de cabeza que se trazan (cabezas diminutas).
const MAX_HEAD_MARKS: usize = 40;

/// Eje coronilla→suelo, una marca perpendicular por cada cabeza entera
/// contada desde la coronilla, marcas en los extremos y, si el mentón no
/// cae sobre el eje, una guía hasta su proyección.
fn head_ruler_outline(r: &HeadRuler) -> Vec<Stroke> {
    let (crown, chin, ground) = (r.crown(), r.chin(), r.ground());
    let mut out = vec![Stroke::main(vec![crown, ground])];
    let (dx, dy) = (ground.x - crown.x, ground.y - crown.y);
    let len = dx.hypot(dy);
    if len > 0.0 {
        let (ux, uy) = (dx / len, dy / len);
        // Proyección del mentón sobre el eje.
        let t = (chin.x - crown.x) * ux + (chin.y - crown.y) * uy;
        let foot = Point::new(crown.x + ux * t, crown.y + uy * t);
        if chin.distance_to(foot) > 0.5 {
            out.push(Stroke::guide(vec![chin, foot]));
        }
        if let (Ok(head), Ok(heads)) = (r.head_px(), r.heads()) {
            let half = head * 0.25;
            let mark = |d: f64| {
                let c = Point::new(crown.x + ux * d, crown.y + uy * d);
                Stroke::main(vec![
                    Point::new(c.x - uy * half, c.y + ux * half),
                    Point::new(c.x + uy * half, c.y - ux * half),
                ])
            };
            out.push(mark(0.0));
            let whole = (heads.floor() as usize).min(MAX_HEAD_MARKS);
            for k in 1..=whole {
                out.push(mark(head * k as f64));
            }
            // Marca del suelo (si no coincide con la última cabeza entera).
            out.push(mark(len));
        }
    }
    out
}

/// Dónde anclar la etiqueta con el valor.
pub fn label_anchor(shape: &Shape) -> Option<Point> {
    let mid = |a: Point, b: Point| Point::new((a.x + b.x) / 2.0, (a.y + b.y) / 2.0);
    match shape {
        Shape::Distance(_) | Shape::Projected(_) => {
            let main = outline(shape).into_iter().next()?;
            Some(mid(main.points[0], main.points[1]))
        }
        Shape::Polyline(p) => Some(path_midpoint(p.points())),
        Shape::Angle(a) => Some(a.points()[1]),
        Shape::HeadRuler(r) => Some(mid(r.crown(), r.ground())),
        // TODO(ficha, UI): etiqueta provisional en el centro del eje.
        Shape::Sheet(s) => Some(mid(s.crown(), s.ground())),
        Shape::Rectangle(r) => {
            let [a, b] = [r.points()[0], r.points()[1]];
            Some(Point::new((a.x + b.x) / 2.0, a.y.min(b.y)))
        }
        Shape::Ratio(_) => None,
    }
}

/// Punto situado a la mitad de la longitud de un camino.
pub fn path_midpoint(points: &[Point]) -> Point {
    let total: f64 = points.windows(2).map(|w| w[0].distance_to(w[1])).sum();
    let mut left = total / 2.0;
    for w in points.windows(2) {
        let len = w[0].distance_to(w[1]);
        if left <= len && len > 0.0 {
            let t = left / len;
            return Point::new(
                w[0].x + (w[1].x - w[0].x) * t,
                w[0].y + (w[1].y - w[0].y) * t,
            );
        }
        left -= len;
    }
    points.first().copied().unwrap_or_default()
}

/// `true` para las medidas que son una longitud (admiten estimar estatura).
pub fn is_length(shape: &Shape) -> bool {
    matches!(
        shape,
        Shape::Distance(_) | Shape::Polyline(_) | Shape::Projected(_)
    )
}

/// Segmento recto que representa la medida, para definir una unidad
/// personalizada. Las polilíneas no valen: su longitud no es una cuerda.
pub fn unit_segment(shape: &Shape) -> Option<(Point, Point)> {
    match shape {
        Shape::Distance(_) => Some((shape.points()[0], shape.points()[1])),
        Shape::Projected(_) => {
            let main = outline(shape).into_iter().next()?;
            Some((main.points[0], main.points[1]))
        }
        _ => None,
    }
}

#[cfg(test)]
mod tests {
    use super::*;
    use medidas_core::ToolKind;

    fn shape(kind: ToolKind, pts: &[(f64, f64)]) -> Shape {
        Shape::from_points(kind, pts.iter().map(|&(x, y)| Point::new(x, y)).collect()).unwrap()
    }

    #[test]
    fn height_is_vertical_with_a_guide() {
        let s = shape(ToolKind::Height, &[(10.0, 0.0), (50.0, 100.0)]);
        let o = outline(&s);
        assert_eq!(o.len(), 2);
        assert_eq!(
            o[0].points,
            vec![Point::new(10.0, 0.0), Point::new(10.0, 100.0)]
        );
        assert!(!o[0].guide && o[1].guide);
        assert_eq!(label_anchor(&s), Some(Point::new(10.0, 50.0)));
    }

    #[test]
    fn width_is_horizontal() {
        let s = shape(ToolKind::Width, &[(10.0, 20.0), (50.0, 100.0)]);
        assert_eq!(outline(&s)[0].points[1], Point::new(50.0, 20.0));
    }

    #[test]
    fn rectangle_has_four_corners() {
        let s = shape(ToolKind::Rectangle, &[(0.0, 0.0), (4.0, 3.0)]);
        let o = outline(&s);
        assert!(o[0].closed);
        assert_eq!(o[0].points.len(), 4);
        assert_eq!(label_anchor(&s), Some(Point::new(2.0, 0.0)));
    }

    #[test]
    fn polyline_midpoint_follows_the_path() {
        let m = path_midpoint(&[
            Point::new(0.0, 0.0),
            Point::new(10.0, 0.0),
            Point::new(10.0, 10.0),
        ]);
        assert_eq!(m, Point::new(10.0, 0.0));
        let m = path_midpoint(&[Point::new(0.0, 0.0), Point::new(0.0, 8.0)]);
        assert_eq!(m, Point::new(0.0, 4.0));
    }

    #[test]
    fn angle_labels_at_the_vertex() {
        let s = shape(ToolKind::Angle, &[(10.0, 0.0), (0.0, 0.0), (0.0, 10.0)]);
        assert_eq!(label_anchor(&s), Some(Point::new(0.0, 0.0)));
    }

    fn marks(o: &[Stroke]) -> Vec<&Stroke> {
        o.iter().skip(1).filter(|s| !s.guide).collect()
    }

    #[test]
    fn head_ruler_vertical_marks_every_head() {
        let s = shape(
            ToolKind::HeadRuler,
            &[(0.0, 0.0), (0.0, 25.0), (0.0, 200.0)],
        );
        let o = outline(&s);
        assert_eq!(
            o[0].points,
            vec![Point::new(0.0, 0.0), Point::new(0.0, 200.0)]
        );
        assert!(o.iter().all(|s| !s.guide), "mentón sobre el eje: sin guía");
        // Coronilla + 8 cabezas + suelo (que coincide con la octava).
        let m = marks(&o);
        assert_eq!(m.len(), 10);
        // Marca del mentón: y = 25, semilongitud 6,25, centrada en el eje.
        let chin = m[1];
        assert!((chin.points[0].y - 25.0).abs() < 1e-9);
        assert!((chin.points[0].x.abs() - 6.25).abs() < 1e-9);
        assert!((chin.points[0].x + chin.points[1].x).abs() < 1e-9);
        assert_eq!(label_anchor(&s), Some(Point::new(0.0, 100.0)));
        assert!(!is_length(&s));
        assert_eq!(unit_segment(&s), None);
    }

    #[test]
    fn head_ruler_chin_off_axis_has_guide_to_projection() {
        let s = shape(
            ToolKind::HeadRuler,
            &[(0.0, 0.0), (10.0, 25.0), (0.0, 200.0)],
        );
        let o = outline(&s);
        let g: Vec<_> = o.iter().filter(|s| s.guide).collect();
        assert_eq!(g.len(), 1);
        assert_eq!(
            g[0].points,
            vec![Point::new(10.0, 25.0), Point::new(0.0, 25.0)]
        );
    }

    #[test]
    fn head_ruler_marks_are_perpendicular_when_tilted() {
        let s = shape(
            ToolKind::HeadRuler,
            &[(0.0, 0.0), (30.0, 40.0), (150.0, 200.0)],
        );
        let o = outline(&s);
        let axis = (150.0_f64, 200.0_f64);
        for m in marks(&o) {
            let d = (m.points[1].x - m.points[0].x, m.points[1].y - m.points[0].y);
            assert!(
                (d.0 * axis.0 + d.1 * axis.1).abs() < 1e-6,
                "no perpendicular"
            );
            assert!((d.0.hypot(d.1) - 0.5 * 50.0).abs() < 1e-6);
        }
    }

    #[test]
    fn head_ruler_degenerate_draws_only_axis_and_guide() {
        // Mentón fuera del tramo coronilla–suelo.
        let s = shape(
            ToolKind::HeadRuler,
            &[(0.0, 0.0), (5.0, 300.0), (0.0, 200.0)],
        );
        let o = outline(&s);
        assert_eq!(o.len(), 2);
        assert!(!o[0].guide && o[1].guide);
    }

    #[test]
    fn unit_segments_only_for_straight_lengths() {
        let h = shape(ToolKind::Height, &[(10.0, 0.0), (50.0, 100.0)]);
        assert_eq!(
            unit_segment(&h),
            Some((Point::new(10.0, 0.0), Point::new(10.0, 100.0)))
        );
        let p = shape(ToolKind::Polyline, &[(0.0, 0.0), (1.0, 1.0), (2.0, 0.0)]);
        assert_eq!(unit_segment(&p), None);
        assert!(is_length(&p));
        let a = shape(ToolKind::Angle, &[(1.0, 0.0), (0.0, 0.0), (0.0, 1.0)]);
        assert!(!is_length(&a));
    }
}

#[cfg(test)]
mod extra_tests {
    use super::*;

    #[test]
    fn path_midpoint_degenerate_inputs() {
        assert_eq!(path_midpoint(&[]), Point::default());
        let p = Point::new(3.0, 4.0);
        assert_eq!(path_midpoint(&[p]), p);
        // Segmento inicial de longitud cero: no divide por cero.
        let m = path_midpoint(&[p, p, Point::new(3.0, 8.0)]);
        assert_eq!(m, Point::new(3.0, 6.0));
    }
}
