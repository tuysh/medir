//! Interfaz GTK 4 de la aplicación de medidas.
//!
//! Capas: `medidas-core` hace todo el trabajo de medidas; aquí solo se
//! traducen eventos a llamadas al `Editor` y se pinta el estado. Las
//! conversiones de vista y la detección de qué hay bajo el cursor son
//! funciones puras (`view`, `shapes`, `hit`) con sus tests.

// En Windows, sin ventana de consola en las compilaciones release. Las de
// depuración y los tests la conservan para poder ver avisos y resultados.
#![cfg_attr(
    all(windows, not(debug_assertions), not(test)),
    windows_subsystem = "windows"
)]

mod calibrate;
mod canvas;
mod compare;
mod dialogs;
mod division;
mod dropdown;
mod export;
#[cfg(test)]
mod gui_tests;
mod guides;
mod hit;
mod icons;
mod inspector;
mod lineup;
mod paint;
mod shapes;
mod sheet_guide;
mod sidebar;
mod state;
mod ui;
mod view;
mod window;

use std::cell::RefCell;
use std::rc::Rc;

use gtk::prelude::*;
use gtk::{gio, glib};

fn main() -> glib::ExitCode {
    // RAM mínima: el renderizador GL/Vulkan de GSK cuesta unos 70 MB más de
    // memoria residente en vacío (123 MB frente a 54 MB medidos) y esta app
    // solo pinta una imagen y trazos 2D, así que se usa el de cairo por
    // defecto. Solo si el usuario no ha elegido otro: para volver a GL basta
    // con lanzar la app con `GSK_RENDERER=gl` (o `ngl`, `vulkan`). Debe
    // hacerse antes de inicializar GTK y de crear ningún hilo.
    if std::env::var_os("GSK_RENDERER").is_none() {
        std::env::set_var("GSK_RENDERER", "cairo");
    }
    // Windows no tiene bus de sesión D-Bus. Al registrarse, GApplication
    // intentaría arrancar uno lanzando `gdbus.exe` (un proceso residente
    // más) o, si no lo encuentra, avisaría de que falta. El paquete no lo
    // incluye: con una dirección no válida la conexión falla al instante y
    // la app sigue sin instancia única (cada apertura es un proceso nuevo).
    #[cfg(windows)]
    if std::env::var_os("DBUS_SESSION_BUS_ADDRESS").is_none() {
        std::env::set_var("DBUS_SESSION_BUS_ADDRESS", "disabled:");
    }
    let app = gtk::Application::builder()
        .application_id("net.medidas.Lun")
        .flags(gio::ApplicationFlags::HANDLES_OPEN)
        .build();

    app.connect_startup(|app| {
        window::install_css();
        // Debe coincidir con el id de aplicación y el nombre del icono
        // instalado (`assets/icons/net.medidas.Lun.svg`).
        gtk::Window::set_default_icon_name("net.medidas.Lun");
        for (action, accels) in window::ACCELS {
            app.set_accels_for_action(action, accels);
        }
    });

    let current: Rc<RefCell<Option<Rc<ui::Ui>>>> = Rc::default();
    {
        let current = current.clone();
        app.connect_activate(move |app| {
            let ui = current
                .borrow_mut()
                .get_or_insert_with(|| window::build(app))
                .clone();
            ui.window.present();
        });
    }
    {
        let current = current.clone();
        app.connect_open(move |app, files, _| {
            let ui = current
                .borrow_mut()
                .get_or_insert_with(|| window::build(app))
                .clone();
            ui.window.present();
            let paths: Vec<_> = files.iter().filter_map(|f| f.path()).collect();
            ui.handle_dropped(paths);
        });
    }
    app.run()
}
