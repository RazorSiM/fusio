//! `fusio list`: what is built in, for people and agents.

use clap::{Args as ClapArgs, ValueEnum};
use fusio_core::kit::iso::{IsoBundle, IsoLocale};
use fusio_core::layout::ExampleBoard;
use fusio_core::material::{Finish, InkProcess};
use fusio_core::profile::{CapShape, Homing, ProfileId};
use fusio_core::schema::{KeyboardCamera, LayoutRef};
use fusio_core::surface::icons::BuiltinIcon;
use fusio_core::surface::legends::{Script, standard};
use fusio_core::surface::novelties::BundledNovelty;
use serde::Serialize;
use serde_json::json;

use crate::output::{CommandResult, Context, Outcome};

#[derive(Debug, Clone, Copy, PartialEq, Eq, ValueEnum)]
pub enum Registry {
    Profiles,
    Shapes,
    Homings,
    Legends,
    Icons,
    Novelties,
    Scripts,
    Finishes,
    Processes,
    Cameras,
    Examples,
    Locales,
}

#[derive(Debug, ClapArgs)]
pub struct Args {
    /// What to list.
    #[arg(value_enum)]
    pub registry: Registry,
}

/// One entry of a registry.
#[derive(Debug, Serialize)]
struct Item {
    name: String,
    description: String,
    /// An example's name where a layout goes.
    #[serde(skip_serializing_if = "Option::is_none")]
    layout: Option<LayoutRef>,
    /// For `locales`: whether the entry is a `bundle` or a `locale`.
    #[serde(skip_serializing_if = "Option::is_none")]
    kind: Option<&'static str>,
    /// For a bundle: the locales it combines.
    #[serde(skip_serializing_if = "Option::is_none")]
    locales: Option<Vec<&'static str>>,
}

pub fn run(args: &Args, _context: Context) -> CommandResult {
    let items = match args.registry {
        Registry::Profiles => items(ProfileId::ALL, ProfileId::description),
        Registry::Shapes => items(CapShape::ALL, CapShape::description),
        Registry::Homings => items(Homing::ALL, Homing::description),
        Registry::Icons => items(BuiltinIcon::ALL, BuiltinIcon::description),
        Registry::Novelties => items(BundledNovelty::ALL, BundledNovelty::description),
        Registry::Scripts => items(Script::ALL, Script::description),
        Registry::Finishes => items(Finish::ALL, Finish::description),
        Registry::Processes => items(InkProcess::ALL, InkProcess::description),
        Registry::Cameras => items(KeyboardCamera::ALL, KeyboardCamera::description),
        Registry::Examples => ExampleBoard::ALL
            .iter()
            .map(|&board| Item {
                layout: Some(LayoutRef::Example(board)),
                ..item(board, ExampleBoard::description)
            })
            .collect(),
        Registry::Legends => standard::names()
            .into_iter()
            .map(|legend| Item {
                name: legend.name,
                description: legend.description,
                layout: None,
                kind: None,
                locales: None,
            })
            .collect(),
        Registry::Locales => {
            let bundles = IsoBundle::ALL.iter().map(|&bundle| Item {
                name: bundle.as_str().to_owned(),
                description: bundle.description().to_owned(),
                layout: None,
                kind: Some("bundle"),
                locales: Some(
                    bundle
                        .locales()
                        .iter()
                        .copied()
                        .map(IsoLocale::as_str)
                        .collect(),
                ),
            });
            let locales = IsoLocale::ALL.iter().map(|&locale| Item {
                name: locale.as_str().to_owned(),
                description: locale.description().to_owned(),
                layout: None,
                kind: Some("locale"),
                locales: None,
            });
            bundles.chain(locales).collect()
        }
    };
    let registry = args.registry.to_possible_value();
    let registry = registry.as_ref().map_or("", |value| value.get_name());
    Outcome::new(
        &json!({ "registry": registry, "items": items }),
        table(&items),
    )
}

fn items<T: Copy + ToString>(all: &[T], description: fn(T) -> &'static str) -> Vec<Item> {
    all.iter().map(|&entry| item(entry, description)).collect()
}

fn item<T: Copy + ToString>(entry: T, description: fn(T) -> &'static str) -> Item {
    Item {
        name: entry.to_string(),
        description: description(entry).to_owned(),
        layout: None,
        kind: None,
        locales: None,
    }
}

/// Names in a column, descriptions beside them.
fn table(items: &[Item]) -> String {
    let width = items.iter().map(|item| item.name.chars().count()).max();
    let width = width.unwrap_or_default();
    let line = |item: &Item| format!("{:width$}  {}", item.name, item.description);
    items.iter().map(line).collect::<Vec<_>>().join("\n")
}
