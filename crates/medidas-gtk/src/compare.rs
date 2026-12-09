//! Ventana «Comparativa»: personajes lado a lado a la misma escala y la
//! lista para reordenarlos o quitarlos. Todo lo que no es GTK (textos y
//! disposición) está en `lineup.rs`.
//!
//! La ventana es secundaria, no modal, y se crea la primera vez que se abre
//! (RAM). Cerrarla la oculta. Se refresca desde [`Ui::refresh_with`] solo si
//! está visible; la lista de filas solo se reconstruye si cambian los ids
//! mostrados o su orden (o al abrir otro documento). Las closures guardan
//! `Ui` en débil: la ventana vive en `Ui::compare` y no la referencia.

use std::cell::RefCell;
use std::rc::Rc;

use gtk::prelude::*;
use gtk::{gdk, glib, graphene, pango};
use medidas_core::MeasurementId;

use crate::canvas::Canvas;
use crate::hit::Owner;
use crate::icons::{icon_button, Icon};
use crate::lineup::{self, Bar, Entry};
use crate::ui::Ui;

const REFERENCE: (f64, f64, f64) = (1.0, 0.62, 0.04);
const BAR: (f64, f64, f64) = (0.04, 0.52, 1.0);

/// Widgets de una fila de la lista (para actualizarlos en sitio).
struct RowWidgets {
    name: gtk::Label,
    height: gtk::Label,
    difference: gtk::Label,
    up: gtk::Button,
    down: gtk::Button,
}

pub struct CompareWindow {
    pub window: gtk::Window,
    pub stack: gtk::Stack,
    pub canvas: Canvas,
    pub list: gtk::ListBox,
    ids: RefCell<Vec<MeasurementId>>,
    rows: RefCell<Vec<RowWidgets>>,
    /// Igualan el ancho de las columnas de altura y de diferencia entre
    /// filas (cada fila es una caja aparte).
    columns: [gtk::SizeGroup; 2],
    /// Lo que pinta el dibujo (compartido con su closure de pintado, que no
    /// debe referirse a los widgets de la lista).
    entries: Rc<RefCell<Vec<Entry>>>,
}

fn dim_label(text: &str, chars: i32) -> gtk::Label {
    let l = gtk::Label::new(Some(text));
    l.set_xalign(0.0);
    l.set_ellipsize(pango::EllipsizeMode::End);
    l.set_width_chars(1);
    l.set_max_width_chars(chars);
    l
}

fn set_if_changed(label: &gtk::Label, text: &str) {
    if label.text() != text {
        label.set_text(text);
        label.set_tooltip_text(Some(text));
    }
}

impl CompareWindow {
    fn new(ui: &Rc<Ui>) -> Rc<Self> {
        let window = gtk::Window::new();
        window.set_title(Some("Comparativa"));
        window.set_default_size(720, 520);
        window.set_transient_for(Some(&ui.window));
        window.set_modal(false);
        window.set_destroy_with_parent(true);
        window.set_hide_on_close(true);
        // Al destruirse la principal, GTK destruye esta ventana pero no
        // suelta su enlace con ella mientras alguien la retenga (`Ui`): si
        // se liberase después, desconectaría señales de una principal ya
        // liberada. Se suelta aquí, con la principal aún viva.
        ui.window.connect_destroy(glib::clone!(
            #[weak]
            window,
            move |_| {
                window.set_transient_for(gtk::Window::NONE);
                window.destroy();
            }
        ));

        // Estado vacío.
        let empty = gtk::Box::new(gtk::Orientation::Vertical, 8);
        empty.set_halign(gtk::Align::Center);
        empty.set_valign(gtk::Align::Center);
        let big = gtk::Label::new(Some("Aún no hay personajes en la comparativa"));
        big.add_css_class("title-2");
        big.set_wrap(true);
        big.set_justify(gtk::Justification::Center);
        let sub = gtk::Label::new(Some(
            "Selecciona una altura, una regla de cabezas o una ficha y pulsa “Añadir a la comparativa”.",
        ));
        sub.add_css_class("dim-label");
        sub.set_wrap(true);
        sub.set_justify(gtk::Justification::Center);
        sub.set_max_width_chars(48);
        empty.append(&big);
        empty.append(&sub);

        // Dibujo y lista.
        let canvas = Canvas::new();
        canvas.set_size_request(200, 180);
        let entries: Rc<RefCell<Vec<Entry>>> = Rc::default();
        canvas.set_paint({
            let entries = entries.clone();
            let weak = canvas.downgrade();
            move |snap, w, h| {
                if let Some(canvas) = weak.upgrade() {
                    paint(&canvas, &entries.borrow(), snap, w, h);
                }
            }
        });
        let list = gtk::ListBox::new();
        list.set_selection_mode(gtk::SelectionMode::None);
        list.set_activate_on_single_click(false);
        list.add_css_class("boxed-list");
        // Los márgenes van en el `ScrolledWindow` (no en la lista): así la
        // lista se recorta en su borde y no pinta fuera de él.
        let scroll = gtk::ScrolledWindow::new();
        scroll.set_policy(gtk::PolicyType::Never, gtk::PolicyType::Automatic);
        scroll.set_propagate_natural_height(true);
        scroll.set_min_content_height(64);
        scroll.set_max_content_height(210);
        scroll.set_vexpand(false);
        scroll.set_overflow(gtk::Overflow::Hidden);
        scroll.set_margin_start(12);
        scroll.set_margin_end(12);
        scroll.set_margin_top(8);
        scroll.set_child(Some(&list));
        let footer = gtk::Label::new(Some(
            "La primera es la referencia. Doble clic en una fila para ir a su medida · Ctrl+Z deshace.",
        ));
        footer.add_css_class("dim-label");
        footer.set_xalign(0.0);
        footer.set_ellipsize(pango::EllipsizeMode::End);
        footer.set_margin_start(12);
        footer.set_margin_end(12);
        footer.set_margin_top(6);
        footer.set_margin_bottom(8);
        // El dibujo se lleva el espacio sobrante; el pie es lo último.
        canvas.set_vexpand(true);
        footer.set_vexpand(false);
        footer.set_valign(gtk::Align::End);
        let content = gtk::Box::new(gtk::Orientation::Vertical, 0);
        content.set_overflow(gtk::Overflow::Hidden);
        content.append(&canvas);
        content.append(&gtk::Separator::new(gtk::Orientation::Horizontal));
        content.append(&scroll);
        content.append(&footer);

        let stack = gtk::Stack::new();
        stack.add_named(&empty, Some("empty"));
        stack.add_named(&content, Some("content"));
        window.set_child(Some(&stack));

        // Teclado: deshacer y rehacer sobre el mismo editor, Esc y Ctrl+L
        // ocultan la ventana.
        let keys = gtk::EventControllerKey::new();
        keys.connect_key_pressed(glib::clone!(
            #[weak]
            ui,
            #[weak]
            window,
            #[upgrade_or]
            glib::Propagation::Proceed,
            move |_, key, _, mods| {
                use glib::Propagation::{Proceed, Stop};
                let ctrl = mods.contains(gdk::ModifierType::CONTROL_MASK);
                let shift = mods.contains(gdk::ModifierType::SHIFT_MASK);
                match key.to_lower() {
                    gdk::Key::Escape => window.close(),
                    gdk::Key::l if ctrl => window.close(),
                    gdk::Key::z if ctrl && shift => ui.redo(),
                    gdk::Key::z if ctrl => ui.undo(),
                    gdk::Key::y if ctrl => ui.redo(),
                    _ => return Proceed,
                }
                Stop
            }
        ));
        window.add_controller(keys);

        let this = Rc::new(Self {
            window,
            stack,
            canvas,
            list,
            ids: RefCell::default(),
            rows: RefCell::default(),
            columns: [
                gtk::SizeGroup::new(gtk::SizeGroupMode::Horizontal),
                gtk::SizeGroup::new(gtk::SizeGroupMode::Horizontal),
            ],
            entries,
        });
        this.list.connect_row_activated(glib::clone!(
            #[weak]
            ui,
            #[weak(rename_to = win)]
            this,
            move |_, row| {
                let id = win.ids.borrow().get(row.index() as usize).copied();
                let Some(id) = id else { return };
                // Aplazado: cambiar de imagen refresca todo.
                let ui = Rc::downgrade(&ui);
                glib::idle_add_local_once(move || {
                    if let Some(ui) = ui.upgrade() {
                        ui.go_to_measurement(id);
                    }
                });
            }
        ));
        this
    }

    /// Pone la ventana al día. `rebuild` fuerza a reconstruir la lista.
    fn update(&self, ui: &Rc<Ui>, rebuild: bool) {
        let (entries, ids) = {
            let st = ui.state.borrow();
            let doc = st.editor.document();
            let cmp = doc.compare();
            (lineup::entries(doc, &cmp), doc.lineup().to_vec())
        };
        self.stack
            .set_visible_child_name(if ids.is_empty() { "empty" } else { "content" });
        if rebuild || *self.ids.borrow() != ids {
            let mut rows = self.rows.borrow_mut();
            while let Some(child) = self.list.first_child() {
                self.list.remove(&child);
            }
            rows.clear();
            for id in &ids {
                let (row, widgets) = build_row(ui, *id, &self.columns);
                self.list.append(&row);
                rows.push(widgets);
            }
            *self.ids.borrow_mut() = ids;
        }
        let rows = self.rows.borrow();
        let last = rows.len().saturating_sub(1);
        for (i, (row, e)) in rows.iter().zip(&entries).enumerate() {
            set_if_changed(&row.name, &e.name);
            set_if_changed(&row.height, &e.height);
            set_if_changed(&row.difference, &e.difference);
            for l in [&row.name, &row.height, &row.difference] {
                if e.error && !l.has_css_class("dim-label") {
                    l.add_css_class("dim-label");
                } else if !e.error && l.has_css_class("dim-label") {
                    l.remove_css_class("dim-label");
                }
            }
            row.up.set_sensitive(i > 0);
            row.down.set_sensitive(i < last);
        }
        *self.entries.borrow_mut() = entries;
        self.canvas.queue_draw();
    }
}

fn build_row(
    ui: &Rc<Ui>,
    id: MeasurementId,
    columns: &[gtk::SizeGroup; 2],
) -> (gtk::Box, RowWidgets) {
    let row = gtk::Box::new(gtk::Orientation::Horizontal, 8);
    row.set_margin_start(10);
    row.set_margin_end(6);
    row.set_margin_top(4);
    row.set_margin_bottom(4);
    // `width_chars` es el ancho mínimo con elipsis: el nombre, lo más
    // importante, conserva uno legible y son altura y diferencia las que
    // ceden primero (su ancho natural sigue siendo el del texto).
    let name = dim_label("", 40);
    name.set_width_chars(12);
    name.set_hexpand(true);
    let height = dim_label("", 18);
    height.set_width_chars(8);
    let difference = dim_label("", 30);
    difference.set_width_chars(10);
    columns[0].add_widget(&height);
    columns[1].add_widget(&difference);
    row.append(&name);
    row.append(&height);
    row.append(&difference);

    let up = icon_button(Icon::Up, "Subir (la primera es la referencia)");
    let down = icon_button(Icon::Down, "Bajar");
    let remove = icon_button(Icon::Close, "Quitar de la comparativa");
    for b in [&up, &down, &remove] {
        b.add_css_class("flat");
        b.set_valign(gtk::Align::Center);
        row.append(b);
    }
    for (button, delta) in [(&up, -1_i64), (&down, 1)] {
        button.connect_clicked(glib::clone!(
            #[weak]
            ui,
            move |_| {
                // Tras mover, la lista se reconstruye y el segundo clic de
                // un doble clic cae en el botón de la entrada que ocupa
                // ahora ese sitio: se ignora.
                if ui.accept_row_action() {
                    ui.move_lineup_entry(id, delta);
                }
            }
        ));
    }
    remove.connect_clicked(glib::clone!(
        #[weak]
        ui,
        move |_| {
            // Tras quitar, la fila de debajo sube bajo el puntero: el
            // segundo clic de un doble clic la quitaría también.
            if ui.accept_row_action() {
                ui.remove_lineup_entry(id);
            }
        }
    ));
    (
        row,
        RowWidgets {
            name,
            height,
            difference,
            up,
            down,
        },
    )
}

impl Ui {
    /// Abre la ventana de comparativa o la trae al frente.
    pub fn show_compare(self: &Rc<Self>) {
        let existing = self.compare.borrow().clone();
        let win = existing.unwrap_or_else(|| {
            let win = CompareWindow::new(self);
            *self.compare.borrow_mut() = Some(win.clone());
            win
        });
        win.window.present();
        win.update(self, true);
    }

    /// Refresco desde [`Ui::refresh_with`] y durante un arrastre: nada si la
    /// ventana no existe o está oculta (al mostrarse se actualiza entera).
    pub fn update_compare(self: &Rc<Self>, rebuild: bool) {
        let win = self.compare.borrow().clone();
        if let Some(win) = win.filter(|w| w.window.is_visible()) {
            win.update(self, rebuild);
        }
    }

    /// Botón del inspector: añade o quita de la comparativa la medida
    /// seleccionada.
    pub fn toggle_selected_in_lineup(self: &Rc<Self>) {
        let outcome = {
            let mut st = self.state.borrow_mut();
            let Some(Owner::Measurement(id)) = st.selection else {
                return;
            };
            if st.editor.document().lineup().contains(&id) {
                st.editor
                    .remove_from_lineup(id)
                    .map(|_| "Quitada de la comparativa")
            } else {
                st.editor
                    .add_to_lineup(id)
                    .map(|_| "Añadida a la comparativa")
            }
        };
        match outcome {
            Ok(message) => self.toast_undo(message),
            Err(e) => self.toast(&format!("No se pudo cambiar la comparativa: {e}")),
        }
        self.refresh();
    }

    fn move_lineup_entry(self: &Rc<Self>, id: MeasurementId, delta: i64) {
        let result = {
            let mut st = self.state.borrow_mut();
            let from = st.editor.document().lineup().iter().position(|&e| e == id);
            match from {
                Some(from) => {
                    let to = (from as i64 + delta).max(0) as usize;
                    st.editor.move_in_lineup(id, to)
                }
                None => Ok(()),
            }
        };
        if let Err(e) = result {
            self.toast(&format!("No se pudo mover: {e}"));
        }
        // Aplazado: la fila del botón cambia de sitio.
        self.refresh_later();
    }

    fn remove_lineup_entry(self: &Rc<Self>, id: MeasurementId) {
        let in_lineup = self.state.borrow().editor.document().lineup().contains(&id);
        if in_lineup {
            let result = self.state.borrow_mut().editor.remove_from_lineup(id);
            if let Err(e) = result {
                self.toast(&format!("No se pudo quitar: {e}"));
            }
        }
        // Aplazado: el refresco quita esta misma fila.
        self.refresh_later();
    }

    /// Lleva la ventana principal a la imagen de la medida y la selecciona.
    fn go_to_measurement(self: &Rc<Self>, id: MeasurementId) {
        let image = self
            .state
            .borrow()
            .editor
            .document()
            .find_measurement(id)
            .map(|(img, _)| img.id());
        let Some(image) = image else { return };
        self.set_active(image);
        self.select(Some(Owner::Measurement(id)));
        self.window.present();
    }
}

// ----- Pintado -----

fn luminance(c: &gdk::RGBA) -> f32 {
    0.2126 * c.red() + 0.7152 * c.green() + 0.0722 * c.blue()
}

/// Toda la escena en un único nodo cairo con los límites enteros del
/// widget (fondo opaco incluido), y los rótulos encima como texto.
fn paint(canvas: &Canvas, entries: &[Entry], snap: &gtk::Snapshot, w: f64, h: f64) {
    let text = canvas.color();
    let dark = luminance(&text) > 0.5;
    let bg = if dark { 0.13 } else { 0.97 };
    let bounds = graphene::Rect::new(0.0, 0.0, w as f32, h as f32);
    let bars: Vec<Bar> = entries
        .iter()
        .map(|e| Bar {
            height: e.value,
            head: e.head,
        })
        .collect();
    let geo = lineup::layout(w, h, &bars);
    let tint = |c: (f64, f64, f64), a: f64| (c.0, c.1, c.2, a);

    snap.push_clip(&bounds);
    {
        let cr = snap.append_cairo(&bounds);
        cr.set_source_rgb(bg, bg, bg);
        cr.rectangle(0.0, 0.0, w, h);
        let _ = cr.fill();
        // Suelo común.
        cr.set_source_rgba(
            text.red() as f64,
            text.green() as f64,
            text.blue() as f64,
            0.5,
        );
        cr.set_line_width(1.0);
        let y = geo.floor_y.round() + 0.5;
        cr.move_to(geo.floor_x.0, y);
        cr.line_to(geo.floor_x.1, y);
        let _ = cr.stroke();
        // Altura de la referencia: línea fina discontinua tras las barras.
        if let Some(ry) = geo.reference_y {
            let (r, g, b, a) = tint(REFERENCE, 0.55);
            cr.set_source_rgba(r, g, b, a);
            cr.set_line_width(1.0);
            cr.set_dash(&[5.0, 4.0], 0.0);
            let y = ry.round() + 0.5;
            cr.move_to(geo.floor_x.0, y);
            cr.line_to(geo.floor_x.1, y);
            let _ = cr.stroke();
            cr.set_dash(&[], 0.0);
        }
        for (i, col) in geo.columns.iter().enumerate() {
            let hue = if i == 0 { REFERENCE } else { BAR };
            let height = geo.floor_y - col.top;
            if col.missing {
                let (r, g, b, a) = (
                    text.red() as f64,
                    text.green() as f64,
                    text.blue() as f64,
                    0.5,
                );
                cr.set_source_rgba(r, g, b, a);
                cr.set_dash(&[4.0, 3.0], 0.0);
                cr.rectangle(
                    col.bar_x + 0.5,
                    col.top + 0.5,
                    col.bar_width - 1.0,
                    height - 1.0,
                );
                let _ = cr.stroke();
                cr.set_dash(&[], 0.0);
                continue;
            }
            let (r, g, b, a) = tint(hue, 0.4);
            cr.set_source_rgba(r, g, b, a);
            cr.rectangle(col.bar_x, col.top, col.bar_width, height);
            let _ = cr.fill();
            if let Some(head_bottom) = col.head_bottom {
                // La cabeza, el tramo superior, con más cuerpo de color.
                let (r, g, b, a) = tint(hue, 0.85);
                cr.set_source_rgba(r, g, b, a);
                cr.rectangle(col.bar_x, col.top, col.bar_width, head_bottom - col.top);
                let _ = cr.fill();
            }
            let (r, g, b, a) = tint(hue, 1.0);
            cr.set_source_rgba(r, g, b, a);
            cr.set_line_width(1.5);
            cr.rectangle(col.bar_x, col.top, col.bar_width, height);
            let _ = cr.stroke();
        }
    }
    // Rótulos: nombre bajo el suelo (negrita en la referencia) y altura
    // encima de la barra; recortados con «…» al ancho de su hueco.
    for (i, (col, e)) in geo.columns.iter().zip(entries).enumerate() {
        let width = (col.label_width - 4.0).max(1.0);
        let put = |s: &str, bold: bool, dim: bool, bottom_at: Option<f64>, top_at: f64| {
            let layout = canvas.create_pango_layout(Some(s));
            layout.set_width((width * pango::SCALE as f64) as i32);
            layout.set_ellipsize(pango::EllipsizeMode::End);
            layout.set_alignment(pango::Alignment::Center);
            if bold {
                let attrs = pango::AttrList::new();
                attrs.insert(pango::AttrInt::new_weight(pango::Weight::Bold));
                layout.set_attributes(Some(&attrs));
            }
            let (_, th) = layout.pixel_size();
            let y = bottom_at.map_or(top_at, |b| b - th as f64);
            let mut color = text;
            if dim {
                color.set_alpha(0.6);
            }
            snap.save();
            snap.translate(&graphene::Point::new(
                (col.slot_x + (col.slot_width - width) / 2.0) as f32,
                y as f32,
            ));
            snap.append_layout(&layout, &color);
            snap.restore();
        };
        put(&e.name, i == 0, e.error, None, geo.name_top);
        let value = if col.missing { "?" } else { &e.height };
        put(value, false, e.error, Some(col.value_bottom), 0.0);
    }
    snap.pop();
}
