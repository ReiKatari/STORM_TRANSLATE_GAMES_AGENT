use std::collections::{HashMap, HashSet};
use std::fs;
use std::path::{Path, PathBuf};
use std::process::Stdio;
use std::sync::atomic::{AtomicBool, AtomicU64, Ordering};
use std::sync::Arc;

use chrono::Local;
use regex::Regex;
use serde_json::Value;
use tokio::io::{AsyncBufReadExt, BufReader};
use tokio::process::Command;

use crate::deconstructor::validate_text_entry;
use crate::models::{
    find_gate_meta, sanitize_no_emdash, AuditIssue, AuditSession, BBoxPx, GateMeta, GateResult,
    IssueOrigin, IssueSeverity, LogLine, RuleSearchHit, RuleStats, ScorecardDim, StudioTextEntry,
    ALL_DIMENSIONS, ALL_GATES, CURRENT_BLOCKS_COUNT, CURRENT_LINTER_CHECKS, CURRENT_RULES_VERSION,
};
use crate::storage::{cache_root_dir, read_text_bom_safe};
use crate::target_resolver::DiscoveredImage;

static QA_TMP_SEQ: AtomicU64 = AtomicU64::new(1);

struct TempDirGuard(PathBuf);

impl Drop for TempDirGuard {
    fn drop(&mut self) {
        let _ = fs::remove_dir_all(&self.0);
    }
}

#[cfg(target_os = "windows")]
pub const CREATE_NO_WINDOW: u32 = 0x0800_0000;
#[cfg(target_os = "windows")]
pub const BELOW_NORMAL_PRIORITY_CLASS: u32 = 0x0000_4000;

pub fn configure_silent_command(cmd: &mut Command) {
    cmd.env("PYTHONUTF8", "1")
        .env("PYTHONIOENCODING", "utf-8")
        .env("STORM_QA_HIDDEN", "1")
        .env("STORM_QA_SILENT_BG", "1")
        .env("STORM_TEST_HEADLESS", "1")
        .env("SDL_AUDIODRIVER", "dummy")
        .env("AUDIODEV", "null")
        .env("ALSOFT_DRIVERS", "null")
        .env("PULSE_SERVER", "none")
        .env("QT_QPA_PLATFORM", "offscreen")
        .stdin(Stdio::null())
        .stdout(Stdio::piped())
        .stderr(Stdio::piped());
    #[cfg(target_os = "windows")]
    cmd.creation_flags(CREATE_NO_WINDOW | BELOW_NORMAL_PRIORITY_CLASS);
}

pub fn configure_silent_std_command(cmd: &mut std::process::Command) {
    cmd.env("PYTHONUTF8", "1")
        .env("PYTHONIOENCODING", "utf-8")
        .env("STORM_QA_HIDDEN", "1")
        .env("STORM_QA_SILENT_BG", "1")
        .env("STORM_TEST_HEADLESS", "1")
        .env("SDL_AUDIODRIVER", "dummy")
        .env("AUDIODEV", "null")
        .env("ALSOFT_DRIVERS", "null")
        .env("PULSE_SERVER", "none")
        .env("QT_QPA_PLATFORM", "offscreen")
        .stdin(Stdio::null())
        .stdout(Stdio::piped())
        .stderr(Stdio::piped());
    #[cfg(target_os = "windows")]
    {
        use std::os::windows::process::CommandExt;
        cmd.creation_flags(CREATE_NO_WINDOW | BELOW_NORMAL_PRIORITY_CLASS);
    }
}

#[cfg(target_os = "windows")]
pub fn assign_pid_to_kill_on_close_job(pid: u32) {
    use std::sync::OnceLock;
    use windows_sys::Win32::System::JobObjects::{
        AssignProcessToJobObject, CreateJobObjectW, JobObjectExtendedLimitInformation,
        SetInformationJobObject, JOBOBJECT_EXTENDED_LIMIT_INFORMATION,
        JOB_OBJECT_LIMIT_KILL_ON_JOB_CLOSE,
    };
    use windows_sys::Win32::System::Threading::{OpenProcess, SetProcessAffinityMask, PROCESS_SET_INFORMATION, PROCESS_SET_QUOTA, PROCESS_TERMINATE};
    use windows_sys::Win32::Foundation::CloseHandle;

    static JOB_HANDLE: OnceLock<usize> = OnceLock::new();
    let job = *JOB_HANDLE.get_or_init(|| unsafe {
        let h = CreateJobObjectW(std::ptr::null(), std::ptr::null());
        if h.is_null() {
            return 0;
        }
        let mut info: JOBOBJECT_EXTENDED_LIMIT_INFORMATION = std::mem::zeroed();
        info.BasicLimitInformation.LimitFlags = JOB_OBJECT_LIMIT_KILL_ON_JOB_CLOSE;
        let ok = SetInformationJobObject(
            h,
            JobObjectExtendedLimitInformation,
            (&info as *const JOBOBJECT_EXTENDED_LIMIT_INFORMATION).cast(),
            std::mem::size_of::<JOBOBJECT_EXTENDED_LIMIT_INFORMATION>() as u32,
        );
        if ok == 0 {
            CloseHandle(h);
            return 0;
        }
        h as usize
    });
    if job == 0 {
        return;
    }
    unsafe {
        let proc_h = OpenProcess(PROCESS_SET_QUOTA | PROCESS_TERMINATE | PROCESS_SET_INFORMATION, 0, pid);
        if !proc_h.is_null() {
            let _ = AssignProcessToJobObject(job as windows_sys::Win32::Foundation::HANDLE, proc_h);
            // Rule #4: leave >=1 full CPU core free for foreground responsiveness
            let cpus = std::thread::available_parallelism().map(|n| n.get()).unwrap_or(1);
            if cpus >= 2 {
                let capped = (cpus - 1).min(usize::BITS as usize - 1);
                let mask: usize = (1usize << capped) - 1;
                if mask > 0 {
                    let _ = SetProcessAffinityMask(proc_h, mask);
                }
            }
            CloseHandle(proc_h);
        }
    }
}

#[cfg(not(target_os = "windows"))]
pub fn assign_pid_to_kill_on_close_job(_pid: u32) {}

pub fn kill_process_tree(pid: u32) {
    #[cfg(target_os = "windows")]
    {
        use std::os::windows::process::CommandExt;
        let _ = std::process::Command::new("taskkill")
            .args(["/F", "/T", "/PID", &pid.to_string()])
            .creation_flags(CREATE_NO_WINDOW)
            .stdout(Stdio::null())
            .stderr(Stdio::null())
            .status();
    }
    #[cfg(not(target_os = "windows"))]
    {
        let _ = pid;
    }
}

pub fn make_log(level: &str, text: impl Into<String>) -> LogLine {
    LogLine {
        ts: Local::now().format("%H:%M:%S").to_string(),
        level: level.to_string(),
        text: sanitize_no_emdash(&text.into()),
    }
}

pub fn query_rules_stats(python_exe: &str, tools_dir: &str) -> RuleStats {
    let script = Path::new(tools_dir).join("storm_rules.py");
    let default_stats = RuleStats {
        rules_count: CURRENT_RULES_VERSION,
        blocks_count: CURRENT_BLOCKS_COUNT,
        gates_count: ALL_GATES.len() as u32,
        linter_checks: CURRENT_LINTER_CHECKS,
    };
    if !script.is_file() {
        return default_stats;
    }
    let mut cmd = std::process::Command::new(python_exe);
    cmd.arg(&script).arg("stats");
    configure_silent_std_command(&mut cmd);
    if let Ok(out) = cmd.output() {
        let text = String::from_utf8_lossy(&out.stdout);
        let rules = extract_first_u32(&text, r"rules_count:\s*(\d+)").unwrap_or(CURRENT_RULES_VERSION);
        let blocks = extract_first_u32(&text, r"blocks_count:\s*(\d+)").unwrap_or(CURRENT_BLOCKS_COUNT);
        let gates = extract_first_u32(&text, r"gates_count:\s*(\d+)").unwrap_or(ALL_GATES.len() as u32);
        let checks = extract_first_u32(&text, r"linter_checks:\s*(\d+)").unwrap_or(CURRENT_LINTER_CHECKS);
        return RuleStats {
            rules_count: rules,
            blocks_count: blocks,
            gates_count: gates,
            linter_checks: checks,
        };
    }
    default_stats
}

fn extract_first_u32(text: &str, pat: &str) -> Option<u32> {
    let re = Regex::new(pat).ok()?;
    let caps = re.captures(text)?;
    caps.get(1)?.as_str().parse::<u32>().ok()
}

pub fn search_rules_offline(python_exe: &str, tools_dir: &str, query: &str) -> Vec<RuleSearchHit> {
    let script = Path::new(tools_dir).join("storm_rules.py");
    if !script.is_file() || query.trim().is_empty() {
        return Vec::new();
    }
    let q = query.trim();
    let mut cmd = std::process::Command::new(python_exe);
    cmd.arg(&script);
    if let Ok(num) = q.trim_start_matches('#').parse::<u32>() {
        cmd.arg("get").arg(num.to_string()).arg("--max-chars").arg("1200");
    } else if q.to_ascii_uppercase().starts_with("G-") {
        cmd.arg("gate").arg(q.to_ascii_uppercase()).arg("--limit").arg("30");
    } else {
        cmd.arg("search").arg(q).arg("--limit").arg("30").arg("--max-chars").arg("500");
    }
    configure_silent_std_command(&mut cmd);
    let Ok(out) = cmd.output() else {
        return Vec::new();
    };
    let stdout = sanitize_no_emdash(&String::from_utf8_lossy(&out.stdout));
    let mut hits = Vec::new();
    let re_num = Regex::new(r"#(\d{1,4})").ok();
    for block in stdout.split("\n---") {
        let trimmed = block.trim();
        if trimmed.is_empty() {
            continue;
        }
        let first_line = trimmed.lines().next().unwrap_or(trimmed).trim().to_string();
        let rule_num = re_num
            .as_ref()
            .and_then(|r| r.captures(&first_line))
            .and_then(|c| c.get(1))
            .and_then(|m| m.as_str().parse::<u32>().ok());
        hits.push(RuleSearchHit {
            rule_num,
            title: first_line,
            snippet: trimmed.chars().take(650).collect(),
        });
    }
    if hits.is_empty() && !stdout.trim().is_empty() {
        hits.push(RuleSearchHit {
            rule_num: q.trim_start_matches('#').parse::<u32>().ok(),
            title: format!("Результат для «{q}»"),
            snippet: stdout.trim().chars().take(2000).collect(),
        });
    }
    hits
}

pub fn get_rule_detail(python_exe: &str, tools_dir: &str, rule_num: u32) -> Result<String, String> {
    let script = Path::new(tools_dir).join("storm_rules.py");
    if !script.is_file() {
        return Err("storm_rules.py не найден".to_string());
    }
    let mut cmd = std::process::Command::new(python_exe);
    cmd.arg(&script)
        .arg("get")
        .arg(rule_num.to_string())
        .arg("--max-chars")
        .arg("2500");
    configure_silent_std_command(&mut cmd);
    let out = cmd.output().map_err(|e| e.to_string())?;
    let txt = String::from_utf8_lossy(&out.stdout).trim().to_string();
    if txt.is_empty() {
        let err = String::from_utf8_lossy(&out.stderr).trim().to_string();
        return Err(if err.is_empty() {
            format!("Правило #{rule_num} не найдено")
        } else {
            err
        });
    }
    Ok(sanitize_no_emdash(&txt))
}

async fn run_command_streaming<F>(
    mut cmd: Command,
    cancel: Arc<AtomicBool>,
    mut on_line: F,
) -> Result<i32, String>
where
    F: FnMut(&str, &str),
{
    let mut child = cmd
        .spawn()
        .map_err(|e| format!("Failed to spawn background process: {e}"))?;
    let pid = child.id();
    if let Some(p) = pid {
        assign_pid_to_kill_on_close_job(p);
    }

    let stdout = child.stdout.take();
    let stderr = child.stderr.take();

    let (tx, mut rx) = tokio::sync::mpsc::unbounded_channel::<(String, String)>();
    if let Some(so) = stdout {
        let tx_out = tx.clone();
        tokio::spawn(async move {
            let mut reader = BufReader::new(so).lines();
            while let Ok(Some(line)) = reader.next_line().await {
                let _ = tx_out.send(("info".to_string(), line));
            }
        });
    }
    if let Some(se) = stderr {
        let tx_err = tx.clone();
        tokio::spawn(async move {
            let mut reader = BufReader::new(se).lines();
            while let Ok(Some(line)) = reader.next_line().await {
                let _ = tx_err.send(("warn".to_string(), line));
            }
        });
    }
    drop(tx);

    loop {
        tokio::select! {
            item = rx.recv() => {
                match item {
                    Some((lvl, line)) => on_line(&lvl, &line),
                    None => break,
                }
            }
            _ = tokio::time::sleep(std::time::Duration::from_millis(200)) => {
                if cancel.load(Ordering::Relaxed) {
                    if let Some(p) = pid {
                        kill_process_tree(p);
                    }
                    let _ = child.kill().await;
                    return Err("CANCELLED".to_string());
                }
            }
        }
    }

    let status = child
        .wait()
        .await
        .map_err(|e| format!("Wait error: {e}"))?;
    Ok(status.code().unwrap_or(-1))
}

pub struct DualGateOutcome {
    pub achieved_level: String,
    pub rules_version_audited: Option<u32>,
    pub overall_score: Option<f64>,
    pub gates: Vec<GateResult>,
    pub dimensions: Vec<ScorecardDim>,
    pub issues: Vec<AuditIssue>,
}

pub async fn run_storm_dual_quality_gate<F>(
    python_exe: &str,
    tools_dir: &str,
    game_dir: &Path,
    build_path: Option<&Path>,
    target_level: &str,
    all_files: bool,
    cache_dir: &Path,
    images: &[DiscoveredImage],
    cancel: Arc<AtomicBool>,
    mut on_log: F,
) -> Result<DualGateOutcome, String>
where
    F: FnMut(&str, &str),
{
    let script = Path::new(tools_dir).join("storm_dual_quality_gate.py");
    if !script.is_file() {
        return Err(format!("Не найден storm_dual_quality_gate.py в {tools_dir}"));
    }
    let out_json = cache_dir.join("quality_report.json");
    let _ = fs::remove_file(&out_json);

    let audit_started = std::time::SystemTime::now();
    let lvl_num: u32 = target_level
        .trim_start_matches('Q')
        .trim_start_matches('q')
        .parse()
        .unwrap_or(18);
    let script_src = fs::read_to_string(&script).unwrap_or_default();
    let wanted_token = format!("\"Q{lvl_num}\"");
    let gate_supports_target = script_src.contains(&wanted_token) && script_src.contains("choices=");
    let runner_script = Path::new(tools_dir).join("storm_qa_runner.py");
    let use_qa_runner = lvl_num >= 14 && !gate_supports_target && runner_script.is_file();

    let mut cmd = Command::new(python_exe);
    let launched_name: &str;
    if use_qa_runner {
        launched_name = "storm_qa_runner.py";
        cmd.arg(&runner_script)
            .arg("--game")
            .arg(game_dir)
            .arg("--level")
            .arg(target_level)
            .arg("--scorecard")
            .arg("--silent-bg")
            .arg("--tools-dir")
            .arg(tools_dir)
            .arg("--json-out")
            .arg(cache_dir.join("runner_summary.json"));
        if all_files {
            cmd.arg("--all-files");
        }
        if let Some(bp) = build_path {
            if bp.is_file() {
                cmd.arg("--build").arg(bp);
            }
        }
    } else {
        launched_name = "storm_dual_quality_gate.py";
        let cli_level = if gate_supports_target || lvl_num <= 13 {
            target_level
        } else if script_src.contains("\"Q16\"") {
            "Q16"
        } else {
            "Q13"
        };
        cmd.arg(&script)
            .arg("--game")
            .arg(game_dir)
            .arg("--level")
            .arg(cli_level)
            .arg("--scorecard")
            .arg("--silent-bg")
            .arg("--defer-history")
            .arg("--tools-dir")
            .arg(tools_dir)
            .arg("--report-dir")
            .arg(cache_dir);
        if all_files {
            cmd.arg("--all-files");
        }
        if let Some(bp) = build_path {
            if bp.is_file() {
                cmd.arg("--build").arg(bp);
            }
        }
    }
    configure_silent_command(&mut cmd);

    on_log(
        "info",
        &format!("Запуск {launched_name} (--level {target_level}, --silent-bg)"),
    );
    let code = run_command_streaming(cmd, cancel, |lvl, line| {
        let trimmed = line.trim();
        if !trimmed.is_empty() {
            on_log(lvl, trimmed);
        }
    })
    .await?;
    on_log("info", &format!("storm_dual_quality_gate.py завершился с кодом {code}"));

    // Load quality_report.json from cache_dir or fresh game_dir/qa/reports/ (ignore stale reports)
    let is_fresh = |path: &Path| -> bool {
        fs::metadata(path)
            .and_then(|m| m.modified())
            .map(|mt| mt + std::time::Duration::from_secs(2) >= audit_started)
            .unwrap_or(false)
    };
    let primary_report = if out_json.is_file() {
        Some(out_json)
    } else {
        let fallback = game_dir.join("qa").join("reports").join("quality_report.json");
        if fallback.is_file() && is_fresh(&fallback) {
            Some(fallback)
        } else {
            None
        }
    };

    let mut outcome = DualGateOutcome {
        achieved_level: "Q0".to_string(),
        rules_version_audited: None,
        overall_score: None,
        gates: Vec::new(),
        dimensions: Vec::new(),
        issues: Vec::new(),
    };

    let bbox_hints = load_spec_bbox_hints(game_dir);

    if let Some(rep_path) = primary_report {
        if let Ok(txt) = read_text_bom_safe(&rep_path) {
            if let Ok(val) = serde_json::from_str::<Value>(&txt) {
                parse_quality_report_json(&val, images, &bbox_hints, &mut outcome);
            }
        }
    }

    // Also inspect all auxiliary storm.qa/1 reports from both cache_dir and game_dir/qa/reports/
    let mut aux_dirs = vec![cache_dir.to_path_buf()];
    let game_reps = game_dir.join("qa").join("reports");
    if game_reps.is_dir() {
        aux_dirs.push(game_reps);
    }
    let mut seen_keys: HashSet<String> = outcome
        .issues
        .iter()
        .map(|i| format!("{}|{}|{}|{}", i.gate, i.code, i.where_loc, i.message))
        .collect();

    for (dir_idx, rdir) in aux_dirs.iter().enumerate() {
        let Ok(rd) = fs::read_dir(rdir) else { continue };
        for entry in rd.flatten() {
            let p = entry.path();
            let fname = p
                .file_name()
                .and_then(|n| n.to_str())
                .unwrap_or("")
                .to_ascii_lowercase();
            if !fname.ends_with(".json") || fname == "quality_report.json" || fname == "remediation_plan.json" {
                continue;
            }
            if dir_idx > 0 && !is_fresh(&p) {
                continue;
            }
            if let Ok(txt) = read_text_bom_safe(&p) {
                if let Ok(val) = serde_json::from_str::<Value>(&txt) {
                    parse_auxiliary_report_json(&val, &fname, images, &bbox_hints, &mut seen_keys, &mut outcome.issues);
                }
            }
        }
    }

    // Ensure all 28 canonical gates are represented in order
    if outcome.gates.is_empty() {
        for g in ALL_GATES {
            outcome.gates.push(GateResult {
                id: g.id.to_string(),
                name_ru: g.name_ru.to_string(),
                status: "SKIPPED".to_string(),
                messages: Vec::new(),
                min_level: g.min_level.to_string(),
                tool: g.tool.to_string(),
            });
        }
    } else {
        let present: HashSet<String> = outcome.gates.iter().map(|g| g.id.clone()).collect();
        for g in ALL_GATES {
            if !present.contains(g.id) {
                outcome.gates.push(GateResult {
                    id: g.id.to_string(),
                    name_ru: g.name_ru.to_string(),
                    status: "SKIPPED".to_string(),
                    messages: Vec::new(),
                    min_level: g.min_level.to_string(),
                    tool: g.tool.to_string(),
                });
            }
        }
    }

    if outcome.dimensions.is_empty() {
        for (id, name) in ALL_DIMENSIONS {
            outcome.dimensions.push(ScorecardDim {
                id: (*id).to_string(),
                name: (*name).to_string(),
                status: "N/A".to_string(),
                score: 0.0,
                errors: 0,
                warnings: 0,
                gate_penalties: 0.0,
            });
        }
    }

    Ok(outcome)
}

fn load_spec_bbox_hints(game_dir: &Path) -> HashMap<String, BBoxPx> {
    let mut map = HashMap::new();
    let spec_path = game_dir.join("qa").join("layout_spec.json");
    if let Ok(txt) = read_text_bom_safe(&spec_path) {
        if let Ok(v) = serde_json::from_str::<Value>(&txt) {
            if let Some(screens) = v.get("screens").and_then(|s| s.as_array()) {
                for sc in screens {
                    let cap = sc.get("capture").and_then(|x| x.as_str()).unwrap_or("");
                    if let Some(regions) = sc.get("regions").and_then(|r| r.as_array()) {
                        for reg in regions {
                            if let (Some(rid), Some(arr)) = (
                                reg.get("id").and_then(|x| x.as_str()),
                                reg.get("frame_px").and_then(|x| x.as_array()),
                            ) {
                                if let Some(b) = bbox_from_json_array(arr) {
                                    map.insert(rid.to_ascii_lowercase(), b);
                                    if !cap.is_empty() {
                                        map.insert(format!("{}:{}", cap.to_ascii_lowercase(), rid.to_ascii_lowercase()), b);
                                    }
                                }
                            }
                        }
                    }
                }
            }
        }
    }
    let logo_path = game_dir.join("qa").join("logo_registry.json");
    if let Ok(txt) = read_text_bom_safe(&logo_path) {
        if let Ok(v) = serde_json::from_str::<Value>(&txt) {
            if let Some(logos) = v.get("logos").and_then(|l| l.as_array()) {
                for lg in logos {
                    if let (Some(lid), Some(arr)) = (
                        lg.get("id").and_then(|x| x.as_str()),
                        lg.get("bbox_px").and_then(|x| x.as_array()),
                    ) {
                        if let Some(b) = bbox_from_json_array(arr) {
                            map.insert(lid.to_ascii_lowercase(), b);
                        }
                    }
                }
            }
        }
    }
    map
}

fn bbox_from_json_array(arr: &[Value]) -> Option<BBoxPx> {
    if arr.len() != 4 {
        return None;
    }
    let x = arr[0].as_f64()? as u32;
    let y = arr[1].as_f64()? as u32;
    let w = arr[2].as_f64()? as u32;
    let h = arr[3].as_f64()? as u32;
    if w == 0 || h == 0 {
        return None;
    }
    Some(BBoxPx { x, y, w, h })
}

fn parse_quality_report_json(
    val: &Value,
    images: &[DiscoveredImage],
    bbox_hints: &HashMap<String, BBoxPx>,
    outcome: &mut DualGateOutcome,
) {
    if let Some(lvl) = val.get("level").and_then(|x| x.as_str()) {
        outcome.achieved_level = lvl.to_string();
    }
    outcome.rules_version_audited = val
        .get("qa_verification")
        .and_then(|q| q.get("rules_version_audited"))
        .and_then(|x| x.as_u64())
        .or_else(|| val.get("rules_version").and_then(|x| x.as_u64()))
        .map(|n| n as u32);

    let details_map = val.get("gate_details").and_then(|d| d.as_object());
    if let Some(gates_obj) = val.get("gates").and_then(|g| g.as_object()) {
        for gmeta in ALL_GATES {
            if let Some(st_val) = gates_obj.get(gmeta.id) {
                let status = st_val.as_str().unwrap_or("SKIPPED").to_string();
                let messages: Vec<String> = details_map
                    .and_then(|dm| dm.get(gmeta.id))
                    .and_then(|gd| gd.get("messages"))
                    .and_then(|m| m.as_array())
                    .map(|arr| {
                        arr.iter()
                            .filter_map(|x| x.as_str().map(sanitize_no_emdash))
                            .take(25)
                            .collect()
                    })
                    .unwrap_or_default();
                outcome.gates.push(GateResult {
                    id: gmeta.id.to_string(),
                    name_ru: gmeta.name_ru.to_string(),
                    status: status.clone(),
                    messages: messages.clone(),
                    min_level: gmeta.min_level.to_string(),
                    tool: gmeta.tool.to_string(),
                });

                if status.eq_ignore_ascii_case("FAIL") || status.eq_ignore_ascii_case("CONFIG_MISSING") {
                    for msg in messages {
                        let rule = extract_rule_tag(&msg);
                        let (shot_id, ev) = match_screenshot_ref(&msg, None, images);
                        let bbox = guess_bbox_from_text(&msg, bbox_hints);
                        outcome.issues.push(AuditIssue {
                            id: format!("gate_{}", outcome.issues.len() + 1),
                            pin_number: 0,
                            code: format!("{}_{}", gmeta.id, status.to_ascii_uppercase()),
                            origin: IssueOrigin::Rule,
                            severity: if status.eq_ignore_ascii_case("CONFIG_MISSING") {
                                IssueSeverity::Warning
                            } else {
                                IssueSeverity::Error
                            },
                            confidence: 100,
                            gate: gmeta.id.to_string(),
                            rule,
                            category: gmeta.name_ru.to_string(),
                            where_loc: gmeta.id.to_string(),
                            message: msg.clone(),
                            recommendation: recommendation_for_gate(gmeta.id, &msg),
                            screenshot_id: shot_id,
                            evidence_path: ev,
                            bbox,
                            selected: true,
                        });
                    }
                }
            }
        }
    }

    if let Some(sc) = val.get("scorecard") {
        outcome.overall_score = sc.get("overall_score").and_then(|x| x.as_f64());
        if let Some(dims) = sc.get("dimensions").and_then(|d| d.as_array()) {
            for d in dims {
                let id = d.get("id").and_then(|x| x.as_str()).unwrap_or("").to_string();
                let name = sanitize_no_emdash(d.get("name").and_then(|x| x.as_str()).unwrap_or(&id));
                let status = d.get("status").and_then(|x| x.as_str()).unwrap_or("N/A").to_string();
                let score = d.get("score").and_then(|x| x.as_f64()).unwrap_or(0.0);
                let errors = d.get("errors").and_then(|x| x.as_u64()).unwrap_or(0) as usize;
                let warnings = d.get("warnings").and_then(|x| x.as_u64()).unwrap_or(0) as usize;
                let gate_penalties = d.get("gate_penalties").and_then(|x| x.as_f64()).unwrap_or(0.0);
                outcome.dimensions.push(ScorecardDim {
                    id,
                    name,
                    status,
                    score,
                    errors,
                    warnings,
                    gate_penalties,
                });
            }
        }
    }
}

fn parse_auxiliary_report_json(
    val: &Value,
    fname: &str,
    images: &[DiscoveredImage],
    bbox_hints: &HashMap<String, BBoxPx>,
    seen: &mut HashSet<String>,
    out: &mut Vec<AuditIssue>,
) {
    let tool = val.get("tool").and_then(|x| x.as_str()).unwrap_or(fname);
    let gate = tool_to_gate_with_file(tool, fname);
    let Some(issues) = val
        .get("issues")
        .or_else(|| val.get("violations"))
        .and_then(|x| x.as_array())
    else {
        return;
    };
    for it in issues {
        let code = it
            .get("id")
            .or_else(|| it.get("code"))
            .or_else(|| it.get("issue_id"))
            .and_then(|x| x.as_str())
            .unwrap_or("ISSUE")
            .to_string();
        let sev_str = it.get("severity").and_then(|x| x.as_str()).unwrap_or("WARNING");
        let severity = match sev_str.to_ascii_uppercase().as_str() {
            "CRITICAL" | "BLOCKER" | "FATAL" => IssueSeverity::Critical,
            "ERROR" | "FAIL" | "HARD_FAIL" => IssueSeverity::Error,
            "INFO" | "SUSPECTED" => IssueSeverity::Suspected,
            _ => IssueSeverity::Warning,
        };
        let rule = it
            .get("rule")
            .and_then(|x| x.as_str())
            .map(sanitize_no_emdash)
            .filter(|s| !s.is_empty());
        let where_loc = sanitize_no_emdash(it.get("where").and_then(|x| x.as_str()).unwrap_or(""));
        let message = sanitize_no_emdash(it.get("message").and_then(|x| x.as_str()).unwrap_or(""));
        if message.is_empty() {
            continue;
        }
        let dedup = format!("{gate}|{code}|{where_loc}|{message}");
        if !seen.insert(dedup) {
            continue;
        }
        let evidence_raw = it.get("evidence").and_then(|x| x.as_str());
        let (shot_id, ev_path) = match_screenshot_ref(&format!("{where_loc} {message}"), evidence_raw, images);

        let bbox = it
            .get("bbox_px")
            .or_else(|| it.get("region_px"))
            .and_then(|x| x.as_array())
            .and_then(|arr| bbox_from_json_array(arr))
            .or_else(|| guess_bbox_from_text(&where_loc, bbox_hints));

        let eff_gate = it
            .get("gate")
            .and_then(|x| x.as_str())
            .filter(|g| find_gate_meta(g).is_some())
            .unwrap_or(gate);
        let category = find_gate_meta(eff_gate)
            .map(|g| g.name_ru.to_string())
            .unwrap_or_else(|| tool.to_string());

        out.push(AuditIssue {
            id: format!("aux_{}", out.len() + 1),
            pin_number: 0,
            code,
            origin: IssueOrigin::Rule,
            severity,
            confidence: if matches!(severity, IssueSeverity::Error | IssueSeverity::Critical) {
                96
            } else {
                82
            },
            gate: eff_gate.to_string(),
            rule,
            category,
            where_loc,
            message: message.clone(),
            recommendation: recommendation_for_gate(gate, &message),
            screenshot_id: shot_id,
            evidence_path: ev_path,
            bbox,
            selected: matches!(severity, IssueSeverity::Critical | IssueSeverity::Error | IssueSeverity::Warning),
        });
    }
}

fn tool_to_gate_with_file(tool: &str, fname: &str) -> &'static str {
    let combined = format!("{tool} {fname}").to_ascii_lowercase();
    if combined.contains("zero_occlusion") {
        "G-ZERO-OCCLUSION"
    } else if combined.contains("fidelity_lock") {
        "G-FIDELITY-LOCK"
    } else if combined.contains("selection_highlight") || combined.contains("selection_and_total") {
        if combined.contains("total_asset_parity") { "G-TOTAL-ASSET-PARITY" } else { "G-SELECTION-HIGHLIGHT" }
    } else if combined.contains("total_asset_parity") {
        "G-TOTAL-ASSET-PARITY"
    } else if combined.contains("artist_parity") {
        "G-ARTIST-PARITY"
    } else if combined.contains("linguistic_layout") {
        "G-LINGUISTIC-LAYOUT"
    } else if combined.contains("viewport_overflow") {
        "G-VIEWPORT-OVERFLOW"
    } else if combined.contains("pinnacle") || combined.contains("evidence_integrity") || combined.contains("dynamic_interpolation") || combined.contains("reproducible_engineering") {
        if combined.contains("evidence") || combined.contains("k32") || combined.contains("sha256") {
            "G-EVIDENCE-INTEGRITY"
        } else if combined.contains("interpolat") || combined.contains("k33") || combined.contains("cldr") {
            "G-DYNAMIC-INTERPOLATION"
        } else if combined.contains("reproduc") || combined.contains("k34") || combined.contains("save_parity") {
            "G-REPRODUCIBLE-ENGINEERING"
        } else {
            "G-PINNACLE"
        }
    } else if combined.contains("q16_precision") {
        if combined.contains("stat_block") || combined.contains("k26") {
            "G-STAT-BLOCK-UNIFORMITY"
        } else if combined.contains("label_value") || combined.contains("right_align") || combined.contains("k27") {
            "G-LABEL-VALUE-LAYOUT"
        } else if combined.contains("sidebearing") || combined.contains("lsb") || combined.contains("k28") {
            "G-GLYPH-SIDEBEARING"
        } else if combined.contains("rpg_term") || combined.contains("k29") {
            "G-LITERARY-RPG-TERMS"
        } else if combined.contains("confusable") {
            "G-ANTI-CONFUSABLE"
        } else if combined.contains("collision") || combined.contains("uniform") || combined.contains("layout_geom") {
            "G-UI-LAYOUT-GEOMETRY"
        } else if combined.contains("grammar") || combined.contains("context") {
            "G-CONTEXT-GRAMMAR"
        } else {
            "G-CYRILLIC-METRICS"
        }
    } else if combined.contains("transcendent") {
        "G-TRANSCENDENT"
    } else if combined.contains("desktop_ui") {
        "G-DESKTOP-UI"
    } else if combined.contains("serialization") || combined.contains("pc_launcher") {
        "G-SERIALIZATION"
    } else if combined.contains("absolute") {
        "G-ABSOLUTE"
    } else if combined.contains("immortal") {
        "G-IMMORTAL"
    } else if combined.contains("sovereign") {
        "G-SOVEREIGN"
    } else if combined.contains("ultimate") {
        "G-ULTIMATE"
    } else if combined.contains("paragon") {
        "G-PARAGON"
    } else if combined.contains("apex") {
        "G-APEX"
    } else if combined.contains("lqa") || combined.contains("storm_lqa_linter") {
        "G-TEXT"
    } else if combined.contains("font") {
        "G-FONT"
    } else if combined.contains("texture") || combined.contains("ocr") {
        "G-TEXTURE"
    } else if combined.contains("logo") {
        "G-LOGO"
    } else if combined.contains("layout") {
        "G-LAYOUT"
    } else if combined.contains("live_boot") || combined.contains("liveboot") {
        "G-LIVEBOOT"
    } else if combined.contains("regress") {
        "G-REGRESSION"
    } else if combined.contains("av") || combined.contains("audio") {
        "G-AV"
    } else if combined.contains("master") {
        "G-BINARY"
    } else if combined.contains("grand") {
        "G-ART-PRESERVATION"
    } else if combined.contains("ultra") {
        "G-ULTRA"
    } else if combined.contains("linter") {
        "G-TEXT"
    } else {
        "G-RULES"
    }
}

fn extract_rule_tag(msg: &str) -> Option<String> {
    let re = Regex::new(r"#(\d{1,4})").ok()?;
    let m = re.captures(msg)?;
    Some(format!("#{}", m.get(1)?.as_str()))
}

fn match_screenshot_ref(
    haystack: &str,
    evidence: Option<&str>,
    images: &[DiscoveredImage],
) -> (Option<String>, Option<String>) {
    let ev_str = evidence.map(|s| s.to_string());
    if let Some(ev) = evidence {
        let ev_lower = ev.replace('/', "\\").to_ascii_lowercase();
        let ev_name = Path::new(ev)
            .file_name()
            .and_then(|n| n.to_str())
            .unwrap_or("")
            .to_ascii_lowercase();
        for img in images {
            let img_path = img.path.to_string_lossy().replace('/', "\\").to_ascii_lowercase();
            let img_name = img.filename.to_ascii_lowercase();
            if (!ev_name.is_empty() && img_name == ev_name) || ev_lower == img_path {
                return (Some(img.id.clone()), Some(img.path.to_string_lossy().to_string()));
            }
        }
    }
    let hay_lower = haystack.to_ascii_lowercase();
    for img in images {
        let fn_lower = img.filename.to_ascii_lowercase();
        if fn_lower.len() >= 5 && hay_lower.contains(&fn_lower) {
            return (Some(img.id.clone()), Some(img.path.to_string_lossy().to_string()));
        }
    }
    (None, ev_str)
}

fn guess_bbox_from_text(text: &str, hints: &HashMap<String, BBoxPx>) -> Option<BBoxPx> {
    let lower = text.to_ascii_lowercase();
    for (k, b) in hints {
        if k.len() >= 4 && lower.contains(k) {
            return Some(*b);
        }
    }
    None
}

fn recommendation_for_gate(gate: &str, msg: &str) -> String {
    match gate {
        "G-TEXT" => "Проверьте исходный файл перевода, исправьте орфографию/типографику/плейсхолдеры и перепрогоните storm_lqa_linter.py.".to_string(),
        "G-FONT" => "Проверьте метрики глифов, базовую линию, выносные элементы (р/у/ф/Д/Ц/Щ/Ё) и атлас шрифта.".to_string(),
        "G-TEXTURE" => "Перерисуйте локализованную текстуру в стиле 1G, зачистите остатки оригинала и переведите все подписи HUD/меню.".to_string(),
        "G-LOGO" => "Перерисуйте логотип на русский язык в границах bbox_px (0 diff вне bbox) и обновите qa/logo_registry.json.".to_string(),
        "G-PALETTE" => "Восстановите палитру 1G или задокументируйте неиспользуемый слот в qa/palette_exceptions.json (#2196).".to_string(),
        "G-LAYOUT" => "Скорректируйте координаты/переносы/выравнивание (|x_i-x_col|<=1px, |L-R|<=1px) и переснимите скриншот.".to_string(),
        "G-LIVEBOOT" => "Пересоберите образ и сделайте свежий фоновый захват кадров в qa/captures/<sha8>/.".to_string(),
        "G-AV" => "Проверьте русские субтитры (.srt/.ass), qa/av_dub.json и синхронизацию с оригинальной речью.".to_string(),
        "G-BINARY" => "Пересчитайте аппаратную контрольную сумму ROM/заголовок и проверьте целостность патча.".to_string(),
        "G-ZERO-OCCLUSION" => "Устраните перекрытие фона/альфы RGBA и проверьте скриншот через storm_zero_occlusion_linter.py.".to_string(),
        "G-FIDELITY-LOCK" => "Соблюдайте эталон style_dna.json и визуальный/геометрический Fidelity Lock (Q12 Paragon).".to_string(),
        "G-TOTAL-ASSET-PARITY" => "Обеспечьте 100% паритет всех локализуемых текстур, логотипов и вариантов без пропусков.".to_string(),
        "G-SELECTION-HIGHLIGHT" => "Расширьте область выделения активных пунктов меню на всю длину локализованного текста.".to_string(),
        "G-ARTIST-PARITY" => "Перерисуйте графику/логотип через storm_artist_redraw_engine.py (паритет 2px, 0 процедурных примитивов).".to_string(),
        "G-LINGUISTIC-LAYOUT" => "Проверьте анатомию кириллицы, кегль меню, переносы, столбцы, склонения и двуязычный ввод.".to_string(),
        "G-VIEWPORT-OVERFLOW" => "Устраните выход текста и виджетов за границы вьюпорта и перепроверьте OCR-полноту.".to_string(),
        "G-CYRILLIC-METRICS" => "Исправьте выносные зоны кириллицы (р/у/ф/д/ц/щ/б/ё/й) и пропорциональную ширину (ъ/ы/ю).".to_string(),
        "G-ANTI-CONFUSABLE" => "Улучшите различимость сходных символов Э/З/3, Л/П/А, Д/А в обоих регистрах.".to_string(),
        "G-UI-LAYOUT-GEOMETRY" => "Выровняйте шрифты вкладок/меню (scaleX=1.0), расширьте контейнеры до сжатия текста и уберите коллизии.".to_string(),
        "G-CONTEXT-GRAMMAR" => "Исправьте контекстный перевод UI, род говорящего/адресата, 6 падежей, плюрализацию 1/2-4/5+ и ты/вы.".to_string(),
        "G-SERIALIZATION" => "Проверьте ключи XML/JSON/INI/.NET #US, BOM, локаль чисел и целостность ресурсов ПК.".to_string(),
        "G-DESKTOP-UI" => "Проверьте границы WinForms/Win32, DPI-масштабирование и каноническую верстку установщика.".to_string(),
        "G-STAT-BLOCK-UNIFORMITY" => "Выровняйте шрифт и масштаб scaleX=1.0 внутри всех блоков характеристик и таблиц статов (K26).".to_string(),
        "G-LABEL-VALUE-LAYOUT" => "Обеспечьте зазор 8-12px между подписью и значением, выравнивание чисел по правому краю и клиренс шкал (K27).".to_string(),
        "G-GLYPH-SIDEBEARING" => "Сбалансируйте оптические апроши глифов (|opt_LSB - opt_RSB| <= 1px) в атласе шрифта (K28).".to_string(),
        "G-LITERARY-RPG-TERMS" => "Замените обрезанные термины на полные литературные RPG-термины и проверьте падежи количеств (K29).".to_string(),
        "G-EVIDENCE-INTEGRITY" => "Обеспечьте криптографическую SHA-256 привязку улик, уберите TODO-заглушки и скрытые поблажки (K32).".to_string(),
        "G-DYNAMIC-INTERPOLATION" => "Проверьте порядок и типы плейсхолдеров %s/%d, склоняемые слоты и CLDR-плюрализацию 1/2/5/11/21/100 (K33).".to_string(),
        "G-REPRODUCIBLE-ENGINEERING" => "Обеспечьте детерминированную сборку (run1 == run2), гигиену бинарников и двусторонний паритет сохранений 1G<->MOD (K34).".to_string(),
        "G-APEX" | "G-PARAGON" | "G-ULTIMATE" | "G-SOVEREIGN" | "G-IMMORTAL" | "G-ABSOLUTE" | "G-TRANSCENDENT" | "G-PINNACLE" => {
            "Закройте все блокирующие проверки профилей Q11-Q18 Pinnacle и обновите подписи 12 ролей в qa/studio_council_report.json (K35).".to_string()
        }
        _ => {
            if msg.contains("qa/") || msg.contains("metrics.json") {
                "Заполните недостающие файлы конфигурации в qa/ (storm_qa_init.py) без TODO и повторите проверку.".to_string()
            } else {
                "Изучите привязанный скриншот и детали правила STORM, устраните первопричину и повторите гейт.".to_string()
            }
        }
    }
}

pub async fn run_standalone_lqa_linter<F>(
    python_exe: &str,
    tools_dir: &str,
    target_path: &Path,
    cache_dir: &Path,
    cancel: Arc<AtomicBool>,
    mut on_log: F,
) -> Vec<AuditIssue>
where
    F: FnMut(&str, &str),
{
    let script = Path::new(tools_dir).join("storm_lqa_linter.py");
    if !script.is_file() {
        return Vec::new();
    }
    let out_json = cache_dir.join("standalone_lqa.json");
    let _ = fs::remove_file(&out_json);
    let mut cmd = Command::new(python_exe);
    cmd.arg(&script)
        .arg(target_path)
        .arg("--json-out")
        .arg(&out_json);
    configure_silent_command(&mut cmd);

    let _ = run_command_streaming(cmd, cancel, |lvl, line| {
        if !line.trim().is_empty() {
            on_log(lvl, line.trim());
        }
    })
    .await;

    let mut out = Vec::new();
    let mut seen = HashSet::new();
    if let Ok(txt) = read_text_bom_safe(&out_json) {
        if let Ok(v) = serde_json::from_str::<Value>(&txt) {
            parse_auxiliary_report_json(&v, "standalone_lqa.json", &[], &HashMap::new(), &mut seen, &mut out);
        }
    }
    out
}

pub async fn run_extracted_texts_lqa<F>(
    python_exe: &str,
    tools_dir: &str,
    rom_title: &str,
    platform: &str,
    texts: &[StudioTextEntry],
    cancel: Arc<AtomicBool>,
    mut on_log: F,
) -> (Vec<AuditIssue>, usize)
where
    F: FnMut(&str, &str),
{
    if texts.is_empty() || cancel.load(Ordering::Relaxed) {
        return (Vec::new(), 0);
    }

    let run_id = format!(
        "lqa_{}_{}_{}",
        std::process::id(),
        Local::now().timestamp_nanos_opt().unwrap_or(0),
        QA_TMP_SEQ.fetch_add(1, Ordering::Relaxed)
    );
    let tmp_dir = cache_root_dir().join("lqa_tmp").join(&run_id);
    let _guard = TempDirGuard(tmp_dir.clone());
    let mut issues = Vec::new();
    let mut seen: HashSet<String> = HashSet::new();

    if fs::create_dir_all(&tmp_dir).is_ok() {
        let mut entries_arr: Vec<Value> = Vec::with_capacity(texts.len());
        for entry in texts {
            let tr = entry.translation.trim();
            let orig = entry.original.trim();
            let eff_ru = if !tr.is_empty() { tr } else { orig };
            if eff_ru.is_empty() {
                continue;
            }
            let eff_en = if !tr.is_empty() && !orig.is_empty() && tr != orig {
                orig
            } else {
                ""
            };
            let key = format!("{}|{}|{}", entry.index, entry.id, entry.location);
            let ctx = if !entry.context.trim().is_empty() {
                entry.context.trim()
            } else {
                entry.location.trim()
            };
            let screen_role = infer_screen_role(ctx, &entry.location, &entry.source_file);
            let mut obj = serde_json::Map::new();
            obj.insert("id".to_string(), Value::String(key));
            obj.insert("en".to_string(), Value::String(eff_en.to_string()));
            obj.insert("ru".to_string(), Value::String(eff_ru.to_string()));
            obj.insert("context".to_string(), Value::String(ctx.to_string()));
            obj.insert("screen_role".to_string(), Value::String(screen_role.to_string()));
            if let Some(mb) = entry.max_bytes.filter(|&m| m > 0) {
                obj.insert("max_bytes".to_string(), serde_json::json!(mb));
                obj.insert("max_chars".to_string(), serde_json::json!(mb));
            }
            entries_arr.push(Value::Object(obj));
        }

        let ru_json = tmp_dir.join("extracted_ru.json");
        let metrics_json = tmp_dir.join("metrics.json");
        let out_json = tmp_dir.join("extracted_lqa_report.json");
        let metrics_payload = serde_json::json!({
            "schema": "storm.metrics/1",
            "platform": platform.to_ascii_lowercase(),
            "font": {
                "mode": "fixed",
                "fixed_width_px": 8,
                "engine_step_px": 0,
                "shadow_px": 0
            },
            "windows": {
                "default": {
                    "width_px": 256,
                    "max_lines": 4,
                    "align": "left"
                }
            }
        });
        let wrote_ru = !entries_arr.is_empty()
            && serde_json::to_vec_pretty(&Value::Array(entries_arr))
                .ok()
                .and_then(|b| fs::write(&ru_json, b).ok())
                .is_some();
        let wrote_metrics = serde_json::to_vec_pretty(&metrics_payload)
            .ok()
            .and_then(|b| fs::write(&metrics_json, b).ok())
            .is_some();

        let script = Path::new(tools_dir).join("storm_lqa_linter.py");
        if wrote_ru && script.is_file() && !cancel.load(Ordering::Relaxed) {
            let mut cmd = Command::new(python_exe);
            cmd.arg(&script)
                .arg(&ru_json)
                .arg("--json-out")
                .arg(&out_json);
            if wrote_metrics {
                cmd.arg("--metrics").arg(&metrics_json);
            }
            configure_silent_command(&mut cmd);
            let _ = run_command_streaming(cmd, cancel.clone(), |lvl, line| {
                let trimmed = line.trim();
                if !trimmed.is_empty() {
                    on_log(lvl, trimmed);
                }
            })
            .await;

            if let Ok(txt) = read_text_bom_safe(&out_json) {
                if let Ok(v) = serde_json::from_str::<Value>(&txt) {
                    let mut parsed_linter: Vec<AuditIssue> = Vec::new();
                    parse_auxiliary_report_json(
                        &v,
                        "extracted_lqa.json",
                        &[],
                        &HashMap::new(),
                        &mut seen,
                        &mut parsed_linter,
                    );
                    for mut it in parsed_linter {
                        let code_up = it.code.to_ascii_uppercase();
                        if code_up == "METRICS_MISSING"
                            || code_up == "SCREEN_ROLE_MISSING"
                            || it.message.contains("METRICS_MISSING")
                            || it.message.contains("SCREEN_ROLE_MISSING")
                        {
                            continue;
                        }
                        it.gate = "G-TEXT".to_string();
                        issues.push(it);
                    }
                }
            }
        }
    }

    let has_cyrillic_in_texts = texts
        .iter()
        .any(|t| contains_cyrillic(&t.original) || contains_cyrillic(&t.translation));
    let title_low = rom_title.to_ascii_lowercase();
    let has_russian_rom_context = has_cyrillic_in_texts
        || contains_cyrillic(rom_title)
        || title_low.contains("1g+1m")
        || title_low.contains("[rus")
        || title_low.contains("(rus")
        || title_low.contains("(ru)")
        || title_low.contains("перевод");

    static RE_WORD_SPLIT: std::sync::OnceLock<Option<Regex>> = std::sync::OnceLock::new();
    let re_word = RE_WORD_SPLIT.get_or_init(|| Regex::new(r"[A-Za-zА-Яа-яЁё0-9]+").ok());
    static RE_PH_EXTRACT: std::sync::OnceLock<Option<Regex>> = std::sync::OnceLock::new();
    let re_ph = RE_PH_EXTRACT.get_or_init(|| {
        Regex::new(r"%\d*\$?[sdifuxXoc]|\{[A-Za-z0-9_]+\}|\[[A-Z0-9_:/=\-]*[A-Z0-9][A-Z0-9_:/=\-]*\]|</?[A-Za-z0-9_]+>").ok()
    });

    const EN_UI_BANNERS: &[&str] = &[
        "PRESS START",
        "PRESS ANY KEY",
        "PUSH START BUTTON",
        "NEW GAME",
        "CONTINUE",
        "GAME OVER",
        "MAIN MENU",
        "OPTIONS",
        "SETTINGS",
        "LOAD GAME",
        "SAVE GAME",
        "HIGH SCORE",
        "INSERT COIN",
        "STAGE CLEAR",
        "MISSION COMPLETE",
        "PLAY AGAIN",
        "TRY AGAIN",
        "PAUSE",
        "PAUSED",
        "QUIT GAME",
        "EXIT GAME",
        "SELECT STAGE",
        "PLAYER SELECT",
        "STATUS",
        "ITEMS",
        "EQUIP",
        "SKILLS",
        "ATTACK",
        "DEFEND",
        "ESCAPE",
    ];

    let mut warning_count = 0usize;
    let mut error_count = 0usize;

    let mut push_lqa_issue = |code: &str,
                              severity: IssueSeverity,
                              rule: Option<&str>,
                              entry: &StudioTextEntry,
                              msg: String,
                              seen: &mut HashSet<String>,
                              issues: &mut Vec<AuditIssue>| {
        if matches!(severity, IssueSeverity::Critical | IssueSeverity::Error) {
            if error_count >= 500 {
                return;
            }
        } else if warning_count >= 300 {
            return;
        }
        let clean_msg = sanitize_no_emdash(&msg);
        let where_loc = if entry.source_file.is_empty() {
            entry.location.clone()
        } else if entry.location.is_empty() {
            entry.source_file.clone()
        } else {
            format!("{} ({})", entry.source_file, entry.location)
        };
        let dedup = format!("G-TEXT|{code}|{where_loc}|{clean_msg}");
        if !seen.insert(dedup) {
            return;
        }
        if matches!(severity, IssueSeverity::Critical | IssueSeverity::Error) {
            error_count += 1;
        } else {
            warning_count += 1;
        }
        issues.push(AuditIssue {
            id: format!("lqa_txt_{}", issues.len() + 1),
            pin_number: 0,
            code: code.to_string(),
            origin: IssueOrigin::Rule,
            severity,
            confidence: 95,
            gate: "G-TEXT".to_string(),
            rule: rule.map(|r| r.to_string()),
            category: "LQA-аудит извлеченных текстов".to_string(),
            where_loc,
            message: clean_msg.clone(),
            recommendation: recommendation_for_gate("G-TEXT", &clean_msg),
            screenshot_id: None,
            evidence_path: None,
            bbox: None,
            selected: matches!(severity, IssueSeverity::Critical | IssueSeverity::Error | IssueSeverity::Warning),
        });
    };

    for entry in texts {
        if cancel.load(Ordering::Relaxed) {
            break;
        }
        let is_bilingual = !entry.translation.trim().is_empty();
        let effective = if is_bilingual {
            entry.translation.as_str()
        } else {
            entry.original.as_str()
        };
        if effective.trim().is_empty() {
            continue;
        }

        let mut probe = entry.clone();
        if !is_bilingual {
            probe.translation = entry.original.clone();
        }
        validate_text_entry(&mut probe, None);

        for w in &probe.warnings {
            let (code, severity, rule) = if w.starts_with("Превышен лимит байт") {
                ("LQA-BYTE-OVERFLOW", IssueSeverity::Error, Some("#2212"))
            } else if w.starts_with("Запрещенное тире") {
                ("LQA-FORBIDDEN-DASH", IssueSeverity::Warning, Some("#2093"))
            } else if w.starts_with("Несовпадение плейсхолдеров") {
                ("LQA-PLACEHOLDER-MISMATCH", IssueSeverity::Error, Some("#2520"))
            } else if w.starts_with("Смешанный скрипт") {
                ("LQA-MIXED-SCRIPT-HOMOGLYPH", IssueSeverity::Error, Some("#2211"))
            } else if w.starts_with("Остатки CJK") {
                ("LQA-CJK-LEFTOVER", IssueSeverity::Error, Some("#2227"))
            } else if w.starts_with("Сокращение") {
                ("LQA-FORBIDDEN-ABBR", IssueSeverity::Warning, Some("#2138"))
            } else if w.starts_with("Слишком длинный перевод") {
                ("LQA-TEXT-TOO-LONG", IssueSeverity::Warning, Some("#2245"))
            } else {
                ("LQA-NATIVE-CHECK", IssueSeverity::Warning, Some("#2210"))
            };
            let snippet: String = effective.trim().chars().take(64).collect();
            push_lqa_issue(
                code,
                severity,
                rule,
                entry,
                format!("{w} | строка: '{snippet}'"),
                &mut seen,
                &mut issues,
            );
        }

        // Direct long-dash check (#2093) across both original & translation
        if effective.contains('\u{2014}')
            || effective.contains('\u{2013}')
            || effective.contains('\u{2012}')
            || effective.contains('\u{2015}')
        {
            let snippet: String = effective.trim().chars().take(64).collect();
            push_lqa_issue(
                "LQA-FORBIDDEN-DASH",
                IssueSeverity::Warning,
                Some("#2093"),
                entry,
                format!("Запрещенное длинное/среднее тире (#2093) в строке: '{snippet}'"),
                &mut seen,
                &mut issues,
            );
        }

        // Control characters / replacement garbage check
        if effective
            .chars()
            .any(|c| (c.is_control() && c != '\n' && c != '\r' && c != '\t') || c == '\u{FFFD}')
        {
            let snippet: String = effective.trim().chars().take(64).collect();
            push_lqa_issue(
                "LQA-CONTROL-GARBAGE",
                IssueSeverity::Error,
                Some("#2210"),
                entry,
                format!("Управляющий мусор или символ замены U+FFFD в строке: '{snippet}'"),
                &mut seen,
                &mut issues,
            );
        }

        // Excessive trailing whitespace
        if !effective.trim().is_empty() && (effective.ends_with("  ") || effective.ends_with('\t')) {
            let snippet: String = effective.trim().chars().take(64).collect();
            push_lqa_issue(
                "LQA-TRAILING-WHITESPACE",
                IssueSeverity::Warning,
                Some("#2210"),
                entry,
                format!("Лишние хвостовые пробелы/табуляция в строке: '{snippet}'"),
                &mut seen,
                &mut issues,
            );
        }

        // Strip placeholders and scan individual words for Cyrillic+Latin homoglyph mixing
        let stripped = if let Some(re) = re_ph.as_ref() {
            re.replace_all(effective, " ").into_owned()
        } else {
            effective.to_string()
        };
        if let Some(rw) = re_word.as_ref() {
            for m in rw.find_iter(&stripped) {
                let tok = m.as_str();
                let has_cyr = contains_cyrillic(tok);
                let has_lat = tok.chars().any(|c| c.is_ascii_alphabetic());
                if has_cyr && has_lat {
                    push_lqa_issue(
                        "LQA-MIXED-SCRIPT-HOMOGLYPH",
                        IssueSeverity::Error,
                        Some("#2211"),
                        entry,
                        format!("Смешаны кириллица и латиница внутри одного слова: '{tok}'"),
                        &mut seen,
                        &mut issues,
                    );
                }
            }
        }

        // Obvious untranslated English UI banners inside Russian ROMs
        if has_russian_rom_context {
            let norm_banner = effective
                .trim()
                .trim_matches(|c: char| matches!(c, '[' | ']' | '(' | ')' | '!' | ':' | '.' | '-' | '*' | '>'))
                .trim()
                .to_ascii_uppercase();
            if EN_UI_BANNERS.contains(&norm_banner.as_str()) {
                push_lqa_issue(
                    "LQA-UNTRANSLATED-UI-BANNER",
                    IssueSeverity::Error,
                    Some("#2278"),
                    entry,
                    format!("Непереведенный английский UI-баннер в русской локализации: '{norm_banner}'"),
                    &mut seen,
                    &mut issues,
                );
            }
        }
    }

    let audited_count = texts.len();
    on_log(
        "info",
        &format!(
            "LQA-аудит извлеченных текстов ({rom_title}, {platform}): проверено {audited_count} строк, находок: {}",
            issues.len()
        ),
    );
    (issues, audited_count)
}

fn contains_cyrillic(s: &str) -> bool {
    s.chars()
        .any(|c| ('\u{0400}'..='\u{04FF}').contains(&c) || c == 'Ё' || c == 'ё')
}

fn infer_screen_role(context: &str, location: &str, source_file: &str) -> &'static str {
    let combined = format!("{context} {location} {source_file}").to_ascii_lowercase();
    if combined.contains("hud")
        || combined.contains("status")
        || combined.contains("stat")
        || combined.contains("battle")
    {
        "hud"
    } else if combined.contains("menu")
        || combined.contains("option")
        || combined.contains("setting")
        || combined.contains("choice")
        || combined.contains("ui")
    {
        "menu"
    } else if combined.contains("item")
        || combined.contains("equip")
        || combined.contains("weapon")
        || combined.contains("armor")
        || combined.contains("shop")
        || combined.contains("skill")
        || combined.contains("magic")
    {
        "item"
    } else if combined.contains("title")
        || combined.contains("logo")
        || combined.contains("credit")
        || combined.contains("boot")
        || combined.contains("splash")
    {
        "title"
    } else if combined.contains("sys")
        || combined.contains("err")
        || combined.contains("warn")
        || combined.contains("hint")
        || combined.contains("tut")
    {
        "system"
    } else {
        "dialogue"
    }
}

pub fn evaluate_standalone_gates_and_50d(session: &mut AuditSession) {
    // Ensure canonical gate & dimension tables exist in order
    let existing_gates: HashMap<String, GateResult> = session
        .gates
        .iter()
        .map(|g| (g.id.clone(), g.clone()))
        .collect();
    session.gates = ALL_GATES
        .iter()
        .map(|gm| {
            existing_gates.get(gm.id).cloned().unwrap_or_else(|| GateResult {
                id: gm.id.to_string(),
                name_ru: gm.name_ru.to_string(),
                status: "PENDING".to_string(),
                messages: Vec::new(),
                min_level: gm.min_level.to_string(),
                tool: gm.tool.to_string(),
            })
        })
        .collect();

    let existing_dims: HashMap<String, ScorecardDim> = session
        .dimensions
        .iter()
        .map(|d| (d.id.clone(), d.clone()))
        .collect();
    session.dimensions = ALL_DIMENSIONS
        .iter()
        .map(|(id, name)| {
            existing_dims.get(*id).cloned().unwrap_or_else(|| ScorecardDim {
                id: (*id).to_string(),
                name: (*name).to_string(),
                status: "N/A".to_string(),
                score: 0.0,
                errors: 0,
                warnings: 0,
                gate_penalties: 0.0,
            })
        })
        .collect();

    let mut issues_by_gate: HashMap<String, Vec<&AuditIssue>> = HashMap::new();
    for iss in &session.issues {
        issues_by_gate
            .entry(iss.gate.to_ascii_uppercase())
            .or_default()
            .push(iss);
    }

    let cov = &session.coverage;
    let has_visual = !session.screenshots.is_empty()
        || cov.textures_audited > 0
        || cov.ocr_frames_with_text > 0;
    let has_text = cov.texts_audited > 0
        || cov.lqa_checks_run > 0
        || issues_by_gate.contains_key("G-TEXT");
    let has_binary = (!session.is_screenshot_only
        && (cov.binary_checks_run > 0 || session.build_path.is_some()))
        || issues_by_gate.contains_key("G-BINARY")
        || issues_by_gate.contains_key("G-BUGFIX-1G");
    let has_liveboot = cov.live_screens_captured > 0
        || session.screenshots.iter().any(|s| s.source_kind == "capture")
        || issues_by_gate.contains_key("G-LIVEBOOT");
    let has_playthrough = cov.live_screens_captured >= 4
        || issues_by_gate.contains_key("G-PLAYTHROUGH");
    let has_textures = cov.textures_audited > 0
        || has_visual
        || issues_by_gate.contains_key("G-TEXTURE");
    let any_ran = !cov.stages_completed.is_empty()
        || has_visual
        || has_text
        || has_binary
        || !session.issues.is_empty();

    for gate in &mut session.gates {
        let gid = gate.id.to_ascii_uppercase();
        let g_issues = issues_by_gate.get(&gid).map(|v| v.as_slice()).unwrap_or(&[]);
        let errs = g_issues
            .iter()
            .filter(|i| matches!(i.severity, IssueSeverity::Critical | IssueSeverity::Error))
            .count();
        let warns = g_issues
            .iter()
            .filter(|i| matches!(i.severity, IssueSeverity::Warning | IssueSeverity::Suspected))
            .count();

        let executed = match gid.as_str() {
            "G-RULES" => any_ran || !g_issues.is_empty(),
            "G-BINARY" | "G-BUGFIX-1G" => has_binary,
            "G-TEXT" => has_text,
            "G-TEXTURE" => has_textures,
            "G-FONT" | "G-LAYOUT" => has_visual || !g_issues.is_empty(),
            "G-ZERO-OCCLUSION" => {
                has_visual
                    || !g_issues.is_empty()
                    || issues_by_gate.contains_key("G-ART-PRESERVATION")
            }
            "G-LIVEBOOT" => has_liveboot,
            "G-PLAYTHROUGH" => has_playthrough,
            _ => errs > 0,
        };

        let mut msgs: Vec<String> = Vec::new();
        let mut seen_msg = HashSet::new();
        for iss in g_issues {
            let line = format!("[{}] {}", iss.code, iss.message);
            if seen_msg.insert(line.clone()) {
                msgs.push(line);
                if msgs.len() >= 10 {
                    break;
                }
            }
        }
        if gid == "G-ZERO-OCCLUSION" {
            if let Some(art_issues) = issues_by_gate.get("G-ART-PRESERVATION") {
                for iss in art_issues {
                    let line = format!("[{}] {}", iss.code, iss.message);
                    if seen_msg.insert(line.clone()) {
                        msgs.push(line);
                        if msgs.len() >= 10 {
                            break;
                        }
                    }
                }
            }
        }

        let extra_occ_errs = if gid == "G-ZERO-OCCLUSION" {
            issues_by_gate
                .get("G-ART-PRESERVATION")
                .map(|v| {
                    v.iter()
                        .filter(|i| matches!(i.severity, IssueSeverity::Critical | IssueSeverity::Error))
                        .count()
                })
                .unwrap_or(0)
        } else {
            0
        };

        if executed {
            if errs + extra_occ_errs > 0 {
                gate.status = "FAIL".to_string();
            } else {
                gate.status = "PASS".to_string();
                if msgs.is_empty() {
                    if warns > 0 {
                        msgs.push(format!("Проверка пройдена с предупреждениями ({warns})."));
                    } else {
                        msgs.push("Проверка выполнена, ошибок не выявлено.".to_string());
                    }
                }
            }
            gate.messages = msgs;
        } else {
            gate.status = "N/A".to_string();
            gate.messages = vec!["Не применимо в автономном (standalone) режиме.".to_string()];
        }
    }

    // Build gate lookup for 50D evaluation
    let gate_status_map: HashMap<String, String> = session
        .gates
        .iter()
        .map(|g| (g.id.to_ascii_uppercase(), g.status.clone()))
        .collect();

    let mut issues_by_dim: HashMap<String, Vec<&AuditIssue>> = HashMap::new();
    for iss in &session.issues {
        let dim_id = find_gate_meta(&iss.gate)
            .map(|gm| gm.primary_dim)
            .unwrap_or("10_localization_runtime_bugs");
        issues_by_dim.entry(dim_id.to_string()).or_default().push(iss);
    }

    for dim in &mut session.dimensions {
        let dim_issues = issues_by_dim
            .get(&dim.id)
            .map(|v| v.as_slice())
            .unwrap_or(&[]);
        dim.errors = dim_issues
            .iter()
            .filter(|i| matches!(i.severity, IssueSeverity::Critical | IssueSeverity::Error))
            .count();
        dim.warnings = dim_issues
            .iter()
            .filter(|i| matches!(i.severity, IssueSeverity::Warning | IssueSeverity::Suspected))
            .count();

        let dim_gates: Vec<&GateMeta> = ALL_GATES
            .iter()
            .filter(|gm| gm.primary_dim == dim.id)
            .collect();
        let failed_gates = dim_gates
            .iter()
            .filter(|gm| {
                gate_status_map
                    .get(&gm.id.to_ascii_uppercase())
                    .map(|s| s == "FAIL")
                    .unwrap_or(false)
            })
            .count();
        let passed_gates = dim_gates
            .iter()
            .filter(|gm| {
                gate_status_map
                    .get(&gm.id.to_ascii_uppercase())
                    .map(|s| s == "PASS")
                    .unwrap_or(false)
            })
            .count();

        dim.gate_penalties = (failed_gates as f64) * 25.0;
        if failed_gates > 0 || passed_gates > 0 || dim.errors > 0 || dim.warnings > 0 {
            let raw_score = 100.0
                - (dim.errors as f64) * 15.0
                - (dim.warnings as f64) * 4.0
                - dim.gate_penalties;
            let capped = if failed_gates > 0 || dim.errors > 0 {
                raw_score.min(68.0)
            } else {
                raw_score
            };
            dim.score = capped.clamp(0.0, 100.0);
            dim.status = if failed_gates > 0 || dim.errors > 0 {
                "FAIL".to_string()
            } else if dim.warnings > 0 {
                "WARN".to_string()
            } else {
                "PASS".to_string()
            };
        } else {
            dim.score = 0.0;
            dim.status = "N/A".to_string();
        }
    }

    session.recompute_summaries();

    let total_errors = session.summary_error_count;
    let total_warnings = session.summary_warning_count;
    let failed_gates_total = session.summary_gates_fail;
    let passed_gates_total = session.summary_gates_pass;

    let gate_pass = |gid: &str| -> bool {
        gate_status_map
            .get(gid)
            .map(|s| s == "PASS")
            .unwrap_or(false)
    };
    let gate_pass_or_na = |gid: &str| -> bool {
        gate_status_map
            .get(gid)
            .map(|s| s == "PASS" || s == "N/A")
            .unwrap_or(true)
    };

    let active_dims: Vec<&ScorecardDim> = session
        .dimensions
        .iter()
        .filter(|d| d.status != "N/A")
        .collect();
    let avg_dim = if active_dims.is_empty() {
        0.0
    } else {
        active_dims.iter().map(|d| d.score).sum::<f64>() / (active_dims.len() as f64)
    };

    let q1_ok = failed_gates_total == 0
        && total_errors == 0
        && passed_gates_total > 0
        && gate_pass("G-RULES")
        && (gate_pass("G-TEXT") || gate_pass("G-LAYOUT") || (session.is_screenshot_only && gate_pass("G-ZERO-OCCLUSION")))
        && gate_pass_or_na("G-ZERO-OCCLUSION");
    let q2_ok = q1_ok && gate_pass("G-FONT") && gate_pass("G-TEXTURE") && gate_pass("G-ZERO-OCCLUSION");
    let q3_ok = q2_ok && gate_pass("G-LIVEBOOT") && gate_pass("G-LAYOUT");
    let q4_ok = q3_ok
        && gate_pass("G-BINARY")
        && gate_pass("G-BUGFIX-1G")
        && gate_pass("G-PLAYTHROUGH")
        && total_warnings == 0;

    session.achieved_level = if q4_ok {
        "Q4".to_string()
    } else if q3_ok {
        "Q3".to_string()
    } else if q2_ok {
        "Q2".to_string()
    } else if q1_ok {
        "Q1".to_string()
    } else {
        "Q0".to_string()
    };

    session.overall_score = if active_dims.is_empty() {
        0.0
    } else if session.achieved_level == "Q0" {
        let penalty_cap = if failed_gates_total > 0 || total_errors > 0 {
            (65.0 - (total_errors.saturating_sub(1) as f64) * 5.0 - (failed_gates_total as f64) * 4.0)
                .clamp(0.0, 65.0)
        } else {
            // Incomplete coverage where neither text nor layout passed
            65.0
        };
        (avg_dim - (failed_gates_total as f64) * 10.0)
            .min(penalty_cap)
            .clamp(0.0, 65.0)
    } else {
        avg_dim.clamp(0.0, 100.0)
    };
}

pub async fn run_spec_free_python_visual_auditors<F>(
    python_exe: &str,
    tools_dir: &str,
    images: &[DiscoveredImage],
    cancel: Arc<AtomicBool>,
    mut on_log: F,
) -> Vec<AuditIssue>
where
    F: FnMut(&str, &str),
{
    if images.is_empty() {
        return Vec::new();
    }
    let paths_json = serde_json::to_string(
        &images
            .iter()
            .take(48)
            .map(|i| {
                serde_json::json!({
                    "id": i.id,
                    "path": i.path.to_string_lossy(),
                    "name": i.filename,
                    "orig_ref": i.orig_ref.as_ref().map(|p| p.to_string_lossy().to_string()),
                })
            })
            .collect::<Vec<_>>(),
    )
    .unwrap_or_else(|_| "[]".to_string());

    let py_code = SMART_VISUAL_OCR_SCRIPT;

    let run_id = format!(
        "storm_vis_{}_{}_{}",
        std::process::id(),
        chrono::Local::now().timestamp_nanos_opt().unwrap_or(0),
        QA_TMP_SEQ.fetch_add(1, Ordering::Relaxed)
    );
    let tmp_dir = cache_root_dir().join("ocr_tmp").join(&run_id);
    if fs::create_dir_all(&tmp_dir).is_err() {
        return Vec::new();
    }
    let _guard = TempDirGuard(tmp_dir.clone());
    let tmp_script = tmp_dir.join("smart_ocr.py");
    let tmp_items = tmp_dir.join("items.json");
    if fs::write(&tmp_script, py_code.as_bytes()).is_err()
        || fs::write(&tmp_items, paths_json.as_bytes()).is_err()
    {
        return Vec::new();
    }

    let mut cmd = Command::new(python_exe);
    cmd.arg(&tmp_script).arg(tools_dir).arg(&tmp_items);
    configure_silent_command(&mut cmd);

    let mut stdout_buf = String::new();
    let _ = run_command_streaming(cmd, cancel, |_lvl, line| {
        stdout_buf.push_str(line);
        stdout_buf.push('\n');
    })
    .await;

    let mut issues = Vec::new();
    let json_line = stdout_buf
        .lines()
        .rev()
        .find(|l| l.trim_start().starts_with('{'))
        .unwrap_or("");
    if let Ok(val) = serde_json::from_str::<Value>(json_line) {
        if let Some(st) = val.get("stats") {
            let tot = st.get("total").and_then(|x| x.as_u64()).unwrap_or(0);
            let wt = st.get("with_text").and_then(|x| x.as_u64()).unwrap_or(0);
            let nt = st.get("no_text").and_then(|x| x.as_u64()).unwrap_or(0);
            let ic = st.get("issues").and_then(|x| x.as_u64()).unwrap_or(0);
            on_log(
                "info",
                &format!("Умный OCR-визуальный анализ: кадров {tot} (с текстом: {wt}, без текста пропущено: {nt}), реальных проблем: {ic}"),
            );
        }
        if let Some(arr) = val.get("issues").and_then(|x| x.as_array()) {
            for it in arr {
                let msg = sanitize_no_emdash(it.get("message").and_then(|x| x.as_str()).unwrap_or(""));
                if msg.is_empty() {
                    continue;
                }
                let sev_s = it.get("severity").and_then(|x| x.as_str()).unwrap_or("WARNING");
                let severity = match sev_s.to_ascii_uppercase().as_str() {
                    "ERROR" | "FAIL" | "CRITICAL" => IssueSeverity::Error,
                    _ => IssueSeverity::Warning,
                };
                let bbox = it
                    .get("bbox_px")
                    .and_then(|x| x.as_array())
                    .and_then(|a| bbox_from_json_array(a));
                let sid = it.get("screenshot_id").and_then(|x| x.as_str()).map(|s| s.to_string());
                let path = it.get("path").and_then(|x| x.as_str()).map(|s| s.to_string());
                let code = it.get("code").and_then(|x| x.as_str()).unwrap_or("SMART-VISUAL").to_string();
                let rule = it
                    .get("rule")
                    .and_then(|x| x.as_str())
                    .filter(|s| !s.is_empty())
                    .map(|s| s.to_string());
                let gate = if code.contains("LATIN") || code.contains("CJK") {
                    "G-TEXTURE"
                } else if code.contains("PATCH") {
                    "G-ART-PRESERVATION"
                } else {
                    "G-LAYOUT"
                };
                issues.push(AuditIssue {
                    id: format!("ocr_{}", issues.len() + 1),
                    pin_number: 0,
                    code,
                    origin: IssueOrigin::Rule,
                    severity,
                    confidence: 94,
                    gate: gate.to_string(),
                    rule,
                    category: "Умный OCR-визуальный аудит".to_string(),
                    where_loc: path.clone().unwrap_or_default(),
                    message: msg.clone(),
                    recommendation: recommendation_for_gate(gate, &msg),
                    screenshot_id: sid,
                    evidence_path: path,
                    bbox,
                    selected: true,
                });
            }
        }
    } else if let Some(err_line) = stdout_buf.lines().next() {
        on_log("warn", &format!("OCR-анализатор не вернул JSON: {}", err_line.chars().take(180).collect::<String>()));
    }
    issues
}

pub async fn run_safe_autofix<F>(
    python_exe: &str,
    tools_dir: &str,
    game_dir: &Path,
    cancel: Arc<AtomicBool>,
    mut on_log: F,
) -> Result<i32, String>
where
    F: FnMut(&str, &str),
{
    let script = Path::new(tools_dir).join("storm_dual_quality_gate.py");
    if !script.is_file() {
        return Err("storm_dual_quality_gate.py не найден".to_string());
    }
    let mut cmd = Command::new(python_exe);
    cmd.arg(&script)
        .arg("--game")
        .arg(game_dir)
        .arg("--level")
        .arg("Q4")
        .arg("--fix-text")
        .arg("--silent-bg")
        .arg("--defer-history")
        .arg("--tools-dir")
        .arg(tools_dir);
    configure_silent_command(&mut cmd);
    on_log("info", "Запуск безопасного автоисправления текста (--fix-text)...");
    run_command_streaming(cmd, cancel, |lvl, line| {
        if !line.trim().is_empty() {
            on_log(lvl, line.trim());
        }
    })
    .await
}


pub(crate) const SMART_VISUAL_OCR_SCRIPT: &str = r##"
import sys, os, re, json, shutil, tempfile, subprocess

PROTECTED_TERMS = {
    "START", "SELECT", "ESC", "ESCAPE", "HOME", "CAPTURE", "SHARE",
    "A", "B", "X", "Y", "L", "R", "ZL", "ZR", "LT", "RT", "LB", "RB",
    "L1", "L2", "L3", "R1", "R2", "R3", "DPAD",
    "NINTENDO", "SEGA", "SONY", "PLAYSTATION", "MICROSOFT", "XBOX",
    "CAPCOM", "KONAMI", "SQUARE", "ENIX", "BANDAI", "NAMCO", "TECMO", "TAITO",
    "SNK", "ATLUS", "HUDSON", "SUNSOFT", "FALCOM", "STORM", "TEAM", "TM",
    "INC", "LTD", "CO", "CORP", "COPYRIGHT", "LICENSED", "TRADEMARK", "RIGHTS", "RESERVED",
    "AMERICA", "USA", "EUR", "JPN", "PAL", "NTSC", "DOS", "VGA", "EGA", "CGA", "MIDI", "CD",
}
MANDATORY_HUD = {
    "HP", "MP", "SP", "LP", "AP", "TP", "EP", "BP", "FP", "DP", "CP", "XP",
    "FD", "FS", "GP", "PP", "WP", "LV", "LVL", "EXP", "ATK", "DEF", "STR", "DEX",
    "INT", "VIT", "AGI", "LUK", "MAG", "RES", "SPD", "POW", "WIS", "CRT", "DMG",
}
MANDATORY_UI = {
    "PAUSE", "PAUSED", "MENU", "SAVE", "LOAD", "STATUS", "ITEM", "ITEMS",
    "EQUIP", "MAGIC", "SKILL", "SKILLS", "HELP", "QUIT", "EXIT", "SHOP",
    "CONTINUE", "MISSION", "VICTORY", "DEFEAT", "SETTINGS", "MAP",
    "GAME", "OVER", "GAMEOVER", "STAGE", "LEVEL", "CLEAR", "COMPLETE",
    "RETRY", "WARNING", "LOADING", "FINISH", "PERFECT", "OPTIONS", "OPTION", "PRESS",
}
REAL_EN_GAME_WORDS = {
    "MINI", "MINT", "MINE", "TIME", "LINE", "NINE", "FINE", "WINE", "PINE",
    "MENU", "OPEN", "ITEM", "EXIT", "NEXT", "TEXT", "COIN", "UNIT", "INTO",
    "HINT", "LINK", "PINK", "SINK", "MAIN", "PAIN", "RAIN", "GAIN", "ICON",
    "PRESS", "PLAY", "NEW", "OLD", "YES", "OFF", "SAVE", "LOAD", "GAME", "OVER",
    "RUN", "KEY", "END", "MAP", "USE", "BUY", "ALL", "SET", "GET", "WIN", "LOG", "OPT", "EXP",
    "ATTACK", "DEFEND", "FIGHT", "GUARD",
}
RU_COMMON_HOMOGLYPH_WORDS = {
    "НА", "НЕ", "ОН", "ЗА", "ТЫ", "ДА", "НЕТ", "КОД", "ХОД", "ГОД", "ВЫ", "МЫ",
    "ПЕРЕВОД", "НАЖМИ", "НАЖМИТЕ", "ВЫХОД", "ВХОД", "ГОРОД",
    "ПРОДОЛЖИТЬ", "НАЧАТЬ", "НОВАЯ", "ЗАГРУЗИТЬ", "СОХРАНИТЬ", "НАСТРОЙКИ",
    "ПАРАМЕТРЫ", "ТИТРЫ", "АВТОРЫ", "ТОЧКА", "ЛАГРАНЖА", "ИГРА", "ИГРОК",
    "ГЕРОЙ", "ВРАГ", "БОЙ", "УРОН", "ЗАЩИТА", "АТАКА", "ОРУЖИЕ", "БРОНЯ",
    "МАГИЯ", "ПРЕДМЕТЫ", "СНАРЯЖЕНИЕ", "МЕНЮ", "ПАУЗА", "ЗВУК", "МУЗЫКА",
    "ЭКРАН", "ОКНО", "ВЕРСИЯ", "ДАЛЕЕ", "НАЗАД", "ВЫБОР", "ОЧКИ", "УРОВЕНЬ",
    "ОПЫТ", "ЖИЗНИ", "ДЕНЬГИ", "ПОБЕДА", "ПОРАЖЕНИЕ", "КОНЕЦ", "ПРОМАХ",
    "БЛОК", "КРИТ", "МИМО", "СТОП", "СТАРТ", "ТЕСТ", "БОСС", "ЗОНА", "КАРТА",
    "ТОРГ", "СИЛА", "ОГНЯ", "ВОДА", "ОГОНЬ", "ТЬМА", "МОЛНИЯ", "РЕЖИМ",
    "ВЕЩИ", "ТЕХНИКИ", "МАКС", "ПРОЙДЕН", "ПРОЙДЕНО", "ОКОНЧЕНА", "МЕТКА", "МОНСТРА",
}
_BASE_CYR_MAP = str.maketrans({
    "a": "а", "b": "в", "c": "с", "e": "е", "k": "к", "m": "м",
    "n": "п", "o": "о", "p": "р", "r": "г", "t": "т", "u": "и",
    "w": "м", "x": "х", "y": "у",
    "A": "А", "B": "В", "C": "С", "E": "Е", "H": "Н", "K": "К",
    "M": "М", "O": "О", "P": "Р", "T": "Т", "X": "Х", "Y": "У",
    "I": "И", "N": "И", "L": "Ц", "W": "М", "D": "Д",
    "0": "О", "3": "З", "4": "Ч", "6": "Б",
})
_AMBIG_CYR_MAP = {
    "n": ("п", "д", "л"),
    "N": ("и", "п", "н"),
    "X": ("х", "ж"),
    "x": ("х", "ж"),
    "u": ("и", "й", "ц", "у"),
    "U": ("и", "ц", "у"),
    "D": ("д", "о"),
    "r": ("г", "т"),
    "A": ("а", "д", "л"),
    "b": ("ь", "в", "б"),
    "l": ("л", "д", "и"),
    "I": ("и", "л", "п"),
    "W": ("ш", "щ", "м"),
    "w": ("ш", "щ", "м"),
    "m": ("т", "м", "ш"),
    "4": ("ч",),
}

_scanner = None
_MORPH = None

def _init_scanner(tools_dir):
    global _scanner, _MORPH, PROTECTED_TERMS, MANDATORY_HUD, MANDATORY_UI
    if tools_dir and tools_dir not in sys.path:
        sys.path.insert(0, tools_dir)
    try:
        import storm_texture_ocr_scanner as _sc
        _scanner = _sc
        MANDATORY_HUD = set(getattr(_sc, "MANDATORY_LOCALIZED_HUD_STATS", MANDATORY_HUD)) | MANDATORY_HUD
        MANDATORY_UI = set(getattr(_sc, "MANDATORY_LOCALIZED_UI_BANNERS", MANDATORY_UI)) | MANDATORY_UI
        PROTECTED_TERMS = (set(getattr(_sc, "PROTECTED_TERMS", PROTECTED_TERMS)) | PROTECTED_TERMS) - MANDATORY_UI - MANDATORY_HUD - REAL_EN_GAME_WORDS
        _MORPH = getattr(_sc, "_MORPH", None)
    except Exception:
        pass

def decode_cyrillic_homoglyph_word(word_txt):
    """If an OCR Latin/digit token is a retro pixel-font Russian word (e.g. 'nEPEBOn' -> 'ПЕРЕВОД',
    'rOPOn' -> 'ГОРОД', 'BblXOn' -> 'ВЫХОД', 'HAXMU' -> 'НАЖМИ'), return the recovered Cyrillic word."""
    raw = re.sub(r"[^A-Za-z0-9А-Яа-яЁё]", "", word_txt)
    if len(raw) < 2:
        return None
    if len(raw) == 2 and not any(c.isupper() or c.isdigit() for c in raw):
        return None
    up = raw.upper()
    if up in REAL_EN_GAME_WORDS or up in MANDATORY_UI or up in MANDATORY_HUD or up in PROTECTED_TERMS:
        return None
    variants = [raw]
    if "bl" in raw:
        variants.append(raw.replace("bl", "ы"))
    if "bI" in raw:
        variants.append(raw.replace("bI", "ы"))
    if "w" in raw:
        variants.append(raw.replace("w", "ни"))
    cands = []
    seen = set()
    for var in variants:
        partials = [""]
        ok = True
        for ch in var:
            if ch in _AMBIG_CYR_MAP:
                opts = _AMBIG_CYR_MAP[ch]
            else:
                mch = ch.translate(_BASE_CYR_MAP).lower()
                if not re.fullmatch(r"[а-яё]", mch):
                    ok = False
                    break
                opts = (mch,)
            nxt = []
            for pref in partials:
                for opt in opts:
                    nxt.append(pref + opt)
                    if len(nxt) >= 64:
                        break
                if len(nxt) >= 64:
                    break
            partials = nxt
        if not ok:
            continue
        for pword in partials:
            if pword not in seen:
                seen.add(pword)
                cands.append(pword)
    for cand in cands:
        if cand.upper() in RU_COMMON_HOMOGLYPH_WORDS:
            return cand.upper()
    if _MORPH is not None and len(raw) >= 3:
        has_mixed_or_digit = (
            (any(c.isdigit() for c in raw) and any(c.isalpha() for c in raw))
            or (any(c.islower() for c in raw) and any(c.isupper() for c in raw))
        )
        min_morph_len = 3 if has_mixed_or_digit else 4
        has_ocr_shape = has_mixed_or_digit or (
            len(raw) >= 4 and all(c in "ABCEHKMOPTXYINULDaecopxyrnub" for c in raw)
        )
        if has_ocr_shape:
            for cand in cands:
                if len(cand) >= min_morph_len and any(p.is_known for p in _MORPH.parse(cand)):
                    return cand.upper()
    return None

def has_impossible_english_ocr_case(word_txt):
    """Detect retro 8x8 pixel-font Cyrillic-as-Latin casing impossible in real English UI text
    (e.g. 'nEPEBOn', 'rOPOn', 'BblXOn', 'w0HcTpa'). Called AFTER MANDATORY_UI l/1->I check."""
    raw = re.sub(r"[^A-Za-z0-9]", "", word_txt)
    if len(raw) < 4:
        return False
    if re.search(r"[a-z][A-Z]{2,}", raw):
        return True
    if re.search(r"[A-Z]{2,}[a-z]+[A-Z]", raw):
        return True
    if any(c.isdigit() for c in raw) and any(c.isalpha() for c in raw):
        return True
    return False

def run_winrt_ocr_batch(img_items):
    base_tmp = os.path.dirname(os.path.abspath(sys.argv[2])) if len(sys.argv) > 2 and sys.argv[2] else None
    tmp = tempfile.mkdtemp(prefix="storm_ocr_", dir=base_tmp) if (base_tmp and os.path.isdir(base_tmp)) else tempfile.mkdtemp(prefix="storm_ocr_")
    try:
        payload = []
        for it in img_items:
            p = it["path"]
            if not os.path.isfile(p):
                continue
            try:
                im = Image.open(p).convert("RGB")
            except Exception:
                continue
            w, h = im.size
            if w < 16 or h < 16:
                continue
            scale = 4 if max(w, h) <= 400 else (2 if max(w, h) <= 800 else 1)
            if scale > 1:
                up = im.resize((w * scale, h * scale), Image.NEAREST)
            else:
                up = im
            safe_id = re.sub(r"[^A-Za-z0-9_-]", "_", str(it["id"])) or "shot"
            up_p = os.path.join(tmp, f"{len(payload)}_{safe_id}.png")
            up.save(up_p)
            payload.append({
                "id": it["id"], "name": it.get("name", os.path.basename(p)),
                "path": p, "up": up_p, "scale": scale, "w": w, "h": h,
            })
        if not payload:
            return {}

        ps_code = r'''
param([string]$JsonPath, [string]$OutPath)
[Console]::OutputEncoding = [System.Text.Encoding]::UTF8
Add-Type -AssemblyName System.Runtime.WindowsRuntime
$null = [Windows.Media.Ocr.OcrEngine, Windows.Foundation, ContentType = WindowsRuntime]
$null = [Windows.Graphics.Imaging.BitmapDecoder, Windows.Foundation, ContentType = WindowsRuntime]
$null = [Windows.Storage.StorageFile, Windows.Foundation, ContentType = WindowsRuntime]
$asTaskGeneric = ([System.WindowsRuntimeSystemExtensions].GetMethods() | Where-Object { $_.Name -eq 'AsTask' -and $_.GetParameters().Count -eq 1 -and $_.GetParameters()[0].ParameterType.Name -eq 'IAsyncOperation`1' })[0]
function Await($op, $t) {
    $net = $asTaskGeneric.MakeGenericMethod($t).Invoke($null, @($op))
    $net.Wait(-1) | Out-Null
    return $net.Result
}
$avail = [Windows.Media.Ocr.OcrEngine]::AvailableRecognizerLanguages
$ruLang = $avail | Where-Object { $_.LanguageTag -like 'ru*' } | Select-Object -First 1
$enLang = $avail | Where-Object { $_.LanguageTag -like 'en*' } | Select-Object -First 1
$jaLang = $avail | Where-Object { $_.LanguageTag -like 'ja*' } | Select-Object -First 1
$ruOcr = if ($ruLang) { [Windows.Media.Ocr.OcrEngine]::TryCreateFromLanguage($ruLang) } else { $null }
$enOcr = if ($enLang) { [Windows.Media.Ocr.OcrEngine]::TryCreateFromLanguage($enLang) } else { $null }
$jaOcr = if ($jaLang) { [Windows.Media.Ocr.OcrEngine]::TryCreateFromLanguage($jaLang) } else { $null }
function ExtractLines($ocr, $bmp, $scale) {
    $out = @()
    if (-not $ocr) { return $out }
    $res = Await ($ocr.RecognizeAsync($bmp)) ([Windows.Media.Ocr.OcrResult])
    foreach ($ln in $res.Lines) {
        $words = @()
        $minX = 999999; $minY = 999999; $maxX = 0; $maxY = 0
        foreach ($w in $ln.Words) {
            $r = $w.BoundingRect
            $wx = [int][math]::Floor($r.X / $scale)
            $wy = [int][math]::Floor($r.Y / $scale)
            $ww = [int][math]::Max(1, [math]::Ceiling($r.Width / $scale))
            $wh = [int][math]::Max(1, [math]::Ceiling($r.Height / $scale))
            if ($wx -lt $minX) { $minX = $wx }
            if ($wy -lt $minY) { $minY = $wy }
            if (($wx + $ww) -gt $maxX) { $maxX = $wx + $ww }
            if (($wy + $wh) -gt $maxY) { $maxY = $wy + $wh }
            $words += @{ text = $w.Text; x = $wx; y = $wy; w = $ww; h = $wh }
        }
        if ($words.Count -gt 0) {
            $out += @{ text = $ln.Text; x = $minX; y = $minY; w = [math]::Max(1, $maxX - $minX); h = [math]::Max(1, $maxY - $minY); words = $words }
        }
    }
    return $out
}
$items = Get-Content -Raw -Encoding UTF8 -LiteralPath $JsonPath | ConvertFrom-Json
$results = @()
foreach ($it in $items) {
    try {
        $sf = Await ([Windows.Storage.StorageFile]::GetFileFromPathAsync($it.up)) ([Windows.Storage.StorageFile])
        $st = Await ($sf.OpenAsync([Windows.Storage.FileAccessMode]::Read)) ([Windows.Storage.Streams.IRandomAccessStream])
        $dec = Await ([Windows.Graphics.Imaging.BitmapDecoder]::CreateAsync($st)) ([Windows.Graphics.Imaging.BitmapDecoder])
        $bmp = Await ($dec.GetSoftwareBitmapAsync()) ([Windows.Graphics.Imaging.SoftwareBitmap])
        $st.Dispose()
        $results += @{
            id = $it.id
            ru_lines = @(ExtractLines $ruOcr $bmp $it.scale)
            en_lines = @(ExtractLines $enOcr $bmp $it.scale)
            ja_lines = @(ExtractLines $jaOcr $bmp $it.scale)
        }
    } catch {
        $results += @{ id = $it.id; ru_lines = @(); en_lines = @(); ja_lines = @() }
    }
}
$json = $results | ConvertTo-Json -Depth 7 -Compress
[System.IO.File]::WriteAllText($OutPath, $json, [System.Text.UTF8Encoding]::new($false))
'''
        ps_file = os.path.join(tmp, "ocr.ps1")
        j_file = os.path.join(tmp, "in.json")
        out_file = os.path.join(tmp, "out.json")
        with open(ps_file, "w", encoding="utf-8") as f:
            f.write(ps_code)
        with open(j_file, "w", encoding="utf-8") as f:
            json.dump(payload, f, ensure_ascii=False)

        kw = {}
        if sys.platform == "win32":
            si = subprocess.STARTUPINFO()
            si.dwFlags |= subprocess.STARTF_USESHOWWINDOW
            si.wShowWindow = 0
            kw["startupinfo"] = si
            kw["creationflags"] = 0x08000000 | 0x00004000
        ps_exe = os.path.join(os.environ.get("SystemRoot", r"C:\Windows"), "System32", "WindowsPowerShell", "v1.0", "powershell.exe")
        if not os.path.isfile(ps_exe):
            ps_exe = shutil.which("powershell.exe") or "powershell.exe"
        subprocess.run(
            [ps_exe, "-NoProfile", "-NonInteractive", "-ExecutionPolicy", "Bypass", "-File", ps_file, "-JsonPath", j_file, "-OutPath", out_file],
            capture_output=True, text=True, encoding="utf-8", errors="replace", timeout=45, **kw
        )
        if not os.path.isfile(out_file):
            return {}
        with open(out_file, "r", encoding="utf-8") as f:
            raw = f.read().strip()
        if not raw:
            return {}
        arr = json.loads(raw)
        if isinstance(arr, dict):
            arr = [arr]
        return {entry["id"]: entry for entry in arr if isinstance(entry, dict) and "id" in entry}
    except Exception:
        return {}
    finally:
        shutil.rmtree(tmp, ignore_errors=True)

def luma_arr(rgb):
    return 0.299 * rgb[..., 0] + 0.587 * rgb[..., 1] + 0.114 * rgb[..., 2]

def rel_lum(rgb):
    s = rgb.astype(np.float64) / 255.0
    lin = np.where(s <= 0.03928, s / 12.92, ((s + 0.055) / 1.055) ** 2.4)
    return 0.2126 * lin[..., 0] + 0.7152 * lin[..., 1] + 0.0722 * lin[..., 2]

def wcag_ratio(l1, l2):
    hi, lo = max(float(l1), float(l2)), min(float(l1), float(l2))
    return (hi + 0.05) / (lo + 0.05)

NON_RU_CYR = set("ЈјїєґЇЄҐІіЎў")

def is_clean_ocr_token(txt):
    t = txt.strip()
    if not t:
        return False
    if re.search(r"(.)\1\1\1", t):
        return False
    if any(ch in NON_RU_CYR for ch in t):
        return False
    alnum = re.sub(r"[^A-Za-zА-Яа-яЁё0-9\u3040-\u30FF\u4E00-\u9FFF]", "", t)
    if not alnum:
        return False
    alpha = [c for c in alnum if c.isalpha()]
    if not alpha:
        return False
    return True

def is_real_word_text(txt):
    t = re.sub(r"[^A-Za-zА-Яа-яЁё\u3040-\u30FF\u4E00-\u9FFF]", "", txt)
    if len(t) < 2:
        return False
    if re.search(r"(.)\1\1", t):
        return False
    if any(ch in NON_RU_CYR for ch in t):
        return False
    if re.search(r"[\u3040-\u30FF\u4E00-\u9FFF]{2,}", t):
        return True
    low = t.lower()
    if re.fullmatch(r"[а-яё]+", low):
        if len(low) >= 3 and not any(v in low for v in "аеёиоуыэюя"):
            return low.upper() in {"ВВОД", "МАКС", "МИН", "ВКЛ", "ВЫКЛ"}
        if _MORPH is not None and len(low) >= 3:
            if any(p.is_known for p in _MORPH.parse(low)):
                return True
        vc = sum(1 for c in low if c in "аеёиоуыэюя")
        return len(low) >= 2 and vc >= 1 and (vc / len(low)) >= 0.2
    if re.fullmatch(r"[a-z]+", low):
        up = t.upper()
        if up in PROTECTED_TERMS or up in MANDATORY_HUD or up in MANDATORY_UI:
            return True
        if len(low) >= 3 and not any(v in low for v in "aeiouy"):
            return False
        vc = sum(1 for c in low if c in "aeiouy")
        return len(low) >= 2 and vc >= 1 and (vc / len(low)) >= 0.22
    return False

def has_bimodal_ink(lum, x, y, w, h):
    H, W = lum.shape
    x0, y0 = max(0, x), max(0, y)
    x1, y1 = min(W, x + w), min(H, y + h)
    if x1 - x0 < 3 or y1 - y0 < 3:
        return False
    crop = lum[y0:y1, x0:x1]
    p08, p92 = float(np.percentile(crop, 8)), float(np.percentile(crop, 92))
    if (p92 - p08) < 32.0:
        return False
    mid = 0.5 * (p08 + p92)
    fg_frac = float(np.mean(crop > mid))
    return 0.04 <= fg_frac <= 0.90

def box_overlap_frac(a, b):
    ax0, ay0, ax1, ay1 = a["x"], a["y"], a["x"] + a["w"], a["y"] + a["h"]
    bx0, by0, bx1, by1 = b["x"], b["y"], b["x"] + b["w"], b["y"] + b["h"]
    ix0, iy0 = max(ax0, bx0), max(ay0, by0)
    ix1, iy1 = min(ax1, bx1), min(ay1, by1)
    if ix1 <= ix0 or iy1 <= iy0:
        return 0.0
    inter = float((ix1 - ix0) * (iy1 - iy0))
    area_a = float(max(1, (ax1 - ax0) * (ay1 - ay0)))
    return inter / area_a

def verify_lines(lines, lum):
    verified = []
    for ln in lines:
        vwords = []
        for wd in ln.get("words", []):
            if is_clean_ocr_token(wd["text"]) and has_bimodal_ink(lum, wd["x"], wd["y"], wd["w"], wd["h"]):
                vwords.append(wd)
        if not vwords:
            continue
        has_real = any(is_real_word_text(w["text"]) for w in vwords)
        if has_real or len(vwords) >= 2:
            x0 = min(w["x"] for w in vwords)
            y0 = min(w["y"] for w in vwords)
            x1 = max(w["x"] + w["w"] for w in vwords)
            y1 = max(w["y"] + w["h"] for w in vwords)
            verified.append({
                "text": " ".join(w["text"] for w in vwords),
                "x": x0, "y": y0, "w": max(1, x1 - x0), "h": max(1, y1 - y0),
                "words": vwords,
            })
    return verified

EN_COMMON_UI_OK = {"VER", "NO", "ID", "VS", "OK", "II", "III", "IV", "VI", "VII", "VIII", "IX", "XI", "XII"}
BRAND_CREDIT_TOKENS = ("KONAMI", "NINTENDO", "SEGA", "CAPCOM", "SONY", "NAMCO", "SQUARE", "ENIX", "ATLUS", "HUDSON", "SUNSOFT", "TECMO", "TAITO", "IREM", "SNK", "BANDAI", "COPYRIGHT", "LICENSED")

def is_real_english_leak(word_txt, line_text, is_title_or_credits):
    clean = re.sub(r"[^A-Za-z]", "", word_txt)
    if len(clean) < 2:
        return False
    up = clean.upper()
    if up in EN_COMMON_UI_OK:
        return False
    # Check mandatory UI/HUD and real EN game words FIRST (with 1-char OCR digit/pipe normalization)
    norm_ui = word_txt.translate(str.maketrans({
        "l": "I", "|": "I", "!": "I", "1": "I", "0": "O", "3": "E", "5": "S",
    })).upper()
    norm_ui = re.sub(r"[^A-Z]", "", norm_ui)
    if norm_ui in MANDATORY_UI or norm_ui in MANDATORY_HUD or up in MANDATORY_HUD or up in MANDATORY_UI:
        return True
    if up in PROTECTED_TERMS:
        return False
    line_up = line_text.upper()
    if is_title_or_credits and (
        re.search(r"\b(19|20)\d{2}\b", line_up)
        or any(br in line_up for br in BRAND_CREDIT_TOKENS)
    ):
        return False
    if norm_ui in REAL_EN_GAME_WORDS or up in REAL_EN_GAME_WORDS:
        return True
    # Suppress retro pixel-font Russian words misread by EN WinRT OCR (e.g. 'nEPEBOn' -> 'ПЕРЕВОД')
    if decode_cyrillic_homoglyph_word(word_txt) is not None:
        return False
    if has_impossible_english_ocr_case(word_txt):
        return False
    if _scanner is not None:
        try:
            if _scanner.is_russian_homoglyph_word(word_txt, has_cyr_context=True, cyr_words_cnt=5):
                return False
            if not _scanner.is_latin_word(word_txt, has_cyr_context=True, cyr_words_cnt=5):
                return False
        except Exception:
            pass
    if len(clean) >= 4 and any(v in up for v in "AEIOUY"):
        low = clean.lower()
        en_bg = ("th","he","in","er","an","re","on","at","en","nd","ti","es","or","te","of","ed","is","it","al","ar","st","to","nt","ng","se","ha","as","ou","io","le","ve","co","me","de","hi","ri","ro","ic","ne","ea","ra","ce","li","ch","ll","be","ma","si","om","ur","ca","el","ta","la","ns","di","fo","ho","pe","ec","pr","no","ct","us","ac","ot","il","tr","ly","nc","et","ut","ss","so","rs","un","lo","wa","ge","ie","wh","ee","wi","em","ad","ol","rt","po","we","na","ul","ni","ts","mo","ow","pa","im","mi","ai","sh","ir","su","id","os","iv","ia","am","fi","ci","vi","pl","ig","tu","ev","ld","ry","mp","fe","bl","ab","gh","ty","op","wo","sa","ay","ex","ke","fr","oo","av","ag","if","ap","gr","od","bo","sp","rd","do","uc","bu")
        bg_hits = sum(1 for i in range(len(low) - 1) if low[i:i+2] in en_bg)
        if bg_hits >= max(1, (len(low) - 1) // 2):
            return True
    return False

def normalize_display_lines(lines):
    out = []
    for ln in lines:
        new_words = []
        for wd in ln.get("words", []):
            rec = decode_cyrillic_homoglyph_word(wd["text"])
            if rec:
                w2 = dict(wd)
                w2["text"] = rec
                new_words.append(w2)
            else:
                new_words.append(wd)
        ln2 = dict(ln)
        ln2["words"] = new_words
        ln2["text"] = " ".join(w["text"] for w in new_words)
        out.append(ln2)
    return out

def main():
    tools_dir = sys.argv[1]
    with open(sys.argv[2], "r", encoding="utf-8") as _f:
        items = json.load(_f)
    _init_scanner(tools_dir)

    global np, Image
    try:
        import numpy as np
        from PIL import Image
    except Exception as e:
        print(json.dumps({"error": str(e), "stats": {}, "issues": []}, ensure_ascii=False))
        sys.exit(0)

    ocr_map = run_winrt_ocr_batch(items)
    issues = []
    with_text_count = 0
    no_text_count = 0

    for it in items:
        sid = it["id"]
        p = it["path"]
        name = it.get("name", os.path.basename(p))
        low_name = name.lower()
        is_title_like = any(k in low_name for k in ("title", "logo", "credit", "license", "copyright", "legal", "boot", "splash", "intro", "start", "cover"))
        try:
            rgb = np.array(Image.open(p).convert("RGB"))
        except Exception:
            continue
        H, W = rgb.shape[:2]
        lum = luma_arr(rgb)
        rlum = rel_lum(rgb)
        rec = ocr_map.get(sid, {"ru_lines": [], "en_lines": [], "ja_lines": []})

        ru_lines = verify_lines(rec.get("ru_lines", []), lum)
        en_lines = verify_lines(rec.get("en_lines", []), lum)
        ja_lines = verify_lines(rec.get("ja_lines", []), lum)

        if not is_title_like:
            all_en_up = " ".join(ln["text"].upper() for ln in en_lines)
            if ("STORM" in all_en_up and "TEAM" in all_en_up) or (
                re.search(r"\b(19|20)\d{2}\b", all_en_up) and any(br in all_en_up for br in BRAND_CREDIT_TOKENS)
            ):
                is_title_like = True

        all_ru_words = [w for ln in ru_lines for w in ln["words"]]
        cyr_ru_words = [w for w in all_ru_words if re.search(r"[А-Яа-яЁё]", w["text"])]
        has_text = bool(ru_lines or ja_lines)
        real_en_leaks = []
        for ln in en_lines:
            for wd in ln["words"]:
                if any(box_overlap_frac(wd, rw) >= 0.25 for rw in cyr_ru_words):
                    continue
                if is_real_english_leak(wd["text"], ln["text"], is_title_like):
                    real_en_leaks.append((wd, ln["text"]))
                    has_text = True
        if not has_text:
            if any(is_real_word_text(w["text"]) for ln in en_lines for w in ln["words"]):
                has_text = True

        if not has_text:
            no_text_count += 1
            continue
        with_text_count += 1

        # 1. SMART-UNTRANSLATED-LATIN (exact OCR bbox, zero overlap with RU text)
        for wd, ltxt in real_en_leaks:
            issues.append({
                "screenshot_id": sid, "path": p, "code": "SMART-UNTRANSLATED-LATIN",
                "severity": "ERROR", "rule": "#2278",
                "message": f"Непереведенный английский текст на экране: '{wd['text']}' (строка: '{ltxt[:48]}').",
                "bbox_px": [wd["x"], wd["y"], wd["w"], wd["h"]],
                "auditor": "smart_ocr",
            })

        # 2. SMART-UNTRANSLATED-CJK
        for ln in ja_lines:
            jp_hits = re.findall(r"[\u3040-\u30FF\u4E00-\u9FFF]{2,}", ln["text"])
            if jp_hits:
                issues.append({
                    "screenshot_id": sid, "path": p, "code": "SMART-UNTRANSLATED-CJK",
                    "severity": "ERROR", "rule": "#2227",
                    "message": f"Непереведенный японский/CJK текст на экране: '{jp_hits[0]}'.",
                    "bbox_px": [ln["x"], ln["y"], ln["w"], ln["h"]],
                    "auditor": "smart_ocr",
                })

        norm_en_lines = normalize_display_lines(en_lines)
        if ru_lines:
            active_lines = list(ru_lines)
            for eln in norm_en_lines:
                non_ov_words = [
                    ew for ew in eln.get("words", [])
                    if not any(box_overlap_frac(ew, rw) >= 0.25 for rw in all_ru_words)
                ]
                if non_ov_words:
                    x0 = min(w["x"] for w in non_ov_words)
                    y0 = min(w["y"] for w in non_ov_words)
                    x1 = max(w["x"] + w["w"] for w in non_ov_words)
                    y1 = max(w["y"] + w["h"] for w in non_ov_words)
                    active_lines.append({
                        "text": " ".join(w["text"] for w in non_ov_words),
                        "x": x0, "y": y0, "w": max(1, x1 - x0), "h": max(1, y1 - y0),
                        "words": non_ov_words,
                    })
        else:
            active_lines = norm_en_lines
        all_words = [w for ln in active_lines for w in ln["words"]]

        # 3. SMART-TEXT-EDGE-CLIP
        for wd in all_words:
            if wd["w"] < 6 or wd["h"] < 5:
                continue
            side = None
            if wd["x"] == 0:
                side = "left"
            elif wd["x"] + wd["w"] >= W:
                side = "right"
            elif wd["y"] == 0:
                side = "top"
            elif wd["y"] + wd["h"] >= H:
                side = "bottom"
            if side is not None:
                if side == "left":
                    edge_vals, inner_bg = lum[wd["y"]:wd["y"]+wd["h"], 0], float(np.median(lum[wd["y"]:wd["y"]+wd["h"], min(W-1, 3)]))
                elif side == "right":
                    edge_vals, inner_bg = lum[wd["y"]:wd["y"]+wd["h"], W-1], float(np.median(lum[wd["y"]:wd["y"]+wd["h"], max(0, W-4)]))
                elif side == "top":
                    edge_vals, inner_bg = lum[0, wd["x"]:wd["x"]+wd["w"]], float(np.median(lum[min(H-1, 3), wd["x"]:wd["x"]+wd["w"]]))
                else:
                    edge_vals, inner_bg = lum[H-1, wd["x"]:wd["x"]+wd["w"]], float(np.median(lum[max(0, H-4), wd["x"]:wd["x"]+wd["w"]]))
                if edge_vals.size > 0 and float(np.max(np.abs(edge_vals - inner_bg))) > 65.0:
                    issues.append({
                        "screenshot_id": sid, "path": p, "code": "SMART-TEXT-EDGE-CLIP",
                        "severity": "ERROR", "rule": "#2245",
                        "message": f"Обрезка текста '{wd['text']}' у края экрана ({side}).",
                        "bbox_px": [wd["x"], wd["y"], wd["w"], wd["h"]],
                        "auditor": "smart_ocr",
                    })

        # 4. SMART-TEXT-LOW-CONTRAST
        for wd in all_words:
            if wd["w"] < 14 or wd["h"] < 7 or not is_real_word_text(wd["text"]):
                continue
            x0, y0 = max(0, wd["x"]), max(0, wd["y"])
            x1, y1 = min(W, wd["x"] + wd["w"]), min(H, wd["y"] + wd["h"])
            if x1 - x0 < 10 or y1 - y0 < 6:
                continue
            rx0, ry0 = max(0, x0 - 3), max(0, y0 - 3)
            rx1, ry1 = min(W, x1 + 3), min(H, y1 + 3)
            ring = rlum[ry0:ry1, rx0:rx1]
            mask = np.ones(ring.shape, dtype=bool)
            mask[(y0 - ry0):(y1 - ry0), (x0 - rx0):(x1 - rx0)] = False
            if not np.any(mask):
                continue
            bg_l = float(np.median(ring[mask]))
            inner = rlum[y0:y1, x0:x1]
            p05, p95 = float(np.percentile(inner, 5)), float(np.percentile(inner, 95))
            fg_l = p95 if abs(p95 - bg_l) >= abs(p05 - bg_l) else p05
            ratio = wcag_ratio(fg_l, bg_l)
            if ratio < 2.5:
                issues.append({
                    "screenshot_id": sid, "path": p, "code": "SMART-TEXT-LOW-CONTRAST",
                    "severity": "ERROR" if ratio < 1.9 else "WARNING", "rule": "#2248",
                    "message": f"Низкий контраст текста '{wd['text']}' к фону (WCAG {ratio:.2f}:1 < 2.5:1).",
                    "bbox_px": [x0, y0, x1 - x0, y1 - y0],
                    "auditor": "smart_ocr",
                })

        # 5. SMART-TEXT-BORDER-COLLISION
        for ln in active_lines:
            if ln["h"] < 6 or ln["h"] > 28 or ln["w"] < 16:
                continue
            x0, y0 = max(0, ln["x"]), max(0, ln["y"])
            x1, y1 = min(W, ln["x"] + ln["w"]), min(H, ln["y"] + ln["h"])
            bx0, bx1 = max(0, x0 - 12), min(W, x1 + 12)
            if bx1 - bx0 < 24:
                continue
            pad_strips = []
            if x0 - bx0 >= 3:
                pad_strips.append(lum[y0:y1, bx0:x0].ravel())
            if bx1 - x1 >= 3:
                pad_strips.append(lum[y0:y1, x1:bx1].ravel())
            if not pad_strips:
                continue
            inner_bg = float(np.median(np.concatenate(pad_strips)))
            for check_y, outer_y, side in ((y0 - 1, y0 - 4, "top"), (y1, y1 + 3, "bottom")):
                if check_y < 1 or check_y >= H - 1 or outer_y < 0 or outer_y >= H:
                    continue
                r_lum = luma_arr(rgb[check_y, bx0:bx1])
                outer_bg = float(np.median(lum[outer_y, bx0:bx1]))
                b_med = float(np.median(r_lum))
                if float(np.std(r_lum)) < 14.0 and abs(b_med - outer_bg) > 45.0 and abs(b_med - inner_bg) > 45.0:
                    adj_y = y0 if side == "top" else y1 - 1
                    adj_row = lum[adj_y, x0:x1]
                    if float(np.max(np.abs(adj_row - inner_bg))) > 65.0:
                        issues.append({
                            "screenshot_id": sid, "path": p, "code": "SMART-TEXT-BORDER-COLLISION",
                            "severity": "WARNING", "rule": "#2357",
                            "message": f"Текст '{ln['text'][:32]}' вплотную (0px) касается {side}-рамки окна.",
                            "bbox_px": [x0, y0, x1 - x0, y1 - y0],
                            "auditor": "smart_ocr",
                        })

        # 6. SMART-TEXT-TYPOGRAPHY
        for ln in active_lines:
            txt = ln["text"]
            if re.search(r"[А-Яа-яЁёA-Za-z]\s+:", txt):
                issues.append({
                    "screenshot_id": sid, "path": p, "code": "SMART-TEXT-TYPOGRAPHY",
                    "severity": "WARNING", "rule": "#3011",
                    "message": f"Лишний пробел перед двоеточием в кадре: '{txt[:40]}'.",
                    "bbox_px": [ln["x"], ln["y"], ln["w"], ln["h"]],
                    "auditor": "smart_ocr",
                })
            if any(d in txt for d in ("\u2014", "\u2013", "\u2012", "\u2015")):
                issues.append({
                    "screenshot_id": sid, "path": p, "code": "SMART-TEXT-TYPOGRAPHY",
                    "severity": "WARNING", "rule": "#2093",
                    "message": f"Запрещенное длинное тире на экране: '{txt[:40]}'.",
                    "bbox_px": [ln["x"], ln["y"], ln["w"], ln["h"]],
                    "auditor": "smart_ocr",
                })

        # 7. SMART-UNEVEN-LINE-RHYTHM
        if len(active_lines) >= 4:
            sorted_lns = sorted(active_lines, key=lambda l: l["y"])
            col_groups = []
            for ln in sorted_lns:
                placed = False
                for grp in col_groups:
                    if abs(ln["x"] - grp[0]["x"]) <= 8 and abs(ln["h"] - grp[0]["h"]) <= 6:
                        grp.append(ln)
                        placed = True
                        break
                if not placed:
                    col_groups.append([ln])
            for grp in col_groups:
                if len(grp) >= 4:
                    avg_h = sum(l["h"] for l in grp) / len(grp)
                    gaps = []
                    for i in range(len(grp) - 1):
                        g = grp[i + 1]["y"] - (grp[i]["y"] + grp[i]["h"])
                        if 0 <= g <= int(avg_h * 1.8):
                            gaps.append(g)
                    if len(gaps) >= 3 and (max(gaps) - min(gaps)) >= 4:
                        gy0 = grp[0]["y"]
                        gy1 = max(l["y"] + l["h"] for l in grp)
                        gx0 = min(l["x"] for l in grp)
                        gx1 = max(l["x"] + l["w"] for l in grp)
                        issues.append({
                            "screenshot_id": sid, "path": p, "code": "SMART-UNEVEN-LINE-RHYTHM",
                            "severity": "WARNING", "rule": "#2143",
                            "message": f"Неровный межстрочный интервал ({min(gaps)}px .. {max(gaps)}px) между {len(grp)} строками.",
                            "bbox_px": [gx0, gy0, max(1, gx1 - gx0), max(1, gy1 - gy0)],
                            "auditor": "smart_ocr",
                        })

        # 8. SMART-OPAQUE-PATCH-OVER-ART
        ref_p = it.get("orig_ref")
        if ref_p and os.path.isfile(ref_p):
            try:
                ref_rgb = np.array(Image.open(ref_p).convert("RGB"))
                if ref_rgb.shape == rgb.shape:
                    for ln in active_lines:
                        x0, y0 = max(0, ln["x"] - 2), max(0, ln["y"] - 2)
                        x1, y1 = min(W, ln["x"] + ln["w"] + 2), min(H, ln["y"] + ln["h"] + 2)
                        if x1 - x0 < 16 or y1 - y0 < 8:
                            continue
                        orig_patch = ref_rgb[y0:y1, x0:x1].astype(np.float32)
                        mod_patch = rgb[y0:y1, x0:x1].astype(np.float32)
                        orig_grad = float(np.mean(np.abs(np.diff(orig_patch, axis=1))))
                        mod_bg_mask = luma_arr(mod_patch) < float(np.percentile(luma_arr(mod_patch), 55))
                        if np.sum(mod_bg_mask) > 40:
                            mod_bg_std = float(np.std(mod_patch[mod_bg_mask]))
                            orig_bg_std = float(np.std(orig_patch[mod_bg_mask]))
                            if orig_grad > 22.0 and orig_bg_std > 28.0 and mod_bg_std < 3.5:
                                issues.append({
                                    "screenshot_id": sid, "path": p, "code": "SMART-OPAQUE-PATCH-OVER-ART",
                                    "severity": "WARNING", "rule": "#2451",
                                    "message": f"Однотонная непрозрачная заплатка под текстом '{ln['text'][:28]}' поверх фона 1G.",
                                    "bbox_px": [x0, y0, x1 - x0, y1 - y0],
                                    "auditor": "smart_ocr",
                                })
            except Exception:
                pass

    print(json.dumps({
        "stats": {"total": len(items), "with_text": with_text_count, "no_text": no_text_count, "issues": len(issues)},
        "issues": issues,
    }, ensure_ascii=False))

if __name__ == "__main__":
    main()
"##;

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn smart_ocr_utf8_file_output_and_cyrillic_homoglyph_regression() {
        assert!(SMART_VISUAL_OCR_SCRIPT.contains("WriteAllText($OutPath, $json, [System.Text.UTF8Encoding]::new($false))"));
        assert!(SMART_VISUAL_OCR_SCRIPT.contains("-LiteralPath $JsonPath"));
        assert!(SMART_VISUAL_OCR_SCRIPT.contains("WindowsPowerShell"));
        assert!(SMART_VISUAL_OCR_SCRIPT.contains(r#"re.sub(r"[^A-Za-z0-9_-]", "_""#));
        assert!(SMART_VISUAL_OCR_SCRIPT.contains("< 2.5:1"));
        assert!(SMART_VISUAL_OCR_SCRIPT.contains("scale = 4 if max(w, h) <= 400"));

        let td = std::env::temp_dir().join(format!("storm_smart_ocr_test_{}", std::process::id()));
        let _ = fs::create_dir_all(&td);
        let mod_path = td.join("smart_ocr_mod.py");
        fs::write(&mod_path, SMART_VISUAL_OCR_SCRIPT).expect("write smart_ocr_mod.py");

        let harness = format!(
            r#"
import importlib.util
spec = importlib.util.spec_from_file_location("smart_ocr_mod", r"{}")
m = importlib.util.module_from_spec(spec)
spec.loader.exec_module(m)
assert m.decode_cyrillic_homoglyph_word("nEPEBOn") == "ПЕРЕВОД", m.decode_cyrillic_homoglyph_word("nEPEBOn")
assert m.decode_cyrillic_homoglyph_word("rOPOn") == "ГОРОД"
assert m.decode_cyrillic_homoglyph_word("BblXOn") == "ВЫХОД"
assert m.decode_cyrillic_homoglyph_word("HAXMU") == "НАЖМИ"
for raw_tok, expected in [
    ("HA", "НА"),
    ("HE", "НЕ"),
    ("OH", "ОН"),
    ("3A", "ЗА"),
    ("TbI", "ТЫ"),
    ("DA", "ДА"),
    ("HET", "НЕТ"),
    ("KOn", "КОД"),
    ("XOn", "ХОД"),
    ("rOn", "ГОД"),
    ("Bbl", "ВЫ"),
    ("Mbl", "МЫ"),
]:
    got = m.decode_cyrillic_homoglyph_word(raw_tok)
    assert got == expected, f"{{raw_tok!r}} -> {{got!r}} != {{expected!r}}"
for tok, line in [
    ("nEPEBOn", "nEPEBOn STORM TEAM"),
    ("STORM", "nEPEBOn STORM TEAM"),
    ("TEAM", "nEPEBOn STORM TEAM"),
    ("KONAMI", "© KONAMI 1991"),
    ("START", "НАЖМИ START"),
    ("TM", "ТОЧКА ЛАГРАНЖА TM"),
    ("rOPOn", "rOPOn"),
    ("BblXOn", "BblXOn"),
    ("HAXMU", "HAXMU START"),
    ("HA", "HA ЭКРАНЕ"),
    ("HE", "HE ЗНАЮ"),
    ("OH", "OH ИДЕТ"),
    ("3A", "3A ГОРОД"),
    ("KOn", "KOn ДОСТУПА"),
    ("XOn", "XOn ИГРЫ"),
]:
    assert not m.is_real_english_leak(tok, line, False), f"False positive on {{tok!r}}"
    assert not m.is_real_english_leak(tok, line, True), f"False positive (title) on {{tok!r}}"
for tok, line in [
    ("PRESS", "PRESS START"),
    ("CONTINUE", "CONTINUE"),
    ("CONTlNUE", "CONTlNUE"),
    ("OPTIONS", "OPTIONS"),
    ("OPTlONS", "OPTlONS"),
    ("Opt1ons", "Opt1ons"),
    ("PAUSE", "PAUSE"),
    ("MENU", "MAIN MENU"),
    ("HP", "HP 100"),
    ("HP20", "HP20"),
    ("ATTACK", "ATTACK"),
    ("aTTACK", "aTTACK"),
    ("NEW", "NEW GAME"),
    ("YES", "YES / NO"),
    ("Settings", "Settings"),
]:
    assert m.is_real_english_leak(tok, line, False), f"Missed real English leak {{tok!r}}"
norm = m.normalize_display_lines([{{"text": "nEPEBOn STORM TEAM", "words": [{{"text": "nEPEBOn"}}, {{"text": "STORM"}}, {{"text": "TEAM"}}]}}])
assert norm[0]["text"] == "ПЕРЕВОД STORM TEAM", norm[0]["text"]
print("SMART_OCR_REGRESSION_OK")
"#,
            mod_path.display()
        );
        let out = std::process::Command::new("python")
            .env("PYTHONUTF8", "1")
            .arg("-c")
            .arg(&harness)
            .output()
            .expect("run python smart ocr harness");
        let _ = fs::remove_dir_all(&td);
        assert!(
            out.status.success(),
            "Python OCR regression failed:\nstdout={}\nstderr={}",
            String::from_utf8_lossy(&out.stdout),
            String::from_utf8_lossy(&out.stderr)
        );
        assert!(String::from_utf8_lossy(&out.stdout).contains("SMART_OCR_REGRESSION_OK"));
    }

    #[test]
    fn evaluate_standalone_gates_and_50d_clean_rom_achieves_q4_without_pending() {
        let mut session = AuditSession::default();
        session.game_title = "Test Game (RU)".to_string();
        session.is_standalone_file = true;
        session.build_path = Some("game.nes".to_string());
        session.coverage.audit_mode = "standalone_rom_deep".to_string();
        session.coverage.texts_extracted = 120;
        session.coverage.texts_audited = 120;
        session.coverage.textures_audited = 16;
        session.coverage.binary_checks_run = 3;
        session.coverage.live_screens_captured = 4;
        session.coverage.ocr_frames_with_text = 4;
        session.coverage.lqa_checks_run = 120;
        session.coverage.stages_completed = vec![
            "deconstruct".to_string(),
            "lqa_texts".to_string(),
            "live_boot".to_string(),
            "ocr_visual".to_string(),
            "binary_hygiene".to_string(),
        ];

        evaluate_standalone_gates_and_50d(&mut session);

        assert!(!session.gates.iter().any(|g| g.status == "PENDING"));
        assert_eq!(session.achieved_level, "Q4");
        assert_eq!(session.overall_score, 100.0);
        for gid in [
            "G-BINARY",
            "G-TEXT",
            "G-FONT",
            "G-LIVEBOOT",
            "G-PLAYTHROUGH",
            "G-TEXTURE",
            "G-LAYOUT",
            "G-ZERO-OCCLUSION",
            "G-BUGFIX-1G",
            "G-RULES",
        ] {
            let g = session.gates.iter().find(|x| x.id == gid).expect("gate present");
            assert_eq!(g.status, "PASS", "expected {gid} PASS");
        }
        for gid in ["G-PREVIEW", "G-EVIDENCE-INTEGRITY", "G-REGRESSION"] {
            let g = session.gates.iter().find(|x| x.id == gid).expect("gate present");
            assert_eq!(g.status, "N/A", "expected {gid} N/A");
        }
    }

    #[test]
    fn evaluate_standalone_gates_and_50d_error_fails_gate_and_prevents_q0_high_score() {
        let mut session = AuditSession::default();
        session.is_standalone_file = true;
        session.build_path = Some("broken.nes".to_string());
        session.coverage.audit_mode = "standalone_rom_deep".to_string();
        session.coverage.texts_extracted = 40;
        session.coverage.texts_audited = 40;
        session.coverage.binary_checks_run = 1;
        session.coverage.stages_completed = vec!["lqa_texts".to_string(), "binary_hygiene".to_string()];
        session.issues.push(AuditIssue {
            id: "err_1".to_string(),
            pin_number: 1,
            code: "LQA-MIXED-SCRIPT-HOMOGLYPH".to_string(),
            origin: IssueOrigin::Rule,
            severity: IssueSeverity::Error,
            confidence: 95,
            gate: "G-TEXT".to_string(),
            rule: Some("#2211".to_string()),
            category: "Текст".to_string(),
            where_loc: "bank0".to_string(),
            message: "Смешанный скрипт в слове".to_string(),
            recommendation: "Исправить".to_string(),
            screenshot_id: None,
            evidence_path: None,
            bbox: None,
            selected: true,
        });

        evaluate_standalone_gates_and_50d(&mut session);

        assert_eq!(session.achieved_level, "Q0");
        assert!(session.overall_score <= 65.0, "got {}", session.overall_score);
        let g_text = session.gates.iter().find(|x| x.id == "G-TEXT").expect("G-TEXT present");
        assert_eq!(g_text.status, "FAIL");
        assert_eq!(session.summary_gates_fail, 1);
    }

    #[tokio::test]
    async fn run_extracted_texts_lqa_catches_native_issues_without_external_tools() {
        let texts = vec![
            StudioTextEntry {
                id: "t1".to_string(),
                index: 1,
                source_file: "rom.nes".to_string(),
                location: "0x1000".to_string(),
                encoding: "UTF-8".to_string(),
                offset: Some(0x1000),
                max_bytes: Some(8),
                original: "Длинная строка превышающая восемь байт".to_string(),
                translation: String::new(),
                context: "NES".to_string(),
                status: "untranslated".to_string(),
                warnings: Vec::new(),
                byte_len: 0,
                pointer_offset: None,
                pointer_width: None,
                pointer_base: None,
                pointer_be: false,
                container_path: None,
                review_state: String::new(),
            },
            StudioTextEntry {
                id: "t2".to_string(),
                index: 2,
                source_file: "rom.nes".to_string(),
                location: "0x1100".to_string(),
                encoding: "UTF-8".to_string(),
                offset: Some(0x1100),
                max_bytes: None,
                original: "PRESS START".to_string(),
                translation: String::new(),
                context: "NES".to_string(),
                status: "untranslated".to_string(),
                warnings: Vec::new(),
                byte_len: 0,
                pointer_offset: None,
                pointer_width: None,
                pointer_base: None,
                pointer_be: false,
                container_path: None,
                review_state: String::new(),
            },
            StudioTextEntry {
                id: "t3".to_string(),
                index: 3,
                source_file: "rom.nes".to_string(),
                location: "0x1200".to_string(),
                encoding: "UTF-8".to_string(),
                offset: Some(0x1200),
                max_bytes: None,
                original: "Урон \u{2014} 10 и ПEPEВОД  ".to_string(),
                translation: String::new(),
                context: "NES".to_string(),
                status: "untranslated".to_string(),
                warnings: Vec::new(),
                byte_len: 0,
                pointer_offset: None,
                pointer_width: None,
                pointer_base: None,
                pointer_be: false,
                container_path: None,
                review_state: String::new(),
            },
        ];
        let cancel = Arc::new(AtomicBool::new(false));
        let (issues, audited) = run_extracted_texts_lqa(
            "python",
            "Z:\\nonexistent_tools_dir",
            "Test (RUS)",
            "NES",
            &texts,
            cancel,
            |_lvl, _msg| {},
        )
        .await;
        assert_eq!(audited, 3);
        assert!(issues.iter().any(|i| i.code == "LQA-BYTE-OVERFLOW"));
        assert!(issues.iter().any(|i| i.code == "LQA-UNTRANSLATED-UI-BANNER"));
        assert!(issues.iter().any(|i| i.code == "LQA-FORBIDDEN-DASH"));
        assert!(issues.iter().any(|i| i.code == "LQA-TRAILING-WHITESPACE"));
        assert!(issues.iter().any(|i| i.code == "LQA-MIXED-SCRIPT-HOMOGLYPH"));
        assert!(issues.iter().all(|i| i.gate == "G-TEXT"));
    }

    #[tokio::test]
    async fn run_extracted_texts_lqa_25_clean_entries_has_zero_schema_errors() {
        let phrases = [
            "Привет, путник! Добро пожаловать в город.",
            "Магазин открыт с рассвета до заката.",
            "Кузнец выковал прочный стальной клинок.",
            "Отряд отправился на поиски древнего артефакта.",
            "Лесной тропой можно дойти до старой башни.",
            "Хранитель архива передал запечатанный свиток.",
            "Пламя факела осветило каменный коридор.",
            "Воины приготовились к долгому походу.",
            "Целительница восстановила силы всех спутников.",
            "На перекрестке дорог стоит деревянный указатель.",
            "В сундуке лежит серебряный ключ от ворот.",
            "Тайный проход ведет в подземную библиотеку.",
            "Капитан корабля изучает морскую карту.",
            "Горный перевал занесен глубоким снегом.",
            "Мудрец поведал легенду о первом королевстве.",
            "Стража внимательно осматривает каждого гостя.",
            "Кристалл засиял мягким голубым светом.",
            "Среди руин слышен тихий шепот ветра.",
            "Торговец предложил редкое зелье выносливости.",
            "Герой открыл тяжелую дубовую дверь.",
            "На площади собрались жители со всей округи.",
            "Старый маяк снова указывает путь судам.",
            "Вечерний туман опустился на тихую долину.",
            "Посланец доставил важное письмо из столицы.",
            "Победа осталась за смелыми защитниками.",
        ];
        let texts: Vec<StudioTextEntry> = phrases
            .iter()
            .enumerate()
            .map(|(i, p)| StudioTextEntry {
                id: format!("clean_{:02}", i + 1),
                index: i + 1,
                source_file: "rom.nes".to_string(),
                location: format!("0x{:04X}", 0x2000 + i * 64),
                encoding: "UTF-8".to_string(),
                offset: Some((0x2000 + i * 64) as u64),
                max_bytes: None,
                original: (*p).to_string(),
                translation: String::new(),
                context: "DIALOGUE".to_string(),
                status: "untranslated".to_string(),
                warnings: Vec::new(),
                byte_len: 0,
                pointer_offset: None,
                pointer_width: None,
                pointer_base: None,
                pointer_be: false,
                container_path: None,
                review_state: String::new(),
            })
            .collect();

        let tools_dir = crate::models::detect_default_tools_dir();
        let py_exe = crate::models::detect_default_python_exe();
        let cancel = Arc::new(AtomicBool::new(false));
        let (issues, audited) = run_extracted_texts_lqa(
            &py_exe,
            &tools_dir,
            "Clean ROM (RU)",
            "NES",
            &texts,
            cancel,
            |_lvl, _msg| {},
        )
        .await;
        assert_eq!(audited, 25);
        assert!(
            !issues.iter().any(|i| i.code == "SCREEN_ROLE_MISSING" || i.code == "METRICS_MISSING"),
            "Unexpected schema errors: {:?}",
            issues
        );
    }

    #[test]
    fn tool_to_gate_routes_q16_linters_before_generic_linter() {
        assert_eq!(tool_to_gate_with_file("storm_zero_occlusion_linter", "zero_occlusion_report.json"), "G-ZERO-OCCLUSION");
        assert_eq!(tool_to_gate_with_file("storm_fidelity_lock_linter", "fidelity_lock_report.json"), "G-FIDELITY-LOCK");
        assert_eq!(tool_to_gate_with_file("storm_viewport_overflow_linter", "viewport_overflow_report.json"), "G-VIEWPORT-OVERFLOW");
        assert_eq!(tool_to_gate_with_file("storm_artist_parity_linter", "artist_parity_report.json"), "G-ARTIST-PARITY");
        assert_eq!(tool_to_gate_with_file("storm_q16_precision_linter", "q16_precision_report.json"), "G-CYRILLIC-METRICS");
        assert_eq!(tool_to_gate_with_file("storm_lqa_linter", "lqa_report.json"), "G-TEXT");
    }

    #[test]
    fn parse_auxiliary_report_handles_violations_code_and_hard_fail() {
        let json: Value = serde_json::from_str(r#"{
            "tool": "storm_viewport_overflow_linter",
            "violations": [
                {"code": "VP-OVERFLOW-01", "severity": "HARD_FAIL", "where": "menu.png", "message": "Text exceeds right edge"}
            ]
        }"#).expect("valid json");
        let mut seen = HashSet::new();
        let mut out = Vec::new();
        parse_auxiliary_report_json(&json, "viewport_overflow_report.json", &[], &HashMap::new(), &mut seen, &mut out);
        assert_eq!(out.len(), 1);
        assert_eq!(out[0].gate, "G-VIEWPORT-OVERFLOW");
        assert_eq!(out[0].code, "VP-OVERFLOW-01");
        assert_eq!(out[0].severity, IssueSeverity::Error);
    }
}
