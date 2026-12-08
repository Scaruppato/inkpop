// The drawing layer: a borderless topmost window over all monitors.
// Frozen mode (as in the C# version): the screen is captured when it opens and you draw on the still image.
// Live mode: the window is transparent, the screen keeps moving under it and censor boxes follow it.
use crate::gdip::*;
use crate::glass;
use crate::icons;
use crate::stickers;
use crate::lang::{self, f, t};
use crate::live;
use crate::settings::{self, lum, Theme};
use crate::util::{r, utf16, wide, R};
use std::ptr::null_mut;
use std::time::Instant;
use windows_sys::Win32::Foundation::*;
use windows_sys::Win32::Graphics::Gdi::*;
use windows_sys::Win32::System::DataExchange::*;
use windows_sys::Win32::UI::HiDpi::*;
use windows_sys::Win32::UI::Input::KeyboardAndMouse::*;
use windows_sys::Win32::UI::WindowsAndMessaging::*;

const PALETTE: [u32; 8] = [
    0xFFEF4444, 0xFFF97316, 0xFFFACC15, 0xFF22C55E, 0xFF3B82F6, 0xFFA855F7, 0xFF111111, 0xFFFFFFFF,
];
const TOOL_KEYS: [&str; 9] = ["pen", "line", "arrow", "rect", "ellipse", "marker", "text", "censor", "sticker"];
const TOOL_LETTERS: [&str; 9] = ["P", "L", "A", "R", "E", "H", "T", "C", "K"];
const WIDTHS: [f32; 5] = [2.0, 4.0, 7.0, 11.0, 16.0];
/// almost transparent background of the live layer: invisible, but still catches the mouse
const LIVE_BG: u32 = 0x0100_0000;

const WM_APP_FLUSH: u32 = WM_APP + 10;
const WM_APP_WHEEL: u32 = WM_APP + 11;
const T_FLASH: usize = 1;
const T_PULSE: usize = 2;
const T_LIVE: usize = 3;
const T_CLOSE: usize = 4;
const T_INTERACT: usize = 5;
const T_SHUTTER: usize = 6;
const SHUTTER_MS: f32 = 320.0;
const T_SLIDE: usize = 7;

#[derive(Clone, Copy, PartialEq, Eq)]
enum PopKind { Style, Shapes, More, Quick, Stickers }

/// what a row or cell of a panel does
#[derive(Clone, Copy, PartialEq, Eq)]
enum Act { Color(usize), Width(usize), Shape(Tool), Tool(Tool), Sticker(usize), Undo, Snip, Static, Board, Redo, Clear, Copy, Save, Vertical, Keys, Settings, Sep }

/// `cell`: an icon button in a grid (quick panel) instead of a menu row
struct PopItem { r: R, act: Act, cell: bool }
struct Pop { kind: PopKind, anchor: usize, r: R, items: Vec<PopItem> }

#[derive(Clone, Copy, PartialEq, Eq, Debug)]
pub enum Tool { Pen = 0, Line, Arrow, Rect, Ellipse, Marker, Text, Censor, Sticker }
const TOOLS: [Tool; 9] = [Tool::Pen, Tool::Line, Tool::Arrow, Tool::Rect, Tool::Ellipse, Tool::Marker, Tool::Text, Tool::Censor, Tool::Sticker];

// remembered between openings
static mut TOOL: Tool = Tool::Arrow;
static mut COLOR_IDX: usize = 0;
/// thickness before DPI scaling; the wheel changes it smoothly, the panel offers the WIDTHS presets
static mut WIDTH: f32 = 4.0;
static mut HOOK: HHOOK = null_mut();
static mut COLLAPSED: bool = false;
static mut LAST_SHAPE: Tool = Tool::Rect;
static mut STICKER: usize = stickers::CHECK;

#[derive(Clone)]
/// `kind`/`num`: which sticker and, for numbered steps, its number
struct Shape { tool: Tool, color: u32, width: f32, solid: bool, pts: Vec<Point>, a: Point, b: Point, text: Vec<u16>, kind: usize, num: u32 }

impl Shape {
    fn new(tool: Tool, color: u32, width: f32) -> Shape {
        Shape { tool, color, width, solid: false, pts: Vec::new(), a: Point::default(), b: Point::default(), text: Vec::new(), kind: 0, num: 0 }
    }
}

struct Btn { l: R, r: R, kind: &'static str, index: usize }

struct Snip { start: Option<Point>, pos: Point, close_after: bool }

/// pixels + a GDI+ bitmap over them
struct Pixels { bmp: Bitmap, _buf: Vec<u32> }
impl Pixels {
    fn new(mut buf: Vec<u32>, w: i32, h: i32) -> Pixels {
        let bmp = unsafe { Bitmap::from_scan0(w, h, w * 4, FMT_RGB32, buf.as_mut_ptr() as *mut u8) };
        Pixels { bmp, _buf: buf }
    }
}

/// a DIB section shared by GDI (to show it) and GDI+ (to draw on it)
struct Surface { gbmp: Option<Bitmap>, dc: HDC, hbmp: HBITMAP, old: HGDIOBJ }
impl Surface {
    fn new(w: i32, h: i32) -> Surface {
        unsafe {
            let sdc = GetDC(null_mut());
            let dc = CreateCompatibleDC(sdc);
            let mut bi: BITMAPINFO = std::mem::zeroed();
            bi.bmiHeader.biSize = std::mem::size_of::<BITMAPINFOHEADER>() as u32;
            bi.bmiHeader.biWidth = w;
            bi.bmiHeader.biHeight = -h;
            bi.bmiHeader.biPlanes = 1;
            bi.bmiHeader.biBitCount = 32;
            let mut bits: *mut core::ffi::c_void = null_mut();
            let hbmp = CreateDIBSection(sdc, &bi, DIB_RGB_COLORS, &mut bits, null_mut(), 0);
            ReleaseDC(null_mut(), sdc);
            let old = SelectObject(dc, hbmp);
            let gbmp = Bitmap::from_scan0(w, h, w * 4, FMT_PARGB32, bits as *mut u8);
            Surface { gbmp: Some(gbmp), dc, hbmp, old }
        }
    }
    fn bmp(&self) -> &Bitmap { self.gbmp.as_ref().unwrap() }
}
impl Drop for Surface {
    fn drop(&mut self) {
        self.gbmp = None;
        unsafe { SelectObject(self.dc, self.old); DeleteObject(self.hbmp); DeleteDC(self.dc); }
    }
}

pub struct Overlay {
    hwnd: HWND,
    vs: R,
    shot: Option<Pixels>,
    canvas: Bitmap,
    back: Surface,
    shapes: Vec<Shape>,
    redo: Vec<Shape>,
    cleared: Option<Vec<Shape>>,
    cur: Option<Shape>,
    text_shape: Option<Shape>,
    last_cur_bounds: R,
    whiteboard: bool,
    toolbar_visible: bool,
    live: bool,

    th: Theme,
    scale: f32,
    monitor_rect: R,
    bar_rect: R,
    screen_rects: Vec<R>,
    btns: Vec<Btn>,
    sep_l: Vec<i32>,
    bar_w: i32,
    bar_h: i32,
    grip_w: i32,
    hover: i32,
    hover_grip: bool,
    hover_pill: bool,
    dragging_bar: bool,
    drag_off: Point,
    pill_down: Option<Point>,
    pill_dragging: bool,
    snip: Option<Snip>,
    flash: Option<String>,
    pulse_start: Instant,
    pulse: f32,
    tip_font: Font,
    text_family: FontFamily,
    /// bold interface text (badge, shortcuts title) in the brand font
    ui_bold_family: FontFamily,
    fmt: *mut core::ffi::c_void,
    cursor: HCURSOR,
    tracking: bool,
    dirty: Vec<R>,
    flush_pending: bool,
    layered_shown: bool,
    /// toolbar in a column (2 buttons wide)
    vertical: bool,
    pill_size: i32,
    /// click-through: mouse goes to the apps below, except over the toolbar
    interact: bool,
    hit_enabled: bool,
    /// camera-flash on what was just copied
    shutter: Option<(R, Instant)>,
    pop: Option<Pop>,
    pop_hover: i32,
    keys_sheet: bool,
    /// where the bar docks if released now (while dragging)
    ghost: Option<(R, bool)>,
    slide: Option<(Point, Point, Instant)>,
    show_hint: bool,
    /// where the mouse is, for the sticker preview
    mouse: Option<Point>,
    /// where the layers drawn over the drawing were after the last event (see sync_layers)
    layers: Vec<R>,
    /// blurred backgrounds of the glass panels, kept for one repaint
    glass_cache: std::cell::RefCell<Vec<(R, Bitmap)>>,
    ticks: u32,
    /// first-run tutorial: current step, hovered button (0 next, 1 skip), its text font
    tour: Option<usize>,
    tour_hover: i32,
    tour_font: Font,
}

static mut OV: *mut Overlay = null_mut();

fn ov() -> Option<&'static mut Overlay> { unsafe { if OV.is_null() { None } else { Some(&mut *OV) } } }

pub fn is_open() -> bool { unsafe { !OV.is_null() } }

pub fn close() { if let Some(o) = ov() { unsafe { PostMessageW(o.hwnd, WM_CLOSE, 0, 0); } } }

pub fn hwnd() -> HWND { ov().map(|o| o.hwnd).unwrap_or(null_mut()) }

pub fn enter_snip(close_after: bool) { if let Some(o) = ov() { o.enter_snip(close_after); } }

pub fn start_tour() { if let Some(o) = ov() { o.start_tour(); } }

pub fn after_settings() { if let Some(o) = ov() { o.after_settings(); } }

pub fn is_interact() -> bool { ov().map(|o| o.interact).unwrap_or(false) }

pub fn set_interact(on: bool) { if let Some(o) = ov() { o.set_interact(on); } }

/// keyboard shortcuts, before TranslateMessage (like ProcessCmdKey)
pub fn pre_translate(msg: &MSG) -> bool {
    let Some(o) = ov() else { return false };
    if msg.hwnd != o.hwnd { return false; }
    if msg.message == WM_KEYDOWN || msg.message == WM_SYSKEYDOWN {
        let handled = o.process_key(msg.wParam as u32);
        if let Some(o) = ov() { o.sync_layers(); }
        return handled;
    }
    false
}

fn key_down(vk: i32) -> bool { unsafe { GetKeyState(vk) < 0 } }
fn s_round(v: f32) -> i32 { v.round_ties_even() as i32 }
fn ptf(p: Point) -> PointF { pf(p.x as f32, p.y as f32) }

fn virtual_screen() -> R {
    unsafe {
        r(GetSystemMetrics(SM_XVIRTUALSCREEN), GetSystemMetrics(SM_YVIRTUALSCREEN),
          GetSystemMetrics(SM_CXVIRTUALSCREEN), GetSystemMetrics(SM_CYVIRTUALSCREEN))
    }
}

unsafe extern "system" fn enum_mon(_m: HMONITOR, _dc: HDC, rc: *mut RECT, data: LPARAM) -> windows_sys::core::BOOL {
    let v = &mut *(data as *mut Vec<R>);
    let rc = &*rc;
    v.push(R::ltrb(rc.left, rc.top, rc.right, rc.bottom));
    1
}

fn grab_screen(vs: R) -> Vec<u32> {
    // Graphics.CopyFromScreen(SourceCopy) = BitBlt without CAPTUREBLT
    let s = Surface::new(vs.w, vs.h);
    let mut out = vec![0u32; (vs.w * vs.h) as usize];
    unsafe {
        let sdc = GetDC(null_mut());
        BitBlt(s.dc, 0, 0, vs.w, vs.h, sdc, vs.x, vs.y, SRCCOPY);
        ReleaseDC(null_mut(), sdc);
        GdiFlush();
        let mut bi: BITMAPINFO = std::mem::zeroed();
        bi.bmiHeader.biSize = std::mem::size_of::<BITMAPINFOHEADER>() as u32;
        bi.bmiHeader.biWidth = vs.w;
        bi.bmiHeader.biHeight = -vs.h;
        bi.bmiHeader.biPlanes = 1;
        bi.bmiHeader.biBitCount = 32;
        GetDIBits(s.dc, s.hbmp, 0, vs.h as u32, out.as_mut_ptr() as *mut _, &mut bi, DIB_RGB_COLORS);
    }
    out
}

fn register_class() -> Vec<u16> {
    let cls = wide("InkPopOverlay");
    unsafe {
        let mut wc: WNDCLASSW = std::mem::zeroed();
        wc.lpfnWndProc = Some(wndproc);
        wc.hInstance = crate::hinst();
        wc.lpszClassName = cls.as_ptr();
        wc.hCursor = LoadCursorW(null_mut(), IDC_CROSS);
        wc.hIcon = crate::tray::app_icon();
        RegisterClassW(&wc);
    }
    cls
}

pub fn open(snip: bool) {
    if is_open() { return; }
    let vs = virtual_screen();
    let live = crate::settings().live;
    let shot = if live { None } else { Some(Pixels::new(grab_screen(vs), vs.w, vs.h)) };
    let canvas = Bitmap::new(vs.w, vs.h, FMT_PARGB32);

    let mut mons: Vec<R> = Vec::new();
    unsafe { EnumDisplayMonitors(null_mut(), null_mut(), Some(enum_mon), &mut mons as *mut _ as LPARAM); }
    let screen_rects: Vec<R> = mons.iter().map(|m| m.offset(-vs.x, -vs.y)).collect();

    // the toolbar appears on the monitor under the mouse, scaled to its DPI
    let mut cp = POINT { x: 0, y: 0 };
    let mut scale = 1.0f32;
    let monitor_rect;
    unsafe {
        GetCursorPos(&mut cp);
        let hm = MonitorFromPoint(cp, MONITOR_DEFAULTTONEAREST);
        let mut mi: MONITORINFO = std::mem::zeroed();
        mi.cbSize = std::mem::size_of::<MONITORINFO>() as u32;
        GetMonitorInfoW(hm, &mut mi);
        monitor_rect = R::ltrb(mi.rcMonitor.left, mi.rcMonitor.top, mi.rcMonitor.right, mi.rcMonitor.bottom).offset(-vs.x, -vs.y);
        let (mut dx, mut dy) = (0u32, 0u32);
        if GetDpiForMonitor(hm, MDT_EFFECTIVE_DPI, &mut dx, &mut dy) == 0 { scale = dx as f32 / 96.0; }
    }

    let fam = FontFamily::new(lang::ui_font());
    let tip_font = Font::new(&FontFamily::new(lang::brand_font()), s_round(13.0 * scale) as f32, STYLE_REGULAR, UNIT_PIXEL);
    let ui_bold_family = FontFamily::new(lang::brand_font_bold());
    let mut o = Box::new(Overlay {
        hwnd: null_mut(), vs, shot, canvas, back: Surface::new(vs.w, vs.h),
        shapes: Vec::new(), redo: Vec::new(), cleared: None, cur: None, text_shape: None, last_cur_bounds: R::default(),
        whiteboard: false, toolbar_visible: true, live,
        th: Theme::current(), scale, monitor_rect, bar_rect: R::default(), screen_rects,
        btns: Vec::new(), sep_l: Vec::new(), bar_w: 0, bar_h: 0, grip_w: 0,
        hover: -1, hover_grip: false, hover_pill: false, dragging_bar: false, drag_off: Point::default(),
        pill_down: None, pill_dragging: false, snip: None, flash: None,
        pulse_start: Instant::now(), pulse: 1.0, tip_font, text_family: fam, ui_bold_family, fmt: generic_default_format(),
        cursor: unsafe { LoadCursorW(null_mut(), IDC_CROSS) }, tracking: false, dirty: Vec::new(), flush_pending: false,
        layered_shown: false, vertical: crate::settings().bar_vertical, pill_size: 0,
        interact: false, hit_enabled: true, shutter: None,
        pop: None, pop_hover: -1, keys_sheet: false, ghost: None, slide: None, show_hint: false, mouse: None, layers: Vec::new(), glass_cache: std::cell::RefCell::new(Vec::new()), ticks: 0,
        tour: None, tour_hover: -1, tour_font: Font::new(&FontFamily::new(lang::brand_font()), s_round(14.0 * scale) as f32, STYLE_REGULAR, UNIT_PIXEL),
    });
    {
        // the hint under the bar only for the first openings
        let st = crate::settings();
        st.opened = st.opened.saturating_add(1);
        o.show_hint = st.opened <= 3;
        st.save();
    }
    o.rebuild_canvas(None);
    o.layout_toolbar();

    let cls = register_class();
    let ex = WS_EX_TOPMOST | WS_EX_TOOLWINDOW | if live { WS_EX_LAYERED } else { 0 };
    let ptr: *mut Overlay = Box::into_raw(o);
    unsafe {
        OV = ptr;
        let title = wide(settings::APP_NAME);
        let h = CreateWindowExW(ex, cls.as_ptr(), title.as_ptr(), WS_POPUP, vs.x, vs.y, vs.w, vs.h,
            null_mut(), null_mut(), crate::hinst(), null_mut());
        if h.is_null() { OV = null_mut(); drop(Box::from_raw(ptr)); return; }
        let o = &mut *ptr;
        o.hwnd = h;
        if live {
            o.invalidate_all();
            o.flush();
            SetTimer(h, T_LIVE, 50, None);
        }
        ShowWindow(h, SW_SHOW);
        SetForegroundWindow(h);
        SetFocus(h);
        o.pulse_start = Instant::now();
        HOOK = SetWindowsHookExW(WH_MOUSE_LL, Some(mouse_hook), crate::hinst(), 0);
        if crate::animations() { SetTimer(h, T_PULSE, 30, None); } else { o.pulse = 0.0; }
        if snip { o.enter_snip(true); } else if !crate::settings().tour_done { o.start_tour(); }
    }
}

/// While drawing, the wheel always changes the thickness: wherever the mouse is and whichever window
/// has the focus. In click-through mode (and with settings open) it is left to the apps.
unsafe extern "system" fn mouse_hook(code: i32, w: WPARAM, l: LPARAM) -> LRESULT {
    if code >= 0 && (w as u32 == WM_MOUSEWHEEL) {
        if let Some(o) = ov() {
            if !o.interact && o.snip.is_none() && !crate::tray::settings_open() {
                let info = &*(l as *const MSLLHOOKSTRUCT);
                let delta = ((info.mouseData >> 16) & 0xFFFF) as i16;
                PostMessageW(o.hwnd, WM_APP_WHEEL, delta as isize as WPARAM, 0);
                return 1;
            }
        }
    }
    CallNextHookEx(null_mut(), code, w, l)
}

unsafe extern "system" fn wndproc(h: HWND, m: u32, w: WPARAM, l: LPARAM) -> LRESULT {
    let res = wndproc_inner(h, m, w, l);
    if m != WM_PAINT && m != WM_APP_FLUSH && m != WM_DESTROY && m != WM_NCDESTROY {
        if let Some(o) = ov() { if o.hwnd == h { o.sync_layers(); } }
    }
    res
}

unsafe fn wndproc_inner(h: HWND, m: u32, w: WPARAM, l: LPARAM) -> LRESULT {
    let o = match ov() { Some(o) if o.hwnd == h || o.hwnd.is_null() => o, _ => return DefWindowProcW(h, m, w, l) };
    if o.hwnd.is_null() { return DefWindowProcW(h, m, w, l); }
    let pt = || Point { x: (l & 0xFFFF) as i16 as i32, y: ((l >> 16) & 0xFFFF) as i16 as i32 };
    match m {
        WM_ERASEBKGND => return 1,
        WM_PAINT => {
            let mut ps: PAINTSTRUCT = std::mem::zeroed();
            BeginPaint(h, &mut ps);
            if !o.live {
                let rc = ps.rcPaint;
                o.dirty.push(R::ltrb(rc.left, rc.top, rc.right, rc.bottom));
                o.flush();
            }
            EndPaint(h, &ps);
            return 0;
        }
        WM_APP_FLUSH => { o.flush_pending = false; o.flush(); return 0; }
        WM_TIMER => {
            match w {
                T_FLASH => { KillTimer(h, T_FLASH); o.flash = None; o.invalidate_bar(); }
                T_PULSE => o.pulse_tick(),
                T_LIVE => o.live_tick(),
                T_CLOSE => { KillTimer(h, T_CLOSE); DestroyWindow(h); }
                T_INTERACT => o.interact_poll(),
                T_SHUTTER => o.shutter_tick(),
                T_SLIDE => o.slide_tick(),
                _ => {}
            }
            return 0;
        }
        WM_SETCURSOR => {
            if (l & 0xFFFF) as u32 == HTCLIENT { SetCursor(o.cursor); return 1; }
        }
        WM_LBUTTONDOWN => { o.mouse_down(pt()); return 0; }
        WM_RBUTTONDOWN => { o.right_down(pt()); return 0; }
        WM_MOUSEMOVE => {
            if !o.tracking {
                let mut tme = TRACKMOUSEEVENT { cbSize: std::mem::size_of::<TRACKMOUSEEVENT>() as u32, dwFlags: TME_LEAVE, hwndTrack: h, dwHoverTime: 0 };
                TrackMouseEvent(&mut tme);
                o.tracking = true;
            }
            o.mouse_move(pt());
            return 0;
        }
        WM_LBUTTONUP => { o.mouse_up(pt()); return 0; }
        0x02A3 => {
            o.tracking = false;
            if let Some(m) = o.mouse.take() { let b = o.sticker_bounds(m, o.cur_width()); o.invalidate(b); }
            if o.hover != -1 || o.hover_grip || o.hover_pill { o.hover = -1; o.hover_grip = false; o.hover_pill = false; o.invalidate_bar(); }
            return 0;
        }
        WM_CAPTURECHANGED => {
            if l as HWND != h && o.cur.is_some() { /* capture stolen: keep the shape as in WinForms */ }
        }
        WM_MOUSEWHEEL => {
            let d = ((w >> 16) & 0xFFFF) as i16;
            if o.snip.is_none() { o.wheel(d as i32); }
            return 0;
        }
        WM_APP_WHEEL => {
            if o.snip.is_none() && !o.interact { o.wheel(w as isize as i32); }
            return 0;
        }
        WM_CHAR => {
            let c = w as u32;
            let control = c < 32 || (127..160).contains(&c);
            if o.text_shape.is_none() && c == '?' as u32 { o.toggle_keys(); return 0; }
            if o.text_shape.is_some() && !control {
                let mut tx = o.text_shape.as_ref().unwrap().text.clone();
                tx.push(c as u16);
                o.edit_text(tx);
            }
            return 0;
        }
        WM_DPICHANGED => return 0,
        WM_CLOSE => { DestroyWindow(h); return 0; }
        WM_DESTROY => {
            for id in [T_FLASH, T_PULSE, T_LIVE, T_CLOSE, T_INTERACT, T_SHUTTER, T_SLIDE] { KillTimer(h, id); }
            if !HOOK.is_null() { UnhookWindowsHookEx(HOOK); HOOK = null_mut(); }
            live::release();
            let p = OV;
            OV = null_mut();
            if !p.is_null() { drop(Box::from_raw(p)); }
            return 0;
        }
        _ => {}
    }
    DefWindowProcW(h, m, w, l)
}

impl Overlay {
    fn s(&self, v: f32) -> i32 { s_round(v * self.scale) }
    fn cur_color(&self) -> u32 { PALETTE[unsafe { COLOR_IDX }] }
    fn cur_width(&self) -> f32 { (unsafe { WIDTH }) * (self.scale * 0.85).max(1.0) }
    fn tool(&self) -> Tool { unsafe { TOOL } }
    fn collapsed(&self) -> bool { unsafe { COLLAPSED } }
    fn full(&self) -> R { r(0, 0, self.vs.w, self.vs.h) }

    // ---------------------------------------------------------- presenting
    fn invalidate(&mut self, rr: R) {
        let rr = rr.intersect(&self.full());
        if rr.is_empty() { return; }
        if self.dirty.len() >= 24 {
            let u = self.dirty.iter().fold(rr, |a, b| a.union(b));
            self.dirty.clear();
            self.dirty.push(u);
        } else {
            self.dirty.push(rr);
        }
        if !self.flush_pending && !self.hwnd.is_null() {
            self.flush_pending = true;
            unsafe { PostMessageW(self.hwnd, WM_APP_FLUSH, 0, 0); }
        }
    }

    /// Everything drawn over the drawing that can move or change size: toolbar (with tips, badge
    /// and open panel), dock outline, sticker preview, shortcut map, camera flash, text being typed.
    fn current_layers(&self) -> Vec<R> {
        let mut v = Vec::new();
        if self.snip.is_none() {
            if self.toolbar_visible { v.push(self.bar_area()); }
            else if self.flash.is_some() { let mr = self.monitor_rect; v.push(r(mr.x, mr.y, mr.w, self.s(70.0))); }
            if let Some((g, _)) = self.ghost { let k = self.s(6.0); v.push(g.inflate(k, k)); }
            if let Some(m) = self.sticker_preview_at() { v.push(self.sticker_bounds(m, self.cur_width())); }
            if self.keys_sheet { v.push(self.monitor_rect); }
        }
        if let Some((a, _)) = self.shutter { v.push(a.inflate(4, 4)); }
        if let Some(ts) = &self.text_shape { v.push(self.shape_bounds(ts)); }
        if let Some((card, _, hl, _, _)) = self.tour_layout() {
            let k = self.s(30.0);
            v.push(card.inflate(k, k));
            if let Some(a) = hl { let e = self.s(8.0); v.push(a.inflate(e, e)); }
        }
        v
    }

    /// Repaints the old and the new place of every layer that moved or changed size since the last
    /// event, so nothing can stay behind on the screen whatever changed it.
    fn sync_layers(&mut self) {
        let now = self.current_layers();
        if now == self.layers { return; }
        let old = std::mem::replace(&mut self.layers, now.clone());
        for rr in old.into_iter().chain(now) { self.invalidate(rr); }
    }

    fn invalidate_all(&mut self) { let f = self.full(); self.dirty.clear(); self.invalidate(f); }

    fn flush(&mut self) {
        if self.dirty.is_empty() || self.hwnd.is_null() { return; }
        let dirty = std::mem::take(&mut self.dirty);
        self.glass_cache.borrow_mut().clear();
        for d in &dirty { self.render(*d); }
        self.glass_cache.borrow_mut().clear();
        unsafe {
            GdiFlush();
            if self.live {
                let bb = if self.layered_shown { dirty.iter().skip(1).fold(dirty[0], |a, b| a.union(b)) } else { self.full() };
                self.layered_shown = true;
                let pt = POINT { x: self.vs.x, y: self.vs.y };
                let sz = SIZE { cx: self.vs.w, cy: self.vs.h };
                let src = POINT { x: 0, y: 0 };
                let bf = BLENDFUNCTION { BlendOp: 0, BlendFlags: 0, SourceConstantAlpha: 255, AlphaFormat: 1 };
                let rc = RECT { left: bb.x, top: bb.y, right: bb.right(), bottom: bb.bottom() };
                let info = UPDATELAYEREDWINDOWINFO {
                    cbSize: std::mem::size_of::<UPDATELAYEREDWINDOWINFO>() as u32, hdcDst: null_mut(), pptDst: &pt, psize: &sz,
                    hdcSrc: self.back.dc, pptSrc: &src, crKey: 0, pblend: &bf, dwFlags: ULW_ALPHA, prcDirty: &rc,
                };
                UpdateLayeredWindowIndirect(self.hwnd, &info);
            } else {
                let dc = GetDC(self.hwnd);
                for d in &dirty { BitBlt(dc, d.x, d.y, d.w, d.h, self.back.dc, d.x, d.y, SRCCOPY); }
                ReleaseDC(self.hwnd, dc);
            }
        }
    }

    // ---------------------------------------------------------- pulse
    // subtle "I'm here" pulse: a glow around the screens that fades out
    fn pulse_tick(&mut self) {
        let tt = self.pulse_start.elapsed().as_secs_f64() * 1000.0;
        let mut p = if tt < 400.0 { 1.0 } else { (1.0 - (tt - 400.0) / 700.0) as f32 };
        if p <= 0.0 { p = 0.0; unsafe { KillTimer(self.hwnd, T_PULSE); } }
        self.pulse = p;
        let w = self.s(16.0);
        for sr in self.screen_rects.clone() {
            self.invalidate(r(sr.x, sr.y, sr.w, w));
            self.invalidate(r(sr.x, sr.bottom() - w, sr.w, w));
            self.invalidate(r(sr.x, sr.y, w, sr.h));
            self.invalidate(r(sr.right() - w, sr.y, w, sr.h));
        }
        self.invalidate_bar();
    }

    // ---------------------------------------------------------- canvas
    /// Redraws the canvas (background + all shapes); with `clip`, only inside those rectangles.
    fn rebuild_canvas(&mut self, clip: Option<&[R]>) {
        {
            let g = Graphics::from_image(&self.canvas);
            if let Some(c) = clip { set_clip(&g, c); }
            if self.whiteboard { g.clear(WHITE); }
            else if self.live { g.compositing(COMP_COPY); g.clear(LIVE_BG); }
            else if let Some(sh) = &self.shot {
                g.compositing(COMP_COPY);
                g.interp(INTERP_NEAREST);
                g.image_rect(&sh.bmp, self.full());
            }
        }
        let bbox = clip.map(|c| c.iter().skip(1).fold(c[0], |a, b| a.union(b)));
        for i in 0..self.shapes.len() {
            if let Some(bb) = bbox { if !self.shape_bounds(&self.shapes[i]).intersects(&bb) { continue; } }
            self.draw_on_canvas(&self.shapes[i], clip);
        }
    }

    fn draw_on_canvas(&self, s: &Shape, clip: Option<&[R]>) {
        let px = self.pixelate(s);
        let g = Graphics::from_image(&self.canvas);
        if let Some(c) = clip { set_clip(&g, c); }
        g.smoothing(SMOOTH_AA);
        self.draw_shape(&g, s, px.as_ref());
    }

    fn commit(&mut self, s: Shape) {
        self.draw_on_canvas(&s, None);
        let b = self.shape_bounds(&s);
        self.shapes.push(s);
        self.redo.clear();
        self.cleared = None;
        self.invalidate(b);
    }

    fn commit_text(&mut self) {
        let Some(tx) = self.text_shape.take() else { return };
        if String::from_utf16_lossy(&tx.text).trim().chars().count() > 0 { self.commit(tx); }
        else { let b = self.shape_bounds(&tx); self.invalidate(b); }
    }

    fn undo(&mut self) {
        if let Some(tx) = self.text_shape.take() { let b = self.shape_bounds(&tx); self.invalidate(b); return; }
        if let Some(s) = self.shapes.pop() { self.redo.push(s); }
        else if let Some(c) = self.cleared.take() { self.shapes.extend(c); }
        else { return; }
        self.rebuild_canvas(None);
        self.invalidate_all();
    }

    fn redo_(&mut self) {
        let Some(s) = self.redo.pop() else { return };
        let keep = self.redo.clone();
        self.commit(s);
        self.redo = keep;
    }

    fn clear_all(&mut self) {
        self.text_shape = None;
        if self.shapes.is_empty() { return; }
        self.cleared = Some(std::mem::take(&mut self.shapes));
        self.redo.clear();
        self.rebuild_canvas(None);
        self.invalidate_all();
        self.show_flash(f("cleared", &["Ctrl+Z"]));
    }

    /// what the screen + drawing look like inside `rr` (no toolbar)
    fn composite(&self, rr: R) -> Bitmap {
        if self.live { self.live_source(rr).clone_area(r(0, 0, rr.w, rr.h), FMT_RGB32) }
        else { self.canvas.clone_area(rr, FMT_RGB32) }
    }

    fn monitor_image(&mut self) -> Bitmap {
        self.commit_text();
        self.composite(self.monitor_rect)
    }

    /// puts the image on the clipboard as a 32-bit DIB (what Win+Shift+S does too)
    fn to_clipboard(&self, b: &Bitmap) -> bool {
        use windows_sys::Win32::System::Memory::*;
        let px = b.pixels();
        let (w, h) = (b.w, b.h);
        let hdr = std::mem::size_of::<BITMAPINFOHEADER>();
        let size = hdr + px.len() * 4;
        unsafe {
            let mem = GlobalAlloc(GMEM_MOVEABLE, size);
            if mem.is_null() { return false; }
            let p = GlobalLock(mem) as *mut u8;
            let bi = BITMAPINFOHEADER {
                biSize: hdr as u32, biWidth: w, biHeight: h, biPlanes: 1, biBitCount: 32, biCompression: 0,
                biSizeImage: (px.len() * 4) as u32, biXPelsPerMeter: 3780, biYPelsPerMeter: 3780, biClrUsed: 0, biClrImportant: 0,
            };
            std::ptr::copy_nonoverlapping(&bi as *const _ as *const u8, p, hdr);
            let dst = p.add(hdr) as *mut u32;
            for y in 0..h as usize {
                let src = &px[(h as usize - 1 - y) * w as usize..(h as usize - y) * w as usize];
                for (x, v) in src.iter().enumerate() { *dst.add(y * w as usize + x) = *v | 0xFF00_0000; }
            }
            GlobalUnlock(mem);
            if OpenClipboard(self.hwnd) == 0 { GlobalFree(mem); return false; }
            EmptyClipboard();
            let ok = !SetClipboardData(8 /* CF_DIB */, mem as HANDLE).is_null();
            CloseClipboard();
            if !ok { GlobalFree(mem); }
            ok
        }
    }

    fn copy_to_clipboard(&mut self) {
        let b = self.monitor_image();
        let area = self.monitor_rect;
        self.confirm_copy(&b, area);
    }

    /// windows left out of live captures: the overlay and the toast
    fn exclude(&self) -> [HWND; 2] { [self.hwnd, crate::toast::hwnd()] }

    /// work area of the toolbar's monitor, in screen coordinates
    fn work_area(&self) -> R {
        unsafe {
            let c = POINT { x: self.monitor_rect.x + self.monitor_rect.w / 2 + self.vs.x, y: self.monitor_rect.y + self.monitor_rect.h / 2 + self.vs.y };
            let hm = MonitorFromPoint(c, MONITOR_DEFAULTTONEAREST);
            let mut mi: MONITORINFO = std::mem::zeroed();
            mi.cbSize = std::mem::size_of::<MONITORINFO>() as u32;
            GetMonitorInfoW(hm, &mut mi);
            R::ltrb(mi.rcWork.left, mi.rcWork.top, mi.rcWork.right, mi.rcWork.bottom)
        }
    }

    /// clipboard + clear feedback: a camera flash on the copied area and a big toast with a preview
    fn confirm_copy(&mut self, b: &Bitmap, area: R) {
        if self.to_clipboard(b) {
            if crate::animations() {
                self.shutter = Some((area, Instant::now()));
                unsafe { SetTimer(self.hwnd, T_SHUTTER, 16, None); }
                self.invalidate(area.inflate(4, 4));
            }
            let near = area.offset(self.vs.x, self.vs.y);
            crate::toast::show(Some(b), &t("copied"), &t("pasteHint"), Some(near), self.work_area(), self.scale);
        } else {
            self.show_flash(t("copied") + " ✗");
        }
    }

    fn shutter_tick(&mut self) {
        let Some((area, start)) = self.shutter else { unsafe { KillTimer(self.hwnd, T_SHUTTER); } return };
        if start.elapsed().as_secs_f32() * 1000.0 > SHUTTER_MS {
            self.shutter = None;
            unsafe { KillTimer(self.hwnd, T_SHUTTER); }
        }
        self.invalidate(area.inflate(4, 4));
    }

    // ---------------------------------------------------------- click-through
    fn set_interact(&mut self, on: bool) {
        if on == self.interact { return; }
        if on {
            if !self.live { self.toggle_live(); if !self.live { return; } }
            self.commit_text();
            self.cur = None;
            self.snip = None;
            if self.whiteboard { self.toggle_board(); }
            self.keys_sheet = false;
            self.toolbar_visible = true;
            self.interact = true;
            self.hit_enabled = true;
            unsafe {
                SetWindowLongPtrW(self.hwnd, GWL_EXSTYLE, GetWindowLongPtrW(self.hwnd, GWL_EXSTYLE) | WS_EX_NOACTIVATE as isize);
                SetTimer(self.hwnd, T_INTERACT, 30, None);
            }
            self.interact_poll();
            // hand the keyboard back to the app under the mouse
            unsafe {
                let mut p = POINT { x: 0, y: 0 };
                GetCursorPos(&mut p);
                let mut w = WindowFromPoint(p);
                if w == self.hwnd { w = null_mut(); }
                if !w.is_null() { SetForegroundWindow(GetAncestor(w, GA_ROOT)); }
            }
            let hk = crate::tray::active_hotkey_text().unwrap_or_default();
            self.show_flash(f("interactOn", &[&hk]));
        } else {
            self.interact = false;
            unsafe {
                KillTimer(self.hwnd, T_INTERACT);
                let ex = GetWindowLongPtrW(self.hwnd, GWL_EXSTYLE) & !((WS_EX_TRANSPARENT | WS_EX_NOACTIVATE) as isize);
                SetWindowLongPtrW(self.hwnd, GWL_EXSTYLE, ex);
                SetForegroundWindow(self.hwnd);
                SetFocus(self.hwnd);
            }
            self.hit_enabled = true;
            self.flash = None;
        }
        self.hover = -1;
        self.invalidate_bar();
    }

    /// in click-through mode only the toolbar catches the mouse
    fn interact_poll(&mut self) {
        if !self.interact || self.dragging_bar || self.pill_down.is_some() { return; }
        let mut p = POINT { x: 0, y: 0 };
        unsafe { GetCursorPos(&mut p); }
        let (x, y) = (p.x - self.vs.x, p.y - self.vs.y);
        let k = self.s(4.0);
        let over = self.toolbar_visible && (self.box_rect().inflate(k, k).contains(x, y)
            || self.pop.as_ref().map(|p| p.r.contains(x, y)).unwrap_or(false));
        if over == self.hit_enabled { return; }
        self.hit_enabled = over;
        unsafe {
            let ex = GetWindowLongPtrW(self.hwnd, GWL_EXSTYLE);
            let ex = if over { ex & !(WS_EX_TRANSPARENT as isize) } else { ex | WS_EX_TRANSPARENT as isize };
            SetWindowLongPtrW(self.hwnd, GWL_EXSTYLE, ex);
        }
        if !over { self.hover = -1; self.hover_grip = false; self.hover_pill = false; self.pop_hover = -1; }
        self.invalidate_bar(); // the bar fades while the mouse is on the apps
    }

    fn save_png(&mut self) {
        let res = (|| -> Result<(), String> {
            let dir = crate::pictures_dir().join(settings::APP_NAME);
            std::fs::create_dir_all(&dir).map_err(|e| e.to_string())?;
            let file = dir.join(format!("{}_{}.png", settings::APP_NAME, crate::timestamp()));
            let b = self.monitor_image();
            b.save_png(&file.display().to_string())
        })();
        match res {
            Ok(()) => {
                let b = self.composite(self.monitor_rect);
                crate::toast::show(Some(&b), &f("saved", &[settings::APP_NAME]), "", None, self.work_area(), self.scale);
            }
            Err(e) => self.show_flash(f("saveErr", &[&e])),
        }
    }

    fn show_flash(&mut self, msg: String) {
        self.flash = Some(msg);
        unsafe { SetTimer(self.hwnd, T_FLASH, 1800, None); }
        self.invalidate_bar();
    }

    // ---------------------------------------------------------- live
    /// screen under `rr` (without InkPop) with the canvas drawn over it
    fn live_source(&self, rr: R) -> Bitmap {
        let out = Bitmap::new(rr.w.max(1), rr.h.max(1), FMT_PARGB32);
        {
            let g = Graphics::from_image(&out);
            g.compositing(COMP_COPY);
            g.interp(INTERP_NEAREST);
            match live::capture(rr.offset(self.vs.x, self.vs.y), &self.exclude()) {
                Some(buf) => { let p = Pixels::new(buf, rr.w, rr.h); g.image_rect(&p.bmp, r(0, 0, rr.w, rr.h)); }
                None => g.clear(BLACK),
            }
            g.compositing(COMP_OVER);
            g.image_rr(&self.canvas, r(0, 0, rr.w, rr.h), rr, None);
        }
        out
    }

    fn live_tick(&mut self) {
        if !self.live || crate::tray::settings_open() { return; }
        let rects: Vec<R> = self.shapes.iter().filter(|s| s.tool == Tool::Censor && !s.solid)
            .map(|s| self.censor_rect(s)).filter(|r| !r.is_empty()).collect();
        if !rects.is_empty() {
            self.rebuild_canvas(Some(&rects));
            for rr in rects { self.invalidate(rr); }
        }
        if let Some(c) = &self.cur {
            if c.tool == Tool::Censor && !c.solid { let rr = self.censor_rect(c); self.invalidate(rr); }
        }
        // the glass shows the live screen behind it: refresh it about 7 times a second
        self.ticks = self.ticks.wrapping_add(1);
        if self.ticks.is_multiple_of(3) && self.toolbar_visible && self.snip.is_none() {
            let k = self.s(4.0);
            let b = self.box_rect().inflate(k, k);
            self.invalidate(b);
            if let Some(p) = &self.pop { let pr = p.r.inflate(k, k); self.invalidate(pr); }
        }
    }

    fn toggle_live(&mut self) {
        unsafe {
            if !self.live {
                if live::capture(r(self.vs.x, self.vs.y, 1, 1), &self.exclude()).is_none() { return; }
                self.live = true;
                self.shot = None;
                self.layered_shown = false;
                SetWindowLongPtrW(self.hwnd, GWL_EXSTYLE, GetWindowLongPtrW(self.hwnd, GWL_EXSTYLE) | WS_EX_LAYERED as isize);
                self.rebuild_canvas(None);
                self.invalidate_all();
                self.flush();
                SetTimer(self.hwnd, T_LIVE, 50, None);
                self.show_flash(t("liveOn"));
            } else {
                self.set_interact(false);
                let Some(buf) = live::capture(self.vs, &self.exclude()) else { return };
                self.shot = Some(Pixels::new(buf, self.vs.w, self.vs.h));
                self.live = false;
                KillTimer(self.hwnd, T_LIVE);
                SetWindowLongPtrW(self.hwnd, GWL_EXSTYLE, GetWindowLongPtrW(self.hwnd, GWL_EXSTYLE) & !(WS_EX_LAYERED as isize));
                self.rebuild_canvas(None);
                RedrawWindow(self.hwnd, null_mut(), null_mut(), RDW_INVALIDATE | RDW_FRAME | RDW_ALLCHILDREN);
                self.show_flash(t("liveOff"));
            }
        }
        let st = crate::settings();
        st.live = self.live;
        st.save();
    }

    // ---------------------------------------------------------- shapes
    fn eff_width(s: &Shape) -> f32 { if s.tool == Tool::Marker { s.width * 4.0 + 8.0 } else { s.width } }
    fn head_len(s: &Shape) -> f32 { (s.width * 4.5).max(16.0) }
    fn font_px(s: &Shape) -> f32 { 16.0 + s.width * 3.0 }

    fn norm(a: Point, b: Point) -> R { r(a.x.min(b.x), a.y.min(b.y), (a.x - b.x).abs(), (a.y - b.y).abs()) }

    fn text_path(&self, s: &Shape) -> Path {
        let p = Path::new();
        if !s.text.is_empty() {
            p.add_string(&s.text, &self.text_family, STYLE_BOLD, Self::font_px(s), s.a.x as f32, s.a.y as f32, self.fmt);
        }
        p
    }

    fn censor_rect(&self, s: &Shape) -> R { Self::norm(s.a, s.b).intersect(&self.full()) }

    /// Pixelated copy of what is currently under a censor box
    fn pixelate(&self, s: &Shape) -> Option<Bitmap> {
        if s.tool != Tool::Censor || s.solid { return None; }
        let rr = self.censor_rect(s);
        if rr.w < 1 || rr.h < 1 { return None; }
        let blk = self.s(10.0).max(self.s(22.0).min(rr.w.min(rr.h) / 5));
        let w = ((rr.w + blk - 1) / blk).max(1);
        let h = ((rr.h + blk - 1) / blk).max(1);
        let small = Bitmap::new(w, h, FMT_PARGB32);
        {
            let gs = Graphics::from_image(&small);
            let ia = ImageAttributes::tile_flip_xy();
            gs.interp(INTERP_HQ_BILINEAR);
            gs.pixel_offset(POM_HALF);
            if self.live {
                let src = self.live_source(rr);
                gs.image_rr(&src, r(0, 0, w, h), r(0, 0, rr.w, rr.h), Some(&ia));
            } else {
                gs.image_rr(&self.canvas, r(0, 0, w, h), rr, Some(&ia));
            }
        }
        Some(small)
    }

    fn draw_shape(&self, g: &Graphics, s: &Shape, px: Option<&Bitmap>) {
        let w = Self::eff_width(s);
        let c = if s.tool == Tool::Marker { with_alpha(105, s.color) } else { s.color };
        match s.tool {
            Tool::Pen | Tool::Marker => {
                if s.pts.len() == 1 {
                    let b = Brush::solid(c);
                    g.fill_ellipse(&b, s.pts[0].x as f32 - w / 2.0, s.pts[0].y as f32 - w / 2.0, w, w);
                } else {
                    g.lines_i(&Pen::round(c, w), &s.pts);
                }
            }
            Tool::Line => g.line(&Pen::round(c, w), s.a.x as f32, s.a.y as f32, s.b.x as f32, s.b.y as f32),
            Tool::Arrow => draw_arrow(g, c, w, Self::head_len(s), ptf(s.a), ptf(s.b)),
            Tool::Rect => g.rect_i(&Pen::round(c, w), Self::norm(s.a, s.b)),
            Tool::Ellipse => g.ellipse_i(&Pen::round(c, w), Self::norm(s.a, s.b)),
            Tool::Censor => {
                let rr = self.censor_rect(s);
                if rr.w < 1 || rr.h < 1 { return; }
                match px {
                    Some(px) if !s.solid => {
                        let st = g.save();
                        g.smoothing(SMOOTH_NONE);
                        g.interp(INTERP_NEAREST);
                        g.pixel_offset(POM_HALF);
                        g.compositing(COMP_COPY);
                        g.image_rect(px, rr);
                        g.restore(st);
                    }
                    _ => g.fill_rect_i(&Brush::solid(rgb(14, 14, 16)), rr),
                }
            }
            Tool::Sticker => {
                stickers::draw(g, s.kind, s.a.x as f32, s.a.y as f32, Self::sticker_size(s.width), s.color, s.num, 1.0, &self.text_family);
            }
            Tool::Text => {
                let path = self.text_path(s);
                if path.point_count() == 0 { return; }
                let outline = if lum(s.color) > 150 { argb(210, 0, 0, 0) } else { argb(230, 255, 255, 255) };
                g.path(&Pen::round(outline, (Self::font_px(s) / 7.0).max(3.0)), &path);
                g.fill_path(&Brush::solid(s.color), &path);
            }
        }
    }

    /// stickers grow with the thickness
    fn sticker_size(width: f32) -> f32 { 30.0 + width * 4.0 }

    fn sticker_bounds(&self, at: Point, width: f32) -> R {
        let h = (Self::sticker_size(width) * 0.62) as i32 + 6;
        r(at.x - h, at.y - h, 2 * h, 2 * h + h / 4)
    }

    fn shape_bounds(&self, s: &Shape) -> R {
        if s.tool == Tool::Sticker { return self.sticker_bounds(s.a, s.width); }
        if s.tool == Tool::Text {
            let fp = Self::font_px(s);
            let mut rr = r(s.a.x, s.a.y, fp as i32, (fp * 1.4) as i32);
            let p = self.text_path(s);
            if p.point_count() > 0 {
                let b = p.bounds();
                let c = R::ltrb(b.x.floor() as i32, b.y.floor() as i32, (b.x + b.w).ceil() as i32, (b.y + b.h).ceil() as i32);
                rr = rr.union(&c);
            }
            let k = (fp / 2.0) as i32 + 6;
            return rr.inflate(k, k);
        }
        let rr = if s.tool == Tool::Pen || s.tool == Tool::Marker {
            let (mut x0, mut y0, mut x1, mut y1) = (i32::MAX, i32::MAX, i32::MIN, i32::MIN);
            for p in &s.pts { x0 = x0.min(p.x); y0 = y0.min(p.y); x1 = x1.max(p.x); y1 = y1.max(p.y); }
            R::ltrb(x0, y0, x1, y1)
        } else { Self::norm(s.a, s.b) };
        let pad = (Self::eff_width(s).max(Self::head_len(s)) + 8.0) as i32;
        rr.inflate(pad, pad)
    }

    // ---------------------------------------------------------- paint
    fn render(&self, clip: R) {
        let g = Graphics::from_image(self.back.bmp());
        g.clip_rect(clip, CLIP_REPLACE);
        g.compositing(COMP_COPY);
        g.interp(INTERP_NEAREST);
        g.image_rr(&self.canvas, clip, clip, None);
        g.compositing(COMP_OVER);
        g.smoothing(SMOOTH_AA);

        if let Some(cur) = &self.cur {
            let px = self.pixelate(cur);
            self.draw_shape(&g, cur, px.as_ref());
            if cur.tool == Tool::Censor {
                let rr = self.censor_rect(cur);
                g.rect_i(&Pen::new(argb(160, 0, 0, 0), 1.0), rr);
                g.rect_i(&Pen::new(argb(230, 255, 255, 255), 1.0).dash(), rr);
            }
        }
        if self.text_shape.is_some() { self.draw_text_editing(&g); }
        if let Some(m) = self.sticker_preview_at() {
            let k = unsafe { STICKER };
            stickers::draw(&g, k, m.x as f32, m.y as f32, Self::sticker_size(self.cur_width()), self.cur_color(), self.next_number(), 0.55, &self.text_family);
        }

        if self.pulse > 0.0 {
            // a soft glow along the screen edges, fading inwards
            let n = self.s(14.0).max(4);
            for i in 0..n {
                let k = 1.0 - i as f32 / n as f32;
                let pp = Pen::new(with_alpha((190.0 * self.pulse * k * k) as i32, self.th.frame), 1.0);
                for sr in &self.screen_rects { g.rect_i(&pp, r(sr.x + i, sr.y + i, sr.w - 1 - 2 * i, sr.h - 1 - 2 * i)); }
            }
        }

        if let Some((area, start)) = self.shutter {
            let k = 1.0 - (start.elapsed().as_secs_f32() * 1000.0 / SHUTTER_MS).min(1.0);
            if k > 0.0 {
                g.fill_rect_i(&Brush::solid(with_alpha((200.0 * k) as i32, WHITE)), area);
                // inside the area: a rectangle drawn at w x h would spill one pixel right and below,
                // outside what gets repainted, and stay on screen
                g.rect_i(&Pen::new(with_alpha((255.0 * k) as i32, self.th.frame), self.s(3.0) as f32).inset(), r(area.x, area.y, area.w - 1, area.h - 1));
            }
        }
        if self.snip.is_some() { self.draw_snip(&g, clip); }
        else if self.toolbar_visible {
            if let Some((gr, _)) = self.ghost {
                let p = round_r(gr, self.s(12.0) as f32);
                g.fill_path(&Brush::solid(with_alpha(40, self.th.glow)), &p);
                g.path(&Pen::new(with_alpha(220, self.th.glow), (2.0 * self.scale).max(1.5)).dash(), &p);
            }
            let area = self.bar_area();
            if clip.intersects(&area) {
                if self.interact && !self.hit_enabled && self.pop.is_none() {
                    // click-through and the mouse is on the apps: the bar steps back
                    let a = area.intersect(&clip);
                    if !a.is_empty() {
                        let tmp = Bitmap::new(a.w, a.h, FMT_PARGB32);
                        {
                            let g2 = Graphics::from_image(&tmp);
                            g2.translate(-a.x as f32, -a.y as f32);
                            g2.smoothing(SMOOTH_AA);
                            self.draw_bar_layer(&g2);
                        }
                        g.image_rr(&tmp, a, r(0, 0, a.w, a.h), Some(&ImageAttributes::alpha(0.45)));
                    }
                } else {
                    self.draw_bar_layer(&g);
                }
            }
            if self.keys_sheet { self.draw_keys(&g); }
            self.draw_tour(&g);
        } else {
            if let Some(fl) = &self.flash { self.draw_tip(&g, fl, None); }
            if self.keys_sheet { self.draw_keys(&g); }
        }
    }

    fn draw_bar_layer(&self, g: &Graphics) {
        if self.collapsed() { self.draw_pill(g); } else { self.draw_toolbar(g); self.draw_bar_tip(g); }
        self.draw_badge(g);
        self.draw_pop(g);
    }

    /// where to show the half-transparent sticker that a click would place
    fn sticker_preview_at(&self) -> Option<Point> {
        if self.tool() != Tool::Sticker || self.interact || self.snip.is_some() || self.pop.is_some() || self.keys_sheet { return None; }
        let m = self.mouse?;
        if self.toolbar_visible && self.box_rect().inflate(self.s(8.0), self.s(8.0)).contains(m.x, m.y) { return None; }
        Some(m)
    }

    /// the number the next numbered step gets
    fn next_number(&self) -> u32 {
        1 + self.shapes.iter().filter(|s| s.tool == Tool::Sticker && s.kind == stickers::NUMBER).count() as u32
    }

    fn draw_text_editing(&self, g: &Graphics) {
        let ts = self.text_shape.as_ref().unwrap();
        self.draw_shape(g, ts, None);
        let fp = Self::font_px(ts);
        let (mut x, mut y0, mut y1) = (ts.a.x as f32 + 2.0, ts.a.y as f32 + fp * 0.15, ts.a.y as f32 + fp * 1.25);
        let p = self.text_path(ts);
        if p.point_count() > 0 {
            let b = p.bounds();
            x = b.x + b.w + 4.0;
            y1 = y1.max(b.y + b.h + fp * 0.1);
            y0 = y1 - fp * 1.1;
        }
        g.line(&Pen::new(ts.color, (fp / 14.0).max(2.0)), x, y0, x, y1);
    }

    // ---------------------------------------------------------- toolbar layout
    /// the bar: pointer + 6 drawing slots | style, undo | screenshot, more | minimize, close
    const GROUPS: [&'static [(&'static str, usize)]; 4] = [
        &[("pointer", 0), ("tool", 0), ("tool", 5), ("tool", 2), ("shapes", 0), ("tool", 6), ("tool", 7), ("stickers", 0)],
        &[("style", 0), ("undo", 0)],
        &[("snip", 0), ("more", 0)],
        &[("collapse", 0), ("close", 0)],
    ];

    /// buttons (local coordinates), separator positions, width, height
    fn build(&self, vertical: bool) -> (Vec<Btn>, Vec<i32>, i32, i32) {
        let (b, gap, pad, sep) = (self.s(36.0), self.s(2.0), self.s(6.0), self.s(13.0));
        let mut btns = Vec::new();
        let mut seps = Vec::new();
        let mut pos = pad + self.s(18.0) + self.s(2.0);
        for (gi, grp) in Self::GROUPS.iter().enumerate() {
            for (k, (kind, index)) in grp.iter().enumerate() {
                if k > 0 { pos += gap; }
                let l = if vertical { r(pad, pos, b, b) } else { r(pos, pad, b, b) };
                btns.push(Btn { l, r: R::default(), kind, index: *index });
                pos += b;
            }
            if gi + 1 < Self::GROUPS.len() { seps.push(pos + sep / 2); pos += sep; }
        }
        let len = pos + pad;
        let thick = b + 2 * pad;
        if vertical { (btns, seps, thick, len) } else { (btns, seps, len, thick) }
    }

    fn apply_build(&mut self, vertical: bool) {
        let (btns, seps, w, h) = self.build(vertical);
        self.btns = btns;
        self.sep_l = seps;
        self.bar_w = w;
        self.bar_h = h;
        self.vertical = vertical;
    }

    fn layout_toolbar(&mut self) {
        let (b, pad) = (self.s(36.0), self.s(6.0));
        self.pill_size = b + pad * 2;
        self.grip_w = self.s(18.0);
        let mut vertical = self.vertical;
        if !vertical && self.build(false).2 > self.monitor_rect.w - self.s(8.0) { vertical = true; }
        self.apply_build(vertical);
        let m = self.s(14.0);
        let mr = self.monitor_rect;
        let avail_w = (mr.w - self.bar_w - 2 * m).max(0);
        let avail_h = (mr.h - self.bar_h - 2 * m).max(0);
        let st = crate::settings();
        self.place_bar(mr.x + m + (st.bar_fx * avail_w as f32) as i32, mr.y + m + (st.bar_fy * avail_h as f32) as i32);
    }

    fn place_bar(&mut self, left: i32, top: i32) {
        let m = self.s(4.0);
        let mr = self.monitor_rect;
        let (w, h) = if self.collapsed() { (self.pill_size, self.pill_size) } else { (self.bar_w, self.bar_h) };
        let left = (mr.x + m).max(left.min(mr.right() - w - m));
        let top = (mr.y + m).max(top.min(mr.bottom() - h - m));
        self.bar_rect = r(left, top, self.bar_w, self.bar_h);
        for bt in self.btns.iter_mut() { bt.r = bt.l.offset(left, top); }
    }

    fn save_bar_pos(&mut self) {
        let m = self.s(14.0);
        let mr = self.monitor_rect;
        let avail_w = mr.w - self.bar_w - 2 * m;
        let avail_h = mr.h - self.bar_h - 2 * m;
        let st = crate::settings();
        st.bar_fx = if avail_w > 0 { ((self.bar_rect.x - mr.x - m) as f32 / avail_w as f32).clamp(0.0, 1.0) } else { 0.5 };
        st.bar_fy = if avail_h > 0 { ((self.bar_rect.y - mr.y - m) as f32 / avail_h as f32).clamp(0.0, 1.0) } else { 0.0 };
        st.bar_vertical = self.vertical;
        st.save();
    }

    fn grip_rect(&self) -> R {
        if self.vertical { r(self.bar_rect.x, self.bar_rect.y + self.s(5.0), self.bar_rect.w, self.grip_w) }
        else { r(self.bar_rect.x + self.s(5.0), self.bar_rect.y, self.grip_w, self.bar_rect.h) }
    }
    fn pill_rect(&self) -> R { r(self.bar_rect.x, self.bar_rect.y, self.pill_size, self.pill_size) }
    fn box_rect(&self) -> R { if self.collapsed() { self.pill_rect() } else { self.bar_rect } }

    fn bar_area(&self) -> R {
        let a = if self.vertical { self.box_rect().inflate(self.s(560.0), self.s(40.0)) } else { self.box_rect().inflate(self.s(320.0), self.s(64.0)) };
        match &self.pop { Some(p) => a.union(&p.r.inflate(self.s(20.0), self.s(20.0))), None => a }
    }

    fn invalidate_bar(&mut self) {
        let a = self.bar_area();
        self.invalidate(a);
        if let Some((g, _)) = self.ghost { let k = self.s(6.0); self.invalidate(g.inflate(k, k)); }
        if !self.toolbar_visible || self.snip.is_some() {
            let mr = self.monitor_rect;
            let h = self.s(70.0);
            self.invalidate(r(mr.x, mr.y, mr.w, h));
        }
    }

    /// vertical <-> horizontal, keeping the top-left corner
    fn set_vertical(&mut self, v: bool) {
        if v == self.vertical { return; }
        let before = self.bar_area();
        self.close_pop();
        if !v && self.build(false).2 > self.monitor_rect.w - self.s(8.0) { return; }
        let (x0, y0) = (self.bar_rect.x, self.bar_rect.y);
        self.apply_build(v);
        self.hover = -1;
        self.place_bar(x0, y0);
        self.invalidate(before);
        self.invalidate_bar();
    }

    fn screen_at(&self, x: i32, y: i32) -> Option<R> { self.screen_rects.iter().copied().find(|s| s.contains(x, y)) }

    /// while dragging, the bar belongs to the screen under the mouse
    fn follow_screen(&mut self, e: Point) {
        if let Some(m) = self.screen_at(e.x, e.y) {
            if m != self.monitor_rect { let before = self.bar_area(); self.monitor_rect = m; self.invalidate(before); }
        }
    }

    /// while dragging: where the bar will dock if released now (rect, vertical).
    /// Only outer edges count: an edge shared with another screen lets the bar move across.
    fn dock_target(&self, e: Point) -> Option<(R, bool)> {
        let mr = self.monitor_rect;
        let (edge, m) = (self.s(48.0), self.s(14.0));
        let outer = |x: i32, y: i32| self.screen_at(x, y).is_none();
        let side = if e.x <= mr.x + edge && outer(mr.x - 1, e.y) { Some((true, 0)) }
            else if e.x >= mr.right() - edge && outer(mr.right(), e.y) { Some((true, 1)) }
            else if e.y <= mr.y + edge && outer(e.x, mr.y - 1) { Some((false, 2)) }
            else if e.y >= mr.bottom() - edge && outer(e.x, mr.bottom()) { Some((false, 3)) } else { None };
        let (v, which) = side?;
        let (_, _, w, h) = self.build(v);
        if !v && w > mr.w - self.s(8.0) { return None; }
        let cx = (e.x - w / 2).clamp(mr.x + m, (mr.right() - w - m).max(mr.x + m));
        let cy = (e.y - h / 2).clamp(mr.y + m, (mr.bottom() - h - m).max(mr.y + m));
        Some(match which {
            0 => (r(mr.x + m, cy, w, h), true),
            1 => (r(mr.right() - w - m, cy, w, h), true),
            2 => (r(cx, mr.y + m, w, h), false),
            _ => (r(cx, mr.bottom() - h - m, w, h), false),
        })
    }

    fn slide_bar_to(&mut self, to: Point) {
        if crate::animations() {
            self.slide = Some((Point { x: self.bar_rect.x, y: self.bar_rect.y }, to, Instant::now()));
            unsafe { SetTimer(self.hwnd, T_SLIDE, 15, None); }
        } else {
            let before = self.bar_area();
            self.place_bar(to.x, to.y);
            self.invalidate(before);
            self.invalidate_bar();
            self.save_bar_pos();
        }
    }

    fn slide_tick(&mut self) {
        let Some((from, to, start)) = self.slide else { unsafe { KillTimer(self.hwnd, T_SLIDE); } return };
        let t = (start.elapsed().as_secs_f32() * 1000.0 / 180.0).min(1.0);
        let e = 1.0 - (1.0 - t).powi(3);
        let before = self.bar_area();
        self.place_bar(from.x + ((to.x - from.x) as f32 * e) as i32, from.y + ((to.y - from.y) as f32 * e) as i32);
        self.invalidate(before);
        self.invalidate_bar();
        if t >= 1.0 {
            self.slide = None;
            unsafe { KillTimer(self.hwnd, T_SLIDE); }
            self.save_bar_pos();
        }
    }

    fn hit_btn(&self, x: i32, y: i32) -> i32 {
        self.btns.iter().position(|b| b.r.contains(x, y)).map(|i| i as i32).unwrap_or(-1)
    }

    fn is_shape(t: Tool) -> bool { matches!(t, Tool::Line | Tool::Rect | Tool::Ellipse) }

    fn is_selected(&self, bt: &Btn) -> bool {
        match bt.kind {
            "pointer" => self.interact,
            "tool" => !self.interact && bt.index == self.tool() as usize,
            "shapes" => !self.interact && Self::is_shape(self.tool()),
            "stickers" => !self.interact && self.tool() == Tool::Sticker,
            _ => false,
        }
    }

    fn tip_for(&self, bt: &Btn) -> (String, Option<String>) {
        match bt.kind {
            "pointer" => (t("interact"), Some("I".into())),
            "tool" => (t(TOOL_KEYS[bt.index]), Some(TOOL_LETTERS[bt.index].into())),
            "shapes" => (t("shapes"), Some("L · R · E".into())),
            "stickers" => (format!("{} · {}", t("sticker"), t(stickers::NAMES[unsafe { STICKER }])), Some("K".into())),
            "style" => (t("style"), Some("1–8".into())),
            "undo" => (t("undo"), Some("Ctrl+Z".into())),
            "snip" => (t("snip"), Some("S".into())),
            "more" => (t("more"), None),
            "collapse" => (t("collapse"), None),
            "close" => (t("close"), Some("Esc".into())),
            _ => (String::new(), None),
        }
    }

    fn icon_for(&self, bt: &Btn) -> &'static str {
        match bt.kind {
            "tool" => TOOL_KEYS[bt.index],
            "shapes" => TOOL_KEYS[unsafe { LAST_SHAPE } as usize],
            k => k,
        }
    }

    /// a glass panel over what is behind `rect` (the live screen or the frozen picture, drawings included)
    fn glass_panel(&self, g: &Graphics, rect: R, rad: f32) {
        if rect.w < 1 || rect.h < 1 { return; }
        let cached = self.glass_cache.borrow().iter().any(|(k, _)| *k == rect);
        if !cached {
            let area = rect.inflate(self.s(40.0), self.s(40.0)).intersect(&self.full());
            if area.is_empty() { glass::panel(g, rect, rad, None, self.th.bar); return; }
            let src = if self.live { self.live_source(area) } else { self.canvas.clone_area(area, FMT_PARGB32) };
            let b = glass::blurred(&src, area, rect);
            self.glass_cache.borrow_mut().push((rect, b));
        }
        let cache = self.glass_cache.borrow();
        let bg = cache.iter().find(|(k, _)| *k == rect).map(|(_, b)| b);
        glass::panel(g, rect, rad, bg, self.th.bar);
    }

    fn hint(&self) -> String { f("hint", &["S", "Ctrl+C", "Tab", "Esc"]) }

    // ---------------------------------------------------------- toolbar drawing
    fn draw_frame(&self, g: &Graphics, rect: R) {
        let rad = self.s(18.0).min(rect.h.min(rect.w) / 2);
        for i in (1..=3).rev() {
            let sh = rect.inflate(self.s((i * 2) as f32), self.s((i * 2) as f32)).offset(0, self.s(4.0));
            g.fill_path(&Brush::solid(argb(18, 0, 0, 0)), &round_r(sh, (rad + self.s((i * 2) as f32)) as f32));
        }
        let gr = rect.inflate(self.s(2.0), self.s(2.0));
        g.path(&Pen::new(with_alpha((70.0 + 150.0 * self.pulse) as i32, self.th.frame), (2.0 * self.scale).max(1.5)),
            &round_r(gr, (rad + self.s(2.0)) as f32));
        self.glass_panel(g, rect, rad as f32);
    }

    fn draw_toolbar(&self, g: &Graphics) {
        self.draw_frame(g, self.bar_rect);
        let grip = self.grip_rect();
        let gs = self.s(18.0) as f32;
        icons::draw(g, if self.vertical { "gripH" } else { "grip" },
            RectF { x: grip.x as f32 + (grip.w as f32 - gs) / 2.0, y: grip.y as f32 + (grip.h as f32 - gs) / 2.0, w: gs, h: gs },
            with_alpha(if self.hover_grip || self.dragging_bar { 220 } else { 120 }, self.th.fg), 2.0);
        let pn = Pen::new(self.th.border, 1.0);
        for s in &self.sep_l {
            if self.vertical {
                let y = (self.bar_rect.y + s) as f32;
                g.line(&pn, (self.bar_rect.x + self.s(12.0)) as f32, y, (self.bar_rect.right() - self.s(12.0)) as f32, y);
            } else {
                let x = (self.bar_rect.x + s) as f32;
                g.line(&pn, x, (self.bar_rect.y + self.s(12.0)) as f32, x, (self.bar_rect.bottom() - self.s(12.0)) as f32);
            }
        }
        for (i, bt) in self.btns.iter().enumerate() {
            let sel = self.is_selected(bt);
            let hot = i as i32 == self.hover;
            let br = bt.r.inflate(-self.s(1.0), -self.s(1.0));
            let open = matches!(&self.pop, Some(p) if p.anchor == i);
            if sel { g.fill_path(&Brush::solid(self.th.accent), &round_r(br, self.s(9.0) as f32)); }
            else if hot || open { g.fill_path(&Brush::solid(self.th.hover), &round_r(br, self.s(9.0) as f32)); }
            self.draw_btn(g, bt, sel, hot);
        }
    }

    /// the tip next to the bar: flash message, hovered button, or the hint (first openings only)
    fn draw_bar_tip(&self, g: &Graphics) {
        if self.pop.is_some() || self.slide.is_some() { return; }
        let (label, key) = match &self.flash {
            Some(fl) => (fl.clone(), None),
            None if self.dragging_bar => match self.ghost { Some(_) => (t("rotate"), None), None => (t("move"), None) },
            None if self.hover_grip => (t("move"), None),
            None if self.hover >= 0 => self.tip_for(&self.btns[self.hover as usize]),
            None if self.show_hint && !self.interact => (self.hint(), None),
            None => return,
        };
        self.draw_tip(g, &label, key.as_deref());
    }

    /// minimized toolbar: one small button with the current tool and color
    fn draw_pill(&self, g: &Graphics) {
        let pr = self.pill_rect();
        self.draw_frame(g, pr);
        let pad = self.s(6.0);
        let inner = pr.inflate(-pad, -pad).inflate(-self.s(1.0), -self.s(1.0));
        let bg = if self.hover_pill || self.pill_dragging { crate::settings::blend(self.th.accent, self.th.bar, 0.15) } else { self.th.accent };
        g.fill_path(&Brush::solid(bg), &round_r(inner, self.s(9.0) as f32));
        let isz = self.s(20.0) as f32;
        let bx = RectF { x: pr.x as f32 + (pr.w as f32 - isz) / 2.0, y: pr.y as f32 + (pr.h as f32 - isz) / 2.0, w: isz, h: isz };
        icons::draw(g, if self.interact { "pointer" } else { TOOL_KEYS[self.tool() as usize] }, bx, self.th.accent_fg, 1.9);
        if !self.interact {
            let d = self.s(10.0);
            let dot = r(inner.right() - d - self.s(2.0), inner.bottom() - d - self.s(2.0), d, d);
            g.fill_ellipse_i(&Brush::solid(self.cur_color()), dot);
            g.ellipse_i(&Pen::new(self.th.accent_fg, (1.5 * self.scale).max(1.0)), dot);
        }
        if let Some(fl) = &self.flash { self.draw_tip(g, fl, None); }
        else if self.hover_pill && !self.pill_dragging { self.draw_tip(g, &t("expand"), None); }
    }

    fn draw_btn(&self, g: &Graphics, bt: &Btn, sel: bool, hot: bool) {
        let rr = bt.r;
        let fg = if sel { self.th.accent_fg } else { with_alpha(if hot { 255 } else { 210 }, self.th.fg) };
        if bt.kind == "style" {
            // current color, with a dot as big as the current thickness
            let d = self.s(22.0);
            let c = r(rr.x + (rr.w - d) / 2, rr.y + (rr.h - d) / 2, d, d);
            let col = self.cur_color();
            g.fill_ellipse_i(&Brush::solid(col), c);
            g.ellipse_i(&Pen::new(with_alpha(90, self.th.fg), 1.0), c);
            let w = self.cur_width().clamp(3.0, (d - self.s(8.0)) as f32);
            let inner = if lum(col) > 150 { argb(200, 20, 20, 26) } else { argb(230, 255, 255, 255) };
            g.fill_ellipse(&Brush::solid(inner), c.x as f32 + (d as f32 - w) / 2.0, c.y as f32 + (d as f32 - w) / 2.0, w, w);
            return;
        }
        let isz = self.s(20.0) as f32;
        let bx = RectF { x: rr.x as f32 + (rr.w as f32 - isz) / 2.0, y: rr.y as f32 + (rr.h as f32 - isz) / 2.0, w: isz, h: isz };
        icons::draw(g, self.icon_for(bt), bx, fg, 1.9);
        if bt.kind == "stickers" {
            let isz = self.s(22.0) as f32;
            let bx = RectF { x: rr.x as f32 + (rr.w as f32 - isz) / 2.0, y: rr.y as f32 + (rr.h as f32 - isz) / 2.0, w: isz, h: isz };
            stickers::icon(g, unsafe { STICKER }, bx, self.cur_color(), &self.text_family);
            let k = self.s(5.0) as f32;
            let (x, y) = ((rr.right() - self.s(5.0)) as f32, (rr.bottom() - self.s(5.0)) as f32);
            g.fill_polygon(&Brush::solid(with_alpha(170, if sel { self.th.accent_fg } else { self.th.fg })), &[pf(x, y - k), pf(x, y), pf(x - k, y)]);
            return;
        }
        if bt.kind == "shapes" {
            // small corner triangle: more shapes inside
            let k = self.s(5.0) as f32;
            let (x, y) = ((rr.right() - self.s(5.0)) as f32, (rr.bottom() - self.s(5.0)) as f32);
            g.fill_polygon(&Brush::solid(with_alpha(170, if sel { self.th.accent_fg } else { self.th.fg })), &[pf(x, y - k), pf(x, y), pf(x - k, y)]);
        }
    }

    /// amber "paused" label on the bar while the background is static
    fn draw_badge(&self, g: &Graphics) {
        if self.live || !self.toolbar_visible { return; }
        g.text_hint(TEXT_AA_GRIDFIT);
        let font = Font::new(&self.ui_bold_family, self.s(11.0) as f32, STYLE_BOLD, UNIT_PIXEL);
        let label = utf16(&t("badgeStatic"));
        let (mw, mh) = g.measure(&label, &font);
        let ic = self.s(9.0);
        let (w, h) = (mw as i32 + ic + self.s(18.0), mh as i32 + self.s(4.0));
        let bx = self.box_rect();
        let rr = if self.vertical || self.collapsed() { r(bx.x + bx.w / 2 - w / 2, bx.y - h / 2 - self.s(2.0), w, h) }
            else { r(bx.right() - w - self.s(14.0), bx.y - h / 2 - self.s(2.0), w, h) };
        let p = round_r(rr, h as f32 / 2.0);
        g.fill_path(&Brush::solid(self.th.accent), &p);
        let dark = self.th.accent_fg;
        let (x0, cy) = (rr.x + self.s(8.0), rr.y + rr.h / 2);
        let bw = (ic / 3).max(2);
        g.fill_rect_i(&Brush::solid(dark), r(x0, cy - ic / 2, bw, ic));
        g.fill_rect_i(&Brush::solid(dark), r(x0 + ic - bw, cy - ic / 2, bw, ic));
        g.string(&label, &font, &Brush::solid(dark), (x0 + ic + self.s(4.0)) as f32, (rr.y + self.s(2.0)) as f32);
    }

    /// a key drawn as a keycap; returns its width
    fn draw_key(&self, g: &Graphics, key: &str, x: i32, cy: i32, fg: u32) -> i32 {
        let kw = utf16(key);
        let (mw, mh) = g.measure(&kw, &self.tip_font);
        let (w, h) = (mw as i32 + self.s(8.0), mh as i32 + self.s(2.0));
        let rr = r(x, cy - h / 2, w, h);
        let p = round_r(rr, self.s(5.0) as f32);
        g.fill_path(&Brush::solid(with_alpha(34, fg)), &p);
        g.path(&Pen::new(with_alpha(70, fg), 1.0), &p);
        g.string(&kw, &self.tip_font, &Brush::solid(fg), (x + self.s(4.0)) as f32, (rr.y + self.s(1.0)) as f32);
        w
    }

    fn key_width(&self, g: &Graphics, key: &str) -> i32 {
        let (mw, _) = g.measure(&utf16(key), &self.tip_font);
        mw as i32 + self.s(8.0)
    }

    fn draw_tip(&self, g: &Graphics, tip: &str, key: Option<&str>) {
        let mr = self.monitor_rect;
        if !self.toolbar_visible || self.snip.is_some() {
            self.draw_tip_at(g, tip, key, mr.x + mr.w / 2, Some(mr.y + self.s(16.0)), None);
        } else {
            let bx = self.box_rect();
            self.draw_tip_at(g, tip, key, bx.x + bx.w / 2, None, Some(bx));
        }
    }

    /// pill-shaped tip (label + keycap) centered on cx; at y, or next to `anchor`
    fn draw_tip_at(&self, g: &Graphics, tip: &str, key: Option<&str>, cx: i32, y: Option<i32>, anchor: Option<R>) {
        g.text_hint(TEXT_AA_GRIDFIT);
        let tw = utf16(tip);
        let (mw, mh) = g.measure(&tw, &self.tip_font);
        let kw = key.map(|k| self.key_width(g, k) + self.s(8.0)).unwrap_or(0);
        let w = mw as i32 + kw + self.s(24.0);
        let h = mh as i32 + self.s(10.0);
        let mr = self.monitor_rect;
        let hov = if self.hover >= 0 && !self.collapsed() { Some(self.btns[self.hover as usize].r) } else { None };
        let (x, y) = match (y, anchor) {
            (Some(y), _) => (cx - w / 2, y),
            (None, Some(a)) if self.vertical => {
                let right = a.x + a.w / 2 < mr.x + mr.w / 2;
                let x = if right { a.right() + self.s(10.0) } else { a.x - self.s(10.0) - w };
                let cy = hov.map(|b| b.y + b.h / 2).unwrap_or(a.y + a.h / 2);
                (x, (cy - h / 2).max(mr.y + self.s(4.0)).min(mr.bottom() - h - self.s(4.0)))
            }
            (None, Some(a)) => {
                let above = a.y + a.h / 2 > mr.y + mr.h / 2;
                let y = if above { a.y - self.s(10.0) - h } else { a.bottom() + self.s(10.0) };
                let cx = hov.map(|b| b.x + b.w / 2).unwrap_or(cx);
                ((cx - w / 2).max(mr.x + self.s(4.0)).min(mr.right() - w - self.s(4.0)), y)
            }
            _ => (cx - w / 2, 0),
        };
        let rr = r(x, y, w, h);
        self.glass_panel(g, rr, h as f32 / 2.0);
        g.string(&tw, &self.tip_font, &Brush::solid(with_alpha(if self.flash.is_some() { 255 } else { 225 }, self.th.fg)),
            (rr.x + self.s(12.0)) as f32, (rr.y + self.s(5.0)) as f32);
        if let Some(k) = key { self.draw_key(g, k, rr.x + self.s(12.0) + mw as i32 + self.s(8.0), rr.y + rr.h / 2, self.th.fg); }
    }

    // ---------------------------------------------------------- popovers
    fn close_pop(&mut self) {
        if self.pop.is_some() {
            let a = self.bar_area();
            self.pop = None;
            self.pop_hover = -1;
            self.invalidate(a);
        }
    }

    /// puts a w x h panel next to button `anchor`, on the side facing the middle of the screen
    fn place_pop(&self, anchor: R, w: i32, h: i32) -> R {
        let mr = self.monitor_rect;
        let gap = self.s(10.0);
        let b = self.bar_rect;
        let m = self.s(4.0);
        if self.vertical {
            let x = if b.x + b.w / 2 < mr.x + mr.w / 2 { b.right() + gap } else { b.x - gap - w };
            r(x, (anchor.y + anchor.h / 2 - h / 2).clamp(mr.y + m, (mr.bottom() - h - m).max(mr.y + m)), w, h)
        } else {
            let y = if b.y + b.h / 2 < mr.y + mr.h / 2 { b.bottom() + gap } else { b.y - gap - h };
            r((anchor.x + anchor.w / 2 - w / 2).clamp(mr.x + m, (mr.right() - w - m).max(mr.x + m)), y, w, h)
        }
    }

    fn open_pop(&mut self, kind: PopKind, btn: usize) {
        if matches!(&self.pop, Some(p) if p.kind == kind) { self.close_pop(); return; }
        self.close_pop();
        let anchor = self.btns[btn].r;
        let pop = match kind {
            PopKind::Style => {
                let (c, g8, g4, p) = (self.s(32.0), self.s(8.0), self.s(4.0), self.s(12.0));
                let cw = 4 * c + 3 * g8;
                let ww = 5 * c + 4 * g4;
                let inner = cw.max(ww);
                let (w, h) = (inner + 2 * p, p + 2 * c + g8 + self.s(17.0) + c + p);
                let pr = self.place_pop(anchor, w, h);
                let mut items = Vec::new();
                let x0 = pr.x + p + (inner - cw) / 2;
                for i in 0..PALETTE.len() {
                    let (row, col) = ((i / 4) as i32, (i % 4) as i32);
                    items.push(PopItem { r: r(x0 + col * (c + g8), pr.y + p + row * (c + g8), c, c), act: Act::Color(i), cell: false });
                }
                let wx = pr.x + p + (inner - ww) / 2;
                let wy = pr.y + p + 2 * c + g8 + self.s(17.0);
                for i in 0..WIDTHS.len() { items.push(PopItem { r: r(wx + i as i32 * (c + g4), wy, c, c), act: Act::Width(i), cell: false }); }
                Pop { kind, anchor: btn, r: pr, items }
            }
            PopKind::Stickers => {
                let (c, g6, p) = (self.s(40.0), self.s(6.0), self.s(12.0));
                let gw = 5 * c + 4 * g6;
                let (w, h) = (gw + 2 * p, p + 2 * c + g6 + self.s(30.0) + p);
                let pr = self.place_pop(anchor, w, h);
                let mut items = Vec::new();
                for k in 0..stickers::COUNT {
                    let (row, col) = ((k / 5) as i32, (k % 5) as i32);
                    items.push(PopItem { r: r(pr.x + p + col * (c + g6), pr.y + p + row * (c + g6), c, c), act: Act::Sticker(k), cell: true });
                }
                Pop { kind, anchor: btn, r: pr, items }
            }
            PopKind::Shapes | PopKind::More | PopKind::Quick => {
                let acts: Vec<Act> = if kind == PopKind::Shapes {
                    vec![Act::Shape(Tool::Line), Act::Shape(Tool::Rect), Act::Shape(Tool::Ellipse)]
                } else {
                    vec![Act::Static, Act::Board, Act::Redo, Act::Clear, Act::Sep, Act::Copy, Act::Save, Act::Sep, Act::Vertical, Act::Keys, Act::Settings]
                };
                let probe = Bitmap::new(1, 1, FMT_PARGB32);
                let g = Graphics::from_image(&probe);
                g.text_hint(TEXT_AA_GRIDFIT);
                let mut lw = 0;
                let mut kw = 0;
                for a in &acts {
                    let (label, key, _, _) = self.act_info(*a);
                    lw = lw.max(g.measure(&utf16(&label), &self.tip_font).0 as i32);
                    if let Some(k) = key { kw = kw.max(self.key_width(&g, &k)); }
                }
                let toggles = acts.iter().any(|a| matches!(a, Act::Static | Act::Vertical | Act::Board));
                let (row, sep, p) = (self.s(32.0), self.s(9.0), self.s(6.0));
                let w = p + self.s(38.0) + lw + self.s(20.0) + kw + if toggles { self.s(40.0) } else { 0 } + self.s(12.0) + p;
                let h = p * 2 + acts.iter().map(|a| if *a == Act::Sep { sep } else { row }).sum::<i32>();
                let pr = self.place_pop(anchor, w, h);
                let mut y = pr.y + p;
                let mut items = Vec::new();
                for a in acts {
                    let hh = if a == Act::Sep { sep } else { row };
                    items.push(PopItem { r: r(pr.x + p, y, w - 2 * p, hh), act: a, cell: false });
                    y += hh;
                }
                Pop { kind, anchor: btn, r: pr, items }
            }
        };
        self.pop = Some(pop);
        self.pop_hover = -1;
        self.invalidate_bar();
    }

    /// right click on the drawing: tools, colors, thickness and actions next to the mouse
    fn open_quick(&mut self, at: Point) {
        self.close_pop();
        let (cell, g6, c, g8, g4, p, sep) = (self.s(34.0), self.s(6.0), self.s(32.0), self.s(8.0), self.s(4.0), self.s(12.0), self.s(17.0));
        let tw = 5 * cell + 4 * g6;
        let cw = 4 * c + 3 * g8;
        let ww = 5 * c + 4 * g4;
        let inner = tw.max(cw).max(ww);
        let h = p + (2 * cell + g6) + sep + (2 * c + g8) + sep + c + sep + cell + p;
        let w = inner + 2 * p;
        let mr = self.monitor_rect;
        let m = self.s(4.0);
        let x = if at.x + 4 + w <= mr.right() - m { at.x + 4 } else { at.x - 4 - w };
        let y = if at.y + 4 + h <= mr.bottom() - m { at.y + 4 } else { at.y - 4 - h };
        let pr = r(x.clamp(mr.x + m, (mr.right() - w - m).max(mr.x + m)), y.clamp(mr.y + m, (mr.bottom() - h - m).max(mr.y + m)), w, h);
        let mut items = Vec::new();
        let mut y = pr.y + p;
        let tools = [Tool::Pen, Tool::Marker, Tool::Arrow, Tool::Line, Tool::Rect, Tool::Ellipse, Tool::Text, Tool::Censor, Tool::Sticker];
        let x0 = pr.x + p + (inner - tw) / 2;
        for (i, tl) in tools.iter().enumerate() {
            let (row, col) = ((i / 5) as i32, (i % 5) as i32);
            items.push(PopItem { r: r(x0 + col * (cell + g6), y + row * (cell + g6), cell, cell), act: Act::Tool(*tl), cell: true });
        }
        y += 2 * cell + g6 + sep;
        let x0 = pr.x + p + (inner - cw) / 2;
        for i in 0..PALETTE.len() {
            let (row, col) = ((i / 4) as i32, (i % 4) as i32);
            items.push(PopItem { r: r(x0 + col * (c + g8), y + row * (c + g8), c, c), act: Act::Color(i), cell: false });
        }
        y += 2 * c + g8 + sep;
        let x0 = pr.x + p + (inner - ww) / 2;
        for i in 0..WIDTHS.len() { items.push(PopItem { r: r(x0 + i as i32 * (c + g4), y, c, c), act: Act::Width(i), cell: false }); }
        y += c + sep;
        let x0 = pr.x + p + (inner - tw) / 2;
        for (i, a) in [Act::Undo, Act::Redo, Act::Clear, Act::Snip].iter().enumerate() {
            items.push(PopItem { r: r(x0 + i as i32 * (cell + g6), y, cell, cell), act: *a, cell: true });
        }
        self.pop = Some(Pop { kind: PopKind::Quick, anchor: usize::MAX, r: pr, items });
        self.pop_hover = -1;
        self.invalidate_bar();
    }

    /// label, key, icon, toggle state
    fn act_info(&self, a: Act) -> (String, Option<String>, &'static str, Option<bool>) {
        match a {
            Act::Shape(Tool::Line) => (t("line"), Some("L".into()), "line", None),
            Act::Shape(Tool::Rect) => (t("rect"), Some("R".into()), "rect", None),
            Act::Shape(_) => (t("ellipse"), Some("E".into()), "ellipse", None),
            Act::Static => (t("live"), Some("F".into()), "static", Some(!self.live)),
            Act::Board => (t("board"), Some("W".into()), "board", Some(self.whiteboard)),
            Act::Redo => (t("redo"), Some("Ctrl+Y".into()), "redo", None),
            Act::Clear => (t("clear"), Some("Del".into()), "trash", None),
            Act::Copy => (t("copy"), Some("Ctrl+C".into()), "copy", None),
            Act::Save => (t("save"), Some("Ctrl+S".into()), "save", None),
            Act::Vertical => (t("rotate"), Some("V".into()), "rotate", Some(self.vertical)),
            Act::Keys => (t("hTitle"), Some("?".into()), "help", None),
            Act::Settings => (t("settings"), None, "settings", None),
            Act::Tool(tl) => (t(TOOL_KEYS[tl as usize]), Some(TOOL_LETTERS[tl as usize].into()), TOOL_KEYS[tl as usize], None),
            Act::Undo => (t("undo"), Some("Ctrl+Z".into()), "undo", None),
            Act::Sticker(k) => (t(stickers::NAMES[k]), None, "sticker", None),
            Act::Snip => (t("snip"), Some("S".into()), "snip", None),
            _ => (String::new(), None, "", None),
        }
    }

    fn draw_pop(&self, g: &Graphics) {
        let Some(pop) = &self.pop else { return };
        let rad = self.s(12.0) as f32;
        for i in (1..=3).rev() {
            let k = self.s((i * 3) as f32);
            g.fill_path(&Brush::solid(argb(16, 0, 0, 0)), &round_r(pop.r.inflate(k, k).offset(0, self.s(4.0)), rad + k as f32));
        }
        self.glass_panel(g, pop.r, rad);
        g.text_hint(TEXT_AA_GRIDFIT);
        if pop.kind == PopKind::Stickers {
            let k = match pop.items.get(self.pop_hover.max(0) as usize) { Some(PopItem { act: Act::Sticker(k), .. }) if self.pop_hover >= 0 => *k, _ => unsafe { STICKER } };
            let label = utf16(&t(stickers::NAMES[k]));
            let (mw, _) = g.measure(&label, &self.tip_font);
            let y = pop.r.bottom() - self.s(12.0) - self.s(24.0);
            g.string(&label, &self.tip_font, &Brush::solid(with_alpha(220, self.th.fg)), pop.r.x as f32 + (pop.r.w as f32 - mw) / 2.0, y as f32 + self.s(3.0) as f32);
        }
        if pop.kind == PopKind::Quick {
            // thin lines between tools / colors / thickness / actions
            let pn = Pen::new(self.th.border, 1.0);
            let mut last_y = None;
            for it in &pop.items {
                let group = match it.act { Act::Tool(_) => 0, Act::Color(_) => 1, Act::Width(_) => 2, _ => 3 };
                if let Some((g0, yb)) = last_y {
                    if g0 != group {
                        let y = ((yb + it.r.y) / 2) as f32;
                        g.line(&pn, (pop.r.x + self.s(12.0)) as f32, y, (pop.r.right() - self.s(12.0)) as f32, y);
                    }
                }
                last_y = Some((group, it.r.bottom()));
            }
        }
        for (i, it) in pop.items.iter().enumerate() {
            let hot = i as i32 == self.pop_hover;
            if it.cell {
                let sel = matches!(it.act, Act::Tool(tl) if tl == self.tool() && !self.interact);
                if sel { g.fill_path(&Brush::solid(self.th.accent), &round_r(it.r, self.s(9.0) as f32)); }
                else if hot { g.fill_path(&Brush::solid(self.th.hover), &round_r(it.r, self.s(9.0) as f32)); }
                if let Act::Sticker(k) = it.act {
                    let sel = k == unsafe { STICKER } && self.tool() == Tool::Sticker;
                    if sel { g.fill_path(&Brush::solid(self.th.hover), &round_r(it.r, self.s(10.0) as f32)); g.path(&Pen::new(self.th.accent, (2.0 * self.scale).max(1.5)), &round_r(it.r, self.s(10.0) as f32)); }
                    else if hot { g.fill_path(&Brush::solid(self.th.hover), &round_r(it.r, self.s(10.0) as f32)); }
                    let isz = self.s(if hot { 30.0 } else { 28.0 }) as f32;
                    stickers::icon(g, k, RectF { x: it.r.x as f32 + (it.r.w as f32 - isz) / 2.0, y: it.r.y as f32 + (it.r.h as f32 - isz) / 2.0, w: isz, h: isz }, self.cur_color(), &self.text_family);
                    continue;
                }
                let (_, _, icon, _) = self.act_info(it.act);
                let isz = self.s(20.0) as f32;
                let fg = if sel { self.th.accent_fg } else { with_alpha(if hot { 255 } else { 215 }, self.th.fg) };
                icons::draw(g, icon, RectF { x: it.r.x as f32 + (it.r.w as f32 - isz) / 2.0, y: it.r.y as f32 + (it.r.h as f32 - isz) / 2.0, w: isz, h: isz }, fg, 1.9);
                continue;
            }
            match it.act {
                Act::Color(ci) => {
                    let sel = ci == unsafe { COLOR_IDX };
                    let d = if hot || sel { it.r.w } else { it.r.w - self.s(4.0) };
                    let c = r(it.r.x + (it.r.w - d) / 2, it.r.y + (it.r.h - d) / 2, d, d);
                    g.fill_ellipse_i(&Brush::solid(PALETTE[ci]), c);
                    g.ellipse_i(&Pen::new(with_alpha(80, self.th.fg), 1.0), c);
                    if sel { g.ellipse_i(&Pen::new(self.th.fg, (2.0 * self.scale).max(1.5)), c.inflate(self.s(3.0), self.s(3.0))); }
                }
                Act::Width(wi) => {
                    let sel = (WIDTHS[wi] - unsafe { WIDTH }).abs() < 0.3;
                    if sel || hot { g.fill_path(&Brush::solid(if sel { self.th.hover } else { with_alpha(20, self.th.fg) }), &round_r(it.r, self.s(8.0) as f32)); }
                    let d = (WIDTHS[wi] * (self.scale * 0.85).max(1.0)).max(3.0).min((it.r.w - self.s(6.0)) as f32);
                    let (x, y) = (it.r.x as f32 + (it.r.w as f32 - d) / 2.0, it.r.y as f32 + (it.r.h as f32 - d) / 2.0);
                    g.fill_ellipse(&Brush::solid(self.cur_color()), x, y, d, d);
                    g.ellipse(&Pen::new(with_alpha(80, self.th.fg), 1.0), x, y, d, d);
                }
                Act::Sep => {
                    let y = (it.r.y + it.r.h / 2) as f32;
                    g.line(&Pen::new(self.th.border, 1.0), (it.r.x + self.s(6.0)) as f32, y, (it.r.right() - self.s(6.0)) as f32, y);
                }
                a => {
                    let (label, key, icon, toggle) = self.act_info(a);
                    let sel = matches!(a, Act::Shape(s) if s == self.tool() && !self.interact);
                    if sel { g.fill_path(&Brush::solid(self.th.accent), &round_r(it.r, self.s(8.0) as f32)); }
                    else if hot { g.fill_path(&Brush::solid(self.th.hover), &round_r(it.r, self.s(8.0) as f32)); }
                    let fg = if sel { self.th.accent_fg } else { self.th.fg };
                    let isz = self.s(18.0) as f32;
                    icons::draw(g, icon, RectF { x: (it.r.x + self.s(10.0)) as f32, y: it.r.y as f32 + (it.r.h as f32 - isz) / 2.0, w: isz, h: isz }, fg, 1.9);
                    let lw = utf16(&label);
                    let (_, mh) = g.measure(&lw, &self.tip_font);
                    g.string(&lw, &self.tip_font, &Brush::solid(fg), (it.r.x + self.s(38.0)) as f32, it.r.y as f32 + (it.r.h as f32 - mh) / 2.0);
                    let mut right = it.r.right() - self.s(10.0);
                    if let Some(on) = toggle {
                        let (sw, sh) = (self.s(28.0), self.s(16.0));
                        let sr = r(right - sw, it.r.y + (it.r.h - sh) / 2, sw, sh);
                        g.fill_path(&Brush::solid(if on { self.th.accent } else { with_alpha(60, self.th.fg) }), &round_r(sr, sh as f32 / 2.0));
                        let k = sh - self.s(4.0);
                        let kx = if on { sr.right() - k - self.s(2.0) } else { sr.x + self.s(2.0) };
                        g.fill_ellipse_i(&Brush::solid(if on { self.th.accent_fg } else { self.th.fg }), r(kx, sr.y + self.s(2.0), k, k));
                        right = sr.x - self.s(10.0);
                    }
                    if let Some(k) = key {
                        let kw = self.key_width(g, &k);
                        self.draw_key(g, &k, right - kw, it.r.y + it.r.h / 2, with_alpha(if sel { 255 } else { 190 }, fg));
                    }
                }
            }
        }
    }

    fn pop_hit(&self, x: i32, y: i32) -> i32 {
        match &self.pop {
            Some(p) => p.items.iter().position(|it| it.act != Act::Sep && it.r.contains(x, y)).map(|i| i as i32).unwrap_or(-1),
            None => -1,
        }
    }

    fn do_act(&mut self, a: Act) {
        match a {
            Act::Color(i) => { self.set_color(i); self.invalidate_bar(); return; }
            Act::Width(i) => { self.set_width(WIDTHS[i]); self.invalidate_bar(); return; }
            _ => {}
        }
        self.close_pop();
        match a {
            Act::Shape(s) => { unsafe { LAST_SHAPE = s; } self.set_tool(s); }
            Act::Tool(tl) => self.set_tool(tl),
            Act::Sticker(k) => { unsafe { STICKER = k; } self.set_tool(Tool::Sticker); }
            Act::Undo => self.undo(),
            Act::Snip => { self.enter_snip(false); return; }
            Act::Static => self.toggle_live(),
            Act::Board => { if self.interact { self.set_interact(false); } self.toggle_board(); }
            Act::Redo => self.redo_(),
            Act::Clear => self.clear_all(),
            Act::Copy => self.copy_to_clipboard(),
            Act::Save => self.save_png(),
            Act::Vertical => { let v = !self.vertical; self.set_vertical(v); self.save_bar_pos(); }
            Act::Keys => self.toggle_keys(),
            Act::Settings => { self.open_settings(); return; }
            _ => {}
        }
        self.invalidate_bar();
    }

    fn click_btn(&mut self, i: usize) {
        let (kind, index) = (self.btns[i].kind, self.btns[i].index);
        match kind {
            "pointer" => { let on = !self.interact; self.close_pop(); self.set_interact(on); }
            "tool" => { self.close_pop(); self.set_tool(TOOLS[index]); }
            "shapes" => {
                // first click picks the last shape, a click on the selected shape opens the list
                if Self::is_shape(self.tool()) && !self.interact { self.open_pop(PopKind::Shapes, i); }
                else { self.close_pop(); let s = unsafe { LAST_SHAPE }; self.set_tool(s); }
            }
            "stickers" => {
                if self.tool() == Tool::Sticker && !self.interact { self.open_pop(PopKind::Stickers, i); }
                else { self.close_pop(); self.set_tool(Tool::Sticker); }
            }
            "style" => self.open_pop(PopKind::Style, i),
            "more" => self.open_pop(PopKind::More, i),
            "undo" => { self.close_pop(); self.undo(); }
            "snip" => { self.close_pop(); self.enter_snip(false); return; }
            "collapse" => { self.set_collapsed(true); return; }
            "close" => { close(); return; }
            _ => {}
        }
        self.invalidate_bar();
    }

    // ---------------------------------------------------------- shortcut map ("?")
    fn toggle_keys(&mut self) {
        if self.interact { self.set_interact(false); }
        self.close_pop();
        self.keys_sheet = !self.keys_sheet;
        let mr = self.monitor_rect;
        self.invalidate(mr);
    }

    fn keys_rows(&self) -> (Vec<(String, String)>, Vec<(String, String)>) {
        let hk = crate::tray::active_hotkey_text().unwrap_or_default();
        let a: Vec<(String, String)> = vec![
            ("P".into(), t("pen")), ("H".into(), t("marker")), ("A".into(), t("arrow")), ("L".into(), t("line")),
            ("R".into(), t("rect")), ("E".into(), t("ellipse")), ("T".into(), t("text")), ("C".into(), t("censor")), ("K".into(), t("sticker")),
            ("I".into(), t("interact")), ("1–8".into(), t("style")), ("+ / −".into(), t("width")),
        ];
        let b: Vec<(String, String)> = vec![
            ("Ctrl+Z".into(), t("undo")), ("Ctrl+Y".into(), t("redo")), ("Del".into(), t("clear")), ("W".into(), t("board")),
            ("F".into(), t("live")), ("S".into(), t("snip")), ("Ctrl+C".into(), t("copy")), ("Ctrl+S".into(), t("save")),
            ("V".into(), t("rotate")), ("Tab".into(), t("hideBar")), (hk, t("trayDraw")),
        ];
        (a, b)
    }

    fn draw_keys(&self, g: &Graphics) {
        let mr = self.monitor_rect;
        g.text_hint(TEXT_AA_GRIDFIT);
        let title_font = Font::new(&self.ui_bold_family, self.s(18.0) as f32, STYLE_BOLD, UNIT_PIXEL);
        let (ca, cb) = self.keys_rows();
        let col_w = |rows: &Vec<(String, String)>| -> (i32, i32) {
            let kw = rows.iter().map(|(k, _)| self.key_width(g, k)).max().unwrap_or(0);
            let lw = rows.iter().map(|(_, l)| g.measure(&utf16(l), &self.tip_font).0 as i32).max().unwrap_or(0);
            (kw, lw)
        };
        let (ka, la) = col_w(&ca);
        let (kb, lb) = col_w(&cb);
        let (p, row, gap) = (self.s(24.0), self.s(30.0), self.s(36.0));
        let foot = [t("hShift"), format!("?  ·  Esc   →   {}", t("close"))];
        let w = p * 2 + ka + self.s(12.0) + la + gap + kb + self.s(12.0) + lb;
        let rows = ca.len().max(cb.len()) as i32;
        let h = p + self.s(34.0) + rows * row + self.s(14.0) + foot.len() as i32 * self.s(22.0) + p;
        let rr = r(mr.x + (mr.w - w) / 2, mr.y + (mr.h - h) / 2, w, h);
        for i in (1..=4).rev() {
            let k = self.s((i * 4) as f32);
            g.fill_path(&Brush::solid(argb(16, 0, 0, 0)), &round_r(rr.inflate(k, k).offset(0, self.s(6.0)), (self.s(16.0) + k) as f32));
        }
        self.glass_panel(g, rr, self.s(16.0) as f32);
        g.string(&utf16(&t("hTitle")), &title_font, &Brush::solid(self.th.fg), (rr.x + p) as f32, (rr.y + p - self.s(4.0)) as f32);
        let y0 = rr.y + p + self.s(34.0);
        for (rows_, kw, x) in [(&ca, ka, rr.x + p), (&cb, kb, rr.x + p + ka + self.s(12.0) + la + gap)] {
            for (i, (k, l)) in rows_.iter().enumerate() {
                let cy = y0 + i as i32 * row + row / 2;
                if !k.is_empty() { self.draw_key(g, k, x, cy, self.th.fg); }
                let lw = utf16(l);
                let (_, mh) = g.measure(&lw, &self.tip_font);
                g.string(&lw, &self.tip_font, &Brush::solid(with_alpha(225, self.th.fg)), (x + kw + self.s(12.0)) as f32, cy as f32 - mh / 2.0);
            }
        }
        let mut fy = y0 + rows * row + self.s(14.0);
        for l in foot {
            g.string(&utf16(&l), &self.tip_font, &Brush::solid(with_alpha(160, self.th.fg)), (rr.x + p) as f32, fy as f32);
            fy += self.s(22.0);
        }
    }


    // ---------------------------------------------------------- tutorial
    /// the steps: text and the toolbar buttons it points at
    const TOUR: [(&'static str, &'static [&'static str]); 7] = [
        ("tourWelcome", &[]),
        ("tourTools", &["tool", "shapes", "stickers"]),
        ("tourStyle", &["style"]),
        ("tourPointer", &["pointer"]),
        ("tourSnip", &["snip"]),
        ("tourMore", &["more"]),
        ("tourEnd", &[]),
    ];

    pub fn start_tour(&mut self) {
        if self.interact { self.set_interact(false); }
        self.close_pop();
        self.snip = None;
        self.keys_sheet = false;
        self.toolbar_visible = true;
        if self.collapsed() { self.set_collapsed(false); }
        self.tour = Some(0);
        self.tour_hover = -1;
        self.invalidate_all();
    }

    /// extra cards after "Skip": the start-with-Windows question, and the note shown after "No"
    const ASK: usize = 100;
    const NOTE: usize = 101;

    /// a step with a counter and a highlight (not the two extra cards)
    fn tour_regular(i: usize) -> bool { i < Self::TOUR.len() }

    /// repaints the tutorial card: needed when its text changes but not its size
    fn invalidate_tour(&mut self) {
        if let Some((c, ..)) = self.tour_layout() { let k = self.s(30.0); self.invalidate(c.inflate(k, k)); }
    }

    /// "Skip": before closing, ask once whether InkPop should start with Windows
    fn skip_tour(&mut self) {
        self.tour = Some(Self::ASK);
        self.tour_hover = -1;
        self.invalidate_tour();
    }

    /// answer to the question: yes turns it on and closes; no turns it off and says where to change it
    fn answer_startup(&mut self, yes: bool) {
        crate::settings::set_startup(yes);
        if yes { self.end_tour(); } else { self.tour = Some(Self::NOTE); self.tour_hover = -1; self.invalidate_tour(); }
    }

    fn tour_step(&mut self, d: i32) {
        let Some(i) = self.tour else { return };
        match i {
            Self::ASK => { if d > 0 { self.answer_startup(true); } return; }
            Self::NOTE => { if d > 0 { self.end_tour(); } return; }
            _ => {}
        }
        let n = i as i32 + d;
        if n < 0 { return; }
        if n as usize >= Self::TOUR.len() { self.end_tour(); return; }
        self.tour = Some(n as usize);
        self.tour_hover = -1;
        self.invalidate_tour();
    }

    fn end_tour(&mut self) {
        self.tour = None;
        let st = crate::settings();
        st.tour_done = true;
        st.save();
        self.invalidate_all();
    }

    fn tour_text(&self, i: usize) -> String {
        let hk = crate::tray::active_hotkey_text().unwrap_or_else(|| crate::settings::hotkey_text(crate::settings().hot_mods, crate::settings().hot_key));
        match i {
            Self::ASK => f("tourAsk", &[&hk]),
            Self::NOTE => t("tourLater"),
            _ => f(Self::TOUR[i].0, &[&hk]),
        }
    }

    /// card, text box, highlight (the buttons the step is about), next button, skip button
    fn tour_layout(&self) -> Option<(R, R, Option<R>, R, R)> {
        let i = self.tour?;
        let mr = self.monitor_rect;
        let (w, pad, bh) = (self.s(360.0), self.s(18.0), self.s(34.0));
        let text = utf16(&self.tour_text(i));
        let probe = Bitmap::new(1, 1, FMT_PARGB32);
        let g = Graphics::from_image(&probe);
        g.text_hint(TEXT_AA_GRIDFIT);
        let fmt = StringFormat::new(0, 0, false, lang::rtl());
        let (_, th) = g.measure_in(&text, &self.tour_font, (w - 2 * pad) as f32, &fmt);
        // the welcome step also asks whether InkPop starts with Windows
        let extra = if i == 0 { self.s(46.0) } else { 0 };
        let h = pad + th.ceil() as i32 + self.s(16.0) + extra + bh + pad;
        let kinds: &[&str] = if Self::tour_regular(i) { Self::TOUR[i].1 } else { &[] };
        let hl = kinds.iter().filter_map(|k| {
            let rs: Vec<R> = self.btns.iter().filter(|b| b.kind == *k).map(|b| b.r).collect();
            rs.into_iter().reduce(|a, b| a.union(&b))
        }).reduce(|a, b| a.union(&b));
        // welcome and last step: next to the whole bar, without highlight
        let place = if self.toolbar_visible && !self.collapsed() { Some(hl.unwrap_or(self.bar_rect)) } else { hl };
        let card = match place {
            Some(a) => {
                let gap = self.s(16.0);
                let b = self.bar_rect;
                let m = self.s(8.0);
                if self.vertical {
                    let x = if b.x + b.w / 2 < mr.x + mr.w / 2 { b.right() + gap } else { b.x - gap - w };
                    r(x, (a.y + a.h / 2 - h / 2).clamp(mr.y + m, (mr.bottom() - h - m).max(mr.y + m)), w, h)
                } else {
                    let y = if b.y + b.h / 2 < mr.y + mr.h / 2 { b.bottom() + gap } else { b.y - gap - h };
                    r((a.x + a.w / 2 - w / 2).clamp(mr.x + m, (mr.right() - w - m).max(mr.x + m)), y, w, h)
                }
            }
            None => r(mr.x + (mr.w - w) / 2, mr.y + (mr.h - h) / 2, w, h),
        };
        let text_r = r(card.x + pad, card.y + pad, w - 2 * pad, th.ceil() as i32 + 2);
        let next_w = self.s(if i + 1 == Self::TOUR.len() { 150.0 } else { 96.0 });
        let next = r(card.right() - pad - next_w, card.bottom() - pad - bh, next_w, bh);
        let skip = r(next.x - self.s(8.0) - self.s(84.0), next.y, self.s(84.0), bh);
        Some((card, text_r, hl.map(|a| a.inflate(self.s(4.0), self.s(4.0))), next, skip))
    }

    fn draw_tour(&self, g: &Graphics) {
        let Some(i) = self.tour else { return };
        let Some((card, text_r, hl, next, skip)) = self.tour_layout() else { return };
        if let Some(a) = hl {
            let rad = self.s(12.0) as f32;
            g.path(&Pen::new(with_alpha(70, self.th.glow), self.s(6.0) as f32), &round_r(a, rad));
            g.path(&Pen::new(self.th.glow, (2.0 * self.scale).max(1.5)), &round_r(a, rad));
        }
        for k in (1..=4).rev() {
            let e = self.s((k * 4) as f32);
            g.fill_path(&Brush::solid(argb(14, 0, 0, 0)), &round_r(card.inflate(e, e).offset(0, self.s(6.0)), (self.s(16.0) + e) as f32));
        }
        self.glass_panel(g, card, self.s(16.0) as f32);
        g.text_hint(TEXT_AA_GRIDFIT);
        let fmt = StringFormat::new(0, 0, false, lang::rtl());
        g.string_in(&utf16(&self.tour_text(i)), &self.tour_font, &Brush::solid(self.th.fg),
            RectF { x: text_r.x as f32, y: text_r.y as f32, w: text_r.w as f32, h: text_r.h as f32 }, &fmt);
        let center = StringFormat::new(1, 1, true, lang::rtl());
        if let Some(row) = self.tour_startup_row() {
            if self.tour_hover == 2 { g.fill_path(&Brush::solid(self.th.hover), &round_r(row, self.s(9.0) as f32)); }
            let on = crate::settings::is_startup();
            let (sw, sh) = (self.s(40.0), self.s(22.0));
            let sr = r(row.right() - self.s(8.0) - sw, row.y + (row.h - sh) / 2, sw, sh);
            g.fill_path(&Brush::solid(if on { self.th.accent } else { with_alpha(70, self.th.fg) }), &round_r(sr, sh as f32 / 2.0));
            let k = sh - self.s(6.0);
            let kx = if on { sr.right() - k - self.s(3.0) } else { sr.x + self.s(3.0) };
            g.fill_ellipse_i(&Brush::solid(if on { self.th.accent_fg } else { WHITE }), r(kx, sr.y + self.s(3.0), k, k));
            let label = utf16(&f("sStartupCheck", &[settings::APP_NAME]));
            g.string_in(&label, &self.tip_font, &Brush::solid(self.th.fg),
                RectF { x: (row.x + self.s(8.0)) as f32, y: row.y as f32, w: (sr.x - row.x - self.s(16.0)) as f32, h: row.h as f32 }, &StringFormat::new(0, 1, true, lang::rtl()));
        }
        let counter = utf16(&if Self::tour_regular(i) { format!("{} / {}", i + 1, Self::TOUR.len()) } else { String::new() });
        g.string_in(&counter, &self.tip_font, &Brush::solid(with_alpha(150, self.th.fg)),
            RectF { x: card.x as f32 + self.s(18.0) as f32, y: next.y as f32, w: self.s(50.0) as f32, h: next.h as f32 }, &StringFormat::new(0, 1, true, lang::rtl()));
        // skip: a quiet text button; next: the primary button in the text color
        if self.tour_hover == 1 { g.fill_path(&Brush::solid(self.th.hover), &round_r(skip, self.s(9.0) as f32)); }
        if i + 1 < Self::TOUR.len() || i == Self::ASK {
            let skip_label = if i == Self::ASK { t("tourNo") } else { t("tourSkip") };
            g.string_in(&utf16(&skip_label), &self.tip_font, &Brush::solid(with_alpha(200, self.th.fg)),
                RectF { x: skip.x as f32, y: skip.y as f32, w: skip.w as f32, h: skip.h as f32 }, &center);
        }
        let nb = if self.tour_hover == 0 { crate::settings::blend(self.th.fg, self.th.bar, 0.12) } else { self.th.fg };
        g.fill_path(&Brush::solid(nb), &round_r(next, self.s(9.0) as f32));
        let label = match i {
            Self::ASK => t("tourYes"),
            Self::NOTE => t("tourOk"),
            _ if i + 1 == Self::TOUR.len() => t("tourDone"),
            _ => t("tourNext"),
        };
        g.string_in(&utf16(&label), &self.tour_font, &Brush::solid(self.th.bar),
            RectF { x: next.x as f32, y: next.y as f32, w: next.w as f32, h: next.h as f32 }, &center);
    }

    /// 0 next, 1 skip, -1 neither
    /// the "start with Windows" row of the welcome step
    fn tour_startup_row(&self) -> Option<R> {
        if self.tour != Some(0) { return None; }
        let (card, text_r, ..) = self.tour_layout()?;
        let pad = self.s(18.0);
        Some(r(card.x + pad - self.s(6.0), text_r.bottom() + self.s(10.0), card.w - 2 * pad + self.s(12.0), self.s(38.0)))
    }

    /// 0 next, 1 skip, 2 the startup switch, -1 none
    fn tour_hit(&self, x: i32, y: i32) -> i32 {
        if self.tour_startup_row().map(|r| r.contains(x, y)).unwrap_or(false) { return 2; }
        let Some((_, _, _, next, skip)) = self.tour_layout() else { return -1 };
        let last = self.tour.map(|i| i + 1 == Self::TOUR.len() || i == Self::NOTE).unwrap_or(false);
        if next.contains(x, y) { 0 } else if !last && skip.contains(x, y) { 1 } else { -1 }
    }

    fn set_collapsed(&mut self, on: bool) {
        self.close_pop();
        let before = self.bar_area();
        // keep the button under the mouse: the pill takes the place of the minimize button and vice versa
        let cb = self.btns.iter().find(|b| b.kind == "collapse").map(|b| b.l).unwrap_or_default();
        let ps = self.pill_size;
        let (left, top) = if on {
            (self.bar_rect.x + cb.x + cb.w / 2 - ps / 2, self.bar_rect.y + cb.y + cb.h / 2 - ps / 2)
        } else {
            let pr = self.pill_rect();
            (pr.x + pr.w / 2 - (cb.x + cb.w / 2), pr.y + pr.h / 2 - (cb.y + cb.h / 2))
        };
        unsafe { COLLAPSED = on; }
        self.hover = -1;
        self.hover_grip = false;
        self.hover_pill = on;
        self.place_bar(left, top);
        self.invalidate(before);
        self.invalidate_bar();
    }

    fn open_settings(&mut self) {
        self.commit_text();
        self.hover = -1;
        self.invalidate_bar();
        crate::tray::request_settings(self.hwnd);
    }

    fn after_settings(&mut self) {
        self.th = Theme::current();
        self.text_family = FontFamily::new(lang::ui_font());
        self.ui_bold_family = FontFamily::new(lang::brand_font_bold());
        self.tip_font = Font::new(&FontFamily::new(lang::brand_font()), self.s(13.0) as f32, STYLE_REGULAR, UNIT_PIXEL);
        self.layout_toolbar();
        self.invalidate_all();
        unsafe { SetForegroundWindow(self.hwnd); SetFocus(self.hwnd); }
    }

    fn set_tool(&mut self, tl: Tool) {
        if self.interact { self.set_interact(false); }
        if Self::is_shape(tl) { unsafe { LAST_SHAPE = tl; } }
        if tl != Tool::Text { self.commit_text(); }
        unsafe { TOOL = tl; }
        self.invalidate_bar();
    }

    fn set_color(&mut self, i: usize) {
        unsafe { COLOR_IDX = i; }
        let c = self.cur_color();
        if let Some(ts) = self.text_shape.as_mut() { ts.color = c; }
        if let Some(ts) = &self.text_shape { let b = self.shape_bounds(ts); self.invalidate(b); }
        self.invalidate_bar();
    }

    /// one wheel notch (or + / −) makes the stroke 16 % thicker or thinner
    fn change_width(&mut self, d: i32) { self.wheel(d * 120); }

    /// wheel: smooth, proportional to the movement (also for touchpads and high-resolution wheels)
    fn wheel(&mut self, delta: i32) {
        if self.tour.is_some() { return; }
        let w = unsafe { WIDTH } * 1.16f32.powf(delta as f32 / 120.0);
        self.set_width(w);
    }

    fn set_width(&mut self, w: f32) {
        unsafe { WIDTH = w.clamp(1.5, 28.0); }
        if self.text_shape.is_some() {
            let before = self.shape_bounds(self.text_shape.as_ref().unwrap());
            let w = self.cur_width();
            self.text_shape.as_mut().unwrap().width = w;
            let after = self.shape_bounds(self.text_shape.as_ref().unwrap());
            self.invalidate(before.union(&after));
        }
        self.invalidate_bar();
    }

    fn toggle_board(&mut self) {
        self.whiteboard = !self.whiteboard;
        self.rebuild_canvas(None);
        self.invalidate_all();
    }

    // ---------------------------------------------------------- screenshot (snip)
    fn enter_snip(&mut self, close_after: bool) {
        // from click-through mode the window lets the mouse through: selecting would be impossible
        if self.interact { self.set_interact(false); }
        self.close_pop();
        self.keys_sheet = false;
        self.commit_text();
        self.cur = None;
        self.hover = -1;
        let mut p = POINT { x: 0, y: 0 };
        unsafe { GetCursorPos(&mut p); }
        self.snip = Some(Snip { start: None, pos: Point { x: p.x - self.vs.x, y: p.y - self.vs.y }, close_after });
        self.cursor = unsafe { LoadCursorW(null_mut(), IDC_CROSS) };
        unsafe {
            SetCursor(self.cursor);
            SetForegroundWindow(self.hwnd);
            SetFocus(self.hwnd);
        }
        self.invalidate_all();
    }

    fn snip_sel(&self) -> Option<R> {
        let sn = self.snip.as_ref()?;
        let a = sn.start?;
        Some(Self::norm(a, sn.pos))
    }

    fn snip_area(&self) -> R {
        match self.snip_sel() {
            Some(s) => {
                let k = self.s(60.0);
                r(s.x - self.s(4.0), s.y - k, s.w.max(self.s(200.0)) + self.s(8.0), s.h + 2 * k)
            }
            None => R::default(),
        }
    }

    fn cancel_snip(&mut self) {
        let Some(sn) = self.snip.take() else { return };
        unsafe { ReleaseCapture(); }
        if sn.close_after { close(); return; }
        self.invalidate_all();
    }

    fn finish_snip(&mut self) {
        let Some(sn) = self.snip.take() else { return };
        unsafe { ReleaseCapture(); }
        let sel = sn.start.map(|a| Self::norm(a, sn.pos)).unwrap_or_default();
        let area = if sel.w > 3 && sel.h > 3 { sel.intersect(&self.full()) } else {
            // a click: the whole screen under the mouse
            self.screen_rects.iter().copied().find(|s| s.contains(sn.pos.x, sn.pos.y)).unwrap_or(self.monitor_rect)
        };
        self.invalidate_all();
        if area.is_empty() { return; }
        let b = self.composite(area);
        self.confirm_copy(&b, area);
        // from the tray: close once the flash is over (the toast stays on its own)
        if sn.close_after { unsafe { SetTimer(self.hwnd, T_CLOSE, SHUTTER_MS as u32 + 30, None); } }
    }

    fn draw_snip(&self, g: &Graphics, clip: R) {
        let sel = self.snip_sel();
        let dim = Brush::solid(argb(110, 0, 0, 0));
        if let Some(s) = sel { g.clip_rect(s, CLIP_EXCLUDE); }
        g.fill_rect_i(&dim, self.full());
        g.clip_rect(clip, CLIP_REPLACE);
        if let Some(s) = sel {
            g.smoothing(SMOOTH_NONE);
            g.rect_i(&Pen::new(argb(200, 0, 0, 0), 1.0), s.inflate(1, 1));
            g.rect_i(&Pen::new(WHITE, 1.0), r(s.x, s.y, s.w - 1, s.h - 1));
            g.smoothing(SMOOTH_AA);
            // size label
            g.text_hint(TEXT_AA_GRIDFIT);
            let label = utf16(&format!("{} × {}", s.w, s.h));
            let (mw, mh) = g.measure(&label, &self.tip_font);
            let (w, h) = (mw as i32 + self.s(16.0), mh as i32 + self.s(6.0));
            let below = s.bottom() + self.s(8.0) + h < self.full().h;
            let lr = r(s.x, if below { s.bottom() + self.s(8.0) } else { s.y - self.s(8.0) - h }, w, h);
            let p = round_r(lr, h as f32 / 2.0);
            g.fill_path(&Brush::solid(with_alpha(242, self.th.bar)), &p);
            g.string(&label, &self.tip_font, &Brush::solid(self.th.fg), (lr.x + self.s(8.0)) as f32, (lr.y + self.s(3.0)) as f32);
        }
        if let Some(fl) = &self.flash { self.draw_tip(g, fl, None); } else { self.draw_tip(g, &t("snipHint"), None); }
    }

    // ---------------------------------------------------------- input
    fn constrain(tl: Tool, a: Point, b: Point) -> Point {
        let (dx, dy) = (b.x - a.x, b.y - a.y);
        if tl == Tool::Rect || tl == Tool::Ellipse || tl == Tool::Censor {
            let d = dx.abs().max(dy.abs());
            return Point { x: a.x + if dx < 0 { -d } else { d }, y: a.y + if dy < 0 { -d } else { d } };
        }
        let q = std::f64::consts::PI / 4.0;
        let ang = ((dy as f64).atan2(dx as f64) / q).round_ties_even() * q;
        let len = ((dx * dx + dy * dy) as f64).sqrt();
        Point { x: a.x + (ang.cos() * len).round_ties_even() as i32, y: a.y + (ang.sin() * len).round_ties_even() as i32 }
    }

    fn mouse_down(&mut self, e: Point) {
        unsafe {
            if self.tour.is_some() {
                match self.tour_hit(e.x, e.y) {
                    0 => self.tour_step(1),
                    1 => if self.tour == Some(Self::ASK) { self.answer_startup(false) } else { self.skip_tour() },
                    2 => {
                        crate::settings::set_startup(!crate::settings::is_startup());
                        if let Some((c, ..)) = self.tour_layout() { self.invalidate(c); }
                    }
                    _ => {}
                }
                return;
            }
            if self.keys_sheet { self.toggle_keys(); return; }
            if let Some(sn) = self.snip.as_mut() {
                sn.start = Some(e);
                sn.pos = e;
                SetCapture(self.hwnd);
                let a = self.snip_area();
                self.invalidate(a);
                return;
            }
            if self.pop.is_some() {
                let i = self.pop_hit(e.x, e.y);
                if i >= 0 {
                    let a = self.pop.as_ref().unwrap().items[i as usize].act;
                    self.do_act(a);
                    return;
                }
                if self.pop.as_ref().unwrap().r.contains(e.x, e.y) { return; }
                // on another bar button: close and go on with that button (the same button toggles it);
                // anywhere else the click only closes the panel
                let hb = if self.collapsed() { -1 } else { self.hit_btn(e.x, e.y) };
                let on_anchor = hb == self.pop.as_ref().unwrap().anchor as i32;
                if !on_anchor { self.close_pop(); }
                if hb < 0 { return; }
            }
            if self.toolbar_visible && self.collapsed() && self.pill_rect().contains(e.x, e.y) {
                self.pill_down = Some(e);
                self.pill_dragging = false;
                self.drag_off = Point { x: e.x - self.bar_rect.x, y: e.y - self.bar_rect.y };
                SetCapture(self.hwnd);
                return;
            }
            if self.toolbar_visible && !self.collapsed() && self.bar_rect.contains(e.x, e.y) {
                let i = self.hit_btn(e.x, e.y);
                if i >= 0 { self.click_btn(i as usize); return; }
                self.dragging_bar = true; // drag the bar from the grip or any empty spot
                self.slide = None;
                self.drag_off = Point { x: e.x - self.bar_rect.x, y: e.y - self.bar_rect.y };
                SetCapture(self.hwnd);
                self.invalidate_bar();
                return;
            }
            if self.interact { return; }
            self.commit_text();
            if self.tool() == Tool::Sticker {
                let mut st = Shape::new(Tool::Sticker, self.cur_color(), self.cur_width());
                st.kind = STICKER;
                st.num = self.next_number();
                st.a = e;
                self.commit(st);
                return;
            }
            if self.tool() == Tool::Text {
                let mut ts = Shape::new(Tool::Text, self.cur_color(), self.cur_width());
                ts.a = Point { x: e.x, y: e.y - (Self::font_px(&ts) * 0.6) as i32 };
                let b = self.shape_bounds(&ts);
                self.text_shape = Some(ts);
                self.invalidate(b);
                return;
            }
            let mut c = Shape::new(self.tool(), self.cur_color(), self.cur_width());
            c.solid = crate::settings().censor_solid;
            c.a = e;
            c.b = e;
            c.pts.push(e);
            self.last_cur_bounds = self.shape_bounds(&c);
            self.cur = Some(c);
            let b = self.last_cur_bounds;
            self.invalidate(b);
            SetCapture(self.hwnd);
        }
    }

    /// right click: cancels a screenshot; on a bar button opens its panel; on the drawing opens
    /// the quick panel (tools, colors, thickness, actions) next to the mouse
    fn right_down(&mut self, e: Point) {
        if self.tour.is_some() { return; }
        if self.snip.is_some() { self.cancel_snip(); return; }
        if self.keys_sheet { self.toggle_keys(); return; }
        if self.cur.is_some() || self.dragging_bar || self.pill_down.is_some() { return; }
        // a menu is open: a right click inside it does nothing, anywhere else closes it
        if let Some(inside) = self.pop.as_ref().map(|p| p.r.contains(e.x, e.y)) {
            if !inside { self.close_pop(); }
            return;
        }
        if self.toolbar_visible && self.collapsed() && self.pill_rect().contains(e.x, e.y) { self.open_quick(e); return; }
        if self.toolbar_visible && !self.collapsed() && self.bar_rect.contains(e.x, e.y) {
            let i = self.hit_btn(e.x, e.y);
            if i < 0 { self.close_pop(); return; }
            let i = i as usize;
            match self.btns[i].kind {
                "shapes" => self.open_pop(PopKind::Shapes, i),
                "stickers" => self.open_pop(PopKind::Stickers, i),
                "more" => self.open_pop(PopKind::More, i),
                "tool" | "style" | "pointer" | "undo" => self.open_pop(PopKind::Style, i),
                _ => self.close_pop(),
            }
            return;
        }
        if self.interact { return; }
        self.commit_text();
        self.open_quick(e);
    }

    fn set_cursor(&mut self, id: windows_sys::core::PCWSTR) {
        let c = unsafe { LoadCursorW(null_mut(), id) };
        if c != self.cursor { self.cursor = c; unsafe { SetCursor(c); } }
    }

    fn mouse_move(&mut self, e: Point) {
        if self.snip.is_some() {
            let before = self.snip_area();
            self.snip.as_mut().unwrap().pos = e;
            if self.snip.as_ref().unwrap().start.is_some() {
                let after = self.snip_area();
                self.invalidate(before.union(&after));
            }
            return;
        }
        if let Some(d) = self.pill_down {
            if !self.pill_dragging && (e.x - d.x).abs() + (e.y - d.y).abs() > self.s(4.0) { self.pill_dragging = true; }
            if self.pill_dragging {
                self.follow_screen(e);
                let before = self.bar_area();
                self.place_bar(e.x - self.drag_off.x, e.y - self.drag_off.y);
                self.invalidate(before);
                self.invalidate_bar();
            }
            return;
        }
        if self.dragging_bar {
            // near an edge: show where the bar will dock (and in which direction) when released
            self.follow_screen(e);
            let old_ghost = self.ghost;
            self.ghost = self.dock_target(e);
            if let Some((g, _)) = old_ghost { let k = self.s(6.0); self.invalidate(g.inflate(k, k)); }
            let before = self.bar_area();
            self.place_bar(e.x - self.drag_off.x, e.y - self.drag_off.y);
            self.invalidate(before);
            self.invalidate_bar();
            return;
        }
        if self.cur.is_some() {
            let tl = self.cur.as_ref().unwrap().tool;
            if tl == Tool::Pen || tl == Tool::Marker {
                let c = self.cur.as_mut().unwrap();
                let last = *c.pts.last().unwrap();
                if last == e { return; }
                c.pts.push(e);
                let pad = Self::eff_width(c) as i32 + 4;
                let seg = Self::norm(last, e).inflate(pad, pad);
                self.invalidate(seg);
            } else {
                let a = self.cur.as_ref().unwrap().a;
                self.cur.as_mut().unwrap().b = if key_down(VK_SHIFT as i32) { Self::constrain(tl, a, e) } else { e };
                let nb = self.shape_bounds(self.cur.as_ref().unwrap());
                let u = self.last_cur_bounds.union(&nb);
                self.invalidate(u);
                self.last_cur_bounds = nb;
            }
            return;
        }
        if self.tool() == Tool::Sticker || self.mouse.is_some() {
            let w = self.cur_width();
            let old = self.mouse.replace(e);
            if let Some(o) = old { let b = self.sticker_bounds(o, w); self.invalidate(b); }
            let b = self.sticker_bounds(e, w);
            self.invalidate(b);
            if self.tool() != Tool::Sticker { self.mouse = None; }
        }
        let base = if self.interact { IDC_ARROW } else if self.tool() == Tool::Text { IDC_IBEAM } else { IDC_CROSS };
        if self.tour.is_some() {
            let hv = self.tour_hit(e.x, e.y);
            if hv != self.tour_hover { self.tour_hover = hv; if let Some((c, ..)) = self.tour_layout() { self.invalidate(c); } }
            self.set_cursor(if hv >= 0 { IDC_HAND } else { IDC_ARROW });
            return;
        }
        if self.keys_sheet { self.set_cursor(IDC_ARROW); return; }
        if self.pop.is_some() {
            let ph = self.pop_hit(e.x, e.y);
            if ph != self.pop_hover { self.pop_hover = ph; self.invalidate_bar(); }
            if ph >= 0 { self.set_cursor(IDC_HAND); return; }
            if self.pop.as_ref().unwrap().r.contains(e.x, e.y) { self.set_cursor(IDC_ARROW); return; }
        }
        if self.collapsed() {
            let over = self.toolbar_visible && self.pill_rect().contains(e.x, e.y);
            self.set_cursor(if over { IDC_HAND } else { base });
            if over != self.hover_pill { self.hover_pill = over; self.invalidate_bar(); }
            return;
        }
        let over_bar = self.toolbar_visible && self.bar_rect.contains(e.x, e.y);
        let h = if over_bar { self.hit_btn(e.x, e.y) } else { -1 };
        let g = over_bar && h < 0;
        self.set_cursor(if h >= 0 { IDC_HAND } else if g { IDC_SIZEALL } else { base });
        if h != self.hover || g != self.hover_grip { self.hover = h; self.hover_grip = g; self.invalidate_bar(); }
    }

    fn mouse_up(&mut self, _e: Point) {
        unsafe {
            if self.snip.as_ref().map(|s| s.start.is_some()).unwrap_or(false) { self.finish_snip(); return; }
            if self.pill_down.take().is_some() {
                ReleaseCapture();
                if self.pill_dragging { self.pill_dragging = false; self.save_bar_pos(); self.invalidate_bar(); }
                else { self.set_collapsed(false); }
                return;
            }
            if self.dragging_bar {
                self.dragging_bar = false;
                ReleaseCapture();
                match self.ghost.take() {
                    Some((g, v)) => {
                        let k = self.s(6.0);
                        self.invalidate(g.inflate(k, k));
                        let before = self.bar_area();
                        if v != self.vertical { self.apply_build(v); self.place_bar(self.bar_rect.x, self.bar_rect.y); }
                        self.invalidate(before);
                        self.slide_bar_to(Point { x: g.x, y: g.y });
                    }
                    None => self.save_bar_pos(),
                }
                self.invalidate_bar();
                return;
            }
            let Some(s) = self.cur.take() else { return };
            ReleaseCapture();
            let keep = s.tool == Tool::Pen || s.tool == Tool::Marker || (s.a.x - s.b.x).abs() + (s.a.y - s.b.y).abs() > 3;
            if keep { self.commit(s); } else { let b = self.last_cur_bounds; self.invalidate(b); }
        }
    }

    fn edit_text(&mut self, tx: Vec<u16>) {
        let before = self.shape_bounds(self.text_shape.as_ref().unwrap());
        self.text_shape.as_mut().unwrap().text = tx;
        let after = self.shape_bounds(self.text_shape.as_ref().unwrap());
        self.invalidate(before.union(&after));
    }

    fn process_key(&mut self, vk: u32) -> bool {
        let alt = key_down(VK_MENU as i32);
        let ctrl = key_down(VK_CONTROL as i32) && !alt;
        let shift = key_down(VK_SHIFT as i32);
        let vk = vk as u16;

        if self.tour.is_some() {
            if alt { return false; }
            match vk {
                VK_RETURN | VK_SPACE | VK_RIGHT => self.tour_step(1),
                VK_LEFT => self.tour_step(-1),
                VK_ESCAPE => match self.tour {
                    Some(Self::ASK) => self.answer_startup(false),
                    Some(Self::NOTE) => self.end_tour(),
                    _ => self.skip_tour(),
                },
                _ => {}
            }
            return true;
        }
        if self.snip.is_some() {
            if alt { return false; }
            if vk == VK_ESCAPE { self.cancel_snip(); }
            return true;
        }
        if self.keys_sheet && !alt && !ctrl
            && (vk == VK_ESCAPE || vk == VK_F1) { self.toggle_keys(); return true; }
        if self.pop.is_some() && vk == VK_ESCAPE { self.close_pop(); return true; }
        if self.text_shape.is_some() {
            if vk == VK_ESCAPE { let b = self.shape_bounds(self.text_shape.as_ref().unwrap()); self.text_shape = None; self.invalidate(b); return true; }
            if vk == VK_RETURN {
                if shift { let mut tx = self.text_shape.as_ref().unwrap().text.clone(); tx.push(b'\n' as u16); self.edit_text(tx); return true; }
                self.commit_text();
                return true;
            }
            if vk == VK_BACK {
                let tx = self.text_shape.as_ref().unwrap().text.clone();
                if !tx.is_empty() { self.edit_text(tx[..tx.len() - 1].to_vec()); }
                return true;
            }
            if !ctrl { return false; } // characters arrive in WM_CHAR
        }
        if alt { return false; }
        if ctrl {
            match vk {
                0x5A => self.undo(),
                0x59 => self.redo_(),
                0x43 => self.copy_to_clipboard(),
                0x53 => self.save_png(),
                _ => return false,
            }
            return true;
        }
        match vk {
            VK_ESCAPE => {
                if self.cur.is_some() {
                    let b = self.last_cur_bounds;
                    self.cur = None;
                    unsafe { ReleaseCapture(); }
                    self.invalidate(b);
                    return true;
                }
                close();
            }
            VK_F1 => self.toggle_keys(),
            0x50 => self.set_tool(Tool::Pen),
            0x4C => self.set_tool(Tool::Line),
            0x41 => self.set_tool(Tool::Arrow),
            0x52 => self.set_tool(Tool::Rect),
            0x45 | 0x4F => self.set_tool(Tool::Ellipse),
            0x48 => self.set_tool(Tool::Marker),
            0x54 => self.set_tool(Tool::Text),
            0x4B => self.set_tool(Tool::Sticker),
            0x43 | 0x58 => self.set_tool(Tool::Censor),
            0x57 => { self.close_pop(); self.toggle_board(); }
            0x53 => self.enter_snip(false),
            0x46 => { self.toggle_live(); self.invalidate_bar(); }
            0x49 => self.set_interact(true),
            0x56 => { let v = !self.vertical; self.set_vertical(v); self.save_bar_pos(); }
            VK_TAB => {
                self.close_pop();
                let a = self.bar_area();
                self.toolbar_visible = !self.toolbar_visible;
                self.hover = -1;
                self.hover_pill = false;
                self.invalidate(a);
                self.invalidate_bar();
            }
            VK_DELETE | VK_BACK => self.clear_all(),
            VK_OEM_PLUS | VK_ADD => self.change_width(1),
            VK_OEM_MINUS | VK_SUBTRACT => self.change_width(-1),
            0x31..=0x38 => self.set_color((vk - 0x31) as usize),
            0x61..=0x68 => self.set_color((vk - 0x61) as usize),
            _ => return false,
        }
        true
    }
}

fn set_clip(g: &Graphics, rects: &[R]) {
    for (i, c) in rects.iter().enumerate() { g.clip_rect(*c, if i == 0 { CLIP_REPLACE } else { CLIP_UNION }); }
}

fn draw_arrow(g: &Graphics, c: u32, w: f32, head_len: f32, a: PointF, b: PointF) {
    let (dx, dy) = (b.x - a.x, b.y - a.y);
    let len = (dx * dx + dy * dy).sqrt();
    if len < 1.0 { return; }
    let (ux, uy) = (dx / len, dy / len);
    let head = head_len.min(len);
    let hw = head * 0.55;
    let bse = pf(b.x - ux * head, b.y - uy * head);
    let l = pf(bse.x - uy * hw, bse.y + ux * hw);
    let rr = pf(bse.x + uy * hw, bse.y - ux * hw);
    let notch = pf(b.x - ux * head * 0.78, b.y - uy * head * 0.78);
    let line_end = pf(b.x - ux * head * 0.6, b.y - uy * head * 0.6);
    g.line(&Pen::round(c, w), a.x, a.y, line_end.x, line_end.y);
    g.fill_polygon(&Brush::solid(c), &[b, l, notch, rr]);
}
