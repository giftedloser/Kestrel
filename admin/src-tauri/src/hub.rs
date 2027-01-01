//! The Kestrel hub, built into the admin app. Runs headless with `kestrel-admin --hub <data folder>`.
//!
//! Everything lives in the data folder: content/, releases/, shots/, state.json, and hub.json.
use base64::Engine;
use serde_json::{json, Map, Value};
use sha2::{Digest, Sha256};
use std::fs;
use std::io::{Read, Write, Seek, SeekFrom};
use std::path::{Path, PathBuf};
use std::collections::HashMap;
use std::sync::{Arc, Mutex, PoisonError};
use std::time::{SystemTime, UNIX_EPOCH};

#[cfg(test)]
mod tls_tests {
    use super::*;
    use openssl::{asn1::Asn1Time, hash::MessageDigest, pkey::PKey, rsa::Rsa, x509::{X509, X509NameBuilder, extension::{BasicConstraints, KeyUsage, ExtendedKeyUsage, SubjectAlternativeName}}};

    #[test]
    fn renewal_keeps_the_names_of_the_current_certificate() {
        let data = std::env::temp_dir().join(format!("kestrel-renew-{}-{}", std::process::id(), SystemTime::now().duration_since(UNIX_EPOCH).unwrap().as_nanos()));
        let made = generate_tls(&data).unwrap();
        let tls = data.join("tls");
        let ca = X509::from_pem(&fs::read(tls.join("ca.pem")).unwrap()).unwrap();
        let ca_key = PKey::private_key_from_pem(&fs::read(tls.join("ca.key")).unwrap()).unwrap();
        // What setup made on a domain-joined PC, a day from expiry. The hub's own account has no
        // USERDNSDOMAIN, so the domain name can only come from this certificate.
        let mut names = hub_names().0;
        names.insert(1, "signage-hub.corp.example".into());
        issue_hub_cert(&tls, &ca, &ca_key, &names, &["127.0.0.1".into(), "192.0.2.77".into()], 1).unwrap();
        assert!(refresh_tls(&data, &json!({ "tls_generated": true, "cert": made["cert"] })));
        let chain = X509::stack_from_pem(&fs::read(tls.join("hub.pem")).unwrap()).unwrap();
        let renewed = &chain[0];
        assert!(renewed.not_after() > Asn1Time::days_from_now(REISSUE_DAYS).unwrap(), "renewed");
        assert!(renewed.verify(&ca.public_key().unwrap()).unwrap(), "signed by the same CA");
        let dns: Vec<String> = renewed.subject_alt_names().unwrap().iter().filter_map(|n| n.dnsname().map(str::to_string)).collect();
        for name in names { assert!(dns.contains(&name), "{name} missing from {dns:?}"); }
        let ips: Vec<Vec<u8>> = renewed.subject_alt_names().unwrap().iter().filter_map(|n| n.ipaddress().map(<[u8]>::to_vec)).collect();
        assert!(ips.contains(&vec![192, 0, 2, 77]), "an address it covered before stays covered");
        assert!(!refresh_tls(&data, &json!({ "tls_generated": true, "cert": made["cert"] })), "nothing to do the second time");
        fs::remove_dir_all(data).unwrap();
    }

    /// One client that connects and says nothing must not hold up the next one, and a replaced certificate
    /// is used without a restart.
    #[test]
    fn a_silent_client_holds_nobody_up_and_certificates_swap_live() {
        let data = std::env::temp_dir().join(format!("kestrel-silent-{}-{}", std::process::id(), SystemTime::now().duration_since(UNIX_EPOCH).unwrap().as_nanos()));
        let cfg = generate_tls(&data).unwrap();
        let server = Arc::new(tiny_http::Server::https("127.0.0.1:0", ssl_config(&cfg).unwrap()).unwrap());
        let addr = server.server_addr().to_ip().unwrap();
        let answering = server.clone();
        std::thread::spawn(move || for req in answering.incoming_requests() { let _ = req.respond(tiny_http::Response::from_string("ok")); });
        let serial = || {
            let tcp = std::net::TcpStream::connect(addr).unwrap();
            tcp.set_read_timeout(Some(std::time::Duration::from_secs(5))).unwrap();
            let mut client = openssl::ssl::SslConnector::builder(openssl::ssl::SslMethod::tls()).unwrap();
            client.set_verify(openssl::ssl::SslVerifyMode::NONE);
            let mut tls = client.build().configure().unwrap().verify_hostname(false).connect("localhost", tcp).expect("handshake while another client is silent");
            tls.write_all(b"GET / HTTP/1.1\r\nHost: x\r\nConnection: close\r\n\r\n").unwrap();
            let mut reply = [0u8; 12];
            tls.read_exact(&mut reply).unwrap();
            assert_eq!(&reply, b"HTTP/1.1 200");
            tls.ssl().peer_certificate().unwrap().serial_number().to_bn().unwrap().to_hex_str().unwrap().to_string()
        };
        let _silent: Vec<_> = (0..8).map(|_| std::net::TcpStream::connect(addr).unwrap()).collect();
        let first = serial();
        let tls = data.join("tls");
        let ca = X509::from_pem(&fs::read(tls.join("ca.pem")).unwrap()).unwrap();
        let ca_key = PKey::private_key_from_pem(&fs::read(tls.join("ca.key")).unwrap()).unwrap();
        issue_hub_cert(&tls, &ca, &ca_key, &hub_names().0, &hub_names().1, 30).unwrap();
        server.replace_certificate(ssl_config(&cfg).unwrap()).unwrap();
        assert_ne!(serial(), first, "the next connection gets the new certificate");
        fs::remove_dir_all(data).unwrap();
    }

    #[test]
    fn https_checkin_verifies_certificate_and_token() {
        let key = PKey::from_rsa(Rsa::generate(2048).unwrap()).unwrap();
        let mut name = X509NameBuilder::new().unwrap();
        name.append_entry_by_text("CN", "Kestrel test CA").unwrap();
        let name = name.build();
        let mut ca = X509::builder().unwrap();
        ca.set_version(2).unwrap();
        ca.set_serial_number(&openssl::bn::BigNum::from_u32(1).unwrap().to_asn1_integer().unwrap()).unwrap();
        ca.set_subject_name(&name).unwrap();
        ca.set_issuer_name(&name).unwrap();
        ca.set_pubkey(&key).unwrap();
        ca.set_not_before(&Asn1Time::days_from_now(0).unwrap()).unwrap();
        ca.set_not_after(&Asn1Time::days_from_now(1).unwrap()).unwrap();
        ca.append_extension(BasicConstraints::new().critical().ca().build().unwrap()).unwrap();
        ca.append_extension(KeyUsage::new().critical().key_cert_sign().build().unwrap()).unwrap();
        ca.sign(&key, MessageDigest::sha256()).unwrap();
        let ca = ca.build();
        let server_key = PKey::from_rsa(Rsa::generate(2048).unwrap()).unwrap();
        let mut cert = X509::builder().unwrap();
        cert.set_version(2).unwrap();
        cert.set_serial_number(&openssl::bn::BigNum::from_u32(2).unwrap().to_asn1_integer().unwrap()).unwrap();
        cert.set_subject_name(&name).unwrap();
        cert.set_issuer_name(ca.subject_name()).unwrap();
        cert.set_pubkey(&server_key).unwrap();
        cert.set_not_before(&Asn1Time::days_from_now(0).unwrap()).unwrap();
        cert.set_not_after(&Asn1Time::days_from_now(1).unwrap()).unwrap();
        cert.append_extension(BasicConstraints::new().critical().build().unwrap()).unwrap();
        cert.append_extension(KeyUsage::new().digital_signature().key_encipherment().build().unwrap()).unwrap();
        cert.append_extension(ExtendedKeyUsage::new().server_auth().build().unwrap()).unwrap();
        let san = SubjectAlternativeName::new().ip("127.0.0.1").build(&cert.x509v3_context(Some(&ca), None)).unwrap();
        cert.append_extension(san).unwrap();
        cert.sign(&key, MessageDigest::sha256()).unwrap();
        let mut chain = cert.build().to_pem().unwrap();
        chain.extend(ca.to_pem().unwrap());
        let server = tiny_http::Server::https("127.0.0.1:0", tiny_http::SslConfig {
            certificate: chain, private_key: server_key.private_key_to_pem_pkcs8().unwrap(),
        }).unwrap();
        let address = server.server_addr().to_ip().unwrap();
        let data = std::env::temp_dir().join(format!("kestrel-https-{}-{}", std::process::id(), SystemTime::now().duration_since(UNIX_EPOCH).unwrap().as_nanos()));
        let hub = Hub::new(data.clone(), Password::Argon2(hash_password("test-password", &new_salt()).unwrap()), sha256(b"test-token"), HashMap::new(), true).unwrap();
        let worker = std::thread::spawn(move || {
            for _ in 0..2 {
                hub.respond(server.recv_timeout(std::time::Duration::from_secs(10)).unwrap().expect("HTTPS request"));
            }
        });
        tauri::async_runtime::block_on(async {
            let client = reqwest::Client::builder().no_proxy().timeout(std::time::Duration::from_secs(5))
                .add_root_certificate(reqwest::Certificate::from_pem(&ca.to_pem().unwrap()).unwrap()).build().unwrap();
            for (token, expected) in [("wrong-token", 403), ("test-token", 200)] {
                let reply = client.post(format!("https://{address}/api/checkin")).header("X-Kestrel-Token", token)
                    .json(&json!({"host":"TLS-REVIEW", "version":"test"})).send().await.unwrap();
                assert_eq!(reply.status().as_u16(), expected);
                if expected == 200 { assert!(reply.json::<Value>().await.unwrap()["settings"].is_object()); }
            }
        });
        worker.join().unwrap();
        fs::remove_dir_all(data).unwrap();
    }

    #[test]
    fn generated_certificate_is_trusted_through_its_ca_alone() {
        let data = std::env::temp_dir().join(format!("kestrel-gen-tls-{}-{}", std::process::id(), SystemTime::now().duration_since(UNIX_EPOCH).unwrap().as_nanos()));
        let tls = generate_tls(&data).unwrap();
        let ca_pem = fs::read(s(&tls["ca"])).unwrap();
        atomic_json(&data.join("hub.json"), &json!({ "ca": tls["ca"] })).unwrap();
        let server = tiny_http::Server::https("127.0.0.1:0", tiny_http::SslConfig {
            certificate: fs::read(s(&tls["cert"])).unwrap(), private_key: fs::read(s(&tls["key"])).unwrap(),
        }).unwrap();
        let port = server.server_addr().to_ip().unwrap().port();
        let hub = Hub::new(data.clone(), Password::Argon2(hash_password("pw", &new_salt()).unwrap()), sha256(b"tok"), HashMap::new(), true).unwrap();
        let worker = std::thread::spawn(move || {
            for _ in 0..2 { hub.respond(server.recv_timeout(std::time::Duration::from_secs(10)).unwrap().expect("HTTPS request")); }
        });
        tauri::async_runtime::block_on(async {
            // The same TLS stack the players use, trusting nothing but the hub's CA, by name and by address.
            let client = reqwest::Client::builder().no_proxy().tls_built_in_root_certs(false).timeout(std::time::Duration::from_secs(5))
                .add_root_certificate(reqwest::Certificate::from_pem(&ca_pem).unwrap()).build().unwrap();
            let served = client.get(format!("https://localhost:{port}/kestrel-ca.pem")).send().await.unwrap().bytes().await.unwrap();
            assert_eq!(served.as_ref(), ca_pem.as_slice());
            assert_eq!(fingerprint(&served).unwrap(), s(&tls["fingerprint"]));
            let reply = client.post(format!("https://127.0.0.1:{port}/api/checkin")).header("X-Kestrel-Token", "tok").json(&json!({"host":"GEN-TLS"})).send().await.unwrap();
            assert_eq!(reply.status().as_u16(), 200);
        });
        worker.join().unwrap();
        fs::remove_dir_all(data).unwrap();
    }
}

const ONLINE_SECS: f64 = 90.0; // three missed check-ins
// .slide and .link are small JSON files: a built-in message slide, and a web page shown by address.
const MEDIA: [&str; 11] = ["png", "jpg", "jpeg", "gif", "webp", "avif", "svg", "mp4", "webm", "slide", "link"];
const RESOLUTIONS: [&str; 4] = ["1280x720", "1920x1080", "2560x1440", "3840x2160"];
const MAX_BODY: usize = 64 * 1024;
const MAX_UPLOAD: usize = 500 * 1024 * 1024; // base64 in JSON, so about 370MB of files per upload
const MAX_SHOT: usize = 2 * 1024 * 1024;
const MAX_FAILURES: u32 = 10; // wrong passwords or tokens from one address before it waits
const LOCKOUT_SECS: f64 = 300.0;

/// An address with MAX_FAILURES failures in the last LOCKOUT_SECS.
fn over_limit(failures: &Mutex<HashMap<String, (u32, f64)>>, ip: &str) -> bool {
    let mut f = failures.lock().unwrap_or_else(PoisonError::into_inner);
    let t = now();
    f.retain(|_, (_, first)| t - *first < LOCKOUT_SECS);
    f.get(ip).is_some_and(|(n, _)| *n >= MAX_FAILURES)
}

fn count_failure(failures: &Mutex<HashMap<String, (u32, f64)>>, ip: &str) {
    failures.lock().unwrap_or_else(PoisonError::into_inner).entry(ip.to_string()).or_insert((0, now())).0 += 1;
}

const LOCKED_OUT: &[u8] = br#"{"error":"Too many wrong passwords. Wait 5 minutes and try again."}"#;
const GUESS_DELAY: std::time::Duration = std::time::Duration::from_millis(700); // slow down guessing

/// How a password or PIN check went.
#[derive(PartialEq, Debug)]
enum Guess {
    Right,
    Wrong,
    LockedOut,
}
const MAX_SCREENS: usize = 500; // a shared token that leaks can fill the list no further than this
const MAX_CONNECTIONS: usize = 256; // requests served at once; more get a busy reply. Downloads stream, so each one is cheap.
const STREAM_FILE: &str = "x-kestrel/file"; // route() reply type meaning "stream the file at this path"
const STREAM_ZIP: &str = "x-kestrel/zip";
const WRITE_EVERY: f64 = 30.0; // check-ins and screenshots write state.json at most this often
const KEEP_UNUSED_RELEASES: f64 = 86400.0; // snapshots no screen uses are deleted after a day

type Res<T> = Result<T, String>;

fn file_reply(path: PathBuf, ctype: &str) -> std::io::Result<(u16, &'static str, Vec<u8>)> {
    let f = fs::File::open(&path)?;
    if !f.metadata()?.is_file() { return Err(std::io::Error::other("not a file")) }
    Ok((200, STREAM_FILE, json!({"path":path,"ctype":ctype}).to_string().into_bytes()))
}

// A single byte range, including suffix/open-ended forms. Invalid or multiple ranges are refused.
fn byte_range(range: Option<&str>, size: u64) -> Result<(u64,u64,bool), ()> {
    let Some(range) = range else { return Ok((0,size,false)) };
    let (start,end) = range.strip_prefix("bytes=").ok_or(())?.split_once('-').ok_or(())?;
    if size == 0 { return Err(()) }
    let (start,end) = if start.is_empty() {
        let suffix: u64 = end.parse().map_err(|_| ())?;
        if suffix == 0 { return Err(()) }
        (size.saturating_sub(suffix),size-1)
    } else {
        let start: u64 = start.parse().map_err(|_| ())?;
        let end = if end.is_empty() { size-1 } else { end.parse::<u64>().map_err(|_| ())?.min(size-1) };
        if start >= size || end < start { return Err(()) }
        (start,end)
    };
    Ok((start,end-start+1,true))
}

fn stream_response(body: &[u8], zipped: bool, range: Option<&str>) -> std::io::Result<tiny_http::Response<Box<dyn Read + Send>>> {
    let desc: Value = serde_json::from_slice(body)?;
    let path = s(&desc["path"]);
    let mut file = fs::File::open(&path)?;
    let (size, offset, compressed, method) = if zipped {
        let mut archive = zip::ZipArchive::new(file)?;
        let entry = archive.by_name(&s(&desc["entry"])).map_err(|e| match e {
            zip::result::ZipError::FileNotFound => std::io::Error::new(std::io::ErrorKind::NotFound,e),
            _ => std::io::Error::other(e),
        })?;
        if entry.is_dir() { return Err(std::io::Error::new(std::io::ErrorKind::NotFound,"not a file")) }
        let start = entry.data_start().ok_or_else(|| std::io::Error::other("ZIP entry has no data offset"))?;
        let data = (entry.size(),start,entry.compressed_size(),entry.compression());
        drop(entry); drop(archive);
        file = fs::File::open(&path)?;
        data
    } else { (file.metadata()?.len(),0,0,zip::CompressionMethod::Stored) };
    let Ok((start,len,partial)) = byte_range(range,size) else {
        return Ok(tiny_http::Response::from_data(Vec::new()).with_status_code(416)
            .with_header(tiny_http::Header::from_bytes("Content-Range",format!("bytes */{size}")).unwrap())
            .with_header(tiny_http::Header::from_bytes("Accept-Ranges","bytes").unwrap()).boxed());
    };
    let reader: Box<dyn Read + Send> = match method {
        zip::CompressionMethod::Stored => { file.seek(SeekFrom::Start(offset+start))?; Box::new(file.take(len)) },
        zip::CompressionMethod::Deflated => {
            file.seek(SeekFrom::Start(offset))?;
            let mut reader = flate2::read::DeflateDecoder::new(file.take(compressed));
            // Older compressed releases remain readable without loading the entry into memory.
            let skipped = std::io::copy(&mut reader.by_ref().take(start), &mut std::io::sink())?;
            if skipped != start { return Err(std::io::Error::other("truncated ZIP entry")) }
            Box::new(reader.take(len))
        },
        _ => return Err(std::io::Error::other("unsupported ZIP compression")),
    };
    let mut res = tiny_http::Response::new(tiny_http::StatusCode(if partial {206} else {200}), vec![], reader, Some(len as usize), None)
        .with_header(tiny_http::Header::from_bytes("Content-Type",s(&desc["ctype"])).unwrap())
        .with_header(tiny_http::Header::from_bytes("Accept-Ranges","bytes").unwrap());
    if partial { res.add_header(tiny_http::Header::from_bytes("Content-Range",format!("bytes {start}-{}/{size}",start+len-1)).unwrap()); }
    Ok(res)
}

fn defaults() -> Value {
    json!({ "fit": "fit", "rotate": 0, "loop": true, "interval": 10, "resolution": "1920x1080", "zoom": 100 })
}

/// The admin password as stored in hub.json. Hubs set up by 1.1.3 or earlier have an unsalted SHA-256,
/// which is accepted once, at the next successful sign-in, and replaced with Argon2id.
#[derive(Clone)]
pub enum Password {
    Argon2(String),       // a PHC string: $argon2id$v=19$m=19456,t=2,p=1$<salt>$<hash>
    LegacySha256(String), // hex
}

/// A new random salt for this install, in the PHC salt encoding.
pub fn new_salt() -> String {
    let mut buf = [0u8; 16];
    getrandom::getrandom(&mut buf).expect("the OS random number generator");
    argon2::password_hash::SaltString::encode_b64(&buf).expect("16 bytes is a valid salt").to_string()
}

/// Argon2id with the crate's defaults (19 MiB, 2 passes, 1 lane) and this install's salt.
pub fn hash_password(password: &str, salt: &str) -> Res<String> {
    use argon2::PasswordHasher;
    let salt = argon2::password_hash::SaltString::from_b64(salt).map_err(|e| format!("bad password salt: {e}"))?;
    argon2::Argon2::default().hash_password(password.as_bytes(), &salt).map(|h| h.to_string()).map_err(|e| e.to_string())
}

fn argon2_matches(password: &str, phc: &str) -> bool {
    use argon2::PasswordVerifier;
    argon2::password_hash::PasswordHash::new(phc).is_ok_and(|hash| argon2::Argon2::default().verify_password(password.as_bytes(), &hash).is_ok())
}

/// The stored admin password from hub.json, or None if there isn't one.
fn stored_password(cfg: &Value) -> Option<Password> {
    match (cfg["password_argon2"].as_str(), cfg["password_sha256"].as_str()) {
        (Some(phc), _) if !phc.is_empty() => Some(Password::Argon2(phc.to_string())),
        (_, Some(hex)) if !hex.is_empty() => Some(Password::LegacySha256(hex.to_string())),
        _ => None,
    }
}

pub fn sha256(s: &[u8]) -> String {
    Sha256::digest(s).iter().map(|b| format!("{b:02x}")).collect()
}

fn now() -> f64 {
    SystemTime::now().duration_since(UNIX_EPOCH).map(|d| d.as_secs_f64()).unwrap_or(0.0)
}

fn atomic_json(path: &Path, value: &Value) -> Res<()> {
    let tmp = path.with_extension(format!("{}.tmp", random_hex(8)));
    let result = (|| {
        let mut file = fs::OpenOptions::new().write(true).create_new(true).open(&tmp).map_err(|e| e.to_string())?;
        file.write_all(serde_json::to_string_pretty(value).map_err(|e| e.to_string())?.as_bytes()).map_err(|e| e.to_string())?;
        file.sync_all().map_err(|e| e.to_string())?;
        drop(file);
        fs::rename(&tmp, path).map_err(|e| e.to_string())
    })();
    if result.is_err() { let _ = fs::remove_file(&tmp); }
    result
}

fn validate_state(state: &Value) -> Res<()> {
    let players = state["players"].as_object().ok_or("players must be an object")?;
    for (host, p) in players {
        if !valid_host(host) || !p.is_object() { return Err(format!("invalid player {host:?}")); }
        for key in ["content", "release"] {
            if !p[key].is_null() && !p[key].as_str().is_some_and(|v| if key == "content" { valid_name(v) } else { valid_release(v) }) {
                return Err(format!("invalid {key} for {host}"));
            }
        }
        for key in ["schedule", "history"] {
            if p[key].is_null() { continue; }
            let entries = p[key].as_array().ok_or(format!("invalid {key} for {host}"))?;
            for entry in entries {
                if !entry.is_object() || !entry["content"].as_str().is_some_and(valid_name) || !entry["release"].as_str().is_some_and(valid_release) {
                    return Err(format!("invalid {key} entry for {host}"));
                }
                if key == "schedule" && (!entry["days"].as_array().is_some_and(|days| !days.is_empty() && days.iter().all(|d| d.as_i64().is_some_and(|d| (0..=6).contains(&d))))
                    || !entry["start"].as_str().is_some_and(valid_time) || !entry["end"].as_str().is_some_and(valid_time)) {
                    return Err(format!("invalid schedule time for {host}"));
                }
            }
        }
        if !p["settings"].is_null() && !p["settings"].is_object() { return Err(format!("invalid settings for {host}")); }
    }
    Ok(())
}

fn part_ok(p: &str, max: usize) -> bool {
    let mut c = p.chars();
    !p.is_empty() && p.len() <= max && c.next().is_some_and(|f| f.is_ascii_alphanumeric()) && c.all(|x| x.is_ascii_alphanumeric() || "._-".contains(x))
}

fn valid_host(h: &str) -> bool {
    !h.is_empty() && h.len() <= 63 && h.chars().all(|c| c.is_ascii_alphanumeric() || "._-".contains(c))
}

fn valid_release(rid: &str) -> bool {
    let Some((name, hash)) = rid.rsplit_once('-') else { return false };
    !name.is_empty()
        && name.chars().all(|c| c.is_ascii_alphanumeric() || "._-".contains(c))
        && hash.len() == 12
        && hash.chars().all(|c| c.is_ascii_digit() || ('a'..='f').contains(&c))
}

/// Content names look like `harbor-grill/lunch`: at most one folder deep.
fn valid_name(n: &str) -> bool {
    let parts: Vec<&str> = n.split('/').collect();
    (1..=2).contains(&parts.len()) && parts.iter().all(|p| part_ok(p, 63))
}

/// A name Windows would change or refuse: it drops a dot or space at the end, and a few names are devices.
fn windows_refuses(part: &str) -> bool {
    let stem = part.split('.').next().unwrap_or("").trim_end().to_ascii_lowercase();
    part.ends_with(['.', ' ']) || part.chars().any(|c| c.is_control() || "<>\"|?*".contains(c))
        || ["con", "prn", "aux", "nul"].contains(&stem.as_str())
        || (stem.len() == 4 && (stem.starts_with("com") || stem.starts_with("lpt")) && stem.ends_with(|c: char| c.is_ascii_digit() && c != '0'))
}

/// A relative file path inside a content folder. No absolute paths, no "..", no drive letters.
fn safe_rel(path: &str) -> Res<String> {
    let norm = path.replace('\\', "/");
    if norm.split('/').any(|p| p.is_empty() || p == "." || p == ".." || p.contains(':')) {
        return Err(format!("bad file path {path:?}"));
    }
    Ok(norm)
}

/// Finishes what an upload or snapshot left behind when the PC or the hub stopped in the middle of it: puts
/// the previous copy back if the new one never landed, then clears the leftovers.
fn recover_uploads(data: &Path) {
    let id = |name: &str, end: &str| name.strip_prefix("upload-").and_then(|n| n.strip_suffix(end)).filter(|n| n.len() == 16 && n.bytes().all(|b| b.is_ascii_hexdigit())).map(str::to_string);
    let names: Vec<String> = fs::read_dir(data).into_iter().flatten().flatten().map(|e| e.file_name().to_string_lossy().into_owned()).collect();
    for stamp in names.iter().filter_map(|n| id(n, ".json")) {
        let (swap, old) = (data.join(format!("upload-{stamp}.json")), data.join(format!("upload-{stamp}-old")));
        let name = fs::read(&swap).ok().and_then(|b| serde_json::from_slice::<Value>(&b).ok()).map(|v| s(&v["name"])).filter(|n| valid_name(n));
        let Some(name) = name else { continue };
        let dest = data.join("content").join(&name);
        if old.is_dir() && !dest.exists() {
            match fs::rename(&old, &dest) {
                Ok(()) => log(data, &format!("an upload to {name} was cut off, so the previous copy is back")),
                Err(e) => { log(data, &format!("couldn't put {name} back from {}: {e}", old.display())); continue }
            }
        }
        let _ = fs::remove_dir_all(&old);
        let _ = fs::remove_file(&swap);
    }
    for stamp in names.iter().filter_map(|n| id(n, "")) { let _ = fs::remove_dir_all(data.join(format!("upload-{stamp}"))); }
    for e in fs::read_dir(data.join("releases")).into_iter().flatten().flatten() {
        if e.path().extension().is_some_and(|x| x == "tmp") { let _ = fs::remove_file(e.path()); }
    }
}

fn is_media(name: &str) -> bool {
    name.rsplit_once('.').is_some_and(|(_, ext)| MEDIA.contains(&ext.to_ascii_lowercase().as_str()))
}

fn top_files(dir: &Path) -> Vec<String> {
    let mut v: Vec<String> = fs::read_dir(dir).into_iter().flatten().flatten().filter(|e| e.path().is_file()).map(|e| e.file_name().to_string_lossy().into_owned()).collect();
    v.sort();
    v
}

/// Legacy slide assets play alone only when explicitly selected in playlist.json.
fn playlist_files(mut files: Vec<String>, plan: &Value, read: impl Fn(&str) -> Option<Value>) -> Vec<String> {
    let mut assets = std::collections::HashSet::new();
    for file in files.iter().filter(|file| file.to_ascii_lowercase().ends_with(".slide")) {
        if let Some(slide) = read(file) {
            for key in ["logo", "backgroundImage"] {
                if let Some(asset) = slide[key].as_str() { assets.insert(asset.to_string()); }
            }
        }
    }
    files.retain(|file| !assets.contains(file) || plan["items"].as_array().into_iter().flatten().any(|item| item["file"].as_str() == Some(file.as_str())));
    files.sort();
    files
}

fn is_content(dir: &Path) -> bool {
    dir.join("index.html").is_file() || top_files(dir).iter().any(|f| is_media(f))
}

/// Every file under `dir`, as (relative posix path, full path), sorted.
fn walk(dir: &Path) -> Vec<(String, PathBuf)> {
    fn go(base: &Path, dir: &Path, out: &mut Vec<(String, PathBuf)>) {
        for e in fs::read_dir(dir).into_iter().flatten().flatten() {
            let p = e.path();
            if p.is_dir() {
                go(base, &p, out);
            } else if p.is_file() {
                let rel = p.strip_prefix(base).unwrap_or(&p).to_string_lossy().replace('\\', "/");
                out.push((rel, p));
            }
        }
    }
    let mut out = Vec::new();
    go(dir, dir, &mut out);
    out.sort();
    out
}

fn dirs(dir: &Path) -> Vec<String> {
    fn go(base: &Path, dir: &Path, out: &mut Vec<String>) {
        for e in fs::read_dir(dir).into_iter().flatten().flatten() {
            let p = e.path();
            if p.is_dir() {
                out.push(p.strip_prefix(base).unwrap_or(&p).to_string_lossy().replace('\\', "/"));
                go(base, &p, out);
            }
        }
    }
    let mut out = Vec::new();
    go(dir, dir, &mut out);
    out.sort(); // parents sort before their children
    out
}

fn mime(name: &str) -> &'static str {
    match name.rsplit('.').next().unwrap_or("").to_ascii_lowercase().as_str() {
        "html" | "htm" => "text/html",
        "css" => "text/css",
        "js" | "mjs" => "text/javascript",
        "json" => "application/json",
        "pdf" => "application/pdf",
        "svg" => "image/svg+xml",
        "png" => "image/png",
        "jpg" | "jpeg" => "image/jpeg",
        "gif" => "image/gif",
        "webp" => "image/webp",
        "avif" => "image/avif",
        "mp4" => "video/mp4",
        "webm" => "video/webm",
        _ => "application/octet-stream",
    }
}

fn s(v: &Value) -> String {
    v.as_str().unwrap_or("").to_string()
}

pub struct Hub {
    data: PathBuf,
    password: Mutex<Password>,
    // Argon2 is slow on purpose, and the admin app signs every request. After one successful check, a
    // keyed SHA-256 of the password (key random per process, kept in memory only) confirms it quickly.
    verified: Mutex<Option<String>>,
    verify_key: String,
    token_hash: Mutex<String>, // replaced by New token in Settings
    lock: Mutex<()>, // ponytail: one lock around state.json, fine for dozens of screens
    content_lock: Mutex<()>, // content folder writes, so a big upload doesn't hold up check-ins
    guessing: Mutex<()>, // one password or PIN check at a time
    failures: Mutex<HashMap<String, (u32, f64)>>, // failed sign-ins per address: count, first failure
    pin_failures: Mutex<HashMap<String, (u32, f64)>>, // wrong web player PINs per address, kept apart so they never lock out admins
    tls: bool,
    sessions: Mutex<HashMap<String, f64>>, // browser admin sign-ins: token -> expiry
    preview_keys: Mutex<HashMap<String, f64>>, // read-only library previews: key -> expiry
    // player-tokens.json: each screen's own token, issued at pairing. host -> { sha256 | pending, issued,
    // paired, revoked }. The shared token still works for a screen until it has its own.
    tokens: Mutex<Value>,
    cache: Mutex<(Option<Value>, f64)>,    // state.json in memory, and when it was last written
    assets: HashMap<String, Vec<u8>>,       // the admin app's web files, for the browser admin
}

/// Who a player token speaks for: one screen's own token, the shared token, or nobody.
enum PlayerAuth {
    Own(String),
    Shared,
    None,
}

/// A response with headers beyond the usual ones (cookies, redirects, caching).
struct Reply {
    status: u16,
    ctype: &'static str,
    body: Vec<u8>,
    headers: Vec<(&'static str, String)>,
}

/// For library pages shown by the web player. No allow-same-origin: content never acts as the hub.
const CONTENT_SANDBOX: &str = "sandbox allow-scripts allow-forms allow-popups";
const PAGE_KEYS: &str = include_str!("../../../player-app/src/page-keys.js");

/// Adds the script that hands the player's own keys back to it. After the doctype, so the page keeps its layout mode.
fn with_page_keys(page: &[u8]) -> Vec<u8> {
    let start = if page.starts_with(&[0xEF, 0xBB, 0xBF]) { 3 } else { 0 };
    let head: String = page[start..].iter().take(512).map(|b| b.to_ascii_lowercase() as char).collect();
    let blank = head.len() - head.trim_start().len();
    let at = start + if head.trim_start().starts_with("<!doctype") { head[blank..].find('>').map_or(0, |i| blank + i + 1) } else { 0 };
    [&page[..at], b"<script>", PAGE_KEYS.as_bytes(), b"</script>", &page[at..]].concat()
}

const SESSION_SECS: f64 = 12.0 * 3600.0;
const STAGE: &str = include_str!("../../../player-app/src/stage.html");

fn random_hex(bytes: usize) -> String {
    let mut buf = vec![0u8; bytes];
    getrandom::getrandom(&mut buf).expect("the OS random number generator");
    buf.iter().map(|b| format!("{b:02x}")).collect()
}

/// A short code for a screen's web player link, easy to type on a TV remote. No 0/O or 1/I/L.
fn random_code() -> String {
    const ALPHABET: &[u8] = b"23456789ABCDEFGHJKMNPQRSTUVWXYZ";
    let mut buf = [0u8; 8];
    getrandom::getrandom(&mut buf).expect("the OS random number generator");
    buf.iter().map(|b| ALPHABET[*b as usize % ALPHABET.len()] as char).collect()
}

/// Which release a screen should show for this day (0 is Monday) and time. Same rules as the player:
/// the first matching slot wins, overnight slots count from the day they start.
fn pick(schedule: &Value, main: Option<&str>, day: i64, hhmm: &str, have: &dyn Fn(&str) -> bool) -> Option<String> {
    for slot in schedule.as_array().into_iter().flatten() {
        let (Some(start), Some(end), Some(rid)) = (slot["start"].as_str(), slot["end"].as_str(), slot["release"].as_str()) else { continue };
        let on = |d: i64| slot["days"].as_array().is_some_and(|ds| ds.iter().any(|x| x.as_i64() == Some(d)));
        let hit = if start < end { on(day) && hhmm >= start && hhmm < end } else { (on(day) && hhmm >= start) || (on((day + 6) % 7) && hhmm < end) };
        if hit && valid_release(rid) && have(rid) {
            return Some(rid.to_string());
        }
    }
    main.filter(|r| valid_release(r) && have(r)).map(str::to_string)
}

impl Hub {
    pub fn new(data: PathBuf, password: Password, token_hash: String, assets: HashMap<String, Vec<u8>>, tls: bool) -> Res<Self> {
        let path = data.join("state.json");
        let recovery = |why: String| format!("Can't recover {}: {why}. The original is preserved. Restore a valid state.json before starting this hub.", path.display());
        let state = match fs::read(&path) {
            Ok(bytes) => {
                let state: Value = serde_json::from_slice(&bytes).map_err(|e| recovery(e.to_string()))?;
                validate_state(&state).map_err(recovery)?;
                state
            }
            Err(e) if e.kind() == std::io::ErrorKind::NotFound => json!({ "players": {} }),
            Err(e) => return Err(recovery(e.to_string())),
        };
        fs::create_dir_all(data.join("content")).map_err(|e| e.to_string())?;
        fs::create_dir_all(data.join("releases")).map_err(|e| e.to_string())?;
        recover_uploads(&data);
        let tokens_path = data.join("player-tokens.json");
        let tokens = match fs::read(&tokens_path) {
            Ok(bytes) => serde_json::from_slice::<Value>(&bytes).ok().filter(|t| t.as_object().is_some_and(|o| o.values().all(Value::is_object)))
                .ok_or_else(|| format!("Can't read {}. The original is preserved. Restore a valid copy, or remove it and pair every screen again.", tokens_path.display()))?,
            Err(e) if e.kind() == std::io::ErrorKind::NotFound => json!({}),
            Err(e) => return Err(format!("Can't read {}: {e}", tokens_path.display())),
        };
        Ok(Hub { data, tokens: Mutex::new(tokens), password: Mutex::new(password), verified: Mutex::new(None), verify_key: random_hex(32), token_hash: Mutex::new(token_hash), lock: Mutex::new(()), content_lock: Mutex::new(()), guessing: Mutex::new(()), failures: Mutex::new(HashMap::new()), pin_failures: Mutex::new(HashMap::new()), tls, cache: Mutex::new((Some(state), 0.0)), sessions: Mutex::new(HashMap::new()), preview_keys: Mutex::new(HashMap::new()), assets })
    }

    fn config(&self) -> Value {
        fs::read_to_string(self.data.join("hub.json")).ok().and_then(|t| serde_json::from_str(&t).ok()).unwrap_or(json!({}))
    }

    /// The player token, if this hub knows it. Hubs set up before 1.1.1 only kept its hash.
    fn token(&self) -> Option<String> {
        std::env::var("KESTREL_TOKEN").ok().filter(|t| !t.is_empty()).or_else(|| self.config()["token"].as_str().map(str::to_string))
    }

    /// Makes a new player token and starts using it now. Every screen needs the new one.
    fn new_token(&self) -> Res<String> {
        if std::env::var("KESTREL_TOKEN").is_ok_and(|t| !t.is_empty()) {
            return Err("This hub's token comes from KESTREL_TOKEN. Change it there.".into());
        }
        let _g = self.lock.lock().unwrap_or_else(PoisonError::into_inner);
        let token = random_hex(18);
        let mut cfg = self.config();
        cfg["token_sha256"] = json!(sha256(token.as_bytes()));
        cfg["token"] = json!(token);
        atomic_json(&self.data.join("hub.json"), &cfg)?;
        *self.token_hash.lock().unwrap_or_else(|e| e.into_inner()) = sha256(token.as_bytes());
        Ok(token)
    }

    fn password_tag(&self, password: &str) -> String {
        sha256(format!("{}\0{password}", self.verify_key).as_bytes())
    }

    fn already_verified(&self, password: &str) -> bool {
        self.verified.lock().unwrap_or_else(PoisonError::into_inner).as_deref().is_some_and(|t| same(t, &self.password_tag(password)))
    }

    /// Checks the admin password. A legacy SHA-256 match is accepted this once, and the password is
    /// rehashed with Argon2id and this install's salt, and saved, before the reply goes out.
    fn password_ok(&self, password: &str) -> bool {
        if password.is_empty() { return false }
        if self.already_verified(password) { return true }
        let current = self.password.lock().unwrap_or_else(PoisonError::into_inner).clone();
        let ok = match current {
            Password::Argon2(phc) => argon2_matches(password, &phc),
            Password::LegacySha256(hex) => same(&sha256(password.as_bytes()), &hex) && self.upgrade_password(password),
        };
        if ok { *self.verified.lock().unwrap_or_else(PoisonError::into_inner) = Some(self.password_tag(password)) }
        ok
    }

    /// Replaces a legacy SHA-256 password in hub.json with Argon2id. True once the new hash is in use.
    fn upgrade_password(&self, password: &str) -> bool {
        let _g = self.lock.lock().unwrap_or_else(PoisonError::into_inner);
        if let Password::Argon2(phc) = &*self.password.lock().unwrap_or_else(PoisonError::into_inner) {
            return argon2_matches(password, phc); // another sign-in upgraded it first
        }
        let result = (|| -> Res<String> {
            let mut cfg = self.config();
            let salt = cfg["password_salt"].as_str().filter(|s| !s.is_empty()).map(str::to_string).unwrap_or_else(new_salt);
            let phc = hash_password(password, &salt)?;
            cfg["password_salt"] = json!(salt);
            cfg["password_argon2"] = json!(phc);
            cfg.as_object_mut().ok_or("hub.json isn't an object")?.remove("password_sha256");
            atomic_json(&self.data.join("hub.json"), &cfg)?;
            Ok(phc)
        })();
        match result {
            Ok(phc) => {
                *self.password.lock().unwrap_or_else(PoisonError::into_inner) = Password::Argon2(phc);
                log(&self.data, "admin password rehashed with Argon2id");
                true
            }
            Err(e) => {
                // Refused rather than left on the old hash: the next sign-in tries again.
                log(&self.data, &format!("couldn't rehash the admin password: {e}"));
                false
            }
        }
    }

    // ---------- per-screen tokens ----------

    fn save_tokens(&self, tokens: &Value) -> Res<()> {
        atomic_json(&self.data.join("player-tokens.json"), tokens)
    }

    /// Who a player token speaks for. A screen's own token is confirmed the first time it's used, and from
    /// then on that screen no longer accepts the shared token.
    fn player_auth(&self, token: &str) -> PlayerAuth {
        if token.is_empty() { return PlayerAuth::None }
        let hash = sha256(token.as_bytes());
        let mut tokens = self.tokens.lock().unwrap_or_else(PoisonError::into_inner);
        let mut found = None;
        for (host, t) in tokens.as_object().into_iter().flatten() {
            if t["sha256"].as_str().is_some_and(|h| same(h, &hash)) { found = Some((host.clone(), false)) }
            if t["pending"].as_str().is_some_and(|h| same(h, &hash)) { found = Some((host.clone(), true)) }
        }
        if let Some((host, pending)) = found {
            if pending {
                let mut next = tokens.clone();
                let t = &mut next[&host];
                t["sha256"] = json!(hash);
                t["paired"] = json!(now());
                t.as_object_mut().map(|o| o.remove("pending"));
                if let Err(e) = self.save_tokens(&next) {
                    log(&self.data, &format!("couldn't save the pairing for {host}: {e}"));
                    return PlayerAuth::None;
                }
                *tokens = next;
                log(&self.data, &format!("{host} paired with its own token"));
            }
            return PlayerAuth::Own(host);
        }
        if same(&hash, &self.token_hash.lock().unwrap_or_else(PoisonError::into_inner)) { PlayerAuth::Shared } else { PlayerAuth::None }
    }

    /// Whether a token may act as this screen: its own token, or the shared one while it has no own token
    /// and hasn't been revoked.
    fn may_act_as(&self, auth: &PlayerAuth, host: &str) -> bool {
        match auth {
            PlayerAuth::Own(own) => own == host,
            PlayerAuth::Shared => {
                let tokens = self.tokens.lock().unwrap_or_else(PoisonError::into_inner);
                let t = &tokens[host];
                t["revoked"].as_bool() != Some(true) && !t["sha256"].is_string()
            }
            PlayerAuth::None => false,
        }
    }

    /// Pairing: a screen that checks in with the shared token and asks for its own gets one. It counts once
    /// the screen uses it, so a lost reply only means a new one next time.
    fn issue_player_token(&self, host: &str) -> Res<String> {
        let mut tokens = self.tokens.lock().unwrap_or_else(PoisonError::into_inner);
        let token = random_hex(32);
        let mut next = tokens.clone();
        next[host] = json!({ "pending": sha256(token.as_bytes()), "issued": now() });
        self.save_tokens(&next)?;
        *tokens = next;
        Ok(token)
    }

    /// Settings: revoke a screen (its own token stops working and the shared token can't pair it again), or
    /// allow it to pair again. Forgetting a screen removes its entry too.
    fn set_player_token(&self, op: &str, host: &str) -> Res<Value> {
        if !valid_host(host) { return Err(format!("unknown player {host:?}")) }
        let mut tokens = self.tokens.lock().unwrap_or_else(PoisonError::into_inner);
        let mut next = tokens.clone();
        match op {
            "revoke" => next[host] = json!({ "revoked": true, "revoked_at": now() }),
            "allow" | "forget" => { next.as_object_mut().map(|o| o.remove(host)); }
            _ => return Err("not found".into()),
        }
        self.save_tokens(&next)?;
        *tokens = next;
        log(&self.data, &format!("player token {op} {host}"));
        Ok(json!({ "ok": true }))
    }

    fn pairing(&self, host: &str) -> &'static str {
        let tokens = self.tokens.lock().unwrap_or_else(PoisonError::into_inner);
        let t = &tokens[host];
        if t["revoked"].as_bool() == Some(true) { "revoked" } else if t["sha256"].is_string() { "own" } else if t["pending"].is_string() { "pairing" } else { "shared" }
    }

    /// Checks a password from this address. Only one new password is worked on at a time and its result is
    /// counted before the next starts, so guesses sent together can't slip past the limit.
    fn try_password(&self, ip: &str, password: &str) -> Guess {
        if over_limit(&self.failures, ip) { return Guess::LockedOut }
        if self.already_verified(password) { return Guess::Right }
        let turn = self.guessing.lock().unwrap_or_else(PoisonError::into_inner);
        if over_limit(&self.failures, ip) { return Guess::LockedOut }
        if self.password_ok(password) { return Guess::Right }
        count_failure(&self.failures, ip);
        drop(turn);
        std::thread::sleep(GUESS_DELAY);
        Guess::Wrong
    }

    /// Checks a web player PIN the same way. A separate count from passwords, so wrong PINs on a screen never
    /// lock admins out of signing in from the same address.
    fn try_pin(&self, ip: &str, pin: &str) -> Guess {
        let turn = self.guessing.lock().unwrap_or_else(PoisonError::into_inner);
        if over_limit(&self.pin_failures, ip) { return Guess::LockedOut }
        if !self.options_pin().is_object() || self.options_pin_ok(pin) { return Guess::Right }
        count_failure(&self.pin_failures, ip);
        drop(turn);
        std::thread::sleep(GUESS_DELAY);
        Guess::Wrong
    }

    fn cookie_flags(&self) -> &'static str {
        if self.tls { "HttpOnly; SameSite=Strict; Secure; Path=/" } else { "HttpOnly; SameSite=Strict; Path=/" }
    }

    fn session_ok(&self, token: &str) -> bool {
        let mut sessions = self.sessions.lock().unwrap_or_else(PoisonError::into_inner);
        let t = now();
        sessions.retain(|_, exp| *exp > t);
        match sessions.get_mut(token) {
            Some(exp) => {
                *exp = t + SESSION_SECS; // stay signed in while in use
                true
            }
            None => false,
        }
    }

    // ---------- web player ----------

    fn zip_names(&self, rid: &str) -> Vec<String> {
        fs::File::open(self.data.join("releases").join(format!("{rid}.zip")))
            .ok()
            .and_then(|f| zip::ZipArchive::new(f).ok())
            .map(|z| z.file_names().filter_map(|n| n.ok().map(|n| n.into_owned())).collect())
            .unwrap_or_default()
    }

    fn zip_file(&self, rid: &str, name: &str) -> Option<Vec<u8>> {
        let f = fs::File::open(self.data.join("releases").join(format!("{rid}.zip"))).ok()?;
        let mut z = zip::ZipArchive::new(f).ok()?;
        let mut entry = z.by_name(name).ok()?;
        let mut buf = Vec::new();
        entry.read_to_end(&mut buf).ok()?;
        Some(buf)
    }

    /// What the stage page needs for a release, read straight from its zip: kind, files, and playlist items.
    fn release_view(&self, rid: &str) -> (String, Vec<String>, Vec<Value>) {
        let names = self.zip_names(rid);
        if names.iter().any(|n| n == "index.html") {
            return ("page".into(), vec![], vec![]);
        }
        let plan: Value = self.zip_file(rid, "playlist.json").and_then(|b| serde_json::from_slice(&b).ok()).unwrap_or(json!({}));
        let files = playlist_files(names.iter().filter(|n| !n.contains('/') && is_media(n)).cloned().collect(), &plan,
            |file| self.zip_file(rid, file).and_then(|b| serde_json::from_slice(&b).ok()));
        let mut order: Vec<(String, Option<i64>)> = plan["items"].as_array().into_iter().flatten()
            .filter_map(|i| Some((i["file"].as_str()?.to_string(), i["seconds"].as_i64())))
            .filter(|(f, _)| files.contains(f))
            .collect();
        for f in &files {
            if !order.iter().any(|(o, _)| o == f) {
                order.push((f.clone(), None));
            }
        }
        let items = order.into_iter().map(|(file, secs)| {
            let ext = file.rsplit('.').next().unwrap_or("").to_ascii_lowercase();
            let kind = match ext.as_str() { "mp4" | "webm" => "video", "slide" => "slide", "link" => "link", _ => "image" };
            let mut v = json!({ "file": file, "kind": kind, "seconds": secs.filter(|s| (2..=3600).contains(s)) });
            if kind == "slide" || kind == "link" {
                v["data"] = self.zip_file(rid, &file).and_then(|b| serde_json::from_slice(&b).ok()).unwrap_or(json!({}));
            }
            v
        }).collect();
        let kind = if files.is_empty() { "none" } else { "playlist" };
        (kind.into(), files, items)
    }

    /// The screen that owns a web player code, and the release it should show right now.
    fn web_screen(&self, state: &Value, code: &str) -> Option<(String, Option<String>)> {
        use chrono::Datelike;
        let (host, p) = state["players"].as_object()?.iter().find(|(_, p)| p["web_code"].as_str() == Some(code))?;
        let now = chrono::Local::now();
        let have = |r: &str| self.data.join("releases").join(format!("{r}.zip")).is_file();
        let rid = pick(&p["schedule"], p["release"].as_str(), now.weekday().num_days_from_monday() as i64, &now.format("%H:%M").to_string(), &have);
        Some((host.clone(), rid))
    }

    /// A fingerprint of everything that should reload a web player when it changes.
    /// Setting or removing the options PIN counts too, so the screen picks it up.
    fn web_sig(&self, state: &Value, host: &str, rid: &Option<String>) -> String {
        let p = &state["players"][host];
        let pin = &self.config()["options_pin"]["sha256"];
        sha256(json!([rid, merged(&p["settings"]), alert_for(state, host)["id"], p["reload"], pin]).to_string().as_bytes())[..16].to_string()
    }

    // ---------- options panel PIN ----------
    //
    // hub.json "options_pin": { "salt", "sha256" } where sha256 is of "<salt>:<pin>". Players get it at
    // check-in and check a PIN locally, so the lock works while the hub is down. The web player asks the
    // hub instead, at /p/<code>/unlock, with the same lockout as passwords.

    /// Sets the PIN for every screen's options panel, or removes it with an empty PIN.
    fn set_options_pin(&self, pin: &str) -> Res<Value> {
        let pin = pin.trim();
        if (!pin.is_empty() && !(4..=8).contains(&pin.len())) || !pin.chars().all(|c| c.is_ascii_digit()) {
            return Err("Use 4 to 8 digits for the PIN, so it can be typed on a TV remote.".into());
        }
        let _g = self.lock.lock().unwrap_or_else(PoisonError::into_inner);
        let mut cfg = self.config();
        if pin.is_empty() {
            cfg.as_object_mut().ok_or("hub.json isn't an object")?.remove("options_pin");
        } else {
            let salt = random_hex(16);
            cfg["options_pin"] = json!({ "salt": salt, "sha256": sha256(format!("{salt}:{pin}").as_bytes()) });
        }
        atomic_json(&self.data.join("hub.json"), &cfg)?;
        log(&self.data, if pin.is_empty() { "options PIN removed" } else { "options PIN set" });
        Ok(json!({ "ok": true }))
    }

    fn options_pin(&self) -> Value {
        let pin = self.config()["options_pin"].clone();
        if pin["salt"].is_string() && pin["sha256"].is_string() { pin } else { Value::Null }
    }

    fn options_pin_ok(&self, pin: &str) -> bool {
        let stored = self.options_pin();
        stored.is_object() && same(&sha256(format!("{}:{pin}", s(&stored["salt"])).as_bytes()), &s(&stored["sha256"]))
    }

    /// A web player counts as a check-in, so it shows up as online in the admin app.
    fn web_checkin(&self, host: &str, rid: &Option<String>, ip: String, overridden: Option<bool>) {
        let _g = self.lock.lock().unwrap_or_else(PoisonError::into_inner);
        let mut state = self.load();
        let p = &mut state["players"][host];
        if !p.is_object() {
            return;
        }
        let mut have: Vec<Value> = p["schedule"].as_array().into_iter().flatten().map(|r| r["release"].clone()).collect();
        have.push(p["release"].clone());
        p["seen"] = json!(now());
        p["ip"] = json!(ip);
        p["player"] = json!("web");
        p["version"] = p["release"].clone();
        p["showing"] = json!(rid);
        p["have"] = json!(have);
        if let Some(overridden) = overridden { p["override"] = json!(overridden); }
        let _ = self.save_soon(&state);
    }

    fn web(&self, req: &mut tiny_http::Request) -> Option<Reply> {
        let url = req.url().to_string();
        let path = url.split('?').next().unwrap_or("").to_string();
        let get = *req.method() == tiny_http::Method::Get;
        let ip = req.remote_addr().map(|a| a.ip().to_string()).unwrap_or_default();
        let html = |body: String| Reply { status: 200, ctype: "text/html; charset=utf-8", body: body.into_bytes(), headers: vec![("Cache-Control", "no-store".into())] };
        let redirect = |to: &str| Reply { status: 302, ctype: "text/plain", body: vec![], headers: vec![("Location", to.to_string())] };
        let not_found = || Reply { status: 404, ctype: "text/plain", body: b"not found".to_vec(), headers: vec![] };

        if get && (path == "/" || path == "/admin") {
            return Some(redirect("/admin/"));
        }
        if get && path.starts_with("/admin/") {
            let rel = &path[7..];
            let key = if rel.is_empty() || !rel.contains('.') { "/index.html".to_string() } else { format!("/{rel}") };
            return Some(match self.assets.get(&key) {
                Some(body) => Reply {
                    status: 200,
                    ctype: if key.ends_with(".html") { "text/html; charset=utf-8" } else if key.ends_with(".mjs") { "text/javascript" } else { mime(&key) },
                    body: body.clone(),
                    headers: vec![
                        ("Cache-Control", if key.starts_with("/assets/") { "public, max-age=31536000, immutable".into() } else { "no-store".into() }),
                        ("Content-Security-Policy", "frame-ancestors 'none'".into()), // no other site can put the admin inside itself
                        ("X-Frame-Options", "DENY".into()),
                        ("Referrer-Policy", "no-referrer".into()),
                    ],
                },
                None => not_found(),
            });
        }
        // The CA that signs this hub's own certificate. Public: screens check it against its fingerprint.
        if get && path == "/kestrel-ca.pem" {
            let ca = s(&self.config()["ca"]);
            return Some(match fs::read(&ca) {
                Ok(pem) if !ca.is_empty() => Reply { status: 200, ctype: "application/x-pem-file", body: pem, headers: vec![("Cache-Control", "no-store".into())] },
                _ => not_found(),
            });
        }
        if !get && path == "/api/login" {
            let mut buf = Vec::new();
            let _ = req.as_reader().take(MAX_BODY as u64).read_to_end(&mut buf);
            let b: Value = serde_json::from_slice(&buf).unwrap_or(json!({}));
            let pw = s(&b["password"]);
            match self.try_password(&ip, &pw) {
                Guess::Right => {}
                Guess::LockedOut => return Some(Reply { status: 429, ctype: "application/json", body: LOCKED_OUT.to_vec(), headers: vec![] }),
                Guess::Wrong => return Some(Reply { status: 401, ctype: "application/json", body: br#"{"error":"Wrong password."}"#.to_vec(), headers: vec![] }),
            }
            let token = random_hex(32);
            self.sessions.lock().unwrap_or_else(PoisonError::into_inner).insert(token.clone(), now() + SESSION_SECS);
            log(&self.data, &format!("browser sign-in from {ip}"));
            return Some(Reply {
                status: 200,
                ctype: "application/json",
                body: br#"{"ok":true}"#.to_vec(),
                headers: vec![("Set-Cookie", format!("kestrel_session={token}; {}; Max-Age={}", self.cookie_flags(), SESSION_SECS as u64))],
            });
        }
        if !get && path == "/api/logout" {
            if let Some(t) = cookie(req, "kestrel_session") {
                self.sessions.lock().unwrap_or_else(PoisonError::into_inner).remove(&t);
            }
            return Some(Reply { status: 200, ctype: "application/json", body: br#"{"ok":true}"#.to_vec(), headers: vec![("Set-Cookie", format!("kestrel_session=; {}; Max-Age=0", self.cookie_flags()))] });
        }
        // The web player's options PIN, checked here so the browser never holds its hash.
        if let (false, Some(code)) = (get, path.strip_prefix("/p/").and_then(|p| p.strip_suffix("/unlock"))) {
            if self.web_screen(&self.load(), code).is_none() { return Some(not_found()) }
            let mut buf = Vec::new();
            let _ = req.as_reader().take(MAX_BODY as u64).read_to_end(&mut buf);
            let pin = s(&serde_json::from_slice::<Value>(&buf).unwrap_or(json!({}))["pin"]);
            let (status, body): (u16, &[u8]) = match self.try_pin(&ip, &pin) {
                Guess::Right => (200, br#"{"ok":true}"#),
                Guess::LockedOut => (429, br#"{"error":"Too many wrong PINs. Wait 5 minutes and try again."}"#),
                Guess::Wrong => (403, br#"{"error":"Wrong PIN."}"#),
            };
            return Some(Reply { status, ctype: "application/json", body: body.to_vec(), headers: vec![("Cache-Control", "no-store".into())] });
        }
        if !(get && path.starts_with("/p/")) {
            return None;
        }

        // /p/<code>, /p/<code>/m (poll), /p/<code>/r/<release>/<file>
        let parts: Vec<&str> = path[3..].splitn(4, '/').collect();
        let code = parts[0];
        let state = self.load();
        let Some((host, rid)) = self.web_screen(&state, code) else { return Some(not_found()) };
        match parts.as_slice() {
            [_] => {
                self.web_checkin(&host, &rid, ip, None);
                let state = self.load();
                let p = &state["players"][&host];
                let (kind, files, items) = rid.as_deref().map(|r| self.release_view(r)).unwrap_or(("none".into(), vec![], vec![]));
                let m = json!({
                    "host": host, "release": rid, "kind": kind, "files": files, "items": items,
                    "settings": merged(&p["settings"]), "overridden": false,
                    "slots": p["schedule"].as_array().map_or(0, Vec::len),
                    "scheduled": rid.is_some() && rid.as_deref() != p["release"].as_str(),
                    "version": "web", "alert": alert_for(&state, &host), "web": true,
                    "base": format!("/p/{code}/r/{}/", rid.clone().unwrap_or_default()),
                    "poll": format!("/p/{code}/m"),
                    "sig": self.web_sig(&state, &host, &rid),
                    "pin": self.options_pin().is_object(), "unlock": format!("/p/{code}/unlock"),
                });
                Some(html(STAGE.replace("/*MANIFEST*/null", &m.to_string().replace('<', "\\u003c"))))
            }
            [_, "m"] => {
                let overridden = url.split_once('?').and_then(|(_, query)| query.split('&').find_map(|part| match part {
                    "override=1" => Some(true), "override=0" => Some(false), _ => None,
                }));
                self.web_checkin(&host, &rid, ip, overridden);
                let state = self.load();
                Some(Reply { status: 200, ctype: "application/json", body: json!({ "sig": self.web_sig(&state, &host, &rid), "alert": alert_for(&state, &host) }).to_string().into_bytes(), headers: vec![("Cache-Control", "no-store".into())] })
            }
            // Content runs sandboxed: it can use scripts, but not this hub's sign-in or the page around it.
            [_, "r", release, file] => {
                let p = &state["players"][&host];
                let allowed = p["release"].as_str() == Some(*release) || p["schedule"].as_array().into_iter().flatten().any(|r| r["release"].as_str() == Some(*release));
                let Ok(rel) = safe_rel(&decode_path(file)) else { return Some(not_found()) };
                if !allowed || !valid_release(release) { return Some(not_found()) }
                let headers = vec![("Cache-Control", "public, max-age=31536000, immutable".into()), ("Content-Security-Policy", CONTENT_SANDBOX.into()), ("Access-Control-Allow-Origin", "*".into())];
                if mime(&rel).starts_with("text/html") {
                    let Some(page) = self.zip_file(release, &rel) else { return Some(not_found()) };
                    return Some(Reply { status: 200, ctype: "text/html; charset=utf-8", body: with_page_keys(&page), headers });
                }
                Some(Reply { status: 200, ctype: STREAM_ZIP,
                    body: json!({"path": self.data.join("releases").join(format!("{release}.zip")), "entry":rel, "ctype":mime(&rel)}).to_string().into_bytes(),
                    headers })
            }
            _ => Some(not_found()),
        }
    }

    fn content(&self) -> PathBuf {
        self.data.join("content")
    }

    /// state.json, kept in memory after the first read so 50 screens checking in don't reparse it each time.
    fn load(&self) -> Value {
        self.cache.lock().unwrap_or_else(PoisonError::into_inner).0.as_ref().expect("validated at startup").clone()
    }

    /// Saves now. For changes someone made on purpose.
    fn save(&self, state: &Value) -> Res<()> {
        let mut cache = self.cache.lock().unwrap_or_else(PoisonError::into_inner);
        atomic_json(&self.data.join("state.json"), state)?;
        cache.0 = Some(state.clone());
        cache.1 = now();
        Ok(())
    }

    /// Saves in memory now and to disk at most every WRITE_EVERY seconds. For check-ins and screenshots,
    /// where losing the last few seconds of "last seen" times in a crash doesn't matter.
    fn save_soon(&self, state: &Value) -> Res<()> {
        let due = {
            let mut cache = self.cache.lock().unwrap_or_else(PoisonError::into_inner);
            cache.0 = Some(state.clone());
            now() - cache.1 >= WRITE_EVERY
        };
        if due { self.save(state) } else { Ok(()) }
    }

    /// Deletes release snapshots no screen shows, schedules, or can roll back to, once they're a day old.
    fn prune_releases(&self, state: &Value) {
        let mut keep = std::collections::HashSet::new();
        for p in state["players"].as_object().into_iter().flatten().map(|(_, p)| p) {
            keep.extend(p["release"].as_str().map(str::to_string));
            for list in [&p["history"], &p["schedule"]] {
                keep.extend(list.as_array().into_iter().flatten().filter_map(|r| r["release"].as_str().map(str::to_string)));
            }
        }
        for e in fs::read_dir(self.data.join("releases")).into_iter().flatten().flatten() {
            let name = e.file_name().to_string_lossy().to_string();
            let Some(rid) = name.strip_suffix(".zip") else { continue };
            let age = e.metadata().ok().and_then(|m| m.modified().ok()).and_then(|t| t.elapsed().ok()).map_or(0.0, |d| d.as_secs_f64());
            if !keep.contains(rid) && age > KEEP_UNUSED_RELEASES {
                let _ = fs::remove_file(e.path());
            }
        }
    }

    /// Folders you can assign: a web page (has index.html) or a playlist (has images or videos).
    fn content_names(&self) -> Vec<String> {
        let root = self.content();
        let mut names: Vec<String> = Vec::new();
        for rel in dirs(&root) {
            if names.iter().any(|n| rel.starts_with(&format!("{n}/"))) {
                continue; // a subfolder of content you can already assign
            }
            if is_content(&root.join(&rel)) {
                names.push(rel);
            }
        }
        names
    }

    /// Zips a content folder into releases/. Same files give the same id, so re-pushing is a no-op.
    fn snapshot(&self, name: &str) -> Res<String> {
        if !valid_name(name) || !is_content(&self.content().join(name)) {
            return Err(format!("Content {name:?} is missing or has nothing to show."));
        }
        let files = walk(&self.content().join(name));
        let mut h = Sha256::new();
        let mut buffer = [0u8; 64 * 1024];
        for (rel, path) in &files {
            let mut file = fs::File::open(path).map_err(|e| e.to_string())?;
            h.update(format!("{rel}\0{}\0", file.metadata().map_err(|e| e.to_string())?.len()).as_bytes());
            loop {
                let n = file.read(&mut buffer).map_err(|e| e.to_string())?;
                if n == 0 { break; }
                h.update(&buffer[..n]);
            }
        }
        let hex: String = h.finalize().iter().map(|b| format!("{b:02x}")).collect();
        let slug: String = name.chars().map(|c| if c.is_ascii_alphanumeric() || "._-".contains(c) { c } else { '_' }).collect();
        let rid = format!("{slug}-{}", &hex[..12]);
        let out = self.data.join("releases").join(format!("{rid}.zip"));
        if !out.exists() {
            let tmp = out.with_extension("tmp");
            let file = fs::File::create(&tmp).map_err(|e| e.to_string())?;
            let mut zip = zip::ZipWriter::new(file);
            for (rel, path) in &files {
                // Already compressed videos need direct seeking for inexpensive Range requests.
                let method = if matches!(rel.rsplit('.').next().unwrap_or("").to_ascii_lowercase().as_str(), "mp4" | "webm") { zip::CompressionMethod::Stored } else { zip::CompressionMethod::Deflated };
                let opts = zip::write::SimpleFileOptions::default().compression_method(method);
                zip.start_file(rel.as_str(), opts).map_err(|e| e.to_string())?;
                std::io::copy(&mut fs::File::open(path).map_err(|e| e.to_string())?, &mut zip).map_err(|e| e.to_string())?;
            }
            zip.finish().map_err(|e| e.to_string())?.sync_all().map_err(|e| e.to_string())?;
            fs::rename(&tmp, &out).map_err(|e| e.to_string())?;
        }
        Ok(rid)
    }

    fn snapshot_schedule(&self, p: &mut Value, releases: &HashMap<String, String>) -> Res<()> {
        let mut slots = p["schedule"].as_array().cloned().unwrap_or_default();
        for slot in &mut slots {
            slot["release"] = json!(releases.get(&s(&slot["content"])).ok_or("Missing schedule snapshot")?);
        }
        p["schedule"] = json!(slots);
        Ok(())
    }

    fn library(&self, state: &Value) -> Value {
        let mut used: Map<String, Value> = Map::new();
        for (h, p) in state["players"].as_object().into_iter().flatten() {
            let mut contents: Vec<&str> = p["content"].as_str().into_iter().collect();
            contents.extend(p["schedule"].as_array().into_iter().flatten().filter_map(|slot| slot["content"].as_str()));
            contents.sort_unstable();
            contents.dedup();
            for c in contents {
                used.entry(c).or_insert(json!([])).as_array_mut().unwrap().push(json!(h));
            }
        }
        let items: Vec<Value> = self
            .content_names()
            .into_iter()
            .map(|name| {
                let d = self.content().join(&name);
                let files = walk(&d);
                let meta: Vec<fs::Metadata> = files.iter().filter_map(|(_, p)| p.metadata().ok()).collect();
                let modified = meta.iter().filter_map(|m| m.modified().ok()?.duration_since(UNIX_EPOCH).ok()).map(|d| d.as_secs_f64()).fold(0.0, f64::max);
                let mut users = used.get(&name).cloned().unwrap_or(json!([]));
                users.as_array_mut().unwrap().sort_by_key(s);
                json!({
                    "name": name,
                    "kind": if d.join("index.html").is_file() { "page" } else { "playlist" },
                    "files": files.len(),
                    "bytes": meta.iter().map(|m| m.len()).sum::<u64>(),
                    "modified": modified,
                    "media": playlist_files(top_files(&d).into_iter().filter(|f| is_media(f)).collect(),
                        &fs::read(d.join("playlist.json")).ok().and_then(|b| serde_json::from_slice(&b).ok()).unwrap_or(json!({})),
                        |file| fs::read(d.join(file)).ok().and_then(|b| serde_json::from_slice(&b).ok())),
                    "used_by": users,
                })
            })
            .collect();
        json!({ "items": items })
    }

    /// Creates or updates a content folder from uploaded files. Builds it aside, then swaps it in.
    fn put_content(&self, b: &Value, names: &[String]) -> Res<String> {
        let name = s(&b["name"]).trim().trim_matches('/').to_string();
        if !valid_name(&name) {
            return Err("Name content with letters, numbers, dots, dashes, and underscores, at most one folder deep, like harbor-grill/lunch.".into());
        }
        if let Some(part) = name.split('/').find(|p| windows_refuses(p)) {
            return Err(format!("Windows can't use the name {part}. Pick a different one."));
        }
        if names.iter().any(|n| n.starts_with(&format!("{name}/")) || name.starts_with(&format!("{n}/"))) {
            return Err(format!("{name} would overlap other content. Pick a different name."));
        }
        let files = b["files"].as_array().filter(|f| !f.is_empty()).ok_or("Add at least one file.")?;
        let stamp = random_hex(8);
        let stage = self.data.join(format!("upload-{stamp}"));
        let old = self.data.join(format!("upload-{stamp}-old"));
        let swap = self.data.join(format!("upload-{stamp}.json"));
        let dest = self.content().join(&name);
        if b["create"].as_bool().unwrap_or(false) && dest.exists() {
            return Err(format!("{name} already exists. Pick a different name or replace it explicitly."));
        }
        let result = (|| -> Res<()> {
            if !b["replace"].as_bool().unwrap_or(false) && dest.is_dir() {
                for (rel, path) in walk(&dest) {
                    let out = stage.join(&rel);
                    fs::create_dir_all(out.parent().unwrap()).map_err(|e| e.to_string())?;
                    fs::copy(&path, &out).map_err(|e| e.to_string())?;
                }
            }
            fs::create_dir_all(&stage).map_err(|e| e.to_string())?;
            for f in files {
                let rel = safe_rel(&s(&f["path"]))?;
                if rel.split('/').any(windows_refuses) { return Err(format!("Windows can't save a file named {rel}. Rename it and try again.")) }
                let out = stage.join(rel);
                let data = base64::engine::general_purpose::STANDARD.decode(s(&f["data"])).map_err(|_| "An uploaded file arrived damaged. Try again.".to_string())?;
                fs::create_dir_all(out.parent().unwrap()).map_err(|e| e.to_string())?;
                fs::write(&out, data).map_err(|e| e.to_string())?;
            }
            if !is_content(&stage) {
                return Err("Content needs an index.html, or images or videos in the top folder.".into());
            }
            fs::create_dir_all(dest.parent().unwrap()).map_err(|e| e.to_string())?;
            if dest.exists() {
                atomic_json(&swap, &json!({ "name": name }))?; // says where the old copy goes back if the PC stops right here
                fs::rename(&dest, &old).map_err(|e| e.to_string())?;
            }
            fs::rename(&stage, &dest).map_err(|e| {
                if old.exists() {
                    if let Err(restore) = fs::rename(&old, &dest) {
                        return format!("Upload installation failed: {e}. Restoration failed: {restore}. Original content is preserved at {}.", old.display());
                    }
                }
                e.to_string()
            })
        })();
        let _ = fs::remove_dir_all(&stage);
        if result.is_ok() { let _ = fs::remove_dir_all(&old); }
        if !old.exists() { let _ = fs::remove_file(&swap); }
        result.map(|_| name)
    }

    fn delete_content(&self, state: &Value, name: &str, names: &[String]) -> Res<()> {
        if !names.iter().any(|n| n == name) {
            return Err(format!("unknown content {name:?}"));
        }
        let users: Vec<&String> = state["players"].as_object().into_iter().flatten().filter(|(_, p)| p["content"] == name || p["schedule"].as_array().into_iter().flatten().any(|slot| slot["content"] == name)).map(|(h, _)| h).collect();
        if !users.is_empty() {
            return Err(format!("{name} is on {}. Push other content to those screens first.", users.iter().map(|h| h.as_str()).collect::<Vec<_>>().join(", ")));
        }
        let dir = self.content().join(name);
        fs::remove_dir_all(&dir).map_err(|e| e.to_string())?;
        if let Some(parent) = dir.parent() {
            if parent != self.content() && fs::read_dir(parent).map(|mut d| d.next().is_none()).unwrap_or(false) {
                let _ = fs::remove_dir(parent);
            }
        }
        Ok(())
    }

    fn remove_file(&self, name: &str, path: &str, names: &[String]) -> Res<()> {
        if !names.iter().any(|n| n == name) {
            return Err(format!("unknown content {name:?}"));
        }
        let f = self.content().join(name).join(safe_rel(path)?);
        if !f.is_file() {
            return Err(format!("{path} isn't in {name}"));
        }
        let data = fs::read(&f).map_err(|e| e.to_string())?;
        fs::remove_file(&f).map_err(|e| e.to_string())?;
        if !is_content(&self.content().join(name)) {
            let _ = fs::write(&f, data);
            return Err(format!("That's the last file {name} can show. Delete the whole item instead."));
        }
        Ok(())
    }

    fn act(&self, state: &mut Value, action: &str, host: &str, b: &Value, names: &[String], releases: &HashMap<String, String>) -> Res<()> {
        if action == "forget" {
            let _ = self.set_player_token("forget", host);
            state["players"].as_object_mut().unwrap().remove(host);
            let _ = fs::remove_file(self.data.join("shots").join(format!("{host}.jpg")));
            return Ok(());
        }
        let p = &mut state["players"][host];
        match action {
            "push" => {
                let name = b["content"].as_str().filter(|c| !c.is_empty()).map(str::to_string).unwrap_or_else(|| s(&p["content"]));
                if !names.contains(&name) {
                    return Err(format!("unknown content {name:?}"));
                }
                let rid = releases.get(&name).ok_or("Missing content snapshot")?;
                if p["release"].as_str() != Some(rid.as_str()) {
                    if p["release"].is_string() {
                        let mut hist = p["history"].as_array().cloned().unwrap_or_default();
                        hist.push(json!({ "release": p["release"], "content": p["content"] }));
                        let skip = hist.len().saturating_sub(10);
                        p["history"] = json!(hist.split_off(skip));
                    }
                    p["release"] = json!(rid);
                }
                p["content"] = json!(name);
                self.snapshot_schedule(p, releases)?;
            }
            "rollback" => {
                let prev = p["history"].as_array_mut().and_then(|h| h.pop()).ok_or(format!("{host} has nothing to roll back to"))?;
                p["release"] = prev["release"].clone();
                p["content"] = prev["content"].clone();
            }
            "reload" => p["reload"] = json!(p["reload"].as_i64().unwrap_or(0) + 1),
            "screenshot" => p["shot_request"] = json!(p["shot_request"].as_i64().unwrap_or(0) + 1),
            "edit" => {
                for key in ["label", "location", "group"] {
                    if b.get(key).is_some() {
                        p[key] = json!(s(&b[key]).trim().chars().take(80).collect::<String>());
                    }
                }
                if b.get("settings").is_some() {
                    p["settings"] = clean_settings(&p["settings"], &b["settings"])?;
                }
                if b.get("schedule").is_some() {
                    p["schedule"] = clean_schedule(&b["schedule"], names)?;
                    self.snapshot_schedule(p, releases)?;
                }
            }
            _ => return Err("not found".into()),
        }
        Ok(())
    }

    fn state_view(&self) -> Value {
        let state = self.load();
        let t = now();
        let names = self.content_names();
        let mut players: Vec<Value> = state["players"]
            .as_object()
            .into_iter()
            .flatten()
            .map(|(h, p)| {
                let mut v = p.clone();
                let have: Vec<String> = p["have"].as_array().into_iter().flatten().map(s).collect();
                let slots = p["schedule"].as_array().cloned().unwrap_or_default();
                v["host"] = json!(h);
                v["pairing"] = json!(self.pairing(h));
                v["settings"] = merged(&p["settings"]);
                v["schedule"] = json!(slots);
                v["online"] = json!(t - p["seen"].as_f64().unwrap_or(0.0) < ONLINE_SECS);
                v["synced"] = json!(p["version"] == p["release"] && slots.iter().all(|r| have.contains(&s(&r["release"]))));
                let rid = p["showing"].as_str().or(p["version"].as_str());
                v["showing_content"] = if rid.is_some() && rid == p["release"].as_str() {
                    p["content"].clone()
                } else {
                    slots.iter().find(|r| r["release"].as_str() == rid).map(|r| r["content"].clone()).unwrap_or(Value::Null)
                };
                v
            })
            .collect();
        players.sort_by_key(|p| s(&p["host"]));
        let ca = s(&self.config()["ca"]);
        let fingerprint = if ca.is_empty() { None } else { fs::read(&ca).ok().and_then(|pem| fingerprint(&pem).ok()) };
        json!({ "players": players, "content": names, "now": t, "alert": state["alert"], "https": self.tls, "fingerprint": fingerprint, "options_pin": self.options_pin().is_object() })
    }

    fn checkin(&self, b: &Value, ip: String) -> Res<Value> {
        let host = s(&b["host"]);
        if !valid_host(&host) {
            return Err("bad host name".into());
        }
        let _g = self.lock.lock().unwrap_or_else(PoisonError::into_inner);
        let mut state = self.load();
        if !state["players"][&host].is_object() {
            if state["players"].as_object().is_some_and(|p| p.len() >= MAX_SCREENS) {
                return Err(format!("This hub already has {MAX_SCREENS} screens. Remove ones you don't use first."));
            }
            state["players"][&host] = json!({});
        }
        let alert = alert_for(&state, &host);
        let p = &mut state["players"][&host];
        p["seen"] = json!(now());
        p["ip"] = json!(ip);
        p["version"] = b["version"].as_str().map(|v| json!(v.chars().take(100).collect::<String>())).unwrap_or(Value::Null);
        p["uptime"] = json!(b["uptime"].as_f64().unwrap_or(0.0));
        p["override"] = json!(b["override"].as_bool().unwrap_or(false));
        p["player"] = json!(s(&b["player"]).chars().take(40).collect::<String>());
        p["showing"] = b["showing"].as_str().filter(|r| valid_release(r)).map(|r| json!(r)).unwrap_or(Value::Null);
        p["have"] = json!(b["have"].as_array().into_iter().flatten().filter_map(|r| r.as_str()).filter(|r| valid_release(r)).take(50).collect::<Vec<_>>());
        let reply = json!({
            "release": p["release"],
            "reload": p["reload"].as_i64().unwrap_or(0),
            "settings": merged(&p["settings"]),
            "schedule": p["schedule"].as_array().into_iter().flatten().map(|r| json!({ "days": r["days"], "start": r["start"], "end": r["end"], "release": r["release"] })).collect::<Vec<_>>(),
            "shot": p["shot_request"].as_i64().unwrap_or(0),
            "alert": alert,
            "options_pin": self.options_pin(),
        });
        self.save_soon(&state)?;
        Ok(reply)
    }

    fn admin_post(&self, path: &str, b: &Value) -> Res<Value> {
        if path == "/api/options-pin" {
            return self.set_options_pin(&s(&b["pin"]));
        }
        if let Some(op) = path.strip_prefix("/api/player-token/") {
            return self.set_player_token(op, &s(&b["host"]));
        }
        if path == "/api/content/put" {
            // Writing an upload can take a while; screens keep checking in meanwhile.
            let _c = self.content_lock.lock().unwrap_or_else(PoisonError::into_inner);
            let name = self.put_content(b, &self.content_names())?;
            log(&self.data, &format!("put {name}"));
            return Ok(json!({ "ok": true, "name": name }));
        }
        // Content lock always precedes the state lock. Snapshot I/O does not hold the state lock,
        // so check-ins and alerts proceed while content assignments stay consistent.
        let _c = matches!(path, "/api/content/delete" | "/api/content/remove-file" | "/api/push" | "/api/edit" | "/api/add" | "/api/rollback" | "/api/forget")
            .then(|| self.content_lock.lock().unwrap_or_else(PoisonError::into_inner));
        let names = self.content_names();
        let host = s(&b["host"]);
        let action = &path[5..];
        let mut releases = HashMap::new();
        let mut skipped: Vec<String> = Vec::new(); // push to all: screens whose content is no longer in the library
        if matches!(action, "push" | "edit" | "add") {
            let before = self.load();
            let hosts: Vec<String> = if host == "*" { before["players"].as_object().into_iter().flatten().map(|(h, _)| h.clone()).collect() } else { vec![host.clone()] };
            let mut needed = Vec::new();
            for h in hosts {
                let p = &before["players"][&h];
                if action == "push" {
                    let name = b["content"].as_str().filter(|c| !c.is_empty()).unwrap_or_else(|| p["content"].as_str().unwrap_or(""));
                    if host == "*" && name.is_empty() { continue; }
                    let mut all = vec![name.to_string()];
                    all.extend(p["schedule"].as_array().into_iter().flatten().filter_map(|slot| slot["content"].as_str().map(str::to_string)));
                    if host == "*" && !all.iter().all(|n| names.contains(n)) { skipped.push(h); continue; }
                    needed.extend(all);
                } else if b.get("schedule").is_some() {
                    let slots = clean_schedule(&b["schedule"], &names)?;
                    needed.extend(slots.as_array().into_iter().flatten().filter_map(|slot| slot["content"].as_str().map(str::to_string)));
                }
            }
            needed.sort();
            needed.dedup();
            for name in needed { releases.insert(name.clone(), self.snapshot(&name)?); }
        }
        let _g = self.lock.lock().unwrap_or_else(PoisonError::into_inner);
        let mut state = self.load();
        let mut reply = json!({ "ok": true });
        match path {
            "/api/content/delete" => self.delete_content(&state, &s(&b["name"]), &names)?,
            "/api/content/remove-file" => self.remove_file(&s(&b["name"]), &s(&b["path"]), &names)?,
            "/api/alert" => state["alert"] = clean_alert(b, &state)?,
            "/api/webcode" => {
                let p = &mut state["players"][&host];
                if !p.is_object() {
                    return Err(format!("unknown player {host:?}"));
                }
                if b["reset"].as_bool().unwrap_or(false) || !p["web_code"].is_string() {
                    p["web_code"] = json!(random_code());
                }
                reply["code"] = p["web_code"].clone();
            }
            "/api/alert/clear" => {
                state.as_object_mut().unwrap().remove("alert");
            }
            _ if action == "add" => {
                if !valid_host(&host) {
                    return Err("Use the screen's hostname: letters, numbers, dots, dashes, and underscores.".into());
                }
                if state["players"][&host].is_object() {
                    return Err(format!("{host} is already on the list"));
                }
                state["players"][&host] = json!({});
                self.act(&mut state, "edit", &host, b, &names, &releases)?;
            }
            _ if host == "*" => {
                if !["push", "reload", "screenshot"].contains(&action) {
                    return Err(format!("{action} works on one player at a time"));
                }
                let hosts: Vec<String> = state["players"].as_object().unwrap().keys().cloned().collect();
                if action == "push" && !skipped.is_empty() { reply["skipped"] = json!(skipped); }
                for h in hosts.into_iter().filter(|h| !skipped.contains(h)) {
                    if action != "push" || state["players"][&h]["content"].is_string() {
                        self.act(&mut state, action, &h, &json!({}), &names, &releases)?;
                    }
                }
            }
            _ if state["players"][&host].is_object() => self.act(&mut state, action, &host, b, &names, &releases)?,
            _ => return Err(format!("unknown player {host:?}")),
        }
        self.save(&state)?;
        self.prune_releases(&state);
        log(&self.data, &format!("{action} {host} {}", s(&b["content"])));
        Ok(reply)
    }

    fn save_shot(&self, host: &str, data: &[u8]) -> Res<()> {
        if !valid_host(host) || data.is_empty() || !data.starts_with(&[0xFF, 0xD8]) {
            return Err("screenshots must be JPEG".into());
        }
        let _g = self.lock.lock().unwrap_or_else(PoisonError::into_inner);
        let mut state = self.load();
        if !state["players"][host].is_object() {
            return Err(format!("unknown player {host:?}"));
        }
        let dir = self.data.join("shots");
        fs::create_dir_all(&dir).map_err(|e| e.to_string())?;
        fs::write(dir.join(format!("{host}.tmp")), data).map_err(|e| e.to_string())?;
        fs::rename(dir.join(format!("{host}.tmp")), dir.join(format!("{host}.jpg"))).map_err(|e| e.to_string())?;
        state["players"][host]["shot_at"] = json!(now());
        self.save_soon(&state)
    }

    fn respond(&self, mut req: tiny_http::Request) {
        let Reply { status, ctype, body, headers } = self.web(&mut req).unwrap_or_else(|| {
            let (status, ctype, body) = self.route(&mut req);
            Reply { status, ctype, body, headers: vec![("Cache-Control", "no-store".into())] }
        });
        let from_browser_admin = req.headers().iter().any(|h| h.field.equiv("X-Kestrel"));
        let path = req.url().to_string();
        // Log changes and errors. Reads, check-ins, and screenshots succeed constantly and would flood the log.
        let routine = *req.method() == tiny_http::Method::Get || path == "/api/checkin" || path.starts_with("/api/shot?");
        if status >= 400 || !routine {
            log(&self.data, &format!("{} {} {status}", req.method(), for_log(&path)));
        }
        if ctype == STREAM_FILE || ctype == STREAM_ZIP {
            let range = req.headers().iter().find(|h| h.field.equiv("Range")).map(|h| h.value.as_str());
            let mut res = match stream_response(&body, ctype == STREAM_ZIP, range) {
                Ok(res) => res,
                Err(e) => tiny_http::Response::from_string(if e.kind() == std::io::ErrorKind::NotFound {"not found"} else {"file read failed"})
                    .with_status_code(if e.kind() == std::io::ErrorKind::NotFound {404} else {500}).boxed(),
            };
            for (k,v) in headers { res.add_header(tiny_http::Header::from_bytes(k,v).unwrap()); }
            res.add_header(tiny_http::Header::from_bytes("X-Kestrel-Hub", env!("CARGO_PKG_VERSION")).unwrap());
            res.add_header(tiny_http::Header::from_bytes("X-Content-Type-Options", "nosniff").unwrap());
            if path.starts_with("/api/content/file") { res.add_header(tiny_http::Header::from_bytes("Content-Security-Policy", "sandbox").unwrap()); }
            if path.starts_with("/preview/") {
                res.add_header(tiny_http::Header::from_bytes("Content-Security-Policy", "sandbox allow-scripts").unwrap());
                res.add_header(tiny_http::Header::from_bytes("Access-Control-Allow-Origin", "*").unwrap());
            }
            let _ = req.respond(res);
            return;
        }
        let mut res = tiny_http::Response::from_data(body)
            .with_status_code(status)
            .with_header(tiny_http::Header::from_bytes("Content-Type", ctype).unwrap())
            .with_header(tiny_http::Header::from_bytes("X-Content-Type-Options", "nosniff").unwrap())
            // Hub setup reads this to confirm the hub it just started is the one answering on the port.
            .with_header(tiny_http::Header::from_bytes("X-Kestrel-Hub", env!("CARGO_PKG_VERSION")).unwrap());
        for (k, v) in headers {
            res = res.with_header(tiny_http::Header::from_bytes(k, v.as_bytes()).unwrap());
        }
        // Previewed pages run scripts, but never with the admin's sign-in, even if opened on their own.
        if path.starts_with("/preview/") {
            res = res.with_header(tiny_http::Header::from_bytes("Content-Security-Policy", "sandbox allow-scripts").unwrap());
            // A sandboxed page has no origin of its own; its module scripts still need to load.
            res = res.with_header(tiny_http::Header::from_bytes("Access-Control-Allow-Origin", "*").unwrap());
        }
        // The browser admin signs in with its own form, so don't pop up the browser's password box.
        if status == 401 && !from_browser_admin {
            res = res.with_header(tiny_http::Header::from_bytes("WWW-Authenticate", "Basic realm=\"Kestrel\"").unwrap());
        }
        let _ = req.respond(res);
    }

    fn route(&self, req: &mut tiny_http::Request) -> (u16, &'static str, Vec<u8>) {
        let header = |name: &'static str| req.headers().iter().find(|h| h.field.equiv(name)).map(|h| h.value.as_str().to_string()).unwrap_or_default();
        let (auth, token) = (header("Authorization"), header("X-Kestrel-Token"));
        let ip = req.remote_addr().map(|a| a.ip().to_string()).unwrap_or_default();
        // Only passwords count toward the lockout. Tokens are long and random, and a screen with an
        // old token behind the same router shouldn't lock out the rest of the site.
        let password = auth
            .strip_prefix("Basic ")
            .map(|b| base64::engine::general_purpose::STANDARD.decode(b).ok().and_then(|b| String::from_utf8(b).ok()).and_then(|b| b.split_once(':').map(|(_, pw)| pw.to_string())).unwrap_or_default());
        let admin_pw = match password.map(|pw| self.try_password(&ip, &pw)) {
            Some(Guess::LockedOut) => return (429, "application/json", LOCKED_OUT.to_vec()),
            guess => guess == Some(Guess::Right),
        };
        let admin = admin_pw
            // Browser admin: a session cookie, plus a custom header on changes, which other sites can't send.
            || (cookie(req, "kestrel_session").is_some_and(|t| self.session_ok(&t))
                && (*req.method() == tiny_http::Method::Get || header("X-Kestrel") == "1"));
        let auth = self.player_auth(&token);
        let player = !matches!(auth, PlayerAuth::None);
        let url = req.url().to_string();
        let (path, query) = url.split_once('?').unwrap_or((url.as_str(), ""));
        let q = |k: &str| query.split('&').find_map(|kv| kv.split_once('=').filter(|(key, _)| *key == k).map(|(_, v)| decode(v))).unwrap_or_default();
        let json_reply = |r: Res<Value>| match r {
            Ok(v) => (200, "application/json", v.to_string().into_bytes()),
            Err(e) if e == "not found" => (404, "application/json", json!({ "error": e }).to_string().into_bytes()),
            Err(e) => (400, "application/json", json!({ "error": e }).to_string().into_bytes()),
        };
        let unauthorized = (401, "application/json", b"{}".to_vec());
        let forbidden = (403, "application/json", br#"{"error":"bad token"}"#.to_vec());
        let not_found = |msg: &str| (404, "application/json", json!({ "error": msg }).to_string().into_bytes());
        if *req.method() == tiny_http::Method::Post && path.starts_with("/api/") {
            if matches!(path, "/api/checkin" | "/api/shot") { if !player { return forbidden } } else if !admin { return unauthorized }
        }
        let limit = if path == "/api/content/put" { MAX_UPLOAD } else if path == "/api/shot" { MAX_SHOT } else { MAX_BODY };
        let body = if *req.method() == tiny_http::Method::Post {
            let mut buf = Vec::new();
            if req.body_length().is_some_and(|n| n > limit) || req.as_reader().take(limit as u64 + 1).read_to_end(&mut buf).is_err() || buf.len() > limit {
                return (400, "application/json", br#"{"error":"That's too big to send in one go. Split it into smaller uploads."}"#.to_vec());
            }
            buf
        } else {
            Vec::new()
        };
        let parsed = || -> Res<Value> {
            let v: Value = if body.is_empty() { json!({}) } else { serde_json::from_slice(&body).map_err(|_| "bad JSON".to_string())? };
            if v.is_object() { Ok(v) } else { Err("bad JSON".into()) }
        };

        match (req.method().as_str(), path) {
            ("GET", "/api/state") if admin => json_reply(Ok(self.state_view())),
            ("GET", "/api/library") if admin => json_reply(Ok(self.library(&self.load()))),
            ("GET", "/api/content/file") if admin => {
                let (name, file) = (q("name"), q("path"));
                match safe_rel(&file) {
                    Ok(rel) if valid_name(&name) => match file_reply(self.content().join(&name).join(&rel), mime(&rel)) {
                        Ok(reply) => reply,
                        Err(e) if e.kind() == std::io::ErrorKind::NotFound => not_found("no such file"),
                        Err(e) => (500, "application/json", json!({"error": format!("Can't read {name}/{rel}: {e}")}).to_string().into_bytes()),
                    },
                    _ => not_found("no such file"),
                }
            }
            ("GET", "/api/token") if admin => json_reply(Ok(json!({ "token": self.token() }))),
            ("POST", "/api/token") if admin => json_reply(self.new_token().map(|t| json!({ "token": t }))),
            ("GET", "/api/preview-key") if admin => {
                let key = random_hex(16);
                let mut keys = self.preview_keys.lock().unwrap_or_else(PoisonError::into_inner);
                keys.retain(|_, exp| *exp > now());
                keys.insert(key.clone(), now() + SESSION_SECS);
                json_reply(Ok(json!({ "key": key })))
            }
            // /preview/<key>/<name>/<file>: a library item's files at their own paths, so a previewed web page
            // finds its images and scripts. The key only reads the library; a sandboxed page sends no sign-in cookie.
            ("GET", p) if p.starts_with("/preview/") => {
                let Some((key, rest)) = p["/preview/".len()..].split_once('/') else { return not_found("no such file") };
                if !admin && !self.preview_keys.lock().unwrap_or_else(PoisonError::into_inner).get(key).is_some_and(|exp| *exp > now()) {
                    return unauthorized;
                }
                let (name, rel) = rest.split_once('/').unwrap_or((rest, ""));
                let path_part = |v: &str| decode(&v.replace('+', "%2B")); // a + in a path is a plus, not a space
                let (name, rel) = (path_part(name), path_part(rel));
                let rel = if rel.is_empty() || rel.ends_with('/') { format!("{rel}index.html") } else { rel };
                match safe_rel(&rel) {
                    Ok(rel) if valid_name(&name) => match file_reply(self.content().join(&name).join(&rel), mime(&rel)) {
                        Ok(reply) => reply,
                        Err(e) if e.kind() == std::io::ErrorKind::NotFound => not_found("no such file"),
                        Err(e) => (500, "application/json", json!({"error": format!("Can't read {name}/{rel}: {e}")}).to_string().into_bytes()),
                    },
                    _ => not_found("no such file"),
                }
            }
            ("GET", "/api/shot") if admin => {
                let host = q("host");
                let f = self.data.join("shots").join(format!("{host}.jpg"));
                if valid_host(&host) && f.is_file() { (200, "image/jpeg", fs::read(f).unwrap_or_default()) } else { not_found("no screenshot yet") }
            }
            ("GET", p) if p.starts_with("/releases/") && p.ends_with(".zip") => {
                if !player {
                    return forbidden;
                }
                let rid = &p[10..p.len() - 4];
                let f = self.data.join("releases").join(format!("{rid}.zip"));
                // Streamed from disk: 50 screens downloading a big playlist at once shouldn't each hold a copy in memory.
                if valid_release(rid) && f.is_file() { (200, STREAM_FILE, json!({"path":f,"ctype":"application/zip"}).to_string().into_bytes()) } else { not_found("no such release") }
            }
            ("POST", "/api/checkin") => {
                let b = match parsed() { Ok(b) => b, Err(e) => return json_reply(Err(e)) };
                let host = s(&b["host"]);
                if !player || (valid_host(&host) && !self.may_act_as(&auth, &host)) {
                    return forbidden;
                }
                let ip = req.remote_addr().map(|a| a.ip().to_string()).unwrap_or_default();
                let mut reply = self.checkin(&b, ip);
                // A screen that can keep a token of its own asks for one while it still uses the shared token.
                if let (Ok(r), PlayerAuth::Shared, Some(true)) = (&mut reply, &auth, b["pair"].as_bool()) {
                    match self.issue_player_token(&host) {
                        Ok(t) => r["player_token"] = json!(t),
                        Err(e) => log(&self.data, &format!("couldn't issue a token for {host}: {e}")),
                    }
                }
                json_reply(reply)
            }
            ("POST", "/api/shot") => {
                if !player || !self.may_act_as(&auth, &q("host")) {
                    return forbidden;
                }
                json_reply(self.save_shot(&q("host"), &body).map(|_| json!({ "ok": true })))
            }
            ("POST", p) if p.starts_with("/api/") && p != "/api/checkin" => {
                if !admin {
                    return unauthorized;
                }
                const ACTIONS: [&str; 16] = [
                    "/api/alert", "/api/alert/clear", "/api/webcode", "/api/player-token/revoke", "/api/player-token/allow", "/api/options-pin",
                    "/api/push", "/api/rollback", "/api/reload", "/api/forget", "/api/add", "/api/edit", "/api/screenshot",
                    "/api/content/put", "/api/content/delete", "/api/content/remove-file",
                ];
                if !ACTIONS.contains(&p) {
                    return not_found("not found");
                }
                json_reply(parsed().and_then(|b| self.admin_post(p, &b)))
            }
            ("GET", p) if p.starts_with("/api/") && !admin => unauthorized,
            _ => not_found("not found"),
        }
    }
}

/// The emergency message this screen should show, if any: one for every screen, or for its group.
fn alert_for(state: &Value, host: &str) -> Value {
    let a = &state["alert"];
    let group = s(&a["group"]);
    if a.is_object() && (group.is_empty() || state["players"][host]["group"].as_str() == Some(group.as_str())) {
        a.clone()
    } else {
        Value::Null
    }
}

fn clean_alert(b: &Value, state: &Value) -> Res<Value> {
    let title = s(&b["title"]).trim().to_string();
    if title.is_empty() || title.chars().count() > 80 {
        return Err("Give the message a headline of up to 80 characters.".into());
    }
    let text = s(&b["text"]).trim().to_string();
    if text.chars().count() > 300 {
        return Err("Keep the message under 300 characters.".into());
    }
    let level = s(&b["level"]);
    if !["info", "warning", "emergency"].contains(&level.as_str()) {
        return Err("level must be info, warning, or emergency".into());
    }
    let group = s(&b["group"]).trim().to_string();
    if !group.is_empty() && !state["players"].as_object().into_iter().flatten().any(|(_, p)| p["group"].as_str() == Some(group.as_str())) {
        return Err(format!("No screens are in the group {group:?}."));
    }
    Ok(json!({ "id": format!("{:.0}", now() * 1000.0), "title": title, "text": text, "level": level, "group": group, "at": now() }))
}

fn merged(settings: &Value) -> Value {
    let mut out = defaults();
    for (k, v) in settings.as_object().into_iter().flatten() {
        out[k] = v.clone();
    }
    out
}

fn clean_settings(existing: &Value, incoming: &Value) -> Res<Value> {
    let mut s = merged(existing);
    for (k, v) in incoming.as_object().into_iter().flatten() {
        s[k] = v.clone();
    }
    if !["fit", "fill", "stretch"].contains(&s["fit"].as_str().unwrap_or("")) {
        return Err("fit must be fit, fill, or stretch".into());
    }
    if ![Some(0), Some(90), Some(180), Some(270)].contains(&s["rotate"].as_i64()) || !s["rotate"].is_i64() {
        return Err("rotate must be 0, 90, 180, or 270".into());
    }
    if !s["loop"].is_boolean() {
        return Err("loop must be true or false".into());
    }
    if !s["interval"].as_i64().is_some_and(|i| (2..=3600).contains(&i)) || !s["interval"].is_i64() {
        return Err("image duration must be 2 to 3600 seconds".into());
    }
    if !RESOLUTIONS.contains(&s["resolution"].as_str().unwrap_or("")) {
        return Err(format!("resolution must be one of {}", RESOLUTIONS.join(", ")));
    }
    if !s["zoom"].as_i64().is_some_and(|z| (50..=150).contains(&z)) || !s["zoom"].is_i64() {
        return Err("zoom must be 50 to 150 percent".into());
    }
    let keys = ["fit", "rotate", "loop", "interval", "resolution", "zoom"];
    Ok(Value::Object(keys.iter().map(|k| (k.to_string(), s[*k].clone())).collect()))
}

/// Time slots: days (0 is Monday), start and end as HH:MM, and the content to show.
fn valid_time(t: &str) -> bool {
    t.len() == 5 && t.as_bytes()[2] == b':' && t[..2].parse::<u8>().is_ok_and(|h| h < 24) && t[3..].parse::<u8>().is_ok_and(|m| m < 60)
}

fn clean_schedule(rules: &Value, names: &[String]) -> Res<Value> {
    let rules = rules.as_array().filter(|r| r.len() <= 24).ok_or("A schedule can have up to 24 time slots.")?;
    let mut out = Vec::new();
    for r in rules {
        let mut days: Vec<i64> = r["days"].as_array().into_iter().flatten().filter_map(|d| d.as_i64()).collect();
        days.sort();
        days.dedup();
        if days.is_empty() || days.iter().any(|d| !(0..7).contains(d)) || r["days"].as_array().is_some_and(|d| d.len() != d.iter().filter(|x| x.is_i64()).count()) {
            return Err("Pick at least one day for each time slot.".into());
        }
        let (start, end) = (s(&r["start"]), s(&r["end"]));
        if !valid_time(&start) || !valid_time(&end) || start == end {
            return Err("Each time slot needs different start and end times, like 06:00 to 11:00.".into());
        }
        let content = s(&r["content"]);
        if !names.contains(&content) {
            return Err(format!("unknown content {content:?}"));
        }
        out.push(json!({ "days": days, "start": start, "end": end, "content": content }));
    }
    Ok(json!(out))
}

/// Compares two hashes without an early exit, so timing doesn't hint at how much matched.
fn same(a: &str, b: &str) -> bool {
    a.len() == b.len() && a.bytes().zip(b.bytes()).fold(0, |acc, (x, y)| acc | (x ^ y)) == 0
}

fn cookie(req: &tiny_http::Request, name: &str) -> Option<String> {
    let raw = req.headers().iter().find(|h| h.field.equiv("Cookie"))?.value.as_str().to_string();
    raw.split(';').find_map(|kv| kv.trim().strip_prefix(&format!("{name}=")).map(str::to_string)).filter(|v| !v.is_empty())
}

fn decode(v: &str) -> String {
    decode_path(&v.replace('+', " "))
}

fn decode_path(v: &str) -> String {
    let b = v.as_bytes();
    let mut out = Vec::with_capacity(b.len());
    let mut i = 0;
    while i < b.len() {
        match (b[i], b.get(i + 1..i + 3).and_then(|h| u8::from_str_radix(std::str::from_utf8(h).ok()?, 16).ok())) {
            (b'%', Some(x)) => {
                out.push(x);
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

fn log(data: &Path, line: &str) {
    use std::io::Write;
    let stamp = chrono_like_now();
    eprintln!("{stamp} {line}");
    let path = data.join("hub.log");
    if fs::metadata(&path).is_ok_and(|m| m.len() > 10 * 1024 * 1024) {
        let _ = fs::rename(&path, data.join("hub.log.1")); // keep the log to about 20MB
    }
    if let Ok(mut f) = fs::OpenOptions::new().create(true).append(true).open(data.join("hub.log")) {
        let _ = writeln!(f, "{stamp} {line}");
    }
}

fn chrono_like_now() -> String {
    chrono::Local::now().format("%Y-%m-%d %H:%M:%S").to_string()
}

/// A request path for the log. Preview keys and web player codes open things, so they stay out of it.
fn for_log(path: &str) -> String {
    let path = path.split('?').next().unwrap_or("");
    for secret in ["/preview/", "/p/"] {
        if let Some(rest) = path.strip_prefix(secret) {
            return format!("{secret}...{}", rest.find('/').map_or("", |i| &rest[i..]));
        }
    }
    path.to_string()
}

/// hub.json in the data folder: the password as Argon2id with this install's salt, the token and its hash,
/// port, and optional TLS files.
pub fn write_config(data: &Path, password: &str, token: &str, port: u16, cert: &str, key: &str) -> Res<()> {
    fs::create_dir_all(data).map_err(|e| format!("Can't create {}: {e}", data.display()))?;
    let salt = new_salt();
    // The token is kept as well as its hash so Settings can show it again; screens store it in plain text anyway.
    let cfg = json!({ "password_argon2": hash_password(password, &salt)?, "password_salt": salt, "token_sha256": sha256(token.as_bytes()), "token": token, "port": port, "cert": cert, "key": key });
    atomic_json(&data.join("hub.json"), &cfg)
}

// ---------- the hub's own certificate ----------
//
// Setup makes a small certificate authority (tls/ca.pem and tls/ca.key) and a hub certificate it signs
// (tls/hub.pem and tls/hub.key). Screens trust the CA, either from the file or by its fingerprint, so the
// hub can reissue its own certificate (a new address, or close to expiry) without touching any screen.

const CA_DAYS: u32 = 3650;
const HUB_CERT_DAYS: u32 = 825; // the longest Apple devices accept for a server certificate
const REISSUE_DAYS: u32 = 30;

/// The SHA-256 fingerprint of a certificate's DER bytes, as uppercase hex. Screens and the admin app accept
/// it in place of the CA file.
pub fn fingerprint(pem: &[u8]) -> Res<String> {
    let cert = openssl::x509::X509::from_pem(pem).map_err(|e| format!("That isn't a PEM certificate: {e}"))?;
    let digest = cert.digest(openssl::hash::MessageDigest::sha256()).map_err(|e| e.to_string())?;
    Ok(digest.iter().map(|b| format!("{b:02X}")).collect())
}

/// The names and addresses the hub certificate covers: this PC's name, its domain name, localhost, and
/// its current LAN address.
fn hub_names() -> (Vec<String>, Vec<String>) {
    let host = std::env::var("COMPUTERNAME").ok().or_else(|| fs::read_to_string("/etc/hostname").ok()).map(|h| h.trim().to_lowercase()).filter(|h| !h.is_empty());
    let mut names: Vec<String> = host.iter().cloned().collect();
    if let (Some(host), Ok(domain)) = (&host, std::env::var("USERDNSDOMAIN")) {
        if !domain.trim().is_empty() { names.push(format!("{host}.{}", domain.trim().to_lowercase())); }
    }
    names.push("localhost".into());
    let mut ips = vec!["127.0.0.1".to_string()];
    // The address this PC would use to reach another network. Connecting a UDP socket sends nothing.
    if let Some(ip) = std::net::UdpSocket::bind("0.0.0.0:0").and_then(|s| { s.connect("192.0.2.1:9")?; s.local_addr() }).ok().map(|a| a.ip()) {
        if !ip.is_unspecified() && !ip.is_loopback() { ips.push(ip.to_string()); }
    }
    (names, ips)
}

fn random_serial() -> Res<openssl::asn1::Asn1Integer> {
    let mut serial = openssl::bn::BigNum::new().map_err(|e| e.to_string())?;
    serial.rand(127, openssl::bn::MsbOption::MAYBE_ZERO, false).map_err(|e| e.to_string())?;
    serial.to_asn1_integer().map_err(|e| e.to_string())
}

/// The names a renewed hub certificate covers: every name in the current one, so screens that connect by
/// a name setup saw (such as the domain name, which the hub's own account can't look up) keep working,
/// plus this PC's current names.
fn renewal_names(current: &openssl::x509::X509) -> Vec<String> {
    let mut names: Vec<String> = current.subject_alt_names().into_iter().flatten().filter_map(|n| n.dnsname().map(str::to_lowercase)).collect();
    for name in hub_names().0 {
        if !names.contains(&name) { names.push(name) }
    }
    names
}

/// Signs a hub certificate for these names and this PC's current addresses with the CA, valid for `days`,
/// and writes tls/hub.pem (certificate, then CA) and tls/hub.key.
fn issue_hub_cert(tls: &Path, ca: &openssl::x509::X509, ca_key: &openssl::pkey::PKey<openssl::pkey::Private>, names: &[String], ips: &[String], days: u32) -> Res<()> {
    use openssl::{asn1::Asn1Time, hash::MessageDigest, pkey::PKey, rsa::Rsa, x509::{X509, X509NameBuilder, extension::{BasicConstraints, ExtendedKeyUsage, KeyUsage, SubjectAlternativeName}}};
    let e = |e: openssl::error::ErrorStack| e.to_string();
    let names = names.iter().filter(|n| !n.is_empty()).cloned().collect::<Vec<_>>();
    if names.is_empty() { return Err("no names for the hub certificate".into()) }
    let key = PKey::from_rsa(Rsa::generate(2048).map_err(e)?).map_err(e)?;
    let mut subject = X509NameBuilder::new().map_err(e)?;
    subject.append_entry_by_text("CN", &names[0]).map_err(e)?;
    let subject = subject.build();
    let mut cert = X509::builder().map_err(e)?;
    cert.set_version(2).map_err(e)?;
    let serial = random_serial()?;
    cert.set_serial_number(&serial).map_err(e)?;
    cert.set_subject_name(&subject).map_err(e)?;
    cert.set_issuer_name(ca.subject_name()).map_err(e)?;
    cert.set_pubkey(&key).map_err(e)?;
    let (from, until) = (Asn1Time::days_from_now(0).map_err(e)?, Asn1Time::days_from_now(days).map_err(e)?);
    cert.set_not_before(&from).map_err(e)?;
    cert.set_not_after(&until).map_err(e)?;
    cert.append_extension(BasicConstraints::new().critical().build().map_err(e)?).map_err(e)?;
    cert.append_extension(KeyUsage::new().critical().digital_signature().key_encipherment().build().map_err(e)?).map_err(e)?;
    cert.append_extension(ExtendedKeyUsage::new().server_auth().build().map_err(e)?).map_err(e)?;
    let mut san = SubjectAlternativeName::new();
    for n in &names { san.dns(n); }
    for ip in ips { san.ip(ip); }
    let san = san.build(&cert.x509v3_context(Some(ca), None)).map_err(e)?;
    cert.append_extension(san).map_err(e)?;
    cert.sign(ca_key, MessageDigest::sha256()).map_err(e)?;
    let mut chain = cert.build().to_pem().map_err(e)?;
    chain.extend(ca.to_pem().map_err(e)?);
    write_private(&tls.join("hub.key"), &key.private_key_to_pem_pkcs8().map_err(e)?)?;
    fs::write(tls.join("hub.pem"), chain).map_err(|e| e.to_string())
}

/// Writes a private key. On Unix the file is owner-only from the moment it exists. On Windows it takes the
/// folder's ACL, which setup limits before any key is made (see lock_new_folder in lib.rs).
fn write_private(path: &Path, bytes: &[u8]) -> Res<()> {
    let tmp = path.with_extension("tmp");
    let _ = fs::remove_file(&tmp);
    let mut options = fs::OpenOptions::new();
    options.write(true).create_new(true);
    #[cfg(unix)]
    std::os::unix::fs::OpenOptionsExt::mode(&mut options, 0o600);
    let mut file = options.open(&tmp).map_err(|e| e.to_string())?;
    file.write_all(bytes).and_then(|_| file.sync_all()).map_err(|e| e.to_string())?;
    drop(file);
    fs::rename(&tmp, path).map_err(|e| e.to_string())
}

/// Makes the hub's CA and certificate in <data>/tls. Returns the hub.json fields for them.
pub fn generate_tls(data: &Path) -> Res<Value> {
    use openssl::{asn1::Asn1Time, hash::MessageDigest, pkey::PKey, rsa::Rsa, x509::{X509, X509NameBuilder, extension::{BasicConstraints, KeyUsage, SubjectKeyIdentifier}}};
    let e = |e: openssl::error::ErrorStack| e.to_string();
    let tls = data.join("tls");
    fs::create_dir_all(&tls).map_err(|e| format!("Can't create {}: {e}", tls.display()))?;
    let ca_key = PKey::from_rsa(Rsa::generate(2048).map_err(e)?).map_err(e)?;
    let mut name = X509NameBuilder::new().map_err(e)?;
    name.append_entry_by_text("O", "Kestrel").map_err(e)?;
    name.append_entry_by_text("CN", &format!("Kestrel hub CA {}", hub_names().0[0])).map_err(e)?;
    let name = name.build();
    let mut ca = X509::builder().map_err(e)?;
    ca.set_version(2).map_err(e)?;
    let serial = random_serial()?;
    ca.set_serial_number(&serial).map_err(e)?;
    ca.set_subject_name(&name).map_err(e)?;
    ca.set_issuer_name(&name).map_err(e)?;
    ca.set_pubkey(&ca_key).map_err(e)?;
    let (from, until) = (Asn1Time::days_from_now(0).map_err(e)?, Asn1Time::days_from_now(CA_DAYS).map_err(e)?);
    ca.set_not_before(&from).map_err(e)?;
    ca.set_not_after(&until).map_err(e)?;
    ca.append_extension(BasicConstraints::new().critical().ca().pathlen(0).build().map_err(e)?).map_err(e)?;
    ca.append_extension(KeyUsage::new().critical().key_cert_sign().crl_sign().build().map_err(e)?).map_err(e)?;
    let ski = SubjectKeyIdentifier::new().build(&ca.x509v3_context(None, None)).map_err(e)?;
    ca.append_extension(ski).map_err(e)?;
    ca.sign(&ca_key, MessageDigest::sha256()).map_err(e)?;
    let ca = ca.build();
    let ca_pem = ca.to_pem().map_err(e)?;
    write_private(&tls.join("ca.key"), &ca_key.private_key_to_pem_pkcs8().map_err(e)?)?;
    fs::write(tls.join("ca.pem"), &ca_pem).map_err(|e| e.to_string())?;
    issue_hub_cert(&tls, &ca, &ca_key, &hub_names().0, &hub_names().1, HUB_CERT_DAYS)?;
    Ok(json!({
        "cert": tls.join("hub.pem"), "key": tls.join("hub.key"), "ca": tls.join("ca.pem"), "tls_generated": true,
        "fingerprint": fingerprint(&ca_pem)?, "ca_pem": String::from_utf8_lossy(&ca_pem),
    }))
}

/// At startup and every hour after, a certificate setup made is reissued from its CA when it is close to expiry or no longer
/// covers this PC's current LAN address. It keeps every name the current certificate has. Screens trust
/// the CA, so they keep connecting. True if there is a new certificate to use.
fn refresh_tls(data: &Path, cfg: &Value) -> bool {
    if cfg["tls_generated"].as_bool() != Some(true) { return false }
    let result = (|| -> Res<bool> {
        let tls = data.join("tls");
        let cert = openssl::x509::X509::from_pem(&fs::read(s(&cfg["cert"])).map_err(|e| e.to_string())?).map_err(|e| e.to_string())?;
        let soon = openssl::asn1::Asn1Time::days_from_now(REISSUE_DAYS).map_err(|e| e.to_string())?;
        let covered: Vec<String> = cert.subject_alt_names().into_iter().flatten().filter_map(|n| n.ipaddress().map(|b| match b.len() {
            4 => std::net::IpAddr::from(<[u8; 4]>::try_from(b).unwrap()).to_string(),
            _ => std::net::IpAddr::from(<[u8; 16]>::try_from(b).unwrap_or([0; 16])).to_string(),
        })).collect();
        if cert.not_after() > soon && hub_names().1.iter().all(|ip| covered.contains(ip)) { return Ok(false) }
        let ca = openssl::x509::X509::from_pem(&fs::read(tls.join("ca.pem")).map_err(|e| e.to_string())?).map_err(|e| e.to_string())?;
        let ca_key = openssl::pkey::PKey::private_key_from_pem(&fs::read(tls.join("ca.key")).map_err(|e| e.to_string())?).map_err(|e| e.to_string())?;
        // Keep the addresses it already had: the network may be down right now, or the PC may move back to one.
        let mut ips = hub_names().1;
        ips.extend(covered.into_iter().rev().filter(|ip| !hub_names().1.contains(ip)).take(6));
        issue_hub_cert(&tls, &ca, &ca_key, &renewal_names(&cert), &ips, HUB_CERT_DAYS)?;
        Ok(true)
    })();
    match result {
        Ok(true) => { log(data, "reissued the hub certificate for this PC's current names and addresses"); true }
        Ok(false) => false,
        Err(e) => { log(data, &format!("couldn't check the hub certificate: {e}")); false }
    }
}

/// Saves hub.json as given, for setup's changes to an existing hub.
pub fn save_config(data: &Path, cfg: &Value) -> Res<()> {
    atomic_json(&data.join("hub.json"), cfg)
}

fn ssl_config(cfg: &Value) -> Res<tiny_http::SslConfig> {
    let read = |k: &str| fs::read(s(&cfg[k])).map_err(|e| format!("Can't read the {k} file: {e}"));
    Ok(tiny_http::SslConfig { certificate: read("cert")?, private_key: read("key")? })
}

/// Runs the hub until the process ends. KESTREL_PASSWORD, KESTREL_TOKEN, and KESTREL_PORT override hub.json.
pub fn run(data: PathBuf, assets: HashMap<String, Vec<u8>>) -> Res<()> {
    let cfg: Value = fs::read_to_string(data.join("hub.json")).ok().and_then(|t| serde_json::from_str(&t).ok()).unwrap_or(json!({}));
    let env = |k: &str| std::env::var(k).ok().filter(|v| !v.is_empty());
    let password = match env("KESTREL_PASSWORD") {
        Some(p) => Some(Password::Argon2(hash_password(&p, &new_salt())?)), // kept in memory only
        None => stored_password(&cfg),
    };
    let token_hash = env("KESTREL_TOKEN").map(|t| sha256(t.as_bytes())).unwrap_or_else(|| s(&cfg["token_sha256"]));
    let (Some(password), false) = (password, token_hash.is_empty()) else {
        return Err(format!("No hub settings in {}. Set this PC up as the hub from Kestrel Admin first.", data.display()));
    };
    let port: u16 = env("KESTREL_PORT").and_then(|p| p.parse().ok()).or(cfg["port"].as_u64().map(|p| p as u16)).unwrap_or(8443);
    // Local verification must not expose test credentials or prompt for LAN firewall access.
    let bind = if env("KESTREL_LOOPBACK").as_deref() == Some("1") { "127.0.0.1" } else { "0.0.0.0" };
    refresh_tls(&data, &cfg);
    if s(&cfg["cert"]).is_empty() && cfg["http"].as_bool() != Some(true) && cfg.as_object().is_some_and(|o| !o.is_empty()) {
        log(&data, "warning: this hub has no certificate and serves plain HTTP. Passwords and player tokens cross the network unencrypted.");
    }
    let server = if !s(&cfg["cert"]).is_empty() {
        tiny_http::Server::https((bind, port), ssl_config(&cfg)?)
    } else {
        tiny_http::Server::http((bind, port))
    }
    .map_err(|e| format!("Can't start the hub on port {port}: {e}"))?;
    let server = Arc::new(server);
    if cfg["tls_generated"].as_bool() == Some(true) {
        let (server, data, cfg) = (server.clone(), data.clone(), cfg.clone());
        std::thread::spawn(move || loop {
            std::thread::sleep(std::time::Duration::from_secs(3600));
            if refresh_tls(&data, &cfg) {
                if let Err(e) = ssl_config(&cfg).and_then(|c| server.replace_certificate(c).map_err(|e| e.to_string())) {
                    log(&data, &format!("couldn't start using the new certificate: {e}"));
                }
            }
        });
    }
    // The startup task has no console, so a hub that can't start says why in hub.log.
    let hub = Arc::new(Hub::new(data.clone(), password, token_hash, assets, !s(&cfg["cert"]).is_empty()).inspect_err(|e| log(&data, e))?);
    log(&data, &format!("Kestrel hub serving {} on port {port}", data.display()));
    let busy = Arc::new(std::sync::atomic::AtomicUsize::new(0));
    for req in server.incoming_requests() {
        use std::sync::atomic::Ordering::SeqCst;
        if busy.load(SeqCst) >= MAX_CONNECTIONS {
            let _ = req.respond(tiny_http::Response::from_string("busy").with_status_code(503));
            continue;
        }
        struct Slot(Arc<std::sync::atomic::AtomicUsize>);
        impl Drop for Slot {
            fn drop(&mut self) {
                self.0.fetch_sub(1, SeqCst); // runs even if the request panics
            }
        }
        busy.fetch_add(1, SeqCst);
        let (hub, slot) = (hub.clone(), Slot(busy.clone()));
        std::thread::spawn(move || {
            let _slot = slot;
            hub.respond(req);
        });
    }
    Ok(())
}

#[cfg(test)]
mod password_tests {
    use super::*;

    fn temp(tag: &str) -> PathBuf {
        std::env::temp_dir().join(format!("kestrel-{tag}-{}-{}", std::process::id(), SystemTime::now().duration_since(UNIX_EPOCH).unwrap().as_nanos()))
    }
    fn read(data: &Path) -> Value {
        serde_json::from_str(&fs::read_to_string(data.join("hub.json")).unwrap()).unwrap()
    }

    #[test]
    fn new_hubs_store_argon2id_with_an_install_salt() {
        let (a, b) = (temp("argon-a"), temp("argon-b"));
        write_config(&a, "correct horse", "player-token-0123", 8443, "", "").unwrap();
        write_config(&b, "correct horse", "player-token-0123", 8443, "", "").unwrap();
        let (cfg, other) = (read(&a), read(&b));
        assert!(cfg["password_sha256"].is_null(), "no unsalted hash is written");
        let phc = s(&cfg["password_argon2"]);
        assert!(phc.starts_with("$argon2id$v=19$"), "{phc}");
        assert!(phc.contains(&format!("${}$", s(&cfg["password_salt"]))), "hashed with this install's salt");
        assert_ne!(cfg["password_salt"], other["password_salt"]);
        assert_ne!(cfg["password_argon2"], other["password_argon2"], "the same password hashes differently per install");
        let hub = Hub::new(a.clone(), stored_password(&cfg).unwrap(), sha256(b"t"), HashMap::new(), false).unwrap();
        assert!(hub.password_ok("correct horse"));
        assert!(hub.password_ok("correct horse"), "the in-memory check agrees on the next request");
        assert!(!hub.password_ok("correct horse "));
        assert!(!hub.password_ok(""));
        for d in [a, b] { fs::remove_dir_all(d).unwrap(); }
    }

    #[test]
    fn legacy_sha256_is_accepted_once_then_replaced_with_argon2id() {
        let data = temp("legacy");
        fs::create_dir_all(&data).unwrap();
        let legacy = json!({ "password_sha256": sha256(b"old password"), "token_sha256": sha256(b"tok"), "token": "tok", "port": 8443, "cert": "", "key": "" });
        atomic_json(&data.join("hub.json"), &legacy).unwrap();
        let hub = Hub::new(data.clone(), stored_password(&legacy).unwrap(), sha256(b"tok"), HashMap::new(), false).unwrap();
        assert!(!hub.password_ok("wrong password"));
        assert_eq!(read(&data), legacy, "a wrong password changes nothing");
        assert!(!hub.password_ok(&sha256(b"old password")), "the stored hash is not itself a password");

        assert!(hub.password_ok("old password"), "the old hash is accepted at sign-in");
        let cfg = read(&data);
        assert!(cfg["password_sha256"].is_null(), "and removed");
        assert!(s(&cfg["password_argon2"]).starts_with("$argon2id$") && !s(&cfg["password_salt"]).is_empty());
        assert_eq!((&cfg["token"], &cfg["port"]), (&legacy["token"], &legacy["port"]), "the rest of hub.json is kept");
        assert!(matches!(*hub.password.lock().unwrap(), Password::Argon2(_)));

        // After a restart only the Argon2id hash exists.
        let restarted = Hub::new(data.clone(), stored_password(&cfg).unwrap(), sha256(b"tok"), HashMap::new(), false).unwrap();
        assert!(matches!(stored_password(&cfg), Some(Password::Argon2(_))));
        assert!(restarted.password_ok("old password"));
        assert!(!restarted.password_ok("wrong password"));
        fs::remove_dir_all(data).unwrap();
    }
}

#[cfg(test)]
mod safety_tests {
    use super::*;

    fn temp(tag: &str) -> PathBuf {
        std::env::temp_dir().join(format!("kestrel-{tag}-{}-{}", std::process::id(), SystemTime::now().duration_since(UNIX_EPOCH).unwrap().as_nanos()))
    }

    #[test]
    fn a_cut_off_upload_is_put_right_at_startup() {
        let data = temp("recover");
        let id = "0123456789abcdef";
        let old = data.join(format!("upload-{id}-old"));
        fs::create_dir_all(&old).unwrap();
        fs::create_dir_all(data.join(format!("upload-{id}"))).unwrap();
        fs::create_dir_all(data.join("content/hall")).unwrap();
        fs::create_dir_all(data.join("releases")).unwrap();
        fs::create_dir_all(data.join("upload-notes")).unwrap();
        fs::write(old.join("index.html"), "the copy from before").unwrap();
        fs::write(data.join("releases/x-000000000000.tmp"), "half").unwrap();
        fs::write(data.join(format!("upload-{id}.json")), r#"{"name":"hall/tide"}"#).unwrap();
        recover_uploads(&data);
        assert_eq!(fs::read_to_string(data.join("content/hall/tide/index.html")).unwrap(), "the copy from before");
        let mut left: Vec<String> = fs::read_dir(&data).unwrap().flatten().map(|e| e.file_name().to_string_lossy().into_owned()).filter(|n| n != "hub.log").collect();
        left.sort();
        assert_eq!(left, ["content", "releases", "upload-notes"], "only the upload's own leftovers go");
        assert_eq!(fs::read_dir(data.join("releases")).unwrap().count(), 0);
        fs::remove_dir_all(data).unwrap();
    }

    #[test]
    fn guesses_sent_together_cannot_pass_the_limit() {
        let data = temp("guess");
        fs::create_dir_all(&data).unwrap();
        let hub = Arc::new(Hub::new(data.clone(), Password::Argon2(hash_password("right", &new_salt()).unwrap()), sha256(b"t"), HashMap::new(), false).unwrap());
        let tries: Vec<_> = (0..40).map(|i| { let hub = hub.clone(); std::thread::spawn(move || hub.try_password("10.0.0.9", &format!("guess {i}"))) }).collect();
        let results: Vec<Guess> = tries.into_iter().map(|t| t.join().unwrap()).collect();
        assert_eq!(results.iter().filter(|r| **r == Guess::Wrong).count(), MAX_FAILURES as usize);
        assert_eq!(results.iter().filter(|r| **r == Guess::LockedOut).count(), 40 - MAX_FAILURES as usize);
        assert_eq!(hub.try_password("10.0.0.9", "right"), Guess::LockedOut);
        assert_eq!(hub.try_password("10.0.0.10", "right"), Guess::Right, "other addresses aren't affected");
        fs::remove_dir_all(data).unwrap();
    }

    #[test]
    fn names_log_lines_and_page_keys() {
        for bad in ["con", "NUL.txt", "com1", "lunch.", "lunch ", "a\"b", "what?"] { assert!(windows_refuses(bad), "{bad}") }
        for good in ["lunch", "console", "com10", "v1.2", "com0.png"] { assert!(!windows_refuses(good), "{good}") }
        assert_eq!(for_log("/preview/abc123/hall%2Ftide/index.html"), "/preview/.../hall%2Ftide/index.html");
        assert_eq!(for_log("/p/74RMGP3A"), "/p/...");
        assert_eq!(for_log("/api/shot?host=x"), "/api/shot");
        let page = String::from_utf8(with_page_keys(b"\n<!DOCTYPE html><title>x</title>")).unwrap();
        assert!(page.starts_with("\n<!DOCTYPE html><script>") && page.ends_with("</script><title>x</title>"));
        assert!(String::from_utf8(with_page_keys(b"plain")).unwrap().ends_with("</script>plain"));
    }
}
