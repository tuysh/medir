//! Construcción de la ventana: cabecera, estado vacío, paleta, lienzo,
//! paneles laterales, atajos y arrastrar y soltar.

use std::cell::{Cell, RefCell};
use std::rc::Rc;

use gtk::prelude::*;
use gtk::{gdk, gio, glib, pango};

use crate::calibrate;
use crate::canvas::{self, Canvas};
use crate::icons::{icon, icon_button, tool_icon, Icon};
use crate::inspector::{self, Inspector};
use crate::paint::paint;
use crate::sidebar::{self, Sidebar};
use crate::state::{State, Tool};
use crate::ui::{GuideBar, Header, Toast, Ui};

/// Margen del texto de ayuda y de la barra del modo guiado.
const HINT_MARGIN: i32 = 10;

const CSS: &str = "
.banner { background: alpha(#ffd60a, 0.25); border-radius: 12px; padding: 8px 12px; margin: 10px; }
.hint { background: alpha(black, 0.6); color: white; border-radius: 12px; padding: 3px 12px; }
.guidebar { background: alpha(black, 0.6); border-radius: 10px; padding: 2px; }
.guidebar button { color: white; min-height: 24px; }
.guidebar button:disabled { opacity: 0.45; }
.toast { background: alpha(black, 0.85); color: white; border-radius: 14px; padding: 4px 6px 4px 14px; }
.toast button { color: #8ec5ff; }
.warning-text { color: #c98a00; }
.zoombar { background: alpha(black, 0.6); border-radius: 10px; padding: 2px; margin: 10px; }
.zoombar button { color: white; min-height: 24px; min-width: 24px; }
.palette { padding: 6px; }
";

/// Atajos globales (los de una sola tecla se tratan en `on_key`).
pub const ACCELS: [(&str, &[&str]); 12] = [
    ("win.open", &["<Primary>o"]),
    ("win.save", &["<Primary>s"]),
    ("win.save-as", &["<Primary><Shift>s"]),
    ("win.import", &["<Primary>i"]),
    ("win.undo", &["<Primary>z"]),
    ("win.redo", &["<Primary><Shift>z", "<Primary>y"]),
    ("win.compare", &["<Primary>l"]),
    ("win.fit", &["<Primary>0"]),
    ("win.actual", &["<Primary>1"]),
    (
        "win.zoom-in",
        &["<Primary>plus", "<Primary>equal", "<Primary>KP_Add"],
    ),
    ("win.zoom-out", &["<Primary>minus", "<Primary>KP_Subtract"]),
    ("win.quit", &["<Primary>q"]),
];

pub fn install_css() {
    let provider = gtk::CssProvider::new();
    provider.load_from_string(CSS);
    if let Some(display) = gdk::Display::default() {
        #[allow(deprecated)]
        gtk::style_context_add_provider_for_display(
            &display,
            &provider,
            gtk::STYLE_PROVIDER_PRIORITY_APPLICATION,
        );
    }
}

fn action(window: &gtk::ApplicationWindow, name: &str, f: impl Fn() + 'static) {
    let a = gio::SimpleAction::new(name, None);
    a.connect_activate(move |_, _| f());
    window.add_action(&a);
}

pub fn build(app: &gtk::Application) -> Rc<Ui> {
    let window = gtk::ApplicationWindow::new(app);
    window.set_default_size(1280, 800);
    window.set_title(Some("Medidas"));

    // ----- Cabecera -----
    let header_bar = gtk::HeaderBar::new();
    let title = gtk::Label::new(None);
    title.add_css_class("title");
    header_bar.set_title_widget(Some(&title));

    let open = icon_button(Icon::Open, "Abrir… (Ctrl+O)");
    open.set_action_name(Some("win.open"));
    let import = icon_button(Icon::Import, "Importar imagen… (Ctrl+I)");
    import.set_action_name(Some("win.import"));
    let undo = icon_button(Icon::Undo, "Deshacer (Ctrl+Z)");
    let redo = icon_button(Icon::Redo, "Rehacer (Ctrl+Mayús+Z)");
    let history = gtk::Box::new(gtk::Orientation::Horizontal, 0);
    history.add_css_class("linked");
    history.append(&undo);
    history.append(&redo);
    header_bar.pack_start(&open);
    header_bar.pack_start(&import);
    header_bar.pack_start(&history);
    let compare = icon_button(Icon::Compare, "Comparativa (Ctrl+L)");
    compare.set_action_name(Some("win.compare"));
    header_bar.pack_start(&compare);

    let save = gtk::Button::with_label("Guardar");
    save.set_tooltip_text(Some("Guardar (Ctrl+S)"));
    save.set_action_name(Some("win.save"));
    let menu = gio::Menu::new();
    menu.append(Some("Guardar como…"), Some("win.save-as"));
    let export = gio::Menu::new();
    export.append(Some("Tabla CSV…"), Some("win.export-csv"));
    export.append(Some("Ficha en texto…"), Some("win.export-text"));
    export.append(Some("Imagen anotada SVG…"), Some("win.export-svg"));
    export.append(Some("Copiar ficha"), Some("win.copy-report"));
    menu.append_submenu(Some("Exportar ficha"), &export);
    let more = gtk::MenuButton::new();
    more.set_child(Some(&icon(Icon::Menu)));
    more.set_menu_model(Some(&menu));
    more.set_tooltip_text(Some("Más acciones"));
    let save_group = gtk::Box::new(gtk::Orientation::Horizontal, 0);
    save_group.add_css_class("linked");
    save_group.append(&save);
    save_group.append(&more);
    header_bar.pack_end(&save_group);
    window.set_titlebar(Some(&header_bar));

    // ----- Estado vacío -----
    let empty = gtk::Box::new(gtk::Orientation::Vertical, 12);
    empty.set_halign(gtk::Align::Center);
    empty.set_valign(gtk::Align::Center);
    let big = gtk::Label::new(Some("Mide a tus personajes"));
    big.add_css_class("title-1");
    let sub = gtk::Label::new(Some(
        "Importa una imagen para empezar. También puedes soltar aquí un archivo de imagen o un documento .lum.",
    ));
    sub.set_wrap(true);
    sub.set_justify(gtk::Justification::Center);
    sub.set_max_width_chars(48);
    sub.add_css_class("dim-label");
    let main_button = gtk::Button::with_label("Importar imagen…");
    main_button.add_css_class("suggested-action");
    main_button.add_css_class("pill");
    main_button.set_halign(gtk::Align::Center);
    main_button.set_action_name(Some("win.import"));
    empty.append(&big);
    empty.append(&sub);
    empty.append(&main_button);

    // ----- Paleta de herramientas -----
    let palette_box = gtk::Box::new(gtk::Orientation::Vertical, 2);
    palette_box.add_css_class("palette");
    let mut palette: Vec<(Tool, gtk::ToggleButton)> = Vec::new();
    for tool in Tool::ALL {
        let button = gtk::ToggleButton::new();
        button.set_child(Some(&tool_icon(tool)));
        button.set_focus_on_click(false);
        button.set_tooltip_text(Some(&format!(
            "{} ({})",
            tool.name(),
            tool.key().to_ascii_uppercase()
        )));
        if let Some((_, first)) = palette.first() {
            button.set_group(Some(first));
        }
        if matches!(tool, Tool::Measure(_)) && palette.len() == 2 {
            let sep = gtk::Separator::new(gtk::Orientation::Horizontal);
            sep.set_margin_top(4);
            sep.set_margin_bottom(4);
            palette_box.append(&sep);
        }
        palette_box.append(&button);
        palette.push((tool, button));
    }

    // ----- Lienzo con avisos superpuestos -----
    let canvas = Canvas::new();
    let overlay = gtk::Overlay::new();
    overlay.set_child(Some(&canvas));
    overlay.set_hexpand(true);

    let banner = gtk::Revealer::new();
    banner.set_transition_type(gtk::RevealerTransitionType::SlideDown);
    banner.set_valign(gtk::Align::Start);
    banner.set_halign(gtk::Align::Center);
    let banner_box = gtk::Box::new(gtk::Orientation::Horizontal, 10);
    banner_box.add_css_class("banner");
    let banner_label = gtk::Label::new(Some(
        "Sin escala. Marca la altura del personaje o un objeto de tamaño conocido.",
    ));
    banner_label.set_wrap(true);
    let banner_calibrate = gtk::Button::with_label("Calibrar");
    banner_calibrate.add_css_class("suggested-action");
    let banner_close = icon_button(Icon::Close, "Ahora no");
    banner_close.add_css_class("flat");
    banner_box.append(&banner_label);
    banner_box.append(&banner_calibrate);
    banner_box.append(&banner_close);
    banner.set_child(Some(&banner_box));
    overlay.add_overlay(&banner);

    let hint = gtk::Label::new(None);
    hint.add_css_class("hint");
    hint.set_xalign(0.0);
    hint.set_can_target(false);
    // Barra del modo guiado de la ficha, junto al texto de ayuda.
    let guide_root = gtk::Box::new(gtk::Orientation::Horizontal, 0);
    guide_root.add_css_class("guidebar");
    guide_root.set_visible(false);
    let guide_button = |label: &str, tip: &str| {
        let b = gtk::Button::with_label(label);
        b.add_css_class("flat");
        b.set_focus_on_click(false);
        b.set_tooltip_text(Some(tip));
        guide_root.append(&b);
        b
    };
    let guide_back = guide_button("Atrás", "Vuelve al punto anterior (Retroceso)");
    let guide_skip = guide_button("Saltar", "Salta este punto (S)");
    let guide_finish = guide_button("Terminar", "Crea la ficha con lo marcado (Intro)");
    // El texto de ayuda es hijo propio del overlay y nunca acepta clics;
    // una sola línea con elipsis (alto fijo). Su posición la fija
    // `connect_get_child_position` (más abajo, cuando existe la barra de
    // zoom) para que nunca la invada.
    hint.set_wrap(false);
    hint.set_ellipsize(pango::EllipsizeMode::End);
    hint.set_max_width_chars(-1);
    overlay.add_overlay(&hint);
    // La fila de botones es otro hijo, justo encima del texto; solo los
    // botones (y su píldora) aceptan clics, el resto pasa al lienzo.
    overlay.add_overlay(&guide_root);

    let toast_revealer = gtk::Revealer::new();
    toast_revealer.set_transition_type(gtk::RevealerTransitionType::SlideUp);
    toast_revealer.set_halign(gtk::Align::Center);
    toast_revealer.set_valign(gtk::Align::End);
    toast_revealer.set_margin_bottom(46);
    let toast_box = gtk::Box::new(gtk::Orientation::Horizontal, 8);
    toast_box.add_css_class("toast");
    let toast_label = gtk::Label::new(None);
    toast_label.set_wrap(true);
    toast_label.set_max_width_chars(70);
    let toast_button = gtk::Button::with_label("Deshacer");
    toast_button.add_css_class("flat");
    toast_button.set_visible(false);
    toast_box.append(&toast_label);
    toast_box.append(&toast_button);
    toast_revealer.set_child(Some(&toast_box));
    overlay.add_overlay(&toast_revealer);

    let zoombar = gtk::Box::new(gtk::Orientation::Horizontal, 0);
    zoombar.add_css_class("zoombar");
    zoombar.set_halign(gtk::Align::End);
    zoombar.set_valign(gtk::Align::End);
    for (label, tip, act) in [
        ("−", "Alejar (−)", "win.zoom-out"),
        ("Ajustar", "Ajustar a la ventana (Ctrl+0)", "win.fit"),
        ("100 %", "Tamaño real (Ctrl+1)", "win.actual"),
        ("+", "Acercar (+)", "win.zoom-in"),
    ] {
        let b = gtk::Button::with_label(label);
        b.add_css_class("flat");
        b.set_focus_on_click(false);
        b.set_tooltip_text(Some(tip));
        b.set_action_name(Some(act));
        zoombar.append(&b);
    }
    overlay.add_overlay(&zoombar);

    // Texto de ayuda y fila del modo guiado: a la izquierda, abajo, con el
    // ancho que deja libre la barra de zoom (su ancho real más márgenes y
    // una separación); si no cabe, el texto se recorta con elipsis.
    overlay.connect_get_child_position(glib::clone!(
        #[weak]
        guide_root,
        #[weak]
        hint,
        #[weak]
        zoombar,
        #[upgrade_or]
        None,
        move |overlay, child| {
            let is_hint = child == hint.upcast_ref::<gtk::Widget>();
            let is_bar = child == guide_root.upcast_ref::<gtk::Widget>();
            if !is_hint && !is_bar {
                return None;
            }
            let (_, zoom) = zoombar.preferred_size();
            let avail =
                (overlay.width() - zoom.width() - 2 * HINT_MARGIN - 8 - HINT_MARGIN).max(40);
            let (_, text) = hint.preferred_size();
            let bottom = overlay.height() - HINT_MARGIN;
            let (w, h, y) = if is_hint {
                (
                    text.width().min(avail),
                    text.height(),
                    bottom - text.height(),
                )
            } else {
                // Por encima de la fila inferior entera (texto y barra de
                // zoom): nunca comparte franja con ella. Ancho natural,
                // nunca menos que el mínimo.
                let (min, nat) = guide_root.preferred_size();
                let top =
                    (bottom - text.height()).min(overlay.height() - zoom.height() - HINT_MARGIN);
                let w = nat.width().min(overlay.width() - 2 * HINT_MARGIN);
                (w.max(min.width()), nat.height(), top - 6 - nat.height())
            };
            Some(gtk::gdk::Rectangle::new(HINT_MARGIN, y.max(0), w, h))
        }
    ));

    // ----- Paneles y composición -----
    let sidebar = Sidebar::new();
    let inspector = Inspector::new();
    let work = gtk::Box::new(gtk::Orientation::Horizontal, 0);
    work.append(&sidebar.root);
    work.append(&gtk::Separator::new(gtk::Orientation::Vertical));
    let palette_scroll = gtk::ScrolledWindow::builder()
        .hscrollbar_policy(gtk::PolicyType::Never)
        .vscrollbar_policy(gtk::PolicyType::Automatic)
        .propagate_natural_width(true)
        .child(&palette_box)
        .build();
    work.append(&palette_scroll);

    work.append(&gtk::Separator::new(gtk::Orientation::Vertical));
    work.append(&overlay);
    work.append(&gtk::Separator::new(gtk::Orientation::Vertical));
    work.append(&inspector.root);

    let stack = gtk::Stack::new();
    stack.add_named(&empty, Some("empty"));
    stack.add_named(&work, Some("work"));
    window.set_child(Some(&stack));

    let ui = Rc::new(Ui {
        window: window.clone(),
        state: RefCell::new(State::new()),
        updating: Cell::new(false),
        last_row_action: Cell::new(None),
        canvas: canvas.clone(),
        header: Header {
            title,
            undo: undo.clone(),
            redo: redo.clone(),
            save,
        },
        stack,
        palette,
        banner,
        hint,
        guide: GuideBar {
            root: guide_root,
            back: guide_back,
            skip: guide_skip,
            finish: guide_finish,
        },
        toast: Toast {
            revealer: toast_revealer,
            label: toast_label,
            button: toast_button.clone(),
            generation: Cell::new(0),
            undo: Cell::new(None),
        },
        sidebar,
        inspector,
        compare: RefCell::new(None),
    });

    connect(
        &ui,
        &banner_calibrate,
        &banner_close,
        &toast_button,
        &undo,
        &redo,
    );
    ui.refresh_all();
    ui
}

fn connect(
    ui: &Rc<Ui>,
    banner_calibrate: &gtk::Button,
    banner_close: &gtk::Button,
    toast_button: &gtk::Button,
    undo: &gtk::Button,
    redo: &gtk::Button,
) {
    let window = &ui.window;

    // Pintado y eventos del lienzo.
    ui.canvas.set_paint(glib::clone!(
        #[weak]
        ui,
        move |snap, w, h| paint(&ui, snap, w, h)
    ));
    canvas::connect(ui);
    sidebar::connect(ui);
    inspector::connect(ui);

    // Acciones y atajos.
    let a = |name: &str, f: fn(&Rc<Ui>)| {
        action(
            window,
            name,
            glib::clone!(
                #[weak]
                ui,
                move || f(&ui)
            ),
        );
    };
    a("open", Ui::open_dialog);
    a("save", Ui::save);
    a("save-as", Ui::save_as);
    a("export-csv", Ui::export_csv);
    a("export-text", Ui::export_text);
    a("export-svg", Ui::export_svg);
    a("copy-report", Ui::copy_report);
    a("import", Ui::import_dialog);
    // Con el foco en un campo de texto, Ctrl+Z/Ctrl+Mayús+Z son del campo.
    a("undo", |u| {
        if !text_undo(u, "text.undo") {
            u.undo();
        }
    });
    a("redo", |u| {
        if !text_undo(u, "text.redo") {
            u.redo();
        }
    });
    a("compare", Ui::show_compare);
    a("fit", Ui::zoom_fit);
    a("actual", Ui::zoom_actual);
    a("zoom-in", |u| u.zoom_step(1.25));
    a("zoom-out", |u| u.zoom_step(0.8));
    a("quit", |u| u.window.close());

    ui.guide.back.connect_clicked(glib::clone!(
        #[weak]
        ui,
        move |_| ui.sheet_back()
    ));
    ui.guide.skip.connect_clicked(glib::clone!(
        #[weak]
        ui,
        move |_| ui.sheet_skip()
    ));
    ui.guide.finish.connect_clicked(glib::clone!(
        #[weak]
        ui,
        move |_| ui.sheet_finish()
    ));

    undo.connect_clicked(glib::clone!(
        #[weak]
        ui,
        move |_| ui.undo()
    ));
    redo.connect_clicked(glib::clone!(
        #[weak]
        ui,
        move |_| ui.redo()
    ));

    // Paleta.
    for (tool, button) in &ui.palette {
        let tool = *tool;
        button.connect_toggled(glib::clone!(
            #[weak]
            ui,
            move |b| {
                if b.is_active() && !ui.updating.get() {
                    ui.set_tool(tool);
                }
            }
        ));
    }

    // Aviso de escala.
    banner_calibrate.connect_clicked(glib::clone!(
        #[weak]
        ui,
        move |_| ui.set_tool(Tool::Calibrate)
    ));
    banner_close.connect_clicked(glib::clone!(
        #[weak]
        ui,
        move |_| {
            // Se copia el id antes: un `if let` sobre `borrow()` mantendría
            // el préstamo vivo dentro del bloque.
            let active = ui.state.borrow().active;
            if let Some(id) = active {
                ui.state.borrow_mut().banner_dismissed.insert(id);
            }
            ui.refresh_chrome();
        }
    ));
    toast_button.connect_clicked(glib::clone!(
        #[weak]
        ui,
        move |_| ui.toast_undo_clicked()
    ));

    // Teclado: herramientas, Supr, Esc, Intro, zoom y espacio para desplazar.
    let keys = gtk::EventControllerKey::new();
    keys.connect_key_pressed(glib::clone!(
        #[weak]
        ui,
        #[upgrade_or]
        glib::Propagation::Proceed,
        move |_, key, _, mods| on_key(&ui, key, mods)
    ));
    keys.connect_key_released(glib::clone!(
        #[weak]
        ui,
        move |_, key, _, _| {
            if key == gdk::Key::space {
                release_space(&ui);
            }
        }
    ));
    window.add_controller(keys);
    // Si la ventana pierde el foco con el espacio pulsado, nunca llega la
    // tecla soltada: no debe quedarse en modo desplazar.
    window.connect_is_active_notify(glib::clone!(
        #[weak]
        ui,
        move |w| {
            if !w.is_active() {
                release_space(&ui);
            }
        }
    ));

    // Cierre con confirmación.
    window.connect_close_request(glib::clone!(
        #[weak]
        ui,
        #[upgrade_or]
        glib::Propagation::Proceed,
        move |_| ui.request_close()
    ));

    // Arrastrar y soltar archivos.
    let drop = gtk::DropTarget::new(gdk::FileList::static_type(), gdk::DragAction::COPY);
    drop.connect_drop(glib::clone!(
        #[weak]
        ui,
        #[upgrade_or]
        false,
        move |_, value, _, _| {
            let Ok(list) = value.get::<gdk::FileList>() else {
                return false;
            };
            let paths: Vec<_> = list.files().iter().filter_map(|f| f.path()).collect();
            if paths.is_empty() {
                return false;
            }
            // Se aplaza: abrir o importar reconstruye la interfaz y avisa, y
            // no conviene hacerlo dentro de la señal de soltar.
            let ui = Rc::downgrade(&ui);
            glib::idle_add_local_once(move || {
                if let Some(ui) = ui.upgrade() {
                    ui.handle_dropped(paths);
                }
            });
            true
        }
    ));
    ui.stack.add_controller(drop);
}

fn release_space(ui: &Ui) {
    let was_down = std::mem::replace(&mut ui.state.borrow_mut().space_down, false);
    if was_down {
        ui.refresh_chrome();
    }
}

/// Envía `action` (`text.undo`/`text.redo`) al campo de texto con el foco.
/// Devuelve `false` si el foco no está en un campo de texto.
fn text_undo(ui: &Ui, action: &str) -> bool {
    let Some(focus) = GtkWindowExt::focus(&ui.window) else {
        return false;
    };
    if focus.is::<gtk::Text>() || focus.is::<gtk::TextView>() {
        let _ = focus.activate_action(action, None);
        true
    } else {
        false
    }
}

/// Las teclas sueltas (herramientas, Supr, Intro…) son atajos solo si el
/// foco no está en un control que las use: campos de texto, desplegables o
/// cualquier cosa dentro de un popover (p. ej. el de calibración).
fn focus_takes_keys(ui: &Ui) -> bool {
    GtkWindowExt::focus(&ui.window).is_some_and(|w| {
        w.is::<gtk::Text>()
            || w.is::<gtk::TextView>()
            || w.is::<gtk::Entry>()
            || w.is::<gtk::DropDown>()
            || w.ancestor(gtk::DropDown::static_type()).is_some()
            || w.ancestor(gtk::Popover::static_type()).is_some()
    })
}

fn on_key(ui: &Rc<Ui>, key: gdk::Key, mods: gdk::ModifierType) -> glib::Propagation {
    use glib::Propagation::{Proceed, Stop};
    // Esc cierra el popover de calibración aunque el foco no esté en él (y
    // mientras no se cierra con clics fuera, ver `calibrate::show`).
    if key == gdk::Key::Escape && mods.is_empty() && calibrate::close_open(ui) {
        return Stop;
    }
    if mods.intersects(gdk::ModifierType::CONTROL_MASK | gdk::ModifierType::ALT_MASK)
        || focus_takes_keys(ui)
        || !ui.state.borrow().has_images()
    {
        return Proceed;
    }
    match key {
        gdk::Key::Escape => ui.cancel(),
        // Con una ficha en curso, Retroceso vuelve al punto anterior.
        gdk::Key::BackSpace if sheet_in_progress(ui) => ui.sheet_back(),
        gdk::Key::Delete | gdk::Key::BackSpace | gdk::Key::KP_Delete => ui.delete_selection(),
        gdk::Key::Return | gdk::Key::KP_Enter => ui.finish_path(),
        gdk::Key::plus | gdk::Key::equal | gdk::Key::KP_Add => ui.zoom_step(1.25),
        gdk::Key::minus | gdk::Key::KP_Subtract => ui.zoom_step(0.8),
        gdk::Key::space => {
            let was_down = std::mem::replace(&mut ui.state.borrow_mut().space_down, true);
            if !was_down {
                ui.refresh_chrome();
            }
        }
        other if matches!(other.to_unicode(), Some('s' | 'S')) && sheet_in_progress(ui) => {
            ui.sheet_skip();
        }
        other => {
            let Some(tool) = other.to_unicode().and_then(Tool::from_key) else {
                return Proceed;
            };
            ui.set_tool(tool);
        }
    }
    Stop
}

/// Herramienta ficha activa con algo ya marcado o saltado.
fn sheet_in_progress(ui: &Rc<Ui>) -> bool {
    let st = ui.state.borrow();
    st.tool.is_sheet() && !st.sheet.is_empty()
}
