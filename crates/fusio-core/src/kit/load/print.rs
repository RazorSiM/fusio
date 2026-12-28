//! What keys print: the standard legends as each kit asks for them, with the keyset's own.

use std::borrow::Cow;
use std::collections::HashMap;
use std::sync::Arc;

use super::Problem;
use super::names::did_you_mean;
use super::sources::Sources;
use crate::profile::ProfileId;
use crate::schema::{LegendEntry, LegendOptions};
use crate::surface::legends::ModifierForm;
use crate::surface::legends::context::LegendContext;
use crate::surface::legends::error::LegendError;
use crate::surface::legends::model::{Content, Form, IconName, Legend, LegendSet};
use crate::surface::legends::resolve::resolve;
use crate::surface::legends::standard::{TEXT, find, has_icon, names, standard};
use crate::{JsonPath, ValidationError};

/// Finds the legends of kits' keys. Sets of legends are made once for each way to print them.
pub struct Printer<'a> {
    /// The keyset's file.
    file: &'a str,
    sources: &'a Sources,
    /// Whether the keyset may have more legends than those that could be read.
    open: bool,
    sets: Vec<KitLegends>,
    /// Every form that is printed. Those that start alike are together.
    forms: HashMap<(usize, String), Vec<Arc<Form>>>,
}

/// Every legend that the keys of a kit can name.
#[derive(Clone)]
pub struct KitLegends {
    /// The options that they are printed by: the kit's, but for those that are wrong.
    pub options: LegendOptions,
    /// The profile of the kit's caps.
    pub profile: ProfileId,
    pub set: Arc<LegendSet>,
}

impl<'a> Printer<'a> {
    pub fn new(file: &'a str, sources: &'a Sources, open: bool) -> Self {
        Self {
            file,
            sources,
            open,
            sets: Vec::new(),
            forms: HashMap::new(),
        }
    }

    pub const fn context(&self) -> &'a LegendContext {
        &self.sources.context
    }

    /// The legends of a kit of this profile with these options, which are in `file`.
    pub fn legends(
        &mut self,
        options: &LegendOptions,
        profile: ProfileId,
        file: &str,
        problems: &mut ValidationError,
    ) -> KitLegends {
        let wrong = match self.try_legends(options, profile, file, problems) {
            Ok(legends) => return legends,
            Err(wrong) => wrong,
        };
        problems.extend(wrong.into_iter().filter(|p| self.is_of_note(&p.code)));
        let only_script = LegendOptions {
            script: options.script,
            ..LegendOptions::default()
        };
        [only_script, LegendOptions::default()]
            .iter()
            .find_map(|options| self.try_legends(options, profile, file, problems).ok())
            .unwrap_or_else(|| KitLegends {
                options: LegendOptions::default(),
                profile,
                set: Arc::default(),
            })
    }

    fn try_legends(
        &mut self,
        options: &LegendOptions,
        profile: ProfileId,
        file: &str,
        problems: &mut ValidationError,
    ) -> Result<KitLegends, ValidationError> {
        let is_same = |made: &&KitLegends| made.options == *options && made.profile == profile;
        if let Some(made) = self.sets.iter().find(is_same) {
            return Ok(made.clone());
        }
        let set = standard(options, profile, self.context(), file)?;
        let made = KitLegends {
            options: options.clone(),
            profile,
            set: Arc::new(self.with_own(set, problems)),
        };
        self.sets.push(made.clone());
        Ok(made)
    }

    /// Standard legends with the keyset's own among them.
    fn with_own(&self, mut set: LegendSet, problems: &mut ValidationError) -> LegendSet {
        let entries = &self.sources.entries;
        let (own, found) = resolve(entries, &set, self.context(), self.file);
        // One that builds on a legend that only some kits have is a problem of the keys that name
        // it in other kits, not of the keyset.
        let elsewhere: Vec<String> = entries
            .iter()
            .filter(|(_, entry)| {
                matches!(entry, LegendEntry::Extended { base, .. }
                    if !set.contains_key(base) && is_standard(base))
            })
            .map(|(id, _)| own_path(id).key("base").to_string())
            .collect();
        problems.extend(
            found
                .into_iter()
                .filter(|p| self.is_of_note(&p.code) && !elsewhere.contains(&p.path)),
        );
        for id in entries.names().filter(|id| !own.contains_key(*id)) {
            set.remove(id);
        }
        set.extend(own);
        set
    }

    /// Whether a problem with this code says something: one with the type does not if the keyset's
    /// face could not be read and another stands in for it.
    pub fn is_of_note(&self, code: &str) -> bool {
        self.sources.type_known || !matches!(code, "missing-glyph" | "ink-overflow")
    }

    /// The legend that a key names, `None` if it has a problem that has been reported.
    pub fn legend<'s>(
        &self,
        id: &str,
        legends: &'s KitLegends,
        options_known: bool,
    ) -> Result<Option<Cow<'s, Legend>>, Problem> {
        let unread = |id: &&str| self.sources.unread.contains(*id);
        if self.chain(id).iter().any(unread) {
            return Ok(None);
        }
        let set = &legends.set;
        let error = match find(set, id, legends.profile, self.context()) {
            Ok(legend) => return Ok(Some(legend)),
            Err(error) => error,
        };
        let entries = &self.sources.entries;
        if let Some(base) = self.root(id)
            && base != id
            && !set.contains_key(base)
            && is_standard(base)
        {
            let message =
                format!("'{id}' is built on '{base}', which this kit's options leave out");
            return Err(("unknown-base".into(), message));
        }
        let told = self.open
            || entries.contains(id)
            || set.is_empty()
            || (!options_known && is_standard(id));
        if told {
            return Ok(None);
        }
        let near = did_you_mean(id, set.keys().map(String::as_str)).unwrap_or_default();
        Err((error.code().into(), format!("{error}{near}")))
    }

    /// A legend, the one it is built on, the one that is built on, and so on.
    fn chain<'b>(&'b self, id: &'b str) -> Vec<&'b str> {
        let entries = &self.sources.entries;
        let mut chain = vec![id];
        let mut last = id;
        // There are no more steps than entries, unless they go in a circle.
        while let Some(LegendEntry::Extended { base, .. }) = entries.get(last)
            && base != last
            && chain.len() <= entries.len()
        {
            chain.push(base);
            last = base;
        }
        chain
    }

    /// The standard legend at the end of that, unless the last one is drawn from nothing.
    fn root<'b>(&'b self, id: &'b str) -> Option<&'b str> {
        let last = *self.chain(id).last()?;
        let drawn = matches!(
            self.sources.entries.get(last),
            Some(LegendEntry::Items { .. })
        );
        (!drawn).then_some(last)
    }

    /// The legends in which a key's own has a form that is not its kit's.
    pub fn in_form(
        &mut self,
        id: &str,
        form: ModifierForm,
        legends: &KitLegends,
    ) -> Result<KitLegends, LegendError> {
        let named = id.strip_prefix(TEXT).unwrap_or(id);
        if !self.root(named).is_some_and(has_icon) {
            let name = id.to_owned();
            return Err(LegendError::NoIcon { name });
        }
        // Here every modifier has the form. Only this key's is printed, so a kit needs no more than
        // one set for each form, whatever its keys ask for.
        let options = LegendOptions {
            mods: form,
            icons: Vec::new(),
            both: Vec::new(),
            ..legends.options.clone()
        };
        // Any problem in it is in the kit's own as well.
        let mut told = ValidationError::new();
        Ok(self.legends(&options, legends.profile, "", &mut told))
    }

    /// A form to print, shared by all the keys that print the same.
    pub fn share(&mut self, form: &Form) -> Arc<Form> {
        let start = form.items.first().map(|item| match &item.content {
            Content::Text(text) => text.text.clone(),
            Content::CondensedGlyph(glyph) => glyph.character.into(),
            Content::Icon(icon) => match &icon.icon {
                IconName::Builtin(icon) => icon.to_string(),
                IconName::Custom(name) => name.clone(),
            },
            Content::Art(_) => String::new(),
        });
        let start = (form.items.len(), start.unwrap_or_default());
        let alike = self.forms.entry(start).or_default();
        if let Some(known) = alike.iter().find(|known| ***known == *form) {
            return Arc::clone(known);
        }
        let form = Arc::new(form.clone());
        alike.push(Arc::clone(&form));
        form
    }
}

/// Whether some kit's standard legends have it: a script can bring its own.
fn is_standard(id: &str) -> bool {
    names().iter().any(|legend| legend.name == id)
}

fn own_path(id: &str) -> JsonPath {
    JsonPath::root().key("legends").key(id)
}
