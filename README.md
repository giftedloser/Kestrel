<p align="center"><img width="1536" height="1024" alt="image" src="https://github.com/user-attachments/assets/cfa5e5c7-49fe-4a89-9b42-8b2ed85ffd57" />


<h1 align="center">Crosswind</h1>

<p align="center">Digital signage for menu and info screens. One admin app, one always-on hub, and a small player on every TV.</p>

![The Crosswind admin app showing screens grouped by venue, with live screenshots](docs/images/screens.jpg)

## Download

Get the latest version from [Releases](../../releases/latest).

| File | What it's for |
| --- | --- |
| `Crosswind-Admin-<version>-x64-setup.exe` | The admin app for Windows. It also sets up the hub. |
| `Crosswind-Player-<version>-x64-setup.exe` | The player for Windows screens. |
| `Crosswind-Player-<version>.apk` | The player for Fire TV, Android TV, and Android boxes. |
| `Crosswind-Raspberry-Pi-<version>.zip` | The Raspberry Pi 5 setup kit. |
| `Crosswind-User-Guide-<version>.pdf` | The full user guide. |
| `Crosswind-Quick-Setup-<version>.zip` | One-page setup cards: the hub, Windows, Raspberry Pi, Fire TV and Android TV, and smart TVs. |

## What it does

- **Content library.** Playlists mix images, videos, PDF pages, built-in message slides, and live web links, each with its own order and timing. You can also upload a web page as a folder with an `index.html`.
- **Emergency messages.** One button puts a message over every screen, or one group's screens, until you clear it.
- **Screens and groups.** Screens register themselves the first time they connect. Name them, group them by venue, and push, refresh, or roll back one screen, a group, or all of them.
- **Schedules.** Time slots by day of week and time of day, like breakfast until 11 on weekdays. Schedules keep running when the network is down.
- **Display settings per screen.** Orientation, output resolution, fit, fill, or stretch, zoom for TVs that crop the edges, looping, and seconds per image.
- **Live screenshots.** Each screen sends one every 2 minutes, or right away when you ask.
- **Options on the screen.** Press <kbd>O</kbd>, or the remote's Menu button, for status, display overrides, wifi, and the hub connection.
- **Runs almost anywhere.** Windows PCs, Raspberry Pis, Android TV, Fire TV, and Android boxes run the player. Any smart TV's web browser can open a screen's web player link. Manage from the desktop app, or from any browser.
- **Built to keep playing.** Screens download content in full, check it, and switch only when it's complete. They play from local storage through network or hub outages.

| Schedules | Display settings | On the screen |
| --- | --- | --- |
| ![A screen's schedule](docs/images/detail-schedule.jpg) | ![Display settings](docs/images/detail-display.jpg) | ![The options panel](docs/images/panel-display.jpg) |

## How it works

```text
Crosswind Admin  ──manages──▶  Hub (always-on PC or server)  ◀──checks in every 30s──  Players
                               library, screens, settings,                            Windows, Pi, Fire TV,
                               snapshots, screenshots                                 Android TV, web browser
```

- **The hub** is built into the admin app. **Set up this PC as the hub** runs it in the background on an always-on Windows PC or server, and it serves the browser admin at `/admin/` and each screen's web player at `/p/<code>`. Everything lives in one data folder, so backing up that folder backs up the whole system.
- **Players** only ever connect out to the hub, so screens need no open ports. Each one keeps its current content plus the two versions before it.

## Get started

1. Install Crosswind Admin on an always-on Windows PC and choose **Set up this PC as the hub**.
2. Set up each screen with its quick setup card.
3. Add content under **Library**, then push it to screens under **Screens**.

The user guide covers everything else, from schedules to troubleshooting.

## Build from source

Requirements: Node 20+ and Rust stable, plus Python 3.10+ for the hub tests. Building the player on Linux also needs `libwebkit2gtk-4.1-dev`.

Run the admin UI against built-in demo data (sign in with the password `demo`):
```bash
cd admin && npm install && npm run dev
```

Run the desktop admin app:
```bash
cd admin && npx tauri dev
```

Test (build the admin app first with `cargo build` in `admin/src-tauri`, since both suites start its hub):
```bash
python test_crosswind.py
```
```bash
cd player-app && cargo test
```

Build the Windows installers:
```bash
cd admin && npx tauri build
```
```bash
cd player-app && npm install && npx tauri build
```

The installers land in each app's `target/release/bundle/nsis/`. The Android player builds in GitHub Actions (`.github/workflows/android.yml`), and the Raspberry Pi player builds on the Pi with `./setup-pi.sh`.

To run the hub on a Linux server, build the admin app there and run `crosswind-admin --hub <data folder>`, with `CROSSWIND_PASSWORD`, `CROSSWIND_TOKEN`, and optionally `CROSSWIND_PORT` set.

## Project layout

| Path | What it is |
| --- | --- |
| `admin/` | Crosswind Admin. The React UI is in `src/`, and the desktop app and hub are in `src-tauri/src/`. |
| `player-app/` | Crosswind Player. `src/lib.rs` handles check-ins, content, schedules, and screenshots. `src/stage.html` handles layout and the options panel, and the hub also serves it as the web player. `android/` holds the Android TV pieces. |
| `player/` | The Raspberry Pi installer. |
| `setup-pi.sh` | Builds and installs the player on a Raspberry Pi in one step. |
| `docs/` | The user guide, the quick setup cards, the release README, and images. |
| `test_crosswind.py` | The hub test suite. |

See [CHANGELOG.md](CHANGELOG.md) for what's in each release.
