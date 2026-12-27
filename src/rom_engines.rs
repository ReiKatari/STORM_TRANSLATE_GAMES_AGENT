use std::collections::{HashMap, HashSet};
use std::fs;
use std::path::Path;

use serde_json::Value;

use crate::deconstructor::TblMap;
use crate::models::{
    clean_windows_path, PointerTableInfo, ReAnalysisReport, RelativeSearchHit, StudioMediaEntry,
    StudioTextEntry, StudioTextureEntry, VirtualFileEntry,
};
use crate::re_workbench;

#[derive(Debug, Clone, Default)]
pub struct RomAnalysisInfo {
    pub platform_detail: String,
    pub mapper_or_layout: String,
    pub internal_title: Option<String>,
    pub region: Option<String>,
    pub notes: Vec<String>,
}

impl RomAnalysisInfo {
    pub fn summary_line(&self) -> String {
        let mut parts = Vec::new();
        if !self.platform_detail.is_empty() {
            parts.push(self.platform_detail.clone());
        }
        if !self.mapper_or_layout.is_empty() {
            parts.push(self.mapper_or_layout.clone());
        }
        if let Some(ref t) = self.internal_title {
            let ct = t.trim();
            if !ct.is_empty() {
                parts.push(format!("ID: {ct}"));
            }
        }
        if let Some(ref r) = self.region {
            if !r.trim().is_empty() {
                parts.push(r.trim().to_string());
            }
        }
        for n in &self.notes {
            if !n.trim().is_empty() {
                parts.push(n.trim().to_string());
            }
        }
        parts.join(" | ")
    }
}

pub struct BinaryExtractOutput {
    pub info: RomAnalysisInfo,
    pub texts: Vec<StudioTextEntry>,
    pub textures: Vec<StudioTextureEntry>,
    pub media: Vec<StudioMediaEntry>,
    pub re_report: Option<ReAnalysisReport>,
}

// =========================================================================
// 1. Exact Multi-Byte & Single-Byte Encodings (CP1251, CP866, KOI8-R, SJIS, EUC-JP)
// =========================================================================

const CP1251_HIGH: [char; 128] = [
    '\u{0402}', '\u{0403}', '\u{201A}', '\u{0453}', '\u{201E}', '\u{2026}', '\u{2020}', '\u{2021}',
    '\u{20AC}', '\u{2030}', '\u{0409}', '\u{2039}', '\u{040A}', '\u{040C}', '\u{040B}', '\u{040F}',
    '\u{0452}', '\u{2018}', '\u{2019}', '\u{201C}', '\u{201D}', '\u{2022}', '-', '-',
    ' ', '\u{2122}', '\u{0459}', '\u{203A}', '\u{045A}', '\u{045C}', '\u{045B}', '\u{045F}',
    '\u{00A0}', '\u{040E}', '\u{045E}', '\u{0408}', '\u{00A4}', '\u{0490}', '\u{00A6}', '\u{00A7}',
    '\u{0401}', '\u{00A9}', '\u{0404}', '\u{00AB}', '\u{00AC}', '\u{00AD}', '\u{00AE}', '\u{0407}',
    '\u{00B0}', '\u{00B1}', '\u{0406}', '\u{0456}', '\u{0491}', '\u{00B5}', '\u{00B6}', '\u{00B7}',
    '\u{0451}', '\u{2116}', '\u{0454}', '\u{00BB}', '\u{0458}', '\u{0405}', '\u{0455}', '\u{0457}',
    'А', 'Б', 'В', 'Г', 'Д', 'Е', 'Ж', 'З', 'И', 'Й', 'К', 'Л', 'М', 'Н', 'О', 'П',
    'Р', 'С', 'Т', 'У', 'Ф', 'Х', 'Ц', 'Ч', 'Ш', 'Щ', 'Ъ', 'Ы', 'Ь', 'Э', 'Ю', 'Я',
    'а', 'б', 'в', 'г', 'д', 'е', 'ж', 'з', 'и', 'й', 'к', 'л', 'м', 'н', 'о', 'п',
    'р', 'с', 'т', 'у', 'ф', 'х', 'ц', 'ч', 'ш', 'щ', 'ъ', 'ы', 'ь', 'э', 'ю', 'я',
];

const CP866_HIGH: [char; 128] = [
    'А', 'Б', 'В', 'Г', 'Д', 'Е', 'Ж', 'З', 'И', 'Й', 'К', 'Л', 'М', 'Н', 'О', 'П',
    'Р', 'С', 'Т', 'У', 'Ф', 'Х', 'Ц', 'Ч', 'Ш', 'Щ', 'Ъ', 'Ы', 'Ь', 'Э', 'Ю', 'Я',
    'а', 'б', 'в', 'г', 'д', 'е', 'ж', 'з', 'и', 'й', 'к', 'л', 'м', 'н', 'о', 'п',
    '\u{2591}', '\u{2592}', '\u{2593}', '\u{2502}', '\u{2524}', '\u{2561}', '\u{2562}', '\u{2556}',
    '\u{2555}', '\u{2563}', '\u{2551}', '\u{2557}', '\u{255D}', '\u{255C}', '\u{255B}', '\u{2510}',
    '\u{2514}', '\u{2534}', '\u{252C}', '\u{251C}', '\u{2500}', '\u{253C}', '\u{255E}', '\u{255F}',
    '\u{255A}', '\u{2554}', '\u{2569}', '\u{2566}', '\u{2560}', '\u{2550}', '\u{256C}', '\u{2567}',
    '\u{2568}', '\u{2564}', '\u{2565}', '\u{2559}', '\u{2558}', '\u{2552}', '\u{2553}', '\u{256B}',
    '\u{256A}', '\u{2518}', '\u{250C}', '\u{2588}', '\u{2584}', '\u{258C}', '\u{2590}', '\u{2580}',
    'р', 'с', 'т', 'у', 'ф', 'х', 'ц', 'ч', 'ш', 'щ', 'ъ', 'ы', 'ь', 'э', 'ю', 'я',
    'Ё', 'ё', '\u{0404}', '\u{0454}', '\u{0407}', '\u{0457}', '\u{040E}', '\u{045E}',
    '\u{00B0}', '\u{2219}', '\u{00B7}', '\u{221A}', '\u{2116}', '\u{00A4}', '\u{25A0}', '\u{00A0}',
];

const KOI8R_HIGH: [char; 128] = [
    '\u{2500}', '\u{2502}', '\u{250C}', '\u{2510}', '\u{2514}', '\u{2518}', '\u{251C}', '\u{2524}',
    '\u{252C}', '\u{2534}', '\u{253C}', '\u{2580}', '\u{2584}', '\u{2588}', '\u{258C}', '\u{2590}',
    '\u{2591}', '\u{2592}', '\u{2593}', '\u{2320}', '\u{25A0}', '\u{2219}', '\u{221A}', '\u{2248}',
    '\u{2264}', '\u{2265}', '\u{00A0}', '\u{2321}', '\u{00B0}', '\u{00B2}', '\u{00B7}', '\u{00F7}',
    '\u{2550}', '\u{2551}', '\u{2552}', 'ё', '\u{2553}', '\u{2554}', '\u{2555}', '\u{2556}',
    '\u{2557}', '\u{2558}', '\u{2559}', '\u{255A}', '\u{255B}', '\u{255C}', '\u{255D}', '\u{255E}',
    '\u{255F}', '\u{2560}', '\u{2561}', 'Ё', '\u{2562}', '\u{2563}', '\u{2564}', '\u{2565}',
    '\u{2566}', '\u{2567}', '\u{2568}', '\u{2569}', '\u{256A}', '\u{256B}', '\u{256C}', '\u{00A9}',
    'ю', 'а', 'б', 'ц', 'д', 'е', 'ф', 'г', 'х', 'и', 'й', 'к', 'л', 'м', 'н', 'о',
    'п', 'я', 'р', 'с', 'т', 'у', 'ж', 'в', 'ь', 'ы', 'з', 'ш', 'э', 'щ', 'ч', 'ъ',
    'Ю', 'А', 'Б', 'Ц', 'Д', 'Е', 'Ф', 'Г', 'Х', 'И', 'Й', 'К', 'Л', 'М', 'Н', 'О',
    'П', 'Я', 'Р', 'С', 'Т', 'У', 'Ж', 'В', 'Ь', 'Ы', 'З', 'Ш', 'Э', 'Щ', 'Ч', 'Ъ',
];

pub fn decode_single_byte(data: &[u8], table: &[char; 128]) -> String {
    let mut s = String::with_capacity(data.len());
    for &b in data {
        if b < 0x80 {
            s.push(b as char);
        } else {
            s.push(table[(b - 0x80) as usize]);
        }
    }
    s
}

#[allow(dead_code)]
pub fn encode_single_byte(s: &str, table: &[char; 128]) -> Vec<u8> {
    let mut out = Vec::with_capacity(s.len());
    for ch in s.chars() {
        if (ch as u32) < 0x80 {
            out.push(ch as u8);
        } else if let Some(idx) = table.iter().position(|&c| c == ch) {
            out.push(0x80 + idx as u8);
        } else {
            out.push(b'?');
        }
    }
    out
}

pub fn decode_cp1251(data: &[u8]) -> String {
    decode_single_byte(data, &CP1251_HIGH)
}

#[allow(dead_code)]
pub fn encode_cp1251(s: &str) -> Vec<u8> {
    encode_single_byte(s, &CP1251_HIGH)
}

pub fn decode_cp866(data: &[u8]) -> String {
    decode_single_byte(data, &CP866_HIGH)
}

#[allow(dead_code)]
pub fn encode_cp866(s: &str) -> Vec<u8> {
    encode_single_byte(s, &CP866_HIGH)
}

pub fn decode_koi8r(data: &[u8]) -> String {
    decode_single_byte(data, &KOI8R_HIGH)
}

#[allow(dead_code)]
pub fn encode_koi8r(s: &str) -> Vec<u8> {
    encode_single_byte(s, &KOI8R_HIGH)
}

pub fn encode_for_name(encoding: &str, s: &str, tbl: Option<&TblMap>) -> Vec<u8> {
    match encoding.to_ascii_uppercase().as_str() {
        "TBL" => tbl.map(|t| t.encode(s)).unwrap_or_else(|| s.as_bytes().to_vec()),
        "UTF-8" | "UTF8" | "ASCII" => s.as_bytes().to_vec(),
        "VRC7-JP" | "VRC7-RU" => re_workbench::lp_encode_vrc7_tiles(s),
        "PETSCII" => re_workbench::encode_petscii(s),
        other => re_workbench::encode_with_encoding_rs(s, other),
    }
}

fn decode_sjis_char(b1: u8, b2: u8) -> Option<char> {
    // Full-width space and punctuation
    if b1 == 0x81 {
        return match b2 {
            0x40 => Some(' '),
            0x41 => Some('\u{3001}'),
            0x42 => Some('\u{3002}'),
            0x43 => Some(','),
            0x44 => Some('.'),
            0x45 => Some('\u{30FB}'),
            0x46 => Some(':'),
            0x47 => Some(';'),
            0x48 => Some('?'),
            0x49 => Some('!'),
            0x5B => Some('\u{30FC}'),
            0x63 => Some('\u{2026}'),
            0x69 => Some('('),
            0x6A => Some(')'),
            0x75 => Some('\u{300C}'),
            0x76 => Some('\u{300D}'),
            0x77 => Some('\u{300E}'),
            0x78 => Some('\u{300F}'),
            _ => None,
        };
    }
    // Full-width digits, Latin, Hiragana
    if b1 == 0x82 {
        if (0x4F..=0x58).contains(&b2) {
            return char::from_u32(b'0' as u32 + (b2 - 0x4F) as u32);
        }
        if (0x60..=0x79).contains(&b2) {
            return char::from_u32(b'A' as u32 + (b2 - 0x60) as u32);
        }
        if (0x81..=0x9A).contains(&b2) {
            return char::from_u32(b'a' as u32 + (b2 - 0x81) as u32);
        }
        if (0x9F..=0xF1).contains(&b2) {
            return char::from_u32(0x3041 + (b2 - 0x9F) as u32);
        }
        return None;
    }
    // Full-width Katakana
    if b1 == 0x83 {
        if (0x40..=0x7E).contains(&b2) {
            return char::from_u32(0x30A1 + (b2 - 0x40) as u32);
        }
        if (0x80..=0x96).contains(&b2) {
            return char::from_u32(0x30E0 + (b2 - 0x80) as u32);
        }
        return None;
    }
    None
}

fn decode_halfwidth_kana(b: u8) -> Option<char> {
    if (0xA1..=0xDF).contains(&b) {
        return char::from_u32(0xFF61 + (b - 0xA1) as u32);
    }
    None
}

fn decode_eucjp_char(b1: u8, b2: u8) -> Option<char> {
    if b1 == 0xA1 {
        return match b2 {
            0xA1 => Some(' '),
            0xA2 => Some('\u{3001}'),
            0xA3 => Some('\u{3002}'),
            0xA6 => Some('\u{30FB}'),
            0xA9 => Some('?'),
            0xAA => Some('!'),
            0xBC => Some('\u{30FC}'),
            0xD6 => Some('\u{300C}'),
            0xD7 => Some('\u{300D}'),
            _ => None,
        };
    }
    if b1 == 0xA4 && (0xA1..=0xF3).contains(&b2) {
        return char::from_u32(0x3041 + (b2 - 0xA1) as u32);
    }
    if b1 == 0xA5 && (0xA1..=0xF6).contains(&b2) {
        return char::from_u32(0x30A1 + (b2 - 0xA1) as u32);
    }
    None
}

// =========================================================================
// 2. Strict Linguistic Anti-Garbage Validator
// =========================================================================

const EN_BIGRAMS: &[&str] = &[
    "th", "he", "in", "er", "an", "re", "on", "at", "en", "nd", "ti", "es", "or", "te", "of",
    "ed", "is", "it", "al", "ar", "st", "to", "nt", "ng", "se", "ha", "as", "ou", "io", "le",
    "ve", "co", "me", "de", "hi", "ri", "ro", "ic", "ne", "ea", "ra", "ce", "li", "ch", "ll",
    "be", "ma", "si", "om", "ur", "ca", "el", "ta", "la", "ns", "di", "fo", "ho", "pe", "ec",
    "pr", "no", "ct", "us", "ac", "ot", "il", "tr", "ly", "nc", "et", "ut", "ss", "so", "rs",
    "un", "lo", "wa", "ge", "ie", "wh", "ee", "wi", "em", "ad", "ol", "rt", "po", "we", "na",
    "ul", "ni", "ts", "mo", "ow", "pa", "im", "mi", "ai", "sh", "ir", "su", "id", "os", "iv",
    "ia", "am", "fi", "ci", "vi", "pl", "ig", "tu", "ev", "ld", "ry", "mp", "fe", "bl", "ab",
    "gh", "ty", "op", "wo", "sa", "ay", "ex", "ke", "fr", "oo", "av", "ag", "if", "ap", "gr",
    "od", "bo", "sp", "rd", "do", "uc", "bu", "ei", "ov", "by", "rm", "ep", "tt", "oc", "fa",
    "ef", "cu", "rn", "sc", "gi", "da", "yo", "cr", "cl", "du", "ga", "qu", "ue", "sw", "br",
    "dr", "fl", "gl", "sl", "sm", "sn", "sk", "kn", "wr", "ck", "ph", "gu", "au", "aw", "ew",
    "oy", "ki", "ko", "mi", "na", "go", "ga", "pu", "nu", "ea", "oa", "oi", "my", "up", "hi",
];

const RU_BIGRAMS: &[&str] = &[
    "ст", "но", "ен", "то", "на", "ов", "ни", "ра", "во", "ко", "ро", "по", "пр", "от", "не",
    "ос", "ре", "ер", "ин", "ал", "ор", "та", "ли", "ка", "те", "го", "ве", "ел", "ом", "он",
    "ан", "де", "за", "ет", "ит", "ла", "ле", "ло", "ме", "ми", "мо", "ны", "об", "од", "ок",
    "ол", "ое", "ой", "па", "пе", "ри", "ру", "са", "се", "си", "ск", "со", "ти", "тр", "ть",
    "уд", "ул", "ум", "ун", "ур", "ус", "ут", "че", "чи", "ши", "щи", "ья", "ес", "ис", "ас",
    "вс", "вы", "до", "из", "им", "их", "ки", "кл", "кр", "ку", "ма", "му", "мы", "ну", "ог",
    "оп", "пи", "пл", "пу", "ря", "св", "сл", "см", "сп", "су", "сы", "ту", "ты", "уж", "хо",
    "це", "ча", "чт", "ша", "ше", "ще", "эт", "ющ", "яв", "яс", "бо", "ев", "ой", "ей", "ай",
    "ам", "ав", "аз", "ак", "ар", "ая", "бы", "ва", "ви", "вл", "гл", "гр", "да", "ди", "дн",
    "ду", "ев", "ег", "ед", "ез", "ей", "ек", "ем", "же", "жи", "зн", "ив", "иг", "ий", "ил",
    "ир", "ия", "ке", "ль", "на", "нн", "нц", "ож", "оз", "па", "пн", "ся", "ть", "уг", "уп",
    "ую", "фе", "фи", "хн", "ци", "чн", "ье", "ью", "яя", "аг", "аж", "ба", "бе", "би", "бл",
    "бр", "бу", "гд", "ге", "дв", "др", "ем", "жн", "за", "зв", "зе", "зм", "зо", "ик", "ип",
    "иц", "ищ", "ка", "кн", "кс", "кт", "лю", "мн", "нг", "нд", "нк", "нр", "нь", "ом", "оц",
    "оч", "пк", "рв", "рд", "рк", "рн", "рт", "ря", "сд", "ср", "сц", "ся", "тв", "тк", "тн",
    "ун", "уч", "ха", "хр", "це", "чь", "шк", "ща", "эп", "эр", "юд", "ям", "ят", "но", "жь",
];

const GAME_WORDS_EN: &[&str] = &[
    "start", "press", "game", "over", "continue", "select", "option", "options", "status",
    "menu", "save", "load", "item", "items", "magic", "attack", "equip", "level", "stage",
    "score", "time", "life", "lives", "player", "enemy", "enemies", "boss", "sound", "music",
    "voice", "konami", "nintendo", "sega", "capcom", "square", "enix", "namco", "bandai",
    "atlus", "falcom", "hudson", "copyright", "licensed", "version", "button", "name", "money",
    "gold", "weapon", "armor", "shield", "sword", "potion", "skill", "skills", "party", "battle",
    "world", "castle", "town", "village", "shop", "exit", "quit", "pause", "yes", "back", "next",
    "cancel", "confirm", "enter", "space", "error", "warning", "loading", "bonus", "round",
    "clear", "complete", "victory", "defeat", "power", "health", "energy", "ammo", "speed",
    "defense", "dialog", "chapter", "quest", "mission", "pilot", "ship", "hello", "welcome",
];

const GAME_WORDS_RU: &[&str] = &[
    "старт", "нажми", "игра", "конец", "продолжить", "выбор", "опции", "настройки", "статус",
    "меню", "сохранить", "загрузить", "вещи", "предмет", "магия", "атака", "защита", "броня",
    "оружие", "уровень", "этап", "очки", "время", "жизни", "игрок", "враг", "босс", "звук",
    "музыка", "голос", "версия", "кнопка", "имя", "деньги", "золото", "меч", "щит", "зелье",
    "навык", "отряд", "бой", "битва", "мир", "замок", "город", "деревня", "магазин", "выход",
    "пауза", "назад", "далее", "отмена", "ввод", "пробел", "ошибка", "загрузка", "победа",
    "поражение", "сила", "энергия", "скорость", "глава", "задание", "миссия", "пилот",
    "корабль", "привет", "нож", "боевой", "состояние", "лидер", "карта", "поиск",
];

const EN_ACRONYMS: &[&str] = &[
    "HP", "MP", "SP", "EP", "BP", "LP", "XP", "AP", "LV", "LVL", "EXP", "STR", "DEF", "ATK",
    "SPD", "INT", "WIS", "DEX", "CON", "CHA", "LUK", "NPC", "RPG", "SFX", "BGM", "HUD", "CPU",
    "PPU", "PRG", "CHR", "VRAM", "FPS", "OK", "VS", "NO", "MR", "DR", "ST", "RD", "ND", "TH",
    "TM", "CD", "PC", "TV", "ID", "UI", "FX", "FM", "USA", "EUR", "JPN", "PAL", "NTSC",
];

const RU_ACRONYMS: &[&str] = &[
    "ОЗ", "БЭ", "ОМ", "СЛ", "ЗЩ", "ЛВ", "УР", "ОЧ", "ПК", "ГГ", "НПС", "ВКЛ", "ВЫКЛ", "МАКС",
    "МИН", "ВВОД", "СМ", "КГ", "ШТ",
];

fn is_latin_vowel(c: char) -> bool {
    matches!(c.to_ascii_lowercase(), 'a' | 'e' | 'i' | 'o' | 'u' | 'y')
}

fn is_cyrillic_vowel(c: char) -> bool {
    matches!(
        c,
        'а' | 'е' | 'ё' | 'и' | 'о' | 'у' | 'ы' | 'э' | 'ю' | 'я'
            | 'А' | 'Е' | 'Ё' | 'И' | 'О' | 'У' | 'Ы' | 'Э' | 'Ю' | 'Я'
    )
}

fn is_cyrillic(c: char) -> bool {
    ('\u{0410}'..='\u{044F}').contains(&c) || c == 'Ё' || c == 'ё'
}

fn is_kana(c: char) -> bool {
    ('\u{3040}'..='\u{30FF}').contains(&c) || ('\u{FF66}'..='\u{FF9F}').contains(&c)
}

fn is_cjk(c: char) -> bool {
    ('\u{4E00}'..='\u{9FFF}').contains(&c)
}

fn has_bad_adjacent_symbol(s: &str) -> bool {
    let chars: Vec<char> = s.chars().collect();
    for (i, &c) in chars.iter().enumerate() {
        let forbidden_sym = matches!(
            c,
            '@' | '^' | '~' | '`' | '|' | '\\' | '{' | '}' | '$' | ';' | '=' | '<' | '>' | '#' | '_'
        );
        if forbidden_sym {
            let left_alpha = i > 0 && chars[i - 1].is_alphabetic();
            let right_alpha = i + 1 < chars.len() && chars[i + 1].is_alphabetic();
            if left_alpha || right_alpha {
                return true;
            }
        }
        if c == '!' && i > 0 && i + 1 < chars.len() && chars[i - 1].is_alphabetic() && chars[i + 1].is_alphabetic() {
            return true;
        }
    }
    false
}

fn has_ramp_or_period2(s: &str) -> bool {
    let bytes: Vec<u32> = s.chars().filter(|c| !c.is_whitespace()).map(|c| c as u32).collect();
    if bytes.len() >= 5 {
        let mut ramp_hits = 0usize;
        for w in bytes.windows(3) {
            let d1 = w[1] as i64 - w[0] as i64;
            let d2 = w[2] as i64 - w[1] as i64;
            if d1 == d2 && d1 != 0 && d1.abs() <= 16 {
                ramp_hits += 1;
            }
        }
        if ramp_hits >= 2 && ramp_hits * 2 >= bytes.len().saturating_sub(2) {
            return true;
        }
        // Check repeating 2-char/3-char alternating pairs (e.g. AHAXaHaX, XQHQXQHQ)
        let lowers: Vec<char> = s.chars().filter(|c| c.is_alphanumeric()).flat_map(|c| c.to_lowercase()).collect();
        if lowers.len() >= 6 {
            let mut pairs: HashMap<(char, char), usize> = HashMap::new();
            let mut total_pairs = 0usize;
            for w in lowers.windows(2) {
                *pairs.entry((w[0], w[1])).or_insert(0) += 1;
                total_pairs += 1;
            }
            let repeated = pairs.values().filter(|&&c| c >= 2).map(|&c| c).sum::<usize>();
            if total_pairs >= 5 && (repeated as f32 / total_pairs as f32) >= 0.60 {
                return true;
            }
            // Reject high frequency of single character like XqHqXaHaX (X/H appearing everywhere)
            let mut freq: HashMap<char, usize> = HashMap::new();
            for &ch in &lowers {
                *freq.entry(ch).or_insert(0) += 1;
            }
            if lowers.len() >= 7 {
                let unique = freq.len();
                if unique <= 3 && lowers.len() >= 7 {
                    return true;
                }
            }
        }
    }
    false
}

fn check_case_oscillation(word: &str) -> bool {
    let alphas: Vec<char> = word.chars().filter(|c| c.is_alphabetic()).collect();
    if alphas.len() < 4 {
        return false;
    }
    let mut transitions = 0usize;
    let mut prev_upper = alphas[0].is_uppercase();
    for &c in &alphas[1..] {
        let up = c.is_uppercase();
        if up != prev_upper {
            transitions += 1;
            prev_upper = up;
        }
    }
    // Normal TitleCase has 1 transition; camelCase has 1-2 only if leading lowercase.
    // Raw opcodes/tables (aHaX, pPpFp, XqHq) have >= 2 transitions or uppercase after lowercase repeating.
    transitions >= 2
}

fn bigram_ratio_en(lower_word: &str) -> f32 {
    let cs: Vec<char> = lower_word.chars().collect();
    if cs.len() < 2 {
        return 0.0;
    }
    let total = cs.len() - 1;
    let mut hits = 0usize;
    for w in cs.windows(2) {
        let mut s = String::with_capacity(2);
        s.push(w[0]);
        s.push(w[1]);
        if EN_BIGRAMS.contains(&s.as_str()) {
            hits += 1;
        }
    }
    hits as f32 / total as f32
}

fn bigram_ratio_ru(lower_word: &str) -> f32 {
    let cs: Vec<char> = lower_word.chars().collect();
    if cs.len() < 2 {
        return 0.0;
    }
    let total = cs.len() - 1;
    let mut hits = 0usize;
    for w in cs.windows(2) {
        let mut s = String::with_capacity(4);
        s.push(w[0]);
        s.push(w[1]);
        if RU_BIGRAMS.contains(&s.as_str()) {
            hits += 1;
        }
    }
    hits as f32 / total as f32
}

fn max_consonant_run(word: &str, cyr: bool) -> usize {
    let mut cur = 0usize;
    let mut best = 0usize;
    for c in word.chars() {
        if c.is_alphabetic() {
            let v = if cyr { is_cyrillic_vowel(c) } else { is_latin_vowel(c) };
            if !v {
                cur += 1;
                best = best.max(cur);
            } else {
                cur = 0;
            }
        } else {
            cur = 0;
        }
    }
    best
}

pub fn score_text_quality(raw: &str, from_structured_or_ptr: bool) -> f32 {
    let s = raw.trim();
    if s.is_empty() {
        return 0.0;
    }
    let char_cnt = s.chars().count();
    if char_cnt < 3 {
        return if from_structured_or_ptr && s.chars().any(|c| c.is_alphabetic()) { 0.7 } else { 0.0 };
    }
    if s.contains('\u{FFFD}') {
        return 0.0;
    }
    if s.chars().any(|c| (c as u32) < 0x20 && c != '\n' && c != '\r' && c != '\t') {
        return 0.0;
    }

    // Japanese fast-path (with repeat & monotonic byte-table ramp rejection!)
    let kana_cnt = s.chars().filter(|&c| is_kana(c)).count();
    let cjk_cnt = s.chars().filter(|&c| is_cjk(c)).count();
    if kana_cnt > 0 || cjk_cnt > 0 {
        let jchars: Vec<char> = s.chars().collect();
        if jchars.windows(3).any(|w| w[0] == w[1] && w[1] == w[2]) {
            return 0.0;
        }
        if jchars.len() >= 5 {
            let mut inc = 0usize;
            let mut dec = 0usize;
            for w in jchars.windows(2) {
                let d = w[1] as i64 - w[0] as i64;
                if d > 0 { inc += 1; } else if d < 0 { dec += 1; }
            }
            let total_d = jchars.len() - 1;
            if inc * 4 >= total_d * 3 || dec * 4 >= total_d * 3 {
                return 0.0;
            }
        }
        if kana_cnt >= 2 || (kana_cnt >= 1 && cjk_cnt >= 1) || (from_structured_or_ptr && cjk_cnt >= 2) {
            let good_jp = s
                .chars()
                .filter(|&c| is_kana(c) || is_cjk(c) || c.is_whitespace() || c.is_ascii_digit() || matches!(c, '。' | '、' | '「' | '」' | '『' | '』' | '!' | '?' | '！' | '？' | '・' | 'ー' | '…' | '.' | ',' | ':' | '-'))
                .count();
            if good_jp as f32 / char_cnt as f32 >= 0.85 {
                return 0.92;
            }
        }
        return 0.0;
    }

    // Reject binary/table junk signatures immediately
    if has_bad_adjacent_symbol(s) {
        return 0.0;
    }
    if has_ramp_or_period2(s) {
        return 0.0;
    }

    // Reject mojibake/punctuation symbols (e.g. CP1251 0x80..0xBF decoded noise: ™, €, ©, „, ’)
    let weird = s
        .chars()
        .filter(|&c| {
            matches!(
                c,
                '@' | '^' | '~' | '`' | '|' | '\\' | '{' | '}' | '$' | '<' | '>' | '#' | '*'
                    | '™' | '€' | '©' | '®' | '„' | '“' | '”' | '’' | '‘' | '‚'
                    | '†' | '‡' | '‰' | '‹' | '›' | '¤' | '¦' | '§' | '¬' | '±' | 'µ' | '¶' | '·'
            )
        })
        .count();
    if !from_structured_or_ptr && weird > 0 {
        return 0.0;
    }
    if from_structured_or_ptr && weird * 4 > char_cnt {
        return 0.0;
    }

    // Reject too many symbols/digits relative to letters (while allowing standalone years/numbers like "KONAMI 1991")
    let alpha_cnt = s.chars().filter(|c| c.is_alphabetic()).count();
    if alpha_cnt < 3 {
        return 0.0;
    }
    let non_space = s.chars().filter(|c| !c.is_whitespace()).count().max(1);
    let digit_cnt = s.chars().filter(|c| c.is_ascii_digit()).count();
    if !from_structured_or_ptr {
        let ratio_no_digits = alpha_cnt as f32 / (non_space.saturating_sub(digit_cnt)).max(1) as f32;
        if alpha_cnt < 4 || ratio_no_digits < 0.70 || digit_cnt > alpha_cnt {
            return 0.0;
        }
    }

    // Split into word tokens
    let tokens: Vec<&str> = s
        .split(|c: char| !c.is_alphanumeric() && c != '\'' && c != '-')
        .filter(|t| !t.is_empty())
        .collect();
    if tokens.is_empty() {
        return 0.0;
    }

    let mut valid_words = 0usize;
    let mut dict_hits = 0usize;
    let mut bigram_sum = 0.0f32;
    let mut bigram_cnt = 0usize;
    let mut bad_tokens = 0usize;

    for tok in &tokens {
        let clean: String = tok.chars().filter(|c| c.is_alphanumeric()).collect();
        if clean.is_empty() {
            continue;
        }
        let has_digit = clean.chars().any(|c| c.is_ascii_digit());
        let has_alpha = clean.chars().any(|c| c.is_alphabetic());
        if has_digit && has_alpha {
            // Allow normal things like "2D", "3D", "22", "v1", "1991", "1G" only in structured/pointer mode;
            // reject interleaved opcode noise like "50k0", "p8p3", "X1H1X", "5@GPU05"
            if !from_structured_or_ptr {
                return 0.0;
            }
            let d_transitions = clean
                .as_bytes()
                .windows(2)
                .filter(|w| w[0].is_ascii_digit() != w[1].is_ascii_digit())
                .count();
            if d_transitions >= 2 {
                bad_tokens += 1;
                continue;
            }
        }
        if !has_alpha {
            continue;
        }
        let has_cyr = clean.chars().any(is_cyrillic);
        let has_lat = clean.chars().any(|c| c.is_ascii_alphabetic());
        if has_cyr && has_lat {
            return 0.0;
        }
        if check_case_oscillation(&clean) {
            return 0.0;
        }
        let upper = clean.to_uppercase();
        let lower = clean.to_lowercase();
        let tlen = clean.chars().count();

        if has_cyr {
            if RU_ACRONYMS.contains(&upper.as_str()) {
                valid_words += 1;
                dict_hits += 1;
                continue;
            }
            if GAME_WORDS_RU.contains(&lower.as_str()) {
                valid_words += 1;
                dict_hits += 1;
                bigram_sum += 0.9;
                bigram_cnt += 1;
                continue;
            }
            if tlen >= 3 && !clean.chars().any(is_cyrillic_vowel) {
                bad_tokens += 1;
                continue;
            }
            if max_consonant_run(&clean, true) >= 5 {
                bad_tokens += 1;
                continue;
            }
            if tlen >= 3 {
                let br = bigram_ratio_ru(&lower);
                bigram_sum += br;
                bigram_cnt += 1;
                if br >= 0.45 {
                    valid_words += 1;
                } else {
                    bad_tokens += 1;
                }
            } else {
                valid_words += 1;
            }
        } else {
            if EN_ACRONYMS.contains(&upper.as_str()) {
                valid_words += 1;
                dict_hits += 1;
                continue;
            }
            if GAME_WORDS_EN.contains(&lower.as_str()) {
                valid_words += 1;
                dict_hits += 1;
                bigram_sum += 0.9;
                bigram_cnt += 1;
                continue;
            }
            if tlen >= 3 && !clean.chars().any(is_latin_vowel) {
                bad_tokens += 1;
                continue;
            }
            if max_consonant_run(&clean, false) >= 5 {
                bad_tokens += 1;
                continue;
            }
            if tlen >= 3 {
                let br = bigram_ratio_en(&lower);
                bigram_sum += br;
                bigram_cnt += 1;
                if br >= 0.45 {
                    valid_words += 1;
                } else {
                    bad_tokens += 1;
                }
            } else if tlen == 2 && (clean.chars().any(is_latin_vowel) || lower == "ok" || lower == "vs") {
                valid_words += 1;
            } else if !from_structured_or_ptr && tlen == 1 && !matches!(lower.as_str(), "a" | "i") {
                bad_tokens += 1;
            }
        }
    }

    if bad_tokens > 0 && !from_structured_or_ptr {
        return 0.0;
    }
    if valid_words == 0 {
        return 0.0;
    }
    if from_structured_or_ptr {
        if bad_tokens > valid_words {
            return 0.0;
        }
        return if dict_hits > 0 { 0.95 } else { 0.78 };
    }

    let avg_bg = if bigram_cnt > 0 {
        bigram_sum / bigram_cnt as f32
    } else if dict_hits > 0 {
        0.9
    } else {
        0.0
    };

    if dict_hits >= 1 && (bad_tokens == 0) {
        return 0.95;
    }
    // Single-word unreferenced binary strings must pass strict vowel-balance & diversity checks
    // (rejects accidental byte runs like "aiaaii" or "llkgooo"!)
    if tokens.len() == 1 && !from_structured_or_ptr {
        let low = s.to_lowercase();
        let alphas: Vec<char> = low.chars().filter(|c| c.is_alphabetic()).collect();
        let alen = alphas.len();
        if alen < 6 {
            return 0.0;
        }
        let has_cyr = alphas.iter().any(|&c| is_cyrillic(c));
        let vowels = alphas.iter().filter(|&&c| if has_cyr { is_cyrillic_vowel(c) } else { is_latin_vowel(c) }).count();
        let vr = vowels as f32 / alen as f32;
        if !(0.22..=0.58).contains(&vr) {
            return 0.0;
        }
        // Reject triple repeated characters (e.g. "ooo")
        if alphas.windows(3).any(|w| w[0] == w[1] && w[1] == w[2]) {
            return 0.0;
        }
        // Reject double-vowel soup like "aa", "ii", "uu"
        if !has_cyr && (low.contains("aa") || low.contains("ii") || low.contains("uu")) {
            return 0.0;
        }
        let uniq_bg: HashSet<(char, char)> = alphas.windows(2).map(|w| (w[0], w[1])).collect();
        if uniq_bg.len() < 4 || avg_bg < 0.65 {
            return 0.0;
        }
        return (0.55 + avg_bg * 0.4).min(0.95);
    }
    if avg_bg >= 0.62 && (s.contains(' ') || char_cnt >= 6) {
        return (0.55 + avg_bg * 0.4).min(0.99);
    }
    if tokens.len() >= 2 && valid_words >= 2 && avg_bg >= 0.52 {
        return 0.80;
    }
    0.0
}

pub fn is_plausible_game_text(raw: &str, from_structured_or_ptr: bool) -> bool {
    score_text_quality(raw, from_structured_or_ptr) >= 0.55
}

// =========================================================================
// 3. Console Compression Codecs (GBA/NDS LZ77 0x10/0x11, N64 Yaz0, Genesis SMD)
// =========================================================================

pub fn deinterleave_smd(raw: &[u8]) -> Option<Vec<u8>> {
    if raw.len() <= 512 || (raw.len() - 512) % 16384 != 0 {
        return None;
    }
    if raw[8] != 0xAA || raw[9] != 0xBB {
        return None;
    }
    let blocks = (raw.len() - 512) / 16384;
    let mut out = vec![0u8; blocks * 16384];
    for b in 0..blocks {
        let src = &raw[512 + b * 16384..512 + (b + 1) * 16384];
        let dst = &mut out[b * 16384..(b + 1) * 16384];
        for i in 0..8192 {
            dst[i * 2 + 1] = src[i];
            dst[i * 2] = src[8192 + i];
        }
    }
    Some(out)
}

pub fn decompress_lz77_10(data: &[u8], offset: usize, max_out: usize) -> Option<Vec<u8>> {
    if offset + 4 > data.len() || data[offset] != 0x10 {
        return None;
    }
    let size = (data[offset + 1] as usize)
        | ((data[offset + 2] as usize) << 8)
        | ((data[offset + 3] as usize) << 16);
    if size < 16 || size > max_out {
        return None;
    }
    let mut out = Vec::with_capacity(size.min(65536));
    let mut pos = offset + 4;
    while out.len() < size {
        if pos >= data.len() {
            return None;
        }
        let flags = data[pos];
        pos += 1;
        for bit in 0..8 {
            if out.len() >= size {
                break;
            }
            if (flags & (0x80 >> bit)) == 0 {
                if pos >= data.len() {
                    return None;
                }
                out.push(data[pos]);
                pos += 1;
            } else {
                if pos + 2 > data.len() {
                    return None;
                }
                let b1 = data[pos] as usize;
                let b2 = data[pos + 1] as usize;
                pos += 2;
                let len = (b1 >> 4) + 3;
                let disp = (((b1 & 0x0F) << 8) | b2) + 1;
                if disp > out.len() {
                    return None;
                }
                for _ in 0..len {
                    if out.len() >= size {
                        break;
                    }
                    let v = out[out.len() - disp];
                    out.push(v);
                }
            }
        }
    }
    Some(out)
}

pub fn decompress_lz77_11(data: &[u8], offset: usize, max_out: usize) -> Option<Vec<u8>> {
    if offset + 4 > data.len() || data[offset] != 0x11 {
        return None;
    }
    let mut size = (data[offset + 1] as usize)
        | ((data[offset + 2] as usize) << 8)
        | ((data[offset + 3] as usize) << 16);
    let mut pos = offset + 4;
    if size == 0 {
        if pos + 4 > data.len() {
            return None;
        }
        size = u32::from_le_bytes([data[pos], data[pos + 1], data[pos + 2], data[pos + 3]]) as usize;
        pos += 4;
    }
    if size < 16 || size > max_out {
        return None;
    }
    let mut out = Vec::with_capacity(size.min(65536));
    while out.len() < size {
        if pos >= data.len() {
            return None;
        }
        let flags = data[pos];
        pos += 1;
        for bit in 0..8 {
            if out.len() >= size {
                break;
            }
            if (flags & (0x80 >> bit)) == 0 {
                if pos >= data.len() {
                    return None;
                }
                out.push(data[pos]);
                pos += 1;
            } else {
                if pos + 2 > data.len() {
                    return None;
                }
                let b0 = data[pos] as usize;
                let indicator = b0 >> 4;
                let (len, disp) = match indicator {
                    0 => {
                        if pos + 3 > data.len() {
                            return None;
                        }
                        let b1 = data[pos + 1] as usize;
                        let b2 = data[pos + 2] as usize;
                        pos += 3;
                        ((((b0 & 0x0F) << 4) | (b1 >> 4)) + 0x11, (((b1 & 0x0F) << 8) | b2) + 1)
                    }
                    1 => {
                        if pos + 4 > data.len() {
                            return None;
                        }
                        let b1 = data[pos + 1] as usize;
                        let b2 = data[pos + 2] as usize;
                        let b3 = data[pos + 3] as usize;
                        pos += 4;
                        (
                            (((b0 & 0x0F) << 12) | (b1 << 4) | (b2 >> 4)) + 0x111,
                            (((b2 & 0x0F) << 8) | b3) + 1,
                        )
                    }
                    _ => {
                        let b1 = data[pos + 1] as usize;
                        pos += 2;
                        (indicator + 1, (((b0 & 0x0F) << 8) | b1) + 1)
                    }
                };
                if disp > out.len() {
                    return None;
                }
                for _ in 0..len {
                    if out.len() >= size {
                        break;
                    }
                    let v = out[out.len() - disp];
                    out.push(v);
                }
            }
        }
    }
    Some(out)
}

pub fn decompress_yaz0(data: &[u8], offset: usize, max_out: usize) -> Option<Vec<u8>> {
    if offset + 16 > data.len() || &data[offset..offset + 4] != b"Yaz0" {
        return None;
    }
    let size = u32::from_be_bytes([
        data[offset + 4],
        data[offset + 5],
        data[offset + 6],
        data[offset + 7],
    ]) as usize;
    if size < 16 || size > max_out {
        return None;
    }
    let mut out = Vec::with_capacity(size.min(65536));
    let mut pos = offset + 16;
    let mut valid_bits = 0u8;
    let mut code_byte = 0u8;
    while out.len() < size {
        if valid_bits == 0 {
            if pos >= data.len() {
                return None;
            }
            code_byte = data[pos];
            pos += 1;
            valid_bits = 8;
        }
        if (code_byte & 0x80) != 0 {
            if pos >= data.len() {
                return None;
            }
            out.push(data[pos]);
            pos += 1;
        } else {
            if pos + 2 > data.len() {
                return None;
            }
            let b1 = data[pos] as usize;
            let b2 = data[pos + 1] as usize;
            pos += 2;
            let dist = (((b1 & 0x0F) << 8) | b2) + 1;
            let nib = b1 >> 4;
            let num = if nib == 0 {
                if pos >= data.len() {
                    return None;
                }
                let v = data[pos] as usize + 0x12;
                pos += 1;
                v
            } else {
                nib + 2
            };
            if dist > out.len() {
                return None;
            }
            for _ in 0..num {
                if out.len() >= size {
                    break;
                }
                let v = out[out.len() - dist];
                out.push(v);
            }
        }
        code_byte <<= 1;
        valid_bits -= 1;
    }
    Some(out)
}

// =========================================================================
// 4. NES / SNES / Genesis / GB / GBA / NDS / PCE / N64 Header & Mapper Decoders
// =========================================================================

/// Returns ROM header byte ranges that must never be overwritten by string patching.
pub fn protected_header_ranges(ext: &str, len: usize) -> Vec<(usize, usize)> {
    let mut ranges = Vec::new();
    match ext.to_ascii_lowercase().as_str() {
        "nes" | "unf" => {
            if len >= 16 {
                ranges.push((0, 16));
            }
        }
        "gb" | "gbc" => {
            if len >= 0x150 {
                ranges.push((0x100, 0x150));
            }
        }
        "gba" => {
            if len >= 0xC0 {
                ranges.push((0, 0xC0));
            }
        }
        "gen" | "md" | "bin" | "smd" => {
            let base = if ext.eq_ignore_ascii_case("smd") && len % 16384 == 512 { 512 } else { 0 };
            if len >= base + 0x200 {
                ranges.push((0, base + 0x200));
            }
        }
        "sfc" | "smc" => {
            let base = if len % 1024 == 512 { 512 } else { 0 };
            if base > 0 {
                ranges.push((0, base));
            }
            for hdr in [0x7FB0usize, 0xFFB0, 0x40FFB0] {
                if len >= base + hdr + 0x50 {
                    ranges.push((base + hdr, base + hdr + 0x50));
                }
            }
        }
        "n64" | "z64" | "v64" => {
            if len >= 0x1000 {
                ranges.push((0, 0x1000));
            }
        }
        "nds" => {
            if len >= 0x200 {
                ranges.push((0, 0x200));
            }
        }
        _ => {}
    }
    ranges
}

/// Re-interleave a flat Sega Mega Drive binary into Super Magic Drive (.smd) 16KB blocks with 512-byte header.
pub fn interleave_smd(flat: &[u8], header_512: &[u8]) -> Vec<u8> {
    let mut out = Vec::with_capacity(512 + flat.len());
    if header_512.len() == 512 {
        out.extend_from_slice(header_512);
    } else {
        out.resize(512, 0);
        out[0] = (flat.len() / 16384) as u8;
        out[1] = 0x03;
        out[8] = 0xAA;
        out[9] = 0xBB;
        out[10] = 0x06;
    }
    for chunk in flat.chunks(16384) {
        if chunk.len() < 16384 {
            out.extend_from_slice(chunk);
            continue;
        }
        let mut blk = [0u8; 16384];
        for i in 0..8192 {
            blk[i] = chunk[i * 2 + 1];
            blk[8192 + i] = chunk[i * 2];
        }
        out.extend_from_slice(&blk);
    }
    out
}

pub fn nes_mapper_name(mapper: u16) -> &'static str {
    match mapper {
        0 => "NROM",
        1 => "Nintendo MMC1 (SxROM)",
        2 => "UxROM",
        3 => "CNROM",
        4 => "Nintendo MMC3 (TxROM)",
        5 => "Nintendo MMC5 (ExROM)",
        7 => "AxROM",
        9 => "Nintendo MMC2 (PxROM)",
        10 => "Nintendo MMC4 (FxROM)",
        11 => "Color Dreams",
        16 => "Bandai FCG",
        18 => "Jaleco SS88006",
        19 => "Namco 163",
        21 | 22 | 23 | 25 => "Konami VRC2/VRC4",
        24 | 26 => "Konami VRC6",
        34 => "BNROM/NINA-001",
        64 => "Tengen RAMBO-1",
        66 => "GxROM",
        69 => "Sunsoft FME-7",
        71 => "Camerica/Codemasters",
        73 => "Konami VRC3",
        75 => "Konami VRC1",
        85 => "Konami VRC7",
        118 => "TxSROM",
        119 => "TQROM",
        206 => "DxROM/Namco 118",
        _ => "Custom/Other Mapper",
    }
}

pub fn parse_nes_header(raw: &[u8]) -> Option<(RomAnalysisInfo, usize, usize)> {
    if raw.len() < 16 || &raw[0..4] != b"NES\x1A" {
        return None;
    }
    let is_nes2 = (raw[7] & 0x0C) == 0x08;
    let prg_units = if is_nes2 {
        (raw[4] as usize) | (((raw[9] & 0x0F) as usize) << 8)
    } else {
        raw[4] as usize
    };
    let chr_units = if is_nes2 {
        (raw[5] as usize) | (((raw[9] >> 4) as usize) << 8)
    } else {
        raw[5] as usize
    };
    let prg_size = prg_units * 16 * 1024;
    let chr_size = chr_units * 8 * 1024;
    let mut mapper = ((raw[6] >> 4) | (raw[7] & 0xF0)) as u16;
    if is_nes2 {
        mapper |= ((raw[8] & 0x0F) as u16) << 8;
    }
    let has_battery = (raw[6] & 0x02) != 0;
    let trainer = if (raw[6] & 0x04) != 0 { 512 } else { 0 };
    let tv = if (raw[9] & 0x01) != 0 { "PAL" } else { "NTSC" };
    let prg_start = (16 + trainer).min(raw.len());
    let prg_end = (prg_start + prg_size).min(raw.len());

    let mut notes = vec![
        format!("PRG: {} KB", prg_size / 1024),
        if chr_size > 0 { format!("CHR-ROM: {} KB", chr_size / 1024) } else { "CHR-RAM".to_string() },
    ];
    if has_battery {
        notes.push("SRAM/Battery".to_string());
    }
    let info = RomAnalysisInfo {
        platform_detail: if is_nes2 { "NES 2.0".to_string() } else { "NES (iNES)".to_string() },
        mapper_or_layout: format!("Mapper #{mapper} {}", nes_mapper_name(mapper)),
        internal_title: None,
        region: Some(tv.to_string()),
        notes,
    };
    Some((info, prg_start, prg_end))
}

fn snes_header_score(rom: &[u8], off: usize) -> i32 {
    if off + 0x20 > rom.len() {
        return -1;
    }
    let mut score = 0i32;
    let comp = u16::from_le_bytes([rom[off + 0x1C], rom[off + 0x1D]]);
    let sum = u16::from_le_bytes([rom[off + 0x1E], rom[off + 0x1F]]);
    if (comp ^ sum) == 0xFFFF {
        score += 4;
    }
    let title = &rom[off..off + 21];
    let printable = title.iter().filter(|&&b| (0x20..=0x7E).contains(&b)).count();
    if printable >= 18 {
        score += 2;
    }
    let mode = rom[off + 0x15] & 0x0F;
    if (off == 0x7FC0 && mode == 0) || (off == 0xFFC0 && mode == 1) || (off == 0x40FFC0 && mode == 5) {
        score += 2;
    }
    let rom_type = rom[off + 0x16];
    if rom_type <= 0x06 || matches!(rom_type, 0x13..=0x1A | 0x33..=0x35 | 0x43 | 0x45 | 0xE3 | 0xF3) {
        score += 1;
    }
    score
}

pub fn parse_snes_header(raw: &[u8]) -> (RomAnalysisInfo, usize) {
    let base = if raw.len() % 1024 == 512 { 512 } else { 0 };
    let rom = &raw[base..];
    let candidates = [(0x7FC0usize, "LoROM"), (0xFFC0usize, "HiROM"), (0x40FFC0usize, "ExHiROM")];
    let (best_off, layout) = candidates
        .iter()
        .map(|&(o, n)| (snes_header_score(rom, o), o, n))
        .max_by_key(|x| x.0)
        .map(|(_, o, n)| (o, n))
        .unwrap_or((0x7FC0, "LoROM"));

    let mut title = None;
    let mut region = None;
    let mut notes = Vec::new();
    if best_off + 0x20 <= rom.len() {
        let t = String::from_utf8_lossy(&rom[best_off..best_off + 21]).trim().to_string();
        if t.chars().all(|c| c.is_ascii_graphic() || c == ' ') && !t.is_empty() {
            title = Some(t);
        }
        let chip = rom[best_off + 0x16];
        let coproc = match chip & 0xF0 {
            0x10 => Some("SuperFX"),
            0x20 => Some("OBC-1"),
            0x30 => Some("SA-1"),
            0x40 => Some("S-DD1"),
            0xF0 => Some("DSP/Custom"),
            _ => None,
        };
        if let Some(cp) = coproc {
            notes.push(format!("Coprocessor: {cp}"));
        }
        region = Some(
            match rom[best_off + 0x19] {
                0x00 => "JPN (NTSC)",
                0x01 => "USA (NTSC)",
                0x02..=0x0C => "EUR (PAL)",
                _ => "WW",
            }
            .to_string(),
        );
        notes.push(format!("Size: {} KB", rom.len() / 1024));
    }
    let info = RomAnalysisInfo {
        platform_detail: "SNES".to_string(),
        mapper_or_layout: layout.to_string(),
        internal_title: title,
        region,
        notes,
    };
    (info, base)
}

pub fn parse_genesis_header(raw: &[u8]) -> (RomAnalysisInfo, Option<Vec<u8>>) {
    let deint = deinterleave_smd(raw);
    let data = deint.as_deref().unwrap_or(raw);
    let mut info = RomAnalysisInfo {
        platform_detail: if deint.is_some() { "Sega Genesis (SMD)".to_string() } else { "Sega Genesis / MD".to_string() },
        mapper_or_layout: "Motorola 68000".to_string(),
        internal_title: None,
        region: None,
        notes: vec![format!("Size: {} KB", data.len() / 1024)],
    };
    if data.len() >= 0x200 {
        let dom = String::from_utf8_lossy(&data[0x120..0x150]).trim().to_string();
        let over = String::from_utf8_lossy(&data[0x150..0x180]).trim().to_string();
        let chosen = if !over.is_empty() && over.bytes().all(|b| (0x20..=0x7E).contains(&b)) && over.chars().filter(|c| c.is_ascii_alphanumeric()).count() >= 3 {
            over
        } else if dom.bytes().all(|b| (0x20..=0x7E).contains(&b)) {
            dom
        } else {
            String::new()
        };
        if !chosen.is_empty() {
            info.internal_title = Some(chosen.split_whitespace().collect::<Vec<_>>().join(" "));
        }
        let reg = String::from_utf8_lossy(&data[0x1F0..0x200]).trim().to_string();
        if !reg.is_empty() && reg.bytes().all(|b| (0x20..=0x7E).contains(&b)) {
            info.region = Some(format!("Region: {reg}"));
        }
    }
    (info, deint)
}

pub fn parse_sms_gg_header(raw: &[u8]) -> Option<RomAnalysisInfo> {
    for &off in &[0x7FF0usize, 0x3FF0, 0x1FF0] {
        if off + 16 <= raw.len() && &raw[off..off + 8] == b"TMR SEGA" {
            let reg_code = raw[off + 15] >> 4;
            let reg = match reg_code {
                3 => "SMS JPN",
                4 => "SMS Export",
                5 => "GG JPN",
                6 => "GG Export",
                7 => "GG Intl",
                _ => "Sega 8-bit",
            };
            return Some(RomAnalysisInfo {
                platform_detail: "SMS / Game Gear".to_string(),
                mapper_or_layout: "Z80 Sega Mapper".to_string(),
                internal_title: None,
                region: Some(reg.to_string()),
                notes: vec![format!("Size: {} KB", raw.len() / 1024)],
            });
        }
    }
    None
}

pub fn parse_gb_header(raw: &[u8]) -> RomAnalysisInfo {
    let mut info = RomAnalysisInfo {
        platform_detail: "Game Boy".to_string(),
        mapper_or_layout: "ROM ONLY".to_string(),
        internal_title: None,
        region: None,
        notes: vec![format!("Size: {} KB", raw.len() / 1024)],
    };
    if raw.len() >= 0x150 {
        let cgb = raw[0x143];
        if cgb == 0x80 || cgb == 0xC0 {
            info.platform_detail = if cgb == 0xC0 { "Game Boy Color".to_string() } else { "GB / GBC".to_string() };
        }
        let t = String::from_utf8_lossy(&raw[0x134..0x143]).trim_matches('\0').trim().to_string();
        if !t.is_empty() && t.bytes().all(|b| (0x20..=0x7E).contains(&b)) {
            info.internal_title = Some(t);
        }
        info.mapper_or_layout = match raw[0x147] {
            0x00 => "ROM ONLY",
            0x01..=0x03 => "MBC1",
            0x05..=0x06 => "MBC2",
            0x0F..=0x13 => "MBC3",
            0x19..=0x1E => "MBC5",
            0x20 => "MBC6",
            0x22 => "MBC7",
            0xFE => "HuC3",
            0xFF => "HuC1",
            _ => "Custom MBC",
        }
        .to_string();
        info.region = Some(if raw[0x14A] == 0 { "JPN" } else { "Overseas" }.to_string());
    }
    info
}

pub fn parse_gba_header(raw: &[u8]) -> RomAnalysisInfo {
    let mut info = RomAnalysisInfo {
        platform_detail: "Game Boy Advance".to_string(),
        mapper_or_layout: "ARM7TDMI (0x08000000)".to_string(),
        internal_title: None,
        region: None,
        notes: vec![format!("Size: {} KB", raw.len() / 1024)],
    };
    if raw.len() >= 0xC0 {
        let title = String::from_utf8_lossy(&raw[0xA0..0xAC]).trim_matches('\0').trim().to_string();
        let code = String::from_utf8_lossy(&raw[0xAC..0xB0]).trim().to_string();
        if !title.is_empty() {
            info.internal_title = Some(format!("{title} [{code}]"));
        }
        info.region = Some(
            match code.as_bytes().get(3).copied().unwrap_or(0) {
                b'J' => "JPN",
                b'E' => "USA",
                b'P' => "EUR",
                _ => "WW",
            }
            .to_string(),
        );
    }
    info
}

// =========================================================================
// 5. Structured Binary Containers: NDS NitroFS/BMG/NARC, GameMaker, Unreal, Godot, Bethesda, NScripter, ASAR, ISO9660, PE/ELF
// =========================================================================

fn read_u16_le(b: &[u8], off: usize) -> Option<u16> {
    if off + 2 <= b.len() {
        Some(u16::from_le_bytes([b[off], b[off + 1]]))
    } else {
        None
    }
}

fn read_u32_le(b: &[u8], off: usize) -> Option<u32> {
    if off + 4 <= b.len() {
        Some(u32::from_le_bytes([b[off], b[off + 1], b[off + 2], b[off + 3]]))
    } else {
        None
    }
}

fn read_u32_be(b: &[u8], off: usize) -> Option<u32> {
    if off + 4 <= b.len() {
        Some(u32::from_be_bytes([b[off], b[off + 1], b[off + 2], b[off + 3]]))
    } else {
        None
    }
}

fn read_u64_le(b: &[u8], off: usize) -> Option<u64> {
    if off + 8 <= b.len() {
        Some(u64::from_le_bytes([
            b[off], b[off + 1], b[off + 2], b[off + 3], b[off + 4], b[off + 5], b[off + 6], b[off + 7],
        ]))
    } else {
        None
    }
}

fn push_bin_entry(
    out: &mut Vec<StudioTextEntry>,
    seen: &mut HashSet<String>,
    fname: &str,
    location: String,
    encoding: &str,
    offset: Option<u64>,
    max_bytes: Option<usize>,
    original: String,
    context: &str,
    limit: usize,
) {
    if out.len() >= limit {
        return;
    }
    let clean = original.trim().to_string();
    if clean.is_empty() || !seen.insert(clean.clone()) {
        return;
    }
    out.push(StudioTextEntry {
        id: format!("bin_{:05}", out.len() + 1),
        index: out.len() + 1,
        source_file: fname.to_string(),
        location,
        encoding: encoding.to_string(),
        offset,
        max_bytes: max_bytes.filter(|&m| m > 0),
        original: clean,
        translation: String::new(),
        context: context.to_string(),
        status: "untranslated".to_string(),
        warnings: Vec::new(),
        byte_len: 0,
        pointer_offset: None,
        pointer_width: None,
        pointer_base: None,
        pointer_be: false,
        container_path: None,
        review_state: String::new(),
    });
}

/// Nintendo BMG (MESGbmg1) message table parser (NDS / Wii / GC)
pub fn parse_bmg_bytes(data: &[u8], source_label: &str, limit: usize, out: &mut Vec<StudioTextEntry>, seen: &mut HashSet<String>) -> usize {
    if data.len() < 32 || &data[0..8] != b"MESGbmg1" {
        return 0;
    }
    let before = out.len();
    let mut pos = 0x20usize;
    let mut inf_off = None;
    let mut dat_off = None;
    let mut dat_sz = 0usize;
    let mut enc_flag = 1u8;
    if data.len() > 0x10 {
        enc_flag = data[0x10];
    }
    while pos + 8 <= data.len() {
        let tag = &data[pos..pos + 4];
        let csz = read_u32_le(data, pos + 4).unwrap_or(0) as usize;
        if csz < 8 || pos + csz > data.len() {
            break;
        }
        if tag == b"INF1" {
            inf_off = Some((pos, csz));
        } else if tag == b"DAT1" {
            dat_off = Some(pos + 8);
            dat_sz = csz - 8;
        }
        pos += csz;
    }
    let (Some((ioff, _)), Some(doff)) = (inf_off, dat_off) else { return 0 };
    let count = read_u16_le(data, ioff + 8).unwrap_or(0) as usize;
    let stride = read_u16_le(data, ioff + 10).unwrap_or(8) as usize;
    if stride < 4 {
        return 0;
    }
    let dat = &data[doff..(doff + dat_sz).min(data.len())];
    for idx in 0..count.min(limit) {
        let epos = ioff + 16 + idx * stride;
        if epos + 4 > data.len() {
            break;
        }
        let s_off = read_u32_le(data, epos).unwrap_or(0) as usize;
        if s_off >= dat.len() {
            continue;
        }
        let decoded = if enc_flag == 2 {
            // UTF-16LE
            let mut units = Vec::new();
            let mut p = s_off;
            while p + 1 < dat.len() {
                let u = u16::from_le_bytes([dat[p], dat[p + 1]]);
                if u == 0 {
                    break;
                }
                if u >= 0x20 || u == 0x0A {
                    units.push(u);
                }
                p += 2;
            }
            String::from_utf16_lossy(&units)
        } else if enc_flag == 3 {
            // Shift-JIS / ASCII
            let mut p = s_off;
            let mut s = String::new();
            while p < dat.len() && dat[p] != 0 {
                let b = dat[p];
                if (0x20..=0x7E).contains(&b) || b == b'\n' {
                    s.push(b as char);
                    p += 1;
                } else if p + 1 < dat.len() {
                    if let Some(ch) = decode_sjis_char(b, dat[p + 1]) {
                        s.push(ch);
                        p += 2;
                    } else {
                        break;
                    }
                } else {
                    break;
                }
            }
            s
        } else {
            // CP1252/UTF-8
            let end = dat[s_off..].iter().position(|&b| b == 0).map(|x| s_off + x).unwrap_or(dat.len());
            String::from_utf8_lossy(&dat[s_off..end]).to_string()
        };
        if decoded.trim().chars().count() >= 2 && is_plausible_game_text(&decoded, true) {
            push_bin_entry(
                out,
                seen,
                source_label,
                format!("BMG#{idx}"),
                if enc_flag == 2 { "UTF-16LE" } else { "UTF-8" },
                None,
                None,
                decoded,
                "BMG",
                limit,
            );
        }
    }
    out.len() - before
}

/// Nintendo NARC container parser
fn parse_narc_subfiles(data: &[u8]) -> Vec<Vec<u8>> {
    let mut files = Vec::new();
    if data.len() < 32 || &data[0..4] != b"NARC" {
        return files;
    }
    let mut pos = 16usize;
    let mut entries: Vec<(usize, usize)> = Vec::new();
    let mut gmif_base = None;
    while pos + 8 <= data.len() {
        let tag = &data[pos..pos + 4];
        let csz = read_u32_le(data, pos + 4).unwrap_or(0) as usize;
        if csz < 8 || pos + csz > data.len() {
            break;
        }
        if tag == b"BTAF" && pos + 12 <= data.len() {
            let cnt = read_u32_le(data, pos + 8).unwrap_or(0) as usize;
            for i in 0..cnt.min(512) {
                let eo = pos + 12 + i * 8;
                if eo + 8 > pos + csz {
                    break;
                }
                let s = read_u32_le(data, eo).unwrap_or(0) as usize;
                let e = read_u32_le(data, eo + 4).unwrap_or(0) as usize;
                if e > s {
                    entries.push((s, e));
                }
            }
        } else if tag == b"GMIF" {
            gmif_base = Some(pos + 8);
        }
        pos += csz;
    }
    if let Some(gb) = gmif_base {
        for (s, e) in entries {
            if gb + e <= data.len() && e - s <= 4 * 1024 * 1024 {
                files.push(data[gb + s..gb + e].to_vec());
            }
        }
    }
    files
}

fn walk_nitrofs_dir(
    rom: &[u8],
    fnt_off: usize,
    fnt_sz: usize,
    fat_off: usize,
    fat_sz: usize,
    dir_id: u16,
    prefix: &str,
    depth: u8,
    out_files: &mut Vec<(String, usize, usize)>,
) {
    if depth > 6 || out_files.len() >= 1500 {
        return;
    }
    let idx = (dir_id & 0x0FFF) as usize;
    let entry_off = fnt_off + idx * 8;
    if entry_off + 8 > fnt_off + fnt_sz || entry_off + 8 > rom.len() {
        return;
    }
    let sub_off = read_u32_le(rom, entry_off).unwrap_or(0) as usize;
    let first_fid = read_u16_le(rom, entry_off + 4).unwrap_or(0) as usize;
    let mut pos = fnt_off + sub_off;
    let mut cur_fid = first_fid;
    while pos < fnt_off + fnt_sz && pos < rom.len() && out_files.len() < 1500 {
        let len_byte = rom[pos];
        pos += 1;
        if len_byte == 0 {
            break;
        }
        let is_dir = (len_byte & 0x80) != 0;
        let nlen = (len_byte & 0x7F) as usize;
        if pos + nlen > rom.len() {
            break;
        }
        let name = String::from_utf8_lossy(&rom[pos..pos + nlen]).to_string();
        pos += nlen;
        let full = if prefix.is_empty() { name.clone() } else { format!("{prefix}/{name}") };
        if is_dir {
            if pos + 2 > rom.len() {
                break;
            }
            let sub_id = read_u16_le(rom, pos).unwrap_or(0);
            pos += 2;
            walk_nitrofs_dir(rom, fnt_off, fnt_sz, fat_off, fat_sz, sub_id, &full, depth + 1, out_files);
        } else {
            let fe = fat_off + cur_fid * 8;
            if fe + 8 <= fat_off + fat_sz && fe + 8 <= rom.len() {
                let s = read_u32_le(rom, fe).unwrap_or(0) as usize;
                let e = read_u32_le(rom, fe + 4).unwrap_or(0) as usize;
                if e > s && e <= rom.len() {
                    out_files.push((full, s, e));
                }
            }
            cur_fid += 1;
        }
    }
}

pub fn extract_nds_nitrofs(
    raw: &[u8],
    fname: &str,
    limit: usize,
) -> Option<(RomAnalysisInfo, Vec<StudioTextEntry>)> {
    if raw.len() < 0x200 {
        return None;
    }
    let fnt_off = read_u32_le(raw, 0x40)? as usize;
    let fnt_sz = read_u32_le(raw, 0x44)? as usize;
    let fat_off = read_u32_le(raw, 0x48)? as usize;
    let fat_sz = read_u32_le(raw, 0x4C)? as usize;
    if fnt_off == 0 || fnt_sz < 8 || fat_off == 0 || fat_sz < 8 {
        return None;
    }
    if fnt_off + fnt_sz > raw.len() || fat_off + fat_sz > raw.len() {
        return None;
    }

    let title = String::from_utf8_lossy(&raw[0x00..0x0C]).trim_matches('\0').trim().to_string();
    let code = String::from_utf8_lossy(&raw[0x0C..0x10]).trim().to_string();
    let mut files = Vec::new();
    walk_nitrofs_dir(raw, fnt_off, fnt_sz, fat_off, fat_sz, 0xF000, "", 0, &mut files);

    let mut texts = Vec::new();
    let mut seen = HashSet::new();
    for (vpath, s, e) in &files {
        if texts.len() >= limit {
            break;
        }
        let low = vpath.to_ascii_lowercase();
        let slice = &raw[*s..*e];
        if slice.is_empty() || slice.len() > 8 * 1024 * 1024 {
            continue;
        }
        // Check BMG directly
        if slice.len() >= 32 && &slice[0..8] == b"MESGbmg1" {
            parse_bmg_bytes(slice, vpath, limit, &mut texts, &mut seen);
            continue;
        }
        // Check LZ77-compressed BMG / NARC
        let decomp = if slice[0] == 0x10 {
            decompress_lz77_10(slice, 0, 8 * 1024 * 1024)
        } else if slice[0] == 0x11 {
            decompress_lz77_11(slice, 0, 8 * 1024 * 1024)
        } else {
            None
        };
        let payload = decomp.as_deref().unwrap_or(slice);
        if payload.len() >= 32 && &payload[0..8] == b"MESGbmg1" {
            parse_bmg_bytes(payload, vpath, limit, &mut texts, &mut seen);
            continue;
        }
        if payload.len() >= 32 && &payload[0..4] == b"NARC" {
            for (si, sub) in parse_narc_subfiles(payload).into_iter().enumerate() {
                if texts.len() >= limit {
                    break;
                }
                if sub.len() >= 32 && &sub[0..8] == b"MESGbmg1" {
                    parse_bmg_bytes(&sub, &format!("{vpath}[{si}]"), limit, &mut texts, &mut seen);
                } else if sub.len() >= 8 && (low.contains("mess") || low.contains("text") || low.contains("msg")) {
                    scan_smart_text_buffer(&sub, &format!("{vpath}[{si}]"), "auto", true, limit, &mut texts, &mut seen);
                }
            }
            continue;
        }
        // Plain text / structured NitroFS files
        if low.ends_with(".txt") || low.ends_with(".xml") || low.ends_with(".json") || low.ends_with(".csv") || low.ends_with(".ini") || low.ends_with(".cfg") {
            let txt = String::from_utf8_lossy(payload);
            for (li, line) in txt.lines().enumerate() {
                if texts.len() >= limit {
                    break;
                }
                let tr = line.trim();
                if tr.chars().count() >= 3 && is_plausible_game_text(tr, true) {
                    push_bin_entry(&mut texts, &mut seen, vpath, format!("L{}", li + 1), "UTF-8", None, None, tr.to_string(), "NitroFS", limit);
                }
            }
        } else if low.ends_with(".msg") || low.ends_with(".mes") || low.ends_with(".bmg") || low.ends_with(".bin") && (low.contains("mess") || low.contains("text") || low.contains("str") || low.contains("msg") || low.contains("talk")) {
            scan_smart_text_buffer(payload, vpath, "auto", true, limit, &mut texts, &mut seen);
        }
    }

    let info = RomAnalysisInfo {
        platform_detail: "Nintendo DS".to_string(),
        mapper_or_layout: format!("NitroFS ({} файлов)", files.len()),
        internal_title: Some(format!("{title} [{code}]")),
        region: Some(match code.as_bytes().get(3).copied().unwrap_or(0) {
            b'J' => "JPN",
            b'E' => "USA",
            b'P' => "EUR",
            _ => "WW",
        }.to_string()),
        notes: vec![format!("ROM: {} MB | {fname}", raw.len() / (1024 * 1024))],
    };
    Some((info, texts))
}

/// GameMaker data.win / game.ios / game.unx / game.droid IFF parser
pub fn extract_gamemaker_data_win(
    raw: &[u8],
    fname: &str,
    out_dir: &Path,
    limit: usize,
) -> Option<(RomAnalysisInfo, Vec<StudioTextEntry>, Vec<StudioTextureEntry>)> {
    if raw.len() < 16 || &raw[0..4] != b"FORM" {
        return None;
    }
    let mut pos = 8usize;
    let mut chunks: Vec<([u8; 4], usize, usize)> = Vec::new();
    while pos + 8 <= raw.len() {
        let mut tag = [0u8; 4];
        tag.copy_from_slice(&raw[pos..pos + 4]);
        let sz = read_u32_le(raw, pos + 4)? as usize;
        let data_start = pos + 8;
        let data_end = (data_start + sz).min(raw.len());
        chunks.push((tag, data_start, data_end));
        pos = data_end;
        if pos == data_start {
            break;
        }
    }
    if !chunks.iter().any(|(t, _, _)| t == b"STRG") {
        return None;
    }

    let mut texts = Vec::new();
    let mut seen = HashSet::new();
    if let Some((_, s, e)) = chunks.iter().find(|(t, _, _)| t == b"STRG").copied() {
        let count = read_u32_le(raw, s).unwrap_or(0) as usize;
        for i in 0..count.min(20_000) {
            if texts.len() >= limit {
                break;
            }
            let ptr_off = s + 4 + i * 4;
            if ptr_off + 4 > e {
                break;
            }
            let str_ptr = read_u32_le(raw, ptr_off).unwrap_or(0) as usize;
            if str_ptr + 4 >= raw.len() {
                continue;
            }
            let slen = read_u32_le(raw, str_ptr).unwrap_or(0) as usize;
            if slen < 3 || slen > 512 || str_ptr + 4 + slen > raw.len() {
                continue;
            }
            if let Ok(text) = std::str::from_utf8(&raw[str_ptr + 4..str_ptr + 4 + slen]) {
                // Skip GML snake_case identifiers / asset paths
                let looks_ident = !text.contains(' ') && (text.contains('_') || text.starts_with("spr_") || text.starts_with("obj_") || text.starts_with("rm_") || text.starts_with("snd_") || text.starts_with("gml_"));
                if !looks_ident && is_plausible_game_text(text, true) {
                    push_bin_entry(
                        &mut texts,
                        &mut seen,
                        fname,
                        format!("STRG#{i}"),
                        "UTF-8",
                        Some((str_ptr + 4) as u64),
                        Some(slen),
                        text.to_string(),
                        "GameMaker",
                        limit,
                    );
                }
            }
        }
    }

    // Extract embedded PNGs from TXTR chunk
    let mut textures = Vec::new();
    if let Some((_, s, e)) = chunks.iter().find(|(t, _, _)| t == b"TXTR").copied() {
        let png_sig = b"\x89PNG\r\n\x1a\n";
        let iend_sig = b"IEND\xAE\x42\x60\x82";
        let mut cursor = s;
        let mut idx = 0usize;
        while cursor + 16 < e && idx < 16 {
            let Some(rel_start) = raw[cursor..e].windows(png_sig.len()).position(|w| w == png_sig) else { break };
            let abs_start = cursor + rel_start;
            let Some(rel_end) = raw[abs_start..e].windows(iend_sig.len()).position(|w| w == iend_sig) else { break };
            let abs_end = abs_start + rel_end + iend_sig.len();
            let png_bytes = &raw[abs_start..abs_end];
            if let Ok(img) = image::load_from_memory(png_bytes) {
                let out_p = out_dir.join(format!("gm_txtr_{idx:02}.png"));
                if img.save(&out_p).is_ok() {
                    textures.push(StudioTextureEntry {
                        id: format!("gm_{idx:02}"),
                        name: format!("TXTR Page #{idx:02}"),
                        source_file: fname.to_string(),
                        format: "png".to_string(),
                        rom_offset: Some(abs_start as u64),
                        rom_byte_len: Some(png_bytes.len()),
                        width: img.width(),
                        height: img.height(),
                        original_png_path: clean_windows_path(&out_p),
                        edited_png_path: None,
                        original_url: None,
                        edited_url: None,
                        is_modified: false,
                    });
                    idx += 1;
                }
            }
            cursor = abs_end;
        }
    }

    let info = RomAnalysisInfo {
        platform_detail: "GameMaker".to_string(),
        mapper_or_layout: format!("IFF FORM ({} chunks)", chunks.len()),
        internal_title: None,
        region: None,
        notes: vec![format!("STRG texts: {} | TXTR PNGs: {}", texts.len(), textures.len())],
    };
    Some((info, texts, textures))
}

fn read_ue_fstring(data: &[u8], pos: &mut usize) -> Option<String> {
    let len = read_u32_le(data, *pos)? as i32;
    *pos += 4;
    if len == 0 {
        return Some(String::new());
    }
    if len > 0 {
        let ulen = len as usize;
        if *pos + ulen > data.len() {
            return None;
        }
        let slice = &data[*pos..*pos + ulen];
        *pos += ulen;
        let trimmed = slice.strip_suffix(&[0]).unwrap_or(slice);
        return Some(String::from_utf8_lossy(trimmed).to_string());
    }
    let chars = len.unsigned_abs() as usize;
    if chars > 1_048_576 {
        return None;
    }
    let byte_len = chars.checked_mul(2)?;
    if *pos + byte_len > data.len() {
        return None;
    }
    let mut u16s = Vec::with_capacity(chars);
    for i in 0..chars {
        let u = u16::from_le_bytes([data[*pos + i * 2], data[*pos + i * 2 + 1]]);
        if u != 0 {
            u16s.push(u);
        }
    }
    *pos += byte_len;
    Some(String::from_utf16_lossy(&u16s))
}

/// Unreal Engine .locres binary parser (v0 Legacy, v1 Compact, v2 Optimized, v3 OptimizedCRC32)
pub fn extract_unreal_locres(raw: &[u8], fname: &str, limit: usize) -> Option<(RomAnalysisInfo, Vec<StudioTextEntry>)> {
    const LOCRES_MAGIC: [u8; 16] = [
        0x0E, 0x14, 0x74, 0x75, 0x67, 0x4A, 0x03, 0xFC,
        0x4A, 0x15, 0x90, 0x9D, 0xC3, 0x37, 0x7F, 0x1B,
    ];
    let mut texts = Vec::new();
    let mut seen = HashSet::new();
    let mut pos = 0usize;
    let version = if raw.len() >= 25 && raw[0..16] == LOCRES_MAGIC {
        pos = 17;
        raw[16]
    } else {
        0u8
    };
    let mut string_table: Vec<String> = Vec::new();
    if version >= 1 {
        let str_arr_off = read_u64_le(raw, pos)? as usize;
        pos += 8;
        if str_arr_off < raw.len() {
            let mut sp = str_arr_off;
            if let Some(scnt) = read_u32_le(raw, sp) {
                sp += 4;
                for _ in 0..(scnt as usize).min(50_000) {
                    let Some(s) = read_ue_fstring(raw, &mut sp) else { break };
                    string_table.push(s);
                    if version >= 2 {
                        sp = sp.saturating_add(4); // refcount
                    }
                }
            }
        }
    }
    if version >= 2 {
        pos = pos.saturating_add(4); // total entries count
    }
    let ns_count = read_u32_le(raw, pos)? as usize;
    pos += 4;
    if ns_count > 50_000 {
        return None;
    }
    for _ in 0..ns_count {
        if texts.len() >= limit {
            break;
        }
        if version >= 2 {
            pos = pos.saturating_add(4); // ns hash
        }
        let Some(ns) = read_ue_fstring(raw, &mut pos) else { break };
        let Some(kcnt) = read_u32_le(raw, pos) else { break };
        pos += 4;
        for _ in 0..(kcnt as usize).min(50_000) {
            if texts.len() >= limit {
                break;
            }
            if version >= 2 {
                pos = pos.saturating_add(4); // key hash
            }
            let Some(key) = read_ue_fstring(raw, &mut pos) else { break };
            pos = pos.saturating_add(4); // source string hash
            let val = if version >= 1 {
                let Some(idx) = read_u32_le(raw, pos) else { break };
                pos += 4;
                string_table.get(idx as usize).cloned().unwrap_or_default()
            } else {
                let Some(s) = read_ue_fstring(raw, &mut pos) else { break };
                s
            };
            if !val.trim().is_empty() {
                let loc = if ns.is_empty() { key } else { format!("{ns}::{key}") };
                push_bin_entry(&mut texts, &mut seen, fname, loc, "UTF-8", None, None, val, "UE-LOCRES", limit);
            }
        }
    }
    if texts.is_empty() && version == 0 {
        return None;
    }
    let info = RomAnalysisInfo {
        platform_detail: "Unreal Engine".to_string(),
        mapper_or_layout: format!("LOCRES v{version}"),
        internal_title: None,
        region: None,
        notes: vec![format!("Entries: {}", texts.len())],
    };
    Some((info, texts))
}

/// Godot Engine .pck (GDPC v1/v2) reader
pub fn extract_godot_pck(raw: &[u8], fname: &str, limit: usize) -> Option<(RomAnalysisInfo, Vec<StudioTextEntry>)> {
    if raw.len() < 32 || &raw[0..4] != b"GDPC" {
        return None;
    }
    let pck_ver = read_u32_le(raw, 4)?;
    let _maj = read_u32_le(raw, 8)?;
    let _min = read_u32_le(raw, 12)?;
    let _pat = read_u32_le(raw, 16)?;
    let mut pos = 20usize;
    let file_base = if pck_ver >= 2 {
        let _flags = read_u32_le(raw, pos)?;
        pos += 4;
        let base = read_u64_le(raw, pos)? as usize;
        pos += 8;
        base
    } else {
        0usize
    };
    pos += 16 * 4; // reserved
    let file_cnt = read_u32_le(raw, pos)? as usize;
    pos += 4;
    let mut texts = Vec::new();
    let mut seen = HashSet::new();
    let mut parsed_files = 0usize;
    for _ in 0..file_cnt.min(10_000) {
        if pos + 4 > raw.len() {
            break;
        }
        let path_len = read_u32_le(raw, pos).unwrap_or(0) as usize;
        pos += 4;
        if path_len == 0 || path_len > 1024 || pos + path_len + 32 > raw.len() {
            break;
        }
        let vpath = String::from_utf8_lossy(&raw[pos..pos + path_len]).trim_matches('\0').to_string();
        pos += path_len;
        let f_off = read_u64_le(raw, pos).unwrap_or(0) as usize + file_base;
        let f_sz = read_u64_le(raw, pos + 8).unwrap_or(0) as usize;
        pos += 16 + 16; // offset+size+md5
        if pck_ver >= 2 {
            pos = pos.saturating_add(4); // flags
        }
        parsed_files += 1;
        if texts.len() >= limit || f_sz == 0 || f_sz > 2 * 1024 * 1024 || f_off + f_sz > raw.len() {
            continue;
        }
        let low = vpath.to_ascii_lowercase();
        if low.ends_with(".po") || low.ends_with(".csv") || low.ends_with(".json") || low.ends_with(".txt") || low.ends_with(".tscn") || low.ends_with(".tres") {
            let txt = String::from_utf8_lossy(&raw[f_off..f_off + f_sz]);
            for (li, line) in txt.lines().enumerate() {
                if texts.len() >= limit {
                    break;
                }
                let tr = line.trim();
                if low.ends_with(".tscn") || low.ends_with(".tres") {
                    if let Some((_, rhs)) = tr.split_once("text = \"") {
                        if let Some(val) = rhs.strip_suffix('"') {
                            if val.chars().count() >= 2 {
                                push_bin_entry(&mut texts, &mut seen, &vpath, format!("L{}", li + 1), "UTF-8", None, None, val.to_string(), "Godot", limit);
                            }
                        }
                    }
                } else if tr.chars().count() >= 3 && is_plausible_game_text(tr, true) {
                    push_bin_entry(&mut texts, &mut seen, &vpath, format!("L{}", li + 1), "UTF-8", None, None, tr.to_string(), "Godot", limit);
                }
            }
        }
    }
    let info = RomAnalysisInfo {
        platform_detail: "Godot Engine".to_string(),
        mapper_or_layout: format!("PCK v{pck_ver} ({parsed_files} files)"),
        internal_title: Some(fname.to_string()),
        region: None,
        notes: vec![format!("Texts: {}", texts.len())],
    };
    Some((info, texts))
}

/// Bethesda .strings / .dlstrings / .ilstrings parser
pub fn extract_bethesda_strings(raw: &[u8], fname: &str, ext: &str, limit: usize) -> Option<(RomAnalysisInfo, Vec<StudioTextEntry>)> {
    if raw.len() < 8 {
        return None;
    }
    let count = read_u32_le(raw, 0)? as usize;
    let data_sz = read_u32_le(raw, 4)? as usize;
    let dir_end = 8usize.checked_add(count.checked_mul(8)?)?;
    if count == 0 || count > 200_000 || dir_end + data_sz > raw.len() {
        return None;
    }
    let len_prefixed = matches!(ext, "dlstrings" | "ilstrings");
    let mut texts = Vec::new();
    let mut seen = HashSet::new();
    for i in 0..count.min(limit) {
        let eo = 8 + i * 8;
        let id = read_u32_le(raw, eo)?;
        let rel = read_u32_le(raw, eo + 4)? as usize;
        let abs = dir_end + rel;
        if abs >= raw.len() {
            continue;
        }
        let s = if len_prefixed {
            let slen = read_u32_le(raw, abs).unwrap_or(0) as usize;
            if abs + 4 + slen > raw.len() {
                continue;
            }
            let slice = &raw[abs + 4..abs + 4 + slen];
            let trimmed = slice.strip_suffix(&[0]).unwrap_or(slice);
            String::from_utf8(trimmed.to_vec()).unwrap_or_else(|_| decode_cp1251(trimmed))
        } else {
            let end = raw[abs..].iter().position(|&b| b == 0).map(|x| abs + x).unwrap_or(raw.len());
            let slice = &raw[abs..end];
            String::from_utf8(slice.to_vec()).unwrap_or_else(|_| decode_cp1251(slice))
        };
        if !s.trim().is_empty() {
            push_bin_entry(&mut texts, &mut seen, fname, format!("ID:{id:08X}"), "UTF-8", None, None, s, "Bethesda", limit);
        }
    }
    let info = RomAnalysisInfo {
        platform_detail: "Bethesda Engine".to_string(),
        mapper_or_layout: ext.to_ascii_uppercase(),
        internal_title: None,
        region: None,
        notes: vec![format!("Entries: {}", texts.len())],
    };
    Some((info, texts))
}

/// NScripter nscript.dat (XOR 0x84)
pub fn extract_nscripter_dat(raw: &[u8], fname: &str, limit: usize) -> Option<(RomAnalysisInfo, Vec<StudioTextEntry>)> {
    if raw.len() < 16 {
        return None;
    }
    let dec: Vec<u8> = raw.iter().take(2 * 1024 * 1024).map(|b| b ^ 0x84).collect();
    let head = String::from_utf8_lossy(&dec[..dec.len().min(512)]);
    if !head.contains("*define") && !head.contains(";mode") && !head.contains("game") {
        return None;
    }
    let mut texts = Vec::new();
    let mut seen = HashSet::new();
    let txt = String::from_utf8_lossy(&dec);
    for (li, line) in txt.lines().enumerate() {
        if texts.len() >= limit {
            break;
        }
        let tr = line.trim();
        if tr.is_empty() || tr.starts_with(';') || tr.starts_with('*') {
            continue;
        }
        if is_plausible_game_text(tr, true) {
            push_bin_entry(&mut texts, &mut seen, fname, format!("L{}", li + 1), "UTF-8", None, None, tr.to_string(), "NScripter", limit);
        }
    }
    let info = RomAnalysisInfo {
        platform_detail: "NScripter".to_string(),
        mapper_or_layout: "XOR 0x84".to_string(),
        internal_title: None,
        region: None,
        notes: vec![format!("Lines: {}", texts.len())],
    };
    Some((info, texts))
}

/// Electron app.asar archive parser
pub fn extract_asar(raw: &[u8], fname: &str, limit: usize) -> Option<(RomAnalysisInfo, Vec<StudioTextEntry>)> {
    if raw.len() < 16 {
        return None;
    }
    let json_len = read_u32_le(raw, 12)? as usize;
    if json_len < 4 || 16 + json_len > raw.len() {
        return None;
    }
    let header_json = std::str::from_utf8(&raw[16..16 + json_len]).ok()?;
    let val: Value = serde_json::from_str(header_json).ok()?;
    let base = 8 + read_u32_le(raw, 4)? as usize;
    let mut texts = Vec::new();
    let mut seen = HashSet::new();
    fn walk_asar(node: &Value, prefix: &str, raw: &[u8], base: usize, limit: usize, out: &mut Vec<StudioTextEntry>, seen: &mut HashSet<String>) {
        if out.len() >= limit {
            return;
        }
        if let Some(files) = node.get("files").and_then(|f| f.as_object()) {
            for (name, v) in files {
                let p = if prefix.is_empty() { name.clone() } else { format!("{prefix}/{name}") };
                if v.get("files").is_some() {
                    walk_asar(v, &p, raw, base, limit, out, seen);
                } else if let (Some(off_s), Some(sz)) = (
                    v.get("offset").and_then(|x| x.as_str()).and_then(|s| s.parse::<usize>().ok()),
                    v.get("size").and_then(|x| x.as_u64()).map(|x| x as usize),
                ) {
                    let low = p.to_ascii_lowercase();
                    if (low.ends_with(".json") || low.ends_with(".po") || low.ends_with(".txt"))
                        && !low.contains("node_modules/")
                        && !low.ends_with("package.json")
                        && sz > 0
                        && sz <= 1024 * 1024
                        && base + off_s + sz <= raw.len()
                    {
                        let s = String::from_utf8_lossy(&raw[base + off_s..base + off_s + sz]);
                        for (li, line) in s.lines().enumerate() {
                            if out.len() >= limit {
                                break;
                            }
                            let tr = line.trim();
                            if tr.chars().count() >= 4 && is_plausible_game_text(tr, true) {
                                push_bin_entry(out, seen, &p, format!("L{}", li + 1), "UTF-8", None, None, tr.to_string(), "ASAR", limit);
                            }
                        }
                    }
                }
            }
        }
    }
    walk_asar(&val, "", raw, base, limit, &mut texts, &mut seen);
    let info = RomAnalysisInfo {
        platform_detail: "Electron / ASAR".to_string(),
        mapper_or_layout: fname.to_string(),
        internal_title: None,
        region: None,
        notes: vec![format!("Texts: {}", texts.len())],
    };
    Some((info, texts))
}

/// ISO 9660 / BIN (Mode 1/2) Primary Volume Descriptor + root file discovery
pub fn extract_iso9660_info(raw: &[u8], fname: &str, limit: usize) -> Option<(RomAnalysisInfo, Vec<StudioTextEntry>)> {
    let (sector_sz, data_off) = if raw.len() > 17 * 2048 && &raw[16 * 2048 + 1..16 * 2048 + 6] == b"CD001" {
        (2048usize, 0usize)
    } else if raw.len() > 17 * 2352 && &raw[16 * 2352 + 16 + 1..16 * 2352 + 16 + 6] == b"CD001" {
        (2352usize, 16usize)
    } else if raw.len() > 17 * 2352 && &raw[16 * 2352 + 24 + 1..16 * 2352 + 24 + 6] == b"CD001" {
        (2352usize, 24usize)
    } else {
        return None;
    };
    let pvd_start = 16 * sector_sz + data_off;
    let pvd = &raw[pvd_start..pvd_start + 2048];
    let vol_id = String::from_utf8_lossy(&pvd[40..72]).trim().to_string();
    let root_lba = read_u32_le(pvd, 156 + 2)? as usize;
    let root_sz = read_u32_le(pvd, 156 + 10)? as usize;

    let mut listed = Vec::new();
    let mut texts = Vec::new();
    let mut seen = HashSet::new();
    if root_lba * sector_sz + data_off + root_sz.min(2048) <= raw.len() {
        let dir_base = root_lba * sector_sz + data_off;
        let mut p = 0usize;
        while p < root_sz.min(2048) && dir_base + p + 33 <= raw.len() {
            let rlen = raw[dir_base + p] as usize;
            if rlen < 33 || dir_base + p + rlen > raw.len() {
                break;
            }
            let rec = &raw[dir_base + p..dir_base + p + rlen];
            let lba = read_u32_le(rec, 2).unwrap_or(0) as usize;
            let sz = read_u32_le(rec, 10).unwrap_or(0) as usize;
            let flags = rec[25];
            let nlen = rec[32] as usize;
            if 33 + nlen <= rec.len() {
                let raw_name = String::from_utf8_lossy(&rec[33..33 + nlen]).to_string();
                let clean = raw_name.split(';').next().unwrap_or(&raw_name).to_string();
                if !clean.is_empty() && clean != "\0" && clean != "\x01" {
                    listed.push(clean.clone());
                    let low = clean.to_ascii_lowercase();
                    if (flags & 2) == 0 && (low.ends_with(".txt") || low.ends_with(".cnf") || low.ends_with(".xml") || low.ends_with(".json")) && sz <= 256 * 1024 {
                        let fstart = lba * sector_sz + data_off;
                        if fstart + sz <= raw.len() {
                            let s = String::from_utf8_lossy(&raw[fstart..fstart + sz]);
                            for (li, line) in s.lines().enumerate() {
                                if texts.len() >= limit {
                                    break;
                                }
                                let tr = line.trim();
                                if tr.chars().count() >= 3 && is_plausible_game_text(tr, true) {
                                    push_bin_entry(&mut texts, &mut seen, &clean, format!("L{}", li + 1), "UTF-8", None, None, tr.to_string(), "ISO9660", limit);
                                }
                            }
                        }
                    }
                }
            }
            p += rlen;
        }
    }
    let info = RomAnalysisInfo {
        platform_detail: "ISO 9660 Disc".to_string(),
        mapper_or_layout: format!("Sector {sector_sz}B (root: {} entries)", listed.len()),
        internal_title: if vol_id.is_empty() { Some(fname.to_string()) } else { Some(vol_id) },
        region: None,
        notes: vec![format!("Texts: {}", texts.len())],
    };
    Some((info, texts))
}

/// Extract PE/ELF read-only data sections ONLY (skips .text executable code!)
pub fn extract_pe_data_sections(raw: &[u8]) -> Option<(RomAnalysisInfo, Vec<(usize, usize)>)> {
    if raw.len() < 0x100 || &raw[0..2] != b"MZ" {
        return None;
    }
    let pe_off = read_u32_le(raw, 0x3C)? as usize;
    if pe_off + 24 > raw.len() || &raw[pe_off..pe_off + 4] != b"PE\0\0" {
        return None;
    }
    let num_sec = read_u16_le(raw, pe_off + 6)? as usize;
    let opt_sz = read_u16_le(raw, pe_off + 20)? as usize;
    let sec_table = pe_off + 24 + opt_sz;
    let mut ranges = Vec::new();
    let mut names = Vec::new();
    for i in 0..num_sec.min(64) {
        let so = sec_table + i * 40;
        if so + 40 > raw.len() {
            break;
        }
        let sname = String::from_utf8_lossy(&raw[so..so + 8]).trim_matches('\0').to_string();
        let raw_sz = read_u32_le(raw, so + 16).unwrap_or(0) as usize;
        let raw_ptr = read_u32_le(raw, so + 20).unwrap_or(0) as usize;
        let low = sname.to_ascii_lowercase();
        if (low.contains("rdata") || low == ".data" || low.contains("rsrc") || low.contains("rodata"))
            && raw_sz > 0
            && raw_ptr + raw_sz <= raw.len()
        {
            names.push(sname);
            ranges.push((raw_ptr, raw_ptr + raw_sz));
        }
    }
    let arch = match read_u16_le(raw, pe_off + 4).unwrap_or(0) {
        0x014C => "x86",
        0x8664 => "x64",
        0xAA64 => "ARM64",
        _ => "PE",
    };
    let info = RomAnalysisInfo {
        platform_detail: format!("Windows PE ({arch})"),
        mapper_or_layout: format!("Data sections: {}", names.join(", ")),
        internal_title: None,
        region: None,
        notes: Vec::new(),
    };
    Some((info, ranges))
}

pub fn extract_elf_data_sections(raw: &[u8]) -> Option<(RomAnalysisInfo, Vec<(usize, usize)>)> {
    if raw.len() < 64 || &raw[0..4] != b"\x7FELF" {
        return None;
    }
    let is_64 = raw[4] == 2;
    let le = raw[5] == 1;
    let r16 = |o: usize| if le { read_u16_le(raw, o) } else { if o + 2 <= raw.len() { Some(u16::from_be_bytes([raw[o], raw[o + 1]])) } else { None } };
    let r32 = |o: usize| if le { read_u32_le(raw, o) } else { read_u32_be(raw, o) };
    let r64 = |o: usize| -> Option<u64> {
        if o + 8 > raw.len() { return None; }
        let arr: [u8; 8] = raw[o..o + 8].try_into().ok()?;
        Some(if le { u64::from_le_bytes(arr) } else { u64::from_be_bytes(arr) })
    };
    let (shoff, shentsz, shnum, shstrndx) = if is_64 {
        let so = r64(40)? as usize;
        (so, r16(58)? as usize, r16(60)? as usize, r16(62)? as usize)
    } else {
        (r32(32)? as usize, r16(46)? as usize, r16(48)? as usize, r16(50)? as usize)
    };
    let str_hdr = shoff + shstrndx * shentsz;
    if str_hdr + shentsz > raw.len() {
        return None;
    }
    let str_off = if is_64 {
        r64(str_hdr + 24).unwrap_or(0) as usize
    } else {
        r32(str_hdr + 16).unwrap_or(0) as usize
    };
    let mut ranges = Vec::new();
    let mut names = Vec::new();
    for i in 0..shnum.min(96) {
        let sh = shoff + i * shentsz;
        if sh + shentsz > raw.len() {
            break;
        }
        let n_off = r32(sh).unwrap_or(0) as usize;
        let abs_n = str_off + n_off;
        if abs_n >= raw.len() {
            continue;
        }
        let end_n = raw[abs_n..].iter().position(|&b| b == 0).map(|x| abs_n + x).unwrap_or(abs_n);
        let sname = String::from_utf8_lossy(&raw[abs_n..end_n]).to_string();
        let (off, sz) = if is_64 {
            (r64(sh + 24).unwrap_or(0) as usize, r64(sh + 32).unwrap_or(0) as usize)
        } else {
            (r32(sh + 16).unwrap_or(0) as usize, r32(sh + 20).unwrap_or(0) as usize)
        };
        let low = sname.to_ascii_lowercase();
        if (low.contains("rodata") || low == ".data") && sz > 0 && off + sz <= raw.len() {
            names.push(sname);
            ranges.push((off, off + sz));
        }
    }
    let info = RomAnalysisInfo {
        platform_detail: if is_64 { "ELF64".to_string() } else { "ELF32".to_string() },
        mapper_or_layout: format!("Data sections: {}", names.join(", ")),
        internal_title: None,
        region: None,
        notes: Vec::new(),
    };
    Some((info, ranges))
}

// =========================================================================
// 6. Smart Multi-Encoding Binary Text Scanner (ZERO Opcode/Tile Garbage!)
// =========================================================================

pub fn scan_smart_text_buffer(
    bytes: &[u8],
    fname: &str,
    encoding: &str,
    relaxed_ptr: bool,
    limit: usize,
    out: &mut Vec<StudioTextEntry>,
    seen: &mut HashSet<String>,
) {
    let enc_low = encoding.to_ascii_lowercase();
    let want_all = enc_low == "auto" || enc_low == "rom_only" || enc_low.is_empty();

    // 1. ASCII / UTF-8
    if want_all || enc_low == "ascii" || enc_low == "utf8" || enc_low == "utf-8" {
        let mut i = 0usize;
        while i < bytes.len() && out.len() < limit {
            let b = bytes[i];
            if (0x20..=0x7E).contains(&b) || (b >= 0xC0 && enc_low != "ascii") {
                let start = i;
                while i < bytes.len() && ((0x20..=0x7E).contains(&bytes[i]) || (enc_low != "ascii" && bytes[i] >= 0x80)) {
                    i += 1;
                }
                let slice = &bytes[start..i];
                if slice.len() >= 4 && slice.len() <= 256 {
                    if let Ok(s) = std::str::from_utf8(slice) {
                        let tr = s.trim();
                        if tr.len() >= 4 && is_plausible_game_text(tr, relaxed_ptr) {
                            let is_ascii = tr.is_ascii();
                            let mut pad = i;
                            while pad < bytes.len() && bytes[pad] == 0x00 && pad - start < 256 {
                                pad += 1;
                            }
                            let slot = if pad > i { (pad - start).saturating_sub(1).max(slice.len()) } else { slice.len() };
                            push_bin_entry(
                                out,
                                seen,
                                fname,
                                format!("0x{start:06X}"),
                                if is_ascii { "ASCII" } else { "UTF-8" },
                                Some(start as u64),
                                Some(slot),
                                tr.to_string(),
                                if is_ascii { "ROM-ASCII" } else { "ROM-UTF8" },
                                limit,
                            );
                        }
                    }
                }
            } else {
                i += 1;
            }
        }
    }

    // 2. UTF-16LE
    if want_all || enc_low == "utf16le" || enc_low == "utf-16le" {
        let mut j = 0usize;
        while j + 8 < bytes.len() && out.len() < limit {
            let u = u16::from_le_bytes([bytes[j], bytes[j + 1]]);
            if (0x0020..=0x007E).contains(&u) || (0x0401..=0x0451).contains(&u) {
                let start = j;
                let mut units = Vec::new();
                while j + 1 < bytes.len() && units.len() < 160 {
                    let c = u16::from_le_bytes([bytes[j], bytes[j + 1]]);
                    if (0x0020..=0x007E).contains(&c) || (0x0401..=0x0451).contains(&c) || (0x3040..=0x30FF).contains(&c) {
                        units.push(c);
                        j += 2;
                    } else {
                        break;
                    }
                }
                if units.len() >= 4 {
                    let s = String::from_utf16_lossy(&units);
                    let tr = s.trim();
                    if tr.chars().count() >= 4 && is_plausible_game_text(tr, relaxed_ptr) {
                        push_bin_entry(
                            out,
                            seen,
                            fname,
                            format!("0x{start:06X}"),
                            "UTF-16LE",
                            Some(start as u64),
                            Some(units.len() * 2),
                            tr.to_string(),
                            "ROM-UTF16",
                            limit,
                        );
                    }
                }
            } else {
                j += 2;
            }
        }
    }

    // 3. UTF-16BE (explicit only to keep auto clean)
    if enc_low == "utf16be" || enc_low == "utf-16be" {
        let mut j = 0usize;
        while j + 8 < bytes.len() && out.len() < limit {
            let u = u16::from_be_bytes([bytes[j], bytes[j + 1]]);
            if (0x0020..=0x007E).contains(&u) || (0x0401..=0x0451).contains(&u) {
                let start = j;
                let mut units = Vec::new();
                while j + 1 < bytes.len() && units.len() < 160 {
                    let c = u16::from_be_bytes([bytes[j], bytes[j + 1]]);
                    if (0x0020..=0x007E).contains(&c) || (0x0401..=0x0451).contains(&c) {
                        units.push(c);
                        j += 2;
                    } else {
                        break;
                    }
                }
                if units.len() >= 4 {
                    let s = String::from_utf16_lossy(&units);
                    let tr = s.trim();
                    if tr.chars().count() >= 4 && is_plausible_game_text(tr, true) {
                        push_bin_entry(out, seen, fname, format!("0x{start:06X}"), "UTF-16BE", Some(start as u64), Some(units.len() * 2), tr.to_string(), "ROM-UTF16BE", limit);
                    }
                }
            } else {
                j += 2;
            }
        }
    }

    // 4. CP1251 / CP866 / KOI8-R / CP1252 / GBK / EUC-KR
    // Allow automatic CP866 detection on MS-DOS files (already-localized DOS games!),
    // while keeping strict explicit-only scanning for raw console opcodes.
    let low_fname_cyr = fname.to_ascii_lowercase();
    let is_dos_like = [".exe", ".ovr", ".ovl", ".com", ".dax", ".gff", ".dat", ".msg", ".rsc"]
        .iter()
        .any(|e| low_fname_cyr.ends_with(e));
    let cyr_modes: &[(&str, fn(&[u8]) -> String)] = match enc_low.as_str() {
        "cp1251" => &[("CP1251", decode_cp1251)],
        "cp866" => &[("CP866", decode_cp866)],
        "koi8r" | "koi8-r" => &[("KOI8-R", decode_koi8r)],
        "cp1252" => &[("CP1252", |b| re_workbench::decode_with_encoding_rs(b, "CP1252"))],
        "gbk" => &[("GBK", |b| re_workbench::decode_with_encoding_rs(b, "GBK"))],
        "euckr" | "euc-kr" => &[("EUC-KR", |b| re_workbench::decode_with_encoding_rs(b, "EUC-KR"))],
        _ if want_all && is_dos_like => &[("CP866", re_workbench::decode_cp866_ext)],
        _ => &[],
    };
    for &(label, decoder) in cyr_modes {
        let mut i = 0usize;
        while i < bytes.len() && out.len() < limit {
            let b = bytes[i];
            let is_cyr_byte = if label == "CP1251" { b >= 0xC0 } else { b >= 0x80 };
            if is_cyr_byte || (0x20..=0x7E).contains(&b) {
                let start = i;
                while i < bytes.len() && ((0x20..=0x7E).contains(&bytes[i]) || bytes[i] >= 0x80) && i - start < 192 {
                    i += 1;
                }
                let slice = &bytes[start..i];
                let high_cnt = slice.iter().filter(|&&x| x >= 0xC0).count();
                if slice.len() >= 5 && high_cnt >= 3 {
                    let s = decoder(slice);
                    let tr = s.trim();
                    let cyr_cnt = tr.chars().filter(|&c| is_cyrillic(c)).count();
                    if cyr_cnt >= 4 && is_plausible_game_text(tr, enc_low != "auto" && enc_low != "rom_only") {
                        push_bin_entry(out, seen, fname, format!("0x{start:06X}"), label, Some(start as u64), Some(slice.len()), tr.to_string(), label, limit);
                    }
                }
            } else {
                i += 1;
            }
        }
    }

    // 5. Shift-JIS (skip auto Shift-JIS on 8-bit console ROMs; still allow explicit encoding="sjis")
    let low_fname = fname.to_ascii_lowercase();
    let is_8bit_rom = [".nes", ".unf", ".fds", ".gb", ".gbc", ".sms", ".gg"].iter().any(|e| low_fname.ends_with(e));
    if (want_all && !is_8bit_rom) || enc_low == "sjis" || enc_low == "shift-jis" {
        let mut i = 0usize;
        while i + 3 < bytes.len() && out.len() < limit {
            let b1 = bytes[i];
            if (b1 == 0x81 || b1 == 0x82 || b1 == 0x83) && decode_sjis_char(b1, bytes[i + 1]).is_some() {
                let start = i;
                let mut s = String::new();
                while i + 1 < bytes.len() && s.chars().count() < 120 {
                    let c1 = bytes[i];
                    if c1 == 0x81 || c1 == 0x82 || c1 == 0x83 {
                        if let Some(ch) = decode_sjis_char(c1, bytes[i + 1]) {
                            s.push(ch);
                            i += 2;
                            continue;
                        }
                    } else if !want_all {
                        if let Some(hw) = decode_halfwidth_kana(c1) {
                            s.push(hw);
                            i += 1;
                            continue;
                        }
                    } else if (0x20..=0x7E).contains(&c1) {
                        s.push(c1 as char);
                        i += 1;
                        continue;
                    }
                    break;
                }
                let kana_fw = s.chars().filter(|&c| ('\u{3041}'..='\u{30F6}').contains(&c)).count();
                let has_hw = s.chars().any(|c| ('\u{FF66}'..='\u{FF9F}').contains(&c));
                let first_ch = s.chars().next().unwrap_or(' ');
                let starts_small_kana = matches!(first_ch, 'ぁ' | 'ぃ' | 'ぅ' | 'ぇ' | 'ぉ' | 'ゃ' | 'ゅ' | 'ょ' | 'っ' | 'ァ' | 'ィ' | 'ゥ' | 'ェ' | 'ォ' | 'ャ' | 'ュ' | 'ョ' | 'ッ');
                let has_mixed_script = s.chars().any(|c| ('\u{3041}'..='\u{3096}').contains(&c)) && s.chars().any(|c| ('\u{30A1}'..='\u{30F6}').contains(&c)) && s.chars().count() <= 4;
                if kana_fw >= 4 && !has_hw && !starts_small_kana && !has_mixed_script && is_plausible_game_text(&s, relaxed_ptr) {
                    push_bin_entry(out, seen, fname, format!("0x{start:06X}"), "Shift-JIS", Some(start as u64), Some(i - start), s, "ROM-SJIS", limit);
                }
            } else {
                i += 1;
            }
        }
    }

    // 6. EUC-JP (explicit)
    if enc_low == "eucjp" || enc_low == "euc-jp" {
        let mut i = 0usize;
        while i + 3 < bytes.len() && out.len() < limit {
            if let Some(ch) = decode_eucjp_char(bytes[i], bytes[i + 1]) {
                let start = i;
                let mut s = String::new();
                s.push(ch);
                i += 2;
                while i + 1 < bytes.len() && s.chars().count() < 120 {
                    if let Some(c2) = decode_eucjp_char(bytes[i], bytes[i + 1]) {
                        s.push(c2);
                        i += 2;
                    } else {
                        break;
                    }
                }
                if s.chars().filter(|&c| is_kana(c)).count() >= 3 {
                    push_bin_entry(out, seen, fname, format!("0x{start:06X}"), "EUC-JP", Some(start as u64), Some(i - start), s, "ROM-EUCJP", limit);
                }
            } else {
                i += 1;
            }
        }
    }
}

pub fn extract_smart_binary_strings(
    path: &Path,
    bytes: &[u8],
    tbl: Option<&TblMap>,
    encoding: &str,
    limit: usize,
    out: &mut Vec<StudioTextEntry>,
) {
    let fname = path.file_name().unwrap_or_default().to_string_lossy().to_string();
    let mut seen: HashSet<String> = HashSet::new();

    // 1. Custom .tbl scan (strictly filtered too so short table junk is dropped!)
    if let Some(t) = tbl {
        let mut i = 0usize;
        while i < bytes.len() && out.len() < limit {
            if let Some((decoded, adv)) = t.decode_one(&bytes[i..]) {
                if !decoded.starts_with('[') && !decoded.is_empty() {
                    let start = i;
                    let mut s = decoded;
                    i += adv;
                    while i < bytes.len() {
                        if let Some((nxt, nadv)) = t.decode_one(&bytes[i..]) {
                            if nxt == "[END]" || nxt == "[NULL]" || nxt == "[00]" {
                                i += nadv;
                                break;
                            }
                            if nxt.starts_with('[') && nxt.ends_with(']') {
                                s.push(' ');
                                i += nadv;
                                continue;
                            }
                            s.push_str(&nxt);
                            i += nadv;
                            if s.chars().count() > 240 {
                                break;
                            }
                        } else {
                            break;
                        }
                    }
                    let byte_len = i - start;
                    let clean = s.trim().to_string();
                    if byte_len >= 4 && clean.chars().count() >= 4 && is_plausible_game_text(&clean, true) {
                        push_bin_entry(out, &mut seen, &fname, format!("0x{start:06X}"), "TBL", Some(start as u64), Some(byte_len), clean, "ROM-TBL", limit);
                    }
                } else {
                    i += adv.max(1);
                }
            } else {
                i += 1;
            }
        }
        if encoding.eq_ignore_ascii_case("tbl") {
            return;
        }
    }

    // 2. Smart multi-encoding scan (strict anti-garbage!)
    scan_smart_text_buffer(bytes, &fname, encoding, false, limit, out, &mut seen);
}

/// Master dispatcher: analyzes platform header/mapper/engine and extracts real game assets cleanly.
pub fn analyze_and_extract_binary(
    path: &Path,
    raw: &[u8],
    platform: &str,
    _engine: &str,
    tbl: Option<&TblMap>,
    encoding: &str,
    out_dir: &Path,
    limit: usize,
) -> BinaryExtractOutput {
    let fname = path.file_name().unwrap_or_default().to_string_lossy().to_string();
    let ext = path.extension().and_then(|e| e.to_str()).unwrap_or("").to_ascii_lowercase();
    let mut texts = Vec::new();
    let mut textures = Vec::new();
    let mut media = Vec::new();
    let mut vfiles: Vec<VirtualFileEntry> = Vec::new();
    let mut ptables: Vec<PointerTableInfo> = Vec::new();
    let mut packers: Vec<String> = Vec::new();
    let mut comp_blocks: Vec<String> = Vec::new();
    let mut checksum_status = "N/A".to_string();
    let mut info = RomAnalysisInfo {
        platform_detail: platform.to_string(),
        mapper_or_layout: String::new(),
        internal_title: None,
        region: None,
        notes: Vec::new(),
    };

    let finish_re = |info: RomAnalysisInfo,
                     texts: Vec<StudioTextEntry>,
                     textures: Vec<StudioTextureEntry>,
                     media: Vec<StudioMediaEntry>,
                     packers: Vec<String>,
                     comp_blocks: Vec<String>,
                     vfiles: Vec<VirtualFileEntry>,
                     ptables: Vec<PointerTableInfo>,
                     checksum_status: String| {
        let re_report = Some(re_workbench::build_full_re_report(
            path,
            raw,
            platform,
            &info.mapper_or_layout,
            info.summary_line(),
            packers,
            comp_blocks,
            tbl,
            None,
            &texts,
            vfiles,
            ptables,
            checksum_status,
            info.notes.clone(),
        ));
        BinaryExtractOutput { info, texts, textures, media, re_report }
    };

    // Container / modern engine formats first
    if let Some((gm_info, gm_texts, gm_tex)) = extract_gamemaker_data_win(raw, &fname, out_dir, limit) {
        return finish_re(gm_info, gm_texts, gm_tex, media, packers, comp_blocks, vfiles, ptables, checksum_status);
    }
    if ext == "locres" {
        if let Some((li, lt)) = extract_unreal_locres(raw, &fname, limit) {
            return finish_re(li, lt, textures, media, packers, comp_blocks, vfiles, ptables, checksum_status);
        }
    }
    if ext == "pck" {
        if let Some((gi, gt)) = extract_godot_pck(raw, &fname, limit) {
            return finish_re(gi, gt, textures, media, packers, comp_blocks, vfiles, ptables, checksum_status);
        }
    }
    if ext == "msbt" || raw.starts_with(b"MsgStdBn") {
        if let Some(mt) = re_workbench::parse_msbt_bytes(raw, &fname, limit) {
            info.platform_detail = "Nintendo MSBT".to_string();
            info.mapper_or_layout = format!("MsgStdBn ({} strings)", mt.len());
            return finish_re(info, mt, textures, media, packers, comp_blocks, vfiles, ptables, checksum_status);
        }
    }
    if matches!(ext.as_str(), "sarc" | "szs") || raw.starts_with(b"SARC") || (raw.starts_with(b"Yaz0") && ext == "szs") {
        if let Some((st, sv)) = re_workbench::parse_sarc_or_szs(raw, &fname, limit) {
            info.platform_detail = "Nintendo SARC/SZS".to_string();
            info.mapper_or_layout = format!("{} files", sv.len());
            comp_blocks.push(if raw.starts_with(b"Yaz0") { "Yaz0".to_string() } else { "Uncompressed SARC".to_string() });
            return finish_re(info, st, textures, media, packers, comp_blocks, sv, ptables, checksum_status);
        }
    }
    if matches!(ext.as_str(), "nsp" | "nsz" | "xci" | "xcz" | "nro" | "nso") || raw.starts_with(b"PFS0") || raw.starts_with(b"HFS0") || raw.starts_with(b"NSO0") {
        if let Some((ps, pv)) = re_workbench::parse_switch_pfs0(raw) {
            info.platform_detail = "Nintendo Switch".to_string();
            info.mapper_or_layout = ps;
            return finish_re(info, texts, textures, media, packers, comp_blocks, pv, ptables, checksum_status);
        }
        if let Some((sd, sl, sv)) = re_workbench::parse_switch_extended(raw) {
            info.platform_detail = sd;
            info.mapper_or_layout = sl;
            return finish_re(info, texts, textures, media, packers, comp_blocks, sv, ptables, checksum_status);
        }
    }
    let mut scan_ranges: Vec<(usize, usize)> = vec![(0, raw.len())];
    if matches!(ext.as_str(), "ws" | "wsc") {
        if let Some((wk, wi, wc)) = re_workbench::parse_wonderswan_header(raw) {
            info.platform_detail = wk;
            info.mapper_or_layout = wi;
            checksum_status = wc;
            scan_ranges = vec![(0, raw.len().saturating_sub(16))];
        }
    }
    if matches!(ext.as_str(), "ngp" | "ngc") {
        if let Some((nk, nl, nt)) = re_workbench::parse_ngp_header(raw) {
            info.platform_detail = nk;
            info.mapper_or_layout = nl;
            if !nt.is_empty() { info.internal_title = Some(nt); }
            scan_ranges = vec![(0x40.min(raw.len()), raw.len())];
        }
    }
    if let Some((rk, rl, rt, rr)) = re_workbench::parse_retro_cart_header(raw, &ext) {
        info.platform_detail = rk;
        info.mapper_or_layout = rl;
        if rt.is_some() { info.internal_title = rt; }
        if rr.is_some() { info.region = rr; }
    }
    if matches!(ext.as_str(), "gcm" | "rvz" | "wia" | "wbfs") || raw.starts_with(b"RVZ\x01") || raw.starts_with(b"WIA\x01") || raw.starts_with(b"WBFS") {
        if let Some((gk, gl, gt, gr, gv)) = re_workbench::parse_gc_wii_disc_or_rvz(raw, &fname) {
            info.platform_detail = gk;
            info.mapper_or_layout = gl;
            if gt.is_some() { info.internal_title = gt; }
            if gr.is_some() { info.region = gr; }
            return finish_re(info, texts, textures, media, packers, comp_blocks, gv, ptables, checksum_status);
        }
    }
    if matches!(ext.as_str(), "xbe" | "xex" | "pkg" | "sfo") || raw.starts_with(b"XBEH") || raw.starts_with(b"XEX2") || raw.starts_with(b"\x00PSF") || raw.starts_with(b"\x7FPKG") {
        if let Some((xk, xl, xt)) = re_workbench::parse_xbox_or_ps_modern(raw, &fname, limit) {
            info.platform_detail = xk;
            info.mapper_or_layout = xl;
            return finish_re(info, xt, textures, media, packers, comp_blocks, vfiles, ptables, checksum_status);
        }
    }
    if matches!(ext.as_str(), "d64" | "t64" | "prg" | "crt") {
        if let Some((cl, ct, cv)) = re_workbench::parse_c64_image(raw, &ext, &fname, limit) {
            info.platform_detail = "Commodore 64/128".to_string();
            info.mapper_or_layout = cl;
            return finish_re(info, ct, textures, media, packers, comp_blocks, cv, ptables, checksum_status);
        }
    }
    if matches!(ext.as_str(), "tap" | "tzx" | "trd") {
        if let Some((zl, zv)) = re_workbench::parse_zx_spectrum_image(raw, &ext, &fname) {
            info.platform_detail = "ZX Spectrum".to_string();
            info.mapper_or_layout = zl;
            vfiles = zv;
        }
    }
    if matches!(ext.as_str(), "adf" | "dms") || raw.starts_with(&[0x00, 0x00, 0x03, 0xF3]) {
        if let Some(al) = re_workbench::parse_amiga_adf_or_hunk(raw) {
            info.platform_detail = "Commodore Amiga".to_string();
            info.mapper_or_layout = al;
        }
    }
    if let Some((mk, ml)) = re_workbench::parse_msx_or_jp_pc_disk(raw, &ext) {
        info.platform_detail = mk;
        info.mapper_or_layout = ml;
    }
    if matches!(ext.as_str(), "82p" | "83p" | "8xp" | "85p" | "86p" | "89z" | "92p" | "tns" | "g1a" | "g3a") || raw.starts_with(b"**TI") || raw.starts_with(b"USBPower") || raw.starts_with(b"HPHP4") {
        if let Some((cl, ct)) = re_workbench::parse_calculator_file(raw, &fname, limit) {
            info.platform_detail = "Calculator".to_string();
            info.mapper_or_layout = cl;
            return finish_re(info, ct, textures, media, packers, comp_blocks, vfiles, ptables, checksum_status);
        }
    }
    if ext == "swf" || raw.starts_with(b"FWS") || raw.starts_with(b"CWS") {
        if let Some((sl, st)) = re_workbench::parse_swf_flash(raw, &fname, limit) {
            info.platform_detail = "Adobe Flash".to_string();
            info.mapper_or_layout = sl;
            if raw.starts_with(b"CWS") { comp_blocks.push("SWF Zlib".to_string()); }
            return finish_re(info, st, textures, media, packers, comp_blocks, vfiles, ptables, checksum_status);
        }
    }
    if ext == "wasm" || raw.starts_with(b"\x00asm") {
        if let Some((wl, wt)) = re_workbench::parse_wasm_binary(raw, &fname, limit) {
            info.platform_detail = "WebAssembly".to_string();
            info.mapper_or_layout = wl;
            return finish_re(info, wt, textures, media, packers, comp_blocks, vfiles, ptables, checksum_status);
        }
    }
    if matches!(ext.as_str(), "p8" | "tic") {
        if let Some((pl, pt)) = re_workbench::parse_pico8_or_tic80(raw, &ext, &fname, limit) {
            info.platform_detail = pl.clone();
            info.mapper_or_layout = format!("{} strings", pt.len());
            return finish_re(info, pt, textures, media, packers, comp_blocks, vfiles, ptables, checksum_status);
        }
    }
    if ext == "arsc" {
        if let Some((al, at)) = re_workbench::parse_android_arsc_strings(raw, &fname, limit) {
            info.platform_detail = "Google Android".to_string();
            info.mapper_or_layout = al;
            return finish_re(info, at, textures, media, packers, comp_blocks, vfiles, ptables, checksum_status);
        }
    }
    if matches!(ext.as_str(), "3ds" | "cci" | "cia" | "cxi" | "bcxi") {
        if let Some(ns) = re_workbench::parse_3ds_ncch(raw) {
            info.platform_detail = "Nintendo 3DS".to_string();
            info.mapper_or_layout = ns;
            return finish_re(info, texts, textures, media, packers, comp_blocks, vfiles, ptables, checksum_status);
        }
    }
    if raw.starts_with(b"xbc1") {
        if let Some(dec) = re_workbench::unwrap_xbc1_zlib(raw) {
            comp_blocks.push(format!("xbc1 zlib -> {}B", dec.len()));
            let mut seen_x = HashSet::new();
            scan_smart_text_buffer(&dec, &fname, encoding, true, limit, &mut texts, &mut seen_x);
            info.platform_detail = "Switch xbc1".to_string();
            info.mapper_or_layout = format!("Zlib payload ({}B)", dec.len());
            return finish_re(info, texts, textures, media, packers, comp_blocks, vfiles, ptables, checksum_status);
        }
    }
    // MS-DOS specialized containers: DAX, GFF, AGOS GAMEPC, Z-Machine, BSA, TEXT.RSC, WAD/GRP/PAK, PCX, FNT
    if ext == "dax" {
        if let Some((dt, dtx, dv)) = re_workbench::extract_dax_archive(raw, &fname, out_dir, limit) {
            info.platform_detail = "MS-DOS (SSI Gold Box)".to_string();
            info.mapper_or_layout = format!("DAX Archive ({} blocks)", dv.len());
            comp_blocks.push("DAX Signed-RLE".to_string());
            return finish_re(info, dt, dtx, media, packers, comp_blocks, dv, ptables, checksum_status);
        }
    }
    if ext == "gff" || raw.starts_with(b"GFFI") {
        if let Some((gt, gv)) = re_workbench::extract_gff_archive(raw, &fname, limit) {
            info.platform_detail = "MS-DOS (SSI Dark Sun / GPL)".to_string();
            info.mapper_or_layout = format!("GFFI ({} resources)", gv.len());
            comp_blocks.push("GPL Mode 2 ROR-2".to_string());
            return finish_re(info, gt, textures, media, packers, comp_blocks, gv, ptables, checksum_status);
        }
    }
    if fname.eq_ignore_ascii_case("gamepc") {
        if let Some(at) = re_workbench::extract_agos_gamepc(raw, &fname, limit) {
            info.platform_detail = "MS-DOS (Horror Soft AGOS)".to_string();
            info.mapper_or_layout = format!("GAMEPC ({} strings)", at.len());
            return finish_re(info, at, textures, media, packers, comp_blocks, vfiles, ptables, checksum_status);
        }
    }
    if matches!(ext.as_str(), "z3" | "z4" | "z5" | "z6" | "z8" | "dat") {
        if let Some((zs, zt)) = re_workbench::extract_zmachine(raw, &fname, limit) {
            info.platform_detail = "MS-DOS (Infocom)".to_string();
            info.mapper_or_layout = zs;
            return finish_re(info, zt, textures, media, packers, comp_blocks, vfiles, ptables, checksum_status);
        }
    }
    if ext == "bsa" {
        if let Some((bt, bv)) = re_workbench::extract_dos_bsa(raw, &fname, limit) {
            info.platform_detail = "MS-DOS (Bethesda)".to_string();
            info.mapper_or_layout = format!("BSA ({} records)", bv.len());
            return finish_re(info, bt, textures, media, packers, comp_blocks, bv, ptables, checksum_status);
        }
    }
    if fname.eq_ignore_ascii_case("text.rsc") {
        if let Some(rt) = re_workbench::extract_daggerfall_text_rsc(raw, &fname, limit) {
            info.platform_detail = "MS-DOS (Daggerfall)".to_string();
            info.mapper_or_layout = format!("TEXT.RSC ({} records)", rt.len());
            return finish_re(info, rt, textures, media, packers, comp_blocks, vfiles, ptables, checksum_status);
        }
    }
    if ext == "xld" || raw.starts_with(b"XLD0I\0") {
        if let Some((xs, xt, xv)) = re_workbench::extract_bluebyte_xld(raw, &fname, limit) {
            info.platform_detail = "MS-DOS (Blue Byte XLD)".to_string();
            info.mapper_or_layout = xs;
            return finish_re(info, xt, textures, media, packers, comp_blocks, xv, ptables, checksum_status);
        }
    }
    if ext == "mix" {
        if let Some((ms, mt, mv)) = re_workbench::extract_westwood_mix(raw, &fname, limit) {
            info.platform_detail = "MS-DOS (Westwood MIX)".to_string();
            info.mapper_or_layout = ms;
            return finish_re(info, mt, textures, media, packers, comp_blocks, mv, ptables, checksum_status);
        }
    }
    if matches!(ext.as_str(), "wad" | "grp" | "pak") {
        if let Some((cs, ct, cv)) = re_workbench::extract_classic_pc_archive(raw, &fname, limit) {
            info.platform_detail = "MS-DOS / Classic PC".to_string();
            info.mapper_or_layout = cs;
            return finish_re(info, ct, textures, media, packers, comp_blocks, cv, ptables, checksum_status);
        }
    }
    if matches!(ext.as_str(), "lbm" | "bbm")
        || (raw.len() >= 12 && &raw[0..4] == b"FORM" && (&raw[8..12] == b"PBM " || &raw[8..12] == b"ILBM"))
    {
        if let Some(img) = re_workbench::decode_iff_lbm_to_rgba(raw) {
            let out_p = out_dir.join(format!("{fname}.png"));
            if img.save(&out_p).is_ok() {
                textures.push(StudioTextureEntry {
                    id: "lbm_001".to_string(),
                    name: fname.clone(),
                    source_file: fname.clone(),
                    format: "iff_lbm".to_string(),
                    rom_offset: None,
                    rom_byte_len: None,
                    width: img.width(),
                    height: img.height(),
                    original_png_path: clean_windows_path(&out_p),
                    edited_png_path: None,
                    original_url: None,
                    edited_url: None,
                    is_modified: false,
                });
            }
            info.platform_detail = "MS-DOS Image (IFF LBM)".to_string();
            info.mapper_or_layout = format!("IFF LBM {}x{}", img.width(), img.height());
            return finish_re(info, texts, textures, media, packers, comp_blocks, vfiles, ptables, checksum_status);
        }
    }
    if ext == "pcx" {
        if let Some(img) = re_workbench::decode_pcx_to_rgba(raw) {
            let out_p = out_dir.join(format!("{fname}.png"));
            if img.save(&out_p).is_ok() {
                textures.push(StudioTextureEntry {
                    id: "pcx_001".to_string(),
                    name: fname.clone(),
                    source_file: fname.clone(),
                    format: "pcx".to_string(),
                    rom_offset: None,
                    rom_byte_len: None,
                    width: img.width(),
                    height: img.height(),
                    original_png_path: clean_windows_path(&out_p),
                    edited_png_path: None,
                    original_url: None,
                    edited_url: None,
                    is_modified: false,
                });
            }
            info.platform_detail = "MS-DOS Image".to_string();
            info.mapper_or_layout = format!("PCX {}x{}", img.width(), img.height());
            return finish_re(info, texts, textures, media, packers, comp_blocks, vfiles, ptables, checksum_status);
        }
    }
    if ext == "tim" || raw.starts_with(&[0x10, 0x00, 0x00, 0x00]) && raw.len() >= 20 && ext == "tim" {
        if let Some(img) = re_workbench::decode_tim_to_rgba(raw) {
            let out_p = out_dir.join(format!("{fname}.png"));
            if img.save(&out_p).is_ok() {
                textures.push(StudioTextureEntry {
                    id: "tim_001".to_string(),
                    name: fname.clone(),
                    source_file: fname.clone(),
                    format: "ps1_tim".to_string(),
                    rom_offset: Some(0),
                    rom_byte_len: Some(raw.len()),
                    width: img.width(),
                    height: img.height(),
                    original_png_path: clean_windows_path(&out_p),
                    edited_png_path: None,
                    original_url: None,
                    edited_url: None,
                    is_modified: false,
                });
            }
            info.platform_detail = "PlayStation 1".to_string();
            info.mapper_or_layout = format!("TIM {}x{}", img.width(), img.height());
            return finish_re(info, texts, textures, media, packers, comp_blocks, vfiles, ptables, checksum_status);
        }
    }
    // PS1 PS-X EXE binary
    if raw.starts_with(b"PS-X EXE") {
        if let Some((sum, _taddr, ptexts, p_tbls)) = re_workbench::parse_psx_exe(raw, &fname, limit) {
            info.platform_detail = "PlayStation 1 (PSX)".to_string();
            info.mapper_or_layout = sum;
            ptables = p_tbls;
            return finish_re(info, ptexts, textures, media, packers, comp_blocks, vfiles, ptables, checksum_status);
        }
    }
    if matches!(ext.as_str(), "strings" | "dlstrings" | "ilstrings") {
        if let Some((bi, bt)) = extract_bethesda_strings(raw, &fname, &ext, limit) {
            return finish_re(bi, bt, textures, media, packers, comp_blocks, vfiles, ptables, checksum_status);
        }
    }
    if fname.eq_ignore_ascii_case("nscript.dat") {
        if let Some((ni, nt)) = extract_nscripter_dat(raw, &fname, limit) {
            return finish_re(ni, nt, textures, media, packers, comp_blocks, vfiles, ptables, checksum_status);
        }
    }
    if ext == "asar" {
        if let Some((ai, at)) = extract_asar(raw, &fname, limit) {
            return finish_re(ai, at, textures, media, packers, comp_blocks, vfiles, ptables, checksum_status);
        }
    }
    if ext == "nds" || ext == "dsi" {
        if let Some((ni, nt)) = extract_nds_nitrofs(raw, &fname, limit) {
            return finish_re(ni, nt, textures, media, packers, comp_blocks, vfiles, ptables, checksum_status);
        }
    }
    if matches!(ext.as_str(), "iso" | "bin") {
        if let Some((sk, sl, st, sr)) = re_workbench::parse_sega_disc_ip_bin(raw) {
            info.platform_detail = sk;
            info.mapper_or_layout = sl;
            if st.is_some() { info.internal_title = st; }
            if sr.is_some() { info.region = sr; }
            if let Some(iso) = re_workbench::Iso9660Image::parse(raw) {
                vfiles = iso.files;
            }
            return finish_re(info, texts, textures, media, packers, comp_blocks, vfiles, ptables, checksum_status);
        }
        if let Some(op) = re_workbench::parse_3do_operafs(raw) {
            info.platform_detail = "Panasonic 3DO".to_string();
            info.mapper_or_layout = op;
            return finish_re(info, texts, textures, media, packers, comp_blocks, vfiles, ptables, checksum_status);
        }
        if let Some(iso) = re_workbench::Iso9660Image::parse(raw) {
            info.platform_detail = iso.disc_kind.clone();
            info.mapper_or_layout = format!("Sector {}B | {} files", iso.sector_size, iso.files.len());
            info.internal_title = if iso.volume_id.is_empty() { Some(fname.clone()) } else { Some(iso.volume_id.clone()) };
            let mut seen_iso = HashSet::new();
            for vf in &iso.files {
                let low = vf.path.to_ascii_lowercase();
                if vf.kind == "MEDIA" && media.len() < 40 {
                    media.push(StudioMediaEntry {
                        id: format!("iso_med_{:03}", media.len() + 1),
                        name: vf.path.clone(),
                        kind: if low.ends_with(".str") { "video" } else { "audio" }.to_string(),
                        file_path: format!("{}:/{}", clean_windows_path(path), vf.path),
                        media_url: None,
                        duration_s: 0.0,
                        codec: if low.ends_with(".str") { "PS1-MDEC" } else { "CD-XA" }.to_string(),
                        resolution: None,
                        subtitle_path: None,
                        cues: Vec::new(),
                        is_modified: false,
                    });
                } else if vf.kind == "TEXTURE" && textures.len() < 16 && vf.size <= 2 * 1024 * 1024 {
                    if let Some(lba) = vf.lba {
                        let data = iso.read_file(raw, lba, vf.size);
                        if let Some(img) = re_workbench::decode_tim_to_rgba(&data) {
                            let safe = vf.path.replace(['/', '\\'], "_");
                            let out_p = out_dir.join(format!("iso_{safe}.png"));
                            if img.save(&out_p).is_ok() {
                                textures.push(StudioTextureEntry {
                                    id: format!("iso_tim_{:03}", textures.len() + 1),
                                    name: vf.path.clone(),
                                    source_file: fname.clone(),
                                    format: "ps1_tim".to_string(),
                                    rom_offset: Some(vf.offset),
                                    rom_byte_len: Some(vf.size),
                                    width: img.width(),
                                    height: img.height(),
                                    original_png_path: clean_windows_path(&out_p),
                                    edited_png_path: None,
                                    original_url: None,
                                    edited_url: None,
                                    is_modified: false,
                                });
                            }
                        }
                    }
                } else if (vf.kind == "EXECUTABLE" || vf.kind == "TEXT") && texts.len() < limit && vf.size > 0 && vf.size <= 4 * 1024 * 1024 {
                    if let Some(lba) = vf.lba {
                        let data = iso.read_file(raw, lba, vf.size);
                        if data.starts_with(b"PS-X EXE") {
                            if let Some((_s, _ta, mut pt_txt, pt_list)) = re_workbench::parse_psx_exe(&data, &vf.path, limit - texts.len()) {
                                for x in &mut pt_txt { x.container_path = Some(vf.path.clone()); }
                                texts.extend(pt_txt);
                                ptables.extend(pt_list);
                            }
                        } else if vf.kind == "TEXT" {
                            let s = String::from_utf8_lossy(&data);
                            for (li, line) in s.lines().enumerate() {
                                if texts.len() >= limit { break; }
                                let tr = line.trim();
                                if tr.chars().count() >= 3 && is_plausible_game_text(tr, true) {
                                    push_bin_entry(&mut texts, &mut seen_iso, &vf.path, format!("L{}", li + 1), "UTF-8", None, None, tr.to_string(), "ISO9660", limit);
                                }
                            }
                        }
                    }
                }
            }
            vfiles = iso.files;
            return finish_re(info, texts, textures, media, packers, comp_blocks, vfiles, ptables, checksum_status);
        }
    }

    if ext == "chd" || raw.starts_with(b"MComprHD") {
        if let Some(cs) = re_workbench::parse_chd_header(raw) {
            info.platform_detail = format!("{platform} (CHD)");
            info.mapper_or_layout = cs;
            return finish_re(info, texts, textures, media, packers, comp_blocks, vfiles, ptables, checksum_status);
        }
    }
    // Platform ROM headers + smart memory-region slicing (never scan CHR tiles or .text opcodes!)
    let mut owned_buf: Option<Vec<u8>> = None;

    if ext == "nes" || (&raw[..raw.len().min(4)] == b"NES\x1A") {
        if let Some((nes_info, prg_s, prg_e)) = parse_nes_header(raw) {
            info = nes_info;
            scan_ranges = vec![(prg_s, prg_e)];
            checksum_status = "iNES PRG/CHR OK".to_string();
            if tbl.is_none() && (encoding == "auto" || encoding == "rom_only") {
                if let Some((lp_sum, lp_texts, lp_ptables)) =
                    re_workbench::extract_konami_vrc7_lagrange_point(raw, &fname, limit.max(2000))
                {
                    comp_blocks.push("VRC7 6-bit Bitstream + 192-Dict".to_string());
                    info.notes.push(lp_sum);
                    return finish_re(info, lp_texts, textures, media, packers, comp_blocks, vfiles, lp_ptables, checksum_status);
                }
            }
            // Run 6502 pointer table scanner across PRG banks
            let mut seen_pt = HashSet::new();
            ptables = re_workbench::scan_pointer_tables_generic(raw, prg_s, prg_e, 0x8000, 2, false, tbl, encoding, limit / 2, &mut texts, &mut seen_pt, &fname);
        }
    } else if matches!(ext.as_str(), "sfc" | "smc" | "fig" | "swc") {
        let (snes_info, base) = parse_snes_header(raw);
        let is_hi = snes_info.mapper_or_layout.contains("HiROM");
        info = snes_info;
        scan_ranges = vec![(base, raw.len())];
        let off = if is_hi { base + 0xFFDC } else { base + 0x7FDC };
        if off + 4 <= raw.len() {
            let comp = u16::from_le_bytes([raw[off], raw[off + 1]]);
            let sum = u16::from_le_bytes([raw[off + 2], raw[off + 3]]);
            checksum_status = if (comp ^ sum) == 0xFFFF { format!("VALID (0x{sum:04X})") } else { format!("INVALID (0x{sum:04X})") };
        }
    } else if matches!(ext.as_str(), "gen" | "md" | "smd" | "32x") {
        let (md_info, deint) = parse_genesis_header(raw);
        info = md_info;
        if let Some(d) = deint {
            scan_ranges = vec![(0x200.min(d.len()), d.len())];
            owned_buf = Some(d);
        } else {
            scan_ranges = vec![(0x200.min(raw.len()), raw.len())];
        }
        let db = owned_buf.as_deref().unwrap_or(raw);
        if db.len() > 0x200 {
            let stored = u16::from_be_bytes([db[0x18E], db[0x18F]]);
            let mut calc: u16 = 0;
            let mut i = 0x200usize;
            while i + 1 < db.len() {
                calc = calc.wrapping_add(u16::from_be_bytes([db[i], db[i + 1]]));
                i += 2;
            }
            checksum_status = if stored == calc { format!("VALID (0x{stored:04X})") } else { format!("MISMATCH (stored 0x{stored:04X} != 0x{calc:04X})") };
        }
    } else if matches!(ext.as_str(), "sms" | "gg") {
        if let Some(si) = parse_sms_gg_header(raw) {
            info = si;
        }
    } else if matches!(ext.as_str(), "gb" | "gbc") {
        info = parse_gb_header(raw);
        scan_ranges = vec![(0x150.min(raw.len()), raw.len())];
        if raw.len() >= 0x150 {
            let mut hsum: u8 = 0;
            for &b in &raw[0x134..=0x14C] { hsum = hsum.wrapping_sub(b).wrapping_sub(1); }
            checksum_status = if hsum == raw[0x14D] { format!("HEADER VALID (0x{hsum:02X})") } else { format!("MISMATCH (0x{:02X} != 0x{hsum:02X})", raw[0x14D]) };
        }
    } else if ext == "gba" {
        info = parse_gba_header(raw);
        scan_ranges = vec![(0xC0.min(raw.len()), raw.len())];
        let mut seen_lz = HashSet::new();
        let mut off = 0x100usize;
        let max_probe = raw.len().min(8 * 1024 * 1024);
        while off + 16 < max_probe && texts.len() < limit {
            if raw[off] == 0x10 {
                if let Some(dec) = decompress_lz77_10(raw, off, 65536) {
                    let before = texts.len();
                    scan_smart_text_buffer(&dec, &format!("{fname}@LZ:{off:06X}"), encoding, false, limit, &mut texts, &mut seen_lz);
                    if texts.len() > before {
                        comp_blocks.push(format!("LZ77 @0x{off:06X} -> {}B", dec.len()));
                        off += 16;
                        continue;
                    }
                }
            }
            off += 4;
        }
    } else if matches!(ext.as_str(), "z64" | "v64" | "n64") && raw.len() >= 0x40 {
        let swapped = if raw[0] == 0x37 && raw[1] == 0x80 {
            let mut b = raw.to_vec();
            for chunk in b.chunks_exact_mut(2) { chunk.swap(0, 1); }
            Some(b)
        } else if raw[0] == 0x40 && raw[1] == 0x12 {
            let mut b = raw.to_vec();
            for chunk in b.chunks_exact_mut(4) { chunk.reverse(); }
            Some(b)
        } else {
            None
        };
        let d = swapped.as_deref().unwrap_or(raw);
        let t = String::from_utf8_lossy(&d[0x20..0x34]).trim().to_string();
        info = RomAnalysisInfo {
            platform_detail: "Nintendo 64".to_string(),
            mapper_or_layout: if swapped.is_some() { "Byte-swapped normalized".to_string() } else { "Big-endian z64".to_string() },
            internal_title: if t.is_empty() { None } else { Some(t) },
            region: Some(match d[0x3E] { b'J' => "JPN", b'E' => "USA", b'P' => "EUR", _ => "WW" }.to_string()),
            notes: vec![format!("Size: {} MB", raw.len() / (1024 * 1024))],
        };
        owned_buf = swapped;
        scan_ranges = vec![(0x1000.min(raw.len()), raw.len())];
        let d_n64 = owned_buf.as_deref().unwrap_or(raw);
        let mut seen_y = HashSet::new();
        let mut off = 0x1000usize;
        let max_y = d_n64.len().min(8 * 1024 * 1024);
        while off + 16 < max_y && texts.len() < limit {
            if &d_n64[off..off + 4] == b"Yaz0" {
                if let Some(dec) = decompress_yaz0(d_n64, off, 128 * 1024) {
                    comp_blocks.push(format!("Yaz0 @0x{off:06X} -> {}B", dec.len()));
                    scan_smart_text_buffer(&dec, &format!("{fname}@Yaz0:{off:06X}"), encoding, false, limit, &mut texts, &mut seen_y);
                }
                off += 16;
                continue;
            }
            off += 4;
        }
    } else if matches!(ext.as_str(), "pce" | "sgx") {
        let base = if raw.len() % 8192 == 512 { 512 } else { 0 };
        info = RomAnalysisInfo {
            platform_detail: "PC Engine / TurboGrafx".to_string(),
            mapper_or_layout: format!("HuC6280 ({} KB)", (raw.len() - base) / 1024),
            internal_title: None,
            region: None,
            notes: Vec::new(),
        };
        scan_ranges = vec![(base, raw.len())];
    } else if matches!(ext.as_str(), "exe" | "com" | "ovr" | "ovl" | "dll") {
        if let Some((pe_info, ranges)) = extract_pe_data_sections(raw) {
            info = pe_info;
            if !ranges.is_empty() {
                scan_ranges = ranges;
            }
        } else if let Some(mz) = re_workbench::parse_dos_mz_or_le(raw) {
            info.platform_detail = if mz.is_le_lx { "MS-DOS 32-bit (LE/LX)".to_string() } else { "MS-DOS 16-bit (MZ)".to_string() };
            info.mapper_or_layout = mz.summary;
            packers = mz.packers;
            scan_ranges = mz.data_ranges;
            if packers.iter().any(|p| p == "EXEPACK") {
                if let Some(unpacked) = re_workbench::decompress_exepack(raw) {
                    comp_blocks.push(format!("EXEPACK unpacked -> {}B", unpacked.len()));
                    scan_ranges = vec![(0, unpacked.len())];
                    owned_buf = Some(unpacked);
                }
            }
        } else if matches!(ext.as_str(), "ovr" | "ovl" | "com") {
            info.platform_detail = "MS-DOS".to_string();
            info.mapper_or_layout = format!("DOS {} ({}B)", ext.to_ascii_uppercase(), raw.len());
        }
    } else if matches!(ext.as_str(), "elf" | "so" | "dol" | "prx") {
        if let Some((elf_info, ranges)) = extract_elf_data_sections(raw) {
            info = elf_info;
            if !ranges.is_empty() {
                scan_ranges = ranges;
            }
        }
    }

    let data = owned_buf.as_deref().unwrap_or(raw);
    for &(rs, re) in &scan_ranges {
        if texts.len() >= limit || rs >= re || re > data.len() {
            continue;
        }
        let slice = &data[rs..re];
        let mut chunk_texts = Vec::new();
        extract_smart_binary_strings(path, slice, tbl, encoding, limit - texts.len(), &mut chunk_texts);
        for mut ct in chunk_texts {
            if let Some(off) = ct.offset {
                let abs = off + rs as u64;
                ct.offset = Some(abs);
                ct.location = format!("0x{abs:06X}");
            }
            texts.push(ct);
        }
    }

    if limit > 0 && texts.len() < 8 && tbl.is_none() && (encoding == "auto" || encoding == "rom_only") && data.len() <= 16 * 1024 * 1024 {
        let auto_hits = relative_search_rom(data, "AUTO", platform);
        for hit in auto_hits.into_iter().take(3) {
            if let Some(auto_tbl) = tbl_from_str(&hit.tbl_content) {
                let mut cand_texts = Vec::new();
                for &(rs, re) in &scan_ranges {
                    if cand_texts.len() >= limit || rs >= re || re > data.len() {
                        continue;
                    }
                    let mut chunk_t = Vec::new();
                    extract_smart_binary_strings(path, &data[rs..re], Some(&auto_tbl), "tbl", limit - cand_texts.len(), &mut chunk_t);
                    for mut ct in chunk_t {
                        if let Some(off) = ct.offset {
                            let abs = off + rs as u64;
                            ct.offset = Some(abs);
                            ct.location = format!("0x{abs:06X}");
                        }
                        cand_texts.push(ct);
                    }
                }
                if cand_texts.len() >= 4 && cand_texts.len() > texts.len() {
                    info.notes.push(format!("Авто-.TBL: {} ({}, base=0x{:02X})", hit.word, hit.alphabet, hit.base_byte));
                    texts = cand_texts;
                    break;
                }
            }
        }
    }

    if limit > 0 && texts.is_empty() && tbl.is_none() {
        info.notes.push("Сжатый или нестандартный шрифтовой код: загрузите .TBL или используйте относительный поиск".to_string());
    }
    finish_re(info, texts, textures, media, packers, comp_blocks, vfiles, ptables, checksum_status)
}

fn tbl_from_str(content: &str) -> Option<TblMap> {
    let mut byte_to_str = HashMap::new();
    let mut str_to_bytes = Vec::new();
    for line in content.lines() {
        let Some((hs, val)) = line.split_once('=') else { continue };
        let hs = hs.trim();
        if hs.len() == 2 && !val.is_empty() {
            if let Ok(b) = u8::from_str_radix(hs, 16) {
                byte_to_str.insert(b, val.to_string());
                str_to_bytes.push((val.to_string(), vec![b]));
            }
        }
    }
    if byte_to_str.is_empty() { None } else { Some(TblMap::from_parts(byte_to_str, HashMap::new(), str_to_bytes)) }
}

// =========================================================================
// 7. Relative Search Engine (Auto-discover custom console .TBL!)
// =========================================================================

pub fn relative_search_rom(bytes: &[u8], query: &str, platform: &str) -> Vec<RelativeSearchHit> {
    let latin_up: Vec<char> = "ABCDEFGHIJKLMNOPQRSTUVWXYZ".chars().collect();
    let latin_lo: Vec<char> = "abcdefghijklmnopqrstuvwxyz".chars().collect();
    let ru_up_33: Vec<char> = "АБВГДЕЁЖЗИЙКЛМНОПРСТУФХЦЧШЩЪЫЬЭЮЯ".chars().collect();
    let ru_up_32: Vec<char> = "АБВГДЕЖЗИЙКЛМНОПРСТУФХЦЧШЩЪЫЬЭЮЯ".chars().collect();
    let ru_lo_33: Vec<char> = "абвгдеёжзийклмнопрстуфхцчшщъыьэюя".chars().collect();
    let ru_lo_32: Vec<char> = "абвгдежзийклмнопрстуфхцчшщъыьэюя".chars().collect();
    let jp_kata: Vec<char> = "アイウエオカキクケコサシスセソタチツテトナニヌネノハヒフヘホマミムメモヤユヨラリルレロワヲン".chars().collect();
    let jp_hira: Vec<char> = "あいうえおかきくけこさしすせそたちつてとなにぬねのはひふへほまみむめもやゆよらりるれろわをん".chars().collect();

    let alphabets: &[(&str, &[char])] = &[
        ("LATIN_UPPER", &latin_up),
        ("LATIN_LOWER", &latin_lo),
        ("RU_UPPER_33", &ru_up_33),
        ("RU_UPPER_32", &ru_up_32),
        ("RU_LOWER_33", &ru_lo_33),
        ("RU_LOWER_32", &ru_lo_32),
        ("JP_KATA_GOJUON", &jp_kata),
        ("JP_HIRA_GOJUON", &jp_hira),
    ];

    let trimmed = query.trim();
    let probes: Vec<String> = if trimmed.is_empty() || trimmed.eq_ignore_ascii_case("AUTO") {
        vec![
            "KONAMI", "NINTENDO", "CAPCOM", "SQUARE", "START", "CONTINUE", "SELECT",
            "STATUS", "OPTION", "ATTACK", "MAGIC", "LEVEL", "SCORE", "PRESS", "PLAYER",
            "WEAPON", "BATTLE", "СТАТУС", "ПРОБЕЛ", "АТАКА", "МАГИЯ", "ВВОД", "ВЕЩИ",
            "スタート", "コンティニュー", "アイテム", "ステータス", "バトル", "レベル",
            "メニュー", "セーブ", "こうげき", "ぼうぎょ", "かいふく", "まほう",
            "そうび", "つよさ", "つづける",
        ]
        .into_iter()
        .map(|s| s.to_string())
        .collect()
    } else {
        vec![trimmed.to_string()]
    };

    // Restrict NES ROM search to PRG-ROM if iNES
    let (search_start, search_end) = if platform.eq_ignore_ascii_case("NES") {
        if let Some((_, ps, pe)) = parse_nes_header(bytes) {
            (ps, pe)
        } else {
            (0, bytes.len())
        }
    } else {
        (0, bytes.len())
    };
    let slice = &bytes[search_start.min(bytes.len())..search_end.min(bytes.len())];
    let mut hits = Vec::new();
    let mut seen = HashSet::new();

    for word in &probes {
        let chars: Vec<char> = word.chars().filter(|c| c.is_alphabetic()).collect();
        if chars.len() < 4 {
            continue;
        }
        for &(alpha_name, alpha) in alphabets {
            let indices: Option<Vec<i32>> = chars
                .iter()
                .map(|ch| {
                    alpha
                        .iter()
                        .position(|a| a.eq_ignore_ascii_case(ch) || a.to_lowercase().to_string() == ch.to_lowercase().to_string())
                        .map(|p| p as i32)
                })
                .collect();
            let Some(idxs) = indices else { continue };
            let deltas: Vec<i32> = idxs.windows(2).map(|w| w[1] - w[0]).collect();
            let n = idxs.len();
            if slice.len() < n {
                continue;
            }
            let mut found_for_word = 0usize;
            for i in 0..=slice.len() - n {
                if hits.len() >= 12 || found_for_word >= 3 {
                    break;
                }
                let mut ok = true;
                for d in 0..deltas.len() {
                    if (slice[i + d + 1] as i32 - slice[i + d] as i32) != deltas[d] {
                        ok = false;
                        break;
                    }
                }
                if !ok {
                    continue;
                }
                let base_i32 = slice[i] as i32 - idxs[0];
                if !(0..=255).contains(&base_i32) || base_i32 + alpha.len() as i32 > 256 {
                    continue;
                }
                let base = base_i32 as u8;
                let key = (alpha_name.to_string(), base);
                if !seen.insert(key) {
                    continue;
                }
                // Decode sample preview around match
                let p_start = i.saturating_sub(6);
                let p_end = (i + n + 14).min(slice.len());
                let mut preview = String::new();
                for &b in &slice[p_start..p_end] {
                    let bi = b as i32 - base as i32;
                    if bi >= 0 && (bi as usize) < alpha.len() {
                        preview.push(alpha[bi as usize]);
                    } else if b == 0x20 || b == 0x00 || b == 0xFF {
                        preview.push(' ');
                    } else {
                        preview.push('.');
                    }
                }
                let mut tbl = String::new();
                for (ai, ch) in alpha.iter().enumerate() {
                    tbl.push_str(&format!("{:02X}={}\n", base + ai as u8, ch));
                }
                let abs_off = (search_start + i) as u64;
                hits.push(RelativeSearchHit {
                    offset: abs_off,
                    word: word.clone(),
                    base_byte: base,
                    alphabet: alpha_name.to_string(),
                    sample_preview: preview.trim().to_string(),
                    tbl_content: tbl,
                });
                found_for_word += 1;
            }
        }
    }
    hits
}

pub fn load_json_charmap(path: &Path) -> Option<TblMap> {
    let txt = fs::read_to_string(path).ok()?;
    let val: Value = serde_json::from_str(txt.trim_start_matches('\u{FEFF}')).ok()?;
    let map_obj = val.as_object()?;
    let mut byte_to_str = HashMap::new();
    let mut multi_map = HashMap::new();
    let mut str_to_bytes = Vec::new();
    for (k, v) in map_obj {
        let Some(vs) = v.as_str() else { continue };
        if vs.is_empty() {
            continue;
        }
        let kh = k.trim().trim_start_matches("0x").trim_start_matches("0X");
        if kh.len() == 2 {
            if let Ok(b) = u8::from_str_radix(kh, 16) {
                byte_to_str.insert(b, vs.to_string());
                str_to_bytes.push((vs.to_string(), vec![b]));
            }
        } else if kh.len() == 4 {
            if let Ok(w) = u16::from_str_radix(kh, 16) {
                let bytes = w.to_be_bytes().to_vec();
                multi_map.insert(bytes.clone(), vs.to_string());
                str_to_bytes.push((vs.to_string(), bytes));
            }
        }
    }
    if byte_to_str.is_empty() && multi_map.is_empty() {
        return None;
    }
    str_to_bytes.sort_by(|a, b| b.0.chars().count().cmp(&a.0.chars().count()));
    Some(TblMap::from_parts(byte_to_str, multi_map, str_to_bytes))
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn anti_garbage_rejects_screenshot1_noise_and_accepts_real_text() {
        let garbage = [
            "AHAXaHaX",
            "XqHqXaHaXQHQXAH1X!H!X",
            "pPpFp@p8p3PPPFP@@8@30P0F @ 8",
            "FPDPBP@",
            "50k0_0U0G05 k _ U G 5",
            "5@GPU05@G U@5 G",
            "XQHQXAH",
            "bRbJbB",
            "aiaaii",
            "llkgooo",
            "ь™эраррШИМ„А",
            "ヤャャャ",
            "オクゴスヂデノプマヲ",
        ];
        for g in garbage {
            assert!(
                !is_plausible_game_text(g, false),
                "Garbage string should have been REJECTED: {g}"
            );
        }

        let valid = [
            "PRESS START",
            "Continue",
            "Game Over",
            "KONAMI 1991",
            "Боевой нож",
            "Статус отряда",
            "Enter your name",
            "バトルナイフ",
        ];
        for v in valid {
            assert!(
                is_plausible_game_text(v, false),
                "Valid string should have been ACCEPTED: {v}"
            );
        }
    }

    #[test]
    fn nes_vrc7_header_and_prg_slicing() {
        let mut rom = vec![0u8; 16 + 32768 + 8192];
        rom[0..4].copy_from_slice(b"NES\x1A");
        rom[4] = 2; // 32KB PRG
        rom[5] = 1; // 8KB CHR
        rom[6] = 0x50; // mapper low = 5
        rom[7] = 0x50; // mapper high = 5 => 85 (Konami VRC7)
        rom[16 + 0x200..16 + 0x20B].copy_from_slice(b"PRESS START");
        // Put garbage ASCII inside CHR-ROM to verify it is NEVER scanned
        let chr_start = 16 + 32768;
        rom[chr_start + 0x10..chr_start + 0x1B].copy_from_slice(b"GAME OVER!!");

        let (info, ps, pe) = parse_nes_header(&rom).unwrap();
        assert!(info.mapper_or_layout.contains("85"));
        assert!(info.mapper_or_layout.contains("VRC7"));
        assert_eq!((ps, pe), (16, 16 + 32768));

        let res = analyze_and_extract_binary(Path::new("lp.nes"), &rom, "NES", "ROM", None, "auto", Path::new("."), 50);
        assert!(res.texts.iter().any(|t| t.original.contains("PRESS START")));
        assert!(!res.texts.iter().any(|t| t.original.contains("GAME OVER")));
    }

    #[test]
    fn lz77_smd_gm_locres_godot_bethesda_nscripter_parsers() {
        // 1. SMD de-interleave roundtrip
        let mut smd = vec![0u8; 512 + 16384];
        smd[8] = 0xAA;
        smd[9] = 0xBB;
        smd[512] = 0x42; // odd byte 1
        smd[512 + 8192] = 0x24; // even byte 0
        let dec_smd = deinterleave_smd(&smd).unwrap();
        assert_eq!(dec_smd[0], 0x24);
        assert_eq!(dec_smd[1], 0x42);

        // 2. GBA/NDS LZ77 0x10 decompression (all literals)
        let mut lz = vec![0x10, 16, 0, 0, 0x00];
        lz.extend_from_slice(b"ABCDEFGH");
        lz.push(0x00);
        lz.extend_from_slice(b"IJKLMNOP");
        assert_eq!(decompress_lz77_10(&lz, 0, 1024).unwrap(), b"ABCDEFGHIJKLMNOP");

        // 3. GameMaker data.win STRG
        let mut gm = Vec::new();
        gm.extend_from_slice(b"FORM");
        gm.extend_from_slice(&0u32.to_le_bytes()); // placeholder
        gm.extend_from_slice(b"STRG");
        let str_off = 8 + 8 + 4 + 4; // 24
        let msg = b"Hello world!";
        let chunk_sz = 4 + 4 + 4 + msg.len() + 1;
        gm.extend_from_slice(&(chunk_sz as u32).to_le_bytes());
        gm.extend_from_slice(&1u32.to_le_bytes());
        gm.extend_from_slice(&(str_off as u32).to_le_bytes());
        gm.extend_from_slice(&(msg.len() as u32).to_le_bytes());
        gm.extend_from_slice(msg);
        gm.push(0);
        let (_, gmt, _) = extract_gamemaker_data_win(&gm, "data.win", Path::new("."), 50).unwrap();
        assert_eq!(gmt.len(), 1);
        assert_eq!(gmt[0].original, "Hello world!");

        // 4. Bethesda .strings
        let mut bs = Vec::new();
        bs.extend_from_slice(&1u32.to_le_bytes());
        let text_bytes = b"Dragon Sword\0";
        bs.extend_from_slice(&(text_bytes.len() as u32).to_le_bytes());
        bs.extend_from_slice(&0x1234u32.to_le_bytes());
        bs.extend_from_slice(&0u32.to_le_bytes());
        bs.extend_from_slice(text_bytes);
        let (_, bt) = extract_bethesda_strings(&bs, "skyrim.strings", "strings", 50).unwrap();
        assert_eq!(bt[0].original, "Dragon Sword");

        // 5. NScripter XOR 0x84
        let nsrc: Vec<u8> = b"*define\nHello hero\n".iter().map(|b| b ^ 0x84).collect();
        let (_, nt) = extract_nscripter_dat(&nsrc, "nscript.dat", 50).unwrap();
        assert!(nt.iter().any(|x| x.original == "Hello hero"));

        // 6. Relative Search auto-.tbl
        let mut rel_rom = vec![0u8; 64];
        for (i, ch) in "CONTINUE".chars().enumerate() {
            rel_rom[16 + i] = 0x80 + (ch as u8 - b'A');
        }
        let rhits = relative_search_rom(&rel_rom, "CONTINUE", "SNES");
        assert!(!rhits.is_empty());
        assert_eq!(rhits[0].base_byte, 0x80);
    }

    #[test]
    fn cp1251_cp866_koi8r_roundtrip() {
        let sample = "Привет, мир!";
        assert_eq!(decode_cp1251(&encode_cp1251(sample)), sample);
        assert_eq!(decode_cp866(&encode_cp866(sample)), sample);
        assert_eq!(decode_koi8r(&encode_koi8r(sample)), sample);
    }

    #[test]
    fn relative_search_discovers_japanese_gojuon_kana() {
        let kata: Vec<char> = "アイウエオカキクケコサシスセソタチツテトナニヌネノハヒフヘホマミムメモヤユヨラリルレロワヲン".chars().collect();
        let mut rom = vec![0xFFu8; 256];
        let mut pos = 0x20usize;
        for word in ["アイテム", "ステータス", "バトル", "メニュー", "セーブ"] {
            for ch in word.chars() {
                if let Some(idx) = kata.iter().position(|&c| c == ch) {
                    rom[pos] = 0x40 + idx as u8;
                    pos += 1;
                }
            }
            rom[pos] = 0x00;
            pos += 1;
        }
        let hits = relative_search_rom(&rom, "AUTO", "SNES");
        assert!(hits.iter().any(|h| h.alphabet == "JP_KATA_GOJUON" && h.base_byte == 0x40));
    }
}

#[cfg(test)]
mod storm_team_v28_tests {
    use super::*;

    #[test]
    fn ue_fstring_i32_min_does_not_panic() {
        let data = i32::MIN.to_le_bytes();
        let mut pos = 0usize;
        assert_eq!(read_ue_fstring(&data, &mut pos), None);
    }

    #[test]
    fn iso9660_truncated_record_does_not_panic() {
        let mut raw = vec![0u8; 20 * 2048];
        let pvd = 16 * 2048;
        raw[pvd] = 1;
        raw[pvd + 1..pvd + 6].copy_from_slice(b"CD001");
        raw[pvd + 156 + 2..pvd + 156 + 6].copy_from_slice(&18u32.to_le_bytes());
        raw[pvd + 156 + 10..pvd + 156 + 14].copy_from_slice(&2048u32.to_le_bytes());
        // Malformed record length < 33 must not panic
        raw[18 * 2048] = 12;
        let res = extract_iso9660_info(&raw, "corrupt.iso", 64);
        assert!(res.is_some());
    }
}
