//! Pruebas de la interfaz real (necesitan un display). Construyen la `Ui`
//! completa e invocan sus operaciones de alto nivel o emiten las señales de
//! los widgets, sin herramientas de automatización de entrada.
//!
//! Van marcadas `#[ignore]`: abren una ventana y GTK solo admite un hilo por
//! proceso, así que se ejecutan de una en una:
//!
//! ```text
//! ./cargo-box test -p medidas-gtk gui_ -- --ignored --exact gui_tests::<nombre>
//! ```

use std::path::{Path, PathBuf};
use std::rc::Rc;

use glib::translate::IntoGlib;
use gtk::prelude::*;
use gtk::{gdk, gio, glib};
use medidas_core::{LengthUnit, Point, Shape, ToolKind, Unit};

use crate::hit::Owner;
use crate::state::Tool;
use crate::ui::Ui;
use crate::window;

fn setup() -> (gtk::Application, Rc<Ui>, PathBuf) {
    gtk::init().expect("hace falta un display para estas pruebas");
    let app = gtk::Application::new(
        Some("net.medidas.LunPruebas"),
        gio::ApplicationFlags::NON_UNIQUE,
    );
    app.register(gio::Cancellable::NONE).expect("registro");
    window::install_css();
    let ui = window::build(&app);
    ui.window.present();
    let dir = std::env::temp_dir().join(format!("medidas-gui-{}", std::process::id()));
    std::fs::create_dir_all(&dir).unwrap();
    (app, ui, dir)
}

fn pump() {
    let ctx = glib::MainContext::default();
    for _ in 0..50 {
        while ctx.iteration(false) {}
        std::thread::sleep(std::time::Duration::from_millis(5));
    }
}

fn png(dir: &Path, name: &str, w: i32, h: i32) -> PathBuf {
    let data = vec![180u8; (w * h * 4) as usize];
    let tex = gdk::MemoryTexture::new(
        w,
        h,
        gdk::MemoryFormat::R8g8b8a8,
        &glib::Bytes::from_owned(data),
        (w * 4) as usize,
    );
    let p = dir.join(name);
    std::fs::write(&p, tex.save_to_png_bytes()).unwrap();
    p
}

fn descendants(w: &gtk::Widget, out: &mut Vec<gtk::Widget>) {
    let mut c = w.first_child();
    while let Some(child) = c {
        out.push(child.clone());
        descendants(&child, out);
        c = child.next_sibling();
    }
}

fn find<T: IsA<gtk::Widget>>(root: &impl IsA<gtk::Widget>, pred: impl Fn(&T) -> bool) -> Option<T> {
    let mut all = Vec::new();
    descendants(root.upcast_ref(), &mut all);
    all.into_iter()
        .filter_map(|w| w.downcast::<T>().ok())
        .find(|w| pred(w))
}

fn button(root: &impl IsA<gtk::Widget>, label: &str) -> gtk::Button {
    find::<gtk::Button>(root, |b| b.label().is_some_and(|l| l == label))
        .unwrap_or_else(|| panic!("no hay botón «{label}»"))
}

fn measurements(ui: &Ui) -> usize {
    ui.state
        .borrow()
        .active_image()
        .map_or(0, |i| i.measurements().len())
}

fn add_distance(ui: &Rc<Ui>, a: (f64, f64), b: (f64, f64)) -> medidas_core::MeasurementId {
    let id = {
        let mut st = ui.state.borrow_mut();
        let img = st.active.unwrap();
        let shape = Shape::from_points(
            ToolKind::Distance,
            vec![Point::new(a.0, a.1), Point::new(b.0, b.1)],
        )
        .unwrap();
        st.editor.add_measurement(img, shape).unwrap()
    };
    ui.refresh_all();
    id
}

fn click_toast_undo(ui: &Ui) {
    assert!(
        ui.toast.button.is_visible(),
        "el aviso no ofrece deshacer: «{}»",
        ui.toast.label.text()
    );
    ui.toast.button.emit_clicked();
    pump();
}

fn rss_kb() -> u64 {
    std::fs::read_to_string("/proc/self/status")
        .ok()
        .and_then(|s| {
            s.lines()
                .find(|l| l.starts_with("VmRSS:"))
                .and_then(|l| l.split_whitespace().nth(1))
                .and_then(|v| v.parse().ok())
        })
        .unwrap_or(0)
}

#[test]
#[ignore = "necesita display; ejecutar de una en una"]
fn gui_banner_close_does_not_panic() {
    let (_app, ui, dir) = setup();
    ui.import_paths(vec![png(&dir, "a.png", 64, 48)]);
    assert!(ui.banner.reveals_child());
    let close = ui
        .banner
        .child()
        .and_then(|b| b.last_child())
        .and_then(|w| w.downcast::<gtk::Button>().ok())
        .unwrap();
    close.emit_clicked();
    assert!(!ui.banner.reveals_child());
}

#[test]
#[ignore = "necesita display; ejecutar de una en una"]
fn gui_distance_flow_undo_and_empty_state() {
    let (_app, ui, dir) = setup();
    ui.import_paths(vec![png(&dir, "a.png", 200, 100)]);
    assert!(ui.state.borrow().raster.is_some());
    ui.set_tool(Tool::Measure(ToolKind::Distance));
    // Doble clic sobre el primer punto: no debe duplicarlo.
    ui.canvas_click(10.0, 10.0, 1000);
    ui.canvas_click(10.0, 10.0, 1100);
    assert_eq!(ui.state.borrow().pending.len(), 1);
    ui.canvas_click(50.0, 10.0, 3000);
    assert_eq!(measurements(&ui), 1);
    let sel = ui.state.borrow().selection;
    assert!(matches!(sel, Some(Owner::Measurement(_))));
    assert_eq!(ui.inspector.meas_ids.borrow().len(), 1);

    ui.delete_selection();
    assert_eq!(measurements(&ui), 0);
    assert_eq!(ui.state.borrow().selection, None);
    click_toast_undo(&ui);
    assert_eq!(measurements(&ui), 1);

    // Supr sin selección no hace nada.
    ui.select(None);
    ui.delete_selection();
    assert_eq!(measurements(&ui), 1);

    // Deshacer hasta quitar la única imagen: estado vacío coherente.
    ui.undo();
    ui.undo();
    let st = ui.state.borrow();
    assert!(!st.has_images());
    assert!(st.active.is_none());
    assert!(st.raster.is_none(), "la textura sigue en memoria");
    assert_eq!(ui.stack.visible_child_name().as_deref(), Some("empty"));
}

#[test]
#[ignore = "necesita display; ejecutar de una en una"]
fn gui_head_ruler_three_clicks_and_undo() {
    let (_app, ui, dir) = setup();
    ui.import_paths(vec![png(&dir, "a.png", 200, 300)]);
    ui.set_tool(Tool::Measure(ToolKind::HeadRuler));
    ui.canvas_click(50.0, 20.0, 0);
    ui.canvas_click(50.0, 50.0, 1000);
    assert_eq!(measurements(&ui), 0);
    ui.canvas_click(50.0, 260.0, 2000);
    assert_eq!(measurements(&ui), 1);
    {
        let st = ui.state.borrow();
        let m = &st.active_image().unwrap().measurements()[0];
        assert!(matches!(m.shape(), Shape::HeadRuler(_)));
        assert_eq!(st.selection, Some(Owner::Measurement(m.id())));
    }
    pump();
    let line = find::<gtk::Label>(&ui.inspector.sel_box, |l| {
        l.text().starts_with("Canon más parecido")
    });
    assert!(line.is_some(), "el inspector no muestra el canon");

    ui.undo();
    assert_eq!(measurements(&ui), 0);
}

#[test]
#[ignore = "necesita display; ejecutar de una en una"]
fn gui_polyline_double_click() {
    let (_app, ui, dir) = setup();
    ui.import_paths(vec![png(&dir, "a.png", 200, 200)]);
    ui.set_tool(Tool::Measure(ToolKind::Polyline));
    ui.canvas_click(10.0, 10.0, 0);
    ui.canvas_click(60.0, 10.0, 1000);
    ui.canvas_click(60.0, 60.0, 2000);
    ui.canvas_click(60.0, 60.0, 2100);
    assert_eq!(measurements(&ui), 1);
    let pts = ui.state.borrow().active_image().unwrap().measurements()[0]
        .shape()
        .points()
        .len();
    assert_eq!(pts, 3, "el doble clic añadió un punto repetido");
    assert!(ui.state.borrow().pending.is_empty());
}

#[test]
#[ignore = "necesita display; ejecutar de una en una"]
fn gui_polyline_double_click_on_last_placed_point_finishes() {
    let (_app, ui, dir) = setup();
    ui.import_paths(vec![png(&dir, "a.png", 200, 200)]);
    ui.set_tool(Tool::Measure(ToolKind::Polyline));
    ui.canvas_click(10.0, 10.0, 0);
    ui.canvas_click(60.0, 10.0, 1000);
    // Pausa y doble clic sobre el último punto ya colocado.
    ui.canvas_click(60.0, 10.0, 3000);
    ui.canvas_click(60.0, 10.0, 3100);
    assert_eq!(
        measurements(&ui),
        1,
        "el doble clic no terminó la polilínea"
    );
}

#[test]
#[ignore = "necesita display; ejecutar de una en una"]
fn gui_ratio_same_measurement_twice() {
    let (_app, ui, dir) = setup();
    ui.import_paths(vec![png(&dir, "a.png", 300, 300)]);
    let a = add_distance(&ui, (0.0, 0.0), (100.0, 0.0));
    let b = add_distance(&ui, (0.0, 100.0), (50.0, 100.0));
    ui.set_tool(Tool::Measure(ToolKind::Ratio));
    ui.canvas_click(50.0, 0.0, 0);
    ui.canvas_click(50.0, 0.0, 1000);
    assert_eq!(measurements(&ui), 2);
    assert_eq!(ui.state.borrow().ratio_first, Some(a));
    ui.canvas_click(25.0, 100.0, 2000);
    assert_eq!(measurements(&ui), 3);
    let _ = b;
    // Deshacer la proporción no deja una selección colgante.
    ui.undo();
    assert_eq!(ui.state.borrow().selection, None);
    ui.delete_selection();
    assert_eq!(measurements(&ui), 2);
}

#[test]
#[ignore = "necesita display; ejecutar de una en una"]
fn gui_calibration_popover_accept_and_undo() {
    let (_app, ui, dir) = setup();
    ui.import_paths(vec![png(&dir, "a.png", 300, 300)]);
    pump();
    ui.set_tool(Tool::Calibrate);
    let v = ui.state.borrow().view;
    let (x0, y0) = v.to_screen(Point::new(10.0, 10.0));
    let (x1, y1) = v.to_screen(Point::new(10.0, 110.0));
    ui.canvas_click(x0, y0, 0);
    ui.canvas_click(x1, y1, 2000);
    pump();
    let popover = find::<gtk::Popover>(&ui.canvas, |_| true).expect("no se abrió el popover");
    assert!(popover.is_visible());
    let entries: Vec<gtk::Entry> = {
        let mut all = Vec::new();
        descendants(popover.upcast_ref(), &mut all);
        all.into_iter().filter_map(|w| w.downcast().ok()).collect()
    };
    entries[1].set_text("170");
    button(&popover, "Aceptar").emit_clicked();
    pump();
    {
        let st = ui.state.borrow();
        let img = st.active_image().unwrap();
        assert_eq!(img.references().len(), 1);
        assert_eq!(img.display_unit(), Unit::Length(LengthUnit::Centimeter));
        assert_eq!(st.tool, Tool::Select);
        assert!(st.pending.is_empty());
        assert!(matches!(st.selection, Some(Owner::Reference(_))));
    }
    click_toast_undo(&ui);
    let st = ui.state.borrow();
    let img = st.active_image().unwrap();
    assert!(img.references().is_empty());
    assert_eq!(img.display_unit(), Unit::Pixel);
}

#[test]
#[ignore = "necesita display; ejecutar de una en una"]
fn gui_calibration_keep_tracing() {
    let (_app, ui, dir) = setup();
    ui.import_paths(vec![png(&dir, "a.png", 300, 300)]);
    pump();
    ui.set_tool(Tool::Calibrate);
    let v = ui.state.borrow().view;
    let s = |x: f64, y: f64| v.to_screen(Point::new(x, y));
    let (a, b, c) = (s(10.0, 10.0), s(10.0, 110.0), s(60.0, 160.0));
    ui.canvas_click(a.0, a.1, 0);
    ui.canvas_click(b.0, b.1, 2000);
    pump();
    let popover = find::<gtk::Popover>(&ui.canvas, |_| true).unwrap();
    button(&popover, "Seguir trazando").emit_clicked();
    pump();
    assert_eq!(ui.state.borrow().pending.len(), 2);
    assert_eq!(ui.state.borrow().tool, Tool::Calibrate);
    ui.canvas_click(c.0, c.1, 4000);
    assert_eq!(ui.state.borrow().pending.len(), 3);
    ui.finish_path();
    pump();
    let popover = find::<gtk::Popover>(&ui.canvas, |p| p.is_visible()).expect("segundo popover");
    // Cerrar sin aceptar cancela el trazo.
    popover.popdown();
    pump();
    assert!(ui.state.borrow().pending.is_empty());
}

#[test]
#[ignore = "necesita display; ejecutar de una en una"]
fn gui_custom_unit_toast_undo_removes_the_unit() {
    let (_app, ui, dir) = setup();
    ui.import_paths(vec![png(&dir, "a.png", 300, 300)]);
    let m = add_distance(&ui, (0.0, 0.0), (0.0, 40.0));
    ui.select(Some(Owner::Measurement(m)));
    let entry = find::<gtk::Entry>(&ui.inspector.sel_box, |_| true).unwrap();
    entry.set_text("cabezas");
    button(&ui.inspector.sel_box, "Definir unidad").emit_clicked();
    pump();
    {
        let st = ui.state.borrow();
        let img = st.active_image().unwrap();
        assert_eq!(img.custom_units().len(), 1);
        assert!(matches!(img.display_unit(), Unit::Custom(_)));
    }
    click_toast_undo(&ui);
    let st = ui.state.borrow();
    let img = st.active_image().unwrap();
    assert_eq!(img.display_unit(), Unit::Pixel);
    assert!(
        img.custom_units().is_empty(),
        "«Deshacer» del aviso dejó creada la unidad"
    );
}

#[test]
#[ignore = "necesita display; ejecutar de una en una"]
fn gui_bad_files_are_reported() {
    let (_app, ui, dir) = setup();
    let fake = dir.join("falsa.png");
    std::fs::write(&fake, b"esto no es una imagen").unwrap();
    ui.import_paths(vec![fake]);
    assert!(!ui.state.borrow().has_images());
    assert!(ui.toast.label.text().contains("no es una imagen"));

    let bad = dir.join("roto.lum");
    std::fs::write(&bad, b"LUM\0basura").unwrap();
    ui.open_path(bad);
    assert!(ui.toast.label.text().contains("No se pudo abrir"));
    assert!(!ui.state.borrow().has_images());
}

#[test]
#[ignore = "necesita display; ejecutar de una en una"]
fn gui_save_as_round_trip_and_reopen() {
    let (_app, ui, dir) = setup();
    ui.import_paths(vec![png(&dir, "a.png", 120, 80)]);
    add_distance(&ui, (0.0, 0.0), (30.0, 40.0));
    let path = dir.join("doc.lum");
    ui.state
        .borrow_mut()
        .editor
        .save_as(&medidas_core::LumStore, path.clone())
        .unwrap();
    ui.refresh_all();
    assert!(!ui.state.borrow().editor.is_modified());
    ui.open_path(path);
    let st = ui.state.borrow();
    assert_eq!(st.active_image().unwrap().measurements().len(), 1);
    assert!(st.raster.is_some());
}

/// Una ronda de `refresh_all` reconstruye las filas: las anteriores deben
/// liberarse (si no, cada edición acumula widgets en memoria).
#[test]
#[ignore = "necesita display; ejecutar de una en una"]
fn gui_rebuilt_rows_are_released() {
    let (_app, ui, dir) = setup();
    ui.import_paths(vec![png(&dir, "a.png", 300, 300)]);
    add_distance(&ui, (0.0, 0.0), (0.0, 40.0));
    pump();

    let entry = find::<gtk::Entry>(&ui.inspector.meas_list, |_| true).unwrap();
    let entry_weak = entry.downgrade();
    drop(entry);
    let menu = find::<gtk::MenuButton>(&ui.sidebar.list, |_| true).unwrap();
    let popover_weak = menu.popover().unwrap().downgrade();
    drop(menu);

    ui.refresh_all();
    pump();
    let mut leaks = Vec::new();
    if entry_weak.upgrade().is_some() {
        leaks.push("fila de medida (Entry del inspector)");
    }
    if popover_weak.upgrade().is_some() {
        leaks.push("popover de renombrar de la barra lateral");
    }
    assert!(leaks.is_empty(), "no se liberan: {leaks:?}");
}

#[test]
#[ignore = "necesita display; ejecutar de una en una"]
fn gui_calibration_popover_is_released() {
    let (_app, ui, dir) = setup();
    ui.import_paths(vec![png(&dir, "a.png", 300, 300)]);
    pump();
    ui.set_tool(Tool::Calibrate);
    ui.canvas_click(100.0, 100.0, 0);
    ui.canvas_click(100.0, 200.0, 2000);
    pump();
    let popover = find::<gtk::Popover>(&ui.canvas, |_| true).unwrap();
    let weak = popover.downgrade();
    popover.popdown();
    drop(popover);
    pump();
    assert!(
        weak.upgrade().is_none(),
        "el popover de calibración no se libera"
    );
}

/// Cerrar el popover de calibración con el puntero encima no debe dejar el
/// foco de puntero de la ventana en un popover ya sin superficie.
///
/// Reproduce, sin herramientas de entrada, un SIGSEGV visto en GTK 4.14: si
/// el contenido del popover se recoloca con el puntero encima, GTK pide un
/// movimiento sintético para su superficie; si se entrega cuando el popover
/// ya está oculto pero aún realizado, el foco de puntero pasa al propio
/// popover y, al quitarle el padre, se queda en un widget sin superficie
/// hasta que este se libere. Aquí la prueba conserva el popover (como
/// podría hacerlo GTK de forma transitoria) y fuerza una recolocación de la
/// ventana: `gtk_window_native_layout` desreferenciaba esa superficie nula.
#[test]
#[ignore = "necesita display; ejecutar de una en una"]
fn gui_calibration_popover_closed_under_pointer() {
    let (_app, ui, dir) = setup();
    ui.import_paths(vec![png(&dir, "a.png", 300, 300)]);
    pump();
    ui.set_tool(Tool::Calibrate);
    ui.canvas_click(100.0, 100.0, 0);
    ui.canvas_click(100.0, 200.0, 2000);
    pump();
    let popover = find::<gtk::Popover>(&ui.canvas, |_| true).unwrap();
    let inside = gtk::EventControllerMotion::new();
    popover.add_controller(inside.clone());

    // Se lleva el popover bajo el puntero, esté donde esté en esta pantalla.
    let pointer = WidgetExt::display(&ui.window)
        .default_seat()
        .and_then(|s| s.pointer());
    let at = pointer.as_ref().and_then(|d| {
        let (x, y, _) = ui.window.surface()?.device_position(d)?;
        let (dx, dy) = ui.window.surface_transform();
        let p = gtk::graphene::Point::new((x - dx) as f32, (y - dy) as f32);
        ui.window.compute_point(&ui.canvas, &p)
    });
    if let Some(p) = at {
        let rect = gdk::Rectangle::new(p.x() as i32 - 60, p.y() as i32 - 1, 2, 2);
        popover.set_pointing_to(Some(&rect));
        pump();
    }
    if !inside.contains_pointer() {
        eprintln!("AVISO: el puntero no está sobre el popover; no se reproduce el caso");
    }

    // Recolocar el contenido deja pedido el movimiento sintético: se sigue
    // en cuanto ocurre, sin dar tiempo a que GTK lo entregue.
    let surface = popover.surface().unwrap();
    let laid_out = Rc::new(std::cell::Cell::new(false));
    let handler = surface.connect_layout(glib::clone!(
        #[strong]
        laid_out,
        move |_, _, _| laid_out.set(true)
    ));
    popover.queue_resize();
    let ctx = glib::MainContext::default();
    for _ in 0..200 {
        if laid_out.get() {
            break;
        }
        if !ctx.iteration(false) {
            std::thread::sleep(std::time::Duration::from_millis(5));
        }
    }
    surface.disconnect(handler);

    let entry = find::<gtk::Entry>(&popover, |e| {
        e.placeholder_text().is_some_and(|t| t == "Longitud real")
    })
    .unwrap();
    entry.set_text("170");
    button(&popover, "Aceptar").emit_clicked();
    // El movimiento pendiente se entrega al vaciar eventos el reloj de
    // fotogramas; tras la espera eso ocurre normalmente antes que el idle
    // que suelta el popover (si no, la prueba pasa sin reproducir el caso).
    surface
        .frame_clock()
        .request_phase(gdk::FrameClockPhase::FLUSH_EVENTS);
    std::thread::sleep(std::time::Duration::from_millis(50));
    pump();
    assert!(popover.parent().is_none(), "el popover sigue en el lienzo");
    ui.window.queue_resize();
    pump();
    assert_eq!(
        ui.state.borrow().active_image().unwrap().references().len(),
        1
    );
}

/// Crecimiento de memoria al repetir `refresh_all` (lo que ocurre tras
/// cada edición).
#[test]
#[ignore = "necesita display; ejecutar de una en una"]
fn gui_rss_growth_on_refresh() {
    let (_app, ui, dir) = setup();
    ui.import_paths(vec![png(&dir, "a.png", 300, 300)]);
    for i in 0..30 {
        add_distance(&ui, (0.0, i as f64), (100.0, i as f64 + 5.0));
    }
    pump();
    // Calentamiento: cachés de GTK, fuentes y asignador se llenan una vez.
    for _ in 0..200 {
        ui.refresh_all();
    }
    pump();
    let before = rss_kb();
    for _ in 0..1000 {
        ui.refresh_all();
    }
    pump();
    let after = rss_kb();
    let growth = after as i64 - before as i64;
    eprintln!("RSS antes {before} kB, después de 1000 refresh_all {after} kB ({growth:+} kB)");
    // Una fuga real eran ~530 kB por refresco (cientos de MB en total). Con el
    // renderizador GL por software de CI el RSS sube unos 7 kB por refresco
    // (causa sin determinar; los tests con WeakRef confirman que las filas se
    // liberan); con cairo en local la curva es plana.
    // Margen: 64 kB por refresco de media, ocho veces menos que la fuga real.
    assert!(growth < 64 * 1000, "crece {growth} kB en 1000 refresh_all");
}

/// Clic real en una fila de la barra lateral: emite las señales del gesto
/// de la `ListBox` como lo haría GTK. Al seleccionar se reconstruye la lista
/// desde su propio manejador.
#[test]
#[ignore = "necesita display; ejecutar de una en una"]
fn gui_sidebar_click_switches_image() {
    let (_app, ui, dir) = setup();
    ui.import_paths(vec![png(&dir, "a.png", 50, 50), png(&dir, "b.png", 60, 60)]);
    pump();
    let first = ui.state.borrow().editor.document().images()[0].id();
    assert_ne!(ui.state.borrow().active, Some(first));
    let list = &ui.sidebar.list;
    let row = list.row_at_index(0).unwrap();
    let bounds = row.compute_bounds(list).expect("fila sin asignar");
    let y = bounds.y() as f64 + bounds.height() as f64 / 2.0;
    let click = list
        .observe_controllers()
        .into_iter()
        .filter_map(|c| c.ok()?.downcast::<gtk::GestureClick>().ok())
        .next()
        .unwrap();
    drop(row);
    click.emit_by_name::<()>("pressed", &[&1i32, &10.0f64, &y]);
    click.emit_by_name::<()>("released", &[&1i32, &10.0f64, &y]);
    pump();
    assert_eq!(ui.state.borrow().active, Some(first));
}

/// Teclas a través del controlador real de la ventana.
#[test]
#[ignore = "necesita display; ejecutar de una en una"]
fn gui_keys_through_window_controller() {
    let (_app, ui, dir) = setup();
    ui.import_paths(vec![png(&dir, "a.png", 300, 300)]);
    pump();
    let keys = ui
        .window
        .observe_controllers()
        .into_iter()
        .filter_map(|c| c.ok()?.downcast::<gtk::EventControllerKey>().ok())
        .next()
        .unwrap();
    let press = |k: gdk::Key| {
        keys.emit_by_name::<bool>(
            "key-pressed",
            &[&k.into_glib(), &0u32, &gdk::ModifierType::empty()],
        )
    };
    let m = add_distance(&ui, (0.0, 0.0), (100.0, 100.0));
    ui.select(Some(Owner::Measurement(m)));
    assert!(press(gdk::Key::Delete));
    assert_eq!(measurements(&ui), 0);
    assert!(press(gdk::Key::d));
    assert_eq!(ui.state.borrow().tool, Tool::Measure(ToolKind::Distance));
    ui.canvas_click(10.0, 10.0, 0);
    assert!(press(gdk::Key::Escape));
    assert!(ui.state.borrow().pending.is_empty());
    assert!(press(gdk::Key::Escape));
    assert_eq!(ui.state.borrow().tool, Tool::Select);
    assert!(press(gdk::Key::space));
    assert!(ui.state.borrow().space_down);
}

/// «Deshacer» del aviso debe deshacer lo que anuncia, no la última acción.
#[test]
#[ignore = "necesita display; ejecutar de una en una"]
fn gui_toast_undo_targets_the_announced_action() {
    let (_app, ui, dir) = setup();
    ui.import_paths(vec![png(&dir, "a.png", 300, 300)]);
    let a = add_distance(&ui, (0.0, 0.0), (100.0, 0.0));
    ui.select(Some(Owner::Measurement(a)));
    ui.delete_selection(); // aviso «Medida eliminada · Deshacer»
                           // Antes de que caduque el aviso, el usuario mide otra cosa.
    ui.set_tool(Tool::Measure(ToolKind::Distance));
    ui.canvas_click(10.0, 200.0, 0);
    ui.canvas_click(90.0, 200.0, 2000);
    assert_eq!(measurements(&ui), 1);
    click_toast_undo(&ui);
    let st = ui.state.borrow();
    let img = st.active_image().unwrap();
    assert!(
        img.measurement(a).is_some(),
        "«Deshacer» no restauró la medida eliminada: deshizo la medida nueva"
    );
}

// ----- Verificación (segunda revisión) -----

fn key_controller(ui: &Ui) -> gtk::EventControllerKey {
    ui.window
        .observe_controllers()
        .into_iter()
        .filter_map(|c| c.ok()?.downcast::<gtk::EventControllerKey>().ok())
        .next()
        .unwrap()
}

fn press_key(keys: &gtk::EventControllerKey, k: gdk::Key) -> bool {
    keys.emit_by_name::<bool>(
        "key-pressed",
        &[&k.into_glib(), &0u32, &gdk::ModifierType::empty()],
    )
}

fn unit_names(ui: &Ui) -> Vec<String> {
    let m = &ui.inspector.unit_model;
    (0..m.n_items())
        .filter_map(|i| m.string(i).map(|s| s.to_string()))
        .collect()
}

/// Documento con una imagen, una distancia y una unidad personalizada con
/// el nombre dado. Dos documentos creados así tienen los mismos ids.
fn doc_with_unit(dir: &Path, file: &str, unit: &str, measurement: &str) -> PathBuf {
    let bytes = std::fs::read(png(dir, &format!("{file}.png"), 100, 100)).unwrap();
    let mut ed = medidas_core::Editor::new();
    let img = ed.add_image(file, bytes, 100, 100).unwrap();
    let shape = Shape::from_points(
        ToolKind::Distance,
        vec![Point::new(0.0, 0.0), Point::new(0.0, 50.0)],
    )
    .unwrap();
    let m = ed.add_measurement(img, shape).unwrap();
    ed.rename_measurement(img, m, measurement).unwrap();
    let u = ed
        .add_custom_unit(img, unit, Point::new(0.0, 0.0), Point::new(0.0, 25.0))
        .unwrap();
    ed.set_display_unit(img, Unit::Custom(u)).unwrap();
    let path = dir.join(format!("{file}.lum"));
    ed.save_as(&medidas_core::LumStore, path.clone()).unwrap();
    path
}

/// Un aviso con «Deshacer» del documento anterior no debe deshacer nada en
/// el documento recién abierto (las revisiones se repiten).
#[test]
#[ignore = "necesita display; ejecutar de una en una"]
fn gui_toast_undo_does_not_cross_documents() {
    let (_app, ui, dir) = setup();
    let b = doc_with_unit(&dir, "b", "manos", "Brazo");
    ui.import_paths(vec![png(&dir, "a.png", 100, 100)]);
    let m = add_distance(&ui, (0.0, 0.0), (0.0, 30.0));
    ui.select(Some(Owner::Measurement(m)));
    ui.delete_selection();
    assert!(ui.toast.button.is_visible());
    ui.state.borrow_mut().editor = medidas_core::Editor::new(); // sin cambios: abre sin preguntar
    ui.open_path(b);
    pump();
    // Dos acciones en el documento nuevo: su revisión alcanza la del aviso.
    add_distance(&ui, (10.0, 0.0), (10.0, 30.0));
    add_distance(&ui, (20.0, 0.0), (20.0, 30.0));
    let before = measurements(&ui);
    ui.toast_undo_clicked();
    pump();
    assert_eq!(
        measurements(&ui),
        before,
        "el aviso deshizo algo del otro documento"
    );
}

/// Ctrl+Z con el foco en el nombre de una medida es del campo, no del
/// documento; las teclas sueltas tampoco cambian de herramienta.
#[test]
#[ignore = "necesita display; ejecutar de una en una"]
fn gui_text_field_keeps_ctrl_z_and_single_keys() {
    let (_app, ui, dir) = setup();
    ui.import_paths(vec![png(&dir, "a.png", 300, 300)]);
    add_distance(&ui, (0.0, 0.0), (0.0, 40.0));
    pump();
    let entry = find::<gtk::Entry>(&ui.inspector.meas_list, |_| true).unwrap();
    assert!(entry.grab_focus());
    pump();
    let keys = key_controller(&ui);
    assert!(
        !press_key(&keys, gdk::Key::d),
        "la tecla se trató como atajo"
    );
    assert_eq!(ui.state.borrow().tool, Tool::Select);
    assert!(!press_key(&keys, gdk::Key::Delete));
    assert_eq!(measurements(&ui), 1);
    gio::prelude::ActionGroupExt::activate_action(&ui.window, "undo", None);
    pump();
    assert_eq!(
        measurements(&ui),
        1,
        "Ctrl+Z en el campo deshizo el documento"
    );
    ui.header.undo.emit_clicked();
    pump();
    assert_eq!(measurements(&ui), 0);
}

/// Selección aplazada en la barra lateral de una imagen que se quita antes
/// de que se ejecute: no debe dejar una imagen activa inexistente.
#[test]
#[ignore = "necesita display; ejecutar de una en una"]
fn gui_deferred_sidebar_selection_of_removed_image() {
    let (_app, ui, dir) = setup();
    ui.import_paths(vec![png(&dir, "a.png", 50, 50), png(&dir, "b.png", 60, 60)]);
    pump();
    let first = ui.state.borrow().editor.document().images()[0].id();
    let row = ui.sidebar.list.row_at_index(0).unwrap();
    ui.sidebar.list.select_row(Some(&row)); // encola set_active(first)
    ui.state.borrow_mut().editor.remove_image(first).unwrap();
    ui.refresh();
    pump();
    let st = ui.state.borrow();
    assert!(st
        .active
        .is_some_and(|id| st.editor.document().image(id).is_some()));
    assert!(st.raster.is_some());
}

/// Fugas con ediciones reales (no `refresh_all`): añadir y borrar medidas
/// con clics, abrir y cerrar el popover de renombrar, cambiar de imagen.
#[test]
#[ignore = "necesita display; ejecutar de una en una"]
fn gui_rss_and_widgets_with_real_edits() {
    let (_app, ui, dir) = setup();
    ui.import_paths(vec![
        png(&dir, "a.png", 300, 300),
        png(&dir, "b.png", 300, 300),
    ]);
    pump();
    let ids: Vec<_> = ui
        .state
        .borrow()
        .editor
        .document()
        .images()
        .iter()
        .map(|i| i.id())
        .collect();
    for i in 0..10 {
        add_distance(&ui, (0.0, i as f64), (100.0, i as f64 + 5.0));
    }
    let round = |n: usize| {
        for k in 0..n {
            ui.set_tool(Tool::Measure(ToolKind::Distance));
            let t = (k as u32) * 10_000;
            ui.canvas_click(20.0, 150.0, t);
            ui.canvas_click(120.0, 150.0, t + 2000);
            ui.delete_selection();
            if let Some(menu) = find::<gtk::MenuButton>(&ui.sidebar.list, |_| true) {
                menu.popup();
                menu.popdown();
            }
            ui.set_active(ids[k % 2]);
            let ctx = glib::MainContext::default();
            while ctx.iteration(false) {}
        }
        pump();
    };
    // Calentamiento: cachés de GTK, fuentes y asignador se llenan una vez
    // (y el historial llega a su tope de 200 entradas).
    round(250);
    let entry_weak = find::<gtk::Entry>(&ui.inspector.meas_list, |_| true)
        .unwrap()
        .downgrade();
    let before = rss_kb();
    round(500);
    let after = rss_kb();
    eprintln!(
        "RSS antes {before} kB, tras 500 rondas de edición {after} kB ({:+} kB)",
        after as i64 - before as i64
    );
    // Más rondas solo si se pide (para ver si el crecimiento es lineal).
    let extra: usize = std::env::var("MEDIDAS_RONDAS_EXTRA")
        .ok()
        .and_then(|v| v.parse().ok())
        .unwrap_or(0);
    for i in 0..extra {
        round(500);
        eprintln!("  tras {} rondas más: {} kB", (i + 1) * 500, rss_kb());
    }
    assert!(entry_weak.upgrade().is_none(), "filas viejas sin liberar");
    // Una fuga real eran cientos de kB por ronda; pasado el calentamiento la
    // curva es plana. Margen: 32 kB por ronda de media sobre 500 rondas (la medida
    // salta a escalones por el asignador; una fuga real sumaría ~250 MB).
    let growth = after as i64 - before as i64;
    assert!(growth < 32 * 500, "crece {growth} kB en 500 rondas");
}

fn proc_status_kb(field: &str) -> u64 {
    std::fs::read_to_string("/proc/self/status")
        .ok()
        .and_then(|s| {
            s.lines()
                .find(|l| l.starts_with(field))
                .and_then(|l| l.split_whitespace().nth(1))
                .and_then(|v| v.parse().ok())
        })
        .unwrap_or(0)
}

/// Tiempo de CPU del proceso (usuario + sistema) en ms.
fn cpu_ms() -> u64 {
    let stat = std::fs::read_to_string("/proc/self/stat").unwrap_or_default();
    let after = stat.rsplit(')').next().unwrap_or("");
    let f: Vec<u64> = after
        .split_whitespace()
        .map(|v| v.parse().unwrap_or(0))
        .collect();
    // Campos 14 y 15 de stat (11 y 12 tras «) estado»), en ticks de 10 ms.
    (f.get(11).copied().unwrap_or(0) + f.get(12).copied().unwrap_or(0)) * 10
}

/// Banco de pruebas del coste de pintar una imagen grande (no comprueba
/// nada; solo mide). La imagen se pinta desde una `cairo::ImageSurface`
/// (ver `paint::Raster`). Se activa con `MEDIDAS_BENCH=<ancho>x<alto>[a]`
/// (`a`: PNG con canal alfa) y el renderizador con `GSK_RENDERER`.
#[test]
#[ignore = "necesita display; ejecutar de una en una"]
fn gui_bench_big_image_repaint() {
    let Ok(spec) = std::env::var("MEDIDAS_BENCH") else {
        eprintln!("MEDIDAS_BENCH no definido: no se mide nada");
        return;
    };
    let alpha = spec.ends_with('a');
    let (w, h) = spec
        .trim_end_matches('a')
        .split_once('x')
        .map(|(a, b)| (a.parse::<i32>().unwrap(), b.parse::<i32>().unwrap()))
        .unwrap();
    let (_app, ui, dir) = setup();
    let path = dir.join(format!("big-{w}x{h}-{alpha}.png"));
    if !path.exists() {
        let bpp = if alpha { 4 } else { 3 };
        let mut data = vec![0u8; (w * h * bpp) as usize];
        for (i, b) in data.iter_mut().enumerate() {
            *b = (i.wrapping_mul(2_654_435_761) >> 13) as u8;
        }
        let format = if alpha {
            gdk::MemoryFormat::R8g8b8a8
        } else {
            gdk::MemoryFormat::R8g8b8
        };
        let tex = gdk::MemoryTexture::new(
            w,
            h,
            format,
            &glib::Bytes::from_owned(data),
            (w * bpp) as usize,
        );
        std::fs::write(&path, tex.save_to_png_bytes()).unwrap();
    }
    pump();
    let base = (proc_status_kb("VmRSS:"), proc_status_kb("VmHWM:"));
    ui.import_paths(vec![path]);
    let frames = Rc::new(std::cell::Cell::new(0u64));
    let clock = ui.canvas.frame_clock().expect("sin frame clock");
    {
        let frames = frames.clone();
        clock.connect_after_paint(move |_| frames.set(frames.get() + 1));
    }
    let ctx = glib::MainContext::default();
    // Cada fotograma desplaza la vista medio píxel (ida y vuelta): el nodo
    // de la imagen cambia y el renderizador no puede reutilizar lo pintado,
    // como al desplazar, hacer zoom o arrastrar con la imagen debajo.
    let flip = std::cell::Cell::new(false);
    let frame = || {
        let n = frames.get();
        flip.set(!flip.get());
        ui.state.borrow_mut().view.offset_x += if flip.get() { 0.5 } else { -0.5 };
        ui.canvas.queue_draw();
        let t = std::time::Instant::now();
        while frames.get() == n && t.elapsed().as_secs() < 10 {
            ctx.iteration(true);
        }
    };
    frame();
    frame();
    pump();
    eprintln!(
        "renderer={} imagen {w}x{h} alfa={alpha}: base RSS {} kB; tras cargar y pintar RSS {} kB, HWM {} kB",
        std::env::var("GSK_RENDERER").unwrap_or_default(),
        base.0,
        proc_status_kb("VmRSS:"),
        proc_status_kb("VmHWM:")
    );
    let n = 30;
    let measure = |label: &str| {
        let (c0, t0) = (cpu_ms(), std::time::Instant::now());
        for _ in 0..n {
            frame();
        }
        let (cpu, wall) = (cpu_ms() - c0, t0.elapsed().as_millis());
        eprintln!(
            "  {label}: {:.1} ms/fotograma (pared), {:.1} ms CPU/fotograma; RSS {} kB, HWM {} kB",
            wall as f64 / n as f64,
            cpu as f64 / n as f64,
            proc_status_kb("VmRSS:"),
            proc_status_kb("VmHWM:")
        );
    };
    measure("ajustada a la ventana");
    for z in [2.9, 4.0] {
        ui.zoom_actual();
        frame();
        ui.state.borrow_mut().view.zoom = z;
        frame();
        measure(&format!("zoom {z}x sin lupa"));
    }
    ui.zoom_actual();
    frame();
    measure("al 100 %");
    ui.set_tool(Tool::Measure(ToolKind::Distance));
    ui.state.borrow_mut().cursor = Some((300.0, 300.0));
    frame();
    measure("al 100 % con lupa");
    ui.zoom_fit();
    frame();
    measure("ajustada con lupa");
}

/// Nodos cairo y recortes de un árbol de nodos: `(tipo, límites)`.
fn cairo_and_clip_nodes(node: &gtk::gsk::RenderNode, out: &mut Vec<(String, gtk::graphene::Rect)>) {
    use gtk::gsk;
    let ty = node.node_type();
    if let Some(c) = node.downcast_ref::<gsk::ContainerNode>() {
        for i in 0..c.n_children() {
            cairo_and_clip_nodes(&c.child(i), out);
        }
    } else if let Some(c) = node.downcast_ref::<gsk::ClipNode>() {
        out.push(("clip".to_owned(), c.clip()));
        cairo_and_clip_nodes(&c.child(), out);
    } else if ty == gsk::RenderNodeType::CairoNode {
        out.push(("cairo".to_owned(), node.bounds()));
    }
}

/// Causa del «rastro de rectángulos» al trazar: el renderizador cairo solo
/// repinta la región dañada (diferencia entre los nodos de un fotograma y
/// el anterior) y, en los bordes de esa región, el antialiasing de los
/// trazos y el filtrado bilineal de pixman no coinciden con lo ya pintado.
/// GTK no ofrece leer el resultado del repintado incremental de la ventana
/// (`WidgetPaintable` y `render_texture` pintan de cero), así que se
/// comprueba la estructura que lo impide: la escena es un nodo cairo con los
/// límites enteros del lienzo completo, idénticos entre fotogramas (un nodo
/// cairo no se puede comparar: cada fotograma daña el lienzo entero), y
/// todos los nodos cairo y recortes tienen límites enteros dentro del lienzo.
#[test]
#[ignore = "necesita display; ejecutar de una en una"]
fn gui_canvas_nodes_damage_whole_canvas_while_tracing() {
    let (_app, ui, dir) = setup();
    ui.import_paths(vec![png(&dir, "a.png", 300, 200)]);
    pump();
    ui.set_tool(Tool::Calibrate);
    let v = ui.state.borrow().view;
    let (x0, y0) = v.to_screen(Point::new(20.0, 20.0));
    ui.canvas_click(x0, y0, 0);
    let (w, h) = ui.canvas.size();
    assert!(w > 200.0 && h > 200.0, "lienzo demasiado pequeño: {w}x{h}");
    let mut frames = Vec::new();
    // Cursor (banda elástica y lupa) en posiciones con fracciones.
    for (cx, cy) in [
        (x0 + 40.3, y0 + 25.7),
        (x0 + 90.6, y0 + 61.2),
        (w - 3.5, h - 2.25),
    ] {
        ui.state.borrow_mut().cursor = Some((cx, cy));
        assert!(ui.state.borrow().loupe_visible());
        let snap = gtk::Snapshot::new();
        crate::paint::paint(&ui, &snap, w, h);
        let node = snap.to_node().expect("sin nodos");
        let mut nodes = Vec::new();
        cairo_and_clip_nodes(&node, &mut nodes);
        frames.push(nodes);
    }
    let whole = gtk::graphene::Rect::new(0.0, 0.0, w as f32, h as f32);
    for nodes in &frames {
        let first_cairo = nodes
            .iter()
            .find(|(t, _)| t == "cairo")
            .expect("sin nodo cairo");
        assert!(
            first_cairo.1 == whole,
            "la escena no ocupa el lienzo: {:?}",
            first_cairo.1
        );
        assert!(
            nodes.iter().filter(|(t, _)| t == "cairo").count() >= 2,
            "falta el nodo de la lupa"
        );
        for (t, r) in nodes {
            let ints = [r.x(), r.y(), r.width(), r.height()]
                .iter()
                .all(|v| v.fract() == 0.0);
            assert!(ints, "nodo {t} con límites fraccionarios: {r:?}");
            assert!(
                r.x() >= 0.0
                    && r.y() >= 0.0
                    && r.x() + r.width() <= w as f32
                    && r.y() + r.height() <= h as f32,
                "nodo {t} fuera del lienzo: {r:?}"
            );
        }
    }
}

/// Abrir otro documento cuyos ids coinciden con los del anterior: todo lo
/// mostrado debe ser del documento nuevo.
#[test]
#[ignore = "necesita display; ejecutar de una en una"]
fn gui_open_document_with_same_ids_shows_new_names() {
    let (_app, ui, dir) = setup();
    let a = doc_with_unit(&dir, "a", "cabezas", "Pierna");
    let b = doc_with_unit(&dir, "b", "manos", "Brazo");
    ui.open_path(a);
    pump();
    assert!(unit_names(&ui).contains(&"cabezas".to_owned()));
    ui.open_path(b);
    pump();
    let entry = find::<gtk::Entry>(&ui.inspector.meas_list, |_| true).unwrap();
    assert_eq!(entry.text(), "Brazo");
    let label = find::<gtk::Label>(&ui.sidebar.list, |_| true).unwrap();
    assert_eq!(label.text(), "b");
    let names = unit_names(&ui);
    assert!(
        names.contains(&"manos".to_owned()),
        "«Mostrar en» sigue con las unidades del documento anterior: {names:?}"
    );
}

/// El resultado de «Estimar» no debe quedarse mostrando un valor viejo
/// cuando la medida cambia (antes el panel se reconstruía en cada refresco).
#[test]
#[ignore = "necesita display; ejecutar de una en una"]
fn gui_estimate_result_is_not_stale_after_edit() {
    let (_app, ui, dir) = setup();
    ui.import_paths(vec![png(&dir, "a.png", 300, 300)]);
    let m = add_distance(&ui, (0.0, 0.0), (0.0, 40.0));
    ui.select(Some(Owner::Measurement(m)));
    pump();
    button(&ui.inspector.sel_box, "Estimar").emit_clicked();
    let result = find::<gtk::Label>(&ui.inspector.sel_box, |l| l.is_selectable()).unwrap();
    let first = result.text().to_string();
    assert!(!first.is_empty());
    {
        let mut st = ui.state.borrow_mut();
        let img = st.active.unwrap();
        st.editor
            .move_point(img, m, 1, Point::new(0.0, 120.0))
            .unwrap();
        st.editor.finish_gesture();
    }
    ui.refresh();
    pump();
    let result = find::<gtk::Label>(&ui.inspector.sel_box, |l| l.is_selectable()).unwrap();
    assert!(
        result.text().is_empty() || result.text() != first,
        "sigue mostrando «{first}» con la medida triplicada"
    );
}

/// Esc o clic fuera justo tras abrir el popover de calibración (abierto con
/// un clic) debe cancelar (antes, en menos de 200 ms, se reabría).
#[test]
#[ignore = "necesita display; ejecutar de una en una"]
fn gui_calibration_fast_close_cancels() {
    let (_app, ui, dir) = setup();
    ui.import_paths(vec![png(&dir, "a.png", 300, 300)]);
    pump();
    ui.set_tool(Tool::Calibrate);
    ui.canvas_click(100.0, 100.0, 0);
    ui.canvas_click(100.0, 200.0, 2000);
    let popover = find::<gtk::Popover>(&ui.canvas, |_| true).unwrap();
    popover.popdown(); // lo que haría Esc al instante
    pump();
    let reopened = find::<gtk::Popover>(&ui.canvas, |p| p.is_visible()).is_some();
    let pending = ui.state.borrow().pending.len();
    // Limpieza para no dejar el popover abierto.
    std::thread::sleep(std::time::Duration::from_millis(250));
    if let Some(p) = find::<gtk::Popover>(&ui.canvas, |p| p.is_visible()) {
        p.popdown();
    }
    pump();
    assert!(
        !reopened && pending == 0,
        "Esc rápido no canceló: popover reabierto = {reopened}, puntos pendientes = {pending}"
    );
}

/// Dos clics en la papelera antes de que se ejecute el aplazamiento: una
/// sola baja y el aviso sigue ofreciendo «Deshacer».
#[test]
#[ignore = "necesita display; ejecutar de una en una"]
fn gui_trash_double_click_deletes_once() {
    let (_app, ui, dir) = setup();
    ui.import_paths(vec![png(&dir, "a.png", 300, 300)]);
    add_distance(&ui, (0.0, 0.0), (0.0, 40.0));
    add_distance(&ui, (10.0, 0.0), (10.0, 40.0));
    pump();
    let trash = find::<gtk::Button>(&ui.inspector.meas_list, |b| {
        b.tooltip_text()
            .is_some_and(|t| t.starts_with("Eliminar medida"))
    })
    .unwrap();
    trash.emit_clicked();
    trash.emit_clicked();
    pump();
    assert_eq!(measurements(&ui), 1);
    assert!(
        ui.toast.button.is_visible(),
        "el segundo clic sustituyó el aviso: «{}»",
        ui.toast.label.text()
    );
}

/// Abierto con un clic, el popover de calibración no se cierra con clics
/// fuera durante el intervalo de doble clic; pasado ese intervalo sigue
/// abierto (ya con `autohide`), con el trazo intacto, y Esc lo cierra.
#[test]
#[ignore = "necesita display; ejecutar de una en una"]
fn gui_calibration_popover_gets_autohide_after_double_click_time() {
    let (_app, ui, dir) = setup();
    ui.import_paths(vec![png(&dir, "a.png", 300, 300)]);
    pump();
    ui.set_tool(Tool::Calibrate);
    ui.canvas_click(100.0, 100.0, 0);
    ui.canvas_click(100.0, 200.0, 2000);
    let popover = find::<gtk::Popover>(&ui.canvas, |_| true).unwrap();
    assert!(popover.is_visible());
    assert!(!popover.is_autohide(), "se cerraría con el segundo clic");
    // El segundo clic de un doble clic sobre el último punto no hace nada.
    ui.canvas_click(100.0, 200.0, 2100);
    assert_eq!(ui.state.borrow().pending.len(), 2);
    let ms = gtk::Settings::default().unwrap().gtk_double_click_time() as u64;
    let t = std::time::Instant::now();
    let ctx = glib::MainContext::default();
    while t.elapsed().as_millis() < (ms + 150) as u128 {
        ctx.iteration(false);
        std::thread::sleep(std::time::Duration::from_millis(5));
    }
    pump();
    assert!(
        popover.is_visible(),
        "el cambio de autohide cerró el popover"
    );
    assert!(popover.is_autohide());
    assert_eq!(ui.state.borrow().pending.len(), 2);
    assert!(ui.state.borrow().calibration_open);
    assert!(press_key(&key_controller(&ui), gdk::Key::Escape));
    pump();
    assert!(!popover.is_visible());
    assert!(ui.state.borrow().pending.is_empty());
    assert!(!ui.state.borrow().calibration_open);
}

/// Elegir otro tipo en el popover de calibración (aparece un campo más y el
/// popover crece), o provocar el mensaje de error, no lo cierra ni cancela
/// el trazo. Antes el lienzo no volvía a presentar el popover al cambiar su
/// tamaño y GTK lo cerraba porque el contenido ya no cabía: solo se podía
/// calibrar con «Altura del personaje».
#[test]
#[ignore = "necesita display; ejecutar de una en una"]
fn gui_calibration_popover_survives_growing() {
    let (_app, ui, dir) = setup();
    ui.import_paths(vec![png(&dir, "a.png", 300, 300)]);
    pump();
    ui.set_tool(Tool::Calibrate);
    ui.canvas_click(100.0, 100.0, 0);
    ui.canvas_click(100.0, 200.0, 2000);
    pump();
    let popover = find::<gtk::Popover>(&ui.canvas, |_| true).unwrap();
    assert!(popover.is_visible());
    // El primer desplegable del formulario es el del tipo.
    let kind = find::<gtk::DropDown>(&popover, |_| true).unwrap();
    let check = |what: &str| {
        pump();
        assert!(popover.is_visible(), "{what}: el popover se cerró");
        assert_eq!(
            ui.state.borrow().pending.len(),
            2,
            "{what}: se canceló el trazo"
        );
    };
    for k in [1, 2, 3, 0] {
        kind.set_selected(k);
        check(&format!("tipo {k}"));
    }
    // Aceptar sin longitud muestra el error (otra fila más).
    button(&popover, "Aceptar").emit_clicked();
    check("mensaje de error");
    popover.popdown();
    pump();
}

// ----- Ficha guiada del personaje -----

fn sheet_landmarks(ui: &Ui) -> Vec<medidas_core::Landmark> {
    let st = ui.state.borrow();
    let m = &st.active_image().unwrap().measurements()[0];
    match m.shape() {
        Shape::Sheet(s) => s.landmarks().collect(),
        other => panic!("no es una ficha: {other:?}"),
    }
}

/// Valor mostrado en la tabla del inspector para la fila `name`.
fn sheet_row_value(ui: &Ui, name: &str) -> Option<String> {
    let grid = find::<gtk::Grid>(&ui.inspector.sel_box, |_| true)?;
    (0..medidas_core::SheetReading::ROWS as i32).find_map(|i| {
        let label = grid.child_at(0, i).and_downcast::<gtk::Label>()?;
        (label.text() == name).then(|| {
            grid.child_at(1, i)
                .and_downcast::<gtk::Label>()
                .map(|l| l.text().to_string())
                .unwrap_or_default()
        })
    })
}

/// Los doce puntos en el orden de la guía: el punto más alto por encima de
/// la coronilla y la planta por encima del suelo.
const TWELVE: [(f64, f64); 12] = [
    (50.0, 40.0),
    (50.0, 280.0),
    (50.0, 15.0),
    (50.0, 260.0),
    (50.0, 70.0),
    (30.0, 90.0),
    (70.0, 90.0),
    (80.0, 120.0),
    (85.0, 150.0),
    (50.0, 160.0),
    (50.0, 180.0),
    (50.0, 220.0),
];

#[test]
#[ignore = "necesita display; ejecutar de una en una"]
fn gui_sheet_guided_flow_and_undo() {
    use medidas_core::Landmark;
    let (_app, ui, dir) = setup();
    ui.import_paths(vec![png(&dir, "a.png", 200, 300)]);
    ui.set_tool(Tool::Measure(ToolKind::Sheet));
    assert!(
        ui.guide.root.is_visible(),
        "faltan los botones del modo guiado"
    );
    assert!(!ui.guide.finish.is_sensitive());
    let mut hints = vec![ui.hint.text().to_string()];
    ui.canvas_click(50.0, 20.0, 0);
    hints.push(ui.hint.text().to_string());
    assert!(!ui.guide.finish.is_sensitive(), "falta el suelo");
    ui.canvas_click(50.0, 260.0, 1000);
    hints.push(ui.hint.text().to_string());
    assert!(ui.guide.finish.is_sensitive());
    // Punto más alto y planta: se saltan.
    assert!(ui.guide.skip.is_sensitive());
    ui.guide.skip.emit_clicked();
    hints.push(ui.hint.text().to_string());
    ui.guide.skip.emit_clicked();
    hints.push(ui.hint.text().to_string());
    ui.canvas_click(50.0, 50.0, 2000);
    assert!(ui.guide.skip.is_sensitive());
    // Un hombro y el otro: se saltan; codo y muñeca se saltan solos.
    ui.guide.skip.emit_clicked();
    hints.push(ui.hint.text().to_string());
    ui.guide.skip.emit_clicked();
    hints.push(ui.hint.text().to_string());
    assert!(
        hints.last().unwrap().contains("la cintura"),
        "tras saltar los hombros toca la cintura: «{}»",
        hints.last().unwrap()
    );
    ui.canvas_click(50.0, 140.0, 3000);
    assert!(ui.state.borrow().sheet.next() == Some(Landmark::Crotch));
    ui.guide.back.emit_clicked();
    assert!(ui.state.borrow().sheet.next() == Some(Landmark::Waist));
    ui.canvas_click(55.0, 150.0, 4000);
    assert_eq!(measurements(&ui), 0);
    ui.guide.finish.emit_clicked();
    pump();

    assert_eq!(measurements(&ui), 1);
    assert_eq!(
        sheet_landmarks(&ui),
        [
            Landmark::Crown,
            Landmark::Ground,
            Landmark::Chin,
            Landmark::Waist
        ]
    );
    {
        let st = ui.state.borrow();
        let m = &st.active_image().unwrap().measurements()[0];
        assert_eq!(st.selection, Some(Owner::Measurement(m.id())));
        assert_eq!(st.tool, Tool::Select);
        assert!(st.sheet.is_empty());
    }
    assert!(!ui.guide.root.is_visible());
    for needle in [
        "marca el punto más alto",
        "marca la planta del pie",
        "marca el otro hombro",
        "marca la cintura",
    ] {
        assert!(
            hints.iter().any(|h| h.contains(needle)),
            "el texto de ayuda nunca dijo «{needle}»: {hints:?}"
        );
    }
    assert!(hints[0].starts_with("Ficha · 1 de 12: marca la coronilla"));
    let grid = find::<gtk::Grid>(&ui.inspector.sel_box, |_| true).expect("sin tabla");
    let stature = grid
        .child_at(1, 0)
        .and_downcast::<gtk::Label>()
        .expect("sin valor de estatura");
    assert_ne!(stature.text(), "—");
    assert!(
        find::<gtk::Label>(&grid, |l| l.text() == "Estatura").is_some(),
        "la tabla no tiene la fila de estatura"
    );
    // Valor ausente: la fila de brazo (sin codo ni muñeca).
    let rows = medidas_core::SheetReading::ROWS as i32;
    assert!(grid.child_at(1, rows - 1).is_some());

    ui.undo();
    assert_eq!(measurements(&ui), 0);
}

#[test]
#[ignore = "necesita display; ejecutar de una en una"]
fn gui_sheet_all_points_creates_it() {
    let (_app, ui, dir) = setup();
    ui.import_paths(vec![png(&dir, "a.png", 200, 300)]);
    ui.set_tool(Tool::Measure(ToolKind::Sheet));
    for (i, (x, y)) in TWELVE.iter().enumerate() {
        assert_eq!(measurements(&ui), 0, "se creó antes del punto {i}");
        ui.canvas_click(*x, *y, i as u32 * 1000);
    }
    assert_eq!(measurements(&ui), 1);
    assert_eq!(sheet_landmarks(&ui).len(), 12);
    pump();
    for row in ["Altura total", "Extra de arriba", "Extra de abajo"] {
        let v = sheet_row_value(&ui, row).unwrap_or_else(|| panic!("sin fila «{row}»"));
        assert!(!v.is_empty() && v != "—", "«{row}» sin valor: «{v}»");
    }
    assert_eq!(ui.state.borrow().tool, Tool::Select);
    assert!(ui.state.borrow().sheet.is_empty());
    ui.undo();
    assert_eq!(measurements(&ui), 0);
}

#[test]
#[ignore = "necesita display; ejecutar de una en una"]
fn gui_sheet_keys() {
    use medidas_core::Landmark;
    let (_app, ui, dir) = setup();
    ui.import_paths(vec![png(&dir, "a.png", 200, 300)]);
    pump();
    let keys = key_controller(&ui);
    assert!(press_key(&keys, gdk::Key::f));
    assert!(ui.state.borrow().tool.is_sheet());
    // Sin nada marcado, `s` y Retroceso no hacen nada especial.
    press_key(&keys, gdk::Key::s);
    assert!(ui.state.borrow().sheet.is_empty());
    assert!(ui.state.borrow().tool.is_sheet());
    ui.canvas_click(50.0, 20.0, 0);
    ui.canvas_click(50.0, 260.0, 1000);
    // `s` salta el punto más alto y la planta.
    assert!(press_key(&keys, gdk::Key::s));
    assert_eq!(ui.state.borrow().sheet.next(), Some(Landmark::Sole));
    assert!(press_key(&keys, gdk::Key::s));
    assert_eq!(ui.state.borrow().sheet.next(), Some(Landmark::Chin));
    ui.canvas_click(50.0, 50.0, 2000);
    // `s` salta el hombro; Retroceso vuelve atrás.
    assert!(press_key(&keys, gdk::Key::s));
    assert_eq!(ui.state.borrow().sheet.next(), Some(Landmark::ShoulderB));
    assert!(press_key(&keys, gdk::Key::BackSpace));
    assert_eq!(ui.state.borrow().sheet.next(), Some(Landmark::ShoulderA));
    // Retroceso no borra la selección ni nada del documento.
    assert_eq!(measurements(&ui), 0);
    // Intro termina.
    assert!(press_key(&keys, gdk::Key::Return));
    assert_eq!(measurements(&ui), 1);
    assert_eq!(
        sheet_landmarks(&ui),
        [Landmark::Crown, Landmark::Ground, Landmark::Chin]
    );
    assert_eq!(ui.state.borrow().tool, Tool::Select);
    // Esc descarta la ficha en curso (y la herramienta sigue activa).
    ui.undo();
    assert!(press_key(&keys, gdk::Key::f));
    ui.canvas_click(50.0, 20.0, 5000);
    assert!(!ui.state.borrow().sheet.is_empty());
    assert!(press_key(&keys, gdk::Key::Escape));
    assert!(ui.state.borrow().sheet.is_empty());
    assert!(ui.state.borrow().tool.is_sheet());
    assert_eq!(measurements(&ui), 0);
}

#[test]
#[ignore = "necesita display; ejecutar de una en una"]
fn gui_inspector_width_is_stable_with_sheet_and_head_ruler() {
    let (_app, ui, dir) = setup();
    ui.window.set_default_size(1280, 800);
    ui.import_paths(vec![png(&dir, "a.png", 400, 600)]);
    pump();
    let width = |ui: &Ui| (ui.inspector.root.width(), ui.canvas.width());
    let before = width(&ui);
    assert!(before.0 > 0, "el inspector no tiene ancho asignado");

    ui.set_tool(Tool::Measure(ToolKind::HeadRuler));
    ui.canvas_click(50.0, 20.0, 0);
    ui.canvas_click(50.0, 50.0, 1000);
    ui.canvas_click(50.0, 260.0, 2000);
    pump();
    assert!(find::<gtk::Label>(&ui.inspector.sel_box, |l| l
        .text()
        .starts_with("Canon más parecido"))
    .is_some());
    assert_eq!(width(&ui), before, "cambió con la regla de cabezas");

    ui.set_tool(Tool::Measure(ToolKind::Sheet));
    for (i, (x, y)) in TWELVE.iter().enumerate() {
        ui.canvas_click(*x, *y, 10_000 + i as u32 * 1000);
    }
    pump();
    assert!(find::<gtk::Grid>(&ui.inspector.sel_box, |_| true).is_some());
    assert_eq!(width(&ui), before, "cambió con la ficha");
}

/// Verificador: con la ficha activa, un clic sobre el texto de ayuda (no
/// sobre los botones) debe seguir llegando al lienzo, como con las demás
/// herramientas.
#[test]
#[ignore = "necesita display; ejecutar de una en una"]
fn gui_sheet_hint_lets_clicks_through_to_canvas() {
    let (_app, ui, dir) = setup();
    ui.window.set_default_size(1280, 800);
    ui.import_paths(vec![png(&dir, "a.png", 400, 600)]);
    pump();
    let picked_at_hint = |ui: &Ui| {
        let (w, h) = (ui.hint.width() as f32, ui.hint.height() as f32);
        assert!(w > 0.0 && h > 0.0, "texto de ayuda sin tamaño");
        let p = ui
            .hint
            .compute_point(&ui.window, &gtk::graphene::Point::new(w / 2.0, h / 2.0))
            .unwrap();
        ui.window
            .pick(f64::from(p.x()), f64::from(p.y()), gtk::PickFlags::DEFAULT)
            .map(|w| w.type_().name().to_owned())
    };
    ui.set_tool(Tool::Measure(ToolKind::Distance));
    pump();
    let distance = picked_at_hint(&ui);
    ui.set_tool(Tool::Measure(ToolKind::Sheet));
    pump();
    let sheet = picked_at_hint(&ui);
    assert_eq!(
        sheet, distance,
        "con la ficha el texto de ayuda se traga el clic (distancia: {distance:?}, ficha: {sheet:?})"
    );

    // Los botones aceptan clics en su centro; justo a la derecha de
    // «Terminar», dentro de la altura de la fila, el clic cae en el lienzo.
    // Con coronilla y suelo marcados los tres botones están activos.
    ui.canvas_click(50.0, 20.0, 0);
    ui.canvas_click(50.0, 260.0, 1000);
    pump();
    let pick_in = |w: &gtk::Widget, x: f32, y: f32| {
        let p = w
            .compute_point(&ui.window, &gtk::graphene::Point::new(x, y))
            .unwrap();
        ui.window
            .pick(f64::from(p.x()), f64::from(p.y()), gtk::PickFlags::DEFAULT)
    };
    for b in [&ui.guide.back, &ui.guide.skip, &ui.guide.finish] {
        let (w, h) = (b.width() as f32, b.height() as f32);
        assert!(w > 0.0, "botón sin tamaño");
        let hit = pick_in(b.upcast_ref(), w / 2.0, h / 2.0).expect("nada bajo el botón");
        assert!(
            hit == *b.upcast_ref::<gtk::Widget>() || hit.is_ancestor(b),
            "el centro de un botón no cae en él: {:?}",
            hit.type_().name()
        );
    }
    let finish = ui.guide.finish.clone();
    let bounds = finish.compute_bounds(&finish).unwrap();
    let (w, h) = (bounds.width(), bounds.height());
    for x in [w + 12.0, w + 60.0] {
        let hit = pick_in(finish.upcast_ref(), x, h / 2.0).expect("nada a la derecha");
        assert_eq!(
            hit,
            *ui.canvas.upcast_ref::<gtk::Widget>(),
            "a la derecha de «Terminar» el clic no llega al lienzo: {:?}",
            hit.type_().name()
        );
    }
}

#[test]
#[ignore = "necesita display; ejecutar de una en una"]
fn gui_sheet_ignores_repeated_click() {
    let (_app, ui, dir) = setup();
    ui.import_paths(vec![png(&dir, "a.png", 200, 300)]);
    ui.set_tool(Tool::Measure(ToolKind::Sheet));
    ui.canvas_click(50.0, 20.0, 0);
    ui.canvas_click(51.0, 21.0, 100);
    assert_eq!(ui.state.borrow().sheet.pairs().len(), 1, "doble clic");
    ui.canvas_click(50.0, 260.0, 3000);
    assert_eq!(ui.state.borrow().sheet.pairs().len(), 2);
}

#[test]
#[ignore = "necesita display; ejecutar de una en una"]
fn gui_sheet_quick_height_with_extras() {
    use medidas_core::Landmark;
    let (_app, ui, dir) = setup();
    ui.import_paths(vec![png(&dir, "a.png", 200, 300)]);
    pump();
    let keys = key_controller(&ui);
    assert!(press_key(&keys, gdk::Key::f));
    ui.canvas_click(50.0, 60.0, 0);
    ui.canvas_click(50.0, 260.0, 1000);
    let hint = ui.hint.text().to_string();
    assert!(
        hint.contains("3 de 12") && hint.contains("el punto más alto"),
        "texto de ayuda inesperado: «{hint}»"
    );
    ui.canvas_click(50.0, 30.0, 2000);
    assert!(press_key(&keys, gdk::Key::Return));
    pump();
    assert_eq!(measurements(&ui), 1);
    assert_eq!(
        sheet_landmarks(&ui),
        [Landmark::Crown, Landmark::Ground, Landmark::Top]
    );
    for row in ["Altura total", "Extra de arriba"] {
        let v = sheet_row_value(&ui, row).unwrap_or_else(|| panic!("sin fila «{row}»"));
        assert!(!v.is_empty() && v != "—", "«{row}» sin valor: «{v}»");
    }
    assert_eq!(sheet_row_value(&ui, "Extra de abajo").as_deref(), Some("—"));
}

#[test]
#[ignore = "necesita display; ejecutar de una en una"]
fn gui_hint_never_overlaps_zoom_bar() {
    let (_app, ui, dir) = setup();
    ui.import_paths(vec![png(&dir, "a.png", 200, 300)]);
    ui.set_tool(Tool::Measure(ToolKind::Sheet));
    ui.canvas_click(50.0, 60.0, 0);
    ui.canvas_click(50.0, 260.0, 1000);
    // Paso 3: el texto más largo.
    assert!(ui.hint.text().contains("3 de 12"), "{}", ui.hint.text());
    let overlay = ui.hint.parent().unwrap();
    let zoombar = find::<gtk::Button>(&overlay, |b| b.label().is_some_and(|l| l == "Ajustar"))
        .and_then(|b| b.parent())
        .expect("sin barra de zoom");
    let check = |ui: &Ui, what: &str| {
        pump();
        let h = ui.hint.compute_bounds(&overlay).unwrap();
        let z = zoombar.compute_bounds(&overlay).unwrap();
        let rect = |w: &gtk::Widget| w.compute_bounds(&overlay).unwrap();
        let apart = |a: &gtk::graphene::Rect, b: &gtk::graphene::Rect| {
            a.x() + a.width() <= b.x()
                || b.x() + b.width() <= a.x()
                || a.y() + a.height() <= b.y()
                || b.y() + b.height() <= a.y()
        };
        eprintln!(
            "{what}: overlay {} hint {}..{} zoom {}",
            overlay.width(),
            h.x(),
            h.x() + h.width(),
            z.x()
        );
        assert!(
            apart(&h, &z),
            "{what}: el texto de ayuda invade la barra de zoom"
        );
        for b in [&ui.guide.back, &ui.guide.skip, &ui.guide.finish] {
            let r = rect(b.upcast_ref());
            assert!(
                apart(&r, &z),
                "{what}: el botón «{}» invade la barra de zoom ({}..{} frente a {}..)",
                b.label().unwrap_or_default(),
                r.x(),
                r.x() + r.width(),
                z.x()
            );
            assert!(
                apart(&r, &h),
                "{what}: el botón «{}» se cruza con el texto",
                b.label().unwrap_or_default()
            );
        }
    };
    check(&ui, "tamaño inicial");
    // Ventana más pequeña: el texto se recorta con elipsis.
    ui.window.set_default_size(1000, 700);
    check(&ui, "1000x700");
}

/// Elegir en el catálogo una medida con texto informativo largo («Alto de
/// cabeza…»), o provocar el mensaje de error, no ensancha el popover de
/// calibración: el texto parte línea dentro del formulario. Antes pedía una
/// sola línea y el popover pasaba de unos 340 px a más de 840; donde el
/// escritorio limita el tamaño de las ventanas emergentes, GTK lo cerraba y
/// solo se podía elegir «Diámetro del iris». Aceptar esa referencia, de
/// nombre largo, tampoco ensancha el panel derecho.
#[test]
#[ignore = "necesita display; ejecutar de una en una"]
fn gui_calibration_catalog_keeps_popover_and_inspector_width() {
    let (_app, ui, dir) = setup();
    ui.window.set_default_size(1280, 800);
    ui.import_paths(vec![png(&dir, "a.png", 400, 600)]);
    pump();
    let panel = |ui: &Ui| (ui.inspector.root.width(), ui.canvas.width());
    let panel_before = panel(&ui);
    ui.set_tool(Tool::Calibrate);
    ui.canvas_click(100.0, 100.0, 0);
    ui.canvas_click(100.0, 200.0, 2000);
    pump();
    let popover = find::<gtk::Popover>(&ui.canvas, |_| true).unwrap();
    assert!(popover.is_visible());
    let width_before = popover.width();
    // En orden: tipo, elemento del catálogo y unidad.
    let drops: Vec<gtk::DropDown> = {
        let mut all = Vec::new();
        descendants(popover.upcast_ref(), &mut all);
        all.into_iter().filter_map(|w| w.downcast().ok()).collect()
    };
    let (kind, preset) = (&drops[0], &drops[1]);
    let check = |what: &str| {
        pump();
        assert!(popover.is_visible(), "{what}: el popover se cerró");
        assert_eq!(popover.width(), width_before, "{what}: cambió de ancho");
        // Tampoco debe medirse la altura para una columna de un carácter.
        assert!(
            popover.height() < 500,
            "{what}: popover demasiado alto ({})",
            popover.height()
        );
    };

    // El mensaje de error (sin longitud escrita).
    button(&popover, "Aceptar").emit_clicked();
    check("mensaje de error");

    // Catálogo de cuerpo humano: todas sus medidas, de texto corto y largo.
    kind.set_selected(3);
    check("catálogo de cuerpo humano");
    let n = preset.model().map_or(0, |m| m.n_items());
    assert!(n >= 6, "el catálogo de cuerpo humano tiene {n} elementos");
    for i in 0..n {
        preset.set_selected(i);
        check(&format!("elemento {i}"));
    }
    // «Alto de cabeza» depende de la estatura: sin altura marcada, el texto
    // explica que se usa la media y es el más largo.
    preset.set_selected(2);
    check("alto de cabeza");
    assert!(
        find::<gtk::Label>(&popover, |l| l.text().contains("estatura media")).is_some(),
        "no se muestra el aviso de la estatura media"
    );

    button(&popover, "Aceptar").emit_clicked();
    pump();
    assert_eq!(
        ui.state.borrow().active_image().unwrap().references().len(),
        1
    );
    assert_eq!(panel(&ui), panel_before, "la referencia ensanchó el panel");
}

/// Cada desplegable del popover de calibración pasa por el rodeo de
/// `release_pointer_when_list_closes`: al cerrarse su lista, la superficie de
/// la lista se destruye (sin ella GTK no puede entregarle movimientos
/// sintéticos) y la lista se vuelve a abrir sin problema. No reproduce el
/// clic perdido (eso exige clics reales), pero falla si se añade un
/// desplegable sin el rodeo o si una versión de GTK cambia la estructura del
/// `DropDown` y el rodeo deja de encontrar la lista.
#[test]
#[ignore = "necesita display; ejecutar de una en una"]
fn gui_calibration_dropdown_lists_release_surface_on_close() {
    let (_app, ui, dir) = setup();
    ui.import_paths(vec![png(&dir, "a.png", 400, 600)]);
    pump();
    ui.set_tool(Tool::Calibrate);
    ui.canvas_click(100.0, 100.0, 0);
    ui.canvas_click(100.0, 200.0, 2000);
    pump();
    let popover = find::<gtk::Popover>(&ui.canvas, |_| true).unwrap();
    // Catálogo: así los tres desplegables están a la vista uno u otro.
    let drops: Vec<gtk::DropDown> = {
        let mut all = Vec::new();
        descendants(popover.upcast_ref(), &mut all);
        all.into_iter().filter_map(|w| w.downcast().ok()).collect()
    };
    assert_eq!(drops.len(), 3, "tipo, catálogo y unidad");
    for (i, drop) in drops.iter().enumerate() {
        if i == 1 {
            drops[0].set_selected(3);
        } else {
            drops[0].set_selected(0);
        }
        pump();
        let list = find::<gtk::Popover>(drop, |_| true).expect("lista del desplegable");
        for round in 0..2 {
            list.popup();
            pump();
            assert!(
                list.is_visible(),
                "desplegable {i}, vuelta {round}: no abrió"
            );
            assert!(list.is_realized());
            list.popdown();
            pump();
            assert!(
                !list.is_realized(),
                "desplegable {i}, vuelta {round}: la lista cerrada sigue realizada"
            );
            assert!(popover.is_visible(), "se cerró el popover de calibración");
        }
    }
}

/// Lo mismo para los desplegables de la ventana principal («Mostrar en» y
/// el canon de «Estimar»): el clic perdido también se daba en el panel
/// derecho, sobre lo que quedaba bajo la lista recién cerrada.
#[test]
#[ignore = "necesita display; ejecutar de una en una"]
fn gui_dropdown_lists_release_surface_on_close() {
    let (_app, ui, dir) = setup();
    ui.import_paths(vec![png(&dir, "a.png", 400, 600)]);
    let m = add_distance(&ui, (0.0, 0.0), (0.0, 40.0));
    ui.select(Some(Owner::Measurement(m)));
    pump();
    let drops: Vec<gtk::DropDown> = {
        let mut all = Vec::new();
        descendants(ui.window.upcast_ref(), &mut all);
        all.into_iter()
            .filter_map(|w| w.downcast::<gtk::DropDown>().ok())
            .filter(|d| d.is_mapped())
            .collect()
    };
    assert!(
        drops.len() >= 2,
        "se esperaban «Mostrar en» y el canon, hay {}",
        drops.len()
    );
    for (i, drop) in drops.iter().enumerate() {
        let list = find::<gtk::Popover>(drop, |_| true).expect("lista del desplegable");
        list.popup();
        pump();
        assert!(list.is_visible(), "desplegable {i}: no abrió");
        assert!(list.is_realized());
        list.popdown();
        pump();
        assert!(
            !list.is_realized(),
            "desplegable {i}: la lista cerrada sigue realizada"
        );
    }
}

// ----- Contorno estimado -----

fn girths(ui: &Ui) -> Vec<(medidas_core::MeasurementId, medidas_core::GirthZone)> {
    let st = ui.state.borrow();
    st.active_image()
        .map(|i| {
            i.measurements()
                .iter()
                .filter_map(|m| match m.shape() {
                    Shape::Girth(g) => Some((m.id(), g.zone())),
                    _ => None,
                })
                .collect()
        })
        .unwrap_or_default()
}

fn girth_depth(ui: &Ui, id: medidas_core::MeasurementId) -> Option<medidas_core::MeasurementId> {
    let st = ui.state.borrow();
    match st.active_image().unwrap().measurement(id).unwrap().shape() {
        Shape::Girth(g) => g.depth(),
        _ => panic!("no es un contorno"),
    }
}

/// Los desplegables del panel del contorno: (zona, profundidad).
fn girth_drops(ui: &Ui) -> (gtk::DropDown, gtk::DropDown) {
    let mut all = Vec::new();
    descendants(ui.inspector.sel_box.upcast_ref(), &mut all);
    let mut drops = all
        .into_iter()
        .filter_map(|w| w.downcast::<gtk::DropDown>().ok());
    (
        drops.next().expect("sin desplegable de zona"),
        drops.next().expect("sin desplegable de profundidad"),
    )
}

fn girth_line(ui: &Ui, prefix: &str) -> String {
    find::<gtk::Label>(&ui.inspector.sel_box, |l| l.text().starts_with(prefix))
        .map(|l| l.text().to_string())
        .unwrap_or_else(|| panic!("sin línea «{prefix}»"))
}

#[test]
#[ignore = "necesita display; ejecutar de una en una"]
fn gui_girth_three_pairs_give_bwh() {
    use medidas_core::GirthZone::{Bust, Hip, Waist};
    let (_app, ui, dir) = setup();
    ui.import_paths(vec![png(&dir, "a.png", 400, 600)]);
    ui.set_tool(Tool::Measure(ToolKind::Girth));
    assert!(ui.hint.text().contains("marca un borde del cuerpo"));
    assert!(!ui.inspector.bwh.is_visible());
    let mut t = 0;
    for y in [100.0, 200.0, 300.0] {
        ui.canvas_click(50.0, y, t);
        if y == 100.0 {
            assert!(ui.hint.text().contains("borde opuesto"));
        }
        ui.canvas_click(150.0, y, t + 1000);
        t += 5000;
        // La herramienta sigue activa para el siguiente par.
        assert_eq!(ui.state.borrow().tool, Tool::Measure(ToolKind::Girth));
    }
    assert_eq!(measurements(&ui), 3);
    let zones: Vec<_> = girths(&ui).into_iter().map(|(_, z)| z).collect();
    assert_eq!(zones, [Bust, Waist, Hip]);
    pump();
    assert!(ui.inspector.bwh.is_visible(), "falta la línea B-C-C");
    let text = ui.inspector.bwh.text().to_string();
    assert!(text.starts_with("B-C-C: "), "{text}");
    assert_eq!(text["B-C-C: ".len()..].matches('-').count(), 2, "{text}");
    assert!(!text.contains('?'), "faltan valores: {text}");

    ui.undo();
    pump();
    assert_eq!(measurements(&ui), 2);
    assert!(ui.inspector.bwh.text().contains('?'));
}

#[test]
#[ignore = "necesita display; ejecutar de una en una"]
fn gui_girth_zone_and_depth_from_inspector() {
    use medidas_core::GirthZone::{Bust, Hip};
    let (_app, ui, dir) = setup();
    ui.import_paths(vec![png(&dir, "a.png", 400, 600)]);
    let profile = add_distance(&ui, (0.0, 0.0), (0.0, 40.0));
    ui.set_tool(Tool::Measure(ToolKind::Girth));
    ui.canvas_click(50.0, 100.0, 0);
    ui.canvas_click(150.0, 100.0, 1000);
    pump();
    let (id, zone) = girths(&ui)[0];
    assert_eq!(zone, Bust);
    let (zone_drop, depth_drop) = girth_drops(&ui);
    assert_eq!(zone_drop.selected(), 0);
    assert_eq!(depth_drop.selected(), 0);
    assert_eq!(depth_drop.model().unwrap().n_items(), 2);
    assert!(girth_line(&ui, "Profundidad:").ends_with("(supuesta)"));

    // Zona desde el desplegable.
    zone_drop.set_selected(2);
    pump();
    assert_eq!(girths(&ui)[0].1, Hip);
    // Profundidad: la medida de perfil.
    let (_, depth_drop) = girth_drops(&ui);
    depth_drop.set_selected(1);
    pump();
    assert_eq!(girth_depth(&ui, id), Some(profile));
    assert!(!girth_line(&ui, "Profundidad:").contains("supuesta"));
    // De vuelta a la supuesta.
    let (_, depth_drop) = girth_drops(&ui);
    depth_drop.set_selected(0);
    pump();
    assert_eq!(girth_depth(&ui, id), None);
    assert!(girth_line(&ui, "Profundidad:").contains("(supuesta)"));

    // Deshacer recorre los pasos y el panel los refleja en sitio.
    ui.undo();
    pump();
    assert_eq!(girth_depth(&ui, id), Some(profile));
    let (zone_drop, depth_drop) = girth_drops(&ui);
    assert_eq!(depth_drop.selected(), 1);
    assert_eq!(zone_drop.selected(), 2);
    ui.undo();
    pump();
    assert_eq!(girth_depth(&ui, id), None);
    assert_eq!(girths(&ui)[0].1, Hip);
    ui.undo();
    pump();
    assert_eq!(girths(&ui)[0].1, Bust);
    let (zone_drop, _) = girth_drops(&ui);
    assert_eq!(zone_drop.selected(), 0);
    ui.undo();
    assert!(girths(&ui).is_empty());
}

#[test]
#[ignore = "necesita display; ejecutar de una en una"]
fn gui_girth_panel_keeps_inspector_width() {
    let (_app, ui, dir) = setup();
    ui.window.set_default_size(1280, 800);
    ui.import_paths(vec![png(&dir, "a.png", 400, 600)]);
    pump();
    let long = add_distance(&ui, (0.0, 0.0), (0.0, 40.0));
    {
        let mut st = ui.state.borrow_mut();
        let img = st.active.unwrap();
        st.editor
            .rename_measurement(
                img,
                long,
                "Anchura de perfil del personaje con un nombre larguísimo de verdad",
            )
            .unwrap();
        let shape = Shape::girth(
            Point::new(50.0, 100.0),
            Point::new(150.0, 100.0),
            medidas_core::GirthZone::Waist,
            None,
        )
        .unwrap();
        let g = st.editor.add_measurement(img, shape).unwrap();
        st.selection = Some(Owner::Measurement(g));
    }
    ui.select(None);
    ui.refresh_all();
    pump();
    let width = |ui: &Ui| (ui.inspector.root.width(), ui.canvas.width());
    let before = width(&ui);
    assert!(before.0 > 0);
    let g = girths(&ui)[0].0;
    ui.select(Some(Owner::Measurement(g)));
    pump();
    assert!(find::<gtk::DropDown>(&ui.inspector.sel_box, |_| true).is_some());
    assert_eq!(
        width(&ui),
        before,
        "el panel del contorno ensanchó el inspector"
    );
    // También con la medida larga elegida como profundidad.
    let (_, depth_drop) = girth_drops(&ui);
    depth_drop.set_selected(1);
    pump();
    assert_eq!(girth_depth(&ui, g), Some(long));
    assert_eq!(
        width(&ui),
        before,
        "la profundidad enlazada ensanchó el inspector"
    );
}

#[test]
#[ignore = "necesita display; ejecutar de una en una"]
fn gui_girth_dropdown_lists_release_surface_on_close() {
    let (_app, ui, dir) = setup();
    ui.import_paths(vec![png(&dir, "a.png", 400, 600)]);
    add_distance(&ui, (0.0, 0.0), (0.0, 40.0));
    ui.set_tool(Tool::Measure(ToolKind::Girth));
    ui.canvas_click(50.0, 100.0, 0);
    ui.canvas_click(150.0, 100.0, 1000);
    pump();
    let (zone, depth) = girth_drops(&ui);
    for (name, drop) in [("zona", zone), ("profundidad", depth)] {
        let list = find::<gtk::Popover>(&drop, |_| true).expect("lista del desplegable");
        list.popup();
        pump();
        assert!(list.is_visible(), "{name}: no abrió");
        assert!(list.is_realized());
        list.popdown();
        pump();
        assert!(
            !list.is_realized(),
            "{name}: la lista cerrada sigue realizada"
        );
    }
}

/// (Verificador) Borrar la medida enlazada con el panel abierto: el
/// desplegable no debe mostrar «Supuesta» como si lo fuera, y elegir
/// «Supuesta» tiene que desenlazar el contorno.
#[test]
#[ignore = "necesita display; ejecutar de una en una"]
fn gui_girth_dangling_depth_can_go_back_to_assumed() {
    let (_app, ui, dir) = setup();
    ui.import_paths(vec![png(&dir, "a.png", 400, 600)]);
    let profile = add_distance(&ui, (0.0, 0.0), (0.0, 40.0));
    ui.set_tool(Tool::Measure(ToolKind::Girth));
    ui.canvas_click(50.0, 100.0, 0);
    ui.canvas_click(150.0, 100.0, 1000);
    pump();
    let (id, _) = girths(&ui)[0];
    let (_, depth_drop) = girth_drops(&ui);
    depth_drop.set_selected(1);
    pump();
    assert_eq!(girth_depth(&ui, id), Some(profile));
    {
        let mut st = ui.state.borrow_mut();
        let img = st.active.unwrap();
        st.editor.remove_measurement(img, profile).unwrap();
    }
    ui.refresh();
    pump();
    // El contorno sigue enlazado (pendiente) …
    assert_eq!(girth_depth(&ui, id), Some(profile));
    let (_, depth_drop) = girth_drops(&ui);
    // … y el usuario elige «Supuesta» para salir de ahí.
    depth_drop.set_selected(0);
    pump();
    assert_eq!(
        girth_depth(&ui, id),
        None,
        "elegir «Supuesta» no desenlazó la medida borrada (el desplegable ya mostraba «Supuesta»)"
    );
}

// ----- Comparativa entre personajes -----

/// Dos imágenes («Ana» 100 cm y «Beto» 120 cm, calibradas con un segmento de
/// 100 px) con una altura de 100 px cada una, ya en la comparativa.
fn lineup_setup(ui: &Rc<Ui>, dir: &Path) -> Vec<medidas_core::MeasurementId> {
    ui.import_paths(vec![
        png(dir, "Ana.png", 100, 200),
        png(dir, "Beto.png", 100, 200),
    ]);
    let mut ids = Vec::new();
    {
        let mut st = ui.state.borrow_mut();
        let images: Vec<_> = st
            .editor
            .document()
            .images()
            .iter()
            .map(|i| i.id())
            .collect();
        for (img, cm) in images.into_iter().zip([100.0, 120.0]) {
            st.editor
                .add_reference(
                    img,
                    medidas_core::ReferenceSource::CharacterHeight,
                    vec![Point::new(0.0, 0.0), Point::new(0.0, 100.0)],
                    medidas_core::RealLength::new(cm, LengthUnit::Centimeter).unwrap(),
                )
                .unwrap();
            let shape = Shape::from_points(
                ToolKind::Height,
                vec![Point::new(20.0, 0.0), Point::new(20.0, 100.0)],
            )
            .unwrap();
            let m = st.editor.add_measurement(img, shape).unwrap();
            st.editor.add_to_lineup(m).unwrap();
            ids.push(m);
        }
    }
    ui.refresh_all();
    pump();
    ids
}

fn lineup_ids(ui: &Ui) -> Vec<medidas_core::MeasurementId> {
    ui.state.borrow().editor.document().lineup().to_vec()
}

fn compare_window(ui: &Ui) -> Rc<crate::compare::CompareWindow> {
    ui.compare.borrow().clone().expect("la ventana no existe")
}

/// Textos de las tres columnas de cada fila de la lista de la comparativa.
fn compare_rows(ui: &Ui) -> Vec<Vec<String>> {
    let list = compare_window(ui).list.clone();
    let mut rows = Vec::new();
    let mut i = 0;
    while let Some(row) = list.row_at_index(i) {
        let mut labels = Vec::new();
        descendants(row.upcast_ref(), &mut labels);
        rows.push(
            labels
                .into_iter()
                .filter_map(|w| w.downcast::<gtk::Label>().ok())
                .map(|l| l.text().to_string())
                .collect(),
        );
        i += 1;
    }
    rows
}

fn compare_button(ui: &Ui, row: i32, tooltip: &str) -> gtk::Button {
    let list = compare_window(ui).list.clone();
    let row = list.row_at_index(row).expect("no hay esa fila");
    find::<gtk::Button>(&row, |b| {
        b.tooltip_text().is_some_and(|t| t.starts_with(tooltip))
    })
    .unwrap_or_else(|| panic!("no hay botón «{tooltip}»"))
}

#[test]
#[ignore = "necesita display; ejecutar de una en una"]
fn gui_lineup_add_and_remove_from_inspector() {
    let (_app, ui, dir) = setup();
    ui.import_paths(vec![png(&dir, "a.png", 300, 300)]);
    let m = add_distance(&ui, (0.0, 0.0), (0.0, 40.0));
    ui.select(Some(Owner::Measurement(m)));
    pump();
    let btn = &ui.inspector.compare;
    assert!(btn.is_visible());
    assert_eq!(btn.label().unwrap(), "Añadir a la comparativa");
    btn.emit_clicked();
    pump();
    assert_eq!(lineup_ids(&ui), [m]);
    assert_eq!(btn.label().unwrap(), "Quitar de la comparativa");
    assert_eq!(ui.toast.label.text(), "Añadida a la comparativa");
    // «Deshacer» del aviso y el botón vuelven a su estado.
    click_toast_undo(&ui);
    assert!(lineup_ids(&ui).is_empty());
    assert_eq!(btn.label().unwrap(), "Añadir a la comparativa");
    btn.emit_clicked();
    pump();
    btn.emit_clicked();
    pump();
    assert!(lineup_ids(&ui).is_empty(), "quitar la devuelve a 0");
    // Deshacer desde la cabecera devuelve la entrada y el texto sigue al día.
    ui.undo();
    pump();
    assert_eq!(lineup_ids(&ui), [m]);
    assert_eq!(btn.label().unwrap(), "Quitar de la comparativa");
}

#[test]
#[ignore = "necesita display; ejecutar de una en una"]
fn gui_lineup_button_absent_for_girth_and_angle() {
    let (_app, ui, dir) = setup();
    ui.import_paths(vec![png(&dir, "a.png", 400, 600)]);
    ui.set_tool(Tool::Measure(ToolKind::Angle));
    ui.canvas_click(100.0, 100.0, 0);
    ui.canvas_click(50.0, 100.0, 2000);
    ui.canvas_click(50.0, 200.0, 4000);
    pump();
    assert!(
        matches!(ui.state.borrow().selection, Some(Owner::Measurement(_))),
        "el ángulo no quedó seleccionado"
    );
    assert!(!ui.inspector.compare.is_visible(), "botón en un ángulo");
    ui.set_tool(Tool::Measure(ToolKind::Girth));
    ui.canvas_click(50.0, 300.0, 10_000);
    ui.canvas_click(150.0, 300.0, 11_000);
    pump();
    assert!(!ui.inspector.compare.is_visible(), "botón en un contorno");
    let d = add_distance(&ui, (0.0, 0.0), (0.0, 40.0));
    ui.select(Some(Owner::Measurement(d)));
    pump();
    assert!(ui.inspector.compare.is_visible());
}

#[test]
#[ignore = "necesita display; ejecutar de una en una"]
fn gui_lineup_window_rows_and_texts() {
    let (_app, ui, dir) = setup();
    lineup_setup(&ui, &dir);
    assert!(ui.compare.borrow().is_none(), "se creó sin abrirla");
    ui.show_compare();
    pump();
    let win = compare_window(&ui);
    assert!(win.window.is_visible());
    assert_eq!(win.stack.visible_child_name().unwrap(), "content");
    let rows = compare_rows(&ui);
    assert_eq!(rows.len(), 2);
    assert_eq!(rows[0][0], "Ana");
    assert_eq!(rows[0][2], "Referencia");
    assert_eq!(rows[1][0], "Beto");
    assert!(rows[1][1].starts_with("120"), "{:?}", rows[1]);
    assert!(
        rows[1][2].starts_with("+20") && rows[1][2].ends_with("(+20 %)"),
        "{:?}",
        rows[1]
    );
}

#[test]
#[ignore = "necesita display; ejecutar de una en una"]
fn gui_lineup_move_changes_order_and_reference() {
    let (_app, ui, dir) = setup();
    let ids = lineup_setup(&ui, &dir);
    ui.show_compare();
    pump();
    assert!(!compare_button(&ui, 0, "Subir").is_sensitive());
    assert!(!compare_button(&ui, 1, "Bajar").is_sensitive());
    compare_button(&ui, 0, "Bajar").emit_clicked();
    pump();
    assert_eq!(lineup_ids(&ui), [ids[1], ids[0]]);
    let rows = compare_rows(&ui);
    assert_eq!(rows[0][0], "Beto");
    assert_eq!(rows[0][2], "Referencia");
    assert!(rows[1][2].starts_with('−'), "{:?}", rows[1]);
    // Un solo paso de deshacer.
    ui.undo();
    pump();
    assert_eq!(lineup_ids(&ui), ids);
    assert_eq!(compare_rows(&ui)[0][0], "Ana");
}

#[test]
#[ignore = "necesita display; ejecutar de una en una"]
fn gui_lineup_remove_row_and_undo() {
    let (_app, ui, dir) = setup();
    let ids = lineup_setup(&ui, &dir);
    ui.show_compare();
    pump();
    compare_button(&ui, 0, "Quitar").emit_clicked();
    pump();
    assert_eq!(lineup_ids(&ui), [ids[1]]);
    assert_eq!(compare_rows(&ui).len(), 1);
    ui.undo();
    pump();
    assert_eq!(lineup_ids(&ui), ids);
    assert_eq!(compare_rows(&ui).len(), 2);
}

#[test]
#[ignore = "necesita display; ejecutar de una en una"]
fn gui_lineup_deleted_measurement_is_pending_and_recovers() {
    let (_app, ui, dir) = setup();
    let ids = lineup_setup(&ui, &dir);
    ui.show_compare();
    pump();
    {
        let mut st = ui.state.borrow_mut();
        let img = st
            .editor
            .document()
            .find_measurement(ids[1])
            .unwrap()
            .0
            .id();
        st.editor.remove_measurement(img, ids[1]).unwrap();
    }
    ui.refresh();
    pump();
    let rows = compare_rows(&ui);
    assert_eq!(rows.len(), 2, "la entrada pendiente desapareció");
    assert_eq!(rows[1][0], "Medida borrada");
    assert_eq!(rows[1][2], "Medida borrada");
    ui.undo();
    pump();
    assert_eq!(compare_rows(&ui)[1][0], "Beto");
}

#[test]
#[ignore = "necesita display; ejecutar de una en una"]
fn gui_lineup_empty_state() {
    let (_app, ui, dir) = setup();
    ui.import_paths(vec![png(&dir, "a.png", 100, 100)]);
    ui.show_compare();
    pump();
    let win = compare_window(&ui);
    assert_eq!(win.stack.visible_child_name().unwrap(), "empty");
    let empty = win.stack.child_by_name("empty").unwrap();
    assert!(empty.is_child_visible());
    let text = find::<gtk::Label>(&empty, |l| l.text().starts_with("Aún no hay personajes"));
    assert!(text.is_some());
}

#[test]
#[ignore = "necesita display; ejecutar de una en una"]
fn gui_lineup_window_close_and_reopen() {
    let (_app, ui, dir) = setup();
    let ids = lineup_setup(&ui, &dir);
    ui.show_compare();
    pump();
    compare_window(&ui).window.close();
    pump();
    assert!(!compare_window(&ui).window.is_visible());
    // Con la ventana oculta los cambios no la tocan; al abrirla se ponen al día.
    ui.state
        .borrow_mut()
        .editor
        .remove_from_lineup(ids[0])
        .unwrap();
    ui.refresh();
    pump();
    // Oculta, `update_compare` no hace trabajo: las filas siguen como
    // estaban (no se reconstruyeron).
    assert_eq!(compare_rows(&ui).len(), 2);
    ui.show_compare();
    pump();
    assert!(compare_window(&ui).window.is_visible());
    assert_eq!(compare_rows(&ui).len(), 1);
    // Cerrar con `window.close()` y volver a abrir con `show_compare()`
    // la deja visible otra vez.
    compare_window(&ui).window.close();
    pump();
    ui.show_compare();
    pump();
    assert!(compare_window(&ui).window.is_visible());
}

#[test]
#[ignore = "necesita display; ejecutar de una en una"]
fn gui_lineup_row_activation_goes_to_the_measurement() {
    let (_app, ui, dir) = setup();
    let ids = lineup_setup(&ui, &dir);
    ui.show_compare();
    pump();
    let first_image = ui.state.borrow().editor.document().images()[0].id();
    assert_ne!(ui.state.borrow().active, Some(first_image));
    let row = compare_window(&ui).list.row_at_index(0).unwrap();
    compare_window(&ui)
        .list
        .emit_by_name::<()>("row-activated", &[&row]);
    pump();
    assert_eq!(ui.state.borrow().active, Some(first_image));
    assert_eq!(
        ui.state.borrow().selection,
        Some(Owner::Measurement(ids[0]))
    );
}

// ----- Comparativa: casos adicionales -----

fn compare_keys(ui: &Ui) -> gtk::EventControllerKey {
    compare_window(ui)
        .window
        .observe_controllers()
        .into_iter()
        .filter_map(|c| c.ok()?.downcast::<gtk::EventControllerKey>().ok())
        .next()
        .expect("la ventana de comparativa no tiene controlador de teclado")
}

fn press_with(keys: &gtk::EventControllerKey, k: gdk::Key, mods: gdk::ModifierType) -> bool {
    keys.emit_by_name::<bool>("key-pressed", &[&k.into_glib(), &0u32, &mods])
}

/// Ctrl+Z / Ctrl+Mayús+Z / Ctrl+Y en la ventana secundaria actúan sobre el
/// documento y la lista se pone al día; Esc la oculta sin destruirla.
#[test]
#[ignore = "necesita display; ejecutar de una en una"]
fn gui_lineup_keys_in_compare_window() {
    let (_app, ui, dir) = setup();
    let ids = lineup_setup(&ui, &dir);
    ui.show_compare();
    pump();
    let keys = compare_keys(&ui);
    let ctrl = gdk::ModifierType::CONTROL_MASK;
    assert!(press_with(&keys, gdk::Key::z, ctrl));
    pump();
    assert_eq!(lineup_ids(&ui), [ids[0]]);
    assert_eq!(compare_rows(&ui).len(), 1);
    assert!(press_with(
        &keys,
        gdk::Key::Z,
        ctrl | gdk::ModifierType::SHIFT_MASK
    ));
    pump();
    assert_eq!(lineup_ids(&ui), ids);
    assert_eq!(compare_rows(&ui).len(), 2);
    assert!(press_with(&keys, gdk::Key::z, ctrl));
    assert!(press_with(&keys, gdk::Key::y, ctrl));
    pump();
    assert_eq!(compare_rows(&ui).len(), 2);
    // Una tecla cualquiera no se consume.
    assert!(!press_with(&keys, gdk::Key::a, gdk::ModifierType::empty()));
    assert!(press_with(
        &keys,
        gdk::Key::Escape,
        gdk::ModifierType::empty()
    ));
    pump();
    let win = compare_window(&ui);
    assert!(!win.window.is_visible());
    // Oculta: un cambio no la toca (las filas siguen siendo 2)…
    ui.state
        .borrow_mut()
        .editor
        .remove_from_lineup(ids[1])
        .unwrap();
    ui.refresh();
    pump();
    let mut n = 0;
    while win.list.row_at_index(n).is_some() {
        n += 1;
    }
    assert_eq!(n, 2, "la ventana oculta se actualizó");
    // …y al volver a mostrarla con Ctrl+L de la ventana principal se pone
    // al día.
    WidgetExt::activate_action(&ui.window, "win.compare", None).unwrap();
    pump();
    assert!(win.window.is_visible());
    assert_eq!(compare_rows(&ui).len(), 1);
    assert!(press_with(&keys, gdk::Key::l, ctrl));
    pump();
    assert!(!win.window.is_visible());
}

/// Abrir otro documento con la ventana abierta: la lista pasa a ser la del
/// documento nuevo y sus botones actúan sobre él; las filas viejas se
/// liberan.
#[test]
#[ignore = "necesita display; ejecutar de una en una"]
fn gui_lineup_open_other_document_with_window_open() {
    let (_app, ui, dir) = setup();
    lineup_setup(&ui, &dir);
    ui.show_compare();
    pump();
    assert_eq!(compare_rows(&ui).len(), 2);
    let old_row = compare_window(&ui)
        .list
        .row_at_index(0)
        .unwrap()
        .downgrade();

    // Documento nuevo con una sola entrada (mismos ids bajos).
    let bytes = std::fs::read(png(&dir, "c.png", 100, 100)).unwrap();
    let mut ed = medidas_core::Editor::new();
    let img = ed.add_image("Carla", bytes, 100, 100).unwrap();
    ed.add_reference(
        img,
        medidas_core::ReferenceSource::CharacterHeight,
        vec![Point::new(0.0, 0.0), Point::new(0.0, 50.0)],
        medidas_core::RealLength::new(80.0, LengthUnit::Centimeter).unwrap(),
    )
    .unwrap();
    let m = ed
        .add_measurement(
            img,
            Shape::from_points(
                ToolKind::Height,
                vec![Point::new(5.0, 0.0), Point::new(5.0, 100.0)],
            )
            .unwrap(),
        )
        .unwrap();
    ed.add_to_lineup(m).unwrap();
    let path = dir.join("c.lum");
    ed.save_as(&medidas_core::LumStore, path.clone()).unwrap();

    ui.state.borrow_mut().editor = medidas_core::Editor::new(); // abre sin preguntar
    ui.open_path(path);
    pump();
    let rows = compare_rows(&ui);
    assert_eq!(rows.len(), 1, "{rows:?}");
    assert_eq!(rows[0][0], "Carla");
    assert!(rows[0][1].starts_with("160"), "{rows:?}");
    assert!(
        old_row.upgrade().is_none(),
        "fila del documento anterior viva"
    );
    compare_button(&ui, 0, "Quitar").emit_clicked();
    pump();
    assert!(lineup_ids(&ui).is_empty());
    assert_eq!(
        compare_window(&ui).stack.visible_child_name().unwrap(),
        "empty"
    );
}

/// Ninguna closure retiene la ventana de comparativa en fuerte: solo
/// `Ui::compare` (más la copia local del test).
#[test]
#[ignore = "necesita display; ejecutar de una en una"]
fn gui_lineup_compare_window_has_no_strong_cycles() {
    let (_app, ui, dir) = setup();
    lineup_setup(&ui, &dir);
    ui.show_compare();
    pump();
    compare_button(&ui, 0, "Bajar").emit_clicked();
    pump();
    let win = compare_window(&ui);
    assert_eq!(
        Rc::strong_count(&win),
        2,
        "referencias fuertes a CompareWindow"
    );
    let strong_ui = Rc::strong_count(&ui);
    ui.show_compare();
    pump();
    assert_eq!(
        Rc::strong_count(&ui),
        strong_ui,
        "abrir de nuevo retiene Ui"
    );
}

/// Cerrar la ventana principal con la comparativa abierta: la secundaria
/// suelta su enlace con la principal antes de que esta se libere (si no, al
/// liberarse después desconecta señales de un objeto ya destruido y GLib
/// lo avisa como crítico).
#[test]
#[ignore = "necesita display; ejecutar de una en una"]
fn gui_lineup_main_window_closes_with_compare_open() {
    let (_app, ui, dir) = setup();
    lineup_setup(&ui, &dir);
    ui.show_compare();
    pump();
    let win = compare_window(&ui);
    assert!(win.window.is_visible());
    assert!(win.window.transient_for().is_some());
    // La principal no se libera hasta que `Ui` suelta su referencia: es
    // entonces cuando emite `destroy`.
    let main = ui.window.downgrade();
    ui.window.destroy();
    pump();
    drop(ui);
    pump();
    assert!(main.upgrade().is_none(), "la ventana principal sigue viva");
    assert!(!win.window.is_visible(), "la comparativa sigue visible");
    assert!(
        win.window.transient_for().is_none(),
        "la comparativa sigue enlazada a la ventana principal destruida"
    );
    drop(win);
    pump();
}

#[test]
#[ignore = "necesita display; ejecutar de una en una"]
fn gui_guides_place_snap_drag_and_restore_ground() {
    use medidas_core::{GuideLevel, GuideOrientation};
    let (_app, ui, dir) = setup();
    ui.import_paths(vec![png(&dir, "modelo.png", 200, 200)]);
    pump();
    let screen = |x, y| ui.state.borrow().view.to_screen(Point::new(x, y));
    let click = |x, y, time, mods| {
        let (x, y) = screen(x, y);
        ui.canvas_click_with_modifiers(x, y, time, mods);
    };
    let none = gdk::ModifierType::empty();
    ui.set_tool(Tool::Guide);
    click(80.0, 160.0, 100, none);
    ui.inspector.guides.ground.emit_clicked();
    pump();
    ui.set_tool(Tool::Guide);
    click(80.0, 40.0, 200, none);
    ui.set_tool(Tool::Guide);
    click(100.0, 40.0, 300, gdk::ModifierType::SHIFT_MASK);
    let (ground, level, pos, zoom) = {
        let st = ui.state.borrow();
        let img = st.active_image().unwrap();
        let [ground, level, vertical] = img.guides() else {
            panic!()
        };
        assert_eq!(img.ground(), Some(ground.id()));
        assert_eq!(vertical.orientation(), GuideOrientation::Vertical);
        (ground.id(), level.id(), level.position(), st.view.zoom)
    };

    let start = screen(140.0, 40.0);
    ui.primary_press(start.0, start.1);
    ui.drag_update(start.0, start.1, 17.0, 10.0 * zoom, none);
    ui.drag_end(start, 17.0, 10.0 * zoom, 500, none);
    {
        let st = ui.state.borrow();
        let img = st.active_image().unwrap();
        assert!((img.guide(level).unwrap().position() - pos - 10.0).abs() < 1e-8);
        let GuideLevel::Height(q) = st.editor.document().guide_level(img.id(), level).unwrap()
        else {
            panic!()
        };
        assert!((q.value - 110.0).abs() < 1e-8);
    }
    ui.undo();

    ui.set_tool(Tool::Measure(ToolKind::Distance));
    click(20.0, 40.1, 800, none);
    click(75.0, 40.1, 1300, gdk::ModifierType::CONTROL_MASK);
    {
        let st = ui.state.borrow();
        let img = st.active_image().unwrap();
        let points = img.measurements()[0].shape().points();
        assert_eq!(points[0].y, pos);
        assert!((points[1].y - 40.1).abs() < 1e-8);
    }
    ui.select(Some(Owner::Guide(ground)));
    ui.delete_selection();
    assert!(ui.state.borrow().active_image().unwrap().ground().is_none());
    ui.undo();
    assert_eq!(
        ui.state.borrow().active_image().unwrap().ground(),
        Some(ground)
    );
}

#[test]
#[ignore = "necesita display; ejecutar de una en una"]
fn gui_circle_ellipse_and_configurable_division() {
    use medidas_core::Reading;
    let (_app, ui, dir) = setup();
    ui.import_paths(vec![png(&dir, "figuras.png", 200, 200)]);
    pump();
    for kind in [ToolKind::Circle, ToolKind::Ellipse, ToolKind::Division] {
        ui.set_tool(Tool::Measure(kind));
        let (a, b) = {
            let st = ui.state.borrow();
            (
                st.view.to_screen(Point::new(30.0, 25.0)),
                st.view.to_screen(Point::new(90.0, 80.0)),
            )
        };
        ui.canvas_click(a.0, a.1, 1000);
        ui.canvas_click(b.0, b.1, 2000);
        let st = ui.state.borrow();
        assert_eq!(
            st.active_image()
                .unwrap()
                .measurements()
                .last()
                .unwrap()
                .shape()
                .kind(),
            kind
        );
    }
    button(&ui.inspector.sel_box, "Cambiar número de partes…").emit_clicked();
    let modal = gtk::Window::list_toplevels()
        .into_iter()
        .filter_map(|w| w.downcast::<gtk::Window>().ok())
        .find(|w| w.is_visible() && w.title().as_deref() == Some("Dividir el segmento"))
        .unwrap();
    find::<gtk::SpinButton>(&modal, |_| true)
        .unwrap()
        .set_value(6.0);
    button(&modal, "Aplicar").emit_clicked();
    pump();
    let parts = || {
        let st = ui.state.borrow();
        let img = st.active_image().unwrap();
        let id = img.measurements()[2].id();
        let Reading::Division { parts, .. } = st.editor.document().evaluate(img.id(), id).unwrap()
        else {
            panic!()
        };
        parts
    };
    assert_eq!(parts(), 6);
    ui.undo();
    assert_eq!(parts(), 3);
}

#[test]
#[ignore = "necesita display; ejecutar de una en una"]
fn gui_exports_active_image_and_copies_the_report() {
    let (_app, ui, dir) = setup();
    ui.import_paths(vec![
        png(&dir, "Frente.png", 96, 80),
        png(&dir, "Perfil.png", 96, 80),
    ]);
    let measure = add_distance(&ui, (15.0, 20.0), (45.0, 60.0));
    {
        let mut st = ui.state.borrow_mut();
        let id = st.active.unwrap();
        st.editor
            .rename_measurement(id, measure, "Distancia <A>")
            .unwrap();
    }
    ui.refresh_all();
    pump();
    gio::prelude::ActionGroupExt::activate_action(&ui.window, "copy-report", None);
    let copied = glib::MainContext::default()
        .block_on(ui.window.clipboard().read_text_future())
        .unwrap()
        .unwrap();
    assert!(copied.contains("Distancia <A>"));

    let st = ui.state.borrow();
    let img = st.active_image().unwrap();
    let raster = st.raster.as_ref().unwrap();
    let destination = dir.join("ficha.svg");
    medidas_core::adapters::write_atomic(&destination, |out| {
        crate::export::write_svg(out, st.editor.document(), img, &raster.surface)
    })
    .unwrap();
    let svg = std::fs::read_to_string(destination).unwrap();
    assert!(svg.contains("Distancia &lt;A&gt;"));
    assert!(svg.contains("<polyline"));
    let png = svg
        .split_once("data:image/png;base64,")
        .unwrap()
        .1
        .split('"')
        .next()
        .unwrap();
    let bytes = glib::Bytes::from_owned(glib::base64_decode(png));
    let decoded = gdk::Texture::from_bytes(&bytes).unwrap();
    assert_eq!((decoded.width(), decoded.height()), (96, 80));
}
