use std::fs::File;
use std::io::Write;
use std::path::{Path, PathBuf};

use chrono::Utc;
use serde_json::Value;
use sha2::{Digest, Sha256};

use crate::models::UpdateInfo;

const SGW_LATEST_URL: &str =
    "https://stormgamesworld.ru/api/programs/releases?repo=STORM_TRANSLATE_GAMES_AGENT&latest=1";
const GITHUB_LATEST_URL: &str =
    "https://api.github.com/repos/ReiKatari/STORM_TRANSLATE_GAMES_AGENT/releases/latest";

pub fn current_version() -> &'static str {
    env!("CARGO_PKG_VERSION")
}

pub fn normalize_semver(raw: &str) -> Option<(u32, u32, u32)> {
    let cleaned = raw.trim().trim_start_matches('v').trim_start_matches('V');
    let core = cleaned
        .split(['-', '+', ' '])
        .next()
        .unwrap_or(cleaned)
        .trim();
    let mut parts = core.split('.').filter(|s| !s.is_empty());
    let major = parts.next()?.parse::<u32>().ok()?;
    let minor = parts.next().and_then(|s| s.parse::<u32>().ok()).unwrap_or(0);
    let patch = parts.next().and_then(|s| s.parse::<u32>().ok()).unwrap_or(0);
    Some((major, minor, patch))
}

pub fn is_newer_version(remote: &str, current: &str) -> bool {
    let Some(r) = normalize_semver(remote) else {
        return false;
    };
    let Some(c) = normalize_semver(current) else {
        return false;
    };
    r > c
}

fn extract_https_host(raw_url: &str) -> Option<String> {
    let trimmed = raw_url.trim();
    let rest = trimmed.strip_prefix("https://")?;
    let authority = rest.split(['/', '?', '#']).next()?;
    let host_port = authority.rsplit('@').next()?;
    let host = host_port.split(':').next()?;
    if host.is_empty() {
        return None;
    }
    Some(host.to_ascii_lowercase())
}

pub fn is_allowed_download_url(raw_url: &str) -> bool {
    let Some(host) = extract_https_host(raw_url) else {
        return false;
    };
    matches!(
        host.as_str(),
        "stormgamesworld.ru"
            | "github.com"
            | "api.github.com"
            | "objects.githubusercontent.com"
            | "release-assets.githubusercontent.com"
    )
}

pub fn extract_expected_sha256(notes: &str, asset_name: &str) -> Option<String> {
    let target = asset_name.to_ascii_lowercase();
    for line in notes.lines() {
        let lower = line.to_ascii_lowercase();
        if !target.is_empty() && !lower.contains(&target) {
            continue;
        }
        for tok in line.split(|c: char| !c.is_ascii_hexdigit()) {
            if tok.len() == 64 {
                return Some(tok.to_ascii_lowercase());
            }
        }
    }
    None
}

fn find_setup_asset(assets: &[Value]) -> (String, String, u64) {
    let mut fallback = (String::new(), String::new(), 0u64);
    for a in assets {
        let name = a
            .get("name")
            .and_then(|v| v.as_str())
            .unwrap_or("")
            .to_string();
        let url = a
            .get("browser_download_url")
            .or_else(|| a.get("download_url"))
            .or_else(|| a.get("url"))
            .and_then(|v| v.as_str())
            .unwrap_or("")
            .to_string();
        let size = a
            .get("size")
            .or_else(|| a.get("sizeBytes"))
            .or_else(|| a.get("size_bytes"))
            .and_then(|v| v.as_u64())
            .unwrap_or(0);
        if url.is_empty() || name.is_empty() {
            continue;
        }
        let lower = name.to_ascii_lowercase();
        if lower.ends_with("_setup.exe") || lower.ends_with("setup.exe") {
            return (name, url, size);
        }
        if fallback.0.is_empty() && lower.ends_with(".exe") {
            fallback = (name, url, size);
        }
    }
    fallback
}

fn parse_release_json(json: &Value, source: &str) -> Option<UpdateInfo> {
    let rel = json.get("release").unwrap_or(json);
    let tag = rel
        .get("tag_name")
        .or_else(|| rel.get("version"))
        .and_then(|v| v.as_str())
        .unwrap_or("")
        .trim()
        .trim_start_matches('v')
        .trim_start_matches('V')
        .to_string();
    if tag.is_empty() {
        return None;
    }
    let current = current_version().to_string();
    let has_update = is_newer_version(&tag, &current);
    let title = rel
        .get("name")
        .or_else(|| rel.get("title"))
        .and_then(|v| v.as_str())
        .map(|s| s.to_string())
        .unwrap_or_else(|| format!("STORM TRANSLATE GAMES AGENT {tag}"));
    let notes = rel
        .get("body")
        .or_else(|| rel.get("notes"))
        .and_then(|v| v.as_str())
        .unwrap_or("")
        .to_string();
    let published_at = rel
        .get("published_at")
        .or_else(|| rel.get("createdAt"))
        .or_else(|| rel.get("created_at"))
        .and_then(|v| v.as_str())
        .unwrap_or("")
        .to_string();
    let default_url = if source == "github" {
        format!("https://github.com/ReiKatari/STORM_TRANSLATE_GAMES_AGENT/releases/tag/{tag}")
    } else {
        "https://stormgamesworld.ru/programs?repo=STORM_TRANSLATE_GAMES_AGENT".to_string()
    };
    let release_url = rel
        .get("html_url")
        .and_then(|v| v.as_str())
        .filter(|s| s.starts_with("https://"))
        .map(|s| {
            if s.contains("0.0.0.0") {
                default_url.clone()
            } else {
                s.to_string()
            }
        })
        .unwrap_or(default_url);
    let assets = rel
        .get("assets")
        .and_then(|v| v.as_array())
        .map(|v| v.as_slice())
        .unwrap_or(&[]);
    let (asset_name, download_url, asset_size) = find_setup_asset(assets);
    let mut expected_sha256 = rel
        .get("sha256")
        .and_then(|v| v.as_str())
        .map(|s| s.trim().trim_start_matches("sha256:").to_string())
        .filter(|s| s.len() == 64 && s.bytes().all(|b| b.is_ascii_hexdigit()))
        .unwrap_or_default();
    if expected_sha256.is_empty() && !asset_name.is_empty() {
        for a in assets {
            let nm = a.get("name").and_then(|v| v.as_str()).unwrap_or("");
            if nm.eq_ignore_ascii_case(&asset_name) {
                if let Some(dig) = a
                    .get("sha256")
                    .or_else(|| a.get("digest"))
                    .and_then(|v| v.as_str())
                {
                    let hex = dig.trim().trim_start_matches("sha256:");
                    if hex.len() == 64 && hex.bytes().all(|b| b.is_ascii_hexdigit()) {
                        expected_sha256 = hex.to_ascii_lowercase();
                        break;
                    }
                }
            }
        }
    }

    let (sgw_download_url, sgw_asset_name, sgw_asset_size, sgw_release_url) =
        if source == "stormgamesworld" {
            (
                download_url.clone(),
                asset_name.clone(),
                asset_size,
                release_url.clone(),
            )
        } else {
            (String::new(), String::new(), 0, String::new())
        };
    let (github_download_url, github_asset_name, github_asset_size, github_release_url) =
        if source == "github" {
            (
                download_url.clone(),
                asset_name.clone(),
                asset_size,
                release_url.clone(),
            )
        } else {
            (String::new(), String::new(), 0, String::new())
        };

    Some(UpdateInfo {
        current_version: current,
        latest_version: tag,
        has_update,
        title,
        notes,
        download_url,
        source: source.to_string(),
        asset_name,
        checked_at: Utc::now().to_rfc3339(),
        published_at,
        asset_size,
        release_url,
        sgw_download_url,
        sgw_asset_name,
        sgw_asset_size,
        sgw_release_url,
        github_download_url,
        github_asset_name,
        github_asset_size,
        github_release_url,
        expected_sha256,
        error: String::new(),
    })
}

fn populate_matching_mirrors(
    mut chosen: UpdateInfo,
    sgw_opt: Option<UpdateInfo>,
    gh_opt: Option<UpdateInfo>,
) -> UpdateInfo {
    let target_ver = normalize_semver(&chosen.latest_version);
    if let Some(s) = sgw_opt {
        if normalize_semver(&s.latest_version) == target_ver {
            chosen.sgw_download_url = s.download_url;
            chosen.sgw_asset_name = s.asset_name;
            chosen.sgw_asset_size = s.asset_size;
            chosen.sgw_release_url = s.release_url;
            if chosen.published_at.is_empty() {
                chosen.published_at = s.published_at;
            }
            if chosen.expected_sha256.is_empty() && !s.expected_sha256.is_empty() {
                chosen.expected_sha256 = s.expected_sha256;
            }
        }
    }
    if let Some(g) = gh_opt {
        if normalize_semver(&g.latest_version) == target_ver {
            chosen.github_download_url = g.download_url;
            chosen.github_asset_name = g.asset_name;
            chosen.github_asset_size = g.asset_size;
            chosen.github_release_url = g.release_url;
            if chosen.published_at.is_empty() {
                chosen.published_at = g.published_at;
            }
            if chosen.expected_sha256.is_empty() && !g.expected_sha256.is_empty() {
                chosen.expected_sha256 = g.expected_sha256;
            }
        }
    }
    chosen
}

#[cfg(target_os = "windows")]
struct WinHttpHandle(*mut core::ffi::c_void);
#[cfg(target_os = "windows")]
impl Drop for WinHttpHandle {
    fn drop(&mut self) {
        if !self.0.is_null() {
            unsafe {
                windows_sys::Win32::Networking::WinHttp::WinHttpCloseHandle(self.0);
            }
        }
    }
}

#[cfg(target_os = "windows")]
fn parse_https_parts(raw_url: &str) -> Result<(String, u16, String), String> {
    let trimmed = raw_url.trim();
    let rest = trimmed
        .strip_prefix("https://")
        .ok_or_else(|| "Only HTTPS URLs are allowed".to_string())?;
    let (authority, path_part) = match rest.find('/') {
        Some(idx) => (&rest[..idx], &rest[idx..]),
        None => (rest, "/"),
    };
    let host_port = authority.rsplit('@').next().unwrap_or(authority);
    let (host, port) = match host_port.rsplit_once(':') {
        Some((h, p)) => (h, p.parse::<u16>().unwrap_or(443)),
        None => (host_port, 443),
    };
    if host.is_empty() {
        return Err("Empty host".to_string());
    }
    Ok((host.to_string(), port, path_part.to_string()))
}

#[cfg(target_os = "windows")]
fn winhttp_get_bytes<F>(
    raw_url: &str,
    accept: &str,
    enforce_allowlist: bool,
    mut on_progress: F,
) -> Result<(u16, Vec<u8>), String>
where
    F: FnMut(u64, u64),
{
    use std::ffi::OsStr;
    use std::os::windows::ffi::OsStrExt;
    use windows_sys::Win32::Networking::WinHttp::{
        WinHttpConnect, WinHttpOpen, WinHttpOpenRequest, WinHttpQueryHeaders, WinHttpReadData,
        WinHttpReceiveResponse, WinHttpSendRequest, WinHttpSetTimeouts,
        WINHTTP_ACCESS_TYPE_AUTOMATIC_PROXY, WINHTTP_FLAG_SECURE, WINHTTP_QUERY_CONTENT_LENGTH,
        WINHTTP_QUERY_LOCATION, WINHTTP_QUERY_STATUS_CODE,
    };

    let to_wide = |s: &str| -> Vec<u16> {
        OsStr::new(s).encode_wide().chain(Some(0)).collect()
    };

    let mut current_url = raw_url.to_string();
    for _hop in 0..6 {
        if enforce_allowlist && !is_allowed_download_url(&current_url) {
            return Err("Blocked untrusted update download URL".to_string());
        }
        let (host, port, path) = parse_https_parts(&current_url)?;
        let agent = to_wide(&format!("STORM-TG-AGENT/{}", current_version()));
        let host_w = to_wide(&host);
        let method_w = to_wide("GET");
        let path_w = to_wide(&path);
        let hdr_str = format!("Accept: {accept}\r\n");
        let hdr_w = to_wide(&hdr_str);

        unsafe {
            let h_session = WinHttpHandle(WinHttpOpen(
                agent.as_ptr(),
                WINHTTP_ACCESS_TYPE_AUTOMATIC_PROXY,
                std::ptr::null(),
                std::ptr::null(),
                0,
            ));
            if h_session.0.is_null() {
                return Err("WinHttpOpen failed".to_string());
            }
            WinHttpSetTimeouts(h_session.0, 7_000, 7_000, 15_000, 60_000);
            let h_conn = WinHttpHandle(WinHttpConnect(h_session.0, host_w.as_ptr(), port, 0));
            if h_conn.0.is_null() {
                return Err(format!("WinHttpConnect failed for {host}"));
            }
            let h_req = WinHttpHandle(WinHttpOpenRequest(
                h_conn.0,
                method_w.as_ptr(),
                path_w.as_ptr(),
                std::ptr::null(),
                std::ptr::null(),
                std::ptr::null(),
                WINHTTP_FLAG_SECURE,
            ));
            if h_req.0.is_null() {
                return Err("WinHttpOpenRequest failed".to_string());
            }
            if WinHttpSendRequest(
                h_req.0,
                hdr_w.as_ptr(),
                (hdr_w.len() - 1) as u32,
                std::ptr::null(),
                0,
                0,
                0,
            ) == 0
            {
                return Err("WinHttpSendRequest failed".to_string());
            }
            if WinHttpReceiveResponse(h_req.0, std::ptr::null_mut()) == 0 {
                return Err("WinHttpReceiveResponse failed".to_string());
            }

            let mut status_buf = [0u16; 16];
            let mut status_sz = (status_buf.len() * 2) as u32;
            let mut idx = 0u32;
            let mut status_code = 0u16;
            if WinHttpQueryHeaders(
                h_req.0,
                WINHTTP_QUERY_STATUS_CODE,
                std::ptr::null(),
                status_buf.as_mut_ptr() as *mut _,
                &mut status_sz,
                &mut idx,
            ) != 0
            {
                let slen = (status_sz as usize) / 2;
                status_code = String::from_utf16_lossy(&status_buf[..slen])
                    .trim_matches('\0')
                    .trim()
                    .parse::<u16>()
                    .unwrap_or(0);
            }

            if matches!(status_code, 301 | 302 | 303 | 307 | 308) {
                let mut loc_buf = [0u16; 2048];
                let mut loc_sz = (loc_buf.len() * 2) as u32;
                let mut lidx = 0u32;
                if WinHttpQueryHeaders(
                    h_req.0,
                    WINHTTP_QUERY_LOCATION,
                    std::ptr::null(),
                    loc_buf.as_mut_ptr() as *mut _,
                    &mut loc_sz,
                    &mut lidx,
                ) != 0
                {
                    let llen = (loc_sz as usize) / 2;
                    let loc = String::from_utf16_lossy(&loc_buf[..llen])
                        .trim_matches('\0')
                        .trim()
                        .to_string();
                    if !loc.is_empty() {
                        current_url = loc;
                        continue;
                    }
                }
                return Err("HTTP redirect missing Location".to_string());
            }

            let mut cl_buf = [0u16; 32];
            let mut cl_sz = (cl_buf.len() * 2) as u32;
            let mut cidx = 0u32;
            let total = if WinHttpQueryHeaders(
                h_req.0,
                WINHTTP_QUERY_CONTENT_LENGTH,
                std::ptr::null(),
                cl_buf.as_mut_ptr() as *mut _,
                &mut cl_sz,
                &mut cidx,
            ) != 0
            {
                let clen = (cl_sz as usize) / 2;
                String::from_utf16_lossy(&cl_buf[..clen])
                    .trim_matches('\0')
                    .trim()
                    .parse::<u64>()
                    .unwrap_or(0)
            } else {
                0
            };

            let mut out = Vec::with_capacity(if total > 0 && total < 200 * 1024 * 1024 {
                total as usize
            } else {
                4096
            });
            let mut buf = [0u8; 32768];
            let mut got_total = 0u64;
            loop {
                let mut read = 0u32;
                if WinHttpReadData(
                    h_req.0,
                    buf.as_mut_ptr() as *mut _,
                    buf.len() as u32,
                    &mut read,
                ) == 0
                {
                    break;
                }
                if read == 0 {
                    break;
                }
                out.extend_from_slice(&buf[..read as usize]);
                got_total += read as u64;
                on_progress(got_total, total);
                if got_total > 256 * 1024 * 1024 {
                    return Err("Update download exceeds safety limit".to_string());
                }
            }
            return Ok((status_code, out));
        }
    }
    Err("Too many HTTP redirects".to_string())
}

#[cfg(target_os = "windows")]
fn fetch_mirror(url: &str, source: &str) -> Option<UpdateInfo> {
    let accept = if source == "github" {
        "application/vnd.github+json"
    } else {
        "application/json"
    };
    let (status, bytes) = winhttp_get_bytes(url, accept, true, |_, _| {}).ok()?;
    if !(200..300).contains(&status) {
        return None;
    }
    let json: Value = serde_json::from_slice(&bytes).ok()?;
    parse_release_json(&json, source)
}

#[cfg(not(target_os = "windows"))]
fn fetch_mirror(_url: &str, _source: &str) -> Option<UpdateInfo> {
    None
}

pub fn check_for_updates_blocking() -> UpdateInfo {
    let cur = current_version().to_string();
    let sgw_opt = fetch_mirror(SGW_LATEST_URL, "stormgamesworld");
    let gh_opt = fetch_mirror(GITHUB_LATEST_URL, "github");

    let chosen = match (sgw_opt.as_ref(), gh_opt.as_ref()) {
        (Some(s), Some(g)) => {
            let sv = normalize_semver(&s.latest_version).unwrap_or((0, 0, 0));
            let gv = normalize_semver(&g.latest_version).unwrap_or((0, 0, 0));
            if gv > sv {
                g.clone()
            } else {
                s.clone()
            }
        }
        (Some(s), None) => s.clone(),
        (None, Some(g)) => g.clone(),
        (None, None) => {
            return UpdateInfo {
                current_version: cur.clone(),
                latest_version: cur,
                has_update: false,
                title: String::new(),
                notes: String::new(),
                download_url: String::new(),
                source: "error".to_string(),
                asset_name: String::new(),
                checked_at: Utc::now().to_rfc3339(),
                published_at: String::new(),
                asset_size: 0,
                release_url: String::new(),
                sgw_download_url: String::new(),
                sgw_asset_name: String::new(),
                sgw_asset_size: 0,
                sgw_release_url: String::new(),
                github_download_url: String::new(),
                github_asset_name: String::new(),
                github_asset_size: 0,
                github_release_url: String::new(),
                expected_sha256: String::new(),
                error: "ERR:update_error_default".to_string(),
            };
        }
    };

    populate_matching_mirrors(chosen, sgw_opt, gh_opt)
}

#[cfg(target_os = "windows")]
pub fn verify_authenticode(path: &Path) -> bool {
    use std::ffi::OsStr;
    use std::os::windows::ffi::OsStrExt;
    use windows_sys::Win32::Security::WinTrust::{
        WinVerifyTrust, WINTRUST_ACTION_GENERIC_VERIFY_V2, WINTRUST_DATA, WINTRUST_DATA_0,
        WINTRUST_FILE_INFO, WTD_CHOICE_FILE, WTD_REVOKE_NONE, WTD_REVOKE_WHOLECHAIN,
        WTD_STATEACTION_CLOSE, WTD_STATEACTION_VERIFY, WTD_UI_NONE,
    };
    let wide: Vec<u16> = OsStr::new(path).encode_wide().chain(Some(0)).collect();
    let mut file_info = WINTRUST_FILE_INFO {
        cbStruct: std::mem::size_of::<WINTRUST_FILE_INFO>() as u32,
        pcwszFilePath: wide.as_ptr(),
        hFile: std::ptr::null_mut(),
        pgKnownSubject: std::ptr::null_mut(),
    };
    let mut action = WINTRUST_ACTION_GENERIC_VERIFY_V2;
    let mut trust_data = WINTRUST_DATA {
        cbStruct: std::mem::size_of::<WINTRUST_DATA>() as u32,
        pPolicyCallbackData: std::ptr::null_mut(),
        pSIPClientData: std::ptr::null_mut(),
        dwUIChoice: WTD_UI_NONE,
        fdwRevocationChecks: WTD_REVOKE_WHOLECHAIN,
        dwUnionChoice: WTD_CHOICE_FILE,
        Anonymous: WINTRUST_DATA_0 {
            pFile: &mut file_info,
        },
        dwStateAction: WTD_STATEACTION_VERIFY,
        hWVTStateData: std::ptr::null_mut(),
        pwszURLReference: std::ptr::null_mut(),
        dwProvFlags: 0,
        dwUIContext: 0,
        pSignatureSettings: std::ptr::null_mut(),
    };
    let status = unsafe {
        WinVerifyTrust(
            std::ptr::null_mut(),
            &mut action,
            &mut trust_data as *mut _ as *mut _,
        )
    };
    trust_data.dwStateAction = WTD_STATEACTION_CLOSE;
    unsafe {
        let _ = WinVerifyTrust(
            std::ptr::null_mut(),
            &mut action,
            &mut trust_data as *mut _ as *mut _,
        );
    }
    if status != 0 {
        // Offline revocation fallback only (still verifies full cryptographic signature + pinned thumbprint)
        let mut offline_td = WINTRUST_DATA {
            cbStruct: std::mem::size_of::<WINTRUST_DATA>() as u32,
            pPolicyCallbackData: std::ptr::null_mut(),
            pSIPClientData: std::ptr::null_mut(),
            dwUIChoice: WTD_UI_NONE,
            fdwRevocationChecks: WTD_REVOKE_NONE,
            dwUnionChoice: WTD_CHOICE_FILE,
            Anonymous: WINTRUST_DATA_0 { pFile: &mut file_info },
            dwStateAction: WTD_STATEACTION_VERIFY,
            hWVTStateData: std::ptr::null_mut(),
            pwszURLReference: std::ptr::null_mut(),
            dwProvFlags: 0,
            dwUIContext: 0,
            pSignatureSettings: std::ptr::null_mut(),
        };
        let status_off = unsafe {
            WinVerifyTrust(std::ptr::null_mut(), &mut action, &mut offline_td as *mut _ as *mut _)
        };
        offline_td.dwStateAction = WTD_STATEACTION_CLOSE;
        unsafe {
            let _ = WinVerifyTrust(std::ptr::null_mut(), &mut action, &mut offline_td as *mut _ as *mut _);
        }
        if status_off != 0 {
            return false;
        }
    }
    verify_signer_is_storm_team(&wide)
}

#[cfg(target_os = "windows")]
fn verify_signer_is_storm_team(wide_path: &[u16]) -> bool {
    use windows_sys::Win32::Security::Cryptography::{
        CertCloseStore, CertEnumCertificatesInStore, CertGetCertificateContextProperty,
        CertGetNameStringW, CryptMsgClose, CryptQueryObject, CERT_NAME_SIMPLE_DISPLAY_TYPE,
        CERT_QUERY_CONTENT_FLAG_PKCS7_SIGNED_EMBED, CERT_QUERY_FORMAT_FLAG_BINARY,
        CERT_QUERY_OBJECT_FILE, CERT_SHA1_HASH_PROP_ID,
    };
    const EXPECTED_THUMBPRINT: &str = "D996584B7CA0B17D2A348D321D06F1071CA46E58";
    let mut store: windows_sys::Win32::Security::Cryptography::HCERTSTORE = std::ptr::null_mut();
    let mut msg: *mut std::ffi::c_void = std::ptr::null_mut();
    let ok = unsafe {
        CryptQueryObject(
            CERT_QUERY_OBJECT_FILE,
            wide_path.as_ptr().cast(),
            CERT_QUERY_CONTENT_FLAG_PKCS7_SIGNED_EMBED,
            CERT_QUERY_FORMAT_FLAG_BINARY,
            0,
            std::ptr::null_mut(),
            std::ptr::null_mut(),
            std::ptr::null_mut(),
            &mut store,
            &mut msg,
            std::ptr::null_mut(),
        )
    };
    if ok == 0 || store.is_null() {
        if !msg.is_null() {
            unsafe { CryptMsgClose(msg); }
        }
        return false;
    }
    let mut matched = false;
    let mut cert = std::ptr::null();
    loop {
        cert = unsafe { CertEnumCertificatesInStore(store, cert) };
        if cert.is_null() {
            break;
        }
        let mut buf = [0u16; 256];
        let n = unsafe {
            CertGetNameStringW(
                cert,
                CERT_NAME_SIMPLE_DISPLAY_TYPE,
                0,
                std::ptr::null(),
                buf.as_mut_ptr(),
                buf.len() as u32,
            )
        };
        if n > 1 {
            let name = String::from_utf16_lossy(&buf[..(n as usize - 1)]);
            if name.trim().eq_ignore_ascii_case("STORM TEAM") {
                let mut hash = [0u8; 20];
                let mut hlen: u32 = hash.len() as u32;
                let hok = unsafe {
                    CertGetCertificateContextProperty(
                        cert,
                        CERT_SHA1_HASH_PROP_ID,
                        hash.as_mut_ptr().cast(),
                        &mut hlen,
                    )
                };
                if hok != 0 && hlen == 20 {
                    let hex: String = hash.iter().map(|b| format!("{b:02X}")).collect();
                    if hex == EXPECTED_THUMBPRINT {
                        matched = true;
                        break;
                    }
                }
            }
        }
    }
    unsafe {
        if !cert.is_null() {
            windows_sys::Win32::Security::Cryptography::CertFreeCertificateContext(cert);
        }
        CertCloseStore(store, 0);
        if !msg.is_null() {
            CryptMsgClose(msg);
        }
    }
    matched
}

#[cfg(not(target_os = "windows"))]
pub fn verify_authenticode(_path: &Path) -> bool {
    false
}

pub fn download_and_verify_installer<F>(
    info: &UpdateInfo,
    mirror: &str,
    mut on_progress: F,
) -> Result<PathBuf, String>
where
    F: FnMut(u64, u64, u8),
{
    let (url, asset_name) = if mirror == "github" && !info.github_download_url.is_empty() {
        (info.github_download_url.as_str(), info.github_asset_name.as_str())
    } else if !info.sgw_download_url.is_empty() {
        (info.sgw_download_url.as_str(), info.sgw_asset_name.as_str())
    } else {
        (info.download_url.as_str(), info.asset_name.as_str())
    };
    if !is_allowed_download_url(url) {
        return Err("Blocked untrusted update download URL".to_string());
    }
    if asset_name.is_empty() || !asset_name.to_ascii_lowercase().ends_with(".exe") {
        return Err("No valid installer asset found in release".to_string());
    }
    #[cfg(target_os = "windows")]
    {
        let (status, bytes) =
            winhttp_get_bytes(url, "application/octet-stream", true, |got, total| {
                let pct = if total > 0 {
                    ((got.saturating_mul(100)) / total).min(100) as u8
                } else {
                    0
                };
                on_progress(got, total, pct);
            })?;
        if !(200..300).contains(&status) {
            return Err(format!("HTTP {status} downloading installer"));
        }
        let mut hasher = Sha256::new();
        hasher.update(&bytes);
        let actual_sha = format!("{:x}", hasher.finalize());
        let expected_sha = if !info.expected_sha256.trim().is_empty() {
            Some(info.expected_sha256.trim().to_string())
        } else {
            extract_expected_sha256(&info.notes, asset_name)
        };
        let Some(expected_sha) = expected_sha else {
            return Err("SHA-256 checksum missing in release metadata (fail-closed)".to_string());
        };
        if !actual_sha.eq_ignore_ascii_case(&expected_sha) {
            return Err("SHA-256 verification failed for downloaded installer".to_string());
        }
        let safe_name = crate::deconstructor::sanitize_archive_filename(asset_name);
        let stage_dir = crate::storage::app_data_dir()
            .join("updates")
            .join(format!("upd_{}_{}", std::process::id(), chrono::Utc::now().timestamp_millis()));
        let _ = std::fs::create_dir_all(&stage_dir);
        let dest = stage_dir.join(safe_name);
        let mut f = File::create(&dest).map_err(|e| format!("create installer tmp: {e}"))?;
        f.write_all(&bytes)
            .map_err(|e| format!("write installer tmp: {e}"))?;
        f.sync_all()
            .map_err(|e| format!("sync installer tmp: {e}"))?;
        drop(f);
        if !verify_authenticode(&dest) {
            let _ = std::fs::remove_file(&dest);
            return Err("Authenticode signature verification failed".to_string());
        }
        Ok(dest)
    }
    #[cfg(not(target_os = "windows"))]
    {
        let _ = (on_progress, asset_name);
        Err("Updates are supported on Windows only".to_string())
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn semver_compare_works() {
        assert_eq!(normalize_semver("v2.6.0"), Some((2, 6, 0)));
        assert_eq!(normalize_semver("2.6"), Some((2, 6, 0)));
        assert!(is_newer_version("2.7.0", "2.6.0"));
        assert!(!is_newer_version("2.6.0", "2.6.0"));
        assert!(!is_newer_version("2.5.9", "2.6.0"));
    }

    #[test]
    fn allowlist_and_sha256_extraction_work() {
        assert!(is_allowed_download_url(
            "https://stormgamesworld.ru/api/programs/download/STORM_TRANSLATE_GAMES_AGENT_2.6.0_Setup.exe"
        ));
        assert!(is_allowed_download_url(
            "https://objects.githubusercontent.com/releases/foo.exe"
        ));
        assert!(is_allowed_download_url(
            "https://release-assets.githubusercontent.com/github-production-release-asset/foo.exe"
        ));
        assert!(!is_allowed_download_url("http://github.com/foo.exe"));
        assert!(!is_allowed_download_url("https://evil.example/foo.exe"));
        let notes = "| `STORM_TRANSLATE_GAMES_AGENT_2.6.0_Setup.exe` | `0123456789abcdef0123456789abcdef0123456789abcdef0123456789abcdef` |";
        assert_eq!(
            extract_expected_sha256(notes, "STORM_TRANSLATE_GAMES_AGENT_2.6.0_Setup.exe"),
            Some("0123456789abcdef0123456789abcdef0123456789abcdef0123456789abcdef".to_string())
        );
    }
}
