use std::f64::consts::PI;

use super::RawReading;
use crate::domain::calibration::path_sigma;
use crate::domain::geometry::{self, Point};
use crate::domain::{Calibration, Document, DomainError, Estimate, ImageId, MeasurementId};

/// Margen relativo del **modelo**: el contorno de un cuerpo no es una
/// elipse exacta (aplanamientos, concavidades, el pecho o los glúteos que
/// sobresalen). Se suma en cuadratura al resto del margen, siempre: aunque
/// el ancho y la profundidad fueran exactos, el perímetro estimado seguiría
/// llevando este ±5 %. Es un valor razonable, no una medida: con
/// secciones reales de torso la elipse de Ramanujan suele quedar a pocos
/// puntos porcentuales del perímetro medido con cinta.
pub const GIRTH_MODEL_UNCERTAINTY: f64 = 0.05;

/// Zona del cuerpo de un [`Girth`].
///
/// Cada zona trae una proporción profundidad/ancho **supuesta**
/// ([`GirthZone::assumed_depth_ratio`]) para cuando no hay una vista de
/// perfil con la que medir la profundidad.
#[derive(Debug, Clone, Copy, PartialEq, Eq, Hash)]
pub enum GirthZone {
    Bust,
    Waist,
    Hip,
    /// Brazo, muslo, pantorrilla, cuello…: secciones casi redondas.
    Limb,
}

impl GirthZone {
    pub const ALL: [GirthZone; 4] = [
        GirthZone::Bust,
        GirthZone::Waist,
        GirthZone::Hip,
        GirthZone::Limb,
    ];

    /// Nombre para mostrar: «Busto», «Cintura»…
    pub const fn name(self) -> &'static str {
        match self {
            GirthZone::Bust => "Busto",
            GirthZone::Waist => "Cintura",
            GirthZone::Hip => "Cadera",
            GirthZone::Limb => "Extremidad o cuello",
        }
    }

    /// Proporción profundidad/ancho que se supone en la zona, con su
    /// tolerancia (margen ±, que se trata como una desviación).
    ///
    /// Son **supuestos razonables, no datos exactos**: órdenes de magnitud
    /// de la antropometría de adultos (profundidad frente a anchura de
    /// pecho, cintura y cadera en encuestas tipo ANSUR II o CAESAR; las
    /// extremidades y el cuello son casi circulares). Varían mucho con el
    /// sexo, la complexión y, en un personaje dibujado, con el estilo; por
    /// eso la tolerancia es amplia a propósito (nunca menor que ±0,08) y el
    /// resultado avisa de que la profundidad es supuesta. Una profundidad
    /// medida en una vista de perfil (ver [`Girth::depth`]) la sustituye.
    pub const fn assumed_depth_ratio(self) -> Estimate {
        match self {
            GirthZone::Bust => Estimate::new(0.78, 0.12),
            GirthZone::Waist => Estimate::new(0.76, 0.12),
            GirthZone::Hip => Estimate::new(0.68, 0.10),
            GirthZone::Limb => Estimate::new(0.95, 0.10),
        }
    }
}

/// Contorno estimado (perímetro de busto, cintura, cadera…).
///
/// Dos puntos: los bordes del cuerpo a esa altura en una vista de frente;
/// el **ancho** es su distancia. La sección se trata como una elipse de
/// ejes ancho × profundidad, y la **profundidad** sale de una de dos
/// fuentes:
///
/// - **supuesta**: ancho × la proporción de la zona
///   ([`GirthZone::assumed_depth_ratio`]), si no hay enlace;
/// - **enlazada**: la longitud de otra medida ([`Girth::depth`]), típicamente
///   una anchura tomada en una vista de perfil, de la misma imagen o de otra
///   imagen calibrada. Como en [`super::Ratio`], si esa medida se borra el
///   contorno queda pendiente y devuelve
///   [`DomainError::MissingReference`] hasta que se deshaga el borrado.
///
/// El perímetro cuenta como longitud en las proporciones (cintura/cadera),
/// pero el contorno **no** es una longitud recta: no sirve de referencia de
/// calibración, unidad, transferencia de escala, cabeza ni profundidad de
/// otro contorno (`Shape::length_px` da `None`).
///
/// Como [`super::Angle`], construir y mover puntos acepta cualquier punto
/// válido; es la evaluación la que falla con
/// [`DomainError::DegenerateGirth`] si el ancho o la profundidad son nulos.
#[derive(Debug, Clone, PartialEq)]
pub struct Girth {
    points: [Point; 2],
    zone: GirthZone,
    depth: Option<MeasurementId>,
}

/// Valores derivados de un contorno, en píxeles de su imagen.
#[derive(Debug, Clone, Copy, PartialEq)]
pub(crate) struct GirthEstimates {
    pub zone: GirthZone,
    pub perimeter: Estimate,
    pub width: Estimate,
    pub depth: Estimate,
    pub depth_assumed: bool,
}

impl Girth {
    pub fn new(
        a: Point,
        b: Point,
        zone: GirthZone,
        depth: Option<MeasurementId>,
    ) -> Result<Self, DomainError> {
        geometry::validate_all(&[a, b])?;
        Ok(Self {
            points: [a, b],
            zone,
            depth,
        })
    }

    /// Los dos bordes del cuerpo.
    pub fn points(&self) -> &[Point] {
        &self.points
    }

    pub fn zone(&self) -> GirthZone {
        self.zone
    }

    /// Medida que da la profundidad; `None` = profundidad supuesta.
    pub fn depth(&self) -> Option<MeasurementId> {
        self.depth
    }

    pub fn with_zone(self, zone: GirthZone) -> Self {
        Self { zone, ..self }
    }

    pub fn with_depth(self, depth: Option<MeasurementId>) -> Self {
        Self { depth, ..self }
    }

    pub fn set_point(&mut self, index: usize, p: Point) -> Result<(), DomainError> {
        geometry::set_point(&mut self.points, index, p)
    }

    /// Ancho de frente en píxeles (distancia entre los dos puntos).
    pub fn width_px(&self) -> f64 {
        self.points[0].distance_to(self.points[1])
    }

    pub(super) fn raw(&self, doc: &Document, image: ImageId) -> Result<RawReading, DomainError> {
        self.estimates(doc, image).map(RawReading::Girth)
    }

    /// Perímetro, ancho y profundidad en píxeles de `image` (la imagen del
    /// contorno), con sus márgenes.
    ///
    /// **Márgenes** (primer orden; σ = error de marcado por coordenada):
    ///
    /// - ancho `w`: σ_w = σ·√2, como una distancia;
    /// - profundidad supuesta `d = w·r` (`r` ± σ_r, de la zona):
    ///   σ_d = √((r·σ_w)² + (w·σ_r)²). En el perímetro, `d` no es
    ///   independiente de `w`: con semiejes a = w/2, b = r·w/2, se deriva
    ///   respecto a `w` y a `r`: σ_P² = (½(P_a + r·P_b)·σ_w)² + (P_b·w/2·σ_r)²;
    /// - profundidad enlazada: la de su medida (`length_px`, σ incluido),
    ///   independiente del ancho: σ_P² = (P_a·σ_w/2)² + (P_b·σ_d/2)²;
    /// - más el término del modelo, [`GIRTH_MODEL_UNCERTAINTY`]·P, en
    ///   cuadratura. Sin error de marcado y con profundidad enlazada exacta
    ///   el margen es exactamente ese 5 %.
    ///
    /// `P_a`, `P_b` son las derivadas analíticas de la fórmula de Ramanujan
    /// (ver [`ellipse_perimeter`]).
    ///
    /// **Escala.** Todo sale en píxeles de `image`; la conversión a la
    /// unidad de visualización la hace después el documento, una sola vez,
    /// con la incertidumbre de la escala de `image` (que afecta por igual a
    /// ancho y perímetro y así no se cuenta dos veces). Si la profundidad
    /// viene de **otra imagen** (ambas calibradas, si no
    /// [`DomainError::IncomparableScales`]), se pasa a píxeles de `image`
    /// como `d_B·s_B/s_A` (s = metros por píxel) con un margen que lleva el
    /// error de la medida y la incertidumbre de la escala de su imagen
    /// (s_B), pero **no** la de s_A: esa ya la aplica la conversión final al
    /// perímetro entero. Al pasar a unidades reales esto es conservador (la
    /// escala de `image` solo afecta de verdad a la parte del ancho, y se
    /// aplica al perímetro completo) y no cuenta ninguna escala dos veces.
    /// Mostrado en píxeles o en una unidad propia de `image`, la
    /// profundidad equivalente dependería también de s_A y no se suma:
    /// simplificación aceptada para un caso raro.
    ///
    /// Lo mismo en una proporción entre dos contornos de la misma imagen
    /// cuyas profundidades vienen de otra (cintura/cadera de frente con el
    /// perfil aparte): la escala de `image` se cancela en la proporción,
    /// pero no en la parte de la profundidad, y la incertidumbre de la otra
    /// escala se suma como independiente en numerador y denominador. Los
    /// dos efectos van en sentidos opuestos y son de décimas de punto.
    pub(crate) fn estimates(
        &self,
        doc: &Document,
        image: ImageId,
    ) -> Result<GirthEstimates, DomainError> {
        let e = doc.marking_error_px();
        let w = self.width_px();
        let sigma_w = path_sigma(e, 2);
        // El enlace se resuelve antes de mirar la geometría: un contorno
        // pendiente lo dice aunque además sea degenerado.
        let linked = match self.depth {
            Some(id) => Some(linked_depth(doc, image, id)?),
            None => None,
        };
        if geometry::below_min_length(w) {
            return Err(DomainError::DegenerateGirth);
        }
        let (depth, perimeter_sigma) = match linked {
            None => {
                let r = self.zone.assumed_depth_ratio();
                let d = w * r.value;
                let (p, pa, pb) = ellipse_perimeter(w / 2.0, d / 2.0);
                let from_w = 0.5 * (pa + r.value * pb) * sigma_w;
                let from_r = pb * (w / 2.0) * r.margin;
                let depth = Estimate::new(d, (r.value * sigma_w).hypot(w * r.margin));
                (depth, (p, from_w.hypot(from_r)))
            }
            Some(depth) => {
                if !(depth.value.is_finite() && depth.value > 0.0) {
                    return Err(DomainError::DegenerateGirth);
                }
                let (p, pa, pb) = ellipse_perimeter(w / 2.0, depth.value / 2.0);
                let sigma = (pa * sigma_w / 2.0).hypot(pb * depth.margin / 2.0);
                (depth, (p, sigma))
            }
        };
        let (p, sigma) = perimeter_sigma;
        Ok(GirthEstimates {
            zone: self.zone,
            perimeter: Estimate::new(p, sigma.hypot(p * GIRTH_MODEL_UNCERTAINTY)),
            width: Estimate::new(w, sigma_w),
            depth,
            depth_assumed: linked.is_none(),
        })
    }
}

/// Profundidad que aporta la medida `id`, en píxeles de `image`.
fn linked_depth(
    doc: &Document,
    image: ImageId,
    id: MeasurementId,
) -> Result<Estimate, DomainError> {
    let (depth_image, m) = doc
        .find_measurement(id)
        .ok_or(DomainError::MissingReference(id))?;
    let (px, sigma) = m
        .shape()
        .length_px(doc.marking_error_px())
        .ok_or(DomainError::InvalidGirthDepth)?;
    if depth_image.id() == image {
        return Ok(Estimate::new(px, sigma));
    }
    let scale = |img| match doc.calibration(img) {
        Some(Calibration::Uniform(s)) => Ok((s.meters_per_pixel(), s.relative_uncertainty())),
        None => Err(DomainError::IncomparableScales),
    };
    let (s_a, _) = scale(image)?;
    let (s_b, rel_b) = scale(depth_image.id())?;
    let factor = s_b / s_a;
    let value = px * factor;
    Ok(Estimate::new(value, (sigma * factor).hypot(value * rel_b)))
}

/// Perímetro de una elipse de semiejes `a`, `b` (≥ 0) por la segunda
/// aproximación de Ramanujan:
///
/// `P = π (a + b) (1 + 3h / (10 + √(4 − 3h)))`, `h = ((a − b)/(a + b))²`.
///
/// Exacta para el círculo; error relativo de unos 4·10⁻⁴ en el caso
/// extremo b = 0 y por debajo de 10⁻⁹ con las proporciones de un cuerpo
/// (b/a ≥ 0,5).
///
/// Devuelve `(P, ∂P/∂a, ∂P/∂b)`, las derivadas analíticas:
///
/// Con s = a + b, g(h) = 1 + 3h/(10 + q), q = √(4 − 3h):
/// P = π·s·g(h); ∂h/∂a = 4b(a − b)/s³, ∂h/∂b = −4a(a − b)/s³;
/// g'(h) = 3/(10 + q) + 9h/(2q(10 + q)²); ∂P/∂x = π(g + s·g'·∂h/∂x).
/// q ≥ 1 porque h ∈ [0, 1], así que nada se divide por cero si s > 0.
pub(super) fn ellipse_perimeter(a: f64, b: f64) -> (f64, f64, f64) {
    let s = a + b;
    if s.is_nan() || s <= 0.0 {
        return (0.0, 0.0, 0.0);
    }
    let t = (a - b) / s;
    let h = t * t;
    let q = (4.0 - 3.0 * h).sqrt();
    let g = 1.0 + 3.0 * h / (10.0 + q);
    let dg = 3.0 / (10.0 + q) + 9.0 * h / (2.0 * q * (10.0 + q) * (10.0 + q));
    let s3 = s * s * s;
    let dh_da = 4.0 * b * (a - b) / s3;
    let dh_db = -4.0 * a * (a - b) / s3;
    (
        PI * s * g,
        PI * (g + s * dg * dh_da),
        PI * (g + s * dg * dh_db),
    )
}

#[cfg(test)]
mod tests;
