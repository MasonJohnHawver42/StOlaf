//! Small composed widgets shared by the bar and the settings app.

use crate::{Palette, icons};
use iced::widget::{Space, button, column, container, row, text, toggler};
use iced::{Alignment, Element, Length, Padding};

pub fn t<'a, M: 'a>(s: impl text::IntoFragment<'a>, size: f32, color: iced::Color) -> Element<'a, M> {
    text(s).size(size).color(color).into()
}

pub fn bold<'a, M: 'a>(p: Palette, s: impl text::IntoFragment<'a>, size: f32) -> Element<'a, M> {
    text(s).size(size).color(p.fg).font(iced::Font { weight: iced::font::Weight::Semibold, ..p.font }).into()
}

/// Small uppercase section label.
pub fn label<'a, M: 'a>(p: Palette, s: &str) -> Element<'a, M> {
    container(text(s.to_uppercase()).size(p.t_xs()).color(p.fg3).font(iced::Font { weight: iced::font::Weight::Semibold, ..p.font }))
        .padding(Padding { top: 12.0, right: 4.0, bottom: 4.0, left: 4.0 })
        .into()
}

pub fn hspace<'a, M: 'a>() -> Element<'a, M> {
    Space::new().width(Length::Fill).into()
}

pub fn gap<'a, M: 'a>(px: f32) -> Element<'a, M> {
    Space::new().height(px).width(px).into()
}

/// Round icon badge; accent when `on`.
pub fn badge<'a, M: 'a>(p: Palette, name: &str, on: bool) -> Element<'a, M> {
    container(icons::icon(name, 15.0, if on { p.on_accent } else { p.fg }))
        .width(28)
        .height(28)
        .center_x(28)
        .center_y(28)
        .style(crate::circle(p, on))
        .into()
}

/// Title + optional subtitle stacked.
pub fn titled<'a, M: 'a>(p: Palette, title: String, sub: Option<String>, sub_color: Option<iced::Color>) -> Element<'a, M> {
    let mut c = column![text(title).size(p.size).color(p.fg)].spacing(1);
    if let Some(s) = sub {
        c = c.push(text(s).size(p.t_sm()).color(sub_color.unwrap_or(p.fg2)));
    }
    c.width(Length::Fill).into()
}

/// A clickable list row.
pub fn row_button<'a, M: Clone + 'a>(p: Palette, content: Element<'a, M>, msg: Option<M>, selected: bool) -> Element<'a, M> {
    button(content).padding([7, 8]).width(Length::Fill).style(crate::row_btn(p, selected)).on_press_maybe(msg).into()
}

/// Static row (no press).
pub fn line<'a, M: 'a>(items: Vec<Element<'a, M>>) -> Element<'a, M> {
    container(row(items).spacing(12).align_y(Alignment::Center)).padding([7, 8]).width(Length::Fill).into()
}

pub fn switch<'a, M: Clone + 'a>(p: Palette, on: bool, msg: M) -> Element<'a, M> {
    toggler(on).on_toggle(move |_| msg.clone()).size(20).style(crate::switch(p)).into()
}

/// Segmented control.
pub fn seg<'a, M: Clone + 'a>(p: Palette, opts: Vec<(Option<&'static str>, String, M, bool)>) -> Element<'a, M> {
    let r = row(opts.into_iter().map(|(ic, label, msg, on)| {
        let mut inner = row![].spacing(6).align_y(Alignment::Center);
        if let Some(i) = ic {
            inner = inner.push(icons::icon(i, 14.0, if on { p.fg } else { p.fg2 }));
        }
        if !label.is_empty() {
            inner = inner.push(text(label).size(p.t_sm()));
        }
        button(container(inner).center_x(Length::Fill)).padding([5, 8]).width(Length::Fill).style(crate::seg(p, on)).on_press(msg).into()
    }))
    .spacing(2);
    container(r).padding(2).style(crate::seg_track(p)).into()
}

/// A level slider (volume, brightness) — the same one everywhere: a groove, the
/// filled part in the accent (white in the Control Center), and a round handle that
/// grows a little while hovered or dragged. No outline, no stepped shadow. The icon
/// sits beside the track. Built on iced's slider (plain quads: no canvas, which
/// drew blank on some GPUs). The scroll wheel steps it by 5.
pub fn level<'a, M: Clone + 'a>(p: Palette, value: u8, icon: &str, on_change: impl Fn(u8) -> M + Clone + 'a, on_release: M, accent: bool) -> Element<'a, M> {
    use iced::widget::{mouse_area, slider};
    let v = value.min(100);
    let wheel = on_change.clone();
    let bar = slider(0..=100u8, v, on_change).on_release(on_release).height(crate::LEVEL_H).style(level_style(p, accent));
    let bar = mouse_area(bar).on_scroll(move |d| {
        let dy = match d {
            iced::mouse::ScrollDelta::Lines { y, .. } => y,
            iced::mouse::ScrollDelta::Pixels { y, .. } => y / 20.0,
        };
        wheel((v as f32 + dy.signum() * 5.0).clamp(0.0, 100.0) as u8)
    });
    iced::widget::row![icons::icon(icon, 16.0, p.fg2), bar].spacing(10).align_y(iced::Alignment::Center).into()
}

fn level_style(p: Palette, accent: bool) -> impl Fn(&iced::Theme, iced::widget::slider::Status) -> iced::widget::slider::Style {
    use iced::widget::slider::{Handle, HandleShape, Rail, Status, Style};
    move |_, st| {
        let hot = matches!(st, Status::Hovered | Status::Dragged);
        let fill = if accent { p.accent } else if p.dark { iced::Color::WHITE } else { p.fg };
        let groove = if p.dark { Palette::a(iced::Color::BLACK, 0.32) } else { Palette::a(iced::Color::BLACK, 0.10) };
        Style {
            rail: Rail {
                backgrounds: (iced::Background::Color(fill), iced::Background::Color(groove)),
                width: 6.0,
                border: iced::Border { radius: 3.0.into(), ..Default::default() },
            },
            handle: Handle {
                shape: HandleShape::Circle { radius: if matches!(st, Status::Dragged) { 10.0 } else if hot { 9.0 } else { 8.0 } },
                background: iced::Background::Color(iced::Color::WHITE),
                border_width: 1.0,
                // a hairline so the white handle still reads on a white fill; not a black outline
                border_color: Palette::a(iced::Color::BLACK, if p.dark { 0.25 } else { 0.15 }),
            },
        }
    }
}

/// Keycap.
pub fn kbd<'a, M: 'a>(p: Palette, k: &str) -> Element<'a, M> {
    container(text(k.to_string()).size(p.t_xs()).color(p.fg))
        .padding([2, 6])
        .style(move |_| iced::widget::container::Style {
            background: Some(iced::Background::Color(p.surface3)),
            border: iced::Border { color: iced::Color::from_rgba(0.0, 0.0, 0.0, 0.25), width: 1.0, radius: 5.0.into() },
            ..Default::default()
        })
        .into()
}

/// A shortcut line: description ... keycaps.
pub fn shortcut<'a, M: 'a>(p: Palette, what: &str, keys: &[&str]) -> Element<'a, M> {
    let caps = row(keys.iter().map(|k| kbd(p, k))).spacing(3);
    container(row![text(what.to_string()).size(p.t_sm()).color(p.fg), hspace(), caps].align_y(Alignment::Center))
        .padding([5, 8])
        .width(Length::Fill)
        .into()
}

/// All shortcut groups as cards in a wrapping grid of `cols` columns.
pub fn shortcut_cards<'a, M: 'a>(p: Palette, cols: usize, filter: &str) -> Element<'a, M> {
    let f = filter.to_lowercase();
    let cards: Vec<Element<'a, M>> = crate::keys::GROUPS
        .iter()
        .filter_map(|g| {
            let items: Vec<Element<'a, M>> = g
                .keys
                .iter()
                .filter(|(w, _)| f.is_empty() || w.to_lowercase().contains(&f) || g.title.to_lowercase().contains(&f))
                .map(|(w, k)| shortcut(p, w, k))
                .collect();
            if items.is_empty() {
                return None;
            }
            let head = container(row![icons::icon(g.icon, 14.0, p.accent), text(g.title).size(p.t_sm()).color(p.fg2)].spacing(8).align_y(Alignment::Center))
                .padding(Padding { top: 8.0, left: 8.0, right: 8.0, bottom: 2.0 });
            Some(container(column![head].extend(items).spacing(0)).padding(4).width(Length::Fill).style(crate::card(p)).into())
        })
        .collect();
    let mut rows = column![].spacing(12);
    let mut it = cards.into_iter().peekable();
    while it.peek().is_some() {
        let mut r = row![].spacing(12);
        for _ in 0..cols {
            r = r.push(match it.next() {
                Some(c) => c,
                None => Space::new().width(Length::Fill).into(),
            });
        }
        rows = rows.push(r);
    }
    rows.into()
}

/// Activity spinner: a 3/4 arc turned by `phase` (0..1, advance it from a timer while busy).
pub fn spinner<'a, M: 'a>(color: iced::Color, size: f32, phase: f32) -> Element<'a, M> {
    struct Spin {
        color: iced::Color,
        phase: f32,
    }
    impl<M> iced::widget::canvas::Program<M> for Spin {
        type State = ();
        fn draw(&self, _: &(), r: &iced::Renderer, _: &iced::Theme, b: iced::Rectangle, _: iced::mouse::Cursor) -> Vec<iced::widget::canvas::Geometry> {
            use iced::widget::canvas::{Frame, Path, Stroke, path::Arc};
            let mut f = Frame::new(r, b.size());
            let w = (b.width.min(b.height) * 0.14).max(1.5);
            let rad = b.width.min(b.height) / 2.0 - w;
            let a0 = self.phase * std::f32::consts::TAU;
            let arc = Path::new(|p| p.arc(Arc { center: b.center() - iced::Vector::new(b.x, b.y), radius: rad, start_angle: iced::Radians(a0), end_angle: iced::Radians(a0 + 4.7) }));
            f.stroke(&arc, Stroke::default().with_width(w).with_color(self.color).with_line_cap(iced::widget::canvas::LineCap::Round));
            vec![f.into_geometry()]
        }
    }
    iced::widget::canvas(Spin { color, phase }).width(size).height(size).into()
}

/// A theme drawn as a tiny desktop in its own colours: its wallpaper, the bar
/// (island or attached), a focused window and a second one, at its corner radii.
/// Used by the theme strip in the bar and the Appearance cards in Settings.
/// `radius`: corners of the picture itself.
pub fn theme_scene<'a, M: 'a>(t: &crate::Theme, w: f32, h: f32, radius: f32) -> Element<'a, M> {
    use iced::widget::{Space, column, container, image, row, stack};
    use iced::{Background, Border, Color, Length};
    let pp = Palette::of(t);
    // a 1920-wide screen shrunk to w; radii and gaps scale with it (but stay visible)
    let k = (w / 640.0).max(0.2);
    let rr = move |r: f32| (r * k * 1.4).clamp(if r > 0.0 { 1.5 } else { 0.0 }, 10.0);
    let gap = (pp.gap * k * 1.4).clamp(2.0, 8.0);
    let edge = (pp.inset * k * 1.4).clamp(2.0, 8.0);
    let bar_h = (h * 0.11).max(6.0);
    let surf = Palette::a(pp.surface, pp.alpha.max(0.82));
    let win = |focused: bool| {
        move |_: &iced::Theme| container::Style {
            background: Some(Background::Color(Palette::a(pp.surface, pp.win_alpha.max(0.86)))),
            border: Border { color: if focused { pp.edge_focus } else { pp.window_edge() }, width: if focused { 1.5 } else { 1.0 }, radius: rr(pp.r).into() },
            ..Default::default()
        }
    };
    let line = |c: Color, wd: Length| container(Space::new().height(3)).width(wd).style(crate::fill(c, 1.5));
    let master = container(
        column![line(pp.fg2, Length::FillPortion(3)).width(Length::Fill), row![line(pp.accent, Length::Fixed(w * 0.12)), Space::new().width(Length::Fill)], line(pp.fg3, Length::Fill)].spacing(4),
    )
    .padding(6)
    .width(Length::FillPortion(3))
    .height(Length::Fill)
    .style(win(true));
    let other = container(column![line(pp.fg3, Length::Fill), line(pp.fg3, Length::Fill)].spacing(4))
        .padding(6)
        .width(Length::FillPortion(2))
        .height(Length::Fill)
        .style(win(false));
    let bar_style = move |_: &iced::Theme| container::Style {
        background: Some(Background::Color(surf)),
        border: Border { color: if pp.island { pp.edge_bar } else { Color::TRANSPARENT }, width: if pp.island { 1.0 } else { 0.0 }, radius: if pp.island { rr(pp.r_bar) } else { 0.0 }.into() },
        ..Default::default()
    };
    let bar = container(row![container(Space::new().width(bar_h * 0.9).height(bar_h * 0.45)).style(crate::fill(Palette::a(pp.accent, 0.8), rr(pp.r_sm).min(3.0)))].padding([0.0, bar_h * 0.3]))
        .center_y(bar_h)
        .width(Length::Fill)
        .style(bar_style);
    let bar: Element<'a, M> = if pp.island { container(bar).padding([0.0, edge]).into() } else { bar.into() };
    let scene = column![
        container(bar).padding(iced::Padding { top: if pp.island { edge } else { 0.0 }, ..Default::default() }),
        row![master, other].spacing(gap).height(Length::Fill).padding(iced::Padding { top: 0.0, right: edge, bottom: edge, left: edge }),
    ]
    .spacing((pp.bar_gap * k * 1.4).clamp(2.0, 10.0))
    .width(w)
    .height(h);
    let back: Element<'a, M> = match crate::assets::wallpaper_thumb(&t.assets.wallpaper) {
        Some(th) => image(th).width(w).height(h).content_fit(iced::ContentFit::Cover).border_radius(radius).into(),
        None => container(Space::new()).width(w).height(h).style(crate::fill(pp.bg, radius)).into(),
    };
    stack![back, scene].width(w).height(h).into()
}

/// A vertical scroll area whose thin scrollbar sits in its own gutter beside the
/// content (never on top of it: signal bars, card edges stay visible).
pub fn vscroll<'a, M: 'a>(p: Palette, content: impl Into<Element<'a, M>>) -> iced::widget::Scrollable<'a, M> {
    use iced::widget::scrollable::{Direction, Scrollbar};
    iced::widget::scrollable(content).direction(Direction::Vertical(Scrollbar::new().width(4).scroller_width(4).spacing(6))).style(crate::scroller(p))
}

/// A footer of key hints ("↑ ↓ move   ↵ open   ❖ Space toggle"): keys 4 px apart,
/// 6 px from their word, 16 px between hints, centred as one group. Every footer uses it.
pub fn hints<'a, M: 'a>(p: Palette, items: &[(&[&'a str], &'a str)]) -> Element<'a, M> {
    let mut line = iced::widget::row![].spacing(16).align_y(iced::Alignment::Center);
    for (keys, word) in items {
        let mut ks = iced::widget::row![].spacing(4).align_y(iced::Alignment::Center);
        for k in keys.iter() {
            ks = ks.push(kbd(p, k));
        }
        line = line.push(iced::widget::row![ks, text(*word).size(p.t_xs()).color(p.fg3)].spacing(6).align_y(iced::Alignment::Center));
    }
    container(line).center_x(iced::Length::Fill).into()
}
