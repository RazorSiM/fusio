//! What legends are set in and how a kit prints them: faces, scripts, the forms of modifiers, glyphs
//! and legends of the keyset's own.

use std::collections::BTreeMap;
use std::path::Path;
use std::sync::Arc;

use fusio_core::kit::keyset::{KEYSET_FILE, Keyset};
use fusio_core::profile::{Homing, ProfileId};
use fusio_core::schema::{
    FontFace, Fonts, Glyph, KeyEntry, KeysetFile, KitFile, LegendContent, LegendEntry, LegendItem,
    LegendOptions,
};
use fusio_core::surface::fonts::{BundledFont, Face};
use fusio_core::surface::icons::BuiltinIcon;
use fusio_core::surface::legends::resolve;
use fusio_core::surface::legends::standard::{self, TEXT, has_icon, usual_face, usual_script_face};
use fusio_core::surface::legends::{ModifierForm, Script};
use fusio_core::{Diagnostic, JsonPath};

use crate::artwork::{Added, CopyError, copy_in, read};
use crate::draft::ProjectDraft;
use crate::edit::{
    self, Done, Edit, EditError, KeyChange, KeyRef, check_not_empty, free_name, swap_name,
};

/// The folder that fonts are copied to.
const FONTS: &str = "fonts";

/// The weight that a variable font begins with, about as heavy as legends are.
const WEIGHT: u16 = 600;

// ---------------------------------------------------------------------------------------- faces

/// What a face is for in a keyset.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum Use {
    /// Every legend that has no other.
    Legends,
    Script(Script),
    /// The labels on kit sheets, whatever the keyset says.
    SheetLabels,
}

/// A face that legends can be set in.
#[derive(Debug, Clone, PartialEq, Eq)]
pub struct FaceCard {
    pub name: String,
    pub uses: Vec<Use>,
    pub from: From,
}

/// Where a face is from.
#[derive(Debug, Clone, PartialEq, Eq)]
pub enum From {
    Fusio(BundledFont),
    /// A font file of the project.
    Project {
        face: FontFace,
        /// The weights that it can be set at, if it is a variable font.
        weights: Option<[u16; 2]>,
        /// What is wrong with it.
        problem: Option<String>,
    },
}

/// What a bundled face has, and its licence.
#[must_use]
pub const fn about(font: BundledFont) -> (&'static str, &'static str) {
    const OFL: &str = "SIL OFL 1.1";
    match font {
        BundledFont::FusioSans => ("Latin, Cyrillic, Greek", OFL),
        BundledFont::FusioGorton => ("Latin, Cyrillic, Greek", "MIT License"),
        BundledFont::Jost => ("Latin", OFL),
        BundledFont::NotoSansKr => ("Hangul", OFL),
        BundledFont::NotoSansJp
        | BundledFont::RoundedMplus
        | BundledFont::RoundedMplusMedium
        | BundledFont::RoundedMplusRegular => ("Kana and kanji", OFL),
    }
}

/// The face that a script's sublegends have: the one that the keyset gives it, or the usual one.
#[must_use]
pub fn face_of(script: Script, fonts: &Fonts, profile: ProfileId) -> String {
    let own = fonts.scripts.get(&script).cloned();
    let usual = || usual_script_face(profile, script).map(|font| font.as_str().to_owned());
    own.or_else(usual)
        .unwrap_or_else(|| default_face(fonts, profile))
}

/// The face of every legend that has no other.
#[must_use]
pub fn default_face(fonts: &Fonts, profile: ProfileId) -> String {
    let own = fonts.default.clone();
    own.unwrap_or_else(|| usual_face(profile).family.into_owned())
}

/// Every face that a keyset can use: its own, those of Fusio's that it does use, and the others.
/// `errors` are the project's.
#[must_use]
pub fn faces(file: &KeysetFile, keyset: &Keyset, errors: &[Diagnostic]) -> Vec<FaceCard> {
    let fonts = &file.fonts;
    let uses = |name: &str| {
        let is_default = default_face(fonts, file.profile) == name;
        let scripts = Script::ALL.iter().copied();
        let scripts = scripts.filter(|script| face_of(*script, fonts, file.profile) == name);
        let labels = (name == BundledFont::Jost.as_str()).then_some(Use::SheetLabels);
        let default = is_default.then_some(Use::Legends);
        let uses = default.into_iter().chain(scripts.map(Use::Script));
        uses.chain(labels).collect::<Vec<_>>()
    };
    let own = fonts.faces.iter().map(|(name, face)| {
        let loaded = keyset.context.fonts().face(name).ok();
        let place = JsonPath::root().key("fonts").key("faces").key(name);
        FaceCard {
            name: name.to_owned(),
            uses: uses(name),
            from: From::Project {
                face: face.clone(),
                weights: loaded.and_then(Face::weights),
                problem: problem_at(errors, &place).map(|problem| problem.message.clone()),
            },
        }
    });
    let mut bundled: Vec<_> = BundledFont::ALL
        .iter()
        .map(|&font| FaceCard {
            name: font.as_str().to_owned(),
            uses: uses(font.as_str()),
            from: From::Fusio(font),
        })
        .collect();
    bundled.sort_by_key(|card| (card.uses.is_empty(), card.uses == [Use::SheetLabels]));
    own.chain(bundled).collect()
}

/// The first problem of the keyset's file at a place or in it.
#[must_use]
pub fn problem_at<'a>(errors: &'a [Diagnostic], place: &JsonPath) -> Option<&'a Diagnostic> {
    let place = place.to_string();
    let is_there = |path: &str| {
        let rest = path.strip_prefix(&place);
        rest.is_some_and(|rest| rest.is_empty() || rest.starts_with(['.', '[']))
    };
    let mut own = errors.iter().filter(|error| error.file == KEYSET_FILE);
    own.find(|error| is_there(error.path.as_str()))
}

/// Set all legends that have no other face in this one.
#[must_use]
pub fn make_default(file: &KeysetFile, name: &str) -> Edit {
    let is_usual = usual_face(file.profile).family == name;
    Edit::SetFonts {
        default: (!is_usual).then(|| name.to_owned()),
        scripts: file.fonts.scripts.clone(),
    }
}

/// Set a script in this face, or in the usual one if it has this one already.
#[must_use]
pub fn turn_script(file: &KeysetFile, script: Script, name: &str) -> Edit {
    let mut scripts = file.fonts.scripts.clone();
    let had = scripts.remove(&script);
    // The usual one needs no word in the file.
    if had.is_none_or(|had| had != name)
        && face_of(script, &without(file, script), file.profile) != name
    {
        scripts.insert(script, name.to_owned());
    }
    Edit::SetFonts {
        default: file.fonts.default.clone(),
        scripts,
    }
}

fn without(file: &KeysetFile, script: Script) -> Fonts {
    let mut fonts = file.fonts.clone();
    fonts.scripts.remove(&script);
    fonts
}

/// Take a face of the project's out, wherever it is in use (including key-level `prints.family`).
/// Its file stays.
#[must_use]
pub fn take_out(draft: &ProjectDraft, name: &str) -> Edit {
    let delete = Edit::DeleteFace(name.to_owned());
    let Some(file) = draft.keyset.as_deref() else {
        return delete;
    };
    let fonts = &file.fonts;
    let scripts = fonts.scripts.iter().filter(|(_, face)| *face != name);
    let scripts: BTreeMap<_, _> = scripts
        .map(|(script, face)| (*script, face.clone()))
        .collect();
    let default = fonts.default.clone().filter(|face| face != name);
    let mut edits = Vec::new();
    if default != fonts.default || scripts != fonts.scripts {
        edits.push(Edit::SetFonts { default, scripts });
    }
    for (id, legend) in file.legends.iter() {
        let mut other = legend.clone();
        let (items, all) = match &mut other {
            LegendEntry::Items { items, family, .. } => (items, Some(family)),
            LegendEntry::Extended { add, .. } => (add, None),
        };
        let families = items.iter_mut().map(|item| &mut item.family).chain(all);
        for family in families.filter(|family| family.as_deref() == Some(name)) {
            *family = None;
        }
        if other != *legend {
            edits.push(Edit::SetLegend {
                id: id.to_owned(),
                legend: other,
            });
        }
    }
    for (kit_id, kit) in &draft.kits {
        for (idx, entry) in kit.keys.iter().enumerate() {
            if let Some(prints) = &entry.prints
                && prints.family.as_deref() == Some(name)
            {
                let mut updated = prints.clone();
                updated.family = None;
                edits.push(Edit::ChangeKeys {
                    keys: vec![KeyRef {
                        kit: kit_id.clone(),
                        key: idx,
                    }],
                    change: crate::edit::KeyChange {
                        prints: Some(Some(updated)),
                        ..crate::edit::KeyChange::default()
                    },
                });
            }
        }
    }
    if edits.is_empty() {
        return delete;
    }
    edits.push(delete);
    Edit::Several(edits)
}

/// A key says `text:` before what it prints as it is, so no legend's name can begin with that.
pub(crate) fn check_name(name: &str) -> Done {
    check_not_empty("legend", name)?;
    if name.starts_with(TEXT) {
        let why = format!("only a text on a key starts with '{TEXT}'");
        return Err(edit::bad_name("legend", name, why));
    }
    Ok(())
}

/// Copy a font into the project, for a face. The name is the one that the font says it has.
pub fn add_font(project: &Path, font: &Path) -> Result<Added<(String, FontFace)>, CopyError> {
    let data = read(font)?;
    let loaded = Face::load("", data, None).map_err(|error| CopyError::NotUsable {
        file: name_of(font),
        why: error.to_string(),
    })?;
    let stem = font.file_stem().unwrap_or_default().to_string_lossy();
    // Its file may be called nothing but a space, and a face needs a name.
    let of_file = Some(stem.trim()).filter(|name| !name.is_empty());
    let name = loaded.own_name();
    let name = name.unwrap_or_else(|| of_file.unwrap_or("Font").to_owned());
    // By itself, a variable font can be as thin as a hair.
    let weight = loaded.weights();
    let weight = weight.map(|[least, most]| WEIGHT.clamp(least, most));
    let copied = copy_in(project, FONTS, font, &[])?;
    Ok(copied.map(|file| (name, FontFace { file, weight })))
}

/// A name for a new face that no other one has.
#[must_use]
pub fn free_face(file: &KeysetFile, name: &str) -> String {
    let taken = file.fonts.faces.names();
    let taken = taken.chain(BundledFont::ALL.iter().map(|font| font.as_str()));
    free_name(name, " ", taken)
}

fn name_of(file: &Path) -> String {
    let name = file.file_name().unwrap_or_default();
    name.to_string_lossy().into_owned()
}

// ------------------------------------------------------------------------------------- scripts

/// What a script is called.
#[must_use]
pub const fn script_name(script: Script) -> &'static str {
    match script {
        Script::Hiragana => "Hiragana",
        Script::Katakana => "Katakana",
        Script::Hangul => "Hangul",
        Script::Cyrillic => "Cyrillic",
        Script::Greek => "Greek",
        Script::GreekFull => "Greek, all",
    }
}

/// Whether a script has small kana to print.
#[must_use]
pub const fn has_small(script: Script) -> bool {
    matches!(script, Script::Hiragana | Script::Katakana)
}

/// The options of a kit with another script. What only goes with the one before goes with it.
#[must_use]
pub fn with_script(options: &LegendOptions, script: Option<Script>) -> LegendOptions {
    LegendOptions {
        script,
        script_only: options.script_only && script.is_some(),
        small_kana: options.small_kana && script.is_some_and(has_small),
        ..options.clone()
    }
}

/// The scripts whose kits have F and J with a deeper dish, as a homing bar would run through the
/// sublegend.
#[must_use]
pub fn scooped(keyset: &Keyset, draft: &ProjectDraft) -> Vec<Script> {
    let mut scripts = Vec::new();
    for kit in &keyset.kits {
        let Some(script) = kit.options.script else {
            continue;
        };
        let own = draft.kits.get(&kit.id);
        // One whose file says it is somebody's choice.
        let is_usual = |index: usize| {
            let entry = own.and_then(|own| own.keys.get(index));
            entry.is_some_and(|entry| entry.homing.is_none())
        };
        let has = kit.keys.iter().any(|key| {
            let is_home = matches!(&*key.legend, "F" | "J");
            is_home && key.cap.homing() == Some(Homing::Scoop) && is_usual(key.index)
        });
        if has && !scripts.contains(&script) {
            scripts.push(script);
        }
    }
    scripts
}

// ------------------------------------------------------------------------------- forms of modifiers

/// How some modifiers of a kit print.
#[derive(Debug, Clone, PartialEq, Eq)]
pub struct Rule {
    pub legend: String,
    pub form: ModifierForm,
    /// The keys that say it themselves. Empty for a rule of the kit.
    pub keys: Vec<KeyRef>,
    /// The width of those keys, in units.
    pub width: Option<String>,
}

/// The modifiers that print otherwise than the others of their kit: by the kit's rules, and by what
/// keys say themselves.
#[must_use]
pub fn rules(id: &str, kit: &KitFile) -> Vec<Rule> {
    let of_kit = |ids: &[String], form| {
        let rules = ids.iter().map(move |legend| Rule {
            legend: legend.clone(),
            form,
            keys: Vec::new(),
            width: None,
        });
        rules.collect::<Vec<_>>()
    };
    let mut rules = of_kit(&kit.legends.icons, ModifierForm::Icon);
    rules.extend(of_kit(&kit.legends.both, ModifierForm::Both));
    let of_keys = rules.len();
    for (key, entry) in kit.keys.iter().enumerate() {
        let Some(form) = entry.form else { continue };
        let width = Some(format!("{}u", entry.w));
        let at = KeyRef {
            kit: id.to_owned(),
            key,
        };
        let is_it = |rule: &&mut Rule| {
            (&rule.legend, rule.form, &rule.width) == (&entry.legend, form, &width)
        };
        match rules[of_keys..].iter_mut().find(is_it) {
            Some(rule) => rule.keys.push(at),
            None => rules.push(Rule {
                legend: entry.legend.clone(),
                form,
                keys: vec![at],
                width,
            }),
        }
    }
    rules
}

/// Whether a key can have a form of its own. Without an icon, a legend has only one; a novelty or
/// literal `prints.text` prints instead of the standard legend.
#[must_use]
pub fn takes_form(keyset: &KeysetFile, key: &KeyEntry) -> bool {
    key.art.is_none()
        && key.prints.as_ref().is_none_or(|p| p.text.is_none())
        && resolve::takes_form(&keyset.legends, &key.legend)
}

/// Take the form from the keys that could have one `before`, and whose legend has no icon now.
pub(crate) fn drop_forms(before: &ProjectDraft, draft: &mut ProjectDraft) {
    let (Some(then), Some(now)) = (&before.keyset, &draft.keyset) else {
        return;
    };
    for (id, kit) in &mut draft.kits {
        let Some(own) = before.kits.get(id) else {
            continue;
        };
        let keys = own.keys.iter().zip(&kit.keys).enumerate();
        let lost = keys.filter(|(_, (own, key))| {
            key.form.is_some() && takes_form(then, own) && !takes_form(now, key)
        });
        let lost: Vec<usize> = lost.map(|(place, _)| place).collect();
        for place in lost {
            Arc::make_mut(kit).keys[place].form = None;
        }
    }
}

/// The keys that have a form of their own, with it.
#[must_use]
pub fn own_forms(draft: &ProjectDraft) -> Vec<(KeyRef, ModifierForm)> {
    let keys = draft.kits.iter().flat_map(|(kit, file)| {
        let keys = file.keys.iter().enumerate();
        keys.filter_map(|(key, entry)| {
            let kit = kit.clone();
            Some((KeyRef { kit, key }, entry.form?))
        })
    });
    keys.collect()
}

/// This edit, and with it those of these forms that keys have lost and can have again after it.
/// Whoever types a legend may stop on the way at one without an icon.
#[must_use]
pub fn with_forms(edit: Edit, before: &ProjectDraft, forms: &[(KeyRef, ModifierForm)]) -> Edit {
    let mut after = before.clone();
    if edit.apply(&mut after).is_err() {
        return edit;
    }
    let can = |at: &KeyRef| {
        let keyset = after.keyset.as_ref()?;
        let key = after.kits.get(&at.kit)?.keys.get(at.key)?;
        Some(key.form.is_none() && takes_form(keyset, key))
    };
    let back = forms.iter().filter(|(at, _)| can(at) == Some(true));
    let back = back.map(|(at, form)| Edit::ChangeKeys {
        keys: vec![at.clone()],
        change: KeyChange {
            form: Some(Some(*form)),
            ..KeyChange::default()
        },
    });
    let mut edits: Vec<Edit> = back.collect();
    if edits.is_empty() {
        return edit;
    }
    edits.insert(0, edit);
    Edit::Several(edits)
}

/// The modifiers of a kit that can print as an icon and have no rule of the kit yet.
#[must_use]
pub fn without_rule(kit: &KitFile) -> Vec<String> {
    let has_rule = |id: &str| {
        let LegendOptions { icons, both, .. } = &kit.legends;
        icons.iter().chain(both).any(|own| own == id)
    };
    let mut free: Vec<String> = Vec::new();
    for key in kit.keys.iter().filter(|key| key.art.is_none()) {
        let id = &key.legend;
        if has_icon(id) && !has_rule(id) && !free.contains(id) {
            free.push(id.clone());
        }
    }
    free
}

/// The options of a kit with a rule for a modifier. `None` takes it back. A rule can say that it is an
/// icon, or both: a word is what `mods` says.
#[must_use]
pub fn with_rule(options: &LegendOptions, id: &str, form: Option<ModifierForm>) -> LegendOptions {
    let mut options = options.clone();
    let list = |form| match form {
        Some(ModifierForm::Icon) => Some(0),
        Some(ModifierForm::Both) => Some(1),
        Some(ModifierForm::Text) | None => None,
    };
    let wanted = list(form);
    let lists = [&mut options.icons, &mut options.both];
    for (n, ids) in lists.into_iter().enumerate() {
        if wanted != Some(n) {
            ids.retain(|own| own != id);
        } else if !ids.iter().any(|own| own == id) {
            ids.push(id.to_owned());
        }
    }
    options
}

// -------------------------------------------------------------------------------------- glyphs

/// Whether something can have a glyph of the keyset's own: it is one character, or a built-in icon.
#[must_use]
pub fn can_be_glyph(name: &str) -> bool {
    let mut characters = name.chars();
    let one = characters.next().filter(|_| characters.next().is_none());
    one.is_some_and(|one| !one.is_control() && !one.is_whitespace())
        || BuiltinIcon::named(name).is_some()
}

/// Where a glyph's shape is, for people.
#[must_use]
pub fn source_of(glyph: &Glyph) -> &str {
    match glyph {
        Glyph::Path { .. } => "path in keyset.json",
        Glyph::File(file) => file,
    }
}

// ----------------------------------------------------------------------------- legends of its own

/// A legend to begin with.
#[must_use]
pub fn new_legend(content: LegendContent) -> LegendEntry {
    LegendEntry::Items {
        items: vec![new_item(content)],
        inset: None,
        spacing: 0.0,
        family: None,
    }
}

/// An item where the letters are.
#[must_use]
pub fn new_item(content: LegendContent) -> LegendItem {
    LegendItem {
        content,
        size: None,
        at: fusio_core::surface::Anchor::default(),
        dx: 0.0,
        dy: 0.0,
        ink: fusio_core::surface::InkChannel::default(),
        family: None,
        centred: false,
    }
}

/// The texts and icons that a legend adds to its base, or is.
#[must_use]
pub fn items(legend: &LegendEntry) -> &[LegendItem] {
    match legend {
        LegendEntry::Items { items, .. } | LegendEntry::Extended { add: items, .. } => items,
    }
}

/// The same legend with other items.
#[must_use]
pub fn with_items(legend: &LegendEntry, items: Vec<LegendItem>) -> LegendEntry {
    match legend.clone() {
        LegendEntry::Items {
            inset,
            spacing,
            family,
            ..
        } => LegendEntry::Items {
            items,
            inset,
            spacing,
            family,
        },
        LegendEntry::Extended { base, .. } => LegendEntry::Extended { base, add: items },
    }
}

/// The same items over another legend, or by themselves.
#[must_use]
pub fn with_base(legend: &LegendEntry, base: Option<String>) -> LegendEntry {
    let items = items(legend).to_vec();
    match (base, legend) {
        (Some(base), _) => LegendEntry::Extended { base, add: items },
        (None, LegendEntry::Items { .. }) => legend.clone(),
        (None, LegendEntry::Extended { .. }) => LegendEntry::Items {
            items,
            inset: None,
            spacing: 0.0,
            family: None,
        },
    }
}

/// Whether a key names a legend, which it can also do as `text:` and the name.
fn names(key: &KeyEntry, id: &str) -> bool {
    key.legend.strip_prefix(TEXT).unwrap_or(&key.legend) == id
}

/// The keys that print a legend by its name.
#[must_use]
pub fn keys_with(id: &str, draft: &ProjectDraft) -> Vec<KeyRef> {
    let kits = draft.keyset.iter().flat_map(|keyset| &keyset.kits);
    let kits = kits.filter_map(|entry| Some((&entry.kit, draft.kits.get(&entry.kit)?)));
    let keys = kits.flat_map(|(kit, file)| {
        let keys = file.keys.iter().enumerate();
        let own =
            keys.filter(|(_, key)| key.legend.strip_prefix(TEXT).unwrap_or(&key.legend) == id);
        own.map(|(key, _)| KeyRef {
            kit: kit.clone(),
            key,
        })
    });
    keys.collect()
}

/// Give a legend another name, wherever keys and other legends name it.
pub(crate) fn rename(draft: &mut ProjectDraft, id: &str, new: &str) -> Done {
    check_name(new)?;
    let keyset = edit::keyset(draft)?;
    edit::rename(&mut keyset.legends, "legend", id, new)?;
    for (own, legend) in keyset.legends.iter_mut() {
        // One that builds on its own name builds on the standard legend.
        if let LegendEntry::Extended { base, .. } = legend
            && own != new
        {
            swap_name(base, id, new);
        }
    }
    for (_, placement) in keyset.placements.iter_mut() {
        // A standard legend may have had that name, with a kit of its own. This one takes its place.
        if !placement.swap.rename(id, new)
            && let Some(kit) = placement.swap.remove(id)
        {
            placement.swap.insert(new, kit);
        }
    }
    for kit in draft.kits.values_mut() {
        if kit.keys.iter().any(|key| names(key, id)) {
            let keys = Arc::make_mut(kit).keys.iter_mut();
            keys.filter(|key| names(key, id))
                .for_each(|key| new.clone_into(&mut key.legend));
        }
    }
    Ok(())
}

/// A legend that keys or other legends name cannot go, unless a standard one takes its place.
pub(crate) fn check_free(draft: &ProjectDraft, id: &str) -> Done {
    if standard::names().iter().any(|standard| standard.name == id) {
        return Ok(());
    }
    let mut keys = keys_with(id, draft).into_iter();
    let by = keys
        .next()
        .map(|at| format!("keys of the kit '{}'", at.kit));
    let by = by.or_else(|| {
        let legends = draft.keyset.iter().flat_map(|keyset| keyset.legends.iter());
        let mut others = legends.filter(|(own, _)| *own != id);
        let on_it = others
            .find(|(_, legend)| matches!(legend, LegendEntry::Extended { base, .. } if base == id));
        on_it.map(|(own, _)| format!("the legend '{own}'"))
    });
    by.map_or(Ok(()), |by| {
        Err(EditError::InUse {
            kind: "legend",
            name: id.to_owned(),
            by,
        })
    })
}

/// How many distinct standard font-rendered glyphs for `script` are covered by `family`:
/// `(covered, total)`.
#[must_use]
pub fn script_coverage(
    context: &fusio_core::surface::legends::context::LegendContext,
    family: &str,
    script: Script,
) -> (usize, usize) {
    let chars = standard::script_font_chars(script);
    let total = chars.len();
    if total == 0 {
        return (0, 0);
    }
    let Ok(face) = context.fonts().face(family) else {
        return (0, total);
    };
    let covered = chars.iter().filter(|&&c| face.has(c)).count();
    (covered, total)
}

/// Why [`font_for_text`] could not pick a single font face for a string.
#[derive(Debug, Clone, PartialEq, Eq)]
pub enum FontLookupError {
    /// Text was empty or contained only whitespace.
    Empty,
    /// These distinct characters are missing from every bundled and project font.
    MissingGlyphs(Vec<char>),
    /// Every character exists in at least one font, but no single font covers them all together.
    NoSingleFont(Vec<char>),
}

/// Choose a font face that covers every non-whitespace character in `text`:
/// - `Ok(None)` when the keyset's default face already covers all characters,
/// - `Ok(Some(family))` when a project or bundled font covers them,
/// - `Err(FontLookupError)` when empty, glyphs are missing from all fonts, or disjoint fonts are
///   required.
pub fn font_for_text(
    context: &fusio_core::surface::legends::context::LegendContext,
    project_faces: &[&str],
    text: &str,
) -> Result<Option<String>, FontLookupError> {
    const ORDER: [BundledFont; 6] = [
        BundledFont::FusioSans,
        BundledFont::NotoSansJp,
        BundledFont::NotoSansKr,
        BundledFont::RoundedMplus,
        BundledFont::FusioGorton,
        BundledFont::Jost,
    ];
    let mut chars: Vec<char> = Vec::new();
    for ch in text.chars().filter(|c| !c.is_whitespace()) {
        if !chars.contains(&ch) {
            chars.push(ch);
        }
    }
    if chars.is_empty() {
        return Err(FontLookupError::Empty);
    }
    if let Ok(default) = context.face(None)
        && chars.iter().all(|&c| default.has(c))
    {
        return Ok(None);
    }
    let fonts = context.fonts();
    for &name in project_faces {
        if let Ok(face) = fonts.face(name)
            && chars.iter().all(|&c| face.has(c))
        {
            return Ok(Some(name.to_owned()));
        }
    }
    for font in ORDER {
        let face = fonts.bundled(font);
        if chars.iter().all(|&c| face.has(c)) {
            return Ok(Some(font.as_str().to_owned()));
        }
    }
    let missing: Vec<char> = chars
        .iter()
        .copied()
        .filter(|&c| {
            let in_project = project_faces
                .iter()
                .any(|name| fonts.face(name).is_ok_and(|f| f.has(c)));
            let in_bundled = BundledFont::ALL
                .iter()
                .any(|&font| fonts.bundled(font).has(c));
            !in_project && !in_bundled
        })
        .collect();
    if missing.is_empty() {
        Err(FontLookupError::NoSingleFont(chars))
    } else {
        Err(FontLookupError::MissingGlyphs(missing))
    }
}

/// Split text into extended grapheme-like clusters for 1-character-per-cap assignment: keeps
/// combining marks, variation selectors, skin-tone modifiers, and ZWJ sequences together with
/// their base character, while skipping whitespace.
#[must_use]
pub fn split_graphemes(text: &str) -> Vec<String> {
    let mut clusters: Vec<String> = Vec::new();
    let mut join_next = false;
    for ch in text.chars() {
        if ch.is_whitespace() {
            join_next = false;
            continue;
        }
        let is_combining = is_combining_or_extend(ch);
        if (is_combining || join_next)
            && let Some(last) = clusters.last_mut()
        {
            last.push(ch);
            join_next = ch == '\u{200D}';
            continue;
        }
        join_next = ch == '\u{200D}';
        clusters.push(ch.to_string());
    }
    clusters
}

fn is_combining_or_extend(ch: char) -> bool {
    let cp = ch as u32;
    matches!(
        cp,
        0x0300..=0x036F      // Combining Diacritical Marks
            | 0x1AB0..=0x1AFF // Combining Diacritical Marks Extended
            | 0x1DC0..=0x1DFF // Combining Diacritical Marks Supplement
            | 0x200D          // Zero Width Joiner
            | 0x20D0..=0x20FF // Combining Diacritical Marks for Symbols
            | 0x3099..=0x309A // Combining Katakana-Hiragana Voiced/Semi-Voiced Sound Marks
            | 0xFE00..=0xFE0F // Variation Selectors
            | 0xFE20..=0xFE2F // Combining Half Marks
            | 0x1F3FB..=0x1F3FF // Emoji Fitzpatrick Modifiers
            | 0xE0100..=0xE01EF // Variation Selectors Supplement
    )
}

#[cfg(test)]
mod grapheme_tests {
    use super::*;

    #[test]
    fn split_graphemes_keeps_combining_and_zwj_sequences_together() {
        assert_eq!(split_graphemes("ASDF"), ["A", "S", "D", "F"]);
        assert_eq!(split_graphemes("ㅂㅈㄷㄱ"), ["ㅂ", "ㅈ", "ㄷ", "ㄱ"]);
        assert_eq!(split_graphemes("e\u{0301}a"), ["e\u{0301}", "a"]);
        assert_eq!(split_graphemes("か\u{3099}き"), ["か\u{3099}", "き"]);
        assert_eq!(split_graphemes("A\nB"), ["A", "B"]);
        assert_eq!(split_graphemes("A B\tC"), ["A", "B", "C"]);
        assert_eq!(split_graphemes("❤\u{FE0F}★"), ["❤\u{FE0F}", "★"]);
    }

    #[test]
    fn font_for_text_distinguishes_empty_disjoint_and_deduplicates_missing() {
        let context = fusio_core::surface::legends::context::LegendContext::default();
        assert_eq!(
            font_for_text(&context, &[], "   \t\n "),
            Err(FontLookupError::Empty)
        );
        // '桜' is in JP fonts, '한' is in KR font; neither covers both.
        assert_eq!(
            font_for_text(&context, &[], "桜한桜"),
            Err(FontLookupError::NoSingleFont(vec!['桜', '한']))
        );
        // Repeated missing chars are deduplicated in first-seen order.
        assert_eq!(
            font_for_text(&context, &[], "\u{10FFFF}\u{10FFFF}\u{10FFFE}"),
            Err(FontLookupError::MissingGlyphs(vec![
                '\u{10FFFF}',
                '\u{10FFFE}'
            ]))
        );
    }

    #[test]
    fn script_coverage_uses_font_chars_not_voicing_icons() {
        let context = fusio_core::surface::legends::context::LegendContext::default();
        let hira_expected = standard::script_font_chars(Script::Hiragana).len();
        assert!(!standard::script_font_chars(Script::Hiragana).contains(&'゛'));
        let (covered, total) =
            script_coverage(&context, BundledFont::NotoSansJp.as_str(), Script::Hiragana);
        assert_eq!(total, hira_expected);
        assert_eq!(covered, total);

        let (hangul_covered, hangul_total) =
            script_coverage(&context, BundledFont::NotoSansKr.as_str(), Script::Hangul);
        assert_eq!(
            hangul_total,
            standard::script_font_chars(Script::Hangul).len()
        );
        assert_eq!(hangul_covered, hangul_total);
    }
}
