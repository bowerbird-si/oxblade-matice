//! Shared conformance helpers for the integration tests: the cases, PHP's fixtures, the reviewed
//! differences, and the translation trees planted in a temporary directory.
//!
//! PHP is the oracle. `conformance/fixtures/<group>.json` holds what the pinned PHP image produced
//! for every case of `conformance/cases/<group>.json`; `conformance/fixtures/differences.json`
//! holds the port's answer for the cases whose id starts with `diff-`.

#![allow(dead_code)]
// Test support: a failed expectation is the test's failure.
#![allow(clippy::expect_used, clippy::unwrap_used)]

use std::path::{Path, PathBuf};

use oxblade_matice::{Error, Locales, Matice, MaticeConfig, Restrictions};
use serde_json::Value;

/// One line PHP's header names that this crate's header does not.
pub const PHP_HEADER_LINE: &str = "| To load new translations run: php artisan matice:generate";
/// This crate's line, in its place.
pub const RUST_HEADER_LINE: &str = "| To load new translations run: cargo run -- matice:generate";

/// The repository root.
pub fn root() -> PathBuf {
    Path::new(env!("CARGO_MANIFEST_DIR")).join("../..")
}

fn read(path: &Path) -> Vec<u8> {
    std::fs::read(path).unwrap_or_else(|error| panic!("{}: {error}", path.display()))
}

/// The cases of a group, in file order.
pub fn cases(group: &str) -> Vec<Value> {
    let path = root().join("conformance/cases").join(format!("{group}.json"));
    let file: Value =
        serde_json::from_slice(&read(&path)).unwrap_or_else(|error| panic!("{}: {error}", path.display()));
    file["cases"].as_array().expect("cases").clone()
}

/// PHP's output for the cases of a group, by id.
pub fn fixtures(group: &str) -> Vec<Value> {
    let path = root().join("conformance/fixtures").join(format!("{group}.json"));
    let fixture: Value =
        serde_json::from_slice(&read(&path)).unwrap_or_else(|error| panic!("{}: {error}", path.display()));
    assert_eq!(fixture["group"], group, "{path:?} is not the {group} fixture");
    // Committed fixtures come from the pinned image. While developing without Docker, a local
    // run of `php generate.php` may stand in: set OXBLADE_MATICE_LOCAL_FIXTURES=1 for that; CI's
    // parity check still regenerates the committed files in the image and compares.
    if std::env::var_os("OXBLADE_MATICE_LOCAL_FIXTURES").is_none() {
        assert_eq!(
            fixture["generated_by"]["php"], "8.4.27",
            "fixtures come from the pinned image"
        );
    }
    fixture["cases"].as_array().expect("cases").clone()
}

/// The port's answer for a `diff-` case, when it has one.
pub fn difference(group: &str, id: &str) -> Option<Value> {
    let path = root().join("conformance/fixtures/differences.json");
    let differences: Value =
        serde_json::from_slice(&read(&path)).unwrap_or_else(|error| panic!("{}: {error}", path.display()));
    differences["cases"]
        .as_object()
        .and_then(|cases| cases.get(&format!("{group}/{id}")))
        .cloned()
}

/// A temporary directory for a case, with its tree and a lang path that is a file when asked.
pub fn setup(case: &Value) -> tempfile::TempDir {
    let base = tempfile::tempdir().expect("a temporary directory");
    if case["lang_is_file"].as_bool() == Some(true) {
        std::fs::write(base.path().join("lang"), "not a directory\n").expect("a file");
    }
    if let Some(tree) = case["tree"].as_str() {
        let id = case["id"].as_str().unwrap_or_default();
        plant(tree, base.path(), id.starts_with("diff-"));
    }
    base
}

/// Copies a tree from `conformance/lang`, links included: the port refuses symbolic links, so a
/// tree of links stays one of links (PHP's generator copies the files the links point to). For a
/// parity case, a `group.php.json` file becomes the JSON group file `group.json` the port reads
/// where PHP ran `group.php`: the move `oxblade lang` makes. For a `diff-` case the port sees what
/// PHP sees, the `.php` file itself, which it leaves empty.
pub fn plant(tree: &str, base: &Path, literal: bool) {
    fn copy(from: &Path, to: &Path, literal: bool) {
        std::fs::create_dir_all(to).expect("a directory");
        let mut entries: Vec<_> = std::fs::read_dir(from)
            .expect("a directory")
            .map(|entry| entry.expect("an entry").path())
            .collect();
        entries.sort();
        for source in entries {
            let name = source.file_name().expect("a name").to_string_lossy().into_owned();
            let target = to.join(&name);
            let is_link = std::fs::symlink_metadata(&source)
                .expect("metadata")
                .file_type()
                .is_symlink();
            if is_link {
                std::os::unix::fs::symlink(std::fs::read_link(&source).expect("a link target"), &target)
                    .expect("a link");
            } else if source.is_dir() {
                copy(&source, &target, literal);
            } else if let Some(group) = name.strip_suffix(".php.json") {
                let target = to.join(if literal {
                    format!("{group}.php")
                } else {
                    format!("{group}.json")
                });
                if literal {
                    std::fs::write(target, "<?php\n\nreturn [];\n").expect("a PHP file");
                } else {
                    std::fs::copy(&source, target).expect("copied");
                }
            } else {
                std::fs::copy(&source, &target).expect("copied");
            }
        }
    }
    copy(&root().join("conformance/lang").join(tree), base, literal);
}

/// The generator of a case: PHP's config, locale and fallback locale.
pub fn matice(case: &Value, base: &Path) -> Matice {
    let mut config = MaticeConfig {
        lang_directory: base.join("lang"),
        generate_translations_path: base.join("out/matice_translations.js"),
        ..MaticeConfig::new(base)
    };
    if let Some(settings) = case["config"].as_object() {
        for (key, value) in settings.iter() {
            match key.as_str() {
                "only" => config.only = strings(value),
                "except" => config.except = strings(value),
                "use_generated_translations_file_in_prod" => {
                    config.use_generated_translations_file_in_prod = value.as_bool().expect("a bool");
                }
                "json_paths" => {
                    config.json_paths = strings(value).iter().map(|path| base.join(path)).collect();
                }
                "lang_directory" => {
                    config.lang_directory = base.join(value.as_str().expect("a path"));
                }
                "generate_translations_path" => {
                    config.generate_translations_path = base.join(value.as_str().expect("a path"));
                }
                other => panic!("unknown config key {other}"),
            }
        }
    }
    let app = &case["app"];
    Matice::new(config)
        .with_locale(app["locale"].as_str().unwrap_or("en"))
        .with_fallback_locale(app["fallback_locale"].as_str().unwrap_or("en"))
}

fn strings(value: &Value) -> Vec<String> {
    value
        .as_array()
        .expect("a list")
        .iter()
        .map(|item| item.as_str().expect("a string").to_owned())
        .collect()
}

/// The `locales` of a case as `generate()` takes them.
pub fn locales(case: &Value) -> Locales {
    match &case["locales"] {
        Value::String(text) => Locales::from(text.as_str()),
        Value::Array(list) => Locales::List(strings_of(list)),
        Value::Null => Locales::All,
        other => panic!("locales: {other}"),
    }
}

/// The `locales` of a case as `translations()` takes them: a list, nothing added.
pub fn locale_list(case: &Value) -> Vec<String> {
    match &case["locales"] {
        Value::Array(list) => strings_of(list),
        Value::Null => Vec::new(),
        other => panic!("locales: {other}"),
    }
}

fn strings_of(list: &[Value]) -> Vec<String> {
    list.iter()
        .map(|item| item.as_str().expect("a string").to_owned())
        .collect()
}

/// PHP's `Arr::wrap($value)`: `null` is an empty list, a scalar is a list of one.
fn wrapped(value: &Value) -> Vec<String> {
    match value {
        Value::Null => Vec::new(),
        Value::String(text) => vec![text.clone()],
        Value::Bool(value) => vec![if *value { "1" } else { "" }.to_owned()],
        Value::Number(number) => vec![number.to_string()],
        Value::Array(list) => strings_of(list),
        other => panic!("options: {other}"),
    }
}

/// The `options` of a case as PHP's `$options`: a set key replaces the config value.
pub fn restrictions(case: &Value) -> Restrictions {
    let mut restrictions = Restrictions::new();
    if let Some(options) = case["options"].as_object() {
        for (key, value) in options.iter() {
            match key.as_str() {
                "only" => restrictions = restrictions.only(wrapped(value)),
                "except" => restrictions = restrictions.except(wrapped(value)),
                _ => {}
            }
        }
    }
    restrictions
}

/// The flags of a `generate` case.
pub fn options(case: &Value) -> oxblade_matice::GenerateOptions {
    oxblade_matice::GenerateOptions::new()
        .wrap_in_html(case["wrap_in_html"].as_bool().unwrap_or(true))
        .use_cache(case["use_cache"].as_bool().unwrap_or(false))
        .has_export(case["has_export"].as_bool().unwrap_or(true))
        .restrictions(restrictions(case))
}

/// Puts the case's cached file in place, as PHP's generator does before the case.
pub fn prepare_cache(case: &Value, matice: &Matice) {
    let Some(cached) = case.get("cached") else {
        return;
    };
    let path = &matice.config().generate_translations_path;
    if cached["as_dir"].as_bool() == Some(true) {
        std::fs::create_dir_all(path).expect("a directory");
    } else if cached["generated"].as_bool() == Some(true) {
        matice
            .generate_file(cached["no_export"].as_bool() != Some(true))
            .expect("generated");
    } else {
        std::fs::create_dir_all(path.parent().expect("a folder")).expect("a folder");
        std::fs::write(path, cached["content"].as_str().expect("content")).expect("written");
    }
}

/// What the port should produce for one output string of a case: PHP's output with this crate's
/// header line, then the reviewed rewrites of a `diff-` case. Fails when a rewrite no longer
/// matches PHP's output.
pub fn expected(php: &str, difference: Option<&Value>) -> Result<String, String> {
    expected_in(php, difference, None)
}

/// [`expected`] for one output of a directive case, `"html"` or `"file"`: the common rewrites,
/// then those the difference lists for that output alone.
pub fn expected_for(php: &str, difference: Option<&Value>, output: &str) -> Result<String, String> {
    expected_in(php, difference, Some(output))
}

fn expected_in(php: &str, difference: Option<&Value>, output: Option<&str>) -> Result<String, String> {
    let mut text = php.replace(PHP_HEADER_LINE, RUST_HEADER_LINE);
    let Some(entry) = difference else {
        return Ok(text);
    };
    let own = std::iter::once(&entry["replace"]);
    let extra = output.map(|output| &entry[output]["replace"]);
    for rules in own.chain(extra) {
        for rule in rules.as_array().into_iter().flatten() {
            let from = rule["php"].as_str().expect("php");
            let to = rule["rust"].as_str().expect("rust");
            if !text.contains(from) {
                return Err(format!("PHP's output no longer contains {from:?}"));
            }
            text = text.replace(from, to);
        }
    }
    Ok(text)
}

/// PHP's output with every `<base>` replaced by the case directory, for messages.
pub fn php_message(fixture: &Value, base: &Path) -> String {
    fixture["message"]
        .as_str()
        .unwrap_or_default()
        .replace("<base>", &base.display().to_string())
        .split(" (View:")
        .next()
        .unwrap_or_default()
        .to_owned()
}

/// The variant name of an error.
pub fn variant(error: &Error) -> &'static str {
    match error {
        Error::LocaleNotFound(_) => "LocaleNotFound",
        Error::CacheWithoutHtml => "CacheWithoutHtml",
        Error::DirectoryNotFound { .. } => "DirectoryNotFound",
        Error::Read { .. } => "Read",
        Error::InvalidJson { .. } => "InvalidJson",
        Error::ReservedKey { .. } => "ReservedKey",
        Error::DepthExceeded { .. } => "DepthExceeded",
        Error::Symlink { .. } => "Symlink",
        Error::PathTooDeep(_) => "PathTooDeep",
        Error::InputTooLarge { .. } => "InputTooLarge",
        Error::TooManyEntries { .. } => "TooManyEntries",
        Error::InvalidArgument(_) => "InvalidArgument",
        Error::InvalidCacheFile { .. } => "InvalidCacheFile",
        Error::Write { .. } => "Write",
        _ => "another variant",
    }
}

/// Checks the port's error against PHP's: the variant a `diff-` case names, else the one PHP's
/// exception class stands for; and PHP's own message where PHP and the port share it.
pub fn check_error(
    case: &str,
    error: &Error,
    php: &Value,
    base: &Path,
    difference: Option<&Value>,
) -> Result<(), String> {
    if difference.is_none() {
        assert_eq!(
            php["kind"], "error",
            "{case}: the port failed where PHP did not: {error}"
        );
    }
    let message = php_message(php, base);
    let expected = match difference {
        Some(entry) => entry["error"].as_str().expect("the error of a diff- case"),
        None => {
            let class = php["class"].as_str().unwrap_or_default();
            match class {
                "Genl\\Matice\\Exceptions\\LocaleTranslationsFileOrDirNotFoundException" => "LocaleNotFound",
                "Symfony\\Component\\Finder\\Exception\\DirectoryNotFoundException" => "DirectoryNotFound",
                "Symfony\\Component\\HttpKernel\\Exception\\HttpException" => "CacheWithoutHtml",
                "TypeError" => "InvalidJson",
                "Symfony\\Component\\HttpKernel\\Exception\\FileNotFoundException"
                | "Illuminate\\Contracts\\Filesystem\\FileNotFoundException" => "Read",
                "Illuminate\\View\\ViewException"
                | "Symfony\\Component\\HttpKernel\\Exception\\ViewException" => {
                    if message.starts_with("Translations not found") {
                        "LocaleNotFound"
                    } else if message.starts_with("File does not exist") {
                        "Read"
                    } else {
                        "InvalidJson"
                    }
                }
                other => panic!("{case}: map the PHP exception {other}"),
            }
        }
    };
    if variant(error) != expected {
        return Err(format!(
            "{}: PHP {class:?}, port {error}",
            variant(error),
            class = php["class"]
        ));
    }
    // PHP's message is shared where PHP raised; a `diff-` case may be one where PHP did not.
    let shared = difference.is_none()
        && matches!(
            expected,
            "LocaleNotFound" | "DirectoryNotFound" | "CacheWithoutHtml"
        );
    if shared && error.to_string() != message {
        return Err(format!("message: PHP {message:?}, port {:?}", error.to_string()));
    }
    Ok(())
}
