//! The legend atlas's pixels: each channel covers what the shapes of its ink do, where they are.

use fusio_core::profile::ProfileId;
use fusio_core::profile::spec::CapSpec;
use fusio_core::schema::{Art as OnKey, LegendOptions, LegendUv, NameMap};
use fusio_core::surface::InkChannel;
use fusio_core::surface::atlas::{CapLegend, LegendAtlas, PX_PER_MM};
use fusio_core::surface::legends::context::LegendContext;
use fusio_core::surface::legends::model::{Art, Form, Item, LegendSet, Text, Typeface};
use fusio_core::surface::legends::shape::Shape;
use fusio_core::surface::legends::standard::{names, standard};
use fusio_core::surface::novelties::Novelty;
use kurbo::{BezPath, ParamCurveNearest as _, PathEl, Point, Rect, Shape as _, Size};
use rayon::prelude::*;
use resvg::tiny_skia::FillRule;

fn top(cap: &str) -> Size {
    spec(cap).top_rect().size()
}

fn spec(cap: &str) -> CapSpec {
    format!("cherry {cap}").parse().unwrap()
}

fn set(options: &str, context: &LegendContext) -> LegendSet {
    let options: LegendOptions = serde_json::from_str(options).unwrap();
    standard(&options, ProfileId::Cherry, context, "kit.json").unwrap()
}

fn pour() -> Form {
    let on_key: OnKey = serde_json::from_str(r#""fusio/pour""#).unwrap();
    let pour = Novelty::load(&on_key.name, ".".as_ref(), &NameMap::default()).unwrap();
    pour.form(&on_key)
}

/// An atlas of forms on printed tops.
struct Sheet {
    atlas: LegendAtlas,
    tops: Vec<Size>,
    uvs: Vec<Option<LegendUv>>,
}

impl Sheet {
    fn of(forms: &[(Form, Size)], context: &LegendContext) -> Self {
        let caps = forms.iter().map(|(form, top)| CapLegend {
            name: "",
            form,
            top: *top,
        });
        let atlas = LegendAtlas::build(&caps.collect::<Vec<_>>(), context).unwrap();
        Self {
            tops: forms.iter().map(|(_, top)| *top).collect(),
            uvs: atlas.uvs().collect(),
            atlas,
        }
    }

    /// The pixels of a cap's rectangle: where the middle of each is on the printed top (mm), and
    /// its channels.
    fn pixels(&self, cap: usize) -> impl Iterator<Item = (Point, [u8; 3])> {
        let uv = self.uvs[cap].expect("it is not blank");
        let [width, height] = self.atlas.size_px().map(f64::from);
        let [u0, v0, u1, v1] = uv.atlas;
        let edges = [
            u0 * width,
            (1.0 - v1) * height,
            u1 * width,
            (1.0 - v0) * height,
        ];
        let [left, back, right, front] = edges.map(|edge| edge.round() as usize);
        (back..front).flat_map(move |y| {
            (left..right).map(move |x| {
                // As a renderer does: from the cap's UVs to the atlas's, but the other way round.
                let on_atlas = [(x as f64 + 0.5) / width, 1.0 - (y as f64 + 0.5) / height];
                let on_cap = |i: usize| {
                    let share = (on_atlas[i] - uv.atlas[i]) / (uv.atlas[i + 2] - uv.atlas[i]);
                    uv.cap[i] + share * (uv.cap[i + 2] - uv.cap[i])
                };
                let at = Point::new(
                    on_cap(0) * self.tops[cap].width,
                    (1.0 - on_cap(1)) * self.tops[cap].height,
                );
                (at, self.at(x, y))
            })
        })
    }

    fn at(&self, x: usize, y: usize) -> [u8; 3] {
        let pixel = (y * self.atlas.size_px()[0] as usize + x) * 3;
        self.atlas.pixels()[pixel..pixel + 3].try_into().unwrap()
    }

    /// How much each ink covers, in mm2.
    fn areas(&self, cap: usize) -> [f64; 3] {
        let mut sums = [0_u64; 3];
        for (_, channels) in self.pixels(cap) {
            for (sum, covered) in sums.iter_mut().zip(channels) {
                *sum += u64::from(covered);
            }
        }
        sums.map(|sum| sum as f64 / 255.0 / PX_PER_MM.powi(2))
    }

    /// What the pixel at a point of a cap's printed top has (mm from the back left corner).
    fn read(&self, cap: usize, point: (f64, f64)) -> [u8; 3] {
        let half = 0.5 / PX_PER_MM + 1e-9;
        let pixel = Rect::from_center_size(point, (2.0 * half, 2.0 * half));
        let mut pixels = self.pixels(cap);
        let found = pixels.find(|(at, _)| pixel.contains(*at));
        found.map_or([0; 3], |(_, channels)| channels)
    }
}

/// How much shapes of one ink cover together, in mm2: measured along lines across them, each part
/// of a line by the shapes that it is in.
fn exact_area(shapes: &[Shape]) -> f64 {
    const LINES_PER_MM: f64 = 500.0;
    let mut lines: Vec<Vec<(f64, usize, i32)>> = Vec::new();
    let reach = shapes.iter().map(|shape| shape.path.bounding_box());
    let top = reach.map(|b| b.y0).fold(f64::INFINITY, f64::min) - 0.01;
    for (i, shape) in shapes.iter().enumerate() {
        let (mut start, mut at) = (Point::ZERO, Point::ZERO);
        let mut edge = |from: Point, to: Point| {
            let (down, a, b) = if from.y < to.y {
                (1, from, to)
            } else {
                (-1, to, from)
            };
            let first = ((a.y - top) * LINES_PER_MM - 0.5).ceil() as usize;
            let end = ((b.y - top) * LINES_PER_MM - 0.5).ceil() as usize;
            lines.resize_with(lines.len().max(end), Vec::new);
            for (n, line) in lines.iter_mut().enumerate().take(end).skip(first) {
                let y = top + (n as f64 + 0.5) / LINES_PER_MM;
                line.push((a.x + (b.x - a.x) * (y - a.y) / (b.y - a.y), i, down));
            }
        };
        kurbo::flatten(&shape.path, 1e-4, |element| match element {
            PathEl::MoveTo(to) => {
                edge(at, start);
                (start, at) = (to, to);
            }
            PathEl::LineTo(to) => {
                edge(at, to);
                at = to;
            }
            PathEl::ClosePath => {
                edge(at, start);
                at = start;
            }
            _ => unreachable!("a flat path has only lines"),
        });
        edge(at, start);
    }
    let along = |line: &mut Vec<(f64, usize, i32)>| {
        line.sort_by(|a, b| a.0.total_cmp(&b.0));
        let mut turns = vec![0; shapes.len()];
        let mut length = 0.0;
        for pair in line.windows(2) {
            turns[pair[0].1] += pair[0].2;
            let bare = shapes.iter().zip(&turns).map(|(shape, turns)| {
                let inside = match shape.rule {
                    FillRule::Winding => *turns != 0,
                    FillRule::EvenOdd => turns % 2 != 0,
                };
                if inside { 1.0 - shape.opacity } else { 1.0 }
            });
            length += (1.0 - bare.product::<f64>()) * (pair[1].0 - pair[0].0);
        }
        length
    };
    lines.iter_mut().map(along).sum::<f64>() / LINES_PER_MM
}

/// Every standard legend of every script, on the smallest cap: each channel covers as much as its
/// ink's shapes do, all of what is well inside them and nothing that is well outside.
#[test]
fn every_channel_covers_what_its_ink_does() {
    let context = LegendContext::default();
    let on = "R1 1u";
    let sets = [
        "{}",
        r#"{"mods": "both"}"#,
        r#"{"script": "hiragana", "small_kana": true}"#,
        r#"{"script": "katakana", "script_only": true, "mods": "icon"}"#,
        r#"{"script": "hangul"}"#,
        r#"{"script": "cyrillic"}"#,
        r#"{"script": "greek-full"}"#,
    ];
    sets.par_iter().for_each(|options| {
        let set = set(options, &context);
        let ids = names().into_iter().map(|legend| legend.name);
        let ids: Vec<_> = ids.filter(|id| set.contains_key(id)).collect();
        let mut forms: Vec<_> = ids.iter().map(|id| set[id].for_cap(&spec(on))).collect();
        let pour = pour();
        forms.push(&pour);
        let forms: Vec<_> = forms.into_iter().map(|f| (f.clone(), top(on))).collect();
        let sheet = Sheet::of(&forms, &context);
        let (mut inks, mut full, mut empty) = (0, 0, 0);
        for (i, (form, top)) in forms.iter().enumerate() {
            let art = form.draw(*top, &context).unwrap();
            let place = format!("{options} {}", ids.get(i).map_or("fusio/pour", |id| id));
            assert_eq!(sheet.uvs[i].is_none(), form.items.is_empty(), "{place}");
            if form.items.is_empty() {
                continue;
            }
            let areas = sheet.areas(i);
            for &ink in InkChannel::ALL {
                let shapes = art.ink(ink);
                let (covered, exact) = (areas[ink as usize], exact_area(shapes));
                // A straight edge can be off by half a sample, 1.6 µm, all along it.
                let outline: f64 = shapes.iter().map(|shape| shape.path.perimeter(0.01)).sum();
                assert!(
                    (covered - exact).abs() <= 0.0016 * outline,
                    "{place}: {ink} covers {covered} mm2, not {exact}"
                );
                inks += usize::from(exact > 0.0);
            }
            let seen = check_points(&sheet, i, |ink| art.ink(ink), &place);
            (full, empty) = (full + seen[0], empty + seen[1]);
        }
        assert!(
            inks > 100 && full > 1000 && empty > 1000,
            "{options}: {inks} {full} {empty}"
        );
    });
}

/// Pixels here and there on a cap are full where the shapes cover all of them (no outline edge
/// within reach), and empty where no shape is near. Returns how many of each there were.
fn check_points<'a>(
    sheet: &Sheet,
    cap: usize,
    shapes: impl Fn(InkChannel) -> &'a [Shape],
    place: &str,
) -> [usize; 2] {
    let reach = 1.5 / PX_PER_MM;
    let reach_sq = reach * reach;
    let mut seen = [0; 2];
    for (at, channels) in sheet.pixels(cap).step_by(397) {
        for &ink in InkChannel::ALL {
            let ink_shapes = shapes(ink);
            let near_edge = ink_shapes
                .iter()
                .flat_map(|s| s.path.segments())
                .any(|seg| seg.nearest(at, 1e-4).distance_sq <= reach_sq);
            if near_edge {
                continue;
            }
            let covered = channels[ink as usize];
            if ink_shapes.iter().any(|s| s.path.contains(at)) {
                assert_eq!(covered, 255, "{place}: {ink} at {at:?}");
                seen[0] += 1;
            } else {
                assert_eq!(covered, 0, "{place}: {ink} at {at:?}");
                seen[1] += 1;
            }
        }
    }
    seen
}

/// The legends of the table, on their caps, in the faces and at the weights it names.
#[test]
fn legends_cover_their_golden_values() {
    let context = LegendContext::default();
    let rows = include_str!("golden/atlas_coverage.tsv").lines();
    let rows: Vec<Vec<&str>> = rows
        .filter(|row| !row.starts_with('#'))
        .map(|row| row.split('\t').collect())
        .collect();
    let form = |row: &[&str]| match (row[0], row[0].split_once(':')) {
        ("novelty", _) => pour(),
        (options, _) if options.starts_with('{') => set(options, &context)[row[1]]
            .for_cap(&spec(row[2]))
            .clone(),
        (_, Some((family, weight))) => {
            let face = Typeface {
                weight: Some(weight.parse().unwrap()),
                ..family.to_owned().into()
            };
            Item::new(Text::new(row[1], 6.0).in_face(face)).into()
        }
        _ => panic!("{row:?}"),
    };
    let forms: Vec<_> = rows.iter().map(|row| (form(row), top(row[2]))).collect();
    let sheet = Sheet::of(&forms, &context);
    for (i, row) in rows.iter().enumerate() {
        let ink: InkChannel = row[3].parse().unwrap();
        let golden: Vec<f64> = row[4..].iter().map(|n| n.parse().unwrap()).collect();
        let area = sheet.areas(i)[ink as usize];
        assert!(
            (area / golden[0] - 1.0).abs() < 0.004,
            "{row:?}: {area} mm2"
        );
        let half = 0.5 / PX_PER_MM;
        let inked = sheet.pixels(i).filter(|(_, c)| c[ink as usize] >= 128);
        let inked = inked
            .map(|(at, _)| Rect::from_center_size(at, (2.0 * half, 2.0 * half)))
            .reduce(|a, b| a.union(b))
            .unwrap();
        // A pixel of an edge can fall on either side of a half.
        for (edge, golden) in [inked.x0, inked.y0, inked.x1, inked.y1]
            .iter()
            .zip(&golden[1..])
        {
            assert!((edge - golden).abs() < 2.1 * half, "{row:?}: {inked:?}");
        }
    }
}

/// Points that are easy to tell from the drawing: the stream from the back, the ripples round its
/// foot.
#[test]
fn a_novelty_s_inks_are_where_they_are_drawn() {
    let sheet = Sheet::of(&[(pour(), top("R1 1u"))], &LegendContext::default());
    let (red, green, bare) = ([255, 0, 0], [0, 255, 0], [0, 0, 0]);
    for (point, ink) in [
        ((5.7, 0.5), green),
        ((5.7, 5.0), green),
        ((4.8, 5.0), bare),
        ((6.6, 5.0), bare),
        ((6.7, 9.95), green),
        ((3.41, 9.9), red),
        ((2.75, 9.9), bare),
        ((2.11, 9.9), red),
        ((0.81, 9.9), red),
        ((10.6, 9.9), red),
        ((5.7, 11.96), red),
        ((5.7, 12.4), bare),
    ] {
        assert_eq!(sheet.read(0, point), ink, "{point:?}");
    }
}

fn block(x0: f64, y0: f64, x1: f64, y1: f64, opacity: f64) -> Shape {
    Shape {
        opacity,
        ..Rect::new(x0, y0, x1, y1).to_path(0.1).into()
    }
}

/// Artwork in one ink on a top of 10 x 10 mm.
fn art(shapes: Vec<Shape>, ink: InkChannel) -> Item {
    let size = Size::new(10.0, 10.0);
    Item::new(Art { size, shapes }).ink(ink)
}

#[test]
fn shapes_of_one_ink_add_up() {
    // Their shared edges are in the middle of a pixel.
    let seam = 3.0 + 0.5 / PX_PER_MM;
    let backwards = Rect::new(2.0, 6.0, 4.0, 8.0)
        .to_path(0.1)
        .reverse_subpaths();
    let mut ring: BezPath = Rect::new(6.0, 6.0, 9.0, 9.0).to_path(0.1);
    ring.extend(Rect::new(7.0, 7.0, 8.0, 8.0).path_elements(0.1));
    let legend = vec![
        block(1.0, 1.0, seam, 3.0, 1.0),
        block(seam, 1.0, 5.0, 3.0, 1.0),
        // Half, a quarter of the other half, and all of it.
        block(6.0, 1.0, 9.0, 3.0, 0.5),
        block(7.0, 1.0, 9.0, 3.0, 0.25),
        block(8.0, 1.0, 9.0, 3.0, 1.0),
        // One winds the other way.
        block(1.0, 5.0, 3.0, 7.0, 1.0),
        backwards.into(),
        Shape {
            rule: FillRule::EvenOdd,
            ..ring.into()
        },
    ];
    let sub = vec![block(1.0, 1.0, 2.0, 2.0, 0.2)];
    let area = [exact_area(&legend), exact_area(&sub)];
    let form = Form::new([art(legend, InkChannel::Legend), art(sub, InkChannel::Sub)]);
    let sheet = Sheet::of(&[(form, Size::new(10.0, 10.0))], &LegendContext::default());
    let legend = |x: f64, y: f64| sheet.read(0, (x + 1e-3, y + 1e-3))[0];

    assert_eq!(
        [legend(2.9, 2.0), legend(seam - 1e-3, 2.0), legend(3.1, 2.0)],
        [255; 3]
    );
    let (half, more) = (legend(6.5, 2.0), legend(7.5, 2.0));
    assert!((f64::from(half) - 127.5).abs() < 1.0, "{half}");
    assert!((f64::from(more) - 159.4).abs() < 1.0, "{more}");
    assert_eq!(legend(8.5, 2.0), 255);
    assert_eq!(
        [legend(2.5, 6.5), legend(1.5, 5.5), legend(3.5, 7.5)],
        [255; 3]
    );
    assert_eq!([legend(6.5, 6.5), legend(7.5, 7.5)], [255, 0]);
    // The other ink takes nothing away from it.
    assert_eq!(sheet.read(0, (1.5, 1.5)), [255, 51, 0]);

    let covered = sheet.areas(0);
    for (covered, exact) in covered.iter().zip(area) {
        assert!((covered / exact - 1.0).abs() < 0.003, "{covered} {exact}");
    }
    assert!((area[0] - (8.0 + 2.0 * 0.5 + 2.0 * 0.625 + 2.0 + 7.0 + 8.0)).abs() < 0.02);
}

/// Coverage is linear in the covered area, in steps fine enough for an edge to move smoothly.
#[test]
fn a_pixel_s_value_is_its_covered_share() {
    let shares = [0.0, 0.125, 0.25, 0.5, 0.75, 0.875, 1.0];
    let forms = shares.map(|share| {
        let right = 2.0 + share / PX_PER_MM;
        let bar = vec![block(1.0, 1.0, right, 3.0, 1.0)];
        (
            Form::from(art(bar, InkChannel::Sub2)),
            Size::new(10.0, 10.0),
        )
    });
    let sheet = Sheet::of(&forms, &LegendContext::default());
    for (i, share) in shares.iter().enumerate() {
        let [red, green, blue] = sheet.read(i, (2.0 + 0.5 / PX_PER_MM, 2.0));
        assert_eq!([red, green], [0, 0]);
        assert!(
            (f64::from(blue) - 255.0 * share).abs() <= 0.5,
            "{share}: {blue}"
        );
    }
}
