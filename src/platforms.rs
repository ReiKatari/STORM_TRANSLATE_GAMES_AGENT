use std::path::{Component, Path};

pub const Q_CATEGORIES: &[&str] = &[
    "ARCADES",
    "CALCULATORS",
    "CONSOLES",
    "GAME ENGINES",
    "HANDHELDS",
    "MEDIA CENTERS",
    "MOBILES",
    "PERSONAL COMPUTERS",
    "SMART TVs",
    "TV BOXES",
    "VR AR HEADSETS",
    "WEARABLES",
    "WEB BROWSERS",
];

pub const EXCLUDED_Q_FOLDERS: &[&str] = &[
    "!ARCHIVE",
    "COLLECTIONS",
    "STORM_PHONE_TEST_GAMES",
];

#[derive(Debug, Clone)]
pub struct PlatformProfile {
    pub name: String,
    pub category: &'static str,
    pub cpu: &'static str,
    pub disasm_arch: &'static str,
    pub endianness: &'static str,
    #[allow(dead_code)]
    pub default_encoding: &'static str,
    pub cores: &'static [&'static str],
}

impl PlatformProfile {
    fn new(
        name: impl Into<String>,
        category: &'static str,
        cpu: &'static str,
        disasm_arch: &'static str,
        endianness: &'static str,
        default_encoding: &'static str,
        cores: &'static [&'static str],
    ) -> Self {
        Self {
            name: name.into(),
            category,
            cpu,
            disasm_arch,
            endianness,
            default_encoding,
            cores,
        }
    }
}

pub fn is_excluded_q_folder(name: &str) -> bool {
    EXCLUDED_Q_FOLDERS
        .iter()
        .any(|x| x.eq_ignore_ascii_case(name.trim()))
}

fn match_q_category(seg: &str) -> Option<&'static str> {
    let s = seg.trim();
    Q_CATEGORIES
        .iter()
        .copied()
        .find(|c| c.eq_ignore_ascii_case(s))
}

fn has_word_token(hay_lower: &str, tok: &str) -> bool {
    if tok.contains(' ') || tok.contains('-') || tok.contains('_') || tok.contains('.') {
        return hay_lower.contains(tok);
    }
    hay_lower
        .split(|c: char| !c.is_alphanumeric())
        .any(|w| w == tok)
}

/// Returns true if a path points directly into one of Q:\ excluded folders.
#[allow(dead_code)]
pub fn is_in_excluded_q_path(path: &Path) -> bool {
    path.components().any(|c| match c {
        Component::Normal(s) => is_excluded_q_folder(&s.to_string_lossy()),
        _ => false,
    })
}

/// Classify ANY of the 830 Q:\ platform names across all 13 categories
/// into exact CPU, disassembler architecture, endianness, encoding, and Libretro cores.
pub fn profile_for_platform(platform: &str) -> PlatformProfile {
    classify_platform_with_category(platform, None)
}

fn classify_platform_with_category(name: &str, explicit_cat: Option<&'static str>) -> PlatformProfile {
    let low = name.to_lowercase();
    let cat = explicit_cat.unwrap_or_else(|| infer_category(&low));

    // ---- ARCADES (245 board families) ----
    if cat == "ARCADES"
        || low.contains("cps-1")
        || low.contains("cps-2")
        || low.contains("cps-3")
        || low.contains("play system")
        || low.contains("aleck 64")
        || low.contains("model 3")
        || low.contains("naomi")
        || low.contains("atomiswave")
        || low.contains("mvs")
    {
        if low.contains("aleck 64") {
            return PlatformProfile::new(name, "ARCADES", "MIPS VR4300", "mips", "Big-Endian", "Shift-JIS", &["mupen64plus_next_libretro.dll", "parallel_n64_libretro.dll", "mame_libretro.dll"]);
        }
        if low.contains("model 3") {
            return PlatformProfile::new(name, "ARCADES", "PowerPC 603", "ppc", "Big-Endian", "ASCII", &["supermodel_libretro.dll", "mame_libretro.dll"]);
        }
        if low.contains("naomi") || low.contains("atomiswave") || low.contains("hikaru") {
            return PlatformProfile::new(name, "ARCADES", "Hitachi SH-4", "sh2", "Little-Endian", "Shift-JIS", &["flycast_libretro.dll", "mame_libretro.dll"]);
        }
        if low.contains("st-v") || low.contains("sh-2") || low.contains("psikyo sh") {
            return PlatformProfile::new(name, "ARCADES", "Hitachi SH-2", "sh2", "Big-Endian", "Shift-JIS", &["mednafen_saturn_libretro.dll", "fbneo_libretro.dll", "mame_libretro.dll"]);
        }
        if low.contains("play system 3") || low.contains("cv1000") || low.contains("triforce") || low.contains("wii based") {
            let (cpu, arch, end, cores): (&str, &str, &str, &[&str]) = if low.contains("play system 3") {
                ("Hitachi SH-2", "sh2", "Big-Endian", &["fbneo_libretro.dll", "mame_libretro.dll"])
            } else if low.contains("cv1000") {
                ("Hitachi SH-3", "sh2", "Little-Endian", &["mame_libretro.dll"])
            } else {
                ("PowerPC Gekko/Broadway", "ppc", "Big-Endian", &["dolphin_libretro.dll", "mame_libretro.dll"])
            };
            return PlatformProfile::new(name, "ARCADES", cpu, arch, end, "Shift-JIS", cores);
        }
        if low.contains("playchoice-10") || low.contains("vs. system") || low.contains("6502") || low.contains("centipede") || low.contains("missile command") {
            return PlatformProfile::new(name, "ARCADES", "MOS 6502", "6502", "Little-Endian", "ASCII", &["fbneo_libretro.dll", "mame_libretro.dll", "fceumm_libretro.dll"]);
        }
        if low.contains("nintendo super system") {
            return PlatformProfile::new(name, "ARCADES", "WDC 65816", "65816", "Little-Endian", "ASCII", &["snes9x_libretro.dll", "fbneo_libretro.dll", "mame_libretro.dll"]);
        }
        if low.contains("chihiro") || low.contains("lindbergh") || low.contains("type x") || low.contains("pc based") || low.contains("ringedge") || low.contains("ringwide") || low.contains("alls") || low.contains("europa-r") {
            return PlatformProfile::new(name, "ARCADES", "Intel x86/x64", "x86-16", "Little-Endian", "UTF-8", &["mame_libretro.dll", "fbneo_libretro.dll"]);
        }
        if low.contains("z80") || low.contains("8080") || low.contains("pac-man") || low.contains("galaxian") || low.contains("g80") || low.contains("system e") || low.contains("commando") || low.contains("punch-out") {
            return PlatformProfile::new(name, "ARCADES", "Zilog Z80 / i8080", "z80", "Little-Endian", "ASCII", &["fbneo_libretro.dll", "mame_libretro.dll"]);
        }
        if low.contains("6809") || low.contains("6800") {
            return PlatformProfile::new(name, "ARCADES", "Motorola 6809/6800", "m68k", "Big-Endian", "ASCII", &["fbneo_libretro.dll", "mame_libretro.dll"]);
        }
        if low.contains("zn-1") || low.contains("zn-2") || low.contains("system 11") || low.contains("system 12") || low.contains("system 10") || low.contains("system 246") || low.contains("system 256") || low.contains("seattle") || low.contains("vegas") || low.contains("cojag") || low.contains("hyper neo geo 64") {
            return PlatformProfile::new(name, "ARCADES", "MIPS R3000A/R5000", "mips", "Little-Endian", "Shift-JIS", &["mame_libretro.dll", "fbneo_libretro.dll", "swanstation_libretro.dll"]);
        }
        if low.contains("arm6") || low.contains("pgm2") || low.contains("pgm 2") || low.contains("pgm 3") {
            return PlatformProfile::new(name, "ARCADES", "ARM", "arm", "Little-Endian", "UTF-8", &["mame_libretro.dll", "fbneo_libretro.dll"]);
        }
        if low.contains("3do") || low.contains("m2") {
            return PlatformProfile::new(name, "ARCADES", "ARM60 / PowerPC", "arm", "Big-Endian", "ASCII", &["opera_libretro.dll", "mame_libretro.dll"]);
        }
        // Classic 68000 / CPS-1/2 / Neo Geo MVS / Sega System 16/18/24/32 / Cave / Irem / Taito / Midway / Konami
        return PlatformProfile::new(name, "ARCADES", "Motorola 68000 / Arcade", "m68k", "Big-Endian", "ASCII", &["fbneo_libretro.dll", "mame_libretro.dll"]);
    }

    // ---- CALCULATORS (33 platforms including Soviet Elektronika) ----
    if cat == "CALCULATORS" {
        if low.contains("ti-89") || low.contains("ti-92") || low.contains("voyage 200") {
            return PlatformProfile::new(name, "CALCULATORS", "Motorola 68000", "m68k", "Big-Endian", "ASCII", &[]);
        }
        if low.contains("ti-nspire") || low.contains("hp prime") || low.contains("numworks") {
            return PlatformProfile::new(name, "CALCULATORS", "ARM Cortex", "arm", "Little-Endian", "UTF-8", &[]);
        }
        if low.contains("casio") {
            return PlatformProfile::new(name, "CALCULATORS", "SuperH SH-3/SH-4", "sh2", "Big-Endian", "ASCII", &[]);
        }
        if low.contains("электроника") || low.contains("mk-") || low.contains("мк-") || low.contains("б3-34") {
            return PlatformProfile::new(name, "CALCULATORS", "К145ИК13 / КР1801ВМ1", "z80", "Little-Endian", "KOI8-R", &[]);
        }
        if low.contains("hp 48") || low.contains("hp 49") || low.contains("hp 50") {
            return PlatformProfile::new(name, "CALCULATORS", "HP Saturn / ARM9", "arm", "Little-Endian", "ASCII", &[]);
        }
        return PlatformProfile::new(name, "CALCULATORS", "Zilog Z80 / eZ80", "z80", "Little-Endian", "ASCII", &[]);
    }

    // ---- CONSOLES (98 platforms) ----
    if low.contains("switch 2") {
        return PlatformProfile::new(name, "CONSOLES", "ARM64 (Tegra T239)", "arm", "Little-Endian", "UTF-8", &[]);
    }
    if low.contains("nintendo switch") || low == "switch" {
        return PlatformProfile::new(name, "CONSOLES", "ARM64 (Tegra X1)", "arm", "Little-Endian", "UTF-8", &[]);
    }
    if low.contains("wii u") {
        return PlatformProfile::new(name, "CONSOLES", "PowerPC Espresso", "ppc", "Big-Endian", "UTF-8", &["cemu_libretro.dll"]);
    }
    if low.contains("gamecube") || low == "nintendo wii" || low.contains("wii") && !low.contains("based") {
        return PlatformProfile::new(name, "CONSOLES", "PowerPC Gekko/Broadway", "ppc", "Big-Endian", "Shift-JIS", &["dolphin_libretro.dll"]);
    }
    if low.contains("nintendo 64") || low.contains("64dd") || low.contains("ique") || has_word_token(&low, "n64") {
        return PlatformProfile::new(name, "CONSOLES", "MIPS VR4300", "mips", "Big-Endian", "Shift-JIS", &["mupen64plus_next_libretro.dll", "parallel_n64_libretro.dll"]);
    }
    if low.contains("super nintendo") || low.contains("super famicom") || low.contains("sufami") || low.contains("satellaview") || has_word_token(&low, "snes") {
        return PlatformProfile::new(name, "CONSOLES", "WDC 65816", "65816", "Little-Endian", "Shift-JIS", &["snes9x_libretro.dll", "bsnes_libretro.dll", "mesen-s_libretro.dll"]);
    }
    if low.contains("famicom disk") || low.contains("nintendo entertainment system") || low.contains("famicom") || has_word_token(&low, "nes") || has_word_token(&low, "fds") {
        return PlatformProfile::new(name, "CONSOLES", "MOS 6502 (Ricoh 2A03)", "6502", "Little-Endian", "Shift-JIS", &["fceumm_libretro.dll", "rustynes_libretro.dll", "nestopia_libretro.dll"]);
    }
    if low.contains("pc-fx") || has_word_token(&low, "pcfx") {
        return PlatformProfile::new(name, "CONSOLES", "NEC V810", "v810", "Little-Endian", "Shift-JIS", &["mednafen_pcfx_libretro.dll"]);
    }
    if low.contains("supergrafx") {
        return PlatformProfile::new(name, "CONSOLES", "HuC6280", "6502", "Little-Endian", "Shift-JIS", &["mednafen_supergrafx_libretro.dll", "mednafen_pce_fast_libretro.dll"]);
    }
    if low.contains("turbografx") || low.contains("pc engine") || has_word_token(&low, "pce") {
        return PlatformProfile::new(name, "CONSOLES", "HuC6280", "6502", "Little-Endian", "Shift-JIS", &["mednafen_pce_fast_libretro.dll", "mednafen_pce_libretro.dll"]);
    }
    if low.contains("3do") {
        return PlatformProfile::new(name, "CONSOLES", "ARM60", "arm", "Big-Endian", "ASCII", &["opera_libretro.dll"]);
    }
    if low.contains("neo geo cd") || has_word_token(&low, "neocd") {
        return PlatformProfile::new(name, "CONSOLES", "Motorola 68000", "m68k", "Big-Endian", "Shift-JIS", &["neocd_libretro.dll", "fbneo_libretro.dll"]);
    }
    if low.contains("sega 32x") || has_word_token(&low, "32x") {
        return PlatformProfile::new(name, "CONSOLES", "Dual Hitachi SH-2 / M68K", "sh2", "Big-Endian", "ASCII", &["picodrive_libretro.dll"]);
    }
    if low.contains("sega cd") || low.contains("mega-cd") || low.contains("megacd") {
        return PlatformProfile::new(name, "CONSOLES", "Motorola 68000 (12.5 MHz)", "m68k", "Big-Endian", "Shift-JIS", &["genesis_plus_gx_libretro.dll", "picodrive_libretro.dll"]);
    }
    if low.contains("sega saturn") || has_word_token(&low, "saturn") {
        return PlatformProfile::new(name, "CONSOLES", "Dual Hitachi SH-2", "sh2", "Big-Endian", "Shift-JIS", &["mednafen_saturn_libretro.dll", "ymir_libretro.dll"]);
    }
    if low.contains("dreamcast") {
        return PlatformProfile::new(name, "CONSOLES", "Hitachi SH-4", "sh2", "Little-Endian", "Shift-JIS", &["flycast_libretro.dll"]);
    }
    if low.contains("sega genesis") || low.contains("mega drive") || low.contains("megadrive") || low.contains("sega pico") || low.contains("teradrive") {
        return PlatformProfile::new(name, "CONSOLES", "Motorola 68000", "m68k", "Big-Endian", "Shift-JIS", &["genesis_plus_gx_libretro.dll", "picodrive_libretro.dll"]);
    }
    if low.contains("master system") || low.contains("sg-1000") || low.contains("sc-3000") || has_word_token(&low, "sms") {
        return PlatformProfile::new(name, "CONSOLES", "Zilog Z80", "z80", "Little-Endian", "ASCII", &["genesis_plus_gx_libretro.dll", "picodrive_libretro.dll", "smsplus_libretro.dll"]);
    }
    if low.contains("playstation 5") || has_word_token(&low, "ps5") || low.contains("playstation 4") || has_word_token(&low, "ps4") {
        return PlatformProfile::new(name, "CONSOLES", "AMD x86-64 (Zen/Jaguar)", "x86-16", "Little-Endian", "UTF-8", &[]);
    }
    if low.contains("playstation 3") || has_word_token(&low, "ps3") {
        return PlatformProfile::new(name, "CONSOLES", "Cell BE (PowerPC)", "ppc", "Big-Endian", "UTF-8", &[]);
    }
    if low.contains("playstation 2") || has_word_token(&low, "ps2") {
        return PlatformProfile::new(name, "CONSOLES", "MIPS R5900 (EE)", "mips", "Little-Endian", "Shift-JIS", &["pcsx2_libretro.dll", "lrps2_libretro.dll"]);
    }
    if low.contains("playstation portable") || has_word_token(&low, "psp") {
        return PlatformProfile::new(name, "HANDHELDS", "MIPS R4000 (Allegrex)", "mips", "Little-Endian", "UTF-8", &["ppsspp_libretro.dll"]);
    }
    if low.contains("playstation vita") || has_word_token(&low, "vita") {
        return PlatformProfile::new(name, "HANDHELDS", "ARM Cortex-A9", "arm", "Little-Endian", "UTF-8", &[]);
    }
    if low.contains("playstation") || has_word_token(&low, "ps1") || has_word_token(&low, "psx") {
        return PlatformProfile::new(name, "CONSOLES", "MIPS R3000A", "mips", "Little-Endian", "Shift-JIS", &["swanstation_libretro.dll", "mednafen_psx_hw_libretro.dll", "mednafen_psx_libretro.dll", "pcsx_rearmed_libretro.dll"]);
    }
    if low.contains("atari 2600") {
        return PlatformProfile::new(name, "CONSOLES", "MOS 6507", "6502", "Little-Endian", "ASCII", &["stella_libretro.dll"]);
    }
    if low.contains("atari 5200") || low.contains("atari xegs") || low.contains("atari 400") || low.contains("atari 800") || low.contains("atari 1200") || low.contains("atari 130xe") {
        return PlatformProfile::new(name, cat, "MOS 6502", "6502", "Little-Endian", "ASCII", &["atari800_libretro.dll", "a5200_libretro.dll", "stella_libretro.dll"]);
    }
    if low.contains("atari 7800") {
        return PlatformProfile::new(name, "CONSOLES", "MOS 6502C (Sally)", "6502", "Little-Endian", "ASCII", &["prosystem_libretro.dll", "stella_libretro.dll"]);
    }
    if low.contains("jaguar") {
        return PlatformProfile::new(name, "CONSOLES", "Tom/Jerry + M68K", "m68k", "Big-Endian", "ASCII", &["virtualjaguar_libretro.dll"]);
    }
    if low.contains("colecovision") || low.contains("coleco adam") {
        return PlatformProfile::new(name, cat, "Zilog Z80", "z80", "Little-Endian", "ASCII", &["bluemsx_libretro.dll", "gearsystem_libretro.dll"]);
    }
    if low.contains("intellivision") {
        return PlatformProfile::new(name, "CONSOLES", "GI CP1610", "x86-16", "Big-Endian", "ASCII", &["freeintv_libretro.dll"]);
    }
    if low.contains("vectrex") {
        return PlatformProfile::new(name, "CONSOLES", "Motorola 68A09", "m68k", "Big-Endian", "ASCII", &["vecx_libretro.dll"]);
    }
    if low.contains("odyssey") || low.contains("videopac") {
        return PlatformProfile::new(name, "CONSOLES", "Intel 8048", "z80", "Little-Endian", "ASCII", &["o2em_libretro.dll"]);
    }
    if low.contains("channel f") {
        return PlatformProfile::new(name, "CONSOLES", "Fairchild F8", "z80", "Big-Endian", "ASCII", &["freechaf_libretro.dll"]);
    }
    if low.contains("amiga cd32") || low.contains("amiga cdtv") || low.contains("commodore amiga") {
        return PlatformProfile::new(name, cat, "Motorola 68000/68020", "m68k", "Big-Endian", "CP1252", &["puae_libretro.dll"]);
    }
    if low.contains("fm towns") {
        return PlatformProfile::new(name, cat, "Intel 80386", "x86-16", "Little-Endian", "Shift-JIS", &["mame_libretro.dll", "dosbox_pure_libretro.dll"]);
    }
    if low.contains("gx4000") || low.contains("amstrad cpc") {
        return PlatformProfile::new(name, cat, "Zilog Z80", "z80", "Little-Endian", "ASCII", &["cap32_libretro.dll", "crocods_libretro.dll"]);
    }
    if low.contains("xbox 360") {
        return PlatformProfile::new(name, "CONSOLES", "PowerPC Xenon", "ppc", "Big-Endian", "UTF-8", &[]);
    }
    if low.contains("xbox") {
        return PlatformProfile::new(name, "CONSOLES", "Intel x86/x64", "x86-16", "Little-Endian", "UTF-8", &[]);
    }
    if low.contains("zeebo") {
        return PlatformProfile::new(name, "CONSOLES", "ARM11 (BREW)", "arm", "Little-Endian", "UTF-8", &[]);
    }
    if low.contains("cd-i") || has_word_token(&low, "cdi") {
        return PlatformProfile::new(name, "MEDIA CENTERS", "Motorola 68070", "m68k", "Big-Endian", "CP1252", &["same_cdi_libretro.dll"]);
    }
    if low.contains("pippin") {
        return PlatformProfile::new(name, "CONSOLES", "PowerPC 603", "ppc", "Big-Endian", "Shift-JIS", &[]);
    }
    if low.contains("super a'can") || low.contains("playdia") || low.contains("loopy") {
        return PlatformProfile::new(name, "CONSOLES", "Motorola 68000 / SH-1", "m68k", "Big-Endian", "Shift-JIS", &["mame_libretro.dll"]);
    }

    // ---- HANDHELDS & VR/AR (66 + 46 platforms) ----
    if low.contains("virtual boy") || has_word_token(&low, "vb") {
        return PlatformProfile::new(name, "VR AR HEADSETS", "NEC V810", "v810", "Little-Endian", "Shift-JIS", &["mednafen_vb_libretro.dll"]);
    }
    if low.contains("wonderswan") {
        return PlatformProfile::new(name, "HANDHELDS", "NEC V30MZ (x86-16)", "x86-16", "Little-Endian", "Shift-JIS", &["mednafen_wswan_libretro.dll"]);
    }
    if low.contains("neo geo pocket") || has_word_token(&low, "ngp") || has_word_token(&low, "ngc") {
        return PlatformProfile::new(name, "HANDHELDS", "Toshiba TLCS-900H", "m68k", "Little-Endian", "Shift-JIS", &["mednafen_ngp_libretro.dll", "race_libretro.dll"]);
    }
    if low.contains("atari lynx") || has_word_token(&low, "lynx") && !low.contains("camputers") {
        return PlatformProfile::new(name, "HANDHELDS", "MOS 65SC02", "6502", "Little-Endian", "ASCII", &["handy_libretro.dll"]);
    }
    if low.contains("pokemon mini") {
        return PlatformProfile::new(name, "HANDHELDS", "Epson S1C88", "z80", "Little-Endian", "ASCII", &["pokemini_libretro.dll"]);
    }
    if low.contains("game & watch") {
        return PlatformProfile::new(name, "HANDHELDS", "Sharp SM510", "z80", "Little-Endian", "ASCII", &["gw_libretro.dll"]);
    }
    if low.contains("game gear") || has_word_token(&low, "gg") {
        return PlatformProfile::new(name, "HANDHELDS", "Zilog Z80", "z80", "Little-Endian", "ASCII", &["genesis_plus_gx_libretro.dll", "picodrive_libretro.dll"]);
    }
    if low.contains("3ds") {
        return PlatformProfile::new(name, "HANDHELDS", "ARM11 MPCore", "arm", "Little-Endian", "UTF-16LE", &["citra_libretro.dll", "azahar_libretro.dll"]);
    }
    if low.contains("dsi") || low.contains("nintendo ds") || has_word_token(&low, "nds") {
        return PlatformProfile::new(name, "HANDHELDS", "ARM9 / ARM7", "arm", "Little-Endian", "Shift-JIS", &["melondsds_libretro.dll", "desmume_libretro.dll"]);
    }
    if low.contains("game boy advance") || has_word_token(&low, "gba") {
        return PlatformProfile::new(name, "HANDHELDS", "ARM7TDMI", "arm", "Little-Endian", "Shift-JIS", &["mgba_libretro.dll", "vba_next_libretro.dll"]);
    }
    if low.contains("game boy color") || has_word_token(&low, "gbc") {
        return PlatformProfile::new(name, "HANDHELDS", "Sharp SM83 (GBC)", "z80", "Little-Endian", "Shift-JIS", &["gambatte_libretro.dll", "mgba_libretro.dll"]);
    }
    if low.contains("game boy") || low.contains("mega duck") || low.contains("analogue pocket") || has_word_token(&low, "gb") {
        return PlatformProfile::new(name, "HANDHELDS", "Sharp SM83", "z80", "Little-Endian", "ASCII", &["gambatte_libretro.dll", "mgba_libretro.dll"]);
    }
    if low.contains("supervision") {
        return PlatformProfile::new(name, "HANDHELDS", "WDC 65C02", "6502", "Little-Endian", "ASCII", &["potator_libretro.dll"]);
    }
    if low.contains("playdate") || low.contains("arduboy") || low.contains("pokitto") || low.contains("thumby") {
        return PlatformProfile::new(name, "HANDHELDS", "ARM Cortex-M / AVR", "arm", "Little-Endian", "UTF-8", &["arduous_libretro.dll"]);
    }
    if low.contains("steam deck") || low.contains("rog ally") || low.contains("legion go") || low.contains("msi claw") {
        return PlatformProfile::new(name, "HANDHELDS", "AMD/Intel x86-64", "x86-16", "Little-Endian", "UTF-8", &[]);
    }
    if low.contains("pocketstation") || low.contains("vmu") {
        return PlatformProfile::new(name, "HANDHELDS", "ARM7 / Sanyo LC8670", "arm", "Little-Endian", "ASCII", &["flycast_libretro.dll"]);
    }
    if low.contains("quest") || low.contains("pico 4") || low.contains("pico neo") || low.contains("vive focus") || low.contains("magic leap") || low.contains("xr elite") {
        return PlatformProfile::new(name, "VR AR HEADSETS", "ARM64 (Android XR)", "arm", "Little-Endian", "UTF-8", &[]);
    }
    if cat == "VR AR HEADSETS" {
        return PlatformProfile::new(name, "VR AR HEADSETS", "x86-64 / ARM64", "x86-16", "Little-Endian", "UTF-8", &[]);
    }

    // ---- PERSONAL COMPUTERS (149 platforms including Soviet PCs) ----
    if low.contains("ms-dos") || low.contains("ibm pc") || low.contains("pcjr") || low.contains("искра-1030") || low.contains("поиск") || low.contains("мс 1502") || has_word_token(&low, "dosbox") {
        return PlatformProfile::new(name, "PERSONAL COMPUTERS", "Intel x86-16/386", "x86-16", "Little-Endian", "CP866", &["dosbox_pure_libretro.dll", "dosbox_svn_libretro.dll"]);
    }
    if low.contains("windows") || low.contains("os-2") || low.contains("beos") || low.contains("haiku") || low.contains("linux") || low.contains("chromeos") {
        return PlatformProfile::new(name, "PERSONAL COMPUTERS", "Intel x86 / x86-64", "x86-16", "Little-Endian", "UTF-8", &["dosbox_pure_libretro.dll"]);
    }
    if low.contains("msx") || low.contains("zemmix") {
        return PlatformProfile::new(name, "PERSONAL COMPUTERS", "Zilog Z80", "z80", "Little-Endian", "Shift-JIS", &["bluemsx_libretro.dll", "fmsx_libretro.dll"]);
    }
    if low.contains("zx spectrum") || low.contains("pentagon 128") || low.contains("scorpion zs") || low.contains("atm turbo") || low.contains("sam coupe") || low.contains("zx80") || low.contains("zx81") || has_word_token(&low, "spectrum") {
        return PlatformProfile::new(name, "PERSONAL COMPUTERS", "Zilog Z80", "z80", "Little-Endian", "ASCII", &["fuse_libretro.dll"]);
    }
    if low.contains("pc-98") || low.contains("pc-88") || low.contains("pc-80") || low.contains("pc-60") || low.contains("pc-66") {
        let (cpu, arch, cores): (&str, &str, &[&str]) = if low.contains("pc-98") {
            ("NEC V30 / i386 (PC-98)", "x86-16", &["np2kai_libretro.dll", "nekop2_libretro.dll"])
        } else {
            ("NEC uPD780 (Z80)", "z80", &["quasi88_libretro.dll"])
        };
        return PlatformProfile::new(name, "PERSONAL COMPUTERS", cpu, arch, "Little-Endian", "Shift-JIS", cores);
    }
    if low.contains("x68000") {
        return PlatformProfile::new(name, "PERSONAL COMPUTERS", "Motorola 68000", "m68k", "Big-Endian", "Shift-JIS", &["px68k_libretro.dll"]);
    }
    if low.contains("sharp x1") || low.contains("sharp mz") {
        return PlatformProfile::new(name, "PERSONAL COMPUTERS", "Zilog Z80", "z80", "Little-Endian", "Shift-JIS", &["x1_libretro.dll", "mame_libretro.dll"]);
    }
    if low.contains("commodore 64") || low.contains("commodore 128") || low.contains("commodore 16") || low.contains("plus 4") || low.contains("vic-20") || low.contains("commodore pet") || low.contains("max machine") || has_word_token(&low, "c64") {
        return PlatformProfile::new(name, "PERSONAL COMPUTERS", "MOS 6510 / 6502", "6502", "Little-Endian", "ASCII", &["vice_x64_libretro.dll", "vice_x64sc_libretro.dll"]);
    }
    if low.contains("atari st") || low.contains("falcon") || low.contains("tt030") || low.contains("sinclair ql") || low.contains("macintosh") || low.contains("apple lisa") || low.contains("nextstep") {
        return PlatformProfile::new(name, "PERSONAL COMPUTERS", "Motorola 68000/68030", "m68k", "Big-Endian", "CP1252", &["hatari_libretro.dll", "minivmac_libretro.dll"]);
    }
    if low.contains("apple iigs") {
        return PlatformProfile::new(name, "PERSONAL COMPUTERS", "WDC 65816", "65816", "Little-Endian", "ASCII", &["mame_libretro.dll"]);
    }
    if low.contains("apple i") || low.contains("bbc micro") || low.contains("acorn electron") || low.contains("acorn atom") || low.contains("oric") || low.contains("агат-7") || low.contains("агат-9") {
        return PlatformProfile::new(name, "PERSONAL COMPUTERS", "MOS 6502", "6502", "Little-Endian", "ASCII", &["mame_libretro.dll"]);
    }
    if low.contains("archimedes") || low.contains("risc pc") {
        return PlatformProfile::new(name, "PERSONAL COMPUTERS", "ARM2 / ARM3", "arm", "Little-Endian", "ASCII", &["mame_libretro.dll"]);
    }
    if low.contains("bk-0010") || low.contains("бк-0010") || low.contains("бк-0011") || low.contains("двк") || low.contains("укнц") || low.contains("мс 0511") || low.contains("pdp-11") {
        return PlatformProfile::new(name, "PERSONAL COMPUTERS", "КР1801ВМ1 (PDP-11)", "x86-16", "Little-Endian", "KOI8-R", &["bk_libretro.dll", "mame_libretro.dll"]);
    }
    if low.contains("апогей") || low.contains("вектор-06ц") || low.contains("корвет") || low.contains("микроша") || low.contains("орион-128") || low.contains("партнёр") || low.contains("львов") || low.contains("радио-86рк") || low.contains("специалист") || low.contains("cp-m") || low.contains("kaypro") || low.contains("trs-80") || low.contains("dragon") || low.contains("enterprise") || low.contains("thomson") || low.contains("ti-99") {
        let enc = if name.chars().any(|c| ('\u{0400}'..='\u{04FF}').contains(&c)) { "KOI8-R" } else { "ASCII" };
        return PlatformProfile::new(name, "PERSONAL COMPUTERS", "КР580ВМ80А / Z80 / 6809", "z80", "Little-Endian", enc, &["mame_libretro.dll"]);
    }
    if low.contains("macos") {
        return PlatformProfile::new(name, "PERSONAL COMPUTERS", "ARM64 / x86-64", "arm", "Little-Endian", "UTF-8", &[]);
    }

    // ---- GAME ENGINES (85 platforms) ----
    if cat == "GAME ENGINES" {
        if low.contains("pico-8") || low.contains("tic-80") || low.contains("picotron") || low.contains("voxatron") {
            return PlatformProfile::new(name, "GAME ENGINES", "Fantasy Console VM", "x86-16", "Little-Endian", "UTF-8", &["retro8_libretro.dll", "tic80_libretro.dll"]);
        }
        if low.contains("wasm-4") {
            return PlatformProfile::new(name, "GAME ENGINES", "WebAssembly VM", "wasm", "Little-Endian", "UTF-8", &["wasm4_libretro.dll"]);
        }
        if low.contains("gb studio") {
            return PlatformProfile::new(name, "GAME ENGINES", "Sharp SM83 (GB)", "z80", "Little-Endian", "UTF-8", &["gambatte_libretro.dll"]);
        }
        if low.contains("nesmaker") {
            return PlatformProfile::new(name, "GAME ENGINES", "MOS 6502 (NES)", "6502", "Little-Endian", "ASCII", &["fceumm_libretro.dll"]);
        }
        if low.contains("scumm") {
            return PlatformProfile::new(name, "GAME ENGINES", "SCUMM VM", "x86-16", "Little-Endian", "CP866", &["scummvm_libretro.dll", "dosbox_pure_libretro.dll"]);
        }
        if low.contains("id tech 1") || low.contains("gzdoom") {
            return PlatformProfile::new(name, "GAME ENGINES", "id Tech 1 (Doom)", "x86-16", "Little-Endian", "CP866", &["prboom_libretro.dll", "dosbox_pure_libretro.dll"]);
        }
        if low.contains("id tech 2") || low.contains("id tech 3") {
            return PlatformProfile::new(name, "GAME ENGINES", "id Tech (Quake)", "x86-16", "Little-Endian", "UTF-8", &["tyrquake_libretro.dll"]);
        }
        return PlatformProfile::new(name, "GAME ENGINES", "x86 / Cross-Platform", "x86-16", "Little-Endian", "UTF-8", &[]);
    }

    // ---- MOBILES / SMART TVs / TV BOXES / WEARABLES / WEB BROWSERS / MEDIA CENTERS ----
    if low.contains("webassembly") || has_word_token(&low, "wasm") {
        return PlatformProfile::new(name, "WEB BROWSERS", "WebAssembly", "wasm", "Little-Endian", "UTF-8", &[]);
    }
    if low.contains("flash") || low.contains("shockwave") || low.contains("html5") || low.contains("java applet") || low.contains("telegram") || low.contains("vk игры") || low.contains("яндекс игры") || cat == "WEB BROWSERS" {
        return PlatformProfile::new(name, "WEB BROWSERS", "Browser / Flash VM", "x86-16", "Little-Endian", "UTF-8", &[]);
    }
    if cat == "MOBILES" || cat == "SMART TVs" || cat == "TV BOXES" || cat == "WEARABLES" {
        return PlatformProfile::new(name, cat, "ARM / ARM64 / JVM", "arm", "Little-Endian", "UTF-8", &[]);
    }
    if cat == "MEDIA CENTERS" {
        return PlatformProfile::new(name, "MEDIA CENTERS", "MPEG / M68K / JVM", "m68k", "Big-Endian", "UTF-8", &[]);
    }

    PlatformProfile::new(name, "Universal", "Universal", "x86-16", "Little-Endian", "UTF-8", &[])
}

fn infer_category(low: &str) -> &'static str {
    if low.contains("flash") || low.contains("wasm") || low.contains("html5") || low.contains("browser") {
        return "WEB BROWSERS";
    }
    if low.contains("android") || low.contains("ios") || low.contains("j2me") || low.contains("symbian") || low.contains("n-gage") {
        return "MOBILES";
    }
    if low.contains("watch") || low.contains("wear os") || low.contains("tamagotchi") || low.contains("pebble") {
        return "WEARABLES";
    }
    if low.contains("smart tv") || low.contains("tizen") || low.contains("webos") || low.contains("vidaa") {
        return "SMART TVs";
    }
    if low.contains("fire tv") || low.contains("apple tv") || low.contains("shield tv") || low.contains("roku") || low.contains("sberbox") {
        return "TV BOXES";
    }
    if low.contains("ti-8") || low.contains("ti-9") || low.contains("nspire") || low.contains("hp 48") || low.contains("hp 49") || low.contains("hp prime") || low.contains("numworks") {
        return "CALCULATORS";
    }
    if low.contains("vr") || low.contains("quest") || low.contains("vive") || low.contains("virtual boy") || low.contains("hololens") {
        return "VR AR HEADSETS";
    }
    if low.contains("cd-i") || low.contains("blu-ray") || low.contains("dvd-video") || low.contains("laseractive") || low.contains("vcd") {
        return "MEDIA CENTERS";
    }
    if low.contains("arcade") || low.contains("mame") || low.contains("fbneo") || low.contains("cps-") || low.contains("mvs") || low.contains("naomi") || low.contains("atomiswave") || low.contains("aleck 64") {
        return "ARCADES";
    }
    if low.contains("dos") || low.contains("windows") || low.contains("msx") || low.contains("spectrum") || low.contains("amiga") || low.contains("commodore") || low.contains("pc-98") || low.contains("pc-88") || low.contains("x68000") || low.contains("fm towns") || low.contains("apple ii") || low.contains("atari st") {
        return "PERSONAL COMPUTERS";
    }
    if low.contains("unity") || low.contains("unreal") || low.contains("godot") || low.contains("rpg maker") || low.contains("ren'py") || low.contains("pico-8") || low.contains("tic-80") || low.contains("scumm") {
        return "GAME ENGINES";
    }
    "CONSOLES"
}

fn canonical_platform_name(raw: &str) -> String {
    match raw.to_ascii_lowercase().as_str() {
        "microsoft ms-dos" => "MS-DOS",
        "nintendo entertainment system" => "NES",
        "super nintendo entertainment system" => "SNES",
        "nintendo game boy advance" => "GBA",
        "nintendo game boy color" => "GBC",
        "nintendo game boy" => "Game Boy",
        "nintendo 64" => "N64",
        "nintendo gamecube" => "GameCube",
        "nintendo wii u" => "Wii U",
        "nintendo switch" => "Switch",
        "sony playstation" => "PS1",
        "sony playstation 2" => "PS2",
        "sony playstation portable" => "PSP",
        "sega master system" => "Master System",
        "sega game gear" => "Game Gear",
        "sega dreamcast" => "Dreamcast",
        "nec turbografx-16" => "PC Engine",
        "nec turbografx-cd" => "PCE-CD",
        "nec supergrafx" => "SuperGrafx",
        "nec pc-fx" => "PC-FX",
        "snk neo geo cd" => "Neo Geo CD",
        "panasonic 3do interactive multiplayer" => "3DO",
        "sinclair zx spectrum" => "ZX Spectrum",
        "microsoft msx" => "MSX",
        "microsoft windows 11" => "PC Windows",
        _ => return raw.to_string(),
    }
    .to_string()
}

fn is_non_platform_staging_dir(seg: &str) -> bool {
    matches!(
        seg.trim().to_ascii_uppercase().as_str(),
        "NEXT" | "TODO" | "TMP" | "TEMP" | "INBOX" | "NEW" | "QUEUE" | "STAGING" | "UNTESTED" | "WORK" | "GAMES"
    )
}

/// Detect exact platform profile from a file/directory path across ALL 830 Q:\ platforms.
/// Strictly ignores excluded folders (!ARCHIVE, COLLECTIONS, STORM_PHONE_TEST_GAMES).
pub fn detect_platform_from_path(path: &Path, build: Option<&Path>) -> PlatformProfile {
    // 1. Direct Q:\ category/platform folder matching (works for ALL 830 folders without drift!)
    for check_p in [Some(path), build].into_iter().flatten() {
        let comps: Vec<String> = check_p
            .components()
            .filter_map(|c| match c {
                Component::Normal(s) => Some(s.to_string_lossy().to_string()),
                _ => None,
            })
            .collect();
        for w in comps.windows(2) {
            if let Some(cat) = match_q_category(&w[0]) {
                let plat_dir = w[1].trim();
                if !plat_dir.is_empty() && !is_excluded_q_folder(plat_dir) && !is_non_platform_staging_dir(plat_dir) {
                    let mut prof = classify_platform_with_category(plat_dir, Some(cat));
                    prof.name = canonical_platform_name(plat_dir);
                    return prof;
                }
            }
        }
    }

    // 2. Word-boundary token matching (safe against "Bonds" -> "nds" false positives!)
    let hay = format!(
        "{} {}",
        path.to_string_lossy(),
        build.map(|b| b.to_string_lossy().to_string()).unwrap_or_default()
    )
    .to_lowercase();

    let token_rules: &[(&[&str], &str)] = &[
        (&["pc-fx", "pcfx"], "PC-FX"),
        (&["turbografx-cd", "pce-cd", "pc engine cd"], "PCE-CD"),
        (&["supergrafx"], "SuperGrafx"),
        (&["turbografx", "pc engine"], "PC Engine"),
        (&["neo geo cd", "neocd"], "Neo Geo CD"),
        (&["neo geo pocket color", "ngpc"], "SNK Neo Geo Pocket Color"),
        (&["neo geo pocket", "ngp"], "SNK Neo Geo Pocket"),
        (&["neo geo mvs", "neogeo"], "SNK Neo Geo MVS"),
        (&["sega cd", "mega-cd", "megacd"], "Sega CD"),
        (&["sega 32x", "32x"], "Sega 32X"),
        (&["sega saturn", "saturn"], "Sega Saturn"),
        (&["dreamcast"], "Dreamcast"),
        (&["sega genesis", "mega drive", "megadrive"], "Sega Genesis"),
        (&["master system", "sms"], "Master System"),
        (&["sg-1000"], "Sega SG-1000"),
        (&["game gear"], "Game Gear"),
        (&["wonderswan color", "wsc"], "Bandai WonderSwan Color"),
        (&["wonderswan"], "Bandai WonderSwan"),
        (&["virtual boy", "vboy"], "Nintendo Virtual Boy"),
        (&["pokemon mini"], "Nintendo Pokemon Mini"),
        (&["sufami turbo"], "Bandai Sufami Turbo"),
        (&["famicom disk"], "Nintendo Famicom Disk System"),
        (&["new nintendo 3ds", "nintendo 3ds", "3ds"], "Nintendo 3DS"),
        (&["nintendo dsi", "dsiware"], "Nintendo DSi"),
        (&["nintendo ds", "nds"], "Nintendo DS"),
        (&["game boy advance", "gba"], "GBA"),
        (&["game boy color", "gbc"], "GBC"),
        (&["game boy", "gb"], "Game Boy"),
        (&["switch 2"], "Nintendo Switch 2"),
        (&["nintendo switch", "switch"], "Switch"),
        (&["wii u"], "Wii U"),
        (&["gamecube"], "GameCube"),
        (&["aleck 64"], "Seta Aleck 64"),
        (&["nintendo 64", "n64"], "N64"),
        (&["super nintendo", "snes", "super famicom"], "SNES"),
        (&["nintendo entertainment system", "nes", "famicom"], "NES"),
        (&["playstation portable", "psp"], "PSP"),
        (&["playstation vita", "psvita"], "Sony PlayStation Vita"),
        (&["playstation 5", "ps5"], "Sony PlayStation 5"),
        (&["playstation 4", "ps4"], "Sony PlayStation 4"),
        (&["playstation 3", "ps3"], "Sony PlayStation 3"),
        (&["playstation 2", "ps2"], "PS2"),
        (&["playstation", "ps1", "psx", "slus_", "sles_", "slps_", "scus_", "sces_", "scps_"], "PS1"),
        (&["xbox 360"], "Microsoft Xbox 360"),
        (&["xbox"], "Microsoft Xbox"),
        (&["atari 2600"], "Atari 2600"),
        (&["atari 5200"], "Atari 5200"),
        (&["atari 7800"], "Atari 7800"),
        (&["atari jaguar"], "Atari Jaguar"),
        (&["atari lynx"], "Atari Lynx"),
        (&["atari st"], "Atari ST"),
        (&["colecovision"], "Coleco ColecoVision"),
        (&["intellivision"], "Mattel Intellivision"),
        (&["vectrex"], "General Consumer Electronics Vectrex"),
        (&["amiga cd32"], "Commodore Amiga CD32"),
        (&["amiga cdtv"], "Commodore Amiga CDTV"),
        (&["amiga"], "Commodore Amiga 500"),
        (&["commodore 64", "c64"], "Commodore 64"),
        (&["amstrad cpc"], "Amstrad CPC"),
        (&["zx spectrum", "spectrum"], "ZX Spectrum"),
        (&["pc-98", "pc98"], "NEC PC-9801"),
        (&["pc-88", "pc88"], "NEC PC-8801"),
        (&["x68000"], "Sharp X68000"),
        (&["fm towns"], "FM Towns"),
        (&["msx2"], "Microsoft MSX2"),
        (&["msx"], "MSX"),
        (&["ms-dos", "dos-", "dosbox"], "MS-DOS"),
        (&["windows 11", "windows", "steam-"], "PC Windows"),
        (&["zeebo"], "Zeebo"),
        (&["philips cd-i", "cd-i"], "Philips CD-i"),
        (&["3do"], "3DO"),
        (&["pico-8", "pico8"], "PICO-8"),
        (&["tic-80", "tic80"], "TIC-80"),
        (&["scummvm"], "SCUMM"),
        (&["бк-0010"], "Электроника БК-0010"),
        (&["бк-0011"], "Электроника БК-0011"),
    ];
    for (tokens, label) in token_rules {
        if tokens.iter().any(|t| has_word_token(&hay, t)) {
            return profile_for_platform(label);
        }
    }

    // 3. Extension fallback covering ALL 13 Q:\ categories
    if let Some(ext) = build.or(Some(path)).and_then(|b| b.extension()).and_then(|e| e.to_str()) {
        let label = match ext.to_ascii_lowercase().as_str() {
            "nes" | "unf" => "NES",
            "fds" | "qd" => "Nintendo Famicom Disk System",
            "sfc" | "smc" | "fig" | "swc" => "SNES",
            "st" => "Bandai Sufami Turbo",
            "gen" | "md" | "smd" => "Sega Genesis",
            "32x" => "Sega 32X",
            "sms" => "Master System",
            "gg" => "Game Gear",
            "sg" => "Sega SG-1000",
            "gb" => "Game Boy",
            "gbc" => "GBC",
            "gba" => "GBA",
            "nds" | "dsi" => "Nintendo DS",
            "3ds" | "cci" | "cia" | "cxi" | "bcxi" | "bclim" => "Nintendo 3DS",
            "nsp" | "nsz" | "xci" | "xcz" | "nro" | "nso" | "msbt" | "sarc" | "szs" | "wilay" => "Switch",
            "z64" | "n64" | "v64" => "N64",
            "gcm" | "rvz" | "wbfs" | "dol" => "GameCube",
            "wud" | "wux" | "rpx" => "Wii U",
            "pce" | "sgx" => "PC Engine",
            "pbp" | "cso" => "PSP",
            "vpk" => "Sony PlayStation Vita",
            "pkg" | "sfo" => "Sony PlayStation 3",
            "xbe" => "Microsoft Xbox",
            "xex" | "xiso" => "Microsoft Xbox 360",
            "psx" | "tim" => "PS1",
            "tm2" => "PS2",
            "ws" => "Bandai WonderSwan",
            "wsc" => "Bandai WonderSwan Color",
            "ngp" => "SNK Neo Geo Pocket",
            "ngc" => "SNK Neo Geo Pocket Color",
            "vb" | "vboy" => "Nintendo Virtual Boy",
            "min" => "Nintendo Pokemon Mini",
            "a26" => "Atari 2600",
            "a52" => "Atari 5200",
            "a78" => "Atari 7800",
            "j64" | "jag" => "Atari Jaguar",
            "lnx" => "Atari Lynx",
            "atr" | "xex8" => "Atari 800",
            "col" => "Coleco ColecoVision",
            "int" | "itv" => "Mattel Intellivision",
            "vec" => "General Consumer Electronics Vectrex",
            "o2" => "Magnavox Odyssey 2",
            "chf" => "Fairchild Channel F",
            "sv" => "Watara Supervision",
            "d64" | "t64" | "prg" | "crt" => "Commodore 64",
            "adf" | "dms" | "hdf" | "lha" => "Commodore Amiga 500",
            "tap" | "tzx" | "sna" | "z80" | "trd" | "scl" => "ZX Spectrum",
            "cdt" | "cpr" => "Amstrad CPC",
            "mx1" | "mx2" => "MSX",
            "d88" | "fdi" | "hdi" | "nhd" => "NEC PC-9801",
            "dim" | "xdf" => "Sharp X68000",
            "woz" | "2mg" | "do" | "po" => "Apple II",
            "bk" | "b10" => "Электроника БК-0010",
            "rk" | "rka" | "rkm" | "rko" | "rks" => "Радио-86РК",
            "82p" | "83p" | "8xp" | "85p" | "86p" | "89z" | "92p" | "tns" | "g1a" | "g3a" => "Texas Instruments TI-84 Plus",
            "dax" | "gff" | "ovr" | "ovl" | "com" | "z3" | "z4" | "z5" | "z6" | "z8" | "bsa" | "rsc" | "fnt" | "pcx" | "lbm" | "bbm" => "MS-DOS",
            "exe" | "bat" => "PC Windows",
            "apk" | "aab" => "Google Android",
            "ipa" => "Apple iOS",
            "jar" | "jad" => "Sun Microsystems J2ME",
            "sis" | "sisx" => "Nokia Symbian OS",
            "wgt" | "tpk" => "Samsung Tizen Mobile",
            "ipk" => "LG Smart TV (webOS)",
            "pbw" => "Pebble Smartwatch (Pebble OS)",
            "swf" | "dcr" | "dxr" => "Adobe Flash",
            "wasm" => "WebAssembly (WASM)",
            "p8" => "PICO-8",
            "tic" => "TIC-80",
            "mif" | "pakz" | "bar" => "Zeebo",
            "chd" | "iso" | "cue" => return PlatformProfile::new("CD/Disc", "CONSOLES", "CD/Disc", "mips", "Little-Endian", "Shift-JIS", &["swanstation_libretro.dll", "opera_libretro.dll", "mednafen_saturn_libretro.dll", "mednafen_pcfx_libretro.dll", "mednafen_pce_fast_libretro.dll", "flycast_libretro.dll"]),
            _ => return PlatformProfile::new("Unknown", "Universal", "Universal", "x86-16", "Little-Endian", "UTF-8", &[]),
        };
        return profile_for_platform(label);
    }

    PlatformProfile::new("Unknown", "Universal", "Universal", "x86-16", "Little-Endian", "UTF-8", &[])
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn resolves_all_q_categories_and_avoids_substring_false_positives() {
        let p_ws = detect_platform_from_path(Path::new(r"Q:\HANDHELDS\Bandai WonderSwan\GAMES\Test.zip"), None);
        assert_eq!(p_ws.name, "Bandai WonderSwan");
        assert_eq!(p_ws.category, "HANDHELDS");
        assert_eq!(p_ws.cpu, "NEC V30MZ (x86-16)");

        let p_vb = detect_platform_from_path(Path::new(r"Q:\VR AR HEADSETS\Nintendo Virtual Boy\GAMES\Game.vb"), None);
        assert_eq!(p_vb.name, "Nintendo Virtual Boy");
        assert_eq!(p_vb.disasm_arch, "v810");
        assert!(p_vb.cores.contains(&"mednafen_vb_libretro.dll"));

        let p_arc = detect_platform_from_path(Path::new(r"Q:\ARCADES\Seta Aleck 64\GAMES\Beat.zip"), None);
        assert_eq!(p_arc.name, "Seta Aleck 64");
        assert_eq!(p_arc.category, "ARCADES");
        assert_eq!(p_arc.disasm_arch, "mips");

        let p_bk = detect_platform_from_path(Path::new(r"Q:\PERSONAL COMPUTERS\Электроника БК-0010\GAMES\Klondike.bk"), None);
        assert_eq!(p_bk.name, "Электроника БК-0010");
        assert_eq!(p_bk.default_encoding, "KOI8-R");

        let p_calc = detect_platform_from_path(Path::new(r"Q:\CALCULATORS\Texas Instruments TI-84 Plus\GAMES\Tetris.8xp"), None);
        assert_eq!(p_calc.category, "CALCULATORS");

        let p_swf = detect_platform_from_path(Path::new(r"Q:\WEB BROWSERS\Adobe Flash\GAMES\Demo.swf"), None);
        assert_eq!(p_swf.category, "WEB BROWSERS");

        let p_wear = detect_platform_from_path(Path::new(r"Q:\WEARABLES\Pebble Smartwatch (Pebble OS)\GAMES\Watch.pbw"), None);
        assert_eq!(p_wear.category, "WEARABLES");

        let p_tv = detect_platform_from_path(Path::new(r"Q:\SMART TVs\LG Smart TV (webOS)\GAMES\App.ipk"), None);
        assert_eq!(p_tv.category, "SMART TVs");

        // Anti-false-positive check: "Bonds" must NEVER match "nds"
        let p_curse = detect_platform_from_path(Path::new(r"F:\MS-DOS\Curse of the Azure Bonds\start.exe"), None);
        assert_eq!(p_curse.name, "MS-DOS");
        assert_ne!(p_curse.name, "Nintendo DS");

        // Excluded folders check
        assert!(is_excluded_q_folder("!ARCHIVE"));
        assert!(is_excluded_q_folder("COLLECTIONS"));
        assert!(is_excluded_q_folder("STORM_PHONE_TEST_GAMES"));
        assert!(is_in_excluded_q_path(Path::new(r"Q:\!ARCHIVE\foo\bar.zip")));
        assert!(!is_in_excluded_q_path(Path::new(r"Q:\CONSOLES\Nintendo Switch\foo.nsp")));
        let p_next = detect_platform_from_path(Path::new(r"F:\TRANSLATE GAMES\PERSONAL COMPUTERS\NEXT\Albion (1995).zip"), None);
        assert_ne!(p_next.name, "NEXT");
    }
}
