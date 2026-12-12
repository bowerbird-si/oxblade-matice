//! PHP parity of `@translations` on an oxblade environment: every case of
//! `conformance/cases/directive.json`, rendered from its `oxblade` template, against what the
//! pinned PHP image produced for the PHP Blade template.
// Test code: a failed expectation is the test's failure.
#![allow(clippy::expect_used, clippy::unwrap_used)]
#![cfg(feature = "blade")]

mod common;

use std::sync::Arc;

use common::*;
use oxblade::engine::{Environment, RequestContext};

use oxblade::loader::MemoryLoader;
use oxblade::value::{Value, ValueMap};
use serde_json::Value as Json;

#[test]
fn matches_pinned_php() {
    let cases = cases("directive");
    let fixtures = fixtures("directive");
    assert_eq!(cases.len(), fixtures.len(), "every case has a fixture");
    let mut failures = Vec::new();
    for (case, php) in cases.iter().zip(&fixtures) {
        let id = case["id"].as_str().expect("an id");
        assert_eq!(php["id"], id);
        let difference = difference("directive", id);
        assert_eq!(
            id.starts_with("diff-"),
            difference.is_some(),
            "{id}: a difference is recorded for `diff-` cases only"
        );
        if let Err(failure) = render(case, php, difference.as_ref(), &fixtures) {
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

fn render(case: &Json, php: &Json, difference: Option<&Json>, fixtures: &[Json]) -> Result<(), String> {
    let id = case["id"].as_str().unwrap_or_default();
    let base = setup(case);
    let matice = Arc::new(matice(case, base.path()));
    prepare_cache(case, &matice);
    let compile_only = case["compile_only"].as_bool() == Some(true);
    let requests = case["requests"]
        .as_array()
        .cloned()
        .unwrap_or_else(|| vec![Json::Null]);
    let mut html = Vec::new();
    let mut failure = None;
    if compile_only {
        let template = case["oxblade"].as_str().expect("an oxblade template");
        let environment = oxblade_matice::blade::register(
            Environment::builder(MemoryLoader::new().view("probe", template)),
            Arc::clone(&matice),
        )
        .expect("`translations` is free")
        .build();
        let errors = environment.compile_views(["probe"]);
        assert!(errors.is_empty(), "{id}: {errors:?}");
        assert!(!matice.config().generate_translations_path.exists(), "{id}");
    } else {
        for request in &requests {
            let data: ValueMap<'_> = case["data"]
                .as_object()
                .map(|fields| {
                    fields
                        .iter()
                        .map(|(name, value)| (name.clone(), Value::Json(value)))
                        .collect()
                })
                .unwrap_or_default();
            let context = RequestContext::default()
                .with_environment(case["app"]["env"].as_str().unwrap_or("local").to_owned());
            let context = match request["locale"].as_str() {
                Some(locale) => context.with_locale(locale),
                None => context,
            };
            let template = request["oxblade"]
                .as_str()
                .or(case["oxblade"].as_str())
                .filter(|template| !template.is_empty())
                .unwrap_or_else(|| panic!("{id}: the case has no oxblade template"));
            // One environment per request, as PHP compiles a view for the page that needs it.
            let environment = oxblade_matice::blade::register(
                Environment::builder(MemoryLoader::new().view("probe", template)),
                Arc::clone(&matice),
            )
            .expect("`translations` is free")
            .build();
            match environment.render_layers("probe", [data], &context, None) {
                Ok(html_of_request) => html.push(html_of_request),
                Err(error) => {
                    failure = Some(check_render_error(
                        id,
                        &error.to_string(),
                        php,
                        base.path(),
                        difference,
                    ));
                    break;
                }
            }
        }
    }
    if let Some(failure) = failure {
        return failure;
    }
    let file = std::fs::read_to_string(&matice.config().generate_translations_path).ok();
    check_output(id, &html, file.as_deref(), php, difference, fixtures)
}

/// The port's HTML and generated file against PHP's, with this crate's header line and the
/// rewrites of a `diff-` case.
fn check_output(
    id: &str,
    html: &[String],
    file: Option<&str>,
    php: &Json,
    difference: Option<&Json>,
    fixtures: &[Json],
) -> Result<(), String> {
    if php["kind"] == "error" {
        return Err(format!(
            "{id}: PHP raised {}; the port rendered {:?}",
            php["class"].as_str().unwrap_or_default(),
            html
        ));
    }
    // `out` replaces PHP's pages and file; `html_same_as` names the case whose pages the port's
    // equal; otherwise the rewrites below apply to PHP's own output.
    let (php_html, php_file) = match difference {
        Some(entry) if entry.get("out").is_some() => (
            entry["out"]["html"].as_array().expect("html").clone(),
            entry["out"]["file"].as_str(),
        ),
        Some(entry) if entry.get("html_same_as").is_some() => {
            let other = entry["html_same_as"].as_str().expect("a case id");
            let pages = fixtures
                .iter()
                .find(|fixture| fixture["id"] == other)
                .unwrap_or_else(|| panic!("{id}: no case {other}"))["out"]["html"]
                .as_array()
                .expect("html")
                .clone();
            (pages, php["out"]["file"].as_str())
        }
        _ => (
            php["out"]["html"].as_array().expect("html").clone(),
            php["out"]["file"].as_str(),
        ),
    };
    let php_html: Vec<&str> = php_html
        .iter()
        .map(|html| html.as_str().expect("a string"))
        .collect();
    if html.len() != php_html.len() {
        return Err(format!(
            "{id}: PHP rendered {} pages, the port {}",
            php_html.len(),
            html.len()
        ));
    }
    for (index, (actual, php_page)) in html.iter().zip(&php_html).enumerate() {
        let expected = expected_for(php_page, difference, "html")?;
        if actual.as_str() != expected {
            return Err(format!(
                "{id}, request {index}:\n  PHP:  {expected}\n  port: {actual}"
            ));
        }
    }
    match (file, php_file) {
        (None, None) => Ok(()),
        (Some(actual), Some(php)) => {
            let expected_file = expected_for(php, difference, "file")?;
            if actual == expected_file {
                Ok(())
            } else {
                Err(format!(
                    "{id}, generated file:\n  PHP:  {expected_file}\n  port: {actual}"
                ))
            }
        }
        (actual, expected_file) => Err(format!(
            "{id}: PHP's generated file is {expected_file:?}; the port's is {actual:?}"
        )),
    }
}

/// The directive reports its errors through oxblade, as a message. Check that message against
/// PHP's exception.
fn check_render_error(
    id: &str,
    message: &str,
    php: &Json,
    base: &std::path::Path,
    difference: Option<&Json>,
) -> Result<(), String> {
    if difference.is_none() {
        assert_eq!(
            php["kind"], "error",
            "{id}: the port failed where PHP did not: {message}"
        );
    }
    assert!(message.starts_with("@translations: "), "{id}: {message}");
    let message = message.trim_start_matches("@translations: ").to_owned();
    let variant = match difference {
        Some(entry) => entry["error"].as_str().expect("the error of a diff- case"),
        None => {
            let class = php["class"].as_str().unwrap_or_default();
            match class {
                "TypeError" => "InvalidJson",
                "Illuminate\\View\\ViewException"
                | "Symfony\\Component\\HttpKernel\\Exception\\ViewException" => {
                    let text = php_message(php, base);
                    if text.starts_with("Translations not found") {
                        "LocaleNotFound"
                    } else if text.starts_with("File does not exist") {
                        "Read"
                    } else {
                        "InvalidJson"
                    }
                }
                other => panic!("{id}: map the PHP exception {other}"),
            }
        }
    };
    let expected_message = match variant {
        "LocaleNotFound" => Ok(php_message(php, base)),
        "Read" => Ok("cannot read ".to_owned()),
        "InvalidJson" => Ok("does not hold a JSON object or array".to_owned()),
        other => Err(format!("{id}: map the port's error {other}")),
    }?;
    if message.contains(&expected_message) {
        Ok(())
    } else {
        Err(format!("{id}: PHP {php:?}\n  port: {message}"))
    }
}

#[test]
fn a_plain_text_render_refuses_the_directive() {
    let base = tempfile::tempdir().expect("a temporary directory");
    plant("shop", base.path(), false);
    let matice = Arc::new(matice(&serde_json::json!({}), base.path()));
    let text =
        oxblade_matice::blade::register(Environment::builder(MemoryLoader::new()).plain_text(true), matice)
            .expect("registered")
            .build();
    let error = text
        .render_str("@translations", Default::default())
        .expect_err("plain text");
    assert!(error.to_string().contains("plain-text view"), "{error}");
}
