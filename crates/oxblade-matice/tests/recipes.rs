//! The code of the cookbook recipes (docs/cookbook.md), as tests.
// Test code: a failed expectation is the test's failure.
#![allow(clippy::expect_used, clippy::unwrap_used)]
// Most recipes register the provider: the file needs the `laravel` feature, as tests/laravel.rs does.
#![cfg(feature = "laravel")]
mod common;

use std::sync::Arc;

use common::*;
use oxblade::engine::{Environment, RequestContext};
use oxblade::loader::MemoryLoader;
use oxblade_matice::{GenerateOptions, Matice, MaticeConfig, Restrictions, blade};

/// The lang directory of the recipes: the `shop` tree, moved under `base`.
fn generator(base: &std::path::Path, settings: MaticeConfig) -> Matice {
    plant("shop", base, false);
    Matice::new(settings)
}

#[test]
fn ship_only_what_a_page_needs() {
    let base = tempfile::tempdir().expect("a temporary directory");
    let settings = MaticeConfig {
        generate_translations_path: base.path().join("out/matice_translations.js"),
        ..MaticeConfig::new(base.path())
    };
    let matice = Arc::new(generator(base.path(), settings));
    let environment = blade::register(
        Environment::builder(MemoryLoader::new().view(
            "page",
            r#"<h1>@translations(["fr"], only: ["auth"], except: ["admin"])</h1>"#,
        )),
        Arc::clone(&matice),
    )
    .expect("`translations` is free")
    .build();
    let html = environment.render("page", Default::default()).expect("rendered");
    assert_eq!(
        html,
        format!(
            "<h1>{}</h1>",
            Matice::new(matice.config().clone())
                .generate_from_blade(false, "fr", &Restrictions::new().only(["auth"]).except(["admin"]))
                .expect("generated")
        )
    );
    assert!(html.contains(r#"translations: {"fr":{"auth":{"failed":"Ces identifiants ne correspondent pas \u00e0 nos enregistrements."}},"en":{"auth":"#));
}

#[test]
fn read_the_generated_file_before_the_bundler_does() {
    let base = tempfile::tempdir().expect("a temporary directory");
    let matice = generator(
        base.path(),
        MaticeConfig {
            only: vec!["en/auth".into(), "fr/auth".into()],
            ..MaticeConfig::new(base.path())
        },
    );
    let path = matice.generate_file(true).expect("written");
    let file = std::fs::read_to_string(&path).expect("the generated file");
    assert!(file.ends_with("}\n\nexport {Matice}\n"));
    // The same data, as Rust sees it, without reading the file back. Non-ASCII text is written
    // as \uXXXX, as PHP's json_encode writes it.
    let json = matice
        .translations(["en", "fr"], &Restrictions::new())
        .expect("loaded")
        .to_json();
    assert!(file.contains(&json), "{file}");
    assert_eq!(
        json,
        r#"{"en":{"auth":{"failed":"These credentials do not match our records.","throttle":"Too many login attempts. Please try again in :seconds seconds."}},"fr":{"auth":{"failed":"Ces identifiants ne correspondent pas \u00e0 nos enregistrements."}}}"#
    );
}

#[tokio::test]
async fn switch_the_locale_per_request() {
    let base = tempfile::tempdir().expect("a temporary directory");
    plant("shop", base.path(), false);
    std::fs::create_dir_all(base.path().join("resources/views")).expect("a views folder");
    std::fs::write(
        base.path().join("resources/views/page.blade.html"),
        "@translations",
    )
    .expect("a view");
    let root = base.path().to_path_buf();
    let application = laravel::Application::configure()
        .for_testing(&root)
        .with_config(move |config: &mut laravel::config::Config, _| {
            config.set(MaticeConfig::new(&root));
        })
        .with_providers(|providers| {
            providers.add(oxblade_laravel::BladeServiceProvider::new(|_| {
                oxblade_laravel::BladeEngine::new()
            }));
            providers.add(oxblade_matice::laravel::MaticeServiceProvider::new());
        })
        .create();
    application
        .boot()
        .await
        .map_err(|error| error.to_string())
        .expect("booted");
    let page = |locale: &'static str| {
        application.scope(async move || {
            // A middleware does this before the view renders.
            oxblade_laravel::translation::set_locale(locale)?;
            laravel::view::view("page", ())
                .render()
                .map(|html| html.into_string())
        })
    };
    let french = page("fr").await.expect("rendered");
    let german = page("de").await.expect("rendered");
    assert!(french.contains("\n  locale: 'fr',\n  fallbackLocale: 'en',\n"));
    assert!(german.contains("\n  locale: 'de',\n  fallbackLocale: 'en',\n"));
}

#[test]
fn check_what_a_page_exports() {
    let base = tempfile::tempdir().expect("a temporary directory");
    let settings = MaticeConfig::new(base.path());
    let matice = generator(base.path(), settings);
    let restrictions = Restrictions::new().only(["auth"]);
    // `generate` adds the fallback locale, so list it here too.
    let exported = matice
        .translations(["fr", "en"], &restrictions)
        .expect("loaded")
        .to_json();
    assert_eq!(
        exported,
        r#"{"fr":{"auth":{"failed":"Ces identifiants ne correspondent pas \u00e0 nos enregistrements."}},"en":{"auth":{"failed":"These credentials do not match our records.","throttle":"Too many login attempts. Please try again in :seconds seconds."}}}"#
    );
    let page = matice
        .generate("fr", &GenerateOptions::from(restrictions))
        .expect("generated");
    assert!(page.contains(&exported));
    assert!(!page.contains("passwords"));
}

#[test]
fn the_directive_without_laravel() {
    let base = tempfile::tempdir().expect("a temporary directory");
    let matice = Arc::new(generator(base.path(), MaticeConfig::new(base.path())));
    let environment = blade::register(
        Environment::builder(MemoryLoader::new().view("page", "@translations")),
        Arc::clone(&matice),
    )
    .expect("registered")
    .build();
    let request = RequestContext::default()
        .with_locale("fr")
        .with_environment("local");
    let html = environment
        .render_layers("page", [Default::default()], &request, None)
        .expect("rendered");
    assert!(html.contains("\n  locale: 'fr',\n"));
}

#[tokio::test]
async fn set_the_config_section() {
    let base = tempfile::tempdir().expect("a temporary directory");
    plant("shop", base.path(), false);
    let root = base.path().to_path_buf();
    let application = laravel::Application::configure()
        .for_testing(&root)
        .with_config(|config: &mut laravel::config::Config, _| {
            let matice = config.section_mut::<MaticeConfig>();
            matice.only = vec!["en/auth".into(), "fr/auth".into()];
        })
        .with_providers(|providers| {
            providers.add(oxblade_laravel::BladeServiceProvider::new(|_| {
                oxblade_laravel::BladeEngine::new()
            }));
            providers.add(oxblade_matice::laravel::MaticeServiceProvider::new());
        })
        .create();
    application
        .boot()
        .await
        .map_err(|error| error.to_string())
        .expect("booted");
    let matice = application.resolve::<Matice>().await;
    // The provider's defaults stay where the callback set nothing.
    assert_eq!(
        matice.config(),
        &MaticeConfig {
            only: vec!["en/auth".into(), "fr/auth".into()],
            ..MaticeConfig::new(base.path())
        }
    );
}
