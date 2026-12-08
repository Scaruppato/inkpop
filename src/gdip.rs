// Thin, safe-ish wrappers over the GDI+ flat API: the same engine System.Drawing uses,
// so lines, text and antialiasing come out exactly like the C# version.
#![allow(dead_code)]
use crate::util::{wide, R};
use core::ffi::c_void;
use std::ptr::null_mut;

type P = *mut c_void;

#[repr(C)]
#[derive(Clone, Copy, Default, Debug)]
pub struct PointF { pub x: f32, pub y: f32 }
pub fn pf(x: f32, y: f32) -> PointF { PointF { x, y } }

#[repr(C)]
#[derive(Clone, Copy, Default, Debug, PartialEq, Eq)]
pub struct Point { pub x: i32, pub y: i32 }

#[repr(C)]
#[derive(Clone, Copy, Default, Debug)]
pub struct RectF { pub x: f32, pub y: f32, pub w: f32, pub h: f32 }

#[repr(C)]
#[derive(Default)]
struct BitmapData { w: u32, h: u32, stride: i32, fmt: i32, scan0: usize, reserved: usize }

#[repr(C)]
struct StartupInput { version: u32, callback: usize, suppress_bg: i32, suppress_ext: i32 }

#[repr(C)]
struct Guid { d1: u32, d2: u16, d3: u16, d4: [u8; 8] }

#[link(name = "gdiplus", kind = "raw-dylib")]
extern "system" {
    fn GdiplusStartup(token: *mut usize, input: *const StartupInput, output: P) -> i32;
    fn GdipCreateFromHDC(hdc: P, g: *mut P) -> i32;
    fn GdipGetImageGraphicsContext(img: P, g: *mut P) -> i32;
    fn GdipDeleteGraphics(g: P) -> i32;
    fn GdipSetSmoothingMode(g: P, m: i32) -> i32;
    fn GdipSetPixelOffsetMode(g: P, m: i32) -> i32;
    fn GdipSetInterpolationMode(g: P, m: i32) -> i32;
    fn GdipSetCompositingMode(g: P, m: i32) -> i32;
    fn GdipSetTextRenderingHint(g: P, m: i32) -> i32;
    fn GdipGraphicsClear(g: P, c: u32) -> i32;
    fn GdipSaveGraphics(g: P, st: *mut u32) -> i32;
    fn GdipRestoreGraphics(g: P, st: u32) -> i32;
    fn GdipTranslateWorldTransform(g: P, dx: f32, dy: f32, order: i32) -> i32;
    fn GdipScaleWorldTransform(g: P, sx: f32, sy: f32, order: i32) -> i32;
    fn GdipSetClipRectI(g: P, x: i32, y: i32, w: i32, h: i32, mode: i32) -> i32;
    fn GdipSetClipPath(g: P, path: P, mode: i32) -> i32;
    fn GdipResetClip(g: P) -> i32;

    fn GdipCreatePen1(c: u32, w: f32, unit: i32, pen: *mut P) -> i32;
    fn GdipCreatePen2(brush: P, w: f32, unit: i32, pen: *mut P) -> i32;
    fn GdipDeletePen(pen: P) -> i32;
    fn GdipSetPenLineCap197819(pen: P, start: i32, end: i32, dash: i32) -> i32;
    fn GdipSetPenLineJoin(pen: P, join: i32) -> i32;
    fn GdipSetPenDashStyle(pen: P, s: i32) -> i32;
    fn GdipSetPenMode(pen: P, m: i32) -> i32;

    fn GdipCreateSolidFill(c: u32, b: *mut P) -> i32;
    fn GdipCreateLineBrush(p1: *const PointF, p2: *const PointF, c1: u32, c2: u32, wrap: i32, b: *mut P) -> i32;
    fn GdipDeleteBrush(b: P) -> i32;

    fn GdipDrawLine(g: P, pen: P, x1: f32, y1: f32, x2: f32, y2: f32) -> i32;
    fn GdipDrawLines(g: P, pen: P, pts: *const PointF, n: i32) -> i32;
    fn GdipDrawLinesI(g: P, pen: P, pts: *const Point, n: i32) -> i32;
    fn GdipDrawRectangle(g: P, pen: P, x: f32, y: f32, w: f32, h: f32) -> i32;
    fn GdipDrawRectangleI(g: P, pen: P, x: i32, y: i32, w: i32, h: i32) -> i32;
    fn GdipDrawEllipse(g: P, pen: P, x: f32, y: f32, w: f32, h: f32) -> i32;
    fn GdipDrawEllipseI(g: P, pen: P, x: i32, y: i32, w: i32, h: i32) -> i32;
    fn GdipDrawArc(g: P, pen: P, x: f32, y: f32, w: f32, h: f32, start: f32, sweep: f32) -> i32;
    fn GdipDrawPolygon(g: P, pen: P, pts: *const PointF, n: i32) -> i32;
    fn GdipDrawPath(g: P, pen: P, path: P) -> i32;
    fn GdipDrawBezier(g: P, pen: P, x1: f32, y1: f32, x2: f32, y2: f32, x3: f32, y3: f32, x4: f32, y4: f32) -> i32;
    fn GdipFillRectangle(g: P, b: P, x: f32, y: f32, w: f32, h: f32) -> i32;
    fn GdipFillRectangleI(g: P, b: P, x: i32, y: i32, w: i32, h: i32) -> i32;
    fn GdipFillEllipse(g: P, b: P, x: f32, y: f32, w: f32, h: f32) -> i32;
    fn GdipFillEllipseI(g: P, b: P, x: i32, y: i32, w: i32, h: i32) -> i32;
    fn GdipFillPath(g: P, b: P, path: P) -> i32;
    fn GdipFillPolygon(g: P, b: P, pts: *const PointF, n: i32, mode: i32) -> i32;

    fn GdipCreatePath(mode: i32, path: *mut P) -> i32;
    fn GdipDeletePath(path: P) -> i32;
    fn GdipAddPathArc(path: P, x: f32, y: f32, w: f32, h: f32, start: f32, sweep: f32) -> i32;
    fn GdipAddPathLine(path: P, x1: f32, y1: f32, x2: f32, y2: f32) -> i32;
    fn GdipClosePathFigure(path: P) -> i32;
    fn GdipStartPathFigure(path: P) -> i32;
    fn GdipAddPathBezier(path: P, x1: f32, y1: f32, x2: f32, y2: f32, x3: f32, y3: f32, x4: f32, y4: f32) -> i32;
    fn GdipAddPathString(path: P, s: *const u16, len: i32, fam: P, style: i32, em: f32, layout: *const RectF, fmt: P) -> i32;
    fn GdipGetPointCount(path: P, n: *mut i32) -> i32;
    fn GdipGetPathWorldBounds(path: P, b: *mut RectF, m: P, pen: P) -> i32;

    fn GdipCreateFontFamilyFromName(name: *const u16, coll: P, fam: *mut P) -> i32;
    fn GdipNewPrivateFontCollection(coll: *mut P) -> i32;
    fn GdipPrivateAddMemoryFont(coll: P, mem: *const c_void, len: i32) -> i32;
    fn GdipGetGenericFontFamilySansSerif(fam: *mut P) -> i32;
    fn GdipDeleteFontFamily(fam: P) -> i32;
    fn GdipCreateFont(fam: P, em: f32, style: i32, unit: i32, font: *mut P) -> i32;
    fn GdipDeleteFont(font: P) -> i32;
    fn GdipMeasureString(g: P, s: *const u16, len: i32, font: P, layout: *const RectF, fmt: P, bb: *mut RectF, cp: *mut i32, lines: *mut i32) -> i32;
    fn GdipDrawString(g: P, s: *const u16, len: i32, font: P, layout: *const RectF, fmt: P, b: P) -> i32;
    fn GdipStringFormatGetGenericDefault(fmt: *mut P) -> i32;
    fn GdipCreateStringFormat(flags: i32, lang: u16, fmt: *mut P) -> i32;
    fn GdipDeleteStringFormat(fmt: P) -> i32;
    fn GdipSetStringFormatAlign(fmt: P, a: i32) -> i32;
    fn GdipSetStringFormatLineAlign(fmt: P, a: i32) -> i32;
    fn GdipSetStringFormatTrimming(fmt: P, t: i32) -> i32;

    fn GdipCreateBitmapFromScan0(w: i32, h: i32, stride: i32, fmt: i32, scan0: *mut u8, bmp: *mut P) -> i32;
    fn GdipCreateBitmapFromHBITMAP(hbm: P, pal: P, bmp: *mut P) -> i32;
    fn GdipCloneBitmapAreaI(x: i32, y: i32, w: i32, h: i32, fmt: i32, src: P, dst: *mut P) -> i32;
    fn GdipDisposeImage(img: P) -> i32;
    fn GdipDrawImageRectI(g: P, img: P, x: i32, y: i32, w: i32, h: i32) -> i32;
    fn GdipDrawImageRectRectI(g: P, img: P, dx: i32, dy: i32, dw: i32, dh: i32, sx: i32, sy: i32, sw: i32, sh: i32,
        unit: i32, attrs: P, cb: isize, cbdata: P) -> i32;
    fn GdipCreateImageAttributes(ia: *mut P) -> i32;
    fn GdipDisposeImageAttributes(ia: P) -> i32;
    fn GdipSetImageAttributesColorMatrix(ia: P, ty: i32, enable: i32, m: *const [f32; 25], gray: *const [f32; 25], flags: i32) -> i32;
    fn GdipSetImageAttributesWrapMode(ia: P, wrap: i32, argb: u32, clamp: i32) -> i32;
    fn GdipCreateHICONFromBitmap(bmp: P, icon: *mut P) -> i32;
    fn GdipCreateHBITMAPFromBitmap(bmp: P, hbm: *mut P, bg: u32) -> i32;
    fn GdipBitmapLockBits(bmp: P, r: *const [i32; 4], flags: u32, fmt: i32, data: *mut BitmapData) -> i32;
    fn GdipBitmapUnlockBits(bmp: P, data: *mut BitmapData) -> i32;
    fn GdipSaveImageToFile(img: P, file: *const u16, clsid: *const Guid, params: P) -> i32;
}

// enums
pub const SMOOTH_NONE: i32 = 3;
pub const SMOOTH_AA: i32 = 4;
pub const POM_HIGHQ: i32 = 2;
pub const POM_HALF: i32 = 4;
pub const INTERP_NEAREST: i32 = 5;
pub const INTERP_HQ_BILINEAR: i32 = 6;
pub const COMP_OVER: i32 = 0;
pub const COMP_COPY: i32 = 1;
pub const TEXT_AA_GRIDFIT: i32 = 3;
pub const CLIP_REPLACE: i32 = 0;
pub const CLIP_INTERSECT: i32 = 1;
pub const CLIP_UNION: i32 = 2;
pub const CLIP_EXCLUDE: i32 = 4;
pub const UNIT_WORLD: i32 = 0;
pub const UNIT_PIXEL: i32 = 2;
pub const FMT_RGB32: i32 = 0x0002_2009;
pub const FMT_ARGB32: i32 = 0x0026_200A;
pub const FMT_PARGB32: i32 = 0x000E_200B;
pub const STYLE_REGULAR: i32 = 0;
pub const STYLE_BOLD: i32 = 1;

pub fn startup() {
    let mut token = 0usize;
    let si = StartupInput { version: 1, callback: 0, suppress_bg: 0, suppress_ext: 0 };
    unsafe { GdiplusStartup(&mut token, &si, null_mut()); }
    load_brand_fonts();
}

// ---------------------------------------------------------------- brand font
// Quicksand (SIL Open Font License, res/fonts/OFL.txt), bundled in the exe and unmodified:
// "Quicksand Medium" (regular style) and "Quicksand" (bold style).
static BRAND_FONTS: [&[u8]; 2] = [
    include_bytes!("../res/fonts/Quicksand-Bold.ttf"),
    include_bytes!("../res/fonts/Quicksand-Medium.ttf"),
];
static mut BRAND_COLL: P = null_mut();

/// Registers the brand font for GDI+ (private collection) and for GDI (this process only)
fn load_brand_fonts() {
    unsafe {
        if !BRAND_COLL.is_null() { return; }
        let mut c = null_mut();
        if GdipNewPrivateFontCollection(&mut c) != 0 { return; }
        for f in BRAND_FONTS {
            GdipPrivateAddMemoryFont(c, f.as_ptr() as *const c_void, f.len() as i32);
            let n = 0u32;
            windows_sys::Win32::Graphics::Gdi::AddFontMemResourceEx(f.as_ptr() as *const c_void, f.len() as u32, null_mut(), &n);
        }
        BRAND_COLL = c;
    }
}

// ---------------------------------------------------------------- colors
pub fn argb(a: i32, r: i32, g: i32, b: i32) -> u32 {
    ((a.clamp(0, 255) as u32) << 24) | ((r.clamp(0, 255) as u32) << 16) | ((g.clamp(0, 255) as u32) << 8) | (b.clamp(0, 255) as u32)
}
pub fn rgb(r: i32, g: i32, b: i32) -> u32 { argb(255, r, g, b) }
pub fn with_alpha(a: i32, c: u32) -> u32 { (c & 0x00FF_FFFF) | ((a.clamp(0, 255) as u32) << 24) }
pub fn cr(c: u32) -> i32 { ((c >> 16) & 255) as i32 }
pub fn cg(c: u32) -> i32 { ((c >> 8) & 255) as i32 }
pub fn cb(c: u32) -> i32 { (c & 255) as i32 }
pub fn ca(c: u32) -> i32 { (c >> 24) as i32 }
pub const WHITE: u32 = 0xFFFF_FFFF;
pub const BLACK: u32 = 0xFF00_0000;

// ---------------------------------------------------------------- objects
pub struct Pen(pub P);
impl Pen {
    pub fn new(c: u32, w: f32) -> Pen { let mut p = null_mut(); unsafe { GdipCreatePen1(c, w, UNIT_WORLD, &mut p); } Pen(p) }
    /// round caps and joins (MakePen in the C# version)
    pub fn round(c: u32, w: f32) -> Pen {
        let p = Pen::new(c, w);
        unsafe { GdipSetPenLineCap197819(p.0, 2, 2, 0); GdipSetPenLineJoin(p.0, 2); }
        p
    }
    /// a pen that paints with a brush (for gradient edges)
    pub fn from_brush(b: &Brush, w: f32) -> Pen { let mut p = null_mut(); unsafe { GdipCreatePen2(b.0, w, UNIT_WORLD, &mut p); } Pen(p) }
    pub fn round_caps(self) -> Pen { unsafe { GdipSetPenLineCap197819(self.0, 2, 2, 0); } self }
    pub fn dash(self) -> Pen { unsafe { GdipSetPenDashStyle(self.0, 1); } self }
    pub fn inset(self) -> Pen { unsafe { GdipSetPenMode(self.0, 1); } self }
}
impl Drop for Pen { fn drop(&mut self) { unsafe { GdipDeletePen(self.0); } } }

pub struct Brush(pub P);
impl Brush {
    pub fn solid(c: u32) -> Brush { let mut b = null_mut(); unsafe { GdipCreateSolidFill(c, &mut b); } Brush(b) }
    pub fn linear(p1: PointF, p2: PointF, c1: u32, c2: u32) -> Brush {
        let mut b = null_mut(); unsafe { GdipCreateLineBrush(&p1, &p2, c1, c2, 0, &mut b); } Brush(b)
    }
}
impl Drop for Brush { fn drop(&mut self) { unsafe { GdipDeleteBrush(self.0); } } }

pub struct Path(pub P);
impl Path {
    pub fn new() -> Path { let mut p = null_mut(); unsafe { GdipCreatePath(0, &mut p); } Path(p) }
    pub fn arc(&self, x: f32, y: f32, w: f32, h: f32, s: f32, sw: f32) { unsafe { GdipAddPathArc(self.0, x, y, w, h, s, sw); } }
    pub fn line(&self, x1: f32, y1: f32, x2: f32, y2: f32) { unsafe { GdipAddPathLine(self.0, x1, y1, x2, y2); } }
    pub fn close(&self) { unsafe { GdipClosePathFigure(self.0); } }
    pub fn start_figure(&self) { unsafe { GdipStartPathFigure(self.0); } }
    pub fn bezier(&self, a: [f32; 8]) { unsafe { GdipAddPathBezier(self.0, a[0], a[1], a[2], a[3], a[4], a[5], a[6], a[7]); } }
    pub fn add_string(&self, s: &[u16], fam: &FontFamily, style: i32, em: f32, x: f32, y: f32, fmt: P) {
        let lr = RectF { x, y, w: 0.0, h: 0.0 };
        unsafe { GdipAddPathString(self.0, s.as_ptr(), s.len() as i32, fam.0, style, em, &lr, fmt); }
    }
    pub fn point_count(&self) -> i32 { let mut n = 0; unsafe { GdipGetPointCount(self.0, &mut n); } n }
    pub fn bounds(&self) -> RectF { let mut r = RectF::default(); unsafe { GdipGetPathWorldBounds(self.0, &mut r, null_mut(), null_mut()); } r }
}
impl Drop for Path { fn drop(&mut self) { unsafe { GdipDeletePath(self.0); } } }

/// Icons.Round: rounded rectangle path
pub fn round_rect(x: f32, y: f32, w: f32, h: f32, r: f32) -> Path {
    let p = Path::new();
    let d = r * 2.0;
    p.arc(x, y, d, d, 180.0, 90.0);
    p.arc(x + w - d, y, d, d, 270.0, 90.0);
    p.arc(x + w - d, y + h - d, d, d, 0.0, 90.0);
    p.arc(x, y + h - d, d, d, 90.0, 90.0);
    p.close();
    p
}
pub fn round_r(r: R, rad: f32) -> Path { round_rect(r.x as f32, r.y as f32, r.w as f32, r.h as f32, rad) }

pub struct FontFamily(pub P);
impl FontFamily {
    pub fn new(name: &str) -> FontFamily {
        let mut f = null_mut();
        let n = wide(name);
        unsafe {
            if name.starts_with("Quicksand") && !BRAND_COLL.is_null()
                && GdipCreateFontFamilyFromName(n.as_ptr(), BRAND_COLL, &mut f) == 0 && !f.is_null() {
                return FontFamily(f);
            }
            f = null_mut();
            if GdipCreateFontFamilyFromName(n.as_ptr(), null_mut(), &mut f) != 0 || f.is_null() {
                GdipGetGenericFontFamilySansSerif(&mut f);
                return FontFamily(f);
            }
        }
        FontFamily(f)
    }
}
impl Drop for FontFamily { fn drop(&mut self) { unsafe { GdipDeleteFontFamily(self.0); } } }

pub struct Font(pub P);
impl Font {
    pub fn new(fam: &FontFamily, size: f32, style: i32, unit: i32) -> Font {
        let mut f = null_mut(); unsafe { GdipCreateFont(fam.0, size, style, unit, &mut f); } Font(f)
    }
}
impl Drop for Font { fn drop(&mut self) { unsafe { GdipDeleteFont(self.0); } } }

/// text layout: horizontal (0 near, 1 center, 2 far) and vertical alignment, ellipsis, optional single line
pub struct StringFormat(pub P);
impl StringFormat {
    pub fn new(h: i32, v: i32, single_line: bool, rtl: bool) -> StringFormat {
        let mut f = null_mut();
        let flags = if single_line { 0x1000 } else { 0 } | if rtl { 0x1 } else { 0 };
        unsafe {
            GdipCreateStringFormat(flags, 0, &mut f);
            GdipSetStringFormatAlign(f, h);
            GdipSetStringFormatLineAlign(f, v);
            GdipSetStringFormatTrimming(f, 3);
        }
        StringFormat(f)
    }
}
impl Drop for StringFormat { fn drop(&mut self) { unsafe { GdipDeleteStringFormat(self.0); } } }

pub fn generic_default_format() -> P {
    let mut f = null_mut(); unsafe { GdipStringFormatGetGenericDefault(&mut f); } f
}

pub struct ImageAttributes(pub P);
impl ImageAttributes {
    pub fn tile_flip_xy() -> ImageAttributes {
        let mut ia = null_mut();
        unsafe { GdipCreateImageAttributes(&mut ia); GdipSetImageAttributesWrapMode(ia, 3, 0, 0); }
        ImageAttributes(ia)
    }
}
impl ImageAttributes {
    /// mirrored edges (for scaling without dark borders) and colors `sat` times more saturated
    pub fn saturated(sat: f32) -> ImageAttributes {
        let mut ia = null_mut();
        let (sr, sg, sb) = ((1.0 - sat) * 0.3086, (1.0 - sat) * 0.6094, (1.0 - sat) * 0.0820);
        let m: [f32; 25] = [
            sr + sat, sr, sr, 0.0, 0.0,
            sg, sg + sat, sg, 0.0, 0.0,
            sb, sb, sb + sat, 0.0, 0.0,
            0.0, 0.0, 0.0, 1.0, 0.0,
            0.0, 0.0, 0.0, 0.0, 1.0,
        ];
        unsafe {
            GdipCreateImageAttributes(&mut ia);
            GdipSetImageAttributesWrapMode(ia, 3, 0, 0);
            GdipSetImageAttributesColorMatrix(ia, 0, 1, &m, std::ptr::null(), 0);
        }
        ImageAttributes(ia)
    }
    /// multiplies the alpha of what is drawn by `a` (0..1)
    pub fn alpha(a: f32) -> ImageAttributes {
        let mut ia = null_mut();
        let mut m = [0f32; 25];
        m[0] = 1.0; m[6] = 1.0; m[12] = 1.0; m[18] = a; m[24] = 1.0;
        unsafe { GdipCreateImageAttributes(&mut ia); GdipSetImageAttributesColorMatrix(ia, 0, 1, &m, std::ptr::null(), 0); }
        ImageAttributes(ia)
    }
}
impl Drop for ImageAttributes { fn drop(&mut self) { unsafe { GdipDisposeImageAttributes(self.0); } } }

pub struct Bitmap { pub p: P, pub w: i32, pub h: i32 }
impl Bitmap {
    pub fn new(w: i32, h: i32, fmt: i32) -> Bitmap {
        let mut b = null_mut(); unsafe { GdipCreateBitmapFromScan0(w, h, 0, fmt, null_mut(), &mut b); } Bitmap { p: b, w, h }
    }
    /// wraps caller-owned memory (must outlive the bitmap)
    pub unsafe fn from_scan0(w: i32, h: i32, stride: i32, fmt: i32, bits: *mut u8) -> Bitmap {
        let mut b = null_mut(); GdipCreateBitmapFromScan0(w, h, stride, fmt, bits, &mut b); Bitmap { p: b, w, h }
    }
    pub fn from_hbitmap(h: *mut core::ffi::c_void) -> Bitmap {
        let mut b = null_mut();
        unsafe { GdipCreateBitmapFromHBITMAP(h, null_mut(), &mut b); }
        Bitmap { p: b, w: 0, h: 0 }
    }
    pub fn clone_area(&self, r: R, fmt: i32) -> Bitmap {
        let mut b = null_mut(); unsafe { GdipCloneBitmapAreaI(r.x, r.y, r.w, r.h, fmt, self.p, &mut b); } Bitmap { p: b, w: r.w, h: r.h }
    }
    pub fn hicon(&self) -> P { let mut i = null_mut(); unsafe { GdipCreateHICONFromBitmap(self.p, &mut i); } i }
    pub fn hbitmap(&self) -> P { let mut h = null_mut(); unsafe { GdipCreateHBITMAPFromBitmap(self.p, &mut h, 0xFF00_0000); } h }
    /// pixels as 0xAARRGGBB, top-down
    pub fn pixels(&self) -> Vec<u32> {
        let mut out = vec![0u32; (self.w * self.h) as usize];
        let mut d = BitmapData::default();
        let rc = [0, 0, self.w, self.h];
        unsafe {
            if GdipBitmapLockBits(self.p, &rc, 1, FMT_RGB32, &mut d) == 0 {
                for y in 0..self.h as usize {
                    let row = std::slice::from_raw_parts((d.scan0 as isize + y as isize * d.stride as isize) as *const u32, self.w as usize);
                    out[y * self.w as usize..(y + 1) * self.w as usize].copy_from_slice(row);
                }
                GdipBitmapUnlockBits(self.p, &mut d);
            }
        }
        out
    }
    pub fn save_png(&self, file: &str) -> Result<(), String> {
        let png = Guid { d1: 0x557C_F406, d2: 0x1A04, d3: 0x11D3, d4: [0x9A, 0x73, 0x00, 0x00, 0xF8, 0x1E, 0xF3, 0x2E] };
        let f = wide(file);
        let st = unsafe { GdipSaveImageToFile(self.p, f.as_ptr(), &png, null_mut()) };
        if st == 0 { Ok(()) } else { Err(format!("GDI+ error {}", st)) }
    }
}
impl Drop for Bitmap { fn drop(&mut self) { unsafe { GdipDisposeImage(self.p); } } }

pub struct Graphics(pub P);
impl Graphics {
    pub fn from_image(b: &Bitmap) -> Graphics { let mut g = null_mut(); unsafe { GdipGetImageGraphicsContext(b.p, &mut g); } Graphics(g) }
    pub fn from_hdc(hdc: P) -> Graphics { let mut g = null_mut(); unsafe { GdipCreateFromHDC(hdc, &mut g); } Graphics(g) }
    pub fn smoothing(&self, m: i32) { unsafe { GdipSetSmoothingMode(self.0, m); } }
    pub fn pixel_offset(&self, m: i32) { unsafe { GdipSetPixelOffsetMode(self.0, m); } }
    pub fn interp(&self, m: i32) { unsafe { GdipSetInterpolationMode(self.0, m); } }
    pub fn compositing(&self, m: i32) { unsafe { GdipSetCompositingMode(self.0, m); } }
    pub fn text_hint(&self, m: i32) { unsafe { GdipSetTextRenderingHint(self.0, m); } }
    pub fn clear(&self, c: u32) { unsafe { GdipGraphicsClear(self.0, c); } }
    pub fn save(&self) -> u32 { let mut s = 0; unsafe { GdipSaveGraphics(self.0, &mut s); } s }
    pub fn restore(&self, s: u32) { unsafe { GdipRestoreGraphics(self.0, s); } }
    pub fn translate(&self, x: f32, y: f32) { unsafe { GdipTranslateWorldTransform(self.0, x, y, 0); } }
    pub fn scale(&self, x: f32, y: f32) { unsafe { GdipScaleWorldTransform(self.0, x, y, 0); } }
    pub fn clip_rect(&self, r: R, mode: i32) { unsafe { GdipSetClipRectI(self.0, r.x, r.y, r.w, r.h, mode); } }
    pub fn clip_path(&self, p: &Path, mode: i32) { unsafe { GdipSetClipPath(self.0, p.0, mode); } }
    pub fn reset_clip(&self) { unsafe { GdipResetClip(self.0); } }

    pub fn line(&self, p: &Pen, x1: f32, y1: f32, x2: f32, y2: f32) { unsafe { GdipDrawLine(self.0, p.0, x1, y1, x2, y2); } }
    pub fn lines(&self, p: &Pen, pts: &[PointF]) { unsafe { GdipDrawLines(self.0, p.0, pts.as_ptr(), pts.len() as i32); } }
    pub fn lines_i(&self, p: &Pen, pts: &[Point]) { unsafe { GdipDrawLinesI(self.0, p.0, pts.as_ptr(), pts.len() as i32); } }
    pub fn rect(&self, p: &Pen, x: f32, y: f32, w: f32, h: f32) { unsafe { GdipDrawRectangle(self.0, p.0, x, y, w, h); } }
    pub fn rect_i(&self, p: &Pen, r: R) { unsafe { GdipDrawRectangleI(self.0, p.0, r.x, r.y, r.w, r.h); } }
    pub fn ellipse(&self, p: &Pen, x: f32, y: f32, w: f32, h: f32) { unsafe { GdipDrawEllipse(self.0, p.0, x, y, w, h); } }
    pub fn ellipse_i(&self, p: &Pen, r: R) { unsafe { GdipDrawEllipseI(self.0, p.0, r.x, r.y, r.w, r.h); } }
    pub fn arc(&self, p: &Pen, x: f32, y: f32, w: f32, h: f32, s: f32, sw: f32) { unsafe { GdipDrawArc(self.0, p.0, x, y, w, h, s, sw); } }
    pub fn polygon(&self, p: &Pen, pts: &[PointF]) { unsafe { GdipDrawPolygon(self.0, p.0, pts.as_ptr(), pts.len() as i32); } }
    pub fn path(&self, p: &Pen, path: &Path) { unsafe { GdipDrawPath(self.0, p.0, path.0); } }
    pub fn bezier(&self, p: &Pen, a: [f32; 8]) { unsafe { GdipDrawBezier(self.0, p.0, a[0], a[1], a[2], a[3], a[4], a[5], a[6], a[7]); } }
    pub fn fill_rect(&self, b: &Brush, x: f32, y: f32, w: f32, h: f32) { unsafe { GdipFillRectangle(self.0, b.0, x, y, w, h); } }
    pub fn fill_rect_i(&self, b: &Brush, r: R) { unsafe { GdipFillRectangleI(self.0, b.0, r.x, r.y, r.w, r.h); } }
    pub fn fill_ellipse(&self, b: &Brush, x: f32, y: f32, w: f32, h: f32) { unsafe { GdipFillEllipse(self.0, b.0, x, y, w, h); } }
    pub fn fill_ellipse_i(&self, b: &Brush, r: R) { unsafe { GdipFillEllipseI(self.0, b.0, r.x, r.y, r.w, r.h); } }
    pub fn fill_path(&self, b: &Brush, path: &Path) { unsafe { GdipFillPath(self.0, b.0, path.0); } }
    pub fn fill_polygon(&self, b: &Brush, pts: &[PointF]) { unsafe { GdipFillPolygon(self.0, b.0, pts.as_ptr(), pts.len() as i32, 0); } }

    pub fn image_rect(&self, img: &Bitmap, r: R) { unsafe { GdipDrawImageRectI(self.0, img.p, r.x, r.y, r.w, r.h); } }
    pub fn image_rr(&self, img: &Bitmap, dst: R, src: R, ia: Option<&ImageAttributes>) {
        unsafe {
            GdipDrawImageRectRectI(self.0, img.p, dst.x, dst.y, dst.w, dst.h, src.x, src.y, src.w, src.h,
                UNIT_PIXEL, ia.map(|a| a.0).unwrap_or(null_mut()), 0, null_mut());
        }
    }
    pub fn measure(&self, s: &[u16], f: &Font) -> (f32, f32) {
        let lr = RectF::default();
        let mut bb = RectF::default();
        unsafe { GdipMeasureString(self.0, s.as_ptr(), s.len() as i32, f.0, &lr, null_mut(), &mut bb, null_mut(), null_mut()); }
        (bb.w, bb.h)
    }
    /// text inside a box, laid out by `fmt`
    pub fn string_in(&self, s: &[u16], f: &Font, b: &Brush, r: RectF, fmt: &StringFormat) {
        unsafe { GdipDrawString(self.0, s.as_ptr(), s.len() as i32, f.0, &r, fmt.0, b.0); }
    }
    /// size of text wrapped to `width`
    pub fn measure_in(&self, s: &[u16], f: &Font, width: f32, fmt: &StringFormat) -> (f32, f32) {
        let lr = RectF { x: 0.0, y: 0.0, w: width, h: 0.0 };
        let mut bb = RectF::default();
        unsafe { GdipMeasureString(self.0, s.as_ptr(), s.len() as i32, f.0, &lr, fmt.0, &mut bb, null_mut(), null_mut()); }
        (bb.w, bb.h)
    }
    pub fn string(&self, s: &[u16], f: &Font, b: &Brush, x: f32, y: f32) {
        let lr = RectF { x, y, w: 0.0, h: 0.0 };
        unsafe { GdipDrawString(self.0, s.as_ptr(), s.len() as i32, f.0, &lr, null_mut(), b.0); }
    }
}
impl Drop for Graphics { fn drop(&mut self) { unsafe { GdipDeleteGraphics(self.0); } } }
