use std::path::Path;
use std::sync::atomic::{AtomicBool, Ordering};
use std::time::Instant;

use regex::Regex;
use serde::{Deserialize, Serialize};
use serde_json::{json, Value};

use crate::models::{sanitize_no_emdash, AppSettings, StudioTextEntry, SubtitleCue};
use crate::storage::read_text_bom_safe;

#[derive(Debug, Clone, Serialize, Deserialize)]
pub struct TranslateRequestItem {
    pub id: String,
    pub original: String,
    pub context: String,
    pub prev_line: String,
    pub next_line: String,
    pub max_bytes: Option<usize>,
}

#[derive(Debug, Clone)]
pub struct ResolvedEngine {
    pub provider: String,
    pub label: String,
    pub model: String,
    pub api_key: String,
    pub endpoint: String,
    pub is_fallback_free: bool,
}

#[derive(Debug, Clone)]
pub struct TranslateBatchResult {
    pub engine_label: String,
    pub is_fallback_free: bool,
    pub updates: Vec<(String, String)>,
    pub failed_count: usize,
    pub last_error: Option<String>,
}

fn env_key(names: &[&str]) -> String {
    for n in names {
        if let Ok(v) = std::env::var(n) {
            let t = v.trim();
            if !t.is_empty() {
                return t.to_string();
            }
        }
    }
    String::new()
}

pub fn resolve_engine(settings: &AppSettings) -> ResolvedEngine {
    let prov = settings.translator_provider.trim().to_ascii_lowercase();
    let cfg_key = settings.translator_api_key.trim().to_string();
    let cfg_model = settings.translator_model.trim().to_string();
    let cfg_ep = settings.translator_endpoint.trim().to_string();

    let is_auto = prov.is_empty() || prov == "auto";
    let inferred_from_key: Option<&str> = if is_auto && !cfg_key.is_empty() && !cfg_key.starts_with("dpapi:") {
        let ep_low = cfg_ep.to_ascii_lowercase();
        let mod_low = cfg_model.to_ascii_lowercase();
        if cfg_key.starts_with("AIza") || mod_low.contains("gemini") || ep_low.contains("googleapis") {
            Some("gemini")
        } else if cfg_key.starts_with("sk-ant-") || mod_low.contains("claude") || ep_low.contains("anthropic") {
            Some("claude")
        } else if cfg_key.starts_with("sk-or-") || ep_low.contains("openrouter") {
            Some("openrouter")
        } else if cfg_key.ends_with(":fx") || ep_low.contains("deepl") {
            Some("deepl")
        } else if ep_low.contains("deepseek") || mod_low.contains("deepseek") {
            Some("deepseek")
        } else if cfg_key.starts_with("sk-") || ep_low.contains("openai") || mod_low.contains("gpt") {
            Some("openai")
        } else if !cfg_ep.is_empty() {
            Some("local_llm")
        } else {
            Some("gemini")
        }
    } else {
        None
    };

    let key_for = |name: &str, envs: &[&str]| -> String {
        if !cfg_key.is_empty() && !cfg_key.starts_with("dpapi:") && (prov == name || inferred_from_key == Some(name)) {
            cfg_key.clone()
        } else {
            env_key(envs)
        }
    };

    let gemini_key = key_for("gemini", &["GEMINI_API_KEY", "GOOGLE_API_KEY"]);
    let claude_key = key_for("claude", &["ANTHROPIC_API_KEY"]);
    let openai_key = key_for("openai", &["OPENAI_API_KEY"]);
    let deepseek_key = key_for("deepseek", &["DEEPSEEK_API_KEY"]);
    let openrouter_key = key_for("openrouter", &["OPENROUTER_API_KEY"]);
    let deepl_key = key_for("deepl", &["DEEPL_API_KEY"]);

    let chosen = if is_auto {
        if let Some(k_prov) = inferred_from_key {
            k_prov
        } else if !gemini_key.is_empty() { "gemini" }
        else if !claude_key.is_empty() { "claude" }
        else if !openai_key.is_empty() { "openai" }
        else if !deepseek_key.is_empty() { "deepseek" }
        else if !openrouter_key.is_empty() { "openrouter" }
        else if !deepl_key.is_empty() { "deepl" }
        else if !cfg_ep.is_empty() { "local_llm" }
        else { "google_free" }
    } else {
        prov.as_str()
    };

    match chosen {
        "gemini" => ResolvedEngine {
            provider: "gemini".to_string(),
            label: "Google Gemini".to_string(),
            model: if cfg_model.is_empty() { "gemini-2.5-pro".to_string() } else { cfg_model },
            api_key: gemini_key,
            endpoint: if cfg_ep.is_empty() { "https://generativelanguage.googleapis.com".to_string() } else { cfg_ep },
            is_fallback_free: false,
        },
        "claude" => ResolvedEngine {
            provider: "claude".to_string(),
            label: "Anthropic Claude".to_string(),
            model: if cfg_model.is_empty() { "claude-sonnet-4-5".to_string() } else { cfg_model },
            api_key: claude_key,
            endpoint: if cfg_ep.is_empty() { "https://api.anthropic.com".to_string() } else { cfg_ep },
            is_fallback_free: false,
        },
        "openai" => ResolvedEngine {
            provider: "openai".to_string(),
            label: "OpenAI".to_string(),
            model: if cfg_model.is_empty() { "gpt-4.1".to_string() } else { cfg_model },
            api_key: openai_key,
            endpoint: if cfg_ep.is_empty() { "https://api.openai.com/v1/chat/completions".to_string() } else { cfg_ep },
            is_fallback_free: false,
        },
        "deepseek" => ResolvedEngine {
            provider: "deepseek".to_string(),
            label: "DeepSeek".to_string(),
            model: if cfg_model.is_empty() { "deepseek-chat".to_string() } else { cfg_model },
            api_key: deepseek_key,
            endpoint: if cfg_ep.is_empty() { "https://api.deepseek.com/v1/chat/completions".to_string() } else { cfg_ep },
            is_fallback_free: false,
        },
        "openrouter" => ResolvedEngine {
            provider: "openrouter".to_string(),
            label: "OpenRouter".to_string(),
            model: if cfg_model.is_empty() { "google/gemini-2.5-pro".to_string() } else { cfg_model },
            api_key: openrouter_key,
            endpoint: if cfg_ep.is_empty() { "https://openrouter.ai/api/v1/chat/completions".to_string() } else { cfg_ep },
            is_fallback_free: false,
        },
        "local_llm" => ResolvedEngine {
            provider: "local_llm".to_string(),
            label: "Local LLM (Ollama/LM Studio)".to_string(),
            model: if cfg_model.is_empty() { "qwen2.5:14b".to_string() } else { cfg_model },
            api_key: if cfg_key.starts_with("dpapi:") { String::new() } else { cfg_key },
            endpoint: if cfg_ep.is_empty() { "http://127.0.0.1:11434/v1/chat/completions".to_string() } else { cfg_ep },
            is_fallback_free: false,
        },
        "deepl" => {
            let is_free = deepl_key.ends_with(":fx");
            let ep = if !cfg_ep.is_empty() {
                cfg_ep
            } else if is_free {
                "https://api-free.deepl.com/v2/translate".to_string()
            } else {
                "https://api.deepl.com/v2/translate".to_string()
            };
            ResolvedEngine {
                provider: "deepl".to_string(),
                label: if is_free { "DeepL Free" } else { "DeepL Pro" }.to_string(),
                model: "deepl-nmt".to_string(),
                api_key: deepl_key,
                endpoint: ep,
                is_fallback_free: false,
            }
        }
        _ => ResolvedEngine {
            provider: "google_free".to_string(),
            label: "Google NMT (Free Fallback)".to_string(),
            model: "gtx-nmt".to_string(),
            api_key: String::new(),
            endpoint: "https://translate.googleapis.com".to_string(),
            is_fallback_free: true,
        },
    }
}

pub fn load_project_glossary(source_path: &Path) -> Vec<(String, String)> {
    let mut pairs = Vec::new();
    let dir = if source_path.is_dir() {
        source_path.to_path_buf()
    } else {
        source_path.parent().unwrap_or(source_path).to_path_buf()
    };
    let json_p = dir.join("GLOSSARY.json");
    if let Ok(txt) = read_text_bom_safe(&json_p) {
        if let Ok(v) = serde_json::from_str::<Value>(&txt) {
            if let Some(obj) = v.as_object() {
                for (k, val) in obj {
                    if let Some(tr) = val.as_str() {
                        if !k.trim().is_empty() && !tr.trim().is_empty() {
                            pairs.push((k.trim().to_string(), tr.trim().to_string()));
                        }
                    } else if let Some(arr) = val.as_array() {
                        for it in arr {
                            if let (Some(src), Some(dst)) = (
                                it.get("src").or_else(|| it.get("en")).or_else(|| it.get("jp")).and_then(|x| x.as_str()),
                                it.get("ru").or_else(|| it.get("dst")).or_else(|| it.get("target")).and_then(|x| x.as_str()),
                            ) {
                                pairs.push((src.trim().to_string(), dst.trim().to_string()));
                            }
                        }
                    }
                }
            }
        }
    }
    if pairs.is_empty() {
        let md_p = dir.join("GLOSSARY.md");
        if let Ok(txt) = read_text_bom_safe(&md_p) {
            for line in txt.lines() {
                let t = line.trim();
                if t.starts_with('|') && !t.contains("---") {
                    let cols: Vec<&str> = t.split('|').map(|s| s.trim()).filter(|s| !s.is_empty()).collect();
                    if cols.len() >= 2 && !cols[0].eq_ignore_ascii_case("en") && !cols[0].eq_ignore_ascii_case("оригинал") {
                        pairs.push((cols[0].to_string(), cols[1].to_string()));
                    }
                }
            }
        }
    }
    pairs.truncate(300);
    pairs
}

pub fn filter_glossary_for_batch<'a>(glossary: &'a [(String, String)], items: &[TranslateRequestItem]) -> Vec<&'a (String, String)> {
    let hay: String = items.iter().map(|i| i.original.to_ascii_lowercase()).collect::<Vec<_>>().join(" ");
    glossary
        .iter()
        .filter(|(src, _)| src.len() >= 2 && hay.contains(&src.to_ascii_lowercase()))
        .take(40)
        .collect()
}

pub fn mask_placeholders(input: &str) -> (String, Vec<String>) {
    static RE_PH: std::sync::OnceLock<Regex> = std::sync::OnceLock::new();
    let re = RE_PH.get_or_init(|| {
        Regex::new(r"(%\d*\$?[sdfuxXoc%])|(\{[A-Za-z0-9_]+\})|(\[[A-Za-z0-9_:/\- ]+\])|(<[A-Za-z0-9_/]+>)")
            .expect("placeholder regex")
    });
    let mut tokens = Vec::new();
    let out = re.replace_all(input, |caps: &regex::Captures| {
        let idx = tokens.len();
        tokens.push(caps[0].to_string());
        format!("__STPH{idx}__")
    });
    (out.into_owned(), tokens)
}

pub fn unmask_placeholders(input: &str, tokens: &[String]) -> String {
    let mut out = input.to_string();
    for (idx, tok) in tokens.iter().enumerate() {
        let pat = format!(r"(?i)__?\s*STPH\s*{idx}\s*__?");
        if let Ok(re) = Regex::new(&pat) {
            out = re.replace_all(&out, regex::NoExpand(tok.as_str())).into_owned();
        } else {
            out = out.replace(&format!("__STPH{idx}__"), tok);
        }
    }
    out
}

pub fn sanitize_translation(original: &str, raw_tr: &str) -> String {
    let mut s = sanitize_no_emdash(raw_tr).trim().to_string();
    if !original.starts_with('"') && s.starts_with('"') && s.ends_with('"') && s.len() >= 2 {
        s = s[1..s.len() - 1].trim().to_string();
    }
    if original.contains("[WAIT]") {
        let orig_has_punct_after = original.contains("[WAIT].")
            || original.contains("[WAIT]!")
            || original.contains("[WAIT]?")
            || original.contains("[WAIT],");
        if !orig_has_punct_after {
            static RE_WAIT_PUNCT: std::sync::OnceLock<Regex> = std::sync::OnceLock::new();
            let re = RE_WAIT_PUNCT.get_or_init(|| Regex::new(r" ?\[WAIT\]([.,!?])").unwrap());
            s = re.replace_all(&s, "$1[WAIT]").into_owned();
        }
        if !original.contains(" [WAIT]") {
            s = s.replace(" [WAIT]", "[WAIT]");
        }
    }
    s
}

fn lang_name(code: &str) -> &str {
    let trimmed = code.trim();
    if trimmed.eq_ignore_ascii_case("ru") { "Russian" }
    else if trimmed.eq_ignore_ascii_case("en") { "English" }
    else if trimmed.eq_ignore_ascii_case("ja") || trimmed.eq_ignore_ascii_case("jp") { "Japanese" }
    else if trimmed.eq_ignore_ascii_case("de") { "German" }
    else if trimmed.eq_ignore_ascii_case("fr") { "French" }
    else if trimmed.eq_ignore_ascii_case("es") { "Spanish" }
    else if trimmed.eq_ignore_ascii_case("it") { "Italian" }
    else if trimmed.eq_ignore_ascii_case("pt") { "Portuguese" }
    else if trimmed.eq_ignore_ascii_case("zh") { "Simplified Chinese" }
    else if trimmed.eq_ignore_ascii_case("ko") { "Korean" }
    else if trimmed.eq_ignore_ascii_case("hi") { "Hindi" }
    else if trimmed.eq_ignore_ascii_case("auto") { "Auto-detect" }
    else { trimmed }
}

fn build_llm_prompts(
    items: &[TranslateRequestItem],
    src_lang: &str,
    tgt_lang: &str,
    glossary: &[&(String, String)],
    respect_bytes: bool,
    custom_prompt: &str,
) -> (String, String) {
    let mut sys = format!(
        "You are a senior literary game localization editor working under STORM standards.\n\
         Translate from {} to {}.\n\
         Rules:\n\
         1. Produce natural, idiomatic, literary game dialogue/UI matching tone and character voice.\n\
         2. NEVER use em-dash (U+2014) or en-dash (U+2013); use only ASCII hyphen '-'.\n\
         3. Avoid clumsy abbreviations unless max_bytes strictly forces concise wording.\n\
         4. Preserve EVERY placeholder (%s, %d, {{0}}, [TAG], <TAG>) and line break verbatim.\n\
         5. Respect max_bytes budgets when provided.\n\
         6. Respond ONLY with valid JSON: {{\"translations\":[{{\"id\":\"...\",\"text\":\"...\"}}]}}.",
        lang_name(src_lang),
        lang_name(tgt_lang)
    );
    if !custom_prompt.trim().is_empty() {
        sys.push_str("\nStyle / Tone Instructions:\n");
        sys.push_str(custom_prompt.trim());
    }
    if !glossary.is_empty() {
        sys.push_str("\nGlossary (strictly follow):\n");
        for (k, v) in glossary {
            sys.push_str(&format!("- {k} => {v}\n"));
        }
    }
    let payload: Vec<Value> = items
        .iter()
        .map(|it| {
            let mut obj = json!({
                "id": it.id,
                "original": it.original,
            });
            if !it.context.is_empty() { obj["context"] = json!(it.context); }
            if !it.prev_line.is_empty() { obj["prev"] = json!(it.prev_line); }
            if !it.next_line.is_empty() { obj["next"] = json!(it.next_line); }
            if respect_bytes {
                if let Some(mb) = it.max_bytes.filter(|&m| m > 0) {
                    obj["max_bytes"] = json!(mb);
                }
            }
            obj
        })
        .collect();
    let user = json!({ "items": payload }).to_string();
    (sys, user)
}

pub fn parse_llm_json_response(text: &str) -> Vec<(String, String)> {
    let trimmed = text.trim();
    let stripped = trimmed
        .strip_prefix("```json")
        .or_else(|| trimmed.strip_prefix("```"))
        .map(|s| s.trim_end_matches("```").trim())
        .unwrap_or(trimmed);
    let json_slice = if let (Some(a), Some(b)) = (stripped.find('{'), stripped.rfind('}')) {
        &stripped[a..=b]
    } else {
        stripped
    };
    let Ok(v) = serde_json::from_str::<Value>(json_slice) else {
        return Vec::new();
    };
    let mut out = Vec::new();
    if let Some(arr) = v.get("translations").and_then(|x| x.as_array()) {
        for it in arr {
            if let (Some(id), Some(tr)) = (it.get("id").and_then(|x| x.as_str()), it.get("text").and_then(|x| x.as_str())) {
                out.push((id.to_string(), tr.to_string()));
            }
        }
    }
    out
}

pub fn parse_deepl_response(body: &str, ids: &[String]) -> Vec<(String, String)> {
    let Ok(v) = serde_json::from_str::<Value>(body) else { return Vec::new() };
    let mut out = Vec::new();
    if let Some(arr) = v.get("translations").and_then(|x| x.as_array()) {
        for (i, it) in arr.iter().enumerate() {
            if let (Some(id), Some(tr)) = (ids.get(i), it.get("text").and_then(|x| x.as_str())) {
                out.push((id.clone(), tr.to_string()));
            }
        }
    }
    out
}

pub fn parse_google_gtx_response(body: &str) -> Option<String> {
    let v = serde_json::from_str::<Value>(body).ok()?;
    let outer = v.get(0)?.as_array()?;
    let mut out = String::new();
    for seg in outer {
        if let Some(part) = seg.get(0).and_then(|x| x.as_str()) {
            out.push_str(part);
        }
    }
    if out.is_empty() { None } else { Some(out) }
}

fn percent_encode(s: &str) -> String {
    let mut out = String::with_capacity(s.len() * 2);
    for b in s.bytes() {
        match b {
            b'A'..=b'Z' | b'a'..=b'z' | b'0'..=b'9' | b'-' | b'_' | b'.' | b'~' => out.push(b as char),
            _ => out.push_str(&format!("%{b:02X}")),
        }
    }
    out
}

struct ParsedUrl {
    https: bool,
    host: String,
    port: u16,
    path_and_query: String,
}

fn parse_url(url: &str) -> Result<ParsedUrl, String> {
    let (https, rest) = if let Some(r) = url.strip_prefix("https://") {
        (true, r)
    } else if let Some(r) = url.strip_prefix("http://") {
        (false, r)
    } else {
        return Err(format!("Unsupported URL scheme: {url}"));
    };
    let (host_port, pq) = match rest.find('/') {
        Some(idx) => (&rest[..idx], rest[idx..].to_string()),
        None => (rest, "/".to_string()),
    };
    let (host, port) = if let Some((h, p)) = host_port.rsplit_once(':') {
        let port = p.parse::<u16>().map_err(|_| format!("Invalid port in URL: {url}"))?;
        (h.to_string(), port)
    } else {
        (host_port.to_string(), if https { 443 } else { 80 })
    };
    Ok(ParsedUrl { https, host, port, path_and_query: pq })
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
fn winhttp_request(
    method: &str,
    url: &str,
    headers: &[(&str, &str)],
    body: Option<&[u8]>,
) -> Result<(u16, String), String> {
    use std::ffi::OsStr;
    use std::os::windows::ffi::OsStrExt;
    use windows_sys::Win32::Networking::WinHttp::{
        WinHttpConnect, WinHttpOpen, WinHttpOpenRequest, WinHttpQueryHeaders, WinHttpReadData,
        WinHttpReceiveResponse, WinHttpSendRequest, WinHttpSetTimeouts,
        WINHTTP_ACCESS_TYPE_AUTOMATIC_PROXY, WINHTTP_FLAG_SECURE, WINHTTP_QUERY_STATUS_CODE,
    };

    let to_wide = |s: &str| -> Vec<u16> {
        OsStr::new(s).encode_wide().chain(std::iter::once(0)).collect()
    };

    let pu = parse_url(url)?;
    let has_auth_hdr = headers.iter().any(|(k, _)| {
        k.eq_ignore_ascii_case("authorization")
            || k.eq_ignore_ascii_case("x-api-key")
            || k.eq_ignore_ascii_case("x-goog-api-key")
    });
    let is_loopback = matches!(pu.host.to_ascii_lowercase().as_str(), "127.0.0.1" | "localhost" | "[::1]");
    if !pu.https && has_auth_hdr && !is_loopback {
        return Err("Refusing to send API credentials over unencrypted HTTP to a non-local host".to_string());
    }
    let agent = to_wide(&format!("STORM-TG-AGENT/{}", env!("CARGO_PKG_VERSION")));
    let host_w = to_wide(&pu.host);
    let method_w = to_wide(method);
    let path_w = to_wide(&pu.path_and_query);
    let hdr_str = headers
        .iter()
        .map(|(k, v)| format!("{k}: {v}\r\n"))
        .collect::<String>();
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
        WinHttpSetTimeouts(h_session.0, 10_000, 15_000, 30_000, 90_000);

        let h_conn = WinHttpHandle(WinHttpConnect(h_session.0, host_w.as_ptr(), pu.port, 0));
        if h_conn.0.is_null() {
            return Err(format!("WinHttpConnect failed for {}", pu.host));
        }

        let flags = if pu.https { WINHTTP_FLAG_SECURE } else { 0 };
        let h_req = WinHttpHandle(WinHttpOpenRequest(
            h_conn.0,
            method_w.as_ptr(),
            path_w.as_ptr(),
            std::ptr::null(),
            std::ptr::null(),
            std::ptr::null(),
            flags,
        ));
        if h_req.0.is_null() {
            return Err("WinHttpOpenRequest failed".to_string());
        }

        let (opt_ptr, opt_len) = match body {
            Some(b) => (b.as_ptr() as *const core::ffi::c_void, b.len() as u32),
            None => (std::ptr::null(), 0u32),
        };
        let hdr_len = if hdr_str.is_empty() { 0 } else { (hdr_w.len() - 1) as u32 };
        let hdr_ptr = if hdr_str.is_empty() { std::ptr::null() } else { hdr_w.as_ptr() };

        let ok_send = WinHttpSendRequest(h_req.0, hdr_ptr, hdr_len, opt_ptr, opt_len, opt_len, 0);
        if ok_send == 0 {
            return Err("HTTP send failed (check network / endpoint)".to_string());
        }
        if WinHttpReceiveResponse(h_req.0, std::ptr::null_mut()) == 0 {
            return Err("HTTP receive response failed".to_string());
        }

        let mut status_buf = [0u16; 16];
        let mut status_sz = (status_buf.len() * 2) as u32;
        let mut idx = 0u32;
        let mut status_code = 0u16;
        if WinHttpQueryHeaders(
            h_req.0,
            WINHTTP_QUERY_STATUS_CODE,
            std::ptr::null(),
            status_buf.as_mut_ptr() as *mut core::ffi::c_void,
            &mut status_sz,
            &mut idx,
        ) != 0
        {
            let slen = (status_sz as usize) / 2;
            let s = String::from_utf16_lossy(&status_buf[..slen]);
            status_code = s.trim_matches('\0').trim().parse::<u16>().unwrap_or(0);
        }

        let mut data = Vec::new();
        let mut chunk = vec![0u8; 8192];
        loop {
            let mut read = 0u32;
            if WinHttpReadData(
                h_req.0,
                chunk.as_mut_ptr() as *mut core::ffi::c_void,
                chunk.len() as u32,
                &mut read,
            ) == 0
                || read == 0
            {
                break;
            }
            data.extend_from_slice(&chunk[..read as usize]);
            if data.len() > 8 * 1024 * 1024 {
                break;
            }
        }
        Ok((status_code, String::from_utf8_lossy(&data).into_owned()))
    }
}

#[cfg(not(target_os = "windows"))]
fn winhttp_request(_m: &str, _u: &str, _h: &[(&str, &str)], _b: Option<&[u8]>) -> Result<(u16, String), String> {
    Err("WinHTTP is Windows-only".to_string())
}

fn winhttp_request_with_retry(
    method: &str,
    url: &str,
    headers: &[(&str, &str)],
    body: Option<&[u8]>,
    cancel: &AtomicBool,
) -> Result<(u16, String), String> {
    let mut last_err = String::new();
    for attempt in 0..3u64 {
        if cancel.load(Ordering::Relaxed) {
            return Err("Перевод отменен пользователем".to_string());
        }
        match winhttp_request(method, url, headers, body) {
            Ok((st, _resp)) if matches!(st, 429 | 502 | 503 | 504) && attempt < 2 => {
                let wait_ms = 600u64 * (1u64 << attempt);
                std::thread::sleep(std::time::Duration::from_millis(wait_ms));
                last_err = format!("HTTP {st}");
                continue;
            }
            Ok(ok) => return Ok(ok),
            Err(e) if attempt < 2 => {
                last_err = e;
                std::thread::sleep(std::time::Duration::from_millis(400 * (attempt + 1)));
                continue;
            }
            Err(e) => return Err(e),
        }
    }
    Err(format!("Повторные попытки HTTP исчерпаны: {last_err}"))
}

fn translate_chunk_with_engine(
    engine: &ResolvedEngine,
    items: &[TranslateRequestItem],
    src_lang: &str,
    tgt_lang: &str,
    glossary: &[&(String, String)],
    respect_bytes: bool,
    custom_prompt: &str,
    cancel: &AtomicBool,
) -> Result<Vec<(String, String)>, String> {
    match engine.provider.as_str() {
        "gemini" => {
            if engine.api_key.is_empty() {
                return Err("Gemini API key missing (configure in Settings or GEMINI_API_KEY)".to_string());
            }
            let (sys, user) = build_llm_prompts(items, src_lang, tgt_lang, glossary, respect_bytes, custom_prompt);
            let url = format!(
                "{}/v1beta/models/{}:generateContent",
                engine.endpoint.trim_end_matches('/'),
                engine.model
            );
            let body = json!({
                "system_instruction": { "parts": [{ "text": sys }] },
                "contents": [{ "role": "user", "parts": [{ "text": user }] }],
                "generationConfig": { "temperature": 0.2, "responseMimeType": "application/json" }
            })
            .to_string();
            let (st, resp) = winhttp_request_with_retry(
                "POST",
                &url,
                &[("Content-Type", "application/json"), ("x-goog-api-key", &engine.api_key)],
                Some(body.as_bytes()),
                cancel,
            )?;
            if st >= 400 {
                return Err(format!("Gemini HTTP {st}: {}", resp.chars().take(240).collect::<String>()));
            }
            let v: Value = serde_json::from_str(&resp).map_err(|e| format!("Gemini JSON: {e}"))?;
            let txt = v
                .pointer("/candidates/0/content/parts/0/text")
                .and_then(|x| x.as_str())
                .ok_or_else(|| "Gemini empty response".to_string())?;
            let parsed = parse_llm_json_response(txt);
            if parsed.is_empty() && !items.is_empty() {
                return Err("Gemini returned unparseable or empty JSON batch".to_string());
            }
            Ok(parsed)
        }
        "claude" => {
            if engine.api_key.is_empty() {
                return Err("Claude API key missing (configure in Settings or ANTHROPIC_API_KEY)".to_string());
            }
            let (sys, user) = build_llm_prompts(items, src_lang, tgt_lang, glossary, respect_bytes, custom_prompt);
            let url = format!("{}/v1/messages", engine.endpoint.trim_end_matches('/'));
            let body = json!({
                "model": engine.model,
                "max_tokens": 4096,
                "temperature": 0.2,
                "system": sys,
                "messages": [{ "role": "user", "content": user }]
            })
            .to_string();
            let (st, resp) = winhttp_request_with_retry(
                "POST",
                &url,
                &[
                    ("Content-Type", "application/json"),
                    ("x-api-key", &engine.api_key),
                    ("anthropic-version", "2023-06-01"),
                ],
                Some(body.as_bytes()),
                cancel,
            )?;
            if st >= 400 {
                return Err(format!("Claude HTTP {st}: {}", resp.chars().take(240).collect::<String>()));
            }
            let v: Value = serde_json::from_str(&resp).map_err(|e| format!("Claude JSON: {e}"))?;
            let txt = v
                .pointer("/content/0/text")
                .and_then(|x| x.as_str())
                .ok_or_else(|| "Claude empty response".to_string())?;
            let parsed = parse_llm_json_response(txt);
            if parsed.is_empty() && !items.is_empty() {
                return Err("Claude returned unparseable or empty JSON batch".to_string());
            }
            Ok(parsed)
        }
        "openai" | "deepseek" | "openrouter" | "local_llm" => {
            if engine.provider != "local_llm" && engine.api_key.is_empty() {
                return Err(format!("{} API key missing (configure in Settings)", engine.label));
            }
            let (sys, user) = build_llm_prompts(items, src_lang, tgt_lang, glossary, respect_bytes, custom_prompt);
            let mut body_val = json!({
                "model": engine.model,
                "temperature": 0.2,
                "messages": [
                    { "role": "system", "content": sys },
                    { "role": "user", "content": user }
                ]
            });
            if engine.provider == "openai" || engine.provider == "deepseek" {
                body_val["response_format"] = json!({ "type": "json_object" });
            }
            let body = body_val.to_string();
            let auth_hdr = format!("Bearer {}", engine.api_key);
            let mut hdrs = vec![("Content-Type", "application/json")];
            if !engine.api_key.is_empty() {
                hdrs.push(("Authorization", auth_hdr.as_str()));
            }
            let (st, resp) = winhttp_request_with_retry("POST", &engine.endpoint, &hdrs, Some(body.as_bytes()), cancel)?;
            if st >= 400 {
                return Err(format!("{} HTTP {st}: {}", engine.label, resp.chars().take(240).collect::<String>()));
            }
            let v: Value = serde_json::from_str(&resp).map_err(|e| format!("LLM JSON: {e}"))?;
            let txt = v
                .pointer("/choices/0/message/content")
                .and_then(|x| x.as_str())
                .ok_or_else(|| format!("{} empty response", engine.label))?;
            let parsed = parse_llm_json_response(txt);
            if parsed.is_empty() && !items.is_empty() {
                return Err(format!("{} returned unparseable or empty JSON batch", engine.label));
            }
            Ok(parsed)
        }
        "deepl" => {
            if engine.api_key.is_empty() {
                return Err("DeepL API key missing (configure in Settings or DEEPL_API_KEY)".to_string());
            }
            let ids: Vec<String> = items.iter().map(|i| i.id.clone()).collect();
            let mut masked_texts = Vec::with_capacity(items.len());
            let mut token_sets = Vec::with_capacity(items.len());
            for it in items {
                let (m, toks) = mask_placeholders(&it.original);
                masked_texts.push(m);
                token_sets.push(toks);
            }
            let mut payload = json!({
                "text": masked_texts,
                "target_lang": tgt_lang.to_ascii_uppercase(),
            });
            if !src_lang.is_empty() && !src_lang.eq_ignore_ascii_case("auto") {
                payload["source_lang"] = json!(src_lang.to_ascii_uppercase());
            }
            let auth = format!("DeepL-Auth-Key {}", engine.api_key);
            let body = payload.to_string();
            let (st, resp) = winhttp_request_with_retry(
                "POST",
                &engine.endpoint,
                &[("Content-Type", "application/json"), ("Authorization", &auth)],
                Some(body.as_bytes()),
                cancel,
            )?;
            if st >= 400 {
                return Err(format!("DeepL HTTP {st}: {}", resp.chars().take(240).collect::<String>()));
            }
            let parsed = parse_deepl_response(&resp, &ids);
            Ok(parsed
                .into_iter()
                .enumerate()
                .map(|(i, (id, txt))| {
                    let unm = token_sets.get(i).map(|t| unmask_placeholders(&txt, t)).unwrap_or(txt);
                    (id, unm)
                })
                .collect())
        }
        _ => {
            // Google Neural MT free fallback (zero API key!)
            let mut out = Vec::with_capacity(items.len());
            let sl = if src_lang.is_empty() { "auto" } else { src_lang };
            for it in items {
                if cancel.load(Ordering::Relaxed) {
                    break;
                }
                let (masked, toks) = mask_placeholders(&it.original);
                let url = format!(
                    "https://translate.googleapis.com/translate_a/single?client=gtx&sl={}&tl={}&dt=t&q={}",
                    percent_encode(sl),
                    percent_encode(tgt_lang),
                    percent_encode(&masked)
                );
                let (st, resp) = winhttp_request_with_retry("GET", &url, &[], None, cancel)?;
                if st >= 400 {
                    return Err(format!("Google NMT HTTP {st}"));
                }
                if let Some(tr) = parse_google_gtx_response(&resp) {
                    out.push((it.id.clone(), unmask_placeholders(&tr, &toks)));
                }
            }
            Ok(out)
        }
    }
}

pub fn build_request_items(all_texts: &[StudioTextEntry], target_ids: &[String]) -> Vec<TranslateRequestItem> {
    let mut out = Vec::new();
    for (idx, t) in all_texts.iter().enumerate() {
        if !target_ids.iter().any(|id| id == &t.id) {
            continue;
        }
        let prev_line = if idx > 0 { all_texts[idx - 1].original.clone() } else { String::new() };
        let next_line = all_texts.get(idx + 1).map(|x| x.original.clone()).unwrap_or_default();
        out.push(TranslateRequestItem {
            id: t.id.clone(),
            original: t.original.clone(),
            context: t.context.clone(),
            prev_line,
            next_line,
            max_bytes: t.max_bytes,
        });
    }
    out
}

pub fn translate_batch<F>(
    settings: &AppSettings,
    source_path: &Path,
    items: &[TranslateRequestItem],
    src_override: Option<&str>,
    tgt_override: Option<&str>,
    extra_glossary: &[(String, String)],
    tm: Option<&crate::cat_engine::TranslationMemory>,
    cancel: &AtomicBool,
    mut on_progress: F,
) -> TranslateBatchResult
where
    F: FnMut(usize, usize, &str),
{
    let engine = resolve_engine(settings);
    let src_lang = src_override
        .filter(|s| !s.trim().is_empty())
        .unwrap_or(settings.translator_source_lang.as_str());
    let tgt_lang = tgt_override
        .filter(|s| !s.trim().is_empty())
        .unwrap_or(settings.translator_target_lang.as_str());

    let mut glossary: Vec<(String, String)> = Vec::new();
    if settings.translator_use_glossary {
        glossary.extend_from_slice(extra_glossary);
        for (k, v) in load_project_glossary(source_path) {
            if !glossary.iter().any(|(ek, _)| ek.eq_ignore_ascii_case(&k)) {
                glossary.push((k, v));
            }
        }
    }

    let chunk_size = match engine.provider.as_str() {
        "deepl" => 20usize,
        "google_free" => 5usize,
        _ => 15usize,
    };

    let total = items.len();
    let mut updates = Vec::new();
    let mut pending: Vec<TranslateRequestItem> = Vec::new();
    let mut tm_hits = 0usize;
    for it in items {
        if settings.translator_use_tm {
            if let Some(hit) = tm.and_then(|t| t.exact_match_for_lang(&it.original, &settings.translator_target_lang)) {
                let clean = sanitize_translation(&it.original, &hit);
                if !clean.is_empty() {
                    updates.push((it.id.clone(), clean));
                    tm_hits += 1;
                    continue;
                }
            }
        }
        pending.push(it.clone());
    }

    let mut failed_count = 0usize;
    let mut last_error: Option<String> = None;
    let mut done = tm_hits;
    let eng_label = if tm_hits > 0 {
        format!("{} ({}) + TM:{tm_hits}", engine.label, engine.model)
    } else {
        format!("{} ({})", engine.label, engine.model)
    };

    on_progress(done, total, &eng_label);
    for chunk in pending.chunks(chunk_size) {
        if cancel.load(Ordering::Relaxed) {
            break;
        }
        let gloss_refs = filter_glossary_for_batch(&glossary, chunk);
        match translate_chunk_with_engine(
            &engine,
            chunk,
            src_lang,
            tgt_lang,
            &gloss_refs,
            settings.translator_respect_bytes,
            &settings.translator_custom_prompt,
            cancel,
        ) {
            Ok(pairs) => {
                for (id, raw_tr) in pairs {
                    let orig = chunk.iter().find(|x| x.id == id).map(|x| x.original.as_str()).unwrap_or("");
                    let clean = sanitize_translation(orig, &raw_tr);
                    if !clean.is_empty() {
                        updates.push((id, clean));
                    }
                }
            }
            Err(e) => {
                failed_count += chunk.len();
                last_error = Some(e);
            }
        }
        done = (done + chunk.len()).min(total);
        on_progress(done, total, &eng_label);
    }

    TranslateBatchResult {
        engine_label: eng_label,
        is_fallback_free: engine.is_fallback_free,
        updates,
        failed_count,
        last_error,
    }
}

pub fn translate_subtitle_cues(
    settings: &AppSettings,
    source_path: &Path,
    cues: &[SubtitleCue],
    extra_glossary: &[(String, String)],
    tm: Option<&crate::cat_engine::TranslationMemory>,
    cancel: &AtomicBool,
) -> (Vec<SubtitleCue>, usize, String, Option<String>) {
    let items: Vec<TranslateRequestItem> = cues
        .iter()
        .enumerate()
        .filter(|(_, c)| !c.original.trim().is_empty())
        .map(|(i, c)| TranslateRequestItem {
            id: format!("cue_{i}"),
            original: c.original.clone(),
            context: "SUBTITLE".to_string(),
            prev_line: if i > 0 { cues[i - 1].original.clone() } else { String::new() },
            next_line: cues.get(i + 1).map(|x| x.original.clone()).unwrap_or_default(),
            max_bytes: None,
        })
        .collect();
    if items.is_empty() {
        return (cues.to_vec(), 0, "Empty".to_string(), None);
    }
    let res = translate_batch(settings, source_path, &items, None, None, extra_glossary, tm, cancel, |_, _, _| {});
    let mut out = cues.to_vec();
    let mut applied = 0usize;
    for (id, tr) in res.updates {
        if let Some(idx) = id.strip_prefix("cue_").and_then(|s| s.parse::<usize>().ok()) {
            if let Some(c) = out.get_mut(idx) {
                c.translation = tr;
                applied += 1;
            }
        }
    }
    (out, applied, res.engine_label, res.last_error)
}

pub fn test_translator_connection(settings: &AppSettings) -> Result<String, String> {
    let eng = resolve_engine(settings);
    let item = TranslateRequestItem {
        id: "probe".to_string(),
        original: "Press Start to continue.".to_string(),
        context: "UI".to_string(),
        prev_line: String::new(),
        next_line: String::new(),
        max_bytes: Some(48),
    };
    let t0 = Instant::now();
    let no_cancel = AtomicBool::new(false);
    let res = translate_chunk_with_engine(
        &eng,
        &[item],
        "en",
        if settings.translator_target_lang.trim().is_empty() { "ru" } else { &settings.translator_target_lang },
        &[],
        true,
        &settings.translator_custom_prompt,
        &no_cancel,
    )?;
    let ms = t0.elapsed().as_millis();
    let sample = res
        .into_iter()
        .next()
        .map(|(_, tr)| sanitize_translation("Press Start to continue.", &tr))
        .unwrap_or_default();
    if sample.is_empty() {
        return Err(format!("{} returned empty translation", eng.label));
    }
    Ok(format!("{} ({}) OK: \"{}\" ({ms} ms)", eng.label, eng.model, sample))
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn placeholder_masking_and_sanitization_work() {
        let orig = "HP: %d/%d [COLOR=RED]{name}[/COLOR] <br>";
        let (masked, toks) = mask_placeholders(orig);
        assert!(!masked.contains("%d"));
        assert_eq!(unmask_placeholders(&masked, &toks), orig);
        // Fuzzy unmasking when NMT alters casing or spacing around sentinel
        assert_eq!(unmask_placeholders("HP: __stph 0__ / _STPH1_", &toks), "HP: %d / %d");
        // [WAIT] spacing & trailing punctuation cleanup
        assert_eq!(
            sanitize_translation("テスト[WAIT]\nつぎ", "Рядом есть магазин [WAIT]."),
            "Рядом есть магазин.[WAIT]"
        );
        assert_eq!(sanitize_translation("Hello", "\"Привет \u{2014} мир\""), "Привет - мир");
        // max_bytes: Some(0) must be omitted from LLM prompt JSON
        let zero_item = TranslateRequestItem {
            id: "z1".to_string(),
            original: "Hello".to_string(),
            context: "DIALOG".to_string(),
            prev_line: String::new(),
            next_line: String::new(),
            max_bytes: Some(0),
        };
        let (_, user_json) = build_llm_prompts(&[zero_item], "en", "ru", &[], true, "Use formal tone");
        assert!(!user_json.contains("max_bytes"));
    }

    #[test]
    fn parses_all_provider_json_shapes_and_auto_selects() {
        let llm = "```json\n{\"translations\":[{\"id\":\"t1\",\"text\":\"Боевой нож\"}]}\n```";
        assert_eq!(parse_llm_json_response(llm), vec![("t1".to_string(), "Боевой нож".to_string())]);

        let dl = r#"{"translations":[{"text":"Начать игру"}]}"#;
        assert_eq!(parse_deepl_response(dl, &["a".to_string()]), vec![("a".to_string(), "Начать игру".to_string())]);

        let gtx = r#"[[["Нажмите Старт","Press Start",null,null,10]],null,"en"]"#;
        assert_eq!(parse_google_gtx_response(gtx).as_deref(), Some("Нажмите Старт"));

        let mut s = AppSettings::default();
        s.translator_provider = "gemini".to_string();
        s.translator_api_key = "test-key".to_string();
        let eng = resolve_engine(&s);
        assert_eq!(eng.provider, "gemini");
        assert_eq!(eng.model, "gemini-2.5-pro");
        assert!(!eng.is_fallback_free);

        s.translator_provider = "deepl".to_string();
        s.translator_api_key = "abc:fx".to_string();
        assert!(resolve_engine(&s).endpoint.contains("api-free.deepl.com"));

        s.translator_provider = "google_free".to_string();
        s.translator_api_key.clear();
        assert!(resolve_engine(&s).is_fallback_free);
    }

    #[test]
    fn glossary_filtering_matches_batch_terms() {
        let gloss = vec![
            ("Battle Knife".to_string(), "Боевой нож".to_string()),
            ("Starship".to_string(), "Звездолёт".to_string()),
        ];
        let items = vec![TranslateRequestItem {
            id: "1".to_string(),
            original: "Equip the Battle Knife".to_string(),
            context: "MENU".to_string(),
            prev_line: String::new(),
            next_line: String::new(),
            max_bytes: None,
        }];
        let hits = filter_glossary_for_batch(&gloss, &items);
        assert_eq!(hits.len(), 1);
        assert_eq!(hits[0].1, "Боевой нож");
    }
}


#[cfg(test)]
mod council_translator_tests {
    use super::*;

    #[test]
    fn resolve_engine_honors_settings_api_key_in_auto_mode() {
        let mut s = AppSettings::default();
        s.translator_provider = "auto".to_string();
        s.translator_api_key = "AIzaSyTestKey12345".to_string();
        let eng = resolve_engine(&s);
        assert_eq!(eng.provider, "gemini");
        assert_eq!(eng.api_key, "AIzaSyTestKey12345");
        assert!(!eng.is_fallback_free);

        s.translator_api_key = "sk-ant-api03-test".to_string();
        let eng2 = resolve_engine(&s);
        assert_eq!(eng2.provider, "claude");
        assert_eq!(eng2.api_key, "sk-ant-api03-test");

        s.translator_api_key = "12345678-aaaa-bbbb:fx".to_string();
        let eng3 = resolve_engine(&s);
        assert_eq!(eng3.provider, "deepl");
    }
}
