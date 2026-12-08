// Frosted glass in the spirit of Apple's materials, for toolbar, panels, tips, toast and settings:
// what is behind an element, strongly blurred and a bit more saturated (vibrancy), under a light
// tint of the theme's bar color, with a bright specular edge at the top fading down and a hairline
// outside. The tint adapts to what is behind: thinner over dark content, thicker over bright
// content, so text keeps a contrast of 4.5:1 or more (STYLE-GUIDE.md §6).
use crate::gdip::*;
use crate::settings::lum;
use crate::util::R;

const INTERP_HQ_BICUBIC: i32 = 7;
/// blur: two shrink steps (x4, then x4 again) and a smooth scale back up
const STEP: i32 = 4;
/// vibrancy: how much more saturated the background becomes
const SATURATION: f32 = 1.7;

fn shrink(src: &Bitmap, k: i32) -> Bitmap {
    let (w, h) = ((src.w / k).max(1), (src.h / k).max(1));
    let out = Bitmap::new(w, h, FMT_PARGB32);
    {
        let g = Graphics::from_image(&out);
        g.interp(INTERP_HQ_BILINEAR);
        g.pixel_offset(POM_HALF);
        let ia = ImageAttributes::tile_flip_xy();
        g.image_rr(src, R { x: 0, y: 0, w, h }, R { x: 0, y: 0, w: src.w, h: src.h }, Some(&ia));
    }
    out
}

/// `src` shows the screen area `area`; returns the blurred `target` part of it (target inside area)
pub fn blurred(src: &Bitmap, area: R, target: R) -> Bitmap {
    let small = shrink(&shrink(src, STEP), STEP);
    let out = Bitmap::new(target.w.max(1), target.h.max(1), FMT_PARGB32);
    {
        let g = Graphics::from_image(&out);
        g.interp(INTERP_HQ_BICUBIC);
        g.pixel_offset(POM_HALF);
        let ia = ImageAttributes::saturated(SATURATION);
        g.image_rr(&small, R { x: area.x - target.x, y: area.y - target.y, w: area.w, h: area.h }, R { x: 0, y: 0, w: small.w, h: small.h }, Some(&ia));
    }
    out
}

/// how much of the bar color goes over a background of brightness `behind` (0..255): as little as
/// possible, but enough to keep text readable. Dark glass thickens over bright content, light glass
/// over dark content. `strong` is for text-heavy surfaces (settings).
pub fn tint_for(bar: u32, behind: i32, strong: bool) -> i32 {
    let extra = if strong { 24 } else { 0 };
    if lum(bar) < 140 { (112 + behind * 2 / 5 + extra).clamp(108, 228) }
    else { (100 + (255 - behind) * 3 / 10 + extra).clamp(96, 210) }
}

/// average brightness (0..255) of a blurred background, from a sparse sample
pub fn brightness(b: &Bitmap) -> i32 {
    let px = b.pixels();
    if px.is_empty() { return 128; }
    let step = (px.len() / 400).max(1);
    let (mut sum, mut n) = (0i64, 0i64);
    for c in px.iter().step_by(step) { sum += lum(*c) as i64; n += 1; }
    (sum / n.max(1)) as i32
}

/// a glass panel: `bg` is the blurred background of `rect` (None: plain bar color)
pub fn panel(g: &Graphics, rect: R, rad: f32, bg: Option<&Bitmap>, bar: u32) {
    let path = round_r(rect, rad);
    let dark = lum(bar) < 140;
    match bg {
        Some(b) => {
            let st = g.save();
            g.clip_path(&path, CLIP_INTERSECT);
            g.compositing(COMP_OVER);
            g.image_rect(b, rect);
            g.restore(st);
            let behind = brightness(b);
            g.fill_path(&Brush::solid(with_alpha(tint_for(bar, behind, false), bar)), &path);
        }
        None => g.fill_path(&Brush::solid(with_alpha(250, bar)), &path),
    }
    let (top, bottom) = (rect.y as f32 - 1.0, rect.bottom() as f32 + 1.0);
    // soft light from the top
    let sheen = Brush::linear(pf(0.0, top), pf(0.0, bottom), with_alpha(if dark { 30 } else { 46 }, WHITE), with_alpha(0, WHITE));
    g.fill_path(&sheen, &path);
    // hairline outside, then the bright specular edge inside, strong at the top and fading down
    g.path(&Pen::new(with_alpha(if dark { 70 } else { 30 }, BLACK), 1.0), &round_r(rect.inflate(1, 1), rad + 1.0));
    let rim = Brush::linear(pf(0.0, top), pf(0.0, bottom), with_alpha(if dark { 120 } else { 230 }, WHITE), with_alpha(if dark { 14 } else { 90 }, WHITE));
    g.path(&Pen::from_brush(&rim, 1.0), &round_r(R { x: rect.x, y: rect.y, w: rect.w - 1, h: rect.h - 1 }, rad));
}
