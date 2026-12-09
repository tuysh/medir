//! Popover de calibración: aparece junto al último punto trazado y pide qué
//! se ha marcado y cuánto mide de verdad.

use std::cell::Cell;
use std::rc::Rc;

use gtk::prelude::*;
use gtk::{gdk, glib};
use medidas_core::presets::{average_adult_stature, presets_in};
use medidas_core::{LengthUnit, Point, Preset, PresetFamily, RealLength, ReferenceSource, Unit};

use crate::hit::Owner;
use crate::state::Tool;
use crate::ui::Ui;

const KINDS: [&str; 4] = [
    "Altura del personaje",
    "Objeto con nombre",
    "Catálogo: objetos",
    "Catálogo: cuerpo humano",
];

/// Interpreta un número escrito con coma o con punto decimal.
pub fn parse_number(text: &str) -> Option<f64> {
    let v: f64 = text.trim().replace(',', ".").parse().ok()?;
    v.is_finite().then_some(v)
}

fn presets_for(kind: u32) -> Vec<&'static Preset> {
    match kind {
        2 => presets_in(PresetFamily::Object).collect(),
        3 => presets_in(PresetFamily::Anthropometric).collect(),
        _ => Vec::new(),
    }
}

/// Estatura conocida del personaje (si ya hay una referencia de altura) o,
/// si no, la de un adulto medio.
fn known_stature(ui: &Ui) -> (RealLength, bool) {
    let st = ui.state.borrow();
    st.active_image()
        .and_then(|img| {
            img.references()
                .iter()
                .find(|r| matches!(r.source(), ReferenceSource::CharacterHeight))
                .and_then(|r| r.real_length())
        })
        .map_or((average_adult_stature(), true), |l| (l, false))
}

/// Cierra el popover de calibración si está abierto (Esc). `true` si había
/// uno.
pub fn close_open(ui: &Ui) -> bool {
    let mut child = ui.canvas.first_child();
    while let Some(w) = child {
        if let Some(p) = w.downcast_ref::<gtk::Popover>() {
            if p.is_visible() {
                p.popdown();
                return true;
            }
        }
        child = w.next_sibling();
    }
    false
}

/// Abierto con un clic, el popover no se cierra con clics fuera durante el
/// intervalo de doble clic: el segundo clic de un doble clic sobre el último
/// punto llega al lienzo (que lo ignora mientras el popover está abierto) en
/// vez de cerrarlo y cancelar. Esc lo cierra siempre.
pub fn show(ui: &Rc<Ui>, path: Vec<Point>, by_click: bool) {
    let Some(last) = path.last().copied() else {
        return;
    };
    let (anchor, has_height) = {
        let st = ui.state.borrow();
        let has_height = st.active_image().is_some_and(|i| {
            i.references()
                .iter()
                .any(|r| matches!(r.source(), ReferenceSource::CharacterHeight))
        });
        (st.view.to_screen(last), has_height)
    };

    if std::mem::replace(&mut ui.state.borrow_mut().calibration_open, true) {
        return;
    }
    let popover = gtk::Popover::new();
    popover.set_parent(&ui.canvas);
    popover.set_pointing_to(Some(&gdk::Rectangle::new(
        anchor.0 as i32 - 4,
        anchor.1 as i32 - 4,
        8,
        8,
    )));
    popover.set_position(gtk::PositionType::Right);

    let form = gtk::Box::new(gtk::Orientation::Vertical, 8);
    form.set_margin_top(10);
    form.set_margin_bottom(10);
    form.set_margin_start(10);
    form.set_margin_end(10);
    form.set_width_request(300);
    let title = gtk::Label::new(Some("¿Qué has marcado?"));
    title.add_css_class("heading");
    title.set_xalign(0.0);
    form.append(&title);

    let kind_drop = gtk::DropDown::from_strings(&KINDS);
    kind_drop.set_selected(if has_height { 1 } else { 0 });
    form.append(&kind_drop);

    let name_entry = gtk::Entry::new();
    name_entry.set_placeholder_text(Some("Nombre del objeto (p. ej. puerta)"));
    form.append(&name_entry);

    let preset_model = gtk::StringList::new(&[]);
    let preset_drop = gtk::DropDown::new(Some(preset_model.clone()), gtk::Expression::NONE);
    form.append(&preset_drop);

    let length_row = gtk::Box::new(gtk::Orientation::Horizontal, 6);
    let length_entry = gtk::Entry::new();
    length_entry.set_placeholder_text(Some("Longitud real"));
    length_entry.set_hexpand(true);
    length_entry.set_input_purpose(gtk::InputPurpose::Number);
    let unit_names: Vec<&str> = LengthUnit::ALL.iter().map(|u| u.name()).collect();
    let unit_drop = gtk::DropDown::from_strings(&unit_names);
    unit_drop.set_selected(1); // centímetros
    length_row.append(&length_entry);
    length_row.append(&unit_drop);
    form.append(&length_row);

    let info = gtk::Label::new(None);
    wrap_within_form(&info);
    info.add_css_class("dim-label");
    form.append(&info);

    let error = gtk::Label::new(None);
    wrap_within_form(&error);
    error.add_css_class("error");
    error.set_visible(false);
    form.append(&error);

    let buttons = gtk::Box::new(gtk::Orientation::Horizontal, 6);
    buttons.set_halign(gtk::Align::End);
    let more = gtk::Button::with_label("Seguir trazando");
    more.set_tooltip_text(Some("Añade más puntos al camino (poses no rectas)"));
    more.add_css_class("flat");
    let accept = gtk::Button::with_label("Aceptar");
    accept.add_css_class("suggested-action");
    buttons.append(&more);
    buttons.append(&accept);
    form.append(&buttons);
    popover.set_child(Some(&form));
    popover.set_default_widget(Some(&accept));

    // Se ha aceptado o se ha elegido «Seguir trazando»: cerrar el popover
    // ya no cancela el trazo.
    let resolved = Rc::new(Cell::new(false));

    // Muestra solo los campos que corresponden al tipo elegido. Todas las
    // closures de este popover capturan sus widgets y la `Ui` débiles: si
    // no, formarían ciclos y el popover no se liberaría nunca.
    let update = Rc::new(glib::clone!(
        #[weak]
        ui,
        #[weak]
        kind_drop,
        #[weak]
        name_entry,
        #[weak]
        preset_drop,
        #[weak]
        preset_model,
        #[weak]
        length_row,
        #[weak]
        info,
        move |rebuild_presets: bool| {
            let kind = kind_drop.selected();
            let catalog = kind >= 2;
            name_entry.set_visible(kind == 1);
            preset_drop.set_visible(catalog);
            length_row.set_visible(!catalog);
            let presets = presets_for(kind);
            if rebuild_presets {
                let names: Vec<&str> = presets.iter().map(|p| p.name).collect();
                preset_model.splice(0, preset_model.n_items(), &names);
            }
            let text = match presets.get(preset_drop.selected() as usize) {
                Some(preset) if catalog => preset_info(&ui, preset),
                _ => String::new(),
            };
            info.set_visible(!text.is_empty());
            info.set_text(&text);
        }
    ));
    update(true);
    {
        let update = update.clone();
        kind_drop.connect_selected_notify(move |_| update(true));
    }
    {
        let update = update.clone();
        preset_drop.connect_selected_notify(move |_| update(false));
    }
    for drop in [&kind_drop, &preset_drop, &unit_drop] {
        release_pointer_when_list_closes(drop);
    }

    // Aceptar.
    let do_accept = Rc::new(glib::clone!(
        #[weak]
        ui,
        #[weak]
        popover,
        #[weak]
        kind_drop,
        #[weak]
        name_entry,
        #[weak]
        preset_drop,
        #[weak]
        length_entry,
        #[weak]
        unit_drop,
        #[weak]
        error,
        #[strong]
        resolved,
        move || {
            let fail = |msg: &str| {
                error.set_text(msg);
                error.set_visible(true);
            };
            let kind = kind_drop.selected();
            let Some(image) = ui.state.borrow().active else {
                return;
            };
            // Qué referencia se añade: se decide antes de tocar el editor.
            let (source, length) = if kind >= 2 {
                let presets = presets_for(kind);
                let Some(preset) = presets.get(preset_drop.selected() as usize) else {
                    return;
                };
                let (stature, _) = known_stature(&ui);
                match preset.real_length(Some(stature)) {
                    Ok(len) => (preset.source(), len),
                    Err(e) => return fail(&e.to_string()),
                }
            } else {
                let Some(value) = parse_number(length_entry.text().as_str()) else {
                    fail("Escribe la longitud real como un número (p. ej. 170).");
                    return;
                };
                let unit = LengthUnit::ALL[unit_drop.selected() as usize % LengthUnit::ALL.len()];
                let length = match RealLength::new(value, unit) {
                    Ok(l) => l,
                    Err(e) => return fail(&e.to_string()),
                };
                let source = if kind == 0 {
                    ReferenceSource::CharacterHeight
                } else {
                    ReferenceSource::Object {
                        name: name_entry.text().to_string(),
                    }
                };
                (source, length)
            };
            let pending = ui.state.borrow().pending.clone();
            // Añadir la referencia y, si es la primera calibración, pasar a
            // mostrar unidades reales (el feedback inmediato que se espera)
            // es un solo paso de deshacer.
            let result = ui.state.borrow_mut().editor.group(|ed| {
                let id = ed.add_reference(image, source, pending, length)?;
                let pixels = ed
                    .document()
                    .image(image)
                    .is_some_and(|i| i.display_unit() == Unit::Pixel);
                if pixels {
                    ed.set_display_unit(image, Unit::Length(length.unit()))?;
                }
                Ok(id)
            });
            let id = match result {
                Ok(id) => id,
                Err(e) => return fail(&e.to_string()),
            };
            resolved.set(true);
            popover.popdown();
            {
                let mut st = ui.state.borrow_mut();
                st.pending.clear();
                st.last_click = None;
                st.tool = Tool::Select;
                st.selection = Some(Owner::Reference(id));
            }
            let warning = {
                let st = ui.state.borrow();
                st.editor
                    .document()
                    .calibration(image)
                    .filter(|c| c.should_warn())
                    .map(|c| (c.discrepancy() * 100.0).round())
            };
            match warning {
                Some(pct) => ui.toast(&format!("Las referencias difieren un {pct} %")),
                None => ui.toast_undo("Escala definida"),
            }
            ui.refresh();
        }
    ));
    {
        let f = do_accept.clone();
        accept.connect_clicked(move |_| f());
    }
    {
        let f = do_accept.clone();
        length_entry.connect_activate(move |_| f());
    }
    name_entry.connect_activate(move |_| do_accept());
    more.connect_clicked(glib::clone!(
        #[weak]
        popover,
        #[strong]
        resolved,
        move |_| {
            resolved.set(true);
            popover.popdown();
        }
    ));

    // Se está cambiando `autohide` (ver abajo): ese cierre no es del usuario.
    let switching = Rc::new(Cell::new(false));
    popover.connect_closed(glib::clone!(
        #[weak]
        ui,
        #[strong]
        resolved,
        #[strong]
        switching,
        move |p| {
            if switching.get() {
                return;
            }
            if !resolved.get() {
                // Cerrar sin aceptar (Esc, clic fuera) cancela el trazo.
                ui.state.borrow_mut().pending.clear();
                ui.refresh_chrome();
                ui.canvas.queue_draw();
            }
            ui.state.borrow_mut().calibration_open = false;
            // Se suelta fuera de su propia señal; sin ciclos, al quitarle el
            // padre se libera con todo su contenido.
            // El foco vuelve al lienzo antes de soltar el popover: si se
            // queda en su campo de texto, GTK conserva a veces una referencia
            // y el popover no se libera (comprobado con
            // `gui_calibration_popover_is_released`).
            ui.canvas.grab_focus();
            let p = p.clone();
            glib::idle_add_local_once(move || {
                // Oculto pero aún realizado, el popover puede haber recibido
                // el foco de puntero de la ventana (GTK entrega a su
                // superficie un movimiento sintético que quedó pedido
                // mientras tenía el puntero encima). Sin padre se queda sin
                // superficie y, si algo lo mantiene vivo, la siguiente
                // recolocación de la ventana la desreferencia (SIGSEGV en
                // `gtk_window_native_layout`, GTK 4.14). Desactivarlo obliga
                // a GTK a reelegir ese foco en la ventana antes de soltarlo.
                p.set_sensitive(false);
                p.unparent();
            });
        }
    ));
    if by_click {
        popover.set_autohide(false);
        let ms = gtk::Settings::default()
            .map_or(400, |s| s.gtk_double_click_time())
            .max(0) as u64;
        glib::timeout_add_local_once(
            std::time::Duration::from_millis(ms),
            glib::clone!(
                #[weak]
                ui,
                #[weak]
                popover,
                #[strong]
                switching,
                move || {
                    if !popover.is_visible() {
                        return;
                    }
                    // En GTK 4.14 cambiar `autohide` desrealiza el popover (su
                    // superficie se crea con ese valor) y con él visible lo
                    // oculta: se cierra y se vuelve a abrir ya con `autohide`,
                    // conservando lo escrito y el foco.
                    let focus = GtkWindowExt::focus(&ui.window).filter(|f| f.is_ancestor(&popover));
                    switching.set(true);
                    popover.popdown();
                    popover.set_autohide(true);
                    switching.set(false);
                    popover.popup();
                    if let Some(f) = focus {
                        f.grab_focus();
                    }
                }
            ),
        );
    }
    let target = if kind_drop.selected() == 1 {
        name_entry.upcast::<gtk::Widget>()
    } else {
        length_entry.upcast::<gtk::Widget>()
    };
    popover.connect_show(glib::clone!(
        #[weak]
        target,
        move |_| {
            target.grab_focus();
        }
    ));
    popover.popup();
}

/// Rodeo para un fallo de GTK 4.14 con un desplegable dentro de un popover.
///
/// Al cerrarse la lista de un `DropDown` con el puntero encima, GTK sigue
/// dando el puntero por dentro de ella. Si entonces el popover se recoloca
/// (aquí, al cambiar los campos según lo elegido), GTK pide un movimiento
/// sintético sobre esa lista ya oculta; cuando llega, la lista vuelve a ser
/// el destino del puntero y la siguiente pulsación sobre otro control del
/// popover que caiga dentro de su antiguo rectángulo se le entrega a ella y
/// se pierde (había que pulsar dos veces).
///
/// Al cerrarse la lista, y antes del siguiente fotograma, se obliga a GTK a
/// reelegir el destino del puntero (cambiar la sensibilidad lo hace) y se
/// destruye la superficie de la lista, que se vuelve a crear al abrirla: sin
/// superficie no puede recibir movimientos sintéticos.
fn release_pointer_when_list_closes(drop: &gtk::DropDown) {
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

/// Ajuste de línea para los textos del formulario (información del catálogo
/// y errores). Sin límite de ancho natural, un texto largo pide una sola
/// línea y ensancha el popover a más del doble: se sale de la ventana y,
/// donde el escritorio limita el tamaño de las ventanas emergentes, GTK lo
/// cierra porque el contenido no cabe (se pierde el trazo). Con el ancho
/// natural mínimo, el texto parte línea dentro del ancho del formulario y el
/// popover solo crece en alto.
fn wrap_within_form(label: &gtk::Label) {
    label.set_wrap(true);
    label.set_xalign(0.0);
    label.set_width_chars(1);
    label.set_max_width_chars(1);
}

/// Texto informativo de un elemento del catálogo.
fn preset_info(ui: &Ui, preset: &Preset) -> String {
    let (stature, assumed) = known_stature(ui);
    match preset.real_length(Some(stature)) {
        Ok(len) => {
            let mut t = format!("Longitud real: {len}");
            if preset.approximate {
                t.push_str(" (aproximada)");
            }
            if assumed
                && matches!(
                    preset.value,
                    medidas_core::PresetValue::FractionOfStature { .. }
                )
            {
                t.push_str(&format!(
                    ". Se usa la estatura media ({stature}); marca antes la altura del personaje para afinar"
                ));
            }
            t
        }
        Err(e) => e.to_string(),
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn numbers_accept_comma_and_dot() {
        assert_eq!(parse_number("170"), Some(170.0));
        assert_eq!(parse_number(" 1,75 "), Some(1.75));
        assert_eq!(parse_number("1.75"), Some(1.75));
        assert_eq!(parse_number("abc"), None);
        assert_eq!(parse_number("inf"), None);
        assert_eq!(parse_number(""), None);
    }
}
