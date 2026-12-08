//! Archivos y diálogos: abrir, guardar, importar, soltar archivos y la única
//! confirmación admitida (cambios sin guardar).

use std::path::{Path, PathBuf};
use std::rc::Rc;

use gtk::prelude::*;
use gtk::{gdk, gio, glib};
use medidas_core::adapters::lum::EXTENSION;
use medidas_core::{Editor, ImageBytes, ImageId, LumStore, SaveError};

use crate::paint;
use crate::state::{Drag, State};
use crate::ui::{reset_view_state, Ui};

/// Formatos de imagen que GTK sabe decodificar de forma habitual.
const IMAGE_SUFFIXES: [&str; 8] = ["png", "jpg", "jpeg", "webp", "bmp", "gif", "tif", "tiff"];

pub fn is_lum(path: &Path) -> bool {
    path.extension()
        .is_some_and(|e| e.eq_ignore_ascii_case(EXTENSION))
}

/// Añade la extensión `.lum` salvo que el nombre ya acabe en ella (sin
/// distinguir mayúsculas). Un punto en el nombre («Lun v1.2») no cuenta como
/// extensión: se añade igualmente, o el archivo no aparecería en «Abrir».
pub fn with_lum_extension(path: PathBuf) -> PathBuf {
    if is_lum(&path) {
        return path;
    }
    let mut name = path.into_os_string();
    name.push(".");
    name.push(EXTENSION);
    PathBuf::from(name)
}

fn filters(name: &str, suffixes: &[&str]) -> (gtk::FileFilter, gio::ListStore) {
    let filter = gtk::FileFilter::new();
    filter.set_name(Some(name));
    for s in suffixes {
        filter.add_suffix(s);
    }
    let store = gio::ListStore::new::<gtk::FileFilter>();
    store.append(&filter);
    (filter, store)
}

type Then = Option<Box<dyn FnOnce()>>;

impl Ui {
    // ----- Cambios sin guardar -----

    /// Ejecuta `then` si no hay cambios pendientes o el usuario decide
    /// guardarlos o descartarlos.
    pub fn confirm_discard(self: &Rc<Self>, then: Box<dyn FnOnce()>) {
        if !self.state.borrow().editor.is_modified() {
            then();
            return;
        }
        let alert = gtk::AlertDialog::builder()
            .modal(true)
            .message("¿Guardar los cambios antes de continuar?")
            .detail("Si no los guardas, se perderán.")
            .buttons(["Cancelar", "Descartar", "Guardar"])
            .cancel_button(0)
            .default_button(2)
            .build();
        let ui = self.clone();
        let then = std::cell::RefCell::new(Some(then));
        alert.choose(Some(&self.window), gio::Cancellable::NONE, move |res| {
            let Some(then) = then.borrow_mut().take() else {
                return;
            };
            match res {
                Ok(2) => ui.save_then(Some(then)),
                Ok(1) => then(),
                _ => {}
            }
        });
    }

    /// Cierre de la ventana: pregunta si hay cambios.
    pub fn request_close(self: &Rc<Self>) -> glib::Propagation {
        if self.state.borrow().close_confirmed || !self.state.borrow().editor.is_modified() {
            return glib::Propagation::Proceed;
        }
        let ui = self.clone();
        self.confirm_discard(Box::new(move || {
            ui.state.borrow_mut().close_confirmed = true;
            ui.window.close();
        }));
        glib::Propagation::Stop
    }

    // ----- Abrir -----

    pub fn open_dialog(self: &Rc<Self>) {
        let ui = self.clone();
        self.confirm_discard(Box::new(move || {
            let (filter, store) = filters("Documentos de medidas (*.lum)", &[EXTENSION]);
            let dialog = gtk::FileDialog::builder()
                .title("Abrir documento")
                .modal(true)
                .filters(&store)
                .default_filter(&filter)
                .build();
            let u = ui.clone();
            dialog.open(Some(&ui.window), gio::Cancellable::NONE, move |res| {
                if let Some(path) = res.ok().and_then(|f| f.path()) {
                    u.load_document(path);
                }
            });
        }));
    }

    /// Abre un `.lum` (tras confirmar si hay cambios).
    pub fn open_path(self: &Rc<Self>, path: PathBuf) {
        let ui = self.clone();
        self.confirm_discard(Box::new(move || ui.load_document(path)));
    }

    fn load_document(self: &Rc<Self>, path: PathBuf) {
        match Editor::open(&LumStore, &path) {
            Ok(editor) => {
                {
                    let mut st = self.state.borrow_mut();
                    *st = State::new();
                    st.editor = editor;
                }
                self.refresh_all();
            }
            Err(e) => self.toast(&format!(
                "No se pudo abrir «{}»: {e}",
                path.file_name().unwrap_or_default().to_string_lossy()
            )),
        }
    }

    // ----- Guardar -----

    pub fn save(self: &Rc<Self>) {
        self.save_then(None);
    }

    fn save_then(self: &Rc<Self>, then: Then) {
        let result = self.state.borrow_mut().editor.save(&LumStore);
        match result {
            Ok(()) => {
                self.toast("Guardado");
                self.refresh_chrome();
                if let Some(then) = then {
                    then();
                }
            }
            Err(SaveError::NoPath) => self.save_as_dialog(then),
            Err(SaveError::Store(e)) => self.toast(&format!("No se pudo guardar: {e}")),
        }
    }

    pub fn save_as(self: &Rc<Self>) {
        self.save_as_dialog(None);
    }

    fn save_as_dialog(self: &Rc<Self>, then: Then) {
        let (filter, store) = filters("Documentos de medidas (*.lum)", &[EXTENSION]);
        let dialog = gtk::FileDialog::builder()
            .title("Guardar como")
            .modal(true)
            .filters(&store)
            .default_filter(&filter)
            .initial_name(format!("medidas.{EXTENSION}"))
            .build();
        let ui = self.clone();
        let then = std::cell::RefCell::new(then);
        dialog.save(Some(&self.window), gio::Cancellable::NONE, move |res| {
            let Some(path) = res.ok().and_then(|f| f.path()) else {
                return;
            };
            let path = with_lum_extension(path);
            let result = ui.state.borrow_mut().editor.save_as(&LumStore, path);
            match result {
                Ok(()) => {
                    ui.toast("Guardado");
                    ui.refresh_chrome();
                    // Se saca antes: el préstamo no debe seguir vivo mientras
                    // se ejecuta `then`.
                    let then = then.borrow_mut().take();
                    if let Some(then) = then {
                        then();
                    }
                }
                Err(e) => ui.toast(&format!("No se pudo guardar: {e}")),
            }
        });
    }

    // ----- Importar -----

    pub fn import_dialog(self: &Rc<Self>) {
        let (filter, store) = filters("Imágenes", &IMAGE_SUFFIXES);
        let dialog = gtk::FileDialog::builder()
            .title("Importar imagen")
            .modal(true)
            .filters(&store)
            .default_filter(&filter)
            .build();
        let ui = self.clone();
        dialog.open_multiple(Some(&self.window), gio::Cancellable::NONE, move |res| {
            let Ok(files) = res else { return };
            let paths: Vec<PathBuf> = (0..files.n_items())
                .filter_map(|i| files.item(i).and_downcast::<gio::File>())
                .filter_map(|f| f.path())
                .collect();
            ui.import_paths(paths);
        });
    }

    /// Archivos soltados sobre la ventana: un `.lum` se abre, el resto se
    /// importa como imágenes.
    pub fn handle_dropped(self: &Rc<Self>, paths: Vec<PathBuf>) {
        if let Some(lum) = paths.iter().find(|p| is_lum(p)) {
            self.open_path(lum.clone());
        } else {
            self.import_paths(paths);
        }
    }

    /// Lee las imágenes, obtiene su tamaño decodificándolas y las añade al
    /// documento. El núcleo guarda los bytes originales sin copiarlos. Se
    /// decodifican de una en una y cada textura se suelta antes de pasar a
    /// la siguiente; solo se conserva la de la última (que pasa a ser la
    /// activa), y la textura anterior se suelta antes de empezar.
    pub fn import_paths(self: &Rc<Self>, paths: Vec<PathBuf>) {
        let mut last: Option<(ImageId, Option<gdk::Texture>)> = None;
        let mut errors = Vec::new();
        let count = paths.len();
        if count > 0 {
            self.state.borrow_mut().raster = None;
        }
        for (i, path) in paths.into_iter().enumerate() {
            let name = path
                .file_stem()
                .unwrap_or_default()
                .to_string_lossy()
                .into_owned();
            let shown = path
                .file_name()
                .unwrap_or_default()
                .to_string_lossy()
                .into_owned();
            let bytes = match std::fs::read(&path) {
                Ok(b) => ImageBytes::from(b),
                Err(e) => {
                    errors.push(format!("«{shown}»: {e}"));
                    continue;
                }
            };
            let texture = match gdk::Texture::from_bytes(&glib::Bytes::from_owned(bytes.clone())) {
                Ok(t) => t,
                Err(_) => {
                    errors.push(format!("«{shown}»: no es una imagen compatible"));
                    continue;
                }
            };
            let (w, h) = (texture.width() as u32, texture.height() as u32);
            // Solo la del último archivo puede quedar activa; las demás se
            // sueltan ya (si el último falla, se decodificará la que quede
            // activa al refrescar).
            let keep = (i + 1 == count).then_some(texture);
            let added = self.state.borrow_mut().editor.add_image(name, bytes, w, h);
            match added {
                Ok(id) => last = Some((id, keep)),
                Err(e) => errors.push(format!("«{shown}»: {e}")),
            }
        }
        if let Some((id, texture)) = last {
            // Se convierte ya (y se suelta la textura): textura y superficie
            // solo conviven durante la conversión.
            let raster = texture.map(|t| paint::rasterize(id, t));
            let mut st = self.state.borrow_mut();
            match raster {
                Some(Ok(r)) => st.raster = Some(r),
                Some(Err(e)) => {
                    st.undecodable.insert(id);
                    errors.push(format!("la imagen no se puede mostrar: {e}"));
                }
                None => {}
            }
            st.active = Some(id);
            st.drag = Drag::None;
            reset_view_state(&mut st);
        }
        if !errors.is_empty() {
            self.toast(&format!("No se pudo importar {}", errors.join("; ")));
        }
        self.refresh();
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn lum_extension_is_added_when_missing() {
        assert_eq!(
            with_lum_extension(PathBuf::from("dir").join("doc")),
            PathBuf::from("dir").join("doc.lum")
        );
        assert_eq!(
            with_lum_extension(PathBuf::from("doc.LUM")),
            PathBuf::from("doc.LUM")
        );
        assert!(is_lum(Path::new("a.Lum")));
        assert!(!is_lum(Path::new("lum")));
    }

    /// Un nombre con un punto que no es extensión («Lun v1.2») debe acabar
    /// igualmente en `.lum`, o el archivo no aparecerá en «Abrir».
    #[test]
    fn name_with_dot_still_gets_lum_extension() {
        assert!(is_lum(&with_lum_extension(PathBuf::from("Lun v1.2"))));
        assert!(is_lum(&with_lum_extension(PathBuf::from("medidas.png"))));
    }
}
