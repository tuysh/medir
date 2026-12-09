//! Edición del número de partes de un segmento.

use std::rc::Rc;

use gtk::glib;
use gtk::prelude::*;
use medidas_core::{Division, MeasurementId, Shape};

use crate::ui::Ui;

impl Ui {
    pub(crate) fn configure_division(self: &Rc<Self>, id: MeasurementId) {
        let (image, parts) = {
            let st = self.state.borrow();
            let Some(img) = st.active_image() else { return };
            let Some(Shape::Division(division)) = img.measurement(id).map(|m| m.shape()) else {
                return;
            };
            (img.id(), division.parts())
        };
        let root = gtk::Box::new(gtk::Orientation::Vertical, 12);
        root.set_margin_top(16);
        root.set_margin_bottom(16);
        root.set_margin_start(16);
        root.set_margin_end(16);
        let window = gtk::Window::builder()
            .title("Dividir el segmento")
            .transient_for(&self.window)
            .modal(true)
            .destroy_with_parent(true)
            .default_width(280)
            .child(&root)
            .build();
        let label = gtk::Label::new(Some("Partes iguales"));
        label.set_xalign(0.0);
        let count = gtk::SpinButton::with_range(2.0, f64::from(Division::MAX_PARTS), 1.0);
        count.set_value(f64::from(parts));
        count.set_numeric(true);
        let apply = gtk::Button::with_label("Aplicar");
        apply.add_css_class("suggested-action");
        root.append(&label);
        root.append(&count);
        root.append(&apply);
        apply.connect_clicked(glib::clone!(
            #[weak(rename_to = ui)]
            self,
            #[weak]
            window,
            #[weak]
            count,
            move |_| {
                count.update();
                let result = {
                    let mut st = ui.state.borrow_mut();
                    let Some(Shape::Division(d)) = st
                        .editor
                        .document()
                        .image(image)
                        .and_then(|img| img.measurement(id))
                        .map(|m| m.shape())
                    else {
                        return;
                    };
                    let points = d.points();
                    Division::new(points[0], points[1], count.value_as_int() as u16)
                        .and_then(|d| st.editor.set_shape(image, id, Shape::Division(d)))
                };
                if let Err(error) = result {
                    ui.toast(&error.to_string());
                }
                window.close();
                ui.refresh_later();
            }
        ));
        window.present();
    }
}
