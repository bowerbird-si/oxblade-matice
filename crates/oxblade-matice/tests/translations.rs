//! PHP parity of `Matice::translations` and `Matice::list`: every case of
//! `conformance/cases/translations.json` against what the pinned PHP image produced.
// Test code: a failed expectation is the test's failure.
#![allow(clippy::expect_used, clippy::unwrap_used)]

mod common;

use common::*;
use oxblade_matice::{Error, Translations};
use serde_json::Value;

#[test]
fn matches_pinned_php() {
    let cases = cases("translations");
    let fixtures = fixtures("translations");
    assert_eq!(cases.len(), fixtures.len(), "every case has a fixture");
    let mut failures = Vec::new();
    for (case, php) in cases.iter().zip(&fixtures) {
        let id = case["id"].as_str().expect("an id");
        assert_eq!(php["id"], id);
        let difference = difference("translations", id);
        assert_eq!(
            id.starts_with("diff-"),
            difference.is_some(),
            "{id}: a difference is recorded for `diff-` cases only"
        );
        let base = setup(case);
        let generator = matice(case, base.path());
        let result = generator.translations(locale_list(case), &restrictions(case));
        if let Err(failure) = check(id, result, php, base.path(), difference.as_ref()) {
            failures.push(failure);
        }
    }
    assert!(
        failures.is_empty(),
        "{} of {} cases differ:\n{}",
        failures.len(),
        cases.len(),
        failures.join("\n")
    );
}

fn check(
    id: &str,
    result: oxblade_matice::Result<Translations>,
    php: &Value,
    base: &std::path::Path,
    difference: Option<&Value>,
) -> std::result::Result<(), String> {
    match result {
        Err(error) => check_error(id, &error, php, base, difference),
        Ok(translations) => {
            if php["kind"] == "error" {
                return Err(format!(
                    "{id}: PHP raised {}; the port produced {}",
                    php["class"].as_str().unwrap_or_default(),
                    translations.to_json()
                ));
            }
            let expected = expected(
                php["out"]["json"].as_str().expect("PHP encoded the tree"),
                difference,
            )?;
            let actual = translations.to_json();
            if actual != expected {
                return Err(format!("{id}:\n  PHP:  {expected}\n  port: {actual}"));
            }
            Ok(())
        }
    }
}

#[test]
fn list_is_the_unfiltered_tree() {
    for id in ["all-locales", "tree-shop", "tree-shapes", "tree-quirks"] {
        let case = cases("translations")
            .into_iter()
            .find(|case| case["id"] == id)
            .expect("the case");
        let base = setup(&case);
        let generator = matice(&case, base.path());
        let listed = generator.list().expect("listed");
        let loaded = generator
            .translations(Vec::<String>::new(), &restrictions(&case))
            .expect("loaded");
        assert_eq!(listed, loaded, "{id}");
        // `only` and `except` change what `translations()` returns and never what `list` returns.
        let restricted = generator
            .translations(
                Vec::<String>::new(),
                &oxblade_matice::Restrictions::new().except(["auth"]),
            )
            .expect("loaded");
        assert_eq!(listed, generator.list().expect("listed again"), "{id}");
        if id == "tree-shop" {
            assert_ne!(listed.to_json(), restricted.to_json(), "{id}: the filter applies");
        }
        assert_eq!(listed.to_json(), loaded.to_json());
    }
}

#[test]
fn an_unknown_locale_and_a_missing_directory_name_their_cause() {
    let case = serde_json::json!({"id": "ad-hoc", "tree": "shop", "locales": ["en", "nl"]});
    let base = setup(&case);
    let generator = matice(&case, base.path());
    assert_eq!(
        generator.translations(["en", "nl"], &restrictions(&case)),
        Err(Error::LocaleNotFound("nl".into()))
    );
    let case = serde_json::json!({"id": "ad-hoc", "tree": null});
    let base = setup(&case);
    let generator = matice(&case, base.path());
    assert_eq!(
        generator.list(),
        Err(Error::DirectoryNotFound {
            path: base.path().join("lang")
        })
    );
}

#[cfg(unix)]
#[test]
fn a_link_below_the_lang_directory_is_refused_not_followed() {
    let case = serde_json::json!({"id": "ad-hoc", "tree": "shop"});
    let base = setup(&case);
    let outside = base.path().join("outside");
    std::fs::create_dir_all(&outside).expect("a folder");
    std::fs::write(outside.join("admin.json"), r#"{"secret":"outside"}"#).expect("written");
    let at = |name: &str| base.path().join("lang").join(name);
    let link = std::os::unix::fs::symlink;
    // A JSON file, a file of the tree the link is named after.
    link("../../outside/admin.json", at("en/admin.json")).expect("a link");
    let generator = matice(&case, base.path());
    assert_eq!(
        generator.list(),
        Err(Error::Symlink {
            path: at("en/admin.json")
        })
    );
    std::fs::remove_file(at("en/admin.json")).expect("removed");
    // The lang directory itself may be a link: a deployment's `current` folder is one.
    let real = base.path().join("real-lang");
    std::fs::rename(at(""), &real).expect("moved");
    link("real-lang", base.path().join("lang")).expect("a link");
    assert!(generator.list().expect("loaded").get("en").is_some());
    let json = generator.list().expect("loaded").to_json();
    assert!(!json.contains("outside"), "{json}");
}
