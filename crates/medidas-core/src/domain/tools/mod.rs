//! Herramientas de medición.
//!
//! Modelo: cada herramienta es un tipo propio en su módulo (`distance.rs`,
//! `angle.rs`…) con su geometría, validación y cálculo; [`Shape`] es un enum
//! cerrado que las agrupa. Añadir una herramienta = un módulo nuevo + una
//! variante en [`Shape`] y [`ToolKind`] + un brazo en cada `match` (el
//! compilador señala todos los sitios, también el del formato `.lum`). El
//! código de las herramientas existentes no se toca.
//!
//! Se prefiere el enum a `Box<dyn Tool>` porque: no hay una asignación ni
//! una vtable por medida; serializar un conjunto cerrado y versionado es
//! trivial (un trait abierto exigiría un registro de constructores para
//! leer archivos); y comparar/clonar medidas para deshacer sale gratis.

mod angle;
mod distance;
mod division;
mod ellipse;
mod girth;
mod head_ruler;
mod polyline;
mod projected;
mod ratio;
mod rectangle;
mod sheet;

pub use angle::Angle;
pub use distance::Distance;
pub use division::Division;
pub use ellipse::Ellipse;
pub(crate) use girth::GirthEstimates;
pub use girth::{Girth, GirthZone, GIRTH_MODEL_UNCERTAINTY};
pub use head_ruler::HeadRuler;
pub use polyline::Polyline;
pub use projected::{Axis, Projected};
pub use ratio::Ratio;
pub use rectangle::Rectangle;
pub(crate) use sheet::SheetEstimates;
pub use sheet::{Landmark, Sheet};

use super::calibration::{path_sigma, MAX_PATH_POINTS};
use super::{Document, DomainError, Estimate, ImageId, MeasurementId, Point};

/// Tipo de herramienta, sin datos: para la barra de herramientas y para
/// saber qué entrada pedir al usuario.
#[derive(Debug, Clone, Copy, PartialEq, Eq, Hash)]
pub enum ToolKind {
    Distance,
    Polyline,
    Angle,
    Height,
    Width,
    Rectangle,
    Circle,
    Ellipse,
    Division,
    HeadRuler,
    Sheet,
    Girth,
    Ratio,
}

/// Qué tiene que aportar el usuario para crear una medida.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum ToolInput {
    /// Entre `min` y `max` clics sobre la imagen.
    Points { min: usize, max: usize },
    /// Elegir dos medidas existentes (numerador y denominador).
    TwoMeasurements,
    /// Herramienta guiada: los puntos con nombre de [`Landmark::ALL`], en
    /// ese orden; los opcionales se pueden saltar. Se crea con
    /// [`Shape::sheet`].
    Landmarks,
}

impl ToolKind {
    pub const ALL: [ToolKind; 13] = [
        ToolKind::Distance,
        ToolKind::Polyline,
        ToolKind::Angle,
        ToolKind::Height,
        ToolKind::Width,
        ToolKind::Rectangle,
        ToolKind::HeadRuler,
        ToolKind::Sheet,
        ToolKind::Girth,
        ToolKind::Ratio,
        ToolKind::Circle,
        ToolKind::Ellipse,
        ToolKind::Division,
    ];

    /// Nombre para mostrar; también base del nombre por defecto de la medida.
    pub const fn name(self) -> &'static str {
        match self {
            ToolKind::Distance => "Distancia",
            ToolKind::Polyline => "Polilínea",
            ToolKind::Angle => "Ángulo",
            ToolKind::Height => "Altura",
            ToolKind::Width => "Anchura",
            ToolKind::Rectangle => "Rectángulo",
            ToolKind::Circle => "Círculo",
            ToolKind::Ellipse => "Elipse",
            ToolKind::Division => "División de segmento",
            ToolKind::HeadRuler => "Regla de cabezas",
            ToolKind::Sheet => "Ficha",
            ToolKind::Girth => "Contorno",
            ToolKind::Ratio => "Proporción",
        }
    }

    pub const fn input(self) -> ToolInput {
        match self {
            ToolKind::Distance
            | ToolKind::Height
            | ToolKind::Width
            | ToolKind::Rectangle
            | ToolKind::Circle
            | ToolKind::Ellipse
            | ToolKind::Division
            | ToolKind::Girth => ToolInput::Points { min: 2, max: 2 },
            ToolKind::Angle | ToolKind::HeadRuler => ToolInput::Points { min: 3, max: 3 },
            ToolKind::Polyline => ToolInput::Points {
                min: 2,
                max: MAX_PATH_POINTS,
            },
            ToolKind::Sheet => ToolInput::Landmarks,
            ToolKind::Ratio => ToolInput::TwoMeasurements,
        }
    }
}

/// Geometría de una medida.
#[derive(Debug, Clone, PartialEq)]
pub enum Shape {
    Distance(Distance),
    Polyline(Polyline),
    Angle(Angle),
    Projected(Projected),
    Rectangle(Rectangle),
    Ellipse(Ellipse),
    Division(Division),
    HeadRuler(HeadRuler),
    Sheet(Sheet),
    Girth(Girth),
    Ratio(Ratio),
}

/// Resultado en píxeles, antes de convertir a la unidad de visualización.
/// Los `sigma` son la desviación estimada (px) por el error de marcado.
///
/// La variante de la ficha es mucho mayor que las demás; como en
/// [`super::Reading`], se prefiere eso a una asignación por evaluación.
#[allow(clippy::large_enum_variant)]
#[derive(Debug, Clone, Copy, PartialEq)]
pub(crate) enum RawReading {
    Length {
        px: f64,
        sigma: f64,
    },
    Angle(Estimate),
    Rectangle {
        width: f64,
        height: f64,
        sigma: f64,
    },
    Ellipse {
        x: Estimate,
        y: Estimate,
        perimeter: Estimate,
        area: Estimate,
    },
    Division {
        total: Estimate,
        parts: u16,
    },
    /// Regla de cabezas: estatura y cabeza en px (margen ± = σ) y cabezas
    /// (adimensional, con la propagación correlacionada de la coronilla).
    HeadRuler {
        stature: Estimate,
        head: Estimate,
        heads: Estimate,
    },
    /// Ficha: longitudes en px (margen ± = σ) y proporciones.
    Sheet(SheetEstimates),
    /// Contorno: perímetro, ancho y profundidad en px (margen ± = σ).
    Girth(GirthEstimates),
    Ratio(Estimate),
}

impl Shape {
    /// Construye la forma de una herramienta a partir de los clics del
    /// usuario, en orden. Para [`ToolKind::Ratio`] usa [`Shape::ratio`] y
    /// para [`ToolKind::Sheet`], [`Shape::sheet`] (ambas dan
    /// [`DomainError::NotPointBased`] aquí). [`ToolKind::Girth`] crea un
    /// contorno de cintura con la profundidad supuesta; para otra zona o un
    /// enlace, [`Shape::girth`].
    pub fn from_points(kind: ToolKind, points: Vec<Point>) -> Result<Shape, DomainError> {
        Ok(match kind {
            ToolKind::Distance => {
                let [a, b] = exactly(&points)?;
                Shape::Distance(Distance::new(a, b)?)
            }
            ToolKind::Polyline => Shape::Polyline(Polyline::new(points)?),
            ToolKind::Angle => {
                let [a, vertex, b] = exactly(&points)?;
                Shape::Angle(Angle::new(a, vertex, b)?)
            }
            ToolKind::Height | ToolKind::Width => {
                let [a, b] = exactly(&points)?;
                let axis = if kind == ToolKind::Height {
                    Axis::Vertical
                } else {
                    Axis::Horizontal
                };
                Shape::Projected(Projected::new(axis, a, b)?)
            }
            ToolKind::Rectangle => {
                let [a, b] = exactly(&points)?;
                Shape::Rectangle(Rectangle::new(a, b)?)
            }
            ToolKind::Circle | ToolKind::Ellipse => {
                let [a, b] = exactly(&points)?;
                Shape::Ellipse(Ellipse::new(a, b, kind == ToolKind::Circle)?)
            }
            ToolKind::Division => {
                let [a, b] = exactly(&points)?;
                Shape::Division(Division::new(a, b, 3)?)
            }
            ToolKind::HeadRuler => {
                let [crown, chin, ground] = exactly(&points)?;
                Shape::HeadRuler(HeadRuler::new(crown, chin, ground)?)
            }
            ToolKind::Girth => {
                let [a, b] = exactly(&points)?;
                Shape::Girth(Girth::new(a, b, GirthZone::Waist, None)?)
            }
            ToolKind::Sheet | ToolKind::Ratio => return Err(DomainError::NotPointBased),
        })
    }

    /// Proporción `numerator / denominator` entre dos medidas existentes.
    pub fn ratio(numerator: MeasurementId, denominator: MeasurementId) -> Shape {
        Shape::Ratio(Ratio::new(numerator, denominator))
    }

    /// Ficha del personaje con los puntos dados (ver [`Sheet::new`]).
    pub fn sheet(points: &[(Landmark, Point)]) -> Result<Shape, DomainError> {
        Sheet::new(points).map(Shape::Sheet)
    }

    /// Contorno entre los bordes `a` y `b` (ver [`Girth::new`]).
    pub fn girth(
        a: Point,
        b: Point,
        zone: GirthZone,
        depth: Option<MeasurementId>,
    ) -> Result<Shape, DomainError> {
        Girth::new(a, b, zone, depth).map(Shape::Girth)
    }

    pub fn kind(&self) -> ToolKind {
        match self {
            Shape::Distance(_) => ToolKind::Distance,
            Shape::Polyline(_) => ToolKind::Polyline,
            Shape::Angle(_) => ToolKind::Angle,
            Shape::Projected(p) => match p.axis() {
                Axis::Vertical => ToolKind::Height,
                Axis::Horizontal => ToolKind::Width,
            },
            Shape::Rectangle(_) => ToolKind::Rectangle,
            Shape::Ellipse(e) if e.is_circle() => ToolKind::Circle,
            Shape::Ellipse(_) => ToolKind::Ellipse,
            Shape::Division(_) => ToolKind::Division,

            Shape::HeadRuler(_) => ToolKind::HeadRuler,
            Shape::Sheet(_) => ToolKind::Sheet,
            Shape::Girth(_) => ToolKind::Girth,
            Shape::Ratio(_) => ToolKind::Ratio,
        }
    }

    /// Puntos editables (tiradores). Vacío para la proporción.
    pub fn points(&self) -> &[Point] {
        match self {
            Shape::Distance(t) => t.points(),
            Shape::Polyline(t) => t.points(),
            Shape::Angle(t) => t.points(),
            Shape::Projected(t) => t.points(),
            Shape::Rectangle(t) => t.points(),
            Shape::Ellipse(t) => t.points(),
            Shape::Division(t) => t.points(),

            Shape::HeadRuler(t) => t.points(),
            Shape::Sheet(t) => t.points(),
            Shape::Girth(t) => t.points(),
            Shape::Ratio(_) => &[],
        }
    }

    /// Mueve el punto `index`. Si falla, la forma no cambia.
    pub fn set_point(&mut self, index: usize, p: Point) -> Result<(), DomainError> {
        match self {
            Shape::Distance(t) => t.set_point(index, p),
            Shape::Polyline(t) => t.set_point(index, p),
            Shape::Angle(t) => t.set_point(index, p),
            Shape::Projected(t) => t.set_point(index, p),
            Shape::Rectangle(t) => t.set_point(index, p),
            Shape::Ellipse(t) => t.set_point(index, p),
            Shape::Division(t) => t.set_point(index, p),

            Shape::HeadRuler(t) => t.set_point(index, p),
            Shape::Sheet(t) => t.set_point(index, p),
            Shape::Girth(t) => t.set_point(index, p),
            Shape::Ratio(_) => Err(DomainError::PointIndexOutOfRange { index, len: 0 }),
        }
    }

    /// ¿Cuenta como longitud (admisible en la comparativa, como referencia,
    /// como unidad…)? Mismo criterio que [`Shape::length_px`], sin error de
    /// marcado.
    pub fn counts_as_length(&self) -> bool {
        self.length_px(0.0).is_some()
    }

    /// Longitud en píxeles y su desviación, si la forma es una longitud.
    /// La regla de cabezas y la ficha cuentan como longitud por su
    /// estatura, que está definida aunque el resto esté mal colocado. El
    /// contorno **no**: su perímetro no es una longitud recta y no debe
    /// servir de referencia, unidad, transferencia de escala, cabeza ni
    /// profundidad de otro contorno (solo cuenta como longitud en las
    /// proporciones, que leen su perímetro con [`Shape::raw`]).
    pub(crate) fn length_px(&self, marking_error_px: f64) -> Option<(f64, f64)> {
        match self {
            Shape::HeadRuler(t) => return Some((t.stature_px(), path_sigma(marking_error_px, 2))),
            Shape::Sheet(t) => return Some((t.stature_px(), path_sigma(marking_error_px, 2))),
            _ => {}
        }
        match self.raw_geometry(marking_error_px) {
            Some(Ok(RawReading::Length { px, sigma })) => Some((px, sigma)),
            Some(Ok(RawReading::Division { total, .. })) => Some((total.value, total.margin)),
            _ => None,
        }
    }

    /// `[estatura, cabeza, cabezas]` de las formas que pueden hacer de
    /// «cabeza» (regla de cabezas y ficha); `None` para las demás. Error si
    /// la cabeza no se puede calcular.
    pub(crate) fn head_estimates(
        &self,
        marking_error_px: f64,
    ) -> Option<Result<[Estimate; 3], DomainError>> {
        match self {
            Shape::HeadRuler(t) => Some(t.estimates(marking_error_px)),
            Shape::Sheet(t) => Some(t.head_estimates(marking_error_px)),
            _ => None,
        }
    }

    /// Resultado de las herramientas puramente geométricas; `None` para las
    /// que dependen del documento (proporción y contorno, que puede tomar
    /// su profundidad de otra medida).
    fn raw_geometry(&self, marking_error_px: f64) -> Option<Result<RawReading, DomainError>> {
        let e = marking_error_px;
        Some(match self {
            Shape::Distance(t) => Ok(t.raw(e)),
            Shape::Polyline(t) => Ok(t.raw(e)),
            Shape::Angle(t) => t.raw(e),
            Shape::Projected(t) => Ok(t.raw(e)),
            Shape::Rectangle(t) => Ok(t.raw(e)),
            Shape::Ellipse(t) => Ok(t.raw(e)),
            Shape::Division(t) => Ok(t.raw(e)),

            Shape::HeadRuler(t) => t.raw(e),
            Shape::Sheet(t) => t.raw(e),
            Shape::Girth(_) | Shape::Ratio(_) => return None,
        })
    }

    /// Resultado en píxeles de la medida, que está en la imagen `image`.
    pub(crate) fn raw(&self, doc: &Document, image: ImageId) -> Result<RawReading, DomainError> {
        match self {
            Shape::Ratio(r) => r.evaluate(doc).map(RawReading::Ratio),
            Shape::Girth(g) => g.raw(doc, image),
            other => other
                .raw_geometry(doc.marking_error_px())
                .unwrap_or(Err(DomainError::NotPointBased)),
        }
    }
}

/// Exige exactamente `N` puntos.
fn exactly<const N: usize>(points: &[Point]) -> Result<[Point; N], DomainError> {
    super::geometry::check_count(points.len(), N, N)?;
    let mut out = [Point::default(); N];
    out.copy_from_slice(points);
    Ok(out)
}

#[cfg(test)]
mod tests {
    use super::*;

    fn p(x: f64, y: f64) -> Point {
        Point::new(x, y)
    }

    #[test]
    fn from_points_checks_counts() {
        assert_eq!(
            Shape::from_points(ToolKind::Distance, vec![p(0.0, 0.0)]),
            Err(DomainError::NotEnoughPoints {
                required: 2,
                got: 1
            })
        );
        assert_eq!(
            Shape::from_points(ToolKind::Angle, vec![p(0.0, 0.0); 4]),
            Err(DomainError::TooManyPoints { max: 3, got: 4 })
        );
        assert_eq!(
            Shape::from_points(ToolKind::Ratio, vec![]),
            Err(DomainError::NotPointBased)
        );
        assert_eq!(
            Shape::from_points(ToolKind::Distance, vec![p(f64::NAN, 0.0), p(0.0, 0.0)]),
            Err(DomainError::InvalidPoint)
        );
    }

    #[test]
    fn every_point_tool_round_trips_its_kind() {
        for kind in ToolKind::ALL {
            let ToolInput::Points { min, .. } = kind.input() else {
                continue;
            };
            let pts: Vec<Point> = (0..min)
                .map(|i| p(i as f64 * 10.0, i as f64 * 7.0))
                .collect();
            let shape = Shape::from_points(kind, pts.clone()).unwrap();
            assert_eq!(shape.kind(), kind);
            assert_eq!(shape.points(), &pts[..]);
        }
    }

    #[test]
    fn geometric_readings() {
        let e = 0.0;
        let d = Shape::from_points(ToolKind::Distance, vec![p(0.0, 0.0), p(3.0, 4.0)]).unwrap();
        assert_eq!(d.length_px(e), Some((5.0, 0.0)));

        let poly = Shape::from_points(
            ToolKind::Polyline,
            vec![p(0.0, 0.0), p(3.0, 4.0), p(3.0, 14.0)],
        )
        .unwrap();
        assert_eq!(poly.length_px(e), Some((15.0, 0.0)));

        let h = Shape::from_points(ToolKind::Height, vec![p(10.0, 50.0), p(40.0, 10.0)]).unwrap();
        assert_eq!(h.length_px(e), Some((40.0, 0.0)));
        let w = Shape::from_points(ToolKind::Width, vec![p(10.0, 50.0), p(40.0, 10.0)]).unwrap();
        assert_eq!(w.length_px(e), Some((30.0, 0.0)));

        let r =
            Shape::from_points(ToolKind::Rectangle, vec![p(10.0, 50.0), p(40.0, 10.0)]).unwrap();
        assert_eq!(
            r.raw_geometry(e),
            Some(Ok(RawReading::Rectangle {
                width: 30.0,
                height: 40.0,
                sigma: 0.0
            }))
        );
        assert_eq!(r.length_px(e), None);
    }

    #[test]
    fn counts_as_length_matches_length_px() {
        let shape = |k, pts: &[(f64, f64)]| {
            Shape::from_points(k, pts.iter().map(|&(x, y)| p(x, y)).collect()).unwrap()
        };
        let line = [(0.0, 0.0), (0.0, 10.0)];
        for k in [ToolKind::Distance, ToolKind::Height, ToolKind::Width] {
            assert!(shape(k, &line).counts_as_length());
        }
        assert!(
            shape(ToolKind::HeadRuler, &[(0.0, 0.0), (0.0, 2.0), (0.0, 10.0)]).counts_as_length()
        );
        assert!(!shape(ToolKind::Rectangle, &line).counts_as_length());
        assert!(!shape(ToolKind::Angle, &[(1.0, 0.0), (0.0, 0.0), (0.0, 1.0)]).counts_as_length());
        let ratio = Shape::ratio(MeasurementId::from_raw(1), MeasurementId::from_raw(2));
        assert!(!ratio.counts_as_length());
    }

    #[test]
    fn head_ruler_is_a_length_by_its_stature() {
        let pts = vec![p(0.0, 0.0), p(0.0, 25.0), p(0.0, 200.0)];
        let mut s = Shape::from_points(ToolKind::HeadRuler, pts).unwrap();
        assert_eq!(s.kind(), ToolKind::HeadRuler);
        assert_eq!(s.length_px(0.0), Some((200.0, 0.0)));
        let (_, sigma) = s.length_px(1.0).unwrap();
        assert!((sigma - 2f64.sqrt()).abs() < 1e-12);
        let Some(Ok(RawReading::HeadRuler { heads, .. })) = s.raw_geometry(0.0) else {
            panic!("se esperaba una regla");
        };
        assert_eq!(heads, Estimate::exact(8.0));
        // Mentón fuera de sitio: la lectura falla, la estatura sigue.
        s.set_point(1, p(0.0, 300.0)).unwrap();
        assert_eq!(
            s.raw_geometry(0.0),
            Some(Err(DomainError::DegenerateHeadRuler))
        );
        assert_eq!(s.length_px(0.0), Some((200.0, 0.0)));
    }

    #[test]
    fn coincident_points_are_valid_zero_length() {
        let d = Shape::from_points(ToolKind::Distance, vec![p(1.0, 1.0), p(1.0, 1.0)]).unwrap();
        assert_eq!(d.length_px(0.0), Some((0.0, 0.0)));
        let a = Shape::from_points(ToolKind::Angle, vec![p(1.0, 1.0); 3]).unwrap();
        assert_eq!(a.raw_geometry(0.0), Some(Err(DomainError::DegenerateAngle)));
    }

    #[test]
    fn marking_error_propagates() {
        let d = Shape::from_points(ToolKind::Distance, vec![p(0.0, 0.0), p(0.0, 100.0)]).unwrap();
        let (_, sigma) = d.length_px(1.0).unwrap();
        assert!((sigma - 2f64.sqrt()).abs() < 1e-12);
        let a = Shape::from_points(
            ToolKind::Angle,
            vec![p(100.0, 0.0), p(0.0, 0.0), p(0.0, 100.0)],
        )
        .unwrap();
        let Some(Ok(RawReading::Angle(est))) = a.raw_geometry(1.0) else {
            panic!("se esperaba un ángulo");
        };
        assert!((est.value - 90.0).abs() < 1e-9);
        assert!(est.margin > 0.5 && est.margin < 2.0, "{}", est.margin);
    }

    #[test]
    fn set_point_moves_and_validates() {
        let mut s =
            Shape::from_points(ToolKind::Rectangle, vec![p(0.0, 0.0), p(1.0, 1.0)]).unwrap();
        s.set_point(1, p(5.0, 5.0)).unwrap();
        assert_eq!(s.points()[1], p(5.0, 5.0));
        assert!(s.set_point(2, p(0.0, 0.0)).is_err());
        assert!(s.set_point(0, p(f64::INFINITY, 0.0)).is_err());
        assert_eq!(s.points()[0], p(0.0, 0.0));
        let mut r = Shape::ratio(MeasurementId::from_raw(1), MeasurementId::from_raw(2));
        assert!(r.set_point(0, p(0.0, 0.0)).is_err());
        assert!(r.points().is_empty());
    }
}
