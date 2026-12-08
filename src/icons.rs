// Vector icons on a 24x24 grid, in the logo's language (STYLE-GUIDE.md §5): one monoline stroke with
// round caps and joins, outlines not fills (fills only for small dots), one color.
use crate::gdip::*;
use std::f64::consts::PI;

fn p(x: f32, y: f32) -> PointF { pf(x, y) }
fn polar(a: f64, r: f32) -> PointF { pf(12.0 + (a.cos() as f32) * r, 12.0 + (a.sin() as f32) * r) }

/// stroke on the 24 grid for an icon `px` pixels wide: 2.6 up to 20 px, 2.3 up to 32 px, 2.0 above
pub fn stroke_for(px: f32) -> f32 { if px <= 20.5 { 2.6 } else if px <= 32.5 { 2.3 } else { 2.0 } }

/// `_stroke` is kept for the callers; the weight follows the style guide rule above
pub fn draw(g: &Graphics, name: &str, bx: RectF, c: u32, _stroke: f32) {
    let stroke = stroke_for(bx.w);
    let st = g.save();
    g.smoothing(SMOOTH_AA);
    g.pixel_offset(POM_HIGHQ);
    g.translate(bx.x, bx.y);
    let k = bx.w / 24.0;
    g.scale(k, k);
    let pn = Pen::round(c, stroke);
    let b = Brush::solid(c);
    match name {
        "pen" => {
            g.polygon(&pn, &[p(17.2, 2.8), p(21.2, 6.8), p(7.6, 20.4), p(2.6, 21.4), p(3.6, 16.4)]);
            g.line(&pn, 15.0, 5.0, 19.0, 9.0);
        }
        "line" => {
            g.line(&pn, 5.5, 18.5, 18.5, 5.5);
            g.fill_ellipse(&b, 3.0, 16.0, 5.0, 5.0);
            g.fill_ellipse(&b, 16.0, 3.0, 5.0, 5.0);
        }
        "arrow" => {
            g.line(&pn, 5.5, 18.5, 18.0, 6.0);
            g.lines(&pn, &[p(8.5, 6.0), p(18.0, 6.0), p(18.0, 15.5)]);
        }
        "rect" => g.path(&pn, &round_rect(3.5, 5.5, 17.0, 13.0, 2.5)),
        "ellipse" => g.ellipse(&pn, 3.0, 5.0, 18.0, 14.0),
        "marker" => {
            g.lines(&pn, &[p(9.0, 11.0), p(3.0, 17.0), p(3.0, 20.0), p(12.0, 20.0), p(15.0, 17.0)]);
            g.lines(&pn, &[p(21.5, 12.5), p(17.4, 16.6), p(14.6, 16.6), p(9.4, 11.4), p(9.4, 8.6), p(13.5, 4.5)]);
        }
        "text" => {
            g.lines(&pn, &[p(4.5, 7.5), p(4.5, 4.5), p(19.5, 4.5), p(19.5, 7.5)]);
            g.line(&pn, 12.0, 4.5, 12.0, 19.5);
            g.line(&pn, 9.0, 19.5, 15.0, 19.5);
        }
        "censor" => {
            // eye with a slash: hide what is underneath
            let eye = Path::new();
            eye.bezier([3.0, 12.0, 5.6, 7.6, 8.6, 5.8, 12.0, 5.8]);
            eye.bezier([12.0, 5.8, 15.4, 5.8, 18.4, 7.6, 21.0, 12.0]);
            eye.bezier([21.0, 12.0, 18.4, 16.4, 15.4, 18.2, 12.0, 18.2]);
            eye.bezier([12.0, 18.2, 8.6, 18.2, 5.6, 16.4, 3.0, 12.0]);
            eye.close();
            g.path(&pn, &eye);
            g.ellipse(&pn, 9.3, 9.3, 5.4, 5.4);
            g.line(&pn, 4.0, 20.0, 20.0, 4.0);
        }
        "minus" => g.line(&pn, 6.0, 12.0, 18.0, 12.0),
        "plus" => {
            g.line(&pn, 6.0, 12.0, 18.0, 12.0);
            g.line(&pn, 12.0, 6.0, 12.0, 18.0);
        }
        "undo" => {
            g.lines(&pn, &[p(9.0, 14.0), p(4.0, 9.0), p(9.0, 4.0)]);
            let gp = Path::new();
            gp.line(4.0, 9.0, 14.5, 9.0);
            gp.arc(9.0, 9.0, 11.0, 11.0, -90.0, 180.0);
            gp.line(14.5, 20.0, 11.0, 20.0);
            g.path(&pn, &gp);
        }
        "trash" => {
            g.line(&pn, 3.5, 6.5, 20.5, 6.5);
            g.lines(&pn, &[p(5.5, 6.5), p(6.5, 19.0), p(8.0, 20.5), p(16.0, 20.5), p(17.5, 19.0), p(18.5, 6.5)]);
            g.lines(&pn, &[p(8.5, 6.5), p(8.5, 4.5), p(9.5, 3.5), p(14.5, 3.5), p(15.5, 4.5), p(15.5, 6.5)]);
            g.line(&pn, 10.0, 11.0, 10.0, 16.5);
            g.line(&pn, 14.0, 11.0, 14.0, 16.5);
        }
        "board" => {
            g.path(&pn, &round_rect(2.5, 3.5, 19.0, 12.5, 2.0));
            g.line(&pn, 12.0, 16.0, 8.0, 21.0);
            g.line(&pn, 12.0, 16.0, 16.0, 21.0);
            g.lines(&pn, &[p(6.5, 12.0), p(9.5, 9.0), p(12.0, 11.0), p(16.5, 7.0)]);
        }
        "copy" => {
            g.path(&pn, &round_rect(8.5, 8.5, 12.5, 12.5, 2.5));
            let gp = Path::new();
            gp.line(8.5, 15.5, 5.5, 15.5);
            gp.arc(3.0, 10.5, 5.0, 5.0, 90.0, 90.0);
            gp.line(3.0, 13.0, 3.0, 5.5);
            gp.arc(3.0, 3.0, 5.0, 5.0, 180.0, 90.0);
            gp.line(5.5, 3.0, 13.0, 3.0);
            gp.arc(10.5, 3.0, 5.0, 5.0, 270.0, 90.0);
            gp.line(15.5, 5.5, 15.5, 8.5);
            g.path(&pn, &gp);
        }
        "save" => {
            g.line(&pn, 12.0, 3.5, 12.0, 15.0);
            g.lines(&pn, &[p(7.0, 10.0), p(12.0, 15.0), p(17.0, 10.0)]);
            g.lines(&pn, &[p(3.5, 15.0), p(3.5, 18.5), p(5.5, 20.5), p(18.5, 20.5), p(20.5, 18.5), p(20.5, 15.0)]);
        }
        "settings" => {
            let mut pts = Vec::new();
            for i in 0..8 {
                let a = i as f64 * PI / 4.0;
                pts.push(polar(a - 0.27, 7.2)); pts.push(polar(a - 0.15, 9.6));
                pts.push(polar(a + 0.15, 9.6)); pts.push(polar(a + 0.27, 7.2));
            }
            g.polygon(&pn, &pts);
            g.ellipse(&pn, 9.0, 9.0, 6.0, 6.0);
        }
        "close" => {
            g.line(&pn, 6.5, 6.5, 17.5, 17.5);
            g.line(&pn, 17.5, 6.5, 6.5, 17.5);
        }
        "grip" => {
            for x in 0..2 {
                for y in 0..3 {
                    g.fill_ellipse(&b, 7.4 + x as f32 * 6.0, 4.4 + y as f32 * 6.0, 3.2, 3.2);
                }
            }
        }
        // ---- new in the Rust version
        "snip" => {
            // viewfinder corners + lens
            g.lines(&pn, &[p(3.5, 8.5), p(3.5, 3.5), p(8.5, 3.5)]);
            g.lines(&pn, &[p(15.5, 3.5), p(20.5, 3.5), p(20.5, 8.5)]);
            g.lines(&pn, &[p(20.5, 15.5), p(20.5, 20.5), p(15.5, 20.5)]);
            g.lines(&pn, &[p(8.5, 20.5), p(3.5, 20.5), p(3.5, 15.5)]);
            g.ellipse(&pn, 8.5, 8.5, 7.0, 7.0);
        }
        "live" => {
            // broadcast: dot with two waves on each side
            g.fill_ellipse(&b, 9.5, 9.5, 5.0, 5.0);
            g.arc(&pn, 6.5, 6.5, 11.0, 11.0, 140.0, 80.0);
            g.arc(&pn, 6.5, 6.5, 11.0, 11.0, -40.0, 80.0);
            g.arc(&pn, 2.5, 2.5, 19.0, 19.0, 140.0, 80.0);
            g.arc(&pn, 2.5, 2.5, 19.0, 19.0, -40.0, 80.0);
        }
        "gripH" => {
            for x in 0..3 {
                for y in 0..2 {
                    g.fill_ellipse(&b, 4.4 + x as f32 * 6.0, 7.4 + y as f32 * 6.0, 3.2, 3.2);
                }
            }
        }
        "sticker" => {
            // a sticker with a peeled corner
            let gp = Path::new();
            gp.line(14.5, 20.5, 6.0, 20.5);
            gp.arc(3.5, 15.5, 5.0, 5.0, 90.0, 90.0);
            gp.line(3.5, 18.0, 3.5, 6.0);
            gp.arc(3.5, 3.5, 5.0, 5.0, 180.0, 90.0);
            gp.line(6.0, 3.5, 18.0, 3.5);
            gp.arc(15.5, 3.5, 5.0, 5.0, 270.0, 90.0);
            gp.line(20.5, 6.0, 20.5, 14.5);
            gp.close();
            g.path(&pn, &gp);
            g.lines(&pn, &[p(20.5, 14.5), p(15.5, 14.5), p(14.5, 15.5), p(14.5, 20.5)]);
            g.lines(&pn, &[p(8.5, 11.5), p(10.5, 13.5), p(14.5, 9.0)]);
        }
        "shapes" => {
            g.path(&pn, &round_rect(3.0, 3.5, 11.0, 9.0, 2.0));
            g.ellipse(&pn, 9.5, 10.0, 11.0, 11.0);
        }
        "more" => {
            for x in [5.5f32, 12.0, 18.5] { g.fill_ellipse(&b, x - 1.7, 10.3, 3.4, 3.4); }
        }
        "redo" => {
            g.lines(&pn, &[p(15.0, 14.0), p(20.0, 9.0), p(15.0, 4.0)]);
            let gp = Path::new();
            gp.line(20.0, 9.0, 9.5, 9.0);
            gp.arc(4.0, 9.0, 11.0, 11.0, 270.0, -180.0);
            gp.line(9.5, 20.0, 13.0, 20.0);
            g.path(&pn, &gp);
        }
        "help" => {
            g.ellipse(&pn, 3.0, 3.0, 18.0, 18.0);
            g.arc(&pn, 9.3, 6.6, 5.4, 5.4, 180.0, 230.0);
            g.line(&pn, 12.0, 12.2, 12.0, 13.6);
            g.fill_ellipse(&b, 11.0, 15.9, 2.0, 2.0);
        }
        "pointer" | "interact" => {
            // mouse pointer: use the apps below
            g.polygon(&pn, &[p(6.0, 3.5), p(6.0, 18.5), p(10.0, 14.8), p(12.8, 20.8), p(15.4, 19.6), p(12.7, 13.8), p(18.0, 13.6)]);
        }
        "static" => {
            // pause in a frame: the screen is frozen
            g.path(&pn, &round_rect(3.5, 4.5, 17.0, 15.0, 2.5));
            g.line(&pn, 10.0, 9.0, 10.0, 15.0);
            g.line(&pn, 14.0, 9.0, 14.0, 15.0);
        }
        "rotate" => {
            // a bar turning: row and column with a curved arrow
            g.path(&pn, &round_rect(3.5, 14.5, 10.0, 6.0, 1.5));
            g.path(&pn, &round_rect(14.5, 3.5, 6.0, 10.0, 1.5));
            g.arc(&pn, 3.5, 4.0, 14.0, 14.0, 180.0, 75.0);
            g.lines(&pn, &[p(5.5, 6.0), p(8.6, 5.0), p(8.8, 8.3)]);
        }
        "collapse" => {
            g.lines(&pn, &[p(7.0, 8.0), p(12.0, 13.0), p(17.0, 8.0)]);
            g.line(&pn, 6.0, 18.5, 18.0, 18.5);
        }
        _ => {}
    }
    drop(pn);
    drop(b);
    g.restore(st);
}

/// Writes a multi-size .ico (PNG-compressed entries)
pub fn export_ico(path: &str) -> std::io::Result<()> {
    let sizes = [16, 20, 24, 32, 40, 48, 64, 256];
    let tmp = std::env::temp_dir().join("inkpop_icon_tmp.png");
    let mut pngs: Vec<Vec<u8>> = Vec::new();
    for &sz in &sizes {
        let b = Bitmap::new(sz, sz, FMT_ARGB32);
        {
            let g = Graphics::from_image(&b);
            crate::logo::app_icon(&g, sz as f32);
        }
        b.save_png(&tmp.display().to_string()).map_err(std::io::Error::other)?;
        pngs.push(std::fs::read(&tmp)?);
    }
    let _ = std::fs::remove_file(&tmp);
    let mut w: Vec<u8> = Vec::new();
    w.extend_from_slice(&0u16.to_le_bytes());
    w.extend_from_slice(&1u16.to_le_bytes());
    w.extend_from_slice(&(sizes.len() as u16).to_le_bytes());
    let mut offset = 6 + 16 * sizes.len() as u32;
    for (i, &sz) in sizes.iter().enumerate() {
        let d = if sz >= 256 { 0u8 } else { sz as u8 };
        w.push(d); w.push(d); w.push(0); w.push(0);
        w.extend_from_slice(&1u16.to_le_bytes());
        w.extend_from_slice(&32u16.to_le_bytes());
        w.extend_from_slice(&(pngs[i].len() as u32).to_le_bytes());
        w.extend_from_slice(&offset.to_le_bytes());
        offset += pngs[i].len() as u32;
    }
    for p in &pngs { w.extend_from_slice(p); }
    std::fs::write(path, w)
}
