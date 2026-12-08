//! Calibración: referencias de tamaño conocido y la escala que resulta de
//! combinarlas, con su incertidumbre.
//!
//! Una imagen puede tener varias [`Reference`]. Hoy existe un único tipo,
//! [`ReferenceKind::Length`] (un camino de longitud real conocida), y de él
//! sale una [`Calibration::Uniform`]. Ambos enums son `#[non_exhaustive]`:
//! están pensados para crecer con tipos como un rectángulo de tamaño conocido
//! (homografía), puntos de fuga o datos de cámara, sin que la API asuma que
//! calibrar es siempre «un escalar píxel → unidad».

use std::fmt;

use super::geometry::{self, Point};
use super::units::write_estimate;
use super::{
    normalize_name, DomainError, Estimate, ImageId, LengthUnit, MeasurementId, ReferenceId,
};

/// Longitud real máxima admitida (en la unidad que sea). Evita desbordes.
pub const MAX_REAL_LENGTH: f64 = 1.0e12;
/// Puntos máximos de un camino (polilínea o referencia).
pub const MAX_PATH_POINTS: usize = 100_000;
/// Error de marcado por extremo, en píxeles, si el usuario no indica otro.
pub const DEFAULT_MARKING_ERROR_PX: f64 = 1.5;
/// Error de marcado máximo admitido.
pub const MAX_MARKING_ERROR_PX: f64 = 1000.0;
/// Discrepancia entre referencias a partir de la cual conviene avisar (5 %).
pub const DISCREPANCY_WARNING: f64 = 0.05;

/// Longitud real con tolerancia (± en la misma unidad).
#[derive(Debug, Clone, Copy, PartialEq)]
pub struct RealLength {
    value: f64,
    tolerance: f64,
    unit: LengthUnit,
}

impl RealLength {
    /// Longitud exacta (tolerancia 0).
    pub fn new(value: f64, unit: LengthUnit) -> Result<Self, DomainError> {
        Self::with_tolerance(value, 0.0, unit)
    }

    /// Longitud aproximada: `value ± tolerance`. Exige `value > 0` y
    /// `0 ≤ tolerance < value`.
    pub fn with_tolerance(
        value: f64,
        tolerance: f64,
        unit: LengthUnit,
    ) -> Result<Self, DomainError> {
        if !(value.is_finite() && value > 0.0 && value <= MAX_REAL_LENGTH) {
            return Err(DomainError::InvalidLength);
        }
        if !(tolerance.is_finite() && tolerance >= 0.0 && tolerance < value) {
            return Err(DomainError::InvalidTolerance);
        }
        Ok(Self {
            value,
            tolerance,
            unit,
        })
    }

    /// Solo para constantes del propio crate que ya cumplen las invariantes.
    pub(crate) const fn from_trusted(value: f64, tolerance: f64, unit: LengthUnit) -> Self {
        Self {
            value,
            tolerance,
            unit,
        }
    }

    pub fn value(&self) -> f64 {
        self.value
    }

    pub fn tolerance(&self) -> f64 {
        self.tolerance
    }

    pub fn unit(&self) -> LengthUnit {
        self.unit
    }

    pub fn is_exact(&self) -> bool {
        self.tolerance == 0.0
    }

    pub fn meters(&self) -> f64 {
        self.value * self.unit.meters()
    }

    /// Valor y tolerancia expresados en `unit`.
    pub fn estimate_in(&self, unit: LengthUnit) -> Estimate {
        Estimate::new(
            self.unit.convert(self.value, unit),
            self.unit.convert(self.tolerance, unit),
        )
    }
}

/// Formato: `170 cm`, `203 cm ± 5`.
impl fmt::Display for RealLength {
    fn fmt(&self, f: &mut fmt::Formatter<'_>) -> fmt::Result {
        let suffix = [" ", self.unit.symbol()].concat();
        write_estimate(f, self.value, self.tolerance, &suffix)
    }
}

/// Origen de una referencia, para que la UI muestre «calibrado con: …».
#[derive(Debug, Clone, PartialEq)]
pub enum ReferenceSource {
    /// La estatura del personaje.
    CharacterHeight,
    /// Un objeto que el usuario nombra («puerta», «espada»…).
    Object { name: String },
    /// Una entrada del catálogo de [`super::presets`]. Se guarda una copia del
    /// nombre: el archivo no depende de que el catálogo cambie.
    Preset { key: String, name: String },
    /// Valor tomado de una medida de otra imagen del documento (vínculo de
    /// origen; el valor se copió al crear la referencia).
    Transferred {
        image: ImageId,
        measurement: MeasurementId,
    },
}

impl ReferenceSource {
    /// Etiqueta corta en español.
    pub fn label(&self) -> &str {
        match self {
            ReferenceSource::CharacterHeight => "altura del personaje",
            ReferenceSource::Object { name } | ReferenceSource::Preset { name, .. } => name,
            ReferenceSource::Transferred { .. } => "escala transferida de otra imagen",
        }
    }

    fn normalized(self) -> Result<Self, DomainError> {
        Ok(match self {
            ReferenceSource::Object { name } => ReferenceSource::Object {
                name: normalize_name(name)?,
            },
            ReferenceSource::Preset { key, name } => ReferenceSource::Preset {
                key: normalize_name(key)?,
                name: normalize_name(name)?,
            },
            other => other,
        })
    }
}

/// Qué se sabe de la referencia y dónde está marcada.
#[non_exhaustive]
#[derive(Debug, Clone, PartialEq)]
pub enum ReferenceKind {
    /// Camino abierto (dos puntos o una polilínea, p. ej. tobillo-rodilla-
    /// cadera-columna-cabeza en una pose no recta) cuya longitud real se
    /// conoce.
    Length {
        path: Vec<Point>,
        length: RealLength,
    },
}

/// Referencia de calibración de una imagen.
#[derive(Debug, Clone, PartialEq)]
pub struct Reference {
    id: ReferenceId,
    source: ReferenceSource,
    kind: ReferenceKind,
}

impl Reference {
    /// Referencia de longitud sobre un camino de 2 o más puntos.
    pub fn length(
        id: ReferenceId,
        source: ReferenceSource,
        path: Vec<Point>,
        length: RealLength,
    ) -> Result<Self, DomainError> {
        check_path(&path)?;
        Ok(Self {
            id,
            source: source.normalized()?,
            kind: ReferenceKind::Length { path, length },
        })
    }

    pub fn id(&self) -> ReferenceId {
        self.id
    }

    pub fn source(&self) -> &ReferenceSource {
        &self.source
    }

    pub fn kind(&self) -> &ReferenceKind {
        &self.kind
    }

    /// Puntos marcados (para dibujar y arrastrar tiradores).
    pub fn points(&self) -> &[Point] {
        match &self.kind {
            ReferenceKind::Length { path, .. } => path,
        }
    }

    /// Longitud real, si es una referencia de longitud.
    pub fn real_length(&self) -> Option<RealLength> {
        match &self.kind {
            ReferenceKind::Length { length, .. } => Some(*length),
        }
    }

    /// Texto para la UI: `altura del personaje: 170 cm`.
    pub fn describe(&self) -> String {
        match &self.kind {
            ReferenceKind::Length { length, .. } => format!("{}: {}", self.source.label(), length),
        }
    }

    pub(crate) fn set_point(&mut self, index: usize, p: Point) -> Result<(), DomainError> {
        match &mut self.kind {
            ReferenceKind::Length { path, .. } => {
                let old = *path.get(index).ok_or(DomainError::PointIndexOutOfRange {
                    index,
                    len: path.len(),
                })?;
                geometry::set_point(path, index, p)?;
                if geometry::below_min_length(geometry::path_length(path)) {
                    path[index] = old;
                    return Err(DomainError::ZeroLength);
                }
                Ok(())
            }
        }
    }

    pub(crate) fn set_real_length(&mut self, new: RealLength) {
        match &mut self.kind {
            ReferenceKind::Length { length, .. } => *length = new,
        }
    }

    /// Escala (m/px) que aporta esta referencia y su incertidumbre relativa.
    fn scale_sample(&self, marking_error_px: f64) -> (f64, f64) {
        match &self.kind {
            ReferenceKind::Length { path, length } => {
                let px = geometry::path_length(path);
                let sigma_px = path_sigma(marking_error_px, path.len());
                let meters = length.meters();
                let tolerance = length.tolerance * length.unit.meters();
                let rel = (tolerance / meters).hypot(sigma_px / px).max(1e-9);
                (meters / px, rel)
            }
        }
    }
}

pub(crate) fn check_path(path: &[Point]) -> Result<(), DomainError> {
    geometry::check_count(path.len(), 2, MAX_PATH_POINTS)?;
    geometry::validate_all(path)?;
    if geometry::below_min_length(geometry::path_length(path)) {
        return Err(DomainError::ZeroLength);
    }
    Ok(())
}

/// Desviación típica (px) de la longitud de un camino de `points` puntos si
/// cada punto se marca con un error `marking_error_px`. Aproximación: los
/// errores de los puntos son independientes y cada uno desplaza la longitud
/// ~1σ.
pub(crate) fn path_sigma(marking_error_px: f64, points: usize) -> f64 {
    marking_error_px * (points as f64).sqrt()
}

/// Calibración efectiva de una imagen, calculada a partir de sus referencias.
#[non_exhaustive]
#[derive(Debug, Clone, Copy, PartialEq)]
pub enum Calibration {
    /// Escala uniforme en toda la imagen (sin perspectiva).
    Uniform(UniformScale),
}

impl Calibration {
    /// Número de referencias que intervienen.
    pub fn reference_count(&self) -> usize {
        match self {
            Calibration::Uniform(s) => s.reference_count,
        }
    }

    /// Discrepancia relativa entre referencias (0,08 = «difieren un 8 %»).
    pub fn discrepancy(&self) -> f64 {
        match self {
            Calibration::Uniform(s) => s.discrepancy,
        }
    }

    /// `true` si las referencias discrepan más de [`DISCREPANCY_WARNING`].
    pub fn should_warn(&self) -> bool {
        self.discrepancy() > DISCREPANCY_WARNING
    }

    pub(crate) fn from_references(refs: &[Reference], marking_error_px: f64) -> Option<Self> {
        uniform_scale(refs, marking_error_px).map(Calibration::Uniform)
    }
}

/// Escala uniforme combinada.
#[derive(Debug, Clone, Copy, PartialEq)]
pub struct UniformScale {
    meters_per_px: f64,
    relative_uncertainty: f64,
    discrepancy: f64,
    reference_count: usize,
}

impl UniformScale {
    pub fn meters_per_pixel(&self) -> f64 {
        self.meters_per_px
    }

    /// Incertidumbre relativa de la escala (0,02 = ±2 %).
    pub fn relative_uncertainty(&self) -> f64 {
        self.relative_uncertainty
    }

    pub fn discrepancy(&self) -> f64 {
        self.discrepancy
    }

    pub fn reference_count(&self) -> usize {
        self.reference_count
    }
}

/// Combina las referencias de longitud con una media ponderada por el
/// inverso de la varianza absoluta de cada escala, `1/(rel·s)²` (una
/// tarjeta exacta pesa más que una puerta «±5 cm»). La incertidumbre es la
/// estadística, `1/√Σw`, multiplicada por el factor de Birge
/// `max(1, √(χ²/(n−1)))`: referencias coherentes entre sí no inflan el
/// margen y referencias que se contradicen más de lo que permiten sus
/// errores lo agrandan en proporción.
fn uniform_scale(refs: &[Reference], marking_error_px: f64) -> Option<UniformScale> {
    let samples = || refs.iter().map(|r| r.scale_sample(marking_error_px));
    // Peso = 1/σ², con σ = rel·s la desviación absoluta de cada escala.
    let weight = |scale: f64, rel: f64| 1.0 / (rel * scale * rel * scale);
    let (mut sum_w, mut sum_ws, mut count) = (0.0, 0.0, 0usize);
    let (mut min, mut max) = (f64::INFINITY, f64::NEG_INFINITY);
    for (scale, rel) in samples() {
        let w = weight(scale, rel);
        sum_w += w;
        sum_ws += w * scale;
        min = min.min(scale);
        max = max.max(scale);
        count += 1;
    }
    if count == 0 {
        return None;
    }
    let mean = sum_ws / sum_w;
    let statistical = 1.0 / sum_w.sqrt() / mean;
    let (birge, discrepancy) = if count > 1 {
        let chi2: f64 = samples()
            .map(|(scale, rel)| weight(scale, rel) * (scale - mean) * (scale - mean))
            .sum();
        let birge = (chi2 / (count - 1) as f64).sqrt().max(1.0);
        (birge, (max - min) / mean)
    } else {
        (1.0, 0.0)
    };
    Some(UniformScale {
        meters_per_px: mean,
        relative_uncertainty: statistical * birge,
        discrepancy,
        reference_count: count,
    })
}

/// Desviación relativa de cada referencia respecto a la escala combinada,
/// para que la UI señale la referencia que «no cuadra».
pub(crate) fn deviations(refs: &[Reference], marking_error_px: f64) -> Vec<(ReferenceId, f64)> {
    let Some(scale) = uniform_scale(refs, marking_error_px) else {
        return Vec::new();
    };
    refs.iter()
        .map(|r| {
            let (s, _) = r.scale_sample(marking_error_px);
            (r.id, (s - scale.meters_per_px) / scale.meters_per_px)
        })
        .collect()
}

#[cfg(test)]
mod tests {
    use super::*;

    fn cm(v: f64) -> RealLength {
        RealLength::new(v, LengthUnit::Centimeter).unwrap()
    }

    fn vertical(id: u64, px: f64, length: RealLength) -> Reference {
        Reference::length(
            ReferenceId::from_raw(id),
            ReferenceSource::CharacterHeight,
            vec![Point::new(0.0, 0.0), Point::new(0.0, px)],
            length,
        )
        .unwrap()
    }

    #[test]
    fn real_length_validation() {
        let c = LengthUnit::Centimeter;
        assert_eq!(RealLength::new(0.0, c), Err(DomainError::InvalidLength));
        assert_eq!(RealLength::new(-3.0, c), Err(DomainError::InvalidLength));
        assert_eq!(
            RealLength::new(f64::NAN, c),
            Err(DomainError::InvalidLength)
        );
        assert_eq!(
            RealLength::new(f64::INFINITY, c),
            Err(DomainError::InvalidLength)
        );
        assert_eq!(
            RealLength::with_tolerance(10.0, -1.0, c),
            Err(DomainError::InvalidTolerance)
        );
        assert_eq!(
            RealLength::with_tolerance(10.0, 10.0, c),
            Err(DomainError::InvalidTolerance)
        );
        assert_eq!(cm(170.0).to_string(), "170,0 cm");
        let door = RealLength::with_tolerance(203.0, 5.0, c).unwrap();
        assert_eq!(door.to_string(), "203 cm ± 5");
    }

    #[test]
    fn reference_rejects_zero_length_paths() {
        let p = Point::new(4.0, 4.0);
        let r = Reference::length(
            ReferenceId::from_raw(1),
            ReferenceSource::CharacterHeight,
            vec![p, p, p],
            cm(170.0),
        );
        assert_eq!(r, Err(DomainError::ZeroLength));
        let r = Reference::length(
            ReferenceId::from_raw(1),
            ReferenceSource::CharacterHeight,
            vec![p],
            cm(170.0),
        );
        assert_eq!(
            r,
            Err(DomainError::NotEnoughPoints {
                required: 2,
                got: 1
            })
        );
        let r = Reference::length(
            ReferenceId::from_raw(1),
            ReferenceSource::Object { name: " ".into() },
            vec![p, Point::new(0.0, 0.0)],
            cm(170.0),
        );
        assert_eq!(r, Err(DomainError::EmptyName));
    }

    #[test]
    fn moving_a_point_onto_the_other_is_rejected_and_reverted() {
        let mut r = vertical(1, 100.0, cm(170.0));
        assert_eq!(
            r.set_point(1, Point::new(0.0, 0.0)),
            Err(DomainError::ZeroLength)
        );
        assert_eq!(r.points()[1], Point::new(0.0, 100.0));
    }

    #[test]
    fn single_reference_scale() {
        let refs = [vertical(1, 340.0, cm(170.0))];
        let cal = Calibration::from_references(&refs, 0.0).unwrap();
        let Calibration::Uniform(s) = cal;
        assert!((s.meters_per_pixel() - 0.005).abs() < 1e-12);
        assert_eq!(s.discrepancy(), 0.0);
        assert!(s.relative_uncertainty() < 1e-6);
        assert_eq!(cal.reference_count(), 1);
    }

    #[test]
    fn polyline_reference_uses_path_length() {
        // Pose agachada: 3 tramos de 100 px = 300 px para 150 cm.
        let r = Reference::length(
            ReferenceId::from_raw(1),
            ReferenceSource::CharacterHeight,
            vec![
                Point::new(0.0, 0.0),
                Point::new(0.0, 100.0),
                Point::new(100.0, 100.0),
                Point::new(100.0, 200.0),
            ],
            cm(150.0),
        )
        .unwrap();
        let Calibration::Uniform(s) = Calibration::from_references(&[r], 0.0).unwrap();
        assert!((s.meters_per_pixel() - 0.005).abs() < 1e-12);
    }

    #[test]
    fn combining_references_reports_discrepancy() {
        // s1 = 0,005 m/px (200 px, σ_px = √2) → rel1 = √2/200, σ1² = 1,25e-9
        // s2 = 0,0054 m/px (100 px, σ_px = √2) → rel2 = √2/100, σ2² = 5,832e-9
        // w = 1/σ²: w1 = 8e8, w2 = 1,714678e8 → media = 0,00507060
        // σ_est = 1/√Σw = 3,20835e-5 → rel_est = 0,0063274
        // χ² = (s1 − s2)²/(σ1² + σ2²) = 1,6e-7/7,082e-9 = 22,593 (n − 1 = 1)
        // Birge = √22,593 = 4,7532 → rel = 0,030075
        let refs = [vertical(1, 200.0, cm(100.0)), vertical(2, 100.0, cm(54.0))];
        let cal = Calibration::from_references(&refs, 1.0).unwrap();
        let Calibration::Uniform(s) = cal;
        assert!(
            (s.meters_per_pixel() - 0.005_070_60).abs() < 1e-8,
            "{}",
            s.meters_per_pixel()
        );
        // La discrepancia sigue siendo el rango relativo: 0,0004 / media.
        assert!((s.discrepancy() - 0.0004 / s.meters_per_pixel()).abs() < 1e-12);
        assert!((s.discrepancy() - 0.078_886).abs() < 1e-5);
        assert!(cal.should_warn());
        assert!(
            (s.relative_uncertainty() - 0.030_075).abs() < 1e-5,
            "{}",
            s.relative_uncertainty()
        );

        let devs = deviations(&refs, 1.0);
        assert_eq!(devs.len(), 2);
        assert!(devs[0].1 < 0.0 && devs[1].1 > 0.0);
    }

    #[test]
    fn coherent_references_do_not_inflate_the_margin() {
        // Dos referencias idénticas (rel = √2/200 cada una): χ² = 0, Birge = 1
        // y la incertidumbre baja a rel/√2 = 0,005, sin dispersión añadida.
        let refs = [vertical(1, 200.0, cm(100.0)), vertical(2, 200.0, cm(100.0))];
        let cal = Calibration::from_references(&refs, 1.0).unwrap();
        let Calibration::Uniform(s) = cal;
        assert!((s.relative_uncertainty() - 0.005).abs() < 1e-12);
        assert_eq!(s.discrepancy(), 0.0);
        assert!(!cal.should_warn());
    }

    #[test]
    fn exact_reference_dominates_a_loose_one() {
        let card = vertical(1, 100.0, cm(8.56));
        let door = Reference::length(
            ReferenceId::from_raw(2),
            ReferenceSource::Object {
                name: "puerta".into(),
            },
            vec![Point::new(0.0, 0.0), Point::new(0.0, 2000.0)],
            RealLength::with_tolerance(220.0, 15.0, LengthUnit::Centimeter).unwrap(),
        )
        .unwrap();
        let Calibration::Uniform(s) = Calibration::from_references(&[card, door], 0.1).unwrap();
        let card_scale = 0.0856 / 100.0;
        let door_scale = 2.2 / 2000.0;
        let d_card = (s.meters_per_pixel() - card_scale).abs();
        let d_door = (s.meters_per_pixel() - door_scale).abs();
        assert!(d_card < d_door);
    }

    #[test]
    fn uncertainty_grows_with_tolerance_and_marking_error() {
        let exact = [vertical(1, 340.0, cm(170.0))];
        let loose = [vertical(
            1,
            340.0,
            RealLength::with_tolerance(170.0, 8.5, LengthUnit::Centimeter).unwrap(),
        )];
        let u = |refs: &[Reference], e| {
            let Calibration::Uniform(s) = Calibration::from_references(refs, e).unwrap();
            s.relative_uncertainty()
        };
        assert!(u(&exact, 2.0) > u(&exact, 1.0));
        // ±5 % de tolerancia domina sobre el marcado.
        assert!((u(&loose, 0.0) - 0.05).abs() < 1e-9);
        assert!(u(&loose, 2.0) > 0.05);
    }

    #[test]
    fn no_references_no_calibration() {
        assert!(Calibration::from_references(&[], 1.0).is_none());
        assert!(deviations(&[], 1.0).is_empty());
    }
}
