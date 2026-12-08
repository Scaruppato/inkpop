// Settings stored in HKCU\Software\InkPop (same values as the C# version, so they carry over), theme colors.
use crate::gdip::{cb, cg, cr, rgb, with_alpha, WHITE};
use crate::lang;
use crate::util::wide;
use std::ptr::null_mut;

use windows_sys::Win32::System::Registry::*;

pub const MOD_ALT: u32 = 1;
pub const MOD_CONTROL: u32 = 2;
pub const MOD_SHIFT: u32 = 4;
pub const MOD_WIN: u32 = 8;
pub const MOD_NOREPEAT: u32 = 0x4000;
pub const VK_D: u32 = 0x44;

const KEY: &str = "Software\\InkPop";
const RUN_KEY: &str = "Software\\Microsoft\\Windows\\CurrentVersion\\Run";
pub const APP_NAME: &str = "InkPop";

pub struct Settings {
    pub hot_mods: u32,
    pub hot_key: u32,
    pub theme: i32, // 0 dark, 1 light, 2 custom
    pub custom: u32,
    pub censor_solid: bool,
    pub bar_fx: f32,
    pub bar_fy: f32, // toolbar position (0..1 of free space)
    pub lang: String,
    pub live: bool,
    pub bar_vertical: bool,
    /// how many times the drawing layer opened (the hint under the bar shows the first 3 times)
    pub opened: u32,
    /// the first-run tutorial was seen or skipped
    pub tour_done: bool,
    /// look for a new version on GitHub (at startup and once a day)
    pub auto_update: bool,
    pub initialized: bool,
}

struct Key(HKEY);
impl Drop for Key { fn drop(&mut self) { unsafe { RegCloseKey(self.0); } } }

fn open(path: &str) -> Option<Key> {
    let mut k: HKEY = null_mut();
    let p = wide(path);
    let rc = unsafe { RegOpenKeyExW(HKEY_CURRENT_USER, p.as_ptr(), 0, KEY_READ, &mut k) };
    if rc == 0 { Some(Key(k)) } else { None }
}

fn create(path: &str) -> Option<Key> {
    let mut k: HKEY = null_mut();
    let p = wide(path);
    let rc = unsafe { RegCreateKeyExW(HKEY_CURRENT_USER, p.as_ptr(), 0, null_mut(), 0, KEY_READ | KEY_WRITE, null_mut(), &mut k, null_mut()) };
    if rc == 0 { Some(Key(k)) } else { None }
}

/// raw value: (type, bytes)
fn query(k: &Key, name: &str) -> Option<(u32, Vec<u8>)> {
    let n = wide(name);
    let mut ty = 0u32;
    let mut len = 0u32;
    unsafe {
        if RegQueryValueExW(k.0, n.as_ptr(), null_mut(), &mut ty, null_mut(), &mut len) != 0 { return None; }
        let mut buf = vec![0u8; len as usize];
        if RegQueryValueExW(k.0, n.as_ptr(), null_mut(), &mut ty, buf.as_mut_ptr(), &mut len) != 0 { return None; }
        buf.truncate(len as usize);
        Some((ty, buf))
    }
}

fn get_dword(k: &Key, name: &str) -> Option<u32> {
    match query(k, name) {
        Some((REG_DWORD, b)) if b.len() >= 4 => Some(u32::from_le_bytes([b[0], b[1], b[2], b[3]])),
        Some((REG_SZ, _)) => get_string(k, name).and_then(|s| s.trim().parse::<i64>().ok()).map(|v| v as u32),
        _ => None,
    }
}

fn get_string(k: &Key, name: &str) -> Option<String> {
    match query(k, name) {
        Some((ty, b)) if ty == REG_SZ || ty == REG_EXPAND_SZ => {
            let w: Vec<u16> = b.as_chunks::<2>().0.iter().map(|c| u16::from_le_bytes([c[0], c[1]])).take_while(|c| *c != 0).collect();
            Some(String::from_utf16_lossy(&w))
        }
        Some((REG_DWORD, b)) if b.len() >= 4 => Some((u32::from_le_bytes([b[0], b[1], b[2], b[3]]) as i32).to_string()),
        _ => None,
    }
}

fn set_dword(k: &Key, name: &str, v: u32) {
    let n = wide(name);
    let b = v.to_le_bytes();
    unsafe { RegSetValueExW(k.0, n.as_ptr(), 0, REG_DWORD, b.as_ptr(), 4); }
}

fn set_string(k: &Key, name: &str, v: &str) {
    let n = wide(name);
    let w = wide(v);
    unsafe { RegSetValueExW(k.0, n.as_ptr(), 0, REG_SZ, w.as_ptr() as *const u8, (w.len() * 2) as u32); }
}

fn parse_f(s: Option<String>, d: f32) -> f32 {
    match s.and_then(|s| s.trim().parse::<f32>().ok()) { Some(f) if f.is_finite() => f.clamp(0.0, 1.0), _ => d }
}

impl Settings {
    pub fn load() -> Settings {
        let mut s = Settings {
            hot_mods: MOD_WIN | MOD_SHIFT, hot_key: VK_D, theme: 0, custom: rgb(49, 46, 129), censor_solid: false,
            bar_fx: 0.5, bar_fy: 0.0, lang: lang::AUTO.to_string(), live: true, bar_vertical: false, opened: 0, tour_done: false, auto_update: true, initialized: false,
        };
        let Some(k) = open(KEY) else { return s };
        s.initialized = query(&k, "Initialized").is_some();
        if let Some(v) = get_dword(&k, "HotMods") { s.hot_mods = v; }
        if let Some(v) = get_dword(&k, "HotKey") { s.hot_key = v; }
        if let Some(v) = get_dword(&k, "Theme") { s.theme = v as i32; }
        if let Some(v) = get_dword(&k, "Custom") { s.custom = with_alpha(255, v); }
        if let Some(v) = get_dword(&k, "CensorSolid") { s.censor_solid = v != 0; }
        if let Some(v) = get_dword(&k, "Frozen") { s.live = v == 0; }
        if let Some(v) = get_dword(&k, "BarVertical") { s.bar_vertical = v != 0; }
        if let Some(v) = get_dword(&k, "Opened") { s.opened = v; }
        if let Some(v) = get_dword(&k, "TourDone") { s.tour_done = v != 0; }
        if let Some(v) = get_dword(&k, "AutoUpdate") { s.auto_update = v != 0; }
        s.bar_fx = parse_f(get_string(&k, "BarFx"), 0.5);
        s.bar_fy = parse_f(get_string(&k, "BarFy"), 0.0);
        if let Some(l) = get_string(&k, "Lang") { if l == lang::AUTO || lang::CODES.contains(&l.as_str()) { s.lang = l; } }
        s
    }

    pub fn save(&mut self) {
        let Some(k) = create(KEY) else { return };
        set_dword(&k, "Initialized", 1);
        set_dword(&k, "HotMods", self.hot_mods);
        set_dword(&k, "HotKey", self.hot_key);
        set_dword(&k, "Theme", self.theme as u32);
        set_dword(&k, "Custom", self.custom);
        set_dword(&k, "CensorSolid", self.censor_solid as u32);
        set_dword(&k, "Frozen", (!self.live) as u32);
        set_dword(&k, "BarVertical", self.bar_vertical as u32);
        set_dword(&k, "Opened", self.opened);
        set_dword(&k, "TourDone", self.tour_done as u32);
        set_dword(&k, "AutoUpdate", self.auto_update as u32);
        set_string(&k, "BarFx", &format!("{}", self.bar_fx));
        set_string(&k, "BarFy", &format!("{}", self.bar_fy));
        set_string(&k, "Lang", &self.lang);
        self.initialized = true;
    }
}

// ------------------------------------------------------------------ startup with Windows
pub fn is_startup() -> bool {
    open(RUN_KEY).map(|k| query(&k, APP_NAME).is_some()).unwrap_or(false)
}

pub fn set_startup(on: bool) {
    let Some(k) = create(RUN_KEY) else { return };
    if on {
        let exe = std::env::current_exe().map(|p| p.display().to_string()).unwrap_or_default();
        set_string(&k, APP_NAME, &format!("\"{}\"", exe));
    } else {
        let n = wide(APP_NAME);
        unsafe { RegDeleteValueW(k.0, n.as_ptr()); }
    }
}

// ------------------------------------------------------------------ hotkey text
pub fn mods_text(mods: u32) -> String {
    let mut s = String::new();
    if mods & MOD_WIN != 0 { s += "Win+"; }
    if mods & MOD_CONTROL != 0 { s += "Ctrl+"; }
    if mods & MOD_ALT != 0 { s += "Alt+"; }
    if mods & MOD_SHIFT != 0 { s += "Shift+"; }
    s
}

pub fn hotkey_text(mods: u32, vk: u32) -> String { mods_text(mods) + &key_name(vk) }

pub fn key_name(vk: u32) -> String {
    match vk {
        0x30..=0x39 => ((vk - 0x30) as u8 as char).to_string(),
        0x41..=0x5A => (vk as u8 as char).to_string(),
        0x60..=0x69 => format!("Num{}", vk - 0x60),
        0x70..=0x87 => format!("F{}", vk - 0x6F),
        0xBB => "+".into(), 0xBD => "-".into(), 0xBC => ",".into(), 0xBE => ".".into(),
        0x0D => "Enter".into(), 0x20 => "Space".into(), 0x09 => "Tab".into(), 0x08 => "Back".into(),
        0x1B => "Escape".into(), 0x2D => "Insert".into(), 0x2E => "Delete".into(), 0x24 => "Home".into(),
        0x23 => "End".into(), 0x21 => "PageUp".into(), 0x22 => "PageDown".into(), 0x25 => "Left".into(),
        0x26 => "Up".into(), 0x27 => "Right".into(), 0x28 => "Down".into(), 0x13 => "Pause".into(),
        0x2C => "PrintScreen".into(), 0x91 => "Scroll".into(), 0x6A => "Multiply".into(), 0x6B => "Add".into(),
        0x6D => "Subtract".into(), 0x6E => "Decimal".into(), 0x6F => "Divide".into(),
        0xBA => "Oem1".into(), 0xBF => "Oem2".into(), 0xC0 => "Oem3".into(), 0xDB => "Oem4".into(),
        0xDC => "Oem5".into(), 0xDD => "Oem6".into(), 0xDE => "Oem7".into(), 0xE2 => "Oem102".into(),
        _ => format!("Key{}", vk),
    }
}

// ------------------------------------------------------------------ theme
#[derive(Clone, Copy)]
/// `frame`: the theme's own color for the glow around the screens and the bar (not the accent,
/// which marks states only): white on the dark theme, graphite on the light one, the chosen color on a custom one
pub struct Theme { pub bar: u32, pub fg: u32, pub hover: u32, pub accent: u32, pub accent_fg: u32, pub glow: u32, pub border: u32, pub frame: u32 }

pub fn lum(c: u32) -> i32 { (cr(c) * 299 + cg(c) * 587 + cb(c) * 114) / 1000 }

pub fn blend(a: u32, b: u32, t: f32) -> u32 {
    let m = |x: i32, y: i32| (x as f32 + (y - x) as f32 * t) as i32;
    rgb(m(cr(a), cr(b)), m(cg(a), cg(b)), m(cb(a), cb(b)))
}

impl Theme {
    pub fn get(kind: i32, custom: u32) -> Theme {
        let (bar, fg, accent, accent_fg, glow);
        if kind == 1 {
            bar = rgb(250, 250, 252); fg = rgb(28, 28, 34);
            accent = rgb(79, 70, 229); accent_fg = WHITE; glow = accent;
        } else if kind == 2 {
            bar = with_alpha(255, custom);
            fg = if lum(bar) > 150 { rgb(24, 24, 30) } else { WHITE };
            accent = fg; accent_fg = bar; glow = fg;
        } else {
            bar = rgb(28, 29, 35); fg = WHITE;
            accent = rgb(99, 102, 241); accent_fg = WHITE; glow = rgb(129, 140, 248);
        }
        let frame = match kind {
            1 => rgb(28, 28, 34),
            2 => if lum(bar) < 70 || lum(bar) > 215 { fg } else { bar },
            _ => WHITE,
        };
        Theme { bar, fg, hover: with_alpha(38, fg), accent, accent_fg, glow, border: with_alpha(50, fg), frame }
    }
    pub fn current() -> Theme { let s = crate::settings(); Theme::get(s.theme, s.custom) }
}
