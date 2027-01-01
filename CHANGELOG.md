# Changelog

## 1.3.1 (2027-01-01)

- The hub's firewall rule allows every private network, not just the hub's own subnet. Since 1.2.0, screens and admins on another subnet or Wi-Fi couldn't reach the hub. Update the hub on its PC to apply it.
- A web page folder can be dragged onto the library, with everything inside it. Choosing only the HTML file of a page that needs more files now says which are missing, instead of uploading a page that shows white.

## 1.3.0 (2027-01-01)

Windows release. Kestrel has a new look, and the hub, Kestrel Admin and the Windows player were checked from end to end.

New design

- **Now** shows every screen's name as big as the window allows, with what it's showing inside the letters. A screen that's offline is only lines.
- **Day** shows what every screen plays through the day. Showing something now, or at set times, is one sentence you fill in.
- A screen, or a piece of content, opens across the whole window. The library is laid edge to edge.
- The player's setup, waiting and offline screens set the screen's name in raised lines you can read across a room.
- New icons, drawn separately for small sizes. Kestrel Admin is white on blue and Kestrel Player is blue on white.

Hub

- A malformed unlock request, a huge Content-Length or a listing of screen tokens no longer stops the hub.
- Permission is checked before a request's body is read, and one idle connection no longer holds up everyone else.
- Wrong passwords and PINs sent at the same time each count toward the lockout.
- Uploaded web pages are sandboxed, so they can't act as the person signed in to Kestrel Admin.
- The hub renews its certificate while it runs. Before, it only did so at a restart.
- An upload cut off by a restart is finished or undone at the next start.
- Pushing to every screen carries on past one that fails, and says which.
- Log lines have the date and leave out tokens. File names Windows can't store are refused with a reason.
- The shared player token can add at most 500 screens.

Kestrel Admin

- Enter works in the message and PIN forms, and right-click menus work from the keyboard.
- A library that doesn't load says so and can be tried again. Copy works on a hub without HTTPS.
- When the hub can't be reached, the message says what to check, and it shows on every page.

Windows player

- The PC and display stay awake while the player runs.
- Downloads are written to disk before they're used, so a power cut can't leave half a playlist. A full disk drops older copies, then says so on the screen.
- A file that won't play, or a video that stalls, is skipped. If nothing plays, the screen says so.
- A web link stays in its own window beside a notice, and stops when something else plays.
- Errors say what to do: the hub is off, took too long, or has a certificate this screen doesn't trust.
- Screenshots cover the whole display at any Windows scaling.
- Arrow keys work on the PIN screen.
- A screen that has a hub but can't reach it says so. Before, one that had never connected asked to be set up again.

## 1.2.1 (2026-12-13)

Windows release

- Kestrel Admin shows the message preview beside the form in shorter windows, keeping the target screens and confirmation button visible together.
- Long headlines and details wrap inside the preview.
- Hub setup uses less vertical space so the setup button fits at 720 × 480.
- Both Windows apps update serde_json to 1.0.157 to address three dependency advisories.

## 1.2.0 (2026-11-30)

Security fixes from the November 2026 review.

- **The hub runs with less power.** Setup installs the hub in `C:\Program Files\Kestrel` and runs it as the Local Service account instead of SYSTEM. The data folder is limited to administrators and the hub, so another account on the PC can't replace the hub or read its files. Setup no longer writes a script to disk before running it as an administrator. A new hub needs a new or empty data folder. Updating a 1.1.3 hub moves it to the new layout and removes the old copy from its data folder.
- **HTTPS by default.** Setup makes a certificate for the hub and shows its fingerprint. Screens and Kestrel Admin enter the fingerprint, or use the CA file, to trust the hub. Plain HTTP is only an explicit choice at setup, and Kestrel Admin warns while a hub uses it. A 1.1.3 hub on HTTP stays on HTTP when updated, with the warning.
- **The firewall rule is narrower.** The hub's port is open only to the local subnet, on domain and private networks.
- **The admin password is stored with Argon2id** and a salt unique to the install. A 1.1.3 hub's password is rehashed at the next sign-in.
- **Each screen gets its own token** the first time it connects. Settings shows which screens have one and can revoke a screen without touching the others. The shared player token keeps working for screens that haven't connected since the update, and a new shared token no longer cuts off paired screens.
- **The options panel can be locked with a PIN**, set in Kestrel Admin under Settings. Screens check it themselves, so it holds while the hub is down, and Q no longer closes the player while a PIN is set.
- **Dependencies updated.** zip moves to version 9 and rustls, rustls-webpki, webpki-roots, quinn, cookie, url, tokio and vite are updated, which clears every advisory `cargo audit` and `npm audit` reported. chrono is reported as unmaintained, with no replacement release yet.
- Added SECURITY.md, Dependabot, and a weekly dependency audit workflow.

## 1.1.3

- Player connection and display saves are flushed to disk, preserve the current token when left blank, report damaged settings, and recover from a startup configuration failure.
- Renaming a player updates the options panel immediately and no longer lets a later save restore the old name. The panel reports whether a player token is loaded, fills saved fields after status loads, and keeps unsaved connection edits when switching tabs.
- Automatic content and reconnect reloads wait until the options panel closes. Alerts continue to appear and clear while settings are being edited.
- Browser players report storage failures, preserve settings edits through hub updates, and receive alert updates while options are open.
- Admin display, schedule, and content drafts survive polling. Older replies cannot overwrite newer state, and hub setup refuses to replace an existing configuration.
- The HTTPS hub uses a statically linked OpenSSL backend, removing the older Rustls server path affected by RUSTSEC-2024-0336. Player HTTPS connections retain their current Rustls backend.
- Player web content keeps its local storage origin across restarts. APK signing identity and ARMv7 support are retained.

## 1.1.2

Fixes from a full review of the hub, the admin app, and the players.

- **Emergency messages always show.** A web link on screen can no longer cover a message, and a slow or failed download no longer holds up messages, display settings, refreshes, or schedule changes.
- **Content is safer.** New content can't reuse a name that's already in the library, content on a screen's schedule can't be deleted, and a failed upload or save leaves the original as it was. If the hub's saved state is ever damaged, the hub stops and says so in hub.log, leaving the file untouched, instead of starting over empty. Screens keep playing meanwhile.
- **Editing is more dependable.** Choosing a slide's alignment or a content type no longer saves or moves on by itself, drafts stay open when a save fails, and each slide's logo and photo belong to that slide and don't play as extra slides. Web page folders keep their layout and PDFs, and previews update after edits.
- **Videos stream.** The hub and the Windows player send video in pieces instead of loading whole files into memory, so big videos and many screens use far less memory. Buttons and links inside web pages respond to clicks.
- **Hub setup** works with data folders typed with a trailing backslash and refuses a whole drive.
- **Android, Fire TV, and Android TV:** the player opens when the device starts, shows in the TV launcher with its banner, and sends screenshots (Android 8 or newer). The APK is now a signed release build, so later versions install over it. Screens running an earlier APK need it uninstalled once, then the hub address and token entered again.
- **Raspberry Pi:** running the installer again without a hub address and token keeps the saved ones, and the setup scripts run straight from the kit.
- **HTTPS hubs:** HTTPS comes from a library with a known hang bug (RUSTSEC-2024-0336) that a device on the same network could trigger. Use HTTPS only on a network you trust. Hubs on plain http aren't affected.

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
