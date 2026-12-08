//! Geometría de dibujo de las medidas: qué trazos pintar y dónde poner la
//! etiqueta. Todo en píxeles de imagen; sin GTK.

use medidas_core::{Axis, Point, Shape};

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
        // TODO(regla de cabezas, UI): provisional, solo el eje coronilla→suelo; faltan
        // las marcas de cada cabeza y la guía del mentón.
        Shape::HeadRuler(r) => vec![Stroke::main(vec![r.crown(), r.ground()])],
        Shape::Ratio(_) => Vec::new(),
        // `Shape` no es `non_exhaustive`, pero un trazo vacío es lo seguro
        // si algún día se añade una variante sin puntos.
    }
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
        // TODO(regla de cabezas, UI): ancla provisional en mitad del eje.
        Shape::HeadRuler(r) => Some(mid(r.crown(), r.ground())),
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
