#!/usr/bin/env bash
# Genera el paquete de Windows: dist/medidas-lun-windows/ (el .exe, todas las
# DLL que necesita y los datos de ejecución de GTK 4) y
# dist/medidas-lun-<versión>-windows-x86_64.zip.
#
# Se ejecuta en el bash de MSYS2, entorno UCRT64, con estos paquetes:
#   mingw-w64-ucrt-x86_64-{gtk4,gcc,pkgconf,rust,ntldd,webp-pixbuf-loader} zip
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
    "$PREFIX/bin/gdk-pixbuf-query-loaders.exe" "${loaders[@]}" >"$OUT/$PIXBUF_REL/loaders.cache"
else
    : >"$OUT/$PIXBUF_REL/loaders.cache"
fi
if grep -qE '^"[A-Za-z]:' "$OUT/$PIXBUF_REL/loaders.cache"; then
    echo "loaders.cache contiene rutas absolutas" >&2
    exit 1
fi

# ----- DLL: recorrido recursivo con ntldd -----
# Se copian las que vienen de $PREFIX/bin; las de Windows se quedan fuera.
collect_dlls() {
    ntldd -R "$@" | tr -d '\r' | sed -n 's/^[[:space:]]*\([^[:space:]]*\) => \(.*\) (0x[0-9a-fA-F]*)$/\2/p' |
        while IFS= read -r win; do
            cygpath -u "$win"
        done | sort -u
}
prefix_bin="${PREFIX,,}/bin/"
mapfile -t dlls < <(collect_dlls "$OUT/$BIN.exe" "${loaders[@]}")
for dll in "${dlls[@]}"; do
    lower="${dll,,}"
    if [ "${lower#"$prefix_bin"}" != "$lower" ]; then
        cp "$dll" "$OUT/"
    fi
done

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

# ----- Comprobación: ninguna DLL sin resolver con el PATH limpio -----
# Solo la carpeta del paquete y Windows: cualquier DLL que se resuelva en
# otro sitio (MSYS2, Git, etc.) o que no se encuentre es un error.
check_bundle() {
    local report bad=0 sysroot out_unix
    sysroot="$(cygpath -u "${SYSTEMROOT:-C:\\Windows}")"
    out_unix="$(cygpath -u "$OUT")"
    report="$(cd "$OUT" && PATH="$sysroot/System32:$sysroot" "$PREFIX/bin/ntldd.exe" -R "$BIN.exe" "$PIXBUF_REL"/loaders/*.dll | tr -d '\r')"
    while IFS= read -r line; do
        name="$(sed -n 's/^[[:space:]]*\([^[:space:]]*\) => .*/\1/p' <<<"$line")"
        [ -n "$name" ] || continue
        case "${name,,}" in api-ms-* | ext-ms-*) continue ;; esac
        if [[ "$line" == *"=> not found"* ]]; then
            echo "FALTA: $name" >&2
            bad=1
            continue
        fi
        path="$(sed -n 's/^.* => \(.*\) (0x[0-9a-fA-F]*)$/\1/p' <<<"$line")"
        path="$(cygpath -u "$path")"
        case "${path,,}" in
            "${out_unix,,}"/* | "${sysroot,,}"/*) ;;
            *)
                echo "FUERA DEL PAQUETE: $name => $path" >&2
                bad=1
                ;;
        esac
    done <<<"$report"
    return "$bad"
}
if ! check_bundle; then
    echo "El paquete no es autosuficiente." >&2
    exit 1
fi
echo "Dependencias resueltas: $(find "$OUT" -maxdepth 1 -name '*.dll' | wc -l) DLL en el paquete."

# ----- Zip -----
(cd "$DIST" && zip -q -r -9 "$(basename "$ZIP")" "$NAME")
echo "Paquete: $ZIP ($(du -h "$ZIP" | cut -f1))"
