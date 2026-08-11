#!/usr/bin/env bash
# Install ticketry (CLI) and ticketry-mcp (MCP server) on macOS and Linux.
#
# Usage:
#   curl -fsSL https://raw.githubusercontent.com/LoumTechnologies/ticketry/master/install.sh | bash
#
# Override install directory:
#   curl -fsSL https://raw.githubusercontent.com/LoumTechnologies/ticketry/master/install.sh | INSTALL_DIR=/usr/local/bin bash
#
# Install a specific version:
#   curl -fsSL https://raw.githubusercontent.com/LoumTechnologies/ticketry/master/install.sh | VERSION=v0.1.0 bash
#
# Skip checksum verification (not recommended):
#   ... | SKIP_VERIFY=1 bash
set -euo pipefail

REPO="LoumTechnologies/ticketry"
INSTALL_DIR="${INSTALL_DIR:-$HOME/.local/bin}"
SKIP_VERIFY="${SKIP_VERIFY:-}"

die() { echo "error: $*" >&2; exit 1; }

command -v curl >/dev/null 2>&1 || die "curl is required but not installed."
command -v tar  >/dev/null 2>&1 || die "tar is required but not installed."

# ── Detect platform ──────────────────────────────────────────────────────────
OS="$(uname -s)"
ARCH="$(uname -m)"

case "$OS" in
  Linux)
    case "$ARCH" in
      x86_64|amd64)   TARGET="x86_64-unknown-linux-gnu" ;;
      aarch64|arm64)  TARGET="aarch64-unknown-linux-gnu" ;;
      *)              die "unsupported architecture: $ARCH" ;;
    esac
    ;;
  Darwin)
    case "$ARCH" in
      x86_64)         TARGET="x86_64-apple-darwin" ;;
      arm64|aarch64)  TARGET="aarch64-apple-darwin" ;;
      *)              die "unsupported architecture: $ARCH" ;;
    esac
    ;;
  *)
    die "unsupported OS: $OS — use install.ps1 on Windows"
    ;;
esac

# ── Resolve version ──────────────────────────────────────────────────────────
# Prefer the releases/latest redirect: unlike api.github.com it is not subject
# to the 60-requests-per-hour unauthenticated rate limit.
TAG="${VERSION:-}"
if [ -z "$TAG" ]; then
  RESOLVED="$(curl -fsSLI -o /dev/null -w '%{url_effective}' \
    "https://github.com/$REPO/releases/latest" 2>/dev/null || true)"
  case "$RESOLVED" in
    */releases/tag/*) TAG="${RESOLVED##*/tag/}" ;;
  esac
fi
if [ -z "$TAG" ]; then
  # Fall back to the API in case the redirect shape ever changes.
  TAG="$(curl -fsSL "https://api.github.com/repos/$REPO/releases/latest" 2>/dev/null \
    | sed -n 's/.*"tag_name": *"\([^"]*\)".*/\1/p' | head -1 || true)"
fi
if [ -z "$TAG" ]; then
  die "could not determine the latest release of $REPO.
  The repository may have no published releases yet. Check
  https://github.com/$REPO/releases, or install from source with:
      cargo install --git https://github.com/$REPO ticketry-cli ticketry-mcp"
fi

# ── Download and install ─────────────────────────────────────────────────────
TMP="$(mktemp -d)"
trap 'rm -rf "$TMP"' EXIT

BASE="https://github.com/$REPO/releases/download/$TAG"

# Checksums are published alongside the archives. Absent on very old releases,
# in which case we warn rather than fail.
SUMS=""
if [ -z "$SKIP_VERIFY" ]; then
  if curl -fsSL "$BASE/SHA256SUMS" -o "$TMP/SHA256SUMS" 2>/dev/null; then
    SUMS="$TMP/SHA256SUMS"
  else
    echo "warning: no SHA256SUMS published for $TAG — skipping checksum verification." >&2
  fi
fi

verify() {
  local file="$1" archive="$2" expected actual
  [ -n "$SUMS" ] || return 0

  expected="$(awk -v n="$archive" '$2 == n || $2 == "*" n { print $1; exit }' "$SUMS")"
  [ -n "$expected" ] || die "$archive is not listed in SHA256SUMS for $TAG."

  if command -v sha256sum >/dev/null 2>&1; then
    actual="$(sha256sum "$file" | cut -d' ' -f1)"
  elif command -v shasum >/dev/null 2>&1; then
    actual="$(shasum -a 256 "$file" | cut -d' ' -f1)"
  else
    echo "warning: no sha256sum or shasum available — skipping verification." >&2
    return 0
  fi

  [ "$actual" = "$expected" ] || die "checksum mismatch for $archive
  expected: $expected
  actual:   $actual"
}

install_bin() {
  local name="$1"
  local archive="${name}-${TAG}-${TARGET}.tar.gz"

  echo "Downloading $name $TAG for $TARGET..."
  curl -fsSL "$BASE/$archive" -o "$TMP/$archive" \
    || die "no prebuilt binary for $TARGET in release $TAG.
  See https://github.com/$REPO/releases/$TAG for available assets, or build
  from source with:
      cargo install --git https://github.com/$REPO ticketry-cli ticketry-mcp"

  verify "$TMP/$archive" "$archive"
  tar -xzf "$TMP/$archive" -C "$TMP"

  mkdir -p "$INSTALL_DIR"
  install -m 755 "$TMP/$name" "$INSTALL_DIR/$name" 2>/dev/null \
    || { cp "$TMP/$name" "$INSTALL_DIR/$name" && chmod 755 "$INSTALL_DIR/$name"; }
  echo "  → $INSTALL_DIR/$name"
}

install_bin ticketry
install_bin ticketry-mcp

# ── Confirm the binary actually runs on this machine ─────────────────────────
if ! "$INSTALL_DIR/ticketry" --version >/dev/null 2>&1; then
  die "installed $INSTALL_DIR/ticketry but it failed to run.
  Your platform may not be compatible with the $TARGET build."
fi

echo ""
echo "$("$INSTALL_DIR/ticketry" --version) installed."

# ── PATH reminder ─────────────────────────────────────────────────────────────
if ! echo "$PATH" | tr ':' '\n' | grep -qx "$INSTALL_DIR"; then
  case "${SHELL##*/}" in
    zsh)  RC="$HOME/.zshrc" ;;
    bash) RC="$HOME/.bashrc" ;;
    *)    RC="your shell profile" ;;
  esac
  echo ""
  echo "warning: $INSTALL_DIR is not on your PATH."
  echo "Add this line to $RC, then restart your shell:"
  echo "  export PATH=\"$INSTALL_DIR:\$PATH\""
fi

# ── Next steps ───────────────────────────────────────────────────────────────
cat <<EOF

Next steps:
  cd your-project
  ticketry init          # set up ticketry in a git repository
  ticketry new "My first ticket"
  ticketry list

To wire the MCP server into an AI agent, run:
  ticketry mcp-setup

To upgrade later, run:
  ticketry update

Or add it manually to claude_desktop_config.json:
  "ticketry": { "command": "$INSTALL_DIR/ticketry-mcp" }
EOF
