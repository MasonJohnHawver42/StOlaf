//! Lucide-style stroke icons (ISC licence), embedded. Tinted with the theme colour.

use iced::widget::svg::{self, Svg};
use iced::{Color, Element, Length};
use std::collections::HashMap;
use std::sync::{LazyLock, Mutex};

const PATHS: &[(&str, &str)] = &[
    ("layout-tile", r#"<rect width="18" height="18" x="3" y="3" rx="2"/><path d="M13 3v18M13 9h8M13 15h8"/>"#),
    ("layout-bstack", r#"<rect width="18" height="18" x="3" y="3" rx="2"/><path d="M3 13h18M9 13v8M15 13v8"/>"#),
    ("layout-dwindle", r#"<rect width="18" height="18" x="3" y="3" rx="2"/><path d="M12 3v18M12 12h9M16.5 12v9"/>"#),
    ("layout-centered", r#"<rect width="18" height="18" x="3" y="3" rx="2"/><path d="M8 3v18M16 3v18M3 12h5M16 12h5"/>"#),
    ("layout-middle", r#"<rect width="18" height="18" x="3" y="3" rx="2"/><path d="M3 8h18M3 16h18M12 3v5M12 16v5"/>"#),
    ("layout-grid", r#"<rect width="18" height="18" x="3" y="3" rx="2"/><path d="M12 3v18M3 12h18"/>"#),
    ("layout-columns", r#"<rect width="18" height="18" x="3" y="3" rx="2"/><path d="M9 3v18M15 3v18"/>"#),
    ("layout-rows", r#"<rect width="18" height="18" x="3" y="3" rx="2"/><path d="M3 9h18M3 15h18"/>"#),
    ("layout-monocle", r#"<rect width="18" height="18" x="3" y="3" rx="2"/><path d="M3 8h18M10 3v5"/>"#),
    ("layout-stacked", r#"<rect width="18" height="18" x="3" y="3" rx="2"/><path d="M3 7.5h18M3 12h18"/>"#),
    ("layout-float", r#"<rect width="12" height="10" x="2" y="10" rx="2"/><path d="M8 10V6a2 2 0 0 1 2-2h10a2 2 0 0 1 2 2v7a2 2 0 0 1-2 2h-6"/>"#),
    ("layout-manual", r#"<rect width="18" height="18" x="3" y="3" rx="2"/><path d="M12 8v8M8 12h8"/>"#),
    ("file", r#"<path d="M15 2H6a2 2 0 0 0-2 2v16a2 2 0 0 0 2 2h12a2 2 0 0 0 2-2V7Z"/><path d="M14 2v4a2 2 0 0 0 2 2h4"/>"#),
    ("chevron-down", r#"<path d="m6 9 6 6 6-6"/>"#),
    ("wifi", r#"<path d="M12 20h.01"/><path d="M2 8.82a15 15 0 0 1 20 0"/><path d="M5 12.86a10 10 0 0 1 14 0"/><path d="M8.5 16.43a5 5 0 0 1 7 0"/>"#),
    ("wifi-off", r#"<path d="M12 20h.01"/><path d="M8.5 16.43a5 5 0 0 1 7 0"/><path d="M2 8.82a15 15 0 0 1 4.17-2.65"/><path d="M10.66 5c4.01-.36 8.14.9 11.34 3.76"/><path d="M16.85 11.25a10 10 0 0 1 2.22 1.68"/><path d="M5 12.86a10 10 0 0 1 5.17-2.69"/><path d="m2 2 20 20"/>"#),
    ("ethernet", r#"<rect x="16" y="16" width="6" height="6" rx="1"/><rect x="2" y="16" width="6" height="6" rx="1"/><rect x="9" y="2" width="6" height="6" rx="1"/><path d="M5 16v-3a1 1 0 0 1 1-1h12a1 1 0 0 1 1 1v3"/><path d="M12 12V8"/>"#),
    ("bt", r#"<path d="m7 7 10 10-5 5V2l5 5L7 17"/>"#),
    ("vol", r#"<path d="M11 5 6 9H2v6h4l5 4V5z"/><path d="M15.54 8.46a5 5 0 0 1 0 7.07"/><path d="M19.07 4.93a10 10 0 0 1 0 14.14"/>"#),
    ("vol-low", r#"<path d="M11 5 6 9H2v6h4l5 4V5z"/><path d="M15.54 8.46a5 5 0 0 1 0 7.07"/>"#),
    ("mute", r#"<path d="M11 5 6 9H2v6h4l5 4V5z"/><path d="m22 9-6 6"/><path d="m16 9 6 6"/>"#),
    ("sun", r#"<circle cx="12" cy="12" r="4"/><path d="M12 2v2M12 20v2M4.93 4.93l1.41 1.41M17.66 17.66l1.41 1.41M2 12h2M20 12h2M6.34 17.66l-1.41 1.41M19.07 4.93l-1.41 1.41"/>"#),
    ("moon", r#"<path d="M12 3a6 6 0 0 0 9 9 9 9 0 1 1-9-9Z"/>"#),
    ("bell", r#"<path d="M6 8a6 6 0 0 1 12 0c0 7 3 9 3 9H3s3-2 3-9"/><path d="M10.3 21a1.94 1.94 0 0 0 3.4 0"/>"#),
    ("help", r#"<circle cx="12" cy="12" r="10"/><path d="M9.09 9a3 3 0 0 1 5.83 1c0 2-3 3-3 3"/><path d="M12 17h.01"/>"#),
    ("cc", r#"<path d="M20 7h-9"/><path d="M14 17H5"/><circle cx="17" cy="17" r="3"/><circle cx="7" cy="7" r="3"/>"#),
    ("leaf", r#"<path d="M11 20A7 7 0 0 1 9.8 6.1C15.5 5 17 4.48 19 2c1 2 2 4.18 2 8 0 5.5-4.78 10-10 10Z"/><path d="M2 21c0-3 1.85-5.36 5.08-6C9.5 14.52 12 13 13 12"/>"#),
    ("gauge", r#"<path d="m12 14 4-4"/><path d="M3.34 19a10 10 0 1 1 17.32 0"/>"#),
    ("zap", r#"<path d="M13 2 3 14h9l-1 8 10-12h-9l1-8z"/>"#),
    ("play", r#"<polygon points="6 3 20 12 6 21 6 3"/>"#),
    ("pause", r#"<rect x="6" y="4" width="4" height="16" rx="1"/><rect x="14" y="4" width="4" height="16" rx="1"/>"#),
    ("next", r#"<polygon points="5 4 15 12 5 20 5 4"/><line x1="19" x2="19" y1="5" y2="19"/>"#),
    ("prev", r#"<polygon points="19 20 9 12 19 4 19 20"/><line x1="5" x2="5" y1="19" y2="5"/>"#),
    ("lock", r#"<rect width="18" height="11" x="3" y="11" rx="2"/><path d="M7 11V7a5 5 0 0 1 10 0v4"/>"#),
    ("lock-sm", r#"<rect width="14" height="9" x="5" y="11" rx="2"/><path d="M8 11V8a4 4 0 0 1 8 0v3"/>"#),
    ("power", r#"<path d="M12 2v10"/><path d="M18.4 6.6a9 9 0 1 1-12.77.04"/>"#),
    ("logout", r#"<path d="M9 21H5a2 2 0 0 1-2-2V5a2 2 0 0 1 2-2h4"/><polyline points="16 17 21 12 16 7"/><line x1="21" x2="9" y1="12" y2="12"/>"#),
    ("restart", r#"<path d="M3 12a9 9 0 1 0 9-9 9.75 9.75 0 0 0-6.74 2.74L3 8"/><path d="M3 3v5h5"/>"#),
    ("check", r#"<path d="M20 6 9 17l-5-5"/>"#),
    ("chev", r#"<path d="m9 18 6-6-6-6"/>"#),
    ("search", r#"<circle cx="11" cy="11" r="8"/><path d="m21 21-4.3-4.3"/>"#),
    ("grid", r#"<rect width="7" height="7" x="3" y="3" rx="1"/><rect width="7" height="7" x="14" y="3" rx="1"/><rect width="7" height="7" x="14" y="14" rx="1"/><rect width="7" height="7" x="3" y="14" rx="1"/>"#),
    ("speaker", r#"<rect width="16" height="20" x="4" y="2" rx="2"/><circle cx="12" cy="14" r="4"/><path d="M12 6h.01"/>"#),
    ("headphones", r#"<path d="M3 14h3a2 2 0 0 1 2 2v3a2 2 0 0 1-2 2H5a2 2 0 0 1-2-2v-7a9 9 0 0 1 18 0v7a2 2 0 0 1-2 2h-1a2 2 0 0 1-2-2v-3a2 2 0 0 1 2-2h3"/>"#),
    ("monitor", r#"<rect width="20" height="14" x="2" y="3" rx="2"/><line x1="8" x2="16" y1="21" y2="21"/><line x1="12" x2="12" y1="17" y2="21"/>"#),
    ("mic", r#"<path d="M12 2a3 3 0 0 0-3 3v7a3 3 0 0 0 6 0V5a3 3 0 0 0-3-3Z"/><path d="M19 10v2a7 7 0 0 1-14 0v-2"/><line x1="12" x2="12" y1="19" y2="22"/>"#),
    ("mouse", r#"<rect x="5" y="2" width="14" height="20" rx="7"/><path d="M12 6v4"/>"#),
    ("keyboard", r#"<rect width="20" height="16" x="2" y="4" rx="2"/><path d="M6 8h.01M10 8h.01M14 8h.01M18 8h.01M8 12h.01M12 12h.01M16 12h.01M7 16h10"/>"#),
    ("palette", r#"<circle cx="13.5" cy="6.5" r="1"/><circle cx="17.5" cy="10.5" r="1"/><circle cx="8.5" cy="7.5" r="1"/><circle cx="6.5" cy="12.5" r="1"/><path d="M12 2C6.5 2 2 6.5 2 12s4.5 10 10 10c.93 0 1.65-.75 1.65-1.69 0-.44-.18-.84-.44-1.13-.29-.29-.44-.65-.44-1.13a1.64 1.64 0 0 1 1.67-1.67h2c3.05 0 5.56-2.5 5.56-5.55C21.97 6.01 17.46 2 12 2z"/>"#),
    ("battery-plug", r#"<path d="M12 22v-5"/><path d="M9 8V2M15 8V2"/><path d="M18 8v5a4 4 0 0 1-4 4h-4a4 4 0 0 1-4-4V8Z"/>"#),
    ("terminal", r#"<polyline points="4 17 10 11 4 5"/><line x1="12" x2="20" y1="19" y2="19"/>"#),
    ("app", r#"<rect width="18" height="18" x="3" y="3" rx="4"/>"#),
    ("clipboard", r#"<rect width="8" height="4" x="8" y="2" rx="1"/><path d="M16 4h2a2 2 0 0 1 2 2v14a2 2 0 0 1-2 2H6a2 2 0 0 1-2-2V6a2 2 0 0 1 2-2h2"/>"#),
    ("image", r#"<rect width="18" height="18" x="3" y="3" rx="2"/><circle cx="9" cy="9" r="2"/><path d="m21 15-5-5L5 21"/>"#),
    ("text", r#"<path d="M4 6h16M4 12h16M4 18h10"/>"#),
    ("files", r#"<path d="M14 2H8a2 2 0 0 0-2 2v12a2 2 0 0 0 2 2h10a2 2 0 0 0 2-2V8Z"/><path d="M14 2v6h6"/><path d="M2 8v12a2 2 0 0 0 2 2h10"/>"#),
    ("pin", r#"<path d="M12 17v5"/><path d="M9 3h6l-1 7 4 4H6l4-4Z"/>"#),
    ("calc", r#"<rect width="16" height="20" x="4" y="2" rx="2"/><line x1="8" x2="16" y1="6" y2="6"/><path d="M16 14v4M8 10h.01M12 10h.01M16 10h.01M8 14h.01M12 14h.01M8 18h.01M12 18h.01"/>"#),
    ("settings", r#"<circle cx="12" cy="12" r="3"/><path d="M19.4 15a1.65 1.65 0 0 0 .33 1.82l.06.06a2 2 0 1 1-2.83 2.83l-.06-.06a1.65 1.65 0 0 0-1.82-.33 1.65 1.65 0 0 0-1 1.51V21a2 2 0 1 1-4 0v-.09A1.65 1.65 0 0 0 9 19.4a1.65 1.65 0 0 0-1.82.33l-.06.06a2 2 0 1 1-2.83-2.83l.06-.06A1.65 1.65 0 0 0 4.68 15a1.65 1.65 0 0 0-1.51-1H3a2 2 0 1 1 0-4h.09A1.65 1.65 0 0 0 4.6 9a1.65 1.65 0 0 0-.33-1.82l-.06-.06a2 2 0 1 1 2.83-2.83l.06.06A1.65 1.65 0 0 0 9 4.68a1.65 1.65 0 0 0 1-1.51V3a2 2 0 1 1 4 0v.09a1.65 1.65 0 0 0 1 1.51 1.65 1.65 0 0 0 1.82-.33l.06-.06a2 2 0 1 1 2.83 2.83l-.06.06A1.65 1.65 0 0 0 19.4 9a1.65 1.65 0 0 0 1.51 1H21a2 2 0 1 1 0 4h-.09a1.65 1.65 0 0 0-1.51 1z"/>"#),
];

fn wrap(body: &str) -> Vec<u8> {
    format!(
        r#"<svg xmlns="http://www.w3.org/2000/svg" viewBox="0 0 24 24" fill="none" stroke="black" stroke-width="2" stroke-linecap="round" stroke-linejoin="round">{body}</svg>"#
    )
    .into_bytes()
}

static HANDLES: LazyLock<HashMap<&'static str, svg::Handle>> =
    LazyLock::new(|| PATHS.iter().map(|(n, b)| (*n, svg::Handle::from_memory(wrap(b)))).collect());

fn tinted<'a>(h: svg::Handle, size: f32, color: Color) -> Svg<'a> {
    Svg::new(h)
        .width(Length::Fixed(size))
        .height(Length::Fixed(size))
        .style(move |_, _| svg::Style { color: Some(color) })
}

/// A named icon at `size` px, tinted `color`.
pub fn icon<'a, M: 'a>(name: &str, size: f32, color: Color) -> Element<'a, M> {
    // the theme's icon folder wins when it has this icon; otherwise the built-in one
    let h = crate::assets::ui_icon(name).unwrap_or_else(|| HANDLES.get(name).or_else(|| HANDLES.get("app")).cloned().unwrap());
    tinted(h, size, color).into()
}

/// Battery outline with a fill proportional to `pct` (cached per percent).
pub fn battery<'a, M: 'a>(pct: u8, size: f32, color: Color) -> Element<'a, M> {
    static CACHE: LazyLock<Mutex<HashMap<u8, svg::Handle>>> = LazyLock::new(Default::default);
    let pct = pct.min(100);
    let h = CACHE
        .lock()
        .unwrap()
        .entry(pct)
        .or_insert_with(|| {
            let w = (12.0 * pct as f32 / 100.0).max(1.0);
            svg::Handle::from_memory(wrap(&format!(
                r#"<rect width="16" height="10" x="2" y="7" rx="2"/><line x1="22" x2="22" y1="11" y2="13"/><rect x="4" y="9" width="{w:.1}" height="6" rx="1" fill="black" stroke="none"/>"#
            )))
        })
        .clone();
    tinted(h, size, color).into()
}
