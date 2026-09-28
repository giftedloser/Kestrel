#!/bin/bash
# One-step Crosswind player setup on a Raspberry Pi 5 (64-bit Raspberry Pi OS with desktop).
# Run as the desktop user, not with sudo. It asks for your password when it needs it.
#   ./setup-pi.sh                                   then press O on the screen to connect it to the hub
#   ./setup-pi.sh https://hub:8443 PLAYER_TOKEN [ca.pem]
set -euo pipefail
args=("${@:1:2}")
[ -z "${3:-}" ] || args+=("$(readlink -f "$3")")
cd "$(dirname "$(readlink -f "$0")")"
chmod +x player-app/build-pi.sh player/install-player.sh
./player-app/build-pi.sh
sudo ./player/install-player.sh "${args[@]}"
