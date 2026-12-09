use std::borrow::Cow;
use std::fmt::Write as _;

use super::{Document, DomainError, Estimate, ImageId, Quantity, Reading, SheetValue};

struct Row<'a> {
    name: &'a str,
    field: String,
    result: Result<(Estimate, Cow<'a, str>), String>,
}

impl Document {
    /// Tabla de la imagen activa sin acceso al sistema de archivos.
    pub fn measurement_report(&self, image: ImageId, csv: bool) -> Result<String, DomainError> {
        let img = self.image(image).ok_or(DomainError::UnknownImage(image))?;
        let mut out = if csv {
            "Imagen,Medida,Campo,Valor,Margen,Unidad,Nota\r\n".to_owned()
        } else {
            format!("{}\n\n", img.name())
        };
        for measurement in img.measurements() {
            let rows = reading_rows(measurement.name(), self.evaluate(image, measurement.id()));
            for row in rows {
                if csv {
                    let (value, margin, unit, error) = match row.result {
                        Ok((estimate, unit)) => (
                            estimate.value.to_string(),
                            estimate.margin.to_string(),
                            unit,
                            String::new(),
                        ),
                        Err(e) => (String::new(), String::new(), Cow::Borrowed(""), e),
                    };
                    for field in [img.name(), row.name, &row.field] {
                        csv_cell(&mut out, field);
                        out.push(',');
                    }
                    let _ = write!(out, "{value},{margin},");
                    csv_cell(&mut out, &unit);
                    out.push(',');
                    csv_cell(&mut out, &error);
                    out.push_str("\r\n");
                } else {
                    let _ = write!(out, "{} · {}: ", row.name, row.field);
                    match row.result {
                        Ok((estimate, symbol)) => {
                            let unit = if symbol.is_empty() || symbol == "°" {
                                symbol.into_owned()
                            } else {
                                format!(" {symbol}")
                            };
                            let _ = super::units::write_estimate(
                                &mut out,
                                estimate.value,
                                estimate.margin,
                                &unit,
                            );
                        }
                        Err(e) => out.push_str(&e),
                    }
                    out.push('\n');
                }
            }
        }
        Ok(out)
    }
}

fn reading_rows<'a>(name: &'a str, reading: Result<Reading<'a>, DomainError>) -> Vec<Row<'a>> {
    let estimate = |field: &str, result| Row {
        name,
        field: field.to_owned(),
        result,
    };
    let q = |field: &str, value: Quantity<'a>| {
        let symbol = if value.dimension == super::Dimension::Area {
            Cow::Owned(format!("{}²", value.symbol))
        } else {
            Cow::Borrowed(value.symbol)
        };
        estimate(field, Ok((value.estimate(), symbol)))
    };
    let num = |field, val| estimate(field, Ok((val, Cow::Borrowed(""))));
    match reading {
        Ok(Reading::Length(val)) => vec![q("Longitud", val)],
        Ok(Reading::Angle(val)) => vec![estimate("Ángulo", Ok((val, Cow::Borrowed("°"))))],
        Ok(Reading::Rectangle {
            width,
            height,
            area,
        }) => vec![q("Ancho", width), q("Alto", height), q("Área", area)],
        Ok(Reading::Ellipse {
            x,
            y,
            perimeter,
            area,
        }) => vec![
            q("Diámetro horizontal", x),
            q("Diámetro vertical", y),
            q("Perímetro", perimeter),
            q("Área", area),
        ],
        Ok(Reading::Division { total, step, parts }) => vec![
            q("Total", total),
            num("Partes", Estimate::exact(f64::from(parts))),
            q("Longitud por parte", step),
        ],
        Ok(Reading::Girth(g)) => {
            let source = if g.depth_assumed {
                "profundidad supuesta"
            } else {
                "perfil medido"
            };
            vec![
                q(
                    &format!("{} (estimado, {source})", g.zone.name()),
                    g.perimeter,
                ),
                q("Ancho", g.width),
                q("Profundidad", g.depth),
            ]
        }
        Ok(Reading::HeadRuler {
            heads,
            stature,
            head,
        }) => vec![
            q("Estatura", stature),
            q("Cabeza", head),
            num("Cabezas", heads),
        ],
        Ok(Reading::Sheet(sheet)) => sheet
            .rows()
            .into_iter()
            .filter_map(|(field, value)| {
                Some(match value? {
                    SheetValue::Length(value) => q(field, value),
                    SheetValue::Number(value) => num(field, value),
                })
            })
            .collect(),
        Ok(Reading::Ratio(value)) => vec![num("Proporción", value)],
        Err(e) => vec![estimate("Lectura", Err(e.to_string()))],
    }
}

fn csv_cell(out: &mut String, cell: &str) {
    out.push('"');
    if cell.trim_start().starts_with(['=', '+', '-', '@']) {
        out.push('\'');
    }
    for c in cell.chars() {
        if c == '"' {
            out.push('"');
        }
        out.push(c);
    }
    out.push('"');
}

#[cfg(test)]
mod tests {
    use crate::{Editor, Landmark, Point, Shape};

    #[test]
    fn reports_expand_a_sheet_and_quote_csv_names() {
        let mut ed = Editor::new();
        let img = ed.add_image("Frente, \"A\"", vec![1], 300, 300).unwrap();
        let sheet = Shape::sheet(&[
            (Landmark::Crown, Point::new(0.0, 10.0)),
            (Landmark::Ground, Point::new(0.0, 160.0)),
            (Landmark::Top, Point::new(0.0, 0.0)),
        ])
        .unwrap();
        let id = ed.add_measurement(img, sheet).unwrap();
        ed.rename_measurement(img, id, "=1+1").unwrap();
        let doc = ed.document();
        let csv = doc.measurement_report(img, true).unwrap();
        assert!(csv.starts_with("Imagen,Medida,Campo,Valor,Margen,Unidad,Nota\r\n"));
        assert!(csv.contains("\"Frente, \"\"A\"\"\",\"'=1+1\",\"Estatura\",150,"));
        assert!(csv.contains("\"Altura total\",160,"));
        let text = doc.measurement_report(img, false).unwrap();
        assert!(text.contains("Estatura"));
        assert!(text.contains("150"));
        assert!(text.contains("px"));
    }
}
