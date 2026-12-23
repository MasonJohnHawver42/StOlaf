//! Screenshot tool: a full-screen layer over the output. The screen is dimmed except
//! for the selection: drag a region, hover + click a window, or take the whole screen.
//! The capture itself (grim) runs after this surface is hidden, so it never shows up.

use iced::widget::canvas::{self, Frame, Path, Stroke, Text};
use iced::{Color, Point, Rectangle, Renderer, Size, mouse};
use ui::Palette;

#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum Mode {
    Region,
    Window,
    Screen,
}

pub struct Canvas<M> {
    pub p: Palette,
    pub mode: Mode,
    /// the finished selection (surface coordinates)
    pub sel: Option<Rectangle>,
    /// windows on the visible workspace (surface coordinates)
    pub wins: Vec<Rectangle>,
    pub on_select: fn(Rectangle) -> M,
}

#[derive(Default)]
pub struct State {
    /// where a drag started
    from: Option<Point>,
    /// the rectangle being dragged
    live: Option<Rectangle>,
    /// pointer position (window mode hover)
    at: Option<Point>,
}

fn span(a: Point, b: Point) -> Rectangle {
    Rectangle { x: a.x.min(b.x), y: a.y.min(b.y), width: (a.x - b.x).abs(), height: (a.y - b.y).abs() }
}

impl<M> Canvas<M> {
    fn window_at(&self, pt: Point) -> Option<Rectangle> {
        // the smallest window under the pointer (floating ones sit inside tiled ones)
        self.wins.iter().filter(|r| r.contains(pt)).min_by(|a, b| (a.width * a.height).total_cmp(&(b.width * b.height))).copied()
    }
}

impl<M> canvas::Program<M> for Canvas<M> {
    type State = State;

    fn update(&self, st: &mut State, event: &iced::Event, bounds: Rectangle, cursor: mouse::Cursor) -> Option<canvas::Action<M>> {
        let pos = cursor.position_in(bounds);
        match event {
            iced::Event::Mouse(mouse::Event::CursorMoved { .. }) => {
                st.at = pos;
                if let (Some(a), Some(b)) = (st.from, pos) {
                    st.live = Some(span(a, b));
                }
                Some(canvas::Action::request_redraw())
            }
            iced::Event::Mouse(mouse::Event::ButtonPressed(mouse::Button::Left)) => {
                let pt = pos?;
                match self.mode {
                    Mode::Region => {
                        st.from = Some(pt);
                        st.live = Some(Rectangle::new(pt, Size::ZERO));
                        Some(canvas::Action::request_redraw().and_capture())
                    }
                    Mode::Window => self.window_at(pt).map(|r| canvas::Action::publish((self.on_select)(r)).and_capture()),
                    Mode::Screen => Some(canvas::Action::publish((self.on_select)(Rectangle::new(Point::ORIGIN, bounds.size()))).and_capture()),
                }
            }
            iced::Event::Mouse(mouse::Event::ButtonReleased(mouse::Button::Left)) if st.from.is_some() => {
                st.from = None;
                let r = st.live.take()?;
                // a click without a drag keeps the previous selection
                if r.width < 4.0 || r.height < 4.0 {
                    return Some(canvas::Action::request_redraw());
                }
                Some(canvas::Action::publish((self.on_select)(r)).and_capture())
            }
            _ => None,
        }
    }

    fn draw(&self, st: &State, renderer: &Renderer, _: &iced::Theme, bounds: Rectangle, _: mouse::Cursor) -> Vec<canvas::Geometry> {
        let p = self.p;
        let mut f = Frame::new(renderer, bounds.size());
        let (w, h) = (bounds.width, bounds.height);
        let dim = Palette::a(Color::BLACK, 0.45);
        // what is lit: the drag in progress, else the selection, else the hovered window
        let hover = if self.mode == Mode::Window { st.at.and_then(|pt| self.window_at(pt)) } else { None };
        let lit = st.live.or(self.sel).or(hover);
        match lit {
            Some(r) => {
                // dim the four sides around the lit rectangle
                for (x, y, ww, hh) in [(0.0, 0.0, w, r.y), (0.0, r.y + r.height, w, h - r.y - r.height), (0.0, r.y, r.x, r.height), (r.x + r.width, r.y, w - r.x - r.width, r.height)] {
                    if ww > 0.0 && hh > 0.0 {
                        f.fill_rectangle(Point::new(x, y), Size::new(ww, hh), dim);
                    }
                }
                let picked = st.live.is_some() || self.sel.is_some();
                let edge = if picked { Color::WHITE } else { p.accent };
                f.stroke(&Path::rectangle(Point::new(r.x, r.y), r.size()), Stroke::default().with_width(2.0).with_color(edge));
                if picked {
                    // size tag above the selection (inside it when there is no room)
                    let label = format!("{} × {}", r.width.round(), r.height.round());
                    let ty = if r.y > 30.0 { r.y - 26.0 } else { r.y + 6.0 };
                    let tw = label.len() as f32 * 7.4 + 16.0;
                    f.fill(&Path::rounded_rectangle(Point::new(r.x, ty), Size::new(tw, 20.0), 6.0.into()), Palette::a(Color::BLACK, 0.65));
                    f.fill_text(Text {
                        content: label,
                        position: Point::new(r.x + 8.0, ty + 10.0),
                        color: Color::WHITE,
                        size: 12.0.into(),
                        font: p.mono,
                        align_y: iced::alignment::Vertical::Center,
                        ..Text::default()
                    });
                }
            }
            None => f.fill_rectangle(Point::ORIGIN, bounds.size(), dim),
        }
        vec![f.into_geometry()]
    }

    fn mouse_interaction(&self, _: &State, bounds: Rectangle, cursor: mouse::Cursor) -> mouse::Interaction {
        match (self.mode, cursor.is_over(bounds)) {
            (_, false) => mouse::Interaction::default(),
            (Mode::Region, _) => mouse::Interaction::Crosshair,
            _ => mouse::Interaction::Pointer,
        }
    }
}
