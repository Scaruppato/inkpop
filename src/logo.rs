// The InkPop logo, drawn from the official SVG files (res/logo, copied from logo/final and logo/dist)
// at the exact pixel size it is shown at, so it stays sharp at any scale.
// Brand rules (STYLE-GUIDE.md §2): only black or white, never distorted, never re-typed in a font.
//
// The files use a small subset of SVG: <g transform="translate(x y) scale(k)">, <path d> with absolute
// M L H V C A commands, stroke-width, and <circle>. That is all this reader understands.
use crate::gdip::*;

const SYMBOL: &str = include_str!("../res/logo/inkpop-symbol.svg");
const SYMBOL_SMALL: &str = include_str!("../res/logo/inkpop-symbol-small.svg");
const LOCKUP: &str = include_str!("../res/logo/inkpop-horizontal.svg");

#[derive(Clone, Copy)]
struct Tf { tx: f32, ty: f32, s: f32 }
impl Tf {
    fn then(self, o: Tf) -> Tf { Tf { tx: self.tx + self.s * o.tx, ty: self.ty + self.s * o.ty, s: self.s * o.s } }
    fn p(self, x: f32, y: f32) -> (f32, f32) { (self.tx + self.s * x, self.ty + self.s * y) }
}

enum Item { Stroke { d: String, width: f32, tf: Tf }, Dot { cx: f32, cy: f32, r: f32, tf: Tf } }

struct Svg { vb: (f32, f32, f32, f32), items: Vec<Item> }

fn attr<'a>(tag: &'a str, name: &str) -> Option<&'a str> {
    let key = format!(" {}=\"", name);
    let i = tag.find(&key)? + key.len();
    let j = tag[i..].find('"')? + i;
    Some(&tag[i..j])
}

fn nums(s: &str) -> Vec<f32> {
    s.split([' ', ',', '(', ')'])
        .filter_map(|t| t.trim().parse::<f32>().ok()).collect()
}

fn parse_tf(s: &str) -> Tf {
    let mut tf = Tf { tx: 0.0, ty: 0.0, s: 1.0 };
    let mut rest = s;
    while let Some(i) = rest.find(|c: char| c.is_ascii_alphabetic()) {
        let r = &rest[i..];
        let open = r.find('(').unwrap_or(r.len());
        let close = r.find(')').unwrap_or(r.len());
        let name = &r[..open];
        let args = nums(&r[open.min(r.len())..close.min(r.len())]);
        let step = match name {
            "translate" => Tf { tx: *args.first().unwrap_or(&0.0), ty: *args.get(1).unwrap_or(&0.0), s: 1.0 },
            "scale" => Tf { tx: 0.0, ty: 0.0, s: *args.first().unwrap_or(&1.0) },
            _ => Tf { tx: 0.0, ty: 0.0, s: 1.0 },
        };
        tf = tf.then(step);
        rest = &r[(close + 1).min(r.len())..];
    }
    tf
}

fn parse(src: &str) -> Svg {
    let mut vb = (0.0, 0.0, 256.0, 256.0);
    let mut stack = vec![Tf { tx: 0.0, ty: 0.0, s: 1.0 }];
    let mut items = Vec::new();
    let mut rest = src;
    while let Some(i) = rest.find('<') {
        let j = match rest[i..].find('>') { Some(j) => i + j, None => break };
        let tag = &rest[i..=j];
        let top = *stack.last().unwrap();
        if tag.starts_with("<svg") {
            if let Some(v) = attr(tag, "viewBox") { let n = nums(v); if n.len() == 4 { vb = (n[0], n[1], n[2], n[3]); } }
        } else if tag.starts_with("<g") {
            let tf = attr(tag, "transform").map(parse_tf).unwrap_or(Tf { tx: 0.0, ty: 0.0, s: 1.0 });
            stack.push(top.then(tf));
        } else if tag.starts_with("</g") {
            if stack.len() > 1 { stack.pop(); }
        } else if tag.starts_with("<path") {
            if let Some(d) = attr(tag, "d") {
                let width = attr(tag, "stroke-width").and_then(|w| w.parse().ok()).unwrap_or(20.0);
                items.push(Item::Stroke { d: d.to_string(), width, tf: top });
            }
        } else if tag.starts_with("<circle") {
            let g = |n: &str| attr(tag, n).and_then(|v| v.parse::<f32>().ok()).unwrap_or(0.0);
            items.push(Item::Dot { cx: g("cx"), cy: g("cy"), r: g("r"), tf: top });
        }
        rest = &rest[j + 1..];
    }
    Svg { vb, items }
}

/// SVG path data -> GDI+ path, in viewBox units
fn build_path(d: &str, tf: Tf) -> Path {
    let path = Path::new();
    let mut toks: Vec<String> = Vec::new();
    let mut cur = String::new();
    for c in d.chars() {
        if c.is_ascii_alphabetic() {
            if !cur.is_empty() { toks.push(std::mem::take(&mut cur)); }
            toks.push(c.to_string());
        } else if c == ' ' || c == ',' {
            if !cur.is_empty() { toks.push(std::mem::take(&mut cur)); }
        } else if c == '-' && !cur.is_empty() && !cur.ends_with('e') {
            toks.push(std::mem::take(&mut cur));
            cur.push(c);
        } else {
            cur.push(c);
        }
    }
    if !cur.is_empty() { toks.push(cur); }
    let mut i = 0;
    let (mut x, mut y) = (0f32, 0f32);
    let mut cmd = 'M';
    let num = |i: &mut usize| -> f32 { let v = toks.get(*i).and_then(|t| t.parse().ok()).unwrap_or(0.0); *i += 1; v };
    let mut first = true;
    while i < toks.len() {
        if toks[i].chars().all(|c| c.is_ascii_alphabetic()) { cmd = toks[i].chars().next().unwrap(); i += 1; continue; }
        match cmd {
            'M' => {
                x = num(&mut i); y = num(&mut i);
                if !first { path.start_figure(); }
                first = false;
                cmd = 'L';
            }
            'L' => { let (nx, ny) = (num(&mut i), num(&mut i)); seg_line(&path, tf, x, y, nx, ny); x = nx; y = ny; }
            'H' => { let nx = num(&mut i); seg_line(&path, tf, x, y, nx, y); x = nx; }
            'V' => { let ny = num(&mut i); seg_line(&path, tf, x, y, x, ny); y = ny; }
            'C' => {
                let v: Vec<f32> = (0..6).map(|_| num(&mut i)).collect();
                let (a, b) = tf.p(x, y);
                let (c1, c2) = tf.p(v[0], v[1]);
                let (c3, c4) = tf.p(v[2], v[3]);
                let (e1, e2) = tf.p(v[4], v[5]);
                path.bezier([a, b, c1, c2, c3, c4, e1, e2]);
                x = v[4]; y = v[5];
            }
            'A' => {
                let v: Vec<f32> = (0..7).map(|_| num(&mut i)).collect();
                arc(&path, tf, x, y, v[0], v[3] != 0.0, v[4] != 0.0, v[5], v[6]);
                x = v[5]; y = v[6];
            }
            _ => { i += 1; }
        }
    }
    path
}

fn seg_line(p: &Path, tf: Tf, x0: f32, y0: f32, x1: f32, y1: f32) {
    let (a, b) = tf.p(x0, y0);
    let (c, d) = tf.p(x1, y1);
    p.line(a, b, c, d);
}

/// circular SVG arc (rx = ry, no rotation) from (x0,y0) to (x1,y1), endpoint -> center form
fn arc(p: &Path, tf: Tf, x0: f32, y0: f32, r: f32, large: bool, sweep: bool, x1: f32, y1: f32) {
    let (dx, dy) = ((x0 - x1) / 2.0, (y0 - y1) / 2.0);
    let d2 = dx * dx + dy * dy;
    let r = r.max(d2.sqrt());
    let k = ((r * r - d2) / d2.max(1e-9)).max(0.0).sqrt() * if large == sweep { -1.0 } else { 1.0 };
    let (cx, cy) = ((x0 + x1) / 2.0 + k * dy, (y0 + y1) / 2.0 - k * dx);
    let a0 = (y0 - cy).atan2(x0 - cx).to_degrees();
    let a1 = (y1 - cy).atan2(x1 - cx).to_degrees();
    let mut sw = a1 - a0;
    if sweep && sw <= 0.0 { sw += 360.0; }
    if !sweep && sw >= 0.0 { sw -= 360.0; }
    let (ox, oy) = tf.p(cx - r, cy - r);
    p.arc(ox, oy, 2.0 * r * tf.s, 2.0 * r * tf.s, a0, sw);
}

fn draw_svg(g: &Graphics, src: &str, x: f32, y: f32, height: f32, color: u32) -> f32 {
    let svg = parse(src);
    let k = height / svg.vb.3;
    let st = g.save();
    g.smoothing(SMOOTH_AA);
    g.pixel_offset(POM_HIGHQ);
    g.translate(x, y);
    g.scale(k, k);
    g.translate(-svg.vb.0, -svg.vb.1);
    for it in &svg.items {
        match it {
            Item::Stroke { d, width, tf } => {
                let path = build_path(d, *tf);
                g.path(&Pen::round(color, width * tf.s), &path);
            }
            Item::Dot { cx, cy, r, tf } => {
                let (px, py) = tf.p(*cx, *cy);
                let rr = r * tf.s;
                g.fill_ellipse(&Brush::solid(color), px - rr, py - rr, 2.0 * rr, 2.0 * rr);
            }
        }
    }
    g.restore(st);
    svg.vb.2 * k
}

/// the symbol in a `size` square (uses the thicker small master at 32 px and below)
pub fn symbol(g: &Graphics, x: f32, y: f32, size: f32, color: u32) {
    draw_svg(g, if size <= 32.0 { SYMBOL_SMALL } else { SYMBOL }, x, y, size, color);
}

/// the horizontal lockup (symbol + wordmark) at `height`; returns its width
pub fn lockup(g: &Graphics, x: f32, y: f32, height: f32, color: u32) -> f32 {
    draw_svg(g, LOCKUP, x, y, height, color)
}


/// brand rule: pure black on light backgrounds, pure white on dark ones
pub fn color_on(bg: u32) -> u32 { if crate::settings::lum(bg) > 140 { BLACK } else { WHITE } }

/// the app icon (white symbol on a black rounded square), as in logo/dist/symbol/inkpop-symbol-app-icon.svg
pub fn app_icon(g: &Graphics, size: f32) {
    g.smoothing(SMOOTH_AA);
    g.pixel_offset(POM_HIGHQ);
    let k = size / 256.0;
    g.fill_path(&Brush::solid(BLACK), &round_rect(0.0, 0.0, size, size, 57.6 * k));
    let st = g.save();
    g.translate(21.08 * k, 24.32 * k);
    g.scale(0.81, 0.81);
    draw_svg(g, SYMBOL_SMALL, 0.0, 0.0, size, WHITE);
    g.restore(st);
}
