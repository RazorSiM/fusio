//! Colourways: named palette, style and backdrop overrides on top of the keyset's own.

use std::collections::HashSet;
use std::sync::Arc;

use super::names::{Names, did_you_mean, unknown};
use super::styles;
use super::{Loader, at};
use crate::kit::keyset::{Colourway, DEFAULT_COLOURWAY, KEYSET_FILE};
use crate::kit::kit::Style;
use crate::material::Finish;
use crate::schema::{self, ColourRef, Inks, ResolvedColour};
use crate::surface::InkChannel;
use crate::{JsonPath, files};

impl Loader<'_> {
    /// Validate and resolve every colourway in `keyset.json`.
    pub fn colourways(&mut self) -> Vec<Colourway> {
        if self.file.colourways.is_empty() {
            return Vec::new();
        }
        self.check_colourway_names();

        let lost_palette: HashSet<&str> = self.lost.names("palette").collect();
        let mut resolved = Vec::new();

        for (cw_name, cw) in self.file.colourways.iter() {
            let base = at(&["colourways", cw_name]);
            let referenced = referenced_colours(cw);

            for (col_name, _) in cw.palette.iter() {
                let path = base.key("palette").key(col_name);
                if col_name.is_empty() || col_name.starts_with('#') {
                    self.report(
                        KEYSET_FILE,
                        path,
                        "bad-colour-name",
                        format!(
                            "'{col_name}' cannot name a colour: a name is not empty and has no '#' first"
                        ),
                    );
                } else if !self.colours.contains(col_name)
                    && !referenced.contains(col_name)
                    && !self.lost.field("palette")
                {
                    let hint = did_you_mean(col_name, self.colours.names()).unwrap_or_else(|| {
                        ": it is not in the keyset's palette, nor in this colourway's styles or backdrop"
                            .to_owned()
                    });
                    let message = format!("nothing uses the colour '{col_name}'{hint}");
                    self.report(KEYSET_FILE, path, "unused-colour", message);
                }
            }

            let mut merged_palette = self.file.palette.clone();
            for (col_name, colour) in cw.palette.iter() {
                merged_palette.insert(col_name, colour.clone());
            }

            let mut cw_colours = Names::new("unknown-colour", "colour", self.lost.field("palette"));
            for (col_name, colour) in merged_palette.iter() {
                if lost_palette.contains(col_name) && !cw.palette.contains(col_name) {
                    cw_colours.add(col_name, None);
                } else {
                    let colour =
                        ResolvedColour::new(Some(col_name.to_owned()), colour.hex, colour.finish);
                    cw_colours.add(col_name, Some(colour));
                }
            }

            for (style_name, style_def) in cw.styles.iter() {
                if self.file.styles.contains(style_name) {
                    // Resolved below, in the keyset's order.
                    continue;
                }
                let style_path = base.key("styles").key(style_name);
                if !self.styles.contains(style_name) && !self.lost.field("styles") {
                    let message = unknown("style", style_name, self.styles.names());
                    self.report(KEYSET_FILE, style_path.clone(), "unknown-style", message);
                }
                // There is no such style, or the keyset's own has a problem. The colours that this
                // one names are checked all the same, so that all problems appear at once.
                self.resolve_style(style_name, style_def, &cw_colours, Some(&style_path));
            }

            let mut styles = Vec::with_capacity(self.file.styles.len());
            let mut processes = Vec::with_capacity(self.file.styles.len());
            for (style_name, base_style) in self.file.styles.iter() {
                let (style_def, report_at) = match cw.styles.get(style_name) {
                    Some(overridden) => (overridden, Some(base.key("styles").key(style_name))),
                    None => (base_style, None),
                };
                let style =
                    self.resolve_style(style_name, style_def, &cw_colours, report_at.as_ref());
                styles.push(style);
                processes.push(style_def.process.clone());
            }

            let backdrop = match &cw.backdrop {
                Some(colour) => {
                    self.resolve_colour(colour, &cw_colours, Some(base.key("backdrop")))
                }
                None => self.resolve_colour(&self.file.backdrop, &cw_colours, None),
            };

            resolved.push(Colourway {
                name: cw_name.to_owned(),
                palette: merged_palette,
                styles,
                processes,
                backdrop,
            });
        }

        resolved
    }

    /// Check that every colourway name is fit for a folder name, unique case-insensitively, and
    /// does not collide with `default`.
    fn check_colourway_names(&mut self) {
        let names: Vec<&str> = self.file.colourways.names().collect();
        for (index, name) in names.iter().enumerate() {
            let path = at(&["colourways", name]);
            if name.eq_ignore_ascii_case(DEFAULT_COLOURWAY) {
                let message = format!(
                    "'{name}' cannot name a colourway: '{DEFAULT_COLOURWAY}' is kept for the keyset's own palette"
                );
                self.report(KEYSET_FILE, path, "bad-name", message);
                continue;
            }
            let same = |other: &&&str| other.to_lowercase() == name.to_lowercase();
            let same = names[..index].iter().find(same);
            let same = same.map(|other| format!("it differs from '{other}' by case alone"));
            if let Some(why) = files::unfit(name).or(same) {
                let message =
                    format!("'{name}' cannot name a file, and pictures need it to: {why}");
                self.report(KEYSET_FILE, path, "bad-name", message);
            }
        }
    }

    fn resolve_style(
        &mut self,
        name: &str,
        style: &schema::Style,
        colours: &Names<ResolvedColour>,
        report_at: Option<&JsonPath>,
    ) -> Arc<Style> {
        let mut find = |field: &str, colour: &str| match report_at {
            Some(path) => colours
                .find(colour, KEYSET_FILE, path.key(field), &mut self.problems)
                .cloned(),
            None => colours.get(colour).cloned(),
        };
        let cap = find("cap", &style.cap).unwrap_or_else(styles::unknown_colour);
        let legend = find("legend", &style.legend).unwrap_or_else(styles::unknown_colour);
        let [sub, sub2] = [("sub", &style.sub), ("sub2", &style.sub2)].map(|(field, colour)| {
            colour.as_ref().map_or_else(
                || legend.clone(),
                |colour| find(field, colour).unwrap_or_else(styles::unknown_colour),
            )
        });
        let make_ink = |colour, channel| styles::ink(colour, style.process(channel));
        Arc::new(Style {
            name: name.to_owned(),
            cap,
            inks: Inks {
                legend: make_ink(legend, InkChannel::Legend),
                sub: make_ink(sub, InkChannel::Sub),
                sub2: make_ink(sub2, InkChannel::Sub2),
            },
        })
    }

    fn resolve_colour(
        &mut self,
        colour: &ColourRef,
        colours: &Names<ResolvedColour>,
        report_at: Option<JsonPath>,
    ) -> ResolvedColour {
        match colour {
            ColourRef::Hex(hex) => ResolvedColour::new(None, *hex, Finish::Solid),
            ColourRef::Name(name) => {
                let found = match report_at {
                    Some(path) => colours.find(name, KEYSET_FILE, path, &mut self.problems),
                    None => colours.get(name),
                };
                found.cloned().unwrap_or_else(styles::unknown_colour)
            }
        }
    }
}

/// Colour names referenced by a colourway's own styles or backdrop.
fn referenced_colours(cw: &schema::Colourway) -> HashSet<&str> {
    let mut names = HashSet::new();
    for (_, style) in cw.styles.iter() {
        names.insert(style.cap.as_str());
        names.insert(style.legend.as_str());
        if let Some(sub) = &style.sub {
            names.insert(sub.as_str());
        }
        if let Some(sub2) = &style.sub2 {
            names.insert(sub2.as_str());
        }
    }
    if let Some(ColourRef::Name(name)) = &cw.backdrop {
        names.insert(name.as_str());
    }
    names
}
