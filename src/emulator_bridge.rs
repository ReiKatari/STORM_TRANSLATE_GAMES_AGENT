use std::path::{Path, PathBuf};
use std::process::Stdio;
use std::sync::atomic::{AtomicBool, Ordering};
use std::sync::Arc;
use std::time::{Duration, Instant};

use crate::models::{clean_windows_path, strip_unc_prefix};
use crate::qa_runner::{
    assign_pid_to_kill_on_close_job, kill_process_tree, BELOW_NORMAL_PRIORITY_CLASS,
    CREATE_NO_WINDOW,
};

fn retroarch_candidate_dirs() -> Vec<PathBuf> {
    let mut dirs = Vec::new();
    if let Ok(home) = std::env::var("RETROARCH_HOME") {
        if !home.trim().is_empty() {
            dirs.push(PathBuf::from(home));
        }
    }
    if let Some(path_var) = std::env::var_os("PATH") {
        for d in std::env::split_paths(&path_var) {
            if d.join("retroarch.exe").is_file() {
                dirs.push(d);
            }
        }
    }
    for env_k in ["LOCALAPPDATA", "APPDATA"] {
        if let Ok(base) = std::env::var(env_k) {
            dirs.push(PathBuf::from(&base).join("RetroArch"));
            dirs.push(PathBuf::from(&base).join("STORM RETROARCH"));
        }
    }
    for legacy in [
        r"C:\RetroArch-Win64",
        r"N:\STORM RETROARCH",
        r"N:\RetroArch",
        r"F:\STORM RETROARCH",
    ] {
        dirs.push(PathBuf::from(legacy));
    }
    dirs
}

pub fn detect_retroarch() -> Option<(PathBuf, PathBuf)> {
    for dir in retroarch_candidate_dirs() {
        let exe = dir.join("retroarch.exe");
        let cores = dir.join("cores");
        if exe.is_file() && cores.is_dir() {
            return Some((exe, cores));
        }
    }
    None
}

pub fn pick_core_for_platform(cores_dir: &Path, platform: &str) -> Option<PathBuf> {
    let profile = crate::platforms::profile_for_platform(platform);
    for dll in profile.cores {
        let candidate = cores_dir.join(dll);
        if candidate.is_file() {
            return Some(candidate);
        }
    }
    let p = platform.to_ascii_lowercase();
    let prefs: &[&str] = if p.contains("snes") || p.contains("super nintendo") || p.contains("super famicom") {
        &["snes9x_libretro.dll"]
    } else if p.contains("32x") {
        &["picodrive_libretro.dll"]
    } else if p.contains("sega cd") || p.contains("mega-cd") {
        &["genesis_plus_gx_libretro.dll", "picodrive_libretro.dll"]
    } else if p.contains("genesis") || p.contains("mega drive") || p.contains("master system") || p.contains("game gear") {
        &["genesis_plus_gx_libretro.dll", "picodrive_libretro.dll"]
    } else if p == "nes" || p.contains("famicom") || p.contains("nintendo entertainment system") {
        &["fceumm_libretro.dll", "rustynes_libretro.dll"]
    } else if p.contains("game boy advance") || p == "gba" {
        &["mgba_libretro.dll"]
    } else if p.contains("gbc") || p.contains("game boy") {
        &["gambatte_libretro.dll", "mgba_libretro.dll"]
    } else if p.contains("dsi") || p.contains("nintendo ds") || p == "nds" {
        &["melondsds_libretro.dll"]
    } else if p.contains("supergrafx") {
        &["mednafen_supergrafx_libretro.dll"]
    } else if p.contains("pce") || p.contains("turbografx") || p.contains("pc engine") {
        &["mednafen_pce_fast_libretro.dll"]
    } else if p.contains("pc-fx") || p.contains("pcfx") {
        &["mednafen_pcfx_libretro.dll"]
    } else if p.contains("ps1") || p.contains("psx") || p == "playstation" {
        &["swanstation_libretro.dll", "mednafen_psx_hw_libretro.dll", "mednafen_psx_libretro.dll", "pcsx_rearmed_libretro.dll"]
    } else if p.contains("ps2") || p.contains("playstation 2") {
        &["pcsx2_libretro.dll", "lrps2_libretro.dll"]
    } else if p.contains("psp") || p.contains("playstation portable") {
        &["ppsspp_libretro.dll"]
    } else if p.contains("n64") || p.contains("nintendo 64") || p.contains("aleck 64") {
        &["mupen64plus_next_libretro.dll", "parallel_n64_libretro.dll"]
    } else if p.contains("3ds") {
        &["citra_libretro.dll", "azahar_libretro.dll"]
    } else if p.contains("gamecube") || p.contains("wii") {
        &["dolphin_libretro.dll"]
    } else if p.contains("msx") || p.contains("coleco") {
        &["bluemsx_libretro.dll", "fmsx_libretro.dll"]
    } else if p.contains("saturn") {
        &["mednafen_saturn_libretro.dll", "ymir_libretro.dll"]
    } else if p.contains("dreamcast") || p.contains("naomi") || p.contains("atomiswave") {
        &["flycast_libretro.dll"]
    } else if p.contains("model 3") {
        &["supermodel_libretro.dll"]
    } else if p.contains("neo geo cd") {
        &["neocd_libretro.dll"]
    } else if p.contains("wonderswan") {
        &["mednafen_wswan_libretro.dll"]
    } else if p.contains("neo geo pocket") || p.contains("ngp") || p.contains("ngc") {
        &["mednafen_ngp_libretro.dll"]
    } else if p.contains("pokemon mini") {
        &["pokemini_libretro.dll"]
    } else if p.contains("3do") {
        &["opera_libretro.dll"]
    } else if p.contains("dos") {
        &["dosbox_pure_libretro.dll"]
    } else if p.contains("spectrum") {
        &["fuse_libretro.dll"]
    } else if p.contains("virtual boy") {
        &["mednafen_vb_libretro.dll"]
    } else if p.contains("atari lynx") {
        &["handy_libretro.dll"]
    } else if p.contains("atari jaguar") {
        &["virtualjaguar_libretro.dll"]
    } else if p.contains("atari") {
        &["stella_libretro.dll", "prosystem_libretro.dll", "atari800_libretro.dll"]
    } else if p.contains("arcade") || p.contains("mame") || p.contains("fbneo") {
        &["fbneo_libretro.dll", "mame_libretro.dll"]
    } else {
        return None;
    };

    for dll in prefs {
        let candidate = cores_dir.join(dll);
        if candidate.is_file() {
            return Some(candidate);
        }
    }
    None
}

/// Find the best RetroArch+core pair across all installed locations.
pub fn find_retroarch_for_platform(platform: &str) -> Option<(PathBuf, PathBuf)> {
    for dir in retroarch_candidate_dirs() {
        let exe = dir.join("retroarch.exe");
        let cores = dir.join("cores");
        if exe.is_file() && cores.is_dir() {
            if let Some(core) = pick_core_for_platform(&cores, platform) {
                return Some((exe, core));
            }
        }
    }
    None
}

/// Returns true if the Libretro core is a 2D software core supported by the headless host.
pub fn is_software_libretro_core(core_path: &Path) -> bool {
    crate::libretro_host::is_software_libretro_core(core_path)
}

fn clear_dir_pngs(dir: &Path) {
    if let Ok(rd) = std::fs::read_dir(dir) {
        for entry in rd.flatten() {
            let p = entry.path();
            if p.is_file()
                && p.extension()
                    .and_then(|e| e.to_str())
                    .map(|e| e.eq_ignore_ascii_case("png"))
                    .unwrap_or(false)
            {
                let _ = std::fs::remove_file(p);
            }
        }
    }
}

fn collect_sorted_pngs(dir: &Path) -> Vec<PathBuf> {
    let mut out = Vec::new();
    if let Ok(rd) = std::fs::read_dir(dir) {
        for entry in rd.flatten() {
            let p = entry.path();
            if p.is_file()
                && p.extension()
                    .and_then(|e| e.to_str())
                    .map(|e| e.eq_ignore_ascii_case("png"))
                    .unwrap_or(false)
                && std::fs::metadata(&p).map(|m| m.len() > 256).unwrap_or(false)
            {
                out.push(p);
            }
        }
    }
    out.sort();
    out
}

fn run_headless_libretro_worker(
    rom_path: &Path,
    core_path: &Path,
    out_dir: &Path,
    cancel: &Arc<AtomicBool>,
) -> Result<Vec<PathBuf>, String> {
    let exe_self = std::env::current_exe()
        .map_err(|e| format!("Не удалось определить путь текущего процесса: {e}"))?;
    clear_dir_pngs(out_dir);

    let clean_rom = strip_unc_prefix(&rom_path.to_string_lossy());
    let clean_core = strip_unc_prefix(&core_path.to_string_lossy());
    let clean_out = strip_unc_prefix(&out_dir.to_string_lossy());

    let mut cmd = std::process::Command::new(&exe_self);
    cmd.arg("--cli-libretro-sweep")
        .arg(&clean_rom)
        .arg(&clean_core)
        .arg(&clean_out)
        .env("SDL_AUDIODRIVER", "dummy")
        .env("AUDIODEV", "null")
        .env("ALSOFT_DRIVERS", "null")
        .env("PULSE_SERVER", "none")
        .env("STORM_QA_HIDDEN", "1")
        .env("STORM_QA_SILENT_BG", "1")
        .env("STORM_TEST_HEADLESS", "1")
        .stdin(Stdio::null())
        .stdout(Stdio::null())
        .stderr(Stdio::null());

    #[cfg(target_os = "windows")]
    {
        use std::os::windows::process::CommandExt;
        cmd.creation_flags(CREATE_NO_WINDOW | BELOW_NORMAL_PRIORITY_CLASS);
    }

    let start = Instant::now();
    let mut child = cmd
        .spawn()
        .map_err(|e| format!("Не удалось запустить фоновый Libretro worker: {e}"))?;
    let pid = child.id();
    assign_pid_to_kill_on_close_job(pid);

    let timeout = Duration::from_secs(25);
    loop {
        match child.try_wait() {
            Ok(Some(_)) => break,
            Ok(None) => {
                if cancel.load(Ordering::Relaxed) {
                    kill_process_tree(pid);
                    let _ = child.kill();
                    let _ = child.wait();
                    return Err("Захват отменен пользователем.".to_string());
                }
                if start.elapsed() >= timeout {
                    kill_process_tree(pid);
                    let _ = child.kill();
                    let _ = child.wait();
                    return Err(format!(
                        "Таймаут фонового Libretro worker ({}s).",
                        timeout.as_secs()
                    ));
                }
                std::thread::sleep(Duration::from_millis(100));
            }
            Err(e) => return Err(format!("Ошибка ожидания Libretro worker: {e}")),
        }
    }

    Ok(collect_sorted_pngs(out_dir))
}

/// Silently captures real screenshots of a standalone ROM via isolated Libretro sweep
/// (for 2D software cores) or RetroArch headless flags as fallback.
/// Strictly runs hidden (CREATE_NO_WINDOW | BELOW_NORMAL_PRIORITY_CLASS), zero audio.
pub fn capture_standalone_rom_frames(
    rom_path: &Path,
    platform: &str,
    out_dir: &Path,
    cancel: Arc<AtomicBool>,
) -> (Vec<PathBuf>, Vec<String>) {
    let mut logs = Vec::new();
    let mut captured = Vec::new();

    if !rom_path.is_file() {
        return (captured, logs);
    }
    let Some((exe, core)) = find_retroarch_for_platform(platform) else {
        logs.push(format!("RetroArch ядро для платформы '{platform}' не найдено - захват кадров пропущен."));
        return (captured, logs);
    };

    if std::fs::create_dir_all(out_dir).is_err() {
        return (captured, logs);
    }

    if is_software_libretro_core(&core) && !cancel.load(Ordering::Relaxed) {
        match run_headless_libretro_worker(rom_path, &core, out_dir, &cancel) {
            Ok(sweep_caps) if sweep_caps.len() >= 2 => {
                let core_name = core.file_name().unwrap_or_default().to_string_lossy();
                logs.push(format!(
                    "Автономный Libretro sweep ({core_name}): захвачено {} уникальных экранов (заставка, меню, диалоги/геймплей).",
                    sweep_caps.len()
                ));
                return (sweep_caps, logs);
            }
            Ok(sweep_caps) => {
                logs.push(format!(
                    "Автономный Libretro sweep вернул {} кадр(ов) - переход на тихий захват RetroArch.",
                    sweep_caps.len()
                ));
                clear_dir_pngs(out_dir);
            }
            Err(err) => {
                logs.push(format!(
                    "Автономный Libretro sweep пропущен ({err}) - переход на тихий захват RetroArch."
                ));
                clear_dir_pngs(out_dir);
            }
        }
    }

    let silent_cfg = out_dir.join("silent_capture.cfg");
    let cfg_body = concat!(
        "audio_enable = \"false\"\n",
        "audio_mute_enable = \"true\"\n",
        "audio_driver = \"null\"\n",
        "video_fullscreen = \"false\"\n",
        "video_windowed_fullscreen = \"false\"\n",
        "video_driver = \"gl\"\n",
        "pause_nonactive = \"false\"\n",
        "config_save_on_exit = \"false\"\n",
        "savestate_auto_save = \"false\"\n",
        "savestate_auto_load = \"false\"\n",
        "video_message_enable = \"false\"\n",
        "notification_show_autoconfig = \"false\"\n",
        "notification_show_cheats_applied = \"false\"\n",
        "notification_show_remap_load = \"false\"\n",
        "notification_show_config_override_load = \"false\"\n",
        "stdin_cmd_enable = \"false\"\n",
        "rgui_show_start_screen = \"false\"\n",
        "menu_show_load_core = \"false\"\n",
    );
    let _ = std::fs::write(&silent_cfg, cfg_body);

    let frames = [(180u32, "01_boot_frame.png"), (420u32, "02_title_frame.png")];
    let mut kept_frames: Vec<(Vec<u8>, u32, u32)> = Vec::new();
    for (frame_num, fname) in frames {
        if cancel.load(Ordering::Relaxed) {
            break;
        }
        let out_png = out_dir.join(fname);
        let _ = std::fs::remove_file(&out_png);

        let mut cmd = std::process::Command::new(&exe);
        let clean_rom = strip_unc_prefix(&rom_path.to_string_lossy());
        cmd.arg("-L")
            .arg(&core)
            .arg(&clean_rom)
            .arg("--appendconfig")
            .arg(&silent_cfg)
            .arg(format!("--max-frames={frame_num}"))
            .arg("--max-frames-ss")
            .arg(format!("--max-frames-ss-path={}", strip_unc_prefix(&out_png.to_string_lossy())))
            .env("SDL_AUDIODRIVER", "dummy")
            .env("AUDIODEV", "null")
            .env("ALSOFT_DRIVERS", "null")
            .env("PULSE_SERVER", "none")
            .env("STORM_QA_HIDDEN", "1")
            .env("STORM_QA_SILENT_BG", "1")
            .env("STORM_TEST_HEADLESS", "1")
            .stdin(Stdio::null())
            .stdout(Stdio::null())
            .stderr(Stdio::null());

        #[cfg(target_os = "windows")]
        {
            use std::os::windows::process::CommandExt;
            cmd.creation_flags(CREATE_NO_WINDOW | BELOW_NORMAL_PRIORITY_CLASS);
        }

        let start = Instant::now();
        let Ok(mut child) = cmd.spawn() else {
            logs.push("Не удалось запустить RetroArch для захвата кадра.".to_string());
            break;
        };
        let pid = child.id();
        assign_pid_to_kill_on_close_job(pid);
        let timeout = Duration::from_secs(16);
        loop {
            match child.try_wait() {
                Ok(Some(_)) => break,
                Ok(None) => {
                    if cancel.load(Ordering::Relaxed) || start.elapsed() >= timeout {
                        kill_process_tree(pid);
                        let _ = child.kill();
                        let _ = child.wait();
                        logs.push(format!("Таймаут фонового захвата кадра {frame_num} ({}s).", timeout.as_secs()));
                        break;
                    }
                    std::thread::sleep(Duration::from_millis(120));
                }
                Err(_) => break,
            }
        }
        if out_png.is_file() && std::fs::metadata(&out_png).map(|m| m.len() > 256).unwrap_or(false) {
            let mut is_dup = false;
            if let Ok(img) = image::open(&out_png) {
                let rgb = img.to_rgb8();
                let w = rgb.width();
                let h = rgb.height();
                let raw = rgb.into_raw();
                for (prev_raw, pw, ph) in &kept_frames {
                    if crate::libretro_host::downsample_mean_abs_diff(&raw, w, h, prev_raw, *pw, *ph)
                        <= 2.5
                    {
                        is_dup = true;
                        break;
                    }
                }
                if is_dup {
                    let _ = std::fs::remove_file(&out_png);
                    logs.push(format!(
                        "Дубликат кадра {fname} удален (идентичен предыдущему кадру)."
                    ));
                } else {
                    kept_frames.push((raw, w, h));
                    captured.push(out_png);
                }
            } else {
                captured.push(out_png);
            }
        }
    }

    if !captured.is_empty() {
        logs.push(format!(
            "Тихий захват RetroArch ({}): получено {} реальных кадров игры.",
            core.file_name().unwrap_or_default().to_string_lossy(),
            captured.len()
        ));
    }
    (captured, logs)
}

pub fn launch_for_interactive_test(path: &Path, platform: &str) -> Result<String, String> {
    if !path.exists() {
        return Err(format!("Путь не найден: {}", clean_windows_path(path)));
    }
    let clean = strip_unc_prefix(&path.to_string_lossy());
    if path.is_file() {
        let ext = path
            .extension()
            .and_then(|e| e.to_str())
            .unwrap_or("")
            .to_ascii_lowercase();
        if matches!(ext.as_str(), "exe" | "bat" | "cmd") {
            let cwd = path.parent().unwrap_or(Path::new("."));
            std::process::Command::new(path)
                .current_dir(cwd)
                .spawn()
                .map_err(|e| format!("Не удалось запустить: {e}"))?;
            return Ok(format!("Запущено: {clean}"));
        }
        if let Some((exe, core)) = find_retroarch_for_platform(platform) {
            std::process::Command::new(&exe)
                .arg("-L")
                .arg(&core)
                .arg(path)
                .spawn()
                .map_err(|e| format!("Не удалось запустить RetroArch: {e}"))?;
            return Ok(format!(
                "Запущено в RetroArch ({}): {}",
                core.file_name().unwrap_or_default().to_string_lossy(),
                path.file_name().unwrap_or_default().to_string_lossy()
            ));
        }
    } else if path.is_dir() {
        if let Ok(rd) = std::fs::read_dir(path) {
            for e in rd.flatten() {
                let p = e.path();
                if p.is_file() {
                    let ext = p.extension().and_then(|x| x.to_str()).unwrap_or("").to_ascii_lowercase();
                    if ext == "exe" || ext == "bat" {
                        std::process::Command::new(&p)
                            .current_dir(path)
                            .spawn()
                            .map_err(|err| format!("Не удалось запустить: {err}"))?;
                        return Ok(format!("Запущено: {}", p.file_name().unwrap_or_default().to_string_lossy()));
                    }
                }
            }
        }
    }
    let open_target = if path.is_file() {
        path.parent().unwrap_or(path)
    } else {
        path
    };
    let _ = open::that(open_target);
    Ok(format!(
        "Для платформы '{platform}' эмулятор не найден - открыта папка: {}",
        clean_windows_path(open_target)
    ))
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn maps_platforms_to_cores_properly() {
        let tmp = std::env::temp_dir().join(format!("storm_cores_test_{}", std::process::id()));
        let _ = std::fs::create_dir_all(&tmp);
        std::fs::write(tmp.join("fceumm_libretro.dll"), b"").unwrap();
        std::fs::write(tmp.join("snes9x_libretro.dll"), b"").unwrap();
        std::fs::write(tmp.join("genesis_plus_gx_libretro.dll"), b"").unwrap();

        assert!(pick_core_for_platform(&tmp, "NES").unwrap().ends_with("fceumm_libretro.dll"));
        assert!(pick_core_for_platform(&tmp, "SNES").unwrap().ends_with("snes9x_libretro.dll"));
        assert!(pick_core_for_platform(&tmp, "Sega Genesis").unwrap().ends_with("genesis_plus_gx_libretro.dll"));
        assert!(pick_core_for_platform(&tmp, "PS5").is_none());
        let _ = std::fs::remove_dir_all(&tmp);
    }
}
