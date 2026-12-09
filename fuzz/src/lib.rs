//! Shared by the fuzz targets: a generator over one translation file, and the check that output
//! written inside a script element cannot change what a browser takes as markup.
#![allow(missing_docs)]

use oxblade_matice::{Matice, MaticeConfig, Restrictions};

/// A temporary directory holding `lang/<file>` with the given bytes, and its generator with the
/// given locale.
pub fn generator(file: &str, data: &[u8], locale: &str) -> Option<(tempfile::TempDir, Matice)> {
    let base = tempfile::tempdir().ok()?;
    let path = base.path().join("lang").join(file);
    std::fs::create_dir_all(path.parent()?).ok()?;
    std::fs::write(&path, data).ok()?;
    let matice = Matice::new(MaticeConfig::new(base.path())).with_locale(locale);
    Some((base, matice))
}

/// The JavaScript inside the `<script id="matice-translations">` element of an HTML page this crate
/// wrote, without the comment lines PHP's layout puts first inside the element. Those comments are
/// complete before the object starts, so they leave the tokenizer in its script data state.
pub fn script_body(html: &str) -> &str {
    let body = html
        .split("<script id=\"matice-translations\">")
        .nth(1)
        .and_then(|rest| rest.split("</script>").next())
        .unwrap_or("");
    let body = body
        .strip_prefix("\n    <!-- Matice Laravel Translations generated -->\n")
        .unwrap_or(body);
    body.strip_prefix("<!-- Using cached translations -->\n")
        .unwrap_or(body)
}

/// Whether `text` holds a sequence that changes what a browser's HTML parser takes a script
/// element to be: a closing tag, the start of a comment, the start of a script tag before
/// whitespace, `/` or `>`, or a line or paragraph separator.
pub fn has_markup_opener(text: &str) -> bool {
    let lower = text.to_ascii_lowercase();
    if lower.contains("</script") || text.contains("<!--") || text.contains(['\u{2028}', '\u{2029}']) {
        return true;
    }
    let mut rest = lower.as_str();
    while let Some(at) = rest.find("<script") {
        let after = &rest[at + 7..];
        let mut characters = after.chars();
        if characters
            .next()
            .is_some_and(|next| matches!(next, '\t' | '\n' | '\u{c}' | '\r' | ' ' | '/' | '>'))
        {
            return true;
        }
        rest = after;
    }
    false
}

/// The locales and restrictions of a call, from fuzz input: the first line names the locales,
/// the rest is a JSON options object.
pub fn call(data: &[u8]) -> Option<(Vec<String>, Restrictions)> {
    let text = std::str::from_utf8(data).ok()?;
    let (locales, options) = text.split_once('\n')?;
    let locales: Vec<String> = locales
        .split(',')
        .filter(|locale| !locale.is_empty())
        .map(str::to_owned)
        .collect();
    let mut restrictions = Restrictions::new();
    if let Ok(serde_json::Value::Object(fields)) = serde_json::from_str::<serde_json::Value>(options) {
        for (key, value) in fields {
            let list = |value: &serde_json::Value| -> Vec<String> {
                match value {
                    serde_json::Value::Null => Vec::new(),
                    serde_json::Value::Array(items) => items
                        .iter()
                        .map(|item| match item {
                            serde_json::Value::String(text) => text.clone(),
                            other => other.to_string(),
                        })
                        .collect(),
                    serde_json::Value::String(text) => vec![text.clone()],
                    other => vec![other.to_string()],
                }
            };
            match key.as_str() {
                "only" => restrictions = restrictions.only(list(&value)),
                "except" => restrictions = restrictions.except(list(&value)),
                _ => {}
            }
        }
    }
    Some((locales, restrictions))
}

/// The translations this crate reads from one JSON file, as the JSON it writes: the file's value
/// under its locale key and its group key, as the `Matice` object holds it.
pub fn json_of(data: &[u8]) -> Option<String> {
    let base = tempfile::tempdir().ok()?;
    std::fs::create_dir_all(base.path().join("lang/en")).ok()?;
    std::fs::write(base.path().join("lang/en/x.json"), data).ok()?;
    Matice::new(MaticeConfig::new(base.path()))
        .translations(Vec::<String>::new(), &Restrictions::new())
        .ok()
        .map(|translations| translations.to_json())
        .map(|tree| {
            tree.strip_prefix("{\"en\":{\"x\":")
                .and_then(|rest| rest.strip_suffix("}}"))
                .unwrap_or(&tree)
                .to_owned()
        })
}

/// Whether an object in `value` has a `__proto__` key. A key that only contains that text is an
/// ordinary property.
pub fn has_proto_key(value: &serde_json::Value) -> bool {
    match value {
        serde_json::Value::Object(fields) => {
            fields.contains_key("__proto__") || fields.values().any(has_proto_key)
        }
        serde_json::Value::Array(items) => items.iter().any(has_proto_key),
        _ => false,
    }
}

#[cfg(test)]
mod tests {
    #[test]
    fn strips_the_wrapper_comments() {
        let inline = "<script id=\"matice-translations\">\n    <!-- Matice Laravel Translations generated -->\n; const Matice = {}\n;\n</script>";
        assert_eq!(super::script_body(inline), "; const Matice = {}\n;\n");
        let cached = "<script id=\"matice-translations\">\n    <!-- Matice Laravel Translations generated -->\n<!-- Using cached translations -->\n; /*x*/\n;\n</script>";
        assert_eq!(super::script_body(cached), "; /*x*/\n;\n");
        assert!(!super::has_markup_opener("; const Matice = {\n  locale: 'x',\n  translations: {\"a\":\"\\u003C!--\"}\n}\n;\n"));
    }
}
