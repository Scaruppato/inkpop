// Automatic updates from GitHub releases (github.com/Scaruppato/inkpop).
//
// 1. Check: once at startup and once a day, ask GitHub for the latest release (one HTTPS request,
//    no data about the user is sent). If its version is newer, the tray offers it.
// 2. Install, on the user's click: download InkPop.exe and InkPop.exe.sha256 from that release,
//    check the SHA-256, put the new exe in place of the running one (renamed InkPop.old.exe,
//    deleted at the next start) and restart.
// Network and hashing use what Windows already has (WinHTTP, BCrypt): no extra libraries.
use crate::util::wide;
use std::ptr::null_mut;
use std::sync::Mutex;
use windows_sys::Win32::Networking::WinHttp::*;
use windows_sys::Win32::Security::Cryptography::*;

pub const REPO: &str = "Scaruppato/inkpop";
pub const REPO_URL: &str = "github.com/Scaruppato/inkpop";

#[derive(Clone)]
pub struct Release { pub version: String, exe_url: String, sha_url: String }

static FOUND: Mutex<Option<Release>> = Mutex::new(None);

/// the newer release found by the last check, if any
pub fn available() -> Option<Release> { FOUND.lock().ok().and_then(|f| f.clone()) }

/// (1, 2, 3) from "v1.2.3" or "1.2"
fn parse_version(s: &str) -> (u32, u32, u32) {
    let n: Vec<u32> = s.trim().trim_start_matches(['v', 'V']).split('.').map(|p| p.trim().parse().unwrap_or(0)).collect();
    (*n.first().unwrap_or(&0), *n.get(1).unwrap_or(&0), *n.get(2).unwrap_or(&0))
}

pub fn current() -> (u32, u32, u32) { parse_version(env!("CARGO_PKG_VERSION")) }

/// one HTTPS GET (redirects followed); the body, or a short error
fn get(url: &str) -> Result<Vec<u8>, String> {
    let rest = url.strip_prefix("https://").ok_or("not https")?;
    let (host, path) = rest.split_once('/').map(|(h, p)| (h, format!("/{}", p))).unwrap_or((rest, "/".into()));
    unsafe {
        let session = WinHttpOpen(wide("InkPop-updater").as_ptr(), WINHTTP_ACCESS_TYPE_AUTOMATIC_PROXY, null_mut(), null_mut(), 0);
        if session.is_null() { return Err("network".into()); }
        let close = |h: *mut core::ffi::c_void| { if !h.is_null() { WinHttpCloseHandle(h); } };
        let conn = WinHttpConnect(session, wide(host).as_ptr(), 443, 0);
        let req = if conn.is_null() { null_mut() } else {
            WinHttpOpenRequest(conn, wide("GET").as_ptr(), wide(&path).as_ptr(), null_mut(), null_mut(), null_mut(), WINHTTP_FLAG_SECURE)
        };
        let headers = wide("Accept: application/vnd.github+json, application/octet-stream\r\n");
        let ok = !req.is_null()
            && WinHttpSendRequest(req, headers.as_ptr(), u32::MAX, null_mut(), 0, 0, 0) != 0
            && WinHttpReceiveResponse(req, null_mut()) != 0;
        let mut status = 0u32;
        if ok {
            let mut len = 4u32;
            WinHttpQueryHeaders(req, WINHTTP_QUERY_STATUS_CODE | WINHTTP_QUERY_FLAG_NUMBER, null_mut(),
                &mut status as *mut u32 as *mut _, &mut len, null_mut());
        }
        let mut body = Vec::new();
        if ok && status == 200 {
            loop {
                let mut avail = 0u32;
                if WinHttpQueryDataAvailable(req, &mut avail) == 0 || avail == 0 { break; }
                let start = body.len();
                body.resize(start + avail as usize, 0);
                let mut read = 0u32;
                if WinHttpReadData(req, body[start..].as_mut_ptr() as *mut _, avail, &mut read) == 0 { body.truncate(start); break; }
                body.truncate(start + read as usize);
                if body.len() > 64 * 1024 * 1024 { break; }
            }
        }
        close(req); close(conn); close(session);
        if !ok { return Err("network".into()); }
        if status != 200 { return Err(format!("HTTP {}", status)); }
        Ok(body)
    }
}

/// the value of the first `"key": "..."` after position `from`
fn json_str(s: &str, key: &str, from: usize) -> Option<(String, usize)> {
    let pat = format!("\"{}\"", key);
    let i = s[from..].find(&pat)? + from + pat.len();
    let q = s[i..].find('"')? + i + 1;
    let e = s[q..].find('"')? + q;
    Some((s[q..e].to_string(), e))
}

/// asks GitHub for the latest release; Some if it is newer than this exe
fn latest() -> Result<Option<Release>, String> {
    let body = get(&format!("https://api.github.com/repos/{}/releases/latest", REPO))?;
    let s = String::from_utf8_lossy(&body);
    let (tag, _) = json_str(&s, "tag_name", 0).ok_or("no release")?;
    if parse_version(&tag) <= current() { return Ok(None); }
    let (mut exe_url, mut sha_url) = (String::new(), String::new());
    let mut pos = 0;
    while let Some((u, e)) = json_str(&s, "browser_download_url", pos) {
        if u.ends_with("/InkPop.exe") { exe_url = u.clone(); }
        if u.ends_with("/InkPop.exe.sha256") { sha_url = u; }
        pos = e;
    }
    if exe_url.is_empty() || sha_url.is_empty() { return Err("files missing".into()); }
    Ok(Some(Release { version: tag.trim_start_matches(['v', 'V']).to_string(), exe_url, sha_url }))
}

/// test aid (--check-update): the result of one check, as text
pub fn describe_check() -> String {
    match latest() {
        Ok(Some(r)) => format!("newer: {} ({})", r.version, r.exe_url),
        Ok(None) => format!("up to date ({})", env!("CARGO_PKG_VERSION")),
        Err(e) => format!("error: {}", e),
    }
}

/// checks in the background; when a newer release exists, tells the tray window (message `msg`)
pub fn check_async(notify: isize, msg: u32) {
    std::thread::spawn(move || {
        if let Ok(Some(rel)) = latest() {
            if let Ok(mut f) = FOUND.lock() { *f = Some(rel); }
            unsafe { windows_sys::Win32::UI::WindowsAndMessaging::PostMessageW(notify as _, msg, 0, 0); }
        }
    });
}

fn sha256_hex(data: &[u8]) -> Option<String> {
    unsafe {
        let mut alg: BCRYPT_ALG_HANDLE = null_mut();
        if BCryptOpenAlgorithmProvider(&mut alg, BCRYPT_SHA256_ALGORITHM, null_mut(), 0) != 0 { return None; }
        let mut out = [0u8; 32];
        let st = BCryptHash(alg, null_mut(), 0, data.as_ptr(), data.len() as u32, out.as_mut_ptr(), 32);
        BCryptCloseAlgorithmProvider(alg, 0);
        if st != 0 { return None; }
        Some(out.iter().map(|b| format!("{:02x}", b)).collect())
    }
}

/// downloads, checks and puts the new exe in place; Ok(()) means: restart now
fn install(rel: &Release) -> Result<(), String> {
    let exe = get(&rel.exe_url)?;
    let sha = String::from_utf8_lossy(&get(&rel.sha_url)?).to_lowercase();
    let expected = sha.split_whitespace().next().unwrap_or("").to_string();
    if expected.len() != 64 || sha256_hex(&exe).as_deref() != Some(expected.as_str()) { return Err("SHA-256".into()); }
    if exe.len() < 100 * 1024 || &exe[..2] != b"MZ" { return Err("file".into()); }
    let me = std::env::current_exe().map_err(|e| e.to_string())?;
    let old = me.with_file_name("InkPop.old.exe");
    let _ = std::fs::remove_file(&old);
    std::fs::rename(&me, &old).map_err(|e| e.to_string())?;
    if let Err(e) = std::fs::write(&me, &exe) {
        let _ = std::fs::rename(&old, &me);
        return Err(e.to_string());
    }
    Ok(())
}

/// installs in the background, then tells the tray window: wparam 1 = done (restart), 0 = failed
static LAST_ERROR: Mutex<String> = Mutex::new(String::new());
pub fn last_error() -> String { LAST_ERROR.lock().map(|e| e.clone()).unwrap_or_default() }

pub fn install_async(rel: Release, notify: isize, msg: u32) {
    std::thread::spawn(move || {
        let ok = match install(&rel) {
            Ok(()) => 1,
            Err(e) => { if let Ok(mut l) = LAST_ERROR.lock() { *l = e; } 0 }
        };
        unsafe { windows_sys::Win32::UI::WindowsAndMessaging::PostMessageW(notify as _, msg, ok, 0); }
    });
}

/// starts the new exe (it waits for this one to close) with the version it replaced
pub fn restart() {
    if let Ok(me) = std::env::current_exe() {
        let _ = std::process::Command::new(me).arg("--updated").spawn();
    }
}

/// at startup: removes what the last update left behind
pub fn cleanup() {
    if let Ok(me) = std::env::current_exe() {
        let old = me.with_file_name("InkPop.old.exe");
        for _ in 0..20 {
            if !old.exists() || std::fs::remove_file(&old).is_ok() { break; }
            std::thread::sleep(std::time::Duration::from_millis(250));
        }
    }
}
