// Big, clear confirmation ("Copied to clipboard") with a preview of the image.
// A separate click-through window, so it stays visible after the drawing layer closes.
use crate::gdip::*;
use crate::lang;
use crate::settings::Theme;
use crate::util::{r, utf16, wide, R};
use std::ptr::null_mut;
use std::time::Instant;
use windows_sys::Win32::Foundation::*;
use windows_sys::Win32::Graphics::Gdi::*;
use windows_sys::Win32::UI::WindowsAndMessaging::*;

const T_ANIM: usize = 1;
const FADE_IN: f32 = 160.0;
const HOLD: f32 = 1700.0;
/// exit faster than the entrance
const FADE_OUT: f32 = 110.0;

struct Toast { hwnd: HWND, dc: HDC, hbmp: HBITMAP, old: HGDIOBJ, w: i32, h: i32, x: i32, y: i32, start: Instant, slide: i32, anim: bool }
static mut TOAST: *mut Toast = null_mut();
static mut HWND_: HWND = null_mut();

/// the toast window (to leave it out of screen captures)
pub fn hwnd() -> HWND { unsafe { HWND_ } }

fn ensure_window() -> HWND {
    unsafe {
        if !HWND_.is_null() { return HWND_; }
        let cls = wide("InkPopToast");
        let mut wc: WNDCLASSW = std::mem::zeroed();
        wc.lpfnWndProc = Some(wndproc);
        wc.hInstance = crate::hinst();
        wc.lpszClassName = cls.as_ptr();
        RegisterClassW(&wc);
        HWND_ = CreateWindowExW(WS_EX_LAYERED | WS_EX_TOPMOST | WS_EX_TOOLWINDOW | WS_EX_TRANSPARENT | WS_EX_NOACTIVATE,
            cls.as_ptr(), cls.as_ptr(), WS_POPUP, 0, 0, 1, 1, null_mut(), null_mut(), crate::hinst(), null_mut());
        // never shows up in screen recordings or screenshots
        windows_sys::Win32::UI::WindowsAndMessaging::SetWindowDisplayAffinity(HWND_, 0x11 /* WDA_EXCLUDEFROMCAPTURE */);
        HWND_
    }
}

fn free_current() {
    unsafe {
        if TOAST.is_null() { return; }
        let t = Box::from_raw(TOAST);
        TOAST = null_mut();
        SelectObject(t.dc, t.old);
        DeleteObject(t.hbmp);
        DeleteDC(t.dc);
    }
}

/// Shows the toast next to `near` (what was captured, screen coordinates) or at the bottom of
/// the work area `mon`. `scale` = DPI scale of that monitor.
pub fn show(img: Option<&Bitmap>, title: &str, sub: &str, near: Option<R>, mon: R, scale: f32) {
    let h = ensure_window();
    if h.is_null() { return; }
    free_current();
    let s = |v: f32| (v * scale).round() as i32;
    let th = Theme::current();
    let f_title = Font::new(&FontFamily::new(lang::brand_font_bold()), s(17.0) as f32, STYLE_BOLD, UNIT_PIXEL);
    let f_sub = Font::new(&FontFamily::new(lang::brand_font()), s(13.0) as f32, STYLE_REGULAR, UNIT_PIXEL);
    let (tw, sw) = (utf16(title), utf16(sub));

    // measure
    let probe = Bitmap::new(1, 1, FMT_PARGB32);
    let (tmw, tmh, smw, smh) = {
        let g = Graphics::from_image(&probe);
        g.text_hint(TEXT_AA_GRIDFIT);
        let (a, b) = g.measure(&tw, &f_title);
        let (c, d) = if sw.is_empty() { (0.0, 0.0) } else { g.measure(&sw, &f_sub) };
        (a, b, c, d)
    };
    let pad = s(16.0);
    let shadow = s(14.0);
    let (thumb_w, thumb_h) = match img {
        Some(b) if b.w > 0 && b.h > 0 => {
            let (mw, mh) = (s(200.0) as f32, s(120.0) as f32);
            let k = (mw / b.w as f32).min(mh / b.h as f32).min(1.0);
            (((b.w as f32 * k).round() as i32).max(s(24.0)), ((b.h as f32 * k).round() as i32).max(s(24.0)))
        }
        _ => (0, 0),
    };
    let icon = s(30.0);
    let text_w = tmw.max(smw) as i32;
    let text_h = (tmh + smh) as i32;
    let inner_h = thumb_h.max(icon.max(text_h));
    let card_w = pad + if thumb_w > 0 { thumb_w + s(16.0) } else { 0 } + icon + s(12.0) + text_w + pad;
    let card_h = pad + inner_h + pad;
    let (w, hh) = (card_w + 2 * shadow, card_h + 2 * shadow);

    // under the captured area, or above it, or at the bottom of the screen
    let (x, y) = match near {
        Some(a) if a.w < mon.w * 9 / 10 || a.h < mon.h * 9 / 10 => {
            let x = (a.x + a.w / 2 - w / 2).clamp(mon.x, (mon.right() - w).max(mon.x));
            let below = a.bottom() + s(6.0);
            let y = if below + hh <= mon.bottom() { below } else { (a.y - hh - s(6.0)).max(mon.y) };
            (x, y)
        }
        _ => (mon.x + (mon.w - w) / 2, mon.bottom() - hh - s(28.0)),
    };
    // glass: the screen behind the card (this toast left out), blurred
    let card_abs = r(x + shadow, y + shadow, card_w, card_h);
    let area = card_abs.inflate(s(40.0), s(40.0));
    let backdrop = crate::live::capture(area, &[h]).map(|mut buf| {
        let src = unsafe { Bitmap::from_scan0(area.w, area.h, area.w * 4, FMT_RGB32, buf.as_mut_ptr() as *mut u8) };
        let out = crate::glass::blurred(&src, area, card_abs);
        drop(src);
        drop(buf);
        out
    });
    if !crate::overlay::is_open() { crate::live::release(); }
    unsafe {
        let sdc = GetDC(null_mut());
        let dc = CreateCompatibleDC(sdc);
        let mut bi: BITMAPINFO = std::mem::zeroed();
        bi.bmiHeader.biSize = std::mem::size_of::<BITMAPINFOHEADER>() as u32;
        bi.bmiHeader.biWidth = w;
        bi.bmiHeader.biHeight = -hh;
        bi.bmiHeader.biPlanes = 1;
        bi.bmiHeader.biBitCount = 32;
        let mut bits: *mut core::ffi::c_void = null_mut();
        let hbmp = CreateDIBSection(sdc, &bi, DIB_RGB_COLORS, &mut bits, null_mut(), 0);
        ReleaseDC(null_mut(), sdc);
        let old = SelectObject(dc, hbmp);
        {
            let surf = Bitmap::from_scan0(w, hh, w * 4, FMT_PARGB32, bits as *mut u8);
            let g = Graphics::from_image(&surf);
            g.clear(0);
            g.smoothing(SMOOTH_AA);
            g.text_hint(TEXT_AA_GRIDFIT);
            let card = r(shadow, shadow, card_w, card_h);
            let rad = s(16.0) as f32;
            for i in (1..=4).rev() {
                let k = s(i as f32 * 3.0);
                let sh = card.inflate(k, k).offset(0, s(4.0));
                g.fill_path(&Brush::solid(argb(14, 0, 0, 0)), &round_r(sh, rad + k as f32));
            }
            crate::glass::panel(&g, card, rad, backdrop.as_ref(), th.bar);
            let mut x = card.x + pad;
            if let (Some(b), true) = (img, thumb_w > 0) {
                let tr = r(x, card.y + (card_h - thumb_h) / 2, thumb_w, thumb_h);
                let st = g.save();
                let clip = round_r(tr, s(8.0) as f32);
                g.clip_path(&clip, CLIP_INTERSECT);
                g.interp(INTERP_HQ_BILINEAR);
                g.pixel_offset(POM_HIGHQ);
                g.image_rr(b, tr, r(0, 0, b.w, b.h), None);
                g.restore(st);
                g.path(&Pen::new(with_alpha(70, th.fg), 1.0), &clip);
                x += thumb_w + s(16.0);
            }
            // check mark: a monoline icon in the text color (STYLE-GUIDE.md §5)
            let ir = r(x, card.y + (card_h - icon) / 2, icon, icon);
            let k = icon as f32 / 24.0;
            let (ix, iy) = (ir.x as f32, ir.y as f32);
            g.ellipse(&Pen::new(th.fg, crate::icons::stroke_for(icon as f32) * k), ix + 2.5 * k, iy + 2.5 * k, 19.0 * k, 19.0 * k);
            g.lines(&Pen::round(th.fg, crate::icons::stroke_for(icon as f32) * k), &[pf(ix + 7.5 * k, iy + 12.3 * k), pf(ix + 10.6 * k, iy + 15.4 * k), pf(ix + 16.5 * k, iy + 9.0 * k)]);
            x += icon + s(12.0);
            let ty = card.y + (card_h - text_h) / 2;
            g.string(&tw, &f_title, &Brush::solid(th.fg), x as f32, ty as f32);
            if !sw.is_empty() {
                g.string(&sw, &f_sub, &Brush::solid(with_alpha(190, th.fg)), x as f32, ty as f32 + tmh);
            }
        }
        GdiFlush();
        let anim = crate::animations();
        TOAST = Box::into_raw(Box::new(Toast { hwnd: h, dc, hbmp, old, w, h: hh, x, y, start: Instant::now(), slide: if anim { s(14.0) } else { 0 }, anim }));
        present(if anim { 0 } else { 255 });
        SetWindowPos(h, HWND_TOPMOST, 0, 0, 0, 0, SWP_NOMOVE | SWP_NOSIZE | SWP_NOACTIVATE | SWP_SHOWWINDOW);
        SetTimer(h, T_ANIM, 15, None);
    }
}

unsafe fn present(alpha: u8) {
    if TOAST.is_null() { return; }
    let t = &*TOAST;
    let el = t.start.elapsed().as_secs_f32() * 1000.0;
    let rise = (1.0 - (el / FADE_IN).min(1.0)).powi(2);
    let pt = POINT { x: t.x, y: t.y + (t.slide as f32 * rise) as i32 };
    let sz = SIZE { cx: t.w, cy: t.h };
    let src = POINT { x: 0, y: 0 };
    let bf = BLENDFUNCTION { BlendOp: 0, BlendFlags: 0, SourceConstantAlpha: alpha, AlphaFormat: 1 };
    UpdateLayeredWindow(t.hwnd, null_mut(), &pt, &sz, t.dc, &src, 0, &bf, ULW_ALPHA);
}

unsafe extern "system" fn wndproc(h: HWND, m: u32, w: WPARAM, l: LPARAM) -> LRESULT {
    if m == WM_TIMER && w == T_ANIM {
        if TOAST.is_null() { KillTimer(h, T_ANIM); return 0; }
        let el = (*TOAST).start.elapsed().as_secs_f32() * 1000.0;
        let anim = (*TOAST).anim;
        let a = if !anim { if el < FADE_IN + HOLD { 1.0 } else { 0.0 } }
            else if el < FADE_IN { el / FADE_IN }
            else if el < FADE_IN + HOLD { 1.0 }
            else { 1.0 - (el - FADE_IN - HOLD) / FADE_OUT };
        if a <= 0.0 {
            KillTimer(h, T_ANIM);
            ShowWindow(h, SW_HIDE);
            free_current();
        } else {
            present((a.clamp(0.0, 1.0) * 255.0) as u8);
        }
        return 0;
    }
    if m == WM_NCHITTEST { return HTTRANSPARENT as LRESULT; }
    DefWindowProcW(h, m, w, l)
}
