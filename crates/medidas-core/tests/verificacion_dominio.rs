//! Tests de verificación del dominio con valores calculados a mano, usando
//! solo la API pública.

use medidas_core::{
    Calibration, Editor, ImageId, LengthUnit, Point, Reading, RealLength, ReferenceSource, Shape,
    ToolKind, Unit,
};

fn p(x: f64, y: f64) -> Point {
    Point::new(x, y)
}

fn editor(marking: f64) -> (Editor, ImageId) {
    let mut ed = Editor::new();
    ed.set_marking_error(marking).unwrap();
    let img = ed.add_image("img", vec![0u8; 4], 1000, 1000).unwrap();
    (ed, img)
}

fn add_ref(ed: &mut Editor, img: ImageId, px: f64, cm: f64, tol: f64) {
    ed.add_reference(
        img,
        ReferenceSource::CharacterHeight,
        vec![p(0.0, 0.0), p(0.0, px)],
        RealLength::with_tolerance(cm, tol, LengthUnit::Centimeter).unwrap(),
    )
    .unwrap();
}

fn uniform(ed: &Editor, img: ImageId) -> (f64, f64, f64) {
    let Calibration::Uniform(s) = ed.document().calibration(img).unwrap() else {
        panic!("calibración no uniforme");
    };
    (
        s.meters_per_pixel(),
        s.relative_uncertainty(),
        s.discrepancy(),
    )
}

fn close(a: f64, b: f64, rel: f64) -> bool {
    (a - b).abs() <= rel * b.abs().max(1e-300)
}

/// Dos referencias coherentes con la misma incertidumbre: escala media y
/// incertidumbre σ/√2 (no hay dispersión).
#[test]
fn two_identical_references_halve_the_variance() {
    let (mut ed, img) = editor(0.0);
    add_ref(&mut ed, img, 100.0, 50.0, 1.0); // 0,005 m/px ± 2 %
    add_ref(&mut ed, img, 200.0, 100.0, 2.0); // 0,005 m/px ± 2 %
    let (mpp, rel, disc) = uniform(&ed, img);
    assert!(close(mpp, 0.005, 1e-12), "{mpp}");
    assert!(close(rel, 0.02 / 2f64.sqrt(), 1e-9), "{rel}");
    assert!(disc.abs() < 1e-12);
}

/// Media ponderada calculada a mano: 0,005 m/px ± 2 % y 0,0052 m/px ± 4 %.
/// σ absolutas: σ1 = 1e-4, σ2 = 2,08e-4 (σ1² = 1e-8, σ2² = 4,3264e-8).
/// Pesos 1/σ² → media = (s1·σ2² + s2·σ1²)/(σ1² + σ2²) = 0,0050375488.
/// σ_est = √(σ1²σ2²/(σ1² + σ2²)) = 9,01253e-5 → rel_est = 0,0178907.
/// χ² = (s1 − s2)²/(σ1² + σ2²) = 0,751 < n − 1 = 1 → Birge = 1: rel = rel_est.
#[test]
fn weighted_mean_by_hand() {
    let (mut ed, img) = editor(0.0);
    add_ref(&mut ed, img, 100.0, 50.0, 1.0);
    add_ref(&mut ed, img, 100.0, 52.0, 2.08);
    let (mpp, rel, disc) = uniform(&ed, img);
    assert!(close(mpp, 0.005_037_548_813, 1e-9), "{mpp}");
    // Discrepancia (max - min) / media = 0,0002 / 0,0050375488.
    assert!(close(disc, 0.039_701_848_54, 1e-9), "{disc}");
    assert!(close(rel, 0.017_890_693_63, 1e-9), "{rel}");
}

/// Referencias exactas sin error de marcado (varianza nominal cero) que
/// discrepan: nada de infinitos ni NaN, y la discrepancia se refleja en la
/// incertidumbre.
#[test]
fn exact_references_with_zero_marking_error_stay_finite() {
    let (mut ed, img) = editor(0.0);
    add_ref(&mut ed, img, 100.0, 50.0, 0.0);
    add_ref(&mut ed, img, 100.0, 51.0, 0.0);
    let (mpp, rel, disc) = uniform(&ed, img);
    assert!(mpp.is_finite() && rel.is_finite() && disc.is_finite());
    // σ_i = 1e-9·s_i (suelo de incertidumbre) → media
    // s1·s2·(s1 + s2)/(s1² + s2²) = 0,0050490100.
    assert!(close(mpp, 0.005_049_010, 1e-9), "{mpp}");
    // Birge escala la parte estadística hasta la dispersión observada:
    // rel = 0,00990099 (≈ ±1 % alrededor de la media).
    assert!(rel > 0.009 && rel < 0.011, "{rel}");
    let devs = ed.document().reference_deviations(img);
    assert!(devs.iter().all(|d| d.1.is_finite()));

    // Medir con esa calibración da valores finitos.
    let m = ed
        .add_measurement(
            img,
            Shape::from_points(ToolKind::Distance, vec![p(0.0, 0.0), p(0.0, 10.0)]).unwrap(),
        )
        .unwrap();
    let Reading::Length(q) = ed
        .document()
        .evaluate_in(img, m, Unit::Length(LengthUnit::Millimeter))
        .unwrap()
    else {
        panic!()
    };
    assert!(q.value.is_finite() && q.margin.is_finite());
    // 10 px × 0,0050490100 m/px = 50,490100 mm.
    assert!(close(q.value, 50.490_099_98, 1e-9), "{}", q.value);
}

/// Escalas extremas admitidas: camino de 1e-6 px que vale 1e12 m y
/// coordenadas de 1e9: todo finito, también el área.
#[test]
fn extreme_scales_stay_finite() {
    let (mut ed, img) = editor(1000.0);
    ed.add_reference(
        img,
        ReferenceSource::CharacterHeight,
        vec![p(0.0, 0.0), p(0.0, 1.0e-6)],
        RealLength::new(1.0e12, LengthUnit::Meter).unwrap(),
    )
    .unwrap();
    let r = ed
        .add_measurement(
            img,
            Shape::from_points(ToolKind::Rectangle, vec![p(-1e9, -1e9), p(1e9, 1e9)]).unwrap(),
        )
        .unwrap();
    let Reading::Rectangle {
        width,
        height,
        area,
    } = ed
        .document()
        .evaluate_in(img, r, Unit::Length(LengthUnit::Millimeter))
        .unwrap()
    else {
        panic!()
    };
    for q in [width, height, area] {
        assert!(q.value.is_finite() && q.margin.is_finite(), "{q:?}");
        let _ = q.to_string();
    }
}

/// Conversión entre todas las unidades: ida y vuelta, y relaciones exactas.
#[test]
fn unit_conversions_are_consistent() {
    for a in LengthUnit::ALL {
        for b in LengthUnit::ALL {
            let v = 123.456;
            let back = b.convert(a.convert(v, b), a);
            assert!(close(back, v, 1e-14), "{a:?}→{b:?}");
        }
    }
    assert!(close(
        LengthUnit::Inch.convert(1.0, LengthUnit::Millimeter),
        25.4,
        1e-15
    ));
    assert!(close(
        LengthUnit::Foot.convert(1.0, LengthUnit::Inch),
        12.0,
        1e-15
    ));
}

/// Unidad personalizada: 1 «cabeza» = 40 px. Un segmento de 300 px son 7,5
/// cabezas; el margen combina el error de la medida (σ·√2 / 40) y el del
/// propio segmento unidad (σ·√2 / 40 relativo).
#[test]
fn custom_unit_value_and_margin_by_hand() {
    let (mut ed, img) = editor(1.0);
    let heads = ed
        .add_custom_unit(img, "cabezas", p(0.0, 0.0), p(0.0, 40.0))
        .unwrap();
    let m = ed
        .add_measurement(
            img,
            Shape::from_points(ToolKind::Distance, vec![p(0.0, 0.0), p(0.0, 300.0)]).unwrap(),
        )
        .unwrap();
    let Reading::Length(q) = ed
        .document()
        .evaluate_in(img, m, Unit::Custom(heads))
        .unwrap()
    else {
        panic!()
    };
    let s = 2f64.sqrt();
    let expected = (s / 40.0).hypot(7.5 * s / 40.0);
    assert!(close(q.value, 7.5, 1e-12));
    assert!(
        close(q.margin, expected, 1e-9),
        "{} vs {expected}",
        q.margin
    );
}

/// Área del rectángulo calibrado con su margen calculado a mano: 20×40 px,
/// escala exacta 0,5 cm/px sin error de marcado en la referencia (tolerancia
/// 0, marcado 0) → 10 × 20 cm = 200 cm², margen 0.
#[test]
fn rectangle_area_by_hand() {
    let (mut ed, img) = editor(0.0);
    add_ref(&mut ed, img, 340.0, 170.0, 0.0);
    let r = ed
        .add_measurement(
            img,
            Shape::from_points(ToolKind::Rectangle, vec![p(30.0, 50.0), p(10.0, 10.0)]).unwrap(),
        )
        .unwrap();
    let Reading::Rectangle {
        width,
        height,
        area,
    } = ed
        .document()
        .evaluate_in(img, r, Unit::Length(LengthUnit::Centimeter))
        .unwrap()
    else {
        panic!()
    };
    assert!(close(width.value, 10.0, 1e-12));
    assert!(close(height.value, 20.0, 1e-12));
    assert!(close(area.value, 200.0, 1e-12));
    assert!(area.margin < 1e-6, "{}", area.margin);
    // En m²: 0,02.
    let Reading::Rectangle { area, .. } = ed
        .document()
        .evaluate_in(img, r, Unit::Length(LengthUnit::Meter))
        .unwrap()
    else {
        panic!()
    };
    assert!(close(area.value, 0.02, 1e-12));
}

fn angle_margin(points: [Point; 3], marking: f64) -> f64 {
    let (mut ed, img) = editor(marking);
    let a = ed
        .add_measurement(
            img,
            Shape::from_points(ToolKind::Angle, points.to_vec()).unwrap(),
        )
        .unwrap();
    let Reading::Angle(e) = ed.document().evaluate(img, a).unwrap() else {
        panic!()
    };
    e.margin
}

/// Ángulo recto con lados de 100 px y σ = 1 px. Propagación lineal exacta:
/// cada extremo aporta (σ/l)², el vértice |∇a + ∇b|²σ² = 2σ²/l² (a 90° los
/// gradientes son perpendiculares) → σθ = √(4)/100 rad.
#[test]
fn right_angle_margin_by_hand() {
    let m = angle_margin([p(100.0, 0.0), p(0.0, 0.0), p(0.0, 100.0)], 1.0);
    let expected = (2.0f64 / 100.0).to_degrees();
    assert!(close(m, expected, 1e-9), "{m} vs {expected}");
}

/// Ángulo llano (180°) con lados de 100 px y σ = 1 px por coordenada. Al
/// subir el vértice δ, ambos rayos giran hacia el mismo lado y el ángulo
/// cambia 2δ/l: el vértice aporta 4σ²/l², los extremos σ²/l² cada uno →
/// σθ = √6/100 rad ≈ 1,40°. La fórmula actual ignora la correlación del
/// vértice con ambos lados y da √4/100 rad ≈ 1,15° (−18 %). A 0° la
/// sobreestima (√2/100 rad correcto frente a √4/100).
#[test]
fn straight_angle_margin_includes_vertex_correlation() {
    let m = angle_margin([p(-100.0, 0.0), p(0.0, 0.0), p(100.0, 0.0)], 1.0);
    let expected = (6f64.sqrt() / 100.0).to_degrees();
    assert!(close(m, expected, 1e-6), "{m} vs {expected}");
}

/// Monte Carlo determinista del mismo ángulo llano: confirma la fórmula
/// esperada del test anterior independientemente del álgebra.
#[test]
fn straight_angle_monte_carlo_reference() {
    // Gaussianas por Box-Muller con un LCG fijo.
    let mut s = 0x1234_5678u64;
    let mut uniform = || {
        s = s
            .wrapping_mul(6_364_136_223_846_793_005)
            .wrapping_add(1_442_695_040_888_963_407);
        ((s >> 11) as f64 + 0.5) / (1u64 << 53) as f64
    };
    let mut gauss = || {
        let (u1, u2) = (uniform(), uniform());
        (-2.0 * u1.ln()).sqrt() * (2.0 * std::f64::consts::PI * u2).cos()
    };
    let n = 200_000;
    let mut sum2 = 0.0;
    for _ in 0..n {
        let a = (-100.0 + gauss(), gauss());
        let v = (gauss(), gauss());
        let b = (100.0 + gauss(), gauss());
        let (ux, uy) = (a.0 - v.0, a.1 - v.1);
        let (wx, wy) = (b.0 - v.0, b.1 - v.1);
        let theta = (ux * wy - uy * wx).atan2(ux * wx + uy * wy).abs();
        let d = std::f64::consts::PI - theta;
        sum2 += d * d;
    }
    let sigma = (sum2 / n as f64).sqrt();
    // ≈ √6/100 = 0,0245 rad, no √4/100 = 0,0200.
    assert!((sigma - 0.0245).abs() < 0.0008, "{sigma}");
}
