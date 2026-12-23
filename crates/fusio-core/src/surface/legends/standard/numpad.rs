//! The numpad's digits and operators. Its Num Lock and Enter are among the words.

use super::latin::wider;
use super::numbers::{NUMPAD_DIGIT, NUMPAD_INSET, WORD_INSET};
use super::typeset::Type;
use crate::surface::Anchor;
use crate::surface::icons::BuiltinIcon;
use crate::surface::legends::model::{Form, IconItem, Item, Legend, LegendSet, SpecialCap};

pub const DIGITS: [&str; 11] = ["0", "1", "2", "3", "4", "5", "6", "7", "8", "9", "00"];
/// More space between the digits of 00.
pub const DOUBLE_ZERO_SPACING: f64 = 0.08;

/// The operators: their sign, how tall capitals are at its size, and how far it is moved right
/// from the words' inset and down from the middle.
const OPERATORS: [(char, f64, (f64, f64)); 4] = [
    ('*', 4.70, (0.16, -0.89)),
    ('-', 4.54, (-0.02, -1.37)),
    ('+', 5.08, (-0.01, 0.18)),
    ('=', 5.30, (0.0, -1.05)),
];
/// The divide sign, an icon: its scale, and how far it is moved.
const DIVIDE: (f64, (f64, f64)) = (0.848, (0.22, -0.41));

/// The decimal point: how tall capitals are at its size, its ink's inset and its baseline.
const POINT: (f64, f64, f64) = (3.79, 0.89, 5.85);

/// The plus of a cap two rows high: how wide its ink is, and how far from the left and the back
/// edge.
const TALL_PLUS: (f64, f64, f64) = (5.96, 1.28, 11.83);

/// The signs with a key on the numpad, `Num` and the sign.
pub const SIGNS: [char; 7] = ['/', '*', '-', '+', '=', '.', ','];

/// What the numpad prints for a sign, where that is not the sign itself.
pub const fn printed(sign: char) -> char {
    match sign {
        '/' => '÷',
        '*' => '×',
        '-' => '−',
        _ => sign,
    }
}

/// Add the numpad's digits and signs to a set.
pub fn add(set: &mut LegendSet, latin: &Type) {
    let mut insert = |key: &str, legend| set.insert(format!("Num {key}"), legend);
    let digit = |text: &str| {
        let form = Form::from(latin.item(text, NUMPAD_DIGIT));
        form.inset(NUMPAD_INSET.0, NUMPAD_INSET.1)
    };
    for digits in DIGITS {
        let spacing = if digits == "00" {
            DOUBLE_ZERO_SPACING
        } else {
            0.0
        };
        insert(digits, wider(digit(digits).spacing(spacing)));
    }
    insert(",", digit(",").into());

    let (cap, left, baseline) = POINT;
    let size = latin.size(cap);
    let point = latin.on_baseline(latin.text(".", size), size, Anchor::TopLeft, left, baseline);
    insert(".", point.into());

    let operator = |item: Item, (right, down)| {
        let item = item.at(Anchor::MiddleLeft).offset(right, down);
        Form::from(item).inset(WORD_INSET, 0.0)
    };
    let (scale, place) = DIVIDE;
    let divide = Item::new(IconItem::new(BuiltinIcon::Divide, scale));
    insert("/", operator(divide, place).into());
    for (sign, cap, place) in OPERATORS {
        let mut legend = Legend::from(operator(latin.item(printed(sign), cap), place));
        if sign == '+' {
            legend = legend.on(SpecialCap::Tall, tall_plus(latin));
        }
        insert(&sign.to_string(), legend);
    }
}

/// A plus as wide as its height is, in the square of that size at [`TALL_PLUS`].
fn tall_plus(latin: &Type) -> Item {
    let (width, left, top) = TALL_PLUS;
    let ink = latin.ink("+", 1.0, 0.0);
    let size = width / ink.width();
    let baseline = top + width / 2.0 - ink.center().y * size;
    latin.on_baseline(latin.text("+", size), size, Anchor::TopLeft, left, baseline)
}
