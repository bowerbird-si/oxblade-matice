//! PHP arrays without PHP: what `json_decode(…, true)`, `array_merge`, `Arr::get`, `Arr::set`,
//! `Arr::forget` and `json_encode` do to the translation tree, reproduced on an ordered list of
//! keyed values.
//!
//! PHP turns canonical decimal object keys into integer keys, keeps string keys in the order of
//! their first insertion, renumbers integer keys where `array_merge` runs, and prints an array as
//! a JSON array only when its keys are exactly `0..n-1` in order. Translation files are JSON on
//! both sides, so every rule below is fixed by the PHP fixtures.

use std::borrow::Cow;
use std::fmt;
use std::fmt::Write as _;

use crate::{Error, Result};

/// The key of an entry in a translation tree. PHP: `int|string`, as `json_decode(…, true)` and
/// directory names give it.
#[derive(Clone, Debug, PartialEq, Eq, Hash)]
#[non_exhaustive]
pub enum Key {
    /// An integer key: a canonical decimal object key, or the position of a list element.
    Int(i64),
    /// A string key.
    Str(String),
}

impl Key {
    /// The key as text: PHP prints an integer key as its digits.
    pub fn as_text(&self) -> Cow<'_, str> {
        match self {
            Self::Int(int) => Cow::Owned(int.to_string()),
            Self::Str(text) => Cow::Borrowed(text),
        }
    }
}

impl fmt::Display for Key {
    fn fmt(&self, out: &mut fmt::Formatter<'_>) -> fmt::Result {
        match self {
            Self::Int(int) => write!(out, "{int}"),
            Self::Str(text) => out.write_str(text),
        }
    }
}

/// A value in a translation tree. PHP: what `json_decode(…, true)` gives: an array, a string, an
/// int, a float, a bool or `null`.
#[derive(Clone, Debug, PartialEq)]
#[non_exhaustive]
pub enum Value {
    /// PHP: `null`.
    Null,
    /// PHP: `bool`.
    Bool(bool),
    /// PHP: `int`.
    Int(i64),
    /// PHP: `float`.
    Float(f64),
    /// PHP: a UTF-8 string.
    Str(String),
    /// PHP: an array, in order. An empty array prints as `[]`.
    Array(Vec<(Key, Value)>),
}

impl Value {
    /// The entries of an array, or `None` for every other value.
    pub fn as_array(&self) -> Option<&[(Key, Value)]> {
        match self {
            Self::Array(entries) => Some(entries),
            _ => None,
        }
    }
}

/// A PHP array.
pub(crate) type Array = Vec<(Key, Value)>;

/// The key PHP stores a string key under: canonical decimal strings in the range of an integer
/// become integer keys. `"-0"`, `"+1"` and `"01"` stay strings.
pub(crate) fn key(text: &str) -> Key {
    match integer_key(text) {
        Some(int) => Key::Int(int),
        None => Key::Str(text.to_owned()),
    }
}

fn integer_key(text: &str) -> Option<i64> {
    let digits = text.strip_prefix('-').unwrap_or(text);
    if digits.is_empty() || (digits.len() > 1 && digits.starts_with('0')) {
        return None;
    }
    if !digits.bytes().all(|byte| byte.is_ascii_digit()) {
        return None;
    }
    if digits == "0" && text.starts_with('-') {
        return None;
    }
    text.parse().ok()
}

fn position(entries: &Array, text: &str) -> Option<usize> {
    let wanted = key(text);
    entries.iter().position(|(found, _)| *found == wanted)
}

/// `$array[$key] ?? null` for an array: the value, even when it is `null`.
pub(crate) fn get<'a>(entries: &'a Array, text: &str) -> Option<&'a Value> {
    position(entries, text).map(|index| &entries[index].1)
}

/// `isset($array[$key])`: the key exists and the value is not `null`.
fn isset(entries: &Array, text: &str) -> bool {
    get(entries, text).is_some_and(|value| !matches!(value, Value::Null))
}

/// `$array[$key] = $value`: replaces the value in place, or appends the key.
pub(crate) fn insert(entries: &mut Array, text: &str, value: Value) {
    match position(entries, text) {
        Some(index) => entries[index].1 = value,
        None => entries.push((key(text), value)),
    }
}

/// `unset($array[$key])`. Returns whether the key existed.
fn remove(entries: &mut Array, text: &str) -> bool {
    match position(entries, text) {
        Some(index) => {
            entries.remove(index);
            true
        }
        None => false,
    }
}

/// `array_merge($first, $second)`: string keys keep the position of their first insertion and take
/// the later value; integer keys are renumbered from 0 in order of appearance.
pub(crate) fn merge(first: &[(Key, Value)], second: &[(Key, Value)]) -> Array {
    let mut merged = Vec::with_capacity(first.len() + second.len());
    let mut next = 0;
    for (entry, value) in first.iter().chain(second) {
        match entry {
            Key::Int(_) => {
                merged.push((Key::Int(next), value.clone()));
                next += 1;
            }
            Key::Str(text) => insert(&mut merged, text, value.clone()),
        }
    }
    merged
}

/// What `json_decode($json, true)` gives, checked for the two values PHP accepts and this crate
/// does not: a `__proto__` key, and a number that is not finite.
pub(crate) fn from_json(json: &serde_json::Value, path: &std::path::Path) -> Result<Value> {
    match json {
        serde_json::Value::Null => Ok(Value::Null),
        serde_json::Value::Bool(value) => Ok(Value::Bool(*value)),
        serde_json::Value::Number(number) => Ok(number
            .as_i64()
            .map_or_else(|| Value::Float(number.as_f64().unwrap_or(f64::NAN)), Value::Int)),
        serde_json::Value::String(text) => Ok(Value::Str(text.clone())),
        serde_json::Value::Array(items) => items
            .iter()
            .map(|item| from_json(item, path))
            .collect::<Result<Vec<_>>>()
            .map(|values| {
                Value::Array(
                    values
                        .into_iter()
                        .enumerate()
                        .map(|(index, value)| (Key::Int(index as i64), value))
                        .collect(),
                )
            }),
        serde_json::Value::Object(fields) => fields
            .iter()
            .map(|(text, item)| {
                if text == "__proto__" {
                    return Err(Error::ReservedKey {
                        path: path.to_path_buf(),
                    });
                }
                Ok((key(text), from_json(item, path)?))
            })
            .collect::<Result<Vec<_>>>()
            .map(Value::Array),
    }
}

/// Whether a tree holds a `__proto__` key, wherever it came from: a JSON file, a folder or file
/// name, or a path of `only`. Walks with a stack, whatever the depth.
pub(crate) fn has_reserved_key(root: &Array) -> bool {
    let mut stack = vec![root];
    while let Some(entries) = stack.pop() {
        for (key, value) in entries {
            if matches!(key, Key::Str(text) if text == "__proto__") {
                return true;
            }
            if let Value::Array(inner) = value {
                stack.push(inner);
            }
        }
    }
    false
}

/// Laravel's `Arr::get($array, $key)`: the exact key first, then the dot path. `None` is PHP's
/// `null` default.
pub(crate) fn arr_get<'a>(root: &'a Array, path: &str) -> Option<&'a Value> {
    get(root, path).or_else(|| walk(root, &dot_segments(path)))
}

/// Laravel's `Arr::set($array, $key, $value)`: always walks the dot path and replaces a parent
/// that is missing, `null` or not an array with a new array.
pub(crate) fn arr_set(root: &mut Array, path: &str, value: Value) {
    set_path(root, &dot_segments(path), value)
}

/// Laravel's `Arr::forget($array, $key)`: the exact key first, then the dot path. Integer keys
/// keep their gaps.
pub(crate) fn arr_forget(root: &mut Array, path: &str) {
    if !remove(root, path) {
        forget_path(root, &dot_segments(path));
    }
}

fn dot_segments(path: &str) -> Vec<String> {
    path.split('.').map(str::to_owned).collect()
}

/// `Arr::get` along known segments, without the exact-key shortcut a dot path has at the root.
pub(crate) fn walk<'a>(root: &'a Array, segments: &[String]) -> Option<&'a Value> {
    let (last, parents) = segments.split_last()?;
    let mut node = root;
    for segment in parents {
        node = match get(node, segment)? {
            Value::Array(entries) => entries,
            _ => return None,
        };
    }
    get(node, last)
}

/// `Arr::set` along known segments: a parent that is missing, `null` or not an array becomes a
/// new array.
pub(crate) fn set_path(root: &mut Array, segments: &[String], value: Value) {
    let Some((last, parents)) = segments.split_last() else {
        return;
    };
    let mut node = root;
    for segment in parents {
        let index = match position(node, segment) {
            Some(index) => index,
            None => {
                node.push((key(segment), Value::Array(Vec::new())));
                node.len() - 1
            }
        };
        if !matches!(node[index].1, Value::Array(_)) {
            node[index].1 = Value::Array(Vec::new());
        }
        node = match &mut node[index].1 {
            Value::Array(entries) => entries,
            _ => return,
        };
    }
    insert(node, last, value);
}

fn get_mut<'a>(entries: &'a mut Array, text: &str) -> Option<&'a mut Value> {
    let wanted = key(text);
    entries
        .iter_mut()
        .find(|(found, _)| *found == wanted)
        .map(|(_, value)| value)
}

/// `Arr::forget` along known segments: stops at a parent that is missing or `null`.
pub(crate) fn forget_path(root: &mut Array, segments: &[String]) {
    let Some((last, parents)) = segments.split_last() else {
        return;
    };
    let mut node = root;
    for segment in parents {
        if !isset(node, segment) {
            return;
        }
        node = match get_mut(node, segment) {
            Some(Value::Array(entries)) => entries,
            _ => return,
        };
    }
    remove(node, last);
}

/// `json_encode($value)` with PHP's default flags: `"`, `\`, `/` and the control characters are
/// escaped, every character above ASCII becomes `\uXXXX`, an array prints as a JSON array only
/// for the keys `0..n-1` in order, and floats follow `serialize_precision = -1`.
///
/// One difference from PHP: the `<` of `<!--` and of `<script` followed by whitespace, `/` or `>`
/// is written `\u003C`, because together inside a script element those two sequences stop the
/// element's own `</script>` from ending it.
pub(crate) fn json_encode(value: &Value, out: &mut String) {
    match value {
        Value::Null => out.push_str("null"),
        Value::Bool(true) => out.push_str("true"),
        Value::Bool(false) => out.push_str("false"),
        Value::Int(int) => out.push_str(&int.to_string()),
        Value::Float(float) => encode_float(*float, out),
        Value::Str(text) => encode_string(text, out),
        Value::Array(entries) => {
            let list = entries
                .iter()
                .enumerate()
                .all(|(index, (entry, _))| *entry == Key::Int(index as i64));
            if list {
                out.push('[');
                for (index, (_, value)) in entries.iter().enumerate() {
                    if index > 0 {
                        out.push(',');
                    }
                    json_encode(value, out);
                }
                out.push(']');
            } else {
                out.push('{');
                for (index, (entry, value)) in entries.iter().enumerate() {
                    if index > 0 {
                        out.push(',');
                    }
                    encode_string(&entry.as_text(), out);
                    out.push(':');
                    json_encode(value, out);
                }
                out.push('}');
            }
        }
    }
}

/// A JSON string as PHP writes it, with quotes.
fn encode_string(text: &str, out: &mut String) {
    out.push('"');
    let opener = needs_opener_escape(text);
    let characters: Vec<char> = if opener {
        text.chars().collect()
    } else {
        Vec::new()
    };
    for (index, character) in text.chars().enumerate() {
        match character {
            '"' => out.push_str("\\\""),
            '\\' => out.push_str("\\\\"),
            '/' => out.push_str("\\/"),
            '\u{8}' => out.push_str("\\b"),
            '\u{9}' => out.push_str("\\t"),
            '\u{a}' => out.push_str("\\n"),
            '\u{c}' => out.push_str("\\f"),
            '\u{d}' => out.push_str("\\r"),
            '\u{0}'..='\u{1f}' => {
                let _ = write!(out, "\\u{:04x}", character as u32);
            }
            '<' if opener && opens_markup(&characters[index..]) => out.push_str("\\u003C"),
            '\u{80}'.. => encode_utf16(character, out),
            _ => out.push(character),
        }
    }
    out.push('"');
}

/// Whether `text` holds `<` followed by `!--` or by `script` and a terminator.
fn needs_opener_escape(text: &str) -> bool {
    let characters: Vec<char> = text.chars().collect();
    characters
        .iter()
        .enumerate()
        .any(|(index, character)| *character == '<' && opens_markup(&characters[index..]))
}

fn opens_markup(rest: &[char]) -> bool {
    if rest[1..].starts_with(&['!', '-', '-']) {
        return true;
    }
    let script = ['s', 'c', 'r', 'i', 'p', 't'];
    let Some(name) = rest.get(1..1 + script.len()) else {
        return false;
    };
    name.iter()
        .zip(script)
        .all(|(found, wanted)| found.eq_ignore_ascii_case(&wanted))
        && matches!(
            rest.get(1 + script.len()),
            Some('\t' | '\n' | '\u{c}' | '\r' | ' ' | '/' | '>')
        )
}

fn encode_utf16(character: char, out: &mut String) {
    let mut buffer = [0u16; 2];
    for unit in character.encode_utf16(&mut buffer) {
        let _ = write!(out, "\\u{unit:04x}");
    }
}

/// PHP's `serialize_precision = -1`: the shortest digits that round-trip, in fixed notation from
/// `1e-4` up to `1e17`, otherwise `d.ddde+NN`. An integral double has no fraction: `1.0` is `1`.
fn encode_float(value: f64, out: &mut String) {
    if value == 0.0 {
        out.push_str(if value.is_sign_negative() { "-0" } else { "0" });
        return;
    }
    if value < 0.0 {
        out.push('-');
    }
    let scientific = format!("{:e}", value.abs());
    let Some((mantissa, exponent)) = scientific.split_once('e') else {
        return;
    };
    let digits: String = mantissa.chars().filter(|character| *character != '.').collect();
    let Ok(exponent) = exponent.parse::<i32>() else {
        return;
    };
    let point = exponent + 1;
    if point <= -4 || point > 17 {
        out.push_str(&digits[..1]);
        out.push('.');
        out.push_str(if digits.len() > 1 { &digits[1..] } else { "0" });
        let _ = write!(
            out,
            "e{}{}",
            if exponent < 0 { "-" } else { "+" },
            exponent.unsigned_abs()
        );
    } else if point <= 0 {
        out.push_str("0.");
        for _ in 0..-point {
            out.push('0');
        }
        out.push_str(&digits);
    } else if point as usize >= digits.len() {
        out.push_str(&digits);
        for _ in 0..point as usize - digits.len() {
            out.push('0');
        }
    } else {
        out.push_str(&digits[..point as usize]);
        out.push('.');
        out.push_str(&digits[point as usize..]);
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    fn parse(text: &str) -> Value {
        from_json(
            &serde_json::from_str(text).expect("valid JSON"),
            std::path::Path::new("<test>"),
        )
        .expect("an accepted value")
    }

    fn print(value: &Value) -> String {
        let mut out = String::new();
        json_encode(value, &mut out);
        out
    }

    /// What PHP prints for a JSON group file: `json_decode`, then `array_merge` as every file
    /// passes through it, then `json_encode`.
    fn file(text: &str) -> String {
        let Value::Array(entries) = parse(text) else {
            panic!("an array");
        };
        print(&Value::Array(merge(&[], &entries)))
    }

    /// What PHP prints for one value of a file, below the level `array_merge` renumbers.
    fn value(text: &str) -> String {
        assert_eq!(
            file(&format!("{{\"v\":{text}}}")),
            format!("{{\"v\":{}}}", print(&parse(text)))
        );
        print(&parse(text))
    }

    #[test]
    fn keys_follow_php() {
        for text in ["0", "1", "-1", "9223372036854775807", "-9223372036854775808"] {
            assert_eq!(key(text), Key::Int(text.parse().expect("an integer")), "{text}");
        }
        for text in [
            "-0",
            "+1",
            "01",
            "1.5",
            "9223372036854775808",
            "",
            " 1",
            "1 ",
            "a",
        ] {
            assert_eq!(key(text), Key::Str(text.to_owned()), "{text}");
        }
    }

    #[test]
    fn integer_keys_are_renumbered_in_place_by_merge() {
        assert_eq!(
            file(r#"{"a":1,"5":"five","b":2,"0":"zero"}"#),
            r#"{"a":1,"0":"five","b":2,"1":"zero"}"#
        );
        assert_eq!(file(r#"{"1":"x"}"#), r#"["x"]"#);
        assert_eq!(
            file(
                r#"{"0":"zero","1":"one","-0":"neg zero","00":"double zero","+1":"plus one","1.5":"one and a half","-1":"minus one","9223372036854775807":"max int","9223372036854775808":"overflow","01":"leading zero"}"#
            ),
            r#"{"0":"zero","1":"one","-0":"neg zero","00":"double zero","+1":"plus one","1.5":"one and a half","2":"minus one","3":"max int","9223372036854775808":"overflow","01":"leading zero"}"#
        );
        assert_eq!(file(r#"{"x":"y","3":"z"}"#), r#"{"x":"y","0":"z"}"#);
        assert_eq!(value(r#"{"0":"a","2":"c"}"#), r#"{"0":"a","2":"c"}"#);
        assert_eq!(value(r#"{"0":"a","1":"b","2":"c"}"#), r#"["a","b","c"]"#);
        assert_eq!(
            value(r#"[["zero","one"],[2,[3]]]"#),
            r#"[["zero","one"],[2,[3]]]"#
        );
    }

    #[test]
    fn lists_and_empty_arrays() {
        assert_eq!(file("[]"), "[]");
        assert_eq!(file("{}"), "[]");
        assert_eq!(file(r#"{"0":"a","1":"b"}"#), r#"["a","b"]"#);
        assert_eq!(value("[]"), "[]");
        assert_eq!(value("{}"), "[]");
    }

    #[test]
    fn strings_are_escaped_as_php_escapes_them() {
        for (text, expected) in [
            (r#""a/b""#, r#""a\/b""#),
            (r#""</script>""#, r#""<\/script>""#),
            (r#""A & B <c> 'd' \"e\"""#, r#""A & B <c> 'd' \"e\"""#),
            (r#""é😀""#, r#""\u00e9\ud83d\ude00""#),
            (r#""\u0001\u007f""#, "\"\\u0001\u{7f}\""),
            (r#""\t\n\r\b\f""#, r#""\t\n\r\b\f""#),
            (r#""C:\\path\\""#, r#""C:\\path\\""#),
            (
                r#""<div><!-- not an opener""#,
                r#""<div>\u003C!-- not an opener""#,
            ),
        ] {
            assert_eq!(value(text), expected, "{text}");
        }
    }

    #[test]
    fn the_two_tokenizer_sequences_are_neutralised() {
        for (text, expected) in [
            (r#""<!--""#, r#""\u003C!--""#),
            (r#""<script>""#, r#""\u003Cscript>""#),
            (r#""<SCRIPT type=x>""#, r#""\u003CSCRIPT type=x>""#),
            (r#""<script src=\"a\">""#, r#""\u003Cscript src=\"a\">""#),
            (r#""<script/""#, r#""\u003Cscript\/""#),
            (r#""<script""#, r#""<script""#),
            (r#""<scripty> <script.foo>""#, r#""<scripty> <script.foo>""#),
            (r#""</SCRIPT>""#, r#""<\/SCRIPT>""#),
        ] {
            assert_eq!(value(text), expected, "{text}");
        }
    }

    #[test]
    fn floats_follow_serialize_precision() {
        for (text, expected) in [
            ("1.0", "1"),
            ("-7.0", "-7"),
            ("1.5", "1.5"),
            ("0.0", "0"),
            ("-0.0", "-0"),
            ("1e3", "1000"),
            ("1e15", "1000000000000000"),
            ("1e16", "10000000000000000"),
            ("1e17", "1.0e+17"),
            ("1e-4", "0.0001"),
            ("1e-5", "1.0e-5"),
            ("5e-324", "5.0e-324"),
            ("1.7976931348623157e308", "1.7976931348623157e+308"),
            ("0.3333333333333333", "0.3333333333333333"),
            ("0.30000000000000004", "0.30000000000000004"),
            ("123456789012345678901234567890", "1.2345678901234568e+29"),
            ("1234567890123456789.0", "1.2345678901234568e+18"),
            ("-1.5e-300", "-1.5e-300"),
            ("9223372036854775808", "9.223372036854776e+18"),
            ("9223372036854775807", "9223372036854775807"),
            ("-9223372036854775808", "-9223372036854775808"),
            ("42", "42"),
        ] {
            assert_eq!(value(text), expected, "{text}");
        }
    }

    #[test]
    fn proto_keys_and_infinite_numbers_are_rejected() {
        let path = std::path::Path::new("<test>");
        assert_eq!(
            from_json(
                &serde_json::from_str(r#"{"a":{"__proto__":"x"}}"#).expect("valid"),
                path
            ),
            Err(Error::ReservedKey {
                path: path.to_path_buf()
            })
        );
        assert!(serde_json::from_str::<serde_json::Value>("1e400").is_err());
    }

    #[test]
    fn arr_get_set_and_forget_walk_dot_paths() {
        let mut root = Array::new();
        arr_set(&mut root, "en.auth.failed.deeper", Value::Null);
        assert_eq!(
            print(&Value::Array(root.clone())),
            r#"{"en":{"auth":{"failed":{"deeper":null}}}}"#
        );
        arr_set(&mut root, "en.auth", Value::Str("scalar".into()));
        assert_eq!(arr_get(&root, "en.auth"), Some(&Value::Str("scalar".into())));
        assert_eq!(arr_get(&root, "en.auth.failed"), None);
        arr_set(&mut root, "a.b", Value::Int(1));
        arr_set(&mut root, "a.b", Value::Int(2));
        arr_forget(&mut root, "a.b.c");
        assert_eq!(arr_get(&root, "a.b"), Some(&Value::Int(2)));
        arr_forget(&mut root, "a.b");
        assert_eq!(
            print(&Value::Array(root.clone())),
            r#"{"en":{"auth":"scalar"},"a":[]}"#
        );
        arr_forget(&mut root, "missing.path");
        arr_set(&mut root, "0", Value::Int(9));
        assert_eq!(arr_get(&root, "0"), Some(&Value::Int(9)));
        arr_set(&mut root, "00", Value::Int(8));
        arr_forget(&mut root, "0");
        assert_eq!(
            print(&Value::Array(root)),
            r#"{"en":{"auth":"scalar"},"a":[],"00":8}"#
        );
    }
}
