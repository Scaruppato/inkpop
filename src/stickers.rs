// Stickers: ready-made marks placed with one click (correct, wrong, warning, numbered steps...).
// Minimal, in the logo's language: flat shapes with no rim or shadow, symbols drawn with one
// monoline stroke (round caps and joins). Each fits a `size` square centered on (cx, cy).
// The colors are ink colors (STYLE-GUIDE.md §3): they belong to what the user draws.
// `alpha` (0..1) is used for the preview under the mouse.
use crate::gdip::*;

pub const COUNT: usize = 10;
pub const CHECK: usize = 0;
pub const NUMBER: usize = 7;
/// translation keys of the sticker names
pub const NAMES: [&str; COUNT] = ["stCheck", "stCross", "stWarn", "stQuestion", "stInfo", "stStar", "stHeart", "stNumber", "stClick", "stNo"];

const GREEN: u32 = 0xFF22C55E;
const RED: u32 = 0xFFEF4444;
const AMBER: u32 = 0xFFF59E0B;
const BLUE: u32 = 0xFF3B82F6;
const SKY: u32 = 0xFF0EA5E9;
const YELLOW: u32 = 0xFFFACC15;
const PINK: u32 = 0xFFEC4899;
const INK_BLACK: u32 = 0xFF111111;

fn fade(c: u32, alpha: f32) -> u32 { with_alpha((ca(c) as f32 * alpha) as i32, c) }

/// draws sticker `kind`; `color` is used by the numbered step, `num` is its number
pub fn draw(g: &Graphics, kind: usize, cx: f32, cy: f32, size: f32, color: u32, num: u32, alpha: f32, fam: &FontFamily) {
    let (x0, y0) = (cx - size / 2.0, cy - size / 2.0);
    let p = |u: f32, v: f32| pf(x0 + u * size, y0 + v * size);
    let a = |c: u32| fade(c, alpha);
    let line_w = (size * 0.085).max(1.8);
    let glyph = |c: u32| Pen::round(a(c), line_w);
    let st = g.save();
    g.smoothing(SMOOTH_AA);
    g.pixel_offset(POM_HIGHQ);
    let disc = |c: u32| g.fill_ellipse(&Brush::solid(a(c)), x0, y0, size, size);
    let seg = |pen: &Pen, a0: PointF, a1: PointF| g.line(pen, a0.x, a0.y, a1.x, a1.y);

    match kind {
        0 => { // correct
            disc(GREEN);
            g.lines(&glyph(WHITE), &[p(0.30, 0.52), p(0.44, 0.66), p(0.71, 0.38)]);
        }
        1 => { // wrong
            disc(RED);
            let pen = glyph(WHITE);
            seg(&pen, p(0.36, 0.36), p(0.64, 0.64));
            seg(&pen, p(0.64, 0.36), p(0.36, 0.64));
        }
        2 => { // warning: triangle with rounded corners
            let tri = [p(0.5, 0.12), p(0.92, 0.86), p(0.08, 0.86)];
            g.fill_polygon(&Brush::solid(a(AMBER)), &tri);
            g.polygon(&Pen::round(a(AMBER), size * 0.1), &tri);
            let dark = glyph(INK_BLACK);
            seg(&dark, p(0.5, 0.42), p(0.5, 0.6));
            let d = line_w * 1.25;
            g.fill_ellipse(&Brush::solid(a(INK_BLACK)), cx - d / 2.0, y0 + 0.73 * size - d / 2.0, d, d);
        }
        3 => { // question
            disc(BLUE);
            let q = Path::new();
            q.arc(x0 + 0.38 * size, y0 + 0.25 * size, 0.24 * size, 0.24 * size, 190.0, 250.0);
            let end = (x0 + 0.5 * size, y0 + 0.57 * size);
            let ang = (80.0f32).to_radians();
            let (sx, sy) = (x0 + 0.5 * size + 0.12 * size * ang.cos(), y0 + 0.37 * size + 0.12 * size * ang.sin());
            q.line(sx, sy, end.0, end.1 - 0.06 * size);
            q.line(end.0, end.1 - 0.06 * size, end.0, end.1);
            g.path(&glyph(WHITE), &q);
            let d = line_w * 1.25;
            g.fill_ellipse(&Brush::solid(a(WHITE)), cx - d / 2.0, y0 + 0.72 * size - d / 2.0, d, d);
        }
        4 => { // info
            disc(SKY);
            let d = line_w * 1.25;
            g.fill_ellipse(&Brush::solid(a(WHITE)), cx - d / 2.0, y0 + 0.31 * size - d / 2.0, d, d);
            seg(&glyph(WHITE), p(0.5, 0.45), p(0.5, 0.70));
        }
        5 => { // star, soft corners
            let mut pts = Vec::new();
            for i in 0..10 {
                let ang = -std::f32::consts::FRAC_PI_2 + i as f32 * std::f32::consts::PI / 5.0;
                let rr = if i % 2 == 0 { 0.44 } else { 0.19 };
                pts.push(pf(cx + ang.cos() * rr * size, cy + 0.03 * size + ang.sin() * rr * size));
            }
            g.fill_polygon(&Brush::solid(a(YELLOW)), &pts);
            g.polygon(&Pen::round(a(YELLOW), size * 0.06), &pts);
        }
        6 => { // heart: two arcs into a point, drawn with curves
            let h = Path::new();
            let u = |x: f32, y: f32| (x0 + x / 24.0 * size, y0 + y / 24.0 * size);
            let b = |p0: (f32, f32), c1: (f32, f32), c2: (f32, f32), e: (f32, f32)| [p0.0, p0.1, c1.0, c1.1, c2.0, c2.1, e.0, e.1];
            h.bezier(b(u(12.0, 20.5), u(6.0, 16.2), u(2.6, 12.7), u(2.6, 9.0)));
            h.bezier(b(u(2.6, 9.0), u(2.6, 6.0), u(4.9, 3.8), u(7.7, 3.8)));
            h.bezier(b(u(7.7, 3.8), u(9.5, 3.8), u(11.1, 4.8), u(12.0, 6.4)));
            h.bezier(b(u(12.0, 6.4), u(12.9, 4.8), u(14.5, 3.8), u(16.3, 3.8)));
            h.bezier(b(u(16.3, 3.8), u(19.1, 3.8), u(21.4, 6.0), u(21.4, 9.0)));
            h.bezier(b(u(21.4, 9.0), u(21.4, 12.7), u(18.0, 16.2), u(12.0, 20.5)));
            h.close();
            g.fill_path(&Brush::solid(a(PINK)), &h);
            g.path(&Pen::round(a(PINK), size * 0.05), &h);
        }
        7 => { // numbered step, in the current color
            let c = with_alpha(255, color);
            disc(c);
            let fg = if crate::settings::lum(c) > 150 { INK_BLACK } else { WHITE };
            let n = num.to_string();
            let k = if n.len() >= 3 { 0.38 } else if n.len() == 2 { 0.48 } else { 0.56 };
            centered_text(g, &n, cx, cy, size * k, a(fg), fam);
        }
        8 => { // click here: just the pointer and its click marks, dark with a white halo
            let arrow = [p(0.36, 0.26), p(0.36, 0.80), p(0.49, 0.67), p(0.58, 0.86), p(0.66, 0.82), p(0.57, 0.64), p(0.74, 0.64)];
            let halo = Pen::round(a(WHITE), (size * 0.13).max(3.0));
            let ink = Pen::round(a(INK_BLACK), (size * 0.065).max(1.6));
            let rays = [(p(0.25, 0.24), p(0.18, 0.17)), (p(0.36, 0.16), p(0.36, 0.07)), (p(0.25, 0.36), p(0.15, 0.36))];
            g.polygon(&halo, &arrow);
            for (r0, r1) in rays { seg(&halo, r0, r1); }
            g.fill_polygon(&Brush::solid(a(WHITE)), &arrow);
            g.polygon(&ink, &arrow);
            for (r0, r1) in rays { seg(&ink, r0, r1); }
        }
        _ => { // not allowed
            disc(RED);
            let pen = glyph(WHITE);
            let r = 0.22 * size;
            g.ellipse(&pen, cx - r, cy - r, 2.0 * r, 2.0 * r);
            let o = r * std::f32::consts::FRAC_1_SQRT_2;
            g.line(&pen, cx - o, cy - o, cx + o, cy + o);
        }
    }
    g.restore(st);
}

/// text centered on (cx, cy) by the outline of its glyphs, so digits sit in the middle of the disc
fn centered_text(g: &Graphics, s: &str, cx: f32, cy: f32, px: f32, color: u32, fam: &FontFamily) {
    let path = Path::new();
    let w = crate::util::utf16(s);
    path.add_string(&w, fam, STYLE_BOLD, px, 0.0, 0.0, generic_default_format());
    let b = path.bounds();
    let st = g.save();
    g.translate(cx - (b.x + b.w / 2.0), cy - (b.y + b.h / 2.0));
    g.fill_path(&Brush::solid(color), &path);
    g.restore(st);
}

/// the icon of the sticker button / picker: the sticker itself, small
pub fn icon(g: &Graphics, kind: usize, bx: RectF, color: u32, fam: &FontFamily) {
    draw(g, kind, bx.x + bx.w / 2.0, bx.y + bx.h / 2.0, bx.w, color, 1, 1.0, fam);
}
