//! Geometría básica en coordenadas de píxel de imagen.

use super::DomainError;

/// Coordenada máxima admitida (en valor absoluto). Acota los cálculos para
/// que ninguna longitud ni área desborde a infinito.
pub const MAX_COORDINATE: f64 = 1.0e9;

/// Longitud mínima (en píxeles) de un segmento que define una escala o una
/// unidad. Por debajo se considera que los puntos coinciden.
pub const MIN_LENGTH_PX: f64 = 1.0e-6;

/// Punto en coordenadas de píxel de la imagen: origen arriba a la izquierda,
/// `y` crece hacia abajo. Se admiten valores fraccionarios y puntos fuera de
/// los bordes de la imagen.
#[derive(Debug, Clone, Copy, PartialEq, Default)]
pub struct Point {
    pub x: f64,
    pub y: f64,
}

impl Point {
    pub const fn new(x: f64, y: f64) -> Self {
        Self { x, y }
    }

    /// `true` si ambas coordenadas son finitas y están dentro del rango.
    pub fn is_valid(self) -> bool {
        self.x.is_finite()
            && self.y.is_finite()
            && self.x.abs() <= MAX_COORDINATE
            && self.y.abs() <= MAX_COORDINATE
    }

    /// Distancia euclídea en píxeles.
    pub fn distance_to(self, other: Point) -> f64 {
        (other.x - self.x).hypot(other.y - self.y)
    }
}

/// `true` si una longitud es NaN o menor que [`MIN_LENGTH_PX`].
pub(crate) fn below_min_length(len: f64) -> bool {
    len.is_nan() || len < MIN_LENGTH_PX
}

pub(crate) fn validate_all(points: &[Point]) -> Result<(), DomainError> {
    if points.iter().all(|p| p.is_valid()) {
        Ok(())
    } else {
        Err(DomainError::InvalidPoint)
    }
}

/// Sustituye `points[index]` validando el punto y el índice.
pub(crate) fn set_point(points: &mut [Point], index: usize, p: Point) -> Result<(), DomainError> {
    if !p.is_valid() {
        return Err(DomainError::InvalidPoint);
    }
    let len = points.len();
    let slot = points
        .get_mut(index)
        .ok_or(DomainError::PointIndexOutOfRange { index, len })?;
    *slot = p;
    Ok(())
}

/// Longitud en píxeles de un camino abierto.
pub(crate) fn path_length(points: &[Point]) -> f64 {
    points.windows(2).map(|w| w[0].distance_to(w[1])).sum()
}

/// Comprueba el número de puntos de un camino.
pub(crate) fn check_count(len: usize, min: usize, max: usize) -> Result<(), DomainError> {
    if len < min {
        Err(DomainError::NotEnoughPoints {
            required: min,
            got: len,
        })
    } else if len > max {
        Err(DomainError::TooManyPoints { max, got: len })
    } else {
        Ok(())
    }
}

/// Ángulo en grados, en [0, 180], con vértice en `vertex` entre los rayos
/// hacia `a` y `b`. Usa `atan2(|cruz|, punto)`, estable también cerca de 0°
/// y 180°.
pub(crate) fn angle_degrees(a: Point, vertex: Point, b: Point) -> Result<f64, DomainError> {
    let (ux, uy) = (a.x - vertex.x, a.y - vertex.y);
    let (vx, vy) = (b.x - vertex.x, b.y - vertex.y);
    if ux.hypot(uy) < MIN_LENGTH_PX || vx.hypot(vy) < MIN_LENGTH_PX {
        return Err(DomainError::DegenerateAngle);
    }
    let cross = ux * vy - uy * vx;
    let dot = ux * vx + uy * vy;
    Ok(cross.abs().atan2(dot).to_degrees())
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn distance_is_euclidean() {
        assert_eq!(Point::new(0.0, 0.0).distance_to(Point::new(3.0, 4.0)), 5.0);
    }

    #[test]
    fn invalid_points_are_detected() {
        assert!(!Point::new(f64::NAN, 0.0).is_valid());
        assert!(!Point::new(0.0, f64::INFINITY).is_valid());
        assert!(!Point::new(2.0e9, 0.0).is_valid());
        assert!(Point::new(-1.5, 1.0e9).is_valid());
    }

    #[test]
    fn right_angle() {
        let deg = angle_degrees(
            Point::new(10.0, 0.0),
            Point::new(0.0, 0.0),
            Point::new(0.0, 10.0),
        )
        .unwrap();
        assert!((deg - 90.0).abs() < 1e-12);
    }

    #[test]
    fn straight_and_null_angles() {
        let o = Point::new(0.0, 0.0);
        let straight = angle_degrees(Point::new(-1.0, 0.0), o, Point::new(1.0, 0.0)).unwrap();
        assert!((straight - 180.0).abs() < 1e-12);
        let null = angle_degrees(Point::new(1.0, 0.0), o, Point::new(2.0, 0.0)).unwrap();
        assert!(null.abs() < 1e-12);
    }

    #[test]
    fn degenerate_angle_is_an_error() {
        let o = Point::new(1.0, 1.0);
        assert_eq!(
            angle_degrees(o, o, Point::new(2.0, 2.0)),
            Err(DomainError::DegenerateAngle)
        );
    }

    #[test]
    fn set_point_validates() {
        let mut pts = [Point::default(); 2];
        assert_eq!(
            set_point(&mut pts, 2, Point::new(1.0, 1.0)),
            Err(DomainError::PointIndexOutOfRange { index: 2, len: 2 })
        );
        assert_eq!(
            set_point(&mut pts, 0, Point::new(f64::NAN, 1.0)),
            Err(DomainError::InvalidPoint)
        );
        set_point(&mut pts, 1, Point::new(1.0, 1.0)).unwrap();
        assert_eq!(pts[1], Point::new(1.0, 1.0));
    }
}
