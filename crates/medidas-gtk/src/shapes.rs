//! Geometría de dibujo de las medidas: qué trazos pintar y dónde poner la
//! etiqueta. Todo en píxeles de imagen; sin GTK.

use medidas_core::{Axis, HeadRuler, Landmark, Point, Shape, Sheet};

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
        Shape::Girth(_) => girth_outline(shape.points()),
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
        Shape::Ellipse(e) => {
            let (w, h) = e.diameters();
            let c = e.center();
            vec![Stroke {
                points: (0..96)
                    .map(|i| {
                        let (sin, cos) = (std::f64::consts::TAU * f64::from(i) / 96.0).sin_cos();
                        Point::new(c.x + w * 0.5 * cos, c.y + h * 0.5 * sin)
                    })
                    .collect(),
                guide: false,
                closed: true,
            }]
        }
        Shape::Division(d) => {
            let a = d.points()[0];
            let b = d.points()[1];
            let mut strokes = vec![Stroke::main(vec![a, b])];
            let (dx, dy) = (b.x - a.x, b.y - a.y);
            let len = dx.hypot(dy);
            if len > 0.0 {
                let half = (len / f64::from(d.parts()) / 3.0).min(10.0);
                let (x, y) = (-dy / len * half, dx / len * half);
                strokes.extend(d.marks().map(|p| {
                    Stroke::guide(vec![
                        Point::new(p.x - x, p.y - y),
                        Point::new(p.x + x, p.y + y),
                    ])
                }));
            }
            strokes
        }
        Shape::HeadRuler(r) => head_ruler_outline(r),
        Shape::Sheet(s) => sheet_outline(s),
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

/// Holgura (px) para que un extra justo sobre la coronilla o la planta no
/// cuente como mal colocado.
const EXTRA_SLACK: f64 = 1e-6;

/// Ficha del personaje: eje del cuerpo (coronilla→base, `Sheet::base`: la
/// planta si está y si no el suelo) con marcas en los extremos; con el punto
/// más alto, prolongación desde la coronilla hasta su proyección y, con la
/// planta, prolongación desde ella hasta la proyección del suelo (cada una
/// con su marca, y su guía si el punto no cae sobre el eje; una extra mal
/// colocada solo lleva la guía); por cada nivel presente (mentón, hombros, cintura, entrepierna, rodilla)
/// una marca perpendicular en la proyección del punto sobre el eje y, si el
/// punto no cae sobre él, una guía hasta esa proyección; segmento
/// hombro–hombro y camino del brazo (el del «otro hombro»).
fn sheet_outline(s: &Sheet) -> Vec<Stroke> {
    let (crown, base) = (s.crown(), s.base());
    let mut out = vec![Stroke::main(vec![crown, base])];
    let (dx, dy) = (base.x - crown.x, base.y - crown.y);
    let len = dx.hypot(dy);
    let axis = (len > 1e-9).then(|| (dx / len, dy / len));
    let at = |l: Landmark| s.point(l);

    // Semilongitud de las marcas: un cuarto de la cabeza si el mentón
    // cae entre la coronilla y el suelo; si no, una fracción de la estatura.
    let half = axis
        .and_then(|(ux, uy)| {
            let chin = at(Landmark::Chin)?;
            let t = (chin.x - crown.x) * ux + (chin.y - crown.y) * uy;
            (t > 0.0 && t < len).then_some(t * 0.25)
        })
        .unwrap_or(len * 0.03);

    // Marca perpendicular al eje centrada en `c` y guía desde `p`.
    let level = |out: &mut Vec<Stroke>, p: Point, with_guide: bool| {
        let Some((ux, uy)) = axis else { return };
        let t = (p.x - crown.x) * ux + (p.y - crown.y) * uy;
        let foot = Point::new(crown.x + ux * t, crown.y + uy * t);
        out.push(Stroke::main(vec![
            Point::new(foot.x - uy * half, foot.y + ux * half),
            Point::new(foot.x + uy * half, foot.y - ux * half),
        ]));
        if with_guide && p.distance_to(foot) > 0.5 {
            out.push(Stroke::guide(vec![p, foot]));
        }
    };

    level(&mut out, crown, false);
    level(&mut out, base, false);
    if let Some((ux, uy)) = axis {
        // Distancia de `p` a lo largo del eje desde la coronilla.
        let along = |p: Point| (p.x - crown.x) * ux + (p.y - crown.y) * uy;
        let foot_of = |p: Point| {
            let t = along(p);
            Point::new(crown.x + ux * t, crown.y + uy * t)
        };
        let extra = |out: &mut Vec<Stroke>, from: Point, p: Point, ok: bool| {
            let foot = foot_of(p);
            if ok {
                out.push(Stroke::main(vec![from, foot]));
                level(out, p, false);
            }
            if p.distance_to(foot) > 0.5 {
                out.push(Stroke::guide(vec![p, foot]));
            }
        };
        if let Some(top) = at(Landmark::Top) {
            extra(&mut out, crown, top, along(top) <= EXTRA_SLACK);
        }
        if s.has(Landmark::Sole) {
            let ground = s.ground();
            extra(&mut out, base, ground, along(ground) >= len - EXTRA_SLACK);
        }
    }
    if let Some(chin) = at(Landmark::Chin) {
        level(&mut out, chin, true);
    }
    let (a, b) = (at(Landmark::ShoulderA), at(Landmark::ShoulderB));
    if let (Some(a), Some(b)) = (a, b) {
        out.push(Stroke::main(vec![a, b]));
    }
    let shoulders = match (a, b) {
        (Some(a), Some(b)) => Some(Point::new((a.x + b.x) / 2.0, (a.y + b.y) / 2.0)),
        (Some(p), None) | (None, Some(p)) => Some(p),
        (None, None) => None,
    };
    if let Some(p) = shoulders {
        level(&mut out, p, true);
    }
    for l in [Landmark::Waist, Landmark::Crotch, Landmark::Knee] {
        if let Some(p) = at(l) {
            level(&mut out, p, true);
        }
    }
    if let Some(shoulder) = b {
        let path: Vec<Point> = [Some(shoulder), at(Landmark::Elbow), at(Landmark::Wrist)]
            .into_iter()
            .flatten()
            .collect();
        if path.len() >= 2 {
            out.push(Stroke::main(path));
        }
    }
    out
}

/// Puntos con los que se aproxima el óvalo del contorno.
const OVAL_POINTS: usize = 32;
/// Semieje menor del óvalo, en fracción del ancho.
const OVAL_MINOR: f64 = 0.18;

struct Oval {
    center: Point,
    /// Eje mayor unitario.
    u: (f64, f64),
    /// Perpendicular unitaria que apunta hacia arriba en la imagen.
    n: (f64, f64),
    /// Semiejes mayor y menor.
    a: f64,
    b: f64,
}

/// Geometría del óvalo de un contorno: centro, eje mayor unitario y
/// perpendicular que apunta hacia arriba en la imagen, semieje mayor y
/// semieje menor. `None` si el ancho es nulo.
fn girth_oval(pts: &[Point]) -> Option<Oval> {
    let [a, b] = [pts[0], pts[1]];
    let (dx, dy) = (b.x - a.x, b.y - a.y);
    let w = dx.hypot(dy);
    if w <= 1e-9 {
        return None;
    }
    let u = (dx / w, dy / w);
    let mut n = (-u.1, u.0);
    if n.1 > 0.0 || (n.1 == 0.0 && n.0 > 0.0) {
        n = (-n.0, -n.1);
    }
    let center = Point::new((a.x + b.x) / 2.0, (a.y + b.y) / 2.0);
    Some(Oval {
        center,
        u,
        n,
        a: w / 2.0,
        b: w * OVAL_MINOR,
    })
}

/// Contorno estimado: el segmento del ancho y, cerrado, el óvalo (elipse de
/// eje mayor el segmento) que sugiere el contorno. Con ancho nulo, solo el
/// segmento.
fn girth_outline(pts: &[Point]) -> Vec<Stroke> {
    let mut out = vec![Stroke::main(pts.to_vec())];
    if let Some(Oval {
        center: c,
        u,
        n,
        a,
        b,
    }) = girth_oval(pts)
    {
        let oval = (0..OVAL_POINTS)
            .map(|i| {
                let t = std::f64::consts::TAU * i as f64 / OVAL_POINTS as f64;
                let (x, y) = (t.cos() * a, t.sin() * b);
                Point::new(c.x + u.0 * x + n.0 * y, c.y + u.1 * x + n.1 * y)
            })
            .collect();
        out.push(Stroke {
            points: oval,
            guide: false,
            closed: true,
        });
    }
    out
}

/// Extremo superior del óvalo (la etiqueta se dibuja encima del ancla).
fn girth_top(pts: &[Point]) -> Point {
    match girth_oval(pts) {
        Some(o) => Point::new(o.center.x + o.n.0 * o.b, o.center.y + o.n.1 * o.b),
        None => Point::new((pts[0].x + pts[1].x) / 2.0, (pts[0].y + pts[1].y) / 2.0),
    }
}

/// Dónde anclar la etiqueta con el valor.
pub fn label_anchor(shape: &Shape) -> Option<Point> {
    let mid = |a: Point, b: Point| Point::new((a.x + b.x) / 2.0, (a.y + b.y) / 2.0);
    match shape {
        Shape::Girth(_) => Some(girth_top(shape.points())),
        Shape::Distance(_) | Shape::Projected(_) | Shape::Division(_) => {
            let main = outline(shape).into_iter().next()?;
            Some(mid(main.points[0], main.points[1]))
        }
        Shape::Polyline(p) => Some(path_midpoint(p.points())),
        Shape::Ellipse(e) => {
            let c = e.center();
            Some(Point::new(c.x, c.y - e.diameters().1 * 0.5))
        }

        Shape::Angle(a) => Some(a.points()[1]),
        // La etiqueta se dibuja por encima del ancla: en la coronilla queda
        // sobre la cabeza y no tapa el esqueleto.
        Shape::HeadRuler(r) => Some(r.crown()),
        Shape::Sheet(s) => Some(sheet_label_anchor(s)),
        Shape::Rectangle(r) => {
            let [a, b] = [r.points()[0], r.points()[1]];
            Some(Point::new((a.x + b.x) / 2.0, a.y.min(b.y)))
        }
        Shape::Ratio(_) => None,
    }
}

/// El punto más alto de la figura: el punto más alto marcado si está por
/// encima de la coronilla, si no la coronilla.
fn sheet_label_anchor(s: &Sheet) -> Point {
    let crown = s.crown();
    let base = s.base();
    let (dx, dy) = (base.x - crown.x, base.y - crown.y);
    let len = dx.hypot(dy);
    match s.point(Landmark::Top) {
        Some(top)
            if len > 1e-9
                && ((top.x - crown.x) * dx + (top.y - crown.y) * dy) / len <= EXTRA_SLACK =>
        {
            top
        }
        _ => crown,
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
        assert_eq!(label_anchor(&s), Some(Point::new(0.0, 0.0)));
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

#[cfg(test)]
mod sheet_tests {
    use super::*;

    fn sheet(pts: &[(Landmark, f64, f64)]) -> Shape {
        let pairs: Vec<_> = pts.iter().map(|&(l, x, y)| (l, Point::new(x, y))).collect();
        Shape::sheet(&pairs).unwrap()
    }

    const CROWN: (Landmark, f64, f64) = (Landmark::Crown, 100.0, 0.0);
    const GROUND: (Landmark, f64, f64) = (Landmark::Ground, 100.0, 200.0);

    fn guides(o: &[Stroke]) -> Vec<&Stroke> {
        o.iter().filter(|s| s.guide).collect()
    }

    #[test]
    fn full_vertical_sheet_has_no_guides_when_all_on_the_axis() {
        let s = sheet(&[
            CROWN,
            GROUND,
            (Landmark::Chin, 100.0, 25.0),
            (Landmark::ShoulderA, 80.0, 50.0),
            (Landmark::ShoulderB, 120.0, 50.0),
            (Landmark::Elbow, 125.0, 80.0),
            (Landmark::Wrist, 130.0, 110.0),
            (Landmark::Waist, 100.0, 100.0),
            (Landmark::Crotch, 100.0, 110.0),
            (Landmark::Knee, 100.0, 150.0),
        ]);
        let o = outline(&s);
        assert!(guides(&o).is_empty());
        // Eje, 2 extremos, mentón, segmento y nivel de hombros, cintura,
        // entrepierna, rodilla y brazo.
        assert_eq!(o.len(), 10);
        assert_eq!(
            o[0].points,
            vec![Point::new(100.0, 0.0), Point::new(100.0, 200.0)]
        );
        // Marca del mentón: y = 25, semilongitud 0,25 × 25.
        let chin = &o[3];
        assert!((chin.points[0].y - 25.0).abs() < 1e-9);
        assert!((chin.points[0].x - 93.75).abs() < 1e-9);
        assert!((chin.points[1].x - 106.25).abs() < 1e-9);
        assert_eq!(
            o[4].points,
            vec![Point::new(80.0, 50.0), Point::new(120.0, 50.0)]
        );
        assert_eq!(
            o[9].points,
            vec![
                Point::new(120.0, 50.0),
                Point::new(125.0, 80.0),
                Point::new(130.0, 110.0)
            ]
        );
        assert_eq!(label_anchor(&s), Some(Point::new(100.0, 0.0)));
        assert!(!is_length(&s));
        assert_eq!(unit_segment(&s), None);
    }

    #[test]
    fn points_off_the_axis_get_guides_to_their_projection() {
        let s = sheet(&[CROWN, GROUND, (Landmark::Waist, 130.0, 100.0)]);
        let o = outline(&s);
        let g = guides(&o);
        assert_eq!(g.len(), 1);
        assert_eq!(
            g[0].points,
            vec![Point::new(130.0, 100.0), Point::new(100.0, 100.0)]
        );
    }

    #[test]
    fn a_single_shoulder_has_a_level_mark_and_no_segment_or_arm() {
        let s = sheet(&[CROWN, GROUND, (Landmark::ShoulderA, 80.0, 50.0)]);
        let o = outline(&s);
        // Eje, 2 extremos y la marca del nivel; guía hasta el eje.
        assert_eq!(o.len(), 5);
        assert_eq!(guides(&o).len(), 1);
        assert!(o.iter().all(|s| s.points.len() == 2));
        assert!(!o
            .iter()
            .any(|s| s.points == vec![Point::new(80.0, 50.0), Point::new(80.0, 50.0)]));
    }

    #[test]
    fn arm_path_skips_a_missing_elbow_and_needs_the_second_shoulder() {
        let base = [CROWN, GROUND];
        let with = |extra: &[(Landmark, f64, f64)]| {
            let mut v = base.to_vec();
            v.extend_from_slice(extra);
            outline(&sheet(&v))
        };
        let last = |o: &[Stroke]| o.last().unwrap().points.clone();
        let (b, e, w) = (
            (Landmark::ShoulderB, 120.0, 50.0),
            (Landmark::Elbow, 125.0, 80.0),
            (Landmark::Wrist, 130.0, 110.0),
        );
        assert_eq!(
            last(&with(&[b, w])),
            vec![Point::new(120.0, 50.0), Point::new(130.0, 110.0)]
        );
        assert_eq!(
            last(&with(&[b, e])),
            vec![Point::new(120.0, 50.0), Point::new(125.0, 80.0)]
        );
        // Sin ShoulderB (codo y muñeca sueltos) no hay brazo.
        let o = with(&[e, w]);
        assert!(o.iter().all(|s| s.points.len() == 2));
        assert_eq!(o.len(), 3);
        // Con solo ShoulderB: ni camino.
        assert!(with(&[b]).iter().all(|s| s.points.len() == 2));
    }

    #[test]
    fn only_the_required_points_draw_the_axis_with_end_marks() {
        let s = sheet(&[CROWN, GROUND]);
        let o = outline(&s);
        assert_eq!(o.len(), 3);
        // Sin mentón: semilongitud 0,03 × 200.
        assert!((o[1].points[0].x - 94.0).abs() < 1e-9);
        assert!((o[1].points[1].x - 106.0).abs() < 1e-9);
        assert!(guides(&o).is_empty());
    }

    #[test]
    fn degenerate_axis_draws_only_the_axis_and_what_does_not_depend_on_it() {
        let s = sheet(&[
            (Landmark::Crown, 50.0, 50.0),
            (Landmark::Ground, 50.0, 50.0),
            (Landmark::Waist, 60.0, 50.0),
            (Landmark::ShoulderA, 10.0, 10.0),
            (Landmark::ShoulderB, 30.0, 10.0),
            (Landmark::Wrist, 30.0, 40.0),
        ]);
        let o = outline(&s);
        // Eje, segmento de hombros y brazo; sin marcas ni guías.
        assert_eq!(o.len(), 3);
        assert!(guides(&o).is_empty());
    }

    const C: (Landmark, f64, f64) = (Landmark::Crown, 100.0, 50.0);
    const G: (Landmark, f64, f64) = (Landmark::Ground, 100.0, 300.0);

    #[test]
    fn both_extras_extend_the_axis_to_top_and_ground() {
        let s = sheet(&[
            C,
            G,
            (Landmark::Top, 100.0, 20.0),
            (Landmark::Sole, 100.0, 250.0),
        ]);
        let o = outline(&s);
        assert!(guides(&o).is_empty());
        assert_eq!(o.len(), 7);
        // El eje del cuerpo va de la coronilla a la planta.
        assert_eq!(
            o[0].points,
            vec![Point::new(100.0, 50.0), Point::new(100.0, 250.0)]
        );
        assert_eq!(
            o[3].points,
            vec![Point::new(100.0, 50.0), Point::new(100.0, 20.0)]
        );
        assert!((o[4].points[0].y - 20.0).abs() < 1e-9);
        assert_eq!(
            o[5].points,
            vec![Point::new(100.0, 250.0), Point::new(100.0, 300.0)]
        );
        assert!((o[6].points[0].y - 300.0).abs() < 1e-9);
        // Etiqueta sobre el punto más alto.
        assert_eq!(label_anchor(&s), Some(Point::new(100.0, 20.0)));
    }

    #[test]
    fn only_top_extends_upwards_with_a_guide_when_off_axis() {
        let s = sheet(&[C, G, (Landmark::Top, 120.0, 20.0)]);
        let o = outline(&s);
        assert_eq!(
            o[0].points,
            vec![Point::new(100.0, 50.0), Point::new(100.0, 300.0)]
        );
        assert_eq!(o.len(), 6);
        assert_eq!(
            o[3].points,
            vec![Point::new(100.0, 50.0), Point::new(100.0, 20.0)]
        );
        let g = guides(&o);
        assert_eq!(g.len(), 1);
        assert_eq!(
            g[0].points,
            vec![Point::new(120.0, 20.0), Point::new(100.0, 20.0)]
        );
        assert_eq!(label_anchor(&s), Some(Point::new(120.0, 20.0)));
    }

    #[test]
    fn only_sole_moves_the_axis_end_and_extends_to_the_ground() {
        let s = sheet(&[C, G, (Landmark::Sole, 100.0, 250.0)]);
        let o = outline(&s);
        assert_eq!(
            o[0].points,
            vec![Point::new(100.0, 50.0), Point::new(100.0, 250.0)]
        );
        assert_eq!(o.len(), 5);
        assert_eq!(
            o[3].points,
            vec![Point::new(100.0, 250.0), Point::new(100.0, 300.0)]
        );
        assert!(guides(&o).is_empty());
        assert_eq!(label_anchor(&s), Some(Point::new(100.0, 50.0)));
    }

    #[test]
    fn misplaced_extras_have_only_the_guide() {
        // Punto más alto por debajo de la coronilla y suelo por encima de
        // la planta, los dos fuera del eje.
        let s = sheet(&[
            C,
            G,
            (Landmark::Top, 110.0, 80.0),
            (Landmark::Sole, 100.0, 250.0),
        ]);
        let o = outline(&s);
        let g = guides(&o);
        assert_eq!(g.len(), 1);
        assert_eq!(
            g[0].points,
            vec![Point::new(110.0, 80.0), Point::new(100.0, 80.0)]
        );
        // Eje, marcas de coronilla y planta, guía y la prolongación del suelo.
        assert_eq!(o.len(), 6);
        assert_eq!(label_anchor(&s), Some(Point::new(100.0, 50.0)));

        let s = sheet(&[
            C,
            (Landmark::Ground, 130.0, 200.0),
            (Landmark::Sole, 100.0, 250.0),
        ]);
        let o = outline(&s);
        assert_eq!(o.len(), 4);
        assert_eq!(
            guides(&o)[0].points,
            vec![Point::new(130.0, 200.0), Point::new(100.0, 200.0)]
        );
    }
}

#[cfg(test)]
mod girth_tests {
    use super::*;

    fn girth(a: (f64, f64), b: (f64, f64)) -> Shape {
        Shape::from_points(
            medidas_core::ToolKind::Girth,
            vec![Point::new(a.0, a.1), Point::new(b.0, b.1)],
        )
        .unwrap()
    }

    #[test]
    fn horizontal_girth_has_segment_and_a_closed_symmetric_oval() {
        let s = girth((0.0, 100.0), (100.0, 100.0));
        let o = outline(&s);
        assert_eq!(o.len(), 2);
        assert!(!o[0].closed && !o[0].guide);
        assert_eq!(o[0].points.len(), 2);
        let oval = &o[1];
        assert!(oval.closed && !oval.guide);
        assert_eq!(oval.points.len(), OVAL_POINTS);
        let xs = oval.points.iter().map(|p| p.x);
        let ys = oval.points.iter().map(|p| p.y);
        let (xmin, xmax) = (
            xs.clone().fold(f64::MAX, f64::min),
            xs.fold(f64::MIN, f64::max),
        );
        let (ymin, ymax) = (
            ys.clone().fold(f64::MAX, f64::min),
            ys.fold(f64::MIN, f64::max),
        );
        assert!(xmin.abs() < 1e-9 && (xmax - 100.0).abs() < 1e-9);
        // Semieje menor 0,18 × 100 = 18, centrado en y = 100.
        assert!((ymin - 82.0).abs() < 1e-9 && (ymax - 118.0).abs() < 1e-9);
        // Simétrico respecto al centro.
        for i in 0..OVAL_POINTS / 2 {
            let (p, q) = (oval.points[i], oval.points[i + OVAL_POINTS / 2]);
            assert!((p.x + q.x - 100.0).abs() < 1e-9 && (p.y + q.y - 200.0).abs() < 1e-9);
        }
        assert_eq!(label_anchor(&s), Some(Point::new(50.0, 82.0)));
    }

    #[test]
    fn tilted_girth_oval_follows_the_segment_and_label_stays_above() {
        let s = girth((0.0, 0.0), (60.0, 80.0));
        let o = outline(&s);
        let center = Point::new(30.0, 40.0);
        // Todos los puntos cumplen la ecuación de la elipse girada.
        let (u, n) = ((0.6, 0.8), (-0.8, 0.6));
        for p in &o[1].points {
            let (dx, dy) = (p.x - center.x, p.y - center.y);
            let (x, y) = (dx * u.0 + dy * u.1, dx * n.0 + dy * n.1);
            let k = (x / 50.0).powi(2) + (y / 18.0).powi(2);
            assert!((k - 1.0).abs() < 1e-9, "fuera de la elipse: {k}");
        }
        // Ancla: extremo del semieje menor que mira hacia arriba.
        let anchor = label_anchor(&s).unwrap();
        assert!(anchor.y < center.y);
        assert!((anchor.distance_to(center) - 18.0).abs() < 1e-9);
    }

    #[test]
    fn vertical_girth_anchor_is_on_the_axis_side_and_degenerate_has_only_segment() {
        let s = girth((10.0, 0.0), (10.0, 50.0));
        assert_eq!(outline(&s).len(), 2);
        let a = label_anchor(&s).unwrap();
        assert!((a.distance_to(Point::new(10.0, 25.0)) - 9.0).abs() < 1e-9);
        let d = girth((5.0, 5.0), (5.0, 5.0));
        let o = outline(&d);
        assert_eq!(o.len(), 1);
        assert_eq!(label_anchor(&d), Some(Point::new(5.0, 5.0)));
        assert!(!is_length(&s));
        assert_eq!(unit_segment(&s), None);
    }
}
