#!/usr/bin/env bash
# Genera dist/Medidas_Lun-<versión>-x86_64.AppImage con el binario release,
# GTK 4 y sus dependencias.
#
# Uso, desde la raíz del repositorio:
#   distrobox enter rust -- bash -l scripts/build-appimage.sh   # local
#   scripts/build-appimage.sh                                   # CI (ubuntu-24.04)
#
# Paquetes de sistema (Ubuntu 24.04): libgtk-4-dev, libgdk-pixbuf2.0-bin,
# librsvg2-bin, dconf-gsettings-backend, webp-pixbuf-loader, curl.
#
# Cómo se monta:
#   - linuxdeploy copia las bibliotecas que necesitan el binario, los
#     cargadores de gdk-pixbuf y el módulo GIO de dconf, y fija su RPATH
#     (excluye glibc, libGL y demás bibliotecas que deben venir del sistema).
#   - Los datos de ejecución de GTK (cargadores, esquemas de GLib) y el
#     lanzador AppRun se preparan aquí a mano: sin el plugin GTK de
#     linuxdeploy, que no tiene versiones publicadas, fuerza GDK_BACKEND=x11
#     y arrastra todos los cargadores (incluido el de SVG con librsvg).
#   - appimagetool empaqueta el AppDir con el runtime type2 descargado aparte.
# Las herramientas se descargan en versión fija y se verifica su SHA-256.
# Ni el contenedor ni CI tienen FUSE: se ejecutan extrayéndose
# (APPIMAGE_EXTRACT_AND_RUN=1).
set -euo pipefail

ROOT="$(cd "$(dirname "$0")/.." && pwd)"
cd "$ROOT"

ID="net.medidas.Lun"
BIN="medidas-lun"
VERSION="$(scripts/version.sh)"
OUT="$ROOT/dist/Medidas_Lun-$VERSION-x86_64.AppImage"
WORK="$ROOT/target/appimage"
APPDIR="$WORK/AppDir"
TOOLS="${APPIMAGE_TOOLS_DIR:-$ROOT/target/appimage-tools}"
export APPIMAGE_EXTRACT_AND_RUN=1

if [ "$(uname -m)" != "x86_64" ]; then
    echo "Este script solo genera AppImage x86_64." >&2
    exit 1
fi

# El cargo de apt del contenedor es demasiado antiguo: se prefiere el de rustup.
if [ -z "${CARGO:-}" ]; then
    if [ -x "$HOME/.cargo/bin/cargo" ]; then CARGO="$HOME/.cargo/bin/cargo"; else CARGO="cargo"; fi
fi

# ----- Herramientas (versión fija + SHA-256) -----

LINUXDEPLOY_URL="https://github.com/linuxdeploy/linuxdeploy/releases/download/1-alpha-20251107-1/linuxdeploy-x86_64.AppImage"
LINUXDEPLOY_SHA256="c20cd71e3a4e3b80c3483cef793cda3f4e990aca14014d23c544ca3ce1270b4d"
APPIMAGETOOL_URL="https://github.com/AppImage/appimagetool/releases/download/1.9.1/appimagetool-x86_64.AppImage"
APPIMAGETOOL_SHA256="ed4ce84f0d9caff66f50bcca6ff6f35aae54ce8135408b3fa33abfc3cb384eb0"
RUNTIME_URL="https://github.com/AppImage/type2-runtime/releases/download/20251108/runtime-x86_64"
RUNTIME_SHA256="2fca8b443c92510f1483a883f60061ad09b46b978b2631c807cd873a47ec260d"

# fetch <nombre> <url> <sha256>: descarga a $TOOLS si falta o no coincide.
fetch() {
    local dest="$TOOLS/$1" url="$2" sum="$3"
    if [ -f "$dest" ] && echo "$sum  $dest" | sha256sum --check --status; then
        return
    fi
    mkdir -p "$TOOLS"
    echo "Descargando $1"
    curl -fsSL --retry 3 -o "$dest.part" "$url"
    if ! echo "$sum  $dest.part" | sha256sum --check --status; then
        echo "Suma SHA-256 incorrecta para $1 ($url)" >&2
        rm -f "$dest.part"
        exit 1
    fi
    mv -f "$dest.part" "$dest"
    chmod +x "$dest"
}

fetch linuxdeploy "$LINUXDEPLOY_URL" "$LINUXDEPLOY_SHA256"
fetch appimagetool "$APPIMAGETOOL_URL" "$APPIMAGETOOL_SHA256"
fetch runtime-x86_64 "$RUNTIME_URL" "$RUNTIME_SHA256"

# ----- Binario -----

"$CARGO" build --release --locked -p medidas-gtk

# ----- AppDir -----

rm -rf "$WORK"
mkdir -p "$APPDIR/usr/bin"
install -m 755 "target/release/$BIN" "$APPDIR/usr/bin/$BIN"

# Iconos PNG (GTK los carga sin el cargador de SVG); el SVG lo copia linuxdeploy.
for size in 16 32 48 64 128 256; do
    dir="$APPDIR/usr/share/icons/hicolor/${size}x${size}/apps"
    mkdir -p "$dir"
    rsvg-convert -w "$size" -h "$size" "assets/icons/$ID.svg" -o "$dir/$ID.png"
done

# Tipo MIME de los .lum (lo registran los integradores de AppImage).
install -D -m 644 "assets/$ID.xml" "$APPDIR/usr/share/mime/packages/$ID.xml"

# Cargadores de gdk-pixbuf. En Ubuntu PNG y JPEG van dentro de
# libgdk_pixbuf (y GTK 4 decodifica PNG, JPEG y TIFF por su cuenta); se
# añaden los módulos de los demás formatos que acepta «Importar». Nada de SVG:
# arrastraría librsvg.
PIXBUF_VERSION="$(pkg-config --variable=gdk_pixbuf_binary_version gdk-pixbuf-2.0)"
PIXBUF_SRC="$(pkg-config --variable=gdk_pixbuf_moduledir gdk-pixbuf-2.0)"
PIXBUF_QUERY="$(pkg-config --variable=gdk_pixbuf_query_loaders gdk-pixbuf-2.0)"
PIXBUF_DIR="$APPDIR/usr/lib/gdk-pixbuf-2.0/$PIXBUF_VERSION"
mkdir -p "$PIXBUF_DIR/loaders"
for fmt in png jpeg gif bmp ico tiff webp; do
    loader="$PIXBUF_SRC/libpixbufloader-$fmt.so"
    if [ -f "$loader" ]; then
        cp "$loader" "$PIXBUF_DIR/loaders/"
    elif [ "$fmt" = "webp" ]; then
        echo "Aviso: falta el cargador WebP (paquete webp-pixbuf-loader)." >&2
    fi
done

# Módulo GIO de dconf: sin él, GSettings usaría el backend en memoria (avisa
# por stderr y no guarda las preferencias del diálogo de archivos).
GIO_SRC="$(pkg-config --variable=giomoduledir gio-2.0)"
mkdir -p "$APPDIR/usr/lib/gio/modules"
if [ -f "$GIO_SRC/libdconfsettings.so" ]; then
    cp "$GIO_SRC/libdconfsettings.so" "$APPDIR/usr/lib/gio/modules/"
else
    echo "Aviso: falta libdconfsettings.so (paquete dconf-gsettings-backend)." >&2
fi

# Esquemas de GSettings que usa GTK 4 (diálogo de archivos, etc.).
SCHEMAS_SRC="$(pkg-config --variable=prefix gio-2.0)/share/glib-2.0/schemas"
SCHEMAS="$APPDIR/usr/share/glib-2.0/schemas"
mkdir -p "$SCHEMAS"
cp "$SCHEMAS_SRC"/org.gtk.gtk4.Settings.*.gschema.xml "$SCHEMAS/"
glib-compile-schemas --strict "$SCHEMAS"

# Lanzador. loaders.cache exige rutas absolutas (gdk-pixbuf de Ubuntu no es
# reubicable) y el AppImage se monta en una ruta distinta en cada arranque:
# se guarda una plantilla con @APPDIR@ y AppRun la concreta al arrancar.
cat >"$WORK/AppRun" <<'APPRUN'
#!/bin/sh
# Lanzador de Medidas Lun en AppImage: hace que GTK use lo empaquetado
# (cargadores de imágenes, esquemas, módulos) y no lo del sistema anfitrión.
HERE="$(dirname "$(readlink -f "$0")")"
PIXBUF="$HERE/usr/lib/gdk-pixbuf-2.0/@PIXBUF_VERSION@"

# loaders.cache con las rutas de este montaje, en el directorio temporal del
# usuario. Se borran los de montajes que ya no existen.
tmp="${XDG_RUNTIME_DIR:-${TMPDIR:-/tmp}}"
for old in "$tmp"/net.medidas.Lun-loaders-*.cache; do
    [ -f "$old" ] || continue
    dir="$(sed -n '1s/^# AppDir: //p' "$old")"
    if [ -z "$dir" ] || [ ! -d "$dir" ]; then rm -f "$old"; fi
done
key="$(printf '%s' "$HERE" | cksum | cut -d' ' -f1)"
cache="$tmp/net.medidas.Lun-loaders-$key.cache"
if [ ! -f "$cache" ]; then
    # Escapado para el formato de la caché (\ y ") y para sed (\ & |).
    esc="$(printf '%s' "$HERE" | sed -e 's/[\\"]/\\&/g' -e 's/[\\&|]/\\&/g')"
    { printf '# AppDir: %s\n' "$HERE"; sed "s|@APPDIR@|$esc|g" "$PIXBUF/loaders.cache.in"; } \
        >"$cache.$$" 2>/dev/null && mv -f "$cache.$$" "$cache" 2>/dev/null
fi
# Si no se pudo escribir, una ruta inexistente deja solo los formatos
# integrados (PNG, JPEG) en vez de cargar módulos del anfitrión.
export GDK_PIXBUF_MODULE_FILE="$cache"
export GDK_PIXBUF_MODULEDIR="$PIXBUF/loaders"
export GSETTINGS_SCHEMA_DIR="$HERE/usr/share/glib-2.0/schemas"
export GIO_MODULE_DIR="$HERE/usr/lib/gio/modules"
# Módulos de GTK (métodos de entrada, impresión) del paquete, no del anfitrión:
# los del sistema pueden ser de otra versión de GTK.
export GTK_EXE_PREFIX="$HERE/usr"
export XDG_DATA_DIRS="$HERE/usr/share:${XDG_DATA_DIRS:-/usr/local/share:/usr/share}"
exec "$HERE/usr/bin/medidas-lun" "$@"
APPRUN
sed -i "s|@PIXBUF_VERSION@|$PIXBUF_VERSION|" "$WORK/AppRun"
chmod +x "$WORK/AppRun"

# ----- Dependencias (linuxdeploy) -----

"$TOOLS/linuxdeploy" \
    --appdir "$APPDIR" \
    --executable "$APPDIR/usr/bin/$BIN" \
    --desktop-file "assets/$ID.desktop" \
    --icon-file "assets/icons/$ID.svg" \
    --deploy-deps-only "$PIXBUF_DIR/loaders" \
    --deploy-deps-only "$APPDIR/usr/lib/gio/modules" \
    --custom-apprun "$WORK/AppRun"

# Plantilla de loaders.cache, generada sobre los cargadores ya copiados.
# Con GDK_PIXBUF_MODULEDIR, gdk-pixbuf-query-loaders lista ese directorio.
GDK_PIXBUF_MODULEDIR="$PIXBUF_DIR/loaders" "$PIXBUF_QUERY" \
    | sed "s|$APPDIR|@APPDIR@|g" >"$PIXBUF_DIR/loaders.cache.in"
if grep -q "^\"/" "$PIXBUF_DIR/loaders.cache.in"; then
    echo "loaders.cache.in contiene rutas fuera del AppDir" >&2
    exit 1
fi

# ----- AppImage -----

mkdir -p "$ROOT/dist"
rm -f "$OUT"
ARCH=x86_64 "$TOOLS/appimagetool" --no-appstream \
    --runtime-file "$TOOLS/runtime-x86_64" "$APPDIR" "$OUT"

echo
echo "AppImage: $OUT ($(du -h "$OUT" | cut -f1))"
