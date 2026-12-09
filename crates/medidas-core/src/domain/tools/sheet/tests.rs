use super::*;
use crate::domain::tools::{Shape, ToolKind};
use Landmark::*;

fn p(x: f64, y: f64) -> Point {
    Point::new(x, y)
}

/// Personaje vertical de números redondos (estatura 800 px):
///
/// | valor              | px    |
/// |--------------------|-------|
/// | cabeza             | 100   |
/// | ancho de hombros   | 80    |
/// | altura de hombros  | 650   |
/// | altura de cintura  | 480   |
/// | torso              | 250   |
/// | brazo              | 270   |
/// | pierna             | 400   |
/// | muslo / pantorrilla| 200   |
fn full() -> Vec<(Landmark, Point)> {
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

fn sheet(points: &[(Landmark, Point)]) -> Sheet {
    Sheet::new(points).unwrap()
}

fn without(skip: Landmark) -> Vec<(Landmark, Point)> {
    full().into_iter().filter(|&(l, _)| l != skip).collect()
}

fn est(s: &Sheet, e: f64) -> SheetEstimates {
    s.estimates(e).unwrap()
}

/// Los catorce valores opcionales, con su nombre, para recorrerlos.
fn optional_fields(r: &SheetEstimates) -> [(&'static str, Option<Estimate>); 13] {
    [
        ("head", r.head),
        ("heads", r.heads),
        ("shoulder_width", r.shoulder_width),
        ("shoulder_height", r.shoulder_height),
        ("waist_height", r.waist_height),
        ("torso", r.torso),
        ("arm", r.arm),
        ("leg", r.leg),
        ("thigh", r.thigh),
        ("shin", r.shin),
        ("leg_ratio", r.leg_ratio),
        ("arm_ratio", r.arm_ratio),
        ("shoulders_in_heads", r.shoulders_in_heads),
    ]
}

fn values(r: &SheetEstimates) -> Vec<(&'static str, Option<f64>)> {
    optional_fields(r)
        .into_iter()
        .map(|(n, v)| (n, v.map(|e| e.value)))
        .collect()
}

fn close(a: f64, b: f64) -> bool {
    (a - b).abs() < 1e-9 * (1.0 + b.abs())
}

#[test]
fn landmark_metadata() {
    assert_eq!(Landmark::ALL.len(), 10);
    for (i, l) in Landmark::ALL.into_iter().enumerate() {
        assert_eq!(l.index(), i);
        assert_eq!(l.bit(), 1 << i);
        assert!(!l.name().is_empty());
    }
    assert_eq!(Landmark::KNOWN_MASK, 0b11_1111_1111);
    let required: Vec<Landmark> = Landmark::ALL
        .into_iter()
        .filter(|l| l.is_required())
        .collect();
    assert_eq!(required, [Crown, Ground]);
    assert_eq!(Crown.name(), "la coronilla");
    assert_eq!(Ground.name(), "el suelo (planta de los pies)");
    assert_eq!(Knee.name(), "la rodilla");
}

#[test]
fn complete_sheet_geometry() {
    let s = sheet(&full());
    let r = est(&s, 0.0);
    assert_eq!(r.stature, Estimate::exact(800.0));
    let expected = [
        ("head", 100.0),
        ("heads", 8.0),
        ("shoulder_width", 80.0),
        ("shoulder_height", 650.0),
        ("waist_height", 480.0),
        ("torso", 250.0),
        ("arm", 270.0),
        ("leg", 400.0),
        ("thigh", 200.0),
        ("shin", 200.0),
        ("leg_ratio", 0.5),
        ("arm_ratio", 270.0 / 800.0),
        ("shoulders_in_heads", 0.8),
    ];
    for ((name, got), (ename, want)) in optional_fields(&r).into_iter().zip(expected) {
        assert_eq!(name, ename);
        let got = got.unwrap_or_else(|| panic!("{name}: falta"));
        assert!(close(got.value, want), "{name}: {} ≠ {want}", got.value);
        assert_eq!(got.margin, 0.0, "{name}");
    }
}

#[test]
fn only_required_points() {
    let s = sheet(&[(Ground, p(0.0, 500.0)), (Crown, p(0.0, 0.0))]);
    assert_eq!(s.points(), &[p(0.0, 0.0), p(0.0, 500.0)]);
    let r = est(&s, 1.0);
    assert_eq!(r.stature.value, 500.0);
    for (name, v) in optional_fields(&r) {
        assert!(v.is_none(), "{name}");
    }
}

#[test]
fn each_skipped_optional_keeps_the_rest() {
    let full_values = values(&est(&sheet(&full()), 0.0));
    let cases: [(Landmark, &[&str]); 8] = [
        (Chin, &["head", "heads", "shoulders_in_heads"]),
        (ShoulderA, &["shoulder_width", "shoulders_in_heads"]),
        (
            ShoulderB,
            &["shoulder_width", "shoulders_in_heads", "arm", "arm_ratio"],
        ),
        // Sin codo el brazo es recto hombro→muñeca (aquí, alineados).
        (Elbow, &[]),
        (Wrist, &["arm", "arm_ratio"]),
        (Waist, &["waist_height"]),
        (Crotch, &["torso", "leg", "thigh", "leg_ratio"]),
        (Knee, &["thigh", "shin"]),
    ];
    for (skip, missing) in cases {
        let r = est(&sheet(&without(skip)), 0.0);
        assert_eq!(r.stature.value, 800.0);
        for ((name, got), (_, want)) in values(&r).into_iter().zip(&full_values) {
            if missing.contains(&name) {
                assert_eq!(got, None, "sin {skip:?}: {name}");
            } else {
                let (got, want) = (got.unwrap(), want.unwrap());
                assert!(close(got, want), "sin {skip:?}: {name} {got} ≠ {want}");
            }
        }
    }
}

#[test]
fn one_shoulder_gives_its_own_level() {
    let mut pts = without(ShoulderA);
    pts.iter_mut().find(|(l, _)| *l == ShoulderB).unwrap().1 = p(140.0, 200.0);
    let r = est(&sheet(&pts), 0.0);
    assert!(close(r.shoulder_height.unwrap().value, 600.0));
    assert!(close(r.torso.unwrap().value, 200.0));
    // Con los dos, el nivel es la media.
    let mut pts = full();
    pts.iter_mut().find(|(l, _)| *l == ShoulderB).unwrap().1 = p(140.0, 170.0);
    let r = est(&sheet(&pts), 0.0);
    assert!(close(r.shoulder_height.unwrap().value, 640.0));
}

#[test]
fn bent_arm_is_a_path() {
    let mut pts = full();
    pts.iter_mut().find(|(l, _)| *l == Elbow).unwrap().1 = p(170.0, 190.0);
    // Hombro (140,150) → codo (170,190): 50; codo → muñeca (140,420): ~231,9.
    let r = est(&sheet(&pts), 0.0);
    let want = 50.0 + p(170.0, 190.0).distance_to(p(140.0, 420.0));
    assert!(close(r.arm.unwrap().value, want));
    // Sin codo, recto.
    let r = est(&sheet(&without(Elbow)), 0.0);
    assert!(close(r.arm.unwrap().value, 270.0));
}

/// Gira el personaje completo 3-4-5 alrededor de un punto y lo desplaza:
/// todas las longitudes y proporciones se conservan.
#[test]
fn tilted_character() {
    let (cos, sin) = (0.8, 0.6);
    let rotated: Vec<(Landmark, Point)> = full()
        .into_iter()
        .map(|(l, q)| {
            let (x, y) = (q.x - 100.0, q.y);
            (l, p(37.0 + x * cos - y * sin, -12.0 + x * sin + y * cos))
        })
        .collect();
    let upright = est(&sheet(&full()), 0.0);
    let tilted = est(&sheet(&rotated), 0.0);
    assert!(close(tilted.stature.value, 800.0));
    for ((name, a), (_, b)) in values(&tilted).into_iter().zip(values(&upright)) {
        assert!(close(a.unwrap(), b.unwrap()), "{name}: {a:?} ≠ {b:?}");
    }
}

#[test]
fn points_off_the_axis_are_projected() {
    // Cintura y rodilla separadas del eje: cuenta solo su nivel.
    let mut pts = full();
    pts.iter_mut().find(|(l, _)| *l == Waist).unwrap().1 = p(30.0, 320.0);
    pts.iter_mut().find(|(l, _)| *l == Knee).unwrap().1 = p(190.0, 600.0);
    let r = est(&sheet(&pts), 0.0);
    assert!(close(r.waist_height.unwrap().value, 480.0));
    assert!(close(r.thigh.unwrap().value, 200.0));
    assert!(close(r.shin.unwrap().value, 200.0));
}

#[test]
fn degenerate_axis_is_an_error_on_evaluation() {
    let mut s = sheet(&full());
    s.set_point(1, p(100.0, 0.0)).unwrap();
    assert_eq!(s.estimates(1.0), Err(DomainError::DegenerateSheet));
    assert_eq!(s.raw(1.0), Err(DomainError::DegenerateSheet));
    assert_eq!(s.head_estimates(1.0), Err(DomainError::DegenerateSheet));
    assert_eq!(s.stature_px(), 0.0);
}

#[test]
fn misplaced_points_drop_only_their_values() {
    let set = |l: Landmark, q: Point| {
        let mut s = sheet(&full());
        s.set_point(s.index_of(l).unwrap(), q).unwrap();
        est(&s, 0.0)
    };
    let nones = |r: &SheetEstimates| -> Vec<&'static str> {
        optional_fields(r)
            .into_iter()
            .filter(|(_, v)| v.is_none())
            .map(|(n, _)| n)
            .collect()
    };

    // Mentón por encima de la coronilla, o bajo el suelo.
    for chin in [p(100.0, -10.0), p(100.0, 900.0)] {
        let r = set(Chin, chin);
        assert_eq!(nones(&r), ["head", "heads", "shoulders_in_heads"]);
    }
    // Rodilla por encima de la entrepierna: muslo invertido.
    let r = set(Knee, p(100.0, 350.0));
    assert_eq!(nones(&r), ["thigh"]);
    assert!(close(r.shin.unwrap().value, 450.0));
    // Rodilla bajo el suelo: fuera del eje.
    let r = set(Knee, p(100.0, 820.0));
    assert_eq!(nones(&r), ["thigh", "shin"]);
    // Entrepierna por encima de los hombros: torso invertido, el resto sí.
    let r = set(Crotch, p(100.0, 120.0));
    assert_eq!(nones(&r), ["torso"]);
    assert!(close(r.leg.unwrap().value, 680.0));
    // Entrepierna fuera del eje.
    let r = set(Crotch, p(100.0, -5.0));
    assert_eq!(nones(&r), ["torso", "leg", "thigh", "leg_ratio"]);
    // Cintura bajo el suelo.
    let r = set(Waist, p(100.0, 801.0));
    assert_eq!(nones(&r), ["waist_height"]);
    // Hombros por encima de la coronilla: su nivel no vale, el ancho sí.
    let mut s = sheet(&full());
    s.set_point(3, p(60.0, -20.0)).unwrap();
    s.set_point(4, p(140.0, -20.0)).unwrap();
    let r = est(&s, 0.0);
    assert_eq!(nones(&r), ["shoulder_height", "torso"]);
    assert!(close(r.shoulder_width.unwrap().value, 80.0));

    // Puntos justo en la coronilla o en el suelo son válidos.
    let r = set(Knee, p(100.0, 800.0));
    assert_eq!(r.shin.unwrap().value, 0.0);
    let r = set(Crotch, p(100.0, 800.0));
    assert_eq!(r.leg.unwrap().value, 0.0);
    assert_eq!(r.leg_ratio.unwrap().value, 0.0);
}

#[test]
fn head_errors() {
    let s = sheet(&without(Chin));
    assert_eq!(
        s.head_estimates(1.0),
        Err(DomainError::MissingLandmark(Chin))
    );
    let mut s = sheet(&full());
    s.set_point(2, p(100.0, -1.0)).unwrap();
    assert_eq!(
        s.head_estimates(1.0),
        Err(DomainError::MisplacedLandmark(Chin))
    );
}

#[test]
fn construction_errors() {
    assert_eq!(
        Sheet::new(&[(Crown, p(0.0, 0.0))]),
        Err(DomainError::MissingLandmark(Ground))
    );
    assert_eq!(
        Sheet::new(&[(Ground, p(0.0, 0.0)), (Chin, p(0.0, 1.0))]),
        Err(DomainError::MissingLandmark(Crown))
    );
    assert_eq!(Sheet::new(&[]), Err(DomainError::MissingLandmark(Crown)));
    let mut dup = full();
    dup.push((Knee, p(1.0, 1.0)));
    assert_eq!(Sheet::new(&dup), Err(DomainError::DuplicateLandmark(Knee)));
    let mut nan = full();
    nan[5].1 = p(f64::NAN, 0.0);
    assert_eq!(Sheet::new(&nan), Err(DomainError::InvalidPoint));
    let mut inf = full();
    inf[0].1 = p(0.0, f64::INFINITY);
    assert_eq!(Sheet::new(&inf), Err(DomainError::InvalidPoint));
    // Ejes degenerados se aceptan al construir (como al arrastrar).
    assert!(Sheet::new(&[(Crown, p(1.0, 1.0)), (Ground, p(1.0, 1.0))]).is_ok());
    assert_eq!(
        DomainError::MissingLandmark(Crown).to_string(),
        "falta marcar la coronilla"
    );
}

#[test]
fn storage_is_canonical_and_compact() {
    // En desorden y saltando puntos: se guardan en orden canónico.
    let s = sheet(&[
        (Knee, p(9.0, 9.0)),
        (Ground, p(0.0, 10.0)),
        (Chin, p(0.0, 2.0)),
        (Crown, p(0.0, 0.0)),
    ]);
    assert_eq!(
        s.mask(),
        Crown.bit() | Ground.bit() | Chin.bit() | Knee.bit()
    );
    assert_eq!(
        s.points(),
        &[p(0.0, 0.0), p(0.0, 10.0), p(0.0, 2.0), p(9.0, 9.0)]
    );
    assert_eq!(
        s.landmarks().collect::<Vec<_>>(),
        [Crown, Ground, Chin, Knee]
    );
    assert_eq!(s.index_of(Knee), Some(3));
    assert_eq!(s.index_of(Waist), None);
    assert_eq!(s.landmark_at(2), Some(Chin));
    assert_eq!(s.landmark_at(4), None);
    assert_eq!(s.point(Chin), Some(p(0.0, 2.0)));
    assert_eq!(s.point(Elbow), None);
    assert!(s.has(Knee) && !s.has(Elbow));
    assert_eq!((s.crown(), s.ground()), (p(0.0, 0.0), p(0.0, 10.0)));
}

#[test]
fn set_point_moves_by_index_and_validates() {
    let mut s = sheet(&without(Chin));
    let knee = s.index_of(Knee).unwrap();
    assert_eq!(knee, 8);
    s.set_point(knee, p(100.0, 700.0)).unwrap();
    assert_eq!(s.point(Knee), Some(p(100.0, 700.0)));
    assert!(close(est(&s, 0.0).shin.unwrap().value, 100.0));
    assert_eq!(
        s.set_point(9, p(0.0, 0.0)),
        Err(DomainError::PointIndexOutOfRange { index: 9, len: 9 })
    );
    assert_eq!(
        s.set_point(0, p(f64::NAN, 0.0)),
        Err(DomainError::InvalidPoint)
    );
    assert_eq!(s.crown(), p(100.0, 0.0));
}

#[test]
fn margins_are_positive_with_marking_error_and_zero_without() {
    let s = sheet(&full());
    let r = est(&s, 1.5);
    assert!((r.stature.margin - 1.5 * 2f64.sqrt()).abs() < 1e-12);
    for (name, v) in optional_fields(&r) {
        let v = v.unwrap();
        assert!(v.margin > 0.0 && v.margin.is_finite(), "{name}");
    }
    let r2 = est(&s, 3.0);
    for ((name, a), (_, b)) in optional_fields(&r).into_iter().zip(optional_fields(&r2)) {
        let (a, b) = (a.unwrap().margin, b.unwrap().margin);
        assert!((b - 2.0 * a).abs() < 1e-9 * b, "{name}: lineal en σ");
    }
}

/// Las cabezas de la ficha son las de una regla de cabezas con los mismos
/// tres puntos: valor y margen.
#[test]
fn heads_match_the_head_ruler() {
    let cases = [
        (p(0.0, 0.0), p(0.0, 25.0), p(0.0, 200.0)),
        (p(10.0, 10.0), p(40.0, 30.0), p(160.0, 210.0)),
        (p(0.0, 0.0), p(-30.0, 60.0), p(20.0, 180.0)),
    ];
    for (crown, chin, ground) in cases {
        let s = sheet(&[(Ground, ground), (Chin, chin), (Crown, crown)]);
        let ruler = HeadRuler::new(crown, chin, ground).unwrap();
        for e in [0.0, 1.0, 2.5] {
            let [stature, head, heads] = ruler.estimates(e).unwrap();
            let r = est(&s, e);
            assert_eq!(r.stature, stature);
            assert_eq!(r.head, Some(head));
            assert_eq!(r.heads, Some(heads));
            assert_eq!(s.head_estimates(e), Ok([stature, head, heads]));
        }
    }
}

/// Margen numérico: σ·√(Σ (∂f/∂coord)²) sobre todas las coordenadas.
fn numeric_margin(s: &Sheet, f: impl Fn(&SheetEstimates) -> f64, sigma: f64) -> f64 {
    let step = 1e-4;
    let mut sum_sq = 0.0;
    for i in 0..s.points().len() {
        for coord in 0..2 {
            let shifted = |delta: f64| {
                let mut q = s.clone();
                let mut pt = q.points()[i];
                if coord == 0 {
                    pt.x += delta;
                } else {
                    pt.y += delta;
                }
                q.set_point(i, pt).unwrap();
                f(&est(&q, 0.0))
            };
            let d = (shifted(step) - shifted(-step)) / (2.0 * step);
            sum_sq += d * d;
        }
    }
    sigma * sum_sq.sqrt()
}

/// Las longitudes llevan el margen exacto de primer orden; las
/// proporciones, uno que no lo subestima.
#[test]
fn margins_against_numeric_gradient() {
    // Inclinado, con puntos separados del eje y el codo doblado.
    let pts = [
        (Crown, p(10.0, 5.0)),
        (Ground, p(70.0, 805.0)),
        (Chin, p(25.0, 110.0)),
        (ShoulderA, p(-30.0, 160.0)),
        (ShoulderB, p(80.0, 140.0)),
        (Elbow, p(115.0, 290.0)),
        (Wrist, p(95.0, 430.0)),
        (Waist, p(20.0, 330.0)),
        (Crotch, p(45.0, 410.0)),
        (Knee, p(60.0, 610.0)),
    ];
    let s = sheet(&pts);
    let sigma = 1.5;
    let r = est(&s, sigma);
    type Field = fn(&SheetEstimates) -> Option<Estimate>;
    let exact: [(&str, Field); 9] = [
        ("head", |r| r.head),
        ("shoulder_width", |r| r.shoulder_width),
        ("shoulder_height", |r| r.shoulder_height),
        ("waist_height", |r| r.waist_height),
        ("torso", |r| r.torso),
        ("arm", |r| r.arm),
        ("leg", |r| r.leg),
        ("thigh", |r| r.thigh),
        ("shin", |r| r.shin),
    ];
    for (name, field) in exact {
        let got = field(&r).unwrap().margin;
        let want = numeric_margin(&s, |q| field(q).unwrap().value, sigma);
        assert!((got - want).abs() < 1e-6 * want, "{name}: {got} ≠ {want}");
    }
    let bounded: [(&str, Field); 4] = [
        ("heads", |r| r.heads),
        ("leg_ratio", |r| r.leg_ratio),
        ("arm_ratio", |r| r.arm_ratio),
        ("shoulders_in_heads", |r| r.shoulders_in_heads),
    ];
    for (name, field) in bounded {
        let got = field(&r).unwrap().margin;
        let want = numeric_margin(&s, |q| field(q).unwrap().value, sigma);
        assert!(got >= want * (1.0 - 1e-6), "{name}: {got} < {want}");
    }
}

#[test]
fn shape_integration() {
    assert_eq!(ToolKind::Sheet.name(), "Ficha");
    assert_eq!(ToolKind::Sheet.input(), crate::domain::ToolInput::Landmarks);
    let pos = |k| ToolKind::ALL.iter().position(|&x| x == k).unwrap();
    assert_eq!(pos(ToolKind::Sheet) + 1, pos(ToolKind::Ratio));
    assert_eq!(
        Shape::from_points(ToolKind::Sheet, vec![p(0.0, 0.0), p(0.0, 1.0)]),
        Err(DomainError::NotPointBased)
    );
    let mut shape = Shape::sheet(&full()).unwrap();
    assert_eq!(shape.kind(), ToolKind::Sheet);
    assert_eq!(shape.points().len(), 10);
    assert_eq!(shape.length_px(0.0), Some((800.0, 0.0)));
    let (_, sigma) = shape.length_px(1.0).unwrap();
    assert!((sigma - 2f64.sqrt()).abs() < 1e-12);
    assert!(matches!(
        shape.raw_geometry(0.0),
        Some(Ok(RawReading::Sheet(_)))
    ));
    // La estatura vale como longitud aunque el resto esté mal colocado.
    shape.set_point(2, p(100.0, -50.0)).unwrap();
    assert_eq!(shape.length_px(0.0), Some((800.0, 0.0)));
    assert!(matches!(
        shape.head_estimates(0.0),
        Some(Err(DomainError::MisplacedLandmark(Chin)))
    ));
    assert_eq!(
        Shape::sheet(&[(Crown, p(0.0, 0.0))]),
        Err(DomainError::MissingLandmark(Ground))
    );
}

/// Verificador: la ficha no agranda `Shape` (vive en el documento y en el
/// historial) y la lectura sigue siendo de tamaño acotado en la pila.
#[test]
fn shape_and_sheet_stay_small() {
    use crate::domain::{Reading, SheetReading};
    let shape = std::mem::size_of::<Shape>();
    let sheet = std::mem::size_of::<Sheet>();
    let raw = std::mem::size_of::<RawReading>();
    let reading = std::mem::size_of::<Reading<'static>>();
    let sheet_reading = std::mem::size_of::<SheetReading<'static>>();
    eprintln!(
        "Shape={shape} Sheet={sheet} RawReading={raw} Reading={reading} SheetReading={sheet_reading}"
    );
    assert!(sheet <= std::mem::size_of::<HeadRuler>());
    assert!(shape <= 56, "Shape creció: {shape}");
}
