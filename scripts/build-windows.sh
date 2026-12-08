#!/usr/bin/env bash
# Genera el paquete de Windows: dist/medidas-lun-windows/ (el .exe, todas las
# DLL que necesita y los datos de ejecución de GTK 4) y
# dist/medidas-lun-<versión>-windows-x86_64.zip.
#
# Se ejecuta en el bash de MSYS2, entorno UCRT64, con estos paquetes:
#   mingw-w64-ucrt-x86_64-{gtk4,gcc,pkgconf,rust,webp-pixbuf-loader} zip
# (`objdump`, que lee las importaciones de cada DLL, viene con binutils, que
# instala gcc.)
# Rust es el de MSYS2 (mismo CRT, UCRT, y mismo gcc que las DLL de GTK);
# cargo rechaza compilar si es anterior al `rust-version` del workspace.
#
# Estructura plana: el .exe y las DLL en la raíz; `lib/` y `share/` al lado.
# GLib y gdk-pixbuf buscan sus datos relativos a la carpeta de sus DLL, así
# que la carpeta funciona desde cualquier ruta sin instalar nada.
set -euo pipefail

ROOT="$(cd "$(dirname "$0")/.." && pwd)"
cd "$ROOT"

BIN="medidas-lun"
VERSION="$(scripts/version.sh)"
DIST="$ROOT/dist"
NAME="medidas-lun-windows"
OUT="$DIST/$NAME"
ZIP="$DIST/medidas-lun-$VERSION-windows-x86_64.zip"
PREFIX="${MINGW_PREFIX:?Ejecuta este script en un shell UCRT64 de MSYS2}"

rustc --version
cargo build --release --locked -p medidas-gtk

rm -rf "$OUT" "$ZIP"
mkdir -p "$OUT"
cp "target/release/$BIN.exe" "$OUT/"

# ----- Cargadores de gdk-pixbuf -----
# El gdk-pixbuf de MSYS2 lleva integrados PNG, JPEG, GIF, BMP, ICO y TIFF;
# los módulos externos que haya de esos formatos (y WebP) se copian. Nada de
# SVG: arrastraría librsvg.
PIXBUF_REL="lib/gdk-pixbuf-2.0/2.10.0"
mkdir -p "$OUT/$PIXBUF_REL/loaders"
loaders=()
for f in "$PREFIX/$PIXBUF_REL/loaders"/*.dll; do
    [ -e "$f" ] || continue
    case "$(basename "$f")" in
        *png* | *jpeg* | *gif* | *bmp* | *ico* | *tiff* | *webp*)
            cp "$f" "$OUT/$PIXBUF_REL/loaders/"
            loaders+=("$f")
            ;;
    esac
done
# gdk-pixbuf es reubicable en MSYS2: gdk-pixbuf-query-loaders escribe las
# rutas relativas a su prefijo (lib\gdk-pixbuf-2.0\...), que es la misma
# estructura que la de la carpeta del paquete.
# Sin argumentos listaría todos los del sistema: si no hay ninguno que
# copiar, la caché queda vacía (solo los formatos integrados).
if [ "${#loaders[@]}" -gt 0 ]; then
    # Un .exe nativo escribe CRLF en la tubería; la caché va con LF.
    "$PREFIX/bin/gdk-pixbuf-query-loaders.exe" "${loaders[@]}" | tr -d '\r' >"$OUT/$PIXBUF_REL/loaders.cache"
else
    : >"$OUT/$PIXBUF_REL/loaders.cache"
fi
if grep -qE '^"[A-Za-z]:' "$OUT/$PIXBUF_REL/loaders.cache"; then
    echo "loaders.cache contiene rutas absolutas" >&2
    exit 1
fi

# ----- DLL: recorrido de dependencias -----
# Se leen las importaciones de cada PE con `objdump -p` (solo la tabla de
# importación normal: las de carga diferida son opcionales) y se resuelven
# por nombre, sin depender de PATH ni del orden de búsqueda de ninguna
# herramienta: si la DLL está en $PREFIX/bin se copia al paquete y se
# recorren a su vez sus importaciones; si es de Windows (System32 o un
# conjunto de API api-ms-*/ext-ms-*) se deja fuera.
SYS32="$(cygpath -S)"

# imports <pe>: nombres de las DLL que importa directamente. Falla si
# objdump no puede leer el archivo o no encuentra ninguna importación (todo
# PE de Windows importa al menos KERNEL32.dll): así un cambio de formato de
# objdump no hace pasar la comprobación en vacío.
imports() {
    local dump names
    if ! dump="$(objdump -p "$1")"; then
        echo "ERROR: objdump no pudo leer $1" >&2
        return 1
    fi
    names="$(tr -d '\r' <<<"$dump" | awk '
        /^The Import Tables/ { on = 1; next }
        /^The / || /^There / { on = 0 }
        on && $1 == "DLL" && $2 == "Name:" { print $3 }')"
    if [ -z "$names" ]; then
        echo "ERROR: no se encontraron importaciones en $1. Cabeceras de objdump:" >&2
        grep -E '^(The|There) ' <<<"$dump" | sed 's/^/  /' >&2
        return 1
    fi
    printf '%s\n' "$names"
}

# is_system <dll>: es de Windows. NTFS no distingue mayúsculas, así que la
# prueba de existencia en System32 vale para «KERNEL32.dll» o «kernel32.dll».
is_system() {
    case "${1,,}" in api-ms-* | ext-ms-*) return 0 ;; esac
    [ -f "$SYS32/$1" ]
}

declare -A seen=()
queue=("$OUT/$BIN.exe")
for f in "$OUT/$PIXBUF_REL/loaders"/*.dll; do
    [ -e "$f" ] && queue+=("$f")
done
unresolved=()
while [ "${#queue[@]}" -gt 0 ]; do
    pe="${queue[0]}"
    queue=("${queue[@]:1}")
    list="$(imports "$pe")" || exit 1
    mapfile -t names <<<"$list"
    for dll in "${names[@]}"; do
        key="${dll,,}"
        [ -z "${seen[$key]:-}" ] || continue
        seen[$key]=1
        if [ -f "$PREFIX/bin/$dll" ]; then
            cp "$PREFIX/bin/$dll" "$OUT/"
            queue+=("$OUT/$dll")
        elif ! is_system "$dll"; then
            unresolved+=("$dll (importada por $(basename "$pe"))")
        fi
    done
done
if [ "${#unresolved[@]}" -gt 0 ]; then
    echo "DLL que no están ni en $PREFIX/bin ni en Windows:" >&2
    printf '  %s\n' "${unresolved[@]}" >&2
    exit 1
fi
echo "Copiadas $(find "$OUT" -maxdepth 1 -iname '*.dll' | wc -l) DLL de $PREFIX/bin."

# ----- Datos de ejecución -----
# Esquemas de GSettings de GTK 4 (sin ellos GTK aborta al consultarlos).
SCHEMAS="$OUT/share/glib-2.0/schemas"
mkdir -p "$SCHEMAS"
cp "$PREFIX"/share/glib-2.0/schemas/org.gtk.gtk4.Settings.*.gschema.xml "$SCHEMAS/"
glib-compile-schemas --strict "$SCHEMAS"
rm "$SCHEMAS"/*.gschema.xml

# Traducciones de GTK y GLib al español (la interfaz de la app es en
# español; así los textos propios de GTK también lo son).
for mo in gtk40 glib20; do
    src="$PREFIX/share/locale/es/LC_MESSAGES/$mo.mo"
    if [ -f "$src" ]; then
        install -D -m 644 "$src" "$OUT/share/locale/es/LC_MESSAGES/$mo.mo"
    fi
done

# Licencias de los paquetes de MSYS2 cuyas DLL se distribuyen.
for dll in "$OUT"/*.dll "$OUT/$PIXBUF_REL/loaders"/*.dll; do
    [ -e "$dll" ] || continue
    src="$PREFIX/bin/$(basename "$dll")"
    [ -e "$src" ] || src="$PREFIX/$PIXBUF_REL/loaders/$(basename "$dll")"
    pkg="$(pacman -Qqo "$src" 2>/dev/null)" || continue
    real="${pkg#"${MINGW_PACKAGE_PREFIX:-mingw-w64-ucrt-x86_64}"-}"
    if [ -d "$PREFIX/share/licenses/$real" ] && [ ! -d "$OUT/licenses/$real" ]; then
        mkdir -p "$OUT/licenses"
        cp -r "$PREFIX/share/licenses/$real" "$OUT/licenses/"
    fi
done

# ----- Comprobación final -----
# Invariante del paquete, independiente de la recogida anterior: toda DLL
# que importe un binario DEL PAQUETE (el .exe, sus DLL y los cargadores)
# está en la raíz del paquete o es de Windows. No se recorren las DLL de
# Windows: sus dependencias son cosa del sistema.
check_bundle() {
    local bad=0 pe dll list
    for pe in "$OUT"/*.exe "$OUT"/*.dll "$OUT/$PIXBUF_REL/loaders"/*.dll; do
        [ -e "$pe" ] || continue
        list="$(imports "$pe")" || return 1
        while IFS= read -r dll; do
            if [ -f "$OUT/$dll" ] || is_system "$dll"; then
                continue
            fi
            echo "FALTA: $dll (importada por ${pe#"$OUT"/})" >&2
            bad=1
        done <<<"$list"
    done
    return "$bad"
}
if ! check_bundle; then
    echo "El paquete no es autosuficiente." >&2
    exit 1
fi

echo "Cargadores de gdk-pixbuf:"
find "$OUT/$PIXBUF_REL/loaders" -name '*.dll' -printf '  %f\n'
echo "loaders.cache (rutas):"
grep '\.dll"$' "$OUT/$PIXBUF_REL/loaders.cache" | sed 's/^/  /' || echo "  (ninguna: solo formatos integrados)"
echo "Licencias copiadas: $(find "$OUT/licenses" -mindepth 1 -maxdepth 1 -type d 2>/dev/null | wc -l)"
echo "Paquete: $(find "$OUT" -type f | wc -l) archivos, $(du -sh "$OUT" | cut -f1)"

# ----- Zip -----
(cd "$DIST" && zip -q -r -9 "$(basename "$ZIP")" "$NAME")
echo "Paquete: $ZIP ($(du -h "$ZIP" | cut -f1))"
