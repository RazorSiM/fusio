//! What a key's labels say: which standard legend they are.
//!
//! The standard legends know best what they print, so labels are looked up by that: a `!` over a
//! `1` is what `1` prints, and `Back` what `Backspace` does. [`SPELLINGS`] and [`ICONS`] have only
//! what no legend is called or prints.

use std::collections::HashMap;
use std::collections::hash_map::Entry;

use crate::ValidationError;
use crate::profile::ProfileId;
use crate::schema::LegendOptions;
use crate::surface::InkChannel;
use crate::surface::legends::context::LegendContext;
use crate::surface::legends::model::{Content, Form};
use crate::surface::legends::standard::{TEXT, has_icon, names, script_sample, standard};
use crate::surface::legends::{ModifierForm, Script};

/// Labels have slots, three rows of three on a key's top from the top left on, and then those on its
/// front. This is the first on the front.
const FRONT: usize = 9;

/// Usual ways to write keys, without spaces and in lower case.
const SPELLINGS: &[(&str, &str)] = &[
    // The names that are only other names of a legend.
    ("control", "Ctrl"),
    ("return", "Enter"),
    ("del", "Delete"),
    ("ins", "Insert"),
    ("pgup", "Page Up"),
    ("pgdn", "Page Down"),
    ("prtsc", "Print Screen"),
    ("break", "Pause"),
    ("app", "Menu"),
    ("escape", "Esc"),
    ("bksp", "Backspace"),
    ("bkspc", "Backspace"),
    ("caps", "Caps Lock"),
    ("ent", "Enter"),
    ("entr", "Enter"),
    ("spacebar", "Space"),
    ("spc", "Space"),
    ("lshift", "Shift"),
    ("rshift", "Shift"),
    ("ctl", "Ctrl"),
    ("lctrl", "Ctrl"),
    ("rctrl", "Ctrl"),
    ("lalt", "Alt"),
    ("ralt", "Alt"),
    ("windows", "Win"),
    ("gui", "Win"),
    ("lwin", "Win"),
    ("rwin", "Win"),
    ("lgui", "Win"),
    ("rgui", "Win"),
    ("meta", "Super"),
    ("opt", "Option"),
    ("function", "Fn"),
    ("apps", "Menu"),
    ("application", "Menu"),
    ("contextmenu", "Menu"),
    ("pgdown", "Page Down"),
    ("pagedn", "Page Down"),
    ("prtscr", "Print Screen"),
    ("prtscn", "Print Screen"),
    ("prntscrn", "Print Screen"),
    ("printscrn", "Print Screen"),
    ("psc", "Print Screen"),
    ("prtscsysrq", "Print Screen"),
    ("prtscrsysrq", "Print Screen"),
    ("printscreensysrq", "Print Screen"),
    ("scroll", "Scroll Lock"),
    ("scrlk", "Scroll Lock"),
    ("scrlock", "Scroll Lock"),
    ("pausebreak", "Pause"),
    ("num", "Num Lock"),
    ("numlk", "Num Lock"),
    ("numlck", "Num Lock"),
    ("numpadenter", "Num Enter"),
    // Only a numpad has these alone on a key.
    ("*", "Num *"),
    ("÷", "Num /"),
    ("半/全", "Zenkaku"),
    ("半角/全角", "Zenkaku"),
    ("全角/半角", "Zenkaku"),
    ("한/영", "Han/Yeong"),
    ("한자", "Hanja"),
];

/// Characters that stand for a key.
const ICONS: &[(&str, &str)] = &[
    ("↑▲△⬆🡅", "Up"),
    ("↓▼▽⬇🡇", "Down"),
    ("←◀◁⬅🡄◄", "Left"),
    ("→▶▷➡🡆►", "Right"),
    ("⇧", "Shift"),
    ("⌃⎈", "Ctrl"),
    ("⌥", "Option"),
    ("⌘", "Command"),
    ("⎇", "Alt"),
    ("⊞❖", "Win"),
    ("⇪", "Caps Lock"),
    ("⇥↹⭾", "Tab"),
    ("⌫", "Backspace"),
    ("⌦", "Delete"),
    ("⎀", "Insert"),
    ("⎋", "Esc"),
    ("⏎↵↩⮐", "Enter"),
    ("⌤", "Num Enter"),
    ("⇭", "Num Lock"),
    ("⇞", "Page Up"),
    ("⇟", "Page Down"),
    ("↖⇱⤒", "Home"),
    ("↘⇲⤓", "End"),
    ("␣", "Space"),
    ("☰▤≣", "Menu"),
    ("⎙", "Print Screen"),
];

/// Words in the names of the editor's icon classes, such as `kb-logo-windows-8` and `fa-arrow-up`,
/// with a character for the same.
const ICON_CLASSES: &[(&str, char)] = &[
    ("windows", '⊞'),
    ("apple", '⌘'),
    ("command", '⌘'),
    ("option", '⌥'),
    ("shift", '⇧'),
    ("backspace", '⌫'),
    ("return", '⏎'),
    ("tab", '⇥'),
    ("up", '↑'),
    ("down", '↓'),
    ("left", '←'),
    ("right", '→'),
];

/// What the digits and the point of a numpad do without Num Lock.
const NAVIGATION: [&str; 10] = [
    "Home",
    "End",
    "Page Up",
    "Page Down",
    "Insert",
    "Delete",
    "Up",
    "Down",
    "Left",
    "Right",
];

/// The Greek capitals that look like the letter that they share a key with.
const LIKE_LATIN: &str = "ΕΤΥΙΟΑΗΚΖΧΒΝΜ";
const SMALL_KANA: &str = "ぁぃぅぇぉっゃゅょゎァィゥェォッャュョヮ";

/// One line on a key.
#[derive(Debug, Clone, PartialEq)]
pub struct Line {
    /// Its slot.
    pub slot: usize,
    text: String,
    writing: Writing,
    /// The legend that it is an icon of.
    icon: Option<&'static str>,
}

#[derive(Debug, Clone, Copy, PartialEq, Eq)]
enum Writing {
    Latin,
    Script(Script),
    /// Signs that several scripts have, and only they.
    Signs,
}

/// A key's lines, those on its top and the text of those on its front.
#[derive(Debug, Clone, Default, PartialEq)]
pub struct Lines {
    pub top: Vec<Line>,
    pub front: Vec<String>,
}

impl Lines {
    /// A key's labels as plain lines, in the order of their slots.
    pub fn new(labels: &[String]) -> Self {
        let mut lines = Self::default();
        for (slot, label) in labels.iter().enumerate() {
            for line in plain(label).lines() {
                let mut words = String::new();
                for word in line.split_whitespace() {
                    if slot < FRONT && icon(word).is_some() {
                        lines.top.push(Line::new(slot, word));
                    } else {
                        let space = if words.is_empty() { "" } else { " " };
                        words = words + space + word;
                    }
                }
                if words.is_empty() {
                    continue;
                }
                if slot < FRONT {
                    lines.top.push(Line::new(slot, &words));
                } else {
                    lines.front.push(words);
                }
            }
        }
        lines
    }

    /// Whether it is a letter of the Latin alphabet, whatever else is on it.
    fn is_letter(&self) -> bool {
        let latin = self.top.iter().find(|line| line.writing == Writing::Latin);
        latin.is_some_and(|line| {
            line.text.len() == 1 && line.text.as_bytes()[0].is_ascii_alphabetic()
        })
    }

    fn scripts(&self) -> impl Iterator<Item = Script> {
        self.top.iter().filter_map(|line| match line.writing {
            Writing::Script(script) => Some(script),
            Writing::Latin | Writing::Signs => None,
        })
    }
}

impl Line {
    fn new(slot: usize, text: &str) -> Self {
        Self {
            slot,
            text: text.to_owned(),
            writing: writing(text),
            icon: icon(text),
        }
    }
}

/// How a kit prints the sublegends of these keys: in the script that at least half of its letters
/// have, if they have no other. Else the scripts that are left out.
pub fn script_of(keys: &[Lines]) -> Result<LegendOptions, Vec<Script>> {
    let letters: Vec<&Lines> = keys.iter().filter(|lines| lines.is_letter()).collect();
    let with_script = letters
        .iter()
        .filter(|lines| lines.scripts().next().is_some());
    let mut scripts: Vec<Script> = letters.iter().flat_map(|lines| lines.scripts()).collect();
    scripts.sort_unstable();
    scripts.dedup();
    let script = match scripts.as_slice() {
        [] => return Ok(LegendOptions::default()),
        [script] if 2 * with_script.count() >= letters.len() => *script,
        _ => return Err(scripts),
    };
    let has = |characters: &str| {
        let lines = keys.iter().flat_map(|lines| &lines.top);
        let mut texts = lines.filter(|line| line.writing == Writing::Script(script));
        texts.any(|line| line.text.contains(|c| characters.contains(c)))
    };
    let kana = matches!(script, Script::Hiragana | Script::Katakana);
    Ok(LegendOptions {
        script: Some(match script {
            Script::Greek if has(LIKE_LATIN) => Script::GreekFull,
            script => script,
        }),
        small_kana: kana && has(SMALL_KANA),
        ..LegendOptions::default()
    })
}

/// What a key prints.
#[derive(Debug, Clone, PartialEq)]
pub struct Printed {
    /// The id of its legend.
    pub legend: String,
    /// How it prints, if the labels have an icon.
    pub form: Option<ModifierForm>,
    /// The slot of the legend's first label. `None`: it has none.
    pub slot: Option<usize>,
    /// The slot of its sublegend.
    pub sub: Option<usize>,
    /// Labels that it does not print.
    pub dropped: Vec<String>,
}

impl Printed {
    /// Only a legend, which no labels have said.
    pub fn only(legend: &str) -> Self {
        Self {
            legend: legend.to_owned(),
            form: None,
            slot: None,
            sub: None,
            dropped: Vec::new(),
        }
    }
}

/// The standard legends by what their keys are labelled with.
pub struct LegendIndex {
    /// By their names, other spellings and printed words, without spaces and in lower case.
    words: HashMap<String, String>,
    /// By the single characters that a key prints, one after the other.
    characters: HashMap<String, String>,
    /// Whether the kit has a script.
    script: bool,
}

impl LegendIndex {
    /// The legends of a kit with these options.
    pub fn new(options: &LegendOptions) -> Result<Self, ValidationError> {
        let set = standard(options, ProfileId::default(), &LegendContext::default(), "")?;
        let names: Vec<_> = names()
            .into_iter()
            .filter_map(|name| Some((set.get(&name.name)?, name.name)))
            .collect();
        let (mut words, mut characters) = (HashMap::new(), HashMap::new());
        for (spelling, id) in SPELLINGS {
            if set.contains_key(*id) {
                words.insert((*spelling).to_owned(), (*id).to_owned());
            }
        }
        for (_, name) in &names {
            words.entry(squash(name)).or_insert_with(|| name.clone());
        }
        let kana = options
            .script
            .filter(|s| matches!(s, Script::Hiragana | Script::Katakana));
        // Where two print the same, it is the first: ANSI's keys are before the others'.
        // With a Japanese kana script, JIS keys take precedence over international keys that have
        // no kana sublegend (such as `2 "` vs `JIS 2`), while ANSI keys stay first.
        for (legend, name) in &names {
            for texts in legend.forms().filter_map(texts) {
                let index = if is_characters(&texts) {
                    &mut characters
                } else {
                    &mut words
                };
                let text = squash(&texts.concat());
                match index.entry(text) {
                    Entry::Vacant(slot) => {
                        slot.insert(name.clone());
                    }
                    Entry::Occupied(mut slot)
                        if kana.is_some_and(|script| {
                            name.starts_with("JIS ") && script_sample(slot.get(), script).is_none()
                        }) =>
                    {
                        slot.insert(name.clone());
                    }
                    Entry::Occupied(_) => {}
                }
            }
        }
        Ok(Self {
            words,
            characters,
            script: options.script.is_some(),
        })
    }

    /// The legend that these lines are, one after the other.
    fn find(&self, lines: &[&Line]) -> Option<&str> {
        let texts: Vec<&str> = lines.iter().map(|line| line.text.as_str()).collect();
        let found = if is_characters(&texts) {
            let found = self.characters.get(&squash(&texts.concat()));
            found.or_else(|| {
                let turned: Vec<&str> = texts.iter().rev().copied().collect();
                self.characters.get(&squash(&turned.concat()))
            })
        } else {
            self.words.get(&squash(&texts.concat()))
        };
        found.map(String::as_str)
    }

    /// What a key with these lines prints.
    pub fn read(&self, lines: &Lines) -> Printed {
        let of = |writing: fn(Writing) -> bool| -> Vec<&Line> {
            lines
                .top
                .iter()
                .filter(|line| writing(line.writing))
                .collect()
        };
        let all = of(|_| true);
        let latin = of(|writing| writing == Writing::Latin);
        let sub = of(|writing| writing != Writing::Latin);

        let (legend, used) = self.main(&all, &latin);
        // The kit prints its script's sublegend, whichever the file has.
        let as_sub = |line: &&Line| self.script && line.writing != Writing::Latin;
        let is_dropped = |line: &&&Line| !used.contains(line) && !as_sub(line);
        let dropped = all.iter().filter(is_dropped).map(|line| line.text.clone());
        let icons = used.iter().filter(|line| line.icon.is_some()).count();
        let form = match icons {
            0 => None,
            _ if !has_icon(&legend) => None,
            _ if icons == used.len() => Some(ModifierForm::Icon),
            _ => Some(ModifierForm::Both),
        };
        let sub = sub.iter().find(|line| self.script && !used.contains(line));
        Printed {
            form,
            slot: used.first().map(|line| line.slot),
            sub: sub.map(|line| line.slot),
            dropped: dropped.chain(lines.front.iter().cloned()).collect(),
            legend,
        }
    }

    /// A key's legend, and the lines that say so.
    fn main<'l>(&self, all: &[&'l Line], latin: &[&'l Line]) -> (String, Vec<&'l Line>) {
        if all.is_empty() {
            return ("Blank".to_owned(), Vec::new());
        }
        // The words of Japanese and Korean keys are in their script.
        if let Some(id) = self.find(all) {
            return (id.to_owned(), all.to_vec());
        }
        if let [a, b] = latin
            && let Some(digit) = self.numpad_digit(a, b).or_else(|| self.numpad_digit(b, a))
        {
            return (digit, latin.to_vec());
        }
        let icons = latin.iter().filter(|line| line.icon.is_some());
        let words: Vec<&Line> = latin
            .iter()
            .filter(|line| line.icon.is_none())
            .copied()
            .collect();
        // As many of the lines as say something together, from the first one on. A letter does
        // alone, but a sign or a digit with another one is a pair, known or not.
        let is_pair = words.len() > 1
            && is_characters(&[&words[0].text, &words[1].text])
            && !words[0].text.contains(char::is_alphabetic);
        let least = if is_pair { 2 } else { 1 };
        let mut starts = (least..=words.len()).rev().map(|count| &words[..count]);
        if let Some((id, used)) = starts.find_map(|start| Some((self.find(start)?, start))) {
            let icon = icons.filter(|line| line.icon == Some(id)).copied();
            return (id.to_owned(), icon.chain(used.iter().copied()).collect());
        }
        if let Some(line) = icons.copied().next()
            && let Some(id) = line.icon
        {
            return (id.to_owned(), vec![line]);
        }
        let own = if words.is_empty() {
            all.to_vec()
        } else {
            words
        };
        let texts: Vec<&str> = own.iter().map(|line| line.text.as_str()).collect();
        (format!("{TEXT}{}", texts.join("\n")), own)
    }

    /// The numpad's digit or point, if the other line is what the key does without Num Lock.
    fn numpad_digit(&self, digit: &Line, other: &Line) -> Option<String> {
        let other = other.icon.or_else(|| self.find(&[other]))?;
        let is_digit = matches!(digit.text.as_str(), "." | "00")
            || matches!(digit.text.as_bytes(), [b'0'..=b'9']);
        (is_digit && NAVIGATION.contains(&other)).then(|| format!("Num {}", digit.text))
    }
}

/// The texts that a form prints in the legend's ink, if it prints nothing else.
fn texts(form: &Form) -> Option<Vec<String>> {
    let items = form.items.iter();
    let own = items.filter(|item| item.ink == InkChannel::Legend);
    let texts = own.map(|item| match &item.content {
        Content::Text(text) => Some(text.text.clone()),
        Content::CondensedGlyph(glyph) => Some(glyph.character.to_string()),
        Content::Icon(_) | Content::Art(_) => None,
    });
    let texts: Vec<String> = texts.collect::<Option<_>>()?;
    (!texts.is_empty()).then_some(texts)
}

/// Whether these are several texts of a single character each, as on the keys of the number row.
/// They are no word together: an F over a 1 is not F1.
fn is_characters<T: AsRef<str>>(texts: &[T]) -> bool {
    texts.len() > 1 && texts.iter().all(|text| text.as_ref().chars().count() == 1)
}

fn squash(text: &str) -> String {
    let characters = text.chars().filter(|c| !c.is_whitespace());
    characters.flat_map(char::to_lowercase).collect()
}

/// The key that a text is an icon of.
fn icon(text: &str) -> Option<&'static str> {
    // Some systems ask for the coloured or the plain picture with one more character.
    let mut characters = text
        .chars()
        .filter(|c| !matches!(c, '\u{fe0e}' | '\u{fe0f}'));
    let (Some(character), None) = (characters.next(), characters.next()) else {
        return None;
    };
    let mut icons = ICONS.iter();
    icons.find_map(|(characters, id)| characters.contains(character).then_some(*id))
}

/// What a text is written in, by its first character that is in one script only.
fn writing(text: &str) -> Writing {
    let script = |character: char| match character {
        '\u{3041}'..='\u{3096}' => Some(Script::Hiragana),
        '\u{30a1}'..='\u{30fa}' | '\u{ff66}'..='\u{ff9d}' => Some(Script::Katakana),
        '\u{1100}'..='\u{11ff}' | '\u{3130}'..='\u{318f}' | '\u{ac00}'..='\u{d7af}' => {
            Some(Script::Hangul)
        }
        '\u{0400}'..='\u{04ff}' => Some(Script::Cyrillic),
        '\u{0370}'..='\u{03ff}' => Some(Script::Greek),
        _ => None,
    };
    let is_sign = |c: char| matches!(c, '\u{3001}'..='\u{303f}' | '\u{3099}'..='\u{30ff}' | '№');
    if let Some(script) = text.chars().find_map(script) {
        Writing::Script(script)
    } else if text.contains(is_sign) {
        Writing::Signs
    } else {
        Writing::Latin
    }
}

// ------------------------------------------------------------------------------------- markup

/// A label without its HTML: a line break for `<br>`, a character for an icon, and those that are
/// written as `&...;`.
fn plain(label: &str) -> String {
    let mut out = String::with_capacity(label.len());
    let mut rest = label;
    while let Some(at) = rest.find(['<', '&']) {
        out.push_str(&rest[..at]);
        rest = &rest[at..];
        let taken = if rest.starts_with('<') {
            tag(rest, &mut out)
        } else {
            entity(rest, &mut out)
        };
        // A sign that is only itself.
        let taken = taken.unwrap_or_else(|| {
            out.push_str(&rest[..1]);
            1
        });
        rest = &rest[taken..];
    }
    out.push_str(rest);
    out
}

/// Print what the tag that `text` starts with stands for, and say how long it is.
fn tag(text: &str, out: &mut String) -> Option<usize> {
    let end = text.find('>')?;
    let tag = &text[1..end];
    if !tag.starts_with(|c: char| c.is_ascii_alphabetic() || c == '/') {
        return None;
    }
    let tag = tag.to_ascii_lowercase();
    if tag.starts_with("br") {
        out.push('\n');
    } else if let Some((_, class)) = tag.split_once("class=") {
        let words = class.split(|c: char| !c.is_ascii_alphabetic());
        let icon = words
            .filter_map(|word| ICON_CLASSES.iter().find(|(known, _)| *known == word))
            .map(|(_, icon)| *icon);
        // Apart from the text beside it.
        out.extend(icon.take(1).flat_map(|icon| [' ', icon, ' ']));
    }
    Some(end + 1)
}

/// Print the character that `text` starts with the code of, and say how long that is.
fn entity(text: &str, out: &mut String) -> Option<usize> {
    let end = text.find(';')?;
    let name = &text[1..end];
    let character = if let Some(code) = name.strip_prefix('#') {
        let hex = code.strip_prefix(['x', 'X']);
        let code = hex.map_or_else(|| code.parse(), |hex| u32::from_str_radix(hex, 16));
        char::from_u32(code.ok()?)?
    } else {
        match name {
            "amp" => '&',
            "lt" => '<',
            "gt" => '>',
            "quot" => '"',
            "apos" => '\'',
            "nbsp" => ' ',
            "uarr" => '↑',
            "darr" => '↓',
            "larr" => '←',
            "rarr" => '→',
            _ => return None,
        }
    };
    out.push(character);
    Some(end + 1)
}

#[cfg(test)]
mod tests {
    use super::*;

    fn printed(labels: &[(usize, &str)], index: &LegendIndex) -> Printed {
        let mut slots = vec![String::new(); 12];
        for (slot, label) in labels {
            (*label).clone_into(&mut slots[*slot]);
        }
        index.read(&Lines::new(&slots))
    }

    fn latin() -> LegendIndex {
        LegendIndex::new(&LegendOptions::default()).unwrap()
    }

    #[test]
    fn every_spelling_and_icon_is_of_a_standard_legend() {
        let known: Vec<String> = names().into_iter().map(|name| name.name).collect();
        for (spelling, id) in SPELLINGS.iter().chain(ICONS) {
            assert!(known.iter().any(|name| name == id), "{id}");
            assert!(ICONS.contains(&(*spelling, *id)) || squash(spelling) == *spelling);
        }
        for (class, character) in ICON_CLASSES {
            assert!(icon(&character.to_string()).is_some(), "{class}");
        }
    }

    #[test]
    fn single_labels_are_words_in_any_spelling() {
        let index = latin();
        for (label, id) in [
            ("q", "Q"),
            ("Caps Lock", "Caps Lock"),
            ("CapsLock", "Caps Lock"),
            ("caps<br>lock", "Caps Lock"),
            ("Bksp", "Backspace"),
            ("Back Space", "Backspace"),
            ("PgUp", "Page Up"),
            ("Pg Dn", "Page Down"),
            ("PrtSc", "Print Screen"),
            ("Super", "Super"),
            ("Return", "Enter"),
            ("Alt Gr", "AltGr"),
            ("F13", "F13"),
            ("[", "["),
            ("5", "5"),
            ("+", "Num +"),
            ("*", "Num *"),
            ("×", "Num *"),
            ("&larr;", "Left"),
            ("&#x2191;", "Up"),
            ("<b>Tab</b>", "Tab"),
            ("変換", "Henkan"),
            ("かな", "Kana Mac"),
            ("Ä", "Ä"),
            ("Macro 1", "text:Macro 1"),
            ("!", "text:!"),
            ("a < b", "text:a < b"),
        ] {
            assert_eq!(printed(&[(0, label)], &index).legend, id, "{label}");
        }
        assert_eq!(printed(&[], &index).legend, "Blank");
    }

    type Labels = &'static [(usize, &'static str)];

    #[test]
    fn labels_together_are_what_a_key_prints() {
        let index = latin();
        let cases: [(Labels, &str, &[&str]); 18] = [
            (&[(0, "!"), (6, "1")], "1", &[]),
            // The other way up it is the same key.
            (&[(0, "1"), (6, "!")], "1", &[]),
            (&[(0, "5"), (6, "%")], "5", &[]),
            (&[(0, "<"), (6, ",")], ",", &[]),
            (&[(0, "|"), (6, "\\")], "\\", &[]),
            (&[(0, "/"), (6, "7"), (8, "{")], "7 / {", &[]),
            (&[(0, "/"), (6, "7")], "7 /", &[]),
            (&[(0, "Q"), (8, "@")], "Q @", &[]),
            (&[(0, "\""), (6, "2")], "2 \"", &[]),
            (&[(0, "`"), (6, "@")], "JIS @", &[]),
            (&[(0, "Caps"), (6, "Lock")], "Caps Lock", &[]),
            (&[(0, "Pause"), (6, "Break")], "Pause", &[]),
            (&[(0, "7"), (6, "Home")], "Num 7", &[]),
            (&[(0, "8"), (6, "↑")], "Num 8", &[]),
            (&[(0, "."), (6, "Del")], "Num .", &[]),
            // No key has these two.
            (&[(0, "~"), (6, "7")], "text:~\n7", &[]),
            // Not F1.
            (&[(0, "F"), (6, "1")], "F", &["1"]),
            (
                &[(0, "!"), (6, "1"), (8, "F1"), (10, "Mute")],
                "1",
                &["F1", "Mute"],
            ),
        ];
        for (labels, id, dropped) in cases {
            let printed = printed(labels, &index);
            assert_eq!(printed.legend, id, "{labels:?}");
            assert_eq!(printed.dropped, dropped, "{labels:?}");
            assert_eq!(printed.slot, Some(0), "{labels:?}");
        }
        let own = printed(&[(0, "Vol"), (6, "Up!")], &index);
        assert_eq!(own.legend, "text:Vol\nUp!");
    }

    #[test]
    fn icons_print_as_icons() {
        let index = latin();
        for (label, id, form) in [
            ("⌘", "Command", Some(ModifierForm::Icon)),
            ("⇧ Shift", "Shift", Some(ModifierForm::Both)),
            ("⌥\u{fe0e}", "Option", Some(ModifierForm::Icon)),
            (
                "<i class='kb kb-logo-windows-8'></i>",
                "Win",
                Some(ModifierForm::Icon),
            ),
            (
                "<i class=\"fa fa-windows\"></i> Win",
                "Win",
                Some(ModifierForm::Both),
            ),
            // An arrow is always one, and Esc never.
            ("▲", "Up", None),
            ("⎋", "Esc", None),
            ("Shift", "Shift", None),
        ] {
            let printed = printed(&[(0, label)], &index);
            assert_eq!(
                (printed.legend.as_str(), printed.form),
                (id, form),
                "{label}"
            );
            assert_eq!(printed.dropped, Vec::<String>::new(), "{label}");
        }
    }

    fn lines(labels: &[(usize, &str)]) -> Lines {
        let mut slots = vec![String::new(); 12];
        for (slot, label) in labels {
            (*label).clone_into(&mut slots[*slot]);
        }
        Lines::new(&slots)
    }

    #[test]
    fn sublegends_in_one_script_are_the_kits() {
        let key = |latin, sub| lines(&[(0, latin), (8, sub)]);
        let script = |keys: &[Lines]| script_of(keys).map(|o| (o.script, o.small_kana));
        let plain = || lines(&[(0, "Q")]);
        assert_eq!(script(&[plain()]), Ok((None, false)));
        assert_eq!(
            script(&[key("Q", "た"), key("W", "て"), plain()]),
            Ok((Some(Script::Hiragana), false))
        );
        let small = lines(&[(0, "#"), (6, "3"), (2, "ぁ"), (8, "あ")]);
        assert_eq!(
            script(&[key("Q", "た"), small]),
            Ok((Some(Script::Hiragana), true))
        );
        assert_eq!(script(&[key("Q", "ㅂ")]), Ok((Some(Script::Hangul), false)));
        assert_eq!(script(&[key("S", "Σ")]), Ok((Some(Script::Greek), false)));
        assert_eq!(
            script(&[key("S", "Σ"), key("E", "Ε")]),
            Ok((Some(Script::GreekFull), false))
        );
        // On one key of several, or in two scripts, it is not a kit's.
        assert_eq!(
            script(&[key("M", "μ"), plain(), plain()]),
            Err(vec![Script::Greek])
        );
        assert_eq!(
            script(&[key("Q", "た"), key("W", "Ц")]),
            Err(vec![Script::Hiragana, Script::Cyrillic])
        );
    }

    #[test]
    fn a_kits_script_does_not_get_in_the_way() {
        let options = LegendOptions {
            script: Some(Script::Hiragana),
            ..LegendOptions::default()
        };
        let index = LegendIndex::new(&options).unwrap();
        for (labels, id) in [
            ([(0, "`"), (6, "@"), (8, "゛")], "JIS @"),
            ([(0, "{"), (6, "["), (8, "「")], "["),
            ([(0, "!"), (6, "1"), (8, "ぬ")], "1"),
        ] {
            let printed = printed(&labels, &index);
            assert_eq!((printed.legend.as_str(), printed.sub), (id, Some(8)));
            assert_eq!(printed.dropped, Vec::<String>::new());
        }
        let without = printed(&[(0, "Q"), (8, "た")], &latin());
        assert_eq!(
            (without.sub, without.dropped),
            (None, vec!["た".to_owned()])
        );
    }

    #[test]
    fn japanese_kana_scripts_prefer_jis_legends_over_international() {
        for (script, cases) in [
            (
                Script::Hiragana,
                [
                    ([(0, "\""), (6, "2"), (8, "ふ")], "JIS 2"),
                    ([(0, "&"), (6, "6"), (8, "お")], "JIS 6"),
                    ([(0, "("), (6, "8"), (8, "ゆ")], "JIS 8"),
                    ([(0, ")"), (6, "9"), (8, "よ")], "JIS 9"),
                    ([(0, "="), (6, "-"), (8, "ほ")], "JIS -"),
                ],
            ),
            (
                Script::Katakana,
                [
                    ([(0, "\""), (6, "2"), (8, "フ")], "JIS 2"),
                    ([(0, "&"), (6, "6"), (8, "オ")], "JIS 6"),
                    ([(0, "("), (6, "8"), (8, "ユ")], "JIS 8"),
                    ([(0, ")"), (6, "9"), (8, "ヨ")], "JIS 9"),
                    ([(0, "="), (6, "-"), (8, "ホ")], "JIS -"),
                ],
            ),
        ] {
            let options = LegendOptions {
                script: Some(script),
                ..LegendOptions::default()
            };
            let index = LegendIndex::new(&options).unwrap();
            for (labels, expected) in cases {
                let printed = printed(&labels, &index);
                assert_eq!(
                    (printed.legend.as_str(), printed.sub),
                    (expected, Some(8)),
                    "{script:?} {labels:?}"
                );
                assert_eq!(
                    printed.dropped,
                    Vec::<String>::new(),
                    "{script:?} {labels:?}"
                );
            }
        }
        // Without a Japanese script, international legends stay preferred over JIS.
        assert_eq!(printed(&[(0, "\""), (6, "2")], &latin()).legend, "2 \"");
    }
}
