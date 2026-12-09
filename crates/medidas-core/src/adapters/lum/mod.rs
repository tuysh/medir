//! Formato de archivo propio `.lum`: un único archivo autocontenido con el
//! documento y los bytes originales de sus imágenes.
//!
//! ```text
//! cabecera (12 bytes): mágico [89 'L' 'U' 'M' 0D 0A 1A 0A] · versión u16 · banderas u16
//! cuerpo:              ver `body.rs` (desde v6, con registros de documento al final)
//! cola:                CRC-32 u32 de todo lo anterior (cabecera incluida)
//! ```
//!
//! El mágico sigue la idea de PNG: el byte alto detecta transferencias de 7
//! bits y `\r\n`/`\x1a`/`\n` detectan conversiones de fin de línea.
//!
//! **Migración.** La versión se lee antes que nada. Se escribe la menor
//! versión capaz de representar el documento (v1 si no tiene reglas de
//! cabezas ni fichas, v2 si tiene reglas pero no fichas, v3 si sus fichas
//! no usan el punto más alto ni la planta del pie, v4 si no tiene
//! contornos, v5 si la comparativa está vacía, v6 si ninguna imagen tiene
//! guías), para que las versiones
//! anteriores de la app sigan abriendo lo que no usa nada nuevo;
//! [`FORMAT_VERSION`] es la más nueva que se escribe y se lee. Hasta ahora
//! las versiones solo añaden tipos de registro o valores dentro de uno (v6
//! añade además una lista de registros al final del cuerpo), así
//! que un único lector (`body.rs`) sirve para todas: recibe la versión del
//! archivo y rechaza con [`LumError::UnsupportedFeature`] lo que esa
//! versión aún no tenía. Cada versión antigua se sigue leyendo exactamente igual que
//! cuando era la actual. Un archivo de una versión posterior a
//! [`FORMAT_VERSION`] se rechaza con [`LumError::UnsupportedVersion`] sin
//! intentar leerlo. Si una versión futura cambia la disposición del cuerpo
//! y no solo añade registros, tendrá su propia rama o módulo lector.
//!
//! - v1: formato inicial.
//! - v2: registro de medida 6 (regla de cabezas).
//! - v3: registro de medida 7 (ficha del personaje).
//! - v4: puntos 10 y 11 de la ficha (punto más alto y planta del pie).
//! - v5: registro de medida 8 (contorno estimado).
//! - v6: registros de documento tras las imágenes; el 0, la comparativa.
//! - v7: registro de documento 1 (líneas guía y suelo de cada imagen).
//!
//! - v8: círculo, elipse y división de segmentos.
//!
//! **Robustez.** Toda longitud o recuento se contrasta con los bytes que
//! quedan en el archivo antes de reservar memoria; los valores se validan
//! con los constructores del dominio. Nada provoca un pánico.
//!
//! **Memoria.** Al leer, los bytes de cada imagen van directamente a su
//! búfer definitivo (que se comparte después sin copiar); al escribir, se
//! vuelcan desde ese mismo búfer.

mod body;
mod codec;
mod crc;

use std::ffi::OsString;
use std::fmt;
use std::fs::{self, File, OpenOptions};
use std::io::{self, BufReader, BufWriter, Read, Write};
use std::path::{Path, PathBuf};
use std::sync::atomic::{AtomicU64, Ordering};

use crate::app::DocumentStore;
use crate::domain::{Document, DomainError};
use codec::{Input, Output};
use crc::Crc32;

/// Extensión de archivo (sin punto).
pub const EXTENSION: &str = "lum";
/// Número mágico del principio del archivo.
pub const MAGIC: [u8; 8] = [0x89, b'L', b'U', b'M', b'\r', b'\n', 0x1A, b'\n'];
/// Versión de formato más nueva que esta compilación escribe y lee (cada
/// archivo se escribe con la menor que lo puede representar).
pub const FORMAT_VERSION: u16 = 8;

const HEADER_LEN: u64 = 8 + 2 + 2;
const TRAILER_LEN: u64 = 4;

/// Error al leer o escribir un `.lum`.
#[derive(Debug)]
pub enum LumError {
    Io(io::Error),
    /// No empieza por el número mágico: no es un `.lum`.
    NotLum,
    /// Archivo de una versión más nueva que esta aplicación.
    UnsupportedVersion {
        found: u16,
        newest: u16,
    },
    /// El archivo acaba antes de lo que declara.
    Truncated,
    /// Estructura inválida.
    Corrupt(&'static str),
    /// El CRC no coincide: el archivo está dañado.
    ChecksumMismatch,
    /// El archivo usa un tipo de dato que esta versión no conoce.
    UnsupportedFeature(&'static str),
    /// Los datos se leyeron pero no cumplen las reglas del dominio.
    Invalid(DomainError),
    /// El documento excede los límites del formato.
    TooLarge,
}

impl fmt::Display for LumError {
    fn fmt(&self, f: &mut fmt::Formatter<'_>) -> fmt::Result {
        match self {
            LumError::Io(e) => write!(f, "error de E/S: {e}"),
            LumError::NotLum => f.write_str("el archivo no es un documento .lum"),
            LumError::UnsupportedVersion { found, newest } => write!(
                f,
                "el archivo es de una versión más nueva ({found}); esta aplicación lee hasta la {newest}"
            ),
            LumError::Truncated => f.write_str("el archivo está incompleto"),
            LumError::Corrupt(what) => write!(f, "el archivo está dañado ({what})"),
            LumError::ChecksumMismatch => {
                f.write_str("el archivo está dañado (la suma de control no coincide)")
            }
            LumError::UnsupportedFeature(what) => {
                write!(f, "el archivo usa un {what} que esta versión no conoce")
            }
            LumError::Invalid(e) => write!(f, "el archivo contiene datos no válidos: {e}"),
            LumError::TooLarge => f.write_str("el documento es demasiado grande para guardarlo"),
        }
    }
}

impl std::error::Error for LumError {
    fn source(&self) -> Option<&(dyn std::error::Error + 'static)> {
        match self {
            LumError::Io(e) => Some(e),
            LumError::Invalid(e) => Some(e),
            _ => None,
        }
    }
}

impl From<io::Error> for LumError {
    fn from(e: io::Error) -> Self {
        if e.kind() == io::ErrorKind::UnexpectedEof {
            LumError::Truncated
        } else {
            LumError::Io(e)
        }
    }
}

impl From<DomainError> for LumError {
    fn from(e: DomainError) -> Self {
        LumError::Invalid(e)
    }
}

/// Escribe el documento completo en `writer` y lo devuelve.
pub fn write<W: Write>(writer: W, doc: &Document) -> Result<W, LumError> {
    let mut out = Output::new(writer);
    out.put(&MAGIC)?;
    let version = body::min_version(doc);
    out.u16(version)?;
    out.u16(0)?; // banderas: ninguna definida
    body::write_body(&mut out, doc, version)?;
    out.finish()
}

/// Lee un documento de `reader`, que debe contener exactamente `len` bytes
/// (el tamaño del archivo).
pub fn read<R: Read>(mut reader: R, len: u64) -> Result<Document, LumError> {
    let mut magic = [0u8; 8];
    let n = len.min(8) as usize;
    reader.read_exact(&mut magic[..n])?;
    if magic[..n] != MAGIC[..n] {
        return Err(LumError::NotLum);
    }
    if len < HEADER_LEN + TRAILER_LEN {
        return Err(LumError::Truncated);
    }
    let mut crc = Crc32::new();
    crc.update(&magic);
    let mut input = Input::new(reader, len - 8 - TRAILER_LEN, crc);
    let version = u16::from_le_bytes(input.array()?);
    let flags = u16::from_le_bytes(input.array()?);
    let doc = match version {
        0 => return Err(LumError::Corrupt("versión 0")),
        1..=FORMAT_VERSION => {
            if flags != 0 {
                return Err(LumError::UnsupportedFeature("indicador de cabecera"));
            }
            body::read_body(&mut input, version)?
        }
        found => {
            return Err(LumError::UnsupportedVersion {
                found,
                newest: FORMAT_VERSION,
            })
        }
    };
    input.finish()?;
    Ok(doc)
}

/// Abre un `.lum` del disco.
pub fn load(path: &Path) -> Result<Document, LumError> {
    let file = File::open(path)?;
    let len = file.metadata()?.len();
    read(BufReader::new(file), len)
}

/// Guarda de forma atómica: escribe un temporal en la misma carpeta, lo
/// sincroniza con el disco y lo renombra sobre el destino. `fs::rename`
/// sustituye el destino tanto en Linux como en Windows (`MoveFileExW` con
/// `MOVEFILE_REPLACE_EXISTING`). Si algo falla, el archivo anterior queda
/// intacto y el temporal se borra.
///
/// Si `path` es un enlace simbólico se escribe sobre el archivo al que
/// apunta (el enlace se conserva), no se sustituye el enlace por un archivo.
pub fn save(path: &Path, doc: &Document) -> Result<(), LumError> {
    let target = resolve_symlinks(path)?;
    let (tmp, file) = create_temp(&target)?;
    // A partir de aquí el temporal es nuestro: se borra ante cualquier fallo.
    let written = (|| -> Result<(), LumError> {
        let file = write(BufWriter::new(file), doc)?
            .into_inner()
            .map_err(|e| LumError::Io(e.into_error()))?;
        file.sync_all()?;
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
fn resolve_symlinks(path: &Path) -> Result<PathBuf, LumError> {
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
    Err(LumError::Io(io::Error::new(
        io::ErrorKind::InvalidInput,
        "demasiados enlaces simbólicos encadenados",
    )))
}

/// Contador del proceso para que cada guardado use un temporal distinto.
static TEMP_COUNTER: AtomicU64 = AtomicU64::new(0);

/// Intentos ante un temporal huérfano con el mismo nombre.
const TEMP_ATTEMPTS: usize = 16;

/// Crea con `create_new` un temporal `.<nombre>.<pid>.<n>.tmp` junto al
/// destino (misma carpeta = mismo volumen, requisito para que el renombrado
/// sea atómico). Nunca abre ni trunca un archivo que ya exista.
fn create_temp(target: &Path) -> Result<(PathBuf, File), LumError> {
    let mut last = io::Error::new(
        io::ErrorKind::AlreadyExists,
        "no se pudo crear un temporal único",
    );
    for _ in 0..TEMP_ATTEMPTS {
        let tmp = temp_path(target)?;
        match OpenOptions::new().write(true).create_new(true).open(&tmp) {
            Ok(file) => return Ok((tmp, file)),
            Err(e) if e.kind() == io::ErrorKind::AlreadyExists => last = e,
            Err(e) => return Err(e.into()),
        }
    }
    Err(last.into())
}

fn temp_path(path: &Path) -> Result<PathBuf, LumError> {
    let name = path.file_name().ok_or_else(|| {
        LumError::Io(io::Error::new(
            io::ErrorKind::InvalidInput,
            "la ruta no tiene nombre de archivo",
        ))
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

/// Implementación del puerto de persistencia con archivos `.lum`.
#[derive(Debug, Clone, Copy, Default)]
pub struct LumStore;

impl DocumentStore for LumStore {
    type Error = LumError;

    fn load(&self, path: &Path) -> Result<Document, LumError> {
        load(path)
    }

    fn save(&self, path: &Path, document: &Document) -> Result<(), LumError> {
        save(path, document)
    }
}

#[cfg(test)]
mod tests;
