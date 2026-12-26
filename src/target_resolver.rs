use std::collections::{HashMap, HashSet};
use std::fs;
use std::path::{Path, PathBuf};

use sha2::{Digest, Sha256};

use crate::models::{clean_windows_path, BatchEntry, LibraryGameItem, CURRENT_RULES_VERSION};
use crate::storage::read_text_bom_safe;

pub const ROM_EXTENSIONS: &[&str] = &[
    // Nintendo & classic consoles
    "nes", "unf", "fds", "qd", "sfc", "smc", "fig", "swc", "st", "z64", "n64", "v64", "ndd",
    "gcm", "rvz", "wia", "wbfs", "dol", "wud", "wux", "rpx",
    // Sega
    "bin", "gen", "md", "smd", "32x", "sms", "gg", "sg", "sc",
    // Handhelds
    "gb", "gbc", "gba", "nds", "dsi", "3ds", "cci", "cia", "cxi", "bcxi",
    "nsp", "nsz", "xci", "xcz", "nro", "nso",
    "ws", "wsc", "ngp", "ngc", "vb", "vboy", "min", "lnx", "sv",
    // Atari, Coleco, Intellivision, Vectrex, Odyssey, Channel F
    "a26", "a52", "a78", "j64", "jag", "atr", "xfd", "cas", "col", "int", "itv", "vec", "o2", "chf",
    // Sony / NEC / Discs / Xbox / Zeebo
    "chd", "iso", "cue", "pce", "sgx", "ccd", "pbp", "cso", "vpk", "pkg", "sfo", "cdi", "gdi",
    "xbe", "xex", "xiso", "mif", "pakz", "bar",
    // Personal Computers (C64, Amiga, ZX, Amstrad, MSX, PC-88/98, X68000, Apple II, Soviet PCs)
    "d64", "t64", "prg", "crt", "g64", "adf", "dms", "hdf", "lha",
    "tap", "tzx", "sna", "z80", "trd", "scl", "cdt", "cpr", "dsk",
    "rom", "mx1", "mx2", "d88", "fdi", "hdi", "nhd", "dim", "xdf",
    "woz", "2mg", "do", "po", "bk", "b10", "rk", "rka", "rkm", "rko", "rks",
    // Calculators
    "82p", "83p", "8xp", "85p", "86p", "89z", "92p", "tns", "g1a", "g3a",
    // Mobile, Smart TV, Wearable, Web & Fantasy consoles
    "apk", "aab", "ipa", "jar", "jad", "sis", "sisx", "prc", "wgt", "tpk", "ipk", "pbw", "xap",
    "swf", "dcr", "dxr", "wasm", "p8", "tic", "love", "sb3", "xp3", "qsp", "bor", "t3", "ulx",
    // PC executables, MS-DOS, archives, textures & structured containers
    "exe", "dll", "elf", "bat", "com", "zip", "dosz", "7z", "rar", "tar", "gz", "xz",
    "ovr", "ovl", "dax", "gff", "bsa", "rsc", "wad", "grp", "pak", "tre", "xld", "mix", "res", "rtx",
    "z3", "z4", "z5", "z6", "z8", "tim", "tm2", "msbt", "sarc", "szs",
    "wilay", "bclim", "ldb", "lmu", "fnt", "fon", "pcx", "lbm", "bbm", "psx", "dat",
    "locres", "pck", "asar", "arsc",
];

pub const IMAGE_EXTENSIONS: &[&str] = &["png", "jpg", "jpeg", "bmp"];

#[derive(Debug, Clone)]
pub struct DiscoveredImage {
    pub id: String,
    pub filename: String,
    pub source_kind: String,
    pub path: PathBuf,
    pub orig_ref: Option<PathBuf>,
}

#[derive(Debug, Clone)]
pub struct ResolvedTarget {
    pub dropped_input: Vec<String>,
    pub game_dir: PathBuf,
    pub game_title: String,
    pub platform: String,
    pub build_path: Option<PathBuf>,
    pub build_sha256: Option<String>,
    pub has_qa: bool,
    pub has_glossary: bool,
    pub is_standalone_file: bool,
    pub is_screenshot_only: bool,
    pub explicit_screenshots: Vec<PathBuf>,
    pub batch_queue: Vec<BatchEntry>,
}

pub fn has_ext(path: &Path, exts: &[&str]) -> bool {
    path.extension()
        .and_then(|e| e.to_str())
        .map(|e| exts.iter().any(|x| x.eq_ignore_ascii_case(e)))
        .unwrap_or(false)
}

pub fn find_batch_archive_or_rom_files(dir: &Path) -> Vec<PathBuf> {
    if !dir.is_dir() || is_game_project_dir(dir) {
        return Vec::new();
    }
    let Ok(rd) = fs::read_dir(dir) else {
        return Vec::new();
    };
    let mut files = Vec::new();
    let mut has_exe_or_com = false;
    let mut has_dat_or_cfg = false;
    for entry in rd.flatten() {
        let p = entry.path();
        if !p.is_file() {
            continue;
        }
        let ext = p.extension().and_then(|e| e.to_str()).unwrap_or("").to_ascii_lowercase();
        if matches!(ext.as_str(), "exe" | "com") {
            has_exe_or_com = true;
        }
        if matches!(ext.as_str(), "dat" | "cfg" | "ini" | "ovr" | "ovl") {
            has_dat_or_cfg = true;
        }
        if matches!(
            ext.as_str(),
            "zip" | "dosz" | "7z" | "rar" | "nes" | "unf" | "fds" | "sfc" | "smc" | "gb" | "gbc"
                | "gba" | "nds" | "dsi" | "3ds" | "cia" | "md" | "gen" | "smd" | "32x" | "sms"
                | "gg" | "pce" | "sgx" | "n64" | "z64" | "v64" | "iso" | "chd" | "rvz" | "wbfs"
                | "nsp" | "nsz" | "xci" | "xcz" | "cso" | "pbp" | "cdi" | "gdi" | "ws" | "wsc"
                | "ngp" | "ngc" | "a26" | "a52" | "a78" | "j64" | "jag" | "lnx" | "d64" | "tap"
                | "tzx" | "adf"
        ) {
            files.push(p);
        }
    }
    if has_exe_or_com && has_dat_or_cfg {
        return Vec::new();
    }
    files.sort();
    if files.len() >= 2 { files } else { Vec::new() }
}

pub fn collect_batch_targets(paths: &[PathBuf]) -> Vec<PathBuf> {
    if paths.is_empty() {
        return Vec::new();
    }
    if paths.len() > 1 {
        let valid: Vec<PathBuf> = paths
            .iter()
            .filter(|p| p.is_dir() || (p.is_file() && !is_image_file(p)))
            .cloned()
            .collect();
        if !valid.is_empty() {
            return valid;
        }
    }
    let first = &paths[0];
    if first.is_dir() && !is_game_project_dir(first) {
        let batch_files = find_batch_archive_or_rom_files(first);
        if batch_files.len() >= 2 {
            return batch_files;
        }
        let subdirs = find_batch_subdirs(first);
        if subdirs.len() >= 2 {
            return subdirs;
        }
    }
    vec![first.clone()]
}

fn empty_batch_entry(p: &Path, status: &str) -> BatchEntry {
    let build = if p.is_file() { Some(p) } else { None };
    BatchEntry {
        name: clean_title_from_path(p),
        path: clean_windows_path(p),
        platform: detect_platform(p, build),
        status: status.to_string(),
        level: None,
        score: None,
        issues_count: 0,
        category: String::new(),
        engine: String::new(),
        cpu: String::new(),
        endianness: String::new(),
        format_or_mapper: String::new(),
        compression: Vec::new(),
        packers: Vec::new(),
        encodings: Vec::new(),
        file_size_human: String::new(),
        texts_count: None,
        textures_count: None,
        containers_summary: String::new(),
        notes: String::new(),
        dossier: None,
    }
}

pub fn is_image_file(path: &Path) -> bool {
    path.is_file() && has_ext(path, IMAGE_EXTENSIONS)
}

pub fn is_rom_or_build(path: &Path) -> bool {
    path.is_file() && has_ext(path, ROM_EXTENSIONS)
}

pub fn is_game_project_dir(dir: &Path) -> bool {
    if !dir.is_dir() || dir.parent().is_none() {
        return false;
    }
    let name_low = dir
        .file_name()
        .and_then(|n| n.to_str())
        .unwrap_or("")
        .to_ascii_lowercase();
    if matches!(
        name_low.as_str(),
        "downloads" | "desktop" | "documents" | "temp" | "tmp" | "users" | "appdata" | "local" | "roaming"
    ) {
        return false;
    }
    if dir.join("GLOSSARY.json").is_file() || dir.join("GLOSSARY.md").is_file() {
        return true;
    }
    let qa = dir.join("qa");
    if qa.is_dir()
        && (qa.join("metrics.json").is_file()
            || qa.join("layout_spec.json").is_file()
            || qa.join("logo_registry.json").is_file()
            || qa.join("emulator.json").is_file()
            || qa.join("reports").join("quality_report.json").is_file())
    {
        return true;
    }
    false
}

fn dir_has_direct_build(dir: &Path) -> bool {
    let Ok(rd) = fs::read_dir(dir) else {
        return false;
    };
    for entry in rd.flatten() {
        let p = entry.path();
        if is_rom_or_build(&p) {
            return true;
        }
    }
    false
}

fn find_parent_project(start: &Path) -> Option<PathBuf> {
    let mut cur = if start.is_dir() {
        Some(start)
    } else {
        start.parent()
    };
    for _ in 0..3 {
        let Some(d) = cur else { break };
        if is_game_project_dir(d) {
            return Some(d.to_path_buf());
        }
        cur = d.parent();
    }
    None
}

pub fn find_primary_build(game_dir: &Path) -> Option<PathBuf> {
    let candidates = [game_dir.join("release"), game_dir.join("build"), game_dir.to_path_buf()];
    let mut found: Vec<PathBuf> = Vec::new();
    for dir in &candidates {
        if !dir.is_dir() {
            continue;
        }
        if let Ok(rd) = fs::read_dir(dir) {
            for e in rd.flatten() {
                let p = e.path();
                if !is_rom_or_build(&p) {
                    continue;
                }
                let lower = p
                    .file_name()
                    .and_then(|n| n.to_str())
                    .unwrap_or("")
                    .to_ascii_lowercase();
                if lower.contains("1g+1m") || lower.contains("rus") || lower.contains("localized") {
                    return Some(p);
                }
                if !lower.contains("orig")
                    && !has_ext(&p, &["zip", "dosz", "7z", "rar", "dll", "dat", "txt", "log", "json", "ini", "cfg"])
                {
                    found.push(p);
                }
            }
        }
    }
    found.into_iter().next()
}

pub fn sha256_file_if_reasonable(path: &Path) -> Option<String> {
    use std::io::Read;
    let meta = fs::metadata(path).ok()?;
    let mut f = fs::File::open(path).ok()?;
    let mut hasher = Sha256::new();
    let mut buf = vec![0u8; 1024 * 1024];
    if meta.len() > 512 * 1024 * 1024 {
        // For multi-gigabyte disc images, hash first 4 MB + size marker
        let mut hashed = 0usize;
        while hashed < 4 * 1024 * 1024 {
            let n = f.read(&mut buf).ok()?;
            if n == 0 {
                break;
            }
            hasher.update(&buf[..n]);
            hashed += n;
        }
        hasher.update(meta.len().to_le_bytes());
        return Some(format!("{:x}", hasher.finalize()));
    }
    loop {
        let n = f.read(&mut buf).ok()?;
        if n == 0 {
            break;
        }
        hasher.update(&buf[..n]);
    }
    Some(format!("{:x}", hasher.finalize()))
}

fn detect_platform_inside_zip(zip_path: &Path) -> Option<String> {
    let f = fs::File::open(zip_path).ok()?;
    let zip = zip::ZipArchive::new(f).ok()?;
    let mut has_exe_or_com = false;
    let mut has_dos_companion = false;
    let mut rom_hit: Option<String> = None;

    for name in zip.file_names().take(400) {
        if name.ends_with('/') || name.ends_with('\\') {
            continue;
        }
        let low = name.to_ascii_lowercase();
        let base = low.rsplit(['/', '\\']).next().unwrap_or(&low);
        if low.ends_with(".exo")
            || matches!(base, "dos4gw.exe" | "dos4gw_.exe" | "dos32a.exe" | "cwsdpmi.exe" | "pmodew.exe")
            || low.ends_with(".xld")
            || low.ends_with(".gff")
            || low.ends_with(".dax")
            || low.ends_with(".mix")
            || low.ends_with(".bsa")
            || low.ends_with(".z3")
            || low.ends_with(".z4")
            || low.ends_with(".z5")
            || low.ends_with(".z6")
            || low.ends_with(".z8")
        {
            return Some("MS-DOS".to_string());
        }
        if base.ends_with(".exe") || base.ends_with(".com") {
            has_exe_or_com = true;
        }
        if base.ends_with(".bat") || base.ends_with(".dat") || base.ends_with(".drv") || base.ends_with(".cfg") {
            has_dos_companion = true;
        }
        if rom_hit.is_none() {
            const ROM_EXTS: &[&str] = &[
                ".nes", ".sfc", ".smc", ".gb", ".gbc", ".gba", ".nds", ".md", ".gen", ".pce",
                ".ws", ".wsc", ".ngp", ".ngc", ".n64", ".z64", ".v64", ".3ds", ".nsp", ".xci",
                ".rvz", ".wbfs", ".chd", ".cso", ".pbp", ".d64", ".tap", ".tzx", ".adf", ".a26",
                ".lnx", ".j64",
            ];
            if ROM_EXTS.iter().any(|e| low.ends_with(e)) {
                let p = Path::new(name);
                let det = crate::platforms::detect_platform_from_path(p, Some(p)).name;
                if !matches!(det.as_str(), "Archive" | "Universal" | "Unknown") {
                    rom_hit = Some(det);
                }
            }
        }
    }
    if has_exe_or_com && has_dos_companion {
        return Some("MS-DOS".to_string());
    }
    rom_hit
}

pub fn detect_platform(path: &Path, build: Option<&Path>) -> String {
    let base = crate::platforms::detect_platform_from_path(path, build).name;
    if matches!(base.as_str(), "Archive" | "Universal" | "Unknown") {
        let cand = build.unwrap_or(path);
        if cand.is_file() {
            let ext = cand.extension().and_then(|e| e.to_str()).unwrap_or("").to_ascii_lowercase();
            if matches!(ext.as_str(), "zip" | "dosz") {
                if let Some(p) = detect_platform_inside_zip(cand) {
                    return p;
                }
            }
        }
    }
    base
}

pub fn clean_title_from_path(path: &Path) -> String {
    let raw = path
        .file_stem()
        .or_else(|| path.file_name())
        .map(|s| s.to_string_lossy().to_string())
        .unwrap_or_else(|| "Unknown Game".to_string());
    // If it's a directory, keep full folder name (preserving year/region tags might contain dots)
    if path.is_dir() {
        path.file_name()
            .map(|s| s.to_string_lossy().to_string())
            .unwrap_or(raw)
    } else {
        raw
    }
}

fn find_batch_subdirs(dir: &Path) -> Vec<PathBuf> {
    let mut games = Vec::new();
    let Ok(rd) = fs::read_dir(dir) else {
        return games;
    };
    for entry in rd.flatten() {
        let p = entry.path();
        if !p.is_dir() {
            continue;
        }
        let name = p.file_name().and_then(|n| n.to_str()).unwrap_or("");
        if matches!(
            name.to_ascii_lowercase().as_str(),
            "qa" | "work" | "backups" | "extracted" | "assets" | "tools" | "build" | "release"
                | "translated" | ".git" | "node_modules" | "target"
        ) {
            continue;
        }
        if is_game_project_dir(&p) || dir_has_direct_build(&p) {
            games.push(p);
        }
    }
    games.sort();
    games
}

pub fn resolve_dropped_paths(paths: &[PathBuf]) -> Result<ResolvedTarget, String> {
    if paths.is_empty() {
        return Err("No paths provided".to_string());
    }
    let dropped_input: Vec<String> = paths.iter().map(|p| clean_windows_path(p)).collect();

    // Case 4: All dropped items are screenshots
    if paths.iter().all(|p| is_image_file(p)) {
        let first = &paths[0];
        let parent_proj = find_parent_project(first);
        let game_dir = parent_proj
            .clone()
            .unwrap_or_else(|| first.parent().unwrap_or(Path::new(".")).to_path_buf());
        let build_path = parent_proj.as_deref().and_then(find_primary_build);
        let build_sha256 = build_path.as_deref().and_then(sha256_file_if_reasonable);
        let game_title = if parent_proj.is_some() {
            clean_title_from_path(&game_dir)
        } else {
            format!("Скриншоты ({} шт.)", paths.len())
        };
        return Ok(ResolvedTarget {
            dropped_input,
            platform: detect_platform(&game_dir, build_path.as_deref()),
            has_qa: game_dir.join("qa").is_dir(),
            has_glossary: game_dir.join("GLOSSARY.json").is_file()
                || game_dir.join("GLOSSARY.md").is_file(),
            is_standalone_file: parent_proj.is_none(),
            is_screenshot_only: true,
            explicit_screenshots: paths.to_vec(),
            batch_queue: Vec::new(),
            game_dir,
            game_title,
            build_path,
            build_sha256,
        });
    }

    let first = &paths[0];

    // Multi-file / mixed batch drop MUST be handled before single-file branch
    if paths.len() > 1 && paths.iter().any(|p| p.is_file() && !is_image_file(p)) {
        let batch_targets: Vec<PathBuf> = paths
            .iter()
            .filter(|p| p.is_dir() || (p.is_file() && !is_image_file(p)))
            .cloned()
            .collect();
        if batch_targets.len() > 1 {
            if let Some(chosen) = batch_targets.first() {
                let is_f = chosen.is_file();
                let build_path = if is_f { Some(chosen.clone()) } else { find_primary_build(chosen) };
                let game_dir = if is_f { chosen.parent().unwrap_or(Path::new(".")).to_path_buf() } else { chosen.clone() };
                let build_sha256 = build_path.as_deref().and_then(sha256_file_if_reasonable);
                let batch_queue: Vec<BatchEntry> = batch_targets
                    .iter()
                    .enumerate()
                    .map(|(idx, p)| empty_batch_entry(p, if idx == 0 { "running" } else { "pending" }))
                    .collect();
                return Ok(ResolvedTarget {
                    dropped_input,
                    platform: detect_platform(&game_dir, build_path.as_deref()),
                    game_title: clean_title_from_path(chosen),
                    has_qa: !is_f && game_dir.join("qa").is_dir(),
                    has_glossary: !is_f && (game_dir.join("GLOSSARY.json").is_file() || game_dir.join("GLOSSARY.md").is_file()),
                    is_standalone_file: is_f,
                    is_screenshot_only: false,
                    explicit_screenshots: Vec::new(),
                    batch_queue,
                    game_dir,
                    build_path,
                    build_sha256,
                });
            }
        }
    }

    // Case 2: Standalone file (ROM/CHD/ISO/EXE/archive)
    if first.is_file() {
        let parent_proj = find_parent_project(first);
        if let Some(proj) = parent_proj {
            let build_sha256 = sha256_file_if_reasonable(first);
            return Ok(ResolvedTarget {
                dropped_input,
                platform: detect_platform(&proj, Some(first)),
                game_title: clean_title_from_path(&proj),
                has_qa: proj.join("qa").is_dir(),
                has_glossary: proj.join("GLOSSARY.json").is_file()
                    || proj.join("GLOSSARY.md").is_file(),
                is_standalone_file: false,
                is_screenshot_only: false,
                explicit_screenshots: Vec::new(),
                batch_queue: Vec::new(),
                game_dir: proj,
                build_path: Some(first.clone()),
                build_sha256,
            });
        }
        let parent_dir = first.parent().unwrap_or(Path::new(".")).to_path_buf();
        let build_sha256 = sha256_file_if_reasonable(first);
        return Ok(ResolvedTarget {
            dropped_input,
            platform: detect_platform(&parent_dir, Some(first)),
            game_title: clean_title_from_path(first),
            has_qa: false,
            has_glossary: false,
            is_standalone_file: true,
            is_screenshot_only: false,
            explicit_screenshots: Vec::new(),
            batch_queue: Vec::new(),
            game_dir: parent_dir,
            build_path: Some(first.clone()),
            build_sha256,
        });
    }

    // Case 1 & Case 3: Directory dropped
    if !first.is_dir() {
        return Err(format!("Path does not exist: {}", first.display()));
    }

    // Check folder full of standalone archives / ROMs (e.g. NEXT with 164 MS-DOS .zip games) BEFORE dir_has_direct_build!
    let batch_files = find_batch_archive_or_rom_files(first);
    if batch_files.len() >= 2 {
        let chosen = batch_files[0].clone();
        let parent_dir = chosen.parent().unwrap_or(first).to_path_buf();
        let build_sha256 = sha256_file_if_reasonable(&chosen);
        let batch_queue: Vec<BatchEntry> = batch_files
            .iter()
            .enumerate()
            .map(|(idx, p)| empty_batch_entry(p, if idx == 0 { "running" } else { "pending" }))
            .collect();
        return Ok(ResolvedTarget {
            dropped_input,
            platform: detect_platform(&parent_dir, Some(&chosen)),
            game_title: clean_title_from_path(&chosen),
            has_qa: false,
            has_glossary: false,
            is_standalone_file: true,
            is_screenshot_only: false,
            explicit_screenshots: Vec::new(),
            batch_queue,
            game_dir: parent_dir,
            build_path: Some(chosen),
            build_sha256,
        });
    }

    if is_game_project_dir(first) || dir_has_direct_build(first) {
        let build_path = find_primary_build(first);
        let build_sha256 = build_path.as_deref().and_then(sha256_file_if_reasonable);
        let batch_queue = if paths.len() > 1 {
            paths
                .iter()
                .filter(|p| p.is_dir())
                .map(|p| empty_batch_entry(p, "pending"))
                .collect()
        } else {
            Vec::new()
        };
        return Ok(ResolvedTarget {
            dropped_input,
            platform: detect_platform(first, build_path.as_deref()),
            game_title: clean_title_from_path(first),
            has_qa: first.join("qa").is_dir(),
            has_glossary: first.join("GLOSSARY.json").is_file()
                || first.join("GLOSSARY.md").is_file(),
            is_standalone_file: false,
            is_screenshot_only: false,
            explicit_screenshots: Vec::new(),
            batch_queue,
            game_dir: first.clone(),
            build_path,
            build_sha256,
        });
    }

    // Check platform / multi-game batch folder
    let subgames = find_batch_subdirs(first);
    if !subgames.is_empty() {
        let chosen = subgames[0].clone();
        let build_path = find_primary_build(&chosen);
        let build_sha256 = build_path.as_deref().and_then(sha256_file_if_reasonable);
        let batch_queue: Vec<BatchEntry> = subgames
            .iter()
            .enumerate()
            .map(|(idx, p)| empty_batch_entry(p, if idx == 0 { "running" } else { "pending" }))
            .collect();
        return Ok(ResolvedTarget {
            dropped_input,
            platform: detect_platform(&chosen, build_path.as_deref()),
            game_title: clean_title_from_path(&chosen),
            has_qa: chosen.join("qa").is_dir(),
            has_glossary: chosen.join("GLOSSARY.json").is_file()
                || chosen.join("GLOSSARY.md").is_file(),
            is_standalone_file: false,
            is_screenshot_only: false,
            explicit_screenshots: Vec::new(),
            batch_queue,
            game_dir: chosen,
            build_path,
            build_sha256,
        });
    }

    // Fallback: arbitrary folder (still run text, image, and beyond-rules scan)
    let build_path = find_primary_build(first);
    let build_sha256 = build_path.as_deref().and_then(sha256_file_if_reasonable);
    Ok(ResolvedTarget {
        dropped_input,
        platform: detect_platform(first, build_path.as_deref()),
        game_title: clean_title_from_path(first),
        has_qa: first.join("qa").is_dir(),
        has_glossary: first.join("GLOSSARY.json").is_file()
            || first.join("GLOSSARY.md").is_file(),
        is_standalone_file: false,
        is_screenshot_only: false,
        explicit_screenshots: Vec::new(),
        batch_queue: Vec::new(),
        game_dir: first.clone(),
        build_path,
        build_sha256,
    })
}

fn collect_images_in_dir(dir: &Path, recursive: bool, max_count: usize, out: &mut Vec<PathBuf>) {
    if out.len() >= max_count || !dir.is_dir() {
        return;
    }
    let Ok(rd) = fs::read_dir(dir) else {
        return;
    };
    let mut entries: Vec<PathBuf> = rd.flatten().map(|e| e.path()).collect();
    entries.sort();
    for p in entries {
        if out.len() >= max_count {
            break;
        }
        if p.is_file() && has_ext(&p, IMAGE_EXTENSIONS) {
            out.push(p);
        } else if recursive && p.is_dir() {
            let name = p
                .file_name()
                .and_then(|n| n.to_str())
                .unwrap_or("")
                .to_ascii_lowercase();
            if name == "fix_packets" || name == "annotated" {
                continue;
            }
            collect_images_in_dir(&p, true, max_count, out);
        }
    }
}

pub fn detect_engine(path: &Path, build: Option<&Path>) -> String {
    let dir = if path.is_dir() {
        path
    } else {
        path.parent().unwrap_or(path)
    };
    if dir.is_dir() {
        if let Ok(rd) = fs::read_dir(dir) {
            for e in rd.flatten() {
                let name = e.file_name().to_string_lossy().to_ascii_lowercase();
                if name.ends_with("_data") || name == "unityplayer.dll" || name == "resources.assets" {
                    return "Unity".to_string();
                }
                if name == "engine" || name.ends_with(".pak") || name.ends_with(".uproject") {
                    return "Unreal Engine".to_string();
                }
                if name == "game.rpgproject" || name == "www" || name == "rpg_core.js" {
                    return "RPG Maker".to_string();
                }
                if name == "renpy" || name.ends_with(".rpy") || name.ends_with(".rpa") {
                    return "Ren'Py".to_string();
                }
                if name == "project.godot" || name.ends_with(".pck") {
                    return "Godot".to_string();
                }
                if name == "data.win" || name.ends_with(".gmx") {
                    return "GameMaker".to_string();
                }
                if name.ends_with(".dax") || name == "8x8d1.dax" {
                    return "SSI Gold Box (MS-DOS)".to_string();
                }
                if name.ends_with(".gff") || name == "resource.gff" {
                    return "SSI Dark Sun / GPL (MS-DOS)".to_string();
                }
                if name == "gamepc" || name == "stripped.txt" {
                    return "AGOS (MS-DOS)".to_string();
                }
                if name == "rusfont.com" || name == "dos4gw.exe" || name.ends_with(".ovr") || name.ends_with(".ovl") {
                    return "MS-DOS".to_string();
                }
                if name == "system.cnf" || name.starts_with("slus_") || name.starts_with("sles_") || name.starts_with("slps_") || name.ends_with(".tim") {
                    return "PlayStation 1 (PSX)".to_string();
                }
                if name.ends_with(".ldb") || name.ends_with(".lmu") {
                    return "RPG Maker 2000/2003".to_string();
                }
                if name.ends_with(".msbt") || name.ends_with(".sarc") || name.ends_with(".szs") || name.ends_with(".wilay") {
                    return "Nintendo Switch/3DS".to_string();
                }
            }
        }
        if dir.join("data").join("Actors.json").is_file() || dir.join("www").join("data").join("Actors.json").is_file() {
            return "RPG Maker".to_string();
        }
        if dir.join("game").is_dir() {
            if let Ok(rd) = fs::read_dir(dir.join("game")) {
                if rd.flatten().any(|x| x.file_name().to_string_lossy().to_ascii_lowercase().ends_with(".rpa")) {
                    return "Ren'Py".to_string();
                }
            }
        }
    }
    if let Some(ext) = build.or(Some(path)).and_then(|p| p.extension()).and_then(|e| e.to_str()) {
        let el = ext.to_ascii_lowercase();
        if matches!(el.as_str(), "nes" | "unf" | "fds" | "qd" | "sfc" | "smc" | "st" | "gen" | "md" | "smd" | "32x" | "sms" | "gg" | "sg" | "gb" | "gbc" | "gba" | "nds" | "dsi" | "3ds" | "cci" | "cia" | "cxi" | "bcxi" | "z64" | "n64" | "v64" | "pce" | "sgx" | "pbp" | "cso" | "psx" | "ws" | "wsc" | "ngp" | "ngc" | "vb" | "vboy" | "min" | "a26" | "a52" | "a78" | "j64" | "jag" | "lnx" | "col" | "int" | "itv" | "vec" | "o2" | "chf" | "sv") {
            return "ROM / Console".to_string();
        }
        if matches!(el.as_str(), "nsp" | "nsz" | "xci" | "xcz" | "nro" | "nso") {
            return "Nintendo Switch / Switch 2".to_string();
        }
        if matches!(el.as_str(), "gcm" | "rvz" | "wia" | "wbfs" | "dol" | "wud" | "wux" | "rpx") {
            return "GameCube / Wii / Wii U".to_string();
        }
        if matches!(el.as_str(), "xbe" | "xex" | "xiso") {
            return "Xbox / Xbox 360".to_string();
        }
        if matches!(el.as_str(), "mif" | "pakz" | "bar") {
            return "Zeebo / BREW".to_string();
        }
        if matches!(el.as_str(), "d64" | "t64" | "prg" | "crt" | "g64") {
            return "Commodore 64/128".to_string();
        }
        if matches!(el.as_str(), "adf" | "dms" | "hdf" | "lha") {
            return "Commodore Amiga".to_string();
        }
        if matches!(el.as_str(), "tap" | "tzx" | "sna" | "z80" | "trd" | "scl") {
            return "ZX Spectrum".to_string();
        }
        if matches!(el.as_str(), "cdt" | "cpr") {
            return "Amstrad CPC".to_string();
        }
        if matches!(el.as_str(), "mx1" | "mx2") {
            return "MSX / MSX2".to_string();
        }
        if matches!(el.as_str(), "d88" | "fdi" | "hdi" | "nhd") {
            return "NEC PC-88 / PC-98".to_string();
        }
        if matches!(el.as_str(), "dim" | "xdf") {
            return "Sharp X68000".to_string();
        }
        if matches!(el.as_str(), "woz" | "2mg" | "do" | "po") {
            return "Apple II".to_string();
        }
        if matches!(el.as_str(), "bk" | "b10" | "rk" | "rka" | "rkm" | "rko" | "rks") {
            return "Soviet Retro PC".to_string();
        }
        if matches!(el.as_str(), "82p" | "83p" | "8xp" | "85p" | "86p" | "89z" | "92p" | "tns" | "g1a" | "g3a") {
            return "Calculator Program".to_string();
        }
        if matches!(el.as_str(), "swf" | "dcr" | "dxr") {
            return "Adobe Flash".to_string();
        }
        if el == "wasm" {
            return "WebAssembly".to_string();
        }
        if el == "p8" {
            return "PICO-8".to_string();
        }
        if el == "tic" {
            return "TIC-80".to_string();
        }
        if el == "love" {
            return "Love2D".to_string();
        }
        if el == "sb3" {
            return "Scratch".to_string();
        }
        if el == "xp3" {
            return "KiriKiri".to_string();
        }
        if el == "qsp" {
            return "QSP".to_string();
        }
        if el == "bor" {
            return "OpenBOR".to_string();
        }
        if matches!(el.as_str(), "apk" | "aab" | "arsc") {
            return "Android".to_string();
        }
        if matches!(el.as_str(), "jar" | "jad") {
            return "J2ME / Java".to_string();
        }
        if matches!(el.as_str(), "wgt" | "tpk" | "ipk" | "pbw") {
            return "Smart TV / Wearable".to_string();
        }
        if matches!(el.as_str(), "dax") {
            return "SSI Gold Box (MS-DOS)".to_string();
        }
        if matches!(el.as_str(), "gff") {
            return "SSI Dark Sun / GPL (MS-DOS)".to_string();
        }
        if matches!(el.as_str(), "z3" | "z4" | "z5" | "z6" | "z8") {
            return "Infocom Z-Machine".to_string();
        }
        if matches!(el.as_str(), "ovr" | "ovl" | "com" | "bsa" | "rsc" | "fnt" | "fon" | "pcx" | "lbm" | "bbm") {
            return "MS-DOS".to_string();
        }
        if matches!(el.as_str(), "tim" | "tm2") {
            return "PlayStation Texture".to_string();
        }
        if matches!(el.as_str(), "msbt" | "sarc" | "szs" | "wilay" | "bclim") {
            return "Nintendo Switch/3DS".to_string();
        }
        if matches!(el.as_str(), "wad" | "grp" | "pak" | "tre") {
            return "Classic PC Archive".to_string();
        }
        if matches!(el.as_str(), "ldb" | "lmu") {
            return "RPG Maker 2000/2003".to_string();
        }
        if matches!(el.as_str(), "chd" | "iso" | "cue" | "bin" | "cdi" | "gdi" | "rvz" | "wbfs") {
            return "Disc Image".to_string();
        }
        if matches!(el.as_str(), "exe" | "bat" | "com" | "msi" | "appimage" | "apk" | "ipa") {
            return "Native / Executable".to_string();
        }
        if matches!(el.as_str(), "assets" | "bundle" | "unity3d") {
            return "Unity".to_string();
        }
        if matches!(el.as_str(), "rpa" | "rpy" | "rpyc") {
            return "Ren'Py".to_string();
        }
        if matches!(el.as_str(), "pck" | "tres" | "tscn") {
            return "Godot".to_string();
        }
        if matches!(el.as_str(), "pak" | "ucas" | "utoc") {
            return "Unreal Engine".to_string();
        }
        if matches!(el.as_str(), "zip" | "dosz") {
            if detect_platform_inside_zip(build.unwrap_or(path)).as_deref() == Some("MS-DOS") {
                return "MS-DOS / eXoDOS".to_string();
            }
            return "Archive".to_string();
        }
        if matches!(el.as_str(), "7z" | "rar" | "tar" | "gz" | "xz") {
            return "Archive".to_string();
        }
        if matches!(el.as_str(), "json" | "po" | "csv" | "tsv" | "xml" | "txt" | "srt" | "ass" | "vtt" | "yaml" | "yml" | "ini") {
            return "Structured Text".to_string();
        }
    }
    "Universal".to_string()
}

fn is_switch_title_id_filename(filename: &str) -> bool {
    let bytes = filename.as_bytes();
    if bytes.len() < 17 {
        return false;
    }
    if &bytes[0..4] != b"0100" || bytes[16] != b'_' {
        return false;
    }
    bytes[4..16].iter().all(|b| b.is_ascii_hexdigit())
}

fn normalize_shot_stem(stem: &str) -> String {
    let mut s = stem.to_ascii_lowercase();
    let prefixes = [
        "orig_", "original_", "1g_", "jp_", "en_", "vanilla_", "ru_", "loc_", "localized_", "mod_",
    ];
    let suffixes = [
        "_orig", "_original", "_1g", "_en", "_jp", "_vanilla", "_ru", "_loc", "_localized",
        "_mod", "_patched",
    ];
    loop {
        let prev = s.clone();
        for p in &prefixes {
            if let Some(rest) = s.strip_prefix(p) {
                if !rest.is_empty() {
                    s = rest.to_string();
                }
            }
        }
        for suf in &suffixes {
            if let Some(rest) = s.strip_suffix(suf) {
                if !rest.is_empty() {
                    s = rest.to_string();
                }
            }
        }
        if s == prev {
            break;
        }
    }
    s
}

pub fn discover_game_screenshots(
    game_dir: &Path,
    build_sha256: Option<&str>,
    explicit: &[PathBuf],
    is_standalone_file: bool,
    platform: &str,
    max_total: usize,
) -> Vec<DiscoveredImage> {
    let mut result: Vec<DiscoveredImage> = Vec::new();
    // CRITICAL FIX: standalone ROM/file drop must NEVER harvest stray images from its parent folder!
    if is_standalone_file && explicit.is_empty() {
        return result;
    }

    let mut orig_map: HashMap<String, PathBuf> = HashMap::new();
    let orig_dirs = [
        game_dir.join("qa").join("originals"),
        game_dir.join("originals"),
        game_dir.join("qa").join("1g"),
        game_dir.join("1g"),
        game_dir.join("qa").join("orig"),
        game_dir.join("orig"),
        game_dir.join("qa").join("baseline").join("originals"),
    ];
    for od in &orig_dirs {
        let mut tmp = Vec::new();
        collect_images_in_dir(od, true, 80, &mut tmp);
        for p in tmp {
            if let Some(stem) = p.file_stem().and_then(|s| s.to_str()) {
                let key = stem.to_ascii_lowercase();
                orig_map.entry(key.clone()).or_insert_with(|| p.clone());
                let norm = normalize_shot_stem(&key);
                orig_map.entry(norm).or_insert(p);
            }
        }
    }

    let mut seen: HashSet<String> = HashSet::new();
    let is_switch = platform.to_ascii_lowercase().contains("switch");

    fn push_img_item(
        result: &mut Vec<DiscoveredImage>,
        seen: &mut HashSet<String>,
        orig_map: &HashMap<String, PathBuf>,
        max_total: usize,
        is_switch: bool,
        allow_any_name: bool,
        p: PathBuf,
        kind: &str,
    ) {
        if result.len() >= max_total {
            return;
        }
        let filename = p
            .file_name()
            .map(|n| n.to_string_lossy().to_string())
            .unwrap_or_else(|| "image.png".to_string());
        if !allow_any_name && !is_switch && is_switch_title_id_filename(&filename) {
            return;
        }
        let key = clean_windows_path(&p).to_ascii_lowercase();
        if !seen.insert(key) {
            return;
        }
        let stem = p
            .file_stem()
            .and_then(|s| s.to_str())
            .unwrap_or("")
            .to_ascii_lowercase();
        let norm_stem = normalize_shot_stem(&stem);
        let orig_ref = orig_map
            .get(&stem)
            .or_else(|| orig_map.get(&norm_stem))
            .cloned()
            .filter(|op| {
                clean_windows_path(op).to_ascii_lowercase()
                    != clean_windows_path(&p).to_ascii_lowercase()
            });

        let id = format!("shot_{:03}", result.len() + 1);
        result.push(DiscoveredImage {
            id,
            filename,
            source_kind: kind.to_string(),
            path: p,
            orig_ref,
        });
    }

    if !explicit.is_empty() {
        for p in explicit {
            if is_image_file(p) {
                push_img_item(&mut result, &mut seen, &orig_map, max_total, is_switch, true, p.clone(), "dropped");
            }
        }
        return result;
    }

    // Priority 1: qa/captures/<sha8>/
    if let Some(sha) = build_sha256 {
        if sha.len() >= 8 {
            let sha_dir = game_dir.join("qa").join("captures").join(&sha[..8]);
            let mut imgs = Vec::new();
            collect_images_in_dir(&sha_dir, false, max_total, &mut imgs);
            for p in imgs {
                push_img_item(&mut result, &mut seen, &orig_map, max_total, is_switch, false, p, "capture");
            }
        }
    }

    // Priority 2: qa/captures/
    let caps_root = game_dir.join("qa").join("captures");
    if caps_root.is_dir() {
        let mut imgs = Vec::new();
        collect_images_in_dir(&caps_root, true, max_total, &mut imgs);
        for p in imgs {
            push_img_item(&mut result, &mut seen, &orig_map, max_total, is_switch, false, p, "capture");
        }
    }

    // Priority 3: explicit QA / screenshot dirs
    for sub in ["screenshots", "qa/baseline", "qa/previews", "previews"] {
        let d = game_dir.join(sub);
        let mut imgs = Vec::new();
        collect_images_in_dir(&d, false, 24, &mut imgs);
        for p in imgs {
            push_img_item(
                &mut result,
                &mut seen,
                &orig_map,
                max_total,
                is_switch,
                false,
                p,
                if sub.contains("baseline") { "baseline" } else { "capture" },
            );
        }
    }

    // Priority 4: only explicitly named showcase/title/logo previews at root
    if result.is_empty() {
        let mut imgs = Vec::new();
        collect_images_in_dir(game_dir, false, 12, &mut imgs);
        for p in imgs {
            let low = p.file_name().and_then(|n| n.to_str()).unwrap_or("").to_ascii_lowercase();
            if low.contains("showcase") || low.contains("title") || low.contains("logo") || low.contains("preview") {
                push_img_item(&mut result, &mut seen, &orig_map, max_total, is_switch, false, p, "texture");
            }
        }
    }

    result
}

pub fn scan_library(root: &Path) -> Vec<LibraryGameItem> {
    let mut items = Vec::new();
    if !root.is_dir() {
        return items;
    }
    walk_library(root, 0, &mut items);
    items.sort_by(|a, b| {
        a.platform
            .cmp(&b.platform)
            .then_with(|| a.title.to_ascii_lowercase().cmp(&b.title.to_ascii_lowercase()))
    });
    items
}

fn walk_library(dir: &Path, depth: u8, out: &mut Vec<LibraryGameItem>) {
    if depth > 3 || out.len() >= 1500 {
        return;
    }
    let Ok(rd) = fs::read_dir(dir) else {
        return;
    };
    let mut dirs: Vec<PathBuf> = rd
        .flatten()
        .map(|e| e.path())
        .filter(|p| p.is_dir())
        .collect();
    dirs.sort();
    for p in dirs {
        let name = p.file_name().and_then(|n| n.to_str()).unwrap_or("");
        if name.starts_with('.')
            || matches!(
                name.to_ascii_lowercase().as_str(),
                "qa" | "work" | "backups" | "extracted" | "assets" | "tools" | "build"
                    | "release" | "translated" | "target" | "node_modules"
            )
        {
            continue;
        }
        let has_qa = p.join("qa").is_dir();
        let has_glossary =
            p.join("GLOSSARY.json").is_file() || p.join("GLOSSARY.md").is_file();
        if has_qa || has_glossary {
            let (level, score, rver) = read_quick_qa_summary(&p);
            let is_stale = rver.map(|v| v < CURRENT_RULES_VERSION).unwrap_or(true);
            let mut caps = 0usize;
            if let Ok(crd) = fs::read_dir(p.join("qa").join("captures")) {
                for ce in crd.flatten() {
                    let cp = ce.path();
                    if cp.is_file() && has_ext(&cp, IMAGE_EXTENSIONS) {
                        caps += 1;
                    } else if cp.is_dir() {
                        if let Ok(sub) = fs::read_dir(cp) {
                            caps += sub
                                .flatten()
                                .filter(|s| has_ext(&s.path(), IMAGE_EXTENSIONS))
                                .count();
                        }
                    }
                }
            }
            out.push(LibraryGameItem {
                title: name.to_string(),
                path: clean_windows_path(&p),
                platform: detect_platform(&p, None),
                has_qa,
                has_glossary,
                level,
                score,
                rules_version_audited: rver,
                is_stale,
                captures_count: caps,
            });
        } else {
            walk_library(&p, depth + 1, out);
        }
    }
}

fn read_quick_qa_summary(game_dir: &Path) -> (String, Option<f64>, Option<u32>) {
    let report = game_dir.join("qa").join("reports").join("quality_report.json");
    if let Ok(txt) = read_text_bom_safe(&report) {
        if let Ok(v) = serde_json::from_str::<serde_json::Value>(&txt) {
            let level = v
                .get("level")
                .and_then(|x| x.as_str())
                .unwrap_or("Q0")
                .to_string();
            let score = v
                .get("scorecard")
                .and_then(|s| s.get("overall_score"))
                .and_then(|x| x.as_f64());
            let rver = v
                .get("qa_verification")
                .and_then(|q| q.get("rules_version_audited"))
                .and_then(|x| x.as_u64())
                .or_else(|| v.get("rules_version").and_then(|x| x.as_u64()))
                .map(|n| n as u32);
            return (level, score, rver);
        }
    }
    ("Q0".to_string(), None, None)
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn detects_platforms_correctly() {
        assert_eq!(detect_platform(Path::new(r"F:\TRANSLATE GAMES\CONSOLES\Sega CD\Lunar"), None), "Sega CD");
        assert_eq!(detect_platform(Path::new(r"F:\TRANSLATE GAMES\HANDHELDS\Nintendo 3DS\Etrian"), None), "Nintendo 3DS");
        assert_eq!(detect_platform(Path::new(r"F:\Games"), Some(Path::new("game.sfc"))), "SNES");
        assert_eq!(detect_platform(Path::new(r"F:\Games"), Some(Path::new("game.nes"))), "NES");
        assert_eq!(detect_platform(Path::new(r"F:\Games"), Some(Path::new("game.gen"))), "Sega Genesis");
        assert_eq!(detect_platform(Path::new(r"F:\Games\Microsoft MS-DOS\Shannara"), None), "MS-DOS");
        // Word-boundary check: "Bonds" must NEVER match "nds" (Nintendo DS)!
        assert_eq!(detect_platform(Path::new(r"F:\TRANSLATE GAMES\PERSONAL COMPUTERS\Microsoft MS-DOS\Curse of the Azure Bonds"), None), "MS-DOS");
        assert_eq!(detect_platform(Path::new(r"F:\TRANSLATE GAMES\CONSOLES\Nintendo Entertainment System\Lagrange Point"), None), "NES");
    }

    #[test]
    fn resolves_project_rom_and_screenshots() {
        let base = std::env::temp_dir().join(format!("storm_res_test_{}", std::process::id()));
        let _ = fs::remove_dir_all(&base);
        let proj = base.join("SNES").join("Test Game");
        fs::create_dir_all(proj.join("qa").join("captures")).unwrap();
        fs::write(proj.join("GLOSSARY.json"), "{}").unwrap();
        let rom = proj.join("Test_RUS.sfc");
        fs::write(&rom, b"SNES").unwrap();
        let shot = proj.join("qa").join("captures").join("title.png");
        fs::write(&shot, b"PNG").unwrap();

        let r1 = resolve_dropped_paths(&[proj.clone()]).unwrap();
        assert_eq!(r1.platform, "SNES");
        assert!(r1.has_qa && r1.has_glossary);
        assert!(!r1.is_standalone_file);

        let r2 = resolve_dropped_paths(&[rom]).unwrap();
        assert_eq!(r2.game_dir, proj);
        assert!(!r2.is_standalone_file);

        let r3 = resolve_dropped_paths(&[shot]).unwrap();
        assert!(r3.is_screenshot_only);
        assert_eq!(r3.game_dir, proj);

        let batch = resolve_dropped_paths(&[base.join("SNES")]).unwrap();
        assert_eq!(batch.batch_queue.len(), 1);

        // Standalone ROM isolation: must NEVER grab stray jpg or Switch TitleID screenshots in parent folder!
        let dl = base.join("Downloads");
        fs::create_dir_all(&dl).unwrap();
        let lone_nes = dl.join("Lagrange Point.nes");
        fs::write(&lone_nes, b"NES\x1a\x02\x02").unwrap();
        fs::write(dl.join("0427963.jpg"), b"JPG").unwrap();
        fs::write(dl.join("0100d2601f3fe000_2026-12-05_01.png"), b"PNG").unwrap();
        let r_lone = resolve_dropped_paths(&[lone_nes]).unwrap();
        assert!(r_lone.is_standalone_file);
        assert!(discover_game_screenshots(&r_lone.game_dir, None, &[], true, "NES", 64).is_empty());

        // Switch TitleID screenshot must be excluded for NES even inside a project dir
        let nes_proj = base.join("NESProj");
        fs::create_dir_all(nes_proj.join("qa").join("captures")).unwrap();
        fs::write(nes_proj.join("qa").join("captures").join("0100d2601f3fe000_2026-12-05_01.png"), b"PNG").unwrap();
        fs::write(nes_proj.join("qa").join("captures").join("title.png"), b"PNG").unwrap();
        let found = discover_game_screenshots(&nes_proj, None, &[], false, "NES", 64);
        assert_eq!(found.len(), 1);
        assert_eq!(found[0].filename, "title.png");

        let _ = fs::remove_dir_all(&base);
    }

    #[test]
    fn matches_1g_originals_with_prefixes_and_suffixes() {
        let base = std::env::temp_dir().join(format!("storm_1g_match_{}", std::process::id()));
        let _ = fs::remove_dir_all(&base);
        fs::create_dir_all(base.join("qa").join("captures")).unwrap();
        fs::create_dir_all(base.join("qa").join("originals")).unwrap();
        fs::create_dir_all(base.join("qa").join("1g")).unwrap();
        fs::create_dir_all(base.join("originals")).unwrap();

        fs::write(base.join("qa").join("captures").join("title.png"), b"PNG").unwrap();
        fs::write(base.join("qa").join("captures").join("dialogue_ru.png"), b"PNG").unwrap();
        fs::write(base.join("qa").join("captures").join("menu.png"), b"PNG").unwrap();

        let ref_title = base.join("qa").join("originals").join("title.png");
        let ref_dlg = base.join("qa").join("1g").join("orig_dialogue.png");
        let ref_menu = base.join("originals").join("menu_1g.png");
        fs::write(&ref_title, b"PNG").unwrap();
        fs::write(&ref_dlg, b"PNG").unwrap();
        fs::write(&ref_menu, b"PNG").unwrap();

        let found = discover_game_screenshots(&base, None, &[], false, "NES", 64);
        assert_eq!(found.len(), 3);
        let by_name: HashMap<_, _> = found.into_iter().map(|d| (d.filename, d.orig_ref)).collect();
        assert_eq!(by_name.get("title.png").and_then(|x| x.as_ref()), Some(&ref_title));
        assert_eq!(by_name.get("dialogue_ru.png").and_then(|x| x.as_ref()), Some(&ref_dlg));
        assert_eq!(by_name.get("menu.png").and_then(|x| x.as_ref()), Some(&ref_menu));

        let _ = fs::remove_dir_all(&base);
    }
}


#[cfg(test)]
mod council_resolver_tests {
    use super::*;

    #[test]
    fn resolve_dropped_paths_keeps_all_files_on_multi_drop() {
        let tmp = std::env::temp_dir().join(format!("stga_drop_test_{}", std::process::id()));
        let _ = std::fs::create_dir_all(&tmp);
        let f1 = tmp.join("game_a.nes");
        let f2 = tmp.join("game_b.nes");
        let hdr: [u8; 16] = [b'N', b'E', b'S', 0x1A, 1, 1, 0, 0, 0, 0, 0, 0, 0, 0, 0, 0];
        let _ = std::fs::write(&f1, &hdr);
        let _ = std::fs::write(&f2, &hdr);
        let resolved = resolve_dropped_paths(&[f1, f2]).expect("multi drop");
        assert_eq!(resolved.batch_queue.len(), 2);
        let _ = std::fs::remove_dir_all(&tmp);
    }
}
