use std::fs;
use std::path::{Path, PathBuf};

use crate::models::{AppSettings, AuditSession, HistoryEntry};

pub fn app_data_dir() -> PathBuf {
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
    let safe: String = session_id
        .chars()
        .map(|c| if c.is_ascii_alphanumeric() || c == '_' || c == '-' { c } else { '_' })
        .collect();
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
    let text = String::from_utf8_lossy(&bytes).into_owned();
    Ok(text.strip_prefix('\u{FEFF}').unwrap_or(&text).to_string())
}

pub fn write_atomic_bytes(path: &Path, data: &[u8]) -> Result<(), String> {
    if let Some(parent) = path.parent() {
        fs::create_dir_all(parent).map_err(|e| format!("mkdir {}: {e}", parent.display()))?;
    }
    let tmp = path.with_extension("tmp");
    fs::write(&tmp, data).map_err(|e| format!("write tmp {}: {e}", tmp.display()))?;
    fs::rename(&tmp, path).map_err(|e| format!("rename {}: {e}", path.display()))?;
    Ok(())
}

pub fn load_settings() -> AppSettings {
    let p = settings_path();
    if let Ok(txt) = read_text_bom_safe(&p) {
        if let Ok(mut s) = serde_json::from_str::<AppSettings>(&txt) {
            s.silent_bg = true;
            if s.tools_dir.trim().is_empty() || !Path::new(&s.tools_dir).is_dir() {
                s.tools_dir = crate::models::detect_default_tools_dir();
            }
            if s.agy_exe.trim().is_empty() {
                s.agy_exe = crate::models::detect_default_agy_exe();
            }
            return s;
        }
    }
    AppSettings::default()
}

pub fn save_settings(settings: &AppSettings) -> Result<(), String> {
    let json = serde_json::to_string_pretty(settings).map_err(|e| e.to_string())?;
    write_atomic_bytes(&settings_path(), json.as_bytes())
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
