// Reads what is on screen *under* the InkPop overlay, so censor boxes can follow a live screen.
// Uses the Magnification API: a hidden magnifier control renders the desktop with our windows
// excluded (MagSetWindowFilterList) and hands the pixels to a callback.
//
// One magnifier per monitor, created at that monitor's size and always pointed at that whole
// monitor. Moving one magnifier between areas makes it hand back the previous area's picture
// (censor boxes flicker and show bits of other places) and resizing it can crash, so neither
// ever happens: each call reads its whole monitor and the caller takes the part it needs.
use crate::util::{wide, R};
use std::ptr::null_mut;
use std::time::Instant;
use windows_sys::core::BOOL;
use windows_sys::Win32::Foundation::*;
use windows_sys::Win32::Graphics::Gdi::{EnumDisplayMonitors, HDC, HMONITOR, HRGN};
use windows_sys::Win32::UI::Magnification::*;
use windows_sys::Win32::UI::WindowsAndMessaging::*;

/// a monitor read within this many ms is reused (several censor boxes in one refresh)
const FRESH_MS: u128 = 25;

struct MonMag { rect: R, host: HWND, mag: HWND, buf: Vec<u32>, read_at: Option<Instant> }

/// Which monitor is being read (index + 1) and whether its picture arrived. Atomics, not fields:
/// the callback runs inside MagSetWindowSource, and the optimizer may assume a field it can see
/// cannot change across that call. The callback is told apart by this index, not by its window
/// handle, which is not the magnifier's own.
static READING: std::sync::atomic::AtomicUsize = std::sync::atomic::AtomicUsize::new(0);
static GOT: std::sync::atomic::AtomicBool = std::sync::atomic::AtomicBool::new(false);

static mut MAGS: Vec<MonMag> = Vec::new();
static mut READY: bool = false;

#[allow(static_mut_refs)]
fn mags() -> &'static mut Vec<MonMag> { unsafe { &mut MAGS } }

unsafe extern "system" fn host_proc(h: HWND, m: u32, w: WPARAM, l: LPARAM) -> LRESULT { DefWindowProcW(h, m, w, l) }

unsafe extern "system" fn on_image(_h: HWND, src: *mut core::ffi::c_void, sh: MAGIMAGEHEADER, _d: *mut core::ffi::c_void,
    _dh: MAGIMAGEHEADER, _u: RECT, _c: RECT, _r: HRGN) -> BOOL {
    let idx = READING.load(std::sync::atomic::Ordering::SeqCst);
    if let Some(m) = idx.checked_sub(1).and_then(|i| mags().get_mut(i)) {
        let (w, hh) = (sh.width as i32, sh.height as i32);
        if w == m.rect.w && hh == m.rect.h && !src.is_null() {
            let stride = (sh.stride / 4) as usize;
            let p = src as *const u32;
            for y in 0..hh as usize {
                let row = std::slice::from_raw_parts(p.add(y * stride), w as usize);
                let dst = &mut m.buf[y * w as usize..(y + 1) * w as usize];
                for (d, s) in dst.iter_mut().zip(row) { *d = *s | 0xFF00_0000; }
            }
            GOT.store(true, std::sync::atomic::Ordering::SeqCst);
        }
    }
    1
}

unsafe extern "system" fn enum_mon(_m: HMONITOR, _dc: HDC, rc: *mut RECT, data: LPARAM) -> BOOL {
    let v = &mut *(data as *mut Vec<R>);
    let rc = &*rc;
    v.push(R::ltrb(rc.left, rc.top, rc.right, rc.bottom));
    1
}

fn monitors() -> Vec<R> {
    let mut v: Vec<R> = Vec::new();
    unsafe { EnumDisplayMonitors(null_mut(), null_mut(), Some(enum_mon), &mut v as *mut _ as LPARAM); }
    v
}

fn free_all() {
    for m in mags().drain(..) { unsafe { DestroyWindow(m.host); } }
}

/// one magnifier per monitor; rebuilt when the monitors change
fn init() -> bool {
    unsafe {
        if !READY {
            if MagInitialize() == 0 { return false; }
            let cls = wide("InkPopMagHost");
            let mut wc: WNDCLASSW = std::mem::zeroed();
            wc.lpfnWndProc = Some(host_proc);
            wc.hInstance = crate::hinst();
            wc.lpszClassName = cls.as_ptr();
            RegisterClassW(&wc);
            READY = true;
        }
        let mons = monitors();
        if mags().len() == mons.len() && mags().iter().zip(&mons).all(|(m, r)| m.rect == *r) { return !mags().is_empty(); }
        free_all();
        let cls = wide("InkPopMagHost");
        let mcls = wide("Magnifier");
        for rect in mons {
            let host = CreateWindowExW(WS_EX_LAYERED | WS_EX_TOOLWINDOW, cls.as_ptr(), cls.as_ptr(), WS_POPUP,
                0, 0, 0, 0, null_mut(), null_mut(), crate::hinst(), null_mut());
            if host.is_null() { continue; }
            SetLayeredWindowAttributes(host, 0, 255, LWA_ALPHA);
            let mag = CreateWindowExW(0, mcls.as_ptr(), mcls.as_ptr(), WS_CHILD | WS_VISIBLE, 0, 0, rect.w, rect.h,
                host, null_mut(), crate::hinst(), null_mut());
            if mag.is_null() { DestroyWindow(host); continue; }
            MagSetImageScalingCallback(mag, Some(on_image));
            mags().push(MonMag { rect, host, mag, buf: vec![0xFF00_0000; (rect.w * rect.h) as usize], read_at: None });
        }
        !mags().is_empty()
    }
}

/// reads monitor `i` whole (or reuses a read from a moment ago). No reference into MAGS is held
/// across the Windows call, because the callback writes into it.
unsafe fn read(i: usize, exclude: &[HWND]) -> bool {
    use std::sync::atomic::Ordering;
    let (mag, r, fresh) = {
        let m = &mags()[i];
        (m.mag, m.rect, m.read_at.map(|t| t.elapsed().as_millis() < FRESH_MS).unwrap_or(false))
    };
    if fresh { return true; }
    let mut ex: Vec<HWND> = exclude.iter().copied().filter(|h| !h.is_null()).collect();
    MagSetWindowFilterList(mag, MW_FILTERMODE_EXCLUDE, ex.len() as i32, ex.as_mut_ptr());
    GOT.store(false, Ordering::SeqCst);
    READING.store(i + 1, Ordering::SeqCst);
    MagSetWindowSource(mag, RECT { left: r.x, top: r.y, right: r.right(), bottom: r.bottom() });
    READING.store(0, Ordering::SeqCst);
    let ok = GOT.load(Ordering::SeqCst);
    if ok { mags()[i].read_at = Some(Instant::now()); }
    ok
}

/// Pixels (0xAARRGGBB, opaque, top-down) of the screen rectangle `abs` (screen coordinates),
/// with the windows `exclude` left out. None if the Magnification API is not available.
pub fn capture(abs: R, exclude: &[HWND]) -> Option<Vec<u32>> {
    if abs.w < 1 || abs.h < 1 || !init() { return None; }
    let mut out = vec![0xFF00_0000u32; (abs.w * abs.h) as usize];
    let mut any = false;
    for i in 0..mags().len() {
        let part = abs.intersect(&mags()[i].rect);
        if part.is_empty() { continue; }
        if !unsafe { read(i, exclude) } { continue; }
        any = true;
        let m = &mags()[i];
        for row in 0..part.h {
            let so = ((part.y - m.rect.y + row) * m.rect.w + (part.x - m.rect.x)) as usize;
            let o = ((part.y - abs.y + row) * abs.w + (part.x - abs.x)) as usize;
            out[o..o + part.w as usize].copy_from_slice(&m.buf[so..so + part.w as usize]);
        }
    }
    if any { Some(out) } else { None }
}

/// frees the screen readers' memory (one picture per monitor); they come back on the next read
pub fn release() { free_all(); }

pub fn shutdown() {
    free_all();
    unsafe { if READY { MagUninitialize(); READY = false; } }
}
