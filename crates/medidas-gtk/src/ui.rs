//! Estado de la ventana y operaciones de alto nivel. Cada operación traduce
//! un evento a una llamada al `Editor` y después refresca desde `document()`.
//!
//! Refresco: [`Ui::refresh`] actualiza en sitio todo lo que depende del
//! documento y solo reconstruye una lista (imágenes, referencias, medidas)
//! cuando cambia su estructura (los ids mostrados ya no son los del
//! documento). Así una edición normal no crea ni destruye widgets.
//!
//! Reglas de memoria y reentrada que siguen todos los módulos:
//! - Ninguna closure conectada a un widget guarda un `Rc<Ui>` ni una
//!   referencia fuerte a ese widget o a sus antepasados: se capturan
//!   débiles (`glib::clone!(#[weak] …)`), o se crearía un ciclo que nunca se
//!   libera.
//! - Ningún manejador de señal de un widget destruye ese widget (o un
//!   antepasado) de forma síncrona: si la acción puede cambiar la estructura
//!   de su lista, el refresco se aplaza con [`Ui::refresh_later`].
//! - Nunca se llama a GTK con un préstamo de `state` vivo si esa llamada
//!   puede emitir señales que vuelvan a tomar `state` (se copia lo
//!   necesario y se suelta el préstamo antes).

use std::cell::{Cell, RefCell};
use std::rc::Rc;
use std::time::Duration;

use gtk::glib;
use gtk::prelude::*;
use medidas_core::{ImageId, Landmark, Shape, ToolKind};

use crate::calibrate;
use crate::canvas::Canvas;
use crate::compare::CompareWindow;
use crate::hit::{self, Owner};
use crate::inspector::Inspector;
use crate::paint::{self, cursor_name};
use crate::sidebar::Sidebar;
use crate::state::{default_girth_zone, Drag, State, Tool};
use crate::view::{clamp_to_image, is_double_click, Click};

/// Aviso temporal en la propia ventana (con «Deshacer» opcional).
pub struct Toast {
    pub revealer: gtk::Revealer,
    pub label: gtk::Label,
    pub button: gtk::Button,
    pub generation: Cell<u64>,
    /// Revisión del documento justo tras la acción anunciada: «Deshacer»
    /// deshace esa acción y no otra ([`medidas_core::Editor::undo_action`]).
    pub undo: Cell<Option<u64>>,
}

pub struct Header {
    pub title: gtk::Label,
    pub undo: gtk::Button,
    pub redo: gtk::Button,
    pub save: gtk::Button,
}

/// Botones del modo guiado de la ficha (visibles solo con esa herramienta).
pub struct GuideBar {
    pub root: gtk::Box,
    pub back: gtk::Button,
    pub skip: gtk::Button,
    pub finish: gtk::Button,
}

pub struct Ui {
    pub window: gtk::ApplicationWindow,
    pub state: RefCell<State>,
    /// Se está actualizando la interfaz: las señales de los widgets no
    /// deben interpretarse como acciones del usuario.
    pub updating: Cell<bool>,
    /// Momento (µs, reloj monótono) de la última pulsación aceptada en un
    /// botón de acción de una fila (ver [`Ui::accept_row_action`]).
    pub last_row_action: Cell<Option<i64>>,
    pub canvas: Canvas,
    pub header: Header,
    pub stack: gtk::Stack,
    pub palette: Vec<(Tool, gtk::ToggleButton)>,
    pub banner: gtk::Revealer,
    pub hint: gtk::Label,
    pub guide: GuideBar,
    pub toast: Toast,
    pub sidebar: Sidebar,
    pub inspector: Inspector,
    /// Ventana de comparativa; se crea la primera vez que se abre.
    pub compare: RefCell<Option<Rc<CompareWindow>>>,
}

/// Lo que muestra la cabecera y el lienzo, copiado del estado para no tener
/// el préstamo vivo mientras se llama a GTK.
struct Chrome {
    title: String,
    window_title: String,
    can_undo: bool,
    can_redo: bool,
    can_save: bool,
    has_images: bool,
    tool: Tool,
    /// Estado de los botones del modo guiado: (atrás, saltar, terminar);
    /// `None` si la herramienta activa no es la ficha.
    guide: Option<(bool, bool, bool)>,
    banner: bool,
    hint: String,
    cursor: &'static str,
    toast_undo_valid: bool,
}

impl Ui {
    // ----- Refresco -----

    /// Actualiza todo lo que depende del documento; las listas solo se
    /// reconstruyen si cambió su estructura.
    pub fn refresh(self: &Rc<Self>) {
        self.refresh_with(false);
    }

    /// Como [`Ui::refresh`], pero reconstruye todas las listas (tras abrir
    /// otro documento).
    pub fn refresh_all(self: &Rc<Self>) {
        self.refresh_with(true);
    }

    fn refresh_with(self: &Rc<Self>, rebuild: bool) {
        self.sync_active();
        self.refresh_chrome();
        self.update_sidebar(rebuild);
        self.update_inspector(rebuild);
        self.update_compare(rebuild);
        self.canvas.queue_draw();
    }

    /// Igual, pero cuando termine el manejador de señal en curso (para no
    /// destruir un widget desde su propio evento).
    pub fn refresh_later(self: &Rc<Self>) {
        let ui = Rc::downgrade(self);
        glib::idle_add_local_once(move || {
            if let Some(ui) = ui.upgrade() {
                ui.refresh();
            }
        });
    }

    /// Mantiene coherentes imagen activa, textura y selección con el
    /// documento (tras abrir, quitar, deshacer…).
    fn sync_active(self: &Rc<Self>) {
        let mut error = None;
        {
            let mut st = self.state.borrow_mut();
            let valid = st
                .active
                .is_some_and(|id| st.editor.document().image(id).is_some());
            if !valid {
                st.active = st.editor.document().images().first().map(|i| i.id());
                reset_view_state(&mut st);
            }
            // Solo la imagen activa está decodificada. Si no se pudo
            // decodificar, no se reintenta en cada refresco.
            if st.raster.as_ref().map(|r| r.id) != st.active {
                st.raster = None;
                let failed = st.active.is_some_and(|id| st.undecodable.contains(&id));
                if let (Some(img), false) = (st.active_image(), failed) {
                    let id = img.id();
                    let bytes = glib::Bytes::from_owned(img.bytes().clone());
                    match paint::decode(id, &bytes) {
                        Ok(r) => st.raster = Some(r),
                        Err(e) => {
                            st.undecodable.insert(id);
                            error = Some(format!("No se puede mostrar la imagen: {e}"));
                        }
                    }
                }
            }
            let st = &mut *st;
            if let Some(img) = st.active.and_then(|id| st.editor.document().image(id)) {
                let exists = |owner: Owner| match owner {
                    Owner::Measurement(id) => img.measurement(id).is_some(),
                    Owner::Reference(id) => img.reference(id).is_some(),
                    Owner::Guide(id) => img.guide(id).is_some(),
                };
                if st.selection.is_some_and(|o| !exists(o)) {
                    st.selection = None;
                }
                if st
                    .ratio_first
                    .is_some_and(|id| img.measurement(id).is_none())
                {
                    st.ratio_first = None;
                }
            }
        }
        if let Some(e) = error {
            self.toast(&e);
        }
    }

    /// Cabecera, paleta, aviso de escala, texto de ayuda y validez del
    /// «Deshacer» del aviso.
    pub fn refresh_chrome(&self) {
        let c = {
            let st = self.state.borrow();
            let name = st
                .editor
                .path()
                .and_then(|p| p.file_name())
                .map(|n| n.to_string_lossy().into_owned())
                .unwrap_or_else(|| "Documento sin título".to_owned());
            let modified = st.editor.is_modified();
            let uncalibrated = st.active_image().is_some_and(|i| {
                i.references().is_empty() && !st.banner_dismissed.contains(&i.id())
            });
            Chrome {
                title: format!("{}{name}", if modified { "● " } else { "" }),
                window_title: format!("{name} — Medidas"),
                can_undo: st.editor.can_undo(),
                can_redo: st.editor.can_redo(),
                can_save: st.has_images() || modified,
                has_images: st.has_images(),
                tool: st.tool,
                guide: st.tool.is_sheet().then(|| {
                    (
                        st.sheet.can_back(),
                        st.sheet.can_skip(),
                        st.sheet.can_finish(),
                    )
                }),
                banner: uncalibrated && st.tool != Tool::Calibrate,
                hint: hint_for(&st),
                cursor: cursor_name(st.tool, st.space_down),
                toast_undo_valid: self
                    .toast
                    .undo
                    .get()
                    .is_some_and(|rev| st.editor.can_undo_action(rev)),
            }
        };
        self.updating.set(true);
        self.header.title.set_text(&c.title);
        self.window.set_title(Some(&c.window_title));
        self.header.undo.set_sensitive(c.can_undo);
        self.header.redo.set_sensitive(c.can_redo);
        self.header.save.set_sensitive(c.can_save);
        self.stack
            .set_visible_child_name(if c.has_images { "work" } else { "empty" });
        for (tool, button) in &self.palette {
            if button.is_active() != (*tool == c.tool) {
                button.set_active(*tool == c.tool);
            }
        }
        self.banner.set_reveal_child(c.banner);
        self.hint.set_text(&c.hint);
        let (back, skip, finish) = c.guide.unwrap_or_default();
        self.guide.root.set_visible(c.guide.is_some());
        self.guide.back.set_sensitive(back);
        self.guide.skip.set_sensitive(skip);
        self.guide.finish.set_sensitive(finish);
        self.canvas.set_cursor_from_name(Some(c.cursor));
        // La acción anunciada ya no se puede deshacer (se deshizo por otro
        // camino o un cambio posterior la haría pisar algo): fuera el botón.
        if self.toast.undo.get().is_some() && !c.toast_undo_valid {
            self.toast.undo.set(None);
            self.toast.button.set_visible(false);
        }
        self.updating.set(false);
    }

    // ----- Avisos -----

    pub fn toast(self: &Rc<Self>, message: &str) {
        self.show_toast(message, None);
    }

    /// Aviso con botón «Deshacer» (en vez de un diálogo de confirmación)
    /// para la acción que acaba de hacerse, que debe ser un solo paso de
    /// deshacer (las compuestas usan `Editor::group`).
    pub fn toast_undo(self: &Rc<Self>, message: &str) {
        let revision = self.state.borrow().editor.revision();
        self.show_toast(message, Some(revision));
    }

    fn show_toast(self: &Rc<Self>, message: &str, undo: Option<u64>) {
        let t = &self.toast;
        t.label.set_text(message);
        t.button.set_visible(undo.is_some());
        t.undo.set(undo);
        t.revealer.set_reveal_child(true);
        let generation = t.generation.get() + 1;
        t.generation.set(generation);
        let secs = if undo.is_some() { 7 } else { 5 };
        let ui = Rc::downgrade(self);
        glib::timeout_add_local_once(Duration::from_secs(secs), move || {
            let Some(ui) = ui.upgrade() else { return };
            if ui.toast.generation.get() == generation {
                ui.toast.revealer.set_reveal_child(false);
                ui.toast.undo.set(None);
            }
        });
    }

    /// Botón «Deshacer» del aviso.
    pub fn toast_undo_clicked(self: &Rc<Self>) {
        self.toast.revealer.set_reveal_child(false);
        self.toast.button.set_visible(false);
        let Some(revision) = self.toast.undo.take() else {
            return;
        };
        let result = self.state.borrow_mut().editor.undo_action(revision);
        self.after_history(result.map_err(|e| e.to_string()));
    }

    // ----- Herramientas y selección -----

    pub fn set_tool(&self, tool: Tool) {
        {
            let mut st = self.state.borrow_mut();
            st.tool = tool;
            st.pending.clear();
            st.sheet.clear();
            st.ratio_first = None;
            st.last_click = None;
        }
        self.refresh_chrome();
        self.canvas.queue_draw();
    }

    pub fn select(self: &Rc<Self>, owner: Option<Owner>) {
        self.state.borrow_mut().selection = owner;
        self.sync_selection();
        self.canvas.queue_draw();
    }

    pub fn set_active(self: &Rc<Self>, id: ImageId) {
        {
            let mut st = self.state.borrow_mut();
            if st.active == Some(id) {
                return;
            }
            st.active = Some(id);
            reset_view_state(&mut st);
        }
        self.refresh();
    }

    // ----- Colocar puntos -----

    /// Clic con una herramienta activa (no la de seleccionar).
    #[cfg(test)]
    pub fn canvas_click(self: &Rc<Self>, x: f64, y: f64, time: u32) {
        self.canvas_click_with_modifiers(x, y, time, gtk::gdk::ModifierType::empty());
    }

    pub(crate) fn canvas_click_with_modifiers(
        self: &Rc<Self>,
        x: f64,
        y: f64,
        time: u32,
        mods: gtk::gdk::ModifierType,
    ) {
        let tool = self.state.borrow().tool;
        match tool {
            Tool::Select => {}
            Tool::Measure(ToolKind::Ratio) => self.ratio_click(x, y),
            Tool::Guide => {
                self.place_guide(x, y, mods.contains(gtk::gdk::ModifierType::SHIFT_MASK))
            }
            Tool::Measure(ToolKind::Sheet) => self.sheet_click(x, y, mods),
            Tool::Calibrate | Tool::Measure(_) => self.place_point(tool, x, y, time, mods),
        }
    }

    fn place_guide(self: &Rc<Self>, x: f64, y: f64, vertical: bool) {
        use medidas_core::GuideOrientation::{Horizontal, Vertical};
        let result = {
            let mut st = self.state.borrow_mut();
            let Some(img) = st.active_image().filter(|_| !st.calibration_open) else {
                return;
            };
            let image = img.id();
            let p = clamp_to_image(st.view.to_image(x, y), img.width(), img.height());
            let (orientation, position) = if vertical {
                (Vertical, p.x)
            } else {
                (Horizontal, p.y)
            };
            st.editor.add_guide(image, orientation, position).map(|id| {
                st.selection = Some(Owner::Guide(id));
                st.tool = Tool::Select;
            })
        };
        if let Err(error) = result {
            self.toast(&error.to_string());
        }
        self.refresh();
    }

    fn place_point(
        self: &Rc<Self>,
        tool: Tool,
        x: f64,
        y: f64,
        time: u32,
        mods: gtk::gdk::ModifierType,
    ) {
        let Some((min, max)) = tool.points() else {
            return;
        };
        let finish = {
            let mut st = self.state.borrow_mut();
            if st.calibration_open {
                return;
            }
            let Some(img) = st.active_image() else { return };
            let point = crate::canvas::point_on_image(img, st.view, x, y, mods);
            let click = Click {
                time_ms: time,
                x,
                y,
            };
            let double = is_double_click(st.last_click, click);
            st.last_click = Some(click);
            let near_last = st
                .pending
                .last()
                .map(|p| st.view.to_screen(*p))
                .is_some_and(|(px, py)| (px - x).hypot(py - y) < 3.0);
            if double && tool.is_open_path() && st.pending.len() >= min {
                // El segundo clic de un doble clic termina el camino.
                st.last_click = None;
                true
            } else if near_last {
                // Un clic sobre el último punto no añade uno repetido, pero
                // cuenta como primer clic de un posible doble clic.
                false
            } else {
                st.pending.push(point);
                let n = st.pending.len();
                n >= max || (tool == Tool::Calibrate && n == 2)
            }
        };
        if finish {
            self.finish_path_with(true);
        } else {
            self.refresh_chrome();
            self.canvas.queue_draw();
        }
    }

    /// Intro: da por terminada la medida o la calibración.
    pub fn finish_path(self: &Rc<Self>) {
        if self.state.borrow().tool.is_sheet() {
            self.sheet_finish();
            return;
        }
        self.finish_path_with(false);
    }

    /// `by_click`: lo termina un clic (puede llegar justo detrás el segundo
    /// clic de un doble clic).
    fn finish_path_with(self: &Rc<Self>, by_click: bool) {
        let (tool, pending) = {
            let st = self.state.borrow();
            (st.tool, st.pending.clone())
        };
        let Some((min, _)) = tool.points() else {
            return;
        };
        if pending.len() < min {
            return;
        }
        match tool {
            Tool::Calibrate => calibrate::show(self, pending, by_click),
            Tool::Measure(kind) => self.commit_measure(kind),
            Tool::Select | Tool::Guide => {}
        }
    }

    fn commit_measure(self: &Rc<Self>, kind: ToolKind) {
        let error = {
            let mut st = self.state.borrow_mut();
            let Some(img) = st.active else { return };
            let points = std::mem::take(&mut st.pending);
            st.last_click = None;
            // Un contorno nuevo nace ya con la primera zona que falta.
            let zone = (kind == ToolKind::Girth).then(|| {
                default_girth_zone(
                    st.active_image()
                        .into_iter()
                        .flat_map(|i| i.measurements())
                        .filter_map(|m| match m.shape() {
                            Shape::Girth(g) => Some(g.zone()),
                            _ => None,
                        }),
                )
            });
            let shape = match (zone, points.as_slice()) {
                (Some(zone), [a, b]) => Shape::girth(*a, *b, zone, None),
                _ => Shape::from_points(kind, points),
            };
            let result = shape.and_then(|shape| st.editor.add_measurement(img, shape));
            match result {
                Ok(id) => {
                    st.selection = Some(Owner::Measurement(id));
                    None
                }
                Err(e) => Some(e.to_string()),
            }
        };
        if let Some(e) = error {
            self.toast(&format!("No se pudo crear la medida: {e}"));
        }
        self.refresh();
    }

    /// Clic con la ficha guiada: marca el punto que toca; con los diez
    /// marcados crea la ficha.
    fn sheet_click(self: &Rc<Self>, x: f64, y: f64, mods: gtk::gdk::ModifierType) {
        let complete = {
            let mut st = self.state.borrow_mut();
            if st.calibration_open {
                return;
            }
            let Some(img) = st.active_image() else { return };
            // Un clic sobre el último punto marcado no añade uno repetido.
            let near_last = st
                .sheet
                .pairs()
                .last()
                .map(|(_, p)| st.view.to_screen(*p))
                .is_some_and(|(px, py)| (px - x).hypot(py - y) < 3.0);
            if near_last {
                return;
            }
            let p = crate::canvas::point_on_image(img, st.view, x, y, mods);
            st.sheet.mark(p);
            st.sheet.is_complete()
        };
        if complete {
            self.sheet_finish();
        } else {
            self.refresh_chrome();
            self.canvas.queue_draw();
        }
    }

    /// «Saltar»: deja sin marcar el punto opcional que toca.
    pub fn sheet_skip(self: &Rc<Self>) {
        self.state.borrow_mut().sheet.skip();
        self.refresh_chrome();
        self.canvas.queue_draw();
    }

    /// «Atrás»: vuelve al punto anterior.
    pub fn sheet_back(self: &Rc<Self>) {
        self.state.borrow_mut().sheet.back();
        self.refresh_chrome();
        self.canvas.queue_draw();
    }

    /// «Terminar» (o el décimo punto): crea la ficha con lo marcado, la
    /// selecciona y vuelve a Seleccionar para que el siguiente clic no
    /// empiece otra.
    pub fn sheet_finish(self: &Rc<Self>) {
        let error = {
            let mut st = self.state.borrow_mut();
            if !st.tool.is_sheet() || !st.sheet.can_finish() {
                return;
            }
            let Some(img) = st.active else { return };
            let pairs = st.sheet.pairs();
            let result =
                Shape::sheet(&pairs).and_then(|shape| st.editor.add_measurement(img, shape));
            match result {
                Ok(id) => {
                    st.sheet.clear();
                    st.last_click = None;
                    st.selection = Some(Owner::Measurement(id));
                    st.tool = Tool::Select;
                    None
                }
                Err(e) => Some(e.to_string()),
            }
        };
        if let Some(e) = error {
            self.toast(&format!("No se pudo crear la ficha: {e}"));
        }
        self.refresh();
    }

    fn ratio_click(self: &Rc<Self>, x: f64, y: f64) {
        let error = {
            let mut st = self.state.borrow_mut();
            let Some(img) = st.active_image() else { return };
            let image = img.id();
            let Some(hit) = hit::pick_measurement(img, &st.view, (x, y)) else {
                return;
            };
            match st.ratio_first {
                None => {
                    st.ratio_first = Some(hit);
                    None
                }
                Some(first) if first == hit => None,
                Some(first) => {
                    st.ratio_first = None;
                    match st.editor.add_measurement(image, Shape::ratio(first, hit)) {
                        Ok(id) => {
                            st.selection = Some(Owner::Measurement(id));
                            None
                        }
                        Err(e) => Some(e.to_string()),
                    }
                }
            }
        };
        if let Some(e) = error {
            self.toast(&format!("No se pudo crear la proporción: {e}"));
        }
        self.refresh();
    }

    /// Esc: cancela lo que hay en curso; si no hay nada, vuelve a Seleccionar
    /// y, al final, quita la selección.
    pub fn cancel(self: &Rc<Self>) {
        let (busy, tool, selected) = {
            let mut st = self.state.borrow_mut();
            let busy = !st.pending.is_empty() || !st.sheet.is_empty() || st.ratio_first.is_some();
            st.pending.clear();
            st.sheet.clear();
            st.ratio_first = None;
            st.last_click = None;
            // Esc con el botón aún pulsado: al soltar no se coloca el punto.
            if st.drag == Drag::Place {
                st.drag = Drag::None;
            }
            (busy, st.tool, st.selection.is_some())
        };
        if busy {
            self.refresh_chrome();
            self.canvas.queue_draw();
        } else if tool != Tool::Select {
            self.set_tool(Tool::Select);
        } else if selected {
            self.select(None);
        }
    }

    /// ¿Cuenta esta pulsación de un botón de acción de una fila (quitar una
    /// medida, referencia o imagen; subir, bajar o quitar en la comparativa)?
    /// No, si llega dentro del intervalo de doble clic de la anterior
    /// aceptada: tras la acción la lista se reconstruye, otra fila queda bajo
    /// el puntero y el segundo clic de un doble clic actuaría sobre ella.
    pub fn accept_row_action(&self) -> bool {
        let now = glib::monotonic_time();
        let interval_us = gtk::Settings::default()
            .map_or(400, |s| s.gtk_double_click_time())
            .max(0) as i64
            * 1000;
        if self
            .last_row_action
            .get()
            .is_some_and(|last| now - last < interval_us)
        {
            return false;
        }
        self.last_row_action.set(Some(now));
        true
    }

    /// Supr: borra la selección (con «Deshacer» en el aviso).
    pub fn delete_selection(self: &Rc<Self>) {
        let message = {
            let mut st = self.state.borrow_mut();
            let (Some(owner), Some(img)) = (st.selection, st.active) else {
                return;
            };
            let result = match owner {
                Owner::Measurement(id) => st
                    .editor
                    .remove_measurement(img, id)
                    .map(|_| "Medida eliminada"),
                Owner::Reference(id) => st
                    .editor
                    .remove_reference(img, id)
                    .map(|_| "Referencia eliminada"),
                Owner::Guide(id) => st.editor.remove_guide(img, id).map(|_| "Guía eliminada"),
            };
            st.selection = None;
            result.map_err(|e| e.to_string())
        };
        match message {
            Ok(m) => self.toast_undo(m),
            Err(e) => self.toast(&e),
        }
        self.refresh();
    }

    // ----- Historial -----

    pub fn undo(self: &Rc<Self>) {
        let result = self.state.borrow_mut().editor.undo();
        self.after_history(result.map_err(|e| e.to_string()));
    }

    pub fn redo(self: &Rc<Self>) {
        let result = self.state.borrow_mut().editor.redo();
        self.after_history(result.map_err(|e| e.to_string()));
    }

    fn after_history(self: &Rc<Self>, result: Result<bool, String>) {
        if let Err(e) = result {
            self.toast(&format!("No se pudo completar: {e}"));
        }
        {
            let mut st = self.state.borrow_mut();
            st.pending.clear();
            st.sheet.clear();
            st.ratio_first = None;
        }
        self.refresh();
    }
}

pub fn reset_view_state(st: &mut State) {
    st.selection = None;
    st.pending.clear();
    st.sheet.clear();
    st.ratio_first = None;
    st.last_click = None;
    st.fit_pending = true;
}

/// Texto de ayuda contextual bajo el lienzo.
fn hint_for(st: &State) -> String {
    match st.tool {
        Tool::Select => {
            if st
                .active_image()
                .is_some_and(|i| !i.measurements().is_empty())
            {
                "Arrastra los puntos de una medida para ajustarla".to_owned()
            } else {
                "Elige una herramienta a la izquierda para empezar a medir".to_owned()
            }
        }
        Tool::Guide => "Guía · Clic para horizontal, Mayús + clic para vertical".into(),
        Tool::Calibrate => match st.pending.len() {
            0 => "Calibrar: marca los extremos de algo cuyo tamaño real conoces".to_owned(),
            1 => "Calibrar: marca el segundo extremo".to_owned(),
            _ => "Intro o doble clic para terminar el camino".to_owned(),
        },
        Tool::Measure(ToolKind::Ratio) => {
            if st.ratio_first.is_none() {
                "Proporción: elige la primera medida".to_owned()
            } else {
                "Proporción: elige la segunda medida".to_owned()
            }
        }
        Tool::Measure(ToolKind::Sheet) => match st.sheet.next() {
            Some(l) => format!(
                "Ficha · {} de {}: marca {}",
                st.sheet.position(),
                Landmark::GUIDE.len(),
                l.name()
            ),
            None => "Ficha: lista".to_owned(),
        },
        Tool::Measure(ToolKind::Girth) => match st.pending.len() {
            0 => "Contorno: marca un borde del cuerpo".to_owned(),
            _ => "Contorno: marca el borde opuesto, a la misma altura".to_owned(),
        },
        Tool::Measure(ToolKind::Circle) => if st.pending.is_empty() {
            "Círculo · Marca el centro"
        } else {
            "Círculo · Marca el borde"
        }
        .into(),
        Tool::Measure(ToolKind::Ellipse) => if st.pending.is_empty() {
            "Elipse · Marca una esquina del recuadro"
        } else {
            "Elipse · Marca la esquina opuesta"
        }
        .into(),
        Tool::Measure(ToolKind::HeadRuler) => match st.pending.len() {
            0 => "Regla de cabezas: marca la coronilla".to_owned(),
            1 => "Regla de cabezas: marca el mentón".to_owned(),
            _ => "Regla de cabezas: marca la planta de los pies".to_owned(),
        },
        Tool::Measure(kind) => {
            let n = st.pending.len();
            if kind == ToolKind::Polyline {
                if n < 2 {
                    format!("{}: haz clic para añadir puntos", kind.name())
                } else {
                    format!("{}: Intro o doble clic para terminar", kind.name())
                }
            } else {
                let total = st.tool.points().map_or(2, |p| p.1);
                format!("{}: marca el punto {} de {total}", kind.name(), n + 1)
            }
        }
    }
}
