use std::fs::{self, File};
use std::io::Write;
use std::path::{Path, PathBuf};
use std::sync::atomic::{AtomicU64, Ordering};

use base64::engine::general_purpose::STANDARD as B64;
use base64::Engine;
use chrono::Utc;

use crate::models::{AppSettings, AuditSession, HistoryEntry};

const DPAPI_PREFIX: &str = "dpapi:v1:";
static TMP_SEQ: AtomicU64 = AtomicU64::new(1);

pub fn is_portable_mode() -> bool {
    if let Ok(exe) = std::env::current_exe() {
        if let Some(dir) = exe.parent() {
            return dir.join(".portable").exists();
        }
    }
    false
}

pub fn app_data_dir() -> PathBuf {
    if is_portable_mode() {
        if let Ok(exe) = std::env::current_exe() {
            if let Some(dir) = exe.parent() {
                let data_dir = dir.join("data");
                let _ = fs::create_dir_all(&data_dir);
                return data_dir;
            }
        }
    }
    let base = std::env::var_os("LOCALAPPDATA")
        .map(PathBuf::from)
        .unwrap_or_else(|| PathBuf::from("."));
    let dir = base.join("STORM TRANSLATE GAMES AGENT");
    let _ = fs::create_dir_all(&dir);
    dir
}

pub fn webview_data_dir() -> PathBuf {
    let dir = app_data_dir().join("webview2");
    let _ = fs::create_dir_all(&dir);
    dir
}

pub fn cache_root_dir() -> PathBuf {
    let dir = app_data_dir().join("cache");
    let _ = fs::create_dir_all(&dir);
    dir
}

pub fn session_cache_dir(session_id: &str) -> PathBuf {
    let mut safe: String = session_id
        .chars()
        .map(|c| {
            if c.is_ascii_alphanumeric() || c == '_' || c == '-' {
                c
            } else {
                '_'
            }
        })
        .collect();
    if safe.is_empty() || safe == "." || safe == ".." || safe.chars().all(|c| c == '.') {
        safe = "session".to_string();
    }
    let dir = cache_root_dir().join(safe);
    let _ = fs::create_dir_all(&dir);
    dir
}

pub fn settings_path() -> PathBuf {
    app_data_dir().join("settings.json")
}

pub fn history_path() -> PathBuf {
    app_data_dir().join("history.json")
}

pub fn read_text_bom_safe(path: &Path) -> Result<String, String> {
    let bytes = fs::read(path).map_err(|e| format!("Read failed {}: {e}", path.display()))?;
    if bytes.starts_with(&[0xEF, 0xBB, 0xBF]) {
        return Ok(String::from_utf8_lossy(&bytes[3..]).into_owned());
    }
    if bytes.starts_with(&[0xFF, 0xFE]) {
        let (cow, _, _) = encoding_rs::UTF_16LE.decode(&bytes[2..]);
        return Ok(cow.into_owned());
    }
    if bytes.starts_with(&[0xFE, 0xFF]) {
        let (cow, _, _) = encoding_rs::UTF_16BE.decode(&bytes[2..]);
        return Ok(cow.into_owned());
    }
    Ok(String::from_utf8_lossy(&bytes).into_owned())
}

pub fn write_atomic_bytes(path: &Path, data: &[u8]) -> Result<(), String> {
    if let Some(parent) = path.parent() {
        fs::create_dir_all(parent).map_err(|e| format!("mkdir {}: {e}", parent.display()))?;
    }
    let pid = std::process::id();
    let seq = TMP_SEQ.fetch_add(1, Ordering::Relaxed);
    let file_name = path
        .file_name()
        .and_then(|n| n.to_str())
        .unwrap_or("data");
    let tmp = path.with_file_name(format!("{file_name}.{pid}.{seq}.tmp"));

    let write_res = (|| -> Result<(), String> {
        let mut f = File::create(&tmp).map_err(|e| format!("create tmp {}: {e}", tmp.display()))?;
        f.write_all(data)
            .map_err(|e| format!("write tmp {}: {e}", tmp.display()))?;
        f.sync_all()
            .map_err(|e| format!("sync tmp {}: {e}", tmp.display()))?;
        drop(f);
        replace_file_atomic(&tmp, path)
    })();

    if write_res.is_err() {
        let _ = fs::remove_file(&tmp);
    }
    write_res
}

fn replace_file_atomic(tmp: &Path, dst: &Path) -> Result<(), String> {
    #[cfg(target_os = "windows")]
    {
        use std::ffi::OsStr;
        use std::os::windows::ffi::OsStrExt;
        use windows_sys::Win32::Storage::FileSystem::{
            MoveFileExW, MOVEFILE_REPLACE_EXISTING, MOVEFILE_WRITE_THROUGH,
        };
        let src_w: Vec<u16> = OsStr::new(tmp).encode_wide().chain(Some(0)).collect();
        let dst_w: Vec<u16> = OsStr::new(dst).encode_wide().chain(Some(0)).collect();
        let ok = unsafe {
            MoveFileExW(
                src_w.as_ptr(),
                dst_w.as_ptr(),
                MOVEFILE_REPLACE_EXISTING | MOVEFILE_WRITE_THROUGH,
            )
        };
        if ok == 0 {
            let err = std::io::Error::last_os_error();
            return Err(format!("MoveFileExW {}: {err}", dst.display()));
        }
        Ok(())
    }
    #[cfg(not(target_os = "windows"))]
    {
        fs::rename(tmp, dst).map_err(|e| format!("rename {}: {e}", dst.display()))
    }
}

pub fn dpapi_encrypt_string(plain: &str) -> Result<String, String> {
    if plain.is_empty() {
        return Ok(String::new());
    }
    if plain.starts_with(DPAPI_PREFIX) {
        return Ok(plain.to_string());
    }
    #[cfg(target_os = "windows")]
    unsafe {
        use windows_sys::Win32::Foundation::LocalFree;
        use windows_sys::Win32::Security::Cryptography::{
            CryptProtectData, CRYPTPROTECT_UI_FORBIDDEN, CRYPT_INTEGER_BLOB,
        };
        let bytes = plain.as_bytes();
        let in_blob = CRYPT_INTEGER_BLOB {
            cbData: bytes.len() as u32,
            pbData: bytes.as_ptr() as *mut u8,
        };
        let mut out_blob = CRYPT_INTEGER_BLOB {
            cbData: 0,
            pbData: std::ptr::null_mut(),
        };
        let ok = CryptProtectData(
            &in_blob,
            std::ptr::null(),
            std::ptr::null(),
            std::ptr::null_mut(),
            std::ptr::null(),
            CRYPTPROTECT_UI_FORBIDDEN,
            &mut out_blob,
        );
        if ok == 0 || out_blob.pbData.is_null() {
            return Err("CryptProtectData failed".to_string());
        }
        let slice = std::slice::from_raw_parts(out_blob.pbData, out_blob.cbData as usize);
        let encoded = format!("{DPAPI_PREFIX}{}", B64.encode(slice));
        LocalFree(out_blob.pbData as *mut _);
        Ok(encoded)
    }
    #[cfg(not(target_os = "windows"))]
    {
        Ok(plain.to_string())
    }
}

pub fn dpapi_decrypt_string(stored: &str) -> Result<String, String> {
    let Some(b64) = stored.strip_prefix(DPAPI_PREFIX) else {
        return Ok(stored.to_string());
    };
    #[cfg(target_os = "windows")]
    unsafe {
        use windows_sys::Win32::Foundation::LocalFree;
        use windows_sys::Win32::Security::Cryptography::{
            CryptUnprotectData, CRYPTPROTECT_UI_FORBIDDEN, CRYPT_INTEGER_BLOB,
        };
        let raw = B64.decode(b64).map_err(|e| format!("dpapi b64 decode: {e}"))?;
        let in_blob = CRYPT_INTEGER_BLOB {
            cbData: raw.len() as u32,
            pbData: raw.as_ptr() as *mut u8,
        };
        let mut out_blob = CRYPT_INTEGER_BLOB {
            cbData: 0,
            pbData: std::ptr::null_mut(),
        };
        let ok = CryptUnprotectData(
            &in_blob,
            std::ptr::null_mut(),
            std::ptr::null(),
            std::ptr::null_mut(),
            std::ptr::null(),
            CRYPTPROTECT_UI_FORBIDDEN,
            &mut out_blob,
        );
        if ok == 0 || out_blob.pbData.is_null() {
            return Err("CryptUnprotectData failed".to_string());
        }
        let len = out_blob.cbData as usize;
        let slice = std::slice::from_raw_parts(out_blob.pbData, len);
        let plain = String::from_utf8(slice.to_vec())
            .map_err(|e| format!("dpapi utf8 decode: {e}"));
        // Zeroize decrypted plaintext buffer before freeing Win32 memory
        for i in 0..len {
            std::ptr::write_volatile(out_blob.pbData.add(i), 0u8);
        }
        LocalFree(out_blob.pbData as *mut _);
        plain
    }
    #[cfg(not(target_os = "windows"))]
    {
        let raw = B64.decode(b64).map_err(|e| format!("dpapi b64 decode: {e}"))?;
        String::from_utf8(raw).map_err(|e| format!("dpapi utf8 decode: {e}"))
    }
}

pub fn map_win32_lang_id(lang_id: u16) -> &'static str {
    let primary = lang_id & 0x03FF;
    match primary {
        0x07 => "de",
        0x0A => "es",
        0x0C => "fr",
        0x10 => "it",
        0x16 => "pt-BR",
        0x2A => "vi",
        0x23 => "be",
        0x19 => "ru",
        0x22 => "uk",
        0x20 => "ur",
        0x01 => "ar",
        0x39 => "hi",
        0x45 => "bn",
        0x11 => "ja",
        0x04 => "zh",
        _ => "en",
    }
}

pub fn detect_os_language() -> String {
    #[cfg(target_os = "windows")]
    unsafe {
        use windows_sys::Win32::Globalization::{
            GetSystemDefaultUILanguage, GetUserDefaultUILanguage,
        };
        let user_id = GetUserDefaultUILanguage();
        let lang_id = if user_id != 0 {
            user_id
        } else {
            GetSystemDefaultUILanguage()
        };
        return map_win32_lang_id(lang_id).to_string();
    }
    #[cfg(not(target_os = "windows"))]
    {
        "en".to_string()
    }
}

pub(crate) const API_KEY_SENTINEL: &str = "__DPAPI_STORED__";

pub(crate) fn normalize_loaded_settings(mut s: AppSettings) -> (AppSettings, bool) {
    s.silent_bg = true;
    let mut needs_resave = false;
    if s.schema_version < 2 {
        if s.target_level.eq_ignore_ascii_case("Q16") {
            s.target_level = "Q18".to_string();
        }
        if s.python_exe.trim().eq_ignore_ascii_case("python") {
            s.python_exe = crate::models::detect_default_python_exe();
        }
        s.schema_version = 2;
        needs_resave = true;
    }
    if s.translator_api_key == API_KEY_SENTINEL {
        s.translator_api_key.clear();
    }
    if s.language.trim().is_empty() {
        s.language = "auto".to_string();
    }
    if s.language == "pt" {
        s.language = "pt-BR".to_string();
    }
    if s.tools_dir.trim().is_empty() || !Path::new(&s.tools_dir).is_dir() {
        s.tools_dir = crate::models::detect_default_tools_dir();
    }
    if s.agy_exe.trim().is_empty() {
        s.agy_exe = crate::models::detect_default_agy_exe();
    }
    if s.settings_modal_w < 680 {
        s.settings_modal_w = 920;
    }
    if s.settings_modal_h < 480 {
        s.settings_modal_h = 748;
    }
    if !s.translator_api_key.is_empty() {
        if s.translator_api_key.starts_with(DPAPI_PREFIX) {
            if let Ok(plain) = dpapi_decrypt_string(&s.translator_api_key) {
                s.translator_api_key = plain;
            } else {
                // Do not leak raw dpapi:v1:... ciphertext into runtime memory/UI/API calls
                s.translator_api_key.clear();
                needs_resave = false;
            }
        } else {
            needs_resave = true;
        }
    }
    (s, needs_resave)
}

#[derive(Debug, Clone, serde::Serialize, serde::Deserialize, Default)]
#[serde(default)]
pub struct EcosystemProfile {
    pub theme: String,
    pub accent: String,
    pub font: String,
    pub language: String,
    pub scale: String,
    pub updated_by: String,
    pub updated_at: String,
}

pub fn ecosystem_profile_path() -> PathBuf {
    if let Ok(appdata) = std::env::var("APPDATA") {
        let dir = PathBuf::from(appdata).join("STORM");
        let _ = fs::create_dir_all(&dir);
        return dir.join("ecosystem_profile.json");
    }
    app_data_dir().join("ecosystem_profile.json")
}

pub fn load_ecosystem_profile_from(path: &Path) -> Option<EcosystemProfile> {
    if !path.is_file() {
        return None;
    }
    let txt = read_text_bom_safe(path).ok()?;
    serde_json::from_str::<EcosystemProfile>(&txt).ok()
}

pub fn merge_ecosystem_profile(s: &mut AppSettings, prof: &EcosystemProfile) {
    let valid_themes = ["midnight", "night", "dark", "day", "fantasy", "cyberpunk", "warhammer", "elemental", "storm"];
    if valid_themes.contains(&prof.theme.as_str()) {
        s.theme = prof.theme.clone();
    }
    if prof.accent.starts_with('#') && prof.accent.len() == 7 {
        s.accent = prof.accent.to_ascii_uppercase();
    }
    if !prof.font.trim().is_empty() {
        s.font = prof.font.clone();
    }
    if !prof.language.trim().is_empty() {
        s.language = prof.language.clone();
    }
    if !prof.scale.trim().is_empty() {
        s.scale = prof.scale.clone();
    }
}

pub fn save_ecosystem_profile_to(path: &Path, settings: &AppSettings) -> Result<(), String> {
    if let Some(parent) = path.parent() {
        let _ = fs::create_dir_all(parent);
    }
    let prof = EcosystemProfile {
        theme: settings.theme.clone(),
        accent: settings.accent.clone(),
        font: settings.font.clone(),
        language: settings.language.clone(),
        scale: settings.scale.clone(),
        updated_by: "STORM TRANSLATE GAMES AGENT".to_string(),
        updated_at: Utc::now().to_rfc3339(),
    };
    let json = serde_json::to_string_pretty(&prof).map_err(|e| e.to_string())?;
    write_atomic_bytes(path, json.as_bytes())
}

pub fn load_settings() -> AppSettings {
    let p = settings_path();
    let bak = p.with_file_name("settings.json.bak");
    if p.is_file() {
        match read_text_bom_safe(&p) {
            Ok(txt) => match serde_json::from_str::<AppSettings>(&txt) {
                Ok(parsed) => {
                    let (mut s, needs_resave) = normalize_loaded_settings(parsed);
                    if s.sync_ecosystem_profile {
                        if let Some(prof) = load_ecosystem_profile_from(&ecosystem_profile_path()) {
                            merge_ecosystem_profile(&mut s, &prof);
                        }
                    }
                    if needs_resave {
                        let _ = save_settings(&s);
                    }
                    return s;
                }
                Err(_) => {
                    let ts = Utc::now().format("%Y%m%d_%H%M%S");
                    let corrupt = p.with_file_name(format!("settings.json.corrupt.{ts}"));
                    let _ = fs::rename(&p, &corrupt);
                }
            },
            Err(_) => {}
        }
    }
    if bak.is_file() {
        if let Ok(txt) = read_text_bom_safe(&bak) {
            if let Ok(parsed) = serde_json::from_str::<AppSettings>(&txt) {
                let (s, _) = normalize_loaded_settings(parsed);
                let _ = save_settings(&s);
                return s;
            }
        }
    }
    let mut s = AppSettings::default();
    if s.sync_ecosystem_profile {
        if let Some(prof) = load_ecosystem_profile_from(&ecosystem_profile_path()) {
            merge_ecosystem_profile(&mut s, &prof);
        }
    }
    s
}

pub fn save_settings(settings: &AppSettings) -> Result<(), String> {
    let p = settings_path();
    let mut disk = settings.clone();
    if disk.translator_api_key == API_KEY_SENTINEL {
        disk.translator_api_key.clear();
    }
    if !disk.translator_api_key.is_empty() && !disk.translator_api_key.starts_with(DPAPI_PREFIX) {
        disk.translator_api_key = dpapi_encrypt_string(&disk.translator_api_key)?;
    }
    let json = serde_json::to_string_pretty(&disk).map_err(|e| e.to_string())?;
    write_atomic_bytes(&p, json.as_bytes())?;
    // Keep settings.json.bak synced with encrypted payload (never retain stale plaintext keys)
    let bak = p.with_file_name("settings.json.bak");
    let _ = write_atomic_bytes(&bak, json.as_bytes());
    if settings.sync_ecosystem_profile {
        let _ = save_ecosystem_profile_to(&ecosystem_profile_path(), settings);
    }
    Ok(())
}

pub fn load_history() -> Vec<HistoryEntry> {
    let p = history_path();
    if let Ok(txt) = read_text_bom_safe(&p) {
        if let Ok(items) = serde_json::from_str::<Vec<HistoryEntry>>(&txt) {
            return items;
        }
    }
    Vec::new()
}

pub fn save_history(history: &[HistoryEntry]) -> Result<(), String> {
    let capped: Vec<&HistoryEntry> = history.iter().take(40).collect();
    let json = serde_json::to_string_pretty(&capped).map_err(|e| e.to_string())?;
    write_atomic_bytes(&history_path(), json.as_bytes())
}

pub fn save_session_snapshot(session: &AuditSession) -> Result<PathBuf, String> {
    let dir = session_cache_dir(&session.session_id);
    let path = dir.join("session.json");
    let json = serde_json::to_string(session).map_err(|e| e.to_string())?;
    write_atomic_bytes(&path, json.as_bytes())?;
    Ok(path)
}

pub fn load_session_snapshot(path: &Path) -> Result<AuditSession, String> {
    let txt = read_text_bom_safe(path)?;
    serde_json::from_str::<AuditSession>(&txt).map_err(|e| e.to_string())
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn ecosystem_profile_roundtrip_and_merge() {
        let tmp = std::env::temp_dir().join(format!("stga_eco_test_{}.json", std::process::id()));
        let mut src = AppSettings::default();
        src.theme = "storm".to_string();
        src.accent = "#06B6D4".to_string();
        src.font = "Manrope".to_string();
        src.language = "ja".to_string();
        src.scale = "115".to_string();
        save_ecosystem_profile_to(&tmp, &src).expect("save eco");
        let loaded = load_ecosystem_profile_from(&tmp).expect("load eco");
        let mut dst = AppSettings::default();
        merge_ecosystem_profile(&mut dst, &loaded);
        assert_eq!(dst.theme, "storm");
        assert_eq!(dst.accent, "#06B6D4");
        assert_eq!(dst.font, "Manrope");
        assert_eq!(dst.language, "ja");
        assert_eq!(dst.scale, "115");
        let _ = fs::remove_file(&tmp);
    }

    #[test]
    fn dpapi_corrupt_blob_does_not_leak_raw_prefix() {
        let mut s = AppSettings::default();
        s.translator_api_key = "dpapi:v1:NOT_VALID_BASE64!!!".to_string();
        let (norm, _) = normalize_loaded_settings(s);
        assert!(norm.translator_api_key.is_empty(), "corrupt dpapi blob must not leak into runtime key");
    }

    #[test]
    fn win32_lang_id_maps_all_16_and_falls_back_to_en() {
        let cases = [
            (0x0407, "de"),
            (0x040A, "es"),
            (0x040C, "fr"),
            (0x0410, "it"),
            (0x0416, "pt-BR"),
            (0x042A, "vi"),
            (0x0423, "be"),
            (0x0419, "ru"),
            (0x0422, "uk"),
            (0x0420, "ur"),
            (0x0401, "ar"),
            (0x0439, "hi"),
            (0x0445, "bn"),
            (0x0411, "ja"),
            (0x0804, "zh"),
            (0x0409, "en"),
            (0x0412, "en"),
        ];
        for (id, expected) in cases {
            assert_eq!(map_win32_lang_id(id), expected, "LANGID 0x{id:04X}");
        }
    }

    #[test]
    fn session_cache_dir_rejects_traversal() {
        let d1 = session_cache_dir("..");
        let d2 = session_cache_dir(".");
        let d3 = session_cache_dir("");
        let root = cache_root_dir();
        assert_eq!(d1.parent(), Some(root.as_path()));
        assert_eq!(d2.parent(), Some(root.as_path()));
        assert_eq!(d3.parent(), Some(root.as_path()));
    }

    #[test]
    fn dpapi_roundtrip_and_utf16_bom_read() {
        let secret = "sk-storm-test-12345";
        let enc = dpapi_encrypt_string(secret).expect("encrypt");
        assert!(enc.starts_with(DPAPI_PREFIX) || cfg!(not(target_os = "windows")));
        assert_eq!(dpapi_decrypt_string(&enc).expect("decrypt"), secret);

        let dir = std::env::temp_dir().join(format!("stga_storage_test_{}", std::process::id()));
        let _ = fs::create_dir_all(&dir);
        let p = dir.join("utf16.txt");
        let mut bytes = vec![0xFF, 0xFE];
        for u in "Привет".encode_utf16() {
            bytes.extend_from_slice(&u.to_le_bytes());
        }
        write_atomic_bytes(&p, &bytes).expect("atomic write");
        assert_eq!(read_text_bom_safe(&p).expect("read utf16"), "Привет");
        let _ = fs::remove_dir_all(&dir);
    }
}
