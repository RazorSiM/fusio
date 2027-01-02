//! What takes more than one edit, or needs to know what is there: adding things, typing, and showing
//! what a problem is about.

use std::collections::{BTreeMap, BTreeSet};

use fusio_core::Diagnostic;
use fusio_core::colour::HexColour;
use fusio_core::kit::iso::{IsoBundle, IsoLocale, iso_seat};
use fusio_core::kit::keyset::DEFAULT_COLOURWAY;
use fusio_core::kit::kit::Style as Shown;
use fusio_core::kit::templates::KitPreset;
use fusio_core::profile::{CapShape, SculptRow};
use fusio_core::schema::{ColourRef, KeyEntry, KeyPrints, LegendOptions, PaletteColour, Style};
use fusio_core::surface::legends::standard::{self, KeySpec, script_sample};
use fusio_studio::compiled::{MissingCap, key_for};
use fusio_studio::edit::{Edit, KeyChange, KeyRef, free_name};
use fusio_studio::kitting::{self, KeyGroup};
use fusio_studio::spatial::{self, KeyAt, free_place};
use fusio_studio::typography::{
    font_for_text, has_small, own_forms, split_graphemes, takes_form, with_forms,
};

use crate::app::{
    ADD_CAP_INPUT_ID, AddCapPopover, ColourTarget, ContextMenu, CustomPrintMode, INLINE_TYPE_ID,
    InlineType, PrintChoice, SameKind, Studio,
};
use crate::canvas::camera::Camera;
use crate::hsv::Hsv;
use crate::panel::Panel;
use crate::render::Subject;
use crate::typing::{Field, Typing};

impl Studio {
    // ------------------------------------------------------------------------------- typing

    /// Take in what a field says now, and show it if it can be.
    pub fn type_in(&mut self, field: Field, text: String) {
        self.typed();
        let goes_on = self.typing.take().filter(|typing| typing.field == field);
        let forms = goes_on.map_or_else(|| own_forms(self.project.now()), |typing| typing.forms);
        let edit = self.typed_edit(field, &text);
        let before = self.project.history().before();
        let edit = edit.map(|edit| with_forms(edit, before, &forms));
        let mut is_good = edit.is_some();
        if let Some(edit) = edit.filter(|_| field.is_live()) {
            is_good = self.edited(true, |_| edit);
            self.catch_up();
        }
        if field == Field::ColourHex {
            self.follow_panel();
        }
        self.typing = Some(Typing {
            field,
            text,
            is_good,
            forms,
        });
    }

    /// Go on with what was typed, wherever somebody goes from there. If it was a name that something
    /// has now, the change that gave it.
    pub fn finish_typing(&mut self) -> Option<Edit> {
        let typing = self.typing.take()?;
        if typing.field.is_live() {
            self.keep_going_on();
            return None;
        }
        let edit = self.typed_edit(typing.field, &typing.text)?;
        // The panel goes by the name.
        let new = typing.text.trim().to_owned();
        let before = self.panel.clone();
        if matches!(typing.field, Field::ColourName | Field::StyleName)
            && let Some(Panel::Colour { name, .. } | Panel::Style { name }) = &mut self.panel
        {
            *name = new;
        }
        let renaming = edit.clone();
        if !self.edited(false, |_| edit) {
            self.panel = before;
            return None;
        }
        if let Edit::RenameCamera { new, .. } = &renaming {
            self.render.chosen = Some(Subject::Camera(new.clone()));
        }
        Some(renaming)
    }

    // ------------------------------------------------------------------------------- panels

    /// Keep the panel right after a change: close it if what it is about is gone.
    pub fn follow_panel(&mut self) {
        self.reconcile_iso();
        let mut panel = self.panel.take();
        let Some(seen) = self.seen() else {
            self.panel = panel;
            return;
        };
        let stays = match &mut panel {
            Some(Panel::Colour { name, hsv }) => {
                let own = seen.colour(name);
                own.map(|own| *hsv = hsv.of(own.hex)).is_some()
            }
            Some(Panel::Style { name }) => seen.style(name).is_some(),
            _ => true,
        };
        self.panel = panel;
        if !stays {
            self.panel = None;
        }
    }

    /// Prune stale custom locale paths, destination kits, full-mode state, and editor paths from
    /// the ISO builder whenever the project draft changes (e.g. undo, kit deletion, disk reload).
    fn reconcile_iso(&mut self) {
        let draft = self.project.now();
        self.iso
            .custom_paths
            .retain(|path| draft.locales.contains_key(path));
        if self.iso.full && self.iso.total_selected() != 1 {
            self.iso.full = false;
        }
        if let Some(editor) = &mut self.iso.custom_editor
            && let Some(path) = &editor.editing_path
            && !draft.locales.contains_key(path)
        {
            editor.editing_path = None;
        }
        self.kit_builder.prune(&self.keyset, draft);
    }

    /// Give the colour whose editor is open another one, for now.
    pub fn pick(&mut self, picked: Hsv) {
        let Some(Panel::Colour { name, hsv }) = &mut self.panel else {
            return;
        };
        *hsv = picked;
        let name = name.clone();
        let own = self.seen().and_then(|seen| seen.colour(&name)).cloned();
        if let Some(own) = own {
            let hex = picked.hex();
            let colour = PaletteColour { hex, ..own };
            self.edit(true, |_| Edit::SetColour { name, colour });
        }
    }

    pub fn add_colour(&mut self) {
        let hex = HexColour::new(0x8c, 0x8c, 0x92);
        let name = free_name("New colour", " ", self.keyset.palette.names());
        let colour = PaletteColour::from(hex);
        let hsv = hex.into();
        let is_added = self.edited(false, |_| Edit::SetColour {
            name: name.clone(),
            colour,
        });
        if is_added {
            self.panel = Some(Panel::Colour { name, hsv });
        }
    }

    pub fn add_style(&mut self) {
        let Some(keyset) = self.project.now().keyset.as_deref() else {
            return;
        };
        let name = free_name("new-style", "-", keyset.styles.names());
        let mut colours: Vec<_> = keyset.palette.names().take(2).map(str::to_owned).collect();
        let legend = (colours.len() > 1).then(|| colours.remove(1));
        let cap = colours.pop();
        let Some(cap) = cap else {
            self.refused = Some("a style needs a colour, and there is none yet".to_owned());
            return;
        };
        let style = Style {
            legend: legend.unwrap_or_else(|| cap.clone()),
            cap,
            sub: None,
            sub2: None,
            process: BTreeMap::new(),
        };
        let selected = self.selected_keys();
        let edit = if selected.is_empty() {
            Edit::SetStyle {
                name: name.clone(),
                style,
            }
        } else if self.colourway == DEFAULT_COLOURWAY {
            Edit::Several(vec![
                Edit::SetStyle {
                    name: name.clone(),
                    style,
                },
                Edit::ChangeKeys {
                    keys: selected,
                    change: KeyChange {
                        style: Some(name.clone()),
                        ..KeyChange::default()
                    },
                },
            ])
        } else {
            self.add_style_in_colourway_edit(keyset, &name, &style)
        };
        let is_added = self.edited(false, |_| edit);
        if is_added {
            self.panel = Some(Panel::Style { name });
        }
    }

    /// In a non-default colourway, split selected keys by original style so `default` and other
    /// colourways keep each cap's existing style appearance untouched.
    fn add_style_in_colourway_edit(
        &self,
        keyset: &fusio_core::schema::KeysetFile,
        name: &str,
        style: &Style,
    ) -> Edit {
        let mut by_style: BTreeMap<String, Vec<KeyRef>> = BTreeMap::new();
        for &at in &self.selected {
            let old_name = self.key(at).1.style.name.clone();
            by_style
                .entry(old_name)
                .or_default()
                .push(at.in_file(&self.keyset));
        }
        let mut taken: Vec<String> = keyset.styles.names().map(str::to_owned).collect();
        let mut edits: Vec<Edit> = Vec::new();
        for (idx, (old_name, keys)) in by_style.into_iter().enumerate() {
            let group_name = if idx == 0 {
                taken.push(name.to_owned());
                name.to_owned()
            } else {
                let g = free_name(name, "-", taken.iter().map(String::as_str));
                taken.push(g.clone());
                g
            };
            let default_base = keyset
                .styles
                .get(&old_name)
                .cloned()
                .unwrap_or_else(|| style.clone());
            edits.push(Edit::InColourway {
                name: DEFAULT_COLOURWAY.to_owned(),
                edit: Box::new(Edit::SetStyle {
                    name: group_name.clone(),
                    style: default_base,
                }),
            });
            for (cw_name, cw) in keyset.colourways.iter() {
                if cw_name != self.colourway
                    && let Some(cw_old) = cw.styles.get(&old_name)
                {
                    edits.push(Edit::InColourway {
                        name: cw_name.to_owned(),
                        edit: Box::new(Edit::SetStyle {
                            name: group_name.clone(),
                            style: cw_old.clone(),
                        }),
                    });
                }
            }
            edits.push(Edit::InColourway {
                name: self.colourway.clone(),
                edit: Box::new(Edit::SetStyle {
                    name: group_name.clone(),
                    style: style.clone(),
                }),
            });
            edits.push(Edit::ChangeKeys {
                keys,
                change: KeyChange {
                    style: Some(group_name),
                    ..KeyChange::default()
                },
            });
        }
        Edit::Several(edits)
    }

    /// Apply an existing style directly to all selected caps in one Undo step. When editing a
    /// non-default colourway, splits per-group styles cleanly so `default` and other colourways
    /// stay visually unchanged.
    pub fn apply_style_to_selection(&mut self, style_name: &str) {
        if self.selected.is_empty() {
            return;
        }
        self.hover_style = None;
        if self.colourway == DEFAULT_COLOURWAY {
            let keys = self.selected_keys();
            self.edit(false, |_| Edit::ChangeKeys {
                keys,
                change: KeyChange {
                    style: Some(style_name.to_owned()),
                    ..KeyChange::default()
                },
            });
            return;
        }
        let Some(desired) = self.seen().and_then(|s| s.style(style_name)).cloned() else {
            return;
        };
        self.apply_desired_style_to_selection(style_name, |_| desired.clone());
    }

    /// Apply a palette colour to the cap plastic or legend ink of all selected caps in one Undo
    /// step: reuses a matching style when one exists, synthesizes one otherwise (preserving
    /// `default` when editing a non-default colourway), and prunes styles left unused.
    pub fn apply_colour_to_selection(&mut self, colour_name: &str) {
        if self.selected.is_empty() {
            return;
        }
        if self.seen().and_then(|s| s.colour(colour_name)).is_none() {
            return;
        }
        let target = self.colour_target;
        self.apply_desired_style_to_selection(colour_name, |old| {
            let mut desired = old.clone();
            match target {
                ColourTarget::Caps => colour_name.clone_into(&mut desired.cap),
                ColourTarget::Letters => colour_name.clone_into(&mut desired.legend),
            }
            desired
        });
    }

    #[expect(
        clippy::too_many_lines,
        reason = "coordinates style lookup, colourway isolation and orphan pruning in one undo step"
    )]
    fn apply_desired_style_to_selection(
        &mut self,
        suffix_hint: &str,
        make_desired: impl Fn(&Style) -> Style,
    ) {
        let Some(keyset_file) = self.project.now().keyset.as_deref() else {
            return;
        };
        let Some(seen) = self.seen() else {
            return;
        };
        let mut by_style: BTreeMap<String, Vec<KeyRef>> = BTreeMap::new();
        for &at in &self.selected {
            let style_name = self.key(at).1.style.name.clone();
            by_style
                .entry(style_name)
                .or_default()
                .push(at.in_file(&self.keyset));
        }

        let mut known_styles: Vec<(String, Style)> = seen
            .styles()
            .map(|(n, s)| (n.to_owned(), s.clone()))
            .collect();
        let mut used_names: BTreeSet<String> =
            keyset_file.styles.names().map(str::to_owned).collect();
        let slug: String = suffix_hint
            .to_lowercase()
            .chars()
            .map(|c| if c.is_ascii_alphanumeric() { c } else { '-' })
            .collect();
        let slug = slug.trim_matches('-');

        let mut edits: Vec<Edit> = Vec::new();
        let mut touched_old_styles: BTreeSet<String> = BTreeSet::new();
        let mut selected_set: BTreeSet<KeyRef> = BTreeSet::new();

        for (old_name, keys) in by_style {
            let Some(old_style) = seen.style(&old_name).cloned() else {
                continue;
            };
            let desired = make_desired(&old_style);
            if desired == old_style {
                continue;
            }
            touched_old_styles.insert(old_name.clone());
            for k in &keys {
                selected_set.insert(k.clone());
            }

            let reusable = known_styles.iter().find(|(name, s)| {
                if *s != desired {
                    return false;
                }
                if self.colourway == DEFAULT_COLOURWAY {
                    return true;
                }
                // In a non-default colourway, only reuse another style if it looks identical to
                // `old_name` in `default` and every other colourway so other colourways never drift.
                let same_default =
                    keyset_file.styles.get(name) == keyset_file.styles.get(&old_name);
                let same_others = keyset_file.colourways.iter().all(|(cw_name, _)| {
                    if cw_name == self.colourway {
                        return true;
                    }
                    let cw_seen = fusio_studio::colourways::Seen::of(keyset_file, cw_name);
                    cw_seen.and_then(|s| s.style(name)) == cw_seen.and_then(|s| s.style(&old_name))
                });
                same_default && same_others
            });
            let target_name = if let Some((existing, _)) = reusable {
                existing.clone()
            } else {
                let base = if slug.is_empty() {
                    old_name.clone()
                } else {
                    format!("{old_name}-{slug}")
                };
                let new_name = free_name(&base, "-", used_names.iter().map(String::as_str));
                used_names.insert(new_name.clone());
                known_styles.push((new_name.clone(), desired.clone()));
                if self.colourway == DEFAULT_COLOURWAY {
                    edits.push(Edit::SetStyle {
                        name: new_name.clone(),
                        style: desired,
                    });
                } else {
                    // Keep `default` (and other colourways) visually unchanged by seeding the
                    // split style in `default` with the old default style, then overriding only
                    // the active colourway.
                    let default_base = keyset_file
                        .styles
                        .get(&old_name)
                        .cloned()
                        .unwrap_or_else(|| desired.clone());
                    edits.push(Edit::InColourway {
                        name: DEFAULT_COLOURWAY.to_owned(),
                        edit: Box::new(Edit::SetStyle {
                            name: new_name.clone(),
                            style: default_base,
                        }),
                    });
                    for (cw_name, cw) in keyset_file.colourways.iter() {
                        if cw_name != self.colourway
                            && let Some(cw_old) = cw.styles.get(&old_name)
                        {
                            edits.push(Edit::InColourway {
                                name: cw_name.to_owned(),
                                edit: Box::new(Edit::SetStyle {
                                    name: new_name.clone(),
                                    style: cw_old.clone(),
                                }),
                            });
                        }
                    }
                    edits.push(Edit::InColourway {
                        name: self.colourway.clone(),
                        edit: Box::new(Edit::SetStyle {
                            name: new_name.clone(),
                            style: desired,
                        }),
                    });
                }
                new_name
            };

            edits.push(Edit::ChangeKeys {
                keys,
                change: KeyChange {
                    style: Some(target_name),
                    ..KeyChange::default()
                },
            });
        }

        if !edits.is_empty() {
            self.append_pruned_styles(keyset_file, &touched_old_styles, &selected_set, &mut edits);
        }
        if edits.is_empty() {
            return;
        }
        self.hover_colour = None;
        self.hover_style = None;
        let combined = if edits.len() == 1 {
            edits.remove(0)
        } else {
            Edit::Several(edits)
        };
        self.edit(false, |_| combined);
    }

    fn append_pruned_styles(
        &self,
        keyset_file: &fusio_core::schema::KeysetFile,
        touched_old_styles: &BTreeSet<String>,
        selected_set: &BTreeSet<KeyRef>,
        edits: &mut Vec<Edit>,
    ) {
        let mut remaining_counts: BTreeMap<String, usize> = BTreeMap::new();
        for (at, _, key) in spatial::keys(&self.keyset) {
            let kref = at.in_file(&self.keyset);
            if !selected_set.contains(&kref) {
                *remaining_counts.entry(key.style.name.clone()).or_default() += 1;
            }
        }
        for old in touched_old_styles {
            let still_used_by_keys = remaining_counts.get(old).copied().unwrap_or(0) > 0;
            let still_used_by_fill = keyset_file
                .placements
                .iter()
                .any(|(_, p)| p.fill.as_deref() == Some(old.as_str()));
            if !still_used_by_keys && !still_used_by_fill {
                edits.push(Edit::DeleteStyle(old.clone()));
            }
        }
    }

    /// Select all keys in the active kit belonging to `group` (Shift-click adds to selection).
    pub fn select_group(&mut self, group: KeyGroup) {
        let Some(kit) = self.kit() else {
            return;
        };
        let kit_idx = self.kit;
        let mut group_keys: Vec<KeyAt> = kit
            .keys
            .iter()
            .enumerate()
            .filter(|(_, key)| kitting::classify_key(&key.legend, key.cap.shape()) == group)
            .map(|(key, _)| KeyAt { kit: kit_idx, key })
            .collect();
        if self.modifiers.shift() {
            group_keys.extend(self.selected.iter().copied());
        }
        self.select_keys(group_keys);
    }

    /// Move selection to the nearest cap in direction `(dx, dy)` in Select mode.
    pub fn step_selection(&mut self, by: [f64; 2]) {
        let Some(&current) = self.selected.first() else {
            let first = self.keys_on_sheet().next().map(|(at, _, _)| at);
            if let Some(first) = first {
                self.select_keys(vec![first]);
            }
            return;
        };
        if !spatial::has(&self.keyset, current) {
            return;
        }
        let (cur_kit, cur_key) = self.key(current);
        let origin = spatial::rect(cur_kit, cur_key).center();
        let len = by[0].hypot(by[1]);
        if len <= 1e-6 {
            return;
        }
        let dir = [by[0] / len, by[1] / len];
        let best = self
            .keys_on_sheet()
            .filter(|(at, _, _)| *at != current)
            .filter_map(|(at, kit, key)| {
                let c = spatial::rect(kit, key).center();
                let dx = c.x - origin.x;
                let dy = c.y - origin.y;
                let along = dx * dir[0] + dy * dir[1];
                if along <= 0.15 {
                    return None;
                }
                let perp = (dx * -dir[1] + dy * dir[0]).abs();
                // Strongly prefer keys aligned in the same row/column before distant diagonals.
                let score = along + perp * 2.5;
                Some((score, at))
            })
            .min_by(|a, b| a.0.total_cmp(&b.0))
            .map(|(_, at)| at);
        if let Some(next) = best {
            self.select_keys(vec![next]);
        }
    }

    /// Set the active placement's case colour directly in `keyset.json` without copying built-in
    /// layouts.
    pub fn set_placement_case(&mut self, case: Option<ColourRef>) {
        let Some(placement) = self.keyset.placements.get(self.placement) else {
            return;
        };
        let name = placement.name.clone();
        let Some(own) = self
            .project
            .now()
            .keyset
            .as_deref()
            .and_then(|ks| ks.placements.get(&name))
            .cloned()
        else {
            return;
        };
        if own.case == case {
            return;
        }
        let mut updated = own;
        updated.case = case;
        self.edit(false, |_| Edit::SetPlacement {
            name,
            placement: updated,
        });
    }

    // ------------------------------------------------------------------------------- prints

    /// Selected keys sorted in reading order (kit, row y, then column x).
    pub fn selected_in_reading_order(&self) -> Vec<KeyAt> {
        let mut keys = self.selected.clone();
        keys.sort_by(|&a, &b| {
            let (ka, key_a) = self.key(a);
            let (kb, key_b) = self.key(b);
            a.kit
                .cmp(&b.kit)
                .then_with(|| key_a.rect.y0.total_cmp(&key_b.rect.y0))
                .then_with(|| key_a.rect.x0.total_cmp(&key_b.rect.x0))
                .then_with(|| ka.id.cmp(&kb.id))
        });
        keys
    }

    /// Resolve a single unambiguous per-key script override across `keys` if they all belong to
    /// one kit and agree on `(script, script_only, small_kana)`.
    pub(crate) fn promotable_script_override(
        &self,
        keys: &[KeyAt],
    ) -> Option<(
        String,
        Option<fusio_core::surface::legends::Script>,
        bool,
        bool,
    )> {
        let first = *keys.first()?;
        let kit_id = &self.keyset.kits.get(first.kit)?.id;
        if keys.iter().any(|at| at.kit != first.kit) {
            return None;
        }
        let mut resolved: Option<(Option<fusio_core::surface::legends::Script>, bool, bool)> = None;
        for &at in keys {
            let Some(prints) = self
                .entry(at)
                .and_then(|e| e.prints.as_ref())
                .filter(|p| !p.blank && p.text.is_none())
            else {
                continue;
            };
            let current = (
                prints.script,
                prints.script_only && prints.script.is_some(),
                prints.small_kana && prints.script.is_some_and(has_small),
            );
            if let Some(prev) = resolved {
                if prev != current {
                    return None;
                }
            } else {
                resolved = Some(current);
            }
        }
        let (script, script_only, small_kana) = resolved?;
        Some((kit_id.clone(), script, script_only, small_kana))
    }

    /// Apply a choice from the Inspector `Prints` block or inline typing presets in 1 Undo step.
    #[expect(
        clippy::too_many_lines,
        reason = "handles all print tile choices cleanly in one dispatch"
    )]
    pub fn set_selected_prints(&mut self, choice: PrintChoice) {
        if self.selected.is_empty() {
            return;
        }
        let Some(keyset_file) = self.project.now().keyset.as_deref() else {
            return;
        };
        let mut edits: Vec<Edit> = Vec::new();
        match choice {
            PrintChoice::Latin => {
                for &at in &self.selected {
                    let kit_has_script = self.key(at).0.options.script.is_some();
                    let prints = if kit_has_script {
                        Some(KeyPrints::default())
                    } else {
                        None
                    };
                    edits.push(Edit::ChangeKeys {
                        keys: vec![at.in_file(&self.keyset)],
                        change: KeyChange {
                            prints: Some(prints),
                            art: Some(None),
                            ..KeyChange::default()
                        },
                    });
                }
                self.custom_print.open = false;
            }
            PrintChoice::Script(script) => {
                for &at in &self.selected {
                    let kit_opts = &self.key(at).0.options;
                    let existing = self.entry(at).and_then(|e| e.prints.as_ref());
                    let script_only = existing.map_or(kit_opts.script_only, |p| p.script_only);
                    let small_kana =
                        has_small(script) && existing.map_or(kit_opts.small_kana, |p| p.small_kana);
                    let prints = if kit_opts.script == Some(script)
                        && kit_opts.script_only == script_only
                        && kit_opts.small_kana == small_kana
                    {
                        None
                    } else {
                        Some(KeyPrints {
                            script: Some(script),
                            script_only,
                            small_kana,
                            ..KeyPrints::default()
                        })
                    };
                    edits.push(Edit::ChangeKeys {
                        keys: vec![at.in_file(&self.keyset)],
                        change: KeyChange {
                            prints: Some(prints),
                            art: Some(None),
                            ..KeyChange::default()
                        },
                    });
                }
                self.custom_print.open = false;
            }
            PrintChoice::ScriptOnly(only) => {
                for &at in &self.selected {
                    let kit_opts = &self.key(at).0.options;
                    let existing = self.entry(at).and_then(|e| e.prints.as_ref());
                    let script = existing.map_or(kit_opts.script, |p| p.script);
                    let Some(script) = script else {
                        continue;
                    };
                    let small_kana =
                        has_small(script) && existing.map_or(kit_opts.small_kana, |p| p.small_kana);
                    let prints = if kit_opts.script == Some(script)
                        && kit_opts.script_only == only
                        && kit_opts.small_kana == small_kana
                    {
                        None
                    } else {
                        Some(KeyPrints {
                            script: Some(script),
                            script_only: only,
                            small_kana,
                            ..KeyPrints::default()
                        })
                    };
                    edits.push(Edit::ChangeKeys {
                        keys: vec![at.in_file(&self.keyset)],
                        change: KeyChange {
                            prints: Some(prints),
                            ..KeyChange::default()
                        },
                    });
                }
            }
            PrintChoice::SmallKana(small) => {
                for &at in &self.selected {
                    let kit_opts = &self.key(at).0.options;
                    let existing = self.entry(at).and_then(|e| e.prints.as_ref());
                    let script = existing.map_or(kit_opts.script, |p| p.script);
                    let Some(script) = script.filter(|s| has_small(*s)) else {
                        continue;
                    };
                    let script_only = existing.map_or(kit_opts.script_only, |p| p.script_only);
                    let prints = if kit_opts.script == Some(script)
                        && kit_opts.script_only == script_only
                        && kit_opts.small_kana == small
                    {
                        None
                    } else {
                        Some(KeyPrints {
                            script: Some(script),
                            script_only,
                            small_kana: small,
                            ..KeyPrints::default()
                        })
                    };
                    edits.push(Edit::ChangeKeys {
                        keys: vec![at.in_file(&self.keyset)],
                        change: KeyChange {
                            prints: Some(prints),
                            ..KeyChange::default()
                        },
                    });
                }
            }
            PrintChoice::Modifier(form) => {
                let able: Vec<KeyRef> = self
                    .selected
                    .iter()
                    .filter_map(|&at| {
                        let entry = self.entry(at)?;
                        // Clear custom text/art if previously set on a modifier that takes a form.
                        let mut probe = entry.clone();
                        probe.art = None;
                        probe.prints = None;
                        takes_form(keyset_file, &probe).then(|| at.in_file(&self.keyset))
                    })
                    .collect();
                if !able.is_empty() {
                    edits.push(Edit::ChangeKeys {
                        keys: able,
                        change: KeyChange {
                            form: Some(Some(form)),
                            prints: Some(None),
                            art: Some(None),
                            ..KeyChange::default()
                        },
                    });
                    self.custom_print.open = false;
                }
            }
            PrintChoice::Blank => {
                edits.push(Edit::ChangeKeys {
                    keys: self.selected_keys(),
                    change: KeyChange {
                        prints: Some(Some(KeyPrints {
                            blank: true,
                            ..KeyPrints::default()
                        })),
                        art: Some(None),
                        form: Some(None),
                        ..KeyChange::default()
                    },
                });
                self.custom_print.open = false;
            }
            PrintChoice::ResetToKit => {
                edits.push(Edit::ChangeKeys {
                    keys: self.selected_keys(),
                    change: KeyChange {
                        prints: Some(None),
                        form: Some(None),
                        art: Some(None),
                        ..KeyChange::default()
                    },
                });
                self.custom_print.open = false;
            }
            PrintChoice::ApplyToWholeKit => {
                let Some((kit_id, script, script_only, small_kana)) =
                    self.promotable_script_override(&self.selected)
                else {
                    return;
                };
                let Some(kit) = self.keyset.kits.iter().find(|k| k.id == kit_id) else {
                    return;
                };
                let options = LegendOptions {
                    script,
                    script_only,
                    small_kana,
                    ..kit.options.clone()
                };
                edits.push(Edit::SetKitLegends {
                    id: kit_id.clone(),
                    options,
                });
                // Clear per-key script overrides in this kit so all keys follow the new kit default.
                if let Some(kit_file) = self.project.now().kits.get(&kit_id) {
                    let to_clear: Vec<KeyRef> = kit_file
                        .keys
                        .iter()
                        .enumerate()
                        .filter(|(_, k)| {
                            k.prints
                                .as_ref()
                                .is_some_and(|p| !p.blank && p.text.is_none())
                        })
                        .map(|(idx, _)| KeyRef {
                            kit: kit_id.clone(),
                            key: idx,
                        })
                        .collect();
                    if !to_clear.is_empty() {
                        edits.push(Edit::ChangeKeys {
                            keys: to_clear,
                            change: KeyChange {
                                prints: Some(None),
                                ..KeyChange::default()
                            },
                        });
                    }
                }
            }
        }
        if edits.is_empty() {
            return;
        }
        let edit = if edits.len() == 1 {
            edits.remove(0)
        } else {
            Edit::Several(edits)
        };
        self.edit(false, |_| edit);
    }

    fn resolve_text_font(&self, text: &str) -> Result<Option<String>, String> {
        let project_faces: Vec<&str> = self
            .project
            .now()
            .keyset
            .as_deref()
            .map(|ks| ks.fonts.faces.names().collect())
            .unwrap_or_default();
        font_for_text(&self.keyset.context, &project_faces, text).map_err(|err| match err {
            fusio_studio::typography::FontLookupError::Empty => {
                "Enter at least one visible character.".to_owned()
            }
            fusio_studio::typography::FontLookupError::MissingGlyphs(missing) => {
                let preview: String = missing.into_iter().take(4).collect();
                format!("No bundled or project font has '{preview}' — add a font in Legends & Art")
            }
            fusio_studio::typography::FontLookupError::NoSingleFont(chars) => {
                let preview: String = chars.into_iter().take(4).collect();
                format!(
                    "No single font has all of '{preview}' together — split across caps or add a font in Legends & Art"
                )
            }
        })
    }

    /// Live-apply custom text from the Inspector `Your own` box (1 cap or 1-grapheme-per-cap
    /// across multiple selected caps in reading order) as a single Undo step.
    #[expect(
        clippy::too_many_lines,
        reason = "handles single-cap, same-on-all, and one-grapheme-per-cap live edits together"
    )]
    pub fn apply_custom_print_text(&mut self, text: &str) {
        text.clone_into(&mut self.custom_print.text);
        self.custom_print.warning = None;
        if self.selected.is_empty() {
            return;
        }
        let ordered = self.selected_in_reading_order();
        let baseline_for = |kref: &KeyRef| {
            self.custom_print
                .baseline
                .iter()
                .find(|(k, _)| k == kref)
                .and_then(|(_, p)| p.clone())
        };
        let mut edits: Vec<Edit> = Vec::new();
        let mut first_warning: Option<String> = None;

        if ordered.len() == 1 || self.custom_print.mode == CustomPrintMode::SameOnAll {
            if text.is_empty() {
                for &at in &ordered {
                    let kref = at.in_file(&self.keyset);
                    let orig = baseline_for(&kref);
                    let next = if orig.as_ref().is_some_and(|p| p.text.is_some()) {
                        None
                    } else {
                        orig
                    };
                    edits.push(Edit::ChangeKeys {
                        keys: vec![kref],
                        change: KeyChange {
                            prints: Some(next),
                            ..KeyChange::default()
                        },
                    });
                }
            } else if text.trim().is_empty() {
                first_warning = Some("Enter at least one visible character.".to_owned());
            } else {
                let trimmed = text.trim().to_owned();
                match self.resolve_text_font(&trimmed) {
                    Ok(family) => {
                        edits.push(Edit::ChangeKeys {
                            keys: ordered.iter().map(|at| at.in_file(&self.keyset)).collect(),
                            change: KeyChange {
                                prints: Some(Some(KeyPrints {
                                    text: Some(trimmed),
                                    family,
                                    ..KeyPrints::default()
                                })),
                                art: Some(None),
                                form: Some(None),
                                ..KeyChange::default()
                            },
                        });
                    }
                    Err(warn) => first_warning = Some(warn),
                }
            }
        } else if !text.is_empty() && text.trim().is_empty() {
            first_warning = Some("Enter at least one visible character.".to_owned());
        } else {
            let graphemes = split_graphemes(text);
            for (idx, &at) in ordered.iter().enumerate() {
                let kref = at.in_file(&self.keyset);
                if let Some(g) = graphemes.get(idx) {
                    match self.resolve_text_font(g) {
                        Ok(family) => {
                            edits.push(Edit::ChangeKeys {
                                keys: vec![kref],
                                change: KeyChange {
                                    prints: Some(Some(KeyPrints {
                                        text: Some(g.clone()),
                                        family,
                                        ..KeyPrints::default()
                                    })),
                                    art: Some(None),
                                    form: Some(None),
                                    ..KeyChange::default()
                                },
                            });
                        }
                        Err(warn) => {
                            if first_warning.is_none() {
                                first_warning = Some(warn);
                            }
                        }
                    }
                } else {
                    // Clear committed custom text on trailing caps when backspacing/clearing.
                    let orig = baseline_for(&kref);
                    let next = if orig.as_ref().is_some_and(|p| p.text.is_some()) {
                        None
                    } else {
                        orig
                    };
                    edits.push(Edit::ChangeKeys {
                        keys: vec![kref],
                        change: KeyChange {
                            prints: Some(next),
                            ..KeyChange::default()
                        },
                    });
                }
            }
        }

        self.custom_print.warning = first_warning;
        if edits.is_empty() {
            return;
        }
        let edit = if edits.len() == 1 {
            edits.remove(0)
        } else {
            Edit::Several(edits)
        };
        if self.edited(true, |_| edit) {
            self.typed();
            self.catch_up();
        }
    }

    /// Open inline typing popover anchored under a double-clicked cap.
    pub fn start_inline_type(&mut self, key: KeyAt) {
        if !spatial::has(&self.keyset, key) {
            return;
        }
        self.select_keys(vec![key]);
        let initial = self
            .entry(key)
            .and_then(|e| e.prints.as_ref()?.text.clone())
            .unwrap_or_default();
        let warning = (!initial.is_empty())
            .then(|| self.resolve_text_font(&initial).err())
            .flatten();
        self.inline_type = Some(InlineType {
            key,
            text: initial,
            warning,
        });
        self.pending_focus = Some(INLINE_TYPE_ID);
    }

    pub fn inline_type_changed(&mut self, text: String) {
        let warning = (!text.trim().is_empty())
            .then(|| self.resolve_text_font(text.trim()).err())
            .flatten();
        if let Some(inline) = &mut self.inline_type {
            inline.text = text;
            inline.warning = warning;
        }
    }

    /// Commit inline typing text onto `inline.key` in 1 Undo step (`advance: true` jumps to the
    /// next cap on the sheet in reading order).
    pub fn commit_inline_type(&mut self, advance: bool) {
        let Some(inline) = self.inline_type.take() else {
            return;
        };
        if !spatial::has(&self.keyset, inline.key) {
            return;
        }
        let trimmed = inline.text.trim();
        if !trimmed.is_empty() {
            match self.resolve_text_font(trimmed) {
                Ok(family) => {
                    let kref = inline.key.in_file(&self.keyset);
                    self.edit(false, |_| Edit::ChangeKeys {
                        keys: vec![kref],
                        change: KeyChange {
                            prints: Some(Some(KeyPrints {
                                text: Some(trimmed.to_owned()),
                                family,
                                ..KeyPrints::default()
                            })),
                            art: Some(None),
                            form: Some(None),
                            ..KeyChange::default()
                        },
                    });
                }
                Err(warn) => {
                    // Keep popover open with the missing-glyph warning so the user sees why.
                    self.inline_type = Some(InlineType {
                        warning: Some(warn),
                        ..inline
                    });
                    return;
                }
            }
        } else if self
            .entry(inline.key)
            .and_then(|e| e.prints.as_ref())
            .is_some_and(|p| p.text.is_some())
        {
            let kref = inline.key.in_file(&self.keyset);
            self.edit(false, |_| Edit::ChangeKeys {
                keys: vec![kref],
                change: KeyChange {
                    prints: Some(None),
                    ..KeyChange::default()
                },
            });
        }
        if advance && let Some(next) = self.next_cap_in_reading_order(inline.key) {
            self.start_inline_type(next);
        } else if self.selected == [inline.key] {
            self.custom_print.text = self
                .entry(inline.key)
                .and_then(|e| e.prints.as_ref()?.text.clone())
                .unwrap_or_default();
            self.capture_custom_print_baseline();
        }
    }

    /// Next cap in the same kit in reading order (row y, then column x).
    fn next_cap_in_reading_order(&self, current: KeyAt) -> Option<KeyAt> {
        let kit = self.keyset.kits.get(current.kit)?;
        let mut order: Vec<(usize, f64, f64)> = kit
            .keys
            .iter()
            .enumerate()
            .map(|(i, k)| (i, k.rect.y0, k.rect.x0))
            .collect();
        order.sort_by(|a, b| a.1.total_cmp(&b.1).then_with(|| a.2.total_cmp(&b.2)));
        let pos = order.iter().position(|(i, _, _)| *i == current.key)?;
        order.get(pos + 1).map(|(i, _, _)| KeyAt {
            kit: current.kit,
            key: *i,
        })
    }

    /// How many keys in `selected` have a standard script mapping for `script`.
    #[must_use]
    pub fn script_mapped_count(&self, script: fusio_core::surface::legends::Script) -> usize {
        self.selected
            .iter()
            .filter(|&&at| script_sample(&self.key(at).1.legend, script).is_some())
            .count()
    }

    // -------------------------------------------------------------------- context menu & + Cap

    /// Open floating right-click context menu on the sheet. Right-clicking an unselected cap
    /// selects it first so the menu always acts on what the user pointed at.
    pub fn open_context_menu(&mut self, at: iced::Point, key: Option<KeyAt>) {
        self.inline_type = None;
        self.add_cap = None;
        if let Some(k) = key
            && !self.selected.contains(&k)
        {
            self.select_keys(vec![k]);
        }
        if self.selected.is_empty() {
            self.context_menu = None;
            return;
        }
        self.context_menu = Some(ContextMenu { at, submenu: None });
    }

    /// Narrow the current selection to only keys belonging to `group`.
    pub fn keep_only_group(&mut self, group: KeyGroup) {
        let filtered: Vec<KeyAt> = self
            .selected
            .iter()
            .copied()
            .filter(|&at| {
                let key = self.key(at).1;
                kitting::classify_key(&key.legend, key.cap.shape()) == group
            })
            .collect();
        self.select_keys(filtered);
    }

    /// Select all keys on the sheet sharing the first selected key's style, sculpt row, or size.
    pub fn select_same(&mut self, kind: SameKind) {
        let Some(&first) = self.selected.first() else {
            return;
        };
        if !spatial::has(&self.keyset, first) {
            return;
        }
        let target = self.key(first).1;
        let target_style = target.style.name.clone();
        let target_row = target.cap.row();
        let target_size = target.cap.size();
        let matched: Vec<KeyAt> = self
            .keys_on_sheet()
            .filter(|(_, _, key)| match kind {
                SameKind::Style => key.style.name == target_style,
                SameKind::Row => key.cap.row() == target_row,
                SameKind::Size => key.cap.size() == target_size,
            })
            .map(|(at, _, _)| at)
            .collect();
        self.select_keys(matched);
    }

    /// Toggle the `+ Cap` quick-add popover on the active kit.
    pub fn toggle_add_cap(&mut self) {
        self.context_menu = None;
        self.inline_type = None;
        if self.add_cap.is_some() {
            self.add_cap = None;
            return;
        }
        if self.keyset.kits.is_empty() {
            return;
        }
        let style = self
            .keyset
            .styles
            .first()
            .map(|s| s.name.clone())
            .unwrap_or_default();
        let mut pop = AddCapPopover {
            legend: String::new(),
            w: 1.0,
            h: 1.0,
            row: SculptRow::R3,
            shape: None,
            style,
            custom_w: "1".to_owned(),
        };
        let candidates = self.add_cap_candidates("");
        if let Some(first) = candidates.first() {
            pop.w = first.w;
            pop.h = first.h;
            pop.row = first.row;
            pop.shape = first.shape;
            pop.custom_w = format!("{}", first.w);
        }
        self.add_cap = Some(pop);
        self.pending_focus = Some(ADD_CAP_INPUT_ID);
    }

    pub fn add_cap_legend_changed(&mut self, legend: String) {
        let candidates = self.add_cap_candidates(&legend);
        if let Some(pop) = &mut self.add_cap {
            pop.legend = legend;
            if let Some(best) = candidates.first() {
                pop.w = best.w;
                pop.h = best.h;
                pop.row = best.row;
                pop.shape = best.shape;
                pop.custom_w = format!("{}", best.w);
            }
        }
    }

    /// Ranked `(size, row, shape)` candidates for the `+ Cap` popover: boards' missing caps first,
    /// then exact/usual ANSI shapes and standard legend prefixes, then international ISO legends.
    #[expect(
        clippy::too_many_lines,
        reason = "ranked candidate search balances missing caps, key: notation, ANSI shapes, standard prefixes, and ISO locales"
    )]
    #[must_use]
    pub fn add_cap_candidates(&self, legend: &str) -> Vec<CapCandidate> {
        let query = legend.trim();
        let lower = query.to_ascii_lowercase();
        let query_lower = query.to_lowercase();
        let mut out: Vec<CapCandidate> = Vec::new();
        let mut push_unique = |cand: CapCandidate| {
            let dup = out.iter().any(|c| {
                (c.w - cand.w).abs() < 1e-4
                    && (c.h - cand.h).abs() < 1e-4
                    && c.row == cand.row
                    && c.shape == cand.shape
                    && c.legend == cand.legend
            });
            if !dup {
                out.push(cand);
            }
        };

        for board in &self.compiled.boards {
            for missing in &board.missing {
                let matches = query.is_empty()
                    || missing.legend.to_ascii_lowercase().contains(&lower)
                    || lower.contains(&missing.legend.to_ascii_lowercase());
                if matches {
                    push_unique(CapCandidate {
                        legend: Some(missing.legend.clone()),
                        w: missing.cap.width(),
                        h: missing.cap.height(),
                        row: missing.cap.row(),
                        shape: (missing.cap.shape() != CapShape::Plain)
                            .then_some(missing.cap.shape()),
                        reason: Some(format!("{} needs it", board.name)),
                    });
                }
            }
        }

        let bottom = self.keyset.bottom_row;
        // Dynamic `key:base shift [altgr]` syntax: offer standard 1u rows right away, ranking R1
        // first for number-row specs (`key:7 / {`, `key:num:...`).
        if let Some(rest) = query.strip_prefix(standard::KEY)
            && let Some(spec) = standard::parse_key_spec(rest)
        {
            let is_number_row = rest.starts_with("num:")
                || (!rest.starts_with("punct:")
                    && matches!(
                        spec,
                        KeySpec::Key {
                            character,
                            shifted,
                            ..
                        } if character.is_ascii_digit()
                            || shifted.is_some_and(|c| c.is_ascii_digit())
                    ));
            let rows = if is_number_row {
                [SculptRow::R1, SculptRow::R2, SculptRow::R3, SculptRow::R4]
            } else {
                [SculptRow::R3, SculptRow::R1, SculptRow::R2, SculptRow::R4]
            };
            for row in rows {
                push_unique(CapCandidate {
                    legend: None,
                    w: 1.0,
                    h: 1.0,
                    row,
                    shape: None,
                    reason: Some("stacked / AltGr key".to_owned()),
                });
            }
            out.truncate(6);
            return out;
        }

        // Exact ANSI / standard cap shapes come first so `"2"`, `"-"`, `"/"`, `"Enter"`, etc. keep
        // their standard shape at slot 0 instead of being evicted by foreign ISO legends.
        let known_shapes = known_cap_shapes(&lower, bottom);
        let has_known = known_shapes.is_some();
        if let Some(shapes) = known_shapes {
            for (w, h, row, shape) in shapes {
                push_unique(CapCandidate {
                    legend: None,
                    w,
                    h,
                    row,
                    shape,
                    reason: None,
                });
            }
        }

        // Standard legend prefix matches (e.g. `"es"` -> `Esc`, `"de"` -> `Delete`/`Del`,
        // `"iso"` -> `ISO Enter` + physical ISO keys).
        let mut has_standard_prefix = has_known;
        if !query.is_empty() && !query.starts_with(standard::KEY) {
            if lower == "iso" || (lower.len() >= 3 && "iso enter".starts_with(&lower)) {
                has_standard_prefix = true;
                push_unique(CapCandidate {
                    legend: Some("Enter".to_owned()),
                    w: 1.5,
                    h: 2.0,
                    row: SculptRow::R3,
                    shape: Some(CapShape::Iso),
                    reason: Some("ISO Enter".to_owned()),
                });
                if lower == "iso" {
                    for (leg, w, row) in [
                        ("ISO #", 1.0, SculptRow::R3),
                        ("ISO \\", 1.0, SculptRow::R4),
                        ("Shift", 1.25, SculptRow::R4),
                        ("AltGr", 1.25, bottom),
                    ] {
                        push_unique(CapCandidate {
                            legend: Some(leg.to_owned()),
                            w,
                            h: 1.0,
                            row,
                            shape: None,
                            reason: Some("ISO".to_owned()),
                        });
                    }
                }
            }
            if !has_known && lower.len() >= 2 {
                for cand in standard_prefix_candidates(&lower, bottom) {
                    has_standard_prefix = true;
                    push_unique(cand);
                }
            }
        }

        // Exact international ISO legend matches (e.g. `"ä"`, `"Ä"`, `"Ü"`, `"2 \""`).
        if !query.is_empty() && !query.starts_with(standard::KEY) {
            for &locale in IsoLocale::ALL {
                for &(seat_id, leg) in locale.overrides() {
                    if leg.to_lowercase() == query_lower
                        && let Some(seat) = iso_seat(seat_id)
                    {
                        push_unique(CapCandidate {
                            legend: Some(leg.to_owned()),
                            w: seat.width,
                            h: 1.0,
                            row: seat.row,
                            shape: None,
                            reason: Some(locale.code().to_owned()),
                        });
                    }
                }
            }

            // Locale / bundle / substring ISO matches run after exact and standard prefix matches.
            // 2-letter locale codes (like `"de"`, `"es"`, `"uk"`) only fire when no standard legend
            // prefix matched (so `"es"` -> `Esc` and `"de"` -> `Delete`, while `"uk"`, `"ch"`,
            // `"dk"`, `"fi"`, `"no"`, `"pt"`, `"se"`, `"cz"`, `"hu"`, `"pl"`, `"tr"` match).
            let allow_short_code = !has_standard_prefix;
            let matched_bundles: Vec<IsoLocale> = if lower.len() >= 3 && lower != "iso" {
                IsoBundle::ALL
                    .iter()
                    .filter(|bundle| {
                        bundle.as_str() == lower
                            || bundle.title().to_ascii_lowercase().contains(&lower)
                    })
                    .flat_map(|bundle| bundle.locales().iter().copied())
                    .collect()
            } else {
                Vec::new()
            };

            for &locale in IsoLocale::ALL {
                let short_hit = allow_short_code
                    && (locale.as_str() == lower
                        || locale.code().eq_ignore_ascii_case(query)
                        || locale.as_str().split('-').any(|part| part == lower));
                let long_hit = lower.len() >= 3
                    && lower != "iso"
                    && (locale.as_str() == lower
                        || locale.title().to_ascii_lowercase().contains(&lower)
                        || matched_bundles.contains(&locale));
                let locale_hit = short_hit || long_hit;
                for &(seat_id, leg) in locale.overrides() {
                    let leg_lower = leg.to_lowercase();
                    let char_hit = leg_lower.contains(&query_lower);
                    if (char_hit || locale_hit)
                        && let Some(seat) = iso_seat(seat_id)
                    {
                        push_unique(CapCandidate {
                            legend: Some(leg.to_owned()),
                            w: seat.width,
                            h: 1.0,
                            row: seat.row,
                            shape: None,
                            reason: Some(locale.code().to_owned()),
                        });
                    }
                }
            }
        }

        if !has_known {
            for (w, h, row, shape) in fallback_cap_shapes(bottom) {
                push_unique(CapCandidate {
                    legend: None,
                    w,
                    h,
                    row,
                    shape,
                    reason: None,
                });
            }
        }
        out.truncate(6);
        out
    }

    /// Add the cap configured in `+ Cap` at a free spot on the active kit (shifting lower kits if
    /// needed so cross-kit overlaps never occur), in 1 Undo step, and keep the popover ready.
    pub fn commit_add_cap(&mut self) {
        let Some(pop) = self.add_cap.clone() else {
            return;
        };
        let Some(w) = crate::typing::number(&pop.custom_w).filter(|&v| v > 0.0 && v <= 12.0) else {
            self.refused = Some("enter a cap width between 0 and 12u".to_owned());
            return;
        };
        let Some(kit) = self.kit() else {
            return;
        };
        let kit_id = kit.id.clone();
        let legend = if pop.legend.trim().is_empty() {
            "Blank".to_owned()
        } else {
            pop.legend.trim().to_owned()
        };
        let style = if self.keyset.styles.iter().any(|s| s.name == pop.style) {
            pop.style.clone()
        } else {
            self.keyset
                .styles
                .first()
                .map(|s| s.name.clone())
                .unwrap_or_default()
        };
        if style.is_empty() {
            self.refused = Some("add a style before adding a cap".to_owned());
            return;
        }
        let place = spatial::free_place_in_kit(kit, [w, pop.h]);
        let mut entry = KeyEntry::new(place.x, place.y, pop.row, style, legend);
        entry.w = w;
        entry.h = pop.h;
        entry.shape = pop.shape;
        let entry_bounds = kitting::entry_bounds(&entry);
        let new_bounds = if kit.keys.is_empty() {
            entry_bounds
        } else {
            kit.bounds().union(entry_bounds)
        };
        let shifts = kitting::kit_shifts_for_growth(&self.keyset, &kit_id, new_bounds);
        let mut edits = vec![Edit::AddKeys {
            kit: kit_id.clone(),
            keys: vec![entry],
        }];
        edits.extend(shifts);
        let edit = if edits.len() == 1 {
            edits.remove(0)
        } else {
            Edit::Several(edits)
        };
        let before = self
            .project
            .now()
            .kits
            .get(&kit_id)
            .map_or(0, |k| k.keys.len());
        if self.edited(false, |_| edit) {
            if let Some(kit_idx) = self.keyset.kits.iter().position(|k| k.id == kit_id) {
                let added: Vec<KeyAt> = self.keyset.kits[kit_idx]
                    .keys
                    .iter()
                    .enumerate()
                    .filter(|(_, k)| k.index >= before)
                    .map(|(key, _)| KeyAt { kit: kit_idx, key })
                    .collect();
                if !added.is_empty() {
                    self.select_keys(added);
                }
            }
            if let Some(pop) = &mut self.add_cap {
                pop.legend.clear();
            }
            self.pending_focus = Some(ADD_CAP_INPUT_ID);
        }
    }

    // --------------------------------------------------------------------------------- kits

    /// Add a ready-made kit below the others. When `only_missing` is true, strips caps already
    /// covered by existing kits and auto-packs only the unique delta caps.
    pub fn add_preset(&mut self, preset: KitPreset, only_missing: bool) {
        let append_into = (self.panel
            == Some(crate::panel::Panel::AddKit(
                crate::panel::AddKitTab::Presets,
            )))
        .then(|| self.kit_builder.into_kit.clone())
        .flatten()
        .filter(|id| self.keyset.kit(id).is_some());
        let legends = append_into
            .as_deref()
            .and_then(|id| self.keyset.kit(id))
            .or_else(|| self.keyset.kits.first())
            .map(|k| k.options.clone())
            .unwrap_or_default();
        let mut kit = preset.kit_of(self.keyset.rows());
        kit.legends = legends;
        if only_missing && !self.keyset.kits.is_empty() {
            let delta = kitting::dedupe_preset_keys(&self.keyset, &kit);
            if delta.unique.is_empty() {
                self.refused = Some(format!(
                    "all {} caps in {} are already in your set — switch to Full standalone kit to add duplicates",
                    delta.total, kit.name
                ));
                return;
            }
            let mut unique = delta.unique;
            kitting::pack_entries(&mut unique, 0.0);
            kit.keys = unique;
        }
        // It has the usual styles, and the keyset may have none of these names.
        let known = |name: &str| self.keyset.styles.iter().any(|style| style.name == name);
        let first = self.keyset.styles.first().map(|style| style.name.clone());
        for key in &mut kit.keys {
            if let Some(first) = first.as_ref().filter(|_| !known(&key.style)) {
                key.style.clone_from(first);
            }
        }
        let destination = match append_into {
            Some(id) => kitting::IsoDestination::IntoKit(id),
            None => kitting::IsoDestination::NewKit {
                name: String::new(),
            },
        };
        let (new, edit) =
            kitting::apply_preset_kit_edit(&self.keyset, kit, destination, preset.as_str());
        if self.edited(false, |_| edit) {
            self.panel = None;
            if let Some(kit) = self.keyset.kits.iter().position(|kit| kit.id == new) {
                self.show_kit(kit);
            }
        }
    }

    /// The kit that a cap for a keyboard would go to: the one that is worked on, if the keyboard
    /// takes caps from it.
    pub fn kit_for(&self, board: &str) -> Option<String> {
        let placements = self.keyset.placements.iter();
        let placement = placements
            .clone()
            .find(|placement| placement.name == board)?;
        let kit = Some(self.kit).filter(|kit| placement.kits.contains(kit));
        let kit = kit.or_else(|| placement.kits.first().copied())?;
        Some(self.keyset.kits.get(kit)?.id.clone())
    }

    /// Add a cap that a keyboard needs, as often as it needs it, and show it.
    pub fn add_missing(&mut self, kit: &str, missing: &MissingCap) {
        self.add_caps(kit, std::slice::from_ref(missing));
    }

    /// Add several such caps side by side, as one step, and show the last.
    /// Returns `true` if keys were actually added.
    pub fn add_caps(&mut self, kit: &str, missing: &[MissingCap]) -> bool {
        let Some(own) = self.project.now().kits.get(kit) else {
            self.refused = Some(format!(
                "kits/{kit}.json cannot be read, so nothing can be added"
            ));
            return false;
        };
        // The style that most caps with such a legend have here.
        let is_letter = |legend: &str| legend.chars().count() == 1;
        let style = |missing: &MissingCap| {
            let mut styles: Vec<(&str, usize)> = Vec::new();
            for key in own
                .keys
                .iter()
                .filter(|key| is_letter(&key.legend) == is_letter(&missing.legend))
            {
                match styles.iter_mut().find(|(style, _)| *style == key.style) {
                    Some((_, keys)) => *keys += 1,
                    None => styles.push((&key.style, 1)),
                }
            }
            let most = styles.iter().max_by_key(|(_, keys)| *keys);
            let any = || self.keyset.styles.first().map(|style| &*style.name);
            most.map(|(style, _)| *style).or_else(any)
        };
        let single = missing
            .iter()
            .flat_map(|cap| std::iter::repeat_n(cap, cap.count));
        let width = single.clone().map(|missing| missing.cap.width()).sum();
        let height = single.clone().map(|missing| missing.cap.height());
        let at = free_place(&self.keyset, kit, [width, height.fold(1.0, f64::max)]);
        let mut x = at.x;
        let keys = single.filter_map(|missing| {
            let place = [x, at.y];
            x += missing.cap.width();
            let (cap, legend) = (&missing.cap, &missing.legend);
            Some(key_for(cap, legend, style(missing)?, &own.legends, place))
        });
        let keys: Vec<_> = keys.collect();
        if keys.is_empty() {
            return false;
        }
        let first = own.keys.len();
        let is_added = self.edited(false, |_| Edit::AddKeys {
            kit: kit.to_owned(),
            keys,
        });
        if is_added && let Some(kit) = self.keyset.kits.iter().position(|own| own.id == kit) {
            // One with a problem does not show, so it cannot be selected.
            let keys = self.keyset.kits[kit].keys.iter().enumerate();
            let new = keys.filter(|(_, key)| key.index >= first);
            let new: Vec<_> = new.map(|(key, _)| KeyAt { kit, key }).collect();
            if let Some(&last) = new.last() {
                self.show_key(last);
                self.set_selected_keys(new);
            }
        }
        is_added
    }

    // ------------------------------------------------------------------------------- finding

    /// The keys whose style is like this.
    pub fn keys_like(&self, is: impl Fn(&Shown) -> bool) -> Vec<KeyAt> {
        let keys = spatial::keys(&self.keyset).filter(|(_, _, key)| is(&key.style));
        keys.map(|(at, _, _)| at).collect()
    }

    /// The key that a problem is about, if it is about one that shows.
    pub fn key_of(&self, problem: &Diagnostic) -> Option<KeyAt> {
        let kit = self
            .keyset
            .kits
            .iter()
            .position(|kit| kit.file == problem.file)?;
        let place = problem.path.as_str().strip_prefix("keys[")?;
        let place: usize = place.split(']').next()?.parse().ok()?;
        let mut keys = self.keyset.kits[kit].keys.iter();
        let key = keys.position(|key| key.index == place)?;
        Some(KeyAt { kit, key })
    }

    /// Bring a key into the middle and select it.
    pub fn show_key(&mut self, at: KeyAt) {
        if !spatial::has(&self.keyset, at) {
            return;
        }
        let (kit, key) = self.key(at);
        let middle = spatial::rect(kit, key).center();
        if let Some(camera) = self.camera {
            // Near enough to read it.
            let zoom = camera.zoom.max(40.0);
            self.look_at(Camera { middle, zoom });
        }
        self.set_selected_keys(vec![at]);
    }

    /// The names of the project's novelties.
    pub fn find_novelties(&mut self) {
        let files = std::fs::read_dir(self.project.folder().join("novelties"));
        let names = files.into_iter().flatten().filter_map(|file| {
            let file = file.ok()?.path();
            let is_svg = file.extension().is_some_and(|extension| extension == "svg");
            is_svg.then(|| file.file_stem()?.to_str().map(str::to_owned))?
        });
        self.novelties = names.collect();
        self.novelties.sort();
    }
}

/// One ranked size/row candidate shown in the `+ Cap` quick-add popover.
#[derive(Debug, Clone, PartialEq)]
pub struct CapCandidate {
    pub legend: Option<String>,
    pub w: f64,
    pub h: f64,
    pub row: SculptRow,
    pub shape: Option<CapShape>,
    pub reason: Option<String>,
}

type ShapeSpec = (f64, f64, SculptRow, Option<CapShape>);

fn known_cap_shapes(lower: &str, bottom: SculptRow) -> Option<Vec<ShapeSpec>> {
    let shapes = match lower {
        "shift" => vec![
            (2.25, 1.0, SculptRow::R4, None),
            (2.75, 1.0, SculptRow::R4, None),
            (1.75, 1.0, SculptRow::R4, None),
            (1.25, 1.0, SculptRow::R4, None),
        ],
        "space" | "spacebar" => vec![
            (6.25, 1.0, bottom, Some(CapShape::Convex)),
            (7.0, 1.0, bottom, Some(CapShape::Convex)),
            (2.25, 1.0, bottom, Some(CapShape::Convex)),
            (2.75, 1.0, bottom, Some(CapShape::Convex)),
            (2.0, 1.0, bottom, Some(CapShape::Convex)),
        ],
        "enter" | "return" => vec![
            (2.25, 1.0, SculptRow::R3, None),
            (1.5, 2.0, SculptRow::R3, Some(CapShape::Iso)),
            (1.0, 1.0, SculptRow::R3, None),
        ],
        "iso enter" => vec![
            (1.5, 2.0, SculptRow::R3, Some(CapShape::Iso)),
            (2.25, 1.0, SculptRow::R3, None),
        ],
        "backspace" | "bksp" => vec![
            (2.0, 1.0, SculptRow::R1, None),
            (1.0, 1.0, SculptRow::R1, None),
            (1.5, 1.0, SculptRow::R1, None),
        ],
        "tab" => vec![
            (1.5, 1.0, SculptRow::R2, None),
            (1.0, 1.0, SculptRow::R2, None),
        ],
        "caps lock" | "caps" => vec![
            (1.75, 1.0, SculptRow::R3, None),
            (1.75, 1.0, SculptRow::R3, Some(CapShape::Stepped)),
        ],
        "ctrl" | "control" | "alt" | "altgr" | "alt gr" | "win" | "super" | "meta" | "menu"
        | "fn" | "option" | "command" | "cmd" => vec![
            (1.25, 1.0, bottom, None),
            (1.0, 1.0, bottom, None),
            (1.5, 1.0, bottom, None),
        ],
        "esc" | "escape" => vec![(1.0, 1.0, SculptRow::R1, None)],
        "delete" | "del" => vec![
            (1.0, 1.0, SculptRow::R1, None),
            (1.0, 1.0, SculptRow::R2, None),
        ],
        "insert" | "ins" | "home" | "page up" | "pgup" | "print screen" | "prtsc"
        | "scroll lock" | "pause" | "break" | "num lock" => {
            vec![(1.0, 1.0, SculptRow::R1, None)]
        }
        "end" | "page down" | "pgdn" => vec![
            (1.0, 1.0, SculptRow::R2, None),
            (1.0, 1.0, SculptRow::R3, None),
            (1.0, 1.0, SculptRow::R4, None),
        ],
        "up" | "down" | "left" | "right" => vec![(1.0, 1.0, SculptRow::R4, None)],
        "blank" => vec![
            (1.0, 1.0, SculptRow::R3, None),
            (1.0, 1.0, SculptRow::R1, None),
            (1.0, 1.0, SculptRow::R4, None),
            (1.25, 1.0, bottom, None),
        ],
        s if s.starts_with('f') && s[1..].parse::<u8>().is_ok() => {
            vec![(1.0, 1.0, SculptRow::R1, None)]
        }
        s if s.len() == 1 && s.bytes().all(|b| b.is_ascii_digit()) => {
            vec![(1.0, 1.0, SculptRow::R1, None)]
        }
        "`" | "-" | "=" => vec![(1.0, 1.0, SculptRow::R1, None)],
        "q" | "w" | "e" | "r" | "t" | "y" | "u" | "i" | "o" | "p" | "[" | "]" => {
            vec![(1.0, 1.0, SculptRow::R2, None)]
        }
        "a" | "s" | "d" | "f" | "g" | "h" | "j" | "k" | "l" | ";" | "'" | "iso #" => {
            vec![(1.0, 1.0, SculptRow::R3, None)]
        }
        "z" | "x" | "c" | "v" | "b" | "n" | "m" | "," | "." | "/" | "iso \\" => {
            vec![(1.0, 1.0, SculptRow::R4, None)]
        }
        "\\" => vec![
            (1.5, 1.0, SculptRow::R2, None),
            (1.0, 1.0, SculptRow::R1, None),
        ],
        _ => return None,
    };
    Some(shapes)
}

fn fallback_cap_shapes(bottom: SculptRow) -> Vec<ShapeSpec> {
    vec![
        (1.0, 1.0, SculptRow::R3, None),
        (1.0, 1.0, SculptRow::R1, None),
        (1.0, 1.0, SculptRow::R4, None),
        (1.25, 1.0, bottom, None),
    ]
}

const STANDARD_PREFIX_LEGENDS: &[&str] = &[
    "Esc",
    "Tab",
    "Caps Lock",
    "Shift",
    "Ctrl",
    "Control",
    "Alt",
    "AltGr",
    "Win",
    "Super",
    "Option",
    "Command",
    "Menu",
    "Fn",
    "Enter",
    "Return",
    "Backspace",
    "Insert",
    "Ins",
    "Home",
    "Page Up",
    "PgUp",
    "Delete",
    "Del",
    "End",
    "Page Down",
    "PgDn",
    "Print Screen",
    "PrtSc",
    "Scroll Lock",
    "Pause",
    "Break",
    "Num Lock",
    "Up",
    "Down",
    "Left",
    "Right",
    "Space",
    "Blank",
    "ISO #",
    "ISO \\",
];

fn standard_prefix_candidates(lower: &str, bottom: SculptRow) -> Vec<CapCandidate> {
    let mut out = Vec::new();
    for &name in STANDARD_PREFIX_LEGENDS {
        let name_lower = name.to_ascii_lowercase();
        if name_lower.starts_with(lower)
            && let Some(shapes) = known_cap_shapes(&name_lower, bottom)
            && let Some(&(w, h, row, shape)) = shapes.first()
        {
            out.push(CapCandidate {
                legend: Some(name.to_owned()),
                w,
                h,
                row,
                shape,
                reason: None,
            });
        }
    }
    out
}

#[cfg(test)]
mod tests {
    use fusio_core::kit::iso::IsoLocale;
    use fusio_core::profile::{CapShape, SculptRow};
    use fusio_core::schema::{LocaleFile, NameMap, SchemaVersion};
    use fusio_studio::edit::Edit;

    use crate::app::Message;
    use crate::iso;
    use crate::testing::{copy, opened, opened_in};
    use crate::theme::DARK;

    #[test]
    fn add_cap_candidates_prioritize_ansi_standard_prefixes_and_key_number_row() {
        let studio = opened(&DARK);

        // Digit `"2"` keeps ANSI 1u R1 at slot 0 instead of being evicted by ISO legends.
        let two = studio.add_cap_candidates("2");
        assert_eq!(two[0].legend, None);
        assert_eq!(two[0].row, SculptRow::R1);
        assert!((two[0].w - 1.0).abs() < 1e-6);

        // Punctuation `"-"` and `"/"` keep their standard ANSI row at slot 0.
        let dash = studio.add_cap_candidates("-");
        assert_eq!(dash[0].legend, None);
        assert_eq!(dash[0].row, SculptRow::R1);
        let slash = studio.add_cap_candidates("/");
        assert_eq!(slash[0].legend, None);
        assert_eq!(slash[0].row, SculptRow::R4);

        // `"es"` prioritizes `Esc` and `"de"` prioritizes `Delete` / `Del` (not ES/DE ISO).
        let es = studio.add_cap_candidates("es");
        assert_eq!(es[0].legend.as_deref(), Some("Esc"));
        assert_eq!(es[0].row, SculptRow::R1);
        assert!(
            !es.iter().any(|c| c.reason.as_deref() == Some("ES")),
            "es should not be hijacked by Spanish ISO legends: {es:?}"
        );

        let de = studio.add_cap_candidates("de");
        assert_eq!(de[0].legend.as_deref(), Some("Delete"));
        assert!(de.iter().any(|c| c.legend.as_deref() == Some("Del")));
        assert!(
            !de.iter().any(|c| c.reason.as_deref() == Some("DE")),
            "de should not be hijacked by German ISO legends: {de:?}"
        );

        // `"iso"` keeps ISO Enter at slot 0 and does not dump UK/DE legends.
        let iso_cands = studio.add_cap_candidates("iso");
        assert_eq!(iso_cands[0].legend.as_deref(), Some("Enter"));
        assert_eq!(iso_cands[0].shape, Some(CapShape::Iso));
        assert_eq!(iso_cands[0].row, SculptRow::R3);
        assert!((iso_cands[0].w - 1.5).abs() < 1e-6);
        assert!((iso_cands[0].h - 2.0).abs() < 1e-6);
        assert!(
            !iso_cands.iter().any(|c| c.reason.as_deref() == Some("UK")),
            "iso should not dump UK ISO legends: {iso_cands:?}"
        );

        // Non-colliding 2-letter codes (`"uk"`, `"ch"`, `"se"`, `"fi"`, ...) and full names
        // (`"german"`, `"nordeuk"`, `"azerty"`) still surface ISO locale legends at the top.
        let uk = studio.add_cap_candidates("uk");
        assert_eq!(uk[0].reason.as_deref(), Some("UK"));

        for (query, expected_code) in [
            ("ch", "CH"),
            ("dk", "DK"),
            ("fi", "SE/FI"),
            ("no", "NO"),
            ("pt", "PT"),
            ("se", "SE/FI"),
            ("cz", "CZ"),
            ("hu", "HU"),
            ("pl", "PL"),
            ("tr", "TR"),
            ("german", "DE"),
            ("azerty", "FR"),
        ] {
            let cands = studio.add_cap_candidates(query);
            assert_eq!(
                cands[0].reason.as_deref(),
                Some(expected_code),
                "query {query:?} expected {expected_code}, got: {cands:?}"
            );
        }

        let nordeuk = studio.add_cap_candidates("nordeuk");
        assert!(
            nordeuk.iter().any(|c| matches!(
                c.reason.as_deref(),
                Some("UK" | "DE" | "SE/FI" | "DK" | "NO")
            )),
            "nordeuk should return NorDeUK legends: {nordeuk:?}"
        );

        // Non-ASCII lowercase `"ä"` finds exact German `"Ä"` R3 at slot 0.
        let umlaut = studio.add_cap_candidates("ä");
        assert_eq!(umlaut[0].legend.as_deref(), Some("Ä"));
        assert_eq!(umlaut[0].row, SculptRow::R3);
        assert_eq!(umlaut[0].reason.as_deref(), Some("DE"));

        // `key:` number-row specs rank R1 first; non-number specs rank R3 first.
        let num_key = studio.add_cap_candidates("key:7 / {");
        assert_eq!(num_key[0].row, SculptRow::R1);
        assert_eq!(num_key[0].reason.as_deref(), Some("stacked / AltGr key"));

        let forced_num = studio.add_cap_candidates("key:num:a");
        assert_eq!(forced_num[0].row, SculptRow::R1);

        let punct_key = studio.add_cap_candidates("key:ă Ă");
        assert_eq!(punct_key[0].row, SculptRow::R3);
    }

    #[test]
    fn follow_panel_prunes_stale_iso_custom_paths_into_kit_and_full_mode() {
        let folder = copy();
        let mut studio = opened_in(folder.path(), &DARK);

        // Create a custom locale, open Panel::Iso, select only that custom locale with Full mode,
        // and target a secondary kit (`kana`).
        let mut keys = NameMap::default();
        keys.insert("[".to_owned(), "key:ă Ă".to_owned());
        studio.change(Message::Edit(Edit::SetLocale {
            path: "locales/ro.json".to_owned(),
            locale: LocaleFile {
                schema: None,
                schema_version: SchemaVersion,
                name: "Romanian".to_owned(),
                base: IsoLocale::Iso,
                keys,
            },
        }));
        studio.change(Message::InIso(iso::Message::Open));
        assert_eq!(
            studio.panel,
            Some(crate::panel::Panel::AddKit(
                crate::panel::AddKitTab::RegionalIso
            ))
        );
        studio.change(Message::InIso(iso::Message::ToggleCustom(
            "locales/ro.json".to_owned(),
        )));
        studio.change(Message::InIso(iso::Message::FullMode(true)));
        studio.change(Message::InIso(iso::Message::Destination(Some(
            "kana".to_owned(),
        ))));
        studio.change(Message::InIso(iso::Message::OpenEditCustom(
            "locales/ro.json".to_owned(),
        )));
        assert!(studio.iso.custom_paths.contains("locales/ro.json"));
        assert!(studio.iso.full);
        assert_eq!(studio.kit_builder.into_kit.as_deref(), Some("kana"));
        assert_eq!(
            studio
                .iso
                .custom_editor
                .as_ref()
                .and_then(|ed| ed.editing_path.as_deref()),
            Some("locales/ro.json")
        );

        // Undoing the custom locale while Panel::Iso is open prunes custom_paths, resets full,
        // and clears editing_path cleanly.
        studio.change(Message::Undo);
        assert!(
            !studio.iso.custom_paths.contains("locales/ro.json"),
            "undone custom locale should be pruned from custom_paths"
        );
        assert!(
            !studio.iso.full,
            "full mode must reset when selected locale count drops to 0"
        );
        assert_eq!(
            studio
                .iso
                .custom_editor
                .as_ref()
                .and_then(|ed| ed.editing_path.as_deref()),
            None,
            "stale editing_path must clear when its locale file is gone"
        );

        // Deleting the destination kit while Panel::AddKit is open clears shared into_kit.
        studio.change(Message::Edit(Edit::DeleteKit("kana".to_owned())));
        assert_eq!(
            studio.kit_builder.into_kit, None,
            "deleted destination kit must be cleared from shared kit_builder.into_kit"
        );
    }
}
