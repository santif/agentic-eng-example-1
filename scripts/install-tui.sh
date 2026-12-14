#!/usr/bin/env sh
# Cross-platform POSIX installer for `the-shop` (TUI + CLI --json).
# Supports GitHub Releases download with SHA-256 verification OR `--from-source` local build.
# Usage:
#   curl -fsSL https://github.com/<owner>/<repo>/releases/latest/download/the-shop-installer.sh | sh
#   ./scripts/install-tui.sh --from-source [--prefix ~/.local]
#   ./scripts/install-tui.sh --uninstall [--prefix ~/.local]
set -eu

REPO="${THE_SHOP_REPO:-santif/agentic-eng-example-1}"
PREFIX="${THE_SHOP_PREFIX:-$HOME/.local}"
VERSION="${THE_SHOP_VERSION:-latest}"
FROM_SOURCE=0
UNINSTALL=0

while [ $# -gt 0 ]; do
  case "$1" in
    --from-source) FROM_SOURCE=1 ;;
    --uninstall) UNINSTALL=1 ;;
    --prefix) PREFIX="$2"; shift ;;
    --version) VERSION="$2"; shift ;;
    --repo) REPO="$2"; shift ;;
    -h|--help)
      echo "Usage: $0 [--from-source] [--uninstall] [--prefix DIR] [--version TAG] [--repo OWNER/REPO]"
      exit 0
      ;;
    *) echo "Unknown option: $1" >&2; exit 2 ;;
  esac
  shift
done

BIN_DIR="${PREFIX}/bin"
BIN_PATH="${BIN_DIR}/the-shop"

if [ "$UNINSTALL" -eq 1 ]; then
  if [ -f "$BIN_PATH" ]; then
    rm -f "$BIN_PATH"
    echo "Removed ${BIN_PATH}"
  else
    echo "Not installed at ${BIN_PATH}"
  fi
  exit 0
fi

mkdir -p "$BIN_DIR"

if [ "$FROM_SOURCE" -eq 1 ]; then
  SCRIPT_DIR="$(CDPATH= cd -- "$(dirname -- "$0")" && pwd)"
  REPO_ROOT="$(CDPATH= cd -- "${SCRIPT_DIR}/.." && pwd)"
  echo "==> Building the-shop (--release) from ${REPO_ROOT}/tui"
  cargo build --manifest-path "${REPO_ROOT}/tui/Cargo.toml" --release --locked --bin the-shop
  cp "${REPO_ROOT}/tui/target/release/the-shop" "$BIN_PATH"
  chmod +x "$BIN_PATH"
  echo "[OK] Installed ${BIN_PATH}"
  exit 0
fi

OS="$(uname -s)"
ARCH="$(uname -m)"
case "$OS/$ARCH" in
  Linux/x86_64)   TARGET="x86_64-unknown-linux-gnu" ;;
  Linux/aarch64|Linux/arm64) TARGET="aarch64-unknown-linux-gnu" ;;
  Darwin/x86_64)  TARGET="x86_64-apple-darwin" ;;
  Darwin/arm64)   TARGET="aarch64-apple-darwin" ;;
  *) echo "Unsupported platform: ${OS}/${ARCH}" >&2; exit 1 ;;
esac

if [ "$VERSION" = "latest" ]; then
  TAG="$(curl -fsSL "https://api.github.com/repos/${REPO}/releases/latest" | sed -n 's/.*"tag_name"[[:space:]]*:[[:space:]]*"\([^"]*\)".*/\1/p' | head -n 1)"
  if [ -z "$TAG" ]; then
    echo "Could not resolve latest release tag for ${REPO}." >&2
    exit 1
  fi
else
  TAG="$VERSION"
fi

ARCHIVE="the-shop-${TAG}-${TARGET}.tar.xz"
BASE_URL="https://github.com/${REPO}/releases/download/${TAG}"
TMP_DIR="$(mktemp -d)"
trap 'rm -rf "$TMP_DIR"' EXIT

echo "==> Downloading ${ARCHIVE}"
curl -fsSL "${BASE_URL}/${ARCHIVE}" -o "${TMP_DIR}/${ARCHIVE}"
curl -fsSL "${BASE_URL}/${ARCHIVE}.sha256" -o "${TMP_DIR}/${ARCHIVE}.sha256"

echo "==> Verifying SHA-256 checksum"
if command -v sha256sum >/dev/null 2>&1; then
  (cd "$TMP_DIR" && sha256sum -c "${ARCHIVE}.sha256")
elif command -v shasum >/dev/null 2>&1; then
  (cd "$TMP_DIR" && shasum -a 256 -c "${ARCHIVE}.sha256")
else
  echo "Missing sha256sum or shasum for integrity verification." >&2
  exit 1
fi

tar -xJf "${TMP_DIR}/${ARCHIVE}" -C "$TMP_DIR"
cp "${TMP_DIR}/the-shop-${TAG}-${TARGET}/the-shop" "$BIN_PATH"
chmod +x "$BIN_PATH"

echo "[OK] Installed ${BIN_PATH}"
case ":$PATH:" in
  *":${BIN_DIR}:"*) ;;
  *) echo "Add ${BIN_DIR} to your PATH: export PATH=\"${BIN_DIR}:\$PATH\"" ;;
esac
