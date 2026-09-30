# Changelog

## Unreleased

- Keep alerts, settings, refreshes and local schedules responsive during release transfers; retain last-good playback and clean failed downloads.
- Protect scheduled content, reject empty releases and duplicate creation, serialize snapshots with edits, and persist intentional state changes atomically before updating caches.
- Preserve editor drafts on errors, give slide assets distinct ownership, keep HTML folder paths and PDFs, and refresh previews after edits or invalid keys.
- Stream hub and Windows player media with byte ranges, preserve older deflated releases, allow HTML controls, and retain fetch cancellation.
- Correct Windows setup argument quoting and reject drive-root destinations. Release metadata remains at 1.1.1.
- **Android, Fire TV, and Android TV:** the player opens when the device starts, shows in the TV launcher with its banner, and reaches a plain-http hub. Screens send screenshots (Android 8 or newer). The APK is now a signed release build, so later versions install over it. Screens running an earlier APK need it uninstalled once, then the hub address and token entered again.
- **Raspberry Pi:** running the installer again without a hub address and token keeps the saved ones, and the setup scripts run straight from a fresh checkout.
- **HTTPS hubs:** the HTTPS support comes from a library with a known hang bug (RUSTSEC-2024-0336) that a device on the same network could trigger. Use HTTPS only on a network you trust. Hubs on plain http aren't affected.


## 1.1.1

- **Library previews.** Web page cards show the page itself, scaled down. **Preview** in the details panel or the right-click menu opens any item full size: web pages run, and playlists step through their files.
- **Right-click menus** on screen and library cards for the common actions: push, refresh, screenshot, roll back, preview, remove, and delete.
- **Show the player token again** from Settings, and make a new one if it's lost. Hubs set up with 1.1.0 or earlier didn't keep the token, so make a new one there and enter it on each screen.

## 1.1.0

A new name, **Kestrel**, and a new look.

- The apps, installers, screens, guide, and setup cards all carry the new name and brand.
- A flat, compact design across the admin app and the screens, in light and dark.

## 1.0.1

Built for bigger installs. In a test with 50 screens each downloading 150 MB at once, the hub peaked at 22 MB of memory (7.5 GB in 1.0.0) with no failed downloads.

- The hub streams downloads from disk and serves up to 256 requests at once.
- The hub writes check-ins to disk at most every 30 seconds, keeps its log to about 20 MB, and deletes snapshots nothing uses after a day.
- Players download to disk and allow up to 30 minutes, so big playlists arrive over busy Wi-Fi and fit on small devices.
- The player's API relay only reaches public internet addresses.
- Hub setup works with data folder names that contain an apostrophe.
- **Update hub:** running hub setup on a folder that already has a hub updates it in place and keeps its password, player token, screens, and content.

## 1.0.0

The first release.

- **Admin app** for Windows, and the same interface in any browser at the hub's `/admin/` address.
- **Built-in hub.** One click sets up an always-on Windows PC as the hub. Everything lives in one data folder.
- **Players** for Windows, Raspberry Pi 5, Fire TV, Android TV, and Android boxes, plus a web player for any smart TV's browser.
- **Content library** with images, videos, PDF menus, message slides, web links, and web pages, arranged as playlists with per-item timing. Drag files straight in.
- **Screens and groups** with filters, search, live screenshots, push, refresh, and rollback.
- **Schedules** by day of week and time of day, which keep running offline.
- **Display settings** per screen: orientation, resolution, fit, fill, or stretch, zoom, looping, and seconds per image.
- **Emergency messages** over every screen or one group.
- **Web pages and links that just work.** Pages get their own storage, API access, and keyboard, and APIs without CORS headers are fetched by the player. Web links open full screen even for sites that refuse to be framed.
- **Device type** on every screen: Windows, Raspberry Pi, Android, or Web browser.
- **Settings** with a light, dark, or match-Windows theme.
- **On the screen:** O, the remote's Menu button, F1, or right-click opens the options, and Q quits.
- **Security.** The admin password and player token are stored hashed. Repeated wrong passwords lock that address out for 5 minutes. Browser sign-ins use secure session cookies, and web page content on screens runs sandboxed.
