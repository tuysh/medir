#!/usr/bin/env bash
# Ejecuta las pruebas de interfaz (`gui_tests`, marcadas `#[ignore]`) cada
# una en su propio proceso: GTK solo admite un hilo por proceso.
#
# Uso, desde la raíz del repositorio:
#   distrobox enter rust -- bash -l scripts/gui-tests.sh
#
# Sale con código distinto de 0 si alguna prueba falla o si en la salida
# aparece algún aviso crítico de GTK/GLib.
set -u

cd "$(dirname "$0")/.." || exit 2
CARGO="${CARGO:-$HOME/.cargo/bin/cargo}"
LOG="$(mktemp)"
trap 'rm -f "$LOG"' EXIT

"$CARGO" test -p medidas-gtk --no-run || exit 2

mapfile -t TESTS < <("$CARGO" test -q -p medidas-gtk -- --ignored --list 2>/dev/null \
    | sed -n 's/^\(gui_tests::[A-Za-z0-9_]*\): test$/\1/p')
if [ "${#TESTS[@]}" -eq 0 ]; then
    echo "No se encontraron pruebas gui_tests" >&2
    exit 2
fi

failed=()
critical=()
for t in "${TESTS[@]}"; do
    echo "=== $t"
    "$CARGO" test -q -p medidas-gtk -- --ignored --exact "$t" --nocapture >"$LOG" 2>&1
    status=$?
    grep -E 'RSS|panicked|CRITICAL|test result' "$LOG"
    if [ "$status" -ne 0 ]; then
        failed+=("$t")
        cat "$LOG"
    fi
    if grep -qE 'Gtk-CRITICAL|GLib-GObject-CRITICAL' "$LOG"; then
        critical+=("$t")
    fi
done

echo
echo "Pruebas: ${#TESTS[@]}; fallidas: ${#failed[@]}; con CRITICAL: ${#critical[@]}"
for t in "${failed[@]}"; do echo "  FALLA     $t"; done
for t in "${critical[@]}"; do echo "  CRITICAL  $t"; done
[ "${#failed[@]}" -eq 0 ] && [ "${#critical[@]}" -eq 0 ]
