#!/bin/bash
# Kestrel player setup for Raspberry Pi OS (desktop, labwc). Build the player first with
# ../player-app/build-pi.sh, then run from the desktop user:
#   sudo ./install-player.sh [https://kestrel.example.local:8443 PLAYER_TOKEN [ca.pem or certificate fingerprint]]
# The hub address and token are optional: press O on the screen to connect it.
set -euo pipefail
[ "$(id -u)" = 0 ] || { echo "Run with sudo."; exit 1; }
server=${1:-}
token=${2:-}
ca=${3:-}
user=${SUDO_USER:?run with sudo from the desktop user, not as root}
uhome=$(getent passwd "$user" | cut -d: -f6)
home=/opt/kestrel
here=$(dirname "$(readlink -f "$0")")
app_bin="$here/../player-app/target/release/kestrel-player"
[ -x "$app_bin" ] || { echo "Build the player first: ../player-app/build-pi.sh"; exit 1; }

# App files, owned by the desktop user so the player can write releases.
install -d -o "$user" -g "$user" "$home" "$home/releases"
install -m 755 -o "$user" -g "$user" "$app_bin" "$home/"
# License, copyright notice and third-party notices.
install -d -m 755 "$home/licenses"
install -m 644 "$here/../LICENSE" "$here/../NOTICE" "$here/../player-app/notices/THIRD-PARTY-NOTICES.txt" "$home/licenses/"
cat > "$home/kiosk.sh" <<EOF
#!/bin/bash
# Keeps the Kestrel player on screen; relaunches it if it ever exits.
while true; do $home/kestrel-player; sleep 2; done
EOF
chown "$user:$user" "$home/kiosk.sh"; chmod 755 "$home/kiosk.sh"

# Player config. Only the desktop user can read it. Running again without a hub address or token
# keeps the one already there; with them, the new file replaces the old one in a single step.
install -d -m 755 /etc/kestrel
if [ -n "$server$token$ca" ]; then
  env_tmp=$(mktemp /etc/kestrel/agent.env.XXXXXX)
  [ -z "$server" ] || echo "KESTREL_SERVER=$server" >> "$env_tmp"
  [ -z "$token" ] || echo "KESTREL_TOKEN=$token" >> "$env_tmp"
  if [ -f "$ca" ]; then
    install -m 644 "$ca" /etc/kestrel/ca.pem
    echo "KESTREL_CA=/etc/kestrel/ca.pem" >> "$env_tmp"
  elif [ -n "$ca" ]; then
    # A certificate fingerprint: the player fetches the hub's CA and keeps it only if it matches.
    echo "KESTREL_CA=$ca" >> "$env_tmp"
  fi
  mv -f "$env_tmp" /etc/kestrel/agent.env
elif [ ! -e /etc/kestrel/agent.env ]; then
  : > /etc/kestrel/agent.env
fi
chmod 600 /etc/kestrel/agent.env
chown "$user" /etc/kestrel/agent.env

# Kiosk starts with the desktop session.
auto="$uhome/.config/labwc/autostart"
install -d -o "$user" -g "$user" "$uhome/.config" "$uhome/.config/labwc"
grep -qs kiosk.sh "$auto" || echo "$home/kiosk.sh &" >> "$auto"
chown "$user:$user" "$auto"

# Desktop autologin on labwc, no screen blanking.
if command -v raspi-config >/dev/null; then
  raspi-config nonint do_wayland W3
  raspi-config nonint do_boot_behaviour B4
  raspi-config nonint do_blanking 1
fi

# Hardware watchdog reboots the Pi if the OS hangs. Nightly reboot at 4am clears anything slower.
install -d /etc/systemd/system.conf.d
printf '[Manager]\nRuntimeWatchdogSec=15\n' > /etc/systemd/system.conf.d/kestrel-watchdog.conf
cat > /etc/systemd/system/kestrel-reboot.service <<EOF
[Unit]
Description=Kestrel nightly reboot

[Service]
Type=oneshot
ExecStart=/bin/systemctl reboot
EOF
cat > /etc/systemd/system/kestrel-reboot.timer <<EOF
[Unit]
Description=Kestrel nightly reboot at 4am

[Timer]
OnCalendar=*-*-* 04:00:00

[Install]
WantedBy=timers.target
EOF

systemctl daemon-reload
systemctl enable --now kestrel-reboot.timer
# Pis set up with the old Python player: turn it off.
systemctl disable --now kestrel-agent.service 2>/dev/null || true
echo "Installed. Reboot now; the screen shows '$(hostname)' until you connect it and push content."
