//! Pintado del lienzo: imagen, referencias, medidas, etiquetas y lupa.

use std::f64::consts::PI;

use gtk::prelude::*;
use gtk::{cairo, gdk, glib, graphene, pango};
use medidas_core::{ImageId, Point, Shape, Sheet};

use crate::hit::Owner;
use crate::shapes::{label_anchor, outline};
use crate::state::{State, Tool};
use crate::ui::Ui;
use crate::view::View;

const MEASURE: (f64, f64, f64) = (1.0, 0.62, 0.04);
const REFERENCE: (f64, f64, f64) = (0.19, 0.82, 0.35);
const SELECTED: (f64, f64, f64) = (0.04, 0.52, 1.0);
const PENDING: (f64, f64, f64) = (1.0, 0.84, 0.04);

const LOUPE_RADIUS: f64 = 62.0;
const LOUPE_ZOOM: f64 = 4.0;

struct Label {
    text: String,
    x: f64,
    y: f64,
    selected: bool,
}

/// Imagen activa ya convertida al formato de pintado de cairo (la única en
/// memoria; la textura decodificada se suelta al convertir).
pub struct Raster {
    pub id: ImageId,
    pub(crate) surface: cairo::ImageSurface,
    /// Sin canal alfa: se pinta sin fondo debajo.
    opaque: bool,
}

/// Decodifica los bytes de una imagen y la convierte una sola vez en una
/// `cairo::ImageSurface`. La textura de GDK vive solo durante la conversión.
pub fn decode(id: ImageId, bytes: &glib::Bytes) -> Result<Raster, String> {
    let texture = gdk::Texture::from_bytes(bytes).map_err(|e| e.to_string())?;
    rasterize(id, texture)
}

/// Convierte la textura (y la suelta): `download` escribe directamente en el
/// búfer de la superficie, sin copias intermedias. El formato por defecto de
/// `download` (BGRA premultiplicado en el orden nativo) es el de cairo
/// `ARGB32`/`RGB24` en cualquier plataforma.
pub fn rasterize(id: ImageId, texture: gdk::Texture) -> Result<Raster, String> {
    let (w, h) = (texture.width(), texture.height());
    let opaque = is_opaque(texture.format());
    // `RGB24` ocupa lo mismo que `ARGB32`, pero cairo sabe que es opaca y
    // compone más deprisa.
    let format = if opaque {
        cairo::Format::Rgb24
    } else {
        cairo::Format::ARgb32
    };
    let mut surface = cairo::ImageSurface::create(format, w, h)
        .map_err(|e| format!("imagen demasiado grande para mostrarla ({w}×{h}): {e}"))?;
    let stride = surface.stride() as usize;
    {
        let mut data = surface.data().map_err(|e| e.to_string())?;
        texture.download(&mut data, stride);
    }
    drop(texture);
    surface.mark_dirty();
    Ok(Raster {
        id,
        surface,
        opaque,
    })
}

fn is_opaque(format: gdk::MemoryFormat) -> bool {
    use gdk::MemoryFormat as F;
    matches!(
        format,
        F::R8g8b8
            | F::B8g8r8
            | F::R16g16b16
            | F::R16g16b16Float
            | F::R32g32b32Float
            | F::G8
            | F::G16
            | F::B8g8r8x8
            | F::X8r8g8b8
            | F::R8g8b8x8
            | F::X8b8g8r8
    )
}

/// Pintado del lienzo. Para que el repintado parcial del renderizador no
/// deje costuras (bordes de regiones dañadas que no casan con lo que ya
/// había), la escena (fondo, imagen y trazos) es un único nodo cairo con los
/// límites enteros y fijos del lienzo completo. Un nodo cairo no se puede
/// comparar con el del fotograma anterior, así que cada repintado daña el
/// lienzo entero: nunca aparecen regiones con bordes nuevos dentro de él.
/// Todo lo pintado depende solo de la vista, nunca de los límites del nodo.
pub fn paint(ui: &Ui, snap: &gtk::Snapshot, w: f64, h: f64) {
    {
        let mut st = ui.state.borrow_mut();
        if st.fit_pending {
            if let Some(size) = st.image_size() {
                if w > 1.0 && h > 1.0 {
                    st.view = View::fit(size, (w, h));
                    st.fit_pending = false;
                }
            }
        }
    }
    let st = ui.state.borrow();
    let bounds = graphene::Rect::new(0.0, 0.0, w as f32, h as f32);
    let Some(img) = st.active_image() else {
        snap.append_color(
            &gdk::RGBA::new(BG.0 as f32, BG.1 as f32, BG.2 as f32, 1.0),
            &bounds,
        );
        return;
    };
    let size = (img.width() as f64, img.height() as f64);
    let raster = st.raster.as_ref().filter(|r| r.id == img.id());
    let canvas = (0.0, 0.0, w, h);

    snap.push_clip(&bounds);
    let mut labels = Vec::new();
    {
        let cr = snap.append_cairo(&bounds);
        draw_scene(
            &cr,
            raster,
            &st.view,
            size,
            canvas,
            scene_filter(st.view.zoom),
        );
        draw_overlays(&st, &cr, &mut labels);
    }
    draw_labels(ui, snap, &labels, (w, h));

    if st.loupe_visible() {
        if let Some(cursor) = st.cursor {
            // Caja propia, entera y ajustada: el nodo de la escena ya daña
            // el lienzo entero en cada fotograma, así que la caja de la lupa
            // no crea regiones parciales; y una superficie del tamaño del
            // lienzo solo para el disco de la lupa costaría hasta decenas de
            // MB en pantallas grandes.
            let (x0, y0, x1, y1) = loupe_extent(cursor, (w, h));
            let bx = graphene::Rect::new(x0 as f32, y0 as f32, (x1 - x0) as f32, (y1 - y0) as f32);
            let cr = snap.append_cairo(&bx);
            draw_loupe(&cr, raster, &st.view, size, cursor, (w, h));
        }
    }
    snap.pop();
}

const BG: (f64, f64, f64) = (0.12, 0.12, 0.13);

/// Bilineal hasta 3×; a partir de ahí, píxeles nítidos. Nunca `Good`/`Best`
/// (su coste en CPU crece con la imagen).
fn scene_filter(zoom: f64) -> cairo::Filter {
    if zoom >= 3.0 {
        cairo::Filter::Nearest
    } else {
        cairo::Filter::Bilinear
    }
}

/// Fondo opaco en todo `area` y, encima, la parte visible de la imagen.
/// `area` es `(x0, y0, x1, y1)` en coordenadas del lienzo.
fn draw_scene(
    cr: &cairo::Context,
    raster: Option<&Raster>,
    view: &View,
    size: (f64, f64),
    area: (f64, f64, f64, f64),
    filter: cairo::Filter,
) {
    let (x0, y0, x1, y1) = area;
    cr.save().ok();
    cr.rectangle(x0, y0, x1 - x0, y1 - y0);
    cr.clip();
    // Parte de la imagen dentro de `area`, en píxeles enteros: sin bordes
    // antialiasados que se compongan a medias, y las coordenadas no crecen
    // con el zoom.
    let ix0 = view.offset_x.max(x0).round();
    let iy0 = view.offset_y.max(y0).round();
    let ix1 = (view.offset_x + size.0 * view.zoom).min(x1).round();
    let iy1 = (view.offset_y + size.1 * view.zoom).min(y1).round();
    let visible = ix1 > ix0 && iy1 > iy0;
    let opaque = raster.is_some_and(|r| r.opaque);
    // Fondo opaco en todo `area`; bajo una imagen opaca no hace falta.
    rgb(cr, BG, 1.0);
    if visible && opaque {
        cr.set_fill_rule(cairo::FillRule::EvenOdd);
        cr.rectangle(x0, y0, x1 - x0, y1 - y0);
        cr.rectangle(ix0, iy0, ix1 - ix0, iy1 - iy0);
        let _ = cr.fill();
        cr.set_fill_rule(cairo::FillRule::Winding);
    } else {
        let _ = cr.paint();
    }
    if visible {
        cr.rectangle(ix0, iy0, ix1 - ix0, iy1 - iy0);
        cr.clip();
        if !opaque {
            // Transparencia (o imagen que no se pudo mostrar): sobre un
            // tablero que se desplaza con la imagen, nunca sobre «nada».
            checkerboard(cr, view);
        }
        if let Some(r) = raster {
            // La transformación depende solo de la vista.
            cr.translate(view.offset_x, view.offset_y);
            cr.scale(view.zoom, view.zoom);
            if cr.set_source_surface(&r.surface, 0.0, 0.0).is_ok() {
                let source = cr.source();
                source.set_filter(filter);
                // Sin halo oscuro en el borde al filtrar.
                source.set_extend(cairo::Extend::Pad);
                let _ = cr.paint();
            }
        }
    }
    cr.restore().ok();
}

/// Tablero gris claro/oscuro de casillas de 8 px de pantalla, anclado al
/// origen de la imagen (patrón de 16×16 px que se repite).
fn checkerboard(cr: &cairo::Context, view: &View) {
    const CELL: i32 = 8;
    let Ok(tile) = cairo::ImageSurface::create(cairo::Format::Rgb24, 2 * CELL, 2 * CELL) else {
        return;
    };
    if let Ok(t) = cairo::Context::new(&tile) {
        t.set_source_rgb(0.80, 0.80, 0.80);
        let _ = t.paint();
        t.set_source_rgb(0.62, 0.62, 0.62);
        t.rectangle(CELL as f64, 0.0, CELL as f64, CELL as f64);
        t.rectangle(0.0, CELL as f64, CELL as f64, CELL as f64);
        let _ = t.fill();
    }
    let pattern = cairo::SurfacePattern::create(&tile);
    pattern.set_extend(cairo::Extend::Repeat);
    pattern.set_filter(cairo::Filter::Nearest);
    let mut m = cairo::Matrix::identity();
    m.translate(-view.offset_x.round(), -view.offset_y.round());
    pattern.set_matrix(m);
    if cr.set_source(&pattern).is_ok() {
        let _ = cr.paint();
    }
}

fn rgb(cr: &cairo::Context, c: (f64, f64, f64), a: f64) {
    cr.set_source_rgba(c.0, c.1, c.2, a);
}

/// Traza el camino con un contorno oscuro para que se lea sobre cualquier
/// fondo.
fn stroke_path(
    cr: &cairo::Context,
    pts: &[(f64, f64)],
    closed: bool,
    color: (f64, f64, f64),
    width: f64,
    dashed: bool,
) {
    if pts.len() < 2 {
        return;
    }
    let trace = || {
        cr.move_to(pts[0].0, pts[0].1);
        for p in &pts[1..] {
            cr.line_to(p.0, p.1);
        }
        if closed {
            cr.close_path();
        }
    };
    cr.set_line_join(cairo::LineJoin::Round);
    cr.set_line_cap(cairo::LineCap::Round);
    cr.set_dash(&[], 0.0);
    trace();
    cr.set_source_rgba(0.0, 0.0, 0.0, 0.55);
    cr.set_line_width(width + 3.0);
    let _ = cr.stroke();
    if dashed {
        cr.set_dash(&[6.0, 5.0], 0.0);
    }
    trace();
    rgb(cr, color, 1.0);
    cr.set_line_width(width);
    let _ = cr.stroke();
    cr.set_dash(&[], 0.0);
}

fn handle(cr: &cairo::Context, (x, y): (f64, f64), color: (f64, f64, f64), selected: bool) {
    let r = if selected { 5.5 } else { 4.5 };
    cr.new_sub_path();
    cr.arc(x, y, r + 1.5, 0.0, 2.0 * PI);
    cr.set_source_rgba(0.0, 0.0, 0.0, 0.55);
    let _ = cr.fill();
    cr.new_sub_path();
    cr.arc(x, y, r, 0.0, 2.0 * PI);
    if selected {
        rgb(cr, color, 1.0);
    } else {
        cr.set_source_rgba(1.0, 1.0, 1.0, 1.0);
    }
    let _ = cr.fill_preserve();
    rgb(cr, color, 1.0);
    cr.set_line_width(1.5);
    let _ = cr.stroke();
}

fn draw_overlays(st: &State, cr: &cairo::Context, labels: &mut Vec<Label>) {
    let Some(img) = st.active_image() else { return };
    let view = &st.view;
    let doc = st.editor.document();
    let screen =
        |pts: &[Point]| -> Vec<(f64, f64)> { pts.iter().map(|p| view.to_screen(*p)).collect() };

    for guide in img.guides() {
        let selected = st.selection == Some(Owner::Guide(guide.id()));
        let ground = img.ground() == Some(guide.id());
        let points = crate::guides::guide_points(img, guide);
        let pts = screen(&points);
        let color = if selected {
            SELECTED
        } else if ground {
            (1.0, 0.75, 0.36)
        } else {
            (0.49, 0.78, 0.96)
        };
        stroke_path(
            cr,
            &pts,
            false,
            color,
            if selected || ground { 2.5 } else { 1.5 },
            !ground,
        );
        let (x, y) = pts[0];
        labels.push(Label {
            text: format!(
                "{} · {}",
                guide.name(),
                crate::guides::level_text(doc, img.id(), guide.id())
            ),
            x,
            y,
            selected,
        });
    }

    for r in img.references() {
        let selected = st.selection == Some(Owner::Reference(r.id()));
        let pts = screen(r.points());
        let color = if selected { SELECTED } else { REFERENCE };
        stroke_path(
            cr,
            &pts,
            false,
            color,
            if selected { 3.0 } else { 2.0 },
            true,
        );
        for p in &pts {
            handle(cr, *p, color, selected);
        }
        if let Some(a) = pts.get(pts.len() / 2).or(pts.first()) {
            labels.push(Label {
                text: r.describe(),
                x: a.0,
                y: a.1,
                selected,
            });
        }
    }

    for m in img.measurements() {
        let selected = st.selection == Some(Owner::Measurement(m.id()));
        let color = if selected { SELECTED } else { MEASURE };
        for stroke in outline(m.shape()) {
            let pts = screen(&stroke.points);
            stroke_path(
                cr,
                &pts,
                stroke.closed,
                color,
                if selected { 3.0 } else { 2.0 },
                stroke.guide,
            );
        }
        for p in screen(m.shape().points()) {
            handle(cr, p, color, selected);
        }
        if let (Some(anchor), Ok(reading)) =
            (label_anchor(m.shape()), doc.evaluate(img.id(), m.id()))
        {
            let a = view.to_screen(anchor);
            let text = if selected {
                format!("{}: {reading}", m.name())
            } else {
                reading.to_string()
            };
            labels.push(Label {
                text,
                x: a.0,
                y: a.1,
                selected,
            });
        }
    }

    // Medida en curso: puntos colocados y banda elástica hasta el cursor.
    if !st.pending.is_empty() {
        let mut pts = screen(&st.pending);
        if let (Some(c), true) = (st.cursor, st.tool.points().is_some()) {
            pts.push(c);
        }
        stroke_path(cr, &pts, false, PENDING, 2.0, true);
        for p in screen(&st.pending) {
            handle(cr, p, PENDING, true);
        }
    }
    // Ficha guiada en curso: con solo la coronilla, una línea elástica hasta
    // el cursor; con coronilla y suelo, el esqueleto de lo marcado.
    if !st.sheet.is_empty() {
        let pairs = st.sheet.pairs();
        match Sheet::new(&pairs) {
            Ok(sheet) => {
                for stroke in outline(&Shape::Sheet(sheet)) {
                    stroke_path(cr, &screen(&stroke.points), false, PENDING, 2.0, true);
                }
            }
            Err(_) => {
                if let (Some((_, crown)), Some(c)) = (pairs.first(), st.cursor) {
                    let pts = [view.to_screen(*crown), c];
                    stroke_path(cr, &pts, false, PENDING, 2.0, true);
                }
            }
        }
        for (_, p) in &pairs {
            handle(cr, view.to_screen(*p), PENDING, true);
        }
    }
    // Primera medida elegida para una proporción.
    if let Some(first) = st.ratio_first.and_then(|id| img.measurement(id)) {
        for stroke in outline(first.shape()) {
            stroke_path(
                cr,
                &screen(&stroke.points),
                stroke.closed,
                PENDING,
                4.0,
                false,
            );
        }
    }
}

fn draw_labels(ui: &Ui, snap: &gtk::Snapshot, labels: &[Label], (w, h): (f64, f64)) {
    if labels.is_empty() {
        return;
    }
    let attrs = pango::AttrList::new();
    attrs.insert(pango::AttrInt::new_weight(pango::Weight::Bold));
    let halo = gdk::RGBA::new(0.0, 0.0, 0.0, 0.85);
    let white = gdk::RGBA::new(1.0, 1.0, 1.0, 1.0);
    let blue = gdk::RGBA::new(0.62, 0.82, 1.0, 1.0);
    for l in labels {
        let layout = ui.canvas.create_pango_layout(Some(&l.text));
        layout.set_attributes(Some(&attrs));
        let (tw, th) = layout.pixel_size();
        let (tw, th) = (tw as f64, th as f64);
        let x = (l.x - tw / 2.0).clamp(4.0, (w - tw - 4.0).max(4.0));
        let y = (l.y - th - 10.0).clamp(4.0, (h - th - 4.0).max(4.0));
        let draw = |dx: f64, dy: f64, c: &gdk::RGBA| {
            snap.save();
            snap.translate(&graphene::Point::new((x + dx) as f32, (y + dy) as f32));
            snap.append_layout(&layout, c);
            snap.restore();
        };
        for (dx, dy) in [
            (-1.5, 0.0),
            (1.5, 0.0),
            (0.0, -1.5),
            (0.0, 1.5),
            (-1.1, -1.1),
            (1.1, -1.1),
            (-1.1, 1.1),
            (1.1, 1.1),
        ] {
            draw(dx, dy, &halo);
        }
        draw(0.0, 0.0, if l.selected { &blue } else { &white });
    }
}

/// Lupa: la zona de la imagen bajo el cursor ampliada, con píxeles nítidos y
/// una cruz fina. Solo se pinta dentro de su disco (y su borde), que cabe en
/// [`loupe_extent`]; de la superficie solo se muestrea la región ampliada.
fn draw_loupe(
    cr: &cairo::Context,
    raster: Option<&Raster>,
    view: &View,
    size: (f64, f64),
    cursor: (f64, f64),
    (w, h): (f64, f64),
) {
    let r = LOUPE_RADIUS;
    let (cx, cy) = loupe_center(cursor, (w, h));
    let p = view.to_image(cursor.0, cursor.1);
    let scale = (view.zoom * LOUPE_ZOOM).max(LOUPE_ZOOM);
    let loupe_view = View {
        zoom: scale,
        offset_x: cx - p.x * scale,
        offset_y: cy - p.y * scale,
    };
    cr.save().ok();
    cr.new_sub_path();
    cr.arc(cx, cy, r, 0.0, 2.0 * PI);
    cr.clip();
    draw_scene(
        cr,
        raster,
        &loupe_view,
        size,
        loupe_extent(cursor, (w, h)),
        cairo::Filter::Nearest,
    );
    cr.restore().ok();

    // Cruz fina con contorno claro y oscuro: visible sobre cualquier fondo.
    for (width, alpha, c) in [(3.0, 0.5, 0.0), (1.0, 1.0, 1.0)] {
        cr.set_source_rgba(c, c, c, alpha);
        cr.set_line_width(width);
        let gap = 5.0;
        for (a, b) in [
            ((cx - r, cy), (cx - gap, cy)),
            ((cx + gap, cy), (cx + r, cy)),
            ((cx, cy - r), (cx, cy - gap)),
            ((cx, cy + gap), (cx, cy + r)),
        ] {
            cr.move_to(a.0, a.1);
            cr.line_to(b.0, b.1);
            let _ = cr.stroke();
        }
    }
    for (width, alpha, c) in [(4.0, 0.55, 0.0), (1.5, 1.0, 1.0)] {
        cr.set_source_rgba(c, c, c, alpha);
        cr.set_line_width(width);
        cr.new_sub_path();
        cr.arc(cx, cy, r, 0.0, 2.0 * PI);
        let _ = cr.stroke();
    }
}

/// Centro de la lupa: a la izquierda/arriba del cursor; se da la vuelta cerca
/// de los bordes y nunca sale del lienzo.
fn loupe_center(cursor: (f64, f64), (w, h): (f64, f64)) -> (f64, f64) {
    let r = LOUPE_RADIUS;
    let mut cx = cursor.0 - r - 28.0;
    let mut cy = cursor.1 - r - 28.0;
    if cx < r + 4.0 {
        cx = cursor.0 + r + 28.0;
    }
    if cy < r + 4.0 {
        cy = cursor.1 + r + 28.0;
    }
    (
        cx.clamp(r + 4.0, (w - r - 4.0).max(r + 4.0)),
        cy.clamp(r + 4.0, (h - r - 4.0).max(r + 4.0)),
    )
}

/// Caja entera (px, redondeada hacia fuera y recortada al lienzo) que cubre
/// la lupa con su borde y su contorno: `(x0, y0, x1, y1)`.
fn loupe_extent(cursor: (f64, f64), (w, h): (f64, f64)) -> (f64, f64, f64, f64) {
    let (cx, cy) = loupe_center(cursor, (w, h));
    let reach = LOUPE_RADIUS + 3.0;
    (
        (cx - reach).floor().max(0.0),
        (cy - reach).floor().max(0.0),
        (cx + reach).ceil().min(w.max(0.0)),
        (cy + reach).ceil().min(h.max(0.0)),
    )
}

/// Cursor de ratón según la herramienta.
pub fn cursor_name(tool: Tool, space_down: bool) -> &'static str {
    if space_down {
        "grab"
    } else if tool.places_points() {
        "crosshair"
    } else if tool == Tool::Select {
        "default"
    } else {
        "pointer"
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn loupe_box_contains_the_loupe_for_any_cursor() {
        for (w, h) in [(800.0, 600.0), (200.0, 150.0), (130.0, 130.0)] {
            for ix in 0..=20 {
                for iy in 0..=20 {
                    let cursor = (w * ix as f64 / 20.0, h * iy as f64 / 20.0);
                    let (cx, cy) = loupe_center(cursor, (w, h));
                    let (x0, y0, x1, y1) = loupe_extent(cursor, (w, h));
                    // Contiene el disco y su contorno (radio + 2 px), salvo
                    // lo que el propio lienzo ya recorta.
                    let r = LOUPE_RADIUS + 2.0;
                    assert!(x0 <= (cx - r).max(0.0), "{cursor:?} {w}x{h}");
                    assert!(y0 <= (cy - r).max(0.0), "{cursor:?} {w}x{h}");
                    assert!(x1 >= (cx + r).min(w), "{cursor:?} {w}x{h}");
                    assert!(y1 >= (cy + r).min(h), "{cursor:?} {w}x{h}");
                    assert!(x0 >= 0.0 && y0 >= 0.0 && x1 <= w && y1 <= h);
                }
            }
        }
    }

    /// Imagen de prueba `w`×`h` con un color distinto por píxel.
    fn raster(w: i32, h: i32, opaque: bool) -> Raster {
        let format = if opaque {
            cairo::Format::Rgb24
        } else {
            cairo::Format::ARgb32
        };
        let mut surface = cairo::ImageSurface::create(format, w, h).unwrap();
        let stride = surface.stride() as usize;
        {
            let mut data = surface.data().unwrap();
            for y in 0..h as usize {
                for x in 0..w as usize {
                    let i = y * stride + x * 4;
                    // Premultiplicado: con alfa 128 cada canal ≤ 128.
                    let a: u8 = if opaque || (x + y) % 2 == 0 { 255 } else { 128 };
                    let k = a as usize;
                    let px = u32::from_be_bytes([
                        a,
                        ((x * 37) % (k + 1)) as u8,
                        ((y * 59) % (k + 1)) as u8,
                        ((x * y + 11) % (k + 1)) as u8,
                    ]);
                    data[i..i + 4].copy_from_slice(&px.to_ne_bytes());
                }
            }
        }
        surface.mark_dirty();
        Raster {
            id: ImageId::from_raw(1),
            surface,
            opaque,
        }
    }

    const W: i32 = 96;
    const H: i32 = 64;

    /// Pinta la escena (y la lupa) en una superficie nueva.
    fn render(r: &Raster, view: &View, cursor: Option<(f64, f64)>) -> Vec<u8> {
        let mut out = cairo::ImageSurface::create(cairo::Format::ARgb32, W, H).unwrap();
        {
            let cr = cairo::Context::new(&out).unwrap();
            let size = (r.surface.width() as f64, r.surface.height() as f64);
            let canvas = (0.0, 0.0, W as f64, H as f64);
            draw_scene(&cr, Some(r), view, size, canvas, scene_filter(view.zoom));
            if let Some(c) = cursor {
                draw_loupe(&cr, Some(r), view, size, c, (W as f64, H as f64));
            }
        }
        let data = out.data().unwrap().to_vec();
        data
    }

    fn views() -> Vec<View> {
        let mut v = Vec::new();
        for zoom in [0.37, 1.0, 2.9, 3.0, 7.25] {
            for (ox, oy) in [(0.0, 0.0), (10.5, -3.25), (-17.3, 20.7)] {
                v.push(View {
                    zoom,
                    offset_x: ox,
                    offset_y: oy,
                });
            }
        }
        v
    }

    /// Todo el lienzo queda opaco: el fondo se pinta siempre y la imagen con
    /// transparencia va sobre el tablero.
    #[test]
    fn scene_is_fully_opaque() {
        for opaque in [true, false] {
            let r = raster(40, 30, opaque);
            for view in views() {
                let data = render(&r, &view, Some((30.0, 30.0)));
                let (pixels, _) = data.as_chunks::<4>();
                for (i, px) in pixels.iter().enumerate() {
                    let a = u32::from_ne_bytes(*px) >> 24;
                    assert_eq!(a, 255, "píxel {i} transparente; opaca={opaque} {view:?}");
                }
            }
        }
    }

    /// Con el zoom máximo y la vista muy desplazada (coordenadas de pantalla
    /// de la imagen muy por encima de 32767) se ve el píxel correcto.
    #[test]
    fn huge_zoom_and_offset_paint_the_right_pixel() {
        let r = raster(9000, 4, true);
        let zoom = crate::view::MAX_ZOOM;
        // El píxel (8500, 2) de la imagen cae en el centro del lienzo.
        let (px, py) = (8500.0, 2.0);
        let view = View {
            zoom,
            offset_x: W as f64 / 2.0 - (px + 0.5) * zoom,
            offset_y: H as f64 / 2.0 - (py + 0.5) * zoom,
        };
        let data = render(&r, &view, None);
        // Mismo color que genera `raster` para (8500, 2), opaco.
        let expected = u32::from_be_bytes([
            255,
            ((8500 * 37) % 256) as u8,
            (2 * 59) as u8,
            ((8500 * 2 + 11) % 256) as u8,
        ])
        .to_ne_bytes();
        let i = (H as usize / 2) * (W as usize * 4) + (W as usize / 2) * 4;
        assert_eq!(&data[i..i + 4], &expected[..]);
    }
}
