#!/bin/bash
# Builds the Crosswind player app on a Raspberry Pi (64-bit Raspberry Pi OS). Run as the desktop user, not root.
# Takes about 20 minutes on a Pi 5 the first time. Build once, then copy target/release/crosswind-player to the other Pis.
set -euo pipefail
cd "$(dirname "$(readlink -f "$0")")"
sudo apt-get update
sudo apt-get install -y build-essential curl pkg-config libwebkit2gtk-4.1-dev libgtk-3-dev librsvg2-dev
command -v cargo >/dev/null || curl --proto '=https' --tlsv1.2 -sSf https://sh.rustup.rs | sh -s -- -y
. "$HOME/.cargo/env"
cargo build --release
echo "Built $(pwd)/target/release/crosswind-player"
