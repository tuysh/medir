//! Solo al compilar para Windows: incrusta en el `.exe` el icono
//! (`assets/icons/net.medidas.Lun.ico`) y la información de versión que
//! muestran el Explorador y el Administrador de tareas.
//!
//! Usa `windres` de binutils (MinGW) directamente, sin dependencias de
//! compilación: en MSYS2 viene con la toolchain; para compilación cruzada se
//! usa `<arch>-w64-mingw32-windres`. La variable `WINDRES` permite elegir otro.
//! En el resto de destinos no hace nada.

use std::env;
use std::path::{Path, PathBuf};
use std::process::Command;

fn main() {
    println!("cargo:rerun-if-changed=build.rs");
    println!("cargo:rerun-if-env-changed=WINDRES");
    if env::var("CARGO_CFG_TARGET_OS").as_deref() != Ok("windows") {
        return;
    }
    let manifest = PathBuf::from(env::var_os("CARGO_MANIFEST_DIR").expect("CARGO_MANIFEST_DIR"));
    let icon = manifest
        .join("..")
        .join("..")
        .join("assets")
        .join("icons")
        .join("net.medidas.Lun.ico");
    println!("cargo:rerun-if-changed={}", icon.display());
    if env::var("CARGO_CFG_TARGET_ENV").as_deref() != Ok("gnu") {
        // Con MSVC haría falta `rc.exe`; el paquete oficial usa MinGW.
        println!("cargo:warning=el icono del .exe solo se incrusta con el destino windows-gnu");
        return;
    }

    let out = PathBuf::from(env::var_os("OUT_DIR").expect("OUT_DIR"));
    let rc = out.join("medidas-lun.rc");
    let obj = out.join("medidas-lun-res.o");
    std::fs::write(&rc, rc_source(&icon)).expect("no se pudo escribir el .rc");

    let windres = env::var("WINDRES").unwrap_or_else(|_| {
        if cfg!(windows) {
            "windres".to_owned()
        } else {
            let arch = env::var("CARGO_CFG_TARGET_ARCH").unwrap_or_default();
            format!("{arch}-w64-mingw32-windres")
        }
    });
    let status = Command::new(&windres)
        .arg("--input")
        .arg(&rc)
        .arg("--output-format=coff")
        .arg("--output")
        .arg(&obj)
        .status()
        .unwrap_or_else(|e| panic!("no se pudo ejecutar `{windres}`: {e}"));
    assert!(status.success(), "`{windres}` falló ({status})");

    // Un objeto que solo contiene recursos no exporta símbolos: dentro de
    // una biblioteca estática el enlazador lo descartaría, así que se pasa
    // como argumento directo al enlazar el binario.
    println!("cargo:rustc-link-arg-bins={}", obj.display());
}

/// Guion de recursos: icono (id 1, el que usan el Explorador y GTK para la
/// ventana) y bloque de versión, a partir de la versión del paquete.
fn rc_source(icon: &Path) -> String {
    // `windres` interpreta las barras invertidas como escapes de C.
    let icon = icon.display().to_string().replace('\\', "/");
    let version = env::var("CARGO_PKG_VERSION").unwrap_or_default();
    let num = |key: &str| env::var(key).unwrap_or_else(|_| "0".to_owned());
    let (major, minor, patch) = (
        num("CARGO_PKG_VERSION_MAJOR"),
        num("CARGO_PKG_VERSION_MINOR"),
        num("CARGO_PKG_VERSION_PATCH"),
    );
    format!(
        r#"1 ICON "{icon}"
1 VERSIONINFO
FILEVERSION {major},{minor},{patch},0
PRODUCTVERSION {major},{minor},{patch},0
FILEOS 0x40004
FILETYPE 0x1
BEGIN
  BLOCK "StringFileInfo"
  BEGIN
    BLOCK "000004B0"
    BEGIN
      VALUE "FileDescription", "Medidas Lun"
      VALUE "FileVersion", "{version}"
      VALUE "InternalName", "medidas-lun"
      VALUE "OriginalFilename", "medidas-lun.exe"
      VALUE "ProductName", "Medidas Lun"
      VALUE "ProductVersion", "{version}"
    END
  END
  BLOCK "VarFileInfo"
  BEGIN
    VALUE "Translation", 0x0, 1200
  END
END
"#
    )
}
