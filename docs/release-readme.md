# Kestrel 1.3.1

Kestrel puts pictures, video, slides and web pages on any number of screens. The full walkthrough is in **Kestrel User Guide.pdf**, and **Quick setup** has a one-page card for each kind of setup: the hub, Windows, Raspberry Pi, Fire TV and Android TV, and smart TVs with no box. This file is the short version.

- **Windows** holds two installers.
  - **Kestrel Admin** is the app you manage everything from. The hub is built into it.
  - **Kestrel Player** runs on Windows screens.
- **Android** holds `Kestrel Player.apk` for Fire TV, Android TV, and Android boxes.
- **Raspberry Pi** holds the kit for Pi screens. Run `./setup-pi.sh` on the Pi.

## Quick start

1. On an always-on Windows PC or server, install Kestrel Admin and choose **Set up this PC as the hub**. Save the hub address, player token, and certificate fingerprint it shows you.
2. Manage from Kestrel Admin on any PC, or from any browser at `https://<hub>:8443/admin/`.
3. Set up screens:
   - **Player box** (Windows, Pi, Fire TV, or Android TV): install the player, press **O** or the remote's **Menu** button, open **Hub**, and enter the hub address, player token, and certificate fingerprint.
   - **Any smart TV**: add the screen in the admin app, choose **Get web player link**, and open that link in the TV's browser.
4. Add something in **Library**, then show it from **Day**.

Screens download everything they show and keep playing through network or hub outages. Back up the hub's data folder and you've backed up the whole system.

## Linux hub (optional)

Most setups run the hub on Windows. To run it on a Linux server instead, build Kestrel Admin there from the source (see the repository README), copy `kestrel-admin` to `/opt/kestrel/`, and put the settings below in `/etc/kestrel/hub.env` (chmod 600).
```text
KESTREL_PASSWORD=choose-an-admin-password
KESTREL_TOKEN=choose-a-long-player-token
KESTREL_PORT=8443
```

Save this as `/etc/systemd/system/kestrel-hub.service`, then run `sudo systemctl enable --now kestrel-hub`.
```ini
[Unit]
Description=Kestrel hub
After=network-online.target

[Service]
EnvironmentFile=/etc/kestrel/hub.env
ExecStart=/opt/kestrel/kestrel-admin --hub /opt/kestrel/data
Restart=always

[Install]
WantedBy=multi-user.target
```
