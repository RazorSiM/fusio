//! The measures that several kinds of standard legends share, in millimetres on a printed top.
//!
//! Type is sized by the height of its capitals. Insets run from the top's edges to the ink, and
//! baselines from its back edge.

use crate::surface::legends::model::DEFAULT_INSET;

/// Letters.
pub const LETTER: f64 = 4.62;
/// The characters of the number row.
pub const DIGIT: f64 = 3.23;
/// The characters of the punctuation keys beside the letters.
pub const PUNCTUATION: f64 = 3.60;

/// The width in units from which legends stand further in.
pub const WIDE: f64 = 1.25;
/// How far the ink is from the left edge there.
pub const WIDE_INSET: f64 = 1.50;

/// The number row's shifted characters: how far their ink is from the left and the back edge.
pub const DIGIT_INSET: (f64, f64) = (0.80, 1.35);
/// The digits' capital line below that of the characters above them.
pub const DIGIT_DROP: f64 = 6.76;
/// The same on the punctuation keys.
pub const PUNCTUATION_DROP: f64 = 6.10;

/// The digits' baseline.
pub const DIGIT_BASELINE: f64 = DIGIT_INSET.1 + DIGIT_DROP + DIGIT;
/// The letters' baseline.
pub const LETTER_BASELINE: f64 = DEFAULT_INSET.y + LETTER;

/// How far words' ink is from the left edge on caps narrower than [`WIDE`].
pub const WORD_INSET: f64 = 0.80;
/// How far words stand above the middle.
pub const WORD_RISE: f64 = 0.30;
/// The same for the F row.
pub const FUNCTION_RISE: f64 = 0.50;
/// More space between the letters of words.
pub const TRACKING: f64 = 0.09;

/// The numpad's digits.
pub const NUMPAD_DIGIT: f64 = 4.74;
/// How far their ink is from the left and the back edge.
pub const NUMPAD_INSET: (f64, f64) = (0.95, 1.08);
