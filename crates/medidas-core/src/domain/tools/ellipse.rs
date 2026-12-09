use std::f64::consts::PI;

use super::RawReading;
use crate::domain::calibration::path_sigma;
use crate::domain::geometry::{self, Point};
use crate::domain::{DomainError, Estimate};

/// Círculo (centro y radio) o elipse alineada con los ejes (esquinas opuestas).
#[derive(Debug, Clone, PartialEq)]
pub struct Ellipse {
    points: [Point; 2],
    circle: bool,
}

impl Ellipse {
    pub fn new(a: Point, b: Point, circle: bool) -> Result<Self, DomainError> {
        geometry::validate_all(&[a, b])?;
        Ok(Self {
            points: [a, b],
            circle,
        })
    }

    pub fn points(&self) -> &[Point] {
        &self.points
    }

    pub fn set_point(&mut self, index: usize, p: Point) -> Result<(), DomainError> {
        geometry::set_point(&mut self.points, index, p)
    }

    pub fn is_circle(&self) -> bool {
        self.circle
    }

    pub fn center(&self) -> Point {
        let [a, b] = self.points;
        if self.circle {
            a
        } else {
            Point::new((a.x + b.x) * 0.5, (a.y + b.y) * 0.5)
        }
    }

    pub fn diameters(&self) -> (f64, f64) {
        let [a, b] = self.points;
        if self.circle {
            let d = 2.0 * a.distance_to(b);
            (d, d)
        } else {
            ((b.x - a.x).abs(), (b.y - a.y).abs())
        }
    }

    pub(super) fn raw(&self, marking_error: f64) -> RawReading {
        let (width, height) = self.diameters();
        let sigma = path_sigma(marking_error, 2);
        let x = Estimate::new(width, if self.circle { 2.0 * sigma } else { sigma });
        let y = Estimate::new(height, x.margin);
        let (perimeter, area) = if self.circle {
            // Ambos diámetros dependen del mismo radio.
            (
                Estimate::new(PI * width, PI * x.margin),
                Estimate::new(PI * width * width / 4.0, PI * width * x.margin / 2.0),
            )
        } else {
            (
                {
                    let (value, dx, dy) =
                        super::girth::ellipse_perimeter(width / 2.0, height / 2.0);
                    Estimate::new(value, sigma * dx.hypot(dy) / 2.0)
                },
                Estimate::new(
                    PI * width * height / 4.0,
                    PI * sigma * width.hypot(height) / 4.0,
                ),
            )
        };
        RawReading::Ellipse {
            x,
            y,
            perimeter,
            area,
        }
    }
}
