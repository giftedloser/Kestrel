//! Kestrel admin: a desktop client for the hub's admin API.
//! HTTP goes through Rust so the hub's self-signed certificate and basic auth stay out of the webview.
use serde_json::{json, Value};
use std::sync::Mutex;

pub mod hub;

struct Conn {
    client: reqwest::Client,
    url: String,
    password: String,
}

#[derive(Default)]
struct State(Mutex<Option<Conn>>);

/// Why a request didn't get through, in words that say what to check.
fn plain_error(e: &reqwest::Error) -> String {
    let detail = format!("{e:?}");
    if detail.contains("UnknownIssuer") || detail.contains("InvalidCertificate") || detail.contains("certificate") {
        "This PC doesn't trust the hub's certificate. Open Hub certificate and enter the fingerprint shown when the hub was set up.".into()
    } else if e.is_timeout() {
        "The hub took too long to answer.".into()
    } else if e.is_builder() {
        "That isn't a hub address. It looks like https://signage-hub:8443.".into()
    } else {
        "Can't reach the hub. Check the address, that the hub is on, and that this PC is on the same network.".into()
    }
}

async fn send(conn: &Conn, path: &str, body: Option<Value>) -> Result<Value, String> {
    let url = format!("{}{}", conn.url, path);
    let req = match body {
        Some(b) => conn.client.post(url).json(&b),
        None => conn.client.get(url),
    };
    let req = req.timeout(std::time::Duration::from_secs(if path == "/api/content/put" { 900 } else { 20 }));
    let res = req
        .basic_auth("admin", Some(&conn.password))
        .send()
        .await
        .map_err(|e| plain_error(&e))?;
    let status = res.status();
    let json: Value = res.json().await.unwrap_or(Value::Null);
    if status == 401 {
        return Err("Wrong password.".into());
    }
    if !status.is_success() {
        return Err(json["error"].as_str().unwrap_or(status.as_str()).to_string());
    }
    Ok(json)
}

/// A certificate fingerprint typed in place of a CA file: hex digits, with or without colons or spaces,
/// optionally after "sha256:". At least the first 32 of its 64 digits.
fn as_fingerprint(value: &str) -> Option<String> {
    let value = value.trim();
    let value = value.get(..7).filter(|p| p.eq_ignore_ascii_case("sha256:")).map_or(value, |_| &value[7..]);
    let hex: String = value.chars().filter(|c| !matches!(c, ':' | ' ' | '-')).collect();
    ((32..=64).contains(&hex.len()) && hex.chars().all(|c| c.is_ascii_hexdigit())).then(|| hex.to_uppercase())
}

/// The CA to trust for a hub: read from a file, or fetched from the hub and checked against a fingerprint.
async fn hub_ca(url: &str, ca: &str) -> Result<Option<Vec<u8>>, String> {
    let Some(expected) = as_fingerprint(ca) else {
        if ca.trim().is_empty() { return Ok(None) }
        return std::fs::read(ca.trim()).map(Some).map_err(|e| format!("Can't read the certificate file: {e}"));
    };
    // The download itself can't be trusted yet; the fingerprint check is what makes it safe.
    let probe = reqwest::Client::builder().danger_accept_invalid_certs(true).timeout(std::time::Duration::from_secs(10)).build().map_err(|e| e.to_string())?;
    let res = probe.get(format!("{url}/kestrel-ca.pem")).send().await.map_err(|e| plain_error(&e))?;
    if !res.status().is_success() {
        return Err("This hub has no certificate of its own to check. Use its certificate file instead.".into());
    }
    let pem = res.bytes().await.map_err(|e| e.to_string())?.to_vec();
    // Exactly one certificate, so nothing unchecked can ride along with the one that matches.
    let certs = openssl::x509::X509::stack_from_pem(&pem).map_err(|e| format!("The hub's certificate isn't valid: {e}"))?;
    let [cert] = certs.as_slice() else { return Err("The hub sent more than its certificate.".into()) };
    let pem = cert.to_pem().map_err(|e| e.to_string())?;
    if !hub::fingerprint(&pem)?.starts_with(&expected) {
        return Err("The hub's certificate doesn't match that fingerprint. Check the fingerprint in Settings on the hub PC.".into());
    }
    Ok(Some(pem))
}

#[tauri::command]
async fn connect(state: tauri::State<'_, State>, url: String, password: String, ca_path: String) -> Result<Value, String> {
    let url = url.trim().trim_end_matches('/').to_string();
    let mut builder = reqwest::Client::builder().connect_timeout(std::time::Duration::from_secs(10));
    if let Some(pem) = hub_ca(&url, &ca_path).await? {
        let cert = reqwest::Certificate::from_pem(&pem).map_err(|e| format!("That certificate file isn't valid PEM: {e}"))?;
        builder = builder.add_root_certificate(cert);
    }
    let conn = Conn {
        client: builder.build().map_err(|e| e.to_string())?,
        url,
        password,
    };
    let first = send(&conn, "/api/state", None).await?;
    *state.0.lock().unwrap() = Some(conn);
    Ok(first)
}

#[tauri::command]
async fn api(state: tauri::State<'_, State>, path: String, body: Option<Value>) -> Result<Value, String> {
    let conn = {
        let guard = state.0.lock().unwrap();
        let c = guard.as_ref().ok_or("Not connected.")?;
        Conn { client: c.client.clone(), url: c.url.clone(), password: c.password.clone() }
    };
    send(&conn, &path, body).await
}

/// Raw bytes (library previews), returned to JS as an ArrayBuffer.
#[tauri::command]
async fn api_bytes(state: tauri::State<'_, State>, path: String) -> Result<tauri::ipc::Response, String> {
    let (client, url, password) = {
        let guard = state.0.lock().unwrap();
        let c = guard.as_ref().ok_or("Not connected.")?;
        (c.client.clone(), c.url.clone(), c.password.clone())
    };
    let res = client
        .get(format!("{url}{path}"))
        .basic_auth("admin", Some(&password))
        .send()
        .await
        .map_err(|e| format!("Can't load that file: {e}"))?;
    if res.status() == reqwest::StatusCode::NOT_FOUND { return Err("missing".into()); }
    let res = res.error_for_status().map_err(|e| format!("Can't load that file: {e}"))?;
    Ok(tauri::ipc::Response::new(res.bytes().await.map_err(|e| e.to_string())?.to_vec()))
}

// Windows parses a command line string, so quotes and trailing backslashes need escaping.
fn windows_argument(value: &str) -> String {
    let mut out = String::from("\"");
    let mut slashes = 0;
    for c in value.chars() {
        if c == '\\' { slashes += 1; continue }
        out.extend(std::iter::repeat_n('\\', if c == '\"' { slashes * 2 + 1 } else { slashes }));
        out.push(c);
        slashes = 0;
    }
    out.extend(std::iter::repeat_n('\\', slashes * 2));
    out.push('\"');
    out
}

fn valid_hub_folder(path: &std::path::Path) -> bool {
    path.is_absolute() && std::path::absolute(path).is_ok_and(|full| full.components().any(|c| matches!(c, std::path::Component::Normal(_))))
}

/// Where setup installs the hub program: under Program Files, which only administrators can change.
fn install_dir() -> std::path::PathBuf {
    std::path::PathBuf::from(std::env::var_os("ProgramFiles").unwrap_or_else(|| r"C:\Program Files".into())).join("Kestrel")
}

/// A PowerShell single-quoted literal. PowerShell also ends a single-quoted string at the curly
/// quotes U+2018 to U+201B, so those are doubled too.
fn ps_literal(value: &str) -> String {
    let mut out = String::from("'");
    for c in value.chars() {
        if matches!(c, '\'' | '\u{2018}' | '\u{2019}' | '\u{201A}' | '\u{201B}') { out.push(c); }
        out.push(c);
    }
    out.push('\'');
    out
}

/// A script for `powershell -EncodedCommand`: base64 of its UTF-16LE text. The elevated setup runs from
/// this, never from a script file another account could swap before it runs.
fn encoded_command(script: &str) -> String {
    use base64::Engine;
    let bytes: Vec<u8> = script.encode_utf16().flat_map(u16::to_le_bytes).collect();
    base64::engine::general_purpose::STANDARD.encode(bytes)
}

/// The elevated half of hub setup. It installs the hub into Program Files, limits the data folder to
/// Administrators (full control) and LocalService (modify, which the hub needs for its state, uploads,
/// screenshots and log), and runs the hub at startup as LocalService. Older hubs ran from the data
/// folder; those copies are removed.
fn setup_script(data: &std::path::Path, exe: &std::path::Path, dir: &std::path::Path, port: u16, info: &Value) -> String {
    let arguments = format!("--hub {}", windows_argument(&data.to_string_lossy()));
    format!(
        r#"$data = {data}
$dir = {dir}
$hub = Join-Path $dir 'kestrel-hub.exe'
$failure = Join-Path $dir 'setup-error.txt'
& schtasks.exe /End /TN 'Kestrel Hub' *> $null
try {{
  $ErrorActionPreference = 'Stop'
  New-Item -ItemType Directory -Force -Path $dir | Out-Null
  Remove-Item -LiteralPath $failure -Force -ErrorAction SilentlyContinue
  Get-NetTCPConnection -LocalPort {port} -State Listen -ErrorAction SilentlyContinue | ForEach-Object {{ Get-Process -Id $_.OwningProcess -ErrorAction SilentlyContinue }} | Where-Object Name -eq 'kestrel-hub' | Stop-Process -Force
  Start-Sleep -Seconds 1
  Copy-Item -LiteralPath {exe} -Destination $hub -Force
  foreach ($old in 'kestrel-hub.exe', 'setup-hub.ps1') {{ Remove-Item -LiteralPath (Join-Path $data $old) -Force -ErrorAction SilentlyContinue }}
  $admins = New-Object System.Security.Principal.SecurityIdentifier 'S-1-5-32-544'
  $service = New-Object System.Security.Principal.SecurityIdentifier 'S-1-5-19'
  $acl = New-Object System.Security.AccessControl.DirectorySecurity
  $acl.SetAccessRuleProtection($true, $false)
  $acl.SetOwner($admins)
  $acl.AddAccessRule((New-Object System.Security.AccessControl.FileSystemAccessRule($admins, 'FullControl', 'ContainerInherit,ObjectInherit', 'None', 'Allow')))
  $acl.AddAccessRule((New-Object System.Security.AccessControl.FileSystemAccessRule($service, 'Modify', 'ContainerInherit,ObjectInherit', 'None', 'Allow')))
  Set-Acl -LiteralPath $data -AclObject $acl
  if (Get-ChildItem -LiteralPath $data -Force | Select-Object -First 1) {{
    & icacls.exe (Join-Path $data '*') /setowner '*S-1-5-32-544' /T /C /Q | Out-Null
    & icacls.exe (Join-Path $data '*') /reset /T /C /Q | Out-Null
    if ($LASTEXITCODE -ne 0) {{ throw "Couldn't reset the permissions inside $data." }}
  }}
  [IO.File]::WriteAllText((Join-Path $dir 'hub-info.json'), {info})
  $ca = Join-Path $dir 'kestrel-ca.pem'
  if ({ca}) {{ [IO.File]::WriteAllText($ca, {ca}) }} else {{ Remove-Item -LiteralPath $ca -Force -ErrorAction SilentlyContinue }}
  $account = $service.Translate([System.Security.Principal.NTAccount]).Value
  $a = New-ScheduledTaskAction -Execute $hub -Argument {arguments}
  $t = New-ScheduledTaskTrigger -AtStartup
  $s = New-ScheduledTaskSettingsSet -AllowStartIfOnBatteries -DontStopIfGoingOnBatteries -ExecutionTimeLimit ([TimeSpan]::Zero) -RestartCount 999 -RestartInterval (New-TimeSpan -Minutes 1)
  $p = New-ScheduledTaskPrincipal -UserId $account -LogonType ServiceAccount -RunLevel Limited
  Register-ScheduledTask -TaskName 'Kestrel Hub' -Action $a -Trigger $t -Settings $s -Principal $p -Force | Out-Null
  Get-NetFirewallRule -DisplayName 'Kestrel Hub' -ErrorAction SilentlyContinue | Remove-NetFirewallRule
  New-NetFirewallRule -DisplayName 'Kestrel Hub' -Direction Inbound -Action Allow -Protocol TCP -LocalPort {port} -Profile Any -RemoteAddress LocalSubnet,10.0.0.0/8,172.16.0.0/12,192.168.0.0/16 | Out-Null
  Start-ScheduledTask -TaskName 'Kestrel Hub'
}} catch {{
  try {{ [IO.File]::WriteAllText($failure, ($_ | Out-String)) }} catch {{}}
  exit 2
}}
exit 0
"#,
        data = ps_literal(&data.to_string_lossy()),
        dir = ps_literal(&dir.to_string_lossy()),
        exe = ps_literal(&exe.to_string_lossy()),
        info = ps_literal(&info.to_string()),
        ca = ps_literal(info["ca"].as_str().unwrap_or("")),
        arguments = ps_literal(&arguments),
    )
}

/// Copies a certificate or key from elsewhere on the PC into the data folder's tls folder, since the hub's
/// account can only read its own folder. Returns the path the hub should use.
fn tls_into_data(data: &std::path::Path, from: &str, name: &str) -> Result<String, String> {
    let from = std::path::Path::new(from.trim());
    let tls = data.join("tls");
    if from.parent() == Some(tls.as_path()) {
        return Ok(from.display().to_string());
    }
    std::fs::create_dir_all(&tls).map_err(|e| format!("Can't create {}: {e}", tls.display()))?;
    let to = tls.join(name);
    std::fs::copy(from, &to).map_err(|e| format!("Can't copy {}: {e}", from.display()))?;
    Ok(to.display().to_string())
}

const ADMINISTRATORS_SID: &str = "S-1-5-32-544";

/// A command with no console window.
fn quiet(program: &str) -> std::process::Command {
    #[allow(unused_mut)]
    let mut command = std::process::Command::new(program);
    #[cfg(windows)]
    std::os::windows::process::CommandExt::creation_flags(&mut command, 0x0800_0000);
    command
}

/// The SID of the account running setup, and the SID of a folder's owner.
fn user_and_owner(folder: &std::path::Path) -> Result<(String, String), String> {
    let script = format!(
        "[Security.Principal.WindowsIdentity]::GetCurrent().User.Value; [IO.Directory]::GetAccessControl({}).GetOwner([Security.Principal.SecurityIdentifier]).Value",
        ps_literal(&folder.to_string_lossy())
    );
    let out = quiet("powershell").args(["-NoProfile", "-NonInteractive", "-EncodedCommand", &encoded_command(&script)]).output()
        .map_err(|e| format!("Can't check who owns {}: {e}", folder.display()))?;
    let text = String::from_utf8_lossy(&out.stdout);
    let mut lines = text.lines().map(str::trim).filter(|l| l.starts_with("S-1-"));
    match (out.status.success(), lines.next(), lines.next()) {
        (true, Some(user), Some(owner)) => Ok((user.to_string(), owner.to_string())),
        _ => Err(format!("Can't check who owns {}.", folder.display())),
    }
}

/// A data folder must belong to the account running setup or to Administrators. A folder another account
/// made could be opened up again by its owner, who can always change its permissions.
fn owner_allowed(owner: &str, user: &str) -> bool {
    owner.eq_ignore_ascii_case(user) || owner.eq_ignore_ascii_case(ADMINISTRATORS_SID)
}

/// Before setup writes the password hash, the player token and the certificate keys into a new data
/// folder, it limits the folder to this account, Administrators and LocalService. Otherwise they would
/// inherit the drive's permissions, often readable by every signed-in user, until the elevated step locks
/// the folder, or for good if that step is declined. A folder owned by any other account is refused.
/// The owner becomes Administrators here when setup runs elevated; otherwise Windows only allows this
/// account as owner (error 1307), and the elevated step makes Administrators the owner and removes this
/// account.
fn lock_new_folder(data: &std::path::Path) -> Result<(), String> {
    if !cfg!(windows) { return Ok(()) }
    let (user, owner) = user_and_owner(data)?;
    if !owner_allowed(&owner, &user) {
        return Err(format!("{} belongs to another account ({owner}). Choose a new folder, or one this account or Administrators own.", data.display()));
    }
    let out = quiet("icacls").arg(data).args(["/inheritance:r", "/grant:r"]).arg(format!("*{user}:(OI)(CI)F"))
        .args([&format!("*{ADMINISTRATORS_SID}:(OI)(CI)F"), "*S-1-5-19:(OI)(CI)M", "/Q"]).output()
        .map_err(|e| format!("Can't limit access to {}: {e}", data.display()))?;
    if !out.status.success() {
        return Err(format!("Can't limit access to {}: {}", data.display(), String::from_utf8_lossy(&out.stdout).trim()));
    }
    // A folder made by an elevated process carries explicit entries from the process token, which
    // /inheritance:r leaves in place. Drop SYSTEM and the broad groups so only the three grants above remain.
    let _ = quiet("icacls").arg(data).args(["/remove:g", "*S-1-5-18", "*S-1-1-0", "*S-1-5-32-545", "*S-1-5-11", "/Q"]).output();
    let _ = quiet("icacls").arg(data).args(["/setowner", &format!("*{ADMINISTRATORS_SID}"), "/Q"]).output();
    // Read back: whatever happened above, the owner is this account or Administrators.
    let (_, owner) = user_and_owner(data)?;
    if !owner_allowed(&owner, &user) {
        return Err(format!("{} changed owner while setup was locking it. Choose a new folder.", data.display()));
    }
    Ok(())
}

/// A new hub's hub.json. Without a certificate of its own, the hub gets one made here (see hub::generate_tls)
/// unless plain HTTP was chosen, which is recorded as `"http": true`. Returns the scheme, the CA's
/// fingerprint and the CA itself for screens, empty when the certificate came from elsewhere.
fn new_config(data: &std::path::Path, password: &str, token: &str, port: u16, cert: &str, key: &str, http: bool) -> Result<Value, String> {
    if http && !cert.trim().is_empty() {
        return Err("Choose a certificate or plain HTTP, not both.".into());
    }
    if cert.trim().is_empty() != key.trim().is_empty() {
        return Err("For HTTPS, choose both the certificate file and its key file.".into());
    }
    std::fs::create_dir_all(data).map_err(|e| format!("Can't create {}: {e}", data.display()))?;
    lock_new_folder(data)?;
    let mut extra = json!({});
    let (cert, key) = if http {
        extra["http"] = json!(true);
        (String::new(), String::new())
    } else if cert.trim().is_empty() {
        let tls = hub::generate_tls(data)?;
        extra = json!({ "ca": tls["ca"], "tls_generated": true });
        (tls["cert"].as_str().unwrap_or("").to_string(), tls["key"].as_str().unwrap_or("").to_string())
    } else {
        (tls_into_data(data, cert, "hub.pem")?, tls_into_data(data, key, "hub.key")?)
    };
    hub::write_config(data, password, token, port, &cert, &key)?;
    let mut cfg: Value = serde_json::from_str(&std::fs::read_to_string(data.join("hub.json")).map_err(|e| e.to_string())?).map_err(|e| e.to_string())?;
    for (k, v) in extra.as_object().into_iter().flatten() { cfg[k] = v.clone(); }
    hub::save_config(data, &cfg)?;
    Ok(ca_info(&cfg, if http { "http" } else { "https" }))
}

/// The scheme, plus the CA file's text and fingerprint when the hub made its own certificate.
fn ca_info(cfg: &Value, scheme: &str) -> Value {
    let pem = cfg["ca"].as_str().filter(|p| !p.is_empty()).and_then(|p| std::fs::read(p).ok());
    let fingerprint = pem.as_deref().and_then(|p| hub::fingerprint(p).ok());
    json!({ "scheme": scheme, "fingerprint": fingerprint.unwrap_or_default(), "ca": pem.map(|p| String::from_utf8_lossy(&p).into_owned()).unwrap_or_default() })
}

/// Makes this PC the hub: saves hub.json in the data folder, then (after one Windows permission
/// prompt) installs this program as the hub and registers a startup task that runs it as `--hub` in the
/// background, restarting it if it ever stops. Opens the port in Windows Firewall.
/// Returns the hub address, plus the CA file and fingerprint screens use to trust its certificate.
#[tauri::command]
#[allow(clippy::too_many_arguments)]
async fn setup_hub(data: String, password: String, token: String, port: u16, cert: String, key: String, update: Option<bool>, http: Option<bool>) -> Result<Value, String> {
    let data = std::path::PathBuf::from(data.trim());
    if cfg!(windows) && !valid_hub_folder(&data) {
        return Err("Choose a full folder below the drive root, like D:\\Kestrel.".into());
    }
    let update = update.unwrap_or(false);
    if !cfg!(windows) {
        return Err("On Linux, run kestrel-admin --hub <data folder> as a service instead.".into());
    }
    // Updating keeps hub.json (password, token, port, certificate) and only installs this version.
    let (port, info) = if update {
        let found = existing(&data).ok_or("There's no hub in that folder to update.")?;
        let port = found["port"].as_u64().map_or(8443, |p| p as u16);
        // A hub from 1.1.3 or earlier, whose folder this account can still read.
        let info = if let Some(mut cfg) = found.get("config").cloned() {
            let (cert, key) = (cfg["cert"].as_str().unwrap_or("").to_string(), cfg["key"].as_str().unwrap_or("").to_string());
            if !cert.is_empty() && !key.is_empty() {
                // Its certificate may be anywhere on the PC, and the hub's new account can only read the data folder.
                cfg["cert"] = json!(tls_into_data(&data, &cert, "hub.pem")?);
                cfg["key"] = json!(tls_into_data(&data, &key, "hub.key")?);
            } else {
                // It was set up for plain HTTP, and its screens connect that way. Keep it, as a recorded
                // choice the admin app warns about.
                cfg["http"] = json!(true);
            }
            hub::save_config(&data, &cfg)?;
            ca_info(&cfg, found["scheme"].as_str().unwrap_or("http"))
        } else {
            found
        };
        (port, info)
    } else {
        let configured = match data.join("hub.json").try_exists() {
            Ok(found) => found,
            Err(e) if e.kind() == std::io::ErrorKind::PermissionDenied => true,
            Err(e) => return Err(format!("Can't check the hub configuration: {e}")),
        };
        if configured {
            return Err("This folder already has a hub configuration. Update the existing hub instead of setting it up again.".into());
        }
        // Setup limits the folder to administrators and the hub, so it must not hold anything else.
        match std::fs::read_dir(&data).map(|mut entries| entries.next().is_some()) {
            Ok(true) => return Err("Choose a new or empty folder. Setup limits the data folder to administrators and the hub.".into()),
            Ok(false) => {}
            Err(e) if e.kind() == std::io::ErrorKind::NotFound => {}
            Err(e) => return Err(format!("Can't use {}: {e}", data.display())),
        }
        if password.chars().count() < 8 {
            return Err("Use an admin password of at least 8 characters.".into());
        }
        if token.chars().count() < 16 {
            return Err("Use a player token of at least 16 characters.".into());
        }
        if port < 1024 {
            return Err("Use a port from 1024 to 65535. 8443 is a good choice.".into());
        }
        (port, new_config(&data, &password, &token, port, &cert, &key, http.unwrap_or(false))?)
    };
    let scheme = info["scheme"].as_str().unwrap_or("http").to_string();
    let (fingerprint, ca) = (info["fingerprint"].as_str().unwrap_or("").to_string(), info["ca"].as_str().unwrap_or("").to_string());

    let exe = std::env::current_exe().map_err(|e| e.to_string())?;
    let dir = install_dir();
    let record = json!({ "data": data.display().to_string(), "port": port, "scheme": scheme, "fingerprint": fingerprint, "ca": ca });
    let elevate = format!(
        "try {{ $p = Start-Process powershell -Verb RunAs -Wait -PassThru -WindowStyle Hidden -ArgumentList '-NoProfile','-NonInteractive','-EncodedCommand','{}'; exit $p.ExitCode }} catch {{ exit 1223 }}",
        encoded_command(&setup_script(&data, &exe, &dir, port, &record))
    );
    let ran = tauri::async_runtime::spawn_blocking(move || std::process::Command::new("powershell").args(["-NoProfile", "-NonInteractive", "-Command", &elevate]).status())
        .await
        .map_err(|e| e.to_string())?
        .map_err(|e| e.to_string())?;
    match ran.code() {
        Some(0) => {}
        Some(1223) => return Err("Windows didn't allow the setup. Choose Yes on the permission prompt and try again.".into()),
        _ => {
            let why = std::fs::read_to_string(dir.join("setup-error.txt")).unwrap_or_default();
            return Err(format!("Setup couldn't finish. {}", why.lines().find(|l| !l.trim().is_empty()).unwrap_or("Run it again, and approve the Windows prompt.").trim()));
        }
    }
    // Wait for this version of the hub to answer. Something else on the port means the hub couldn't start.
    let client = reqwest::Client::builder().danger_accept_invalid_certs(true).timeout(std::time::Duration::from_secs(3)).build().map_err(|e| e.to_string())?;
    let mut other = None;
    for _ in 0..30 {
        if let Ok(res) = client.get(format!("{scheme}://127.0.0.1:{port}/admin/")).send().await {
            if res.headers().get("X-Kestrel-Hub").and_then(|v| v.to_str().ok()) == Some(env!("CARGO_PKG_VERSION")) {
                let host = std::env::var("COMPUTERNAME").unwrap_or_else(|_| "localhost".into()).to_lowercase();
                let ca_path = if ca.is_empty() { String::new() } else { dir.join("kestrel-ca.pem").display().to_string() };
                return Ok(json!({ "url": format!("{scheme}://{host}:{port}"), "ca": ca_path, "fingerprint": fingerprint }));
            }
            other = Some(port_owner(port));
        }
        tokio_sleep(500).await;
    }
    Err(match other {
        Some(name) => format!("Another program ({name}) is using port {port}, so the hub can't start. Stop it, or remove it from Task Scheduler, then run setup again."),
        None => format!("The hub was set up but isn't answering on port {port} yet. Check {} for errors, as an administrator.", data.join("hub.log").display()),
    })
}

/// What setup recorded about the hub on this PC in the install folder: its data folder, port and scheme.
/// It holds nothing secret, so the admin app can read it after the data folder is locked.
fn hub_info() -> Option<Value> {
    let text = std::fs::read_to_string(install_dir().join("hub-info.json")).ok()?;
    serde_json::from_str(text.trim_start_matches('\u{feff}')).ok()
}

fn same_folder(a: &str, b: &std::path::Path) -> bool {
    let norm = |p: &str| p.trim().trim_end_matches(['\\', '/']).replace('/', "\\").to_lowercase();
    norm(a) == norm(&b.to_string_lossy())
}

/// The name of the program listening on a port, for setup's error message.
fn port_owner(port: u16) -> String {
    let cmd = format!("(Get-Process -Id (Get-NetTCPConnection -LocalPort {port} -State Listen | Select-Object -First 1).OwningProcess).Name");
    std::process::Command::new("powershell").args(["-NoProfile", "-Command", &cmd]).output().ok()
        .map(|o| String::from_utf8_lossy(&o.stdout).trim().to_string()).filter(|n| !n.is_empty()).unwrap_or_else(|| "unknown".into())
}

/// The hub set up in a data folder, if any: its port and scheme, plus hub.json as "config" when this
/// account can still read it (hubs set up by 1.1.3 or earlier, before the folder was locked).
fn existing(data: &std::path::Path) -> Option<Value> {
    match std::fs::read_to_string(data.join("hub.json")) {
        Ok(text) => {
            let cfg: Value = serde_json::from_str(&text).ok()?;
            let scheme = if cfg["cert"].as_str().unwrap_or("").is_empty() { "http" } else { "https" };
            cfg["token_sha256"].is_string().then(|| json!({ "port": cfg["port"].as_u64().unwrap_or(8443), "scheme": scheme, "config": cfg }))
        }
        Err(e) if e.kind() == std::io::ErrorKind::PermissionDenied => hub_info().filter(|info| same_folder(info["data"].as_str().unwrap_or(""), data)),
        Err(_) => None,
    }
}

/// The port of the hub already set up in this folder, so setup can offer to update it instead.
#[tauri::command]
fn existing_hub(data: String) -> Option<u16> {
    existing(std::path::Path::new(data.trim())).map(|c| c["port"].as_u64().unwrap_or(8443) as u16)
}

async fn tokio_sleep(ms: u64) {
    let _ = tauri::async_runtime::spawn_blocking(move || std::thread::sleep(std::time::Duration::from_millis(ms))).await;
}

/// The admin app's built web files, so the hub can serve the same interface to browsers at /admin/.
pub fn admin_assets() -> std::collections::HashMap<String, Vec<u8>> {
    let ctx: tauri::Context<tauri::Wry> = tauri::generate_context!();
    // Release builds store the files compressed; `get` hands them back decompressed, `iter` doesn't.
    let keys: Vec<String> = ctx.assets().iter().map(|(k, _)| k.to_string()).collect();
    let embedded: std::collections::HashMap<String, Vec<u8>> = keys
        .into_iter()
        .filter_map(|k| {
            let bytes = ctx.assets().get(&tauri::utils::assets::AssetKey::from(k.as_str()))?.to_vec();
            Some((k, bytes))
        })
        .collect();
    // Permit external frontend output for local debug builds and integration checks.
    let debug_dist = if cfg!(debug_assertions) { std::env::var_os("KESTREL_ADMIN_DIST") } else { None };
    if !embedded.is_empty() && debug_dist.is_none() {
        return embedded;
    }
    // Dev builds don't embed the web files (they load them from the dev server), so read the last `npm run build`.
    let dist = debug_dist.map(std::path::PathBuf::from).unwrap_or_else(|| match &ctx.config().build.frontend_dist {
        Some(tauri::utils::config::FrontendDist::Directory(path)) => std::path::Path::new(env!("CARGO_MANIFEST_DIR")).join(path),
        _ => std::path::Path::new(env!("CARGO_MANIFEST_DIR")).join("../dist"),
    });
    fn walk(base: &std::path::Path, dir: &std::path::Path, out: &mut std::collections::HashMap<String, Vec<u8>>) {
        for e in std::fs::read_dir(dir).into_iter().flatten().flatten() {
            let p = e.path();
            if p.is_dir() {
                walk(base, &p, out);
            } else if let (Ok(rel), Ok(bytes)) = (p.strip_prefix(base), std::fs::read(&p)) {
                out.insert(format!("/{}", rel.to_string_lossy().replace(std::path::MAIN_SEPARATOR, "/")), bytes);
            }
        }
    }
    let mut out = std::collections::HashMap::new();
    walk(&dist, &dist, &mut out);
    out
}

#[cfg_attr(mobile, tauri::mobile_entry_point)]
pub fn run() {
    tauri::Builder::default()
        .manage(State::default())
        .invoke_handler(tauri::generate_handler![connect, api, api_bytes, setup_hub, existing_hub])
        // Library previews: kestrel-preview://localhost/<key>/<name>/<file> loads that file from the hub. Its own
        // origin keeps previewed pages apart from the app, and relative paths in a page work. The request carries
        // only the read-only preview key, never the admin password, so a page can't reach the admin API through it.
        .register_asynchronous_uri_scheme_protocol("kestrel-preview", |ctx, req, responder| {
            use tauri::Manager;
            let conn = ctx.app_handle().state::<State>().0.lock().unwrap().as_ref().map(|c| (c.client.clone(), c.url.clone()));
            let path = req.uri().path().to_string();
            tauri::async_runtime::spawn(async move {
                let reply = |status: u16, ctype: String, body: Vec<u8>| {
                    tauri::http::Response::builder().status(status).header("Content-Type", ctype).header("Content-Security-Policy", "sandbox allow-scripts").header("Access-Control-Allow-Origin", "*").body(body).unwrap()
                };
                let Some((client, url)) = conn else { return responder.respond(reply(401, "text/plain".into(), b"Not connected.".to_vec())) };
                // No dot segments: the URL would resolve them and leave /preview.
                let dots = path.split('/').any(|seg| matches!(seg.to_ascii_lowercase().replace("%2e", ".").as_str(), "." | ".."));
                if dots {
                    return responder.respond(reply(404, "text/plain".into(), b"not found".to_vec()));
                }
                match client.get(format!("{url}/preview{path}")).send().await {
                    Ok(res) => {
                        let status = res.status().as_u16();
                        let ctype = res.headers().get("Content-Type").and_then(|v| v.to_str().ok()).unwrap_or("application/octet-stream").to_string();
                        responder.respond(reply(status, ctype, res.bytes().await.map(|b| b.to_vec()).unwrap_or_default()));
                    }
                    Err(e) => responder.respond(reply(502, "text/plain".into(), e.to_string().into_bytes())),
                }
            });
        })
        .run(tauri::generate_context!())
        .expect("error while running Kestrel admin");
}

#[cfg(all(test, windows))]
mod setup_tests {
    use super::*;
    use std::os::windows::process::CommandExt;

    #[test]
    fn fresh_setup_preserves_existing_config_without_elevation() {
        let unique = std::time::SystemTime::now().duration_since(std::time::UNIX_EPOCH).unwrap().as_nanos();
        let data = std::env::temp_dir().join(format!("kestrel-setup-{}-{unique}", std::process::id()));
        std::fs::create_dir(&data).unwrap();
        let config = data.join("hub.json");
        // Even a malformed configuration must not be treated as a new hub.
        let original = b"{invalid existing configuration";
        std::fs::write(&config, original).unwrap();
        let result = tauri::async_runtime::block_on(setup_hub(
            data.to_string_lossy().into_owned(), "new-password".into(), "new-player-token".into(),
            8443, String::new(), String::new(), Some(false), None,
        ));
        let saved = std::fs::read(&config).unwrap();
        std::fs::remove_file(&config).unwrap();
        std::fs::remove_dir(&data).unwrap();
        assert!(result.unwrap_err().contains("already has a hub configuration"));
        assert_eq!(saved, original);
    }

    #[test]
    fn setup_arguments_round_trip_through_a_process() {
        for path in [r"C:\Kestrel", "C:\\Kestrel\\", "C:\\Team's display folder\\", r#"C:\quote"and\tail\"#] {
            let output = std::process::Command::new("python")
                .args(["-c", "import json,sys; print(json.dumps(sys.argv[1:]))"])
                .raw_arg(format!("--hub {}", windows_argument(path)))
                .output().unwrap();
            assert!(output.status.success());
            assert_eq!(serde_json::from_slice::<Value>(&output.stdout).unwrap(), serde_json::json!(["--hub",path]));
        }
    }

    #[test]
    fn fresh_setup_refuses_a_folder_with_other_files() {
        let unique = std::time::SystemTime::now().duration_since(std::time::UNIX_EPOCH).unwrap().as_nanos();
        let data = std::env::temp_dir().join(format!("kestrel-busy-{}-{unique}", std::process::id()));
        std::fs::create_dir(&data).unwrap();
        std::fs::write(data.join("notes.txt"), b"someone else's file").unwrap();
        let result = tauri::async_runtime::block_on(setup_hub(
            data.to_string_lossy().into_owned(), "new-password".into(), "new-player-token".into(),
            8443, String::new(), String::new(), Some(false), None,
        ));
        let untouched = !data.join("hub.json").exists();
        std::fs::remove_dir_all(&data).unwrap();
        assert!(result.unwrap_err().contains("new or empty folder"));
        assert!(untouched);
    }

    #[test]
    fn encoded_setup_values_reach_powershell_as_data() {
        let value = "C:\\Team's ‘display’ ‚folder‛ $env:TEMP; `whoami` (x)";
        let output = std::process::Command::new("powershell")
            .args(["-NoProfile", "-NonInteractive", "-EncodedCommand", &encoded_command(&format!("[Console]::OutputEncoding = [Text.Encoding]::UTF8; Write-Output {}", ps_literal(value)))])
            .output().unwrap();
        assert!(output.status.success());
        assert_eq!(String::from_utf8(output.stdout).unwrap().trim_end(), value);
    }

    #[test]
    fn setup_script_installs_to_program_files_and_runs_as_local_service() {
        let script = setup_script(std::path::Path::new(r"D:\Kestrel"), std::path::Path::new(r"C:\Apps\kestrel-admin.exe"), &install_dir(), 8443, &json!({}));
        assert!(install_dir().ends_with("Kestrel") && install_dir().starts_with(std::env::var("ProgramFiles").unwrap()));
        assert!(script.contains("'S-1-5-19'") && script.contains("-LogonType ServiceAccount") && script.contains("-RunLevel Limited"));
        assert!(!script.contains("SYSTEM") && !script.contains("Highest") && !script.contains("-File"));
        assert!(script.contains("SetAccessRuleProtection($true, $false)") && script.contains("$acl.SetOwner($admins)"));
        // The hub is reachable from every private network, so screens and admins on other subnets or Wi-Fi get through, but not from the internet.
        assert!(script.contains("-LocalPort 8443 -Profile Any -RemoteAddress LocalSubnet,10.0.0.0/8,172.16.0.0/12,192.168.0.0/16"));
    }

    fn temp_folder(tag: &str) -> std::path::PathBuf {
        let unique = std::time::SystemTime::now().duration_since(std::time::UNIX_EPOCH).unwrap().as_nanos();
        std::env::temp_dir().join(format!("kestrel-{tag}-{}-{unique}", std::process::id()))
    }

    #[test]
    fn new_hub_gets_its_own_certificate_by_default() {
        let data = temp_folder("https");
        let info = new_config(&data, "admin-password", "player-token-0123", 8443, "", "", false).unwrap();
        // The keys and hub.json are never readable by other accounts, even before the elevated step.
        for path in [data.clone(), data.join("tls").join("ca.key"), data.join("hub.json")] {
            let acl = String::from_utf8(std::process::Command::new("icacls").arg(&path).output().unwrap().stdout).unwrap();
            assert!(acl.contains("NT AUTHORITY\\LOCAL SERVICE") && acl.contains("BUILTIN\\Administrators"), "{acl}");
            for other in ["Everyone", "BUILTIN\\Users", "Authenticated Users", "NT AUTHORITY\\SYSTEM"] { assert!(!acl.contains(other), "{other} in {acl}"); }
        }
        let cfg: Value = serde_json::from_str(&std::fs::read_to_string(data.join("hub.json")).unwrap()).unwrap();
        assert_eq!(info["scheme"], "https");
        assert!(cfg["http"].is_null() && cfg["tls_generated"] == true);
        for k in ["cert", "key", "ca"] { assert!(std::path::Path::new(cfg[k].as_str().unwrap()).starts_with(data.join("tls")), "{k}"); }
        let ca = std::fs::read(cfg["ca"].as_str().unwrap()).unwrap();
        assert_eq!(info["ca"].as_str().unwrap().as_bytes(), ca.as_slice());
        assert_eq!(info["fingerprint"].as_str().unwrap(), hub::fingerprint(&ca).unwrap());
        assert_eq!(as_fingerprint(&info["fingerprint"].as_str().unwrap()[..32]).unwrap(), info["fingerprint"].as_str().unwrap()[..32]);
        // The hub certificate chains to the CA and names this PC.
        let chain = openssl::x509::X509::stack_from_pem(&std::fs::read(cfg["cert"].as_str().unwrap()).unwrap()).unwrap();
        let ca = openssl::x509::X509::from_pem(&ca).unwrap();
        assert!(chain[0].verify(&ca.public_key().unwrap()).unwrap());
        let names: Vec<String> = chain[0].subject_alt_names().unwrap().iter().filter_map(|n| n.dnsname().map(str::to_string)).collect();
        assert!(names.contains(&"localhost".to_string()) && names.contains(&std::env::var("COMPUTERNAME").unwrap().to_lowercase()));
        std::fs::remove_dir_all(&data).unwrap();
    }

    #[test]
    fn data_folder_must_belong_to_this_account_or_administrators() {
        let user = "S-1-5-21-1-2-3-1001";
        assert!(owner_allowed(user, user) && owner_allowed("s-1-5-21-1-2-3-1001", user));
        assert!(owner_allowed(ADMINISTRATORS_SID, user));
        for other in ["S-1-5-21-1-2-3-1002", "S-1-5-18", "S-1-1-0", "S-1-5-32-545", ""] { assert!(!owner_allowed(other, user), "{other}"); }
        // A folder another account owns is reported as such (C:\Windows belongs to TrustedInstaller).
        let (me, owner) = user_and_owner(std::path::Path::new(r"C:\Windows")).unwrap();
        assert!(me.starts_with("S-1-5-") && !owner_allowed(&owner, &me), "{owner}");
        // A folder setup makes ends up owned by this account (unelevated) or Administrators (elevated).
        let data = temp_folder("owner");
        std::fs::create_dir_all(&data).unwrap();
        lock_new_folder(&data).unwrap();
        let (me, owner) = user_and_owner(&data).unwrap();
        std::fs::remove_dir_all(&data).unwrap();
        assert!(owner_allowed(&owner, &me), "{owner}");
    }

    #[test]
    fn plain_http_is_only_an_explicit_choice() {
        let data = temp_folder("http");
        let info = new_config(&data, "admin-password", "player-token-0123", 8443, "", "", true).unwrap();
        let cfg: Value = serde_json::from_str(&std::fs::read_to_string(data.join("hub.json")).unwrap()).unwrap();
        assert_eq!(info["scheme"], "http");
        assert_eq!(cfg["http"], true);
        assert_eq!((cfg["cert"].as_str(), info["fingerprint"].as_str()), (Some(""), Some("")));
        assert!(!data.join("tls").exists());
        std::fs::remove_dir_all(&data).unwrap();
        let both = temp_folder("both");
        assert!(new_config(&both, "admin-password", "player-token-0123", 8443, "C:\\cert.pem", "C:\\key.pem", true).unwrap_err().contains("not both"));
        let _ = std::fs::remove_dir_all(&both);
    }

    #[test]
    fn setup_refuses_drive_roots() {
        for path in ["C:\\", "D:/", "C:\\.\\", "C:\\Kestrel\\..\\", "C:"] { assert!(!valid_hub_folder(std::path::Path::new(path)), "{path}"); }
        for path in ["C:\\Kestrel", "C:\\Kestrel\\", "D:/Display files/"] { assert!(valid_hub_folder(std::path::Path::new(path)), "{path}"); }
    }
}
