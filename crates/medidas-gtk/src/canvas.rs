//! Widget del lienzo: pinta con un `Snapshot` (ver `paint`) y reenvía los
//! eventos a la interfaz.

use std::cell::RefCell;
use std::rc::Rc;

use gtk::glib;
use gtk::prelude::*;
use gtk::subclass::prelude::*;

use crate::hit::{self, Owner};
use crate::state::{Drag, Tool};
use crate::ui::Ui;
use crate::view::{clamp_to_image, View};

type PaintFn = Box<dyn Fn(&gtk::Snapshot, f64, f64)>;

mod imp {
    use super::*;

    #[derive(Default)]
    pub struct Canvas {
        pub paint: RefCell<Option<PaintFn>>,
    }

    #[glib::object_subclass]
    impl ObjectSubclass for Canvas {
        const NAME: &'static str = "MedidasCanvas";
        type Type = super::Canvas;
        type ParentType = gtk::Widget;
    }

    impl ObjectImpl for Canvas {
        fn constructed(&self) {
            self.parent_constructed();
            let obj = self.obj();
            obj.set_hexpand(true);
            obj.set_vexpand(true);
            obj.set_focusable(true);
            obj.set_overflow(gtk::Overflow::Hidden);
        }
    }

    impl WidgetImpl for Canvas {
        /// El lienzo no tiene gestor de distribución, así que es él quien
        /// debe volver a presentar sus popovers (el de calibración) cuando
        /// cambian de tamaño. Si no, al crecer su contenido (otro tipo de
        /// referencia, el mensaje de error) GTK los cierra porque ya no
        /// caben en su superficie (`gtk_popover_native_layout`).
        ///
        /// Además, cada redistribución de la ventana hace que GTK pida un
        /// movimiento sintético para reelegir qué hay bajo el puntero, que
        /// no se atiende hasta el siguiente fotograma. Si ese fotograma no
        /// llega hasta que el usuario mueve el ratón sobre el popover, en
        /// X11 el movimiento pendiente se resuelve entonces contra la
        /// ventana principal (solo mira su rectángulo, no qué superficie
        /// está encima), el lienzo pasa a ser el destino del puntero y la
        /// siguiente pulsación sobre un control del popover se pierde. Se
        /// pide al reloj de fotogramas la fase en la que se atienden esos
        /// movimientos (un fotograma normal no la incluye) para que se
        /// resuelva ya, con el puntero todavía donde estaba.
        fn size_allocate(&self, _width: i32, _height: i32, _baseline: i32) {
            let obj = self.obj();
            let mut flush = false;
            let mut child = obj.first_child();
            while let Some(w) = child {
                if let Some(popover) = w.downcast_ref::<gtk::Popover>() {
                    popover.present();
                    flush |= popover.is_mapped();
                }
                child = w.next_sibling();
            }
            if flush {
                if let Some(clock) = obj.frame_clock() {
                    clock.request_phase(gtk::gdk::FrameClockPhase::FLUSH_EVENTS);
                }
            }
        }

        fn snapshot(&self, snapshot: &gtk::Snapshot) {
            let obj = self.obj();
            if let Some(paint) = self.paint.borrow().as_ref() {
                paint(snapshot, obj.width() as f64, obj.height() as f64);
            }
        }
    }
}

glib::wrapper! {
    pub struct Canvas(ObjectSubclass<imp::Canvas>)
        @extends gtk::Widget,
        @implements gtk::Accessible, gtk::Buildable, gtk::ConstraintTarget;
}

impl Canvas {
    pub fn new() -> Self {
        glib::Object::new()
    }

    pub fn set_paint(&self, f: impl Fn(&gtk::Snapshot, f64, f64) + 'static) {
        *self.imp().paint.borrow_mut() = Some(Box::new(f));
    }

    pub fn size(&self) -> (f64, f64) {
        (self.width() as f64, self.height() as f64)
    }
}

impl Default for Canvas {
    fn default() -> Self {
        Self::new()
    }
}

/// Conecta los controladores de eventos del lienzo.
pub fn connect(ui: &Rc<Ui>) {
    let canvas = &ui.canvas;

    // Movimiento del cursor: cruz/lupa y banda elástica.
    let motion = gtk::EventControllerMotion::new();
    motion.connect_motion(glib::clone!(
        #[weak]
        ui,
        move |_, x, y| {
            let redraw = {
                let mut st = ui.state.borrow_mut();
                st.cursor = Some((x, y));
                st.loupe_visible() || !st.pending.is_empty() || !st.sheet.is_empty()
            };
            if redraw {
                ui.canvas.queue_draw();
            }
        }
    ));
    motion.connect_leave(glib::clone!(
        #[weak]
        ui,
        move |_| {
            ui.state.borrow_mut().cursor = None;
            ui.canvas.queue_draw();
        }
    ));
    canvas.add_controller(motion);

    // Rueda: zoom centrado en el cursor.
    let scroll = gtk::EventControllerScroll::new(gtk::EventControllerScrollFlags::VERTICAL);
    scroll.connect_scroll(glib::clone!(
        #[weak]
        ui,
        #[upgrade_or]
        glib::Propagation::Proceed,
        move |_, _, dy| {
            let cursor = ui.state.borrow().cursor;
            let anchor = cursor.unwrap_or_else(|| {
                let (w, h) = ui.canvas.size();
                (w / 2.0, h / 2.0)
            });
            ui.zoom_by(1.1_f64.powf(-dy), anchor);
            glib::Propagation::Stop
        }
    ));
    canvas.add_controller(scroll);

    // Pellizco (pantallas táctiles y paneles táctiles).
    let pinch = gtk::GestureZoom::new();
    pinch.connect_begin(glib::clone!(
        #[weak]
        ui,
        move |_, _| {
            let mut st = ui.state.borrow_mut();
            st.pinch_start = Some(st.view);
        }
    ));
    pinch.connect_scale_changed(glib::clone!(
        #[weak]
        ui,
        move |g, scale| {
            let (w, h) = ui.canvas.size();
            let center = g.bounding_box_center().unwrap_or((w / 2.0, h / 2.0));
            {
                let mut st = ui.state.borrow_mut();
                let (Some(start), Some(size)) = (st.pinch_start, st.image_size()) else {
                    return;
                };
                st.view = start.zoom_about(scale, center).keep_visible(size, (w, h));
            }
            ui.canvas.queue_draw();
        }
    ));
    canvas.add_controller(pinch);

    // Botón principal: seleccionar, mover puntos y colocar puntos.
    let primary = gtk::GestureDrag::new();
    primary.set_button(gtk::gdk::BUTTON_PRIMARY);
    primary.connect_drag_begin(glib::clone!(
        #[weak]
        ui,
        move |_, x, y| {
            ui.canvas.grab_focus();
            ui.primary_press(x, y);
        }
    ));
    primary.connect_drag_update(glib::clone!(
        #[weak]
        ui,
        move |g, dx, dy| {
            if let Some((sx, sy)) = g.start_point() {
                ui.drag_update(sx, sy, dx, dy, g.current_event_state());
            }
        }
    ));
    primary.connect_drag_end(glib::clone!(
        #[weak]
        ui,
        move |g, dx, dy| {
            if let Some((sx, sy)) = g.start_point() {
                ui.drag_end(
                    (sx, sy),
                    dx,
                    dy,
                    g.current_event_time(),
                    g.current_event_state(),
                );
            }
        }
    ));
    canvas.add_controller(primary);

    // Botón central: desplazar.
    let middle = gtk::GestureDrag::new();
    middle.set_button(gtk::gdk::BUTTON_MIDDLE);
    middle.connect_drag_begin(glib::clone!(
        #[weak]
        ui,
        move |_, _, _| {
            let mut st = ui.state.borrow_mut();
            st.drag = Drag::Pan { start: st.view };
        }
    ));
    middle.connect_drag_update(glib::clone!(
        #[weak]
        ui,
        move |_, dx, dy| ui.pan_update(dx, dy)
    ));
    middle.connect_drag_end(glib::clone!(
        #[weak]
        ui,
        move |_, _, _| {
            ui.state.borrow_mut().drag = Drag::None;
        }
    ));
    canvas.add_controller(middle);
}

impl Ui {
    /// Pulsación del botón principal sobre el lienzo.
    pub(crate) fn primary_press(self: &Rc<Self>, x: f64, y: f64) {
        let mut select = None;
        {
            let mut st = self.state.borrow_mut();
            st.cursor = Some((x, y));
            if st.space_down {
                st.drag = Drag::Pan { start: st.view };
                return;
            }
            if st.tool == Tool::Select {
                let target = st
                    .active_image()
                    .and_then(|img| hit::pick(img, &st.view, (x, y), st.selection));
                match target {
                    Some(t) => {
                        select = Some(Some(t.owner()));
                        st.drag = match t.owner() {
                            Owner::Guide(id) => st
                                .active_image()
                                .and_then(|img| img.guide(id))
                                .map_or(Drag::None, |g| Drag::Guide {
                                    id,
                                    position: g.position(),
                                }),
                            _ => Drag::handle(t, (x, y)).unwrap_or(Drag::None),
                        };
                    }
                    None => {
                        select = Some(None);
                        st.drag = Drag::Pan { start: st.view };
                    }
                }
            } else {
                st.drag = Drag::Place;
            }
        }
        if let Some(sel) = select {
            self.select(sel);
        }
    }

    pub(crate) fn drag_update(
        self: &Rc<Self>,
        sx: f64,
        sy: f64,
        dx: f64,
        dy: f64,
        mods: gtk::gdk::ModifierType,
    ) {
        let drag = self.state.borrow().drag;
        match drag {
            Drag::Pan { .. } => self.pan_update(dx, dy),
            Drag::Handle {
                owner,
                index,
                start,
            } => {
                let mut st = self.state.borrow_mut();
                let (x, y) = (start.0 + dx, start.1 + dy);
                st.cursor = Some((x, y));
                let (Some(img), Some(id)) = (st.active_image(), st.active) else {
                    return;
                };
                let p = point_on_image(img, st.view, x, y, mods);
                // Un movimiento no válido (p. ej. longitud cero) se ignora:
                // el punto se queda donde estaba.
                let _ = match owner {
                    Owner::Measurement(m) => st.editor.move_point(id, m, index, p),
                    Owner::Reference(r) => st.editor.move_reference_point(id, r, index, p),
                    Owner::Guide(_) => Ok(()),
                };
                drop(st);
                // Durante el arrastre solo se repinta y se actualizan los
                // valores mostrados; nada de reconstruir listas.
                self.canvas.queue_draw();
                self.update_measurement_texts(false);
                if matches!(owner, Owner::Reference(_)) {
                    self.update_guide_labels();
                }
                self.update_compare(false);
            }
            Drag::Guide { id, position } => {
                {
                    let mut st = self.state.borrow_mut();
                    let Some(img) = st.active_image() else { return };
                    let Some(guide) = img.guide(id) else { return };
                    let image = img.id();
                    let (delta, limit) = match guide.orientation() {
                        medidas_core::GuideOrientation::Horizontal => (dy, img.height()),
                        medidas_core::GuideOrientation::Vertical => (dx, img.width()),
                    };
                    let position = (position + delta / st.view.zoom).clamp(0.0, f64::from(limit));
                    let _ = st.editor.move_guide(image, id, position);
                }
                self.canvas.queue_draw();
                self.update_guide_labels();
            }
            Drag::Place => {
                self.state.borrow_mut().cursor = Some((sx + dx, sy + dy));
                self.canvas.queue_draw();
            }
            Drag::None => {}
        }
    }

    pub(crate) fn drag_end(
        self: &Rc<Self>,
        start: (f64, f64),
        dx: f64,
        dy: f64,
        time: u32,
        mods: gtk::gdk::ModifierType,
    ) {
        let drag = std::mem::replace(&mut self.state.borrow_mut().drag, Drag::None);
        match drag {
            Drag::Handle { .. } | Drag::Guide { .. } => {
                self.state.borrow_mut().editor.finish_gesture();
                self.refresh();
            }
            Drag::Place if dx.hypot(dy) <= 6.0 => {
                self.canvas_click_with_modifiers(start.0 + dx, start.1 + dy, time, mods)
            }
            _ => {}
        }
    }

    fn pan_update(self: &Rc<Self>, dx: f64, dy: f64) {
        let size = self.canvas.size();
        {
            let mut st = self.state.borrow_mut();
            let (Drag::Pan { start }, Some(img)) = (st.drag, st.image_size()) else {
                return;
            };
            st.view = start.panned(dx, dy).keep_visible(img, size);
        }
        self.canvas.queue_draw();
    }

    pub fn zoom_by(self: &Rc<Self>, factor: f64, anchor: (f64, f64)) {
        let size = self.canvas.size();
        {
            let mut st = self.state.borrow_mut();
            let Some(img) = st.image_size() else { return };
            st.view = st.view.zoom_about(factor, anchor).keep_visible(img, size);
        }
        self.canvas.queue_draw();
    }

    pub fn zoom_step(self: &Rc<Self>, factor: f64) {
        let (w, h) = self.canvas.size();
        self.zoom_by(factor, (w / 2.0, h / 2.0));
    }

    pub fn zoom_fit(self: &Rc<Self>) {
        self.state.borrow_mut().fit_pending = true;
        self.canvas.queue_draw();
    }

    pub fn zoom_actual(self: &Rc<Self>) {
        let size = self.canvas.size();
        {
            let mut st = self.state.borrow_mut();
            let Some(img) = st.image_size() else { return };
            st.fit_pending = false;
            st.view = View::actual_size(img, size);
        }
        self.canvas.queue_draw();
    }
}

pub(crate) fn point_on_image(
    image: &medidas_core::ReferenceImage,
    view: crate::view::View,
    x: f64,
    y: f64,
    mods: gtk::gdk::ModifierType,
) -> medidas_core::Point {
    let point = clamp_to_image(view.to_image(x, y), image.width(), image.height());
    if mods.contains(gtk::gdk::ModifierType::CONTROL_MASK) {
        point
    } else {
        image.snap_to_guides(point, hit::BODY_RADIUS / view.zoom)
    }
}
