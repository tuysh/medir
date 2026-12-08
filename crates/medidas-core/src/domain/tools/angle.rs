use super::RawReading;
use crate::domain::geometry::{self, Point};
use crate::domain::{DomainError, Estimate};

/// Ángulo en el vértice (segundo punto) entre los otros dos, en [0°, 180°].
#[derive(Debug, Clone, PartialEq)]
pub struct Angle {
    points: [Point; 3],
}

impl Angle {
    pub fn new(a: Point, vertex: Point, b: Point) -> Result<Self, DomainError> {
        geometry::validate_all(&[a, vertex, b])?;
        Ok(Self {
            points: [a, vertex, b],
        })
    }

    pub fn points(&self) -> &[Point] {
        &self.points
    }

    pub fn vertex(&self) -> Point {
        self.points[1]
    }

    pub fn set_point(&mut self, index: usize, p: Point) -> Result<(), DomainError> {
        geometry::set_point(&mut self.points, index, p)
    }

    /// Grados; falla si un lado tiene longitud cero.
    pub fn degrees(&self) -> Result<f64, DomainError> {
        let [a, v, b] = self.points;
        geometry::angle_degrees(a, v, b)
    }

    /// Propagación lineal con error σ por coordenada en los tres puntos.
    /// Cada extremo aporta σ²/l²; el vértice mueve ambos rayos a la vez, lo
    /// que añade un término cruzado:
    /// σθ² = 2σ²·(1/la² + 1/lb² − cosθ/(la·lb)).
    pub(super) fn raw(&self, marking_error_px: f64) -> Result<RawReading, DomainError> {
        let degrees = self.degrees()?;
        let [a, v, b] = self.points;
        let (la, lb) = (v.distance_to(a), v.distance_to(b));
        let cos = degrees.to_radians().cos();
        let factor = (1.0 / (la * la) + 1.0 / (lb * lb) - cos / (la * lb)).max(0.0);
        let sigma_rad = marking_error_px * (2.0 * factor).sqrt();
        Ok(RawReading::Angle(Estimate::new(
            degrees,
            sigma_rad.to_degrees(),
        )))
    }
}
