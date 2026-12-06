//! `Helpers::applyTranslationRestrictions`: `only` and `except`, Laravel's `Arr` on dot paths.

use crate::array::{self, Array};

/// Applies the two filters to a tree, in PHP's order: `only` first, on the whole tree, then
/// `except`, on the tree `only` left. An empty list filters nothing.
pub(crate) fn apply(tree: &mut Array, locales: &[String], only: &[String], except: &[String]) {
    let exportables = resolve_namespaces(only, tree, locales);
    if !exportables.is_empty() {
        let copy = std::mem::take(tree);
        for namespace in &exportables {
            let path = to_dot_path(namespace);
            let value = array::arr_get(&copy, &path)
                .cloned()
                .unwrap_or(crate::Value::Null);
            array::arr_set(tree, &path, value);
        }
    }
    let hidden = resolve_namespaces(except, tree, locales);
    for namespace in &hidden {
        array::arr_forget(tree, &to_dot_path(namespace));
    }
}

/// `Helpers::resolveNamespaces`: a path whose first segment is a key of the tree is kept; any
/// other name is short and expands under every loaded locale (the requested ones, else the
/// tree's keys) that the tree holds.
fn resolve_namespaces(namespaces: &[String], tree: &Array, locales: &[String]) -> Vec<String> {
    let locale_keys: Vec<String> = if locales.is_empty() {
        tree.iter().map(|(key, _)| key.as_text().into_owned()).collect()
    } else {
        locales.to_vec()
    };
    let mut resolved = Vec::new();
    for namespace in namespaces {
        let namespace = normalise(namespace);
        if namespace.is_empty() {
            continue;
        }
        let first = before(&namespace, '/');
        if isset(tree, first) {
            resolved.push(namespace);
            continue;
        }
        for locale in &locale_keys {
            if isset(tree, locale) {
                resolved.push(format!("{locale}/{namespace}"));
            }
        }
    }
    resolved
}

fn isset(tree: &Array, text: &str) -> bool {
    array::get(tree, text).is_some_and(|value| !matches!(value, crate::Value::Null))
}

/// `\` becomes `/`, the slashes and backslashes at both ends go, and so does the text after the
/// last dot.
fn normalise(namespace: &str) -> String {
    let trimmed = namespace.trim_matches(['/', '\\']).replace('\\', "/");
    before_last(&trimmed, '.').to_owned()
}

/// `Helpers::namespaceToDotPath`: the same normalisation, once more, then `/` becomes `.`. The
/// second pass strips a second dot suffix: `en/a.b.c` is `en.a`.
fn to_dot_path(namespace: &str) -> String {
    normalise(namespace).replace('/', ".")
}

fn before(text: &str, separator: char) -> &str {
    text.split(separator).next().unwrap_or(text)
}

fn before_last(text: &str, separator: char) -> &str {
    match text.rfind(separator) {
        Some(index) => &text[..index],
        None => text,
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    fn tree(json: &str) -> Array {
        let value = crate::array::from_json(
            &serde_json::from_str(json).expect("valid JSON"),
            std::path::Path::new("<test>"),
        )
        .expect("accepted");
        match value {
            crate::Value::Array(entries) => entries,
            _ => panic!("an array"),
        }
    }

    fn run(json: &str, locales: &[&str], only: &[&str], except: &[&str]) -> String {
        let mut tree = tree(json);
        let strings = |list: &[&str]| list.iter().map(|text| (*text).to_owned()).collect::<Vec<_>>();
        apply(&mut tree, &strings(locales), &strings(only), &strings(except));
        let mut out = String::new();
        crate::array::json_encode(&crate::Value::Array(tree), &mut out);
        out
    }

    const SHOP: &str =
        r#"{"de":{"auth":"de"},"en":{"auth":"en","admin":"admin","passwords":"pw"},"fr":{"auth":"fr"}}"#;

    #[test]
    fn short_names_expand_under_every_locale() {
        assert_eq!(
            run(SHOP, &[], &["auth"], &[]),
            r#"{"de":{"auth":"de"},"en":{"auth":"en"},"fr":{"auth":"fr"}}"#
        );
        assert_eq!(
            run(SHOP, &[], &[], &["auth"]),
            r#"{"de":[],"en":{"admin":"admin","passwords":"pw"},"fr":[]}"#
        );
        assert_eq!(run(SHOP, &["fr"], &["auth"], &[]), r#"{"fr":{"auth":"fr"}}"#);
    }

    #[test]
    fn full_paths_and_normalisation() {
        assert_eq!(
            run(SHOP, &[], &["en\\admin/", "en/auth.php"], &[]),
            r#"{"en":{"admin":"admin","auth":"en"}}"#
        );
        assert_eq!(run(SHOP, &[], &["", ".", "/"], &[]), SHOP);
        assert_eq!(run(SHOP, &[], &[], &["en/nowhere"]), SHOP);
    }

    #[test]
    fn only_builds_a_new_tree_and_except_sees_it() {
        assert_eq!(run(SHOP, &[], &["en/nowhere"], &[]), r#"{"en":{"nowhere":null}}"#);
        assert_eq!(
            run(SHOP, &[], &["nowhere"], &[]),
            r#"{"de":{"nowhere":null},"en":{"nowhere":null},"fr":{"nowhere":null}}"#
        );
        assert_eq!(run(SHOP, &[], &["fr/auth"], &["auth"]), r#"{"fr":[]}"#);
        assert_eq!(
            run(SHOP, &[], &["fr/auth"], &["en/auth"]),
            r#"{"fr":{"auth":"fr"}}"#
        );
        assert_eq!(
            run(SHOP, &[], &["en/auth", "en/passwords"], &["en/passwords"]),
            r#"{"en":{"auth":"en"}}"#
        );
    }

    #[test]
    fn a_path_into_a_scalar_replaces_it() {
        assert_eq!(
            run(SHOP, &[], &["en/auth/failed/deeper"], &[]),
            r#"{"en":{"auth":{"failed":{"deeper":null}}}}"#
        );
        assert_eq!(run(SHOP, &[], &[], &["en/auth/failed"]), SHOP);
    }

    #[test]
    fn the_dot_suffix_is_stripped_twice() {
        let dotted = r#"{"en":{"a.b.c":"dot","a":{"b":"nested"}}}"#;
        assert_eq!(run(dotted, &[], &[], &["en/a.b.c"]), r#"{"en":{"a.b.c":"dot"}}"#);
        assert_eq!(run(dotted, &[], &[], &["en/a.b"]), r#"{"en":{"a.b.c":"dot"}}"#);
    }
}
