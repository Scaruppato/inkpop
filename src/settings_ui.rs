// Settings window, Windows 11 style on glass: the window behind, blurred and tinted with the theme,
// translucent cards with one setting per row, segmented choices, a switch, round color swatches,
// the logo lockup at the top and a title bar in the toolbar's own colors.
// Shapes are painted with GDI+ (antialiased), text with GDI (ClearType). The language list and
// the shortcut box are real Windows controls, painted to match.
use crate::gdip::{self, round_r, Brush, Graphics, Pen};
use crate::lang::{self, f, t};
use crate::settings::{self, blend, hotkey_text, lum, mods_text, Theme, MOD_ALT, MOD_CONTROL, MOD_SHIFT, MOD_WIN, VK_D};
use crate::util::{wide, R};
use std::ptr::null_mut;
use windows_sys::Win32::Foundation::*;
use windows_sys::Win32::Graphics::Dwm::DwmSetWindowAttribute;
use windows_sys::Win32::Graphics::Gdi::*;
use windows_sys::Win32::UI::Controls::Dialogs::*;
use windows_sys::Win32::UI::Controls::*;
use windows_sys::Win32::UI::HiDpi::*;
use windows_sys::Win32::UI::Input::KeyboardAndMouse::*;
use windows_sys::Win32::UI::WindowsAndMessaging::*;

const PRESETS: [u32; 8] = [0xFF312E81, 0xFF0F766E, 0xFF6B21A8, 0xFF9F1239, 0xFF111827, 0xFF475569, 0xFFF5ECD7, 0xFFCFE8FC];
/// client width at 96 dpi
const W96: i32 = 560;

#[derive(Clone, Copy, PartialEq, Eq, Debug)]
enum Item { Theme(i32), Censor(bool), Startup, Updates, Swatch(usize), Default, More, Save, Cancel }

/// a label drawn at `r` (font: 0 normal, 1 row label, 2 title, 3 small)
struct Text { s: String, r: R, font: u8, muted: bool, center: bool }

struct Ui {
    hwnd: HWND,
    combo: HWND,
    edit: HWND,
    dpi: u32,
    fonts: [HFONT; 4],
    field_brush: HBRUSH,
    new_mods: u32,
    new_key: u32,
    custom: u32,
    theme: i32,
    solid: bool,
    startup: bool,
    updates: bool,
    hint: String,
    edit_text: String,
    cards: Vec<R>,
    rules: Vec<(i32, i32, i32)>,
    texts: Vec<Text>,
    items: Vec<(Item, R, String)>,
    seg_groups: Vec<R>,
    edit_field: R,
    combo_rect: R,
    hint_rect: R,
    icon_rect: R,
    /// the startup row (the whole row toggles the switch)
    startup_row: R,
    updates_row: R,
    /// blurred screen behind the window and when it was taken
    backdrop: Option<gdip::Bitmap>,
    backdrop_at: Option<std::time::Instant>,
    backdrop_lum: i32,
    client: (i32, i32),
    hover: Option<Item>,
    done: bool,
    edit_proc: isize,
    combo_proc: isize,
}

static mut UI: *mut Ui = null_mut();
fn ui() -> Option<&'static mut Ui> { unsafe { if UI.is_null() { None } else { Some(&mut *UI) } } }

fn cref(c: u32) -> COLORREF { ((c >> 16) & 0xFF) | (c & 0xFF00) | ((c & 0xFF) << 16) }
fn rect(r: R) -> RECT { RECT { left: r.x, top: r.y, right: r.right(), bottom: r.bottom() } }
fn key_down(vk: u16) -> bool { unsafe { GetKeyState(vk as i32) < 0 } }

impl Ui {
    fn s(&self, v: i32) -> i32 { (v as i64 * self.dpi as i64 / 96) as i32 }
    fn th(&self) -> Theme { Theme::get(self.theme, self.custom) }
    fn field(&self) -> u32 { let th = self.th(); blend(th.bar, th.fg, 0.07) }

    /// rectangle in 96-dpi units -> pixels, mirrored for right-to-left languages
    fn sr(&self, x: i32, y: i32, w: i32, h: i32) -> R {
        let r = R { x: self.s(x), y: self.s(y), w: self.s(w), h: self.s(h) };
        if lang::rtl() { R { x: self.s(W96) - r.x - r.w, ..r } } else { r }
    }

    fn make_fonts(&mut self) {
        unsafe {
            for f in self.fonts { if !f.is_null() { DeleteObject(f); } }
            let (face, face_bold) = (wide(lang::brand_font()), wide(lang::brand_font_bold()));
            let brand = lang::brand_font() != lang::ui_font();
            let mk = |pt: f32, weight: i32| {
                let h = -((pt * self.dpi as f32 / 72.0).round() as i32);
                // the bundled brand font has Medium (as regular) and Bold only
                let (f, w) = if brand && weight > 400 { (&face_bold, 700) } else if brand { (&face, 400) } else { (&face, weight) };
                CreateFontW(h, 0, 0, 0, w, 0, 0, 0, DEFAULT_CHARSET as u32, 0, 0, CLEARTYPE_QUALITY as u32, 0, f.as_ptr())
            };
            self.fonts = [mk(10.0, 400), mk(10.5, 600), mk(15.0, 700), mk(10.0, 400)];
        }
    }

    fn text_width(&self, s: &str, font: usize) -> i32 {
        unsafe {
            let dc = GetDC(self.hwnd);
            let old = SelectObject(dc, self.fonts[font]);
            let w = wide(s);
            let mut sz = SIZE { cx: 0, cy: 0 };
            GetTextExtentPoint32W(dc, w.as_ptr(), (w.len() - 1) as i32, &mut sz);
            SelectObject(dc, old);
            ReleaseDC(self.hwnd, dc);
            sz.cx
        }
    }

    fn label(&mut self, s: String, x: i32, y: i32, w: i32, h: i32, font: u8, muted: bool) {
        let r = self.sr(x, y, w, h);
        self.texts.push(Text { s, r, font, muted, center: false });
    }

    /// segmented control, right-aligned so it ends at x_right (96-dpi units)
    fn segments(&mut self, x_right: i32, y: i32, opts: &[(Item, String)]) {
        let pad = 28;
        let widths: Vec<i32> = opts.iter().map(|(_, s)| (self.text_width(s, 0) * 96 / self.dpi as i32) + pad).collect();
        let total: i32 = widths.iter().sum::<i32>() + 8;
        let mut x = x_right - total + 4;
        self.seg_groups.push(self.sr(x_right - total, y, total, 40));
        for ((it, s), w) in opts.iter().zip(widths) {
            let r = self.sr(x, y + 4, w, 32);
            self.items.push((*it, r, s.clone()));
            x += w;
        }
    }

    fn layout(&mut self) {
        self.cards.clear();
        self.rules.clear();
        self.texts.clear();
        self.items.clear();
        self.seg_groups.clear();
        let (cx, cw, gap) = (20, 520, 12);
        let right = cx + cw - 18;

        // header
        self.icon_rect = self.sr(24, 20, 102, 26);
        self.label(t("sTitle"), 24, 52, 300, 20, 3, true);
        let mut y = 86;

        // card 1: language, start with Windows
        let c1 = y;
        self.label(t("sLanguage"), cx + 18, y, 260, 56, 1, false);
        self.combo_rect = self.sr(right - 230, y + 11, 230, 34);
        self.rules.push((y + 56, cx + 18, cx + cw - 18));
        y += 56;
        self.label(f("sStartupCheck", &[settings::APP_NAME]), cx + 18, y, 400, 56, 1, false);
        let tog = self.sr(right - 44, y + 17, 44, 22);
        self.startup_row = self.sr(cx, y, cw, 56);
        self.items.push((Item::Startup, tog, String::new()));
        self.rules.push((y + 56, cx + 18, cx + cw - 18));
        y += 56;
        self.label(t("sUpdates"), cx + 18, y, 400, 56, 1, false);
        let tog = self.sr(right - 44, y + 17, 44, 22);
        self.updates_row = self.sr(cx, y, cw, 56);
        self.items.push((Item::Updates, tog, String::new()));
        y += 56;
        self.cards.push(self.sr(cx, c1, cw, y - c1));
        y += gap;

        // card 2: shortcut
        let c2 = y;
        self.label(f("sShortcut", &[settings::APP_NAME]), cx + 18, y + 12, 460, 24, 1, false);
        self.edit_field = self.sr(cx + 18, y + 42, 300, 36);
        let dflt = t("sDefault");
        let def = self.sr(cx + 18 + 310, y + 42, cw - 36 - 310, 36);
        self.items.push((Item::Default, def, dflt));
        self.hint_rect = self.sr(cx + 18, y + 84, cw - 36, 36);
        y += 128;
        self.cards.push(self.sr(cx, c2, cw, y - c2));
        y += gap;

        // card 3: toolbar theme + colors
        let c3 = y;
        self.label(t("sTheme"), cx + 18, y, 180, 56, 1, false);
        self.segments(right, y + 8, &[(Item::Theme(0), t("sDark")), (Item::Theme(1), t("sLight")), (Item::Theme(2), t("sCustom"))]);
        self.rules.push((y + 56, cx + 18, cx + cw - 18));
        y += 56;
        for i in 0..PRESETS.len() {
            let r = self.sr(cx + 18 + i as i32 * 40, y + 12, 32, 32);
            self.items.push((Item::Swatch(i), r, String::new()));
        }
        let more = t("sMore");
        let mw = (self.text_width(&more, 0) * 96 / self.dpi as i32 + 32).max(90);
        let r = self.sr(right - mw, y + 12, mw, 32);
        self.items.push((Item::More, r, more));
        y += 56;
        self.cards.push(self.sr(cx, c3, cw, y - c3));
        y += gap;

        // card 4: censor style
        let c4 = y;
        self.label(t("sCensor"), cx + 18, y, 200, 56, 1, false);
        self.segments(right, y + 8, &[(Item::Censor(false), t("sPixel")), (Item::Censor(true), t("sSolid"))]);
        y += 56;
        self.cards.push(self.sr(cx, c4, cw, y - c4));
        y += 22;

        // footer
        let (save, cancel) = (t("sSave"), t("sCancel"));
        let bw = |me: &Ui, s: &str| (me.text_width(s, 1) * 96 / me.dpi as i32 + 40).max(110);
        let (ws, wc) = (bw(self, &save), bw(self, &cancel));
        // version, quiet, bottom left
        self.label(format!("{} {}", settings::APP_NAME, crate::version()), cx + 4, y, 180, 38, 3, true);
        let r = self.sr(cx + cw - ws, y, ws, 38);
        self.items.push((Item::Save, r, save));
        let r = self.sr(cx + cw - ws - 10 - wc, y, wc, 38);
        self.items.push((Item::Cancel, r, cancel));
        y += 38 + 22;
        self.client = (self.s(W96), self.s(y));

        unsafe {
            let cr = self.combo_rect;
            SetWindowPos(self.combo, null_mut(), cr.x, cr.y, cr.w, self.s(320), SWP_NOZORDER | SWP_NOACTIVATE);
            SendMessageW(self.combo, CB_SETITEMHEIGHT, usize::MAX, (cr.h - self.s(6)) as LPARAM);
            SendMessageW(self.combo, CB_SETITEMHEIGHT, 0, self.s(28) as LPARAM);
            SendMessageW(self.combo, WM_SETFONT, self.fonts[0] as WPARAM, 1);
            let ef = self.edit_field;
            let fh = self.s(20);
            SetWindowPos(self.edit, null_mut(), ef.x + self.s(12), ef.y + (ef.h - fh) / 2, ef.w - self.s(24), fh, SWP_NOZORDER | SWP_NOACTIVATE);
            SendMessageW(self.edit, WM_SETFONT, self.fonts[1] as WPARAM, 1);
        }
    }

    /// takes the screen behind the client area (this window left out) and blurs it
    fn capture_backdrop(&mut self) {
        unsafe {
            let mut rc: RECT = std::mem::zeroed();
            GetClientRect(self.hwnd, &mut rc);
            let mut p = POINT { x: 0, y: 0 };
            ClientToScreen(self.hwnd, &mut p);
            let target = R { x: p.x, y: p.y, w: rc.right, h: rc.bottom };
            if target.w < 1 || target.h < 1 { return; }
            let area = target.inflate(self.s(40), self.s(40));
            if let Some(mut buf) = crate::live::capture(area, &[self.hwnd]) {
                let src = gdip::Bitmap::from_scan0(area.w, area.h, area.w * 4, gdip::FMT_RGB32, buf.as_mut_ptr() as *mut u8);
                let b = crate::glass::blurred(&src, area, target);
                self.backdrop_lum = crate::glass::brightness(&b);
                self.backdrop = Some(b);
            }
            self.backdrop_at = Some(std::time::Instant::now());
            InvalidateRect(self.hwnd, null_mut(), 0);
        }
    }

    fn apply_colors(&mut self) {
        let th = self.th();
        unsafe {
            if !self.field_brush.is_null() { DeleteObject(self.field_brush); }
            self.field_brush = CreateSolidBrush(cref(self.field()));
            // title bar in the same colors (Windows 11; ignored elsewhere)
            let dark: i32 = (lum(th.bar) < 140) as i32;
            DwmSetWindowAttribute(self.hwnd, 20, &dark as *const i32 as *const _, 4);
            let cap = cref(th.bar);
            let txt = cref(th.fg);
            DwmSetWindowAttribute(self.hwnd, 35, &cap as *const u32 as *const _, 4);
            DwmSetWindowAttribute(self.hwnd, 36, &txt as *const u32 as *const _, 4);
            DwmSetWindowAttribute(self.hwnd, 34, &cap as *const u32 as *const _, 4);
            InvalidateRect(self.hwnd, null_mut(), 0);
            InvalidateRect(self.combo, null_mut(), 1);
            InvalidateRect(self.edit, null_mut(), 1);
        }
    }

    fn set_edit_text(&mut self, s: String) {
        self.edit_text = s;
        unsafe { SetWindowTextW(self.edit, wide(&self.edit_text).as_ptr()); }
    }

    fn set_hint(&mut self, s: String) {
        self.hint = s;
        let r = rect(self.hint_rect);
        unsafe { InvalidateRect(self.hwnd, &r, 0); }
    }

    fn checked(&self, it: Item) -> bool {
        match it {
            Item::Theme(i) => self.theme == i,
            Item::Censor(s) => self.solid == s,
            Item::Startup => self.startup,
            Item::Updates => self.updates,
            Item::Swatch(i) => self.theme == 2 && (PRESETS[i] & 0xFFFFFF) == (self.custom & 0xFFFFFF),
            _ => false,
        }
    }

    fn paint(&self, hdc: HDC) {
        let th = self.th();
        let (cw, ch) = self.client;
        let dark = lum(th.bar) < 140;
        let card_bg = if dark { gdip::with_alpha(18, gdip::WHITE) } else { gdip::with_alpha(150, gdip::WHITE) };
        let card_line = if dark { gdip::with_alpha(34, gdip::WHITE) } else { gdip::with_alpha(26, gdip::BLACK) };
        let soft = gdip::with_alpha(if dark { 22 } else { 16 }, th.fg);
        unsafe {
            let mdc = CreateCompatibleDC(hdc);
            let bmp = CreateCompatibleBitmap(hdc, cw, ch);
            let oldb = SelectObject(mdc, bmp);
            {
                // ---- shapes (GDI+, antialiased)
                let g = Graphics::from_hdc(mdc as _);
                g.smoothing(gdip::SMOOTH_AA);
                g.pixel_offset(gdip::POM_HIGHQ);
                match &self.backdrop {
                    Some(b) => {
                        g.image_rect(b, R { x: 0, y: 0, w: cw, h: ch });
                        let tint = crate::glass::tint_for(th.bar, self.backdrop_lum, true);
                        g.fill_rect_i(&Brush::solid(gdip::with_alpha(tint, th.bar)), R { x: 0, y: 0, w: cw, h: ch });
                    }
                    None => g.clear(th.bar),
                }
                let ir = self.icon_rect;
                crate::logo::lockup(&g, ir.x as f32, ir.y as f32, ir.h as f32, crate::logo::color_on(th.bar));
                let rad = self.s(10) as f32;
                for c in &self.cards {
                    let p = round_r(*c, rad);
                    g.fill_path(&Brush::solid(card_bg), &p);
                    g.path(&Pen::new(card_line, 1.0), &p);
                }
                for (y, x0, x1) in &self.rules {
                    let (a, b) = (self.sr(*x0, *y, 0, 0).x, self.sr(*x1, *y, 0, 0).x);
                    let yy = self.s(*y) as f32;
                    g.line(&Pen::new(card_line, 1.0), a.min(b) as f32, yy, a.max(b) as f32, yy);
                }
                for sg in &self.seg_groups { g.fill_path(&Brush::solid(soft), &round_r(*sg, self.s(9) as f32)); }
                // shortcut field
                let focused = GetFocus() == self.edit;
                let ef = round_r(self.edit_field, self.s(8) as f32);
                g.fill_path(&Brush::solid(self.field()), &ef);
                g.path(&Pen::new(if focused { th.accent } else { blend(th.bar, th.fg, 0.18) }, if focused { self.s(2) as f32 } else { 1.0 }), &ef);
                for (it, r, _) in &self.items {
                    let hot = self.hover == Some(*it);
                    let on = self.checked(*it);
                    match it {
                        Item::Theme(_) | Item::Censor(_) => {
                            if on { g.fill_path(&Brush::solid(th.accent), &round_r(*r, self.s(7) as f32)); }
                            else if hot { g.fill_path(&Brush::solid(blend(th.bar, th.fg, 0.14)), &round_r(*r, self.s(7) as f32)); }
                        }
                        Item::Startup | Item::Updates => {
                            let track = if on { th.accent } else { blend(th.bar, th.fg, if hot { 0.32 } else { 0.25 }) };
                            g.fill_path(&Brush::solid(track), &round_r(*r, r.h as f32 / 2.0));
                            let k = r.h - self.s(6);
                            let kx = if on { r.right() - k - self.s(3) } else { r.x + self.s(3) };
                            g.fill_ellipse_i(&Brush::solid(if on { th.accent_fg } else { gdip::WHITE }), R { x: kx, y: r.y + self.s(3), w: k, h: k });
                        }
                        Item::Swatch(i) => {
                            let c = PRESETS[*i];
                            let d = if hot && !on { r.inflate(self.s(1), self.s(1)) } else { *r };
                            g.fill_ellipse_i(&Brush::solid(c), d);
                            g.ellipse_i(&Pen::new(blend(th.bar, th.fg, 0.28), 1.0), d);
                            if on { g.ellipse_i(&Pen::new(th.fg, self.s(2) as f32), r.inflate(self.s(4), self.s(4))); }
                        }
                        Item::Save => {
                            // primary button in the text color: the accent is kept for states only
                            let bg = if hot { blend(th.fg, th.bar, 0.12) } else { th.fg };
                            g.fill_path(&Brush::solid(bg), &round_r(*r, self.s(8) as f32));
                        }
                        Item::Default | Item::More | Item::Cancel => {
                            let p = round_r(*r, self.s(8) as f32);
                            g.fill_path(&Brush::solid(blend(th.bar, th.fg, if hot { 0.13 } else { 0.08 })), &p);
                            g.path(&Pen::new(blend(th.bar, th.fg, 0.16), 1.0), &p);
                        }
                    }
                }
            }
            // ---- text (GDI, ClearType)
            SetBkMode(mdc, TRANSPARENT as i32);
            let rtl = lang::rtl();
            let base = if rtl { DT_RTLREADING | DT_RIGHT } else { 0 };
            let text = |s: &str, r: R, font: HFONT, color: u32, flags: DRAW_TEXT_FORMAT| {
                let old = SelectObject(mdc, font);
                SetTextColor(mdc, cref(color));
                let mut w: Vec<u16> = s.encode_utf16().collect();
                let mut rc = rect(r);
                DrawTextW(mdc, w.as_mut_ptr(), w.len() as i32, &mut rc, flags);
                SelectObject(mdc, old);
            };
            let muted = blend(th.bar, th.fg, 0.62);
            for tx in &self.texts {
                let flags = DT_SINGLELINE | DT_VCENTER | DT_END_ELLIPSIS | if tx.center { DT_CENTER } else { base };
                text(&tx.s, tx.r, self.fonts[tx.font as usize], if tx.muted { muted } else { th.fg }, flags);
            }
            text(&self.hint, self.hint_rect, self.fonts[3], muted, DT_WORDBREAK | base);
            for (it, r, label) in &self.items {
                if label.is_empty() { continue; }
                let on = self.checked(*it);
                let color = match it {
                    Item::Save => th.bar,
                    Item::Theme(_) | Item::Censor(_) if on => th.accent_fg,
                    _ => th.fg,
                };
                let font = if matches!(it, Item::Save | Item::Cancel) { self.fonts[1] } else { self.fonts[0] };
                text(label, *r, font, color, DT_SINGLELINE | DT_VCENTER | DT_CENTER | if rtl { DT_RTLREADING } else { 0 });
            }
            BitBlt(hdc, 0, 0, cw, ch, mdc, 0, 0, SRCCOPY);
            SelectObject(mdc, oldb);
            DeleteObject(bmp);
            DeleteDC(mdc);
        }
    }

    fn hit(&self, x: i32, y: i32) -> Option<Item> {
        if self.startup_row.contains(x, y) { return Some(Item::Startup); }
        if self.updates_row.contains(x, y) { return Some(Item::Updates); }
        self.items.iter().find(|(_, r, _)| r.inflate(self.s(2), self.s(2)).contains(x, y)).map(|(i, _, _)| *i)
    }

    fn click(&mut self, it: Item) {
        match it {
            Item::Theme(i) => { self.theme = i; self.apply_colors(); }
            Item::Censor(s) => { self.solid = s; }
            Item::Startup => { self.startup = !self.startup; }
            Item::Updates => { self.updates = !self.updates; }
            Item::Swatch(i) => { self.custom = PRESETS[i]; self.theme = 2; self.apply_colors(); }
            Item::Default => {
                self.new_mods = MOD_WIN | MOD_SHIFT;
                self.new_key = VK_D;
                self.set_edit_text(hotkey_text(self.new_mods, self.new_key));
                self.set_hint(t("sNewKey"));
            }
            Item::More => self.pick_color(),
            Item::Save => { self.save(); return; }
            Item::Cancel => { self.close(); return; }
        }
        unsafe { InvalidateRect(self.hwnd, null_mut(), 0); }
    }

    fn pick_color(&mut self) {
        static mut CUST: [COLORREF; 16] = [0xFFFFFF; 16];
        unsafe {
            let mut cc: CHOOSECOLORW = std::mem::zeroed();
            cc.lStructSize = std::mem::size_of::<CHOOSECOLORW>() as u32;
            cc.hwndOwner = self.hwnd;
            cc.rgbResult = cref(self.custom);
            cc.lpCustColors = std::ptr::addr_of_mut!(CUST) as *mut COLORREF;
            cc.Flags = CC_FULLOPEN | CC_ANYCOLOR | CC_RGBINIT;
            if ChooseColorW(&mut cc) != 0 {
                let c = cc.rgbResult;
                self.custom = 0xFF000000 | ((c & 0xFF) << 16) | (c & 0xFF00) | ((c >> 16) & 0xFF);
                self.theme = 2;
                self.apply_colors();
            }
        }
    }

    fn save(&mut self) {
        let s = crate::settings();
        if (self.new_mods != crate::tray::active_mods() || self.new_key != crate::tray::active_key()
            || self.new_mods != s.hot_mods || self.new_key != s.hot_key)
            && !crate::tray::try_set_hotkey(self.new_mods, self.new_key) {
            let msg = f("sTaken", &[&hotkey_text(self.new_mods, self.new_key)]);
            unsafe { MessageBoxW(self.hwnd, wide(&msg).as_ptr(), wide(settings::APP_NAME).as_ptr(), MB_OK | MB_ICONWARNING); }
            return;
        }
        let s = crate::settings();
        s.theme = self.theme;
        s.custom = self.custom;
        s.censor_solid = self.solid;
        s.auto_update = self.updates;
        let sel = unsafe { SendMessageW(self.combo, CB_GETCURSEL, 0, 0) };
        s.lang = lang::list_code(sel.max(0) as usize);
        s.save();
        lang::set(&s.lang);
        if self.startup != settings::is_startup() { settings::set_startup(self.startup); }
        self.close();
    }

    fn close(&mut self) {
        self.done = true;
        unsafe { DestroyWindow(self.hwnd); }
    }

    fn hot_key_down(&mut self, vk: u32) {
        let mut m = 0;
        if key_down(VK_CONTROL) { m |= MOD_CONTROL; }
        if key_down(VK_MENU) { m |= MOD_ALT; }
        if key_down(VK_SHIFT) { m |= MOD_SHIFT; }
        if key_down(VK_LWIN) || key_down(VK_RWIN) { m |= MOD_WIN; }
        let vk16 = vk as u16;
        if [VK_SHIFT, VK_CONTROL, VK_MENU, VK_LWIN, VK_RWIN, VK_LSHIFT, VK_RSHIFT, VK_LCONTROL, VK_RCONTROL, VK_LMENU, VK_RMENU].contains(&vk16) {
            self.set_edit_text(mods_text(m) + "…");
            return;
        }
        let fkey = (0x70..=0x87).contains(&vk);
        if m == 0 && !fkey { self.set_hint(t("sNeedMod")); return; }
        self.new_mods = m;
        self.new_key = vk;
        self.set_edit_text(hotkey_text(m, vk));
        self.set_hint(t("sNewKey"));
    }
}

unsafe extern "system" fn edit_proc(h: HWND, m: u32, w: WPARAM, l: LPARAM) -> LRESULT {
    let Some(u) = ui() else { return DefWindowProcW(h, m, w, l) };
    let old = u.edit_proc;
    match m {
        WM_KEYDOWN | WM_SYSKEYDOWN => {
            if w as u16 == VK_ESCAPE { u.close(); return 0; }
            if w as u16 == VK_TAB && !key_down(VK_CONTROL) && !key_down(VK_MENU) { SetFocus(u.combo); return 0; }
            u.hot_key_down(w as u32);
            return 0;
        }
        WM_KEYUP | WM_SYSKEYUP => {
            if u.edit_text.ends_with('…') { let s = hotkey_text(u.new_mods, u.new_key); u.set_edit_text(s); }
            return 0;
        }
        WM_CHAR | WM_SYSCHAR | WM_CONTEXTMENU => return 0,
        WM_SETFOCUS => {
            u.set_hint(t("sPressNow"));
            let r = rect(u.edit_field.inflate(2, 2));
            InvalidateRect(u.hwnd, &r, 0);
        }
        WM_KILLFOCUS => {
            let s = hotkey_text(u.new_mods, u.new_key);
            u.set_edit_text(s);
            let r = rect(u.edit_field.inflate(2, 2));
            InvalidateRect(u.hwnd, &r, 0);
        }
        _ => {}
    }
    CallWindowProcW(std::mem::transmute::<isize, WNDPROC>(old), h, m, w, l)
}

/// the language list's closed field: rounded, with the theme's colors and a chevron
unsafe extern "system" fn combo_proc(h: HWND, m: u32, w: WPARAM, l: LPARAM) -> LRESULT {
    let Some(u) = ui() else { return DefWindowProcW(h, m, w, l) };
    let old = u.combo_proc;
    match m {
        WM_PAINT => {
            let th = u.th();
            let mut ps: PAINTSTRUCT = std::mem::zeroed();
            let dc = BeginPaint(h, &mut ps);
            let mut rc: RECT = std::mem::zeroed();
            GetClientRect(h, &mut rc);
            let r = R::ltrb(rc.left, rc.top, rc.right, rc.bottom);
            let mdc = CreateCompatibleDC(dc);
            let bmp = CreateCompatibleBitmap(dc, r.w, r.h);
            let ob = SelectObject(mdc, bmp);
            {
                let g = Graphics::from_hdc(mdc as _);
                g.smoothing(gdip::SMOOTH_AA);
                g.pixel_offset(gdip::POM_HIGHQ);
                g.clear(blend(th.bar, th.fg, 0.045)); // the card behind
                let focus = GetFocus() == h;
                let p = round_r(R { x: 0, y: 0, w: r.w - 1, h: r.h - 1 }, u.s(8) as f32);
                g.fill_path(&Brush::solid(u.field()), &p);
                g.path(&Pen::new(if focus { th.accent } else { blend(th.bar, th.fg, 0.18) }, if focus { u.s(2) as f32 } else { 1.0 }), &p);
                let cx = if lang::rtl() { u.s(16) } else { r.w - u.s(16) } as f32;
                let cy = r.h as f32 / 2.0;
                let k = u.s(4) as f32;
                g.lines(&Pen::round(th.fg, (1.6 * u.dpi as f32 / 96.0).max(1.4)), &[gdip::pf(cx - k, cy - k / 2.0), gdip::pf(cx, cy + k / 2.0), gdip::pf(cx + k, cy - k / 2.0)]);
            }
            let sel = SendMessageW(h, CB_GETCURSEL, 0, 0);
            if sel >= 0 {
                let name = lang::list_name(sel as usize);
                let mut wn: Vec<u16> = name.encode_utf16().collect();
                let of = SelectObject(mdc, u.fonts[0]);
                SetBkMode(mdc, TRANSPARENT as i32);
                SetTextColor(mdc, cref(th.fg));
                let mut tr = RECT { left: u.s(12), top: 0, right: r.w - u.s(30), bottom: r.h };
                if lang::rtl() { tr = RECT { left: u.s(30), top: 0, right: r.w - u.s(12), bottom: r.h }; }
                let flags = DT_SINGLELINE | DT_VCENTER | DT_END_ELLIPSIS | if lang::rtl() { DT_RIGHT | DT_RTLREADING } else { 0 };
                DrawTextW(mdc, wn.as_mut_ptr(), wn.len() as i32, &mut tr, flags);
                SelectObject(mdc, of);
            }
            BitBlt(dc, 0, 0, r.w, r.h, mdc, 0, 0, SRCCOPY);
            SelectObject(mdc, ob);
            DeleteObject(bmp);
            DeleteDC(mdc);
            EndPaint(h, &ps);
            return 0;
        }
        WM_ERASEBKGND => return 1,
        WM_SETFOCUS | WM_KILLFOCUS => { InvalidateRect(h, null_mut(), 0); }
        WM_KEYDOWN if w as u16 == VK_TAB => { SetFocus(u.edit); return 0; }
        _ => {}
    }
    CallWindowProcW(std::mem::transmute::<isize, WNDPROC>(old), h, m, w, l)
}

unsafe extern "system" fn wndproc(h: HWND, m: u32, w: WPARAM, l: LPARAM) -> LRESULT {
    let Some(u) = ui() else { return DefWindowProcW(h, m, w, l) };
    if u.hwnd != h { return DefWindowProcW(h, m, w, l); }
    let pt = || ((l & 0xFFFF) as i16 as i32, ((l >> 16) & 0xFFFF) as i16 as i32);
    match m {
        WM_PAINT => {
            let mut ps: PAINTSTRUCT = std::mem::zeroed();
            let dc = BeginPaint(h, &mut ps);
            u.paint(dc);
            EndPaint(h, &ps);
            return 0;
        }
        WM_ERASEBKGND => return 1,
        WM_MOUSEMOVE => {
            let (x, y) = pt();
            let hv = u.hit(x, y);
            if hv != u.hover {
                u.hover = hv;
                InvalidateRect(h, null_mut(), 0);
                let mut tme = TRACKMOUSEEVENT { cbSize: std::mem::size_of::<TRACKMOUSEEVENT>() as u32, dwFlags: TME_LEAVE, hwndTrack: h, dwHoverTime: 0 };
                TrackMouseEvent(&mut tme);
            }
            return 0;
        }
        0x02A3 /* WM_MOUSELEAVE */ => { if u.hover.is_some() { u.hover = None; InvalidateRect(h, null_mut(), 0); } return 0; }
        WM_LBUTTONDOWN => {
            SetFocus(h);
            let (x, y) = pt();
            if u.edit_field.contains(x, y) { SetFocus(u.edit); return 0; }
            if let Some(it) = u.hit(x, y) { u.click(it); }
            return 0;
        }
        WM_SETCURSOR => {
            if (l & 0xFFFF) as u32 == HTCLIENT {
                let hand = u.hover.is_some();
                SetCursor(LoadCursorW(null_mut(), if hand { IDC_HAND } else { IDC_ARROW }));
                return 1;
            }
        }
        WM_KEYDOWN if w as u16 == VK_ESCAPE => { u.close(); return 0; }
        WM_KEYDOWN if w as u16 == VK_RETURN => { u.save(); return 0; }
        WM_CTLCOLORSTATIC | WM_CTLCOLOREDIT => {
            let th = u.th();
            let dc = w as HDC;
            SetTextColor(dc, cref(th.fg));
            SetBkColor(dc, cref(u.field()));
            return u.field_brush as LRESULT;
        }
        WM_CTLCOLORLISTBOX => {
            SetBkColor(w as HDC, cref(u.field()));
            return u.field_brush as LRESULT;
        }
        WM_MEASUREITEM => {
            let mi = &mut *(l as *mut MEASUREITEMSTRUCT);
            mi.itemHeight = u.s(28) as u32;
            return 1;
        }
        WM_DRAWITEM => {
            let di = &*(l as *const DRAWITEMSTRUCT);
            let th = u.th();
            let sel = di.itemState & ODS_SELECTED != 0 && di.itemState & ODS_COMBOBOXEDIT == 0;
            let b = CreateSolidBrush(cref(if sel { th.accent } else { u.field() }));
            FillRect(di.hDC, &di.rcItem, b);
            DeleteObject(b);
            if di.itemID != u32::MAX {
                let name = lang::list_name(di.itemID as usize);
                let mut wn: Vec<u16> = name.encode_utf16().collect();
                let old = SelectObject(di.hDC, u.fonts[0]);
                SetBkMode(di.hDC, TRANSPARENT as i32);
                SetTextColor(di.hDC, cref(if sel { th.accent_fg } else { th.fg }));
                let mut tr = di.rcItem;
                tr.left += u.s(12);
                tr.right -= u.s(12);
                DrawTextW(di.hDC, wn.as_mut_ptr(), wn.len() as i32, &mut tr, DT_SINGLELINE | DT_VCENTER | if lang::rtl() { DT_RIGHT | DT_RTLREADING } else { 0 });
                SelectObject(di.hDC, old);
            }
            return 1;
        }
        WM_COMMAND => {
            if l as HWND == u.combo && ((w >> 16) & 0xFFFF) as u32 == CBN_SELCHANGE { InvalidateRect(u.combo, null_mut(), 0); }
            return 0;
        }
        WM_DPICHANGED => {
            u.dpi = ((w >> 16) & 0xFFFF) as u32;
            u.make_fonts();
            u.layout();
            let rc = &*(l as *const RECT);
            let (cw, ch) = u.client;
            let mut wr = RECT { left: 0, top: 0, right: cw, bottom: ch };
            AdjustWindowRectExForDpi(&mut wr, style(), 0, ex_style(), u.dpi);
            SetWindowPos(h, null_mut(), rc.left, rc.top, wr.right - wr.left, wr.bottom - wr.top, SWP_NOZORDER | SWP_NOACTIVATE);
            InvalidateRect(h, null_mut(), 0);
            return 0;
        }
        WM_MOVE => {
            // keep the glass in step while the window is dragged (at most ~25 times a second)
            if u.backdrop_at.map(|t| t.elapsed().as_millis() > 40).unwrap_or(true) { u.capture_backdrop(); }
        }
        WM_EXITSIZEMOVE => { u.capture_backdrop(); return 0; }
        WM_CLOSE => { u.close(); return 0; }
        WM_DESTROY => { u.done = true; return 0; }
        _ => {}
    }
    DefWindowProcW(h, m, w, l)
}

fn style() -> u32 { WS_CAPTION | WS_SYSMENU | WS_CLIPCHILDREN }
fn ex_style() -> u32 { WS_EX_DLGMODALFRAME | WS_EX_TOPMOST }

/// Test aid: paints the settings window into a PNG without showing it (InkPop.exe --render-settings file.png)
pub fn render_to_png(path: &str) {
    PREVIEW.with(|p| p.set(Some(path.to_string())));
    run_modal(null_mut());
}

thread_local! { static PREVIEW: std::cell::Cell<Option<String>> = const { std::cell::Cell::new(None) }; }

/// Shows the settings window and returns when it is closed (like ShowDialog)
pub fn run_modal(owner: HWND) {
    unsafe {
        let inst = crate::hinst();
        let cls = wide("InkPopSettings");
        let mut wc: WNDCLASSW = std::mem::zeroed();
        wc.lpfnWndProc = Some(wndproc);
        wc.hInstance = inst;
        wc.lpszClassName = cls.as_ptr();
        wc.hCursor = LoadCursorW(null_mut(), IDC_ARROW);
        RegisterClassW(&wc);

        // the window opens on the monitor under the mouse
        let mut cp = POINT { x: 0, y: 0 };
        GetCursorPos(&mut cp);
        let hm = MonitorFromPoint(cp, MONITOR_DEFAULTTONEAREST);
        let mut mi: MONITORINFO = std::mem::zeroed();
        mi.cbSize = std::mem::size_of::<MONITORINFO>() as u32;
        GetMonitorInfoW(hm, &mut mi);
        let (mut dx, mut dy) = (96u32, 96u32);
        GetDpiForMonitor(hm, MDT_EFFECTIVE_DPI, &mut dx, &mut dy);

        let st = crate::settings();
        let b = Box::new(Ui {
            hwnd: null_mut(), combo: null_mut(), edit: null_mut(), dpi: dx, fonts: [null_mut(); 4],
            field_brush: null_mut(), new_mods: crate::tray::active_mods(), new_key: crate::tray::active_key(),
            custom: st.custom, theme: st.theme, solid: st.censor_solid, startup: settings::is_startup(), updates: st.auto_update,
            hint: t("sShortcutHint"), edit_text: String::new(), cards: Vec::new(), rules: Vec::new(), texts: Vec::new(),
            items: Vec::new(), seg_groups: Vec::new(), edit_field: R::default(), combo_rect: R::default(),
            hint_rect: R::default(), icon_rect: R::default(), startup_row: R::default(), updates_row: R::default(), backdrop: None, backdrop_at: None, backdrop_lum: 128, client: (0, 0), hover: None, done: false, edit_proc: 0, combo_proc: 0,
        });
        UI = Box::into_raw(b);
        let u = &mut *UI;

        let title = wide(&format!("{} - {}", settings::APP_NAME, t("sTitle")));
        let h = CreateWindowExW(ex_style(), cls.as_ptr(), title.as_ptr(), style(), 0, 0, 100, 100, owner, null_mut(), inst, null_mut());
        u.hwnd = h;
        let icon = crate::tray::app_icon();
        SendMessageW(h, WM_SETICON, ICON_SMALL as WPARAM, icon as LPARAM);
        SendMessageW(h, WM_SETICON, ICON_BIG as WPARAM, icon as LPARAM);
        u.dpi = GetDpiForWindow(h).max(96);
        u.make_fonts();

        let cb = wide("COMBOBOX");
        u.combo = CreateWindowExW(0, cb.as_ptr(), null_mut(),
            WS_CHILD | WS_VISIBLE | WS_TABSTOP | WS_VSCROLL | (CBS_DROPDOWNLIST | CBS_OWNERDRAWFIXED | CBS_HASSTRINGS) as u32,
            0, 0, 10, 10, h, null_mut(), inst, null_mut());
        for i in 0..=lang::NAMES.len() { SendMessageW(u.combo, CB_ADDSTRING, 0, wide(&lang::list_name(i)).as_ptr() as LPARAM); }
        let cur = lang::list_index(&st.lang);
        SendMessageW(u.combo, CB_SETCURSEL, cur, 0);
        let ed = wide("EDIT");
        u.edit = CreateWindowExW(0, ed.as_ptr(), null_mut(), WS_CHILD | WS_VISIBLE | WS_TABSTOP | (ES_READONLY | ES_AUTOHSCROLL) as u32,
            0, 0, 10, 10, h, null_mut(), inst, null_mut());
        u.edit_proc = SetWindowLongPtrW(u.edit, GWLP_WNDPROC, edit_proc as *const () as usize as isize);
        u.combo_proc = SetWindowLongPtrW(u.combo, GWLP_WNDPROC, combo_proc as *const () as usize as isize);
        let s = hotkey_text(u.new_mods, u.new_key);
        u.set_edit_text(s);

        u.layout();
        u.apply_colors();
        let (cw, ch) = u.client;
        let mut wr = RECT { left: 0, top: 0, right: cw, bottom: ch };
        AdjustWindowRectExForDpi(&mut wr, style(), 0, ex_style(), u.dpi);
        let (ww, wh) = (wr.right - wr.left, wr.bottom - wr.top);
        let wa = mi.rcWork;
        let x = wa.left + ((wa.right - wa.left) - ww) / 2;
        let y = wa.top + ((wa.bottom - wa.top) - wh) / 2;
        SetWindowPos(h, HWND_TOPMOST, x, y, ww, wh, SWP_NOACTIVATE);

        if let Some(path) = PREVIEW.with(|p| p.take()) {
            let sdc = GetDC(null_mut());
            let mdc = CreateCompatibleDC(sdc);
            let bmp = CreateCompatibleBitmap(sdc, cw, ch);
            let ob = SelectObject(mdc, bmp);
            u.capture_backdrop();
            u.paint(mdc);
            SelectObject(mdc, ob);
            let gb = gdip::Bitmap::from_hbitmap(bmp);
            let _ = gb.save_png(&path);
            DeleteObject(bmp);
            DeleteDC(mdc);
            ReleaseDC(null_mut(), sdc);
            u.done = true;
        }
        if !owner.is_null() { EnableWindow(owner, 0); }
        // round field for the language list: its corners show the glass behind
        {
            let cr = u.combo_rect;
            let rad = u.s(16);
            SetWindowRgn(u.combo, CreateRoundRectRgn(0, 0, cr.w + 1, cr.h + 1, rad, rad), 1);
        }
        if !u.done { u.capture_backdrop(); ShowWindow(h, SW_SHOW); }
        SetForegroundWindow(h);
        SetFocus(h);

        let mut msg: MSG = std::mem::zeroed();
        while !(*UI).done {
            let r = GetMessageW(&mut msg, null_mut(), 0, 0);
            if r == 0 { PostQuitMessage(msg.wParam as i32); break; }
            if r < 0 { break; }
            if msg.message == WM_KEYDOWN && msg.wParam as u16 == VK_ESCAPE && msg.hwnd == (*UI).combo
                && SendMessageW((*UI).combo, CB_GETDROPPEDSTATE, 0, 0) == 0 {
                (*UI).close();
                continue;
            }
            TranslateMessage(&msg);
            DispatchMessageW(&msg);
        }
        if !owner.is_null() { EnableWindow(owner, 1); SetForegroundWindow(owner); }
        let u = Box::from_raw(UI);
        UI = null_mut();
        if IsWindow(u.hwnd) != 0 { DestroyWindow(u.hwnd); }
        for f in u.fonts { DeleteObject(f); }
        if !crate::overlay::is_open() { crate::live::release(); }
        DeleteObject(u.field_brush);
    }
}
