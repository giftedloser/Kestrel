"""Adds Kestrel's Android pieces to the project that `tauri android init` generates in gen/android.

Run from player-app/ after `tauri android init`:
  python android/patch.py

- MainActivity: keeps the screen on, hides the system bars, lets muted videos autoplay, and maps
  the remote's Menu, Back, and Select keys.
- BootReceiver: opens the player when the device starts.
- Manifest: shows the app in the Android TV and Fire TV launcher (with a banner), works without a
  touchscreen, allows plain http to a hub on the local network, listens for boot, and asks for
  "Display over other apps", which lets it open at boot on Android 10 and later.
- Release signing: signs release builds with the keystore named by KESTREL_KEYSTORE (and
  KESTREL_KEYSTORE_PASSWORD, KESTREL_KEY_ALIAS, KESTREL_KEY_PASSWORD) when it's set.

Each edit checks for itself, so running it twice changes nothing.
"""
import re
import shutil
from pathlib import Path

here = Path(__file__).parent
app = here.parent / "gen" / "android" / "app"
main = app / "src" / "main"
if not main.is_dir():
    raise SystemExit("Run `tauri android init` first; gen/android is missing.")

activity = next(main.rglob("MainActivity.kt"))  # java/com/kestrel/player/MainActivity.kt
shutil.copy(here / "MainActivity.kt", activity)
shutil.copy(here / "BootReceiver.kt", activity.with_name("BootReceiver.kt"))
(main / "res" / "drawable").mkdir(parents=True, exist_ok=True)
shutil.copy(here / "banner.png", main / "res" / "drawable" / "banner.png")


def once(pattern, repl, text, what):
    new, n = re.subn(pattern, repl, text, count=1, flags=re.S)
    if n != 1:
        raise SystemExit(f"Couldn't find {what} in {path.name}")
    return new


path = main / "AndroidManifest.xml"
m = path.read_text(encoding="utf-8")
for name in ["android.software.leanback", "android.hardware.touchscreen"]:
    if f'"{name}"' not in m:
        m = once(r"(<manifest[^>]*>)", rf'\1\n    <uses-feature android:name="{name}" android:required="false" />', m, "<manifest>")
if "RECEIVE_BOOT_COMPLETED" not in m:
    m = once(r"(<manifest[^>]*>)", r'\1\n    <uses-permission android:name="android.permission.RECEIVE_BOOT_COMPLETED" />', m, "<manifest>")
# Android 10+ only lets BootReceiver open the player with this granted. Fire TV and the Signage
# Stick have no settings screen for it: adb shell appops set com.kestrel.player SYSTEM_ALERT_WINDOW allow
if "SYSTEM_ALERT_WINDOW" not in m:
    m = once(r"(<manifest[^>]*>)", r'\1\n    <uses-permission android:name="android.permission.SYSTEM_ALERT_WINDOW" />', m, "<manifest>")
if "android:banner=" not in m:
    m = once(r"<application", '<application\n        android:banner="@drawable/banner"', m, "<application>")
# Release builds default this to false, which would block a plain-http hub.
if "android:usesCleartextTraffic=" in m:
    m = re.sub(r'android:usesCleartextTraffic="[^"]*"', 'android:usesCleartextTraffic="true"', m, count=1)
else:
    m = once(r"<application", '<application\n        android:usesCleartextTraffic="true"', m, "<application>")
if "LEANBACK_LAUNCHER" not in m:
    m = once(r'(<category android:name="android.intent.category.LAUNCHER"\s*/>)',
             r'\1\n                <category android:name="android.intent.category.LEANBACK_LAUNCHER" />', m, "the launcher category")
if ".BootReceiver" not in m:
    m = once(r"(</application>)", r"""    <receiver android:name=".BootReceiver" android:exported="true">
            <intent-filter>
                <action android:name="android.intent.action.BOOT_COMPLETED" />
            </intent-filter>
        </receiver>
    \1""", m, "</application>")
path.write_text(m, encoding="utf-8")
print("patched", path)

# The generated release build is unsigned. Sign it with the keystore from the environment, so every
# build carries the same identity and installs over the last one.
path = app / "build.gradle.kts"
g = path.read_text(encoding="utf-8")
if "KESTREL_KEYSTORE" not in g:
    g = once(r"(\r?\n    buildTypes \{)", r"""
    signingConfigs {
        System.getenv("KESTREL_KEYSTORE")?.let { store ->
            create("release") {
                storeFile = file(store)
                storePassword = System.getenv("KESTREL_KEYSTORE_PASSWORD")
                keyAlias = System.getenv("KESTREL_KEY_ALIAS")
                keyPassword = System.getenv("KESTREL_KEY_PASSWORD")
            }
        }
    }\1""", g, "buildTypes")
    g = once(r'(getByName\("release"\) \{)', r'\1\n            signingConfigs.findByName("release")?.let { signingConfig = it }', g, 'the release build type')
    path.write_text(g, encoding="utf-8")
print("patched", path)
