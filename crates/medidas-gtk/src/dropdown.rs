//! Rodeo para un fallo de GTK 4.14 (X11) con los desplegables.
//!
//! Al cerrarse la lista de un `DropDown` con el puntero encima, GTK sigue
//! dando el puntero por dentro de ella. Si justo entonces la ventana o el
//! popover que contiene el desplegable se redistribuye (aquí casi siempre:
//! elegir una opción cambia textos o campos), GTK pide un movimiento
//! sintético sobre esa lista ya oculta. Cuando llega, la lista vuelve a ser
//! el destino del puntero, y la siguiente pulsación sobre cualquier control
//! que caiga dentro de su antiguo rectángulo se le entrega a ella y se
//! pierde: había que pulsar dos veces.
//!
//! **Todo `DropDown` de la aplicación debe pasar por
//! [`release_pointer_when_list_closes`]** al crearse. Los tests de interfaz
//! no simulan clics reales, así que el clic perdido solo se comprueba con
//! `xdotool` sobre Xvfb; los tests de interfaz
//! `gui_dropdown_lists_release_surface_on_close` y
//! `gui_calibration_dropdown_lists_release_surface_on_close` vigilan el
//! mecanismo.

use gtk::glib;
use gtk::prelude::*;

/// Al cerrarse la lista de `drop`, y antes del siguiente fotograma, obliga a
/// GTK a reelegir el destino del puntero (cambiar la sensibilidad lo hace) y
/// destruye la superficie de la lista, que se vuelve a crear al abrirla: sin
/// superficie no puede recibir movimientos sintéticos.
pub fn release_pointer_when_list_closes(drop: &gtk::DropDown) {
    let mut child = drop.first_child();
    while let Some(w) = child {
        if let Some(list) = w.downcast_ref::<gtk::Popover>() {
            list.connect_closed(|list| {
                let list = list.downgrade();
                glib::idle_add_local_full(glib::Priority::HIGH, move || {
                    if let Some(list) = list.upgrade() {
                        if !list.is_visible() {
                            list.set_sensitive(false);
                            list.set_sensitive(true);
                            WidgetExt::unrealize(&list);
                        }
                    }
                    glib::ControlFlow::Break
                });
            });
        }
        child = w.next_sibling();
    }
}
