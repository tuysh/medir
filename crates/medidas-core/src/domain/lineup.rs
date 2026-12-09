//! Comparativa entre personajes: lectura de la lista ordenada del documento
//! ([`Document::lineup`]) en una unidad real común.
//!
//! **Márgenes.** Cada altura es `px · k` con `px ± σ` (error de marcado) y
//! `k` = factor de escala de su imagen con incertidumbre relativa `ρ`, así
//! que su margen es `hypot(σ·k, H·ρ)`, el de cualquier lectura. Para la
//! diferencia y la razón con la referencia:
//!
//! - **Misma imagen**: las dos alturas comparten la escala (error de escala
//!   totalmente correlacionado). La diferencia es `(px − px_ref)·k` con
//!   margen `hypot(hypot(σ, σ_ref)·k, |Δ|·ρ)`: la escala solo pesa sobre la
//!   diferencia, no sobre cada altura. La razón es `px / px_ref`, sin error
//!   de escala.
//! - **Imágenes distintas**: incertidumbres independientes. La diferencia
//!   lleva `hypot(margen, margen_ref)` y la razón la suma cuadrática de los
//!   márgenes relativos (como [`super::Ratio`] entre imágenes).
//!
//! El error de marcado de cada medida entra una sola vez en cada resultado.

use super::geometry;
use super::units::{quotient, scale_estimate};
use super::{
    Calibration, Dimension, Document, DomainError, Estimate, ImageId, LengthUnit, MeasurementId,
    Quantity, Shape, UniformScale, Unit,
};

/// Máximo de entradas de la comparativa. Lo aplican el dominio
/// ([`Document::with_lineup`], `Editor::add_to_lineup`) y el lector `.lum`,
/// así que todo lo que se puede guardar se puede volver a abrir.
pub const MAX_LINEUP: usize = 10_000;

/// Lectura de la comparativa ([`Document::compare`]).
#[derive(Debug, Clone, PartialEq)]
pub struct Comparison {
    /// Unidad real común de todas las filas: la de visualización de la
    /// imagen de la referencia si es una longitud real; si no (píxeles,
    /// unidad personalizada o referencia con error), centímetros.
    pub unit: LengthUnit,
    /// Una fila por entrada de [`Document::lineup`], en el mismo orden. La
    /// primera es la referencia.
    pub rows: Vec<ComparisonRow>,
}

/// Fila de la comparativa. El nombre de la medida y de su imagen se sacan
/// con [`Document::find_measurement`].
#[derive(Debug, Clone, PartialEq)]
pub struct ComparisonRow {
    pub measurement: MeasurementId,
    /// Error si la fila no se puede leer: medida borrada
    /// ([`DomainError::UnknownMeasurement`]), imagen sin calibrar
    /// ([`DomainError::NotCalibrated`]), medida degenerada (el error de la
    /// forma: [`DomainError::ZeroLength`], [`DomainError::DegenerateSheet`]…)
    /// o que ya no es una longitud ([`DomainError::NotALength`]).
    pub result: Result<Contender, DomainError>,
}

/// Valores de una fila legible, en [`Comparison::unit`].
#[derive(Debug, Clone, PartialEq)]
pub struct Contender {
    /// Imagen de la medida.
    pub image: ImageId,
    /// Altura (en una ficha, la del cuerpo: coronilla → base).
    pub height: Quantity<'static>,
    /// Alto de la cabeza, si la medida lo conoce (regla de cabezas; ficha
    /// con mentón) y no es degenerado.
    pub head: Option<Quantity<'static>>,
    /// Altura menos la de la referencia (con signo). `None` en la propia
    /// referencia o si la referencia tiene error.
    pub difference: Option<Quantity<'static>>,
    /// Altura / altura de la referencia (1,05 = un 5 % más alto). `None` en
    /// los mismos casos que `difference`.
    pub ratio: Option<Estimate>,
}

/// Lo que se necesita de una entrada antes de elegir la unidad común.
struct Entry {
    image: ImageId,
    px: Estimate,
    head_px: Option<Estimate>,
    scale: UniformScale,
}

impl Entry {
    fn read(doc: &Document, id: MeasurementId) -> Result<Self, DomainError> {
        let (img, m) = doc
            .find_measurement(id)
            .ok_or(DomainError::UnknownMeasurement(id))?;
        let e = doc.marking_error_px();
        let shape: &Shape = m.shape();
        let (px, sigma) = shape.length_px(e).ok_or(DomainError::NotALength)?;
        // También descarta NaN.
        if geometry::below_min_length(px) {
            // El error propio de la forma si lo tiene (regla, ficha); si no,
            // longitud nula.
            return Err(match shape.raw(doc, img.id()) {
                Err(err) => err,
                Ok(_) => DomainError::ZeroLength,
            });
        }
        let scale = match doc.calibration(img.id()) {
            Some(Calibration::Uniform(s)) => s,
            None => return Err(DomainError::NotCalibrated),
        };
        let head_px = match shape.head_estimates(e) {
            Some(Ok([_, head, _])) if head.value > 0.0 => Some(head),
            _ => None,
        };
        Ok(Self {
            image: img.id(),
            px: Estimate::new(px, sigma),
            head_px,
            scale,
        })
    }
}

/// Cantidad de longitud en `unit`.
fn length(e: Estimate, unit: LengthUnit) -> Quantity<'static> {
    Quantity {
        value: e.value,
        margin: e.margin,
        unit: Unit::Length(unit),
        symbol: unit.symbol(),
        dimension: Dimension::Length,
    }
}

impl Document {
    /// Lee la comparativa: una fila por entrada de [`Document::lineup`], en
    /// orden y en una unidad real común. La primera entrada es la
    /// referencia; si falla, las demás dan su altura sin diferencia ni
    /// razón. Una fila con error no impide las demás. Ver el módulo para
    /// los márgenes.
    pub fn compare(&self) -> Comparison {
        let entries: Vec<Result<Entry, DomainError>> = self
            .lineup()
            .iter()
            .map(|&id| Entry::read(self, id))
            .collect();
        let reference = entries.first().and_then(|r| r.as_ref().ok());
        let unit = match reference.and_then(|r| self.image(r.image)) {
            Some(img) => match img.display_unit() {
                Unit::Length(u) => u,
                _ => LengthUnit::Centimeter,
            },
            None => LengthUnit::Centimeter,
        };
        // Factor unidad/px y su incertidumbre relativa.
        let factor = |s: &UniformScale| {
            (
                s.meters_per_pixel() / unit.meters(),
                s.relative_uncertainty(),
            )
        };
        let height = |e: &Entry| {
            let (k, rho) = factor(&e.scale);
            scale_estimate(e.px.value, e.px.margin, k, rho, Dimension::Length)
        };
        let reference = reference.map(|r| (r, height(r)));

        let rows = self
            .lineup()
            .iter()
            .zip(&entries)
            .enumerate()
            .map(|(i, (&measurement, entry))| {
                let result = entry.as_ref().map_err(Clone::clone).map(|e| {
                    let (k, rho) = factor(&e.scale);
                    let h = height(e);
                    let head = e.head_px.map(|hp| {
                        length(
                            scale_estimate(hp.value, hp.margin, k, rho, Dimension::Length),
                            unit,
                        )
                    });
                    let (difference, ratio) = match reference {
                        Some((r, rh)) if i > 0 => {
                            let (d, q) = if e.image == r.image {
                                // Escala compartida: se aplica una vez a la
                                // diferencia en px y se cancela en la razón.
                                let d = Estimate::new(
                                    e.px.value - r.px.value,
                                    e.px.margin.hypot(r.px.margin),
                                );
                                (
                                    scale_estimate(d.value, d.margin, k, rho, Dimension::Length),
                                    quotient(e.px, r.px),
                                )
                            } else {
                                (
                                    Estimate::new(h.value - rh.value, h.margin.hypot(rh.margin)),
                                    quotient(h, rh),
                                )
                            };
                            (Some(length(d, unit)), Some(q))
                        }
                        _ => (None, None),
                    };
                    Contender {
                        image: e.image,
                        height: length(h, unit),
                        head,
                        difference,
                        ratio,
                    }
                });
                ComparisonRow {
                    measurement,
                    result,
                }
            })
            .collect();
        Comparison { unit, rows }
    }
}
