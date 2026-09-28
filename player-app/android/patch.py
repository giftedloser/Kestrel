"""Adds Crosswind's Android pieces to the project that `tauri android init` generates in gen/android.

Run from player-app/ after `tauri android init`:
  python android/patch.py

- MainActivity: keeps the screen on, hides the system bars, lets muted videos autoplay.
- BootReceiver: opens the player when the device starts.
- Manifest: shows the app in the Android TV and Fire TV launcher (with a banner), works without a
  touchscreen, allows plain http to a hub on the local network, and listens for boot.
"""
import re
import shutil
from pathlib import Path

here = Path(__file__).parent
app = here.parent / "gen" / "android" / "app" / "src" / "main"
if not app.is_dir():
    raise SystemExit("Run `tauri android init` first; gen/android is missing.")

activity = next(app.rglob("MainActivity.kt"))  # java/com/crosswind/player/MainActivity.kt
shutil.copy(here / "MainActivity.kt", activity)
shutil.copy(here / "BootReceiver.kt", activity.with_name("BootReceiver.kt"))
(app / "res" / "drawable").mkdir(parents=True, exist_ok=True)
shutil.copy(here / "banner.png", app / "res" / "drawable" / "banner.png")

manifest = app / "AndroidManifest.xml"
m = manifest.read_text(encoding="utf-8")


def once(pattern, repl, text, what):
    new, n = re.subn(pattern, repl, text, count=1, flags=re.S)
    if n != 1:
        raise SystemExit(f"Couldn't find {what} in AndroidManifest.xml")
    return new


if "LEANBACK_LAUNCHER" not in m:
    m = once(r"(<manifest[^>]*>)", r"""\1
    <uses-feature android:name="android.software.leanback" android:required="false" />
    <uses-feature android:name="android.hardware.touchscreen" android:required="false" />
    <uses-permission android:name="android.permission.RECEIVE_BOOT_COMPLETED" />""", m, "<manifest>")
    m = once(r"<application", '<application\n        android:banner="@drawable/banner"\n        android:usesCleartextTraffic="true"', m, "<application>")
    m = once(r'(<category android:name="android.intent.category.LAUNCHER"\s*/>)',
             r'\1\n                <category android:name="android.intent.category.LEANBACK_LAUNCHER" />', m, "the launcher category")
    m = once(r"(</application>)", r"""    <receiver android:name=".BootReceiver" android:exported="true">
            <intent-filter>
                <action android:name="android.intent.action.BOOT_COMPLETED" />
            </intent-filter>
        </receiver>
    \1""", m, "</application>")
    manifest.write_text(m, encoding="utf-8")
print("patched", manifest)
