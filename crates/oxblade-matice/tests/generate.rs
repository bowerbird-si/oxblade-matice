//! PHP parity of `Matice::generate` and of the file `matice:generate` writes: every case of
//! `conformance/cases/generate.json` and `conformance/cases/command.json` against what the pinned
//! PHP image produced.
// Test code: a failed expectation is the test's failure.
#![allow(clippy::expect_used, clippy::unwrap_used)]

mod common;

use common::*;
use oxblade_matice::Error;
use serde_json::Value;

#[test]
fn matches_pinned_php() {
    let cases = cases("generate");
    let fixtures = fixtures("generate");
    assert_eq!(cases.len(), fixtures.len(), "every case has a fixture");
    let mut failures = Vec::new();
    for (case, php) in cases.iter().zip(&fixtures) {
        let id = case["id"].as_str().expect("an id");
        assert_eq!(php["id"], id);
        let difference = difference("generate", id);
        assert_eq!(
            id.starts_with("diff-"),
            difference.is_some(),
            "{id}: a difference is recorded for `diff-` cases only"
        );
        let base = setup(case);
        let generator = matice(case, base.path());
        prepare_cache(case, &generator);
        let result = generator.generate(locales(case), &options(case));
        if let Err(failure) = check(id, result, php, &fixtures, base.path(), difference.as_ref()) {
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
    result: oxblade_matice::Result<String>,
    php: &Value,
    fixtures: &[Value],
    base: &std::path::Path,
    difference: Option<&Value>,
) -> std::result::Result<(), String> {
    match result {
        Err(error) => check_error(id, &error, php, base, difference),
        Ok(actual) => {
            if php["kind"] == "error" {
                return Err(format!(
                    "{id}: PHP raised {}; the port produced {actual}",
                    php["class"].as_str().unwrap_or_default()
                ));
            }
            let mut expected = expected(php["out"].as_str().expect("a string"), difference)?;
            if let Some(other) = difference.and_then(|entry| entry["same_as"].as_str()) {
                expected = fixtures
                    .iter()
                    .find(|fixture| fixture["id"] == other)
                    .and_then(|fixture| fixture["out"].as_str())
                    .unwrap_or_else(|| panic!("{id}: no case {other}"))
                    .to_owned();
            }
            if actual != expected {
                return Err(format!("{id}:\n  PHP:  {expected}\n  port: {actual}"));
            }
            if actual.contains(RUST_HEADER_LINE) {
                // The header is the only byte this crate changes in a generated file.
                assert!(!actual.contains(PHP_HEADER_LINE), "{id}");
            }
            Ok(())
        }
    }
}

#[test]
fn generate_file_matches_php() {
    let cases = cases("command");
    let fixtures = fixtures("command");
    assert_eq!(cases.len(), fixtures.len(), "every case has a fixture");
    let mut failures = Vec::new();
    for (case, php) in cases.iter().zip(&fixtures) {
        let id = case["id"].as_str().expect("an id");
        assert_eq!(php["id"], id);
        let base = setup(case);
        let generator = matice(case, base.path());
        prepare_cache(case, &generator);
        let result = generator
            .generate_file(case["no_export"].as_bool() != Some(true))
            .map(|path| std::fs::read_to_string(&path).expect("read"));
        let failure = match result {
            Err(error) => check_error(id, &error, php, base.path(), None).err(),
            Ok(actual) => (|| {
                let expected = expected(php["out"]["file"].as_str().expect("a file"), None)?;
                if actual == expected {
                    Ok(())
                } else {
                    Err(format!("{id}:\n  PHP:  {expected}\n  port: {actual}"))
                }
            })()
            .err(),
        };
        if let Some(failure) = failure {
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

#[test]
fn php_s_caches_without_html_is_refused_before_anything_is_read() {
    let case = serde_json::json!({"id": "ad-hoc", "tree": null});
    let base = setup(&case);
    let generator = matice(&case, base.path());
    assert_eq!(
        generator.generate(
            "en",
            &oxblade_matice::GenerateOptions::new()
                .use_cache(true)
                .wrap_in_html(false)
        ),
        Err(Error::CacheWithoutHtml)
    );
}
