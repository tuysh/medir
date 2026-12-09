//! Unidades, conversión, valores con margen de error y formateo.

use std::fmt::{self, Write as _};

use super::geometry::{self, Point};
use super::{normalize_name, DomainError, UnitId};

/// Unidades de longitud reales.
#[derive(Debug, Clone, Copy, PartialEq, Eq, Hash)]
pub enum LengthUnit {
    Millimeter,
    Centimeter,
    Meter,
    Inch,
    Foot,
}

impl LengthUnit {
    pub const ALL: [LengthUnit; 5] = [
        LengthUnit::Millimeter,
        LengthUnit::Centimeter,
        LengthUnit::Meter,
        LengthUnit::Inch,
        LengthUnit::Foot,
    ];

    /// Metros que mide una unidad.
    pub const fn meters(self) -> f64 {
        match self {
            LengthUnit::Millimeter => 0.001,
            LengthUnit::Centimeter => 0.01,
            LengthUnit::Meter => 1.0,
            LengthUnit::Inch => 0.0254,
            LengthUnit::Foot => 0.3048,
        }
    }

    /// Símbolo corto para mostrar junto al número.
    pub const fn symbol(self) -> &'static str {
        match self {
            LengthUnit::Millimeter => "mm",
            LengthUnit::Centimeter => "cm",
            LengthUnit::Meter => "m",
            LengthUnit::Inch => "in",
            LengthUnit::Foot => "ft",
        }
    }

    /// Nombre en plural para menús.
    pub const fn name(self) -> &'static str {
        match self {
            LengthUnit::Millimeter => "milímetros",
            LengthUnit::Centimeter => "centímetros",
            LengthUnit::Meter => "metros",
            LengthUnit::Inch => "pulgadas",
            LengthUnit::Foot => "pies",
        }
    }

    /// Convierte `value` de esta unidad a `to`.
    pub fn convert(self, value: f64, to: LengthUnit) -> f64 {
        value * (self.meters() / to.meters())
    }
}

/// Unidad en la que se expresa un resultado.
#[derive(Debug, Clone, Copy, PartialEq, Eq, Hash, Default)]
pub enum Unit {
    /// Píxeles de la imagen: siempre disponible.
    #[default]
    Pixel,
    /// Unidad real: requiere que la imagen esté calibrada.
    Length(LengthUnit),
    /// Unidad definida por un segmento de la propia imagen (p. ej. «cabezas»).
    /// Funciona aunque la imagen no esté calibrada.
    Custom(UnitId),
}

/// Unidad personalizada: un segmento marcado sobre la imagen vale 1.
#[derive(Debug, Clone, PartialEq)]
pub struct CustomUnit {
    id: UnitId,
    name: String,
    points: [Point; 2],
}

impl CustomUnit {
    /// Crea la unidad. Falla si el nombre está vacío, algún punto no es
    /// válido o ambos coinciden.
    pub fn new(id: UnitId, name: String, a: Point, b: Point) -> Result<Self, DomainError> {
        geometry::validate_all(&[a, b])?;
        if geometry::below_min_length(a.distance_to(b)) {
            return Err(DomainError::ZeroLength);
        }
        Ok(Self {
            id,
            name: normalize_name(name)?,
            points: [a, b],
        })
    }

    pub fn id(&self) -> UnitId {
        self.id
    }

    /// Nombre de la unidad, usado también como símbolo («cabezas»).
    pub fn name(&self) -> &str {
        &self.name
    }

    pub fn points(&self) -> [Point; 2] {
        self.points
    }

    /// Píxeles que mide una unidad.
    pub fn pixels_per_unit(&self) -> f64 {
        self.points[0].distance_to(self.points[1])
    }
}

/// Magnitud de una cantidad.
#[derive(Debug, Clone, Copy, PartialEq, Eq, Hash)]
pub enum Dimension {
    Length,
    Area,
}

/// Valor con margen de error estimado (± absoluto, mismas unidades).
#[derive(Debug, Clone, Copy, PartialEq, Default)]
pub struct Estimate {
    pub value: f64,
    /// Margen ± estimado; 0 si el valor es exacto.
    pub margin: f64,
}

impl Estimate {
    pub const fn new(value: f64, margin: f64) -> Self {
        Self { value, margin }
    }

    pub const fn exact(value: f64) -> Self {
        Self { value, margin: 0.0 }
    }

    /// Margen relativo (margen / |valor|), o 0 si el valor es 0.
    pub fn relative_margin(&self) -> f64 {
        if self.value == 0.0 {
            0.0
        } else {
            self.margin / self.value.abs()
        }
    }
}

impl fmt::Display for Estimate {
    fn fmt(&self, f: &mut fmt::Formatter<'_>) -> fmt::Result {
        write_estimate(f, self.value, self.margin, "")
    }
}

/// Resultado listo para mostrar: valor y margen ya convertidos a `unit`.
///
/// Si la unidad pedida no estaba disponible (p. ej. centímetros sin
/// calibrar), `unit` es [`Unit::Pixel`]: la UI puede compararla con la pedida
/// para avisar.
#[derive(Debug, Clone, Copy, PartialEq)]
pub struct Quantity<'a> {
    pub value: f64,
    pub margin: f64,
    pub unit: Unit,
    pub symbol: &'a str,
    pub dimension: Dimension,
}

impl Quantity<'_> {
    pub fn estimate(&self) -> Estimate {
        Estimate::new(self.value, self.margin)
    }
}

/// Formato: `172 cm ± 4`, `0,52 m² ± 0,03`, `352 px ± 2`.
impl fmt::Display for Quantity<'_> {
    fn fmt(&self, f: &mut fmt::Formatter<'_>) -> fmt::Result {
        let square = if self.dimension == Dimension::Area {
            "²"
        } else {
            ""
        };
        let decimals = decimals_for(self.value, self.margin);
        write_number(f, self.value, decimals)?;
        f.write_char(' ')?;
        f.write_str(self.symbol)?;
        f.write_str(square)?;
        write_margin(f, self.value, self.margin, decimals)
    }
}

/// Decimales razonables para un valor sin margen conocido.
pub fn decimals_for_value(value: f64) -> usize {
    let a = value.abs();
    if a >= 1000.0 {
        0
    } else if a >= 100.0 {
        1
    } else if a >= 1.0 {
        2
    } else {
        3
    }
}

/// Decimales para un valor con margen: el margen se redondea a una cifra
/// significativa (dos si empieza por 1) y el valor a la misma posición.
pub fn decimals_for(value: f64, margin: f64) -> usize {
    if !significant_margin(value, margin) {
        return decimals_for_value(value);
    }
    let exponent = margin.log10().floor();
    let leading = margin / 10f64.powf(exponent);
    let significant = if leading < 2.0 { 2.0 } else { 1.0 };
    (significant - 1.0 - exponent).clamp(0.0, 6.0) as usize
}

/// Escribe un número con coma decimal (convención española) y sin «-0».
pub(crate) fn write_number(f: &mut impl fmt::Write, value: f64, decimals: usize) -> fmt::Result {
    let s = format!("{value:.decimals$}");
    let negative_zero = s.starts_with('-') && s.bytes().all(|c| matches!(c, b'-' | b'0' | b'.'));
    let s = if negative_zero { &s[1..] } else { &s[..] };
    for c in s.chars() {
        f.write_char(if c == '.' { ',' } else { c })?;
    }
    Ok(())
}

/// Un margen por debajo de una millonésima del valor no se muestra.
fn significant_margin(value: f64, margin: f64) -> bool {
    margin.is_finite() && margin > 1e-9 && margin > value.abs() * 1e-6
}

fn write_margin(f: &mut impl fmt::Write, value: f64, margin: f64, decimals: usize) -> fmt::Result {
    if significant_margin(value, margin) {
        f.write_str(" ± ")?;
        write_number(f, margin, decimals)?;
    }
    Ok(())
}

pub(crate) fn write_estimate(
    f: &mut impl fmt::Write,
    value: f64,
    margin: f64,
    suffix: &str,
) -> fmt::Result {
    let decimals = decimals_for(value, margin);
    write_number(f, value, decimals)?;
    f.write_str(suffix)?;
    write_margin(f, value, margin, decimals)
}

/// Convierte un valor en píxeles (o px²) con desviación `sigma` usando un
/// factor por píxel con incertidumbre relativa `factor_rel`. Para áreas el
/// factor se eleva al cuadrado y su incertidumbre relativa se duplica.
pub(crate) fn scale_estimate(
    value: f64,
    sigma: f64,
    factor: f64,
    factor_rel: f64,
    dimension: Dimension,
) -> Estimate {
    let (f, rel) = match dimension {
        Dimension::Length => (factor, factor_rel),
        Dimension::Area => (factor * factor, 2.0 * factor_rel),
    };
    let scaled = value * f;
    Estimate::new(scaled, (sigma * f).hypot(scaled * rel))
}

/// Cociente `a / b` de dos estimaciones independientes: su margen relativo
/// es la suma cuadrática de los márgenes relativos. `b` debe ser > 0.
pub(crate) fn quotient(a: Estimate, b: Estimate) -> Estimate {
    let value = a.value / b.value;
    let rel = a.relative_margin().hypot(b.relative_margin());
    Estimate::new(value, value.abs() * rel)
}

/// Formatea un número con `decimals` decimales y coma decimal.
pub fn format_number(value: f64, decimals: usize) -> String {
    let mut s = String::new();
    // Escribir en un String no puede fallar.
    let _ = write_number(&mut s, value, decimals);
    s
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn length_conversion() {
        let inches = LengthUnit::Centimeter.convert(2.54, LengthUnit::Inch);
        assert!((inches - 1.0).abs() < 1e-12);
        let cm = LengthUnit::Foot.convert(1.0, LengthUnit::Centimeter);
        assert!((cm - 30.48).abs() < 1e-12);
        let mm = LengthUnit::Meter.convert(1.7, LengthUnit::Millimeter);
        assert!((mm - 1700.0).abs() < 1e-9);
    }

    #[test]
    fn number_formatting_uses_comma_and_no_negative_zero() {
        assert_eq!(format_number(170.0, 1), "170,0");
        assert_eq!(format_number(-0.0004, 2), "0,00");
        assert_eq!(format_number(-1.25, 1), "-1,2");
    }

    #[test]
    fn quantity_display_rounds_to_margin() {
        let q = Quantity {
            value: 172.3,
            margin: 4.2,
            unit: Unit::Length(LengthUnit::Centimeter),
            symbol: "cm",
            dimension: Dimension::Length,
        };
        assert_eq!(q.to_string(), "172 cm ± 4");
        let q = Quantity { margin: 1.4, ..q };
        assert_eq!(q.to_string(), "172,3 cm ± 1,4");
        let q = Quantity {
            value: 0.52,
            margin: 0.0,
            dimension: Dimension::Area,
            symbol: "m",
            ..q
        };
        assert_eq!(q.to_string(), "0,520 m²");
    }

    #[test]
    fn custom_unit_rejects_degenerate_segments() {
        let p = Point::new(3.0, 3.0);
        assert_eq!(
            CustomUnit::new(UnitId::from_raw(1), "cabezas".into(), p, p),
            Err(DomainError::ZeroLength)
        );
        assert_eq!(
            CustomUnit::new(UnitId::from_raw(1), "  ".into(), p, Point::new(0.0, 0.0)),
            Err(DomainError::EmptyName)
        );
        let u = CustomUnit::new(
            UnitId::from_raw(1),
            " cabezas ".into(),
            Point::new(0.0, 0.0),
            Point::new(0.0, 80.0),
        )
        .unwrap();
        assert_eq!(u.name(), "cabezas");
        assert_eq!(u.pixels_per_unit(), 80.0);
    }
}
