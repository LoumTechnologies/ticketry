#!/usr/bin/env bash
# Install the Dolphin KFileMetaData ticketry extractor for the current user.
set -euo pipefail

SCRIPT_DIR="$(cd "$(dirname "${BASH_SOURCE[0]}")" && pwd)"
BUILD_DIR="${SCRIPT_DIR}/build"
PLUGIN_NAME="libkfilemetadata_ticketryextractor.so"
PLUGIN_SRC="${BUILD_DIR}/kf6/kfilemetadata/${PLUGIN_NAME}"

if [[ ! -f "${PLUGIN_SRC}" ]]; then
    echo "Plugin not built. Build it first:" >&2
    echo "  cd integrations/dolphin && cmake -B build -DCMAKE_INSTALL_PREFIX=\$HOME/.local && cmake --build build" >&2
    exit 1
fi

# KF6 user plugin path (matches KDE_INSTALL_PLUGINDIR with CMAKE_INSTALL_PREFIX=~/.local).
PLUGIN_DIR="${XDG_DATA_HOME:-$HOME/.local/share}/../lib/qt6/plugins/kf6/kfilemetadata"
PLUGIN_DIR="$(cd "$(dirname "${PLUGIN_DIR}")" && pwd)/$(basename "${PLUGIN_DIR}")"

mkdir -p "${PLUGIN_DIR}"
install -m 0644 "${PLUGIN_SRC}" "${PLUGIN_DIR}/${PLUGIN_NAME}"

echo "Installed KFileMetaData plugin to ${PLUGIN_DIR}"
echo "Ensure ticketry-meta-cli is on PATH (or set TICKETRY_META_CLI):"
echo "  cargo install --path crates/ticketry-meta-cli"
echo "Restart Dolphin (or log out/in) so Baloo/Dolphin reload extractors."