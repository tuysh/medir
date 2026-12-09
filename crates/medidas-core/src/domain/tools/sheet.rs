use super::{HeadRuler, RawReading};
use crate::domain::calibration::path_sigma;
use crate::domain::geometry::{self, Point, MIN_LENGTH_PX};
use crate::domain::{DomainError, Estimate};

/// Punto del cuerpo que se marca en la ficha del personaje (vista frontal).
///
/// El orden de las variantes es el orden canónico: el de [`Landmark::ALL`],
/// el de los puntos guardados en [`Sheet`] y el del formato `.lum` (bit
/// `i` de la máscara = `ALL[i]`), y también el orden en que la interfaz
/// pide los puntos. No se reordena: añadir un punto nuevo va al final.
#[derive(Debug, Clone, Copy, PartialEq, Eq, Hash)]
pub enum Landmark {
    /// Coronilla. Obligatorio.
    Crown,
    /// Suelo, a la altura de la planta de los pies. Obligatorio.
    Ground,
    Chin,
    /// Un hombro (cualquiera).
    ShoulderA,
    /// El otro hombro: de él sale el brazo que se mide.
    ShoulderB,
    /// Codo del brazo de [`Landmark::ShoulderB`].
    Elbow,
    /// Muñeca del brazo de [`Landmark::ShoulderB`].
    Wrist,
    Waist,
    Crotch,
    Knee,
}

impl Landmark {
    /// Todos, en orden canónico.
    pub const ALL: [Landmark; 10] = [
        Landmark::Crown,
        Landmark::Ground,
        Landmark::Chin,
        Landmark::ShoulderA,
        Landmark::ShoulderB,
        Landmark::Elbow,
        Landmark::Wrist,
        Landmark::Waist,
        Landmark::Crotch,
        Landmark::Knee,
    ];

    /// Máscara con todos los puntos que esta versión conoce.
    pub const KNOWN_MASK: u16 = (1 << Self::ALL.len()) - 1;

    /// Posición en el orden canónico.
    pub const fn index(self) -> usize {
        self as usize
    }

    /// Bit del punto en la máscara de [`Sheet::mask`].
    pub const fn bit(self) -> u16 {
        1 << self as u16
    }

    /// Nombre para mostrar, con artículo, pensado para completar «Marca …»:
    /// «la coronilla», «el codo de ese brazo»…
    pub const fn name(self) -> &'static str {
        match self {
            Landmark::Crown => "la coronilla",
            Landmark::Ground => "el suelo (planta de los pies)",
            Landmark::Chin => "el mentón",
            Landmark::ShoulderA => "un hombro",
            Landmark::ShoulderB => "el otro hombro",
            Landmark::Elbow => "el codo de ese brazo",
            Landmark::Wrist => "la muñeca de ese brazo",
            Landmark::Waist => "la cintura",
            Landmark::Crotch => "la entrepierna",
            Landmark::Knee => "la rodilla",
        }
    }

    /// Coronilla y suelo: definen el eje y la estatura. El resto se puede
    /// saltar.
    pub const fn is_required(self) -> bool {
        matches!(self, Landmark::Crown | Landmark::Ground)
    }
}

/// Ficha guiada del personaje: una sola medida con puntos del cuerpo con
/// nombre ([`Landmark`]) de la que salen de una vez estatura, cabezas,
/// alturas, segmentos y proporciones.
///
/// Se guarda compacta: una máscara de los puntos presentes y esos puntos en
/// orden canónico, en una única asignación. `points()[i]` es el punto de
/// `landmark_at(i)`.
///
/// Como [`super::Angle`] y [`HeadRuler`], construir y mover puntos acepta
/// cualquier punto válido; es la evaluación la que informa de lo
/// degenerado (ver [`Sheet::raw`]).
#[derive(Debug, Clone, PartialEq)]
pub struct Sheet {
    mask: u16,
    points: Box<[Point]>,
}

/// Valores derivados de la ficha, en píxeles (las proporciones,
/// adimensionales). `None` = falta un punto o está en posición degenerada.
#[derive(Debug, Clone, Copy, PartialEq)]
pub(crate) struct SheetEstimates {
    pub stature: Estimate,
    pub head: Option<Estimate>,
    pub heads: Option<Estimate>,
    pub shoulder_width: Option<Estimate>,
    pub shoulder_height: Option<Estimate>,
    pub waist_height: Option<Estimate>,
    pub torso: Option<Estimate>,
    pub arm: Option<Estimate>,
    pub leg: Option<Estimate>,
    pub thigh: Option<Estimate>,
    pub shin: Option<Estimate>,
    pub leg_ratio: Option<Estimate>,
    pub arm_ratio: Option<Estimate>,
    pub shoulders_in_heads: Option<Estimate>,
}

impl Sheet {
    /// Crea la ficha con los puntos dados, en cualquier orden. Exige
    /// coronilla y suelo; rechaza puntos repetidos y no válidos.
    pub fn new(points: &[(Landmark, Point)]) -> Result<Self, DomainError> {
        let mut slots = [None; Landmark::ALL.len()];
        for &(landmark, p) in points {
            if !p.is_valid() {
                return Err(DomainError::InvalidPoint);
            }
            let slot = &mut slots[landmark.index()];
            if slot.is_some() {
                return Err(DomainError::DuplicateLandmark(landmark));
            }
            *slot = Some(p);
        }
        if let Some(&missing) = Landmark::ALL
            .iter()
            .find(|l| l.is_required() && slots[l.index()].is_none())
        {
            return Err(DomainError::MissingLandmark(missing));
        }
        let mask = Landmark::ALL
            .iter()
            .filter(|l| slots[l.index()].is_some())
            .fold(0, |m, l| m | l.bit());
        Ok(Self {
            mask,
            points: slots.iter().flatten().copied().collect(),
        })
    }

    /// Bits ([`Landmark::bit`]) de los puntos presentes.
    pub fn mask(&self) -> u16 {
        self.mask
    }

    /// Puntos presentes, en orden canónico (tiradores).
    pub fn points(&self) -> &[Point] {
        &self.points
    }

    /// Puntos presentes, en orden canónico: el i-ésimo corresponde a
    /// `points()[i]`.
    pub fn landmarks(&self) -> impl Iterator<Item = Landmark> {
        let mask = self.mask;
        Landmark::ALL
            .into_iter()
            .filter(move |l| mask & l.bit() != 0)
    }

    pub fn has(&self, landmark: Landmark) -> bool {
        self.mask & landmark.bit() != 0
    }

    /// Índice en [`Sheet::points`] del punto, si está.
    pub fn index_of(&self, landmark: Landmark) -> Option<usize> {
        self.has(landmark)
            .then(|| (self.mask & (landmark.bit() - 1)).count_ones() as usize)
    }

    /// Qué punto es `points()[index]`.
    pub fn landmark_at(&self, index: usize) -> Option<Landmark> {
        self.landmarks().nth(index)
    }

    pub fn point(&self, landmark: Landmark) -> Option<Point> {
        self.index_of(landmark).map(|i| self.points[i])
    }

    pub fn crown(&self) -> Point {
        // Coronilla y suelo siempre están (los exige `new`) y son los dos
        // primeros en orden canónico.
        self.points[0]
    }

    pub fn ground(&self) -> Point {
        self.points[1]
    }

    /// Mueve el punto `index` (en el orden de [`Sheet::points`]).
    pub fn set_point(&mut self, index: usize, p: Point) -> Result<(), DomainError> {
        geometry::set_point(&mut self.points, index, p)
    }

    /// Estatura en píxeles (longitud del eje coronilla→suelo). Siempre
    /// definida, aunque el resto esté mal colocado.
    pub fn stature_px(&self) -> f64 {
        self.crown().distance_to(self.ground())
    }

    /// `[estatura, cabeza, cabezas]` como los da una [`HeadRuler`] con la
    /// coronilla, el mentón y el suelo de la ficha (mismo cálculo y margen).
    /// Error si el eje es nulo, si falta el mentón o si no cae entre la
    /// coronilla y el suelo.
    pub(crate) fn head_estimates(
        &self,
        marking_error_px: f64,
    ) -> Result<[Estimate; 3], DomainError> {
        if geometry::below_min_length(self.stature_px()) {
            return Err(DomainError::DegenerateSheet);
        }
        let chin = self
            .point(Landmark::Chin)
            .ok_or(DomainError::MissingLandmark(Landmark::Chin))?;
        HeadRuler::new(self.crown(), chin, self.ground())?
            .estimates(marking_error_px)
            .map_err(|_| DomainError::MisplacedLandmark(Landmark::Chin))
    }

    pub(super) fn raw(&self, marking_error_px: f64) -> Result<RawReading, DomainError> {
        self.estimates(marking_error_px).map(RawReading::Sheet)
    }

    /// Todos los valores derivados. Error solo si el eje coronilla→suelo
    /// es nulo; lo demás que no se pueda calcular sale `None`.
    ///
    /// **Alturas** (cabeza, alturas de hombros y cintura, torso, pierna,
    /// muslo, pantorrilla): distancias *a lo largo del eje*, proyectando
    /// cada punto sobre él, así que valen con el personaje inclinado y con
    /// puntos que no caen justo sobre el eje. El nivel de hombros es el
    /// punto medio de los hombros presentes.
    ///
    /// **Degenerado** (el valor sale `None`, el resto sigue):
    /// - cabeza y cabezas: lo mismo que en [`HeadRuler`] (mentón por encima
    ///   de la coronilla, a su altura o por debajo del suelo);
    /// - un nivel (hombros, cintura, entrepierna, rodilla) cuya proyección
    ///   cae fuera del segmento coronilla→suelo: todo valor que lo usa;
    /// - torso y muslo con los extremos invertidos (entrepierna por encima
    ///   de los hombros, rodilla por encima de la entrepierna).
    ///
    /// Una longitud nula es válida (como una distancia de puntos
    /// coincidentes). Ancho de hombros y brazo son distancias euclídeas y
    /// nunca son degenerados.
    ///
    /// **Márgenes** (σ = error de marcado por coordenada, primer orden):
    /// - estatura, cabeza y cabezas: los de [`HeadRuler`] (exactos);
    /// - alturas `(b − a)·u`: σ·√(kₐ + k_b + 2|w|²/L²), con `w` la
    ///   componente de `b − a` perpendicular al eje, `L` la estatura y
    ///   `k = 1` por punto (½ por hombro si el nivel es la media de los
    ///   dos). Exacto: el término del eje (a través de `u`) es perpendicular
    ///   al de los extremos, también cuando un extremo es la coronilla o el
    ///   suelo;
    /// - ancho de hombros: σ·√2; brazo: σ·√(2 + |u₁ − u₂|²) con el codo
    ///   (gradiente exacto del camino; cota 4 si un tramo es nulo), σ·√2 sin
    ///   él;
    /// - proporciones `a/b`: suma en cuadratura de los dos términos como si
    ///   fueran independientes. Brazo/estatura y hombros/cabeza no
    ///   comparten puntos (exacto); pierna/estatura comparte el suelo, que
    ///   mueve los dos en el mismo sentido (correlación positiva), así que
    ///   tratarlos como independientes sobrestima: lado conservador.
    pub(crate) fn estimates(&self, marking_error_px: f64) -> Result<SheetEstimates, DomainError> {
        let e = marking_error_px;
        let axis =
            BodyAxis::new(self.crown(), self.ground()).ok_or(DomainError::DegenerateSheet)?;
        let stature = Estimate::new(axis.len, path_sigma(e, 2));
        let (head, heads) = match self.head_estimates(e) {
            Ok([_, head, heads]) => (Some(head), Some(heads)),
            Err(_) => (None, None),
        };

        // Niveles: (punto, peso k de su error), solo si caen en el eje.
        let level = |l: Landmark| {
            self.point(l)
                .filter(|&p| axis.contains(p))
                .map(|p| (p, 1.0))
        };
        let a = self.point(Landmark::ShoulderA);
        let b = self.point(Landmark::ShoulderB);
        let shoulders = match (a, b) {
            (Some(a), Some(b)) => Some((midpoint(a, b), 0.5)),
            (Some(p), None) | (None, Some(p)) => Some((p, 1.0)),
            (None, None) => None,
        }
        .filter(|&(p, _)| axis.contains(p));
        let ground = Some((self.ground(), 1.0));
        let (waist, crotch, knee) = (
            level(Landmark::Waist),
            level(Landmark::Crotch),
            level(Landmark::Knee),
        );
        let span = |from: Option<(Point, f64)>, to: Option<(Point, f64)>| {
            let (from, k_from) = from?;
            let (to, k_to) = to?;
            axis.span(from, k_from, to, k_to, e)
        };

        let shoulder_width = match (a, b) {
            (Some(a), Some(b)) => Some(Estimate::new(a.distance_to(b), path_sigma(e, 2))),
            _ => None,
        };
        let arm = match (b, self.point(Landmark::Wrist)) {
            (Some(s), Some(w)) => Some(arm_estimate(s, self.point(Landmark::Elbow), w, e)),
            _ => None,
        };
        let leg = span(crotch, ground);
        Ok(SheetEstimates {
            stature,
            head,
            heads,
            shoulder_width,
            shoulder_height: span(shoulders, ground),
            waist_height: span(waist, ground),
            torso: span(shoulders, crotch),
            arm,
            leg,
            thigh: span(crotch, knee),
            shin: span(knee, ground),
            leg_ratio: leg.and_then(|l| quotient(l, stature)),
            arm_ratio: arm.and_then(|a| quotient(a, stature)),
            shoulders_in_heads: shoulder_width.zip(head).and_then(|(w, h)| quotient(w, h)),
        })
    }
}

/// Eje coronilla→suelo.
struct BodyAxis {
    crown: Point,
    /// Unitario coronilla→suelo.
    u: (f64, f64),
    len: f64,
    /// Holgura para que un punto justo en la coronilla o en el suelo no
    /// quede fuera por redondeo.
    slack: f64,
}

impl BodyAxis {
    fn new(crown: Point, ground: Point) -> Option<Self> {
        let (dx, dy) = (ground.x - crown.x, ground.y - crown.y);
        let len = dx.hypot(dy);
        if geometry::below_min_length(len) {
            return None;
        }
        Some(Self {
            crown,
            u: (dx / len, dy / len),
            len,
            slack: MIN_LENGTH_PX + len * 1e-9,
        })
    }

    /// Distancia desde la coronilla a lo largo del eje.
    fn level(&self, p: Point) -> f64 {
        (p.x - self.crown.x) * self.u.0 + (p.y - self.crown.y) * self.u.1
    }

    /// `true` si la proyección de `p` cae entre la coronilla y el suelo.
    fn contains(&self, p: Point) -> bool {
        let t = self.level(p);
        t >= -self.slack && t <= self.len + self.slack
    }

    /// `(to − from)·u` con su margen (ver [`Sheet::estimates`]); `None` si
    /// `to` queda por encima de `from`.
    fn span(&self, from: Point, k_from: f64, to: Point, k_to: f64, e: f64) -> Option<Estimate> {
        let (vx, vy) = (to.x - from.x, to.y - from.y);
        let along = vx * self.u.0 + vy * self.u.1;
        if along < -self.slack {
            return None;
        }
        // |w| / L: componente perpendicular al eje, relativa a la estatura.
        let w_rel = (vx * self.u.1 - vy * self.u.0) / self.len;
        let margin = e * (k_from + k_to + 2.0 * w_rel * w_rel).sqrt();
        Some(Estimate::new(along.max(0.0), margin))
    }
}

fn midpoint(a: Point, b: Point) -> Point {
    Point::new((a.x + b.x) / 2.0, (a.y + b.y) / 2.0)
}

/// Camino hombro→(codo)→muñeca.
fn arm_estimate(shoulder: Point, elbow: Option<Point>, wrist: Point, e: f64) -> Estimate {
    let Some(elbow) = elbow else {
        return Estimate::new(shoulder.distance_to(wrist), path_sigma(e, 2));
    };
    let (upper, fore) = (shoulder.distance_to(elbow), elbow.distance_to(wrist));
    // |u₁ − u₂|²: gradiente respecto al codo; cota 4 si un tramo es nulo.
    let bend = if geometry::below_min_length(upper) || geometry::below_min_length(fore) {
        4.0
    } else {
        let u1 = (
            (elbow.x - shoulder.x) / upper,
            (elbow.y - shoulder.y) / upper,
        );
        let u2 = ((wrist.x - elbow.x) / fore, (wrist.y - elbow.y) / fore);
        (u1.0 - u2.0).powi(2) + (u1.1 - u2.1).powi(2)
    };
    Estimate::new(upper + fore, e * (2.0 + bend).sqrt())
}

/// `a / b` con los márgenes sumados en cuadratura; `None` si `b` no es
/// positivo.
fn quotient(a: Estimate, b: Estimate) -> Option<Estimate> {
    if b.value.is_nan() || b.value < MIN_LENGTH_PX {
        return None;
    }
    let value = a.value / b.value;
    let margin = (a.margin / b.value).hypot(value * b.margin / b.value);
    Some(Estimate::new(value, margin))
}

#[cfg(test)]
mod tests;
