//! Referencias estimadas (catálogo) y cánones de proporciones.
//!
//! Son solo datos y cálculo: sin E/S. Para ampliar el catálogo basta con
//! añadir entradas a [`PRESETS`]; ninguna lógica depende de entradas
//! concretas.

use super::{DomainError, Estimate, LengthUnit, RealLength, ReferenceSource};

/// Familia de una referencia predefinida.
#[derive(Debug, Clone, Copy, PartialEq, Eq, Hash)]
pub enum PresetFamily {
    /// Objetos fabricados con medidas normalizadas o habituales.
    Object,
    /// Medidas corporales de adulto (siempre aproximadas).
    Anthropometric,
}

/// Valor de una referencia predefinida.
#[derive(Debug, Clone, Copy, PartialEq)]
pub enum PresetValue {
    /// Longitud absoluta con su tolerancia (± en la misma unidad).
    Absolute {
        value: f64,
        tolerance: f64,
        unit: LengthUnit,
    },
    /// Fracción de la estatura (0,15 = 15 %), con su tolerancia absoluta en
    /// la misma escala de fracción.
    FractionOfStature { fraction: f64, tolerance: f64 },
}

/// Entrada del catálogo de referencias.
#[derive(Debug, Clone, Copy, PartialEq)]
pub struct Preset {
    /// Clave estable (se guarda en el archivo). No cambiarla nunca.
    pub key: &'static str,
    /// Nombre para mostrar.
    pub name: &'static str,
    pub family: PresetFamily,
    pub value: PresetValue,
    /// `true` si el valor varía (por país, persona…): la UI debe indicarlo.
    pub approximate: bool,
}

impl Preset {
    /// Longitud real de la referencia. Las fracciones de estatura necesitan
    /// `stature` (si no se conoce, puede usarse [`average_adult_stature`]);
    /// su tolerancia combina la de la fracción y la de la estatura.
    pub fn real_length(&self, stature: Option<RealLength>) -> Result<RealLength, DomainError> {
        match self.value {
            PresetValue::Absolute {
                value,
                tolerance,
                unit,
            } => RealLength::with_tolerance(value, tolerance, unit),
            PresetValue::FractionOfStature {
                fraction,
                tolerance,
            } => {
                let s = stature.ok_or(DomainError::StatureRequired)?;
                let value = s.value() * fraction;
                let tol = (s.tolerance() * fraction).hypot(s.value() * tolerance);
                RealLength::with_tolerance(value, tol, s.unit())
            }
        }
    }

    /// Estatura estimada a partir de la longitud medida de esta parte del
    /// cuerpo (solo para fracciones de estatura). La unidad del resultado es
    /// la de `part` (píxeles, cm, cabezas…).
    pub fn stature_from_part(&self, part: Estimate) -> Option<Estimate> {
        match self.value {
            PresetValue::FractionOfStature {
                fraction,
                tolerance,
            } => {
                let value = part.value / fraction;
                let rel = part.relative_margin().hypot(tolerance / fraction);
                Some(Estimate::new(value, value.abs() * rel))
            }
            PresetValue::Absolute { .. } => None,
        }
    }

    /// Origen que se guarda en la referencia creada desde esta entrada.
    pub fn source(&self) -> ReferenceSource {
        ReferenceSource::Preset {
            key: self.key.to_owned(),
            name: self.name.to_owned(),
        }
    }
}

const fn abs(
    key: &'static str,
    name: &'static str,
    value: f64,
    tolerance: f64,
    unit: LengthUnit,
    approximate: bool,
) -> Preset {
    Preset {
        key,
        name,
        family: PresetFamily::Object,
        value: PresetValue::Absolute {
            value,
            tolerance,
            unit,
        },
        approximate,
    }
}

const fn body_abs(key: &'static str, name: &'static str, value: f64, tolerance: f64) -> Preset {
    Preset {
        key,
        name,
        family: PresetFamily::Anthropometric,
        value: PresetValue::Absolute {
            value,
            tolerance,
            unit: LengthUnit::Millimeter,
        },
        approximate: true,
    }
}

const fn body_frac(key: &'static str, name: &'static str, fraction: f64, tolerance: f64) -> Preset {
    Preset {
        key,
        name,
        family: PresetFamily::Anthropometric,
        value: PresetValue::FractionOfStature {
            fraction,
            tolerance,
        },
        approximate: true,
    }
}

use LengthUnit::{Centimeter as CM, Meter as M, Millimeter as MM};

/// Catálogo de referencias. Las normalizadas llevan una tolerancia pequeña;
/// las que varían por país o fabricante, una amplia y `approximate = true`.
pub const PRESETS: &[Preset] = &[
    // Objetos con medidas normalizadas.
    abs(
        "card-id1-width",
        "Tarjeta bancaria (ancho)",
        85.60,
        0.1,
        MM,
        false,
    ),
    abs(
        "card-id1-height",
        "Tarjeta bancaria (alto)",
        53.98,
        0.1,
        MM,
        false,
    ),
    abs(
        "paper-a4-long",
        "Hoja A4 (lado largo)",
        297.0,
        1.0,
        MM,
        false,
    ),
    abs(
        "paper-a4-short",
        "Hoja A4 (lado corto)",
        210.0,
        1.0,
        MM,
        false,
    ),
    abs(
        "paper-letter-long",
        "Hoja carta (lado largo)",
        279.4,
        1.0,
        MM,
        false,
    ),
    abs(
        "paper-letter-short",
        "Hoja carta (lado corto)",
        215.9,
        1.0,
        MM,
        false,
    ),
    abs("coin-eur-1", "Moneda de 1 €", 23.25, 0.05, MM, false),
    abs("coin-eur-2", "Moneda de 2 €", 25.75, 0.05, MM, false),
    abs(
        "coin-usd-quarter",
        "Moneda de 25 ¢ (EE. UU.)",
        24.26,
        0.05,
        MM,
        false,
    ),
    abs(
        "banknote-usd-width",
        "Billete de dólar (ancho)",
        156.0,
        0.5,
        MM,
        false,
    ),
    abs(
        "key-pitch",
        "Tecla de teclado (paso)",
        19.05,
        0.2,
        MM,
        false,
    ),
    abs("battery-aa-length", "Pila AA (largo)", 50.5, 0.5, MM, false),
    abs(
        "can-355-height",
        "Lata de 355 ml (alto)",
        122.0,
        1.0,
        MM,
        false,
    ),
    abs(
        "tennis-ball",
        "Pelota de tenis (diámetro)",
        6.70,
        0.16,
        CM,
        false,
    ),
    abs(
        "football-goal-width",
        "Portería de fútbol (ancho)",
        7.32,
        0.02,
        M,
        false,
    ),
    abs(
        "football-goal-height",
        "Portería de fútbol (alto)",
        2.44,
        0.02,
        M,
        false,
    ),
    abs(
        "basketball-rim",
        "Aro de baloncesto (altura)",
        305.0,
        1.0,
        CM,
        false,
    ),
    abs(
        "container-20ft-length",
        "Contenedor de 20 pies (largo)",
        6.058,
        0.01,
        M,
        false,
    ),
    abs(
        "container-height",
        "Contenedor estándar (alto)",
        2.591,
        0.01,
        M,
        false,
    ),
    // Objetos cuya medida varía por país o fabricante.
    abs(
        "door-interior",
        "Puerta interior (alto)",
        203.0,
        5.0,
        CM,
        true,
    ),
    abs("stair-riser", "Escalón (alto)", 17.5, 1.5, CM, true),
    abs("table-height", "Mesa (alto)", 75.0, 3.0, CM, true),
    abs("chair-seat", "Asiento de silla (alto)", 45.0, 3.0, CM, true),
    abs(
        "kitchen-counter",
        "Encimera de cocina (alto)",
        90.0,
        4.0,
        CM,
        true,
    ),
    abs(
        "ceiling-height",
        "Techo de vivienda (alto)",
        250.0,
        20.0,
        CM,
        true,
    ),
    // Antropometría de adulto (aproximada).
    body_abs("iris-diameter", "Diámetro del iris", 11.7, 0.5),
    body_abs("interpupillary", "Distancia interpupilar", 63.0, 4.0),
    body_frac(
        "head-height",
        "Alto de cabeza (≈ estatura / 7,5)",
        1.0 / 7.5,
        0.009,
    ),
    body_frac("arm-span", "Envergadura (≈ estatura)", 1.0, 0.03),
    body_frac("foot-length", "Pie (≈ 15 % de la estatura)", 0.15, 0.01),
    body_frac(
        "hand-length",
        "Mano (≈ 10,8 % de la estatura)",
        0.108,
        0.007,
    ),
];

/// Busca una entrada por su clave.
pub fn find_preset(key: &str) -> Option<&'static Preset> {
    PRESETS.iter().find(|p| p.key == key)
}

/// Entradas de una familia, en el orden del catálogo.
pub fn presets_in(family: PresetFamily) -> impl Iterator<Item = &'static Preset> {
    PRESETS.iter().filter(move |p| p.family == family)
}

/// Estatura media aproximada de un adulto, para usar presets antropométricos
/// cuando no se conoce la del personaje: 170 cm ± 10.
pub fn average_adult_stature() -> RealLength {
    RealLength::from_trusted(170.0, 10.0, LengthUnit::Centimeter)
}

/// Canon de proporciones: estatura expresada en alturas de cabeza.
#[derive(Debug, Clone, Copy, PartialEq)]
pub enum Canon {
    /// Adulto realista: 7,5 cabezas.
    Realistic,
    /// Heroico/cómic: 8–8,5 cabezas.
    Heroic,
    /// Anime: ~6–7 cabezas.
    Anime,
    /// Chibi/super deformed: 2–3 cabezas.
    Chibi,
    /// Niño según edad (0–18 años), interpolando una tabla aproximada.
    Child { age_years: f64 },
    /// Valor libre con tolerancia (± cabezas).
    Custom { heads: f64, tolerance: f64 },
}

/// (edad, cabezas) aproximadas para el canon infantil.
const CHILD_HEADS: [(f64, f64); 7] = [
    (0.0, 4.0),
    (1.0, 4.25),
    (3.0, 5.0),
    (5.0, 5.5),
    (10.0, 6.25),
    (15.0, 7.0),
    (18.0, 7.5),
];

impl Canon {
    /// Cánones fijos, para menús.
    pub const PRESETS: [Canon; 4] = [Canon::Realistic, Canon::Heroic, Canon::Anime, Canon::Chibi];

    pub fn name(&self) -> &'static str {
        match self {
            Canon::Realistic => "Realista",
            Canon::Heroic => "Heroico",
            Canon::Anime => "Anime",
            Canon::Chibi => "Chibi",
            Canon::Child { .. } => "Infantil",
            Canon::Custom { .. } => "Personalizado",
        }
    }

    /// Canon fijo ([`Canon::PRESETS`]) cuyo número de cabezas es el más
    /// cercano a `heads`. En caso de empate gana el primero de la lista; con
    /// un valor no finito, el primero (realista).
    pub fn nearest(heads: f64) -> Canon {
        let distance = |c: &Canon| match c.heads() {
            Ok(h) if heads.is_finite() => (h.value - heads).abs(),
            _ => f64::INFINITY,
        };
        Canon::PRESETS
            .into_iter()
            .min_by(|a, b| distance(a).total_cmp(&distance(b)))
            .unwrap_or(Canon::Realistic)
    }

    /// Estatura en cabezas, con su tolerancia.
    pub fn heads(&self) -> Result<Estimate, DomainError> {
        Ok(match *self {
            Canon::Realistic => Estimate::new(7.5, 0.25),
            Canon::Heroic => Estimate::new(8.25, 0.25),
            Canon::Anime => Estimate::new(6.5, 0.5),
            Canon::Chibi => Estimate::new(2.5, 0.5),
            Canon::Child { age_years } => {
                if !age_years.is_finite() || age_years < 0.0 {
                    return Err(DomainError::InvalidCanon);
                }
                Estimate::new(child_heads(age_years.min(18.0)), 0.5)
            }
            Canon::Custom { heads, tolerance } => {
                let valid = heads.is_finite()
                    && (0.5..=20.0).contains(&heads)
                    && tolerance.is_finite()
                    && tolerance >= 0.0
                    && tolerance < heads;
                if !valid {
                    return Err(DomainError::InvalidCanon);
                }
                Estimate::new(heads, tolerance)
            }
        })
    }
}

fn child_heads(age: f64) -> f64 {
    for w in CHILD_HEADS.windows(2) {
        let ((a0, h0), (a1, h1)) = (w[0], w[1]);
        if age <= a1 {
            return h0 + (h1 - h0) * (age - a0) / (a1 - a0);
        }
    }
    CHILD_HEADS[CHILD_HEADS.len() - 1].1
}

/// Estatura a partir del alto de cabeza y un canon. La unidad del resultado
/// es la de `head`.
pub fn stature_from_head(head: Estimate, canon: Canon) -> Result<Estimate, DomainError> {
    let heads = canon.heads()?;
    let value = head.value * heads.value;
    let margin = (head.margin * heads.value).hypot(head.value * heads.margin);
    Ok(Estimate::new(value, margin))
}

/// Cuántas cabezas mide una estatura (ambas en la misma unidad).
pub fn heads_tall(stature: Estimate, head: Estimate) -> Result<Estimate, DomainError> {
    if head.value.is_nan() || head.value <= 0.0 {
        return Err(DomainError::DivisionByZero);
    }
    let value = stature.value / head.value;
    let rel = stature.relative_margin().hypot(head.relative_margin());
    Ok(Estimate::new(value, value.abs() * rel))
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn preset_keys_are_unique_and_values_valid() {
        let stature = average_adult_stature();
        for (i, p) in PRESETS.iter().enumerate() {
            assert!(
                PRESETS[i + 1..].iter().all(|q| q.key != p.key),
                "clave repetida: {}",
                p.key
            );
            p.real_length(Some(stature))
                .unwrap_or_else(|e| panic!("{}: {e}", p.key));
        }
    }

    #[test]
    fn absolute_and_fraction_presets() {
        let card = find_preset("card-id1-width").unwrap();
        let len = card.real_length(None).unwrap();
        assert_eq!(len.value(), 85.6);
        assert_eq!(len.unit(), LengthUnit::Millimeter);

        let foot = find_preset("foot-length").unwrap();
        assert_eq!(foot.real_length(None), Err(DomainError::StatureRequired));
        let s = RealLength::new(180.0, LengthUnit::Centimeter).unwrap();
        let len = foot.real_length(Some(s)).unwrap();
        assert!((len.value() - 27.0).abs() < 1e-9);
        assert!((len.tolerance() - 1.8).abs() < 1e-9);

        let stature = foot.stature_from_part(Estimate::exact(27.0)).unwrap();
        assert!((stature.value - 180.0).abs() < 1e-9);
        assert!(stature.margin > 0.0);
        assert!(card.stature_from_part(Estimate::exact(1.0)).is_none());
        assert!(presets_in(PresetFamily::Anthropometric).all(|p| p.approximate));
    }

    #[test]
    fn canon_estimates_stature_and_back() {
        let head = Estimate::new(23.0, 0.5);
        let s = stature_from_head(head, Canon::Realistic).unwrap();
        assert!((s.value - 172.5).abs() < 1e-9);
        // 0,5·7,5 = 3,75 y 23·0,25 = 5,75 → √(3,75² + 5,75²) ≈ 6,86
        assert!((s.margin - 3.75f64.hypot(5.75)).abs() < 1e-9);

        let h = heads_tall(Estimate::exact(172.5), Estimate::exact(23.0)).unwrap();
        assert!((h.value - 7.5).abs() < 1e-12);
        assert_eq!(h.margin, 0.0);
        assert_eq!(
            heads_tall(Estimate::exact(1.0), Estimate::exact(0.0)),
            Err(DomainError::DivisionByZero)
        );
    }

    #[test]
    fn nearest_canon() {
        assert_eq!(Canon::nearest(7.4), Canon::Realistic);
        assert_eq!(Canon::nearest(8.0), Canon::Heroic);
        assert_eq!(Canon::nearest(12.0), Canon::Heroic);
        assert_eq!(Canon::nearest(6.0), Canon::Anime);
        assert_eq!(Canon::nearest(3.1), Canon::Chibi);
        assert_eq!(Canon::nearest(0.5), Canon::Chibi);
        // Empate entre Chibi (2,5) y Anime (6,5): gana el primero de la lista.
        assert_eq!(Canon::nearest(4.5), Canon::Anime);
        assert_eq!(Canon::nearest(f64::NAN), Canon::Realistic);
        assert_eq!(Canon::nearest(f64::INFINITY), Canon::Realistic);
        for c in Canon::PRESETS {
            assert_eq!(Canon::nearest(c.heads().unwrap().value), c);
        }
    }

    #[test]
    fn child_and_custom_canons() {
        assert_eq!(Canon::Child { age_years: 1.0 }.heads().unwrap().value, 4.25);
        assert_eq!(Canon::Child { age_years: 4.0 }.heads().unwrap().value, 5.25);
        assert_eq!(Canon::Child { age_years: 40.0 }.heads().unwrap().value, 7.5);
        assert_eq!(
            Canon::Child {
                age_years: f64::NAN
            }
            .heads(),
            Err(DomainError::InvalidCanon)
        );
        assert_eq!(
            Canon::Custom {
                heads: 0.0,
                tolerance: 0.0
            }
            .heads(),
            Err(DomainError::InvalidCanon)
        );
        let c = Canon::Custom {
            heads: 3.0,
            tolerance: 0.2,
        };
        assert_eq!(c.heads().unwrap(), Estimate::new(3.0, 0.2));
    }
}
