//! End-to-end check: the real Python hub and the real player sync code, over HTTP on this machine.
//! Run: cargo test
use kestrel_player::{check_in_once, current, serve, Config};
use std::path::Path;
use std::process::{Child, Command};
use std::time::Duration;

struct Hub(Child);
impl Drop for Hub {
    fn drop(&mut self) {
        let _ = self.0.kill();
    }
}

fn admin(port: u16, action: &str, body: serde_json::Value) -> u16 {
    reqwest::blocking::Client::new()
        .post(format!("http://127.0.0.1:{port}/api/{action}"))
        .basic_auth("admin", Some("pw"))
        .json(&body)
        .send()
        .unwrap()
        .status()
        .as_u16()
}

fn page(home: &Path) -> String {
    String::from_utf8(serve(home, "test", "/index.html").2).unwrap()
}

fn stage(home: &Path) -> String {
    String::from_utf8(serve(home, "grill-menu-1", "/__kestrel").2).unwrap()
}

#[test]
fn push_update_rollback_reload() {
    let tmp = std::env::temp_dir().join(format!("kestrel-player-test-{}", std::process::id()));
    let _ = std::fs::remove_dir_all(&tmp);
    let content = tmp.join("hub/content/harbor-grill/lunch");
    std::fs::create_dir_all(&content).unwrap();
    std::fs::write(content.join("index.html"), "lunch v1").unwrap();
    std::fs::write(content.join("logo file.svg"), "<svg/>").unwrap();

    let port = std::net::TcpListener::bind("127.0.0.1:0").unwrap().local_addr().unwrap().port();
    // The hub built into the admin app: KESTREL_HUB_EXE, or the admin's debug build.
    let exe = std::env::var("KESTREL_HUB_EXE").map(std::path::PathBuf::from).unwrap_or_else(|_| {
        Path::new(env!("CARGO_MANIFEST_DIR")).join("../admin/src-tauri/target/debug").join(if cfg!(windows) { "kestrel-admin.exe" } else { "kestrel-admin" })
    });
    let mut cmd = Command::new(&exe);
    cmd.arg("--hub").arg(tmp.join("hub"));
    let _hub = Hub(
        cmd
            .env("KESTREL_DATA", tmp.join("hub"))
            .env("KESTREL_PASSWORD", "pw")
            .env("KESTREL_TOKEN", "tok")
            .env("KESTREL_PORT", port.to_string())
            .env("KESTREL_LOOPBACK", "1")
            .env("KESTREL_LOOPBACK", "1")
            .spawn()
            .expect("build the admin app first: cargo build in admin/src-tauri"),
    );
    for _ in 0..50 {
        if std::net::TcpStream::connect(("127.0.0.1", port)).is_ok() {
            break;
        }
        std::thread::sleep(Duration::from_millis(100));
    }

    let home = tmp.join("player");
    std::env::set_var("KESTREL_ENV_FILE", tmp.join("none.env"));
    std::env::set_var("KESTREL_SERVER", format!("http://127.0.0.1:{port}"));
    std::env::set_var("KESTREL_TOKEN", "tok");
    std::env::set_var("KESTREL_HOME", &home);
    std::env::set_var("KESTREL_HOST", "grill-menu-1");
    let cfg = Config::load(&home).unwrap();

    assert!(!check_in_once(&cfg).unwrap().reload, "nothing assigned yet");
    assert!(stage(&home).contains(r#""kind":"none""#), "unassigned screen shows the waiting page");
    // K5: the first check-in pairs. The screen keeps the token the hub issued and uses it from then on.
    assert!(!cfg.own_token);
    let cfg = Config::load(&home).unwrap();
    assert!(cfg.own_token && cfg.token != "tok" && cfg.token.len() == 64, "the hub issued this screen its own token");
    assert!(!check_in_once(&cfg).unwrap().reload, "its own token works");
    let saved: serde_json::Value = serde_json::from_str(&std::fs::read_to_string(home.join("config.json")).unwrap()).unwrap();
    assert!(saved.get("token").is_none() && saved["player_token"] == cfg.token.as_str(), "config.json holds only this screen's own token");
    let shared = reqwest::blocking::Client::new().post(format!("http://127.0.0.1:{port}/api/checkin")).header("X-Kestrel-Token", "tok")
        .json(&serde_json::json!({"host": "grill-menu-1"})).send().unwrap().status().as_u16();
    assert_eq!(shared, 403, "once paired, the shared token no longer speaks for this screen");

    assert_eq!(admin(port, "push", serde_json::json!({"host": "grill-menu-1", "content": "harbor-grill/lunch"})), 200);
    assert!(check_in_once(&cfg).unwrap().reload);
    assert_eq!(page(&home), "lunch v1");
    assert_eq!(serve(&home, "test", "/logo%20file.svg").2, b"<svg/>");
    assert!(!check_in_once(&cfg).unwrap().reload, "no change means no reload");

    std::fs::write(content.join("index.html"), "lunch v2").unwrap();
    assert_eq!(admin(port, "push", serde_json::json!({"host": "*"})), 200);
    assert!(check_in_once(&cfg).unwrap().reload);
    assert_eq!(page(&home), "lunch v2");

    assert_eq!(admin(port, "rollback", serde_json::json!({"host": "grill-menu-1"})), 200);
    assert!(check_in_once(&cfg).unwrap().reload);
    assert_eq!(page(&home), "lunch v1");

    assert_eq!(admin(port, "reload", serde_json::json!({"host": "*"})), 200);
    assert!(check_in_once(&cfg).unwrap().reload, "refresh all reaches the player");

    // display settings from the hub reach the stage, and local overrides win until reset
    let settings = serde_json::json!({"fit": "fill", "rotate": 90, "loop": false, "interval": 8});
    assert_eq!(admin(port, "edit", serde_json::json!({"host": "grill-menu-1", "settings": settings})), 200);
    assert!(check_in_once(&cfg).unwrap().reload, "a settings change reloads the screen");
    assert!(stage(&home).contains(r#""rotate":90"#) && stage(&home).contains(r#""kind":"page""#));
    std::fs::write(home.join("local.json"), r#"{"rotate":0}"#).unwrap();
    assert!(stage(&home).contains(r#""rotate":0"#) && stage(&home).contains(r#""overridden":true"#));
    std::fs::remove_file(home.join("local.json")).unwrap();

    // an emergency message reloads the screen and shows over everything, then clears
    assert_eq!(admin(port, "alert", serde_json::json!({"title": "Evacuate", "text": "Use the nearest exit.", "level": "emergency"})), 200);
    assert!(check_in_once(&cfg).unwrap().reload);
    assert!(stage(&home).contains("Evacuate"));
    assert!(!check_in_once(&cfg).unwrap().reload, "the same message doesn't reload again");
    assert_eq!(admin(port, "alert/clear", serde_json::json!({})), 200);
    assert!(check_in_once(&cfg).unwrap().reload);
    assert!(!stage(&home).contains("Evacuate"));

    // a playlist: images only, no index.html
    let specials = tmp.join("hub/content/blue-spruce/specials");
    // Failed extraction folders are never rollback candidates or retention slots.
    for n in 0..5 {
        std::fs::create_dir_all(home.join("releases").join(format!("junk-{n}.partial"))).unwrap();
    }
    std::fs::create_dir_all(&specials).unwrap();
    std::fs::write(specials.join("02-pie.png"), "pie").unwrap();
    std::fs::write(specials.join("01-soup.jpg"), "soup").unwrap();
    assert_eq!(admin(port, "push", serde_json::json!({"host": "grill-menu-1", "content": "blue-spruce/specials"})), 200);
    assert!(check_in_once(&cfg).unwrap().reload);
    assert!(stage(&home).contains(r#""files":["01-soup.jpg","02-pie.png"]"#) && stage(&home).contains(r#""kind":"playlist""#));
    std::fs::write(specials.join("03-hello.slide"), r#"{"title":"Hi"}"#).unwrap();
    std::fs::write(specials.join("playlist.json"), r#"{"items":[{"file":"03-hello.slide","seconds":5},{"file":"02-pie.png"}]}"#).unwrap();
    assert_eq!(admin(port, "push", serde_json::json!({"host": "grill-menu-1"})), 200);
    assert!(check_in_once(&cfg).unwrap().reload);
    let m = stage(&home);
    let (a, b, c) = (m.find(r#""file":"03-hello.slide""#).unwrap(), m.find(r#""file":"02-pie.png""#).unwrap(), m.find(r#""file":"01-soup.jpg""#).unwrap());
    assert!(a < b && b < c, "playlist.json sets the order, other items follow");
    assert!(m.contains(r#""kind":"slide""#) && m.contains(r#""seconds":5"#) && m.contains(r#""title":"Hi""#));
    for _ in 0..2 {
        assert_eq!(admin(port, "rollback", serde_json::json!({"host": "grill-menu-1"})), 200);
        assert!(check_in_once(&cfg).unwrap().reload);
    }

    // path tricks never leave the release folder
    assert_eq!(serve(&home, "test", "/../state.json").0, 403);
    assert_eq!(serve(&home, "test", "/%2e%2e/state.json").0, 403);
    assert_eq!(serve(&home, "test", "/C:/Windows/win.ini").0, 403);
    assert_eq!(serve(&home, "test", "/%2Fetc%2Fpasswd").0, 403, "encoded leading slash");
    assert_eq!(serve(&home, "test", "/%5CWindows%5Cwin.ini").0, 403, "encoded leading backslash");
    assert_eq!(serve(&home, "test", "/a//b").0, 403);

    // hub down: check-in fails, screen keeps the last good release
    drop(_hub);
    std::thread::sleep(Duration::from_millis(300));
    assert!(check_in_once(&cfg).is_err());
    assert_eq!(page(&home), "lunch v1");
    assert!(current(&home).is_some());

    // The runtime polls controls separately from its download worker. A stalled transfer must
    // neither prevent a later alert/clear nor stop a local schedule from clearing its assignment.
    use std::io::{Read, Write};
    use std::sync::{Arc, Mutex, mpsc};
    let listener = std::net::TcpListener::bind("127.0.0.1:0").unwrap();
    let mut cfg = cfg;
    cfg.server = format!("http://{}", listener.local_addr().unwrap());
    let cfg = Arc::new(cfg);
    let last_good = current(&home).unwrap();
    let wanted = Arc::new(Mutex::new(serde_json::json!({
        "release": "slow-bbbbbbbbbbbb", "schedule": [], "settings": settings,
        "reload": 1, "shot": 0, "alert": null
    })));
    let server_want = wanted.clone();
    let (started, blocked) = mpsc::channel();
    let (finish, finishing) = mpsc::channel();
    let server = std::thread::spawn(move || {
        let mut finishing = Some(finishing);
        let mut transfer = None;
        for _ in 0..4 {
            let (mut conn, _) = listener.accept().unwrap();
            let mut bytes = [0; 8192];
            let n = conn.read(&mut bytes).unwrap();
            if String::from_utf8_lossy(&bytes[..n]).starts_with("GET ") {
                let wait = finishing.take().unwrap();
                let started = started.clone();
                transfer = Some(std::thread::spawn(move || {
                    conn.write_all(b"HTTP/1.1 200 OK\r\nContent-Length: 22\r\nConnection: close\r\n\r\n").unwrap();
                    started.send(()).unwrap();
                    wait.recv().unwrap();
                    // Valid empty ZIP fails the showability check after creating .partial.
                    conn.write_all(b"PK\x05\x06\x00\x00\x00\x00\x00\x00\x00\x00\x00\x00\x00\x00\x00\x00\x00\x00\x00\x00").unwrap();
                }));
            } else {
                let body = server_want.lock().unwrap().to_string();
                write!(conn, "HTTP/1.1 200 OK\r\nContent-Type: application/json\r\nContent-Length: {}\r\nConnection: close\r\n\r\n{}", body.len(), body).unwrap();
            }
        }
        transfer.unwrap().join().unwrap();
    });
    let transfer_cfg = cfg.clone();
    let transfer = std::thread::spawn(move || check_in_once(&transfer_cfg));
    blocked.recv_timeout(Duration::from_secs(5)).unwrap();
    wanted.lock().unwrap()["alert"] = serde_json::json!({"id": "slow-alert", "title": "Transfer alert"});
    wanted.lock().unwrap()["settings"]["rotate"] = serde_json::json!(180);
    wanted.lock().unwrap()["reload"] = serde_json::json!(2);
    let start = std::time::Instant::now();
    assert!(kestrel_player::check_in_controls(&cfg).unwrap().0.reload);
    assert!(start.elapsed() < Duration::from_secs(2), "controls do not wait for the slow download");
    assert!(stage(&home).contains("Transfer alert") && stage(&home).contains(r#""rotate":180"#));
    assert_eq!(page(&home), "lunch v1", "failed new assignment preserves last good playback");
    // An installed local slot still operates while the main release is being transferred.
    use chrono::Datelike;
    let mut state: serde_json::Value = serde_json::from_slice(&std::fs::read(home.join("state.json")).unwrap()).unwrap();
    let scheduled = std::fs::read_dir(home.join("releases")).unwrap().flatten()
        .find(|e| e.path().join("01-soup.jpg").is_file()).unwrap().file_name().to_string_lossy().into_owned();
    state["schedule"] = serde_json::json!([{"days": [chrono::Local::now().weekday().num_days_from_monday()], "start": "00:00", "end": "00:00", "release": scheduled}]);
    state["release"] = serde_json::Value::Null;
    std::fs::write(home.join("state.json"), state.to_string()).unwrap();
    assert!(kestrel_player::apply_schedule(&home), "local slot selects installed content during transfer");
    assert_eq!(current(&home).as_deref(), Some(scheduled.as_str()));
    state["schedule"] = serde_json::json!([]);
    std::fs::write(home.join("state.json"), state.to_string()).unwrap();
    assert!(kestrel_player::apply_schedule(&home));
    assert!(current(&home).is_none(), "no assignment shows waiting");
    assert!(stage(&home).contains(r#""kind":"none""#));
    std::fs::write(home.join("current"), &last_good).unwrap();
    wanted.lock().unwrap()["alert"] = serde_json::Value::Null;
    assert!(kestrel_player::check_in_controls(&cfg).unwrap().0.reload);
    assert!(!stage(&home).contains("Transfer alert"));
    finish.send(()).unwrap();
    assert!(transfer.join().unwrap().is_err());
    server.join().unwrap();
    assert_eq!(page(&home), "lunch v1");
    assert!(!home.join("releases/slow-bbbbbbbbbbbb.download").exists());
    assert!(!home.join("releases/slow-bbbbbbbbbbbb.partial").exists());

    let _ = std::fs::remove_dir_all(&tmp);
}

#[test]
fn schedule_picks_the_right_slot() {
    use kestrel_player::pick;
    let r = |n: &str| format!("{n}-aaaaaaaaaaaa");
    let schedule = serde_json::json!([
        {"days": [0, 1, 2, 3, 4], "start": "06:00", "end": "11:00", "release": r("breakfast")},
        {"days": [4, 5], "start": "22:00", "end": "02:00", "release": r("late")},
    ]);
    let main = r("lunch");
    let all = |_: &str| true;
    let at = |day, t| pick(&schedule, Some(&main), day, t, &all);
    assert_eq!(at(0, "06:00"), Some(r("breakfast")), "start is inclusive");
    assert_eq!(at(0, "10:59"), Some(r("breakfast")));
    assert_eq!(at(0, "11:00"), Some(main.clone()), "end is exclusive");
    assert_eq!(at(5, "08:00"), Some(main.clone()), "breakfast is weekdays only");
    assert_eq!(at(4, "23:30"), Some(r("late")), "overnight slot on its start day");
    assert_eq!(at(5, "01:30"), Some(r("late")), "overnight slot runs past midnight");
    assert_eq!(at(0, "01:30"), Some(main.clone()), "Sunday night has no late slot");
    let missing = |x: &str| x != r("breakfast");
    assert_eq!(pick(&schedule, Some(&main), 0, "07:00", &missing), Some(main.clone()), "never switch to a release that isn't downloaded");
}

#[test]
fn slide_assets_do_not_become_automatic_slides() {
    let dir = std::env::temp_dir().join(format!("kestrel-media-test-{}", std::process::id()));
    std::fs::create_dir_all(dir.join("assets/first")).unwrap();
    std::fs::create_dir_all(dir.join("assets/second")).unwrap();
    std::fs::write(dir.join("legacy.slide"), r#"{"title":"Legacy","logo":"logo.png"}"#).unwrap();
    std::fs::write(dir.join("logo.png"), "legacy").unwrap();
    std::fs::write(dir.join("first.slide"), r#"{"title":"First","logo":"assets/first/logo.png"}"#).unwrap();
    std::fs::write(dir.join("second.slide"), r#"{"title":"Second","logo":"assets/second/logo.png"}"#).unwrap();
    std::fs::write(dir.join("assets/first/logo.png"), "first").unwrap();
    std::fs::write(dir.join("assets/second/logo.png"), "second").unwrap();
    let files: Vec<_> = kestrel_player::items(&dir).into_iter().map(|item| item["file"].as_str().unwrap().to_string()).collect();
    assert_eq!(files, ["first.slide", "legacy.slide", "second.slide"]);
    std::fs::write(dir.join("playlist.json"), r#"{"items":[{"file":"logo.png"},{"file":"legacy.slide"}]}"#).unwrap();
    assert_eq!(kestrel_player::items(&dir)[0]["file"], "logo.png", "explicit standalone images remain playable");
    std::fs::remove_dir_all(dir).unwrap();
}

#[test]
fn loopback_media_streams_ranges() {
    let home = std::env::temp_dir().join(format!("kestrel-range-test-{}", std::process::id()));
    let release = home.join("releases/video-aaaaaaaaaaaa");
    std::fs::create_dir_all(&release).unwrap();
    std::fs::write(home.join("current"), "video-aaaaaaaaaaaa").unwrap();
    let bytes: Vec<u8> = (0..131_073).map(|n| (n % 251) as u8).collect();
    std::fs::write(release.join("movie+.mp4"), &bytes).unwrap();
    std::fs::write(release.join("empty.mp4"), []).unwrap();
    std::fs::write(release.join("index.html"), "<!doctype html><head></head><button>Play</button>").unwrap();
    let port = kestrel_player::serve_pages(home.clone(), "range-test".into()).unwrap();
    let client = reqwest::blocking::Client::new();
    let url = format!("http://127.0.0.1:{port}/movie%2B.mp4");
    let full = client.get(&url).send().unwrap();
    assert_eq!(full.status(), 200);
    assert_eq!(full.headers()["accept-ranges"], "bytes");
    assert_eq!(full.bytes().unwrap().as_ref(), bytes.as_slice());
    for (range, start, end) in [("bytes=10-19", 10, 19), ("bytes=131070-", 131070, 131072), ("bytes=-3", 131070, 131072), ("bytes=131070-999999", 131070, 131072)] {
        let response = client.get(&url).header("Range", range).send().unwrap();
        assert_eq!(response.status(), 206);
        assert_eq!(response.headers()["content-range"], format!("bytes {start}-{end}/131073"));
        assert_eq!(response.bytes().unwrap().as_ref(), &bytes[start..=end]);
    }
    for range in ["bytes=131073-", "bytes=20-10", "bytes=-0"] {
        let response = client.get(&url).header("Range", range).send().unwrap();
        assert_eq!(response.status(), 416);
        assert_eq!(response.headers()["content-range"], "bytes */131073");
        assert!(response.bytes().unwrap().is_empty());
    }
    let head = client.head(&url).header("Range", "bytes=10-19").send().unwrap();
    assert_eq!(head.status(), 200, "HEAD ignores Range");
    assert_eq!(head.headers()["content-length"], "131073");
    assert!(head.bytes().unwrap().is_empty());
    let empty = client.get(format!("http://127.0.0.1:{port}/empty.mp4")).header("Range", "bytes=0-").send().unwrap();
    assert_eq!(empty.status(), 416);
    assert_eq!(empty.headers()["content-range"], "bytes */0");
    assert_eq!(client.get(&url).header("Range", "bytes=0-1,3-4").send().unwrap().status(), 200);
    assert_eq!(client.get(format!("http://127.0.0.1:{port}/%2e%2e%5cstate.json")).send().unwrap().status(), 403);
    let html = client.get(format!("http://127.0.0.1:{port}/index.html")).send().unwrap().text().unwrap();
    assert!(html.contains("parent.postMessage") && html.contains("<button>Play</button>"), "HTML retains controls and the key helper");
    let stage = String::from_utf8(kestrel_player::serve(&home, "range-test", "/__kestrel").2).unwrap();
    assert!(stage.contains("M.base || M.pages || '/'"), "native playlists use the streaming origin");
    std::fs::remove_dir_all(home).unwrap();
}
