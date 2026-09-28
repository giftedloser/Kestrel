//! End-to-end check: the real Python hub and the real player sync code, over HTTP on this machine.
//! Run: cargo test
use crosswind_player::{check_in_once, current, serve, Config};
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
    String::from_utf8(serve(home, "grill-menu-1", "/__crosswind").2).unwrap()
}

#[test]
fn push_update_rollback_reload() {
    let tmp = std::env::temp_dir().join(format!("crosswind-player-test-{}", std::process::id()));
    let _ = std::fs::remove_dir_all(&tmp);
    let content = tmp.join("hub/content/harbor-grill/lunch");
    std::fs::create_dir_all(&content).unwrap();
    std::fs::write(content.join("index.html"), "lunch v1").unwrap();
    std::fs::write(content.join("logo file.svg"), "<svg/>").unwrap();

    let port = std::net::TcpListener::bind("127.0.0.1:0").unwrap().local_addr().unwrap().port();
    // The hub built into the admin app: CROSSWIND_HUB_EXE, or the admin's debug build.
    let exe = std::env::var("CROSSWIND_HUB_EXE").map(std::path::PathBuf::from).unwrap_or_else(|_| {
        Path::new(env!("CARGO_MANIFEST_DIR")).join("../admin/src-tauri/target/debug").join(if cfg!(windows) { "crosswind-admin.exe" } else { "crosswind-admin" })
    });
    let mut cmd = Command::new(&exe);
    cmd.arg("--hub").arg(tmp.join("hub"));
    let _hub = Hub(
        cmd
            .env("CROSSWIND_DATA", tmp.join("hub"))
            .env("CROSSWIND_PASSWORD", "pw")
            .env("CROSSWIND_TOKEN", "tok")
            .env("CROSSWIND_PORT", port.to_string())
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
    std::env::set_var("CROSSWIND_ENV_FILE", tmp.join("none.env"));
    std::env::set_var("CROSSWIND_SERVER", format!("http://127.0.0.1:{port}"));
    std::env::set_var("CROSSWIND_TOKEN", "tok");
    std::env::set_var("CROSSWIND_HOME", &home);
    std::env::set_var("CROSSWIND_HOST", "grill-menu-1");
    let cfg = Config::load(&home).unwrap();

    assert!(!check_in_once(&cfg).unwrap().reload, "nothing assigned yet");
    assert!(stage(&home).contains(r#""kind":"none""#), "unassigned screen shows the waiting page");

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

    let _ = std::fs::remove_dir_all(&tmp);
}

#[test]
fn schedule_picks_the_right_slot() {
    use crosswind_player::pick;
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
