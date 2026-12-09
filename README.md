# Medidas Lun

Aplicación de escritorio para tomar medidas sobre imágenes, pensada sobre todo
para personajes: alturas, proporciones y comparativas. Se calibra la escala con
una referencia conocida y cada medida muestra su margen de error. Los documentos
se guardan en un formato propio con extensión `.lum`.

Hecha en Rust con GTK 4, para Linux y Windows, y con el consumo de memoria como
prioridad.

## Herramientas y exportación

- **Guías (G).** Clic para una horizontal, Mayús + clic para una vertical.
  Marca una horizontal como suelo desde el inspector. Mantén Ctrl para
  colocar o arrastrar un punto sin ajustar a las guías.
- **Círculo, elipse y división.** Marca el centro y borde, las esquinas
  opuestas o los extremos del segmento. Cambia el número de partes en el
  inspector.
- **Exportar ficha.** En el menú de la ventana puedes copiar la tabla de
  la imagen activa, guardarla como CSV o texto, o exportar la imagen SVG
  con las anotaciones.

## Descargas

Cada versión publicada tiene sus binarios en la página **Releases** del
repositorio:

- **Linux**: `Medidas_Lun-<versión>-x86_64.AppImage`. Dale permiso de ejecución
  (`chmod +x`) y ábrelo. Necesita una distribución con glibc 2.39 o posterior
  (Ubuntu 24.04, Fedora 40, Debian 13 o más recientes). Si el sistema no tiene
  FUSE, lánzalo con `--appimage-extract-and-run`.
- **Windows** (10 u 11, 64 bits): `medidas-lun-<versión>-windows-x86_64.zip`.
  Descomprímelo donde quieras y ejecuta `medidas-lun.exe` dentro de la carpeta
  `medidas-lun-windows`. No hace falta instalar nada.

Las compilaciones lanzadas a mano, sin versión publicada, se descargan desde la
ejecución del workflow (pestaña **Actions** > **Release** > la ejecución >
**Artifacts**).

## Compilar y ejecutar en local

Todo se compila dentro del distrobox `rust` (Ubuntu 24.04) mediante el script
`./cargo-box`, que usa el cargo de rustup del contenedor:

```bash
./cargo-box run                  # ejecutar la app
./cargo-box test --workspace     # tests
./cargo-box clippy --workspace --all-targets -- -D warnings
```

Requisitos dentro del contenedor: Rust 1.92 o posterior y `libgtk-4-dev`.

Para generar el AppImage en local:

```bash
distrobox enter rust -- bash -l scripts/build-appimage.sh
# resultado: dist/Medidas_Lun-<versión>-x86_64.AppImage
```

## Generar los binarios

Los binarios los genera GitHub Actions (`.github/workflows/release.yml`):

- **A mano**: pestaña **Actions** > **Release** > **Run workflow**. Genera el
  AppImage y el zip de Windows como artefactos de esa ejecución.
- **Versión publicada**: sube `version` en `[workspace.package]` del
  `Cargo.toml` raíz, haz commit y empuja una etiqueta con la misma versión:

  ```bash
  git tag v0.1.0
  git push origin v0.1.0
  ```

  El workflow comprueba que la etiqueta coincide con `Cargo.toml`, genera los
  dos paquetes y los adjunta a un Release con ese nombre.

Cada push y pull request pasa además por `.github/workflows/ci.yml`: formato,
clippy, tests (también los de interfaz, sobre Xvfb) y los tests del núcleo en
Windows.

## Licencia

[MPL-2.0](LICENSE).
