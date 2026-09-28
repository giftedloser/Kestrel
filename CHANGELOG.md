# Changelog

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
