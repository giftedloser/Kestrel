#!/bin/bash
# One-step Kestrel player setup on a Raspberry Pi 5 (64-bit Raspberry Pi OS with desktop).
# Run as the desktop user, not with sudo. It asks for your password when it needs it.
#   ./setup-pi.sh                                   then press O on the screen to connect it to the hub
#   ./setup-pi.sh https://hub:8443 PLAYER_TOKEN [ca.pem or certificate fingerprint]
set -euo pipefail
args=("${@:1:2}")
# A CA file is passed by its full path; a fingerprint from Kestrel Admin is passed as it is.
if [ -n "${3:-}" ]; then if [ -f "$3" ]; then args+=("$(readlink -f "$3")"); else args+=("$3"); fi; fi
cd "$(dirname "$(readlink -f "$0")")"
chmod +x player-app/build-pi.sh player/install-player.sh
./player-app/build-pi.sh
sudo ./player/install-player.sh "${args[@]}"
