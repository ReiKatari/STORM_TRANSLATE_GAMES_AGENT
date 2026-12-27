use serde::{Deserialize, Serialize};

pub const CURRENT_RULES_VERSION: u32 = 3560;
pub const CURRENT_BLOCKS_COUNT: u32 = 160;
pub const CURRENT_LINTER_CHECKS: u32 = 234;
pub const APP_NAME: &str = "STORM TRANSLATE GAMES AGENT";
pub const SHORT_BRAND: &str = "STORM TG AGENT";

#[derive(Debug, Clone, Serialize, Deserialize)]
#[serde(default)]
pub struct AppSettings {
    pub theme: String,
    pub accent: String,
    pub font: String,
    pub scale: String,
    pub language: String,
    pub app_mode: String,
    pub always_on_top: bool,
    pub target_level: String,
    pub all_files: bool,
    pub run_beyond_rules: bool,
    pub run_spec_free_python_visual: bool,
    pub silent_bg: bool,
    pub tools_dir: String,
    pub translate_root: String,
    pub python_exe: String,
    pub agy_exe: String,
    pub translator_provider: String,
    pub translator_model: String,
    pub translator_api_key: String,
    pub translator_endpoint: String,
    pub translator_source_lang: String,
    pub translator_target_lang: String,
    pub translator_use_glossary: bool,
    pub translator_respect_bytes: bool,
    #[serde(default)]
    pub translator_custom_prompt: String,
    #[serde(default = "default_true")]
    pub translator_use_tm: bool,
    #[serde(default = "default_true")]
    pub close_to_tray: bool,
    #[serde(default = "default_true")]
    pub auto_check_updates: bool,
    #[serde(default)]
    pub sidebar_collapsed: bool,
    #[serde(default = "default_modal_w")]
    pub settings_modal_w: u32,
    #[serde(default = "default_modal_h")]
    pub settings_modal_h: u32,
    #[serde(default)]
    pub skipped_update_version: String,
    #[serde(default = "default_schema_version")]
    pub schema_version: u32,
    #[serde(default)]
    pub retroarch_path: String,
    #[serde(default = "default_true")]
    pub sync_ecosystem_profile: bool,
    #[serde(default)]
    pub window_x: Option<i32>,
    #[serde(default)]
    pub window_y: Option<i32>,
    #[serde(default)]
    pub window_w: Option<u32>,
    #[serde(default)]
    pub window_h: Option<u32>,
    #[serde(default)]
    pub window_maximized: bool,
}

fn default_schema_version() -> u32 { 3 }

fn default_modal_w() -> u32 { 920 }
fn default_modal_h() -> u32 { 748 }

impl Default for AppSettings {
    fn default() -> Self {
        Self {
            theme: "midnight".to_string(),
            accent: "#8B5CF6".to_string(),
            font: "Century Gothic".to_string(),
            scale: "auto".to_string(),
            language: "auto".to_string(),
            app_mode: "qa".to_string(),
            always_on_top: false,
            target_level: "Q18".to_string(),
            all_files: true,
            run_beyond_rules: true,
            run_spec_free_python_visual: true,
            silent_bg: true,
            tools_dir: detect_default_tools_dir(),
            translate_root: r"F:\TRANSLATE GAMES".to_string(),
            python_exe: detect_default_python_exe(),
            agy_exe: detect_default_agy_exe(),
            translator_provider: "auto".to_string(),
            translator_model: String::new(),
            translator_api_key: String::new(),
            translator_endpoint: String::new(),
            translator_source_lang: "auto".to_string(),
            translator_target_lang: "ru".to_string(),
            translator_use_glossary: true,
            translator_respect_bytes: true,
            translator_custom_prompt: String::new(),
            translator_use_tm: true,
            close_to_tray: true,
            auto_check_updates: true,
            sidebar_collapsed: false,
            settings_modal_w: 920,
            settings_modal_h: 748,
            skipped_update_version: String::new(),
            schema_version: default_schema_version(),
            retroarch_path: String::new(),
            sync_ecosystem_profile: true,
            window_x: None,
            window_y: None,
            window_w: None,
            window_h: None,
            window_maximized: false,
        }
    }
}

pub fn detect_default_tools_dir() -> String {
    let primary = r"F:\STORM STANDARTS\STORM LOCALIZATIONS\05_tools";
    if std::path::Path::new(primary).is_dir() {
        return primary.to_string();
    }
    let fallback = r"F:\STORM ALL PROJECTS\tools";
    if std::path::Path::new(fallback).is_dir() {
        return fallback.to_string();
    }
    primary.to_string()
}

pub fn detect_default_python_exe() -> String {
    if let Ok(path_var) = std::env::var("PATH") {
        for dir in std::env::split_paths(&path_var) {
            if !dir.is_absolute() {
                continue;
            }
            let lower = dir.to_string_lossy().to_ascii_lowercase();
            if lower.contains("windowsapps") {
                continue;
            }
            let cand = dir.join("python.exe");
            if cand.is_file() {
                return cand.to_string_lossy().to_string();
            }
        }
    }
    if let Ok(local) = std::env::var("LOCALAPPDATA") {
        for ver in ["Python313", "Python312", "Python311", "Python310"] {
            let cand = std::path::PathBuf::from(&local)
                .join("Programs")
                .join("Python")
                .join(ver)
                .join("python.exe");
            if cand.is_file() {
                return cand.to_string_lossy().to_string();
            }
        }
    }
    if let Ok(pf) = std::env::var("ProgramFiles") {
        for ver in ["Python313", "Python312", "Python311", "Python310"] {
            let cand = std::path::PathBuf::from(&pf).join(ver).join("python.exe");
            if cand.is_file() {
                return cand.to_string_lossy().to_string();
            }
        }
    }
    for ver in ["Python313", "Python312", "Python311", "Python310"] {
        let cand = std::path::PathBuf::from(format!(r"C:\{ver}\python.exe"));
        if cand.is_file() {
            return cand.to_string_lossy().to_string();
        }
    }
    "python".to_string()
}

pub fn detect_default_agy_exe() -> String {
    if let Ok(local) = std::env::var("LOCALAPPDATA") {
        let p = std::path::PathBuf::from(local).join("agy").join("bin").join("agy.EXE");
        if p.is_file() {
            return p.to_string_lossy().to_string();
        }
    }
    "agy".to_string()
}

#[derive(Debug, Clone, Copy, Serialize)]
pub struct GateMeta {
    pub id: &'static str,
    pub name_ru: &'static str,
    pub name_en: &'static str,
    pub min_level: &'static str,
    pub tool: &'static str,
    pub primary_dim: &'static str,
}

pub const ALL_GATES: &[GateMeta] = &[
    GateMeta { id: "G-RULES", name_ru: "Целостность правил", name_en: "Rules integrity", min_level: "Q1", tool: "storm_rules.py", primary_dim: "14_build_binary_hygiene" },
    GateMeta { id: "G-TEXT", name_ru: "Линтер текста (234)", name_en: "Text linter (234)", min_level: "Q1", tool: "storm_lqa_linter.py", primary_dim: "01_text_grammar_style" },
    GateMeta { id: "G-ZERO-OCCLUSION", name_ru: "Нулевое перекрытие RGBA", name_en: "Zero occlusion RGBA", min_level: "Q1", tool: "storm_zero_occlusion_linter.py", primary_dim: "33_zero_occlusion_rgba_and_vlm_guard" },
    GateMeta { id: "G-FIDELITY-LOCK", name_ru: "Fidelity Lock и style_dna", name_en: "Fidelity lock", min_level: "Q1", tool: "storm_fidelity_lock_linter.py", primary_dim: "34_visual_typographic_geometric_fidelity_lock" },
    GateMeta { id: "G-SELECTION-HIGHLIGHT", name_ru: "Полное выделение меню", name_en: "Full selection highlight", min_level: "Q1", tool: "storm_selection_and_total_parity_linter.py", primary_dim: "36_full_selection_highlight_and_q13_ultimate" },
    GateMeta { id: "G-ARTIST-PARITY", name_ru: "Паритет Художника (2px)", name_en: "Artist parity", min_level: "Q1", tool: "storm_artist_parity_linter.py", primary_dim: "37_artist_redraw_font_parity_and_art_director" },
    GateMeta { id: "G-LINGUISTIC-LAYOUT", name_ru: "Лингво-разметка и ввод", name_en: "Linguistic layout QA", min_level: "Q1", tool: "storm_linguistic_layout_qa_agent.py", primary_dim: "38_cyrillic_anatomy_layout_flow_dual_input_and_engineering" },
    GateMeta { id: "G-VIEWPORT-OVERFLOW", name_ru: "Границы вьюпорта и OCR", name_en: "Viewport overflow", min_level: "Q1", tool: "storm_viewport_overflow_linter.py", primary_dim: "39_viewport_overflow_pixel_budget_and_ocr_completeness" },
    GateMeta { id: "G-CYRILLIC-METRICS", name_ru: "Метрики выносных зон", name_en: "Cyrillic descender metrics", min_level: "Q1", tool: "storm_q16_precision_linter.py", primary_dim: "40_cyrillic_metrics_and_extensions_lock" },
    GateMeta { id: "G-ANTI-CONFUSABLE", name_ru: "Различимость глифов", name_en: "Anti-confusable glyphs", min_level: "Q1", tool: "storm_q16_precision_linter.py", primary_dim: "41_anti_confusable_glyph_distinguishability" },
    GateMeta { id: "G-UI-LAYOUT-GEOMETRY", name_ru: "Единство шрифта и 0 коллизий", name_en: "UI layout geometry", min_level: "Q1", tool: "storm_q16_precision_linter.py", primary_dim: "42_menu_font_uniformity_widen_first_and_zero_collision" },
    GateMeta { id: "G-CONTEXT-GRAMMAR", name_ru: "Контекст UI, род и падежи", name_en: "Context and grammar", min_level: "Q1", tool: "storm_q16_precision_linter.py", primary_dim: "43_full_context_gender_grammar_and_q16_absolute" },
    GateMeta { id: "G-STAT-BLOCK-UNIFORMITY", name_ru: "Единый шрифт блоков статов", name_en: "Stat-block uniformity", min_level: "Q1", tool: "storm_q16_precision_linter.py", primary_dim: "44_stat_block_font_uniformity" },
    GateMeta { id: "G-LABEL-VALUE-LAYOUT", name_ru: "Разделение подпись-число", name_en: "Label-value layout", min_level: "Q1", tool: "storm_q16_precision_linter.py", primary_dim: "45_label_value_separation_and_right_align" },
    GateMeta { id: "G-GLYPH-SIDEBEARING", name_ru: "Симметрия апрошей (LSB/RSB)", name_en: "Glyph sidebearing symmetry", min_level: "Q1", tool: "storm_q16_precision_linter.py", primary_dim: "46_glyph_sidebearing_optical_symmetry" },
    GateMeta { id: "G-LITERARY-RPG-TERMS", name_ru: "Полные RPG-термины и падежи", name_en: "Literary RPG terms", min_level: "Q1", tool: "storm_q16_precision_linter.py", primary_dim: "47_literary_rpg_terms_and_q17_transcendent" },
    GateMeta { id: "G-FONT", name_ru: "Шрифты и глифы", name_en: "Fonts and glyphs", min_level: "Q2", tool: "storm_font_auditor.py", primary_dim: "04_fonts_glyphs" },
    GateMeta { id: "G-TEXTURE", name_ru: "OCR текстур и HUD", name_en: "Texture OCR and HUD", min_level: "Q2", tool: "storm_texture_ocr_scanner.py", primary_dim: "06_textures_ui_hud" },
    GateMeta { id: "G-LOGO", name_ru: "Логотипы и паритет", name_en: "Logos and parity", min_level: "Q2", tool: "storm_logo_registry.py", primary_dim: "07_logos_palettes_previews" },
    GateMeta { id: "G-PALETTE", name_ru: "Палитры 1G", name_en: "1G palettes", min_level: "Q2", tool: "storm_dual_quality_gate.py", primary_dim: "07_logos_palettes_previews" },
    GateMeta { id: "G-ART-PRESERVATION", name_ru: "Защита фона и арта", name_en: "Art preservation", min_level: "Q2", tool: "storm_grandmaster_auditors.py", primary_dim: "21_art_preservation_ui_symmetry" },
    GateMeta { id: "G-TOTAL-ASSET-PARITY", name_ru: "100% паритет ассетов", name_en: "Total asset parity", min_level: "Q2", tool: "storm_selection_and_total_parity_linter.py", primary_dim: "35_total_asset_parity_logo_texture_100pct" },
    GateMeta { id: "G-SERIALIZATION", name_ru: "Ключи сериализации ПК", name_en: "PC serialization keys", min_level: "Q2", tool: "storm_pc_launcher_auditor.py", primary_dim: "31_serialization_keys_and_pc_resources" },
    GateMeta { id: "G-LIVEBOOT", name_ru: "Живой запуск", name_en: "Live boot", min_level: "Q3", tool: "storm_live_boot.py", primary_dim: "11_boot_load_fps" },
    GateMeta { id: "G-LAYOUT", name_ru: "Разметка скриншотов", name_en: "Screenshot layout", min_level: "Q3", tool: "storm_layout_auditor.py", primary_dim: "03_alignment_tables_fullwords" },
    GateMeta { id: "G-DESKTOP-UI", name_ru: "Десктопный UI и WinForms", name_en: "Desktop UI bounds", min_level: "Q3", tool: "storm_pc_launcher_auditor.py", primary_dim: "32_desktop_ui_bounds_and_apex_loop" },
    GateMeta { id: "G-REGRESSION", name_ru: "Регрессия и baseline", name_en: "Regression baseline", min_level: "Q4", tool: "storm_regression_bench.py", primary_dim: "14_build_binary_hygiene" },
    GateMeta { id: "G-PREVIEW", name_ru: "Превью логотипа", name_en: "Logo preview", min_level: "Q4", tool: "storm_dual_quality_gate.py", primary_dim: "07_logos_palettes_previews" },
    GateMeta { id: "G-DOS-BOOK", name_ru: "DOS и PDF-книги", name_en: "DOS and books", min_level: "Q4", tool: "storm_dual_quality_gate.py", primary_dim: "14_build_binary_hygiene" },
    GateMeta { id: "G-AV", name_ru: "Озвучка и субтитры", name_en: "AV and subtitles", min_level: "Q4", tool: "storm_dual_quality_gate.py", primary_dim: "05_subtitles_cutscenes_av" },
    GateMeta { id: "G-BINARY", name_ru: "Контрольные суммы ROM", name_en: "ROM binary integrity", min_level: "Q4", tool: "storm_masterclass_auditors.py", primary_dim: "17_binary_pointers_checksums_patches" },
    GateMeta { id: "G-BUGFIX-1G", name_ru: "Багфиксы оригинала 1G", name_en: "1G bugfixes", min_level: "Q4", tool: "storm_grandmaster_auditors.py", primary_dim: "24_bugfix_1g_deep_and_grandmaster" },
    GateMeta { id: "G-TYPOGRAPHY", name_ru: "Кернинг, VWF и OAM", name_en: "Typography and VWF", min_level: "Q5", tool: "storm_masterclass_auditors.py", primary_dim: "18_typography_kerning_vwf_oam" },
    GateMeta { id: "G-LITERARY", name_ru: "Литературная редактура", name_en: "Literary polish", min_level: "Q5", tool: "storm_masterclass_auditors.py", primary_dim: "19_literary_register_plural_terminology" },
    GateMeta { id: "G-NARRATIVE", name_ru: "Сюжет, лор и юмор", name_en: "Narrative and lore", min_level: "Q5", tool: "storm_grandmaster_auditors.py", primary_dim: "22_narrative_plot_lore_logic" },
    GateMeta { id: "G-GOLD", name_ru: "Золотой стандарт Q5", name_en: "Gold Q5 checks", min_level: "Q5", tool: "storm_dual_quality_gate.py", primary_dim: "12_playthrough_to_finale" },
    GateMeta { id: "G-PLAYTHROUGH", name_ru: "Сквозное прохождение", name_en: "Full playthrough", min_level: "Q6", tool: "storm_dual_quality_gate.py", primary_dim: "12_playthrough_to_finale" },
    GateMeta { id: "G-MASTERPIECE", name_ru: "Сертификат Q7", name_en: "Masterpiece Q7", min_level: "Q7", tool: "storm_masterclass_auditors.py", primary_dim: "20_masterpiece_signoff_accessibility" },
    GateMeta { id: "G-GRANDMASTER", name_ru: "Сертификат Q8", name_en: "Grandmaster Q8", min_level: "Q8", tool: "storm_grandmaster_auditors.py", primary_dim: "24_bugfix_1g_deep_and_grandmaster" },
    GateMeta { id: "G-ROMHACK", name_ru: "Инженерия ромхакинга", name_en: "Romhack engineering", min_level: "Q9", tool: "storm_ultra_auditors.py", primary_dim: "25_romhack_hardware_vwf_engineering" },
    GateMeta { id: "G-SOURCE-TRUTH", name_ru: "Первоисточник 1G / JP", name_en: "Primary source JP", min_level: "Q9", tool: "storm_ultra_auditors.py", primary_dim: "26_primary_source_jp_and_polivanov" },
    GateMeta { id: "G-LINGUISTICS-PRO", name_ru: "Динамика RU и MQM 2.0", name_en: "Dynamic RU and MQM", min_level: "Q9", tool: "storm_ultra_auditors.py", primary_dim: "27_dynamic_russian_grammar_and_mqm" },
    GateMeta { id: "G-LEGEND", name_ru: "Сертификат Q9 Legend", name_en: "Legend Q9", min_level: "Q9", tool: "storm_ultra_auditors.py", primary_dim: "28_commercial_editorial_and_legend_q9" },
    GateMeta { id: "G-FIRST-PASS", name_ru: "Чертеж с 1-го раза", name_en: "First-pass blueprint", min_level: "Q10", tool: "storm_ultra_auditors.py", primary_dim: "29_first_pass_zero_defect_blueprint" },
    GateMeta { id: "G-ULTRA", name_ru: "Сертификат Q10 Ultra", name_en: "Ultra Q10", min_level: "Q10", tool: "storm_ultra_auditors.py", primary_dim: "30_ultra_q10_hardware_100pct_signoff" },
    GateMeta { id: "G-APEX", name_ru: "Сертификат Q11 Apex", name_en: "Apex Q11", min_level: "Q11", tool: "storm_ultra_auditors.py", primary_dim: "32_desktop_ui_bounds_and_apex_loop" },
    GateMeta { id: "G-PARAGON", name_ru: "Сертификат Q12 Paragon", name_en: "Paragon Q12", min_level: "Q12", tool: "storm_ultra_auditors.py", primary_dim: "34_visual_typographic_geometric_fidelity_lock" },
    GateMeta { id: "G-ULTIMATE", name_ru: "Сертификат Q13 Ultimate", name_en: "Ultimate Q13", min_level: "Q13", tool: "storm_ultra_auditors.py", primary_dim: "36_full_selection_highlight_and_q13_ultimate" },
    GateMeta { id: "G-SOVEREIGN", name_ru: "Сертификат Q14 Sovereign", name_en: "Sovereign Q14", min_level: "Q14", tool: "storm_ultra_auditors.py", primary_dim: "40_cyrillic_metrics_and_extensions_lock" },
    GateMeta { id: "G-IMMORTAL", name_ru: "Сертификат Q15 Immortal", name_en: "Immortal Q15", min_level: "Q15", tool: "storm_ultra_auditors.py", primary_dim: "42_menu_font_uniformity_widen_first_and_zero_collision" },
    GateMeta { id: "G-ABSOLUTE", name_ru: "Сертификат Q16 Absolute", name_en: "Absolute Q16", min_level: "Q16", tool: "storm_ultra_auditors.py", primary_dim: "43_full_context_gender_grammar_and_q16_absolute" },
    GateMeta { id: "G-TRANSCENDENT", name_ru: "Сертификат Q17 Transcendent", name_en: "Transcendent Q17", min_level: "Q17", tool: "storm_ultra_auditors.py", primary_dim: "47_literary_rpg_terms_and_q17_transcendent" },
    GateMeta { id: "G-EVIDENCE-INTEGRITY", name_ru: "Крипто-целостность улик (K32)", name_en: "Evidence integrity", min_level: "Q18", tool: "storm_pinnacle_auditor.py", primary_dim: "48_evidence_cryptographic_integrity" },
    GateMeta { id: "G-DYNAMIC-INTERPOLATION", name_ru: "Фаззинг интерполяции %s/%d (K33)", name_en: "Dynamic interpolation", min_level: "Q18", tool: "storm_pinnacle_auditor.py", primary_dim: "49_dynamic_interpolation_and_morphology" },
    GateMeta { id: "G-REPRODUCIBLE-ENGINEERING", name_ru: "Воспроизводимая сборка (K34)", name_en: "Reproducible engineering", min_level: "Q18", tool: "storm_pinnacle_auditor.py", primary_dim: "50_pinnacle_engineering_and_council" },
    GateMeta { id: "G-PINNACLE", name_ru: "Сертификат Q18 Pinnacle (K35)", name_en: "Pinnacle Q18", min_level: "Q18", tool: "storm_pinnacle_auditor.py", primary_dim: "50_pinnacle_engineering_and_council" },
];

pub const ALL_DIMENSIONS: &[(&str, &str)] = &[
    ("01_text_grammar_style", "Текст, язык и глоссарий"),
    ("02_wraps_hyphenation", "Переносы и разрывы строк"),
    ("03_alignment_tables_fullwords", "Выравнивание, таблицы и полный вывод"),
    ("04_fonts_glyphs", "Шрифты и глифы"),
    ("05_subtitles_cutscenes_av", "Субтитры в роликах и A/V"),
    ("06_textures_ui_hud", "Текстуры, HUD и интерфейс"),
    ("07_logos_palettes_previews", "Логотипы, палитры и превью"),
    ("08_tutorial_screens", "Экраны обучения и подсказок"),
    ("09_vanilla_1g_bugfixes", "Оригинальные баги разработчиков 1G"),
    ("10_localization_runtime_bugs", "Баги локализации и рантайма"),
    ("11_boot_load_fps", "Загрузка игры и производительность"),
    ("12_playthrough_to_finale", "Прохождение до финала"),
    ("13_all_files_coverage", "Полный охват всех файлов проекта"),
    ("14_build_binary_hygiene", "Сборка, бинарники и гигиена"),
    ("15_branding_input_keyboard", "Брендинг STORM TEAM, раскладка А-Я+Ё и двуязычный ввод"),
    ("16_docs_sorting_multidisc_traceability", "Документация, сортировка А-Я, мультидиски и трассировка блоков"),
    ("17_binary_pointers_checksums_patches", "Бинарная целостность, ROM-суммы, указатели, опкоды и патчи"),
    ("18_typography_kerning_vwf_oam", "Профессиональная типографика, оптический кернинг, VWF и OAM/VRAM"),
    ("19_literary_register_plural_terminology", "Литературная редактура, регистр Ты/Вы, плюрализация и термины"),
    ("20_masterpiece_signoff_accessibility", "Приемка Q7 Masterpiece, доступность UI/субтитров и 4-ролевой контроль"),
    ("21_art_preservation_ui_symmetry", "Чистота фона без заплат, центровка иконок, стиль шрифта 1G и колонки цифр"),
    ("22_narrative_plot_lore_logic", "Соответствие сюжету 1G, логика квестов, канон, хронология и диалоги"),
    ("23_atmosphere_humor_references", "Атмосфера эпохи, юмор, игра слов, отсылки, характеры и живая речь"),
    ("24_bugfix_1g_deep_and_grandmaster", "Глубокий поиск и фикс багов 1G, слепое тестирование и приемка Q8 Grandmaster"),
    ("25_romhack_hardware_vwf_engineering", "Ромхакинг Шедевр/Chief-NET: аппаратные суммы, выравнивание CPU, VWF, DTE/MTE, .tbl и банки"),
    ("26_primary_source_jp_and_polivanov", "Сверка с первоисточником 1G/JP, система Поливанова, регистры и снятие цензуры"),
    ("27_dynamic_russian_grammar_and_mqm", "Динамические строки %s/%d (падежи, род, 1/2/5), Lotcheck/TRC и метрика MQM 2.0"),
    ("28_commercial_editorial_and_legend_q9", "Многоэтапная редактура Snowball/Chief-NET, анти-DeJap, ложные друзья и приемка Q9 Legend"),
    ("29_first_pass_zero_defect_blueprint", "8-опорный предпереводческий чертеж нулевого брака с 1-го прохода и сухой прогон вставки"),
    ("30_ultra_q10_hardware_100pct_signoff", "Приемка Q10 Ultra: MQM=100.0 (0/0/0), 3 прохода на железе, 100% контента и 7-ролевой sign-off"),
    ("31_serialization_keys_and_pc_resources", "Ключи сериализации XML/JSON/INI/.NET #US, BOM, локаль чисел и целостность ресурсов ПК"),
    ("32_desktop_ui_bounds_and_apex_loop", "Геометрия WinForms/Win32/DPI, HTML/PNG-компаньоны, установщик, инспектор и приемка Q11 Apex"),
    ("33_zero_occlusion_rgba_and_vlm_guard", "Нулевое перекрытие фона, RGBA-прозрачность и VLM-гейт (Block 134)"),
    ("34_visual_typographic_geometric_fidelity_lock", "Визуальный, типографический и геометрический Fidelity Lock (Block 135, Q12 Paragon)"),
    ("35_total_asset_parity_logo_texture_100pct", "100% паритет всех текстур, логотипов, вариантов и отказ от поблажек (Block 136)"),
    ("36_full_selection_highlight_and_q13_ultimate", "Полное выделение локализованных пунктов меню и Q13 Ultimate (Block 137)"),
    ("37_artist_redraw_font_parity_and_art_director", "Модуль-Художник, Шрифтовик (2px паритет), Арт-Директор и запрет процедурной сборки (Blocks 138-139)"),
    ("38_cyrillic_anatomy_layout_flow_dual_input_and_engineering", "Анатомия кириллицы, кегль меню, переносы, столбцы, склонения, двойной ввод и багфиксы (Blocks 140-142)"),
    ("39_viewport_overflow_pixel_budget_and_ocr_completeness", "Защита от выхода за край экрана, пиксельный бюджет и полнота OCR (Block 146)"),
    ("40_cyrillic_metrics_and_extensions_lock", "Выносные зоны кириллицы (р/у/ф/д/ц/щ/б/ё/й) и пропорциональная ширина (ъ/ы/ю) (Block 147, K22)"),
    ("41_anti_confusable_glyph_distinguishability", "Различимость сходных символов Э/З/3, Л/П/А, Д/А в обоих регистрах (Block 148, K23)"),
    ("42_menu_font_uniformity_widen_first_and_zero_collision", "Единый шрифт меню/вкладок, расширение окон, 0 обрезки и 0 столкновений с виджетами (Block 149, K24)"),
    ("43_full_context_gender_grammar_and_q16_absolute", "Контекст UI, род говорящего/адресата, 6 падежей, плюрализация, ты/вы и Q16 Absolute (Block 150, K25)"),
    ("44_stat_block_font_uniformity", "Единообразие шрифта и масштаба внутри блоков характеристик (Block 151, K26)"),
    ("45_label_value_separation_and_right_align", "Разделение подпись-число, выравнивание цифр по правому краю и клиренс шкал (Block 152, K27)"),
    ("46_glyph_sidebearing_optical_symmetry", "Оптическая симметрия апрошей (LSB/RSB) в атласе и словах (Block 153, K28)"),
    ("47_literary_rpg_terms_and_q17_transcendent", "Полные литературные RPG-термины, падежи количеств и Q17 Transcendent (Block 154, K29)"),
    ("48_evidence_cryptographic_integrity", "Криптографическая целостность доказательств, SHA-связка и запрет обходов (Block 157, K32)"),
    ("49_dynamic_interpolation_and_morphology", "Фаззинг интерполяции %s/%d, склоняемых слотов и CLDR-плюрализации (Block 158, K33)"),
    ("50_pinnacle_engineering_and_council", "Воспроизводимая сборка, гигиена бинарников, Совет 12 ролей v2 и Q18 Pinnacle (Blocks 159-160, K34-K35)"),
];

pub const ALL_LEVELS: &[(&str, &str)] = &[
    ("Q0", "Q0 Draft"),
    ("Q1", "Q1 Text-Clean"),
    ("Q2", "Q2 Visual-Verified"),
    ("Q3", "Q3 Runtime-Verified"),
    ("Q4", "Q4 Release"),
    ("Q5", "Q5 Gold"),
    ("Q6", "Q6 Platinum"),
    ("Q7", "Q7 Masterpiece"),
    ("Q8", "Q8 Grandmaster"),
    ("Q9", "Q9 Legend"),
    ("Q10", "Q10 Ultra"),
    ("Q11", "Q11 Apex"),
    ("Q12", "Q12 Paragon"),
    ("Q13", "Q13 Ultimate"),
    ("Q14", "Q14 Sovereign"),
    ("Q15", "Q15 Immortal"),
    ("Q16", "Q16 Absolute"),
    ("Q17", "Q17 Transcendent"),
    ("Q18", "Q18 Pinnacle"),
];

pub fn find_gate_meta(id: &str) -> Option<&'static GateMeta> {
    ALL_GATES.iter().find(|g| g.id.eq_ignore_ascii_case(id))
}

#[derive(Debug, Clone, Copy, PartialEq, Eq, Serialize, Deserialize)]
pub struct BBoxPx {
    pub x: u32,
    pub y: u32,
    pub w: u32,
    pub h: u32,
}

#[derive(Debug, Clone, Copy, PartialEq, Eq, Serialize, Deserialize)]
#[serde(rename_all = "snake_case")]
pub enum IssueOrigin {
    Rule,
    BeyondRules,
    Manual,
}

#[derive(Debug, Clone, Copy, PartialEq, Eq, Serialize, Deserialize)]
#[serde(rename_all = "snake_case")]
pub enum IssueSeverity {
    Critical,
    Error,
    Warning,
    Suspected,
}

impl IssueSeverity {
    pub fn rank(self) -> u8 {
        match self {
            IssueSeverity::Critical => 0,
            IssueSeverity::Error => 1,
            IssueSeverity::Warning => 2,
            IssueSeverity::Suspected => 3,
        }
    }

    pub fn label_ru(self) -> &'static str {
        match self {
            IssueSeverity::Critical => "КРИТИЧЕСКАЯ",
            IssueSeverity::Error => "ОШИБКА",
            IssueSeverity::Warning => "ПРЕДУПРЕЖДЕНИЕ",
            IssueSeverity::Suspected => "ПРЕДПОЛАГАЕМАЯ",
        }
    }
}

#[derive(Debug, Clone, Serialize, Deserialize)]
pub struct AuditIssue {
    pub id: String,
    pub pin_number: usize,
    pub code: String,
    pub origin: IssueOrigin,
    pub severity: IssueSeverity,
    pub confidence: u8,
    pub gate: String,
    pub rule: Option<String>,
    pub category: String,
    pub where_loc: String,
    pub message: String,
    pub recommendation: String,
    pub screenshot_id: Option<String>,
    pub evidence_path: Option<String>,
    pub bbox: Option<BBoxPx>,
    pub selected: bool,
}

#[derive(Debug, Clone, Serialize, Deserialize)]
pub struct ScreenshotRecord {
    pub id: String,
    pub filename: String,
    pub source_kind: String,
    pub original_path: String,
    pub annotated_path: Option<String>,
    pub orig_ref_path: Option<String>,
    pub diff_path: Option<String>,
    pub original_url: Option<String>,
    pub annotated_url: Option<String>,
    pub orig_ref_url: Option<String>,
    pub diff_url: Option<String>,
    pub width: u32,
    pub height: u32,
    pub issue_ids: Vec<String>,
    pub error_count: usize,
    pub warning_count: usize,
    pub suspected_count: usize,
    pub selected: bool,
    pub user_note: Option<String>,
}

#[derive(Debug, Clone, Serialize, Deserialize)]
pub struct GateResult {
    pub id: String,
    pub name_ru: String,
    pub status: String,
    pub messages: Vec<String>,
    pub min_level: String,
    pub tool: String,
}

#[derive(Debug, Clone, Serialize, Deserialize)]
pub struct ScorecardDim {
    pub id: String,
    pub name: String,
    pub status: String,
    pub score: f64,
    pub errors: usize,
    pub warnings: usize,
    pub gate_penalties: f64,
}

fn default_true() -> bool {
    true
}

#[derive(Debug, Clone, Serialize, Deserialize, Default)]
pub struct GameTechnicalDossier {
    pub title: String,
    pub source_path: String,
    pub is_file: bool,
    pub file_size_bytes: u64,
    pub file_size_human: String,
    pub sha256_short: Option<String>,
    pub category: String,
    pub platform: String,
    pub cpu: String,
    pub endianness: String,
    pub disasm_arch: String,
    pub engine: String,
    pub format_or_mapper: String,
    pub compression: Vec<String>,
    pub packers: Vec<String>,
    pub encodings: Vec<String>,
    pub checksum_status: String,
    pub banks_count: usize,
    pub pointer_tables_count: usize,
    pub virtual_files_count: usize,
    pub free_space_bytes: u64,
    pub free_space_regions: usize,
    pub texts_total: usize,
    pub texts_fixed_slot: usize,
    pub texts_variable_or_compressed: usize,
    pub textures_count: usize,
    pub texture_formats: Vec<String>,
    pub media_count: usize,
    pub region_locks_count: usize,
    pub original_bugs_count: usize,
    pub recommended_cores: Vec<String>,
    pub containers_found: Vec<String>,
    pub processing_notes: Vec<String>,
}

#[derive(Debug, Clone, Serialize, Deserialize)]
pub struct BatchEntry {
    pub name: String,
    pub path: String,
    pub platform: String,
    pub status: String,
    pub level: Option<String>,
    pub score: Option<f64>,
    pub issues_count: usize,
    #[serde(default)]
    pub category: String,
    #[serde(default)]
    pub engine: String,
    #[serde(default)]
    pub cpu: String,
    #[serde(default)]
    pub endianness: String,
    #[serde(default)]
    pub format_or_mapper: String,
    #[serde(default)]
    pub compression: Vec<String>,
    #[serde(default)]
    pub packers: Vec<String>,
    #[serde(default)]
    pub encodings: Vec<String>,
    #[serde(default)]
    pub file_size_human: String,
    #[serde(default)]
    pub texts_count: Option<usize>,
    #[serde(default)]
    pub textures_count: Option<usize>,
    #[serde(default)]
    pub containers_summary: String,
    #[serde(default)]
    pub notes: String,
    #[serde(default)]
    pub dossier: Option<GameTechnicalDossier>,
}

#[derive(Debug, Clone, Serialize, Deserialize)]
pub struct LogLine {
    pub ts: String,
    pub level: String,
    pub text: String,
}

#[derive(Debug, Clone, Default, Serialize, Deserialize)]
#[serde(default)]
pub struct AuditCoverageSummary {
    pub audit_mode: String,
    pub texts_extracted: usize,
    pub texts_audited: usize,
    pub textures_audited: usize,
    pub binary_checks_run: usize,
    pub live_screens_captured: usize,
    pub ocr_frames_with_text: usize,
    pub lqa_checks_run: usize,
    pub stages_completed: Vec<String>,
    pub stages_skipped: Vec<String>,
}

#[derive(Debug, Clone, Default, Serialize, Deserialize)]
pub struct AuditSession {
    pub session_id: String,
    pub dropped_input: Vec<String>,
    pub game_dir: String,
    pub game_title: String,
    pub platform: String,
    pub is_standalone_file: bool,
    pub is_screenshot_only: bool,
    pub build_path: Option<String>,
    pub build_sha256: Option<String>,
    pub target_level: String,
    pub achieved_level: String,
    pub rules_version_current: u32,
    pub rules_version_audited: Option<u32>,
    pub overall_score: f64,
    pub gates: Vec<GateResult>,
    pub dimensions: Vec<ScorecardDim>,
    pub issues: Vec<AuditIssue>,
    pub screenshots: Vec<ScreenshotRecord>,
    pub contact_sheet_path: Option<String>,
    pub contact_sheet_url: Option<String>,
    pub started_at: String,
    pub finished_at: Option<String>,
    pub duration_ms: u64,
    pub is_running: bool,
    pub progress_pct: u8,
    pub progress_stage: String,
    pub logs: Vec<LogLine>,
    pub last_fix_packet_dir: Option<String>,
    pub last_fix_prompt_path: Option<String>,
    pub batch_queue: Vec<BatchEntry>,
    #[serde(default)]
    pub dossier: Option<GameTechnicalDossier>,
    pub summary_error_count: usize,
    pub summary_warning_count: usize,
    pub summary_beyond_count: usize,
    pub summary_manual_count: usize,
    pub summary_gates_pass: usize,
    pub summary_gates_fail: usize,
    pub summary_gates_na: usize,
    #[serde(default)]
    pub coverage: AuditCoverageSummary,
}

impl AuditSession {
    pub fn recompute_summaries(&mut self) {
        self.summary_error_count = self
            .issues
            .iter()
            .filter(|i| matches!(i.severity, IssueSeverity::Critical | IssueSeverity::Error))
            .count();
        self.summary_warning_count = self
            .issues
            .iter()
            .filter(|i| matches!(i.severity, IssueSeverity::Warning | IssueSeverity::Suspected))
            .count();
        self.summary_beyond_count = self
            .issues
            .iter()
            .filter(|i| i.origin == IssueOrigin::BeyondRules)
            .count();
        self.summary_manual_count = self
            .issues
            .iter()
            .filter(|i| i.origin == IssueOrigin::Manual)
            .count();
        self.summary_gates_pass = self
            .gates
            .iter()
            .filter(|g| g.status.eq_ignore_ascii_case("PASS"))
            .count();
        self.summary_gates_fail = self
            .gates
            .iter()
            .filter(|g| {
                let s = g.status.to_ascii_uppercase();
                s == "FAIL" || s == "CONFIG_MISSING" || s == "INTERNAL_ERROR"
            })
            .count();
        self.summary_gates_na = self
            .gates
            .iter()
            .filter(|g| {
                let s = g.status.to_ascii_uppercase();
                s == "N/A" || s == "NA" || s == "SKIPPED"
            })
            .count();

        // Update screenshot counters
        for shot in &mut self.screenshots {
            shot.issue_ids.clear();
            shot.error_count = 0;
            shot.warning_count = 0;
            shot.suspected_count = 0;
        }
        for issue in &self.issues {
            if let Some(ref sid) = issue.screenshot_id {
                if let Some(shot) = self.screenshots.iter_mut().find(|s| &s.id == sid) {
                    shot.issue_ids.push(issue.id.clone());
                    match issue.severity {
                        IssueSeverity::Critical | IssueSeverity::Error => shot.error_count += 1,
                        IssueSeverity::Warning => shot.warning_count += 1,
                        IssueSeverity::Suspected => shot.suspected_count += 1,
                    }
                }
            }
        }
    }
}

#[derive(Debug, Clone, Serialize, Deserialize)]
pub struct HistoryEntry {
    pub session_id: String,
    pub game_title: String,
    pub game_dir: String,
    pub platform: String,
    pub target_level: String,
    pub achieved_level: String,
    pub overall_score: f64,
    pub errors_count: usize,
    pub beyond_count: usize,
    pub screenshots_count: usize,
    pub audited_at: String,
    pub snapshot_path: String,
}

#[derive(Debug, Clone, Serialize, Deserialize)]
pub struct LibraryGameItem {
    pub title: String,
    pub path: String,
    pub platform: String,
    pub has_qa: bool,
    pub has_glossary: bool,
    pub level: String,
    pub score: Option<f64>,
    pub rules_version_audited: Option<u32>,
    pub is_stale: bool,
    pub captures_count: usize,
}

#[derive(Debug, Clone, Serialize, Deserialize)]
pub struct RuleStats {
    pub rules_count: u32,
    pub blocks_count: u32,
    pub gates_count: u32,
    pub linter_checks: u32,
}

#[derive(Debug, Clone, Serialize, Deserialize)]
pub struct RuleSearchHit {
    pub rule_num: Option<u32>,
    pub title: String,
    pub snippet: String,
}

#[derive(Debug, Clone, Serialize, Deserialize)]
pub struct BinaryPatchOp {
    pub offset: u64,
    pub original_hex: String,
    pub replacement_hex: String,
    pub note: String,
}

#[derive(Debug, Clone, Serialize, Deserialize)]
pub struct StudioTextEntry {
    pub id: String,
    pub index: usize,
    pub source_file: String,
    pub location: String,
    pub encoding: String,
    pub offset: Option<u64>,
    pub max_bytes: Option<usize>,
    pub original: String,
    pub translation: String,
    pub context: String,
    pub status: String,
    pub warnings: Vec<String>,
    pub byte_len: usize,
    #[serde(default)]
    pub pointer_offset: Option<u64>,
    #[serde(default)]
    pub pointer_width: Option<u8>,
    #[serde(default)]
    pub pointer_base: Option<u64>,
    #[serde(default)]
    pub pointer_be: bool,
    #[serde(default)]
    pub container_path: Option<String>,
    #[serde(default)]
    pub review_state: String,
}

#[derive(Debug, Clone, Serialize, Deserialize)]
pub struct StudioTextureEntry {
    pub id: String,
    pub name: String,
    pub source_file: String,
    pub format: String,
    pub rom_offset: Option<u64>,
    pub rom_byte_len: Option<usize>,
    pub width: u32,
    pub height: u32,
    pub original_png_path: String,
    pub edited_png_path: Option<String>,
    pub original_url: Option<String>,
    pub edited_url: Option<String>,
    pub is_modified: bool,
}

#[derive(Debug, Clone, Serialize, Deserialize)]
pub struct SubtitleCue {
    pub index: usize,
    pub start_ms: u64,
    pub end_ms: u64,
    pub original: String,
    pub translation: String,
    pub cps: f32,
    pub warnings: Vec<String>,
}

#[derive(Debug, Clone, Serialize, Deserialize)]
pub struct StudioMediaEntry {
    pub id: String,
    pub name: String,
    pub kind: String,
    pub file_path: String,
    pub media_url: Option<String>,
    pub duration_s: f64,
    pub codec: String,
    pub resolution: Option<String>,
    pub subtitle_path: Option<String>,
    pub cues: Vec<SubtitleCue>,
    pub is_modified: bool,
}

#[derive(Debug, Clone, Serialize, Deserialize)]
pub struct RegionProtectionFinding {
    pub id: String,
    pub kind: String,
    pub platform: String,
    pub title: String,
    pub description: String,
    pub where_loc: String,
    pub can_auto_patch: bool,
    pub enabled: bool,
    pub patch_ops: Vec<BinaryPatchOp>,
    pub guidance: String,
}

#[derive(Debug, Clone, Serialize, Deserialize)]
pub struct OriginalBugFinding {
    pub id: String,
    pub game_match: String,
    pub severity: String,
    pub title: String,
    pub description: String,
    pub root_cause: String,
    pub fix_proposal: String,
    pub can_auto_patch: bool,
    pub enabled: bool,
    pub patch_ops: Vec<BinaryPatchOp>,
}

#[derive(Debug, Clone, Serialize, Deserialize)]
pub struct ProjectCommit {
    pub id: String,
    pub timestamp: String,
    pub message: String,
    pub branch: String,
    pub changed_texts: usize,
    pub changed_textures: usize,
    pub changed_subtitles: usize,
}

#[derive(Debug, Clone, Serialize, Deserialize)]
pub struct BranchSummary {
    pub name: String,
    pub parent: Option<String>,
    pub created_at: String,
    pub commits_count: usize,
    pub modified_texts: usize,
    pub modified_textures: usize,
    pub modified_subtitles: usize,
    pub is_active: bool,
}

#[derive(Debug, Clone, Serialize, Deserialize)]
pub struct BuildSkipDetail {
    pub index: usize,
    pub location: String,
    pub reason: String,
    pub recommendation: String,
    pub byte_len: usize,
    pub max_bytes: usize,
}

#[derive(Debug, Clone, Serialize, Deserialize)]
pub struct StudioBuildResult {
    #[serde(default = "default_true")]
    pub success: bool,
    pub output_path: String,
    pub sha256: String,
    pub branch: String,
    #[serde(default)]
    pub requested_edits: usize,
    pub patched_texts: usize,
    pub patched_textures: usize,
    pub patched_subtitles: usize,
    pub applied_region_patches: usize,
    pub applied_bugfixes: usize,
    #[serde(default)]
    pub skipped_count: usize,
    pub checksum_recalculated: bool,
    #[serde(default)]
    pub failure_reason: Option<String>,
    #[serde(default)]
    pub recommendation: Option<String>,
    #[serde(default)]
    pub skipped_details: Vec<BuildSkipDetail>,
    pub warnings: Vec<String>,
    pub built_at: String,
}

#[derive(Debug, Clone, Serialize, Deserialize)]
pub struct TmEntry {
    pub source: String,
    pub target: String,
    pub source_lang: String,
    pub target_lang: String,
    pub project_title: String,
    pub context: String,
    pub updated_at: String,
    pub usage_count: u32,
}

#[derive(Debug, Clone, Serialize, Deserialize)]
pub struct TmSuggestion {
    pub source: String,
    pub target: String,
    pub score_pct: u8,
    pub project_title: String,
    pub context: String,
}

#[derive(Debug, Clone, Serialize, Deserialize)]
pub struct GlossaryTerm {
    pub id: String,
    pub source: String,
    pub target: String,
    #[serde(default)]
    pub note: String,
    #[serde(default)]
    pub case_sensitive: bool,
    #[serde(default)]
    pub do_not_translate: bool,
}

#[derive(Debug, Clone, Serialize, Deserialize)]
pub struct HexDiffHunk {
    pub offset: u64,
    pub length: usize,
    pub orig_hex: String,
    pub patched_hex: String,
    pub orig_ascii: String,
    pub patched_ascii: String,
}

#[derive(Debug, Clone, Serialize, Deserialize)]
pub struct ArchiveDiffEntry {
    pub path: String,
    pub status: String,
    pub orig_size: u64,
    pub new_size: u64,
    pub orig_crc: u32,
    pub new_crc: u32,
}

#[derive(Debug, Clone, Serialize, Deserialize)]
pub struct HexDiffReport {
    pub is_archive: bool,
    pub orig_size: u64,
    pub patched_size: u64,
    pub orig_crc32: u32,
    pub patched_crc32: u32,
    pub changed_bytes: usize,
    pub hunks: Vec<HexDiffHunk>,
    pub archive_changes: Vec<ArchiveDiffEntry>,
    pub summary: String,
}

#[derive(Debug, Clone, Serialize, Deserialize, Default)]
pub struct CatQaSummary {
    pub inconsistent_groups: usize,
    pub glossary_violations: usize,
    pub number_mismatches: usize,
    pub bracket_mismatches: usize,
    pub space_issues: usize,
    pub approved_count: usize,
    pub review_count: usize,
}

#[derive(Debug, Clone, Serialize, Deserialize)]
pub struct StudioStats {
    pub total_texts: usize,
    pub translated_texts: usize,
    pub warning_texts: usize,
    pub total_textures: usize,
    pub total_media: usize,
    pub region_count: usize,
    pub bugs_count: usize,
    #[serde(default)]
    pub approved_texts: usize,
    #[serde(default)]
    pub review_texts: usize,
    #[serde(default)]
    pub inconsistent_texts: usize,
}

#[derive(Debug, Clone, Serialize, Deserialize)]
pub struct RelativeSearchHit {
    pub offset: u64,
    pub word: String,
    pub base_byte: u8,
    pub alphabet: String,
    pub sample_preview: String,
    pub tbl_content: String,
}

#[derive(Debug, Clone, Serialize, Deserialize, Default)]
pub struct PointerTableInfo {
    pub id: String,
    pub table_offset: u64,
    pub cpu_addr: u64,
    pub count: usize,
    pub ptr_width: u8,
    pub big_endian: bool,
    pub bank: Option<usize>,
    pub target_min: u64,
    pub target_max: u64,
    pub sample_strings: Vec<String>,
}

#[derive(Debug, Clone, Serialize, Deserialize, Default)]
pub struct FreeSpaceRegion {
    pub offset: u64,
    pub cpu_addr: u64,
    pub bank: Option<usize>,
    pub length: usize,
    pub fill_byte: u8,
}

#[derive(Debug, Clone, Serialize, Deserialize, Default)]
pub struct VirtualFileEntry {
    pub path: String,
    pub offset: u64,
    pub size: usize,
    pub lba: Option<u32>,
    pub kind: String,
    pub container: String,
}

#[derive(Debug, Clone, Serialize, Deserialize, Default)]
pub struct BankEntropyInfo {
    pub index: usize,
    pub offset: u64,
    pub size: usize,
    pub entropy: f32,
    pub free_bytes: usize,
    pub classification: String,
}

#[derive(Debug, Clone, Serialize, Deserialize, Default)]
pub struct TblAuditReport {
    pub loaded_path: Option<String>,
    pub total_entries: usize,
    pub cyrillic_upper_present: usize,
    pub cyrillic_lower_present: usize,
    pub missing_cyrillic: Vec<String>,
    pub latin_homoglyphs: Vec<String>,
    pub dte_suggestions: Vec<String>,
}

#[derive(Debug, Clone, Serialize, Deserialize, Default)]
pub struct ReAnalysisReport {
    pub architecture: String,
    pub cpu: String,
    pub endianness: String,
    pub format_name: String,
    pub header_summary: String,
    pub packers_detected: Vec<String>,
    pub compression_blocks: Vec<String>,
    pub checksum_status: String,
    pub total_size: u64,
    pub free_space_total: usize,
    pub pointer_tables: Vec<PointerTableInfo>,
    pub free_space_regions: Vec<FreeSpaceRegion>,
    pub virtual_files: Vec<VirtualFileEntry>,
    pub banks: Vec<BankEntropyInfo>,
    pub tbl_audit: Option<TblAuditReport>,
    pub auto_rel_hits: Vec<RelativeSearchHit>,
    pub notes: Vec<String>,
}

#[derive(Debug, Clone, Serialize, Deserialize, Default)]
pub struct HexInspectResult {
    pub offset: u64,
    pub total_size: u64,
    pub arch: String,
    pub encoding: String,
    pub hex_lines: Vec<String>,
    pub disasm_lines: Vec<String>,
}

#[derive(Debug, Clone, Serialize, Deserialize)]
pub struct StudioProjectView {
    pub project_id: String,
    pub title: String,
    pub source_path: String,
    pub is_file: bool,
    pub platform: String,
    pub engine: String,
    #[serde(default)]
    pub rom_info: Option<String>,
    #[serde(default)]
    pub active_encoding: String,
    #[serde(default)]
    pub re_report: Option<ReAnalysisReport>,
    pub active_branch: String,
    pub branches: Vec<BranchSummary>,
    pub commits: Vec<ProjectCommit>,
    pub can_undo: bool,
    pub can_redo: bool,
    pub undo_count: usize,
    pub redo_count: usize,
    pub custom_tbl_path: Option<String>,
    pub texts: Vec<StudioTextEntry>,
    pub textures: Vec<StudioTextureEntry>,
    pub media: Vec<StudioMediaEntry>,
    pub region_protections: Vec<RegionProtectionFinding>,
    pub original_bugs: Vec<OriginalBugFinding>,
    pub last_build: Option<StudioBuildResult>,
    pub is_loading: bool,
    pub status_text: String,
    pub stats: StudioStats,
    #[serde(default)]
    pub dossier: Option<GameTechnicalDossier>,
    #[serde(default)]
    pub glossary: Vec<GlossaryTerm>,
    #[serde(default)]
    pub tm_total_entries: usize,
    #[serde(default)]
    pub cat_qa: Option<CatQaSummary>,
}

#[derive(Debug, Clone, Serialize, Deserialize)]
pub struct AppStatePayload {
    pub version: String,
    pub short_brand: String,
    pub settings: AppSettings,
    pub app_icon_url: String,
    pub rules_stats: RuleStats,
    pub active_session: Option<AuditSession>,
    pub studio_project: Option<StudioProjectView>,
    pub history: Vec<HistoryEntry>,
    pub library: Vec<LibraryGameItem>,
    pub library_scanning: bool,
    pub all_gates_meta: Vec<GateMetaView>,
    pub all_levels: Vec<LevelMetaView>,
    #[serde(default)]
    pub batch_dossiers: Vec<BatchEntry>,
    #[serde(default)]
    pub os_language: String,
    #[serde(default)]
    pub is_portable: bool,
    #[serde(default)]
    pub has_api_key: bool,
    #[serde(default)]
    pub update_info: Option<UpdateInfo>,
    #[serde(default)]
    pub data_dir: String,
}

#[derive(Debug, Clone, Default, Serialize, Deserialize)]
pub struct UpdateInfo {
    pub current_version: String,
    pub latest_version: String,
    pub has_update: bool,
    pub title: String,
    pub notes: String,
    pub download_url: String,
    pub source: String,
    pub asset_name: String,
    pub checked_at: String,
    pub published_at: String,
    pub asset_size: u64,
    pub release_url: String,
    pub sgw_download_url: String,
    pub sgw_asset_name: String,
    pub sgw_asset_size: u64,
    pub sgw_release_url: String,
    pub github_download_url: String,
    pub github_asset_name: String,
    pub github_asset_size: u64,
    pub github_release_url: String,
    #[serde(default)]
    pub expected_sha256: String,
    pub error: String,
}

#[derive(Debug, Clone, Serialize, Deserialize)]
pub struct GateMetaView {
    pub id: String,
    pub name_ru: String,
    pub min_level: String,
    pub tool: String,
}

#[derive(Debug, Clone, Serialize, Deserialize)]
pub struct LevelMetaView {
    pub id: String,
    pub label: String,
}

#[derive(Debug, Clone)]
pub enum UserEvent {
    ShowMain,
    HideToTray,
    ExitApp,
    OpenAbout,
    TriggerPickGame,
    TriggerRerun,
    DragOverlay(bool),
    DroppedPaths(Vec<std::path::PathBuf>),
    SyncDragDrop,
    PushState,
    EvalJs(String),
    UpdateTrayTheme,
    TaskbarTooltip(String),
    CheckUpdates(bool),
    UpdateCheckDone {
        info: Box<UpdateInfo>,
        manual: bool,
    },
    UpdateProgress {
        downloaded: u64,
        total: u64,
        pct: u8,
    },
    Ipc(String),
}

pub fn theme_bg_rgba(theme: &str) -> (u8, u8, u8, u8) {
    match theme {
        "night" => (0x0F, 0x13, 0x1D, 0xFF),
        "dark" => (0x14, 0x14, 0x16, 0xFF),
        "day" => (0xF5, 0xF7, 0xFB, 0xFF),
        "fantasy" => (0x1B, 0x12, 0x24, 0xFF),
        "cyberpunk" => (0x0E, 0x0A, 0x1A, 0xFF),
        "warhammer" => (0x15, 0x14, 0x14, 0xFF),
        "elemental" => (0x0D, 0x18, 0x1C, 0xFF),
        "storm" => (0x0F, 0x16, 0x29, 0xFF),
        _ => (0x14, 0x10, 0x26, 0xFF),
    }
}

#[derive(Clone, Copy)]
pub struct TrayThemeColors {
    pub bg: u32,
    pub border: u32,
    pub hover: u32,
    pub text: u32,
    #[allow(dead_code)]
    pub muted: u32,
}

pub fn parse_hex_colorref(hex: &str) -> Option<u32> {
    let s = hex.trim().strip_prefix('#')?;
    if s.len() != 6 {
        return None;
    }
    let r = u32::from_str_radix(&s[0..2], 16).ok()?;
    let g = u32::from_str_radix(&s[2..4], 16).ok()?;
    let b = u32::from_str_radix(&s[4..6], 16).ok()?;
    Some((b << 16) | (g << 8) | r)
}

pub fn theme_tray_colors(theme: &str, accent: &str) -> TrayThemeColors {
    let border = parse_hex_colorref(accent).unwrap_or(0x00F65C8B);
    match theme {
        "day" => TrayThemeColors {
            bg: 0x00FAF7F5,
            border,
            hover: 0x00F3E8E2,
            text: 0x002B1E1A,
            muted: 0x008A736A,
        },
        "night" => TrayThemeColors {
            bg: 0x001D130F,
            border,
            hover: 0x0036241D,
            text: 0x00FAF2EE,
            muted: 0x00A89990,
        },
        "dark" => TrayThemeColors {
            bg: 0x00181818,
            border,
            hover: 0x002C2C2C,
            text: 0x00F5F5F5,
            muted: 0x00A0A0A0,
        },
        "fantasy" => TrayThemeColors {
            bg: 0x001E1624,
            border,
            hover: 0x00372844,
            text: 0x00F6EEFF,
            muted: 0x00B8A5D0,
        },
        "cyberpunk" => TrayThemeColors {
            bg: 0x001A0C12,
            border,
            hover: 0x00351626,
            text: 0x00F9FAFF,
            muted: 0x009EC5D6,
        },
        "warhammer" => TrayThemeColors {
            bg: 0x00141419,
            border,
            hover: 0x002B2834,
            text: 0x00EAE2D4,
            muted: 0x00A29886,
        },
        "elemental" => TrayThemeColors {
            bg: 0x001E170F,
            border,
            hover: 0x00382C1D,
            text: 0x00F2FAFF,
            muted: 0x009BB8C9,
        },
        "storm" => TrayThemeColors {
            bg: 0x00281511,
            border,
            hover: 0x00442620,
            text: 0x00FFF5F1,
            muted: 0x00DBB09C,
        },
        _ => TrayThemeColors {
            bg: 0x00180B0D,
            border,
            hover: 0x003A2026,
            text: 0x00FCFAF8,
            muted: 0x00D8A9B5,
        },
    }
}

pub fn clean_windows_path(path: &std::path::Path) -> String {
    let raw = path.to_string_lossy().to_string();
    strip_unc_prefix(&raw)
}

pub fn strip_unc_prefix(raw: &str) -> String {
    if let Some(rest) = raw.strip_prefix(r"\\?\UNC\") {
        format!(r"\\{rest}")
    } else if let Some(rest) = raw.strip_prefix(r"\\?\") {
        rest.to_string()
    } else {
        raw.to_string()
    }
}

pub fn sanitize_no_emdash(text: &str) -> String {
    text.replace('\u{2014}', "-")
        .replace('\u{2013}', "-")
        .replace('\u{2012}', "-")
        .replace('\u{2015}', "-")
}

pub fn path_to_file_url(path: &str) -> String {
    let norm = strip_unc_prefix(path).replace('\\', "/");
    let mut encoded = String::with_capacity(norm.len() + 16);
    for b in norm.bytes() {
        match b {
            b'A'..=b'Z' | b'a'..=b'z' | b'0'..=b'9' | b'-' | b'_' | b'.' | b'/' | b':' => {
                encoded.push(b as char);
            }
            _ => {
                encoded.push_str(&format!("%{b:02X}"));
            }
        }
    }
    if encoded.starts_with('/') {
        format!("file://{encoded}")
    } else {
        format!("file:///{encoded}")
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn settings_defaults_backward_compatible() {
        let old = r#"{"theme":"cyberpunk","target_level":"Q6"}"#;
        let parsed: AppSettings = serde_json::from_str(old).expect("parse partial settings");
        assert_eq!(parsed.theme, "cyberpunk");
        assert_eq!(parsed.target_level, "Q6");
        assert!(parsed.run_beyond_rules);
        assert!(parsed.silent_bg);
        assert!(parsed.all_files);
    }

    #[test]
    fn gate_and_dimension_registries_complete() {
        assert_eq!(ALL_GATES.len(), 56);
        assert_eq!(ALL_DIMENSIONS.len(), 50);
        assert_eq!(ALL_LEVELS.len(), 19);
        assert!(find_gate_meta("G-ABSOLUTE").is_some());
        assert!(find_gate_meta("G-PINNACLE").is_some());
        assert!(find_gate_meta("g-rules").is_some());
        for g in ALL_GATES {
            assert!(
                ALL_DIMENSIONS.iter().any(|(id, _)| *id == g.primary_dim),
                "Missing primary dim for {}",
                g.id
            );
        }
    }

    #[test]
    fn color_and_path_helpers_work() {
        assert_eq!(parse_hex_colorref("#8B5CF6"), Some(0x00F65C8B));
        assert_eq!(strip_unc_prefix(r"\\?\F:\Games\Test"), r"F:\Games\Test");
        assert_eq!(
            path_to_file_url(r"F:\Test Game\shot 1.png"),
            "file:///F:/Test%20Game/shot%201.png"
        );
        assert_eq!(sanitize_no_emdash("a\u{2014}b\u{2013}c"), "a-b-c");
    }
}


#[cfg(test)]
mod q18_registry_tests {
    use super::*;

    #[test]
    fn q18_pinnacle_registry_counts_are_exact() {
        assert_eq!(CURRENT_RULES_VERSION, 3560);
        assert_eq!(CURRENT_BLOCKS_COUNT, 160);
        assert_eq!(CURRENT_LINTER_CHECKS, 234);
        assert_eq!(ALL_GATES.len(), 56);
        assert_eq!(ALL_DIMENSIONS.len(), 50);
        assert_eq!(ALL_LEVELS.len(), 19);
        assert!(find_gate_meta("G-PINNACLE").is_some());
        assert!(find_gate_meta("G-EVIDENCE-INTEGRITY").is_some());
        assert!(find_gate_meta("G-DYNAMIC-INTERPOLATION").is_some());
        assert!(find_gate_meta("G-REPRODUCIBLE-ENGINEERING").is_some());
        assert_eq!(AppSettings::default().target_level, "Q18");
    }
}
