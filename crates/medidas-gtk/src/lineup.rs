//! Comparativa entre personajes, parte sin GTK: textos de cada entrada y
//! disposición del dibujo (suelo común, una barra por personaje a la misma
//! escala). La ventana (`compare.rs`) solo pinta lo que se calcula aquí.

use std::collections::HashMap;

use medidas_core::{Comparison, Document, DomainError, Estimate, ImageId, MeasurementId, Quantity};

use crate::inspector::number_es;

/// Todo lo que la ventana muestra de una entrada de la comparativa.
#[derive(Debug, Clone, PartialEq)]
pub struct Entry {
    pub id: MeasurementId,
    pub name: String,
    /// Altura con su margen; `—` si la fila tiene error.
    pub height: String,
    /// «Referencia», la diferencia con signo o el error de la fila.
    pub difference: String,
    /// La fila no se puede leer (se pinta atenuada y sin barra).
    pub error: bool,
    /// Altura en la unidad común, para el dibujo.
    pub value: Option<f64>,
    /// Alto de la cabeza en la misma unidad, si se conoce.
    pub head: Option<f64>,
}

/// Una [`Entry`] por fila de la lectura, en su orden.
pub fn entries(doc: &Document, cmp: &Comparison) -> Vec<Entry> {
    // Cuántas entradas aporta cada imagen: una sola se llama como la imagen.
    let mut per_image: HashMap<ImageId, usize> = HashMap::new();
    for row in &cmp.rows {
        if let Some((img, _)) = doc.find_measurement(row.measurement) {
            *per_image.entry(img.id()).or_default() += 1;
        }
    }
    cmp.rows
        .iter()
        .enumerate()
        .map(|(i, row)| {
            let name = match doc.find_measurement(row.measurement) {
                None => "Medida borrada".to_owned(),
                Some((img, _)) if per_image.get(&img.id()) == Some(&1) => img.name().to_owned(),
                Some((img, m)) => format!("{} · {}", img.name(), m.name()),
            };
            match &row.result {
                Ok(c) => Entry {
                    id: row.measurement,
                    name,
                    height: c.height.to_string(),
                    difference: if i == 0 {
                        "Referencia".to_owned()
                    } else {
                        match &c.difference {
                            Some(d) => difference_text(d, c.ratio),
                            None => "Sin referencia válida".to_owned(),
                        }
                    },
                    error: false,
                    value: Some(c.height.value),
                    head: c.head.map(|h| h.value),
                },
                Err(e) => Entry {
                    id: row.measurement,
                    name,
                    height: "—".to_owned(),
                    difference: error_text(e),
                    error: true,
                    value: None,
                    head: None,
                },
            }
        })
        .collect()
}

/// Texto corto y legible del error de una fila.
pub fn error_text(e: &DomainError) -> String {
    match e {
        DomainError::UnknownMeasurement(_) => "Medida borrada".to_owned(),
        DomainError::NotCalibrated => "Imagen sin calibrar".to_owned(),
        DomainError::NotALength => "No es una longitud".to_owned(),
        DomainError::ZeroLength => "Medida sin longitud".to_owned(),
        other => {
            let text = other.to_string();
            let mut chars = text.chars();
            chars.next().map_or(text.clone(), |c| {
                c.to_uppercase().chain(chars).collect::<String>()
            })
        }
    }
}

/// `+12 cm ± 2 (+7 %)` / `−8 cm ± 2 (−5 %)`. El porcentaje sale de la
/// razón con la referencia; sin ella (o no finita) solo va la diferencia.
pub fn difference_text(diff: &Quantity<'_>, ratio: Option<Estimate>) -> String {
    let magnitude = Quantity {
        value: diff.value.abs(),
        ..*diff
    }
    .to_string();
    let number = magnitude.split(' ').next().unwrap_or("");
    // Si lo mostrado es 0, ni signo ni porcentaje con signo.
    let zero = !diff.value.is_finite() || number.chars().all(|c| c == '0' || c == ',');
    let sign = if zero { "" } else { sign_of(diff.value) };
    let mut text = format!("{sign}{magnitude}");
    if let Some(p) = ratio
        .map(|r| (r.value - 1.0) * 100.0)
        .filter(|p| p.is_finite())
    {
        let p = if zero { 0.0 } else { p };
        text.push_str(&format!(" ({})", percent_text(p)));
    }
    text
}

fn sign_of(v: f64) -> &'static str {
    if v < 0.0 {
        "−"
    } else {
        "+"
    }
}

/// `+7 %`, `−5,5 %`, `0 %`: entero a partir de 10 y un decimal por debajo.
fn percent_text(p: f64) -> String {
    let rounded = if p.abs() >= 10.0 {
        p.round()
    } else {
        (p * 10.0).round() / 10.0
    };
    if rounded == 0.0 {
        "0 %".to_owned()
    } else {
        format!("{}{} %", sign_of(rounded), number_es(rounded.abs()))
    }
}

// ----- Disposición del dibujo -----

/// Margen exterior, alto reservado a la altura (arriba) y al nombre
/// (abajo), y separación entre barra y rótulo.
const MARGIN: f64 = 16.0;
const TOP_LABEL: f64 = 22.0;
const BOTTOM_LABEL: f64 = 24.0;
const GAP: f64 = 6.0;
const MAX_SLOT: f64 = 150.0;
const MIN_BAR: f64 = 14.0;
const MAX_BAR: f64 = 72.0;
/// Alto del marcador de una entrada con error, respecto al alto útil.
const MISSING_FRACTION: f64 = 0.35;

/// Hueco de una entrada en el dibujo.
#[derive(Debug, Clone, Copy, PartialEq)]
pub struct Column {
    /// Hueco completo (los rótulos no pueden salirse de él).
    pub slot_x: f64,
    pub slot_width: f64,
    pub bar_x: f64,
    pub bar_width: f64,
    /// Borde superior de la barra (o del marcador discontinuo si no hay
    /// barra); el inferior es el suelo.
    pub top: f64,
    /// Y del final de la cabeza (borde inferior del tramo marcado), si se
    /// conoce.
    pub head_bottom: Option<f64>,
    /// La entrada tiene error: marcador discontinuo en vez de barra.
    pub missing: bool,
    /// Ancho máximo de los rótulos de esta columna.
    pub label_width: f64,
    /// Parte baja del rótulo de la altura (encima de la barra).
    pub value_bottom: f64,
}

#[derive(Debug, Clone, PartialEq)]
pub struct Layout {
    pub floor_y: f64,
    /// Extremos de la línea de suelo.
    pub floor_x: (f64, f64),
    /// Parte alta del rótulo con el nombre (bajo el suelo).
    pub name_top: f64,
    /// Y de la altura de la referencia (la primera entrada), para la línea
    /// discontinua que la prolonga; `None` si no es válida. Va de un
    /// extremo a otro de `floor_x`.
    pub reference_y: Option<f64>,
    pub columns: Vec<Column>,
}

/// Lo que el dibujo necesita de cada entrada: altura (`None` = error) y
/// alto de la cabeza.
#[derive(Debug, Clone, Copy, PartialEq)]
pub struct Bar {
    pub height: Option<f64>,
    pub head: Option<f64>,
}

/// Reparte el área `w × h` entre las entradas. Todas las barras comparten
/// escala: la más alta ocupa todo el alto útil. Con áreas diminutas o
/// alturas nulas nada sale negativo ni NaN.
pub fn layout(w: f64, h: f64, bars: &[Bar]) -> Layout {
    let w = finite_or_zero(w);
    let h = finite_or_zero(h);
    let m = MARGIN.min(w / 4.0).min(h / 4.0);
    let top_label = TOP_LABEL.min(h * 0.15);
    let bottom_label = BOTTOM_LABEL.min(h * 0.2);
    let plot_top = m + top_label;
    let floor_y = (h - m - bottom_label).max(plot_top);
    let plot_h = floor_y - plot_top;

    let valid = |b: &Bar| b.height.filter(|v| v.is_finite() && *v > 0.0);
    let tallest = bars.iter().filter_map(valid).fold(0.0_f64, f64::max);
    let scale = if tallest > 0.0 { plot_h / tallest } else { 0.0 };

    let n = bars.len().max(1) as f64;
    let avail = (w - 2.0 * m).max(0.0);
    let slot = (avail / n).min(MAX_SLOT);
    let start = m + (avail - slot * bars.len() as f64).max(0.0) / 2.0;
    let bar_w = (slot * 0.6).clamp(MIN_BAR, MAX_BAR).min(slot);

    let columns: Vec<Column> = bars
        .iter()
        .enumerate()
        .map(|(i, b)| {
            let slot_x = start + slot * i as f64;
            let (top, head_bottom, missing) = match valid(b) {
                Some(v) => {
                    let top = (floor_y - v * scale).clamp(plot_top, floor_y);
                    let head_bottom = b
                        .head
                        .filter(|hd| hd.is_finite() && *hd > 0.0)
                        .map(|hd| (top + hd.min(v) * scale).clamp(top, floor_y));
                    (top, head_bottom, false)
                }
                None => (floor_y - plot_h * MISSING_FRACTION, None, true),
            };
            Column {
                slot_x,
                slot_width: slot,
                bar_x: slot_x + (slot - bar_w) / 2.0,
                bar_width: bar_w,
                top,
                head_bottom,
                missing,
                label_width: slot,
                value_bottom: (top - GAP).max(0.0),
            }
        })
        .collect();
    Layout {
        floor_y,
        floor_x: (m, (w - m).max(m)),
        name_top: floor_y + GAP,
        reference_y: columns.first().filter(|c| !c.missing).map(|c| c.top),
        columns,
    }
}

fn finite_or_zero(v: f64) -> f64 {
    if v.is_finite() {
        v.max(0.0)
    } else {
        0.0
    }
}

#[cfg(test)]
mod tests {
    use super::*;
    use medidas_core::{Editor, LengthUnit, Point, RealLength, ReferenceSource, Shape, ToolKind};

    fn bar(h: f64) -> Bar {
        Bar {
            height: Some(h),
            head: None,
        }
    }

    fn sane(l: &Layout) {
        for v in [l.floor_y, l.floor_x.0, l.floor_x.1, l.name_top]
            .into_iter()
            .chain(l.reference_y)
        {
            assert!(v.is_finite() && v >= 0.0, "{l:?}");
        }
        for c in &l.columns {
            for v in [
                c.slot_x,
                c.slot_width,
                c.bar_x,
                c.bar_width,
                c.top,
                c.label_width,
                c.value_bottom,
            ] {
                assert!(v.is_finite() && v >= 0.0, "{c:?}");
            }
            assert!(c.top <= l.floor_y);
            assert!(c.bar_width <= c.slot_width + 1e-9);
        }
    }

    #[test]
    fn same_scale_and_tallest_fills_plot() {
        let l = layout(600.0, 400.0, &[bar(200.0), bar(100.0), bar(50.0)]);
        sane(&l);
        let heights: Vec<f64> = l.columns.iter().map(|c| l.floor_y - c.top).collect();
        assert!((heights[0] / heights[1] - 2.0).abs() < 1e-9);
        assert!((heights[1] / heights[2] - 2.0).abs() < 1e-9);
        // La más alta deja sitio al rótulo de arriba.
        assert!((l.columns[0].top - (MARGIN + TOP_LABEL)).abs() < 1e-9);
        assert!(l.floor_y < 400.0 - MARGIN);
        // Mismo ancho, repartidas de izquierda a derecha sin pisarse.
        assert!(l.columns.windows(2).all(|p| {
            p[0].bar_width == p[1].bar_width && p[0].bar_x + p[0].bar_width <= p[1].bar_x
        }));
    }

    #[test]
    fn head_is_the_top_part_of_the_bar() {
        let l = layout(
            300.0,
            300.0,
            &[Bar {
                height: Some(100.0),
                head: Some(25.0),
            }],
        );
        let c = l.columns[0];
        let full = l.floor_y - c.top;
        assert!((c.head_bottom.unwrap() - c.top - full / 4.0).abs() < 1e-9);
        // Cabeza mayor que la altura: se recorta a la barra.
        let l = layout(
            300.0,
            300.0,
            &[Bar {
                height: Some(100.0),
                head: Some(500.0),
            }],
        );
        assert_eq!(l.columns[0].head_bottom, Some(l.floor_y));
    }

    #[test]
    fn errors_take_a_slot_without_bar() {
        let l = layout(
            400.0,
            300.0,
            &[
                bar(10.0),
                Bar {
                    height: None,
                    head: Some(2.0),
                },
                bar(5.0),
            ],
        );
        sane(&l);
        assert!(!l.columns[0].missing && l.columns[1].missing && !l.columns[2].missing);
        assert_eq!(l.columns[1].head_bottom, None);
        assert!(l.columns[1].slot_x > l.columns[0].slot_x);
    }

    #[test]
    fn many_entries_narrow_bars_and_labels_fit_slot() {
        let bars: Vec<Bar> = (1..=40).map(|i| bar(i as f64)).collect();
        let l = layout(600.0, 300.0, &bars);
        sane(&l);
        for c in &l.columns {
            assert!(c.label_width <= 600.0 / 40.0 + 1e-9);
            assert!(c.slot_x + c.slot_width <= 600.0 + 1e-9);
        }
        assert!(l.columns[0].bar_width < MAX_BAR);
    }

    #[test]
    fn reference_line_follows_the_first_bar() {
        let l = layout(600.0, 400.0, &[bar(100.0), bar(200.0), bar(50.0)]);
        assert_eq!(l.reference_y, Some(l.columns[0].top));
        assert!(l.reference_y.unwrap() > l.columns[1].top);
        assert!(l.reference_y.unwrap() < l.floor_y);
        // Referencia con error o sin entradas: sin línea.
        let l = layout(
            600.0,
            400.0,
            &[
                Bar {
                    height: None,
                    head: None,
                },
                bar(5.0),
            ],
        );
        assert_eq!(l.reference_y, None);
        assert_eq!(layout(600.0, 400.0, &[]).reference_y, None);
    }

    #[test]
    fn degenerate_inputs_do_not_break() {
        for (w, h) in [
            (0.0, 0.0),
            (1.0, 1.0),
            (5.0, 400.0),
            (400.0, 5.0),
            (-3.0, 7.0),
        ] {
            sane(&layout(w, h, &[bar(10.0), bar(3.0)]));
            sane(&layout(w, h, &[bar(0.0), bar(f64::NAN), bar(-4.0)]));
            sane(&layout(w, h, &[]));
        }
        sane(&layout(f64::NAN, f64::INFINITY, &[bar(1.0)]));
        let l = layout(300.0, 300.0, &[bar(0.0)]);
        assert!(l.columns[0].missing);
    }

    #[test]
    fn few_entries_are_centered_with_capped_slot() {
        let l = layout(1000.0, 300.0, &[bar(1.0), bar(2.0)]);
        assert_eq!(l.columns[0].slot_width, MAX_SLOT);
        let left = l.columns[0].slot_x;
        let right = 1000.0 - (l.columns[1].slot_x + l.columns[1].slot_width);
        assert!((left - right).abs() < 1e-9);
    }

    #[test]
    fn difference_texts() {
        let q = |value: f64, margin: f64| Quantity {
            value,
            margin,
            unit: medidas_core::Unit::Length(LengthUnit::Centimeter),
            symbol: "cm",
            dimension: medidas_core::Dimension::Length,
        };
        let r = |v: f64| Some(Estimate::new(v, 0.01));
        assert_eq!(difference_text(&q(12.0, 2.0), r(1.07)), "+12 cm ± 2 (+7 %)");
        assert_eq!(difference_text(&q(-8.0, 2.0), r(0.95)), "−8 cm ± 2 (−5 %)");
        assert_eq!(difference_text(&q(-8.0, 2.0), None), "−8 cm ± 2");
        assert_eq!(difference_text(&q(1.0, 0.0), r(1.055)), "+1,00 cm (+5,5 %)");
        assert_eq!(
            difference_text(&q(30.0, 2.0), r(1.234)),
            "+30 cm ± 2 (+23 %)"
        );
        assert_eq!(difference_text(&q(0.0, 2.0), r(1.0)), "0 cm ± 2 (0 %)");
        // Un -0,001 que se redondea a cero no lleva signo.
        assert!(!difference_text(&q(-0.001, 2.0), r(0.9999)).starts_with('−'));
    }

    fn doc() -> (Editor, Vec<MeasurementId>) {
        let mut ed = Editor::new();
        let mut ids = Vec::new();
        for (name, h) in [("Ana", 100.0), ("Beto", 120.0)] {
            let img = ed.add_image(name, vec![0], 50, 200).unwrap();
            let seg = vec![Point::new(0.0, 0.0), Point::new(0.0, 100.0)];
            ed.add_reference(
                img,
                ReferenceSource::CharacterHeight,
                seg,
                RealLength::new(h, LengthUnit::Centimeter).unwrap(),
            )
            .unwrap();
            let s = Shape::from_points(
                ToolKind::Height,
                vec![Point::new(5.0, 0.0), Point::new(5.0, 100.0)],
            )
            .unwrap();
            let m = ed.add_measurement(img, s).unwrap();
            ed.add_to_lineup(m).unwrap();
            ids.push(m);
        }
        (ed, ids)
    }

    #[test]
    fn entries_names_and_texts() {
        let (mut ed, ids) = doc();
        let cmp = ed.document().compare();
        let e = entries(ed.document(), &cmp);
        assert_eq!(e[0].name, "Ana");
        assert_eq!(e[1].name, "Beto");
        assert_eq!(e[0].difference, "Referencia");
        assert!(e[1].difference.starts_with("+20"), "{}", e[1].difference);
        assert!(e[1].difference.ends_with("(+20 %)"), "{}", e[1].difference);
        assert!(e[0].height.starts_with("100"), "{}", e[0].height);
        assert_eq!(e[1].value, Some(120.0));

        // Una imagen con dos entradas: «imagen · medida».
        let img = ed.document().find_measurement(ids[0]).unwrap().0.id();
        let s = Shape::from_points(
            ToolKind::Distance,
            vec![Point::new(9.0, 0.0), Point::new(9.0, 50.0)],
        )
        .unwrap();
        let m = ed.add_measurement(img, s).unwrap();
        ed.add_to_lineup(m).unwrap();
        let cmp = ed.document().compare();
        let e = entries(ed.document(), &cmp);
        assert!(e[0].name.starts_with("Ana · "), "{}", e[0].name);
        assert!(e[2].name.starts_with("Ana · "), "{}", e[2].name);
        assert_eq!(e[1].name, "Beto");

        // Medida borrada: pendiente con error.
        ed.remove_measurement(img, ids[0]).unwrap();
        let cmp = ed.document().compare();
        let e = entries(ed.document(), &cmp);
        assert_eq!(e[0].name, "Medida borrada");
        assert_eq!(e[0].difference, "Medida borrada");
        assert!(e[0].error && e[0].value.is_none());
        assert_eq!(e[1].difference, "Sin referencia válida");
    }

    #[test]
    fn uncalibrated_image_reads_as_error() {
        let mut ed = Editor::new();
        let img = ed.add_image("Sin escala", vec![0], 50, 200).unwrap();
        let s = Shape::from_points(
            ToolKind::Height,
            vec![Point::new(5.0, 0.0), Point::new(5.0, 100.0)],
        )
        .unwrap();
        let m = ed.add_measurement(img, s).unwrap();
        ed.add_to_lineup(m).unwrap();
        let e = entries(ed.document(), &ed.document().compare());
        assert_eq!(e[0].difference, "Imagen sin calibrar");
        assert_eq!(e[0].name, "Sin escala");
    }

    // Una diferencia que se muestra como 0 no lleva signo ni porcentaje
    // distinto de 0.
    #[test]
    fn zero_difference_has_zero_percent() {
        let q = Quantity {
            value: -0.4,
            margin: 2.0,
            unit: medidas_core::Unit::Length(LengthUnit::Centimeter),
            symbol: "cm",
            dimension: medidas_core::Dimension::Length,
        };
        let t = difference_text(&q, Some(Estimate::new(1.0 - 0.4 / 170.0, 0.01)));
        assert_eq!(t, "0 cm ± 2 (0 %)");
    }

    // 60 entradas en la ventana por defecto (720 px) y alturas extremas
    // juntas: sin NaN, sin solapes de huecos, todo dentro.
    #[test]
    fn many_and_extreme_entries_stay_inside() {
        let mut bars: Vec<Bar> = (0..60).map(|i| bar(1.0 + i as f64)).collect();
        bars.push(bar(1e300));
        bars.push(bar(1e-300));
        bars.push(Bar {
            height: Some(f64::INFINITY),
            head: Some(f64::NAN),
        });
        let l = layout(720.0, 330.0, &bars);
        sane(&l);
        for p in l.columns.windows(2) {
            assert!(p[0].slot_x + p[0].label_width <= p[1].slot_x + 1e-9);
        }
        let last = l.columns.last().unwrap();
        assert!(last.slot_x + last.slot_width <= 720.0 + 1e-9);
        assert!(last.missing, "infinito debe tratarse como error");
    }
}
