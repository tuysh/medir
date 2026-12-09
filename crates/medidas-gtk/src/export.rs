//! Exportación independiente del zoom y de las herramientas activas.

use std::io::{self, Write};
use std::path::PathBuf;
use std::rc::Rc;

use gtk::prelude::*;
use gtk::{gio, glib};
use medidas_core::{adapters::write_atomic, Document, ReferenceImage};

use crate::shapes::{label_anchor, outline};
use crate::ui::Ui;

#[derive(Clone, Copy)]
enum Format {
    Csv,
    Text,
    Svg,
}

impl Format {
    fn extension(self) -> &'static str {
        match self {
            Self::Csv => "csv",
            Self::Text => "txt",
            Self::Svg => "svg",
        }
    }
}

impl Ui {
    pub fn export_csv(self: &Rc<Self>) {
        self.export_dialog(Format::Csv);
    }

    pub fn export_text(self: &Rc<Self>) {
        self.export_dialog(Format::Text);
    }

    pub fn export_svg(self: &Rc<Self>) {
        self.export_dialog(Format::Svg);
    }

    pub fn copy_report(self: &Rc<Self>) {
        let report = {
            let st = self.state.borrow();
            st.active
                .and_then(|id| st.editor.document().measurement_report(id, false).ok())
        };
        if let Some(report) = report {
            self.window.clipboard().set_text(&report);
            self.toast("Ficha copiada");
        } else {
            self.toast("Abre una imagen para copiar su ficha.");
        }
    }

    fn export_dialog(self: &Rc<Self>, format: Format) {
        let Some(image) = self.state.borrow().active else {
            self.toast("Abre una imagen para exportar su ficha.");
            return;
        };
        let suffix = format.extension();
        let filter = gtk::FileFilter::new();
        filter.set_name(Some(&format!("Archivos .{suffix}")));
        filter.add_suffix(suffix);
        let filters = gio::ListStore::new::<gtk::FileFilter>();
        filters.append(&filter);
        let dialog = gtk::FileDialog::builder()
            .title("Exportar ficha de la imagen")
            .modal(true)
            .initial_name(format!("medidas.{suffix}"))
            .filters(&filters)
            .default_filter(&filter)
            .build();
        dialog.save(
            Some(&self.window),
            gio::Cancellable::NONE,
            glib::clone!(
                #[weak(rename_to = ui)]
                self,
                move |result| {
                    let Some(path) = result.ok().and_then(|f| f.path()) else {
                        return;
                    };
                    let result = export_path(path, suffix).and_then(|path| {
                        let st = ui.state.borrow();
                        let doc = st.editor.document();
                        let img = st
                            .active_image()
                            .filter(|img| img.id() == image)
                            .ok_or_else(|| io::Error::other("La imagen activa ha cambiado."))?;
                        match format {
                            Format::Svg => {
                                let raster =
                                    st.raster.as_ref().filter(|r| r.id == image).ok_or_else(
                                        || io::Error::other("La imagen no se pudo decodificar."),
                                    )?;
                                write_atomic(&path, |out| write_svg(out, doc, img, &raster.surface))
                            }
                            Format::Csv | Format::Text => {
                                let report = doc
                                    .measurement_report(image, matches!(format, Format::Csv))
                                    .map_err(io::Error::other)?;
                                write_atomic(&path, |out| out.write_all(report.as_bytes()))
                            }
                        }
                    });
                    match result {
                        Ok(()) => ui.toast("Ficha exportada"),
                        Err(e) => ui.toast(&format!("No se pudo exportar: {e}")),
                    }
                }
            ),
        );
    }
}

fn export_path(path: PathBuf, extension: &str) -> io::Result<PathBuf> {
    if path
        .extension()
        .is_some_and(|ext| ext.eq_ignore_ascii_case(extension))
    {
        return Ok(path);
    }
    let mut appended = path.into_os_string();
    appended.push(".");
    appended.push(extension);
    let path = PathBuf::from(appended);
    if path.symlink_metadata().is_ok() {
        return Err(io::Error::new(
            io::ErrorKind::AlreadyExists,
            format!(
            "Ya existe un archivo con esa extensión. Elige directamente el archivo .{extension}."
        ),
        ));
    }
    Ok(path)
}

pub(crate) fn write_svg(
    out: &mut impl Write,
    doc: &Document,
    img: &ReferenceImage,
    surface: &cairo::ImageSurface,
) -> io::Result<()> {
    let (w, h) = (img.width(), img.height());
    let font = (f64::from(w.max(h)) / 65.0).max(8.0);
    let line = font / 8.0;
    write!(
        out,
        r#"<svg xmlns="http://www.w3.org/2000/svg" xmlns:xlink="http://www.w3.org/1999/xlink" width="{w}" height="{h}" viewBox="0 0 {w} {h}">
<image width="{w}" height="{h}" xlink:href="data:image/png;base64,"#
    )?;
    let mut stream = Base64::new(out);
    surface
        .write_to_png(&mut stream)
        .map_err(io::Error::other)?;
    stream.finish()?;
    writeln!(out, r#""/>"#)?;

    for guide in img.guides() {
        let [a, b] = crate::guides::guide_points(img, guide);
        let color = if img.ground() == Some(guide.id()) {
            "#ffbf63"
        } else {
            "#69d5ff"
        };
        writeln!(
            out,
            r#"<path d="M {} {} L {} {}" stroke="{color}" stroke-width="{line}" stroke-dasharray="{} {}"/>"#,
            a.x,
            a.y,
            b.x,
            b.y,
            line * 4.0,
            line * 3.0
        )?;
    }
    for measurement in img.measurements() {
        for stroke in outline(measurement.shape()) {
            let element = if stroke.closed { "polygon" } else { "polyline" };
            write!(
                out,
                r##"<{element} fill="none" stroke="#85e9ff" stroke-width="{line}" points=""##
            )?;
            for p in stroke.points {
                write!(out, "{},{} ", p.x, p.y)?;
            }
            writeln!(out, r#""/>"#)?;
        }
        if let (Some(anchor), Ok(reading)) = (
            label_anchor(measurement.shape()),
            doc.evaluate(img.id(), measurement.id()),
        ) {
            let text = format!("{} · {reading}", measurement.name());
            let text = text.replace(|c: char| c.is_control(), " ");
            let text = glib::markup_escape_text(&text);
            let x = anchor.x.clamp(0.0, f64::from(w));
            let y = (anchor.y - font * 0.4).clamp(font.min(f64::from(h)), f64::from(h));
            writeln!(
                out,
                r#"<text x="{x}" y="{y}" text-anchor="middle" font-family="sans-serif" font-size="{font}" fill="white" stroke="black" stroke-width="{line}" paint-order="stroke">{text}</text>"#
            )?;
        }
    }
    out.write_all(b"</svg>\n")
}

/// Cairo entrega PNG en fragmentos de longitud arbitraria. Solo se
/// retienen hasta dos bytes entre escrituras para evitar relleno intermedio.
struct Base64<'a, W> {
    out: &'a mut W,
    tail: [u8; 3],
    len: usize,
}

impl<'a, W: Write> Base64<'a, W> {
    fn new(out: &'a mut W) -> Self {
        Self {
            out,
            tail: [0; 3],
            len: 0,
        }
    }

    fn finish(&mut self) -> io::Result<()> {
        if self.len > 0 {
            self.out
                .write_all(glib::base64_encode(&self.tail[..self.len]).as_bytes())?;
        }
        Ok(())
    }
}

impl<W: Write> Write for Base64<'_, W> {
    fn write(&mut self, mut bytes: &[u8]) -> io::Result<usize> {
        let written = bytes.len();
        if self.len > 0 {
            let take = (3 - self.len).min(bytes.len());
            self.tail[self.len..self.len + take].copy_from_slice(&bytes[..take]);
            self.len += take;
            bytes = &bytes[take..];
            if self.len < 3 {
                return Ok(written);
            }
            self.out
                .write_all(glib::base64_encode(&self.tail).as_bytes())?;
        }
        let (whole, tail) = bytes.split_at(bytes.len() / 3 * 3);
        for block in whole.chunks(12 * 1024) {
            self.out.write_all(glib::base64_encode(block).as_bytes())?;
        }
        self.tail[..tail.len()].copy_from_slice(tail);
        self.len = tail.len();
        Ok(written)
    }

    fn flush(&mut self) -> io::Result<()> {
        self.out.flush()
    }
}
