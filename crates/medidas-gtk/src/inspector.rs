//! Panel derecho: escala (referencias y unidad), medidas y acciones de la
//! medida seleccionada.
//!
//! Las listas solo se reconstruyen cuando cambian sus ids; si no, los
//! textos se actualizan en sitio. Las closures de las filas solo guardan
//! ids y leen el resto del estado en el momento de usarse.

use std::cell::{Cell, RefCell};
use std::rc::Rc;

use gtk::glib;
use gtk::prelude::*;
use medidas_core::{Canon, Estimate, GirthZone, MeasurementId, Reading, ReferenceId, Shape, Unit};

use crate::hit::Owner;
use crate::icons::{icon_button, Icon};
use crate::shapes::{is_length, unit_segment};
use crate::state::Tool;
use crate::ui::Ui;

/// Widgets del panel de un contorno seleccionado (se crean al seleccionarlo
/// y se actualizan en sitio).
#[derive(Clone)]
struct GirthWidgets {
    zone_drop: gtk::DropDown,
    depth_drop: gtk::DropDown,
    depth_model: gtk::StringList,
    width_line: gtk::Label,
    depth_line: gtk::Label,
}

pub struct Inspector {
    pub root: gtk::ScrolledWindow,
    pub guides: crate::guides::GuidePanel,
    pub scale_status: gtk::Label,
    pub scale_warn: gtk::Label,
    pub refs_list: gtk::ListBox,
    pub ref_ids: RefCell<Vec<ReferenceId>>,
    pub calibrate: gtk::Button,
    pub unit_drop: gtk::DropDown,
    pub unit_model: gtk::StringList,
    pub units: RefCell<Vec<Unit>>,
    pub meas_list: gtk::ListBox,
    pub meas_ids: RefCell<Vec<MeasurementId>>,
    pub sel_box: gtk::Box,
    /// «Añadir a la comparativa» / «Quitar de la comparativa» de la medida
    /// seleccionada (oculto si no cuenta como longitud).
    pub compare: gtk::Button,
    /// Resumen busto-cintura-cadera de la imagen (oculto si no hay).
    pub bwh: gtk::Label,
    girth: RefCell<Option<GirthWidgets>>,
    /// Textos del desplegable de profundidad y la medida de cada opción
    /// (`None` = supuesta).
    girth_labels: RefCell<Vec<String>>,
    girth_depth_ids: RefCell<Vec<Option<MeasurementId>>>,
    /// Medida para la que está construido `sel_box` (y si admite definir
    /// unidad); `None` si está vacío.
    sel_key: Cell<Option<(MeasurementId, bool)>>,
}

const ADD_TO_LINEUP: &str = "Añadir a la comparativa";
const REMOVE_FROM_LINEUP: &str = "Quitar de la comparativa";

fn heading(text: &str) -> gtk::Label {
    let l = gtk::Label::new(Some(text));
    l.add_css_class("heading");
    l.set_xalign(0.0);
    l.set_margin_top(6);
    l
}

fn note(text: &str) -> gtk::Label {
    let l = gtk::Label::new(Some(text));
    l.add_css_class("dim-label");
    l.set_wrap(true);
    l.set_width_chars(1);
    l.set_max_width_chars(30);
    l.set_xalign(0.0);
    l
}

/// Qué panel de acciones lleva la medida seleccionada.
#[derive(Debug, Clone, Copy, PartialEq)]
enum Panel {
    /// Longitud: definir unidad (si es un segmento recto) y estimar.
    Length {
        segment: bool,
    },
    HeadRuler,
    Sheet,
    Girth,
    Division,
}

fn set_text_if_changed(label: &gtk::Label, text: &str) {
    if label.text() != text {
        label.set_text(text);
    }
}

impl Inspector {
    pub fn new() -> Self {
        let content = gtk::Box::new(gtk::Orientation::Vertical, 6);
        content.set_margin_top(8);
        content.set_margin_bottom(12);
        content.set_margin_start(12);
        content.set_margin_end(12);
        content.set_width_request(290);
        content.set_hexpand(false);

        content.append(&heading("Escala"));
        let scale_status = note("");
        content.append(&scale_status);
        let scale_warn = gtk::Label::new(None);
        scale_warn.set_wrap(true);
        scale_warn.set_xalign(0.0);
        scale_warn.set_width_chars(1);
        scale_warn.set_max_width_chars(30);
        scale_warn.add_css_class("warning-text");
        content.append(&scale_warn);
        let refs_list = gtk::ListBox::new();
        refs_list.set_selection_mode(gtk::SelectionMode::Single);
        refs_list.add_css_class("boxed-list");
        content.append(&refs_list);
        let calibrate = gtk::Button::with_label("Calibrar…");
        calibrate.set_tooltip_text(Some("Marcar una referencia de tamaño conocido (C)"));
        calibrate.set_halign(gtk::Align::Start);
        content.append(&calibrate);

        let unit_row = gtk::Box::new(gtk::Orientation::Horizontal, 8);
        let unit_label = gtk::Label::new(Some("Mostrar en"));
        unit_row.append(&unit_label);
        let unit_model = gtk::StringList::new(&[]);
        let unit_drop = gtk::DropDown::new(Some(unit_model.clone()), gtk::Expression::NONE);
        crate::dropdown::release_pointer_when_list_closes(&unit_drop);
        unit_drop.set_hexpand(true);
        unit_row.append(&unit_drop);
        content.append(&unit_row);

        content.append(&heading("Medidas"));
        let bwh = note("");
        bwh.set_visible(false);
        content.append(&bwh);
        let meas_list = gtk::ListBox::new();
        meas_list.set_selection_mode(gtk::SelectionMode::Single);
        meas_list.add_css_class("boxed-list");
        meas_list.set_placeholder(Some(&note(
            "Aún no hay medidas. Elige una herramienta a la izquierda y haz clic sobre la imagen.",
        )));
        content.append(&meas_list);

        // Fuera de `sel_box`: otras funciones leen sus hijos por posición.
        let compare = gtk::Button::with_label(ADD_TO_LINEUP);
        compare.set_halign(gtk::Align::Start);
        compare.set_visible(false);
        content.append(&compare);

        let sel_box = gtk::Box::new(gtk::Orientation::Vertical, 6);
        content.append(&sel_box);
        let guides = crate::guides::GuidePanel::new();
        content.append(&guides.root);

        let root = gtk::ScrolledWindow::new();
        root.set_policy(gtk::PolicyType::Never, gtk::PolicyType::Automatic);
        root.set_hexpand(false);
        root.set_propagate_natural_width(true);
        root.set_child(Some(&content));
        Self {
            root,
            guides,
            scale_status,
            scale_warn,
            refs_list,
            ref_ids: RefCell::new(Vec::new()),
            calibrate,
            unit_drop,
            unit_model,
            units: RefCell::new(Vec::new()),
            meas_list,
            meas_ids: RefCell::new(Vec::new()),
            sel_box,
            compare,
            bwh,
            girth: RefCell::new(None),
            girth_labels: RefCell::new(Vec::new()),
            girth_depth_ids: RefCell::new(Vec::new()),
            sel_key: Cell::new(None),
        }
    }
}

pub fn connect(ui: &Rc<Ui>) {
    let insp = &ui.inspector;
    crate::guides::connect(ui);
    insp.calibrate.connect_clicked(glib::clone!(
        #[weak]
        ui,
        move |_| ui.set_tool(Tool::Calibrate)
    ));
    insp.compare.connect_clicked(glib::clone!(
        #[weak]
        ui,
        move |_| ui.toggle_selected_in_lineup()
    ));
    insp.refs_list.connect_row_selected(glib::clone!(
        #[weak]
        ui,
        move |_, row| {
            if ui.updating.get() {
                return;
            }
            let id = row.and_then(|r| {
                ui.inspector
                    .ref_ids
                    .borrow()
                    .get(r.index() as usize)
                    .copied()
            });
            if let Some(id) = id {
                ui.select(Some(Owner::Reference(id)));
            }
        }
    ));
    insp.meas_list.connect_row_selected(glib::clone!(
        #[weak]
        ui,
        move |_, row| {
            if ui.updating.get() {
                return;
            }
            let id = row.and_then(|r| {
                ui.inspector
                    .meas_ids
                    .borrow()
                    .get(r.index() as usize)
                    .copied()
            });
            if let Some(id) = id {
                ui.select(Some(Owner::Measurement(id)));
            }
        }
    ));
    insp.unit_drop.connect_selected_notify(glib::clone!(
        #[weak]
        ui,
        move |d| {
            if ui.updating.get() {
                return;
            }
            let unit = ui
                .inspector
                .units
                .borrow()
                .get(d.selected() as usize)
                .copied();
            let image = ui.state.borrow().active;
            let (Some(unit), Some(image)) = (unit, image) else {
                return;
            };
            let result = ui.state.borrow_mut().editor.set_display_unit(image, unit);
            if let Err(e) = result {
                ui.toast(&format!("No se pudo cambiar la unidad: {e}"));
            }
            // La lista de unidades no cambia: el desplegable no se destruye.
            ui.refresh();
        }
    ));
}

/// Campo del nombre y etiqueta del valor de la fila `index` de medidas.
fn measurement_row_parts(list: &gtk::ListBox, index: usize) -> Option<(gtk::Entry, gtk::Label)> {
    let col = list.row_at_index(index as i32)?.child()?.first_child()?;
    let entry = col.first_child()?;
    let value = entry.next_sibling()?;
    Some((entry.downcast().ok()?, value.downcast().ok()?))
}

/// Etiqueta de la fila `index` de referencias.
fn reference_row_label(list: &gtk::ListBox, index: usize) -> Option<gtk::Label> {
    list.row_at_index(index as i32)?
        .child()?
        .first_child()?
        .downcast()
        .ok()
}

/// Desplegable de canon y etiqueta del resultado de «Estimar» (los dos
/// últimos elementos del panel de la medida seleccionada).
fn estimate_widgets(sel_box: &gtk::Box) -> Option<(gtk::DropDown, gtk::Label)> {
    let result = sel_box.last_child()?.downcast::<gtk::Label>().ok()?;
    let canon = result
        .prev_sibling()?
        .first_child()?
        .downcast::<gtk::DropDown>()
        .ok()?;
    Some((canon, result))
}

fn remove_rows(list: &gtk::ListBox) {
    while let Some(child) = list.first_child() {
        list.remove(&child);
    }
}

fn unit_name(img: &medidas_core::ReferenceImage, unit: Unit) -> String {
    match unit {
        Unit::Pixel => "píxeles".to_owned(),
        Unit::Length(u) => u.name().to_owned(),
        Unit::Custom(id) => img
            .custom_unit(id)
            .map_or_else(|| "unidad".to_owned(), |u| u.name().to_owned()),
    }
}

impl Ui {
    /// Pone el panel al día; `rebuild` fuerza a reconstruir las listas.
    pub fn update_inspector(self: &Rc<Self>, rebuild: bool) {
        self.updating.set(true);
        self.update_scale_status();
        self.update_references(rebuild);
        self.update_units(rebuild);
        self.update_measurements(rebuild);
        self.update_bwh();
        self.update_guides(rebuild);
        self.updating.set(false);
        self.sync_selection_with(rebuild);
    }

    fn update_scale_status(&self) {
        let insp = &self.inspector;
        let (status, warn) = {
            let st = self.state.borrow();
            match st.active.map(|id| st.editor.document().calibration(id)) {
                None => (String::new(), None),
                Some(None) => ("Sin escala: las medidas salen en píxeles.".to_owned(), None),
                Some(Some(cal)) => {
                    let n = cal.reference_count();
                    let status = if n == 1 {
                        "Calibrada con 1 referencia.".to_owned()
                    } else {
                        format!("Calibrada con {n} referencias.")
                    };
                    let warn = cal.should_warn().then(|| {
                        format!(
                            "Las referencias difieren un {} %",
                            (cal.discrepancy() * 100.0).round()
                        )
                    });
                    (status, warn)
                }
            }
        };
        set_text_if_changed(&insp.scale_status, &status);
        insp.scale_warn.set_visible(warn.is_some());
        if let Some(w) = warn {
            set_text_if_changed(&insp.scale_warn, &w);
        }
    }

    fn update_references(self: &Rc<Self>, rebuild: bool) {
        let insp = &self.inspector;
        let list = &insp.refs_list;
        let same = !rebuild && {
            let st = self.state.borrow();
            let refs = st.active_image().map_or(&[][..], |i| i.references());
            let same = insp
                .ref_ids
                .borrow()
                .iter()
                .copied()
                .eq(refs.iter().map(|r| r.id()));
            if same {
                for (i, r) in refs.iter().enumerate() {
                    if let Some(label) = reference_row_label(list, i) {
                        set_text_if_changed(&label, &r.describe());
                    }
                }
            }
            same
        };
        if !same {
            remove_rows(list);
            let rows: Vec<(ReferenceId, String)> = {
                let st = self.state.borrow();
                st.active_image().map_or_else(Vec::new, |i| {
                    i.references()
                        .iter()
                        .map(|r| (r.id(), r.describe()))
                        .collect()
                })
            };
            for (id, text) in &rows {
                list.append(&self.reference_row(*id, text));
            }
            *insp.ref_ids.borrow_mut() = rows.into_iter().map(|(id, _)| id).collect();
        }
        list.set_visible(!insp.ref_ids.borrow().is_empty());
    }

    /// Desplegable «Mostrar en»: el modelo solo se toca si cambian las
    /// unidades disponibles o sus nombres (otro documento puede repetir los
    /// mismos ids con otros nombres; una unidad puede renombrarse), o si
    /// `rebuild`.
    fn update_units(&self, rebuild: bool) {
        let insp = &self.inspector;
        let (units, selected, names) = {
            let st = self.state.borrow();
            let Some(img) = st.active_image() else {
                drop(st);
                if !insp.units.borrow().is_empty() {
                    insp.units.borrow_mut().clear();
                    insp.unit_model.splice(0, insp.unit_model.n_items(), &[]);
                }
                return;
            };
            let units: Vec<Unit> = img.available_units().collect();
            let selected = units.iter().position(|u| *u == img.display_unit());
            let names: Vec<String> = units.iter().map(|u| unit_name(img, *u)).collect();
            (units, selected, names)
        };
        let model = &insp.unit_model;
        let same = !rebuild
            && *insp.units.borrow() == units
            && model.n_items() as usize == names.len()
            && names
                .iter()
                .enumerate()
                .all(|(i, n)| model.string(i as u32).is_some_and(|s| s == n.as_str()));
        if !same {
            let names: Vec<&str> = names.iter().map(String::as_str).collect();
            model.splice(0, model.n_items(), &names);
            *insp.units.borrow_mut() = units;
        }
        let selected = selected.unwrap_or(0) as u32;
        if insp.unit_drop.selected() != selected {
            insp.unit_drop.set_selected(selected);
        }
    }

    fn update_measurements(self: &Rc<Self>, rebuild: bool) {
        let insp = &self.inspector;
        let list = &insp.meas_list;
        let same = !rebuild && {
            let st = self.state.borrow();
            let measurements = st.active_image().map_or(&[][..], |i| i.measurements());
            insp.meas_ids
                .borrow()
                .iter()
                .copied()
                .eq(measurements.iter().map(|m| m.id()))
        };
        if same {
            self.update_measurement_texts(true);
            return;
        }
        remove_rows(list);
        let rows: Vec<(MeasurementId, String, String)> = {
            let st = self.state.borrow();
            match st.active_image() {
                None => Vec::new(),
                Some(img) => {
                    let doc = st.editor.document();
                    img.measurements()
                        .iter()
                        .map(|m| {
                            let value = match doc.evaluate(img.id(), m.id()) {
                                Ok(r) => r.to_string(),
                                Err(e) => format!("— ({e})"),
                            };
                            (m.id(), m.name().to_owned(), value)
                        })
                        .collect()
                }
            }
        };
        for (id, name, value) in &rows {
            list.append(&self.measurement_row(*id, name, value));
        }
        *insp.meas_ids.borrow_mut() = rows.into_iter().map(|(id, _, _)| id).collect();
    }

    /// Actualiza en sitio el valor (y, con `names`, el nombre) de cada fila
    /// de medidas. Es lo único que se toca del panel durante un arrastre.
    pub fn update_measurement_texts(&self, names: bool) {
        self.update_measurement_rows(names);
        self.update_sheet_panel();
        self.update_girth_panel();
        self.update_bwh();
    }

    fn update_measurement_rows(&self, names: bool) {
        let list = &self.inspector.meas_list;
        let focus = GtkWindowExt::focus(&self.window);
        let st = self.state.borrow();
        let Some(img) = st.active_image() else { return };
        let doc = st.editor.document();
        let ids = self.inspector.meas_ids.borrow();
        for (i, m) in img.measurements().iter().enumerate() {
            if ids.get(i) != Some(&m.id()) {
                continue;
            }
            let Some((entry, value)) = measurement_row_parts(list, i) else {
                continue;
            };
            let text = match doc.evaluate(img.id(), m.id()) {
                Ok(r) => r.to_string(),
                Err(e) => format!("— ({e})"),
            };
            set_text_if_changed(&value, &text);
            // No se pisa lo que el usuario está escribiendo.
            let editing = focus.as_ref().is_some_and(|f| f.is_ancestor(&entry));
            if names && !editing && entry.text() != m.name() {
                entry.set_text(m.name());
            }
        }
    }

    fn reference_row(self: &Rc<Self>, id: ReferenceId, text: &str) -> gtk::Box {
        let row = gtk::Box::new(gtk::Orientation::Horizontal, 4);
        let label = gtk::Label::new(Some(text));
        label.set_wrap(true);
        label.set_xalign(0.0);
        label.set_hexpand(true);
        // Un nombre largo (p. ej. del catálogo) parte línea en vez de
        // ensanchar el panel.
        label.set_width_chars(1);
        label.set_max_width_chars(20);
        row.append(&label);
        let remove = icon_button(Icon::Close, "Quitar esta referencia");
        remove.add_css_class("flat");
        remove.connect_clicked(glib::clone!(
            #[weak(rename_to = ui)]
            self,
            move |_| {
                if !ui.accept_row_action() {
                    return;
                }
                let image = ui
                    .state
                    .borrow()
                    .active_image()
                    .filter(|i| i.reference(id).is_some())
                    .map(|i| i.id());
                // Ya quitada: no se sustituye el aviso por un error.
                let Some(image) = image else { return };
                let result = ui.state.borrow_mut().editor.remove_reference(image, id);
                match result {
                    Ok(()) => ui.toast_undo("Referencia quitada"),
                    Err(e) => ui.toast(&format!("No se pudo quitar: {e}")),
                }
                // Aplazado: el refresco quita esta misma fila.
                ui.refresh_later();
            }
        ));
        row.append(&remove);
        row
    }

    fn measurement_row(self: &Rc<Self>, id: MeasurementId, name: &str, value: &str) -> gtk::Box {
        let row = gtk::Box::new(gtk::Orientation::Horizontal, 4);
        let col = gtk::Box::new(gtk::Orientation::Vertical, 0);
        col.set_hexpand(true);
        let entry = gtk::Entry::new();
        entry.set_text(name);
        entry.add_css_class("flat");
        entry.set_tooltip_text(Some("Nombre de la medida (edítalo y pulsa Intro)"));
        col.append(&entry);
        let value_label = gtk::Label::new(Some(value));
        value_label.set_xalign(0.0);
        value_label.set_margin_start(8);
        value_label.set_wrap(true);
        value_label.set_width_chars(1);
        value_label.set_max_width_chars(20);
        value_label.add_css_class("dim-label");
        col.append(&value_label);
        row.append(&col);

        entry.connect_activate(glib::clone!(
            #[weak(rename_to = ui)]
            self,
            move |e| ui.rename_measurement_from(id, e)
        ));
        let focus = gtk::EventControllerFocus::new();
        focus.connect_enter(glib::clone!(
            #[weak(rename_to = ui)]
            self,
            move |_| {
                if !ui.updating.get() {
                    ui.select(Some(Owner::Measurement(id)));
                }
            }
        ));
        focus.connect_leave(glib::clone!(
            #[weak(rename_to = ui)]
            self,
            #[weak]
            entry,
            move |_| ui.rename_measurement_from(id, &entry)
        ));
        entry.add_controller(focus);

        let remove = icon_button(Icon::Trash, "Eliminar medida (Supr)");
        remove.add_css_class("flat");
        remove.set_valign(gtk::Align::Center);
        remove.connect_clicked(glib::clone!(
            #[weak(rename_to = ui)]
            self,
            move |_| {
                if !ui.accept_row_action() {
                    return;
                }
                // Aplazado: borrar refresca la lista y quitaría esta fila
                // mientras se procesa su propio clic.
                let ui = Rc::downgrade(&ui);
                glib::idle_add_local_once(move || {
                    let Some(ui) = ui.upgrade() else { return };
                    // Ya borrada (p. ej. por otra vía antes del aplazamiento):
                    // nada que hacer, y el aviso con «Deshacer» se conserva.
                    let exists = ui
                        .state
                        .borrow()
                        .active_image()
                        .is_some_and(|i| i.measurement(id).is_some());
                    if exists {
                        ui.select(Some(Owner::Measurement(id)));
                        ui.delete_selection();
                    }
                });
            }
        ));
        row.append(&remove);
        row
    }

    /// Guarda el nombre escrito en el campo de una medida.
    fn rename_measurement_from(self: &Rc<Self>, id: MeasurementId, entry: &gtk::Entry) {
        if self.updating.get() {
            return;
        }
        let text = entry.text();
        let image = {
            let st = self.state.borrow();
            let current = st
                .active_image()
                .and_then(|i| i.measurement(id))
                .map(|m| m.name() == text.as_str());
            match current {
                Some(false) => st.active,
                _ => None,
            }
        };
        let Some(image) = image else { return };
        let result = self
            .state
            .borrow_mut()
            .editor
            .rename_measurement(image, id, text.as_str());
        if let Err(err) = result {
            self.toast(&format!("No se pudo renombrar: {err}"));
            entry.set_text(
                self.state
                    .borrow()
                    .active_image()
                    .and_then(|i| i.measurement(id))
                    .map_or("", |m| m.name()),
            );
        }
        self.refresh_later();
    }

    /// Marca en las listas la selección actual y pone al día el panel de la
    /// medida seleccionada.
    pub fn sync_selection(self: &Rc<Self>) {
        self.sync_selection_with(false);
    }

    fn sync_selection_with(self: &Rc<Self>, rebuild: bool) {
        self.updating.set(true);
        let insp = &self.inspector;
        let selection = self.state.borrow().selection;
        let ref_row = match selection {
            Some(Owner::Reference(id)) => {
                let i = insp.ref_ids.borrow().iter().position(|x| *x == id);
                i.and_then(|i| insp.refs_list.row_at_index(i as i32))
            }
            _ => None,
        };
        let meas_row = match selection {
            Some(Owner::Measurement(id)) => {
                let i = insp.meas_ids.borrow().iter().position(|x| *x == id);
                i.and_then(|i| insp.meas_list.row_at_index(i as i32))
            }
            _ => None,
        };
        let guide_row = match selection {
            Some(Owner::Guide(id)) => insp.guides.row(id),
            _ => None,
        };
        for (list, row) in [
            (&insp.refs_list, ref_row),
            (&insp.meas_list, meas_row),
            (&insp.guides.list, guide_row),
        ] {
            match row {
                Some(row) if !row.is_selected() => list.select_row(Some(&row)),
                Some(_) => {}
                None => list.unselect_all(),
            }
        }
        self.updating.set(false);
        self.update_selected_panel(rebuild);
        self.update_guide_controls();
    }

    /// Acciones de la medida seleccionada (revelado progresivo: solo
    /// aparecen cuando hay una medida de longitud seleccionada). Se
    /// reconstruye solo si cambia la medida seleccionada.
    fn update_selected_panel(self: &Rc<Self>, rebuild: bool) {
        self.update_compare_button();
        let insp = &self.inspector;
        let sel_box = &insp.sel_box;
        let selected = {
            let st = self.state.borrow();
            match (st.selection, st.active_image()) {
                (Some(Owner::Measurement(id)), Some(img)) => {
                    img.measurement(id).and_then(|m| match m.shape() {
                        Shape::HeadRuler(_) => Some((id, m.name().to_owned(), Panel::HeadRuler)),
                        Shape::Sheet(_) => Some((id, m.name().to_owned(), Panel::Sheet)),
                        Shape::Division(_) => Some((id, m.name().to_owned(), Panel::Division)),
                        Shape::Girth(_) => Some((id, m.name().to_owned(), Panel::Girth)),
                        s if is_length(s) => Some((
                            id,
                            m.name().to_owned(),
                            Panel::Length {
                                segment: unit_segment(s).is_some(),
                            },
                        )),
                        _ => None,
                    })
                }
                _ => None,
            }
        };
        let key = selected
            .as_ref()
            .map(|(id, _, panel)| (*id, matches!(panel, Panel::Length { segment: true })));
        if !rebuild && key == insp.sel_key.get() {
            if let (Some((id, name, panel)), Some(title)) = (
                &selected,
                sel_box.first_child().and_downcast::<gtk::Label>(),
            ) {
                set_text_if_changed(&title, &format!("«{name}»"));
                if *panel == Panel::HeadRuler {
                    if let Some(label) = sel_box.last_child().and_downcast::<gtk::Label>() {
                        self.update_canon_label(*id, &label);
                    }
                } else if *panel == Panel::Sheet {
                    self.update_sheet_panel();
                } else if *panel == Panel::Girth {
                    self.update_girth_panel();
                } else if let Some((canon_drop, result)) = estimate_widgets(sel_box) {
                    // El resultado de «Estimar» sigue a la medida (edición,
                    // calibración, unidad, deshacer…).
                    if !result.text().is_empty() {
                        let text = self.estimate_text(*id, canon_drop.selected());
                        set_text_if_changed(&result, &text);
                    }
                }
            }
            return;
        }
        insp.sel_key.set(key);
        *insp.girth.borrow_mut() = None;
        while let Some(child) = sel_box.first_child() {
            sel_box.remove(&child);
        }
        let Some((id, name, panel)) = selected else {
            return;
        };
        sel_box.append(&heading(&format!("«{name}»")));

        if panel == Panel::Girth {
            self.build_girth_panel(id);
            return;
        }
        if panel == Panel::Sheet {
            // Título, canon más parecido, aviso de error y tabla (la
            // tabla se actualiza en sitio, ver `update_sheet_panel`).
            let canon = gtk::Label::new(None);
            canon.set_wrap(true);
            canon.set_width_chars(1);
            canon.set_max_width_chars(30);
            canon.set_xalign(0.0);
            canon.set_selectable(true);
            let error = note("");
            error.set_visible(false);
            let grid = gtk::Grid::new();
            grid.set_column_spacing(12);
            grid.set_row_spacing(3);
            sel_box.append(&canon);
            sel_box.append(&error);
            sel_box.append(&grid);
            self.update_sheet_panel();
            return;
        }
        if panel == Panel::Division {
            let edit = gtk::Button::with_label("Cambiar número de partes…");
            sel_box.append(&edit);
            edit.connect_clicked(glib::clone!(
                #[weak(rename_to = ui)]
                self,
                move |_| ui.configure_division(id)
            ));
            return;
        }
        let segment = matches!(panel, Panel::Length { segment: true });

        if panel == Panel::HeadRuler {
            let label = gtk::Label::new(None);
            label.set_wrap(true);
            label.set_width_chars(1);
            label.set_max_width_chars(30);
            label.set_xalign(0.0);
            label.set_selectable(true);
            sel_box.append(&label);
            self.update_canon_label(id, &label);
            return;
        }

        if segment {
            let row = gtk::Box::new(gtk::Orientation::Horizontal, 6);
            let entry = gtk::Entry::new();
            entry.set_placeholder_text(Some("Nombre (p. ej. cabezas)"));
            entry.set_hexpand(true);
            let button = gtk::Button::with_label("Definir unidad");
            button.set_tooltip_text(Some("Usar esta medida como unidad de longitud"));
            row.append(&entry);
            row.append(&button);
            sel_box.append(&note("Usa esta medida como una unidad nueva."));
            sel_box.append(&row);
            button.connect_clicked(glib::clone!(
                #[weak(rename_to = ui)]
                self,
                #[weak]
                entry,
                move |_| ui.define_unit(id, &entry)
            ));
            entry.connect_activate(glib::clone!(
                #[weak(rename_to = ui)]
                self,
                move |e| ui.define_unit(id, e)
            ));
        }

        sel_box.append(&note("Si esta medida es la cabeza, estima la estatura:"));
        let row = gtk::Box::new(gtk::Orientation::Horizontal, 6);
        let names: Vec<&str> = Canon::PRESETS.iter().map(|c| c.name()).collect();
        let canon_drop = gtk::DropDown::from_strings(&names);
        crate::dropdown::release_pointer_when_list_closes(&canon_drop);
        canon_drop.set_hexpand(true);
        let button = gtk::Button::with_label("Estimar");
        row.append(&canon_drop);
        row.append(&button);
        sel_box.append(&row);
        let result = gtk::Label::new(None);
        result.set_wrap(true);
        result.set_xalign(0.0);
        result.set_selectable(true);
        sel_box.append(&result);
        button.connect_clicked(glib::clone!(
            #[weak(rename_to = ui)]
            self,
            #[weak]
            canon_drop,
            #[weak]
            result,
            move |_| result.set_text(&ui.estimate_text(id, canon_drop.selected()))
        ));
        // Cambiar de canon con un resultado a la vista lo recalcula.
        canon_drop.connect_selected_notify(glib::clone!(
            #[weak(rename_to = ui)]
            self,
            #[weak]
            result,
            move |d| {
                if !result.text().is_empty() {
                    result.set_text(&ui.estimate_text(id, d.selected()));
                }
            }
        ));
    }

    /// Botón de la comparativa: visible solo con una medida que cuenta como
    /// longitud seleccionada; su texto dice si ya está en la lista.
    fn update_compare_button(&self) {
        let state = {
            let st = self.state.borrow();
            match (st.selection, st.active_image()) {
                (Some(Owner::Measurement(id)), Some(img)) => img
                    .measurement(id)
                    .filter(|m| m.shape().counts_as_length())
                    .map(|_| st.editor.document().lineup().contains(&id)),
                _ => None,
            }
        };
        let button = &self.inspector.compare;
        button.set_visible(state.is_some());
        let label = if state == Some(true) {
            REMOVE_FROM_LINEUP
        } else {
            ADD_TO_LINEUP
        };
        if button.label().as_deref() != Some(label) {
            button.set_label(label);
        }
    }

    /// Línea «B-C-C: 84-58-86 cm» bajo «Medidas».
    fn update_bwh(&self) {
        let text = {
            let st = self.state.borrow();
            st.active
                .and_then(|img| st.editor.document().bwh(img).ok())
                .filter(|b| !b.is_empty())
                .map(|b| format!("B-C-C: {b}"))
        };
        let label = &self.inspector.bwh;
        set_text_if_changed(label, text.as_deref().unwrap_or(""));
        label.set_visible(text.is_some());
    }

    /// Panel de un contorno: zona, origen de la profundidad, valores usados
    /// y aviso de que es una estimación.
    fn build_girth_panel(self: &Rc<Self>, id: MeasurementId) {
        let sel_box = &self.inspector.sel_box;
        let row = |name: &str, drop: &gtk::DropDown, stacked: bool| {
            // La profundidad lleva nombres de medida largos: su etiqueta va
            // encima para dejarle todo el ancho.
            let orientation = if stacked {
                gtk::Orientation::Vertical
            } else {
                gtk::Orientation::Horizontal
            };
            let row = gtk::Box::new(orientation, if stacked { 2 } else { 8 });
            let label = gtk::Label::new(Some(name));
            label.set_xalign(0.0);
            drop.set_hexpand(true);
            row.append(&label);
            row.append(drop);
            row
        };
        let zones: Vec<&str> = GirthZone::ALL.iter().map(|z| z.name()).collect();
        let zone_drop = gtk::DropDown::from_strings(&zones);
        let depth_model = gtk::StringList::new(&[]);
        let depth_drop = gtk::DropDown::new(Some(depth_model.clone()), gtk::Expression::NONE);
        for d in [&zone_drop, &depth_drop] {
            crate::dropdown::release_pointer_when_list_closes(d);
        }
        depth_drop.set_factory(Some(&ellipsized_factory()));
        sel_box.append(&row("Zona", &zone_drop, false));
        sel_box.append(&row("Profundidad", &depth_drop, true));
        let width_line = note("");
        let depth_line = note("");
        sel_box.append(&width_line);
        sel_box.append(&depth_line);
        sel_box.append(&note(
            "Es una estimación: una imagen plana no contiene el contorno.",
        ));
        self.inspector.girth_labels.borrow_mut().clear();
        self.inspector.girth_depth_ids.borrow_mut().clear();
        *self.inspector.girth.borrow_mut() = Some(GirthWidgets {
            zone_drop: zone_drop.clone(),
            depth_drop: depth_drop.clone(),
            depth_model,
            width_line,
            depth_line,
        });
        self.update_girth_panel();
        zone_drop.connect_selected_notify(glib::clone!(
            #[weak(rename_to = ui)]
            self,
            move |d| ui.girth_zone_changed(id, d.selected())
        ));
        depth_drop.connect_selected_notify(glib::clone!(
            #[weak(rename_to = ui)]
            self,
            move |d| ui.girth_depth_changed(id, d.selected())
        ));
    }

    fn girth_zone_changed(self: &Rc<Self>, id: MeasurementId, index: u32) {
        if self.updating.get() {
            return;
        }
        let Some(zone) = GirthZone::ALL.get(index as usize).copied() else {
            return;
        };
        let result = {
            let mut st = self.state.borrow_mut();
            match st.active {
                Some(img) => st.editor.set_girth_zone(img, id, zone),
                None => return,
            }
        };
        if let Err(e) = result {
            self.toast(&format!("No se pudo cambiar la zona: {e}"));
        }
        // Aplazado: el desplegable está en medio de su propio manejador.
        self.refresh_later();
    }

    fn girth_depth_changed(self: &Rc<Self>, id: MeasurementId, index: u32) {
        if self.updating.get() {
            return;
        }
        let depth = self
            .inspector
            .girth_depth_ids
            .borrow()
            .get(index as usize)
            .copied();
        let Some(depth) = depth else { return };
        let result = {
            let mut st = self.state.borrow_mut();
            match st.active {
                Some(img) => st.editor.set_girth_depth(img, id, depth),
                None => return,
            }
        };
        if let Err(e) = result {
            self.toast(&format!("No se pudo usar esa medida como profundidad: {e}"));
        }
        self.refresh_later();
    }

    /// Pone al día en sitio el panel del contorno seleccionado: selección de
    /// los desplegables (y la lista de profundidades si cambió el conjunto
    /// de candidatas) y las líneas de valores.
    fn update_girth_panel(&self) {
        let insp = &self.inspector;
        let Some(w) = insp.girth.borrow().clone() else {
            return;
        };
        let Some((id, _)) = insp.sel_key.get() else {
            return;
        };
        struct Data {
            zone: GirthZone,
            depth: Option<MeasurementId>,
            assumed: Estimate,
            candidates: Vec<(MeasurementId, String)>,
            width: String,
            depth_text: Option<String>,
        }
        let data = {
            let st = self.state.borrow();
            let (Some(active), Some(img)) = (st.active, st.active_image()) else {
                return;
            };
            let Some(Shape::Girth(g)) = img.measurement(id).map(|m| m.shape()) else {
                return;
            };
            let doc = st.editor.document();
            let mut candidates = Vec::new();
            for other in doc.images() {
                for m in other.measurements() {
                    let linked = Some(m.id()) == g.depth();
                    if m.id() == id || !(is_length(m.shape()) || linked) {
                        continue;
                    }
                    // Una medida de otra imagen solo sirve si las dos están
                    // calibradas; si no, elegirla solo daría un error.
                    let comparable = other.id() == active
                        || (doc.calibration(active).is_some()
                            && doc.calibration(other.id()).is_some());
                    if !comparable && !linked {
                        continue;
                    }
                    let label = if other.id() == active {
                        truncate(m.name(), 28)
                    } else {
                        truncate(&format!("{} · {}", other.name(), m.name()), 36)
                    };
                    candidates.push((m.id(), label));
                }
            }
            // La medida enlazada ya no existe (se borró): se ofrece como
            // entrada propia. Así el desplegable refleja el estado real en
            // vez de mostrar «Supuesta», y elegir «Supuesta» es un cambio de
            // selección que sí desenlaza el contorno.
            if let Some(d) = g.depth() {
                if !candidates.iter().any(|(m, _)| *m == d) {
                    candidates.push((d, "Medida borrada".to_owned()));
                }
            }
            let (width, depth_text) = match doc.evaluate(active, id) {
                Ok(Reading::Girth(r)) => (
                    format!("Ancho: {}", r.width),
                    Some(format!(
                        "Profundidad: {}{}",
                        r.depth,
                        if r.depth_assumed { " (supuesta)" } else { "" }
                    )),
                ),
                Ok(_) => (String::new(), None),
                Err(e) => (format!("No se puede calcular: {e}"), None),
            };
            Data {
                zone: g.zone(),
                depth: g.depth(),
                assumed: g.zone().assumed_depth_ratio(),
                candidates,
                width,
                depth_text,
            }
        };

        let prev = self.updating.replace(true);
        let zone = GirthZone::ALL
            .iter()
            .position(|z| *z == data.zone)
            .unwrap_or(0) as u32;
        if w.zone_drop.selected() != zone {
            w.zone_drop.set_selected(zone);
        }
        let mut labels = vec![format!(
            "Supuesta (≈ {} × ancho)",
            number_es(data.assumed.value)
        )];
        labels.extend(data.candidates.iter().map(|(_, l)| l.clone()));
        if *insp.girth_labels.borrow() != labels {
            let refs: Vec<&str> = labels.iter().map(String::as_str).collect();
            w.depth_model.splice(0, w.depth_model.n_items(), &refs);
            *insp.girth_labels.borrow_mut() = labels;
        }
        let mut ids = vec![None];
        ids.extend(data.candidates.iter().map(|(m, _)| Some(*m)));
        let selected = ids.iter().position(|m| *m == data.depth).unwrap_or(0) as u32;
        *insp.girth_depth_ids.borrow_mut() = ids;
        if w.depth_drop.selected() != selected {
            w.depth_drop.set_selected(selected);
        }
        set_text_if_changed(&w.width_line, &data.width);
        w.width_line.set_visible(!data.width.is_empty());
        set_text_if_changed(&w.depth_line, data.depth_text.as_deref().unwrap_or(""));
        w.depth_line.set_visible(data.depth_text.is_some());
        self.updating.set(prev);
    }

    /// Pone al día el panel de la ficha seleccionada, en sitio: la línea
    /// «Canon más parecido» y los valores de la tabla. La tabla se crea una
    /// vez con las filas de la lectura; solo se vuelve a crear si la ficha
    /// pasa por una posición que no se puede evaluar (eje nulo).
    fn update_sheet_panel(&self) {
        let sel_box = &self.inspector.sel_box;
        let Some(id) = ({
            let st = self.state.borrow();
            match (st.selection, st.active_image()) {
                (Some(Owner::Measurement(id)), Some(img)) => img
                    .measurement(id)
                    .is_some_and(|m| matches!(m.shape(), Shape::Sheet(_)))
                    .then_some(id),
                _ => None,
            }
        }) else {
            return;
        };
        if self.inspector.sel_key.get().map(|k| k.0) != Some(id) {
            return;
        }
        let (Some(canon), Some(error), Some(grid)) = (
            sel_box
                .first_child()
                .and_then(|t| t.next_sibling())
                .and_downcast::<gtk::Label>(),
            sel_box
                .first_child()
                .and_then(|t| t.next_sibling())
                .and_then(|t| t.next_sibling())
                .and_downcast::<gtk::Label>(),
            sel_box.last_child().and_downcast::<gtk::Grid>(),
        ) else {
            return;
        };
        self.update_canon_label(id, &canon);
        let st = self.state.borrow();
        let reading = st
            .active
            .ok_or(medidas_core::DomainError::UnknownMeasurement(id))
            .and_then(|img| st.editor.document().evaluate(img, id));
        match reading {
            Ok(Reading::Sheet(r)) => {
                error.set_visible(false);
                let rows = r.rows();
                if grid.first_child().is_none() {
                    for (i, (name, _)) in rows.iter().enumerate() {
                        let label = gtk::Label::new(Some(name));
                        label.add_css_class("dim-label");
                        label.set_xalign(0.0);
                        label.set_wrap(true);
                        label.set_width_chars(1);
                        label.set_max_width_chars(18);
                        let text = gtk::Label::new(None);
                        text.set_xalign(0.0);
                        text.set_hexpand(true);
                        text.set_wrap(true);
                        text.set_width_chars(1);
                        text.set_max_width_chars(24);
                        grid.attach(&label, 0, i as i32, 1, 1);
                        grid.attach(&text, 1, i as i32, 1, 1);
                    }
                }
                for (i, (_, value)) in rows.iter().enumerate() {
                    let text = value.map_or_else(|| "—".to_owned(), |v| v.to_string());
                    if let Some(l) = grid.child_at(1, i as i32).and_downcast::<gtk::Label>() {
                        set_text_if_changed(&l, &text);
                    }
                }
            }
            other => {
                while let Some(child) = grid.first_child() {
                    grid.remove(&child);
                }
                let msg = match other {
                    Err(e) => format!("No se puede calcular la ficha: {e}"),
                    Ok(_) => String::new(),
                };
                set_text_if_changed(&error, &msg);
                error.set_visible(true);
            }
        }
    }

    /// Pone al día la línea «Canon más parecido» de una regla de cabezas
    /// o de una ficha (vacía y oculta si no es calculable).
    fn update_canon_label(&self, id: MeasurementId, label: &gtk::Label) {
        let text = {
            let st = self.state.borrow();
            st.active_image()
                .and_then(|i| i.measurement(id))
                .and_then(|m| match m.shape() {
                    Shape::HeadRuler(r) => r.heads().ok(),
                    Shape::Sheet(_) => match st.editor.document().evaluate(st.active?, id) {
                        Ok(Reading::Sheet(r)) => r.heads.map(|e| e.value),
                        _ => None,
                    },
                    _ => None,
                })
                .map(|heads| {
                    let canon = Canon::nearest(heads);
                    let n = canon.heads().map_or(heads, |e| e.value);
                    format!(
                        "Canon más parecido: {} (≈ {} cabezas)",
                        canon.name(),
                        format!("{n:.2}")
                            .trim_end_matches('0')
                            .trim_end_matches('.')
                            .replace('.', ",")
                    )
                })
                .unwrap_or_default()
        };
        set_text_if_changed(label, &text);
        label.set_visible(!text.is_empty());
    }

    /// Texto del resultado de «Estimar» para la medida `id` con el canon de
    /// índice `canon`, con los datos actuales del documento.
    fn estimate_text(&self, id: MeasurementId, canon: u32) -> String {
        let canon = Canon::PRESETS[canon as usize % Canon::PRESETS.len()];
        let st = self.state.borrow();
        let estimate = st
            .active
            .ok_or(medidas_core::DomainError::UnknownMeasurement(id))
            .and_then(|image| st.editor.document().estimate_stature(image, id, canon));
        match estimate {
            Ok(q) => format!("Estatura estimada ({}): {q}", canon.name().to_lowercase()),
            Err(e) => format!("No se puede estimar: {e}"),
        }
    }

    /// «Definir unidad»: crea la unidad con el segmento actual de la medida
    /// y la muestra. Es un solo paso de deshacer (también para el aviso).
    fn define_unit(self: &Rc<Self>, id: MeasurementId, entry: &gtk::Entry) {
        let text = entry.text();
        let target = {
            let st = self.state.borrow();
            st.active.zip(
                st.active_image()
                    .and_then(|i| i.measurement(id))
                    .and_then(|m| unit_segment(m.shape())),
            )
        };
        let Some((image, (a, b))) = target else {
            return;
        };
        let result = self.state.borrow_mut().editor.group(|ed| {
            let unit = ed.add_custom_unit(image, text.as_str(), a, b)?;
            ed.set_display_unit(image, Unit::Custom(unit))
        });
        match result {
            Ok(()) => self.toast_undo(&format!("Unidad «{}» definida", text.trim())),
            Err(e) => self.toast(&format!("No se pudo definir la unidad: {e}")),
        }
        // Aplazado: el botón está dentro del panel que puede reconstruirse.
        self.refresh_later();
    }
}

/// `0,76`: dos decimales sin ceros sobrantes y con coma.
pub(crate) fn number_es(v: f64) -> String {
    format!("{v:.2}")
        .trim_end_matches('0')
        .trim_end_matches('.')
        .replace('.', ",")
}

/// Recorta con «…» a `max` caracteres.
fn truncate(text: &str, max: usize) -> String {
    if text.chars().count() <= max {
        text.to_owned()
    } else {
        let cut: String = text.chars().take(max.saturating_sub(1)).collect();
        format!("{}…", cut.trim_end())
    }
}

/// Fábrica de elementos de un desplegable de cadenas cuyo texto se recorta
/// con «…»: un nombre largo no ensancha el panel.
fn ellipsized_factory() -> gtk::SignalListItemFactory {
    let factory = gtk::SignalListItemFactory::new();
    factory.connect_setup(|_, item| {
        let Some(item) = item.downcast_ref::<gtk::ListItem>() else {
            return;
        };
        let label = gtk::Label::new(None);
        label.set_xalign(0.0);
        label.set_ellipsize(gtk::pango::EllipsizeMode::End);
        label.set_width_chars(1);
        label.set_max_width_chars(26);
        item.set_child(Some(&label));
    });
    factory.connect_bind(|_, item| {
        let Some(item) = item.downcast_ref::<gtk::ListItem>() else {
            return;
        };
        let text = item
            .item()
            .and_downcast::<gtk::StringObject>()
            .map(|s| s.string())
            .unwrap_or_default();
        if let Some(label) = item.child().and_downcast::<gtk::Label>() {
            label.set_text(&text);
            label.set_tooltip_text(Some(&text));
        }
    });
    factory
}
