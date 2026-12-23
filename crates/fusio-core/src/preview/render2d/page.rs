//! The SVG page: the backdrop, and each cap in its place.

use std::collections::{HashMap, HashSet};
use std::fmt::Write as _;

use super::cap::{CapDrawing, SHADOW, mark};
use super::elements::OWN;
use super::scene::{Piece, Scene};
use super::stock::{Parts, Stock};
use crate::surface::legends::svg::{NAMESPACE, escaped};

/// A scene with the symbols that it needs. `parts` are those of its caps.
pub fn svg(scene: &Scene, stock: &Stock, parts: &[Parts]) -> String {
    let [width, height] = scene.size();
    let mut svg = format!(
        r#"<svg xmlns="{NAMESPACE}" xmlns:xlink="http://www.w3.org/1999/xlink" width="{width}mm" height="{height}mm" viewBox="0 0 {width} {height}">
<title>{}</title>
<defs>
"#,
        escaped(&scene.title)
    );
    let legends = define(&mut svg, stock, parts);
    // Writing to a string never fails.
    let _ = write!(
        svg,
        r#"</defs>
<rect width="{width}" height="{height}" fill="{}"/>
{}<g transform="translate({} {})">
"#,
        scene.backdrop,
        scene.under.replace(OWN, "b"),
        SHADOW.x,
        SHADOW.y
    );
    for (piece, parts) in scene.caps().zip(parts) {
        let (name, _) = &stock.shadows[parts.shadow];
        let _ = writeln!(
            svg,
            r##"<use xlink:href="#{name}" transform="{}"/>"##,
            piece.place
        );
    }
    svg.push_str("</g>\n");
    let mut parts = parts.iter();
    for group in &scene.groups {
        let _ = writeln!(svg, "<g><title>{}</title>", escaped(&group.title));
        for (piece, parts) in group.caps.iter().zip(&mut parts) {
            let legend = parts.legend.map(|legend| legends[&legend].as_str());
            put(&mut svg, piece, &stock.caps[parts.cap], legend);
        }
        svg.push_str("</g>\n");
    }
    svg + "</svg>\n"
}

/// Put a cap together from its symbols.
fn put(svg: &mut String, piece: &Piece, (name, cap): &(String, CapDrawing), legend: Option<&str>) {
    // Writing to a string never fails.
    let _ = write!(
        svg,
        r##"<g transform="{}"><title>{}</title><use xlink:href="#{name}"/>"##,
        piece.place,
        escaped(&piece.title),
    );
    if let Some(legend) = legend {
        let _ = write!(svg, r##"<use xlink:href="#{legend}"/>"##);
    }
    if !cap.clear.is_empty() {
        let _ = write!(svg, r##"<use xlink:href="#{name}-clear"/>"##);
    }
    if piece.marked {
        svg.push_str(&mark(&piece.cap));
    }
    svg.push_str("</g>\n");
}

/// Write the symbols that caps with these parts use, in the order that they are first used in, and
/// give the names of the legends. So a page is the same whatever else is in the stock.
fn define(svg: &mut String, stock: &Stock, parts: &[Parts]) -> HashMap<usize, String> {
    let used = |part: fn(&Parts) -> Option<usize>| -> Vec<usize> {
        let mut known = HashSet::new();
        let used = parts.iter().filter_map(part);
        used.filter(|&part| known.insert(part)).collect()
    };
    let mut symbols = 0;
    let mut symbol = |name: &str, elements: &str| {
        symbols += 1;
        let elements = elements.replace(OWN, &format!("s{symbols}-"));
        // Writing to a string never fails.
        let _ = writeln!(svg, r#"<g id="{name}">{elements}</g>"#);
    };
    for i in used(|parts| Some(parts.shadow)) {
        let (name, elements) = &stock.shadows[i];
        symbol(name, elements);
    }
    for i in used(|parts| Some(parts.cap)) {
        let (name, drawing) = &stock.caps[i];
        symbol(name, &drawing.body);
        if !drawing.clear.is_empty() {
            symbol(&format!("{name}-clear"), &drawing.clear);
        }
    }
    let mut legends = HashMap::new();
    for (n, i) in used(|parts| parts.legend).into_iter().enumerate() {
        let name = format!("legend-{n}");
        symbol(&name, &stock.legends[i]);
        legends.insert(i, name);
    }
    legends
}
