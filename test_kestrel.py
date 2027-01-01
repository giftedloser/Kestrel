"""Kestrel self-check: the hub built into the admin app and a minimal screen, talking over HTTP on this machine.
  python test_kestrel.py [path/to/kestrel-admin]
Defaults to the debug build in admin/src-tauri/target.
"""
import base64, io, json, os, re, shutil, socket, subprocess, sys, tempfile, time, urllib.error, urllib.request, zipfile
from pathlib import Path

root = Path(__file__).parent
tmp = Path(tempfile.mkdtemp(prefix="kestrel-test-"))
DATA = tmp / "server"
CONTENT = DATA / "content"
EXE = str(Path(sys.argv[1]).resolve()) if len(sys.argv) > 1 else str(root / "admin/src-tauri/target/debug" / ("kestrel-admin.exe" if os.name == "nt" else "kestrel-admin"))

with socket.socket() as sock:
    sock.bind(("127.0.0.1", 0))
    port = sock.getsockname()[1]
base = f"http://127.0.0.1:{port}"


def start_hub():
    cmd = [EXE, "--hub", str(DATA)]
    env = dict(os.environ, KESTREL_DATA=str(DATA), KESTREL_PASSWORD="pw", KESTREL_TOKEN="tok", KESTREL_LOOPBACK="1", KESTREL_PORT=str(port))
    proc = subprocess.Popen(cmd, env=env, stdout=subprocess.DEVNULL, stderr=subprocess.DEVNULL)
    for _ in range(100):
        try:
            socket.create_connection(("127.0.0.1", port), timeout=0.2).close()
            return proc
        except OSError:
            time.sleep(0.1)
    raise SystemExit("hub didn't start")


hub = start_hub()


def call(path, body=None, password="pw", token=None):
    headers = {"Content-Type": "application/json"}
    if password:
        headers["Authorization"] = "Basic " + base64.b64encode(f"admin:{password}".encode()).decode()
    if token:
        headers["X-Kestrel-Token"] = token
    req = urllib.request.Request(base + path, json.dumps(body).encode() if body is not None else None, headers)
    try:
        with urllib.request.urlopen(req) as r:
            return r.status, json.load(r)
    except urllib.error.HTTPError as e:
        return e.code, None


def write(name, text):
    d = CONTENT / name
    d.mkdir(parents=True, exist_ok=True)
    (d / "index.html").write_text(text)


def showing():
    rid = (cfg["home"] / "current").read_text()
    return (cfg["home"] / "releases" / rid / "index.html").read_text()


reloads = []
cfg = {"home": tmp / "player", "host": "grill-menu-1"}
RELEASE = re.compile(r"^[A-Za-z0-9._-]+-[0-9a-f]{12}$")


def player_get(path, body=None):
    req = urllib.request.Request(base + path, json.dumps(body).encode() if body is not None else None,
                                 {"X-Kestrel-Token": "tok", "Content-Type": "application/json"})
    return urllib.request.urlopen(req, timeout=20)


def check_in():
    """What a screen does each check-in: download a new release, or notice a refresh. True if it reloaded."""
    home = cfg["home"]
    home.mkdir(parents=True, exist_ok=True)
    state = json.loads((home / "state.json").read_text()) if (home / "state.json").exists() else {}
    with player_get("/api/checkin", {"host": cfg["host"], "version": state.get("release"), "uptime": 0}) as r:
        want = json.load(r)
    changed = False
    rid = want.get("release")
    if rid and rid != state.get("release"):
        assert RELEASE.match(rid), rid
        dest = home / "releases" / rid
        if not dest.exists():
            with player_get(f"/releases/{rid}.zip") as r, zipfile.ZipFile(io.BytesIO(r.read())) as z:
                assert not any(n.startswith(("/", "\\")) or ".." in Path(n).parts for n in z.namelist())
                z.extractall(dest)
        (home / "current").write_text(rid)
        state["release"], changed = rid, True
    if "reload" not in state:
        state["reload"] = want.get("reload", 0)
    elif want.get("reload", 0) != state["reload"]:
        state["reload"], changed = want.get("reload", 0), True
    (home / "state.json").write_text(json.dumps(state))
    if changed:
        reloads.append(1)
    return changed

try:
    write("harbor-grill/lunch", "lunch v1")
    write("sunrise-cafe/main", "sunrise")

    assert check_in() is False, "first check-in has nothing to show"
    status, state = call("/api/state")
    assert status == 200 and state["players"][0]["host"] == "grill-menu-1" and state["players"][0]["online"]
    assert state["https"] is False and state["fingerprint"] is None, "a hub with no certificate reports plain HTTP to the admin app"
    assert call("/kestrel-ca.pem", password=None)[0] == 404, "no CA of its own to hand out"
    assert state["content"] == ["harbor-grill/lunch", "sunrise-cafe/main"]

    assert call("/api/push", {"host": "grill-menu-1", "content": "harbor-grill/lunch"})[0] == 200
    assert check_in() is True and showing() == "lunch v1" and len(reloads) == 1
    assert check_in() is False, "no change means no reload"
    assert call("/api/state")[1]["players"][0]["synced"]

    assert call("/api/push", {"host": "*"})[0] == 200
    assert check_in() is False, "re-pushing identical files is a no-op"

    write("harbor-grill/lunch", "lunch v2")
    assert call("/api/push", {"host": "*"})[0] == 200
    assert check_in() is True and showing() == "lunch v2"

    assert call("/api/rollback", {"host": "grill-menu-1"})[0] == 200
    assert check_in() is True and showing() == "lunch v1"
    assert call("/api/rollback", {"host": "grill-menu-1"})[0] == 400, "history is empty now"

    assert call("/api/reload", {"host": "*"})[0] == 200
    assert check_in() is True and showing() == "lunch v1" and len(reloads) == 4

    # server down: agent raises, files on disk stay as they were
    hub.kill(); hub.wait()
    try:
        check_in()
        raise AssertionError("check-in should fail with the server down")
    except urllib.error.URLError:
        pass
    assert showing() == "lunch v1"
    hub = start_hub()

    # trust boundaries
    assert call("/api/state", password="wrong")[0] == 401
    assert call("/api/state", password=None)[0] == 401
    assert call("/api/checkin", {"host": "x"}, password=None, token="wrong")[0] == 403
    assert call("/api/checkin", {"host": "../etc"}, password=None, token="tok")[0] == 400
    assert call("/api/push", {"host": "grill-menu-1", "content": "../../etc"})[0] == 400
    assert call("/releases/..%2fstate.zip", password=None, token="tok")[0] == 404
    assert call("/api/push", {"host": "nobody", "content": "sunrise-cafe/main"})[0] == 400
    assert call("/api/forget", {"host": "*"})[0] == 400, "no forget-all"

    # K5: each screen gets its own token at pairing; the shared token keeps working until it does
    pairs = lambda host, token, **extra: call("/api/checkin", {"host": host, **extra}, password=None, token=token)
    pairing = lambda host: {p["host"]: p for p in call("/api/state")[1]["players"]}[host]["pairing"]
    status, reply = pairs("old-player", "tok")
    assert status == 200 and "player_token" not in reply, "a 1.1.3 player that doesn't ask keeps the shared token"
    assert pairs("old-player", "tok")[0] == 200 and pairing("old-player") == "shared"
    status, reply = pairs("lobby-tv", "tok", pair=True)
    first = reply["player_token"]
    assert status == 200 and len(first) == 64 and pairing("lobby-tv") == "pairing"
    status, reply = pairs("lobby-tv", "tok", pair=True)
    own = reply["player_token"]
    assert own != first, "a lost reply just means a new token at the next check-in"
    assert pairs("lobby-tv", first)[0] == 403, "only the latest issued token pairs"
    status, reply = pairs("lobby-tv", own, pair=False)
    assert status == 200 and "player_token" not in reply and pairing("lobby-tv") == "own", "first use confirms the pairing"
    assert pairs("lobby-tv", "tok", pair=True)[0] == 403, "a paired screen no longer accepts the shared token"
    assert pairs("old-player", own)[0] == 403, "a screen's token speaks only for that screen"
    assert pairs("old-player", "tok")[0] == 200, "the shared token still works for screens that haven't paired"
    shot = lambda host, token: urllib.request.urlopen(urllib.request.Request(f"{base}/api/shot?host={host}", bytes([0xFF, 0xD8]) + b"x", {"X-Kestrel-Token": token, "Content-Type": "image/jpeg"})).status
    assert shot("lobby-tv", own) == 200
    for host, token in [("old-player", own), ("lobby-tv", "tok")]:
        try:
            shot(host, token)
            raise AssertionError("screenshot accepted for the wrong screen")
        except urllib.error.HTTPError as e:
            assert e.code == 403
    tokens = json.loads((DATA / "player-tokens.json").read_text())
    assert own not in json.dumps(tokens) and "sha256" in tokens["lobby-tv"], "the hub keeps only token hashes"
    # Revoke in Settings: the screen's own token stops, and the shared token can't pair it again
    assert call("/api/player-token/revoke", {"host": "lobby-tv"}, password=None)[0] == 401, "admins only"
    assert call("/api/player-token/revoke", {"host": "lobby-tv"})[0] == 200 and pairing("lobby-tv") == "revoked"
    assert pairs("lobby-tv", own)[0] == 403 and pairs("lobby-tv", "tok", pair=True)[0] == 403
    assert pairs("old-player", "tok")[0] == 200, "revoking one screen leaves the others alone"
    assert call("/api/player-token/revoke", {"host": "old-player"})[0] == 200 and pairs("old-player", "tok")[0] == 403, "an unpaired screen can be revoked too"
    assert call("/api/player-token/allow", {"host": "lobby-tv"})[0] == 200 and pairing("lobby-tv") == "shared"
    status, reply = pairs("lobby-tv", "tok", pair=True)
    assert status == 200 and pairs("lobby-tv", reply["player_token"])[0] == 200, "allowed again, it pairs again"
    assert call("/api/forget", {"host": "lobby-tv"})[0] == 200 and "lobby-tv" not in json.loads((DATA / "player-tokens.json").read_text())
    assert call("/api/forget", {"host": "old-player"})[0] == 200 and pairs("old-player", "tok")[0] == 200, "a forgotten screen starts over"
    assert call("/api/forget", {"host": "old-player"})[0] == 200

    # K6: an options PIN from the admin app reaches players at check-in, as a salted hash only
    assert call("/api/state")[1]["options_pin"] is False
    assert call("/api/checkin", {"host": "grill-menu-1"}, password=None, token="tok")[1]["options_pin"] is None
    for bad in ["12", "123456789", "12a4", "12 34"]:
        assert call("/api/options-pin", {"pin": bad})[0] == 400, bad
    assert call("/api/options-pin", {"pin": "2468"}, password=None)[0] == 401, "admins only"
    assert call("/api/options-pin", {"pin": "2468"})[0] == 200 and call("/api/state")[1]["options_pin"] is True
    sent = call("/api/checkin", {"host": "grill-menu-1"}, password=None, token="tok")[1]["options_pin"]
    import hashlib
    assert set(sent) == {"salt", "sha256"} and "2468" not in json.dumps(sent)
    assert sent["sha256"] == hashlib.sha256(f'{sent["salt"]}:2468'.encode()).hexdigest()
    assert "2468" not in (DATA / "hub.json").read_text(), "the hub keeps only the hash"

    # add, edit, and display settings
    assert call("/api/add", {"host": "cafe-1", "label": "Sunrise Cafe host stand", "location": "Sunrise Cafe entrance", "group": "Sunrise Cafe"})[0] == 200
    assert call("/api/add", {"host": "cafe-1"})[0] == 400, "no duplicates"
    assert call("/api/add", {"host": "bad name!"})[0] == 400
    assert call("/api/edit", {"host": "grill-menu-1", "label": "Lunch board", "settings": {"fit": "fill", "rotate": 90, "loop": False, "interval": 8}})[0] == 200
    assert call("/api/edit", {"host": "grill-menu-1", "settings": {"fit": "zoom"}})[0] == 400
    assert call("/api/edit", {"host": "grill-menu-1", "settings": {"interval": 1}})[0] == 400
    players = {p["host"]: p for p in call("/api/state")[1]["players"]}
    assert players["cafe-1"]["group"] == "Sunrise Cafe" and players["cafe-1"]["location"] == "Sunrise Cafe entrance" and players["cafe-1"]["settings"]["fit"] == "fit"
    assert players["grill-menu-1"]["label"] == "Lunch board" and players["grill-menu-1"]["settings"] == {"fit": "fill", "rotate": 90, "loop": False, "interval": 8, "resolution": "1920x1080", "zoom": 100}
    status, reply = call("/api/checkin", {"host": "grill-menu-1"}, password=None, token="tok")
    assert reply["settings"]["rotate"] == 90, "players receive their settings at check-in"

    # resolution, zoom, and a time-of-day schedule
    assert call("/api/edit", {"host": "grill-menu-1", "settings": {"resolution": "3840x2160", "zoom": 95}})[0] == 200
    assert call("/api/edit", {"host": "grill-menu-1", "settings": {"resolution": "800x600"}})[0] == 400
    assert call("/api/edit", {"host": "grill-menu-1", "settings": {"zoom": 200}})[0] == 400
    slot = {"days": [0, 1, 2, 3, 4], "start": "06:00", "end": "11:00", "content": "sunrise-cafe/main"}
    assert call("/api/edit", {"host": "grill-menu-1", "schedule": [slot]})[0] == 200
    library = {i["name"]: i for i in call("/api/library")[1]["items"]}
    assert library["sunrise-cafe/main"]["used_by"] == ["grill-menu-1"], "schedule references count as usage"
    assert call("/api/content/delete", {"name": "sunrise-cafe/main"})[0] == 400, "scheduled content cannot be deleted"
    scheduled_file = CONTENT / "sunrise-cafe/main/index.html"
    scheduled_file.rename(scheduled_file.with_suffix(".txt"))
    assert call("/api/push", {"host": "grill-menu-1"})[0] == 400, "unshowable scheduled content cannot publish"
    scheduled_file.with_suffix(".txt").rename(scheduled_file)
    assert call("/api/edit", {"host": "grill-menu-1", "schedule": [dict(slot, days=[])]})[0] == 400
    assert call("/api/edit", {"host": "grill-menu-1", "schedule": [dict(slot, start="25:00")]})[0] == 400
    assert call("/api/edit", {"host": "grill-menu-1", "schedule": [dict(slot, content="nope")]})[0] == 400
    reply = call("/api/checkin", {"host": "grill-menu-1"}, password=None, token="tok")[1]
    assert reply["schedule"][0]["release"].startswith("sunrise-cafe_main-") and reply["schedule"][0]["days"] == [0, 1, 2, 3, 4]
    assert reply["settings"]["zoom"] == 95 and reply["settings"]["fit"] == "fill", "edits merge with earlier settings"
    p1 = {p["host"]: p for p in call("/api/state")[1]["players"]}["grill-menu-1"]
    assert not p1["synced"], "not synced until the screen has the scheduled release"
    call("/api/checkin", {"host": "grill-menu-1", "version": p1["release"], "have": [p1["release"], reply["schedule"][0]["release"]], "showing": reply["schedule"][0]["release"]}, password=None, token="tok")
    p1 = {p["host"]: p for p in call("/api/state")[1]["players"]}["grill-menu-1"]
    assert p1["synced"] and p1["showing_content"] == "sunrise-cafe/main"

    # screenshots: request, upload, fetch
    JPG = bytes([0xFF, 0xD8])
    assert call("/api/screenshot", {"host": "grill-menu-1"})[0] == 200
    assert call("/api/checkin", {"host": "grill-menu-1"}, password=None, token="tok")[1]["shot"] == 1
    up = lambda data, token="tok", host="grill-menu-1": urllib.request.urlopen(urllib.request.Request(f"{base}/api/shot?host={host}", data, {"X-Kestrel-Token": token, "Content-Type": "image/jpeg"})).status
    assert up(JPG + b"jpegdata") == 200
    for bad in (lambda: up(b"notajpeg"), lambda: up(JPG + b"x", token="wrong"), lambda: up(JPG + b"x", host="ghost")):
        try:
            bad()
            raise AssertionError("bad screenshot upload accepted")
        except urllib.error.HTTPError:
            pass
    shot = urllib.request.urlopen(urllib.request.Request(base + "/api/shot?host=grill-menu-1", headers={"Authorization": "Basic " + base64.b64encode(b"a:pw").decode()})).read()
    assert shot == JPG + b"jpegdata"

    # a folder of images or videos is assignable content, and subfolders of content are not
    (CONTENT / "sunrise-cafe" / "specials").mkdir(parents=True)
    (CONTENT / "sunrise-cafe" / "specials" / "soup.jpg").write_bytes(b"jpg")
    (CONTENT / "harbor-grill" / "lunch" / "img").mkdir()
    (CONTENT / "harbor-grill" / "lunch" / "img" / "logo.png").write_bytes(b"png")
    assert call("/api/state")[1]["content"] == ["harbor-grill/lunch", "sunrise-cafe/main", "sunrise-cafe/specials"]

    # emergency message: everyone, then one group, then cleared
    assert call("/api/alert", {"title": "Evacuate", "text": "Use the nearest exit.", "level": "emergency"})[0] == 200
    assert call("/api/checkin", {"host": "grill-menu-1"}, password=None, token="tok")[1]["alert"]["title"] == "Evacuate"
    assert call("/api/state")[1]["alert"]["level"] == "emergency"
    assert call("/api/alert", {"title": "", "level": "info"})[0] == 400
    assert call("/api/alert", {"title": "Hi", "level": "loud"})[0] == 400
    assert call("/api/alert", {"title": "Hi", "level": "info", "group": "Nobody"})[0] == 400
    assert call("/api/alert", {"title": "Sunrise Cafe closed", "level": "info", "group": "Sunrise Cafe"})[0] == 200
    assert call("/api/checkin", {"host": "grill-menu-1"}, password=None, token="tok")[1]["alert"] is None, "not in Sunrise Cafe"
    assert call("/api/checkin", {"host": "cafe-1"}, password=None, token="tok")[1]["alert"]["title"] == "Sunrise Cafe closed"
    assert call("/api/alert/clear", {})[0] == 200 and call("/api/state")[1]["alert"] is None
    assert call("/api/alert", {"title": "x", "level": "info"}, password="wrong")[0] == 401

    # slides and links count as playlist items
    assert call("/api/content/put", {"name": "lobby/welcome", "files": [{"path": "01-hello.slide", "data": base64.b64encode(b'{"title":"Welcome"}').decode()}, {"path": "02-weather.link", "data": base64.b64encode(b'{"url":"https://example.com"}').decode()}]})[0] == 200
    items = {i["name"]: i for i in call("/api/library")[1]["items"]}
    assert items["lobby/welcome"]["kind"] == "playlist" and items["lobby/welcome"]["media"] == ["01-hello.slide", "02-weather.link"]
    assert call("/api/content/delete", {"name": "lobby/welcome"})[0] == 200

    # content library: upload, list, preview, remove a file, delete
    b64 = lambda data: base64.b64encode(data).decode()
    assert call("/api/content/put", {"name": "blue-spruce/specials", "files": [{"path": "01-soup.jpg", "data": b64(b"soup")}, {"path": "02-pie.png", "data": b64(b"pie")}]})[0] == 200
    assert call("/api/content/put", {"name": "blue-spruce/specials", "files": [{"path": "03-cake.webp", "data": b64(b"cake")}]})[0] == 200, "adds to existing"
    assert call("/api/content/put", {"name": "blue-spruce/notes", "files": [{"path": "readme.txt", "data": b64(b"x")}]})[0] == 400, "not showable"
    assert call("/api/content/put", {"name": "blue-spruce/x", "files": [{"path": "../evil.png", "data": b64(b"x")}]})[0] == 400
    assert call("/api/content/put", {"name": "sunrise-cafe", "files": [{"path": "a.png", "data": b64(b"x")}]})[0] == 400, "would swallow sunrise-cafe/*"
    assert call("/api/content/put", {"name": "../up", "files": [{"path": "a.png", "data": b64(b"x")}]})[0] == 400
    items = {i["name"]: i for i in call("/api/library")[1]["items"]}
    assert items["blue-spruce/specials"]["kind"] == "playlist" and items["blue-spruce/specials"]["media"] == ["01-soup.jpg", "02-pie.png", "03-cake.webp"]
    assert items["harbor-grill/lunch"]["kind"] == "page" and items["harbor-grill/lunch"]["used_by"] == ["grill-menu-1"]
    req = urllib.request.Request(base + "/api/content/file?name=blue-spruce/specials&path=02-pie.png", headers={"Authorization": "Basic " + base64.b64encode(b"a:pw").decode()})
    assert urllib.request.urlopen(req).read() == b"pie"
    assert call("/api/content/remove-file", {"name": "blue-spruce/specials", "path": "01-soup.jpg"})[0] == 200
    assert call("/api/content/delete", {"name": "harbor-grill/lunch"})[0] == 400, "in use"
    assert call("/api/content/delete", {"name": "blue-spruce/specials"})[0] == 200 and not (CONTENT / "blue-spruce").exists()

    # web player and browser admin
    # Creation is distinct from an explicit update, including slides and links.
    for extension, data in [("png", b"original"), ("slide", b'{"title":"original"}'), ("link", b'{"url":"https://example.com"}')]:
        name = f"creation-{extension}"
        upload = {"name": name, "create": True, "replace": True, "files": [{"path": f"item.{extension}", "data": b64(data)}]}
        assert call("/api/content/put", upload)[0] == 200
        assert call("/api/content/put", dict(upload, files=[{"path": f"new.{extension}", "data": b64(data)}]))[0] == 400, "duplicate creation is rejected"
        assert (CONTENT / name / f"item.{extension}").read_bytes() == data
        assert call("/api/content/delete", {"name": name})[0] == 200

    # Distinct assignment names can have the same slug and release hash.
    write("collision/foo", "same"); write("collision_foo", "same")
    assert call("/api/add", {"host": "collision-proof"})[0] == 200
    assert call("/api/push", {"host": "collision-proof", "content": "collision/foo"})[0] == 200
    before = {p["host"]: p for p in call("/api/state")[1]["players"]}["collision-proof"]["release"]
    assert call("/api/push", {"host": "collision-proof", "content": "collision_foo"})[0] == 200
    after = {p["host"]: p for p in call("/api/state")[1]["players"]}["collision-proof"]
    assert after["release"] == before and after["content"] == "collision_foo"
    assert call("/api/forget", {"host": "collision-proof"})[0] == 200

    # Hash and ZIP must describe the same version during concurrent uploads.
    import hashlib, threading
    payloads = [bytes([n]) * (256 * 1024) for n in [65, 66]]
    def replace_concurrent(data):
        return call("/api/content/put", {"name": "concurrent", "replace": True, "files": [{"path": "video.mp4", "data": b64(data)}]})[0]
    assert replace_concurrent(payloads[0]) == 200
    assert call("/api/add", {"host": "concurrent-proof"})[0] == 200
    failures = []
    def writer():
        for data in payloads * 3:
            if replace_concurrent(data) != 200: failures.append("upload failed")
    thread = threading.Thread(target=writer); thread.start()
    for _ in range(6):
        assert call("/api/push", {"host": "concurrent-proof", "content": "concurrent"})[0] == 200
        rid = {p["host"]: p for p in call("/api/state")[1]["players"]}["concurrent-proof"]["release"]
        with zipfile.ZipFile(DATA / "releases" / f"{rid}.zip") as release:
            digest = hashlib.sha256()
            for name in sorted(release.namelist()):
                data = release.read(name)
                digest.update(f"{name}\0{len(data)}\0".encode()); digest.update(data)
            assert rid.endswith(digest.hexdigest()[:12]), "published hash matches the entire ZIP"
    thread.join(); assert not failures
    assert call("/api/forget", {"host": "concurrent-proof"})[0] == 200

    # A denied atomic replacement must not update the intentional-state cache.
    if os.name == "nt":
        import ctypes
        kernel = ctypes.WinDLL("kernel32", use_last_error=True)
        kernel.CreateFileW.argtypes = [ctypes.c_wchar_p, ctypes.c_uint32, ctypes.c_uint32, ctypes.c_void_p, ctypes.c_uint32, ctypes.c_uint32, ctypes.c_void_p]
        kernel.CreateFileW.restype = ctypes.c_void_p
        kernel.CloseHandle.argtypes = [ctypes.c_void_p]
        handle = kernel.CreateFileW(str(DATA / "state.json"), 0x80000000, 3, None, 3, 0x80, None)
        assert handle != ctypes.c_void_p(-1).value
        old_label = {p["host"]: p for p in call("/api/state")[1]["players"]}["cafe-1"].get("label")
        try:
            assert call("/api/edit", {"host": "cafe-1", "label": "must not persist"})[0] == 400
            assert {p["host"]: p for p in call("/api/state")[1]["players"]}["cafe-1"].get("label") == old_label
        finally:
            kernel.CloseHandle(handle)

    # Existing corrupt or invalid state is never replaced with empty state.
    for bad in [b'{"players":', b'{"players":[]}', b'{"players":{"tv":{"schedule":"bad"}}}']:
        broken = tmp / f"corrupt-{len(bad)}"; broken.mkdir()
        original = broken / "state.json"; original.write_bytes(bad)
        proc = subprocess.Popen([EXE, "--hub", str(broken)], env=dict(os.environ, KESTREL_PASSWORD="pw", KESTREL_TOKEN="tok", KESTREL_LOOPBACK="1", KESTREL_PORT="0"), stdout=subprocess.PIPE, stderr=subprocess.PIPE)
        _, diagnostic = proc.communicate(timeout=10)
        assert proc.returncode != 0 and b"original is preserved" in diagnostic
        assert original.read_bytes() == bad

    import http.cookiejar
    raw = lambda path, data=None, headers={}: urllib.request.urlopen(urllib.request.Request(base + path, data, headers))
    def status_of(fn):
        try:
            return fn().status
        except urllib.error.HTTPError as e:
            return e.code

    # browser admin: the page, sign-in, session cookie, and cross-site protection
    page = raw("/admin/").read().decode()
    assert "Kestrel" in page and "./assets/" in page
    framed = raw("/admin/").headers
    assert framed["X-Frame-Options"] == "DENY" and "frame-ancestors 'none'" in framed["Content-Security-Policy"]
    asset = page.split('src="./', 1)[1].split('"', 1)[0]
    assert raw("/admin/" + asset).status == 200
    jar = http.cookiejar.CookieJar()
    browser = urllib.request.build_opener(urllib.request.HTTPCookieProcessor(jar))
    send = lambda path, body=None, csrf=True: browser.open(urllib.request.Request(base + path, json.dumps(body).encode() if body is not None else None,
                                                                                     {"Content-Type": "application/json", **({"X-Kestrel": "1"} if csrf else {})}))
    try:
        send("/api/login", {"password": "nope"})
        raise AssertionError("wrong password accepted")
    except urllib.error.HTTPError as e:
        assert e.code == 401 and "WWW-Authenticate" not in e.headers
    assert send("/api/login", {"password": "pw"}).status == 200 and any(c.name == "kestrel_session" for c in jar)
    assert send("/api/state").status == 200
    assert status_of(lambda: send("/api/reload", {"host": "grill-menu-1"}, csrf=False)) == 401, "changes need the X-Kestrel header"
    assert send("/api/reload", {"host": "grill-menu-1"}).status == 200
    assert send("/api/logout", {}).status == 200
    assert status_of(lambda: send("/api/state")) == 401

    # web player: a short code per screen, a page, a poll, and files straight from the release
    assert call("/api/edit", {"host": "grill-menu-1", "schedule": []})[0] == 200, "no schedule, so the result doesn't depend on the clock"
    code = call("/api/webcode", {"host": "grill-menu-1"})[1]["code"]
    assert len(code) == 8 and call("/api/webcode", {"host": "grill-menu-1"})[1]["code"] == code, "same code until reset"
    player = raw(f"/p/{code}").read().decode()
    assert '"web":true' in player and f'"base":"/p/{code}/r/' in player
    rid = player.split(f'"base":"/p/{code}/r/', 1)[1].split("/", 1)[0]
    sig = json.load(raw(f"/p/{code}/m"))["sig"]
    shown = raw(f"/p/{code}/r/{rid}/index.html")
    body = shown.read()
    assert body.endswith(b"lunch v1") and b"kestrel: 'key'" in body, "the page, plus the script that hands the player's keys back"
    assert shown.headers["Content-Security-Policy"].startswith("sandbox ") and "allow-same-origin" not in shown.headers["Content-Security-Policy"], "content never runs as the hub"
    assert status_of(lambda: raw(f"/p/{code}/r/{rid}/../state.json")) == 404
    assert status_of(lambda: raw(f"/p/{code}/r/sunrise-cafe_main-000000000000/index.html")) == 404, "only this screen's releases"
    assert status_of(lambda: raw("/p/NOTACODE")) == 404
    wb = {p["host"]: p for p in call("/api/state")[1]["players"]}["grill-menu-1"]
    assert wb["player"] == "web" and wb["online"]
    raw(f"/p/{code}/m?override=1").read()
    assert {p["host"]: p for p in call("/api/state")[1]["players"]}["grill-menu-1"]["override"] is True, "browser local settings are visible to admin"
    raw(f"/p/{code}/m?override=0").read()
    assert {p["host"]: p for p in call("/api/state")[1]["players"]}["grill-menu-1"]["override"] is False, "browser reset clears the override indicator"
    assert call("/api/reload", {"host": "grill-menu-1"})[0] == 200
    assert json.load(raw(f"/p/{code}/m"))["sig"] != sig, "a refresh changes what the web player sees"
    assert call("/api/alert", {"title": "Web alert", "level": "emergency"})[0] == 200
    assert json.load(raw(f"/p/{code}/m"))["alert"]["title"] == "Web alert", "alerts reach a browser while its options are open"
    assert call("/api/alert/clear", {})[0] == 200
    assert json.load(raw(f"/p/{code}/m"))["alert"] is None, "browser poll clears alerts too"
    # The web player asks the hub to check the options PIN, with a lockout of its own
    assert '"pin":true' in raw(f"/p/{code}").read().decode()
    unlock = lambda pin, c=code: status_of(lambda: raw(f"/p/{c}/unlock", json.dumps({"pin": pin}).encode(), {"Content-Type": "application/json"}))
    assert unlock("2468") == 200 and unlock("1111") == 403 and unlock("2468", "NOTACODE") == 404
    pin_sig = json.load(raw(f"/p/{code}/m"))["sig"]
    assert call("/api/options-pin", {"pin": ""})[0] == 200 and call("/api/state")[1]["options_pin"] is False
    assert json.load(raw(f"/p/{code}/m"))["sig"] != pin_sig, "removing the PIN reloads web players"
    assert call("/api/checkin", {"host": "grill-menu-1"}, password=None, token="tok")[1]["options_pin"] is None
    assert unlock("anything") == 200, "no PIN, no lock"
    # Wrong PINs have a lockout of their own: guessing at a screen never locks admins out of the same address
    assert call("/api/options-pin", {"pin": "2468"})[0] == 200
    for _ in range(10):
        assert unlock("1111") in (403, 429)
    assert unlock("2468") == 429, "ten wrong PINs stop PIN checks from this address"
    assert call("/api/state")[0] == 200, "the admin password still works from the same address"
    assert call("/api/options-pin", {"pin": ""})[0] == 200
    new = call("/api/webcode", {"host": "grill-menu-1", "reset": True})[1]["code"]
    assert new != code and status_of(lambda: raw(f"/p/{code}")) == 404

    # library previews: a read-only key in the path, served sandboxed so a page never runs as the admin
    key = call("/api/preview-key")[1]["key"]
    r = raw(f"/preview/{key}/sunrise-cafe%2Fmain/index.html")
    assert r.read() == b"sunrise" and r.headers["Content-Security-Policy"] == "sandbox allow-scripts"
    assert status_of(lambda: raw("/preview/not-a-key/sunrise-cafe%2Fmain/index.html")) == 401
    assert status_of(lambda: raw(f"/preview/{key}/sunrise-cafe%2Fmain/..%2F..%2Fhub.json")) == 404
    assert status_of(lambda: raw(f"/preview/{key}/sunrise-cafe%2Fmain/")) == 200, "a folder serves its index.html"

    # Settings shows the player token to admins only; a token set by KESTREL_TOKEN can't be replaced from the app
    # Owned assets remain beneath the playlist root, and legacy assets play alone only if selected.
    slide = json.dumps({"title": "Legacy", "logo": "logo+brand.png"}).encode()
    uploads = [{"path": path, "data": b64(data)} for path, data in [
        ("legacy.slide", slide), ("logo+brand.png", b"legacy"),
        ("first.slide", b'{"title":"First","logo":"assets/first/logo.png"}'),
        ("second.slide", b'{"title":"Second","logo":"assets/second/logo.png"}'),
        ("assets/first/logo.png", b"first"), ("assets/second/logo.png", b"second")]]
    assert call("/api/content/put", {"name": "owned-assets", "files": uploads, "replace": True, "create": True})[0] == 200
    item = {i["name"]: i for i in call("/api/library")[1]["items"]}["owned-assets"]
    assert item["media"] == ["first.slide", "legacy.slide", "second.slide"]
    assert call("/api/add", {"host": "assets-proof"})[0] == 200
    assert call("/api/push", {"host": "assets-proof", "content": "owned-assets"})[0] == 200
    asset_code = call("/api/webcode", {"host": "assets-proof"})[1]["code"]
    model = json.JSONDecoder().raw_decode(raw(f"/p/{asset_code}").read().decode().split("const M = ", 1)[1])[0]
    assert [i["file"] for i in model["items"]] == item["media"]
    asset_base = f'/p/{asset_code}/r/{model["release"]}/'
    assert raw(asset_base + "logo+brand.png").read() == b"legacy", "literal plus remains a plus in paths"
    assert raw(asset_base + "logo%2Bbrand.png").read() == b"legacy"
    assert raw(asset_base + "assets/first/logo.png").read() == b"first"
    assert raw(asset_base + "assets/second/logo.png").read() == b"second"
    plan = b'{"items":[{"file":"logo+brand.png"},{"file":"legacy.slide"}]}'
    assert call("/api/content/put", {"name": "owned-assets", "files": [{"path":"playlist.json", "data":b64(plan)}]})[0] == 200
    assert "logo+brand.png" in {i["name"]: i for i in call("/api/library")[1]["items"]}["owned-assets"]["media"], "selected standalone images stay selected"
    assert call("/api/content/file?name=owned-assets&path=missing.json")[0] == 404
    assert call("/api/content/file?name=owned-assets&path=assets")[0] == 500, "directory read failure is not optional absence"
    assert call("/api/forget", {"host": "assets-proof"})[0] == 200
    assert call("/api/content/delete", {"name": "owned-assets"})[0] == 200

    # Streaming is byte-exact for newly stored and reused older deflated release ZIPs.
    media = bytes(range(256)) * 4096
    assert call("/api/content/put", {"name":"range-proof", "files":[{"path":"loop.mp4", "data":b64(media)}], "replace":True, "create":True})[0] == 200
    assert call("/api/add", {"host":"range-proof"})[0] == 200
    assert call("/api/push", {"host":"range-proof", "content":"range-proof"})[0] == 200
    range_code = call("/api/webcode", {"host":"range-proof"})[1]["code"]
    model = json.JSONDecoder().raw_decode(raw(f"/p/{range_code}").read().decode().split("const M = ",1)[1])[0]
    media_url = f'/p/{range_code}/r/{model["release"]}/loop.mp4'
    def check_ranges(url, headers=None):
        headers = headers or {}
        for spec, start, end in [("bytes=17-1032",17,1033),("bytes=1048000-",1048000,len(media)),("bytes=-127",len(media)-127,len(media)),("bytes=0-99999999",0,len(media))]:
            with raw(url, headers={**headers,"Range":spec}) as r:
                assert r.status == 206 and r.headers["Accept-Ranges"] == "bytes"
                assert r.headers["Content-Range"] == f"bytes {start}-{end-1}/{len(media)}"
                assert r.read() == media[start:end]
        for spec in [f"bytes={len(media)}-", "bytes=9-1", "bytes=0-1,8-9", "bytes=-0"]:
            try: raw(url, headers={**headers,"Range":spec}); raise AssertionError("bad range accepted")
            except urllib.error.HTTPError as e:
                assert e.code == 416 and e.headers["Content-Range"] == f"bytes */{len(media)}"
        with raw(url, headers=headers) as r:
            assert r.status == 200 and r.headers["Accept-Ranges"] == "bytes" and r.read() == media
    check_ranges(media_url)
    assert status_of(lambda:raw(media_url.replace("loop.mp4","missing.mp4"))) == 404
    release_file = DATA / "releases" / f'{model["release"]}.zip'
    with zipfile.ZipFile(release_file) as z:
        assert z.getinfo("loop.mp4").compress_type == zipfile.ZIP_STORED
        entries = {n:z.read(n) for n in z.namelist()}
    with zipfile.ZipFile(release_file,"w",compression=zipfile.ZIP_DEFLATED) as z:
        for n,data in entries.items(): z.writestr(n,data)
    assert call("/api/push", {"host":"range-proof"})[0] == 200
    check_ranges(media_url)
    preview_key = call("/api/preview-key")[1]["key"]
    check_ranges(f"/preview/{preview_key}/range-proof/loop.mp4")
    auth = {"Authorization":"Basic "+base64.b64encode(b"a:pw").decode()}
    check_ranges("/api/content/file?name=range-proof&path=loop.mp4",auth)
    assert call("/api/forget", {"host":"range-proof"})[0] == 200
    assert call("/api/content/delete", {"name":"range-proof"})[0] == 200

    assert call("/api/token") == (200, {"token": "tok"})
    assert status_of(lambda: raw("/api/token", headers={"X-Kestrel-Token": "tok"})) == 401, "screens can't read the token"
    assert call("/api/token", {})[0] == 400

    assert call("/api/forget", {"host": "grill-menu-1"})[0] == 200 and [p["host"] for p in call("/api/state")[1]["players"]] == ["cafe-1"]
    # one bad request never takes the hub down, and nobody sends a big body before they're allowed to
    def first_line(request, wait=5):
        with socket.create_connection(("127.0.0.1", port), timeout=wait) as c:
            c.sendall(request)
            return c.recv(64).split(b"\r\n")[0]
    assert b"404" in first_line(b"POST /p/unlock HTTP/1.1\r\nHost: x\r\nContent-Length: 2\r\n\r\n{}")
    assert b"401" in first_line(b"POST /api/content/put HTTP/1.1\r\nHost: x\r\nContent-Length: 400000000\r\n\r\n"), "refused before the upload arrives"
    assert b"403" in first_line(b"POST /api/shot?host=x HTTP/1.1\r\nHost: x\r\nContent-Length: 99999999999999\r\n\r\n")
    try:
        first_line(b"GET / HTTP/1.1\r\nX: " + b"a" * 20000 + b"\r\n\r\n")
    except ConnectionError:
        pass  # closed on it, which is the point
    time.sleep(0.5)
    assert hub.poll() is None and call("/api/state")[0] == 200, "still running"

    # pushing to everything skips a screen whose content is gone and still does the rest
    write("going/away", "soon gone")
    assert call("/api/add", {"host": "lonely"})[0] == 200 and call("/api/push", {"host": "lonely", "content": "going/away"})[0] == 200
    shutil.rmtree(CONTENT / "going")
    assert call("/api/push", {"host": "*"}) == (200, {"ok": True, "skipped": ["lonely"]})
    assert call("/api/forget", {"host": "lonely"})[0] == 200
    status, _ = call("/api/content/put", {"name": "con/x", "files": [{"path": "index.html", "data": "aGk="}]})
    assert status == 400, "a name Windows can't hold is refused"

    # too many wrong passwords from one address: it waits, even with the right password
    wrong = lambda: raw("/api/state", headers={"Authorization": "Basic " + base64.b64encode(b"a:nope").decode()})
    codes = [status_of(wrong) for _ in range(10)]  # earlier wrong-password checks count too
    assert set(codes) <= {401, 429} and codes[-1] == 429, codes
    assert status_of(lambda: raw("/api/state", headers={"Authorization": "Basic " + base64.b64encode(b"a:pw").decode()})) == 429
    print("kestrel: all checks passed")
finally:
    hub.kill()
    hub.wait()
    shutil.rmtree(tmp, ignore_errors=True)
