#!/usr/bin/env bash
# Versión de la app: la única fuente es `[workspace.package] version` en el
# Cargo.toml raíz. Los scripts de empaquetado y los workflows la leen de aquí.
#
#   scripts/version.sh                 imprime la versión (p. ej. 0.1.0)
#   scripts/version.sh --check v0.1.0  falla si la etiqueta no es v<versión>
set -euo pipefail

cd "$(dirname "$0")/.."

version="$(awk '
    /^\[/ { in_section = ($0 == "[workspace.package]") ; next }
    in_section && $1 == "version" {
        sub(/^[^"]*"/, ""); sub(/".*$/, ""); print; exit
    }
' Cargo.toml)"

if [ -z "$version" ]; then
    echo "No se encontró [workspace.package] version en Cargo.toml" >&2
    exit 1
fi

if [ "${1:-}" = "--check" ]; then
    tag="${2:?Uso: $0 --check <etiqueta>}"
    if [ "$tag" != "v$version" ]; then
        echo "La etiqueta «$tag» no coincide con la versión de Cargo.toml (v$version)." >&2
        echo "Actualiza [workspace.package] version o usa la etiqueta v$version." >&2
        exit 1
    fi
fi

echo "$version"
