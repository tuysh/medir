use super::RawReading;
use crate::domain::calibration::path_sigma;
use crate::domain::geometry::{self, Point};
use crate::domain::DomainError;

/// Eje de proyección.
#[derive(Debug, Clone, Copy, PartialEq, Eq, Hash)]
pub enum Axis {
    /// Solo cuenta la componente vertical (altura).
    Vertical,
    /// Solo cuenta la componente horizontal (anchura).
    Horizontal,
}

/// Altura o anchura proyectada entre dos puntos.
#[derive(Debug, Clone, PartialEq)]
pub struct Projected {
    axis: Axis,
    points: [Point; 2],
}

impl Projected {
    pub fn new(axis: Axis, a: Point, b: Point) -> Result<Self, DomainError> {
        geometry::validate_all(&[a, b])?;
        Ok(Self {
            axis,
            points: [a, b],
        })
    }

    pub fn axis(&self) -> Axis {
        self.axis
    }

    pub fn points(&self) -> &[Point] {
        &self.points
    }

    pub fn set_point(&mut self, index: usize, p: Point) -> Result<(), DomainError> {
        geometry::set_point(&mut self.points, index, p)
    }

    pub fn length_px(&self) -> f64 {
        let [a, b] = self.points;
        match self.axis {
            Axis::Vertical => (b.y - a.y).abs(),
            Axis::Horizontal => (b.x - a.x).abs(),
        }
    }

    pub(super) fn raw(&self, marking_error_px: f64) -> RawReading {
        RawReading::Length {
            px: self.length_px(),
            sigma: path_sigma(marking_error_px, 2),
        }
    }
}
