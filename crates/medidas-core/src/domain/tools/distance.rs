use super::RawReading;
use crate::domain::calibration::path_sigma;
use crate::domain::geometry::{self, Point};
use crate::domain::DomainError;

/// Distancia en línea recta entre dos puntos.
#[derive(Debug, Clone, PartialEq)]
pub struct Distance {
    points: [Point; 2],
}

impl Distance {
    /// Los puntos pueden coincidir (la distancia vale 0).
    pub fn new(a: Point, b: Point) -> Result<Self, DomainError> {
        geometry::validate_all(&[a, b])?;
        Ok(Self { points: [a, b] })
    }

    pub fn points(&self) -> &[Point] {
        &self.points
    }

    pub fn set_point(&mut self, index: usize, p: Point) -> Result<(), DomainError> {
        geometry::set_point(&mut self.points, index, p)
    }

    pub fn length_px(&self) -> f64 {
        self.points[0].distance_to(self.points[1])
    }

    pub(super) fn raw(&self, marking_error_px: f64) -> RawReading {
        RawReading::Length {
            px: self.length_px(),
            sigma: path_sigma(marking_error_px, 2),
        }
    }
}
