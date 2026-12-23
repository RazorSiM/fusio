//! Icons: the symbols printed as drawings instead of type.
//!
//! The built-in ones are drawn here from lines, dots and arrowheads at the size they have on a
//! cap. A keyset's own come from path data or SVG files (see
//! [`LegendContext`](super::legends::context::LegendContext)) and are used the same way.

mod pen;

use std::f64::consts::FRAC_1_SQRT_2;
use std::sync::LazyLock;

use kurbo::{Affine, Arc, BezPath, Cap, Join, Point, Rect, Shape as _, Size, Stroke, Vec2};

use self::pen::{Drawing, Head, circle, polygon, polyline};
use super::legends::shape::{self, Shape};
use crate::registry::registry;

/// An icon at its natural size, in millimetres.
#[derive(Debug, Clone, PartialEq)]
pub struct Icon {
    /// The box round its ink. This is what is placed on a cap.
    pub size: Size,
    /// Its shapes, from the box's top left corner (y down).
    pub shapes: Vec<Shape>,
}

impl Icon {
    /// The icon these shapes draw, wherever they lie; `None` if they draw nothing.
    #[must_use]
    pub fn new(shapes: &[Shape]) -> Option<Self> {
        let ink = shape::bounds(shapes)?;
        let to_corner = Affine::translate(-ink.origin().to_vec2());
        Some(Self {
            size: ink.size(),
            shapes: shapes.iter().map(|s| s.transformed(to_corner)).collect(),
        })
    }
}

registry! {
    /// A built-in icon.
    pub enum BuiltinIcon ("icon") {
        /// Shift: an outlined arrow up (⇧).
        Shift = "shift",
        /// Caps Lock: an outlined arrow down (⇩).
        Caps = "caps",
        /// Caps Lock: an outlined arrow up over a bar (⇪).
        CapsLock = "caps-lock",
        /// Control: a caret (⌃).
        Ctrl = "ctrl",
        /// Option or Alt: a switch (⌥).
        Option = "option",
        /// Command: a looped square (⌘).
        Command = "command",
        /// Super: a diamond (◇).
        Super = "super",
        /// Escape: an arrow out of a circle (⎋).
        Escape = "escape",
        /// Tab: an arrow right to a bar (⇥).
        Tab = "tab",
        /// Tab both ways: an arrow left over an arrow right, each to a bar (⇤⇥).
        TabBoth = "tab-both",
        /// Tab, small enough to go below its word (⇥).
        TabSmall = "tab-small",
        /// Tab back, small enough to go above its word (⇤).
        TabLeftSmall = "tab-left-small",
        /// Backspace: a heavy arrow left (←).
        Backspace = "backspace",
        /// Backspace, small enough to go before its word (←).
        BackspaceSmall = "backspace-small",
        /// Enter for keys of 2u and wider: a long arrow left with a riser (↵).
        Enter = "enter",
        /// Enter for keys narrower than 2u (↵).
        EnterShort = "enter-short",
        /// Enter, small enough to go with its word (↵).
        EnterSmall = "enter-small",
        /// Enter for ISO and Big-Ass Enter: an arrow left with a tall riser (↲).
        EnterTall = "enter-tall",
        /// Enter for a numpad key two rows high (↲).
        EnterNum = "enter-num",
        /// An arrow left (←).
        Left = "left",
        /// An arrow right (→).
        Right = "right",
        /// An arrow up (↑).
        Up = "up",
        /// An arrow down (↓).
        Down = "down",
        /// Numpad divide: a bar between two dots (÷).
        Divide = "divide",
        /// The voicing mark of kana: two short bars (゛).
        Dakuten = "dakuten",
        /// The half-voicing mark of kana, and the Japanese full stop: a ring (゜ 。).
        Handakuten = "handakuten",
        /// The Japanese comma (、).
        KanaComma = "kana-comma",
        /// The Japanese middle dot (・).
        KanaMiddot = "kana-middot",
        /// The opening Japanese quotation mark, for beside hiragana (「).
        KanaOpen = "kana-open",
        /// The closing Japanese quotation mark, for beside hiragana (」).
        KanaClose = "kana-close",
        /// The opening Japanese quotation mark, as heavy as katakana (「).
        KanaOpenBold = "kana-open-bold",
        /// The closing Japanese quotation mark, as heavy as katakana (」).
        KanaCloseBold = "kana-close-bold",
        /// A dotted square with the voicing mark (゛) in its corner.
        DakutenBox = "dakuten-box",
        /// A dotted square with the half-voicing mark (゜) in its corner.
        HandakutenBox = "handakuten-box",
        /// A small dotted square with the Japanese comma (、) in its corner.
        CommaCell = "comma-cell",
        /// A small dotted square with the Japanese full stop (。) in its corner.
        PeriodCell = "period-cell",
        /// A small dotted square round the Japanese middle dot (・).
        MiddotCell = "middot-cell",
        /// The slash between 半 and 全 on the half-width/full-width key.
        ZenkakuSlash = "zenkaku-slash",
    }
}

/// The side of the dotted squares of `dakuten-box` and `handakuten-box`, without their marks.
pub const DOTTED_BOX: f64 = 4.80;
/// The side of the dotted squares of `comma-cell`, `period-cell` and `middot-cell`.
pub const DOTTED_CELL: f64 = 3.80;
/// The outer radius of the ring of `escape`, which touches the right and the bottom of the icon.
pub const ESCAPE_RADIUS: f64 = 2.85;

impl BuiltinIcon {
    /// The icon of this very name.
    #[must_use]
    pub fn named(name: &str) -> Option<Self> {
        Self::ALL.iter().copied().find(|i| i.as_str() == name)
    }

    /// What it draws.
    #[must_use]
    pub fn icon(self) -> &'static Icon {
        static ICONS: LazyLock<Vec<Icon>> = LazyLock::new(|| {
            let icon = |icon: &BuiltinIcon| {
                Icon::new(&[icon.draw().into_path().into()]).expect("a built-in icon has ink")
            };
            BuiltinIcon::ALL.iter().map(icon).collect()
        });
        &ICONS[self as usize]
    }

    fn draw(self) -> Drawing {
        match self {
            Self::Shift => outlined_arrow(6.22, 3.41),
            Self::Caps => outlined_arrow(6.22, 3.41).flipped(),
            Self::CapsLock => {
                outlined_arrow(4.60, 2.52).line(&polyline([(1.93, 5.93), (4.37, 5.93)]), 0.58)
            }
            Self::Ctrl => Drawing::default().line(
                &polyline([(0.285, 3.185), (2.665, 0.285), (5.045, 3.185)]),
                MODIFIER_PEN,
            ),
            Self::Option => option(),
            Self::Command => command(),
            Self::Super => Drawing::default().line(
                &polygon([(2.19, 0.395), (3.985, 2.89), (2.19, 5.385), (0.395, 2.89)]),
                0.79,
            ),
            Self::Escape => escape(),
            Self::Tab => tab(),
            Self::TabBoth => tab().mirrored().and(&tab().moved(-6.72, 6.11)),
            Self::TabSmall => small_tab(),
            Self::TabLeftSmall => small_tab().mirrored(),
            Self::Backspace => arrow(7.32, 0.73, 3.22, 1.605),
            Self::BackspaceSmall => arrow(3.20, 0.50, 1.90, 0.93),
            Self::Enter => enter(16.53, 3.575, 0.53, 3.06, 1.535),
            Self::EnterShort => enter(10.36, 2.10, 0.58, 3.23, 1.605),
            Self::EnterSmall => enter(7.82, 2.23, 0.54, 3.0, 1.50),
            Self::EnterTall => enter(5.54, 9.79, 0.54, 3.15, 1.64),
            Self::EnterNum => enter(5.54, 6.19, 0.54, 3.15, 1.64),
            Self::Left => plain_arrow(),
            Self::Right => plain_arrow().mirrored(),
            Self::Up => plain_arrow().turned(),
            Self::Down => plain_arrow().turned().flipped(),
            Self::Divide => Drawing::default()
                .line(&polyline([(0.29, 2.1), (3.91, 2.1)]), 0.58)
                .dot((2.1, 0.45), 0.9)
                .dot((2.1, 3.75), 0.9),
            Self::Dakuten => dakuten(),
            Self::Handakuten => Drawing::default().line(&circle((0.0, 0.0), 0.555), 0.45),
            Self::KanaComma => tick((0.0, 0.0), 1.20, 0.60, 37.0),
            Self::KanaMiddot => Drawing::default().dot((0.0, 0.0), 1.05),
            Self::KanaOpen => quotation_mark(0.53, Join::Miter),
            Self::KanaClose => quotation_mark(0.53, Join::Miter).mirrored().flipped(),
            Self::KanaOpenBold => quotation_mark(0.64, Join::Round),
            Self::KanaCloseBold => quotation_mark(0.64, Join::Round).mirrored().flipped(),
            Self::DakutenBox => dotted_box().and(&boxed_dakuten()),
            Self::HandakutenBox => {
                let ring = circle((0.81 * DOTTED_BOX, 0.17 * DOTTED_BOX), 0.14 * DOTTED_BOX);
                dotted_box().line(&ring, 0.5)
            }
            Self::CommaCell => {
                let centre = (0.185 * DOTTED_CELL, 0.83 * DOTTED_CELL);
                let length = 0.176 * DOTTED_CELL / FRAC_1_SQRT_2;
                dotted_cell(Some(Corner::BottomLeft)).and(&tick(centre, length, CELL_PEN, 45.0))
            }
            Self::PeriodCell => {
                let centre = (0.205 * DOTTED_CELL, 0.81 * DOTTED_CELL);
                let ring = circle(centre, 0.19 * DOTTED_CELL - 0.225);
                dotted_cell(Some(Corner::BottomLeft)).line(&ring, 0.45)
            }
            Self::MiddotCell => dotted_cell(None).and(&middle_dot()),
            Self::ZenkakuSlash => {
                Drawing::default().line(&polyline([(0.225, 7.355), (7.505, 0.225)]), 0.45)
            }
        }
    }
}

// ----------------------------------------------------------------------------------- arrows

/// An arrow left, `width` long, with a shaft `pen` thick.
fn arrow(width: f64, pen: f64, length: f64, half_width: f64) -> Drawing {
    let shaft = polyline([(length / 2.0, 0.0), (width - pen / 2.0, 0.0)]);
    Drawing::default()
        .line(&shaft, pen)
        .head(&Head::left((0.0, 0.0), length, half_width))
}

/// The arrow of the arrow keys.
fn plain_arrow() -> Drawing {
    arrow(5.92, 0.53, 3.08, 1.54)
}

/// An arrow up drawn as an outline, `height` tall, its head reaching `neck` down.
fn outlined_arrow(height: f64, neck: f64) -> Drawing {
    const WIDTH: f64 = 6.30;
    const SHAFT: f64 = 3.02;
    const PEN: f64 = 0.58;
    let edge = PEN / 2.0;
    let middle = WIDTH / 2.0;
    let base = neck - edge;
    let (left, right) = (middle - SHAFT / 2.0 + edge, middle + SHAFT / 2.0 - edge);
    let outline = polygon([
        (middle, edge),
        (WIDTH - edge, base),
        (right, base),
        (right, height - edge),
        (left, height - edge),
        (left, base),
        (edge, base),
    ]);
    Drawing::default().line(&outline, PEN)
}

/// An arrow left along `shaft` (y), its line going up to the top at the right with a sharp corner.
fn enter(width: f64, shaft: f64, pen: f64, length: f64, half_width: f64) -> Drawing {
    let right = width - pen / 2.0;
    let line = polyline([(1.5, shaft), (right, shaft), (right, pen / 2.0)]);
    Drawing::default()
        .stroke(&line, &Stroke::new(pen).with_join(Join::Miter))
        .head(&Head::left((0.0, shaft), length, half_width))
}

fn tab() -> Drawing {
    arrow_to_bar(0.55, 6.69, 3.42, (4.0, 1.715), (3.12, 1.60))
}

fn small_tab() -> Drawing {
    arrow_to_bar(0.52, 6.14, 2.92, (3.6, 1.46), (2.80, 1.40))
}

/// An arrow right against a bar. The shaft's line starts at the left and ends at `shaft`, inside
/// the head, of which `head` is the length and half the width.
fn arrow_to_bar(pen: f64, width: f64, height: f64, shaft: (f64, f64), head: (f64, f64)) -> Drawing {
    let edge = pen / 2.0;
    let bar = width - edge;
    Drawing::default()
        .line(&polyline([(edge, shaft.1), shaft]), pen)
        .line(&polyline([(bar, edge), (bar, height - edge)]), pen)
        .head(&Head {
            towards: Vec2::new(1.0, 0.0),
            sweep: 1.47,
            ..Head::left((width - pen, shaft.1), head.0, head.1)
        })
}

// -------------------------------------------------------------------------------- modifiers

/// The pen of Control, Option and Command.
const MODIFIER_PEN: f64 = 0.57;

fn option() -> Drawing {
    let edge = MODIFIER_PEN / 2.0;
    let (right, bottom) = (5.41 - edge, 3.48 - edge);
    let switch = polyline([(edge, edge), (1.67, edge), (3.93, bottom), (right, bottom)]);
    Drawing::default()
        .line(&switch, MODIFIER_PEN)
        .line(&polyline([(3.86, edge), (right, edge)]), MODIFIER_PEN)
}

/// One line round a square: its sides run on past the corners and curl back in a loop at each.
fn command() -> Drawing {
    const CORNER: f64 = 0.60;
    const LOOP: f64 = 0.60;
    let middle = CORNER + LOOP;
    let quarter = std::f64::consts::FRAC_PI_2;
    // Each loop is entered along one side of the square and left along the next, clockwise.
    let loops = [(1.0, -1.0), (1.0, 1.0), (-1.0, 1.0), (-1.0, -1.0)];
    let mut line = BezPath::new();
    for ((x, y), turn) in loops.into_iter().zip(1..) {
        let start = quarter * f64::from(turn);
        let centre = Point::new(x * middle, y * middle);
        let entry = centre + Vec2::from_angle(start) * LOOP;
        if line.is_empty() {
            line.move_to(entry);
        } else {
            line.line_to(entry);
        }
        let curl = Arc::new(centre, (LOOP, LOOP), start, -3.0 * quarter, 0.0);
        line.extend(curl.append_iter(1e-4));
    }
    line.close_path();
    Drawing::default().line(&line, MODIFIER_PEN)
}

/// A ring open at the top left, and an arrow from its middle out through the gap.
fn escape() -> Drawing {
    const PEN: f64 = 0.72;
    /// How far the tip is from the middle.
    const REACH: f64 = 4.56;
    const LENGTH: f64 = 2.20;
    let radius = ESCAPE_RADIUS - PEN / 2.0;
    let (from, to) = (-76_f64, 181_f64);
    let ring = Arc::new(
        Point::ORIGIN,
        (radius, radius),
        from.to_radians(),
        (to - from).to_radians(),
        0.0,
    );
    let towards = Vec2::new(-FRAC_1_SQRT_2, -FRAC_1_SQRT_2);
    let shaft = towards * (REACH - LENGTH / 2.0);
    Drawing::default()
        .line(&ring.to_path(1e-4), PEN)
        .line(&polyline([(0.0, 0.0), (shaft.x, shaft.y)]), PEN)
        .head(&Head {
            towards,
            rounding: 0.15,
            ..Head::left((towards.x * REACH, towards.y * REACH), LENGTH, 1.30)
        })
}

// ------------------------------------------------------------------------------- kana marks

/// A straight line `length` long round `centre`, `angle` degrees down to the right.
fn slanted(centre: (f64, f64), length: f64, angle: f64) -> BezPath {
    let reach = Vec2::from_angle(angle.to_radians()) * (length / 2.0);
    let (x, y) = centre;
    polyline([(x - reach.x, y - reach.y), (x + reach.x, y + reach.y)])
}

/// A slanted stroke with round ends, which reach beyond its `length`.
fn tick(centre: (f64, f64), length: f64, pen: f64, angle: f64) -> Drawing {
    Drawing::default().line(&slanted(centre, length, angle), pen)
}

/// Two bars with square ends, the lower left one shorter.
fn dakuten() -> Drawing {
    const ANGLE: f64 = 39.0;
    let pen = Stroke::new(0.52).with_caps(Cap::Butt);
    Drawing::default()
        .stroke(&slanted((0.0, 0.0), 1.50, ANGLE), &pen)
        .stroke(&slanted((-0.72, 0.68), 1.18, ANGLE), &pen)
}

/// An L upside down: an arm along the top and a stem down the left.
fn quotation_mark(pen: f64, corner: Join) -> Drawing {
    const HEIGHT: f64 = 4.15;
    const ARM: f64 = 0.37 * HEIGHT;
    let edge = pen / 2.0;
    let line = polyline([(ARM - edge, edge), (edge, edge), (edge, HEIGHT - edge)]);
    Drawing::default().stroke(&line, &Stroke::new(pen).with_join(corner))
}

const CELL_PEN: f64 = 0.43;

/// The dotted square of the voicing marks, open where they go.
fn dotted_box() -> Drawing {
    dotted_square(DOTTED_BOX, 0.49, Some(Corner::TopRight))
}

fn dotted_cell(open: Option<Corner>) -> Drawing {
    dotted_square(DOTTED_CELL, CELL_PEN, open)
}

/// The voicing mark in the corner of its dotted square: two ticks across the corner.
fn boxed_dakuten() -> Drawing {
    const PEN: f64 = 0.148 * DOTTED_BOX;
    const LENGTH: f64 = 0.254 * DOTTED_BOX - PEN;
    let ticks = [(0.744, 0.249), (0.889, 0.081)];
    let ticks = ticks.map(|(x, y)| tick((x * DOTTED_BOX, y * DOTTED_BOX), LENGTH, PEN, 28.5));
    ticks[0].clone().and(&ticks[1])
}

/// A square with round corners, in the middle of its dotted square.
fn middle_dot() -> Drawing {
    const SIDE: f64 = 0.214 * DOTTED_CELL;
    const ROUNDING: f64 = 0.42 * SIDE;
    let middle = Point::new(DOTTED_CELL / 2.0, DOTTED_CELL / 2.0);
    let square = Rect::from_center_size(middle, (SIDE, SIDE));
    Drawing::default().outline(&square.to_rounded_rect(ROUNDING).to_path(1e-4))
}

#[derive(Debug, Clone, Copy, PartialEq, Eq)]
enum Corner {
    TopLeft,
    TopRight,
    BottomRight,
    BottomLeft,
}

/// A square whose sides are each a corner's arm, a gap, a dash, a gap and the next corner's arm.
/// The `open` corner is left out for a mark to take its place, and the dashes beside it stop short.
fn dotted_square(side: f64, pen: f64, open: Option<Corner>) -> Drawing {
    let arm = side * 1.3 / 4.6;
    let gap = side * 0.4 / 4.6;
    let room = side * 0.065;
    let edge = pen / 2.0;
    let far = side - edge;
    let corners = [
        (Corner::TopLeft, (edge, edge), (1.0, 1.0)),
        (Corner::TopRight, (far, edge), (-1.0, 1.0)),
        (Corner::BottomRight, (far, far), (-1.0, -1.0)),
        (Corner::BottomLeft, (edge, far), (1.0, -1.0)),
    ];
    let mut square = Drawing::default();
    for (corner, (x, y), (inward, down)) in corners {
        if Some(corner) != open {
            let arms = polyline([
                (x + inward * (arm - pen), y),
                (x, y),
                (x, y + down * (arm - pen)),
            ]);
            square = square.line(&arms, pen);
        }
    }
    // A dash along a side, from the end of the corner before it to the start of the one after.
    let dash = |before, after| {
        let short = |corner| if Some(corner) == open { room } else { 0.0 };
        let start = arm + gap + edge;
        (start + short(before), side - start - short(after))
    };
    let (top, right, bottom, left) = (
        dash(Corner::TopLeft, Corner::TopRight),
        dash(Corner::TopRight, Corner::BottomRight),
        dash(Corner::BottomLeft, Corner::BottomRight),
        dash(Corner::TopLeft, Corner::BottomLeft),
    );
    square
        .line(&polyline([(top.0, edge), (top.1, edge)]), pen)
        .line(&polyline([(far, right.0), (far, right.1)]), pen)
        .line(&polyline([(bottom.0, far), (bottom.1, far)]), pen)
        .line(&polyline([(edge, left.0), (edge, left.1)]), pen)
}
