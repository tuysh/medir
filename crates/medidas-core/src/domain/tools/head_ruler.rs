use super::RawReading;
use crate::domain::calibration::path_sigma;
use crate::domain::geometry::{self, Point, MIN_LENGTH_PX};
use crate::domain::{DomainError, Estimate};

/// Regla de cabezas: cuántas alturas de cabeza mide un personaje.
///
/// Tres puntos, en este orden: coronilla, mentón y suelo (planta de los
/// pies). El eje es coronilla→suelo y su longitud es la estatura; el alto de
/// la cabeza es la proyección de mentón − coronilla sobre ese eje, así que
/// sirve con personajes inclinados y el mentón no tiene que caer justo
/// sobre el eje.
///
/// Como [`super::Angle`], construir y mover puntos acepta cualquier punto
/// válido (un arrastre puede pasar por posiciones degeneradas); es
/// [`HeadRuler::heads`] la que falla con [`DomainError::DegenerateHeadRuler`].
#[derive(Debug, Clone, PartialEq)]
pub struct HeadRuler {
    points: [Point; 3],
}

/// Geometría derivada de los tres puntos.
struct Geometry {
    /// Estatura: longitud coronilla→suelo.
    stature: f64,
    /// Alto de cabeza: proyección del mentón sobre el eje.
    head: f64,
    /// Distancia del mentón al eje (componente perpendicular), al cuadrado.
    off_axis_sq: f64,
}

impl HeadRuler {
    pub fn new(crown: Point, chin: Point, ground: Point) -> Result<Self, DomainError> {
        geometry::validate_all(&[crown, chin, ground])?;
        Ok(Self {
            points: [crown, chin, ground],
        })
    }

    /// `[coronilla, mentón, suelo]`.
    pub fn points(&self) -> &[Point] {
        &self.points
    }

    pub fn crown(&self) -> Point {
        self.points[0]
    }

    pub fn chin(&self) -> Point {
        self.points[1]
    }

    pub fn ground(&self) -> Point {
        self.points[2]
    }

    pub fn set_point(&mut self, index: usize, p: Point) -> Result<(), DomainError> {
        geometry::set_point(&mut self.points, index, p)
    }

    /// Estatura en píxeles (longitud del eje). Siempre definida, aunque el
    /// mentón esté mal colocado.
    pub fn stature_px(&self) -> f64 {
        self.crown().distance_to(self.ground())
    }

    /// Alto de cabeza en píxeles: proyección del mentón sobre el eje.
    /// Falla si la regla es degenerada.
    pub fn head_px(&self) -> Result<f64, DomainError> {
        self.geometry().map(|a| a.head)
    }

    /// Estatura / alto de cabeza. Falla si la regla es degenerada.
    pub fn heads(&self) -> Result<f64, DomainError> {
        self.geometry().map(|a| a.stature / a.head)
    }

    /// Eje y proyección; error si el eje mide 0 o el mentón no cae entre la
    /// coronilla y el suelo (proyección ≤ 0 o mayor que la estatura).
    fn geometry(&self) -> Result<Geometry, DomainError> {
        let [c, m, g] = self.points;
        let (dx, dy) = (g.x - c.x, g.y - c.y);
        let stature = dx.hypot(dy);
        if geometry::below_min_length(stature) {
            return Err(DomainError::DegenerateHeadRuler);
        }
        let (vx, vy) = (m.x - c.x, m.y - c.y);
        let head = (vx * dx + vy * dy) / stature;
        if head.is_nan() || head < MIN_LENGTH_PX || head > stature {
            return Err(DomainError::DegenerateHeadRuler);
        }
        let off_axis = (dx * vy - dy * vx) / stature;
        Ok(Geometry {
            stature,
            head,
            off_axis_sq: off_axis * off_axis,
        })
    }

    /// Propagación lineal con error σ por coordenada en los tres puntos.
    ///
    /// Con `u` el unitario del eje, `L` la estatura, `h` la cabeza y `w` la
    /// componente del mentón perpendicular al eje (`|w|² = off_axis_sq`):
    ///
    /// - Estatura: ∂L/∂suelo = u, ∂L/∂coronilla = −u ⇒ σL = σ·√2.
    /// - Cabeza: ∂h/∂mentón = u, ∂h/∂suelo = w/L, ∂h/∂coronilla = −u − w/L
    ///   ⇒ σh = σ·√(2 + 2|w|²/L²).
    /// - Cabezas `n = L/h`: la coronilla mueve a la vez numerador y
    ///   denominador, así que sus errores están correlacionados y no se
    ///   pueden sumar en cuadratura como si fueran independientes. El
    ///   gradiente completo da ∂n/∂suelo = u/h − w/h², ∂n/∂mentón = −L·u/h²,
    ///   ∂n/∂coronilla = (L − h)·u/h² + w/h², y como u ⟂ w:
    ///   σn = (σ/h²)·√(h² + L² + (L − h)² + 2|w|²).
    ///
    /// Frente a la suma independiente (√(2h² + 2L²)) sobra −2Lh: mover la
    /// coronilla alarga o acorta a la vez estatura y cabeza, y el cociente
    /// cambia menos.
    pub(super) fn raw(&self, marking_error_px: f64) -> Result<RawReading, DomainError> {
        let [stature, head, heads] = self.estimates(marking_error_px)?;
        Ok(RawReading::HeadRuler {
            stature,
            head,
            heads,
        })
    }

    /// `[estatura, cabeza, cabezas]` con sus márgenes (px, px, adimensional);
    /// ver [`HeadRuler::raw`] para la propagación.
    pub(crate) fn estimates(&self, marking_error_px: f64) -> Result<[Estimate; 3], DomainError> {
        let Geometry {
            stature: l,
            head: h,
            off_axis_sq: w2,
        } = self.geometry()?;
        let s = marking_error_px;
        let heads_sigma = s / (h * h) * (h * h + l * l + (l - h) * (l - h) + 2.0 * w2).sqrt();
        let head_sigma = s * (2.0 + 2.0 * w2 / (l * l)).sqrt();
        Ok([
            Estimate::new(l, path_sigma(s, 2)),
            Estimate::new(h, head_sigma),
            Estimate::new(l / h, heads_sigma),
        ])
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    fn p(x: f64, y: f64) -> Point {
        Point::new(x, y)
    }

    fn ruler(c: (f64, f64), m: (f64, f64), g: (f64, f64)) -> HeadRuler {
        HeadRuler::new(p(c.0, c.1), p(m.0, m.1), p(g.0, g.1)).unwrap()
    }

    fn reading(r: &HeadRuler, e: f64) -> (Estimate, Estimate, Estimate) {
        match r.raw(e).unwrap() {
            RawReading::HeadRuler {
                stature,
                head,
                heads,
            } => (stature, head, heads),
            other => panic!("{other:?}"),
        }
    }

    #[test]
    fn vertical_character() {
        let r = ruler((0.0, 0.0), (0.0, 25.0), (0.0, 200.0));
        assert_eq!(r.stature_px(), 200.0);
        assert_eq!(r.head_px(), Ok(25.0));
        assert_eq!(r.heads(), Ok(8.0));
        let (stature, head, heads) = reading(&r, 0.0);
        assert_eq!(stature, Estimate::exact(200.0));
        assert_eq!(head, Estimate::exact(25.0));
        assert_eq!(heads, Estimate::exact(8.0));
    }

    #[test]
    fn tilted_character() {
        // Eje en diagonal 3-4-5: estatura 250, mentón a 1/8 del eje.
        let r = ruler((10.0, 10.0), (10.0 + 18.75, 10.0 + 25.0), (160.0, 210.0));
        assert!((r.stature_px() - 250.0).abs() < 1e-9);
        assert!((r.head_px().unwrap() - 31.25).abs() < 1e-9);
        assert!((r.heads().unwrap() - 8.0).abs() < 1e-9);
    }

    #[test]
    fn chin_off_axis_is_projected() {
        // El mentón se separa 30 px del eje: la cabeza sigue midiendo 25.
        let r = ruler((0.0, 0.0), (30.0, 25.0), (0.0, 200.0));
        assert!((r.head_px().unwrap() - 25.0).abs() < 1e-12);
        assert!((r.heads().unwrap() - 8.0).abs() < 1e-12);
        // Separarse del eje añade incertidumbre a la cabeza y a las cabezas.
        let on_axis = reading(&ruler((0.0, 0.0), (0.0, 25.0), (0.0, 200.0)), 1.0);
        let off_axis = reading(&r, 1.0);
        assert!(off_axis.1.margin > on_axis.1.margin);
        assert!(off_axis.2.margin > on_axis.2.margin);
        assert_eq!(off_axis.0, on_axis.0);
    }

    #[test]
    fn degenerate_rulers_fail_on_evaluation_not_construction() {
        let cases = [
            // Eje de longitud cero.
            ruler((5.0, 5.0), (5.0, 9.0), (5.0, 5.0)),
            // Mentón por encima de la coronilla.
            ruler((0.0, 10.0), (0.0, 0.0), (0.0, 200.0)),
            // Mentón a la altura de la coronilla (cabeza 0).
            ruler((0.0, 0.0), (40.0, 0.0), (0.0, 200.0)),
            // Mentón por debajo del suelo.
            ruler((0.0, 0.0), (0.0, 250.0), (0.0, 200.0)),
        ];
        for r in cases {
            assert_eq!(r.heads(), Err(DomainError::DegenerateHeadRuler));
            assert_eq!(r.head_px(), Err(DomainError::DegenerateHeadRuler));
            assert_eq!(r.raw(1.0), Err(DomainError::DegenerateHeadRuler));
        }
        // Mentón justo en el suelo: una cabeza, válido.
        assert_eq!(
            ruler((0.0, 0.0), (0.0, 200.0), (0.0, 200.0)).heads(),
            Ok(1.0)
        );
        assert_eq!(
            HeadRuler::new(p(f64::NAN, 0.0), p(0.0, 0.0), p(0.0, 1.0)),
            Err(DomainError::InvalidPoint)
        );
    }

    #[test]
    fn set_point_accepts_degenerate_positions() {
        let mut r = ruler((0.0, 0.0), (0.0, 25.0), (0.0, 200.0));
        r.set_point(2, p(0.0, 0.0)).unwrap();
        assert_eq!(r.heads(), Err(DomainError::DegenerateHeadRuler));
        r.set_point(2, p(0.0, 100.0)).unwrap();
        assert_eq!(r.heads(), Ok(4.0));
        assert_eq!(r.ground(), p(0.0, 100.0));
        assert_eq!(
            r.set_point(3, p(0.0, 0.0)),
            Err(DomainError::PointIndexOutOfRange { index: 3, len: 3 })
        );
        assert_eq!(
            r.set_point(1, p(f64::INFINITY, 0.0)),
            Err(DomainError::InvalidPoint)
        );
        assert_eq!(r.chin(), p(0.0, 25.0));
    }

    #[test]
    fn margins_scale_with_marking_error() {
        let r = ruler((0.0, 0.0), (0.0, 25.0), (0.0, 200.0));
        let (stature, head, heads) = reading(&r, 1.0);
        assert!(stature.margin > 0.0 && head.margin > 0.0 && heads.margin > 0.0);
        assert!((stature.margin - 2f64.sqrt()).abs() < 1e-12);
        assert!((head.margin - 2f64.sqrt()).abs() < 1e-12);
        let (_, _, heads2) = reading(&r, 2.0);
        assert!((heads2.margin - 2.0 * heads.margin).abs() < 1e-12);
        let (stature, head, heads) = reading(&r, 0.0);
        assert_eq!((stature.margin, head.margin, heads.margin), (0.0, 0.0, 0.0));
    }

    /// Fija la propagación correlacionada: el margen de las cabezas debe
    /// coincidir con la suma en cuadratura del gradiente numérico respecto a
    /// las seis coordenadas (independientes), y ser menor que el de tratar
    /// estatura y cabeza como independientes.
    #[test]
    fn heads_margin_accounts_for_shared_crown() {
        let cases = [
            ruler((0.0, 0.0), (0.0, 25.0), (0.0, 200.0)),
            ruler((10.0, 10.0), (40.0, 30.0), (160.0, 210.0)),
            ruler((0.0, 0.0), (-30.0, 60.0), (20.0, 180.0)),
        ];
        let sigma = 1.5;
        for r in cases {
            let (stature, head, heads) = reading(&r, sigma);
            let mut sum_sq = 0.0;
            let step = 1e-4;
            for i in 0..3 {
                for coord in 0..2 {
                    let shifted = |delta: f64| {
                        let mut q = r.clone();
                        let mut pt = q.points()[i];
                        if coord == 0 {
                            pt.x += delta;
                        } else {
                            pt.y += delta;
                        }
                        q.set_point(i, pt).unwrap();
                        q.heads().unwrap()
                    };
                    let d = (shifted(step) - shifted(-step)) / (2.0 * step);
                    sum_sq += d * d;
                }
            }
            let numeric = sigma * sum_sq.sqrt();
            assert!(
                (heads.margin - numeric).abs() < 1e-6 * numeric,
                "{} frente a {numeric}",
                heads.margin
            );
            let independent = heads.value * stature.relative_margin().hypot(head.relative_margin());
            assert!(
                heads.margin < independent,
                "{} ≥ {independent}",
                heads.margin
            );
        }
    }
}
