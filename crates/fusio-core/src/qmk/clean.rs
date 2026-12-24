//! QMK reads its files with a JSON parser that forgives, so a few of them are not strict JSON.

/// The same JSON as strict as it has to be: without comments, without a comma behind the last
/// entry, and with the commas that are missing between two. Strings stay as they are, only an
/// escape that JSON does not have becomes the character that it is of. Lines stay where they are,
/// so an error in the rest has the line that it has in the file.
///
/// What is broken in another way stays broken.
pub fn clean(text: &[u8]) -> Vec<u8> {
    let mut out = Vec::with_capacity(text.len());
    // Where the last comma is, while nothing is behind it.
    let mut comma = None;
    // Whether a value has just ended, so that another one needs a comma first.
    let mut ended = false;
    let mut rest = text;
    while let Some(&first) = rest.first() {
        let length = match first {
            b'/' | b'#' if comment(rest) > 0 => {
                let length = comment(rest);
                out.extend(rest[..length].iter().filter(|&&byte| byte == b'\n'));
                rest = &rest[length..];
                continue;
            }
            b'"' => string(rest),
            b',' | b':' | b'{' | b'[' | b'}' | b']' => 1,
            _ if first.is_ascii_whitespace() => {
                out.push(first);
                rest = &rest[1..];
                continue;
            }
            _ => word(rest),
        };
        let is_end = matches!(first, b'}' | b']');
        if is_end && let Some(at) = comma {
            out[at] = b' ';
        }
        if ended && !is_end && !matches!(first, b',' | b':') {
            out.push(b',');
        }
        comma = (first == b',').then_some(out.len());
        ended = !matches!(first, b',' | b':' | b'{' | b'[');
        if first == b'"' {
            copy_string(&rest[..length], &mut out);
        } else {
            out.extend(&rest[..length]);
        }
        rest = &rest[length..];
    }
    out
}

/// How long the comment is that a text starts with, 0 if it starts with none.
fn comment(text: &[u8]) -> usize {
    let up_to = |end: &[u8]| text.windows(end.len()).position(|part| part == end);
    match text {
        [b'#', ..] | [b'/', b'/', ..] => up_to(b"\n").unwrap_or(text.len()),
        [b'/', b'*', inside @ ..] => {
            let end = inside.windows(2).position(|part| part == b"*/");
            end.map_or(text.len(), |end| end + 4)
        }
        _ => 0,
    }
}

/// How long the string is that a text starts with, with its quotes.
fn string(text: &[u8]) -> usize {
    let mut escaped = false;
    let end = text.iter().skip(1).position(|&byte| {
        let is_end = byte == b'"' && !escaped;
        escaped = byte == b'\\' && !escaped;
        is_end
    });
    end.map_or(text.len(), |end| end + 2)
}

/// Copies a string without the backslashes that escape nothing.
fn copy_string(text: &[u8], out: &mut Vec<u8>) {
    let mut bytes = text.iter().copied();
    while let Some(byte) = bytes.next() {
        if byte != b'\\' {
            out.push(byte);
        } else if let Some(escaped) = bytes.next() {
            if br#""\/bfnrtu"#.contains(&escaped) {
                out.push(byte);
            }
            out.push(escaped);
        }
    }
}

/// How long the number or the word is that a text starts with.
fn word(text: &[u8]) -> usize {
    let end = text
        .iter()
        .position(|byte| byte.is_ascii_whitespace() || br#",:{}[]"/#"#.contains(byte));
    end.unwrap_or(text.len()).max(1)
}

#[cfg(test)]
mod tests {
    use serde_json::{Value, json};

    use super::*;

    fn cleaned(text: &str) -> String {
        String::from_utf8(clean(text.as_bytes())).unwrap()
    }

    fn read(text: &str) -> Value {
        serde_json::from_str(&cleaned(text)).unwrap_or_else(|error| panic!("{text}: {error}"))
    }

    #[test]
    fn strict_json_stays_as_it_is() {
        let text =
            r#"{"a": [1, -2.5e3, true, null, {}], "b": {"c": "\"\\\/\b\u00e9 // # /* ,] é"}}"#;
        assert_eq!(cleaned(text), text);
    }

    #[test]
    fn comments_go() {
        assert_eq!(
            read("// one\n{\"a\": 1, # two\n\"b\"/* three\n , */: 2 // four\n}//"),
            json!({"a": 1, "b": 2})
        );
        assert_eq!(read("[1/* a */, 2/**/]"), json!([1, 2]));
    }

    #[test]
    fn strings_keep_what_looks_like_a_comment() {
        assert_eq!(
            read(r#"{"url": "https://a.b/#c", "d": "/* , ] */", "e": "\\"}//"#),
            json!({"url": "https://a.b/#c", "d": "/* , ] */", "e": "\\"})
        );
    }

    #[test]
    fn a_comma_behind_the_last_entry_goes() {
        assert_eq!(
            read("{\"a\": [1, 2,], \"b\": {\"c\": 3, // last\n},\n}"),
            json!({"a": [1, 2], "b": {"c": 3}})
        );
    }

    #[test]
    fn a_missing_comma_comes_back() {
        assert_eq!(
            read("{\"a\": [{\"b\": 1}\n{\"b\": 2}]\n\"c\": \"d\"\n\"e\": true\n\"f\": 1}"),
            json!({"a": [{"b": 1}, {"b": 2}], "c": "d", "e": true, "f": 1})
        );
    }

    #[test]
    fn a_backslash_that_escapes_nothing_goes() {
        assert_eq!(read(r#"["\'\"", "\|", "\\|"]"#), json!(["'\"", "|", "\\|"]));
    }

    #[test]
    fn lines_stay_where_they_are() {
        let text = "{ // one\n/* two\nthree */ \"a\": 1,\n}\n";
        let lines = |text: &str| text.matches('\n').count();
        assert_eq!(lines(&cleaned(text)), lines(text));
    }

    #[test]
    fn what_is_cut_off_or_no_json_stays_broken() {
        for text in [
            "",
            "{",
            "{\"a\": \"b",
            "[1, 2",
            "/* a",
            "\"\\",
            "{\"a\" 1}",
            "[,1]",
            "/",
        ] {
            let text = clean(text.as_bytes());
            assert!(serde_json::from_slice::<Value>(&text).is_err());
        }
    }
}
