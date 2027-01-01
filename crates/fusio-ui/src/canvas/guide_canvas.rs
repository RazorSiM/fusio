//! What is over the picture of one cap: the edge of its printed top, and a pointer that moves artwork.

use fusio_core::surface::Anchor;
use iced::widget::canvas::{self, Action, Event, Frame, Geometry, LineDash, Path, Stroke, Text};
use iced::{Color, Point, Rectangle, Renderer, Size, Theme, Vector, alignment, mouse};
use kurbo::{PathEl, Shape as _, Vec2};

use crate::app::{Grip, Message};
use crate::legends::{self, drawing::Shown};
use crate::theme::{DARK, MONO, SMALL, TINY, Tokens};

/// How wide a letter of the label is, of its size.
const LETTER: f32 = 0.6;

pub struct GuideCanvas<'a> {
    pub tokens: &'static Tokens,
    pub shown: &'a Shown,
    /// So many pixels of the screen are one of the window.
    pub scale: f32,
    /// What it says over the edge.
    pub label: String,
    /// Whether the pointer moves what is on it.
    pub is_movable: bool,
    /// When `Some`, draws clickable 3×3 anchor dots inside the printed top rectangle.
    pub anchor: Option<Anchor>,
    /// See [`Studio::grip`](crate::app::Studio::grip).
    pub grip: Grip,
}

impl GuideCanvas<'_> {
    /// Screen coordinates of the 9 anchor dots inside the printed top rectangle.
    fn anchor_points(top: Rectangle) -> [(Anchor, Point); 9] {
        let pad_x = (top.width * 0.12).clamp(6.0, 18.0);
        let pad_y = (top.height * 0.12).clamp(6.0, 18.0);
        let xs = [
            top.x + pad_x,
            top.x + top.width / 2.0,
            top.x + top.width - pad_x,
        ];
        let ys = [
            top.y + pad_y,
            top.y + top.height / 2.0,
            top.y + top.height - pad_y,
        ];
        [
            (Anchor::TopLeft, Point::new(xs[0], ys[0])),
            (Anchor::TopCentre, Point::new(xs[1], ys[0])),
            (Anchor::TopRight, Point::new(xs[2], ys[0])),
            (Anchor::MiddleLeft, Point::new(xs[0], ys[1])),
            (Anchor::Middle, Point::new(xs[1], ys[1])),
            (Anchor::MiddleRight, Point::new(xs[2], ys[1])),
            (Anchor::BottomLeft, Point::new(xs[0], ys[2])),
            (Anchor::BottomCentre, Point::new(xs[1], ys[2])),
            (Anchor::BottomRight, Point::new(xs[2], ys[2])),
        ]
    }

    fn hit_anchor(&self, top: Rectangle, at: Point) -> Option<Anchor> {
        const HIT_RADIUS: f32 = 10.0;
        self.anchor?;
        Self::anchor_points(top)
            .into_iter()
            .find(|(_, pt)| pt.distance(at) <= HIT_RADIUS)
            .map(|(anchor, _)| anchor)
    }
    /// How many pixels of the window a millimetre has, once the picture is in its place.
    fn px_per_mm(&self, bounds: Size) -> f32 {
        let picture = &self.shown.picture;
        let [width, height] = picture.size_px.map(|side| side as f32 / self.scale);
        let stretched = (bounds.width / width).min(bounds.height / height);
        let stretched = if (stretched - 1.0).abs() < 0.01 {
            1.0
        } else {
            stretched
        };
        width * stretched / picture.size_mm[0] as f32
    }

    /// The edge of the printed top, in pixels from the corner of the canvas.
    fn edge(&self, bounds: Size) -> (Path, Rectangle) {
        let scale = self.px_per_mm(bounds);
        let middle = Point::new(bounds.width / 2.0, bounds.height / 2.0);
        let at = |point: kurbo::Point| {
            Point::new(
                middle.x + point.x as f32 * scale,
                middle.y + point.y as f32 * scale,
            )
        };
        let path = Path::new(|path| {
            for element in &self.shown.edge {
                match element {
                    PathEl::MoveTo(to) => path.move_to(at(to)),
                    PathEl::LineTo(to) => path.line_to(at(to)),
                    PathEl::ClosePath => path.close(),
                    // It is a line through many points.
                    PathEl::QuadTo(..) | PathEl::CurveTo(..) => {}
                }
            }
        });
        let edges = self.shown.edge.bounding_box();
        let (from, to) = (
            at(edges.origin()),
            at(kurbo::Point::new(edges.x1, edges.y1)),
        );
        let size = Size::new(to.x - from.x, to.y - from.y);
        (path, Rectangle::new(from, size))
    }
}

impl canvas::Program<Message> for GuideCanvas<'_> {
    /// Where the pointer went down, while it is, and for which drag.
    type State = Option<(Point, Grip)>;

    fn update(
        &self,
        from: &mut Option<(Point, Grip)>,
        event: &Event,
        bounds: Rectangle,
        cursor: mouse::Cursor,
    ) -> Option<Action<Message>> {
        let tell = |message| Action::publish(Message::InLegends(message));
        match event {
            Event::Mouse(mouse::Event::ButtonPressed(mouse::Button::Left)) => {
                let at = cursor.position_in(bounds)?;
                let (_, top) = self.edge(bounds.size());
                if let Some(hit) = self.hit_anchor(top, at)
                    && self.anchor != Some(hit)
                {
                    return Some(tell(legends::Message::AnchorItem(hit)).and_capture());
                }
                (self.is_movable && top.contains(at)).then(|| {
                    *from = Some((at, self.grip));
                    Action::capture()
                })
            }
            Event::Mouse(mouse::Event::CursorMoved { .. }) => {
                let (start, grip) = (*from)?;
                let at = cursor.position()? - Vector::new(bounds.x, bounds.y);
                let by = (at - start) * (1.0 / self.px_per_mm(bounds.size()));
                let by = Vec2::new(by.x.into(), by.y.into());
                Some(tell(legends::Message::Drag(grip, by)).and_capture())
            }
            event if super::is_left(event) => {
                *from = None;
                None
            }
            Event::Mouse(mouse::Event::ButtonReleased(mouse::Button::Left)) => {
                from.take()?;
                Some(tell(legends::Message::Drop).and_capture())
            }
            _ => None,
        }
    }

    fn draw(
        &self,
        _: &Option<(Point, Grip)>,
        renderer: &Renderer,
        _: &Theme,
        bounds: Rectangle,
        _: mouse::Cursor,
    ) -> Vec<Geometry> {
        let mut frame = Frame::new(renderer, bounds.size());
        let (path, top) = self.edge(bounds.size());
        let is_on = self.shown.past.is_empty();
        // What it is drawn on has the keyset's colours, in both themes.
        let ink = if is_on { DARK.ok } else { DARK.warn };
        let stroke = Stroke {
            width: 1.5,
            line_dash: LineDash {
                segments: &[4.0, 3.0],
                offset: 0,
            },
            ..Stroke::default().with_color(ink)
        };
        // It shows on every colour of a cap.
        let shade = Stroke::default().with_width(3.0);
        frame.stroke(&path, shade.with_color(Color::BLACK.scale_alpha(0.35)));
        frame.stroke(&path, stroke);
        if let Some(active) = self.anchor {
            for (anchor, pt) in Self::anchor_points(top) {
                let is_on = anchor == active;
                let radius = if is_on { 5.0 } else { 3.2 };
                let circle = Path::circle(pt, radius);
                let halo = Path::circle(pt, radius + 1.6);
                frame.fill(
                    &halo,
                    Color::BLACK.scale_alpha(if is_on { 0.45 } else { 0.25 }),
                );
                frame.fill(
                    &circle,
                    if is_on {
                        self.tokens.brand
                    } else {
                        Color::WHITE.scale_alpha(0.75)
                    },
                );
            }
        }
        if !self.label.is_empty() {
            let width = self.label.chars().count() as f32 * TINY * LETTER + 12.0;
            let height = 19.0;
            // Over the cap, as ink may reach off the edge.
            let unit = self.shown.cap.profile().profile().unit;
            let half = (self.shown.cap.height() * unit / 2.0) as f32;
            let back = bounds.height / 2.0 - half * self.px_per_mm(bounds.size());
            let corner = Point::new(top.x.max(4.0), (back - height - 4.0).max(4.0));
            let ink = if is_on {
                self.tokens.ok
            } else {
                self.tokens.warn
            };
            let ground = Path::rounded_rectangle(corner, Size::new(width, height), SMALL.into());
            frame.fill(&ground, self.tokens.chrome);
            frame.fill_text(Text {
                content: self.label.clone(),
                position: Point::new(corner.x + 6.0, corner.y + height / 2.0),
                color: ink,
                size: TINY.into(),
                font: MONO,
                align_y: alignment::Vertical::Center,
                ..Text::default()
            });
        }
        vec![frame.into_geometry()]
    }

    fn mouse_interaction(
        &self,
        from: &Option<(Point, Grip)>,
        bounds: Rectangle,
        cursor: mouse::Cursor,
    ) -> mouse::Interaction {
        if from.is_some() {
            return mouse::Interaction::Grabbing;
        }
        let Some(at) = cursor.position_in(bounds) else {
            return mouse::Interaction::default();
        };
        let (_, top) = self.edge(bounds.size());
        if self.hit_anchor(top, at).is_some() {
            return mouse::Interaction::Pointer;
        }
        if self.is_movable && top.contains(at) {
            mouse::Interaction::Grab
        } else {
            mouse::Interaction::default()
        }
    }
}
