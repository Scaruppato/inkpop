// InkPop - draw on top of your screen, always one shortcut away. (Rust version)
// Build: build.cmd  (cargo build --release)
#![windows_subsystem = "windows"]
// GDI+ drawing calls take coordinates one by one, like the API they wrap
#![allow(clippy::too_many_arguments, clippy::type_complexity)]

mod gdip;
mod glass;
mod icons;
mod lang;
mod lang_data;
mod live;
mod logo;
mod overlay;
mod settings;
mod settings_ui;
mod stickers;
mod toast;
mod tray;
mod update;
mod util;

use settings::Settings;
use std::path::PathBuf;
use std::ptr::null_mut;
use util::wide;
use windows_sys::Win32::Foundation::*;
use windows_sys::Win32::System::LibraryLoader::GetModuleHandleW;
use windows_sys::Win32::System::Threading::CreateMutexW;
use windows_sys::Win32::UI::HiDpi::*;
use windows_sys::Win32::UI::WindowsAndMessaging::*;

static mut SETTINGS: *mut Settings = null_mut();

/// version shown to people: "1.0" for 1.0.0, "1.0.1" for 1.0.1
pub fn version() -> String {
    let v = env!("CARGO_PKG_VERSION");
    v.strip_suffix(".0").unwrap_or(v).to_string()
}

/// third-party licenses (font, libraries), also shipped as THIRD-PARTY-NOTICES.txt
pub const NOTICES: &str = include_str!("../THIRD-PARTY-NOTICES.txt");

pub fn settings() -> &'static mut Settings { unsafe { &mut *SETTINGS } }
pub fn hinst() -> HINSTANCE { unsafe { GetModuleHandleW(null_mut()) } }

pub fn pictures_dir() -> PathBuf {
    use windows_sys::Win32::UI::Shell::{FOLDERID_Pictures, SHGetKnownFolderPath};
    unsafe {
        let mut p: windows_sys::core::PWSTR = null_mut();
        if SHGetKnownFolderPath(&FOLDERID_Pictures, 0, null_mut(), &mut p) == 0 && !p.is_null() {
            let mut n = 0;
            while *p.add(n) != 0 { n += 1; }
            let s = String::from_utf16_lossy(std::slice::from_raw_parts(p, n));
            windows_sys::Win32::System::Com::CoTaskMemFree(p as *const _);
            return PathBuf::from(s);
        }
    }
    std::env::var("USERPROFILE").map(|u| PathBuf::from(u).join("Pictures")).unwrap_or_default()
}

/// Windows setting "Show animations in Windows" (Accessibility > Visual effects)
pub fn animations() -> bool {
    use windows_sys::Win32::UI::WindowsAndMessaging::{SystemParametersInfoW, SPI_GETCLIENTAREAANIMATION};
    let mut on: i32 = 1;
    unsafe { SystemParametersInfoW(SPI_GETCLIENTAREAANIMATION, 0, &mut on as *mut i32 as *mut _, 0); }
    on != 0
}

/// yyyyMMdd_HHmmss in local time
pub fn timestamp() -> String {
    let mut t: SYSTEMTIME = unsafe { std::mem::zeroed() };
    unsafe { windows_sys::Win32::System::SystemInformation::GetLocalTime(&mut t) };
    format!("{:04}{:02}{:02}_{:02}{:02}{:02}", t.wYear, t.wMonth, t.wDay, t.wHour, t.wMinute, t.wSecond)
}

fn main() {
    std::panic::set_hook(Box::new(|info| {
        let p = std::env::temp_dir().join("InkPop_crash.txt");
        let _ = std::fs::write(p, format!("{}\n{}", info, std::backtrace::Backtrace::force_capture()));
    }));
    unsafe extern "system" fn seh(info: *const windows_sys::Win32::System::Diagnostics::Debug::EXCEPTION_POINTERS) -> i32 {
        let rec = &*(*info).ExceptionRecord;
        let p = std::env::temp_dir().join("InkPop_crash.txt");
        let _ = std::fs::write(p, format!("exception {:#x} at {:?}
{}", rec.ExceptionCode, rec.ExceptionAddress, std::backtrace::Backtrace::force_capture()));
        0
    }
    unsafe { windows_sys::Win32::System::Diagnostics::Debug::SetUnhandledExceptionFilter(Some(seh)); }
    let args: Vec<String> = std::env::args().collect();
    if args.len() >= 3 && args[1] == "--export-icon" {
        gdip::startup();
        let _ = icons::export_ico(&args[2]);
        return;
    }
    if args.len() >= 3 && args[1] == "--render-settings" {
        unsafe { SetProcessDpiAwarenessContext(DPI_AWARENESS_CONTEXT_PER_MONITOR_AWARE_V2); }
        gdip::startup();
        let s = Box::new(Settings::load());
        lang::set(&s.lang);
        unsafe { SETTINGS = Box::into_raw(s); }
        settings_ui::render_to_png(&args[2]);
        return;
    }
    if args.len() >= 3 && args[1] == "--render-ui-text" {
        // test aid: interface text (GDI+) in the brand font, regular and bold, next to the old Segoe UI
        gdip::startup();
        let b = gdip::Bitmap::new(560, 220, gdip::FMT_ARGB32);
        {
            let g = gdip::Graphics::from_image(&b);
            g.fill_rect_i(&gdip::Brush::solid(gdip::rgb(28, 29, 35)), util::r(0, 0, 560, 220));
            g.text_hint(5);
            let w = gdip::Brush::solid(gdip::WHITE);
            let rows = [("Quicksand", gdip::STYLE_BOLD, 22.0, "Copiato negli appunti"),
                        ("Quicksand Medium", gdip::STYLE_REGULAR, 15.0, "Premi Win+Shift+D per disegnare sullo schermo"),
                        ("Segoe UI", gdip::STYLE_BOLD, 22.0, "Copiato negli appunti"),
                        ("Segoe UI", gdip::STYLE_REGULAR, 15.0, "Premi Win+Shift+D per disegnare sullo schermo")];
            for (i, (fam, st, px, txt)) in rows.iter().enumerate() {
                let f = gdip::Font::new(&gdip::FontFamily::new(fam), *px, *st, gdip::UNIT_PIXEL);
                g.string(&util::utf16(txt), &f, &w, 20.0, 18.0 + i as f32 * 48.0);
            }
        }
        let _ = b.save_png(&args[2]);
        return;
    }
    if args.len() >= 3 && args[1] == "--render-logo" {
        // test aid: the logo as the app draws it, to compare with logo/dist
        gdip::startup();
        let b = gdip::Bitmap::new(900, 360, gdip::FMT_ARGB32);
        {
            let g = gdip::Graphics::from_image(&b);
            g.fill_rect_i(&gdip::Brush::solid(gdip::WHITE), util::r(0, 0, 450, 360));
            g.fill_rect_i(&gdip::Brush::solid(gdip::rgb(28, 29, 35)), util::r(450, 0, 450, 360));
            logo::lockup(&g, 20.0, 20.0, 96.0, gdip::BLACK);
            logo::lockup(&g, 470.0, 20.0, 96.0, gdip::WHITE);
            logo::lockup(&g, 20.0, 140.0, 26.0, gdip::BLACK);
            logo::lockup(&g, 470.0, 140.0, 26.0, gdip::WHITE);
            let mut x = 20.0;
            for sz in [16.0f32, 24.0, 32.0, 64.0, 128.0] {
                let st = g.save();
                g.translate(x, 200.0);
                logo::app_icon(&g, sz);
                g.restore(st);
                logo::symbol(&g, x + 450.0, 200.0, sz, gdip::WHITE);
                x += sz + 16.0;
            }
        }
        let _ = b.save_png(&args[2]);
        return;
    }
    if args.len() >= 3 && args[1] == "--render-glass" {
        // test aid: glass panels (dark and light theme) over a busy, colorful background
        gdip::startup();
        let (w, h) = (900, 420);
        let bgb = gdip::Bitmap::new(w, h, gdip::FMT_PARGB32);
        {
            let g = gdip::Graphics::from_image(&bgb);
            g.fill_rect_i(&gdip::Brush::linear(gdip::pf(0.0, 0.0), gdip::pf(900.0, 0.0), 0xFF1E3A8A, 0xFFF97316), util::r(0, 0, w, h / 2));
            g.fill_rect_i(&gdip::Brush::linear(gdip::pf(0.0, 0.0), gdip::pf(900.0, 0.0), 0xFFF8FAFC, 0xFF22C55E), util::r(0, h / 2, w, h / 2));
            let fam = gdip::FontFamily::new("Segoe UI");
            let f = gdip::Font::new(&fam, 22.0, gdip::STYLE_BOLD, gdip::UNIT_PIXEL);
            for i in 0..8 {
                let y = 10.0 + i as f32 * 52.0;
                g.string(&util::utf16("Testo dietro il vetro · InkPop glass 0123456789"), &f, &gdip::Brush::solid(if i < 4 { gdip::WHITE } else { 0xFF111111 }), 20.0, y);
            }
            g.fill_ellipse_i(&gdip::Brush::solid(0xFFEF4444), util::r(600, 40, 120, 120));
            g.fill_ellipse_i(&gdip::Brush::solid(0xFFFACC15), util::r(150, 250, 120, 120));
        }
        let out = gdip::Bitmap::new(w, h, gdip::FMT_ARGB32);
        {
            let g = gdip::Graphics::from_image(&out);
            g.image_rect(&bgb, util::r(0, 0, w, h));
            g.smoothing(gdip::SMOOTH_AA);
            let ui = gdip::FontFamily::new(lang::brand_font());
            let tf = gdip::Font::new(&ui, 15.0, gdip::STYLE_REGULAR, gdip::UNIT_PIXEL);
            for (k, rect) in [util::r(60, 120, 560, 48), util::r(250, 160, 560, 48), util::r(60, 330, 560, 48), util::r(250, 280, 560, 48)].into_iter().enumerate() {
                let th = settings::Theme::get((k % 2) as i32, 0);
                let area = rect.inflate(40, 40).intersect(&util::r(0, 0, w, h));
                let src = bgb.clone_area(area, gdip::FMT_PARGB32);
                let b = glass::blurred(&src, area, rect);
                glass::panel(&g, rect, 18.0, Some(&b), th.bar);
                let names = ["pointer", "pen", "marker", "arrow", "shapes", "text", "censor", "undo", "snip", "more", "collapse", "close"];
                for (i, n) in names.iter().enumerate() {
                    let x = rect.x as f32 + 30.0 + i as f32 * 38.0;
                    icons::draw(&g, n, gdip::RectF { x, y: rect.y as f32 + 14.0, w: 20.0, h: 20.0 }, th.fg, 1.9);
                }
                let _ = &tf;
            }
        }
        let _ = out.save_png(&args[2]);
        return;
    }
    if args.len() >= 3 && args[1] == "--export-web" {
        // website assets: every toolbar icon (white and ink, 48 px) and every sticker (128 px), transparent PNGs
        gdip::startup();
        let dir = std::path::Path::new(&args[2]);
        let _ = std::fs::create_dir_all(dir);
        let names = ["pointer", "pen", "marker", "arrow", "line", "rect", "ellipse", "shapes", "text", "censor", "sticker",
            "undo", "redo", "snip", "more", "collapse", "close", "trash", "board", "copy", "save", "settings", "live", "static", "rotate", "help", "grip"];
        for (suffix, color) in [("w", gdip::WHITE), ("k", 0xFF1C1C22u32)] {
            for n in names {
                let b = gdip::Bitmap::new(48, 48, gdip::FMT_ARGB32);
                {
                    let g = gdip::Graphics::from_image(&b);
                    g.smoothing(gdip::SMOOTH_AA);
                    icons::draw(&g, n, gdip::RectF { x: 4.0, y: 4.0, w: 40.0, h: 40.0 }, color, icons::stroke_for(40.0));
                }
                let _ = b.save_png(&dir.join(format!("ic-{}-{}.png", n, suffix)).display().to_string());
            }
        }
        let fam = gdip::FontFamily::new(lang::ui_font());
        for k in 0..stickers::COUNT {
            let b = gdip::Bitmap::new(128, 128, gdip::FMT_ARGB32);
            {
                let g = gdip::Graphics::from_image(&b);
                stickers::draw(&g, k, 64.0, 64.0, 104.0, 0xFF3B82F6, 1, 1.0, &fam);
            }
            let _ = b.save_png(&dir.join(format!("st-{}.png", k)).display().to_string());
        }
        for n in 1..=3u32 {
            let b = gdip::Bitmap::new(128, 128, gdip::FMT_ARGB32);
            {
                let g = gdip::Graphics::from_image(&b);
                stickers::draw(&g, stickers::NUMBER, 64.0, 64.0, 104.0, 0xFF3B82F6, n, 1.0, &fam);
            }
            let _ = b.save_png(&dir.join(format!("st-num-{}.png", n)).display().to_string());
        }
        return;
    }
    if args.len() >= 3 && args[1] == "--render-stickers" {
        // test aid: all stickers, small and large, on a light and a dark background
        gdip::startup();
        let b = gdip::Bitmap::new(780, 370, gdip::FMT_ARGB32);
        {
            let g = gdip::Graphics::from_image(&b);
            g.fill_rect_i(&gdip::Brush::solid(gdip::rgb(235, 236, 240)), util::r(0, 0, 780, 150));
            g.fill_rect_i(&gdip::Brush::solid(gdip::rgb(30, 31, 38)), util::r(0, 150, 780, 220));
            let fam = gdip::FontFamily::new(lang::ui_font());
            for k in 0..stickers::COUNT {
                let x = 40.0 + k as f32 * 76.0;
                stickers::draw(&g, k, x, 45.0, 38.0, 0xFF3B82F6, 3, 1.0, &fam);
                stickers::draw(&g, k, x, 110.0, 30.0, 0xFFEF4444, 12, 0.55, &fam);
                stickers::draw(&g, k, x, 225.0, 62.0, 0xFFFACC15, 7, 1.0, &fam);
            }
            for n in 1..=12u32 {
                stickers::draw(&g, stickers::NUMBER, 30.0 + (n - 1) as f32 * 60.0, 330.0, 48.0, 0xFF3B82F6, n, 1.0, &fam);
            }
        }
        let _ = b.save_png(&args[2]);
        return;
    }
    if args.len() >= 3 && args[1] == "--check-update" {
        let _ = std::fs::write(&args[2], update::describe_check());
        return;
    }
    if args.len() >= 3 && args[1] == "--check-lang" {
        let _ = std::fs::write(&args[2], lang::check());
        return;
    }

    let updated = args.iter().any(|a| a == "--updated");
    unsafe {
        // after an update the old process may still be closing: wait for it (up to ~10 s)
        let mut tries = if updated { 40 } else { 0 };
        loop {
            let m = CreateMutexW(null_mut(), 1, wide("Local\\InkPop_SingleInstance").as_ptr());
            if GetLastError() != ERROR_ALREADY_EXISTS { break; }
            if tries == 0 { return; }
            tries -= 1;
            if !m.is_null() { windows_sys::Win32::Foundation::CloseHandle(m); }
            std::thread::sleep(std::time::Duration::from_millis(250));
        }
        if SetProcessDpiAwarenessContext(DPI_AWARENESS_CONTEXT_PER_MONITOR_AWARE_V2) == 0 {
            SetProcessDPIAware();
        }
    }
    gdip::startup();
    let s = Box::new(Settings::load());
    lang::set(&s.lang);
    unsafe { SETTINGS = Box::into_raw(s); }
    update::cleanup();
    tray::init(updated);

    unsafe {
        let mut msg: MSG = std::mem::zeroed();
        while GetMessageW(&mut msg, null_mut(), 0, 0) > 0 {
            if overlay::pre_translate(&msg) { continue; }
            TranslateMessage(&msg);
            DispatchMessageW(&msg);
        }
    }
}
