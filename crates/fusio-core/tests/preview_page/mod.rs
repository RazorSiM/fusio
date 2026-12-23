//! Reading a preview back: where its SVG puts what, and the colours of its PNG.
//! What it should show comes from the keyset, see [`Cap`].

use fusio_core::colour::{HexColour, Lab, delta_e2000};
use fusio_core::kit::keyset::Keyset;
use fusio_core::preview::render2d::Preview;
use fusio_core::profile::CapShape;
use fusio_core::profile::spec::CapSpec;
use fusio_core::schema::Inks;
use fusio_core::surface::InkChannel;
use fusio_core::surface::legends::context::LegendContext;
use fusio_core::surface::legends::model::Form;
use fusio_core::surface::legends::shape::LegendArt;
use kurbo::{Affine, Point, Shape as _, Vec2};
use resvg::usvg;
use roxmltree::{Document, Node};

/// Millimetres to a unit.
pub const UNIT: f64 = 19.05;

/// A key as it is on the page.
#[derive(Debug, Clone, PartialEq)]
pub struct Shown {
    pub title: String,
    /// Where the middle of its foot is, in millimetres.
    pub at: Point,
    pub turned_deg: f64,
    /// The names of the symbols it is made of, from the bottom up.
    pub symbols: Vec<String>,
}

/// The keys of a page, in the file's order.
pub fn keys(svg: &str) -> Vec<Shown> {
    let document = Document::parse(svg).unwrap();
    let groups = document.descendants().filter(|node| {
        let mut children = node.children();
        node.has_tag_name("g") && children.any(|child| child.has_tag_name("use"))
    });
    // The first one is that of the shadows, which has no title.
    let titled = groups.filter(|group| title(*group).is_some());
    titled.map(shown).collect()
}

fn title(group: Node) -> Option<String> {
    let title = group.children().find(|child| child.has_tag_name("title"))?;
    Some(title.text().unwrap_or_default().to_owned())
}

fn shown(group: Node) -> Shown {
    let transform = group.attribute("transform").unwrap();
    let numbers: Vec<f64> = transform
        .split(|c: char| !(c.is_ascii_digit() || c == '.' || c == '-'))
        .filter_map(|number| number.parse().ok())
        .collect();
    let uses = group.children().filter(|child| child.has_tag_name("use"));
    let name = |node: Node| {
        let href = node.attribute(("http://www.w3.org/1999/xlink", "href"));
        href.unwrap().trim_start_matches('#').to_owned()
    };
    Shown {
        title: title(group).unwrap(),
        at: Point::new(numbers[0], numbers[1]),
        turned_deg: numbers.get(2).copied().unwrap_or_default(),
        symbols: uses.map(name).collect(),
    }
}

/// A PNG's pixels.
pub struct Image {
    pub size: [u32; 2],
    pixels: Vec<u8>,
    per_mm: f64,
}

impl Image {
    pub fn of(preview: &Preview) -> Self {
        let mut reader = png::Decoder::new(std::io::Cursor::new(&preview.png))
            .read_info()
            .unwrap();
        let mut pixels = vec![0; reader.output_buffer_size().unwrap()];
        let info = reader.next_frame(&mut pixels).unwrap();
        assert_eq!(info.color_type, png::ColorType::Rgb);
        Self {
            size: [info.width, info.height],
            pixels,
            per_mm: f64::from(info.width) / preview.size_mm[0],
        }
    }

    /// The colour at a place on the page, in millimetres.
    pub fn at(&self, place: Point) -> HexColour {
        let [x, y] = [place.x, place.y].map(|mm| (mm * self.per_mm) as usize);
        let start = (y * self.size[0] as usize + x) * 3;
        let rgb = &self.pixels[start..start + 3];
        HexColour::new(rgb[0], rgb[1], rgb[2])
    }

    /// How far the colour at a place is from another.
    pub fn difference(&self, place: Point, colour: HexColour) -> f64 {
        let lab: Lab = self.at(place).to_lab();
        delta_e2000(lab, colour.to_lab())
    }
}

/// A cap that a picture is to show.
pub struct Cap<'a> {
    /// Where the middle of its foot is on the page, in millimetres.
    pub at: Point,
    pub turned_deg: f64,
    pub spec: CapSpec,
    pub form: &'a Form,
    pub inks: &'a Inks,
    pub colour: HexColour,
}

/// Check that a picture has these caps, each once, in its place and made of the right parts.
pub fn check_places(caps: &[Cap], preview: &Preview) {
    let shown = keys(&preview.svg);
    assert_eq!(shown.len(), caps.len(), "{}", preview.name);
    for (shown, cap) in shown.iter().zip(caps) {
        let off = shown.at.distance(cap.at);
        assert!(off < 2e-3, "{} is off by {off}", shown.title);
        assert!((shown.turned_deg - cap.turned_deg).abs() < 1e-9);
        let spec = cap.spec.to_string();
        assert!(shown.title.contains(&spec), "{}", shown.title);
        let body = &shown.symbols[0];
        assert!(body.starts_with(&spec.replace(' ', "-")), "{body}");
        let has = |part: fn(&str) -> bool| shown.symbols.iter().any(|name| part(name));
        let clear = cap.spec.window() || cap.spec.shape() == CapShape::Releg;
        assert_eq!(has(|name| name.ends_with("-clear")), clear);
        let blank = cap.form.items.is_empty();
        assert_eq!(has(|name| name.starts_with("legend")), !blank);
    }
}

/// Check the colours near each cap's middle and in the middle of its legend. This is where the
/// legend must be, and the caps come from the keyset, not from the picture.
pub fn check_colours(keyset: &Keyset, caps: &[Cap], preview: &Preview) {
    let image = Image::of(preview);
    assert_eq!(image.size, preview.size_px);
    let (mut inked, mut bare) = (0, 0);
    for cap in caps {
        // A clear lid changes what is seen through it.
        if cap.spec.shape() == CapShape::Releg {
            continue;
        }
        let top = cap.spec.top_rect();
        let to_page = Affine::translate(cap.at.to_vec2())
            * Affine::rotate(cap.turned_deg.to_radians())
            * Affine::translate(Vec2::new(top.x0, -top.y1));
        let (ink, plain) = places(&keyset.context, cap);
        if let Some((at, colour)) = ink {
            let off = image.difference(to_page * at, colour);
            assert!(off < 0.5, "the ink of {} is off by {off}", cap.spec);
            inked += 1;
        }
        // A nub is in the very middle.
        if let Some(at) = plain.filter(|_| cap.spec.homing().is_none()) {
            let off = image.difference(to_page * at, cap.colour);
            assert!(off < 2.5, "the top of {} is off by {off}", cap.spec);
            bare += 1;
        }
    }
    let all = caps.len();
    assert!(inked * 10 >= all * 8, "{inked} of {all} have ink");
    assert!(bare * 10 >= all * 6, "{bare} of {all} are bare");
}

/// A place on a cap's printed top in the middle of an ink, and one of bare cap close to the top's
/// middle, each with some room round it. `None` where there is no such place. They count from its
/// back left corner, with y to the front.
fn places(context: &LegendContext, cap: &Cap) -> (Option<(Point, HexColour)>, Option<Point>) {
    /// Half the width of a stroke that is wide enough to look at.
    const ROOM: f64 = 0.2;
    /// From one place that is looked at to the next.
    const STEP: f64 = 0.2;
    let size = cap.spec.top_rect().size();
    let art = cap.form.draw(size, context).unwrap();
    let inks = cap.inks;
    let colours = [&inks.legend, &inks.sub, &inks.sub2].map(|ink| ink.colour.hex);
    let round = |at: Point| {
        let steps = (0..8).map(|i| f64::from(i) * std::f64::consts::FRAC_PI_4);
        steps.map(move |angle| at + Vec2::from_angle(angle) * ROOM)
    };
    // From the middle outwards, so that the first find ends the search.
    let middle = (size / 2.0).to_vec2().to_point();
    let steps = |length: f64| (1..(length / STEP) as u32).map(|i| f64::from(i) * STEP);
    let mut grid: Vec<Point> = steps(size.height)
        .flat_map(|y| steps(size.width).map(move |x| Point::new(x, y)))
        .collect();
    grid.sort_by(|a, b| a.distance(middle).total_cmp(&b.distance(middle)));
    let inked = grid.iter().find_map(|&at| {
        let ink = ink_at(&art, at)?;
        let all = round(at).all(|at| ink_at(&art, at) == Some(ink));
        all.then(|| (at, colours[ink as usize]))
    });
    let near = grid.iter().take_while(|at| at.distance(middle) < 2.0);
    let bare = near.copied().find(|&at| {
        let mut looked_at = std::iter::once(at).chain(round(at));
        looked_at.all(|at| ink_at(&art, at).is_none())
    });
    (inked, bare)
}

/// The ink on top at a place.
fn ink_at(art: &LegendArt, at: Point) -> Option<InkChannel> {
    let inks = InkChannel::ALL.iter().rev();
    let covers = |ink: InkChannel| {
        let mut shapes = art.ink(ink).iter();
        shapes.any(|shape| shape.path.bounding_box().contains(at) && shape.path.contains(at))
    };
    inks.copied().find(|ink| covers(*ink))
}

/// The page as the renderer reads it.
pub fn parsed(svg: &str) -> usvg::Tree {
    let (options, resolvers) = <(usvg::Options, usvg::Resolvers)>::default();
    usvg::Tree::from_str(svg, &options, &resolvers).unwrap()
}
