use std::f64::consts::PI;

use medidas_core::{
    Division, DomainError, Editor, ImageId, MeasurementId, Point, Reading, Shape, ToolKind,
};

fn p(x: f64, y: f64) -> Point {
    Point::new(x, y)
}
fn close(a: f64, b: f64) {
    assert!((a - b).abs() < 1e-8, "{a} != {b}");
}
fn image(ed: &mut Editor, name: &str) -> ImageId {
    ed.add_image(name, vec![1], 300, 300).unwrap()
}
fn measure(ed: &mut Editor, image: ImageId, kind: ToolKind, a: Point, b: Point) -> MeasurementId {
    ed.add_measurement(image, Shape::from_points(kind, vec![a, b]).unwrap())
        .unwrap()
}

#[test]
fn circles_preserve_correlated_error_and_division_marks_are_even() {
    let mut ed = Editor::new();
    let img = image(&mut ed, "Modelo");
    ed.set_marking_error(1.0).unwrap();
    let circle = measure(&mut ed, img, ToolKind::Circle, p(20.0, 20.0), p(20.0, 30.0));
    let Reading::Ellipse {
        x,
        y,
        perimeter,
        area,
    } = ed.document().evaluate(img, circle).unwrap()
    else {
        panic!("se esperaba el círculo");
    };
    close(x.value, 20.0);
    assert_eq!(x, y);
    close(perimeter.value, 20.0 * PI);
    close(perimeter.margin, 2.0 * 2f64.sqrt() * PI);
    close(area.value, 100.0 * PI);
    let ellipse = measure(&mut ed, img, ToolKind::Ellipse, p(0.0, 0.0), p(20.0, 10.0));
    let Reading::Ellipse {
        x,
        y,
        perimeter,
        area,
    } = ed.document().evaluate(img, ellipse).unwrap()
    else {
        panic!("se esperaba la elipse");
    };
    close(x.value, 20.0);
    close(y.value, 10.0);
    close(area.value, 50.0 * PI);
    assert!((48.4..48.5).contains(&perimeter.value));
    let division = Division::new(p(0.0, 0.0), p(30.0, 40.0), 5).unwrap();
    assert_eq!(
        division.marks().collect::<Vec<_>>(),
        [p(6.0, 8.0), p(12.0, 16.0), p(18.0, 24.0), p(24.0, 32.0)]
    );
    assert_eq!(
        Division::new(p(0.0, 0.0), p(0.0, 1.0), 1),
        Err(DomainError::InvalidParts)
    );
    let id = ed.add_measurement(img, Shape::Division(division)).unwrap();
    let Reading::Division { parts, step, .. } = ed.document().evaluate(img, id).unwrap() else {
        panic!("se esperaba la división");
    };
    assert_eq!(parts, 5);
    close(step.value, 10.0);
    close(step.margin, 2f64.sqrt() / 5.0);
}
