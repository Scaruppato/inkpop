// Tray icon, global shortcut, tray menu, help.
use crate::lang::{self, f, t};
use crate::overlay;
use crate::settings::{self, hotkey_text, MOD_ALT, MOD_CONTROL, MOD_NOREPEAT, MOD_SHIFT, VK_D};
use crate::util::wide;
use std::ptr::null_mut;
use windows_sys::Win32::Foundation::*;
use windows_sys::Win32::UI::Input::KeyboardAndMouse::{RegisterHotKey, UnregisterHotKey};
use windows_sys::Win32::UI::Shell::*;
use windows_sys::Win32::UI::WindowsAndMessaging::*;

const WM_TRAY: u32 = WM_APP + 1;
const WM_APP_SETTINGS: u32 = WM_APP + 2;
const T_TOGGLE: usize = 1;
const T_SHOT: usize = 2;
const ID_DRAW: usize = 10;
const ID_SHOT: usize = 11;
const ID_SETTINGS: usize = 12;
const ID_STARTUP: usize = 13;
const ID_HELP: usize = 14;
const ID_EXIT: usize = 15;
const ID_TOUR: usize = 16;
const ID_ABOUT: usize = 17;
const T_TOUR: usize = 3;
/// update check: first one shortly after startup, then once a day
const T_UPDATE: usize = 4;
const WM_APP_UPDATE: u32 = WM_APP + 3;
const WM_APP_UPDATE_DONE: u32 = WM_APP + 4;
const ID_UPDATE: usize = 18;

struct Tray { hwnd: HWND, icon: HICON, active_mods: u32, active_key: u32, registered: bool, settings_open: bool, taskbar_created: u32, installing: bool }
static mut TRAY: *mut Tray = null_mut();

fn tray() -> &'static mut Tray { unsafe { &mut *TRAY } }

/// the app icon from the exe (res/InkPop.ico, made from the logo) at the right size for this screen
pub fn load_icon(small: bool) -> HICON {
    use windows_sys::Win32::UI::Controls::{LoadIconMetric, LIM_LARGE, LIM_SMALL};
    let mut h: HICON = null_mut();
    unsafe { LoadIconMetric(crate::hinst(), 1 as windows_sys::core::PCWSTR, if small { LIM_SMALL } else { LIM_LARGE }, &mut h); }
    h
}

pub fn app_icon() -> HICON { unsafe { if TRAY.is_null() { null_mut() } else { tray().icon } } }
pub fn settings_open() -> bool { unsafe { !TRAY.is_null() && tray().settings_open } }
pub fn active_mods() -> u32 { unsafe { if TRAY.is_null() { crate::settings().hot_mods } else { tray().active_mods } } }
pub fn active_key() -> u32 { unsafe { if TRAY.is_null() { crate::settings().hot_key } else { tray().active_key } } }

pub fn active_hotkey_text() -> Option<String> {
    if unsafe { TRAY.is_null() } { return None; }
    let tr = tray();
    if tr.registered { Some(hotkey_text(tr.active_mods, tr.active_key)) } else { None }
}

fn register(mods: u32, key: u32) -> bool {
    let tr = tray();
    unregister();
    tr.registered = unsafe { RegisterHotKey(tr.hwnd, 1, mods | MOD_NOREPEAT, key) } != 0;
    tr.registered
}

fn unregister() {
    let tr = tray();
    if tr.registered { unsafe { UnregisterHotKey(tr.hwnd, 1); } tr.registered = false; }
}

fn register_from_settings() -> bool {
    let (m, k) = { let s = crate::settings(); (s.hot_mods, s.hot_key) };
    let tr = tray();
    tr.active_mods = m;
    tr.active_key = k;
    if register(m, k) { return true; }
    for fb in [MOD_CONTROL | MOD_ALT, MOD_CONTROL | MOD_ALT | MOD_SHIFT] {
        if register(fb, VK_D) { tr.active_mods = fb; tr.active_key = VK_D; break; }
    }
    false
}

pub fn try_set_hotkey(mods: u32, key: u32) -> bool {
    unregister();
    if !register(mods, key) { return false; }
    let tr = tray();
    tr.active_mods = mods;
    tr.active_key = key;
    let s = crate::settings();
    s.hot_mods = mods;
    s.hot_key = key;
    s.save();
    refresh_texts();
    true
}

fn copy_into(dst: &mut [u16], s: &str) {
    let w: Vec<u16> = s.encode_utf16().take(dst.len() - 1).collect();
    dst[..w.len()].copy_from_slice(&w);
    dst[w.len()] = 0;
}

fn nid() -> NOTIFYICONDATAW {
    let tr = tray();
    let mut n: NOTIFYICONDATAW = unsafe { std::mem::zeroed() };
    n.cbSize = std::mem::size_of::<NOTIFYICONDATAW>() as u32;
    n.hWnd = tr.hwnd;
    n.uID = 1;
    n
}

fn add_icon() {
    let mut n = nid();
    n.uFlags = NIF_ICON | NIF_MESSAGE | NIF_TIP;
    n.uCallbackMessage = WM_TRAY;
    n.hIcon = tray().icon;
    copy_into(&mut n.szTip, &tip_text());
    unsafe { Shell_NotifyIconW(NIM_ADD, &n); }
}

fn tip_text() -> String {
    match active_hotkey_text() {
        Some(h) => format!("{} - {}", settings::APP_NAME, f("trayTip", &[&h])),
        None => settings::APP_NAME.to_string(),
    }
}

pub fn refresh_texts() {
    let mut n = nid();
    n.uFlags = NIF_TIP;
    copy_into(&mut n.szTip, &tip_text());
    unsafe { Shell_NotifyIconW(NIM_MODIFY, &n); }
}

fn balloon(text: &str, warning: bool) {
    let mut n = nid();
    n.uFlags = NIF_INFO;
    copy_into(&mut n.szInfoTitle, settings::APP_NAME);
    copy_into(&mut n.szInfo, text);
    n.dwInfoFlags = if warning { NIIF_WARNING } else { NIIF_INFO };
    unsafe { Shell_NotifyIconW(NIM_MODIFY, &n); }
}

pub fn init(updated: bool) {
    let icon = load_icon(true);
    let b = Box::new(Tray { hwnd: null_mut(), icon, active_mods: 0, active_key: 0, registered: false, settings_open: false, taskbar_created: 0, installing: false });
    unsafe {
        TRAY = Box::into_raw(b);
        let cls = wide("InkPopTray");
        let mut wc: WNDCLASSW = std::mem::zeroed();
        wc.lpfnWndProc = Some(wndproc);
        wc.hInstance = crate::hinst();
        wc.lpszClassName = cls.as_ptr();
        RegisterClassW(&wc);
        tray().hwnd = CreateWindowExW(0, cls.as_ptr(), cls.as_ptr(), 0, 0, 0, 0, 0, null_mut(), null_mut(), crate::hinst(), null_mut());
        tray().taskbar_created = RegisterWindowMessageW(wide("TaskbarCreated").as_ptr());
    }
    let preferred = register_from_settings();

    if !crate::settings().initialized { settings::set_startup(true); crate::settings().save(); }
    else if settings::is_startup() { settings::set_startup(true); } // keep path current if the folder moved

    add_icon();
    // first run: open the drawing layer once with the short tutorial (skippable)
    if !crate::settings().tour_done { unsafe { SetTimer(tray().hwnd, T_TOUR, 900, None); } }
    unsafe { SetTimer(tray().hwnd, T_UPDATE, 10_000, None); }
    if updated { balloon(&f("updDone", &[&crate::version()]), false); }
    else if !tray().registered { balloon(&t("noKey"), true); }
    else if !preferred {
        let s = crate::settings();
        balloon(&f("busy", &[&hotkey_text(s.hot_mods, s.hot_key), &active_hotkey_text().unwrap()]), false);
    } else { balloon(&f("active", &[&active_hotkey_text().unwrap()]), false); }
}

fn toggle() {
    if settings_open() { return; }
    // in click-through mode the shortcut brings back the drawing, a second press closes
    if overlay::is_interact() { overlay::set_interact(false); return; }
    if overlay::is_open() { overlay::close(); return; }
    overlay::open(false);
}

fn screenshot() {
    if settings_open() { return; }
    if overlay::is_open() { overlay::enter_snip(false); } else { overlay::open(true); }
}

/// Settings opened from the drawing layer: shown after the current message is handled
pub fn request_settings(owner: HWND) { unsafe { PostMessageW(tray().hwnd, WM_APP_SETTINGS, owner as WPARAM, 0); } }

pub fn show_settings(owner: HWND) {
    let tr = tray();
    if tr.settings_open { return; }
    tr.settings_open = true;
    unregister();
    crate::settings_ui::run_modal(owner);
    let tr = tray();
    tr.settings_open = false;
    if !tr.registered { let (m, k) = (tr.active_mods, tr.active_key); register(m, k); }
    refresh_texts();
}

fn show_menu() {
    let tr = tray();
    unsafe {
        let m = CreatePopupMenu();
        let rtl = if lang::rtl() { MFT_RIGHTORDER | MFT_RIGHTJUSTIFY } else { 0 };
        let add = |id: usize, text: String, checked: bool| {
            let w = wide(&text);
            AppendMenuW(m, MF_STRING | rtl | if checked { MF_CHECKED } else { 0 }, id, w.as_ptr());
        };
        add(ID_DRAW, t("trayDraw") + &active_hotkey_text().map(|h| format!("\t{}", h)).unwrap_or_default(), false);
        add(ID_SHOT, t("trayShot"), false);
        add(ID_SETTINGS, t("traySettings"), false);
        add(ID_STARTUP, t("trayStartup"), settings::is_startup());
        add(ID_HELP, t("trayShortcuts"), false);
        add(ID_TOUR, t("trayTour"), false);
        add(ID_ABOUT, t("trayAbout"), false);
        if let Some(rel) = crate::update::available() {
            if !tr.installing {
                AppendMenuW(m, MF_SEPARATOR, 0, null_mut());
                add(ID_UPDATE, f("updInstall", &[&rel.version]), false);
            }
        }
        AppendMenuW(m, MF_SEPARATOR, 0, null_mut());
        add(ID_EXIT, t("trayExit"), false);
        SetMenuDefaultItem(m, ID_DRAW as u32, 0);
        let mut p = POINT { x: 0, y: 0 };
        GetCursorPos(&mut p);
        SetForegroundWindow(tr.hwnd);
        let flags = TPM_RETURNCMD | TPM_RIGHTBUTTON | if lang::rtl() { TPM_LAYOUTRTL } else { 0 };
        let cmd = TrackPopupMenu(m, flags, p.x, p.y, 0, tr.hwnd, null_mut());
        PostMessageW(tr.hwnd, WM_NULL, 0, 0);
        DestroyMenu(m);
        match cmd as usize {
            ID_DRAW => { if !overlay::is_open() { SetTimer(tr.hwnd, T_TOGGLE, 200, None); } else { toggle(); } }
            ID_SHOT => { SetTimer(tr.hwnd, T_SHOT, 200, None); } // let the menu disappear first
            ID_SETTINGS => show_settings(null_mut()),
            ID_STARTUP => { settings::set_startup(!settings::is_startup()); refresh_texts(); }
            ID_HELP => show_help(),
            ID_ABOUT => show_about(),
            ID_UPDATE => install_update(),
            ID_TOUR => {
                if overlay::is_open() { overlay::start_tour(); }
                else { crate::settings().tour_done = false; SetTimer(tr.hwnd, T_TOUR, 200, None); }
            }
            ID_EXIT => exit(),
            _ => {}
        }
    }
}

fn show_help() {
    let h = active_hotkey_text().unwrap_or_else(|| "-".into());
    let sep = "   ·   ";
    let msg = format!(
        "{h}   →   {}\n\n\
         P  {}{sep}L  {}{sep}A  {}\n\
         R  {}{sep}E  {}{sep}H  {}\n\
         T  {}{sep}C  {}\n\n\
         {}\n{}\n\n\
         Ctrl+Z  {}{sep}Del  {}{sep}W  {}\n\
         S  {}{sep}F  {}{sep}I  {}\n\
         V  {}{sep}Tab  {}\n\
         Ctrl+C  {}{sep}Ctrl+S  {}\n\n{}",
        t("trayDraw"), t("pen"), t("line"), t("arrow"), t("rect"), t("ellipse"), t("marker"), t("text"), t("censor"),
        t("hColors"), t("hShift"), t("undo"), t("clear"), t("board"), t("snip"), t("live"), t("interact"), t("rotate"), t("collapse"),
        t("copy"), t("save"), f("hint", &["S", "Ctrl+C", "Tab", "Esc"]));
    let title = format!("{} - {}", settings::APP_NAME, t("hTitle"));
    let flags = MB_OK | MB_SETFOREGROUND | if lang::rtl() { MB_RTLREADING | MB_RIGHT } else { 0 };
    unsafe { MessageBoxW(null_mut(), wide(&msg).as_ptr(), wide(&title).as_ptr(), flags); }
}

/// version and credits; on request, the full license texts in Notepad
fn show_about() {
    let body = format!(
        "{} {}
{}

{}: Quicksand
© The Quicksand Project Authors · SIL Open Font License 1.1

{}: windows-sys, windows-link
© Microsoft Corporation · MIT
Rust standard library · MIT / Apache 2.0

{}",
        settings::APP_NAME, crate::version(), f("aboutVersion", &[env!("CARGO_PKG_VERSION")]),
        t("aboutFont"), t("aboutLibs"), t("aboutOpen"));
    let title = t("trayAbout");
    let flags = MB_YESNO | MB_ICONINFORMATION | MB_SETFOREGROUND | if lang::rtl() { MB_RTLREADING | MB_RIGHT } else { 0 };
    let r = unsafe { MessageBoxW(null_mut(), wide(&body).as_ptr(), wide(&title).as_ptr(), flags) };
    if r == IDYES {
        let path = std::env::temp_dir().join("InkPop-THIRD-PARTY-NOTICES.txt");
        if std::fs::write(&path, crate::NOTICES).is_ok() {
            let file = wide(&path.display().to_string());
            unsafe { ShellExecuteW(null_mut(), wide("open").as_ptr(), file.as_ptr(), null_mut(), null_mut(), SW_SHOWNORMAL); }
        }
    }
}

/// downloads and installs the release found by the last check (in the background)
fn install_update() {
    let tr = tray();
    if tr.installing { return; }
    let Some(rel) = crate::update::available() else { return };
    tr.installing = true;
    crate::update::install_async(rel, tr.hwnd as isize, WM_APP_UPDATE_DONE);
}

fn tr_installing() -> bool { tray().installing }

fn exit() {
    if overlay::is_open() { unsafe { DestroyWindow(overlay::hwnd()); } }
    let n = nid();
    unsafe {
        Shell_NotifyIconW(NIM_DELETE, &n);
        unregister();
        crate::live::shutdown();
        PostQuitMessage(0);
    }
}

unsafe extern "system" fn wndproc(h: HWND, m: u32, w: WPARAM, l: LPARAM) -> LRESULT {
    if TRAY.is_null() || tray().hwnd.is_null() { return DefWindowProcW(h, m, w, l); }
    match m {
        WM_HOTKEY => { toggle(); return 0; }
        WM_TRAY => {
            match l as u32 {
                WM_LBUTTONUP => toggle(),
                WM_RBUTTONUP => show_menu(),
                NIN_BALLOONUSERCLICK if crate::update::available().is_some() => install_update(),
                _ => {}
            }
            return 0;
        }
        WM_TIMER => {
            KillTimer(h, w);
            if w == T_TOGGLE { toggle(); } else if w == T_SHOT { screenshot(); }
            else if w == T_TOUR && !overlay::is_open() && !settings_open() { overlay::open(false); }
            else if w == T_UPDATE {
                if crate::settings().auto_update && !tr_installing() { crate::update::check_async(h as isize, WM_APP_UPDATE); }
                SetTimer(h, T_UPDATE, 24 * 60 * 60 * 1000, None);
            }
            return 0;
        }
        WM_APP_SETTINGS => {
            let owner = w as HWND;
            show_settings(if overlay::is_open() && overlay::hwnd() == owner { owner } else { null_mut() });
            overlay::after_settings();
            return 0;
        }
        WM_APP_UPDATE => {
            if let Some(rel) = crate::update::available() { balloon(&f("updAvailable", &[&rel.version]), false); }
            return 0;
        }
        WM_APP_UPDATE_DONE => {
            tray().installing = false;
            if w == 1 { crate::update::restart(); exit(); }
            else { balloon(&f("updFailed", &[&crate::update::last_error(), crate::update::REPO_URL]), true); }
            return 0;
        }
        _ if m == tray().taskbar_created && m != 0 => { add_icon(); return 0; }
        _ => {}
    }
    DefWindowProcW(h, m, w, l)
}
