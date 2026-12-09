use super::*;
use crate::app::Editor;
use crate::domain::tools::{Shape, ToolInput, ToolKind};
use crate::domain::{LengthUnit, RealLength, ReferenceSource};

fn p(x: f64, y: f64) -> Point {
    Point::new(x, y)
}

fn perimeter(a: f64, b: f64) -> f64 {
    ellipse_perimeter(a, b).0
}

/// Perímetro de referencia: regla del trapecio sobre la integral completa
/// ∫₀^{2π} √(a² sin² t + b² cos² t) dt. El integrando es periódico y
/// analítico, así que converge exponencialmente: con 4096 nodos el
/// resultado es exacto hasta el redondeo de `f64`.
fn reference_perimeter(a: f64, b: f64) -> f64 {
    let n = 4096;
    let dt = 2.0 * PI / n as f64;
    (0..n)
        .map(|i| {
            let t = i as f64 * dt;
            (a * a * t.sin().powi(2) + b * b * t.cos().powi(2)).sqrt()
        })
        .sum::<f64>()
        * dt
}

#[test]
fn circle_is_exact() {
    for r in [0.5, 1.0, 37.0, 1234.5] {
        assert_eq!(perimeter(r, r), 2.0 * PI * r);
    }
}

#[test]
fn ellipse_matches_numeric_integration() {
    // Proporciones de cuerpo: error relativo por debajo de 10⁻⁹.
    for (a, b) in [(50.0, 38.0), (50.0, 34.0), (10.0, 5.0), (3.0, 2.9)] {
        let got = perimeter(a, b);
        let want = reference_perimeter(a, b);
        assert!(
            ((got - want) / want).abs() < 1e-9,
            "{a}×{b}: {got} ≠ {want}"
        );
    }
    // Muy aplanada: Ramanujan sigue a menos de 5·10⁻⁴ (4a en el límite).
    let (got, want) = (perimeter(1.0, 0.0), 4.0);
    assert!(((got - want) / want).abs() < 5e-4, "{got}");
    let (got, want) = (perimeter(1.0, 0.1), reference_perimeter(1.0, 0.1));
    assert!(((got - want) / want).abs() < 1e-4, "{got} ≠ {want}");
}

#[test]
fn perimeter_is_symmetric() {
    for (a, b) in [(50.0, 38.0), (1.0, 0.2), (7.0, 7.5)] {
        let (pab, da_ab, db_ab) = ellipse_perimeter(a, b);
        let (pba, da_ba, db_ba) = ellipse_perimeter(b, a);
        assert!((pab - pba).abs() <= 1e-12 * pab);
        assert!((da_ab - db_ba).abs() < 1e-12 && (db_ab - da_ba).abs() < 1e-12);
    }
    assert_eq!(ellipse_perimeter(0.0, 0.0), (0.0, 0.0, 0.0));
}

#[test]
fn gradient_matches_finite_differences() {
    for (a, b) in [
        (50.0, 38.0),
        (50.0, 34.0),
        (10.0, 1.0),
        (1.0, 10.0),
        (5.0, 5.0),
    ] {
        let (_, da, db) = ellipse_perimeter(a, b);
        let h = 1e-5 * a.max(b);
        let num_a = (perimeter(a + h, b) - perimeter(a - h, b)) / (2.0 * h);
        let num_b = (perimeter(a, b + h) - perimeter(a, b - h)) / (2.0 * h);
        assert!((da - num_a).abs() < 1e-7, "∂a {a}×{b}: {da} ≠ {num_a}");
        assert!((db - num_b).abs() < 1e-7, "∂b {a}×{b}: {db} ≠ {num_b}");
        // Homogénea de grado 1 (Euler): a·P_a + b·P_b = P.
        assert!((a * da + b * db - perimeter(a, b)).abs() < 1e-9 * perimeter(a, b));
    }
}

#[test]
fn zones_have_names_and_wide_assumed_ratios() {
    let names: Vec<&str> = GirthZone::ALL.iter().map(|z| z.name()).collect();
    assert_eq!(names, ["Busto", "Cintura", "Cadera", "Extremidad o cuello"]);
    for zone in GirthZone::ALL {
        let r = zone.assumed_depth_ratio();
        assert!(r.value > 0.0 && r.value <= 1.0, "{zone:?}");
        assert!(r.margin >= 0.08, "{zone:?}: tolerancia demasiado estrecha");
    }
    assert_eq!(
        GirthZone::Waist.assumed_depth_ratio(),
        Estimate::new(0.76, 0.12)
    );
}

/// Editor con una imagen sin calibrar y error de marcado `e`.
fn editor(e: f64) -> (Editor, ImageId) {
    let mut ed = Editor::new();
    let img = ed.add_image("a", vec![1], 1000, 1000).unwrap();
    ed.set_marking_error(e).unwrap();
    (ed, img)
}

fn estimates(ed: &Editor, img: ImageId, id: MeasurementId) -> Result<GirthEstimates, DomainError> {
    let (_, m) = ed.document().find_measurement(id).unwrap();
    let Shape::Girth(g) = m.shape() else {
        panic!("se esperaba un contorno");
    };
    g.estimates(ed.document(), img)
}

fn add_girth(
    ed: &mut Editor,
    img: ImageId,
    w: f64,
    zone: GirthZone,
    depth: Option<MeasurementId>,
) -> MeasurementId {
    let shape = Shape::girth(p(10.0, 500.0), p(10.0 + w, 500.0), zone, depth).unwrap();
    ed.add_measurement(img, shape).unwrap()
}

fn add_distance(ed: &mut Editor, img: ImageId, len: f64) -> MeasurementId {
    let shape = Shape::from_points(ToolKind::Distance, vec![p(0.0, 0.0), p(0.0, len)]).unwrap();
    ed.add_measurement(img, shape).unwrap()
}

#[test]
fn each_zone_with_assumed_depth() {
    let (mut ed, img) = editor(0.0);
    for zone in GirthZone::ALL {
        let id = add_girth(&mut ed, img, 100.0, zone, None);
        let g = estimates(&ed, img, id).unwrap();
        let r = zone.assumed_depth_ratio();
        assert_eq!(g.zone, zone);
        assert!(g.depth_assumed);
        assert_eq!(g.width, Estimate::exact(100.0));
        assert!((g.depth.value - 100.0 * r.value).abs() < 1e-12);
        // Sin error de marcado, el margen de la profundidad es solo el de
        // la proporción supuesta.
        assert!((g.depth.margin - 100.0 * r.margin).abs() < 1e-12);
        let (want, _, pb) = ellipse_perimeter(50.0, 50.0 * r.value);
        assert!((g.perimeter.value - want).abs() < 1e-12);
        let margin = (pb * 50.0 * r.margin).hypot(GIRTH_MODEL_UNCERTAINTY * want);
        assert!((g.perimeter.margin - margin).abs() < 1e-9, "{zone:?}");
    }
}

#[test]
fn linked_depth_in_the_same_image() {
    let (mut ed, img) = editor(0.0);
    let depth = add_distance(&mut ed, img, 60.0);
    let id = add_girth(&mut ed, img, 100.0, GirthZone::Hip, Some(depth));
    let g = estimates(&ed, img, id).unwrap();
    assert!(!g.depth_assumed);
    assert_eq!(g.depth, Estimate::exact(60.0));
    let want = perimeter(50.0, 30.0);
    assert!((g.perimeter.value - want).abs() < 1e-12);
    // Sin error de marcado y con profundidad exacta: solo el modelo.
    assert_eq!(
        g.perimeter.margin,
        GIRTH_MODEL_UNCERTAINTY * g.perimeter.value
    );
}

fn calibrate(ed: &mut Editor, img: ImageId, px: f64, cm: f64) {
    ed.add_reference(
        img,
        ReferenceSource::CharacterHeight,
        vec![p(900.0, 0.0), p(900.0, px)],
        RealLength::new(cm, LengthUnit::Centimeter).unwrap(),
    )
    .unwrap();
}

#[test]
fn linked_depth_in_another_calibrated_image() {
    let (mut ed, front) = editor(0.0);
    let side = ed.add_image("perfil", vec![2], 1000, 1000).unwrap();
    let depth = add_distance(&mut ed, side, 120.0);
    let id = add_girth(&mut ed, front, 100.0, GirthZone::Waist, Some(depth));
    // Ninguna calibrada, luego solo una: no se pueden comparar.
    assert_eq!(
        estimates(&ed, front, id),
        Err(DomainError::IncomparableScales)
    );
    calibrate(&mut ed, front, 340.0, 170.0); // 0,5 cm/px
    assert_eq!(
        estimates(&ed, front, id),
        Err(DomainError::IncomparableScales)
    );
    calibrate(&mut ed, side, 680.0, 170.0); // 0,25 cm/px
                                            // 120 px de perfil = 30 cm = 60 px de la vista de frente.
    let g = estimates(&ed, front, id).unwrap();
    assert!((g.depth.value - 60.0).abs() < 1e-9);
    assert!((g.perimeter.value - perimeter(50.0, 30.0)).abs() < 1e-9);
    // Y en centímetros: elipse de 50 × 30 cm.
    ed.set_display_unit(front, crate::domain::Unit::Length(LengthUnit::Centimeter))
        .unwrap();
    let crate::domain::Reading::Girth(r) = ed.document().evaluate(front, id).unwrap() else {
        panic!("se esperaba un contorno");
    };
    assert_eq!(r.perimeter.symbol, "cm");
    assert!((r.perimeter.value - perimeter(25.0, 15.0)).abs() < 1e-9);
    assert!((r.depth.value - 30.0).abs() < 1e-9);
    assert!((r.width.value - 50.0).abs() < 1e-9);
    // Sin la calibración del perfil vuelve a fallar.
    let refs: Vec<_> = ed.document().image(side).unwrap().references().to_vec();
    ed.remove_reference(side, refs[0].id()).unwrap();
    assert_eq!(
        estimates(&ed, front, id),
        Err(DomainError::IncomparableScales)
    );
}

/// La incertidumbre de la escala del perfil entra en la profundidad; la de
/// la vista de frente no (la aplica una sola vez la conversión final).
#[test]
fn cross_image_depth_carries_only_its_own_scale_uncertainty() {
    let (mut ed, front) = editor(0.0);
    let side = ed.add_image("perfil", vec![2], 1000, 1000).unwrap();
    let tol = |cm: f64, t: f64| RealLength::with_tolerance(cm, t, LengthUnit::Centimeter).unwrap();
    ed.add_reference(
        front,
        ReferenceSource::CharacterHeight,
        vec![p(900.0, 0.0), p(900.0, 340.0)],
        tol(170.0, 3.4), // ±2 %
    )
    .unwrap();
    ed.add_reference(
        side,
        ReferenceSource::CharacterHeight,
        vec![p(900.0, 0.0), p(900.0, 680.0)],
        tol(170.0, 1.7), // ±1 %
    )
    .unwrap();
    let depth = add_distance(&mut ed, side, 120.0);
    let id = add_girth(&mut ed, front, 100.0, GirthZone::Waist, Some(depth));
    let g = estimates(&ed, front, id).unwrap();
    let rel_side = match ed.document().calibration(side) {
        Some(Calibration::Uniform(s)) => s.relative_uncertainty(),
        None => unreachable!(),
    };
    assert!(rel_side > 0.0);
    assert!((g.depth.margin - 60.0 * rel_side).abs() < 1e-9);
}

#[test]
fn degenerate_girths_fail_on_evaluation_only() {
    let (mut ed, img) = editor(1.0);
    // Construir y mover a posiciones degeneradas se admite.
    let id = add_girth(&mut ed, img, 0.0, GirthZone::Waist, None);
    assert_eq!(estimates(&ed, img, id), Err(DomainError::DegenerateGirth));
    ed.move_point(img, id, 1, p(110.0, 500.0)).unwrap();
    assert!(estimates(&ed, img, id).is_ok());
    // Profundidad enlazada nula.
    let zero = add_distance(&mut ed, img, 0.0);
    ed.set_girth_depth(img, id, Some(zero)).unwrap();
    assert_eq!(estimates(&ed, img, id), Err(DomainError::DegenerateGirth));
    // Ancho nulo con enlace: también degenerado.
    let depth = add_distance(&mut ed, img, 40.0);
    ed.set_girth_depth(img, id, Some(depth)).unwrap();
    ed.move_point(img, id, 1, p(10.0, 500.0)).unwrap();
    assert_eq!(estimates(&ed, img, id), Err(DomainError::DegenerateGirth));
}

/// σ del perímetro sin el término del modelo, por diferencias finitas sobre
/// las cuatro coordenadas (σ cada una) y, si la profundidad es supuesta,
/// sobre la proporción (σ_r); con enlace, la profundidad aporta σ_d.
fn numeric_sigma(w: f64, depth: Option<(f64, f64)>, zone: GirthZone, sigma: f64) -> f64 {
    // Bordes en (0, 0) y (w, 0); cada coordenada se perturba por separado.
    let p_of = |x0: f64, y0: f64, x1: f64, y1: f64, d: Option<f64>, r: f64| {
        let width = (x1 - x0).hypot(y1 - y0);
        let d = d.unwrap_or(width * r);
        perimeter(width / 2.0, d / 2.0)
    };
    let r = zone.assumed_depth_ratio();
    let d = depth.map(|(v, _)| v);
    let h = 1e-6;
    let base = [0.0, 0.0, w, 0.0];
    let mut sum = 0.0;
    for i in 0..4 {
        let (mut up, mut down) = (base, base);
        up[i] += h;
        down[i] -= h;
        let der = (p_of(up[0], up[1], up[2], up[3], d, r.value)
            - p_of(down[0], down[1], down[2], down[3], d, r.value))
            / (2.0 * h);
        sum += (der * sigma).powi(2);
    }
    match depth {
        None => {
            let der = (p_of(0.0, 0.0, w, 0.0, None, r.value + h)
                - p_of(0.0, 0.0, w, 0.0, None, r.value - h))
                / (2.0 * h);
            sum += (der * r.margin).powi(2);
        }
        Some((v, s)) => {
            let der =
                (perimeter(w / 2.0, (v + h) / 2.0) - perimeter(w / 2.0, (v - h) / 2.0)) / (2.0 * h);
            sum += (der * s).powi(2);
        }
    }
    sum.sqrt()
}

#[test]
fn margins_match_numeric_propagation() {
    let sigma = 1.5;
    let (mut ed, img) = editor(sigma);
    for zone in GirthZone::ALL {
        let id = add_girth(&mut ed, img, 100.0, zone, None);
        let g = estimates(&ed, img, id).unwrap();
        let model = GIRTH_MODEL_UNCERTAINTY * g.perimeter.value;
        let got = (g.perimeter.margin.powi(2) - model.powi(2)).sqrt();
        let want = numeric_sigma(100.0, None, zone, sigma);
        assert!((got - want).abs() < 1e-5 * want, "{zone:?}: {got} ≠ {want}");
    }
    let depth = add_distance(&mut ed, img, 70.0);
    let id = add_girth(&mut ed, img, 100.0, GirthZone::Bust, Some(depth));
    let g = estimates(&ed, img, id).unwrap();
    // La profundidad enlazada lleva el σ de una distancia.
    assert!((g.depth.margin - sigma * 2f64.sqrt()).abs() < 1e-12);
    let model = GIRTH_MODEL_UNCERTAINTY * g.perimeter.value;
    let got = (g.perimeter.margin.powi(2) - model.powi(2)).sqrt();
    let want = numeric_sigma(100.0, Some((70.0, g.depth.margin)), GirthZone::Bust, sigma);
    assert!((got - want).abs() < 1e-5 * want, "{got} ≠ {want}");
}

#[test]
fn marking_error_widens_and_assumed_depth_is_wider_than_linked() {
    for e in [0.0, 1.0] {
        let (mut ed, img) = editor(e);
        let assumed = add_girth(&mut ed, img, 100.0, GirthZone::Waist, None);
        let depth = add_distance(&mut ed, img, 76.0);
        let linked = add_girth(&mut ed, img, 100.0, GirthZone::Waist, Some(depth));
        let a = estimates(&ed, img, assumed).unwrap();
        let l = estimates(&ed, img, linked).unwrap();
        // Misma geometría: mismo perímetro, más margen al suponer.
        assert!((a.perimeter.value - l.perimeter.value).abs() < 1e-9);
        assert!(a.perimeter.margin > l.perimeter.margin, "e = {e}");
        let model = GIRTH_MODEL_UNCERTAINTY * l.perimeter.value;
        if e == 0.0 {
            assert_eq!(l.perimeter.margin, model);
        } else {
            assert!(l.perimeter.margin > model * (1.0 + 1e-6));
        }
    }
}

#[test]
fn shape_integration() {
    assert_eq!(ToolKind::Girth.name(), "Contorno");
    assert_eq!(
        ToolKind::Girth.input(),
        ToolInput::Points { min: 2, max: 2 }
    );
    let pos = |k| ToolKind::ALL.iter().position(|&x| x == k).unwrap();
    assert_eq!(pos(ToolKind::Girth) + 1, pos(ToolKind::Ratio));

    let mut shape = Shape::from_points(ToolKind::Girth, vec![p(0.0, 0.0), p(30.0, 40.0)]).unwrap();
    assert_eq!(shape.kind(), ToolKind::Girth);
    let Shape::Girth(g) = &shape else {
        unreachable!()
    };
    assert_eq!((g.zone(), g.depth()), (GirthZone::Waist, None));
    assert_eq!(g.width_px(), 50.0);
    let link = MeasurementId::from_raw(7);
    let g2 = g.clone().with_zone(GirthZone::Hip).with_depth(Some(link));
    assert_eq!((g2.zone(), g2.depth()), (GirthZone::Hip, Some(link)));
    assert_eq!(g2.points(), g.points());
    assert_eq!(
        Shape::girth(p(0.0, 0.0), p(30.0, 40.0), GirthZone::Hip, Some(link)),
        Ok(Shape::Girth(g2))
    );
    assert_eq!(
        Shape::girth(p(f64::NAN, 0.0), p(1.0, 1.0), GirthZone::Hip, None),
        Err(DomainError::InvalidPoint)
    );
    // No es una longitud recta ni una herramienta puramente geométrica.
    assert_eq!(shape.length_px(0.0), None);
    assert_eq!(shape.head_estimates(0.0), None);
    assert_eq!(shape.raw_geometry(0.0), None);
    shape.set_point(0, p(10.0, 10.0)).unwrap();
    assert_eq!(shape.points()[0], p(10.0, 10.0));
    assert!(shape.set_point(2, p(0.0, 0.0)).is_err());
}
