//! Kestrel player: a fullscreen window that shows whatever the hub last pushed to this screen.
//!
//! The screen never depends on the hub being up. Content is only swapped after a full, checked
//! download, and the window always serves the last good release from local disk.
//! Press O on the screen for the options panel (status, display, wifi, hub connection).
use serde_json::{json, Value};
use std::fs;
use std::io::Read;
use std::path::{Path, PathBuf};
use std::sync::{mpsc, Arc, Mutex};
use std::time::{Duration, Instant};

const KEEP: usize = 3; // current release plus two older ones on disk
const VERSION: &str = env!("CARGO_PKG_VERSION");
// .slide and .link are small JSON files: a built-in message slide, and a web page shown by address.
const MEDIA: [&str; 11] = ["png", "jpg", "jpeg", "gif", "webp", "avif", "svg", "mp4", "webm", "slide", "link"];

pub fn default_home() -> PathBuf {
    if let Ok(h) = std::env::var("KESTREL_HOME") {
        return PathBuf::from(h);
    }
    if cfg!(windows) {
        PathBuf::from(std::env::var("LOCALAPPDATA").unwrap_or_else(|_| ".".into())).join("Kestrel")
    } else {
        PathBuf::from("/opt/kestrel")
    }
}

fn valid_host(h: &str) -> bool {
    !h.is_empty() && h.len() <= 63 && h != "localhost" && h.chars().all(|c| c.is_ascii_alphanumeric() || "._-".contains(c))
}

/// This screen's name at the hub: KESTREL_HOST, then the name saved from the options panel, then the
/// computer's hostname. Devices with no usable hostname (Android and Fire TV) get a generated name, kept in the home folder.
pub fn hostname(home: &Path) -> String {
    let saved = read_json(&home.join("config.json"))["host"].as_str().map(str::to_string);
    if let Some(h) = std::env::var("KESTREL_HOST").ok().or(saved).or_else(|| std::env::var("COMPUTERNAME").ok())
        .or_else(|| fs::read_to_string("/etc/hostname").ok()).map(|h| h.trim().to_string()).filter(|h| valid_host(h))
    {
        return h;
    }
    let file = home.join("host.txt");
    if let Some(h) = fs::read_to_string(&file).ok().map(|h| h.trim().to_string()).filter(|h| valid_host(h)) {
        return h;
    }
    let nanos = std::time::SystemTime::now().duration_since(std::time::UNIX_EPOCH).map(|d| d.subsec_nanos()).unwrap_or(0);
    let h = format!("screen-{:06x}", (nanos ^ std::process::id()) & 0xff_ffff);
    let _ = fs::create_dir_all(home);
    let _ = fs::write(file, &h);
    h
}

pub struct Config {
    pub server: String,
    pub token: String,
    /// True when token is this screen's own, issued by the hub at pairing, rather than the shared one.
    pub own_token: bool,
    pub ca: String,
    pub home: PathBuf,
    pub host: String,
    pub interval: u64,
    client: reqwest::blocking::Client,
}

impl Config {
    /// Settings come from KESTREL_* env vars, then <home>/config.json (saved from the options
    /// panel), then /etc/kestrel/agent.env (written by install-player.sh).
    pub fn load(home: &Path) -> Result<Self, String> {
        let env_file = fs::read_to_string(std::env::var("KESTREL_ENV_FILE").unwrap_or_else(|_| "/etc/kestrel/agent.env".into())).unwrap_or_default();
        let saved = read_connection(home)?;
        let get = |k: &str, j: &str| {
            std::env::var(k)
                .ok()
                .or_else(|| saved[j].as_str().map(str::to_string))
                .or_else(|| env_file.lines().find_map(|l| l.trim().strip_prefix(&format!("{k}=")).map(str::to_string)))
                .map(|v| v.trim().to_string())
                .filter(|v| !v.is_empty())
        };
        let ca = get("KESTREL_CA", "ca").unwrap_or_default();
        let server = get("KESTREL_SERVER", "server").ok_or("No hub address yet. Press O to connect this screen.")?.trim_end_matches('/').to_string();
        let mut builder = reqwest::blocking::Client::builder().timeout(Duration::from_secs(20)).no_proxy();
        if !ca.is_empty() {
            let pem = ca_pem(home, &server, &ca)?;
            builder = builder.add_root_certificate(reqwest::Certificate::from_pem(&pem).map_err(|e| format!("That certificate file isn't valid: {e}"))?);
        }
        Ok(Config {
            server,
            // This screen's own token, once the hub has issued one, comes before the shared token.
            own_token: saved["player_token"].as_str().is_some_and(|t| !t.trim().is_empty()),
            token: saved["player_token"].as_str().map(|t| t.trim().to_string()).filter(|t| !t.is_empty())
                .or_else(|| get("KESTREL_TOKEN", "token")).ok_or("No player token yet. Press O to connect this screen.")?,
            ca,
            home: home.to_path_buf(),
            host: hostname(home),
            interval: get("KESTREL_INTERVAL", "interval").and_then(|v| v.parse().ok()).unwrap_or(30),
            client: builder.build().map_err(|e| e.to_string())?,
        })
    }
}

/// A certificate fingerprint typed in place of a CA file: hex digits, with or without colons or spaces,
/// optionally after "sha256:". At least the first 32 of its 64 digits, as shown in Kestrel Admin.
pub fn as_fingerprint(value: &str) -> Option<String> {
    let value = value.trim();
    let value = value.get(..7).filter(|p| p.eq_ignore_ascii_case("sha256:")).map_or(value, |_| &value[7..]);
    let hex: String = value.chars().filter(|c| !matches!(c, ':' | ' ' | '-')).collect();
    ((32..=64).contains(&hex.len()) && hex.chars().all(|c| c.is_ascii_hexdigit())).then(|| hex.to_uppercase())
}

/// The DER bytes of a PEM file that holds exactly one certificate and nothing else that could be trusted.
fn single_cert_der(pem: &[u8]) -> Option<Vec<u8>> {
    use base64::Engine;
    let text = std::str::from_utf8(pem).ok()?;
    if text.matches("-----BEGIN").count() != 1 { return None }
    let body = text.split("-----BEGIN CERTIFICATE-----").nth(1)?.split("-----END CERTIFICATE-----").next()?;
    base64::engine::general_purpose::STANDARD.decode(body.chars().filter(|c| !c.is_whitespace()).collect::<String>()).ok()
}

/// The SHA-256 fingerprint of a PEM file's one certificate, as uppercase hex. None for anything else.
pub fn pem_fingerprint(pem: &[u8]) -> Option<String> {
    use sha2::Digest;
    Some(sha2::Sha256::digest(single_cert_der(pem)?).iter().map(|b| format!("{b:02X}")).collect())
}

/// A certificate's DER bytes as PEM, so only the checked certificate is ever saved or trusted.
fn der_to_pem(der: &[u8]) -> Vec<u8> {
    use base64::Engine;
    let b64 = base64::engine::general_purpose::STANDARD.encode(der);
    let lines: Vec<&str> = b64.as_bytes().chunks(64).map(|c| std::str::from_utf8(c).unwrap_or_default()).collect();
    format!("-----BEGIN CERTIFICATE-----\n{}\n-----END CERTIFICATE-----\n", lines.join("\n")).into_bytes()
}

/// The CA certificate this screen trusts for its hub. A file path is read as it is. A fingerprint fetches
/// the hub's CA once from /kestrel-ca.pem, keeps it only if it matches, and saves it as hub-ca.pem.
fn ca_pem(home: &Path, server: &str, ca: &str) -> Result<Vec<u8>, String> {
    let Some(expected) = as_fingerprint(ca) else {
        return fs::read(ca).map_err(|e| format!("Can't read the certificate file {ca}: {e}"));
    };
    let matches = |pem: &[u8]| pem_fingerprint(pem).is_some_and(|f| f.starts_with(&expected));
    let saved = home.join("hub-ca.pem");
    if let Ok(pem) = fs::read(&saved) {
        if matches(&pem) { return Ok(pem) }
    }
    // The download can't be trusted yet; the fingerprint check is what makes it safe.
    let pem = reqwest::blocking::Client::builder().danger_accept_invalid_certs(true).no_proxy().timeout(Duration::from_secs(10)).build()
        .and_then(|c| c.get(format!("{server}/kestrel-ca.pem")).send())
        .and_then(|r| r.error_for_status())
        .and_then(|r| r.bytes())
        .map_err(|e| format!("Couldn't get the hub's certificate to check its fingerprint. {}", plain_error(&e)))?
        .to_vec();
    if !matches(&pem) {
        return Err("The hub's certificate doesn't match that fingerprint. Check it in Kestrel Admin, under Settings.".into());
    }
    // Only the one certificate that was checked, re-encoded, never anything else the reply carried.
    let pem = der_to_pem(&single_cert_der(&pem).ok_or("The hub sent more than its certificate.")?);
    fs::create_dir_all(home).map_err(|e| e.to_string())?;
    write_saved_settings(&saved, &String::from_utf8_lossy(&pem)).map_err(|e| e.to_string())?;
    Ok(pem)
}

fn valid_release(rid: &str) -> bool {
    let Some((name, hash)) = rid.rsplit_once('-') else { return false };
    !name.is_empty()
        && name.chars().all(|c| c.is_ascii_alphanumeric() || "._-".contains(c))
        && hash.len() == 12
        && hash.chars().all(|c| c.is_ascii_digit() || ('a'..='f').contains(&c))
}

// A screen loses power without warning, so a write only counts once it's on disk, including the renamed directory entry.
fn sync_parent(path: &Path) -> std::io::Result<()> {
    #[cfg(unix)]
    if let Some(parent) = path.parent() {
        fs::File::open(parent)?.sync_all()?;
    }
    #[cfg(not(unix))]
    let _ = path;
    Ok(())
}

fn write_saved_settings(path: &Path, text: &str) -> std::io::Result<()> {
    use std::io::Write;
    let tmp = path.with_extension("tmp");
    let mut file = fs::File::create(&tmp)?;
    file.write_all(text.as_bytes())?;
    file.sync_all()?;
    drop(file);
    fs::rename(tmp, path)?;
    sync_parent(path)
}

const DISK_FULL: &str = "This screen's disk is full, so it can't download new content.";

fn io_error(e: std::io::Error) -> String {
    if e.kind() == std::io::ErrorKind::StorageFull { DISK_FULL.into() } else { e.to_string() }
}

/// What went wrong reaching the hub, in words someone standing at the screen can act on.
fn plain_error(e: &reqwest::Error) -> String {
    let detail = format!("{e:?}");
    if detail.contains("UnknownIssuer") || detail.contains("InvalidCertificate") || detail.contains("certificate") {
        "This screen doesn't trust the hub's certificate. Press O, open Hub, and enter the fingerprint from Kestrel Admin.".into()
    } else if e.is_timeout() {
        "The hub took too long to answer.".into()
    } else if e.is_connect() {
        "Can't reach the hub. Check that it's on, and that this screen is on the same network.".into()
    } else {
        e.status().map_or_else(|| format!("Can't reach the hub: {e}"), |s| format!("The hub answered with an error ({}).", s.as_u16()))
    }
}

fn read_json(path: &Path) -> Value {
    fs::read_to_string(path).ok().and_then(|s| serde_json::from_str(&s).ok()).unwrap_or(json!({}))
}

/// True once this screen has been given a hub, whether or not it can reach it.
fn has_hub(home: &Path) -> bool {
    std::env::var("KESTREL_SERVER").is_ok_and(|v| !v.trim().is_empty())
        || read_connection(home).is_ok_and(|c| c["server"].as_str().is_some_and(|v| !v.trim().is_empty()))
        || fs::read_to_string(std::env::var("KESTREL_ENV_FILE").unwrap_or_else(|_| "/etc/kestrel/agent.env".into()))
            .is_ok_and(|t| t.lines().any(|l| l.trim().strip_prefix("KESTREL_SERVER=").is_some_and(|v| !v.trim().is_empty())))
}

// Connection settings must not silently become empty when a read or parse fails.
fn read_connection(home: &Path) -> Result<Value, String> {
    read_saved_object(&home.join("config.json"), "hub settings")
}

fn read_saved_object(path: &Path, label: &str) -> Result<Value, String> {
    let text = match fs::read_to_string(path) {
        Ok(text) => text,
        Err(e) if e.kind() == std::io::ErrorKind::NotFound => return Ok(json!({})),
        Err(e) => return Err(format!("Can't read saved {label}: {e}")),
    };
    let saved: Value = serde_json::from_str(&text)
        .map_err(|e| format!("Saved {label} aren't valid JSON: {e}"))?;
    if !saved.is_object() {
        return Err(format!("Saved {label} must be a JSON object."));
    }
    Ok(saved)
}

/// The release the screen should show right now, if any.
pub fn current(home: &Path) -> Option<String> {
    fs::read_to_string(home.join("current")).ok().map(|s| s.trim().to_string()).filter(|r| valid_release(r))
}

fn default_settings() -> Value {
    json!({ "fit": "fit", "rotate": 0, "loop": true, "interval": 10, "resolution": "1920x1080", "zoom": 100 })
}

/// Hub settings, with anything changed from the options panel on top.
pub fn effective_settings(home: &Path) -> (Value, bool) {
    let (settings, overridden, _) = settings_with_error(home);
    (settings, overridden)
}

fn settings_with_error(home: &Path) -> (Value, bool, Option<String>) {
    let mut s = default_settings();
    for (k, v) in read_json(&home.join("state.json"))["settings"].as_object().into_iter().flatten() {
        s[k] = v.clone();
    }
    let (local, error) = match read_saved_object(&home.join("local.json"), "display settings") {
        Ok(local) => (local, None),
        Err(e) => (json!({}), Some(e)),
    };
    let overridden = local.as_object().is_some_and(|o| !o.is_empty());
    for (k, v) in local.as_object().into_iter().flatten() {
        s[k] = v.clone();
    }
    (s, overridden, error)
}

/// What Windows needs from a screen that runs for months.
#[cfg(windows)]
mod windows_api {
    #[link(name = "kernel32")]
    extern "system" {
        fn SetThreadExecutionState(flags: u32) -> u32;
        fn GetTickCount64() -> u64;
    }
    /// Keeps the display and the PC awake for as long as the calling thread lives.
    pub fn stay_awake() {
        const CONTINUOUS: u32 = 0x8000_0000;
        const SYSTEM: u32 = 1;
        const DISPLAY: u32 = 2;
        // SAFETY: takes flags by value and touches no memory of ours.
        unsafe { SetThreadExecutionState(CONTINUOUS | SYSTEM | DISPLAY) };
    }
    pub fn seconds_up() -> f64 {
        // SAFETY: takes nothing and returns a number.
        unsafe { GetTickCount64() as f64 / 1000.0 }
    }
}

fn uptime() -> f64 {
    #[cfg(windows)]
    return windows_api::seconds_up();
    #[cfg(not(windows))]
    fs::read_to_string("/proc/uptime").ok().and_then(|s| s.split_whitespace().next()?.parse().ok()).unwrap_or(0.0)
}

fn install(cfg: &Config, rid: &str) -> Result<(), String> {
    let releases = cfg.home.join("releases");
    fs::create_dir_all(&releases).map_err(|e| e.to_string())?;
    let dest = releases.join(rid);
    if !dest.is_dir() {
        let download = releases.join(format!("{rid}.download"));
        let tmp = releases.join(format!("{rid}.partial"));
        let result = (|| {
            let mut res = cfg
                .client
                .get(format!("{}/releases/{rid}.zip", cfg.server))
                .header("X-Kestrel-Token", &cfg.token)
                // Big playlists over busy Wi-Fi take a while; the client's 20s limit is for check-ins.
                .timeout(Duration::from_secs(1800))
                .send()
                .and_then(|r| r.error_for_status())
                .map_err(|e| plain_error(&e))?;
            // Download to disk, not memory: a video playlist can be bigger than a Fire TV Stick's free RAM.
            let mut file = fs::File::create(&download).map_err(io_error)?;
            std::io::copy(&mut res, &mut file).map_err(io_error)?;
            drop(file);
            let opened = fs::File::open(&download).map_err(|e| e.to_string());
            let mut zip = opened.and_then(|f| zip::ZipArchive::new(f).map_err(|e| e.to_string()))?;
            let _ = fs::remove_dir_all(&tmp);
            fs::create_dir_all(&tmp).map_err(|e| e.to_string())?;
            for i in 0..zip.len() {
                let mut f = zip.by_index(i).map_err(|e| e.to_string())?;
                let rel = f.enclosed_name().ok_or_else(|| format!("unsafe path in release: {}", f.name().map(|n| n.into_owned()).unwrap_or_default()))?;
                let out = tmp.join(rel);
                if f.is_dir() {
                    fs::create_dir_all(&out).map_err(|e| e.to_string())?;
                    continue;
                }
                if let Some(parent) = out.parent() {
                    fs::create_dir_all(parent).map_err(|e| e.to_string())?;
                }
                let mut written = fs::File::create(&out).map_err(io_error)?;
                std::io::copy(&mut f, &mut written).map_err(io_error)?;
                written.sync_all().map_err(io_error)?;
            }
            drop(zip);
            let _ = fs::remove_file(&download);
            if kind(&tmp) == "none" {
                return Err(format!("release {rid} has nothing to show"));
            }
            let _ = fs::remove_dir_all(&dest);
            fs::rename(&tmp, &dest).map_err(io_error)?;
            sync_parent(&dest).map_err(io_error)
        })();
        let _ = fs::remove_file(&download);
        let _ = fs::remove_dir_all(&tmp);
        result?;
    }
    Ok(())
}

/// Releases already unpacked on this screen.
fn installed(home: &Path) -> Vec<String> {
    let mut v: Vec<String> = fs::read_dir(home.join("releases"))
        .into_iter()
        .flatten()
        .flatten()
        .filter(|e| e.path().is_dir())
        .map(|e| e.file_name().to_string_lossy().into_owned())
        .filter(|n| valid_release(n))
        .collect();
    v.sort();
    v
}

/// Removes old releases, never one the screen shows now or on its schedule.
fn prune(home: &Path, keep: &[String], spare: usize) {
    let Ok(entries) = fs::read_dir(home.join("releases")) else { return };
    let mut old: Vec<_> = entries
        .flatten()
        .filter(|e| e.path().is_dir() && valid_release(&e.file_name().to_string_lossy()) && !keep.iter().any(|k| e.file_name() == k.as_str()))
        .filter_map(|e| Some((e.metadata().ok()?.modified().ok()?, e.path())))
        .collect();
    old.sort_by_key(|e| std::cmp::Reverse(e.0));
    for (_, path) in old.into_iter().skip(spare) {
        let _ = fs::remove_dir_all(path);
    }
}

/// Clears downloads cut off by a restart. They'd never be finished, and a video can take up a lot of a small disk.
fn clear_leftovers(home: &Path) {
    for path in fs::read_dir(home.join("releases")).into_iter().flatten().flatten().map(|e| e.path()) {
        match path.extension().and_then(|x| x.to_str()) {
            Some("download") => { let _ = fs::remove_file(path); }
            Some("partial") => { let _ = fs::remove_dir_all(path); }
            _ => {}
        }
    }
}

/// Which release should be on screen for this day (0 is Monday) and time ("HH:MM").
/// The first schedule slot that matches wins; outside every slot the screen shows its main content.
/// A slot whose end is before its start runs overnight, counted from the day it starts.
pub fn pick(schedule: &Value, main: Option<&str>, day: i64, hhmm: &str, have: &dyn Fn(&str) -> bool) -> Option<String> {
    for slot in schedule.as_array().into_iter().flatten() {
        let (Some(start), Some(end), Some(rid)) = (slot["start"].as_str(), slot["end"].as_str(), slot["release"].as_str()) else { continue };
        let on = |d: i64| slot["days"].as_array().is_some_and(|ds| ds.iter().any(|x| x.as_i64() == Some(d)));
        let hit = if start < end {
            on(day) && hhmm >= start && hhmm < end
        } else {
            (on(day) && hhmm >= start) || (on((day + 6) % 7) && hhmm < end)
        };
        if hit && valid_release(rid) && have(rid) {
            return Some(rid.to_string());
        }
    }
    main.filter(|r| valid_release(r) && have(r)).map(str::to_string)
}

/// Points the screen at whatever the schedule says right now. Works with no network.
/// Returns true if that changed what's on screen.
pub fn apply_schedule(home: &Path) -> bool {
    use chrono::Datelike;
    let state = read_json(&home.join("state.json"));
    let now = chrono::Local::now();
    let day = now.weekday().num_days_from_monday() as i64;
    let have = |r: &str| home.join("releases").join(r).is_dir();
    let want = pick(&state["schedule"], state["release"].as_str(), day, &now.format("%H:%M").to_string(), &have);
    match want {
        Some(rid) if current(home).as_deref() != Some(rid.as_str()) => write_saved_settings(&home.join("current"), &rid).is_ok(),
        None if pick(&state["schedule"], state["release"].as_str(), day, &now.format("%H:%M").to_string(), &|_| true).is_none() => {
            // No assignment at this time, rather than an assigned release that failed to download.
            fs::remove_file(home.join("current")).is_ok()
        }
        _ => false,
    }
}

#[derive(Debug, Default)]
pub struct Outcome {
    pub reload: bool,
    pub screenshot: bool,
    /// This screen's own token, when the hub issued one at this check-in. Save it with save_player_token.
    pub player_token: Option<String>,
}

/// Keeps the token the hub issued to this screen. From then on the screen uses it instead of the shared one.
pub fn save_player_token(home: &Path, token: &str) -> Result<(), String> {
    let mut saved = read_connection(home)?;
    saved["player_token"] = json!(token);
    fs::create_dir_all(home).map_err(|e| e.to_string())?;
    write_saved_settings(&home.join("config.json"), &saved.to_string()).map_err(|e| e.to_string())
}

/// Once a check-in with this screen's own token succeeds, the hub has confirmed it, so the shared token
/// comes out of config.json: a screen taken off the wall then gives up only its own token, which Kestrel
/// Admin can revoke. Nothing changes if the saved own token is no longer `own` (a new token was typed in
/// meanwhile). KESTREL_TOKEN in the environment is left alone. True when config.json changed.
pub fn forget_shared_token(home: &Path, own: &str) -> Result<bool, String> {
    let mut saved = read_connection(home)?;
    if own.is_empty() || saved["player_token"].as_str() != Some(own) || saved.get("token").is_none() { return Ok(false) }
    saved.as_object_mut().map(|o| o.remove("token"));
    write_saved_settings(&home.join("config.json"), &saved.to_string()).map_err(|e| e.to_string())?;
    Ok(true)
}

/// One check-in with the hub.
pub fn check_in_controls(cfg: &Config) -> Result<(Outcome, Vec<String>), String> {
    fs::create_dir_all(&cfg.home).map_err(|e| e.to_string())?;
    let mut state = read_json(&cfg.home.join("state.json"));
    let before = state.clone();
    let overridden = effective_settings(&cfg.home).1;
    let want: Value = cfg
        .client
        .post(format!("{}/api/checkin", cfg.server))
        .header("X-Kestrel-Token", &cfg.token)
        .json(&json!({ "host": cfg.host, "version": state["release"], "uptime": uptime(), "override": overridden, "player": format!("{} {VERSION}", if cfg!(target_os = "android") { "Android" } else if cfg!(windows) { "Windows" } else { "Raspberry Pi" }),
                       "have": installed(&cfg.home), "showing": current(&cfg.home), "pair": !cfg.own_token }))
        .send()
        .and_then(|r| r.error_for_status())
        .and_then(|r| r.json())
        .map_err(|e| match e.status().map(|s| s.as_u16()) {
            Some(403) => "The hub rejected this screen's token. It may have been revoked in Kestrel Admin. Press O and check the token.".to_string(),
            _ => plain_error(&e),
        })?;

    let mut changed = false;
    let needed = release_ids(&want);
    // Desired assignments and controls are saved immediately, independently of transfers.
    state["release"] = want["release"].clone();
    state["schedule"] = if want["schedule"].is_array() { want["schedule"].clone() } else { json!([]) };
    let shot = want["shot"].as_i64().unwrap_or(0);
    let screenshot = state["shot"].as_i64().is_some_and(|s| s != shot);
    state["shot"] = json!(shot);
    // An emergency message always reloads the screen, so it shows (or clears) right away.
    if state["alert"]["id"] != want["alert"]["id"] {
        changed = true;
    }
    state["alert"] = want["alert"].clone();
    // The options panel PIN from Kestrel Admin, kept so the lock holds while the hub is unreachable.
    state["options_pin"] = if want["options_pin"].is_object() { want["options_pin"].clone() } else { Value::Null };
    let first_run = state.get("reload").is_none();
    let reload = want["reload"].as_i64().unwrap_or(0);
    if !first_run && state["reload"].as_i64() != Some(reload) {
        changed = true;
    }
    state["reload"] = json!(reload);
    if !want["settings"].is_null() && state["settings"] != want["settings"] {
        changed |= !first_run; // first run: the window just opened with whatever it had
        state["settings"] = want["settings"].clone();
    }
    // Most check-ins change nothing, so they write nothing.
    if state != before {
        write_saved_settings(&cfg.home.join("state.json"), &state.to_string()).map_err(io_error)?;
    }
    changed |= apply_schedule(&cfg.home);
    let player_token = want["player_token"].as_str().filter(|t| !t.is_empty()).map(str::to_string);
    Ok((Outcome { reload: changed, screenshot, player_token }, needed))
}

fn release_ids(state: &Value) -> Vec<String> {
    let mut needed: Vec<String> = state["release"].as_str().into_iter().map(str::to_string).collect();
    needed.extend(state["schedule"].as_array().into_iter().flatten().filter_map(|s| s["release"].as_str().map(str::to_string)));
    needed.sort();
    needed.dedup();
    needed
}

fn install_needed(cfg: &Config, needed: &[String]) -> Result<(), String> {
    clear_leftovers(&cfg.home);
    let in_use = || {
        let mut keep = release_ids(&read_json(&cfg.home.join("state.json")));
        keep.extend(current(&cfg.home));
        keep
    };
    // One bad release doesn't hold back the rest. The first problem is the one reported.
    let mut problem = None;
    for rid in needed {
        let mut result = if valid_release(rid) { install(cfg, rid) } else { Err(format!("bad release id {rid:?}")) };
        if result.as_ref().is_err_and(|e| e == DISK_FULL) {
            prune(&cfg.home, &in_use(), 0); // give up the older copies kept for going back, and try once more
            result = install(cfg, rid);
        }
        if let Err(e) = result { problem.get_or_insert(e); }
    }
    prune(&cfg.home, &in_use(), KEEP - 1);
    problem.map_or(Ok(()), Err)
}

/// Synchronous sync for CLI callers and integration tests. The window polls controls separately.
pub fn check_in_once(cfg: &Config) -> Result<Outcome, String> {
    let (mut outcome, needed) = check_in_controls(cfg)?;
    if cfg.own_token {
        forget_shared_token(&cfg.home, &cfg.token)?;
    }
    if let Some(token) = &outcome.player_token {
        save_player_token(&cfg.home, token)?;
    }
    install_needed(cfg, &needed)?;
    outcome.reload |= apply_schedule(&cfg.home);
    Ok(outcome)
}

/// A small JPEG of what's on the monitor right now.
fn capture(path: &Path) -> Result<(), String> {
    let _ = fs::remove_file(path);
    #[cfg(windows)]
    let status = {
        use std::os::windows::process::CommandExt;
        let script = format!(
            "Add-Type -Name Dpi -Namespace Kestrel -MemberDefinition '[DllImport(\"user32.dll\")] public static extern bool SetProcessDPIAware();'; \
             [void][Kestrel.Dpi]::SetProcessDPIAware(); \
             Add-Type -AssemblyName System.Windows.Forms,System.Drawing; $b=[System.Windows.Forms.Screen]::PrimaryScreen.Bounds; \
             $s=New-Object System.Drawing.Bitmap $b.Width,$b.Height; $g=[System.Drawing.Graphics]::FromImage($s); \
             $g.CopyFromScreen($b.Location,[System.Drawing.Point]::Empty,$b.Size); $w=640; $h=[int]($b.Height*$w/$b.Width); \
             $t=New-Object System.Drawing.Bitmap $s,$w,$h; $t.Save('{}',[System.Drawing.Imaging.ImageFormat]::Jpeg)",
            path.display().to_string().replace('\'', "''")
        );
        std::process::Command::new("powershell")
            .args(["-NoProfile", "-NonInteractive", "-Command", &script])
            .creation_flags(0x0800_0000) // no console window
            .spawn()
            .is_ok_and(|mut child| {
                let start = Instant::now();
                loop {
                    match child.try_wait() {
                        Ok(Some(status)) => break status.success(),
                        Ok(None) if start.elapsed() < Duration::from_secs(30) => std::thread::sleep(Duration::from_millis(100)),
                        _ => { let _ = child.kill(); let _ = child.wait(); break false }
                    }
                }
            })
    };
    // Android: MainActivity.kestrelCapture copies the window and writes the file when it's ready.
    #[cfg(target_os = "android")]
    let status = MAIN_WINDOW.get().is_some_and(|w| {
        let target = path.to_string_lossy().into_owned();
        let asked = w.with_webview(move |wv| {
            wv.jni_handle().exec(move |env, activity, _| {
                let called = env.new_string(&target).map(|p| env.call_method(activity, "kestrelCapture", "(Ljava/lang/String;)V", &[jni::objects::JValue::Object(&p)]));
                if !matches!(called, Ok(Ok(_))) {
                    let _ = env.exception_clear();
                }
            })
        });
        let start = Instant::now();
        while asked.is_ok() && !path.is_file() && start.elapsed() < Duration::from_secs(5) {
            std::thread::sleep(Duration::from_millis(100));
        }
        asked.is_ok()
    });
    #[cfg(not(any(windows, target_os = "android")))]
    let status = std::process::Command::new("grim").args(["-s", "0.33", "-t", "jpeg", "-q", "70"]).arg(path).status().is_ok_and(|s| s.success());
    if status && path.is_file() {
        Ok(())
    } else {
        Err("screen capture isn't available here".into())
    }
}

/// The player window, for Android screenshots.
#[cfg(target_os = "android")]
static MAIN_WINDOW: std::sync::OnceLock<tauri::WebviewWindow> = std::sync::OnceLock::new();

/// Sends a screenshot to the hub so the admin app can show what this screen looks like.
pub fn send_screenshot(cfg: &Config) -> Result<(), String> {
    let path = cfg.home.join("screenshot.jpg");
    capture(&path)?;
    cfg.client
        .post(format!("{}/api/shot?host={}", cfg.server, cfg.host))
        .header("X-Kestrel-Token", &cfg.token)
        .header("Content-Type", "image/jpeg")
        .body(fs::read(&path).map_err(|e| e.to_string())?)
        .send()
        .and_then(|r| r.error_for_status())
        .map(|_| ())
        .map_err(|e| e.to_string())
}

/// On a Pi, sets the TV output to the chosen resolution so a 4K TV doesn't make the Pi draw 4K.
/// Windows keeps its own display settings; there the resolution only sets the page size.
fn set_output_mode(resolution: &str) {
    if cfg!(windows) || std::env::var_os("WAYLAND_DISPLAY").is_none() {
        return;
    }
    let Ok(out) = std::process::Command::new("wlr-randr").output() else { return };
    let text = String::from_utf8_lossy(&out.stdout).into_owned();
    for name in text.lines().filter(|l| !l.is_empty() && !l.starts_with(' ')).filter_map(|l| l.split_whitespace().next()) {
        let _ = std::process::Command::new("wlr-randr").args(["--output", name, "--mode", resolution]).status();
    }
}

fn kind(dir: &Path) -> &'static str {
    if dir.join("index.html").is_file() {
        "page"
    } else if !media_files(dir).is_empty() {
        "playlist"
    } else {
        "none"
    }
}

fn media_files(dir: &Path) -> Vec<String> {
    let mut v: Vec<String> = fs::read_dir(dir)
        .into_iter()
        .flatten()
        .flatten()
        .filter(|e| e.path().is_file())
        .map(|e| e.file_name().to_string_lossy().into_owned())
        .filter(|n| n.rsplit_once('.').is_some_and(|(_, ext)| MEDIA.contains(&ext.to_ascii_lowercase().as_str())))
        .collect();
    v.sort();
    let mut assets = std::collections::HashSet::new();
    for file in v.iter().filter(|file| file.to_ascii_lowercase().ends_with(".slide")) {
        let slide = read_json(&dir.join(file));
        for key in ["logo", "backgroundImage"] {
            if let Some(asset) = slide[key].as_str() { assets.insert(asset.to_string()); }
        }
    }
    let plan = read_json(&dir.join("playlist.json"));
    v.retain(|file| !assets.contains(file) || plan["items"].as_array().into_iter().flatten().any(|item| item["file"].as_str() == Some(file.as_str())));
    v
}

fn mime(path: &str) -> &'static str {
    match path.rsplit('.').next().unwrap_or("").to_ascii_lowercase().as_str() {
        "html" | "htm" => "text/html; charset=utf-8",
        "css" => "text/css",
        "slide" | "link" => "application/json",
        "js" | "mjs" => "text/javascript",
        "json" => "application/json",
        "svg" => "image/svg+xml",
        "pdf" => "application/pdf",
        "png" => "image/png",
        "jpg" | "jpeg" => "image/jpeg",
        "gif" => "image/gif",
        "webp" => "image/webp",
        "avif" => "image/avif",
        "mp4" => "video/mp4",
        "webm" => "video/webm",
        "mp3" => "audio/mpeg",
        "woff" => "font/woff",
        "woff2" => "font/woff2",
        "ttf" => "font/ttf",
        "otf" => "font/otf",
        _ => "application/octet-stream",
    }
}

fn percent_decode(s: &str) -> String {
    let b = s.as_bytes();
    let mut out = Vec::with_capacity(b.len());
    let mut i = 0;
    while i < b.len() {
        match (b[i], b.get(i + 1..i + 3).and_then(|h| u8::from_str_radix(std::str::from_utf8(h).ok()?, 16).ok())) {
            (b'%', Some(v)) => {
                out.push(v);
                i += 3;
            }
            (c, _) => {
                out.push(c);
                i += 1;
            }
        }
    }
    String::from_utf8_lossy(&out).into_owned()
}

/// A playlist in play order: playlist.json first (order and per-item seconds), then any other items by filename.
pub fn items(dir: &Path) -> Vec<Value> {
    let files = media_files(dir);
    let plan = read_json(&dir.join("playlist.json"));
    let mut order: Vec<(String, Option<i64>)> = plan["items"]
        .as_array()
        .into_iter()
        .flatten()
        .filter_map(|i| Some((i["file"].as_str()?.to_string(), i["seconds"].as_i64())))
        .filter(|(f, _)| files.contains(f))
        .collect();
    for f in &files {
        if !order.iter().any(|(o, _)| o == f) {
            order.push((f.clone(), None));
        }
    }
    order
        .into_iter()
        .map(|(file, secs)| {
            let ext = file.rsplit('.').next().unwrap_or("").to_ascii_lowercase();
            let kind = match ext.as_str() {
                "mp4" | "webm" => "video",
                "slide" => "slide",
                "link" => "link",
                _ => "image",
            };
            let mut v = json!({ "file": file, "kind": kind, "seconds": secs.filter(|s| (2..=3600).contains(s)) });
            if kind == "slide" || kind == "link" {
                v["data"] = read_json(&dir.join(&file));
            }
            v
        })
        .collect()
}

/// What the stage page needs to lay out this screen.
pub fn manifest(home: &Path, host: &str) -> Value {
    let (settings, overridden, settings_error) = settings_with_error(home);
    let state = read_json(&home.join("state.json"));
    let rid = current(home);
    let dir = rid.as_ref().map(|r| home.join("releases").join(r));
    json!({
        "host": host,
        "release": rid,
        "kind": dir.as_deref().map(kind).unwrap_or("none"),
        "files": dir.as_deref().map(media_files).unwrap_or_default(),
        "items": dir.as_deref().map(items).unwrap_or_default(),
        "alert": state["alert"],
        "settings": settings,
        "overridden": overridden,
        "settingsError": settings_error,
        "slots": state["schedule"].as_array().map_or(0, Vec::len),
        "scheduled": rid.is_some() && rid.as_deref() != state["release"].as_str(),
        "version": VERSION,
        "pin": state["options_pin"].is_object(),
        "pages": PAGE_PORT.get().map(|p| format!("http://127.0.0.1:{p}/")),
        // The running app already knows; tests and first start read the settings.
        "setup": SHARED.get().is_none_or(|sh| sh.cfg.lock().unwrap().is_none()) && !has_hub(home),
    })
}

const STAGE: &str = include_str!("stage.html");

/// Serves the stage at /__kestrel and the current release's files everywhere else.
/// Anything outside the release folder is refused.
pub fn serve(home: &Path, host: &str, url_path: &str) -> (u16, &'static str, Vec<u8>) {
    let path = url_path.split(['?', '#']).next().unwrap_or("").trim_start_matches('/');
    if path == "__kestrel" {
        let mut m = manifest(home, host);
        // Each load of the stage numbers its link requests after every earlier load's, whatever the clock does.
        if let Some(shared) = SHARED.get() {
            let mut latest = shared.link_request.lock().unwrap();
            *latest += 1_000_000;
            m["linkBase"] = json!(*latest);
        }
        let m = m.to_string().replace('<', "\\u003c"); // nothing in a name or message can end the script
        return (200, "text/html; charset=utf-8", STAGE.replace("/*MANIFEST*/null", &m).into_bytes());
    }
    let (file, decoded) = match asset_path(home, url_path) {
        Ok(asset) => asset,
        Err(status) => return (status, "text/plain", b"not found".to_vec()),
    };
    match fs::read(&file) {
        Ok(bytes) => (200, mime(&decoded), bytes),
        Err(_) => (404, "text/plain", b"not found".to_vec()),
    }
}

fn asset_path(home: &Path, url_path: &str) -> Result<(PathBuf, String), u16> {
    let path = url_path.split(['?', '#']).next().unwrap_or("").trim_start_matches('/');
    let path = if path.is_empty() { "index.html" } else { path };
    let decoded = percent_decode(path);
    // Every part must be a plain name: no empty parts (absolute paths), no "..", no drive letters.
    if decoded.split(['/', '\\']).any(|part| part.is_empty() || part == "." || part == ".." || part.contains(':')) {
        return Err(403);
    }
    let Some(rid) = current(home) else { return Err(404) };
    let root = home.join("releases").join(&rid);
    let file = root.join(&decoded);
    // Belt and braces: the resolved file must still sit inside this release.
    let inside = matches!((root.canonicalize(), file.canonicalize()), (Ok(r), Ok(f)) if f.starts_with(&r) && f.is_file());
    if !inside {
        return Err(404);
    }
    Ok((file, decoded))
}

// ---------- options panel: wifi (NetworkManager on the Pi) ----------

/// Splits one line of `nmcli -t` output, which escapes ':' inside values as '\:'.
fn nm_fields(line: &str) -> Vec<String> {
    let mut out = vec![String::new()];
    let mut chars = line.chars();
    while let Some(c) = chars.next() {
        match c {
            '\\' => out.last_mut().unwrap().extend(chars.next()),
            ':' => out.push(String::new()),
            c => out.last_mut().unwrap().push(c),
        }
    }
    out
}

fn nmcli(args: &[&str]) -> Result<String, String> {
    let out = std::process::Command::new("nmcli").args(args).output().map_err(|_| "Wifi setup here needs NetworkManager (nmcli).".to_string())?;
    if out.status.success() {
        Ok(String::from_utf8_lossy(&out.stdout).into_owned())
    } else {
        Err(String::from_utf8_lossy(&out.stderr).trim().trim_start_matches("Error: ").to_string())
    }
}

#[tauri::command]
async fn wifi_scan() -> Result<Value, String> {
    if cfg!(target_os = "android") {
        return Err("On Android TV and Fire TV, use the device's own network settings.".into());
    }
    if cfg!(windows) {
        return Err("On Windows, use the network icon in the taskbar. Exit fullscreen from Actions first.".into());
    }
    let out = nmcli(&["-t", "-f", "IN-USE,SSID,SIGNAL,SECURITY", "dev", "wifi", "list", "--rescan", "yes"])?;
    let mut nets: Vec<Value> = Vec::new();
    for f in out.lines().map(nm_fields).filter(|f| f.len() >= 4 && !f[1].is_empty()) {
        if nets.iter().any(|n| n["ssid"] == f[1].as_str()) {
            continue; // same network seen on several access points
        }
        nets.push(json!({ "active": f[0] == "*", "ssid": f[1], "signal": f[2].parse::<u8>().unwrap_or(0), "secure": !f[3].is_empty() && f[3] != "--" }));
    }
    Ok(json!(nets))
}

#[tauri::command]
async fn wifi_connect(ssid: String, password: String) -> Result<String, String> {
    if cfg!(target_os = "android") {
        return Err("On Android TV and Fire TV, use the device's own network settings.".into());
    }
    if cfg!(windows) {
        return Err("On Windows, use the network icon in the taskbar.".into());
    }
    if ssid.is_empty() || ssid.starts_with('-') {
        return Err("Choose a network from the list.".into()); // nmcli would read a leading dash as an option
    }
    let mut args = vec!["dev", "wifi", "connect", ssid.as_str()];
    if !password.is_empty() {
        args.extend(["password", password.as_str()]);
    }
    nmcli(&args).map(|_| format!("Connected to {ssid}."))
}

// ---------- options panel: status, display, hub connection, actions ----------

struct Status {
    ok: bool,
    last: Option<Instant>,
    message: String,
    /// Why new content hasn't arrived, kept apart from the connection's own message.
    download: Option<String>,
}

pub struct Shared {
    home: PathBuf,
    host: String,
    cfg: Mutex<Option<Arc<Config>>>,
    status: Mutex<Status>,
    wake: Mutex<mpsc::Sender<()>>,
    link_request: Mutex<u64>,
    settings_save: Mutex<()>,
    pin_failures: Mutex<(u32, Option<Instant>)>, // wrong options PINs in a row, and when the last one was
}

// The commands below shell out (reg, netsh, nmcli) or call the hub. They're async so they run off
// the main thread; a slow one there would stall the window, including the link window.
#[tauri::command]
async fn info(shared: tauri::State<'_, Arc<Shared>>) -> Result<Value, String> {
    let cfg = shared.cfg.lock().unwrap().clone();
    let st = shared.status.lock().unwrap();
    let wifi = if cfg!(windows) {
        Value::Null
    } else {
        nmcli(&["-t", "-f", "ACTIVE,SSID", "dev", "wifi"]).ok().and_then(|o| o.lines().map(nm_fields).find(|f| f.len() >= 2 && f[0] == "yes").map(|f| json!(f[1])))
            .unwrap_or(Value::Null)
    };
    Ok(json!({
        "manifest": manifest(&shared.home, cfg.as_ref().map_or(shared.host.as_str(), |c| c.host.as_str())),
        "server": cfg.as_ref().map(|c| c.server.clone()),
        "hasToken": cfg.as_ref().is_some_and(|c| !c.token.is_empty()),
        "ownToken": cfg.as_ref().is_some_and(|c| c.own_token),
        "ca": cfg.as_ref().map(|c| c.ca.clone()).unwrap_or_default(),
        "ok": st.ok,
        "lastCheck": st.last.map(|t| t.elapsed().as_secs()),
        "message": st.message,
        "downloadError": st.download,
        "wifi": wifi,
        "windows": cfg!(windows),
        "autostart": autostart(),
    }))
}

#[tauri::command]
async fn save_connection(shared: tauri::State<'_, Arc<Shared>>, server: String, token: String, ca: String, name: Option<String>) -> Result<String, String> {
    let shared = shared.inner().clone();
    tauri::async_runtime::spawn_blocking(move || {
        let _save = shared.settings_save.lock().unwrap();
        save_connection_settings(&shared, server, token, ca, name)
    }).await.map_err(|e| e.to_string())?
}

fn save_connection_settings(shared: &Shared, server: String, token: String, ca: String, name: Option<String>) -> Result<String, String> {
    let server = server.trim().trim_end_matches('/').to_string();
    if !(server.starts_with("https://") || server.starts_with("http://")) {
        return Err("Enter the hub address, like https://kestrel.example.local:8443.".into());
    }
    let mut saved = read_connection(&shared.home)?;
    saved["server"] = json!(server);
    if !token.trim().is_empty() {
        saved["token"] = json!(token.trim()); // blank keeps the current token
        // A token typed here replaces this screen's own token too, and the screen pairs again with it.
        saved.as_object_mut().map(|o| o.remove("player_token"));
    }
    saved["ca"] = json!(ca.trim());
    let name = name.unwrap_or_default().trim().to_string();
    if !name.is_empty() {
        if !valid_host(&name) {
            return Err("Screen names use letters, numbers, dots, dashes, and underscores, like lobby-tv.".into());
        }
        saved["host"] = json!(name);
    }
    fs::create_dir_all(&shared.home).map_err(|e| e.to_string())?;
    let path = shared.home.join("config.json");
    let before = match fs::read_to_string(&path) {
        Ok(text) => Some(text),
        Err(e) if e.kind() == std::io::ErrorKind::NotFound => None,
        Err(e) => return Err(format!("Can't read previous hub settings: {e}")),
    };
    let loaded = write_saved_settings(&path, &saved.to_string())
        .map_err(|e| e.to_string()).and_then(|_| Config::load(&shared.home));
    match loaded {
        Ok(c) => {
            *shared.cfg.lock().unwrap() = Some(Arc::new(c));
            let _ = shared.wake.lock().unwrap().send(());
            Ok("Saved. Checking in with the hub now.".into())
        }
        Err(e) => {
            let restored = match before {
                Some(b) => write_saved_settings(&path, &b),
                None => match fs::remove_file(&path) {
                    Ok(()) => sync_parent(&path),
                    Err(e) if e.kind() == std::io::ErrorKind::NotFound => Ok(()),
                    Err(e) => Err(e),
                },
            };
            restored.map_err(|restore| format!("{e}. Couldn't restore the previous hub settings: {restore}"))?;
            Err(e)
        }
    }
}

#[tauri::command]
fn set_local(shared: tauri::State<'_, Arc<Shared>>, window: tauri::WebviewWindow, settings: Option<Value>) -> Result<(), String> {
    let _save = shared.settings_save.lock().unwrap();
    let path = shared.home.join("local.json");
    match settings {
        Some(s) if s.is_object() => {
            fs::create_dir_all(&shared.home).map_err(|e| e.to_string())?;
            write_saved_settings(&path, &s.to_string()).map_err(|e| e.to_string())?
        }
        Some(_) => return Err("Display settings must be a JSON object.".into()),
        None => {
            match fs::remove_file(&path) {
                Ok(()) => sync_parent(&path).map_err(|e| e.to_string())?,
                Err(e) if e.kind() == std::io::ErrorKind::NotFound => {},
                Err(e) => return Err(format!("Couldn't reset display settings: {e}")),
            }
        }
    }
    let _ = shared.wake.lock().unwrap().send(()); // tell the hub about the override right away
    window.eval("location.reload()").map_err(|e| e.to_string())
}

/// Opens the options panel when a PIN is set in Kestrel Admin. Checked here, against the salted hash the hub
/// sent, so the lock holds while the hub is down. Five wrong PINs lock it for a minute.
#[tauri::command]
fn unlock_options(shared: tauri::State<'_, Arc<Shared>>, pin: String) -> Result<bool, String> {
    check_options_pin(&shared, &pin)
}

fn check_options_pin(shared: &Shared, pin: &str) -> Result<bool, String> {
    use sha2::Digest;
    let stored = read_json(&shared.home.join("state.json"))["options_pin"].clone();
    if !stored.is_object() { return Ok(true) }
    let mut failures = shared.pin_failures.lock().unwrap();
    if failures.0 >= 5 && failures.1.is_some_and(|at| at.elapsed() < Duration::from_secs(60)) {
        return Err("Too many wrong PINs. Wait a minute and try again.".into());
    }
    let hash: String = sha2::Sha256::digest(format!("{}:{}", stored["salt"].as_str().unwrap_or(""), pin.trim())).iter().map(|b| format!("{b:02x}")).collect();
    let expected = stored["sha256"].as_str().unwrap_or("");
    let ok = hash.len() == expected.len() && hash.bytes().zip(expected.bytes()).fold(0, |acc, (x, y)| acc | (x ^ y)) == 0;
    *failures = if ok { (0, None) } else { (if failures.0 >= 5 { 1 } else { failures.0 + 1 }, Some(Instant::now())) };
    Ok(ok)
}

#[tauri::command]
fn check_now(shared: tauri::State<'_, Arc<Shared>>) {
    let _ = shared.wake.lock().unwrap().send(());
}

#[tauri::command]
fn set_fullscreen(window: tauri::WebviewWindow, on: bool) -> Result<(), String> {
    #[cfg(desktop)]
    {
        window.set_fullscreen(on).map_err(|e| e.to_string())?;
        window.set_decorations(!on).map_err(|e| e.to_string())?;
        window.set_cursor_visible(!on).map_err(|e| e.to_string())
    }
    #[cfg(mobile)]
    {
        let _ = (window, on);
        Err("The player is always fullscreen on this device.".into())
    }
}

/// Only an emergency takes the whole screen from a web link. Smaller messages sit beside it.
#[cfg(desktop)]
fn emergency(home: &Path) -> bool {
    read_json(&home.join("state.json"))["alert"]["level"] == "emergency"
}

/// Web links show in their own window over the player, since many sites (Google, most news sites)
/// refuse to load inside a frame. The window never takes the keyboard, so O and Menu keep working,
/// and it has no access to the player's commands.
// async: creating a window from a plain command deadlocks on Windows.
#[tauri::command]
async fn show_link(app: tauri::AppHandle, shared: tauri::State<'_, Arc<Shared>>, url: String, request: u64, area: Option<[f64; 4]>) -> Result<(), String> {
    #[cfg(desktop)]
    {
        use tauri::Manager;
        {
            let mut latest = shared.link_request.lock().unwrap();
            if request < *latest { return Ok(()) }
            *latest = request;
            if emergency(&shared.home) { return Ok(()) }
        }
        let parsed: tauri::Url = url.parse().map_err(|_| "Not a web address.".to_string())?;
        if !matches!(parsed.scheme(), "http" | "https") {
            return Err("Only http and https links can be shown.".into());
        }
        let main = app.get_webview_window("main").ok_or("no player window")?;
        // The stage says which part of the window the link gets, as fractions, so a message along an edge stays in view.
        let [x, y, w, h] = area.unwrap_or([0.0, 0.0, 1.0, 1.0]).map(|v| if v.is_finite() { v.clamp(0.0, 1.0) } else { 0.0 });
        let (pos, size) = (main.inner_position().map_err(|e| e.to_string())?, main.inner_size().map_err(|e| e.to_string())?);
        let (width, height) = (f64::from(size.width), f64::from(size.height));
        let pos = tauri::PhysicalPosition::new(pos.x + (x * width).round() as i32, pos.y + (y * height).round() as i32);
        let size = tauri::PhysicalSize::new((w.min(1.0 - x) * width).round().max(1.0) as u32, (h.min(1.0 - y) * height).round().max(1.0) as u32);
        let link = match app.get_webview_window("link") {
            Some(w) => w,
            None => tauri::WebviewWindowBuilder::new(&app, "link", tauri::WebviewUrl::External(parsed.clone()))
                .title("Kestrel link")
                .decorations(false)
                .always_on_top(true)
                .skip_taskbar(true)
                .focusable(false)
                .focused(false)
                .visible(false)
                .build()
                .map_err(|e| e.to_string())?,
        };
        // A hide/new item can arrive while Windows creates the webview.
        let latest = shared.link_request.lock().unwrap();
        if request != *latest || emergency(&shared.home) { return Ok(()) }
        // Only load when the address changes; showing it again keeps the page as it was.
        if link.url().ok().as_ref() != Some(&parsed) {
            link.navigate(parsed).map_err(|e| e.to_string())?;
        }
        link.set_position(pos).map_err(|e| e.to_string())?;
        link.set_size(size).map_err(|e| e.to_string())?;
        link.show().map_err(|e| e.to_string())?;
        let _ = link.set_cursor_visible(false);
        Ok(())
    }
    #[cfg(mobile)]
    {
        let _ = (app, shared, url, request, area);
        Err("Links play in the page on this device.".into())
    }
}

#[tauri::command]
async fn hide_link(app: tauri::AppHandle, shared: tauri::State<'_, Arc<Shared>>, request: u64, stop: Option<bool>) -> Result<(), String> {
    use tauri::Manager;
    let mut latest = shared.link_request.lock().unwrap();
    if request < *latest { return Ok(()) }
    *latest = request;
    if let Some(w) = app.get_webview_window("link") {
        let _ = w.hide();
        // A hidden page would keep playing sound and using the processor.
        if stop.unwrap_or(false) {
            if let Ok(blank) = "about:blank".parse() { let _ = w.navigate(blank); }
        }
    }
    Ok(())
}

const RUN_KEY: &str = r"HKCU\Software\Microsoft\Windows\CurrentVersion\Run";

/// Windows only: start the player when this user signs in (the Pi uses the desktop autostart instead).
#[tauri::command]
async fn set_autostart(on: bool) -> Result<bool, String> {
    if !cfg!(windows) {
        return Err("On a Pi the player already starts with the desktop.".into());
    }
    let exe = std::env::current_exe().map_err(|e| e.to_string())?;
    let exe = format!("\"{}\"", exe.display());
    let args: Vec<&str> = if on { vec!["add", RUN_KEY, "/v", "Kestrel Player", "/t", "REG_SZ", "/d", &exe, "/f"] } else { vec!["delete", RUN_KEY, "/v", "Kestrel Player", "/f"] };
    let ok = reg(&args).map_err(|e| e.to_string())?.status.success();
    if ok || !on { Ok(autostart()) } else { Err("Couldn't change the Windows startup setting.".into()) }
}

fn autostart() -> bool {
    cfg!(windows) && reg(&["query", RUN_KEY, "/v", "Kestrel Player"]).is_ok_and(|o| o.status.success())
}

/// Runs reg.exe with no console window. The options panel checks autostart every 3 seconds, and
/// without this each check flashed an empty console window on screen.
fn reg(args: &[&str]) -> std::io::Result<std::process::Output> {
    let mut cmd = std::process::Command::new("reg");
    #[cfg(windows)]
    {
        use std::os::windows::process::CommandExt;
        cmd.creation_flags(0x0800_0000); // CREATE_NO_WINDOW
    }
    cmd.args(args).output()
}

#[tauri::command]
fn exit_player(app: tauri::AppHandle) {
    app.exit(0);
}

// Windows and Android serve custom protocols as http://<name>.localhost; Linux uses the scheme itself.
#[cfg(any(windows, target_os = "android"))]
const START_URL: &str = "http://kestrel.localhost/__kestrel";
#[cfg(not(any(windows, target_os = "android")))]
const START_URL: &str = "kestrel://localhost/__kestrel";

/// Set once the app knows where it keeps its files (on Android that's only known after startup).
static SHARED: std::sync::OnceLock<Arc<Shared>> = std::sync::OnceLock::new();
static PAGE_PORT: std::sync::OnceLock<u16> = std::sync::OnceLock::new();
const PAGE_HELPER: &str = concat!(include_str!("page-keys.js"), include_str!("page-helper.js"));

/// Puts the page helper (player keys, and the relay for CORS-less APIs) first in a web page's head.
fn with_helper(html: &[u8]) -> Vec<u8> {
    let text = String::from_utf8_lossy(html);
    let lower = text.to_ascii_lowercase();
    // After <head ...> or <html ...>, never before <!doctype>, which would switch the page to quirks mode.
    let at = ["<head", "<html"].iter().find_map(|tag| lower.find(tag).and_then(|i| lower[i..].find('>').map(|j| i + j + 1)))
        .or_else(|| lower.find("<!doctype").and_then(|i| lower[i..].find('>').map(|j| i + j + 1)))
        .unwrap_or(0);
    format!("{}<script>{PAGE_HELPER}</script>{}", &text[..at], &text[at..]).into_bytes()
}

/// Resolves a URL's host and returns one public address for it, or None if it isn't public.
/// The relay only reaches the public internet, so a page can't use it to read the local network.
fn public_addr(url: &reqwest::Url) -> Option<std::net::SocketAddr> {
    use std::net::{IpAddr, ToSocketAddrs};
    let host = url.host_str()?;
    let addrs: Vec<std::net::SocketAddr> = (host, url.port_or_known_default()?).to_socket_addrs().ok()?.collect();
    let public = |ip: IpAddr| match ip {
        IpAddr::V4(v) => !(v.is_private() || v.is_loopback() || v.is_link_local() || v.is_unspecified() || v.is_broadcast() || v.is_multicast()
            || v.octets()[0] == 100 && (64..128).contains(&v.octets()[1])), // carrier-grade NAT
        IpAddr::V6(v) => !(v.is_loopback() || v.is_unspecified() || v.is_multicast()
            || (v.segments()[0] & 0xfe00) == 0xfc00 || (v.segments()[0] & 0xffc0) == 0xfe80 // unique-local, link-local
            || v.to_ipv4_mapped().is_some_and(|m| m.is_private() || m.is_loopback() || m.is_link_local())),
    };
    // Every address the name resolves to must be public, not just the first.
    (!addrs.is_empty() && addrs.iter().all(|a| public(a.ip()))).then(|| addrs[0])
}

/// Fetches a GET request for a web page when the API it calls sends no CORS headers.
/// Public addresses only (checked on every redirect, and pinned so DNS can't change underneath).
/// ponytail: plain GET, 20s timeout, 10MB cap; add headers or POST if a page needs them.
fn relay(url: &str) -> (u16, &'static str, Vec<u8>) {
    let refused = |why: &str| (403, "text/plain", why.as_bytes().to_vec());
    let unreachable = || (404, "text/plain", b"unreachable".to_vec());
    let Ok(mut target) = reqwest::Url::parse(url) else { return refused("not a web address") };
    let mut hops = 0;
    // Redirects are followed by hand, so each address is checked and pinned before it's used.
    let res = loop {
        if !matches!(target.scheme(), "http" | "https") {
            return refused("only http and https");
        }
        let Some(addr) = public_addr(&target) else { return refused("only public internet addresses") };
        let client = reqwest::blocking::Client::builder()
            .timeout(Duration::from_secs(20))
            .no_proxy()
            .redirect(reqwest::redirect::Policy::none())
            .resolve(target.host_str().unwrap_or_default(), addr)
            .build();
        let Ok(res) = client.and_then(|c| c.get(target.clone()).header("Accept", "application/json, */*").send()) else { return unreachable() };
        if !res.status().is_redirection() { break res }
        hops += 1;
        let next = res.headers().get("location").and_then(|l| l.to_str().ok()).and_then(|l| target.join(l).ok());
        match next {
            Some(next) if hops <= 5 => target = next,
            _ => return unreachable(),
        }
    };
    let status = res.status().as_u16();
    let ctype = match res.headers().get("content-type").and_then(|v| v.to_str().ok()).unwrap_or("") {
        t if t.contains("json") => "application/json",
        t if t.contains("xml") => "application/xml",
        _ => "text/plain; charset=utf-8", // never HTML: a fetched page must not open as one of the screen's own
    };
    let mut body = Vec::new();
    let _ = res.take(10 * 1024 * 1024).read_to_end(&mut body);
    (if status == 200 { 200 } else { 404 }, ctype, body)
}

/// Web page content is served from its own address, http://127.0.0.1:<port>, rather than the
/// player's. The page gets a real origin of its own (storage, cookies, normal requests to outside
/// APIs), and because that origin isn't the player's, it can't reach the player's commands.
pub fn serve_pages(home: PathBuf, host: String) -> Option<u16> {
    use std::io::Write;
    // Keep the same origin across restarts so pages retain their localStorage and cookies.
    let port_file = home.join("page-port");
    let port = match fs::read_to_string(&port_file) {
        Ok(text) => text.trim().parse::<u16>().ok().filter(|p| *p != 0)?,
        Err(e) if e.kind() == std::io::ErrorKind::NotFound => 0,
        Err(_) => return None,
    };
    // If a saved port is occupied, preserve it rather than silently changing the origin.
    let listener = std::net::TcpListener::bind(("127.0.0.1", port)).ok()?;
    let addr = listener.local_addr().ok()?;
    if port == 0 {
        fs::create_dir_all(&home).ok()?;
        write_saved_settings(&port_file, &addr.port().to_string()).ok()?;
    }
    let _ = PAGE_PORT.set(addr.port());
    std::thread::spawn(move || {
        for mut conn in listener.incoming().flatten() {
            let (home, host) = (home.clone(), host.clone());
            std::thread::spawn(move || {
                let _ = conn.set_read_timeout(Some(Duration::from_secs(10)));
                let mut buf = Vec::new();
                let mut chunk = [0u8; 4096];
                while !buf.windows(4).any(|w| w == b"\r\n\r\n") && buf.len() < 16384 {
                    match conn.read(&mut chunk) {
                        Ok(0) | Err(_) => break,
                        Ok(n) => buf.extend_from_slice(&chunk[..n]),
                    }
                }
                let request = String::from_utf8_lossy(&buf);
                let line = request.lines().next().unwrap_or("");
                let mut parts = line.split(' ');
                let (method, path) = (parts.next().unwrap_or(""), parts.next().unwrap_or("/"));
                let range = request.lines().skip(1).find_map(|line| {
                    let (name, value) = line.split_once(':')?;
                    name.eq_ignore_ascii_case("range").then_some(value.trim())
                });
                // Multiple ranges and other units are unsupported; serve the full representation.
                let range = range.filter(|r| method == "GET" && r.starts_with("bytes=") && !r.contains(','));
                if matches!(method, "GET" | "HEAD") && !path.trim_start_matches('/').starts_with("__kestrel") {
                    if let Ok((file, decoded)) = asset_path(&home, path) {
                        if !mime(&decoded).starts_with("text/html") {
                            let _ = stream_asset(&mut conn, &file, mime(&decoded), method == "HEAD", range);
                            return;
                        }
                    }
                }
                let (status, ctype, body) = if method != "GET" && method != "HEAD" {
                    (405, "text/plain", b"method not allowed".to_vec())
                } else if let Some(target) = path.strip_prefix("/__kestrel/relay?url=") {
                    relay(&percent_decode(target))
                } else if path.trim_start_matches('/').starts_with("__kestrel") {
                    (404, "text/plain", b"not found".to_vec()) // the stage stays on the player's own origin
                } else {
                    let (status, ctype, body) = serve(&home, &host, path);
                    (status, ctype, if ctype.starts_with("text/html") { with_helper(&body) } else { body })
                };
                let reason = match status { 200 => "OK", 403 => "Forbidden", 405 => "Method Not Allowed", _ => "Not Found" };
                let head = format!("HTTP/1.1 {status} {reason}\r\nContent-Type: {ctype}\r\nContent-Length: {}\r\nCache-Control: no-store\r\nConnection: close\r\n\r\n", body.len());
                let _ = conn.write_all(head.as_bytes());
                if method != "HEAD" {
                    let _ = conn.write_all(&body);
                }
            });
        }
    });
    Some(addr.port())
}

fn byte_range(value: &str, size: u64) -> Option<(u64, u64)> {
    let (start, end) = value.strip_prefix("bytes=")?.split_once('-')?;
    if size == 0 { return None }
    if start.is_empty() {
        let length = end.parse::<u64>().ok()?.min(size);
        return (length > 0).then_some((size - length, size - 1));
    }
    let start = start.parse::<u64>().ok()?;
    let end = if end.is_empty() { size - 1 } else { end.parse::<u64>().ok()?.min(size - 1) };
    (start <= end && start < size).then_some((start, end))
}

fn stream_asset(conn: &mut std::net::TcpStream, path: &Path, ctype: &str, head: bool, range: Option<&str>) -> std::io::Result<()> {
    use std::io::{Seek, SeekFrom, Write};
    let mut file = fs::File::open(path)?;
    let size = file.metadata()?.len();
    let (status, start, length, content_range) = match range {
        Some(value) => match byte_range(value, size) {
            Some((start, end)) => (206, start, end - start + 1, format!("Content-Range: bytes {start}-{end}/{size}\r\n")),
            None => (416, 0, 0, format!("Content-Range: bytes */{size}\r\n")),
        },
        None => (200, 0, size, String::new()),
    };
    let reason = match status { 206 => "Partial Content", 416 => "Range Not Satisfiable", _ => "OK" };
    write!(conn, "HTTP/1.1 {status} {reason}\r\nContent-Type: {ctype}\r\nContent-Length: {length}\r\nAccept-Ranges: bytes\r\n{content_range}Access-Control-Allow-Origin: *\r\nCache-Control: no-store\r\nConnection: close\r\n\r\n")?;
    if head || status == 416 { return Ok(()) }
    file.seek(SeekFrom::Start(start))?;
    let mut remaining = length;
    let mut buffer = [0u8; 64 * 1024];
    while remaining > 0 {
        let count = file.read(&mut buffer[..remaining.min(64 * 1024) as usize])?;
        if count == 0 { break }
        conn.write_all(&buffer[..count])?;
        remaining -= count as u64;
    }
    Ok(())
}

fn open_window(app: &tauri::App) -> tauri::Result<tauri::WebviewWindow> {
    let url = tauri::WebviewUrl::CustomProtocol(START_URL.parse().unwrap());
    #[cfg(desktop)]
    {
        let windowed = std::env::var("KESTREL_WINDOWED").is_ok();
        let window = tauri::WebviewWindowBuilder::new(app, "main", url)
            .title("Kestrel Player")
            .inner_size(1280.0, 720.0)
            .fullscreen(!windowed)
            .decorations(windowed)
            .build()?;
        let _ = window.set_cursor_visible(windowed);
        Ok(window)
    }
    #[cfg(mobile)]
    {
        tauri::WebviewWindowBuilder::new(app, "main", url).build()
    }
}

#[cfg_attr(mobile, tauri::mobile_entry_point)]
pub fn run() {
    tauri::Builder::default()
        .invoke_handler(tauri::generate_handler![info, unlock_options, save_connection, set_local, check_now, set_fullscreen, set_autostart, exit_player, wifi_scan, wifi_connect, show_link, hide_link])
        .register_uri_scheme_protocol("kestrel", move |_ctx, req| {
            let stage = req.uri().path() == "/__kestrel";
            let (status, ctype, body) = match SHARED.get() {
                Some(sh) => {
                    let cfg = sh.cfg.lock().unwrap().clone();
                    serve(&sh.home, cfg.as_ref().map_or(sh.host.as_str(), |c| c.host.as_str()), req.uri().path())
                },
                None => (503, "text/plain", b"starting".to_vec()),
            };
            tauri::http::Response::builder()
                .status(status)
                .header("Content-Type", ctype)
                .header("Cache-Control", "no-store")
                // Sandboxed web page content has its own origin and still needs to read its files.
                .header("Access-Control-Allow-Origin", "*")
                // Only the stage may use the player's commands. Content opened from here has no rights of its own.
                .header("Content-Security-Policy", if stage { "frame-ancestors 'none'" } else { "sandbox allow-scripts allow-forms" })
                .body(body)
                .unwrap()
        })
        .setup(move |app| {
            use tauri::Manager;
            #[cfg(mobile)]
            let home = app.path().app_local_data_dir()?;
            #[cfg(desktop)]
            let home = default_home();
            let _ = fs::create_dir_all(&home);
            let host = hostname(&home);
            let (wake, wakeup) = mpsc::channel::<()>();
            let cfg = Config::load(&home);
            let shared = Arc::new(Shared {
                home: home.clone(),
                host,
                status: Mutex::new(Status { ok: false, last: None, message: cfg.as_ref().err().cloned().unwrap_or_else(|| "Starting".into()), download: None }),
                cfg: Mutex::new(cfg.ok().map(Arc::new)),
                wake: Mutex::new(wake),
                link_request: Mutex::new(0),
                settings_save: Mutex::new(()), pin_failures: Mutex::new((0, None)),
            });
            let _ = SHARED.set(shared.clone());
            let _ = serve_pages(home.clone(), shared.host.clone());
            app.manage(shared.clone());
            let sync = shared;
            let window = open_window(app)?;
            #[cfg(target_os = "android")]
            let _ = MAIN_WINDOW.set(window.clone());

            // Downloads never block check-ins, alert clearing, or local schedule boundaries.
            let (downloads, pending) = mpsc::sync_channel::<(Arc<Config>, Vec<String>)>(1);
            let transfer_sync = sync.clone();
            std::thread::spawn(move || {
                while let Ok((cfg, needed)) = pending.recv() {
                    let problem = install_needed(&cfg, &needed).err();
                    let failed = problem.is_some();
                    transfer_sync.status.lock().unwrap().download = problem;
                    if !failed { let _ = transfer_sync.wake.lock().unwrap().send(()); }
                }
            });
            let mut last_shot: Option<Instant> = None;
            let mut mode: Option<String> = None;
            std::thread::spawn(move || {
                let mut next_check = Instant::now();
                #[cfg(windows)]
                windows_api::stay_awake(); // lasts as long as this thread, which is as long as the player
                loop {
                    if apply_schedule(&sync.home) { let _ = window.eval("window.kestrelReload ? kestrelReload() : location.reload()"); }
                    let resolution = effective_settings(&sync.home).0["resolution"].as_str().unwrap_or("1920x1080").to_string();
                    if mode.as_deref() != Some(resolution.as_str()) {
                        set_output_mode(&resolution);
                        mode = Some(resolution);
                    }
                    if Instant::now() >= next_check {
                        let cfg = sync.cfg.lock().unwrap().clone();
                        // A startup load failure must not disable check-ins until a manual save.
                        let cfg = match cfg {
                            Some(c) => Some(c),
                            None => {
                                // Don't read a connection save halfway through validation or rollback.
                                let _save = sync.settings_save.lock().unwrap();
                                match Config::load(&sync.home) {
                                    Ok(c) => {
                                        let mut stored = sync.cfg.lock().unwrap();
                                        Some(stored.get_or_insert_with(|| Arc::new(c)).clone())
                                    }
                                    Err(e) => {
                                        sync.status.lock().unwrap().message = e;
                                        None
                                    }
                                }
                            },
                        };
                        let interval = cfg.as_ref().map_or(30, |c| c.interval).max(1);
                        next_check = Instant::now() + Duration::from_secs(interval);
                        if let Some(cfg) = cfg {
                            let result = check_in_controls(&cfg);
                            let mut st = sync.status.lock().unwrap();
                            match result {
                                Ok((outcome, needed)) => {
                                    st.last = Some(Instant::now());
                                    let first_connection = !st.ok;
                                    (st.ok, st.message) = (true, "Connected".into());
                                    drop(st);
                                    // This screen's own token just worked, so the shared token isn't needed on it any more.
                                    if cfg.own_token {
                                        let _save = sync.settings_save.lock().unwrap();
                                        if let Err(e) = forget_shared_token(&sync.home, &cfg.token) {
                                            sync.status.lock().unwrap().message = format!("Couldn't remove the shared token from this screen: {e}");
                                        }
                                    }
                                    // Pairing: keep the token the hub issued to this screen and use it from now on.
                                    if let Some(token) = &outcome.player_token {
                                        let _save = sync.settings_save.lock().unwrap();
                                        match save_player_token(&sync.home, token).and_then(|_| Config::load(&sync.home)) {
                                            Ok(c) => *sync.cfg.lock().unwrap() = Some(Arc::new(c)),
                                            Err(e) => sync.status.lock().unwrap().message = format!("Couldn't keep this screen's own token: {e}"),
                                        }
                                    }
                                    if outcome.reload || first_connection { let _ = window.eval("window.kestrelReload ? kestrelReload() : location.reload()"); }
                                    if needed.iter().any(|r| !cfg.home.join("releases").join(r).is_dir()) {
                                        let _ = downloads.try_send((cfg.clone(), needed));
                                    } else {
                                        sync.status.lock().unwrap().download = None;
                                    }
                                    if outcome.screenshot || last_shot.is_none_or(|t| t.elapsed() >= Duration::from_secs(120)) {
                                        last_shot = Some(Instant::now());
                                        let shot_cfg = cfg.clone();
                                        std::thread::spawn(move || {
                                            if outcome.reload { std::thread::sleep(Duration::from_secs(3)); }
                                            let _ = send_screenshot(&shot_cfg);
                                        });
                                    }
                                }
                                Err(e) => { (st.ok, st.message) = (false, e); }
                            }
                        }
                    }
                    if wakeup.recv_timeout(Duration::from_secs(1)).is_ok() { next_check = Instant::now(); }
                }
            });
            Ok(())
        })
        .run(tauri::generate_context!())
        .expect("error while running Kestrel player");
}

#[cfg(test)]
mod settings_tests {
    use super::*;

    const TEST_CA: &str = "-----BEGIN CERTIFICATE-----
MIIBmzCCAUGgAwIBAgIUeag3hA+euz2c7Ec4T9qp6ukGP/AwCgYIKoZIzj0EAwIw
IzEhMB8GA1UEAwwYS2VzdHJlbCBmaW5nZXJwcmludCB0ZXN0MB4XDTI2MTEzMDE1
MzUxNloXDTI2MTIwMTE1MzUxNlowIzEhMB8GA1UEAwwYS2VzdHJlbCBmaW5nZXJw
cmludCB0ZXN0MFkwEwYHKoZIzj0CAQYIKoZIzj0DAQcDQgAEVII57SzhxkvjCKvj
tIuj/B7KUIvIedGyQRiXqJ1uLITjO6W57OlleT8SqhTktx0HBVF2ZbalrulhLI44
3zvCSqNTMFEwHQYDVR0OBBYEFAwWspceVWblXGxSwTraf1z0GUSJMB8GA1UdIwQY
MBaAFAwWspceVWblXGxSwTraf1z0GUSJMA8GA1UdEwEB/wQFMAMBAf8wCgYIKoZI
zj0EAwIDSAAwRQIhAOg89+A2iw5FVFU+U0V4fu+NmPDWV2md3gSUWq4S+Bq4AiB8
XfYOnGqUnz+LhHFHbWzpvg78gNRlZWAAEmEKqPP7sw==
-----END CERTIFICATE-----
";

    #[test]
    fn options_pin_is_checked_locally_and_locks_after_five_tries() {
        use sha2::Digest;
        let home = std::env::temp_dir().join(format!("kestrel-pin-{}", std::process::id()));
        fs::create_dir_all(&home).unwrap();
        let (wake, _receiver) = mpsc::channel();
        let shared = Shared {
            home: home.clone(), host: "lobby".into(), cfg: Mutex::new(None),
            status: Mutex::new(Status { ok: false, last: None, message: String::new(), download: None }),
            wake: Mutex::new(wake), link_request: Mutex::new(0), settings_save: Mutex::new(()), pin_failures: Mutex::new((0, None)),
        };
        assert!(check_options_pin(&shared, "").unwrap(), "no PIN set: the panel opens");
        // What the hub sends at check-in: sha256 of "<salt>:<pin>".
        let hash: String = sha2::Sha256::digest(b"0a1b:2468").iter().map(|b| format!("{b:02x}")).collect();
        fs::write(home.join("state.json"), json!({ "options_pin": { "salt": "0a1b", "sha256": hash } }).to_string()).unwrap();
        assert!(manifest(&home, "lobby")["pin"].as_bool().unwrap(), "the stage knows to ask");
        assert!(check_options_pin(&shared, "2468").unwrap());
        for _ in 0..5 { assert!(!check_options_pin(&shared, "1111").unwrap()); }
        assert!(check_options_pin(&shared, "2468").is_err(), "five wrong PINs lock it, even for the right one");
        shared.pin_failures.lock().unwrap().1 = Some(Instant::now() - Duration::from_secs(61));
        assert!(check_options_pin(&shared, "2468").unwrap(), "a minute later the right PIN works");
        fs::remove_dir_all(home).unwrap();
    }

    #[test]
    fn own_token_comes_first_and_a_new_shared_token_pairs_again() {
        let home = std::env::temp_dir().join(format!("kestrel-own-token-{}", std::process::id()));
        fs::create_dir_all(&home).unwrap();
        let (wake, _receiver) = mpsc::channel();
        let shared = Shared {
            home: home.clone(), host: "lobby".into(), cfg: Mutex::new(None),
            status: Mutex::new(Status { ok: false, last: None, message: String::new(), download: None }),
            wake: Mutex::new(wake), link_request: Mutex::new(0), settings_save: Mutex::new(()), pin_failures: Mutex::new((0, None)),
        };
        save_connection_settings(&shared, "http://127.0.0.1:9".into(), "shared-token".into(), String::new(), Some("lobby".into())).unwrap();
        assert!(!Config::load(&home).unwrap().own_token);
        save_player_token(&home, "issued-to-lobby").unwrap();
        let cfg = Config::load(&home).unwrap();
        assert_eq!((cfg.token.as_str(), cfg.own_token), ("issued-to-lobby", true));
        save_connection_settings(&shared, "http://127.0.0.1:9".into(), String::new(), String::new(), None).unwrap();
        assert!(Config::load(&home).unwrap().own_token, "a blank token keeps this screen's own");
        // Once the own token is confirmed, the shared token comes out of config.json, and only then.
        assert!(!forget_shared_token(&home, "some-other-token").unwrap(), "not the saved own token");
        assert!(read_connection(&home).unwrap()["token"] == "shared-token");
        assert!(forget_shared_token(&home, "issued-to-lobby").unwrap());
        let saved = read_connection(&home).unwrap();
        assert!(saved.get("token").is_none() && saved["player_token"] == "issued-to-lobby" && saved["server"] == "http://127.0.0.1:9");
        assert!(!forget_shared_token(&home, "issued-to-lobby").unwrap(), "nothing left to remove");
        let cfg = Config::load(&home).unwrap();
        assert_eq!((cfg.token.as_str(), cfg.own_token), ("issued-to-lobby", true), "the screen still loads with its own token");
        save_connection_settings(&shared, "http://127.0.0.1:9".into(), "new-shared-token".into(), String::new(), None).unwrap();
        assert!(!forget_shared_token(&home, "issued-to-lobby").unwrap(), "a token typed in meanwhile is kept");
        let cfg = Config::load(&home).unwrap();
        assert_eq!((cfg.token.as_str(), cfg.own_token), ("new-shared-token", false), "a typed token replaces it, and the screen pairs again");
        fs::remove_dir_all(home).unwrap();
    }

    #[test]
    fn fingerprints_match_openssl_and_accept_what_people_type() {
        // openssl x509 -noout -fingerprint -sha256 gives E7:0C:DB:24:... for TEST_CA.
        let full = "E70CDB24FA03089F351F0B71899AC0E0326098940AAD607930C759232FA944EC";
        assert_eq!(pem_fingerprint(TEST_CA.as_bytes()).as_deref(), Some(full));
        assert_eq!(der_to_pem(&single_cert_der(TEST_CA.as_bytes()).unwrap()), TEST_CA.as_bytes(), "re-encoding keeps the certificate");
        // The checked CA followed by anything else to trust is refused, so nothing can ride along with it.
        assert_eq!(pem_fingerprint(format!("{TEST_CA}{TEST_CA}").as_bytes()), None);
        assert_eq!(pem_fingerprint(format!("{TEST_CA}-----BEGIN PRIVATE KEY-----\nAA==\n-----END PRIVATE KEY-----\n").as_bytes()), None);
        for typed in ["E7:0C:DB:24:FA:03:08:9F:35:1F:0B:71:89:9A:C0:E0", "sha256:e70cdb24 fa03089f 351f0b71 899ac0e0", full] {
            assert!(full.starts_with(&as_fingerprint(typed).unwrap()), "{typed}");
        }
        for not_one in ["/etc/kestrel/ca.pem", "C:\\Kestrel\\ca.pem", "E70CDB24", ""] {
            assert!(as_fingerprint(not_one).is_none(), "{not_one}");
        }
        // A saved CA that matches is used without asking the hub, which isn't running here.
        let home = std::env::temp_dir().join(format!("kestrel-ca-{}", std::process::id()));
        fs::create_dir_all(&home).unwrap();
        fs::write(home.join("hub-ca.pem"), TEST_CA).unwrap();
        assert_eq!(ca_pem(&home, "https://127.0.0.1:9", "E70CDB24FA03089F351F0B71899AC0E0").unwrap(), TEST_CA.as_bytes());
        assert!(ca_pem(&home, "https://127.0.0.1:9", "00000000000000000000000000000000").is_err(), "a different fingerprint never trusts the saved file");
        fs::remove_dir_all(home).unwrap();
    }

    #[test]
    fn saved_connection_and_display_survive_reload_and_failed_save() {
        let unique = std::time::SystemTime::now().duration_since(std::time::UNIX_EPOCH).unwrap().as_nanos();
        let home = std::env::temp_dir().join(format!("kestrel-settings-{}-{unique}", std::process::id()));
        fs::create_dir(&home).unwrap();
        let (wake, _receiver) = mpsc::channel();
        let shared = Shared {
            home: home.clone(), host: "startup-name".into(), cfg: Mutex::new(None),
            status: Mutex::new(Status { ok: false, last: None, message: String::new(), download: None }),
            wake: Mutex::new(wake), link_request: Mutex::new(0), settings_save: Mutex::new(()), pin_failures: Mutex::new((0, None)),
        };
        save_connection_settings(&shared, "http://127.0.0.1:8443/".into(), "saved-token".into(), String::new(), Some("saved-name".into())).unwrap();
        let loaded = Config::load(&home).unwrap();
        assert_eq!((&loaded.host, &loaded.token, &loaded.server), (&"saved-name".to_string(), &"saved-token".to_string(), &"http://127.0.0.1:8443".to_string()));
        save_connection_settings(&shared, loaded.server, String::new(), String::new(), Some("renamed".into())).unwrap();
        let loaded = Config::load(&home).unwrap();
        assert_eq!(loaded.host, "renamed");
        assert_eq!(loaded.token, "saved-token");
        let before = fs::read(home.join("config.json")).unwrap();
        let bad_certificate = home.join("missing.pem").to_string_lossy().into_owned();
        assert!(save_connection_settings(&shared, loaded.server, "replacement-token".into(), bad_certificate, Some("bad-save".into())).is_err());
        assert_eq!(fs::read(home.join("config.json")).unwrap(), before);
        assert_eq!(Config::load(&home).unwrap().token, "saved-token");
        assert_eq!(shared.cfg.lock().unwrap().as_ref().unwrap().host, "renamed");
        let local = json!({"fit":"fill","rotate":90,"resolution":"1280x720","zoom":85,"loop":false,"interval":19});
        write_saved_settings(&home.join("local.json"), &local.to_string()).unwrap();
        let (settings, overridden, error) = settings_with_error(&home);
        assert_eq!(settings, local);
        assert!(overridden && error.is_none());
        fs::remove_file(home.join("local.json")).unwrap();
        assert_eq!(effective_settings(&home), (default_settings(), false));
        fs::remove_file(home.join("config.json")).unwrap();
        fs::remove_dir(home).unwrap();
    }

    #[test]
    fn interrupted_downloads_are_cleared_and_old_releases_make_room() {
        let home = std::env::temp_dir().join(format!("kestrel-room-{}", std::process::id()));
        let releases = home.join("releases");
        let ids = ["tide-00000000000a", "tide-00000000000b", "tide-00000000000c", "tide-00000000000d"];
        for id in ids { fs::create_dir_all(releases.join(id)).unwrap(); }
        fs::create_dir_all(releases.join("sun-00000000000e.partial")).unwrap();
        fs::write(releases.join("sun-00000000000e.download"), "half").unwrap();
        clear_leftovers(&home);
        assert_eq!(installed(&home), ids, "only the cut-off download goes");
        assert!(!releases.join("sun-00000000000e.partial").exists() && !releases.join("sun-00000000000e.download").exists());
        prune(&home, &[ids[0].to_string()], KEEP - 1);
        assert_eq!(installed(&home).len(), 3);
        prune(&home, &[ids[0].to_string()], 0);
        assert_eq!(installed(&home), [ids[0]], "what's on screen is never given up");
        fs::remove_dir_all(home).unwrap();
    }

    #[test]
    fn errors_say_what_to_do_and_the_relay_stays_on_the_internet() {
        let e = reqwest::blocking::Client::builder().no_proxy().timeout(Duration::from_secs(5)).build().unwrap().get("http://127.0.0.1:9/").send().unwrap_err();
        let said = plain_error(&e);
        assert!(said.starts_with("Can't reach the hub") || said.contains("too long"), "{said}");
        assert_eq!(io_error(std::io::Error::from(std::io::ErrorKind::StorageFull)), DISK_FULL);
        for local in ["http://127.0.0.1/", "http://192.168.1.1/", "http://[::1]/", "file:///c:/windows/win.ini", "nonsense"] {
            assert_eq!(relay(local).0, 403, "{local}");
        }
        #[cfg(windows)]
        assert!(uptime() > 0.0);
    }
}
