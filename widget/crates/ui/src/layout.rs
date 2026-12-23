//! Tiling layouts: names, glyphs, and the same geometry the olaflayout daemon produces,
//! used to draw the little previews in the picker and in Settings.

use crate::Palette;
use iced::{Element, Length, Rectangle};

#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub struct Layout {
    pub id: &'static str,
    pub glyph: &'static str,
    pub name: &'static str,
    pub desc: &'static str,
    /// SVG icon (icons.rs): the pattern drawn as a little window
    pub icon: &'static str,
}

pub const LAYOUTS: &[Layout] = &[
    Layout { id: "tile", glyph: "[]=", name: "Master / stack", desc: "One big window on the left, the rest stacked on the right.", icon: "layout-tile" },
    Layout { id: "bstack", glyph: "TTT", name: "Bottom stack", desc: "One big window on top, the rest side by side below.", icon: "layout-bstack" },
    Layout { id: "dwindle", glyph: "[\\]", name: "Fibonacci", desc: "Every new window splits the current one in half.", icon: "layout-dwindle" },
    Layout { id: "centered", glyph: "|M|", name: "Centered", desc: "The main window in the middle, the rest on both sides.", icon: "layout-centered" },
    Layout { id: "middle", glyph: "=M=", name: "Middle", desc: "The main window as a band across the middle, the rest in rows above and below.", icon: "layout-middle" },
    Layout { id: "grid", glyph: "###", name: "Grid", desc: "Every window the same size, in a near-square grid.", icon: "layout-grid" },
    Layout { id: "columns", glyph: "|||", name: "Columns", desc: "Side by side, equal widths.", icon: "layout-columns" },
    Layout { id: "rows", glyph: "===", name: "Rows", desc: "Stacked top to bottom, equal heights.", icon: "layout-rows" },
    Layout { id: "monocle", glyph: "[M]", name: "Monocle", desc: "One window at a time, tabs along the top.", icon: "layout-monocle" },
    Layout { id: "stacked", glyph: "[S]", name: "Stacked", desc: "One window at a time, titles stacked above.", icon: "layout-stacked" },
    Layout { id: "float", glyph: "><>", name: "Floating", desc: "Windows float freely; new ones too.", icon: "layout-float" },
    Layout { id: "manual", glyph: "[+]", name: "Manual", desc: "Plain sway: you decide where windows go.", icon: "layout-manual" },
];

pub fn by_id(id: &str) -> Layout {
    *LAYOUTS.iter().find(|l| l.id == id).unwrap_or(&LAYOUTS[0])
}

/// Window rectangles for `n` windows in a `w` x `h` area.
pub fn rects(id: &str, n: usize, w: f32, h: f32, g: f32) -> Vec<Rectangle> {
    let mut out = Vec::new();
    if n == 0 {
        return out;
    }
    let r = |x, y, w, h| Rectangle { x, y, width: w, height: h };
    match id {
        "monocle" | "stacked" => {}
        _ if n == 1 => out.push(r(0.0, 0.0, w, h)),
        "tile" => {
            let mw = (w - g) * 0.55;
            out.push(r(0.0, 0.0, mw, h));
            let k = (n - 1) as f32;
            let sh = (h - g * (k - 1.0)) / k;
            for i in 0..n - 1 {
                out.push(r(mw + g, i as f32 * (sh + g), w - mw - g, sh));
            }
        }
        "bstack" => {
            let mh = (h - g) * 0.55;
            out.push(r(0.0, 0.0, w, mh));
            let k = (n - 1) as f32;
            let sw = (w - g * (k - 1.0)) / k;
            for i in 0..n - 1 {
                out.push(r(i as f32 * (sw + g), mh + g, sw, h - mh - g));
            }
        }
        "centered" => {
            if n == 2 {
                let a = (w - g) / 2.0;
                out.push(r(0.0, 0.0, a, h));
                out.push(r(a + g, 0.0, a, h));
            } else {
                let mw = w * 0.5;
                let sw = (w - mw - 2.0 * g) / 2.0;
                out.push(r(sw + g, 0.0, mw, h));
                let rest: Vec<usize> = (1..n).collect();
                for (side, x) in [(0usize, sw + g + mw + g), (1, 0.0)] {
                    let col: Vec<_> = rest.iter().skip(side).step_by(2).collect();
                    let k = col.len() as f32;
                    let ch = (h - g * (k - 1.0)) / k;
                    for i in 0..col.len() {
                        out.push(r(x, i as f32 * (ch + g), sw, ch));
                    }
                }
            }
        }
        "middle" => {
            if n == 2 {
                let a = (h - g) / 2.0;
                out.push(r(0.0, 0.0, w, a));
                out.push(r(0.0, a + g, w, a));
            } else {
                let mh = h * 0.5;
                let rh = (h - mh - 2.0 * g) / 2.0;
                out.push(r(0.0, rh + g, w, mh));
                // even extras go below, odd ones above (the daemon alternates the same way)
                for (side, y) in [(0usize, rh + g + mh + g), (1, 0.0)] {
                    let k = (1..n).skip(side).step_by(2).count();
                    let cw = (w - g * (k as f32 - 1.0)) / k as f32;
                    for i in 0..k {
                        out.push(r(i as f32 * (cw + g), y, cw, rh));
                    }
                }
            }
        }
        "grid" => {
            let mut cols = 1;
            while cols * cols < n {
                cols += 1;
            }
            let (base, extra) = (n / cols, n % cols);
            let cw = (w - g * (cols as f32 - 1.0)) / cols as f32;
            for c in 0..cols {
                let k = base + usize::from(c < extra);
                let ch = (h - g * (k as f32 - 1.0)) / k as f32;
                for i in 0..k {
                    out.push(r(c as f32 * (cw + g), i as f32 * (ch + g), cw, ch));
                }
            }
        }
        "rows" => {
            let rh = (h - g * (n as f32 - 1.0)) / n as f32;
            for i in 0..n {
                out.push(r(0.0, i as f32 * (rh + g), w, rh));
            }
        }
        "float" => {
            for i in 0..n {
                let o = i as f32 * w * 0.12;
                out.push(r(o, o * 0.6, w * 0.6, h * 0.62));
            }
        }
        "dwindle" => {
            let (mut x, mut y, mut cw, mut ch) = (0.0, 0.0, w, h);
            for i in 0..n {
                if i == n - 1 {
                    out.push(r(x, y, cw, ch));
                    break;
                }
                if cw >= ch {
                    let a = (cw - g) / 2.0;
                    out.push(r(x, y, a, ch));
                    x += a + g;
                    cw = a;
                } else {
                    let a = (ch - g) / 2.0;
                    out.push(r(x, y, cw, a));
                    y += a + g;
                    ch = a;
                }
            }
        }
        _ => {
            let cw = (w - g * (n as f32 - 1.0)) / n as f32;
            for i in 0..n {
                out.push(r(i as f32 * (cw + g), 0.0, cw, h));
            }
        }
    }
    out
}

/// The rectangles of a preview and their colours (master / active tab in the accent).
fn preview_parts(id: &str, p: Palette, w: f32, h: f32) -> Vec<(Rectangle, iced::Color)> {
    let (g, n) = (4.0, 4usize);
    let on = Palette::a(p.accent, 0.85);
    let off = Palette::a(p.fg, 0.22);
    let body = Palette::a(p.accent, 0.5);
    let r = |x, y, w: f32, h: f32| Rectangle { x, y, width: w.max(1.0), height: h.max(1.0) };
    let mut out = Vec::new();
    match id {
        "monocle" => {
            let tw = (w - g * (n as f32 - 1.0)) / n as f32;
            for i in 0..n {
                out.push((r(i as f32 * (tw + g), 0.0, tw, 8.0), if i == 0 { on } else { off }));
            }
            out.push((r(0.0, 12.0, w, h - 12.0), body));
        }
        "stacked" => {
            for i in 0..n {
                out.push((r(0.0, i as f32 * 7.0, w, 5.0), if i == 0 { on } else { off }));
            }
            let top = n as f32 * 7.0 + 2.0;
            out.push((r(0.0, top, w, h - top), body));
        }
        id => {
            for (i, rc) in rects(id, n, w, h, g).into_iter().enumerate() {
                out.push((rc, if i == 0 { on } else { off }));
            }
        }
    }
    out
}

/// Small drawing of a layout (width `w`, height 0.6 w), as one SVG image. Not a canvas
/// (iced's canvas in Settings drew only one of the ten previews) and not stacked
/// containers (on virgl only the first layers of a stack were drawn): an image is
/// a single texture, which every GPU path draws.
pub fn preview<'a, M: 'a>(id: &'static str, p: Palette, w: f32) -> Element<'a, M> {
    use iced::widget::svg;
    let h = w * 0.6;
    svg(svg::Handle::from_memory(preview_svg(id, p, w, h).into_bytes())).width(Length::Fixed(w)).height(Length::Fixed(h)).into()
}

fn preview_svg(id: &str, p: Palette, w: f32, h: f32) -> String {
    let mut out = format!(r#"<svg xmlns="http://www.w3.org/2000/svg" width="{w}" height="{h}" viewBox="0 0 {w} {h}">"#);
    for (rc, c) in preview_parts(id, p, w, h) {
        let [r, g, b, a] = c.into_rgba8();
        out.push_str(&format!(
            r#"<rect x="{:.1}" y="{:.1}" width="{:.1}" height="{:.1}" rx="3" fill="rgb({r},{g},{b})" fill-opacity="{:.3}"/>"#,
            rc.x, rc.y, rc.width, rc.height, a as f32 / 255.0
        ));
    }
    out.push_str("</svg>");
    out
}
