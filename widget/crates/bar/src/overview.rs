//! Workspace overview: a miniature of one workspace, its windows as outlined
//! rounded rectangles (just the shapes), drawn as one SVG image. Not a canvas:
//! on virgl only one canvas per frame drew its shapes (the rest came out blank).

use iced::widget::svg;
use iced::{Color, Element, Length};
use sys::sway::WsView;
use ui::Palette;

/// The miniature as a widget of `w` × `h`; clicks are handled by whoever wraps it.
pub fn preview<'a, M: 'a>(p: Palette, view: Option<&WsView>, screen: (f32, f32), bar: (bool, f32, f32), w: f32, h: f32) -> Element<'a, M> {
    svg(svg::Handle::from_memory(scene(p, view, screen, bar, w, h).into_bytes())).width(Length::Fixed(w)).height(Length::Fixed(h)).into()
}

fn rgba(c: Color) -> String {
    let [r, g, b, a] = c.into_rgba8();
    format!(r#"fill="rgb({r},{g},{b})" fill-opacity="{:.3}""#, a as f32 / 255.0)
}

fn stroke(c: Color, wd: f32) -> String {
    let [r, g, b, a] = c.into_rgba8();
    format!(r#"stroke="rgb({r},{g},{b})" stroke-opacity="{:.3}" stroke-width="{wd}""#, a as f32 / 255.0)
}

/// `view`: None for an empty workspace (sway forgets those until you go there).
/// `bar`: (island, inset from the edges, height) in screen px.
fn scene(p: Palette, view: Option<&WsView>, screen: (f32, f32), bar: (bool, f32, f32), bw: f32, bh_: f32) -> String {
    let (sw, sh) = view.map(|v| (v.w, v.h)).unwrap_or(screen);
    // the screen, letterboxed; inset by the stroke so the edge is never clipped
    let inset = 1.5;
    let k = ((bw - 2.0 * inset) / sw.max(1.0)).min((bh_ - 2.0 * inset) / sh.max(1.0));
    let (w, h) = (sw * k, sh * k);
    let (ox, oy) = ((bw - w) / 2.0, (bh_ - h) / 2.0);
    let mut s = format!(r#"<svg xmlns="http://www.w3.org/2000/svg" width="{bw}" height="{bh_}" viewBox="0 0 {bw} {bh_}">"#);
    s += &format!(
        r#"<rect x="{ox:.1}" y="{oy:.1}" width="{w:.1}" height="{h:.1}" rx="{r:.1}" {} {}/>"#,
        rgba(Palette::a(Color::BLACK, if p.dark { 0.28 } else { 0.08 })),
        stroke(p.line_a(0.12), 1.0),
        r = p.r
    );
    // the bar, filled only (an outline this close to the screen's own read as a double edge)
    let (island, bi, bhh) = bar;
    let bar_h = (bhh * k).max(4.0);
    if island {
        let gap = (bi * k).max(3.0);
        s += &format!(r#"<rect x="{:.1}" y="{:.1}" width="{:.1}" height="{bar_h:.1}" rx="{:.1}" {}/>"#, ox + gap, oy + gap, (w - 2.0 * gap).max(4.0), bar_h / 2.0, rgba(Palette::a(p.surface2, 0.95)));
    } else {
        // flush with the top, following the screen's rounded top corners
        let r = p.r.min(bar_h);
        s += &format!(
            r#"<path d="M{x0:.1},{y1:.1} V{yr:.1} Q{x0:.1},{y0:.1} {xr:.1},{y0:.1} H{xl:.1} Q{x1:.1},{y0:.1} {x1:.1},{yr:.1} V{y1:.1} Z" {}/>"#,
            rgba(Palette::a(p.surface2, 0.95)),
            x0 = ox + 0.5,
            x1 = ox + w - 0.5,
            y0 = oy + 0.5,
            y1 = oy + 0.5 + bar_h,
            yr = oy + 0.5 + r,
            xr = ox + 0.5 + r,
            xl = ox + w - 0.5 - r
        );
    }
    // tiled first, floating on top, the focused window last
    let mut order: Vec<_> = view.map(|v| v.windows.iter().collect()).unwrap_or_default();
    order.sort_by_key(|w| (w.floating, w.focused));
    let r = (p.r * k * 2.5).clamp(3.0, 8.0);
    for win in order {
        let (fill, edge, wd) = if win.focused { (Palette::a(p.accent, 0.20), p.accent, 2.0) } else { (Palette::a(p.surface2, 0.85), p.line_a(0.30), 1.0) };
        s += &format!(
            r#"<rect x="{:.1}" y="{:.1}" width="{:.1}" height="{:.1}" rx="{r:.1}" {} {}/>"#,
            ox + win.x * k + 1.0,
            oy + win.y * k + 1.0,
            (win.w * k - 2.0).max(4.0),
            (win.h * k - 2.0).max(4.0),
            rgba(fill),
            stroke(edge, wd)
        );
    }
    s + "</svg>"
}
