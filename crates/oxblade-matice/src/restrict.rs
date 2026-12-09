//! `Helpers::applyTranslationRestrictions`: `only` and `except`, Laravel's `Arr` on dot paths.

use std::path::Path;

use crate::array::{self, Array};
use crate::{Error, Result};

/// The most segments a namespace of `only` may have: each one adds a level to the tree it builds.
const MAX_SEGMENTS: usize = 64;

/// Applies the two filters to a tree, in PHP's order: `only` first, on the whole tree, then
/// `except`, on the tree `only` left. An empty list filters nothing.
///
/// A namespace with a slash is a locale and the path below it, walked segment by segment. PHP
/// joins them into a dot path, whose lookup of the exact key finds a root locale named `en.admin`
/// before it looks at `en` → `admin`: with such a locale, `except: ["en/admin"]` removed nothing.
///
/// # Errors
///
/// [`Error::PathTooDeep`] for a namespace of `only` with more than 64 segments, and
/// [`Error::ReservedKey`] when one of its segments is `__proto__`. `lang_directory` is the path
/// those name.
pub(crate) fn apply(
    tree: &mut Array,
    locales: &[String],
    only: &[String],
    except: &[String],
    lang_directory: &Path,
) -> Result<()> {
    let exportables = resolve_namespaces(only, tree, locales);
    if !exportables.is_empty() {
        let copy = std::mem::take(tree);
        for namespace in &exportables {
            let (target, insertion) = target(namespace);
            // What `only` builds: at most 64 segments, none of them `__proto__`.
            if insertion.len() > MAX_SEGMENTS {
                return Err(Error::PathTooDeep(namespace.clone()));
            }
            if insertion.iter().any(|segment| segment == "__proto__") {
                return Err(Error::ReservedKey {
                    path: lang_directory.to_path_buf(),
                });
            }
            let value = match &target {
                Target::Exact(path) => array::arr_get(&copy, path),
                Target::Segments(segments) => array::walk(&copy, segments),
            }
            .cloned()
            .unwrap_or(crate::Value::Null);
            match &target {
                Target::Exact(path) => array::arr_set(tree, path, value),
                Target::Segments(segments) => array::set_path(tree, segments, value),
            }
        }
    }
    let hidden = resolve_namespaces(except, tree, locales);
    for namespace in &hidden {
        match target(namespace).0 {
            Target::Exact(path) => array::arr_forget(tree, &path),
            Target::Segments(segments) => array::forget_path(tree, &segments),
        }
    }
    Ok(())
}

/// How a resolved namespace addresses the tree.
enum Target {
    /// A name without a slash: PHP's dot path, which finds an exact root key before it walks.
    Exact(String),
    /// A name with a slash: its root key or locale, then the dot path below it.
    Segments(Vec<String>),
}

/// The target, and the segments `only` inserts along: the dot path's for an exact name, the
/// segments themselves for a qualified one.
fn target(namespace: &str) -> (Target, Vec<String>) {
    if namespace.contains('/') {
        let segments = segments(namespace);
        let insertion = segments.clone();
        (Target::Segments(segments), insertion)
    } else {
        let path = to_dot_path(namespace);
        let insertion = path.split('.').map(str::to_owned).collect();
        (Target::Exact(path), insertion)
    }
}

/// The locale or root key before the first slash, kept whole, then the dot path below it without
/// the text after its last dot: the second pass of [`to_dot_path`], on that path alone.
fn segments(namespace: &str) -> Vec<String> {
    let (locale, path) = namespace.split_once('/').unwrap_or((namespace, ""));
    let mut segments = vec![locale.to_owned()];
    for part in before_last(path, '.').split('/') {
        segments.extend(part.split('.').map(str::to_owned));
    }
    segments
}

/// `Helpers::resolveNamespaces`: a name that starts with a key of the tree and a slash is kept,
/// with that key whole; any other name is short and expands under every loaded locale (the
/// requested ones, else the tree's keys) that the tree holds, as PHP resolves it.
fn resolve_namespaces(namespaces: &[String], tree: &Array, locales: &[String]) -> Vec<String> {
    let locale_keys: Vec<String> = if locales.is_empty() {
        tree.iter().map(|(key, _)| key.as_text().into_owned()).collect()
    } else {
        locales.to_vec()
    };
    let mut resolved = Vec::new();
    for namespace in namespaces {
        if let Some(qualified) = qualified(namespace, tree) {
            resolved.push(qualified);
            continue;
        }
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

/// A name that is a key of the tree, a slash, and a path: `en.admin/title` is the locale
/// `en.admin` and the path `title` below it, with the text after the path's last dot gone. PHP
/// strips the text after the last dot of the whole name first, so this one ended as `en`.
fn qualified(namespace: &str, tree: &Array) -> Option<String> {
    let trimmed = namespace.trim_matches(['/', '\\']).replace('\\', "/");
    let (locale, path) = trimmed.split_once('/')?;
    if !isset(tree, locale) {
        return None;
    }
    Some(format!("{locale}/{}", before_last(path, '.')))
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
        match apply(
            &mut tree,
            &strings(locales),
            &strings(only),
            &strings(except),
            std::path::Path::new("<lang>"),
        ) {
            Ok(()) => {
                let mut out = String::new();
                crate::array::json_encode(&crate::Value::Array(tree), &mut out);
                out
            }
            Err(error) => format!("error: {error}"),
        }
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

    #[test]
    fn overlapping_only_paths_replace_a_scalar_parent() {
        // PHP's `Arr::set` replaces the scalar the first path left with an array for the second.
        assert_eq!(
            run(SHOP, &[], &["en/auth/failed", "en/auth/failed/deeper"], &[]),
            r#"{"en":{"auth":{"failed":{"deeper":null}}}}"#
        );
    }

    #[test]
    fn a_qualified_namespace_never_matches_a_root_key_that_spells_its_dot_path() {
        let collision = r#"{"en":{"admin":"group"},"en.admin":"locale","fr":{"auth":"fr"}}"#;
        // PHP removed the root locale `en.admin` here, and kept the group.
        assert_eq!(
            run(collision, &[], &[], &["en/admin"]),
            r#"{"en":[],"en.admin":"locale","fr":{"auth":"fr"}}"#
        );
        // PHP exported the root locale's value under the group's path.
        assert_eq!(
            run(collision, &[], &["en/admin"], &[]),
            r#"{"en":{"admin":"group"}}"#
        );
        // A short name is qualified under every locale, the one spelled with a dot included.
        assert_eq!(
            run(collision, &[], &["admin"], &[]),
            r#"{"en":{"admin":"group"},"en.admin":{"admin":null},"fr":{"admin":null}}"#
        );
    }

    #[test]
    fn only_refuses_a_reserved_segment_and_a_path_that_is_too_deep() {
        let lang = std::path::Path::new("<lang>");
        let strings = |list: &[&str]| list.iter().map(|text| (*text).to_owned()).collect::<Vec<_>>();
        let short = vec!["__proto__".to_owned()];
        let mut subject = tree(SHOP);
        assert_eq!(
            apply(&mut subject, &[], &short, &[], lang).unwrap_err(),
            crate::Error::ReservedKey {
                path: std::path::PathBuf::from("<lang>")
            }
        );
        let nested = vec!["en/__proto__.x".to_owned()];
        let mut subject = tree(SHOP);
        assert!(matches!(
            apply(&mut subject, &[], &nested, &[], lang).unwrap_err(),
            crate::Error::ReservedKey { .. }
        ));
        // 40 levels below the locale are written; 200 would build a tree too deep. The error
        // names the path as it was resolved, without the suffix after its last dot.
        let mut subject = tree(SHOP);
        apply(&mut subject, &[], &strings(&[&path_of(40)]), &[], lang).expect("40 levels");
        assert_eq!(
            apply(&mut subject, &[], &strings(&[&path_of(200)]), &[], lang).unwrap_err(),
            crate::Error::PathTooDeep(path_of(199))
        );
    }

    #[test]
    fn a_qualified_name_keeps_a_locale_that_is_spelled_with_a_dot() {
        let dotted = r#"{"en":{"title":"English"},"en.admin":{"title":"Admin","other":"Other"}}"#;
        // PHP strips the text after the last dot of the whole name first, and so exports `en`.
        assert_eq!(
            run(dotted, &[], &["en.admin/title"], &[]),
            r#"{"en.admin":{"title":"Admin"}}"#
        );
        assert_eq!(
            run(dotted, &[], &["en.admin/title.json"], &[]),
            r#"{"en.admin":{"title":"Admin"}}"#
        );
        assert_eq!(
            run(dotted, &[], &[], &["en.admin/title"]),
            r#"{"en":{"title":"English"},"en.admin":{"other":"Other"}}"#
        );
        // The path below the locale loses the text after its last dot, twice, as in PHP.
        assert_eq!(
            run(dotted, &[], &["en.admin/other.x.y"], &[]),
            r#"{"en.admin":{"other":"Other"}}"#
        );
    }

    #[test]
    fn an_exact_name_cannot_build_a_path_that_is_too_deep() {
        let key = vec!["a"; 67].join(".");
        let deep = format!(r#"{{"{key}":{{}},"en":{{"x":1}}}}"#);
        // The key is a root locale, so the name is exact: its dot path would build 66 levels.
        assert_eq!(
            run(&deep, &[], &[&format!("{key}.json")], &[]),
            format!("error: {}", crate::Error::PathTooDeep(key))
        );
    }

    /// `en`, then `levels` segments below it.
    fn path_of(levels: usize) -> String {
        format!("en/{}", vec!["a"; levels].join("."))
    }
}
