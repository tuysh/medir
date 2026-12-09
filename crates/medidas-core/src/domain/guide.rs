//! Líneas guía de una imagen: horizontales o verticales que la cruzan
//! entera para comparar niveles (ojos, hombros…). Una horizontal puede ser
//! el suelo de la imagen; con suelo, cada horizontal da su altura sobre él
//! ([`super::Document::guide_level`]).
//!
//! Una guía no es una medida: vive en su imagen ([`super::ReferenceImage`]),
//! no entra en la comparativa ni en las proporciones.

use super::{normalize_name, DomainError, GuideId, Point, Quantity};

/// Máximo de guías por imagen. Se aplica al crear, al reconstruir y al leer
/// un `.lum`: nunca se guarda algo que luego no se pueda abrir, y un archivo
/// dañado no reserva memoria sin límite.
pub const MAX_GUIDES: usize = 1000;

/// Prefijo del nombre por defecto («Guía 3»).
const DEFAULT_NAME: &str = "Guía";

/// Orientación de una guía.
#[derive(Debug, Clone, Copy, PartialEq, Eq, Hash)]
pub enum GuideOrientation {
    /// Cruza la imagen de izquierda a derecha; su posición es una `y`.
    Horizontal,
    /// Cruza la imagen de arriba abajo; su posición es una `x`.
    Vertical,
}

/// Línea guía: id estable (del contador único del documento), nombre
/// editable, orientación y posición en píxeles de imagen (`y` si es
/// horizontal, `x` si es vertical).
#[derive(Debug, Clone, PartialEq)]
pub struct Guide {
    id: GuideId,
    name: String,
    orientation: GuideOrientation,
    position: f64,
}

impl Guide {
    /// Crea una guía validando el nombre y que la posición sea finita. Que
    /// caiga dentro de la imagen lo comprueba la imagen al recibirla
    /// ([`super::ReferenceImage::with_guides`]).
    pub fn new(
        id: GuideId,
        name: String,
        orientation: GuideOrientation,
        position: f64,
    ) -> Result<Self, DomainError> {
        if !position.is_finite() {
            return Err(DomainError::GuideOutsideImage);
        }
        Ok(Self {
            id,
            name: normalize_name(name)?,
            orientation,
            position,
        })
    }

    pub fn id(&self) -> GuideId {
        self.id
    }

    pub fn name(&self) -> &str {
        &self.name
    }

    pub fn orientation(&self) -> GuideOrientation {
        self.orientation
    }

    /// `y` (horizontal) o `x` (vertical), en píxeles de imagen.
    pub fn position(&self) -> f64 {
        self.position
    }

    /// `name` debe venir ya normalizado.
    pub(crate) fn replace_name(&mut self, name: String) -> String {
        std::mem::replace(&mut self.name, name)
    }

    /// `position` debe venir ya validada contra la imagen.
    pub(crate) fn replace_position(&mut self, position: f64) -> f64 {
        std::mem::replace(&mut self.position, position)
    }
}

/// Lo que se muestra junto a una guía ([`super::Document::guide_level`]).
#[derive(Debug, Clone, Copy, PartialEq)]
pub enum GuideLevel<'a> {
    /// Es el suelo de la imagen (nivel 0).
    Ground,
    /// Guía horizontal de una imagen con suelo: altura sobre el suelo
    /// (`y_suelo − y`, negativa si queda por debajo) en la unidad de
    /// visualización de la imagen, o en píxeles si esa unidad no está
    /// disponible, con su margen.
    Height(Quantity<'a>),
    /// Horizontal sin suelo en la imagen, o vertical: su posición (`y` o
    /// `x`) en píxeles de imagen, sin margen (la guía está, por definición,
    /// donde se colocó).
    Position(Quantity<'a>),
}

/// Nombre por defecto para una guía nueva entre `guides`: «Guía N», con el
/// primer N libre a partir del número de guías + 1.
pub(crate) fn suggest_name(guides: &[Guide]) -> String {
    (guides.len() + 1..)
        .map(|n| format!("{DEFAULT_NAME} {n}"))
        .find(|name| guides.iter().all(|g| g.name() != name))
        .unwrap_or_else(|| DEFAULT_NAME.to_owned())
}

/// Ajusta `point` a las guías: su `y` pasa a ser la de la horizontal más
/// cercana si está a `tolerance_px` o menos, y su `x` la de la vertical más
/// cercana con la misma regla (cada eje por separado). A igual distancia
/// gana la primera de la lista. Sin guías o con una tolerancia ≤ 0 o no
/// finita, devuelve el punto tal cual.
pub(crate) fn snap(guides: &[Guide], point: Point, tolerance_px: f64) -> Point {
    // NaN no es finito: queda descartado aquí también.
    if !tolerance_px.is_finite() || tolerance_px <= 0.0 {
        return point;
    }
    let nearest = |orientation: GuideOrientation, coord: f64| {
        let mut best: Option<(f64, f64)> = None;
        for g in guides.iter().filter(|g| g.orientation == orientation) {
            let d = (g.position - coord).abs();
            if d <= tolerance_px && best.is_none_or(|(bd, _)| d < bd) {
                best = Some((d, g.position));
            }
        }
        best.map_or(coord, |(_, pos)| pos)
    };
    Point::new(
        nearest(GuideOrientation::Vertical, point.x),
        nearest(GuideOrientation::Horizontal, point.y),
    )
}

#[cfg(test)]
mod tests {
    use super::*;

    fn guide(id: u64, name: &str, o: GuideOrientation, pos: f64) -> Guide {
        Guide::new(GuideId::from_raw(id), name.into(), o, pos).unwrap()
    }

    use GuideOrientation::{Horizontal as H, Vertical as V};

    #[test]
    fn new_validates_name_and_finiteness() {
        let g = guide(1, "  Ojos ", H, 12.5);
        assert_eq!(g.name(), "Ojos");
        assert_eq!(g.position(), 12.5);
        assert_eq!(g.orientation(), H);
        for bad in [f64::NAN, f64::INFINITY, f64::NEG_INFINITY] {
            assert_eq!(
                Guide::new(GuideId::from_raw(1), "g".into(), H, bad),
                Err(DomainError::GuideOutsideImage)
            );
        }
        assert_eq!(
            Guide::new(GuideId::from_raw(1), " ".into(), V, 1.0),
            Err(DomainError::EmptyName)
        );
    }

    #[test]
    fn default_names_skip_used_ones() {
        assert_eq!(suggest_name(&[]), "Guía 1");
        let gs = [guide(1, "Guía 2", H, 0.0), guide(2, "Ojos", V, 0.0)];
        assert_eq!(suggest_name(&gs), "Guía 3");
        let gs = [guide(1, "Guía 1", H, 0.0)];
        assert_eq!(suggest_name(&gs), "Guía 2");
        let gs = [guide(1, "Ojos", H, 0.0)];
        assert_eq!(suggest_name(&gs), "Guía 2");
    }

    #[test]
    fn snapping_per_axis() {
        let gs = [
            guide(1, "a", H, 100.0),
            guide(2, "b", H, 110.0),
            guide(3, "c", V, 50.0),
        ];
        let p = Point::new;
        // Solo horizontal.
        assert_eq!(snap(&gs, p(10.0, 103.0), 5.0), p(10.0, 100.0));
        // La más cercana de las dos horizontales.
        assert_eq!(snap(&gs, p(10.0, 106.0), 5.0), p(10.0, 110.0));
        // Solo vertical.
        assert_eq!(snap(&gs, p(52.0, 300.0), 5.0), p(50.0, 300.0));
        // Ambas a la vez.
        assert_eq!(snap(&gs, p(47.0, 99.0), 5.0), p(50.0, 100.0));
        // Justo en el límite se ajusta; fuera, no.
        assert_eq!(snap(&gs, p(0.0, 95.0), 5.0), p(0.0, 100.0));
        assert_eq!(snap(&gs, p(0.0, 94.9), 5.0), p(0.0, 94.9));
        // Empate: la primera de la lista.
        assert_eq!(snap(&gs, p(0.0, 105.0), 5.0), p(0.0, 100.0));
        let rev = [gs[1].clone(), gs[0].clone()];
        assert_eq!(snap(&rev, p(0.0, 105.0), 5.0), p(0.0, 110.0));
        // Tolerancia 0, negativa o no finita, o sin guías: tal cual.
        for t in [0.0, -1.0, f64::NAN, f64::INFINITY] {
            assert_eq!(snap(&gs, p(50.0, 100.0), t), p(50.0, 100.0));
        }
        assert_eq!(snap(&[], p(1.0, 2.0), 10.0), p(1.0, 2.0));
    }
}
