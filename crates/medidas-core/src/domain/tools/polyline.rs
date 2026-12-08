use super::RawReading;
use crate::domain::calibration::{path_sigma, MAX_PATH_POINTS};
use crate::domain::geometry::{self, Point};
use crate::domain::DomainError;

/// Longitud de un camino de 2 o más puntos (p. ej. la altura del cuerpo en
/// una pose no recta).
#[derive(Debug, Clone, PartialEq)]
pub struct Polyline {
    points: Vec<Point>,
}

impl Polyline {
    pub fn new(points: Vec<Point>) -> Result<Self, DomainError> {
        geometry::check_count(points.len(), 2, MAX_PATH_POINTS)?;
        geometry::validate_all(&points)?;
        Ok(Self { points })
    }

    pub fn points(&self) -> &[Point] {
        &self.points
    }

    pub fn set_point(&mut self, index: usize, p: Point) -> Result<(), DomainError> {
        geometry::set_point(&mut self.points, index, p)
    }

    pub fn length_px(&self) -> f64 {
        geometry::path_length(&self.points)
    }

    pub(super) fn raw(&self, marking_error_px: f64) -> RawReading {
        RawReading::Length {
            px: self.length_px(),
            sigma: path_sigma(marking_error_px, self.points.len()),
        }
    }
}
