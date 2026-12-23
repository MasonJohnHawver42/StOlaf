//! App icons for the launcher: our own tiles for apps we know (widget/assets/apps,
//! one style for all), the app's theme icon otherwise, a lettered tile last.

use crate::Palette;
use iced::widget::{container, image, svg, text};
use iced::{Color, Element, Font, Length};
use std::collections::HashMap;
use std::path::Path;
use std::sync::LazyLock;

const ASSETS: &[(&str, &[u8])] = &[
    ("bluetooth", include_bytes!("../../../assets/apps/bluetooth.svg")),
    ("browser", include_bytes!("../../../assets/apps/browser.svg")),
    ("code", include_bytes!("../../../assets/apps/code.svg")),
    ("displays", include_bytes!("../../../assets/apps/displays.svg")),
    ("files", include_bytes!("../../../assets/apps/files.svg")),
    ("mixer", include_bytes!("../../../assets/apps/mixer.svg")),
    ("monitor", include_bytes!("../../../assets/apps/monitor.svg")),
    ("network", include_bytes!("../../../assets/apps/network.svg")),
    ("printer", include_bytes!("../../../assets/apps/printer.svg")),
    ("screenshot", include_bytes!("../../../assets/apps/screenshot.svg")),
    ("settings", include_bytes!("../../../assets/apps/settings.svg")),
    ("terminal", include_bytes!("../../../assets/apps/terminal.svg")),
];

static HANDLES: LazyLock<HashMap<&'static str, svg::Handle>> =
    LazyLock::new(|| ASSETS.iter().map(|(n, b)| (*n, svg::Handle::from_memory(*b))).collect());

/// One of our tiles taken apart: (gradient top, gradient bottom, white glyph alone).
/// The tile itself is drawn as a real rounded rectangle, not rasterised from the SVG:
/// a small SVG tile blends its soft edge into a dark fringe and its fine lines go
/// jagged. Only the glyph stays an SVG.
struct Tile {
    top: Color,
    bottom: Color,
    glyph: svg::Handle,
}

/// Read the two gradient stops and the glyph group out of one of our tile SVGs
/// (they all follow the same template; see widget/assets/apps).
fn tile_parts(svg_src: &str) -> Option<Tile> {
    let mut stops = svg_src.match_indices("stop-color=\"#").map(|(i, _)| &svg_src[i + 13..i + 19]);
    let top = crate::hex(stops.next()?)?;
    let bottom = crate::hex(stops.next()?)?;
    // the glyph: what is inside the last <g ...> ... </g>
    let g = svg_src.rfind("<g ")?;
    let open_end = g + svg_src[g..].find('>')? + 1;
    let close = svg_src.rfind("</g>")?;
    let inner = &svg_src[open_end..close];
    let glyph = format!(
        r##"<svg xmlns="http://www.w3.org/2000/svg" viewBox="0 0 24 24" fill="none" stroke="#fff" stroke-width="2" stroke-linecap="round" stroke-linejoin="round">{inner}</svg>"##
    );
    Some(Tile { top, bottom, glyph: svg::Handle::from_memory(glyph.into_bytes()) })
}

static TILES: LazyLock<HashMap<&'static str, Tile>> =
    LazyLock::new(|| ASSETS.iter().filter_map(|(n, b)| tile_parts(std::str::from_utf8(b).ok()?).map(|t| (*n, t))).collect());

fn native_tile<'a, M: 'a>(t: &Tile, size: f32) -> Element<'a, M> {
    use iced::{Background, Border, Gradient, gradient::Linear};
    let (top, bottom) = (t.top, t.bottom);
    // same proportions as the SVG: a 60/64 tile, corner 14.5/60, glyph 30/64
    let tile = size * 60.0 / 64.0;
    let body = container(svg::Svg::new(t.glyph.clone()).width(size * 30.0 / 64.0).height(size * 30.0 / 64.0))
        .center(Length::Fixed(tile))
        .style(move |_: &iced::Theme| container::Style {
            background: Some(Background::Gradient(Gradient::Linear(Linear::new(iced::Degrees(180.0)).add_stop(0.0, top).add_stop(1.0, bottom)))),
            border: Border { color: Color::from_rgba(1.0, 1.0, 1.0, 0.18), width: 0.75, radius: (tile * 14.5 / 60.0).into() },
            ..Default::default()
        });
    container(body).center(Length::Fixed(size)).into()
}

/// `asset`: one of ours; `file`: the theme icon; `name`: for the lettered fallback.
pub fn app_icon<'a, M: 'a>(p: Palette, asset: Option<&str>, file: Option<&Path>, name: &str, size: f32) -> Element<'a, M> {
    if let Some(a) = asset {
        // an icon pack from the theme wins; it is drawn as the pack made it
        if let Some(h) = crate::assets::app_icon(a) {
            return svg::Svg::new(h).width(size).height(size).into();
        }
        if let Some(t) = TILES.get(a) {
            return native_tile(t, size);
        }
        if let Some(h) = HANDLES.get(a).cloned() {
            return svg::Svg::new(h).width(size).height(size).into();
        }
    }
    if let Some(f) = file {
        let inner = size * 0.86; // theme icons carry less padding than ours
        let pic: Element<'a, M> = if f.extension().and_then(|e| e.to_str()) == Some("svg") {
            svg::Svg::from_path(f).width(inner).height(inner).into()
        } else {
            image(f).width(inner).height(inner).into()
        };
        return container(pic).center(Length::Fixed(size)).into();
    }
    letter(p, name, size)
}

/// Coloured rounded tile with the app's initial.
pub fn letter<'a, M: 'a>(p: Palette, name: &str, size: f32) -> Element<'a, M> {
    const COLS: [(u8, u8, u8); 6] = [(255, 149, 0), (61, 139, 253), (175, 82, 222), (52, 179, 107), (232, 70, 95), (90, 95, 107)];
    let h = name.bytes().fold(7u32, |a, b| a.wrapping_mul(31).wrapping_add(b as u32));
    let (r, g, b) = COLS[(h % COLS.len() as u32) as usize];
    let ch = name.chars().next().unwrap_or('?').to_uppercase().to_string();
    container(text(ch).size(size * 0.5).color(Color::WHITE).font(Font { weight: iced::font::Weight::Bold, ..p.font }))
        .center(Length::Fixed(size))
        .style(crate::fill(Color::from_rgb8(r, g, b), size * 0.24))
        .into()
}
