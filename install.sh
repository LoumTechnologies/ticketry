#!/usr/bin/env bash
# Install ticketry (CLI) and ticketry-mcp (MCP server) on macOS and Linux.
#
# Usage:
#   curl -fsSL https://raw.githubusercontent.com/loumtech/ticketry/master/install.sh | bash
#
# Override install directory:
#   INSTALL_DIR=/usr/local/bin bash <(curl -fsSL ...)
#
# Install a specific version:
#   VERSION=v0.2.0 bash <(curl -fsSL ...)
set -euo pipefail

REPO="loumtech/ticketry"
INSTALL_DIR="${INSTALL_DIR:-$HOME/.local/bin}"

# ── Detect platform ──────────────────────────────────────────────────────────
OS="$(uname -s)"
ARCH="$(uname -m)"

case "$OS" in
  Linux)
    case "$ARCH" in
      x86_64)  TARGET="x86_64-unknown-linux-gnu" ;;
      aarch64) TARGET="aarch64-unknown-linux-gnu" ;;
      *)       echo "error: unsupported architecture: $ARCH" >&2; exit 1 ;;
    esac
    ;;
  Darwin)
    case "$ARCH" in
      x86_64) TARGET="x86_64-apple-darwin" ;;
      arm64)  TARGET="aarch64-apple-darwin" ;;
      *)      echo "error: unsupported architecture: $ARCH" >&2; exit 1 ;;
    esac
    ;;
  *)
    echo "error: unsupported OS: $OS — use install.ps1 on Windows" >&2
    exit 1
    ;;
esac

# ── Resolve version ──────────────────────────────────────────────────────────
TAG="${VERSION:-}"
if [ -z "$TAG" ]; then
  TAG="$(curl -fsSL "https://api.github.com/repos/$REPO/releases/latest" \
    | grep '"tag_name"' | sed 's/.*"tag_name": "\(.*\)".*/\1/')"
fi
if [ -z "$TAG" ]; then
  echo "error: could not determine latest release tag" >&2
  exit 1
fi

# ── Download and install ─────────────────────────────────────────────────────
TMP="$(mktemp -d)"
trap 'rm -rf "$TMP"' EXIT

install_bin() {
  local name="$1"
  local archive="${name}-${TAG}-${TARGET}.tar.gz"
  local url="https://github.com/$REPO/releases/download/$TAG/$archive"

  echo "Downloading $name $TAG for $TARGET..."
  curl -fsSL "$url" -o "$TMP/$archive"
  tar -xzf "$TMP/$archive" -C "$TMP"

  mkdir -p "$INSTALL_DIR"
  cp "$TMP/$name" "$INSTALL_DIR/$name"
  chmod +x "$INSTALL_DIR/$name"
  echo "  → $INSTALL_DIR/$name"
}

install_bin ticketry
install_bin ticketry-mcp

echo ""
echo "ticketry $TAG installed."

# ── PATH reminder ─────────────────────────────────────────────────────────────
if ! echo "$PATH" | tr ':' '\n' | grep -qx "$INSTALL_DIR"; then
  echo ""
  echo "warning: $INSTALL_DIR is not on your PATH."
  echo "Add this line to ~/.bashrc or ~/.zshrc:"
  echo "  export PATH=\"\$HOME/.local/bin:\$PATH\""
fi

# ── MCP setup hint ───────────────────────────────────────────────────────────
echo ""
echo "To use the MCP server with Claude Desktop, add to your claude_desktop_config.json:"
echo '  "ticketry": { "command": "'"$INSTALL_DIR/ticketry-mcp"'" }'
