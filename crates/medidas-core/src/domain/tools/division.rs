use super::RawReading;
use crate::domain::calibration::path_sigma;
use crate::domain::geometry::{self, Point};
use crate::domain::{DomainError, Estimate};

/// Segmento con marcas a intervalos regulares.
#[derive(Debug, Clone, PartialEq)]
pub struct Division {
    points: [Point; 2],
    parts: u16,
}

impl Division {
    pub const MAX_PARTS: u16 = 100;

    pub fn new(a: Point, b: Point, parts: u16) -> Result<Self, DomainError> {
        geometry::validate_all(&[a, b])?;
        if !(2..=Self::MAX_PARTS).contains(&parts) {
            return Err(DomainError::InvalidParts);
        }
        Ok(Self {
            points: [a, b],
            parts,
        })
    }

    pub fn points(&self) -> &[Point] {
        &self.points
    }

    pub fn set_point(&mut self, index: usize, p: Point) -> Result<(), DomainError> {
        geometry::set_point(&mut self.points, index, p)
    }

    pub fn parts(&self) -> u16 {
        self.parts
    }

    pub fn marks(&self) -> impl Iterator<Item = Point> + '_ {
        let [a, b] = self.points;
        (1..self.parts).map(move |i| {
            let t = f64::from(i) / f64::from(self.parts);
            Point::new(a.x + (b.x - a.x) * t, a.y + (b.y - a.y) * t)
        })
    }

    pub(super) fn raw(&self, marking_error: f64) -> RawReading {
        let total = Estimate::new(
            self.points[0].distance_to(self.points[1]),
            path_sigma(marking_error, 2),
        );
        RawReading::Division {
            total,
            parts: self.parts,
        }
    }
}
