//! Where legends print, against golden values (`golden/legend_model_placement.tsv`).

use fusio_core::surface::fonts::{BundledFont, Condense};
use fusio_core::surface::icons::BuiltinIcon;
use fusio_core::surface::legends::context::LegendContext;
use fusio_core::surface::legends::model::{CondensedGlyph, Form, IconItem, Item, Text, Typeface};
use fusio_core::surface::{Anchor, InkChannel};
use kurbo::{Rect, Size, Vec2};

/// The type size in the default face whose capitals are this tall.
fn size(cap: f64) -> f64 {
    let context = LegendContext::default();
    context.face(None).unwrap().type_size(cap)
}

fn condensed(character: char, across: f64, down: f64, gap: Option<f64>) -> CondensedGlyph {
    CondensedGlyph {
        character,
        size: 4.6,
        face: Some(BundledFont::NotoSansKr.into()),
        how: Condense {
            scale: Vec2::new(across, down),
            stems: Vec2::new(0.07, 0.06),
            gap,
        },
    }
}

/// The legends of the table.
fn form(name: &str) -> Form {
    let latin = |text: &str, cap| Item::new(Text::new(text, size(cap)));
    if let Some((kind, anchor)) = name.split_once('-')
        && let Ok(at) = anchor.parse::<Anchor>()
    {
        return match kind {
            "text" => Form::from(Item::new(Text::new("Ag", 3.0)).at(at).offset(0.2, -0.3)),
            "centred" => {
                let item = Item::new(Text::new("%j", 3.0)).at(at).centred();
                return Form::from(item).inset(2.6, 0.9);
            }
            _ => {
                let shift = IconItem::new(BuiltinIcon::Shift, 0.8);
                Form::from(Item::new(shift).at(at).offset(-0.1, 0.2))
            }
        }
        .inset(1.1, 0.9);
    }
    match name {
        "letter" => latin("A", 4.62).into(),
        "two-lines" => {
            let words = Text::new("Scroll\nLock", size(2.34)).pitch(4.19);
            Form::from(Item::new(words).at(Anchor::MiddleLeft).offset(0.0, -0.3))
                .inset(0.8, 0.0)
                .spacing(0.09)
        }
        "lines-right" => Item::new(Text::new("Num\nLock\n8", 2.5))
            .at(Anchor::BottomRight)
            .into(),
        "lines-middle" => {
            Form::from(Item::new(Text::new("Num\n\nLock", 2.0)).at(Anchor::Middle)).spacing(0.2)
        }
        "icon-word" => Form::new([
            Item::new(BuiltinIcon::Shift),
            latin("Shift", 2.34).offset(6.98, 1.98),
        ])
        .inset(0.58, 2.89)
        .spacing(0.09),
        "kana-sub" => Form::new([
            latin("A", 4.62),
            Item::new(Text::new("ち", 4.9).in_face(BundledFont::NotoSansJp))
                .at(Anchor::TopRight)
                .ink(InkChannel::Sub)
                .centred()
                .inset(2.7, 7.3),
        ]),
        "three-inks" => Form::new([
            latin("4", 3.23),
            latin("$", 3.23).offset(0.0, 6.76).ink(InkChannel::Sub),
            Item::new(Text::new("ウ", 4.4).in_face(BundledFont::RoundedMplus))
                .at(Anchor::BottomRight)
                .ink(InkChannel::Sub2)
                .inset(0.7, 0.6),
        ])
        .inset(0.80, 1.35),
        "bold-words" => {
            let bold = Typeface {
                weight: Some(700),
                ..BundledFont::NotoSansJp.into()
            };
            let words = Item::new(Text::new("変換", 3.5).in_face(bold));
            Form::from(words.at(Anchor::Middle).offset(0.0, -0.4)).spacing(0.05)
        }
        "condensed" => Form::new([
            latin("Q", 4.62),
            Item::new(condensed('ㅃ', 0.8, 1.0, Some(0.04)))
                .at(Anchor::TopRight)
                .ink(InkChannel::Sub)
                .inset(0.9, 6.5),
        ]),
        "condensed-centred" => Item::new(condensed('ㅣ', 1.0, 0.85, None))
            .at(Anchor::BottomRight)
            .centred()
            .inset(2.4, 1.0)
            .into(),
        _ => panic!("no legend {name}"),
    }
}

/// Every edge of the ink within a micrometre.
#[test]
fn ink_is_where_it_should_be() {
    const TOLERANCE: f64 = 1e-3;
    let context = LegendContext::default();
    let rows = include_str!("golden/legend_model_placement.tsv").lines();
    let mut worst = 0.0_f64;
    for row in rows.filter(|line| !line.starts_with('#')) {
        let fields: Vec<&str> = row.split('\t').collect();
        let number = |i: usize| fields[i].parse::<f64>().unwrap();
        let top = Size::new(number(1), number(2));
        let art = form(fields[0]).draw(top, &context).unwrap();
        let ink = art.bounds(fields[3].parse().unwrap()).unwrap();
        let golden = Rect::new(number(4), number(5), number(6), number(7));
        let off = [
            ink.x0 - golden.x0,
            ink.y0 - golden.y0,
            ink.x1 - golden.x1,
            ink.y1 - golden.y1,
        ];
        let off = off.into_iter().map(f64::abs).fold(0.0, f64::max);
        assert!(off < TOLERANCE, "{row}: {ink:?} is {off} mm off");
        worst = worst.max(off);
    }
    assert!(worst > 0.0, "the table is empty");
}
