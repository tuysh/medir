use std::fmt;

use super::tools::SheetEstimates;
use super::units::{decimals_for, write_estimate, write_number};
use super::{normalize_name, DomainError, Estimate, GirthZone, MeasurementId, Quantity, Shape};

/// Medida colocada sobre una imagen: id estable, nombre editable y forma.
#[derive(Debug, Clone, PartialEq)]
pub struct Measurement {
    id: MeasurementId,
    name: String,
    shape: Shape,
}

impl Measurement {
    pub fn new(id: MeasurementId, name: String, shape: Shape) -> Result<Self, DomainError> {
        Ok(Self {
            id,
            name: normalize_name(name)?,
            shape,
        })
    }

    pub fn id(&self) -> MeasurementId {
        self.id
    }

    pub fn name(&self) -> &str {
        &self.name
    }

    pub fn shape(&self) -> &Shape {
        &self.shape
    }

    /// `name` debe venir ya normalizado.
    pub(crate) fn replace_name(&mut self, name: String) -> String {
        std::mem::replace(&mut self.name, name)
    }

    pub(crate) fn replace_shape(&mut self, shape: Shape) -> Shape {
        std::mem::replace(&mut self.shape, shape)
    }

    pub(crate) fn shape_mut(&mut self) -> &mut Shape {
        &mut self.shape
    }
}

/// Resultado de evaluar una medida, ya en la unidad de visualización y con
/// su margen. Toma prestados los símbolos del documento: se calcula, se
/// muestra y se descarta.
///
/// La variante de la ficha es mucho mayor que las demás (diecisiete valores).
/// Se acepta: una lectura vive en la pila mientras se muestra y se
/// descarta; meterla en una `Box` costaría una asignación por evaluación
/// (cada fotograma de un arrastre) y quitaría `Copy`.
#[allow(clippy::large_enum_variant)]
#[derive(Debug, Clone, Copy, PartialEq)]
pub enum Reading<'a> {
    Length(Quantity<'a>),
    /// Grados.
    Angle(Estimate),
    Rectangle {
        width: Quantity<'a>,
        height: Quantity<'a>,
        area: Quantity<'a>,
    },
    Ellipse {
        x: Quantity<'a>,
        y: Quantity<'a>,
        perimeter: Quantity<'a>,
        area: Quantity<'a>,
    },
    Division {
        total: Quantity<'a>,
        step: Quantity<'a>,
        parts: u16,
    },
    /// Regla de cabezas: cuántas cabezas mide el personaje (adimensional),
    /// su estatura y el alto de su cabeza en la unidad de visualización.
    HeadRuler {
        heads: Estimate,
        stature: Quantity<'a>,
        head: Quantity<'a>,
    },
    /// Ficha del personaje: todas sus medidas y proporciones.
    Sheet(SheetReading<'a>),
    /// Contorno estimado: perímetro, ancho y profundidad usados.
    Girth(GirthReading<'a>),
    /// Cociente adimensional.
    Ratio(Estimate),
}

/// Lectura de un contorno estimado ([`super::Girth`]), en la unidad de
/// visualización de su imagen. Es siempre una **estimación**: el perímetro
/// lleva el margen del modelo de elipse además del de las medidas.
#[derive(Debug, Clone, Copy, PartialEq)]
pub struct GirthReading<'a> {
    pub zone: GirthZone,
    /// Perímetro estimado.
    pub perimeter: Quantity<'a>,
    /// Ancho de frente (distancia entre los dos puntos).
    pub width: Quantity<'a>,
    /// Profundidad usada: supuesta por la zona o la de la medida enlazada
    /// (pasada a la escala de esta imagen si viene de otra).
    pub depth: Quantity<'a>,
    /// `true` si la profundidad es la supuesta por la zona, no medida.
    pub depth_assumed: bool,
}

/// `Cintura ≈ 68 cm ± 6 (profundidad supuesta)` o, con la profundidad
/// enlazada, `Cintura ≈ 68 cm ± 4`.
impl fmt::Display for GirthReading<'_> {
    fn fmt(&self, f: &mut fmt::Formatter<'_>) -> fmt::Result {
        write!(f, "{} ≈ {}", self.zone.name(), self.perimeter)?;
        if self.depth_assumed {
            f.write_str(" (profundidad supuesta)")?;
        }
        Ok(())
    }
}

/// Resumen B-C-C (busto-cintura-cadera) de una imagen
/// ([`super::Document::bwh`]): el perímetro del primer contorno de cada
/// zona, en la unidad de visualización. `None` = no hay contorno de esa
/// zona o no se puede evaluar.
///
/// `Display` da solo los números con la unidad, `84-58-86 cm` (cada valor
/// redondeado según su margen; `?` en los que faltan), para que la UI
/// ponga delante la etiqueta que quiera («B-C-C: »). Con todo `None`
/// ([`Bwh::is_empty`]) no hay nada que mostrar.
#[derive(Debug, Clone, Copy, PartialEq, Default)]
pub struct Bwh<'a> {
    pub bust: Option<Quantity<'a>>,
    pub waist: Option<Quantity<'a>>,
    pub hip: Option<Quantity<'a>>,
}

impl Bwh<'_> {
    /// Ningún contorno de busto, cintura ni cadera evaluable.
    pub fn is_empty(&self) -> bool {
        self.bust.is_none() && self.waist.is_none() && self.hip.is_none()
    }

    /// Los tres valores están.
    pub fn is_complete(&self) -> bool {
        self.bust.is_some() && self.waist.is_some() && self.hip.is_some()
    }
}

impl fmt::Display for Bwh<'_> {
    fn fmt(&self, f: &mut fmt::Formatter<'_>) -> fmt::Result {
        let values = [self.bust, self.waist, self.hip];
        for (i, q) in values.iter().enumerate() {
            if i > 0 {
                f.write_str("-")?;
            }
            match q {
                Some(q) => write_number(f, q.value, decimals_for(q.value, q.margin))?,
                None => f.write_str("?")?,
            }
        }
        // Las tres son de la misma imagen: misma unidad.
        if let Some(q) = values.iter().flatten().next() {
            write!(f, " {}", q.symbol)?;
        }
        Ok(())
    }
}

/// Lectura de la ficha del personaje. Las longitudes van en la unidad de
/// visualización con su margen; las proporciones son adimensionales (la
/// escala se cancela). `None` = falta el punto que el valor necesita o está
/// mal colocado (ver [`super::Sheet`]); la estatura siempre está.
///
/// Para presentarla como tabla sin repetir textos, [`SheetReading::rows`]
/// da todas las filas en orden de presentación con su etiqueta.
#[derive(Debug, Clone, Copy, PartialEq)]
pub struct SheetReading<'a> {
    /// Estatura del cuerpo: de la coronilla a la planta del pie (al suelo
    /// si no se marcó la planta), sin extras.
    pub stature: Quantity<'a>,
    /// Del punto más alto (pelo, cuernos, sombrero) al suelo: estatura más
    /// los extras válidos. `None` si no hay ningún extra.
    pub total_height: Option<Quantity<'a>>,
    /// Lo que el punto más alto sobresale por encima de la coronilla.
    pub top_extra: Option<Quantity<'a>>,
    /// Lo que añade el calzado: de la planta del pie al suelo.
    pub bottom_extra: Option<Quantity<'a>>,
    /// Alto de la cabeza (coronilla→mentón, sobre el eje).
    pub head: Option<Quantity<'a>>,
    /// Estatura en cabezas.
    pub heads: Option<Estimate>,
    pub shoulder_width: Option<Quantity<'a>>,
    /// Del nivel de los hombros a la base (planta o suelo).
    pub shoulder_height: Option<Quantity<'a>>,
    /// De la cintura a la base (planta o suelo).
    pub waist_height: Option<Quantity<'a>>,
    /// Del nivel de los hombros a la entrepierna.
    pub torso: Option<Quantity<'a>>,
    /// Hombro→codo→muñeca.
    pub arm: Option<Quantity<'a>>,
    /// De la entrepierna a la base (planta o suelo).
    pub leg: Option<Quantity<'a>>,
    /// De la entrepierna a la rodilla.
    pub thigh: Option<Quantity<'a>>,
    /// De la rodilla a la base (planta o suelo).
    pub shin: Option<Quantity<'a>>,
    /// Pierna / estatura.
    pub leg_ratio: Option<Estimate>,
    /// Brazo / estatura.
    pub arm_ratio: Option<Estimate>,
    /// Ancho de hombros / alto de cabeza.
    pub shoulders_in_heads: Option<Estimate>,
}

const SHEET_ROWS: usize = 17;

/// Valor de una fila de la ficha: longitud (`172 cm ± 3`) o número
/// adimensional (`0,48 ± 0,01`). Se formatea con `Display`.
#[derive(Debug, Clone, Copy, PartialEq)]
pub enum SheetValue<'a> {
    Length(Quantity<'a>),
    Number(Estimate),
}

impl fmt::Display for SheetValue<'_> {
    fn fmt(&self, f: &mut fmt::Formatter<'_>) -> fmt::Result {
        match self {
            SheetValue::Length(q) => q.fmt(f),
            SheetValue::Number(e) => e.fmt(f),
        }
    }
}

impl<'a> SheetReading<'a> {
    /// Número de filas de [`SheetReading::rows`]; siempre el mismo.
    pub const ROWS: usize = SHEET_ROWS;

    /// Filas en orden de presentación: `(etiqueta, valor)`. Siempre las
    /// mismas, en el mismo orden, también las que no tienen valor (`None`):
    /// la tabla no cambia de forma mientras se arrastra un punto y la UI
    /// decide si muestra «—» u oculta la fila.
    pub fn rows(&self) -> [(&'static str, Option<SheetValue<'a>>); SHEET_ROWS] {
        let len = |q: Option<Quantity<'a>>| q.map(SheetValue::Length);
        let num = |e: Option<Estimate>| e.map(SheetValue::Number);
        [
            ("Estatura", Some(SheetValue::Length(self.stature))),
            ("Altura total", len(self.total_height)),
            ("Extra de arriba", len(self.top_extra)),
            ("Extra de abajo", len(self.bottom_extra)),
            ("Cabeza", len(self.head)),
            ("Cabezas", num(self.heads)),
            ("Altura de hombros", len(self.shoulder_height)),
            ("Altura de cintura", len(self.waist_height)),
            ("Ancho de hombros", len(self.shoulder_width)),
            ("Hombros en cabezas", num(self.shoulders_in_heads)),
            ("Torso", len(self.torso)),
            ("Brazo", len(self.arm)),
            ("Pierna", len(self.leg)),
            ("Muslo", len(self.thigh)),
            ("Pantorrilla", len(self.shin)),
            ("Pierna / estatura", num(self.leg_ratio)),
            ("Brazo / estatura", num(self.arm_ratio)),
        ]
    }

    /// Convierte los valores en px con `length` (px → unidad de
    /// visualización); las proporciones pasan tal cual.
    pub(crate) fn from_estimates(
        raw: &SheetEstimates,
        length: impl Fn(Estimate) -> Quantity<'a>,
    ) -> Self {
        Self {
            stature: length(raw.stature),
            total_height: raw.total_height.map(&length),
            top_extra: raw.top_extra.map(&length),
            bottom_extra: raw.bottom_extra.map(&length),
            head: raw.head.map(&length),
            heads: raw.heads,
            shoulder_width: raw.shoulder_width.map(&length),
            shoulder_height: raw.shoulder_height.map(&length),
            waist_height: raw.waist_height.map(&length),
            torso: raw.torso.map(&length),
            arm: raw.arm.map(&length),
            leg: raw.leg.map(&length),
            thigh: raw.thigh.map(&length),
            shin: raw.shin.map(&length),
            leg_ratio: raw.leg_ratio,
            arm_ratio: raw.arm_ratio,
            shoulders_in_heads: raw.shoulders_in_heads,
        }
    }
}

/// Formatos: `172 cm ± 4`, `90,0° ± 1,1`, `30 cm × 40 cm · 1200 cm²`,
/// `7,2 cabezas ± 0,2 · 165 cm ± 3`, `0,482 ± 0,006`, el contorno como
/// [`GirthReading`] (`Cintura ≈ 68 cm ± 6 (profundidad supuesta)`); la ficha,
/// `158 cm ± 3 · total 172 cm ± 3 · 6,8 cabezas ± 0,2` (la altura total
/// solo si la hay; las cabezas, solo si las hay).
impl fmt::Display for Reading<'_> {
    fn fmt(&self, f: &mut fmt::Formatter<'_>) -> fmt::Result {
        match self {
            Reading::Length(q) => q.fmt(f),
            Reading::Angle(e) => write_estimate(f, e.value, e.margin, "°"),
            Reading::Rectangle {
                width,
                height,
                area,
            } => write!(f, "{width} × {height} · {area}"),
            Reading::Ellipse {
                x,
                y,
                perimeter,
                area,
            } => {
                write!(f, "{x} × {y} · perímetro {perimeter} · área {area}")
            }
            Reading::Division { total, step, parts } => {
                write!(f, "{total} · {parts} partes de {step}")
            }
            Reading::HeadRuler { heads, stature, .. } => {
                write_estimate(f, heads.value, heads.margin, " cabezas")?;
                write!(f, " · {stature}")
            }
            Reading::Sheet(s) => {
                s.stature.fmt(f)?;
                if let Some(total) = s.total_height {
                    write!(f, " · total {total}")?;
                }
                if let Some(heads) = s.heads {
                    f.write_str(" · ")?;
                    write_estimate(f, heads.value, heads.margin, " cabezas")?;
                }
                Ok(())
            }
            Reading::Girth(g) => g.fmt(f),
            Reading::Ratio(e) => e.fmt(f),
        }
    }
}

#[cfg(test)]
mod tests {
    use super::*;
    use crate::domain::{Dimension, LengthUnit, Unit};

    #[test]
    fn head_ruler_display() {
        let cm = |value, margin| Quantity {
            value,
            margin,
            unit: Unit::Length(LengthUnit::Centimeter),
            symbol: "cm",
            dimension: Dimension::Length,
        };
        let r = Reading::HeadRuler {
            heads: Estimate::new(7.23, 0.2),
            stature: cm(165.2, 3.0),
            head: cm(22.8, 0.5),
        };
        assert_eq!(r.to_string(), "7,2 cabezas ± 0,2 · 165 cm ± 3");
        let exact = Reading::HeadRuler {
            heads: Estimate::exact(8.0),
            stature: cm(200.0, 0.0),
            head: cm(25.0, 0.0),
        };
        assert_eq!(exact.to_string(), "8,00 cabezas · 200,0 cm");
    }

    fn cm(value: f64, margin: f64) -> Quantity<'static> {
        Quantity {
            value,
            margin,
            unit: Unit::Length(LengthUnit::Centimeter),
            symbol: "cm",
            dimension: Dimension::Length,
        }
    }

    #[test]
    fn girth_display() {
        let mut g = GirthReading {
            zone: GirthZone::Waist,
            perimeter: cm(68.3, 6.1),
            width: cm(25.0, 0.5),
            depth: cm(19.0, 3.0),
            depth_assumed: true,
        };
        assert_eq!(
            Reading::Girth(g).to_string(),
            "Cintura ≈ 68 cm ± 6 (profundidad supuesta)"
        );
        g.depth_assumed = false;
        g.perimeter = cm(68.2, 4.0);
        assert_eq!(g.to_string(), "Cintura ≈ 68 cm ± 4");
        g.zone = GirthZone::Limb;
        g.perimeter = cm(31.27, 1.6);
        assert_eq!(g.to_string(), "Extremidad o cuello ≈ 31,3 cm ± 1,6");
    }

    #[test]
    fn bwh_display() {
        let full = Bwh {
            bust: Some(cm(84.2, 6.0)),
            waist: Some(cm(58.4, 4.0)),
            hip: Some(cm(86.1, 1.4)),
        };
        assert!(full.is_complete() && !full.is_empty());
        assert_eq!(full.to_string(), "84-58-86,1 cm");
        let partial = Bwh {
            waist: None,
            ..full
        };
        assert!(!partial.is_complete() && !partial.is_empty());
        assert_eq!(partial.to_string(), "84-?-86,1 cm");
        let empty = Bwh::default();
        assert!(empty.is_empty());
        assert_eq!(empty.to_string(), "?-?-?");
    }

    #[test]
    fn sheet_display_and_rows() {
        let cm = |value, margin| Quantity {
            value,
            margin,
            unit: Unit::Length(LengthUnit::Centimeter),
            symbol: "cm",
            dimension: Dimension::Length,
        };
        let mut s = SheetReading {
            stature: cm(172.3, 3.0),
            total_height: None,
            top_extra: None,
            bottom_extra: None,
            head: Some(cm(23.9, 0.5)),
            heads: Some(Estimate::new(7.21, 0.2)),
            shoulder_width: None,
            shoulder_height: None,
            waist_height: None,
            torso: None,
            arm: None,
            leg: Some(cm(81.0, 2.0)),
            thigh: None,
            shin: None,
            leg_ratio: Some(Estimate::new(0.47, 0.01)),
            arm_ratio: None,
            shoulders_in_heads: None,
        };
        assert_eq!(
            Reading::Sheet(s).to_string(),
            "172 cm ± 3 · 7,2 cabezas ± 0,2"
        );
        let rows = s.rows();
        assert_eq!(rows[0].0, "Estatura");
        assert_eq!(rows[0].1.unwrap().to_string(), "172 cm ± 3");
        let heads = rows.iter().find(|(l, _)| *l == "Cabezas").unwrap();
        assert_eq!(heads.1, Some(SheetValue::Number(Estimate::new(7.21, 0.2))));
        let leg = rows.iter().find(|(l, _)| *l == "Pierna").unwrap();
        assert_eq!(leg.1, Some(SheetValue::Length(cm(81.0, 2.0))));
        let ratio = rows
            .iter()
            .find(|(l, _)| *l == "Pierna / estatura")
            .unwrap();
        assert_eq!(ratio.1.unwrap().to_string(), "0,470 ± 0,010");
        assert_eq!(rows.iter().filter(|(_, v)| v.is_some()).count(), 5);
        s.heads = None;
        assert_eq!(Reading::Sheet(s).to_string(), "172 cm ± 3");
    }

    #[test]
    fn sheet_with_extras_display_and_rows() {
        let cm = |value, margin| Quantity {
            value,
            margin,
            unit: Unit::Length(LengthUnit::Centimeter),
            symbol: "cm",
            dimension: Dimension::Length,
        };
        let mut s = SheetReading {
            stature: cm(158.2, 3.0),
            total_height: Some(cm(171.6, 3.0)),
            top_extra: Some(cm(9.0, 1.0)),
            bottom_extra: Some(cm(4.4, 1.0)),
            head: Some(cm(23.3, 0.5)),
            heads: Some(Estimate::new(6.79, 0.2)),
            shoulder_width: None,
            shoulder_height: None,
            waist_height: None,
            torso: None,
            arm: None,
            leg: None,
            thigh: None,
            shin: None,
            leg_ratio: None,
            arm_ratio: None,
            shoulders_in_heads: None,
        };
        assert_eq!(
            Reading::Sheet(s).to_string(),
            "158 cm ± 3 · total 172 cm ± 3 · 6,8 cabezas ± 0,2"
        );
        let rows = s.rows();
        assert_eq!(SheetReading::ROWS, 17);
        let labels: Vec<&str> = rows.iter().map(|(l, _)| *l).collect();
        assert_eq!(
            labels[..5],
            [
                "Estatura",
                "Altura total",
                "Extra de arriba",
                "Extra de abajo",
                "Cabeza"
            ]
        );
        assert_eq!(rows[1].1, Some(SheetValue::Length(cm(171.6, 3.0))));
        assert_eq!(rows[2].1, Some(SheetValue::Length(cm(9.0, 1.0))));
        assert_eq!(rows[3].1, Some(SheetValue::Length(cm(4.4, 1.0))));
        // Etiquetas únicas.
        let mut sorted = labels.clone();
        sorted.sort_unstable();
        sorted.dedup();
        assert_eq!(sorted.len(), SheetReading::ROWS);
        // Sin cabezas: solo estatura y total.
        s.heads = None;
        assert_eq!(
            Reading::Sheet(s).to_string(),
            "158 cm ± 3 · total 172 cm ± 3"
        );
    }
}
