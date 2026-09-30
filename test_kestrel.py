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
    env = dict(os.environ, KESTREL_DATA=str(DATA), KESTREL_PASSWORD="pw", KESTREL_TOKEN="tok", KESTREL_PORT=str(port))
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
    assert raw(f"/p/{code}/r/{rid}/index.html").read() == b"lunch v1"
    assert status_of(lambda: raw(f"/p/{code}/r/{rid}/../state.json")) == 404
    assert status_of(lambda: raw(f"/p/{code}/r/sunrise-cafe_main-000000000000/index.html")) == 404, "only this screen's releases"
    assert status_of(lambda: raw("/p/NOTACODE")) == 404
    wb = {p["host"]: p for p in call("/api/state")[1]["players"]}["grill-menu-1"]
    assert wb["player"] == "web" and wb["online"]
    assert call("/api/reload", {"host": "grill-menu-1"})[0] == 200
    assert json.load(raw(f"/p/{code}/m"))["sig"] != sig, "a refresh changes what the web player sees"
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
    assert call("/api/token") == (200, {"token": "tok"})
    assert status_of(lambda: raw("/api/token", headers={"X-Kestrel-Token": "tok"})) == 401, "screens can't read the token"
    assert call("/api/token", {})[0] == 400

    assert call("/api/forget", {"host": "grill-menu-1"})[0] == 200 and [p["host"] for p in call("/api/state")[1]["players"]] == ["cafe-1"]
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
