use super::RawReading;
use crate::domain::calibration::path_sigma;
use crate::domain::geometry::{self, Point};
use crate::domain::DomainError;

/// Rectángulo alineado con los ejes definido por dos esquinas opuestas.
#[derive(Debug, Clone, PartialEq)]
pub struct Rectangle {
    corners: [Point; 2],
}

impl Rectangle {
    pub fn new(a: Point, b: Point) -> Result<Self, DomainError> {
        geometry::validate_all(&[a, b])?;
        Ok(Self { corners: [a, b] })
    }

    pub fn points(&self) -> &[Point] {
        &self.corners
    }

    pub fn set_point(&mut self, index: usize, p: Point) -> Result<(), DomainError> {
        geometry::set_point(&mut self.corners, index, p)
    }

    pub fn width_px(&self) -> f64 {
        (self.corners[1].x - self.corners[0].x).abs()
    }

    pub fn height_px(&self) -> f64 {
        (self.corners[1].y - self.corners[0].y).abs()
    }

    pub(super) fn raw(&self, marking_error_px: f64) -> RawReading {
        RawReading::Rectangle {
            width: self.width_px(),
            height: self.height_px(),
            sigma: path_sigma(marking_error_px, 2),
        }
    }
}
