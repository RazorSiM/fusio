use iced::widget::{container, row, space};
use iced::{Color, Element, Font, alignment};

use super::label;
use crate::theme::{FULL, MONO, MONO_SMALL, SANS_MEDIUM, Tokens, XS, line};

/// What a badge says at a glance.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum Tone {
    Neutral,
    Brand,
    Ok,
    /// Another legend than a keyboard has, which could fit.
    StandIn,
    Warn,
    Error,
}

impl Tone {
    /// The colours of its ground, its edge and its text.
    fn colours(self, tokens: &Tokens) -> [Color; 3] {
        let tinted = |soft: Color, ink: Color| [soft, ink.scale_alpha(0.32), ink];
        match self {
            Self::Neutral => [tokens.elevated, tokens.divider, tokens.muted],
            Self::Brand => tinted(tokens.brand_soft, tokens.brand),
            Self::Ok => tinted(tokens.ok_soft, tokens.ok),
            Self::StandIn => tinted(tokens.stand_in_soft, tokens.stand_in),
            Self::Warn => tinted(tokens.warn_soft, tokens.warn),
            Self::Error => tinted(tokens.error_soft, tokens.error),
        }
    }
}

/// A pill with a dot in its colour.
pub fn badge<'a, M: Clone + 'a>(
    tokens: &Tokens,
    tone: Tone,
    text: impl Into<String>,
) -> Element<'a, M> {
    pill(tokens, tone, text.into(), SANS_MEDIUM, XS, true)
}

/// A pill for a technical value.
pub fn badge_mono<'a, M: Clone + 'a>(
    tokens: &Tokens,
    tone: Tone,
    text: impl Into<String>,
) -> Element<'a, M> {
    pill(tokens, tone, text.into(), MONO, MONO_SMALL, false)
}

fn pill<'a, M: Clone + 'a>(
    tokens: &Tokens,
    tone: Tone,
    text: String,
    font: Font,
    size: f32,
    has_dot: bool,
) -> Element<'a, M> {
    let [ground, edge, ink] = tone.colours(tokens);
    let dot = container(space().width(6).height(6)).style(move |_| container::Style {
        background: Some(ink.into()),
        border: line(ink, FULL),
        ..container::Style::default()
    });
    let content = row![has_dot.then_some(dot), label(text, font, size, ink)];
    container(content.spacing(5).align_y(alignment::Vertical::Center))
        .height(22)
        .padding([0, 8])
        .align_y(alignment::Vertical::Center)
        .style(move |_| container::Style {
            background: Some(ground.into()),
            border: line(edge, FULL),
            ..container::Style::default()
        })
        .into()
}
