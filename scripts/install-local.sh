#!/bin/sh
# Instala (o desinstala con --uninstall) Medidas Lun para el usuario actual.
# Ejecutar en el HOST. Requiere haber compilado antes:
#   ./cargo-box build --release -p medidas-gtk
set -eu

ID="net.medidas.Lun"
BIN_NAME="medidas-lun"
ROOT="$(cd "$(dirname "$0")/.." && pwd)"
DATA="${XDG_DATA_HOME:-$HOME/.local/share}"
APPS="$DATA/applications"
ICONS="$DATA/icons/hicolor/scalable/apps"
BIN_DIR="$HOME/.local/bin"

refresh() {
    command -v update-desktop-database >/dev/null 2>&1 && update-desktop-database "$APPS" || true
    command -v gtk-update-icon-cache >/dev/null 2>&1 && gtk-update-icon-cache -q -t "$DATA/icons/hicolor" || true
}

if [ "${1:-}" = "--uninstall" ]; then
    rm -f "$APPS/$ID.desktop" "$ICONS/$ID.svg" "$BIN_DIR/$BIN_NAME"
    refresh
    echo "Medidas Lun desinstalada."
    exit 0
fi

BIN="$ROOT/target/release/$BIN_NAME"
if [ ! -x "$BIN" ]; then
    echo "No existe $BIN. Compila primero: ./cargo-box build --release -p medidas-gtk" >&2
    exit 1
fi

mkdir -p "$APPS" "$ICONS" "$BIN_DIR"
install -m 755 "$BIN" "$BIN_DIR/$BIN_NAME"
install -m 644 "$ROOT/assets/icons/$ID.svg" "$ICONS/$ID.svg"
install -m 644 "$ROOT/assets/$ID.desktop" "$APPS/$ID.desktop"
refresh
echo "Instalada. Asegúrate de que $BIN_DIR está en tu PATH."
