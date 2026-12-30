use iced::widget::canvas::{self, Frame, Geometry, LineDash, Path, Stroke};
use iced::widget::{button, column, container, stack};
use iced::{Color, Element, Length, Point, Rectangle, Renderer, Size, Theme, alignment, mouse};

use super::label;
use crate::theme::{SANS, SANS_SEMIBOLD, SM, SMALL, Tokens, XS, line};

/// Where files can be dropped, and what to do for those who would rather choose one.
pub fn drop_zone<'a, M: Clone + 'a>(
    tokens: &'static Tokens,
    title: &'a str,
    hint: &'a str,
    press: M,
) -> Element<'a, M> {
    let words = column![
        label(title, SANS_SEMIBOLD, SM, tokens.brand),
        label(hint, SANS, XS, tokens.subtle),
    ];
    let words = words.spacing(4).align_x(alignment::Horizontal::Center);
    let edge = iced::widget::canvas(Dashes(tokens.border));
    let content = stack![
        container(words).center_x(Length::Fill).center_y(64),
        edge.width(Length::Fill).height(64),
    ];
    button(content)
        .padding(0)
        .on_press(press)
        .style(move |_, status| button::Style {
            background: (status == button::Status::Hovered).then(|| tokens.brand_soft.into()),
            border: line(Color::TRANSPARENT, SMALL),
            ..button::Style::default()
        })
        .into()
}

/// A dashed line round something.
struct Dashes(Color);

impl<M> canvas::Program<M> for Dashes {
    type State = ();

    fn draw(
        &self,
        (): &(),
        renderer: &Renderer,
        _: &Theme,
        bounds: Rectangle,
        _: mouse::Cursor,
    ) -> Vec<Geometry> {
        let mut frame = Frame::new(renderer, bounds.size());
        let size = Size::new(bounds.width - 1.0, bounds.height - 1.0);
        let edge = Path::rounded_rectangle(Point::new(0.5, 0.5), size, SMALL.into());
        let stroke = Stroke {
            line_dash: LineDash {
                segments: &[4.0, 3.0],
                offset: 0,
            },
            ..Stroke::default().with_color(self.0)
        };
        frame.stroke(&edge, stroke);
        vec![frame.into_geometry()]
    }
}
