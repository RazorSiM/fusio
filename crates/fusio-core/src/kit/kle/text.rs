//! The text of a KLE file as JSON values.
//!
//! The editor downloads strict JSON. Its Raw data tab shows the same rows without the outer
//! brackets, and with keys that need no quotes: `[{w:1.5},"Tab","Q"],`.

use serde_json::Value;

/// Why a text is no KLE file.
#[derive(Debug, Clone, PartialEq, Eq)]
pub enum NotRows {
    /// It cannot be read at all. What is wrong, and the line.
    Unreadable(String),
    /// It is JSON of something else.
    Other,
}

/// The rows of a KLE file, with its metadata before them if it has any.
pub fn rows(text: &str) -> Result<Vec<Value>, NotRows> {
    let text = text.trim_start_matches('\u{feff}');
    let rows = match serde_json::from_str(text) {
        Ok(Value::Array(rows)) => rows,
        Ok(_) => return Err(NotRows::Other),
        Err(_) => {
            // In brackets of their own, rows side by side are a list. One that was there is then
            // the only entry.
            let strict = format!("[{}]", to_strict(text));
            let mut rows: Vec<Value> = serde_json::from_str(&strict).map_err(|error| {
                let line = error.line();
                let message = error.to_string();
                let what = message.split(" at line ").next().unwrap_or_default();
                NotRows::Unreadable(format!("{what}, on line {line}"))
            })?;
            match rows.as_mut_slice() {
                [Value::Array(inner)] if !is_row(inner) => std::mem::take(inner),
                _ => rows,
            }
        }
    };
    Ok(if is_row(&rows) {
        vec![Value::Array(rows)]
    } else {
        rows
    })
}

/// Whether a list is a row of keys, not a list of rows.
fn is_row(list: &[Value]) -> bool {
    list.iter().any(Value::is_string) && !list.iter().any(Value::is_array)
}

/// The editor's raw data as strict JSON, on the same lines: names in quotes, strings in double
/// quotes, no comma after the last entry.
fn to_strict(text: &str) -> String {
    let mut out = String::with_capacity(text.len() * 5 / 4);
    let mut rest = text;
    while let Some(first) = rest.chars().next() {
        let taken = match first {
            '"' | '\'' => copy_string(rest, first, &mut out),
            '_' | '$' | 'a'..='z' | 'A'..='Z' => copy_word(rest, &mut out),
            ',' => {
                let next = rest[1..].trim_start();
                if !(next.is_empty() || next.starts_with([']', '}'])) {
                    out.push(',');
                }
                1
            }
            _ => {
                out.push(first);
                first.len_utf8()
            }
        };
        rest = &rest[taken..];
    }
    out
}

/// Copy the string that `text` starts with, in double quotes, and say how long it was.
fn copy_string(text: &str, quote: char, out: &mut String) -> usize {
    out.push('"');
    let mut characters = text.char_indices().skip(1);
    while let Some((at, character)) = characters.next() {
        match character {
            _ if character == quote => {
                out.push('"');
                return at + 1;
            }
            '\\' => match characters.next() {
                Some((_, '\'')) => out.push('\''),
                Some((_, escaped)) => out.extend(['\\', escaped]),
                None => out.push('\\'),
            },
            '"' => out.push_str("\\\""),
            _ => out.push(character),
        }
    }
    text.len()
}

/// Copy the word that `text` starts with, in quotes if it is the name of a property.
fn copy_word(text: &str, out: &mut String) -> usize {
    let is_part = |c: char| c.is_ascii_alphanumeric() || c == '_' || c == '$';
    let end = text.find(|c| !is_part(c)).unwrap_or(text.len());
    let (word, after) = text.split_at(end);
    if after.trim_start().starts_with(':') {
        out.push('"');
        out.push_str(word);
        out.push('"');
    } else {
        out.push_str(word);
    }
    end
}

#[cfg(test)]
mod tests {
    use serde_json::json;

    use super::*;

    #[test]
    fn raw_data_and_a_download_are_the_same_rows() {
        let strict = r#"[{"name": "Two"}, ["Q", {"w": 1.5}, "\"\n'"], [{"x": 0.25}, "A"]]"#;
        let expected = json!([{"name": "Two"}, ["Q", {"w": 1.5}, "\"\n'"], [{"x": 0.25}, "A"]]);
        assert_eq!(rows(strict).unwrap(), *expected.as_array().unwrap());
        for raw in [
            r#"{name:"Two"},["Q",{w:1.5},"\"\n'"],[{x:0.25},"A"]"#,
            r#"[{name : 'Two',}, ['Q', {w:1.5}, '"\n\''], [{x:0.25}, "A",],],"#,
        ] {
            assert_eq!(rows(raw).unwrap(), *expected.as_array().unwrap(), "{raw}");
        }
    }

    #[test]
    fn a_single_row_needs_no_list_around_it() {
        let expected = vec![json!([{"w": 2}, "Q"])];
        for text in [
            r#"[{"w": 2}, "Q"]"#,
            r#"[{w:2},"Q"]"#,
            r#"[[{w:2},"Q"]]"#,
            r#"{w:2},"Q""#,
        ] {
            assert_eq!(rows(text).unwrap(), expected, "{text}");
        }
    }

    #[test]
    fn what_is_no_list_of_rows_is_told_apart() {
        assert_eq!(rows(r#"{"keys": []}"#), Err(NotRows::Other));
        assert_eq!(rows("7"), Err(NotRows::Other));
        let NotRows::Unreadable(message) = rows("[\"Q\",\n{w:NaN},\"W\"]").unwrap_err() else {
            panic!("it reads as JSON");
        };
        assert!(message.ends_with("on line 2"), "{message}");
        assert_eq!(rows("  "), Ok(Vec::new()));
    }
}
