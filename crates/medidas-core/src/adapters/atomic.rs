use std::ffi::OsString;
use std::fs::{self, File, OpenOptions};
use std::io::{self, BufWriter, Write};
use std::path::{Path, PathBuf};
use std::sync::atomic::{AtomicU64, Ordering};

/// Escribe en un temporal del mismo directorio y sustituye el destino
/// tras sincronizarlo. Si falla, conserva el archivo anterior.
pub fn write_atomic<E: From<io::Error>>(
    path: &Path,
    write: impl FnOnce(&mut BufWriter<File>) -> Result<(), E>,
) -> Result<(), E> {
    let target = resolve_symlinks(path)?;
    let (tmp, file) = create_temp(&target)?;
    let written = (|| {
        let mut writer = BufWriter::new(file);
        write(&mut writer)?;
        writer.flush()?;
        writer.get_ref().sync_all()?;
        Ok(())
    })();
    if let Err(e) = written {
        let _ = fs::remove_file(&tmp);
        return Err(e);
    }
    if let Err(e) = fs::rename(&tmp, &target) {
        let _ = fs::remove_file(&tmp);
        return Err(e.into());
    }
    sync_parent_dir(&target);
    Ok(())
}

/// Máximo de enlaces encadenados que se siguen (como `ELOOP` en Linux).
const MAX_SYMLINKS: usize = 40;

/// Sigue los enlaces simbólicos de `path` hasta el archivo real (exista o
/// no). Portátil: `symlink_metadata` y `read_link` funcionan en Linux y en
/// Windows; un `path` que no existe o no es enlace se devuelve tal cual.
fn resolve_symlinks(path: &Path) -> io::Result<PathBuf> {
    let mut target = path.to_path_buf();
    for _ in 0..MAX_SYMLINKS {
        match fs::symlink_metadata(&target) {
            Ok(meta) if meta.file_type().is_symlink() => {
                let link = fs::read_link(&target)?;
                target = if link.is_absolute() {
                    link
                } else {
                    target.parent().unwrap_or(Path::new("")).join(link)
                };
            }
            _ => return Ok(target),
        }
    }
    Err(io::Error::new(
        io::ErrorKind::InvalidInput,
        "demasiados enlaces simbólicos encadenados",
    ))
}

/// Contador del proceso para que cada guardado use un temporal distinto.
static TEMP_COUNTER: AtomicU64 = AtomicU64::new(0);

/// Intentos ante un temporal huérfano con el mismo nombre.
const TEMP_ATTEMPTS: usize = 16;

/// Crea con `create_new` un temporal `.<nombre>.<pid>.<n>.tmp` junto al
/// destino (misma carpeta = mismo volumen, requisito para que el renombrado
/// sea atómico). Nunca abre ni trunca un archivo que ya exista.
fn create_temp(target: &Path) -> io::Result<(PathBuf, File)> {
    let mut last = io::Error::new(
        io::ErrorKind::AlreadyExists,
        "no se pudo crear un temporal único",
    );
    for _ in 0..TEMP_ATTEMPTS {
        let tmp = temp_path(target)?;
        match OpenOptions::new().write(true).create_new(true).open(&tmp) {
            Ok(file) => return Ok((tmp, file)),
            Err(e) if e.kind() == io::ErrorKind::AlreadyExists => last = e,
            Err(e) => return Err(e),
        }
    }
    Err(last)
}

pub(super) fn temp_path(path: &Path) -> io::Result<PathBuf> {
    let name = path.file_name().ok_or_else(|| {
        io::Error::new(
            io::ErrorKind::InvalidInput,
            "la ruta no tiene nombre de archivo",
        )
    })?;
    let n = TEMP_COUNTER.fetch_add(1, Ordering::Relaxed);
    let mut tmp = OsString::from(".");
    tmp.push(name);
    tmp.push(format!(".{}.{n}.tmp", std::process::id()));
    Ok(path.with_file_name(tmp))
}

/// En Unix el renombrado solo es duradero tras sincronizar la carpeta. En
/// Windows no hace falta (ni se puede abrir una carpeta así): no se hace
/// nada. Es una mejora de durabilidad; si falla, el guardado ya es correcto.
#[cfg(unix)]
fn sync_parent_dir(path: &Path) {
    let dir = match path.parent() {
        Some(d) if !d.as_os_str().is_empty() => d,
        _ => Path::new("."),
    };
    if let Ok(d) = File::open(dir) {
        let _ = d.sync_all();
    }
}

#[cfg(not(unix))]
fn sync_parent_dir(_path: &Path) {}
