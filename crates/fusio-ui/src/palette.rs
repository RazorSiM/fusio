//! `Ctrl+K` command palette: finds actions on the current selection, places in the window,
//! keyboards to add, and documentation pages — using everyday synonyms as well as Studio terms.

use fusio_core::layout::ExampleBoard;
use fusio_core::surface::legends::{ModifierForm, Script};
use fusio_studio::edit::Edit;
use fusio_studio::kitting::{self, KeyGroup};
use fusio_studio::typography::script_name;

use crate::app::{Message, PrintChoice, SheetMode, Shown, Studio, Tab};
use crate::boards::{self, View as BoardsView};
use crate::hsv::Hsv;
use crate::import;
use crate::legends::{self, Screen as LegendsScreen};
use crate::panel::{Panel, Shelf};
use crate::render;

pub const SEARCH_ID: &str = "palette-search";
pub const LIST_ID: &str = "palette-list";

#[derive(Debug, Clone, Default)]
pub struct PaletteState {
    pub open: bool,
    pub query: String,
    pub cursor: usize,
}

#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum PaletteGroup {
    DoIt,
    GoThere,
    ReadAboutIt,
}

impl PaletteGroup {
    pub const fn title(self) -> &'static str {
        match self {
            Self::DoIt => "Do it",
            Self::GoThere => "Go there",
            Self::ReadAboutIt => "Read about it",
        }
    }
}

#[derive(Debug, Clone)]
pub struct PaletteItem {
    pub group: PaletteGroup,
    pub title: String,
    pub meta: String,
    pub keywords: String,
    pub action: Message,
}

/// Build ranked palette results for the current studio state and query.
pub fn items_for(studio: &Studio, query: &str) -> Vec<PaletteItem> {
    let mut all = Vec::new();
    push_do_items(studio, &mut all);
    push_go_items(studio, &mut all);
    push_doc_items(&mut all);

    let trimmed = query.trim().to_lowercase();
    if trimmed.is_empty() {
        return pick_defaults(&all);
    }
    let tokens: Vec<&str> = trimmed.split_whitespace().collect();
    let mut scored: Vec<((u8, u8, usize), PaletteItem)> = Vec::new();
    for (idx, item) in all.into_iter().enumerate() {
        let title_low = item.title.to_lowercase();
        let hay = format!("{title_low} {} {}", item.meta.to_lowercase(), item.keywords);
        if !tokens.iter().all(|tok| hay.contains(tok)) {
            continue;
        }
        let match_rank = if title_low == trimmed {
            0
        } else if title_low.starts_with(&trimmed) {
            1
        } else if tokens.iter().all(|tok| title_low.contains(tok)) {
            2
        } else {
            3
        };
        let group_rank = match item.group {
            PaletteGroup::DoIt => 0,
            PaletteGroup::GoThere => 1,
            PaletteGroup::ReadAboutIt => 2,
        };
        scored.push(((group_rank, match_rank, idx), item));
    }
    scored.sort_by_key(|(k, _)| *k);
    let mut out = Vec::new();
    for group in [
        PaletteGroup::DoIt,
        PaletteGroup::GoThere,
        PaletteGroup::ReadAboutIt,
    ] {
        out.extend(
            scored
                .iter()
                .filter(|(_, item)| item.group == group)
                .take(5)
                .map(|(_, item)| item.clone()),
        );
    }
    out
}

fn pick_defaults(all: &[PaletteItem]) -> Vec<PaletteItem> {
    let mut out = Vec::new();
    for (group, limit) in [
        (PaletteGroup::DoIt, 5),
        (PaletteGroup::GoThere, 4),
        (PaletteGroup::ReadAboutIt, 2),
    ] {
        out.extend(all.iter().filter(|i| i.group == group).take(limit).cloned());
    }
    out
}

fn script_synonyms(script: Script) -> &'static str {
    match script {
        Script::Hangul => "hangul korean kr sublegend script",
        Script::Hiragana => "hiragana japanese jp kana sublegend script",
        Script::Katakana => "katakana japanese jp kana sublegend script",
        Script::Cyrillic => "cyrillic russian ru sublegend script",
        Script::Greek => "greek el alpha beta sublegend script",
        Script::GreekFull => "greek full all el sublegend script",
    }
}

fn push_do_items(studio: &Studio, out: &mut Vec<PaletteItem>) {
    push_selection_do_items(studio, out);
    push_kit_do_items(studio, out);
    push_project_do_items(studio, out);
}

fn selection_flags(studio: &Studio) -> (bool, bool) {
    let keyset_file = studio.project.now().keyset.as_deref();
    let has_script = studio.selected.iter().any(|&at| {
        let (kit, _) = studio.key(at);
        match studio.entry(at).and_then(|e| e.prints.as_ref()) {
            Some(p) if p.blank || p.text.is_some() => false,
            Some(p) => p.script.is_some(),
            None => kit.options.script.is_some(),
        }
    });
    let has_form = keyset_file.is_some_and(|kf| {
        studio.selected.iter().any(|&at| {
            let Some(entry) = studio.entry(at) else {
                return false;
            };
            let mut probe = entry.clone();
            probe.art = None;
            probe.prints = None;
            fusio_studio::typography::takes_form(kf, &probe)
        })
    });
    (has_script, has_form)
}

fn push_selection_do_items(studio: &Studio, out: &mut Vec<PaletteItem>) {
    if studio.tab != Tab::Kits || studio.shown == Shown::Keyboard {
        return;
    }
    let sel_n = studio.selected.len();
    if sel_n == 0 {
        return;
    }
    let (has_active_script, has_form_capable) = selection_flags(studio);
    let sel_word = if sel_n == 1 {
        "the selected cap".to_owned()
    } else {
        format!("the {sel_n} selected caps")
    };
    for &script in Script::ALL {
        let name = script_name(script);
        let syn = script_synonyms(script);
        out.push(PaletteItem {
            group: PaletteGroup::DoIt,
            title: format!("Print {name} on {sel_word}"),
            meta: format!("{sel_n} caps"),
            keywords: format!("print {syn} beside latin sublegend"),
            action: Message::SetSelectedPrints(PrintChoice::Script(script)),
        });
    }
    if has_active_script {
        out.push(PaletteItem {
            group: PaletteGroup::DoIt,
            title: "Replace Latin with script only on selected caps".to_owned(),
            meta: format!("{sel_n} caps"),
            keywords: "script only replace latin hide".to_owned(),
            action: Message::SetSelectedPrints(PrintChoice::ScriptOnly(true)),
        });
        out.push(PaletteItem {
            group: PaletteGroup::DoIt,
            title: "Keep Latin beside script on selected caps".to_owned(),
            meta: format!("{sel_n} caps"),
            keywords: "script beside latin keep sublegend".to_owned(),
            action: Message::SetSelectedPrints(PrintChoice::ScriptOnly(false)),
        });
    }
    out.push(PaletteItem {
        group: PaletteGroup::DoIt,
        title: format!("Print Latin only on {sel_word}"),
        meta: format!("{sel_n} caps"),
        keywords: "latin ascii default legends print".to_owned(),
        action: Message::SetSelectedPrints(PrintChoice::Latin),
    });
    out.push(PaletteItem {
        group: PaletteGroup::DoIt,
        title: format!("Make {sel_word} blank"),
        meta: format!("{sel_n} caps"),
        keywords: "blank empty clear no legend print".to_owned(),
        action: Message::SetSelectedPrints(PrintChoice::Blank),
    });
    if has_form_capable {
        for (form, word, extra) in [
            (ModifierForm::Icon, "icons", "icon symbols modifier"),
            (ModifierForm::Text, "words", "text word modifier"),
            (ModifierForm::Both, "icons and words", "both modifier"),
        ] {
            out.push(PaletteItem {
                group: PaletteGroup::DoIt,
                title: format!("Print selected modifiers as {word}"),
                meta: format!("{sel_n} caps"),
                keywords: format!("print modifiers {extra}"),
                action: Message::SetSelectedPrints(PrintChoice::Modifier(form)),
            });
        }
    }
    out.push(PaletteItem {
        group: PaletteGroup::DoIt,
        title: format!("Duplicate {sel_word}"),
        meta: "Ctrl D".to_owned(),
        keywords: "duplicate copy clone caps".to_owned(),
        action: Message::Duplicate,
    });
    out.push(PaletteItem {
        group: PaletteGroup::DoIt,
        title: format!("Delete {sel_word}"),
        meta: "Del".to_owned(),
        keywords: "delete remove caps".to_owned(),
        action: Message::Delete,
    });
}

fn push_kit_do_items(studio: &Studio, out: &mut Vec<PaletteItem>) {
    if let Some((kit_id, kit_file)) = studio.own_kit() {
        let kit_name = if kit_file.name.is_empty() {
            kit_id.to_owned()
        } else {
            kit_file.name.clone()
        };
        let kit_caps = kit_file.keys.len();
        for &script in Script::ALL {
            let name = script_name(script);
            let syn = script_synonyms(script);
            let mut options =
                fusio_studio::typography::with_script(&kit_file.legends, Some(script));
            options.script_only = false;
            out.push(PaletteItem {
                group: PaletteGroup::DoIt,
                title: format!("Print {name} on all of {kit_name}"),
                meta: format!("{kit_caps} caps"),
                keywords: format!("kit script {syn} sublegend"),
                action: Message::Edit(Edit::SetKitLegends {
                    id: kit_id.to_owned(),
                    options,
                }),
            });
        }
    }
    if let Some(kit) = studio.keyset.kits.get(studio.kit) {
        let groups = kitting::kit_groups(kit);
        for (group, label, extra) in [
            (KeyGroup::Alphas, "Select Alphas", "letters a-z"),
            (KeyGroup::Numbers, "Select Numbers", "number row digits"),
            (KeyGroup::Punctuation, "Select Punctuation", "symbols"),
            (
                KeyGroup::Modifiers,
                "Select Modifiers",
                "shift ctrl alt enter",
            ),
            (
                KeyGroup::Spacebars,
                "Select Spacebars",
                "spacebars and convex thumbs",
            ),
            (KeyGroup::FRow, "Select F row", "function keys f1-f12"),
            (KeyGroup::Numpad, "Select Numpad", "numeric keypad"),
        ] {
            let count = groups
                .iter()
                .find(|(g, _)| *g == group)
                .map_or(0, |(_, keys)| keys.len());
            if count > 0 {
                out.push(PaletteItem {
                    group: PaletteGroup::DoIt,
                    title: label.to_owned(),
                    meta: format!("{count} caps"),
                    keywords: format!("select group {extra}"),
                    action: Message::SelectGroup(group),
                });
            }
        }
    }
}

fn push_project_do_items(studio: &Studio, out: &mut Vec<PaletteItem>) {
    if !studio.keyset.placements.is_empty() {
        out.push(PaletteItem {
            group: PaletteGroup::DoIt,
            title: "Change keyboard case colour".to_owned(),
            meta: "Case".to_owned(),
            keywords: "case colour color body chassis frame housing background".to_owned(),
            action: Message::SelectCase,
        });
        out.push(PaletteItem {
            group: PaletteGroup::DoIt,
            title: "Set Seats Without a Cap (fill style)".to_owned(),
            meta: "Boards".to_owned(),
            keywords: "seats without a cap fill missing empty fallback style board".to_owned(),
            action: Message::InBoards(crate::boards::Message::See(crate::boards::View::Placements)),
        });
    }
    if !studio.keyset.kits.is_empty() {
        out.push(PaletteItem {
            group: PaletteGroup::DoIt,
            title: "Add a cap (+ Cap)".to_owned(),
            meta: "Kits".to_owned(),
            keywords: "add cap key 1.75u shift spacebar enter esc missing".to_owned(),
            action: Message::ToggleAddCap,
        });
    }
    push_add_kit_items(out);
    out.push(PaletteItem {
        group: PaletteGroup::DoIt,
        title: "Try another colourway".to_owned(),
        meta: "Colourways".to_owned(),
        keywords: "colourway colorway variant compare try another theme".to_owned(),
        action: Message::TryAnother,
    });
    out.push(PaletteItem {
        group: PaletteGroup::DoIt,
        title: match studio.sheet_mode {
            SheetMode::Select => "Switch to Arrange mode (drag caps)".to_owned(),
            SheetMode::Arrange => "Switch to Select mode (box select)".to_owned(),
        },
        meta: "Sheet".to_owned(),
        keywords: "select arrange move drag caps mode".to_owned(),
        action: Message::SetSheetMode(match studio.sheet_mode {
            SheetMode::Select => SheetMode::Arrange,
            SheetMode::Arrange => SheetMode::Select,
        }),
    });
    for &board in ExampleBoard::ALL {
        let name = board.as_str();
        out.push(PaletteItem {
            group: PaletteGroup::DoIt,
            title: format!("Add {name} keyboard"),
            meta: "Boards".to_owned(),
            keywords: format!("add keyboard board layout {name} coverage"),
            action: Message::InBoards(boards::Message::AddExample(board)),
        });
    }
    out.push(PaletteItem {
        group: PaletteGroup::DoIt,
        title: "Export pictures, 3D files & BOM".to_owned(),
        meta: "Export".to_owned(),
        keywords: "export pictures previews png svg glb bom csv webp avif".to_owned(),
        action: Message::InRender(render::Message::OpenExport),
    });
    out.push(PaletteItem {
        group: PaletteGroup::DoIt,
        title: "Import from KLE".to_owned(),
        meta: "Ctrl I".to_owned(),
        keywords: "import kle keyboard kit json".to_owned(),
        action: Message::InImport(import::Message::Open),
    });
    out.push(PaletteItem {
        group: PaletteGroup::DoIt,
        title: "Render outdated pictures".to_owned(),
        meta: "Ctrl R".to_owned(),
        keywords: "render blender cycles octane pictures 3d".to_owned(),
        action: Message::Render,
    });
    push_project_history_items(studio, out);
}

fn push_add_kit_items(out: &mut Vec<PaletteItem>) {
    out.push(PaletteItem {
        group: PaletteGroup::DoIt,
        title: "Add a Kit (From Boards)".to_owned(),
        meta: "Kits".to_owned(),
        keywords: "compose kit from boards layout builder spacebars mods alphas numpad".to_owned(),
        action: Message::InKitBuilder(crate::kit_builder::Message::Open(
            crate::panel::AddKitTab::FromBoards,
        )),
    });
    out.push(PaletteItem {
        group: PaletteGroup::DoIt,
        title: "Add Starter Preset Kit".to_owned(),
        meta: "Kits".to_owned(),
        keywords: "preset scaffold base hhkb numpad iso spacebars 40s ergo extensions".to_owned(),
        action: Message::InKitBuilder(crate::kit_builder::Message::Open(
            crate::panel::AddKitTab::Presets,
        )),
    });
    out.push(PaletteItem {
        group: PaletteGroup::DoIt,
        title: "Add ISO / international kit (+ ISO)".to_owned(),
        meta: "Kits".to_owned(),
        keywords: "iso nordeuk norde nordic euro uk de fr it es pt ch be nl pl cz hu is tr locale international language custom".to_owned(),
        action: Message::InIso(crate::iso::Message::Open),
    });
    out.push(PaletteItem {
        group: PaletteGroup::DoIt,
        title: "Add an empty kit".to_owned(),
        meta: "Kits".to_owned(),
        keywords: "new empty kit add-on create".to_owned(),
        action: Message::AddEmptyKit,
    });
}

fn push_project_history_items(studio: &Studio, out: &mut Vec<PaletteItem>) {
    if let Some(undo) = studio.project.history().undo_label() {
        out.push(PaletteItem {
            group: PaletteGroup::DoIt,
            title: format!("Undo {undo}"),
            meta: "Ctrl Z".to_owned(),
            keywords: "undo revert back".to_owned(),
            action: Message::Undo,
        });
    }
    if let Some(redo) = studio.project.history().redo_label() {
        out.push(PaletteItem {
            group: PaletteGroup::DoIt,
            title: format!("Redo {redo}"),
            meta: "Ctrl Shift Z".to_owned(),
            keywords: "redo forward".to_owned(),
            action: Message::Redo,
        });
    }
}

fn push_go_items(studio: &Studio, out: &mut Vec<PaletteItem>) {
    for (title, meta, keywords, action) in [
        (
            "Kits & Colours (Split View)",
            "Ctrl 1",
            "kits colours split sheet keyboard",
            Message::Go(Tab::Kits),
        ),
        (
            "Colourways comparison",
            "Kits & Colours",
            "colourways colorways compare side by side",
            Message::Show(Shown::Compare),
        ),
        (
            "Boards & Coverage",
            "Ctrl 2",
            "boards coverage placements layouts seats",
            Message::Go(Tab::Boards),
        ),
        (
            "Compatibility Audit",
            "Boards & Coverage",
            "audit coverage survey compatibility built-in",
            Message::InBoards(boards::Message::See(BoardsView::Audit)),
        ),
        (
            "Legends & Art (Typography & Scripts)",
            "Ctrl 3",
            "legends typography fonts scripts hangul hiragana katakana cyrillic greek",
            Message::Go(Tab::Legends),
        ),
        (
            "Custom Legend Canvas",
            "Legends & Art",
            "custom legend canvas compose icon text anchor",
            Message::InLegends(legends::Message::Show(LegendsScreen::Custom)),
        ),
        (
            "Novelty SVG Studio (3-Ink)",
            "Legends & Art",
            "novelty novelties svg 3-ink art artwork template",
            Message::InLegends(legends::Message::Show(LegendsScreen::Novelties)),
        ),
        (
            "Render Studio",
            "Ctrl 4",
            "render studio blender cycles octane camera webp avif",
            Message::Go(Tab::Render),
        ),
        (
            "Problems & Issues",
            "Top bar",
            "problems issues errors hints warnings missing",
            Message::Open(Panel::Problems(Shelf::Errors)),
        ),
        (
            "Settings (Theme, Scale, Blender)",
            "Ctrl ,",
            "settings preferences theme dark light scale blender path",
            Message::Settings,
        ),
        (
            "Projects Hub",
            "Hub",
            "projects hub recent new keyset",
            Message::Projects,
        ),
    ] {
        out.push(PaletteItem {
            group: PaletteGroup::GoThere,
            title: title.to_owned(),
            meta: meta.to_owned(),
            keywords: keywords.to_owned(),
            action,
        });
    }
    push_dynamic_go_items(studio, out);
}

fn push_dynamic_go_items(studio: &Studio, out: &mut Vec<PaletteItem>) {
    for &script in Script::ALL {
        let name = script_name(script);
        out.push(PaletteItem {
            group: PaletteGroup::GoThere,
            title: format!("Font of the {} legends", name.to_lowercase()),
            meta: "Legends & Art".to_owned(),
            keywords: format!("font face typography {}", script_synonyms(script)),
            action: Message::InLegends(crate::legends::Message::Show(
                crate::legends::Screen::Typography,
            )),
        });
    }

    for (idx, kit) in studio.keyset.kits.iter().enumerate() {
        let name = if kit.name.is_empty() {
            &kit.id
        } else {
            &kit.name
        };
        out.push(PaletteItem {
            group: PaletteGroup::GoThere,
            title: format!("Jump to kit {name}"),
            meta: format!("{} caps", kit.keys.len()),
            keywords: format!(
                "kit {} {} jump focus",
                kit.id.to_lowercase(),
                name.to_lowercase()
            ),
            action: Message::ShowKit(idx),
        });
    }

    for (name, swatch) in studio.keyset.palette.iter() {
        out.push(PaletteItem {
            group: PaletteGroup::GoThere,
            title: format!("Edit colour {name}"),
            meta: "Palette".to_owned(),
            keywords: format!("colour color palette swatch {}", name.to_lowercase()),
            action: Message::Open(Panel::Colour {
                name: name.to_owned(),
                hsv: Hsv::from(swatch.hex),
            }),
        });
    }

    for (idx, placement) in studio.keyset.placements.iter().enumerate() {
        out.push(PaletteItem {
            group: PaletteGroup::GoThere,
            title: format!("Show board {}", placement.name),
            meta: "Keyboard".to_owned(),
            keywords: format!("board keyboard placement {}", placement.name.to_lowercase()),
            action: Message::ShowBoard(idx),
        });
    }
}

fn push_doc_items(out: &mut Vec<PaletteItem>) {
    for (title, url, keywords) in [
        (
            "Scripts beside or instead of Latin",
            "https://fusio.raz.wtf/surface.html#options-of-a-kit",
            "script hangul korean hiragana katakana japanese cyrillic russian greek sublegend latin",
        ),
        (
            "Case colours, layouts and placements",
            "https://fusio.raz.wtf/layouts.html#placements",
            "case colour color body layout placement fill seats without a cap swap",
        ),
        (
            "Compatibility coverage, stand-ins and audit",
            "https://fusio.raz.wtf/layouts.html#coverage",
            "coverage audit stand-in wrong row missing cap",
        ),
        (
            "Novelties, custom legends and 3-ink SVGs",
            "https://fusio.raz.wtf/surface.html#novelties",
            "novelty svg 3-ink custom legend icon glyph font",
        ),
        (
            "Blender rendering, colour check and web export",
            "https://fusio.raz.wtf/pictures.html#for-the-web",
            "blender render colour check delta e webp avif export",
        ),
    ] {
        out.push(PaletteItem {
            group: PaletteGroup::ReadAboutIt,
            title: title.to_owned(),
            meta: "fusio.raz.wtf".to_owned(),
            keywords: format!("docs documentation help read {keywords}"),
            action: Message::OpenUrl(url),
        });
    }
}
