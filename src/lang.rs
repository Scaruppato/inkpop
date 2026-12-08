// Translations (EN, 中文, हिन्दी, ES, العربية, FR, PT, RU, 日本語, DE, IT, 한국어).
use crate::lang_data::DATA;
use crate::util::fmt;

pub const CODES: [&str; 12] = ["en", "zh", "hi", "es", "ar", "fr", "pt", "ru", "ja", "de", "it", "ko"];
pub const NAMES: [&str; 12] = ["English", "中文（简体）", "हिन्दी", "Español", "العربية", "Français", "Português", "Русский", "日本語", "Deutsch", "Italiano", "한국어"];

const KEY_NAMES: [&str; 121] = [
    "pen", "line", "arrow", "rect", "ellipse", "marker", "text", "censor",
    "red", "orange", "yellow", "green", "blue", "purple", "black", "white",
    "thinner", "width", "thicker", "undo", "clear", "board", "copy", "save", "settings", "close", "move",
    "hint", "copied", "saved", "saveErr", "cleared",
    "trayDraw", "traySettings", "trayStartup", "trayShortcuts", "trayExit", "trayTip", "active", "busy", "noKey",
    "sTitle", "sShortcut", "sShortcutHint", "sPressNow", "sNeedMod", "sNewKey", "sDefault", "sTheme", "sDark", "sLight", "sCustom", "sMore",
    "sCensor", "sPixel", "sSolid", "sStartup", "sStartupCheck", "sLanguage", "sSave", "sCancel", "sTaken",
    "hShift", "hColors", "hTitle",
    "snip", "snipHint", "collapse", "expand", "live", "liveOn", "liveOff", "trayShot",
    "pasteHint", "interact", "interactOn", "rotate",
    "shapes", "style", "more", "redo", "badgeStatic", "hideBar",
    "sticker", "stCheck", "stCross", "stWarn", "stQuestion", "stInfo", "stStar", "stHeart", "stNumber", "stClick", "stNo",
    "sLangAuto", "tourWelcome", "tourTools", "tourStyle", "tourPointer", "tourSnip", "tourMore", "tourEnd", "tourNext", "tourSkip", "tourDone", "trayTour", "tourAsk", "tourLater", "tourYes", "tourNo", "tourOk", "trayAbout", "aboutVersion", "aboutFont", "aboutLibs", "aboutOpen", "sUpdates", "updAvailable", "updInstall", "updFailed", "updDone",
];

struct LangState { code: usize, cur: Vec<&'static str>, en: Vec<&'static str> }
static mut STATE: Option<LangState> = None;

#[allow(static_mut_refs)]
fn state() -> &'static LangState {
    unsafe {
        if STATE.is_none() { set("en"); }
        STATE.as_ref().unwrap()
    }
}

/// the language setting that follows Windows (English if Windows uses one InkPop does not have)
pub const AUTO: &str = "auto";

pub fn set(c: &str) {
    let c = if c == AUTO { detect() } else { c.to_string() };
    let i = CODES.iter().position(|x| *x == c).unwrap_or(0);
    let st = LangState { code: i, cur: DATA[i].split('|').collect(), en: DATA[0].split('|').collect() };
    unsafe { STATE = Some(st); }
}

pub fn code() -> &'static str { CODES[state().code] }
pub fn rtl() -> bool { code() == "ar" }

pub fn t(key: &str) -> String {
    let st = state();
    let Some(i) = KEY_NAMES.iter().position(|k| *k == key) else { return key.to_string() };
    if st.cur.len() == KEY_NAMES.len() { return st.cur[i].to_string(); }
    st.en.get(i).map(|s| s.to_string()).unwrap_or_else(|| key.to_string()) // malformed: English
}

pub fn f(key: &str, args: &[&str]) -> String { fmt(&t(key), args) }

/// Windows UI language, if we have it
/// the entries of the language list: "Automatic (…)" first, then the 12 languages
pub fn list_name(i: usize) -> String {
    if i == 0 {
        let d = detect();
        let n = CODES.iter().position(|c| *c == d).map(|k| NAMES[k]).unwrap_or(NAMES[0]);
        return f("sLangAuto", &[n]);
    }
    NAMES[(i - 1) % NAMES.len()].to_string()
}

/// a language setting -> its place in the list, and back
pub fn list_index(code: &str) -> usize { if code == AUTO { 0 } else { CODES.iter().position(|c| *c == code).map(|i| i + 1).unwrap_or(0) } }
pub fn list_code(i: usize) -> String { if i == 0 { AUTO.to_string() } else { CODES[(i - 1) % CODES.len()].to_string() } }

pub fn detect() -> String {
    let lid = unsafe { windows_sys::Win32::Globalization::GetUserDefaultUILanguage() } as u32;
    let code = match lid & 0x3FF {
        0x04 => "zh", 0x39 => "hi", 0x0a => "es", 0x01 => "ar", 0x0c => "fr", 0x16 => "pt",
        0x19 => "ru", 0x11 => "ja", 0x07 => "de", 0x10 => "it", 0x12 => "ko", _ => "en",
    };
    code.to_string()
}

/// Interface font: the brand font Quicksand (bundled) where it covers the language, otherwise `ui_font`.
/// Regular text uses `brand_font`, bold text `brand_font_bold` (two families: see gdip.rs).
pub fn brand_font() -> &'static str { if latin() { "Quicksand Medium" } else { ui_font() } }
pub fn brand_font_bold() -> &'static str { if latin() { "Quicksand" } else { ui_font() } }
fn latin() -> bool { matches!(code(), "en" | "es" | "fr" | "pt" | "de" | "it") }

/// Font able to render the current language with GDI+ (which has no font fallback).
/// Also used for the text people type on screen, which can be in any script.
pub fn ui_font() -> &'static str {
    match code() {
        "zh" => "Microsoft YaHei UI",
        "ja" => "Yu Gothic UI",
        "ko" => "Malgun Gothic",
        "hi" => "Nirmala UI",
        _ => "Segoe UI",
    }
}

pub fn check() -> String {
    let mut s = String::new();
    for (i, d) in DATA.iter().enumerate() {
        s += &format!("{} {}/{}\r\n", CODES[i], d.split('|').count(), KEY_NAMES.len());
    }
    s
}
