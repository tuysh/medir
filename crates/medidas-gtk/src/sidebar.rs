//! Barra lateral izquierda: lista de imágenes del documento (solo nombres,
//! sin miniaturas para no gastar memoria).

use std::cell::RefCell;
use std::rc::Rc;

use gtk::glib;
use gtk::prelude::*;
use medidas_core::ImageId;

use crate::icons::{icon, icon_button, Icon};
use crate::ui::Ui;

pub struct Sidebar {
    pub root: gtk::Box,
    pub list: gtk::ListBox,
    /// Ids de las filas mostradas, en orden.
    pub ids: RefCell<Vec<ImageId>>,
}

impl Sidebar {
    pub fn new() -> Self {
        let root = gtk::Box::new(gtk::Orientation::Vertical, 0);
        root.set_width_request(210);
        let title = gtk::Label::new(Some("Imágenes"));
        title.add_css_class("heading");
        title.set_xalign(0.0);
        title.set_margin_start(12);
        title.set_margin_top(10);
        title.set_margin_bottom(6);
        root.append(&title);

        let list = gtk::ListBox::new();
        list.set_selection_mode(gtk::SelectionMode::Single);
        list.add_css_class("navigation-sidebar");
        let scroll = gtk::ScrolledWindow::new();
        scroll.set_vexpand(true);
        scroll.set_policy(gtk::PolicyType::Never, gtk::PolicyType::Automatic);
        scroll.set_child(Some(&list));
        root.append(&scroll);

        let import = gtk::Button::with_label("Añadir imagen…");
        import.add_css_class("flat");
        import.set_margin_top(4);
        import.set_margin_bottom(8);
        import.set_margin_start(8);
        import.set_margin_end(8);
        import.set_tooltip_text(Some("Importar imagen (Ctrl+I)"));
        import.set_action_name(Some("win.import"));
        root.append(&import);
        root.add_css_class("sidebar-pane");

        Self {
            root,
            list,
            ids: RefCell::new(Vec::new()),
        }
    }
}

pub fn connect(ui: &Rc<Ui>) {
    ui.sidebar.list.connect_row_selected(glib::clone!(
        #[weak]
        ui,
        move |_, row| {
            if ui.updating.get() {
                return;
            }
            let Some(row) = row else { return };
            let id = ui.sidebar.ids.borrow().get(row.index() as usize).copied();
            let Some(id) = id else { return };
            // Se aplaza: cambiar de imagen refresca la interfaz y no debe
            // hacerse mientras la `ListBox` procesa el clic en su fila.
            let ui = Rc::downgrade(&ui);
            glib::idle_add_local_once(move || {
                if let Some(ui) = ui.upgrade() {
                    ui.set_active(id);
                }
            });
        }
    ));
}

/// Etiqueta con el nombre dentro de una fila de la lista.
fn row_label(list: &gtk::ListBox, index: usize) -> Option<gtk::Label> {
    list.row_at_index(index as i32)?
        .child()?
        .first_child()?
        .downcast()
        .ok()
}

impl Ui {
    /// Pone la lista al día. Solo se reconstruye si cambian las imágenes o
    /// su orden (o si `rebuild`); si no, se actualizan los nombres en sitio.
    pub fn update_sidebar(self: &Rc<Self>, rebuild: bool) {
        let list = &self.sidebar.list;
        self.updating.set(true);
        let same = !rebuild && {
            let st = self.state.borrow();
            let images = st.editor.document().images();
            let same = self
                .sidebar
                .ids
                .borrow()
                .iter()
                .copied()
                .eq(images.iter().map(|i| i.id()));
            if same {
                for (i, img) in images.iter().enumerate() {
                    if let Some(label) = row_label(list, i) {
                        if label.text() != img.name() {
                            label.set_text(img.name());
                            label.set_tooltip_text(Some(img.name()));
                        }
                    }
                }
            }
            same
        };
        if !same {
            while let Some(child) = list.first_child() {
                list.remove(&child);
            }
            let rows: Vec<(ImageId, String)> = {
                let st = self.state.borrow();
                st.editor
                    .document()
                    .images()
                    .iter()
                    .map(|i| (i.id(), i.name().to_owned()))
                    .collect()
            };
            for (id, name) in &rows {
                list.append(&self.image_row(*id, name));
            }
            *self.sidebar.ids.borrow_mut() = rows.into_iter().map(|(id, _)| id).collect();
        }
        let active = self.state.borrow().active;
        let index = active.and_then(|a| self.sidebar.ids.borrow().iter().position(|i| *i == a));
        match index.and_then(|i| list.row_at_index(i as i32)) {
            Some(row) if !row.is_selected() => list.select_row(Some(&row)),
            Some(_) => {}
            None => list.unselect_all(),
        }
        self.updating.set(false);
    }

    fn image_row(self: &Rc<Self>, id: ImageId, name: &str) -> gtk::Box {
        let row = gtk::Box::new(gtk::Orientation::Horizontal, 2);
        let label = gtk::Label::new(Some(name));
        label.set_xalign(0.0);
        label.set_hexpand(true);
        label.set_ellipsize(gtk::pango::EllipsizeMode::End);
        label.set_tooltip_text(Some(name));
        row.append(&label);

        // Renombrar: popover con un campo de texto (se rellena al abrirlo,
        // con el nombre de ese momento).
        let entry = gtk::Entry::new();
        entry.set_width_chars(22);
        let popover = gtk::Popover::new();
        popover.set_child(Some(&entry));
        let rename = gtk::MenuButton::new();
        rename.set_child(Some(&icon(Icon::Rename)));
        rename.set_tooltip_text(Some("Renombrar imagen"));
        rename.add_css_class("flat");
        rename.set_focus_on_click(false);
        rename.set_popover(Some(&popover));
        entry.connect_activate(glib::clone!(
            #[weak(rename_to = ui)]
            self,
            #[weak]
            popover,
            move |e| {
                popover.popdown();
                let result = ui
                    .state
                    .borrow_mut()
                    .editor
                    .rename_image(id, e.text().as_str());
                if let Err(err) = result {
                    ui.toast(&format!("No se pudo renombrar: {err}"));
                }
                ui.refresh_later();
            }
        ));
        popover.connect_show(glib::clone!(
            #[weak(rename_to = ui)]
            self,
            #[weak]
            entry,
            move |_| {
                let name = ui
                    .state
                    .borrow()
                    .editor
                    .document()
                    .image(id)
                    .map(|i| i.name().to_owned());
                if let Some(name) = name {
                    entry.set_text(&name);
                }
                entry.grab_focus();
            }
        ));
        // Al cerrarse, el foco vuelve al lienzo: si se queda en el campo de
        // un popover oculto, GTK puede retenerlo (ver `calibrate`).
        popover.connect_closed(glib::clone!(
            #[weak(rename_to = ui)]
            self,
            move |_| {
                ui.canvas.grab_focus();
            }
        ));
        row.append(&rename);

        let remove = icon_button(Icon::Close, "Quitar imagen del documento");
        remove.add_css_class("flat");
        remove.connect_clicked(glib::clone!(
            #[weak(rename_to = ui)]
            self,
            move |_| {
                let exists = ui.state.borrow().editor.document().image(id).is_some();
                // Ya quitada (segundo clic antes del refresco): no se
                // sustituye el aviso con «Deshacer» por un error.
                if !exists || !ui.accept_row_removal() {
                    return;
                }
                let removed = ui.state.borrow_mut().editor.remove_image(id);
                match removed {
                    Ok(()) => ui.toast_undo("Imagen quitada"),
                    Err(e) => ui.toast(&format!("No se pudo quitar: {e}")),
                }
                // Aplazado: el refresco quita esta misma fila.
                ui.refresh_later();
            }
        ));
        row.append(&remove);
        row
    }
}
