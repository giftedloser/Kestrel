<a href="https://loserlabs.dev/kestrel"><picture>
  <source media="(prefers-color-scheme: dark)" srcset=".github/header-dark.png">
  <img src=".github/header.png" width="100%" alt="Kestrel: signage on your own hardware. Rust, TypeScript, Tauri." />
</picture></a>

<p align="center">
  <img alt="Status: stable" src="https://img.shields.io/badge/status-stable-2A2CF0?style=flat-square&labelColor=14161A">
  <a href="https://github.com/giftedloser/Kestrel/releases/latest"><img alt="Latest release" src="https://img.shields.io/github/v/release/giftedloser/Kestrel?style=flat-square&label=release&color=2A2CF0&labelColor=14161A"></a>
  <img alt="Platform: Windows | Android | Pi" src="https://img.shields.io/badge/platform-Windows%20%7C%20Android%20%7C%20Pi-2A2CF0?style=flat-square&labelColor=14161A">
  <a href="LICENSE"><img alt="License: Apache 2.0" src="https://img.shields.io/badge/license-Apache%202.0-2A2CF0?style=flat-square&labelColor=14161A"></a>
  <a href="https://loserlabs.dev/kestrel"><img alt="loserlabs.dev/kestrel" src="https://img.shields.io/badge/site-loserlabs.dev%2Fkestrel-2A2CF0?style=flat-square&labelColor=14161A"></a>
</p>

<picture>
  <source media="(prefers-color-scheme: dark)" srcset="docs/images/screens-dark.jpg">
  <img alt="Kestrel Admin. Every screen's name fills the window, with what it's showing inside the letters. Lift 2 is offline, so its name is only lines." src="docs/images/screens-light.jpg">
</picture>

## Why Kestrel

Every signage tool I tried felt dated and locked down. I wanted one that was modern, easy to run, open to modding, and mine.

Kestrel runs any number of screens from one app. Add something to show, say where and when, and every screen picks it up within 30 seconds. It keeps playing even if the network goes out. There's no cloud account and no monthly fee: the hub lives on one of your own PCs, and every screen talks only to it.

## What it does

- **Put anything on a screen.** Images, videos, PDFs, message slides you build in the app, live web pages, or a whole HTML page you made yourself. Mix them into a playlist and set how long each one stays up.
- **See every screen at once.** Each name holds the picture that screen last sent. They send one every 2 minutes, or right away when you ask.
- **Say it in a sentence.** Show *this* on *that screen*, a group, or all of them, from now on or at set times.
- **Schedule the week.** Screens switch on their own clock, so schedules keep running when the network doesn't.
- **Break in with a message.** An emergency covers the whole screen. A notice or info message sits along one edge while everything keeps playing.
- **Fix a screen where it stands.** Press <kbd>O</kbd> or the remote's Menu button for its status, display settings, Wi-Fi, and hub connection.
- **Go back.** Every screen keeps the two versions before the current one, and going back is one click.

<picture>
  <source media="(prefers-color-scheme: dark)" srcset="docs/images/day-dark.jpg">
  <img alt="Day: what every screen plays from midnight to midnight, with a line at the time now" src="docs/images/day-light.jpg">
</picture>

| One screen | The library |
| --- | --- |
| <picture><source media="(prefers-color-scheme: dark)" srcset="docs/images/screen-dark.jpg"><img alt="One screen filling the window, with its day underneath" src="docs/images/screen-light.jpg"></picture> | <picture><source media="(prefers-color-scheme: dark)" srcset="docs/images/library-dark.jpg"><img alt="The library, laid edge to edge" src="docs/images/library-light.jpg"></picture> |
| **A screen waiting for something to show** | **The options panel on a screen** |
| <img alt="A new screen showing its own name in raised lines" src="docs/images/player.jpg"> | <img alt="The options panel open over what's playing" src="docs/images/panel-display.jpg"> |

## How it works

<picture>
  <source media="(prefers-color-scheme: dark)" srcset="docs/images/how-it-works-dark.png">
  <img alt="Kestrel Admin manages the hub. Players on every TV check in with the hub every 30 seconds." src="docs/images/how-it-works-light.png">
</picture>

The hub is built into Kestrel Admin, so there's nothing extra to install. Screens only ever connect out to the hub, which means no ports to open on them. The hub also serves a browser version of the admin at `/admin/` and a web player for smart TVs at `/p/<code>`.

## Install

Installers are on the [Releases page](https://github.com/giftedloser/kestrel/releases). The newest Windows installers are in the latest release. Android, Raspberry Pi, and the setup cards stay at their last release until they change:

| File | What it's for |
| --- | --- |
| `Kestrel-Admin-<version>-x64-setup.exe` | The admin app for Windows. It sets up the hub too. |
| `Kestrel-Player-<version>-x64-setup.exe` | The player for Windows PCs behind a TV. |
| `Kestrel-Player-<version>.apk` | The player for Fire TV, Android TV, and Android boxes. |
| `Kestrel-Raspberry-Pi-<version>.zip` | The Raspberry Pi 5 setup kit. |
| `Kestrel-Quick-Setup-<version>.zip` | One-page setup cards for the hub, Windows, Raspberry Pi, Fire TV and Android TV, and smart TVs. |
| `Kestrel-User-Guide-<version>.pdf` | The full user guide. |

Then:

1. Install Kestrel Admin on a PC that stays on, and choose **Set up this PC as the hub**.
2. Set up each TV with its one-page quick setup card.
3. Add something in **Library**, then show it from **Day**.

The [user guide](docs/Kestrel%20User%20Guide.pdf) covers the rest, from schedules to troubleshooting. [CHANGELOG.md](CHANGELOG.md) lists what's new in each release.

## Build from source

You need Node 20+ and Rust stable, plus Python 3.10+ for the hub tests. Building the player on Linux also needs `libwebkit2gtk-4.1-dev`.

Try the admin interface with built-in demo data (the password is `demo`):

```bash
cd admin && npm install && npm run dev
```

Run the desktop admin app:

```bash
cd admin && npx tauri dev
```

Run the tests. Build the admin app first with `cargo build` in `admin/src-tauri`, since both suites start its hub.

```bash
python test_kestrel.py
cd player-app && cargo test
```

Build the Windows installers:

```bash
cd admin && npx tauri build
cd player-app && npm install && npx tauri build
```

The installers land in each app's `target/release/bundle/nsis/`. The Android player builds in GitHub Actions (`.github/workflows/android.yml`), and the Raspberry Pi player builds on the Pi with `./setup-pi.sh`.

To run the hub on a Linux server, build the admin app there and run `kestrel-admin --hub <data folder>` with `KESTREL_PASSWORD`, `KESTREL_TOKEN`, and optionally `KESTREL_PORT` set.

## Under the hood

| Path | What's in it |
| --- | --- |
| `admin/` | Kestrel Admin. The React interface is in `src/`, and the desktop app and hub are in `src-tauri/src/`. |
| `player-app/` | Kestrel Player. `src/lib.rs` handles check-ins, downloads, schedules, and screenshots. `src/stage.html` draws the screen and the options panel, and the hub serves it as the web player too. `android/` holds the Android TV pieces. |
| `player/` | The Raspberry Pi installer. |
| `setup-pi.sh` | Builds and installs the player on a Raspberry Pi in one step. |
| `docs/` | The user guide, the quick setup cards, the release README, images, and the icons and key art in `brand/`. Their HTML sources are in `docs/guide`; `docs/guide/build.ps1` prints them to PDF. |
| `test_kestrel.py` | The hub test suite. |

## Security

Kestrel was audited and hardened in November 2026, and again in December:

1. The hub runs as a low-privilege service from Program Files, and its data folder is locked to Administrators and that service.
2. New hubs use HTTPS with their own certificate. Screens trust it by fingerprint. Plain HTTP is an explicit choice with a warning.
3. Each screen gets its own revocable token, and the admin password is stored with Argon2id.
4. The hub's firewall rule allows private network addresses only, so screens on other subnets and Wi-Fi can connect.
5. An optional PIN locks the options panel on each screen.
6. Uploaded web pages run in a sandbox, apart from the admin.

Dependencies are audited weekly. Report a vulnerability privately through **Security → Report a vulnerability**.

## License

Kestrel is licensed under the [Apache License 2.0](LICENSE). See [NOTICE](NOTICE) for the copyright notice. Third-party components keep their own licenses, listed in the notices that ship with each installer.
