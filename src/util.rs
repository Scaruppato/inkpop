// Small helpers: UTF-16 strings and an integer rectangle with System.Drawing.Rectangle semantics.
#![allow(dead_code)]

pub fn wide(s: &str) -> Vec<u16> { s.encode_utf16().chain(std::iter::once(0)).collect() }
pub fn utf16(s: &str) -> Vec<u16> { s.encode_utf16().collect() }

#[derive(Clone, Copy, Default, Debug, PartialEq, Eq)]
pub struct R { pub x: i32, pub y: i32, pub w: i32, pub h: i32 }

pub fn r(x: i32, y: i32, w: i32, h: i32) -> R { R { x, y, w, h } }

impl R {
    pub fn ltrb(l: i32, t: i32, rr: i32, b: i32) -> R { R { x: l, y: t, w: rr - l, h: b - t } }
    pub fn right(&self) -> i32 { self.x + self.w }
    pub fn bottom(&self) -> i32 { self.y + self.h }
    pub fn is_empty(&self) -> bool { self.w <= 0 || self.h <= 0 }
    pub fn contains(&self, x: i32, y: i32) -> bool { x >= self.x && x < self.right() && y >= self.y && y < self.bottom() }
    pub fn inflate(&self, dx: i32, dy: i32) -> R { R { x: self.x - dx, y: self.y - dy, w: self.w + 2 * dx, h: self.h + 2 * dy } }
    pub fn offset(&self, dx: i32, dy: i32) -> R { R { x: self.x + dx, y: self.y + dy, w: self.w, h: self.h } }
    pub fn union(&self, o: &R) -> R {
        R::ltrb(self.x.min(o.x), self.y.min(o.y), self.right().max(o.right()), self.bottom().max(o.bottom()))
    }
    /// Rectangle.Intersect: empty rectangle when they don't overlap
    pub fn intersect(&self, o: &R) -> R {
        let l = self.x.max(o.x);
        let t = self.y.max(o.y);
        let rr = self.right().min(o.right());
        let b = self.bottom().min(o.bottom());
        if rr >= l && b >= t { R::ltrb(l, t, rr, b) } else { R::default() }
    }
    pub fn intersects(&self, o: &R) -> bool {
        o.x < self.right() && self.x < o.right() && o.y < self.bottom() && self.y < o.bottom()
    }
}

/// string.Format-style "{0}" replacement
pub fn fmt(s: &str, args: &[&str]) -> String {
    let mut out = s.to_string();
    for (i, a) in args.iter().enumerate() { out = out.replace(&format!("{{{}}}", i), a); }
    out
}
