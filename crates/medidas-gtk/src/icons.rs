//! Iconos dibujados con cairo (herramientas y botones): no dependen del tema
//! de iconos del sistema (que en Windows puede faltar) y cuestan casi nada.

use std::f64::consts::PI;

use gtk::prelude::*;
use gtk::{cairo, gdk};
use medidas_core::ToolKind;

use crate::state::Tool;

/// Botón-icono de 20x20 que se pinta con el color de texto del tema.
pub fn tool_icon(tool: Tool) -> gtk::DrawingArea {
    let area = gtk::DrawingArea::new();
    area.set_content_width(20);
    area.set_content_height(20);
    area.set_draw_func(move |area, cr, w, h| {
        let c = area.color();
        draw(cr, tool, w as f64, h as f64, &c);
    });
    area
}

/// Iconos de los botones de la interfaz.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum Icon {
    Open,
    Import,
    Undo,
    Redo,
    Close,
    Rename,
    Trash,
    Menu,
    Down,
    Up,
    Compare,
}

/// Icono de 16x16 para poner como hijo de un botón.
pub fn icon(icon: Icon) -> gtk::DrawingArea {
    let area = gtk::DrawingArea::new();
    area.set_content_width(16);
    area.set_content_height(16);
    area.set_halign(gtk::Align::Center);
    area.set_valign(gtk::Align::Center);
    area.set_draw_func(move |area, cr, w, h| {
        let c = area.color();
        draw_icon(cr, icon, w as f64, h as f64, &c);
    });
    area
}

/// Botón plano con icono dibujado y texto de ayuda.
pub fn icon_button(kind: Icon, tooltip: &str) -> gtk::Button {
    let b = gtk::Button::new();
    b.set_child(Some(&icon(kind)));
    b.set_tooltip_text(Some(tooltip));
    b.set_focus_on_click(false);
    b
}

/// Prepara el contexto: escala a una rejilla de `grid` unidades, color de
/// texto del tema y trazo redondeado.
fn setup(cr: &cairo::Context, grid: f64, w: f64, h: f64, c: &gdk::RGBA, width: f64) {
    let s = w.min(h) / grid;
    cr.translate((w - grid * s) / 2.0, (h - grid * s) / 2.0);
    cr.scale(s, s);
    cr.set_source_rgba(
        c.red() as f64,
        c.green() as f64,
        c.blue() as f64,
        c.alpha() as f64,
    );
    cr.set_line_width(width);
    cr.set_line_cap(cairo::LineCap::Round);
    cr.set_line_join(cairo::LineJoin::Round);
}

fn polyline(cr: &cairo::Context, pts: &[(f64, f64)]) {
    cr.move_to(pts[0].0, pts[0].1);
    for p in &pts[1..] {
        cr.line_to(p.0, p.1);
    }
    let _ = cr.stroke();
}

fn draw_icon(cr: &cairo::Context, icon: Icon, w: f64, h: f64, c: &gdk::RGBA) {
    setup(cr, 16.0, w, h, c, 1.4);
    let line = |pts: &[(f64, f64)]| polyline(cr, pts);
    match icon {
        Icon::Open => {
            // Carpeta.
            line(&[
                (1.5, 13.0),
                (1.5, 3.0),
                (6.0, 3.0),
                (7.5, 4.5),
                (14.5, 4.5),
                (14.5, 13.0),
                (1.5, 13.0),
            ]);
            line(&[(1.5, 7.0), (14.5, 7.0)]);
        }
        Icon::Import => {
            // Imagen: marco, sol y montaña.
            cr.rectangle(1.5, 2.5, 13.0, 11.0);
            let _ = cr.stroke();
            line(&[
                (2.0, 12.5),
                (6.0, 8.0),
                (9.0, 11.0),
                (11.0, 9.0),
                (14.0, 12.0),
            ]);
            cr.new_sub_path();
            cr.arc(11.0, 5.5, 1.3, 0.0, 2.0 * PI);
            let _ = cr.fill();
        }
        Icon::Undo | Icon::Redo => {
            if icon == Icon::Redo {
                cr.translate(16.0, 0.0);
                cr.scale(-1.0, 1.0);
            }
            // Flecha curva hacia la izquierda.
            cr.new_sub_path();
            cr.arc(8.5, 9.0, 5.0, -PI / 2.0, PI / 2.0);
            let _ = cr.stroke();
            line(&[(8.5, 14.0), (5.0, 14.0)]);
            line(&[(8.5, 4.0), (2.5, 4.0)]);
            line(&[(5.0, 1.5), (2.5, 4.0), (5.0, 6.5)]);
        }
        Icon::Close => {
            line(&[(4.0, 4.0), (12.0, 12.0)]);
            line(&[(12.0, 4.0), (4.0, 12.0)]);
        }
        Icon::Rename => {
            // Lápiz.
            line(&[
                (3.0, 13.0),
                (3.5, 10.5),
                (11.0, 3.0),
                (13.0, 5.0),
                (5.5, 12.5),
                (3.0, 13.0),
            ]);
            line(&[(9.5, 4.5), (11.5, 6.5)]);
        }
        Icon::Trash => {
            line(&[(2.5, 4.0), (13.5, 4.0)]);
            line(&[(6.0, 4.0), (6.5, 2.0), (9.5, 2.0), (10.0, 4.0)]);
            line(&[(3.5, 4.0), (4.5, 14.0), (11.5, 14.0), (12.5, 4.0)]);
            line(&[(6.5, 6.5), (6.8, 11.5)]);
            line(&[(9.5, 6.5), (9.2, 11.5)]);
        }
        Icon::Menu | Icon::Down => {
            // Flecha hacia abajo.
            line(&[(4.0, 6.0), (8.0, 10.0), (12.0, 6.0)]);
        }
        Icon::Up => {
            line(&[(4.0, 10.0), (8.0, 6.0), (12.0, 10.0)]);
        }
        Icon::Compare => {
            // Tres personajes de distinta altura sobre el suelo común.
            line(&[(1.0, 14.0), (15.0, 14.0)]);
            for (x, top) in [(2.5, 7.0), (6.5, 2.5), (10.5, 9.0)] {
                cr.rectangle(x, top, 3.0, 14.0 - top);
                let _ = cr.stroke();
            }
        }
    }
}

fn draw(cr: &cairo::Context, tool: Tool, w: f64, h: f64, c: &gdk::RGBA) {
    setup(cr, 20.0, w, h, c, 1.6);
    let line = |pts: &[(f64, f64)]| {
        cr.move_to(pts[0].0, pts[0].1);
        for p in &pts[1..] {
            cr.line_to(p.0, p.1);
        }
        let _ = cr.stroke();
    };
    let dot = |x: f64, y: f64| {
        cr.new_sub_path();
        cr.arc(x, y, 1.9, 0.0, 2.0 * PI);
        let _ = cr.fill();
    };
    match tool {
        Tool::Select => {
            let pts = [
                (5.0, 2.5),
                (5.0, 16.5),
                (8.5, 13.0),
                (11.0, 18.0),
                (13.0, 17.0),
                (10.5, 12.0),
                (15.0, 12.0),
                (5.0, 2.5),
            ];
            line(&pts);
        }
        Tool::Calibrate => {
            cr.rectangle(2.0, 6.5, 16.0, 7.0);
            let _ = cr.stroke();
            for x in [5.5, 8.5, 11.5, 14.5] {
                line(&[(x, 6.5), (x, 10.0)]);
            }
        }
        Tool::Guide => {
            line(&[(2.0, 12.0), (18.0, 12.0)]);
            line(&[(8.0, 3.0), (8.0, 17.0)]);
            dot(8.0, 12.0);
        }
        Tool::Measure(ToolKind::Distance) => {
            line(&[(3.5, 15.5), (16.5, 4.5)]);
            dot(3.5, 15.5);
            dot(16.5, 4.5);
        }
        Tool::Measure(ToolKind::Polyline) => {
            line(&[(2.5, 15.0), (7.0, 6.0), (12.0, 13.5), (17.5, 4.5)]);
            for (x, y) in [(2.5, 15.0), (7.0, 6.0), (12.0, 13.5), (17.5, 4.5)] {
                dot(x, y);
            }
        }
        Tool::Measure(ToolKind::Angle) => {
            line(&[(3.0, 16.0), (17.0, 16.0)]);
            line(&[(3.0, 16.0), (14.0, 4.5)]);
            cr.new_sub_path();
            cr.arc(3.0, 16.0, 8.0, -PI / 4.0 - 0.1, 0.0);
            let _ = cr.stroke();
        }
        Tool::Measure(ToolKind::Height) => {
            line(&[(10.0, 3.0), (10.0, 17.0)]);
            line(&[(6.0, 3.0), (14.0, 3.0)]);
            line(&[(6.0, 17.0), (14.0, 17.0)]);
        }
        Tool::Measure(ToolKind::Width) => {
            line(&[(3.0, 10.0), (17.0, 10.0)]);
            line(&[(3.0, 6.0), (3.0, 14.0)]);
            line(&[(17.0, 6.0), (17.0, 14.0)]);
        }
        Tool::Measure(ToolKind::Rectangle) => {
            cr.rectangle(3.5, 5.0, 13.0, 10.0);
            let _ = cr.stroke();
            dot(3.5, 5.0);
            dot(16.5, 15.0);
        }
        Tool::Measure(kind @ (ToolKind::Circle | ToolKind::Ellipse)) => {
            let _ = cr.save();
            cr.translate(10.0, 10.0);
            cr.scale(1.0, if kind == ToolKind::Circle { 1.0 } else { 0.7 });
            cr.new_sub_path();
            cr.arc(0.0, 0.0, 7.0, 0.0, 2.0 * PI);
            let _ = cr.restore();
            let _ = cr.stroke();
        }
        Tool::Measure(ToolKind::Division) => {
            line(&[(3.0, 10.0), (17.0, 10.0)]);
            for x in [3.0, 7.7, 12.3, 17.0] {
                line(&[(x, 7.0), (x, 13.0)]);
            }
        }
        Tool::Measure(ToolKind::HeadRuler) => {
            // Cabeza arriba y eje con marcas, una por cabeza.
            cr.new_sub_path();
            cr.arc(10.0, 4.6, 2.6, 0.0, 2.0 * PI);
            let _ = cr.stroke();
            line(&[(10.0, 7.2), (10.0, 17.5)]);
            for y in [7.2, 11.0, 14.5, 17.5] {
                line(&[(7.0, y), (13.0, y)]);
            }
        }
        Tool::Measure(ToolKind::Sheet) => {
            // Figura de palo: cabeza, tronco, brazos y piernas.
            cr.new_sub_path();
            cr.arc(10.0, 3.6, 2.0, 0.0, 2.0 * PI);
            let _ = cr.stroke();
            line(&[(10.0, 5.6), (10.0, 11.0)]);
            line(&[(4.0, 9.0), (6.5, 6.5), (13.5, 6.5), (16.0, 9.0)]);
            line(&[(6.5, 17.5), (10.0, 11.0), (13.5, 17.5)]);
        }
        Tool::Measure(ToolKind::Girth) => {
            let _ = cr.save();
            cr.translate(10.0, 10.0);
            cr.scale(1.0, 0.5);
            cr.new_sub_path();
            cr.arc(0.0, 0.0, 7.5, 0.0, 2.0 * PI);
            let _ = cr.restore();
            let _ = cr.stroke();
            // Su ancho, con topes en los bordes.
            line(&[(2.5, 10.0), (17.5, 10.0)]);
            line(&[(2.5, 7.5), (2.5, 12.5)]);
            line(&[(17.5, 7.5), (17.5, 12.5)]);
        }
        Tool::Measure(ToolKind::Ratio) => {
            dot(10.0, 4.5);
            line(&[(3.5, 10.0), (16.5, 10.0)]);
            dot(10.0, 15.5);
        }
    }
}
