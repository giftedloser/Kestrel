# Crosswind 1.0.1

Crosswind runs menu and info screens. The full walkthrough is in **Crosswind User Guide.pdf**, and **Quick setup** has a one-page card for each kind of setup: the hub, Windows, Raspberry Pi, Fire TV and Android TV, and smart TVs with no box. This file is the short version.

- **Windows** holds two installers.
  - **Crosswind Admin** is the app you manage everything from. The hub is built into it.
  - **Crosswind Player** runs on Windows screens.
- **Android** holds `Crosswind Player.apk` for Fire TV, Android TV, and Android boxes.
- **Raspberry Pi** holds the kit for Pi screens. Run `./setup-pi.sh` on the Pi.

## Quick start

1. On an always-on Windows PC or server, install Crosswind Admin and choose **Set up this PC as the hub**. Save the hub address and player token it shows you.
2. Manage from Crosswind Admin on any PC, or from any browser at `http://<hub>:8443/admin/`.
3. Set up screens:
   - **Player box** (Windows, Pi, Fire TV, or Android TV): install the player, press **O** or the remote's **Menu** button, open **Hub**, and enter the hub address and player token.
   - **Any smart TV**: add the screen in the admin app, choose **Get web player link**, and open that link in the TV's browser.
4. Add content under **Library**, then push it to screens under **Screens**.

Screens download everything they show and keep playing through network or hub outages. Back up the hub's data folder and you've backed up the whole system.

## Linux hub (optional)

Most setups run the hub on Windows. To run it on a Linux server instead, build Crosswind Admin there from the source (see the repository README), copy `crosswind-admin` to `/opt/crosswind/`, and put the settings below in `/etc/crosswind/hub.env` (chmod 600).
```text
CROSSWIND_PASSWORD=choose-an-admin-password
CROSSWIND_TOKEN=choose-a-long-player-token
CROSSWIND_PORT=8443
```

Save this as `/etc/systemd/system/crosswind-hub.service`, then run `sudo systemctl enable --now crosswind-hub`.
```ini
[Unit]
Description=Crosswind hub
After=network-online.target

[Service]
EnvironmentFile=/etc/crosswind/hub.env
ExecStart=/opt/crosswind/crosswind-admin --hub /opt/crosswind/data
Restart=always

[Install]
WantedBy=multi-user.target
```
