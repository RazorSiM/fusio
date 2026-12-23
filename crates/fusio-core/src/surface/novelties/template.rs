//! An SVG file to draw a novelty in.

use kurbo::{Rect, Size};

use super::read::GUIDE;
use crate::profile::params::Solid;
use crate::profile::spec::CapSpec;
use crate::surface::InkChannel;
use crate::surface::legends::svg::NAMESPACE;
use crate::surface::top::PrintedTop;

/// An SVG file whose page is a cap's printed top, 1:1 in mm: an empty layer for each ink over a
/// locked guide that shows the top. The guide never prints, so it can stay in the file. In the
/// middle of the printed top, where novelties hang by default, everything prints where it is drawn.
#[must_use]
pub fn template(cap: &CapSpec) -> String {
    let top = PrintedTop::of(cap);
    let (size, edge) = (top.size, top.edge());
    let Size { width, height } = size;
    let marks = marks(cap);
    let layers = InkChannel::ALL.iter().map(|ink| {
        format!(r#"  <g id="{ink}" inkscape:groupmode="layer" inkscape:label="{ink}"/>"#)
    });
    let layers = layers.collect::<Vec<_>>().join("\n");
    format!(
        r##"<?xml version="1.0" encoding="UTF-8"?>
<!-- A novelty for {cap} caps, 1:1 in mm. The page is the printed top, {width:.2} x {height:.2} mm, seen from
     above with the front at the bottom.

     Draw in the layers "legend", "sub" and "sub2", one for each ink; leave those you do not need
     empty. An ink is one flat colour: the one it is drawn in, or a palette colour if its layer has
     data-colour="name of the colour". Lines need fill="none". Turn text into outlines (in
     Inkscape: Path > Object to Path).

     The layer "{GUIDE}" never prints: the edge of the printed top (what is shaded is off it), its
     middle, and a homing bar or a window if the cap has one.

     Save it as novelties/NAME.svg next to the keyset file, and give a key "art": "NAME". -->
<svg xmlns="{NAMESPACE}"
     xmlns:inkscape="http://www.inkscape.org/namespaces/inkscape"
     xmlns:sodipodi="http://sodipodi.sourceforge.net/DTD/sodipodi-0.dtd"
     width="{width:.4}mm" height="{height:.4}mm" viewBox="0 0 {width:.4} {height:.4}">
  <sodipodi:namedview inkscape:document-units="mm" inkscape:current-layer="legend"/>
  <g id="{GUIDE}" inkscape:groupmode="layer" inkscape:label="{GUIDE}" sodipodi:insensitive="true"
     fill="none" stroke="#00A0E0" stroke-width="0.06">
    <path d="M0 0H{width:.4}V{height:.4}H0Z{edge}" fill="#00A0E0" fill-opacity="0.2" fill-rule="evenodd" stroke="none"/>
    <path d="{edge}"/>
    <path d="M{middle:.4} 0V{height:.4}M0 {centre:.4}H{width:.4}" stroke-dasharray="0.4 0.3"/>
{marks}  </g>
{layers}
</svg>
"##,
        middle = width / 2.0,
        centre = height / 2.0,
    )
}

/// What is on the top besides the legend: a homing bar or nub, and a window.
fn marks(cap: &CapSpec) -> String {
    let top = cap.top_rect();
    let mark = |area: Rect, radius: f64| {
        let (x, y) = (area.x0 - top.x0, top.y1 - area.y1);
        let (width, height) = (area.width(), area.height());
        format!(
            r#"    <rect x="{x:.4}" y="{y:.4}" width="{width:.4}" height="{height:.4}" rx="{radius:.4}"/>"#
        ) + "\n"
    };
    let homing = cap.homing_mark();
    let homing = homing.map(|bump| mark(bump, bump.height() / 2.0));
    let window = cap.window().then(|| {
        let window = &cap.profile().profile().window;
        let resolved = cap.resolve();
        let middle = match resolved.printed() {
            Solid::Cap(cap) => cap.dish.frame.centre.x,
            _ => 0.0,
        };
        let slot = Rect::new(
            middle - window.half,
            top.y0,
            middle + window.half,
            window.back,
        );
        mark(slot, 0.0)
    });
    homing.into_iter().chain(window).collect()
}
