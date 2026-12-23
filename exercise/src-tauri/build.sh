#!/usr/bin/env bash
# From a checkout to the desktop app (#719), in the order README.md lists. It
# first looks for each tool that the build needs, and stops with a sentence for
# each one that is missing. It installs none of them. Run it from anywhere.
set -euo pipefail
here="$(cd "$(dirname "$0")" && pwd)"
cd "$here/../.."
export COREPACK_ENABLE_DOWNLOAD_PROMPT=0
# What is built is looked for in the checkout.
unset CARGO_TARGET_DIR

# rustup's Rust before any other: Homebrew's ignores rust-toolchain.toml.
rustup="${CARGO_HOME:-$HOME/.cargo}/bin"
if [ -x "$rustup/cargo" ]; then export PATH="$rustup:$PATH"; fi

# The versions, each from the file that pins it.
rust="$(sed -n 's/^channel = "\(.*\)"$/\1/p' rust-toolchain.toml)"
bindgen="$(sed -n 's/^wasm-bindgen = { version = "=\([0-9.]*\)".*/\1/p' diet/wasm/Cargo.toml)"
node="$(sed -n 's/^ *"node": ">=\([0-9]*\)\..*/\1/p' exercise/package.json)"
pnpm="$(sed -n 's/^ *"packageManager": "\(.*\)",$/\1/p' exercise/package.json)"
tauri="$(sed -n 's/.*cargo install tauri-cli --version \([0-9.]*\) --locked.*/\1/p' exercise/src-tauri/README.md | head -n 1)"

missing=0
lacks() {
  echo "build.sh: $*" >&2
  missing=1
}

if [ "$(uname)" = Darwin ] && ! xcode-select -p >/dev/null 2>&1; then
  lacks "Apple's command line tools are missing. Run: xcode-select --install"
fi
if ! command -v cargo >/dev/null; then
  lacks "Rust is missing. Install rustup from https://rustup.rs, and open a new terminal."
elif has="$(cargo --version | cut -d' ' -f2)" && [ "$has" != "$rust" ]; then
  lacks "This build needs Rust $rust, and $(command -v cargo) is Rust $has. Homebrew's Rust ignores the version that this repository pins. Install rustup from https://rustup.rs."
elif ! rustup target list --installed | grep -qx wasm32-unknown-unknown; then
  lacks "Rust's wasm target is missing. Run, in this checkout: rustup target add wasm32-unknown-unknown"
fi
if [ "$(wasm-bindgen --version 2>/dev/null)" != "wasm-bindgen $bindgen" ]; then
  lacks "wasm-bindgen $bindgen is missing. Run: cargo install wasm-bindgen-cli --version $bindgen --locked"
fi
if [ "$(cargo tauri --version 2>/dev/null)" != "tauri-cli $tauri" ]; then
  lacks "The Tauri command line $tauri is missing. Run: cargo install tauri-cli --version $tauri --locked"
fi
if ! command -v npx >/dev/null || [ "$(node -p 'process.versions.node.split(".")[0]')" -lt "$node" ]; then
  lacks "Node $node or newer is missing. Install it from https://nodejs.org."
fi
if [ "$missing" = 1 ]; then exit 1; fi

step() {
  echo "build.sh: $1"
  shift
  "$@"
}
step "installing the page's packages" npx --yes "$pnpm" --dir exercise install --frozen-lockfile
step "building the shell gate that the page reads commands with" npx --yes "$pnpm" --dir exercise gate
step "building the page" npx --yes "$pnpm" --dir exercise build:drive
step "building diet-drive, which runs the sessions" exercise/src-tauri/sidecar.sh
cd "$here"
step "building the app" cargo tauri build --bundles app
app="$here/target/release/bundle/macos/exercise.app"
echo "build.sh: the app is $app"
echo "build.sh: start it with: open \"$app\""
