//! The provider, the command and the directive inside a Laravel for Rust application: what a
//! user installs and registers.
// Test code: a failed expectation is the test's failure.
#![allow(clippy::expect_used, clippy::unwrap_used)]
#![cfg(feature = "laravel")]

mod common;

use common::plant;
use laravel::config::Config;
use laravel::config::app::Environment;
use laravel::{Application, testing::MakesConsoleRequests, view::view};
use oxblade_laravel::{BladeEngine, BladeServiceProvider, translation::TranslationConfig};
use oxblade_matice::{Matice, MaticeConfig, Restrictions, laravel::MaticeServiceProvider};

/// A booted application whose base path is a temporary directory holding the `shop` tree under
/// `lang/` and one view, `page`.
struct App {
    /// Keeps the application's files alive.
    _base: tempfile::TempDir,
    settings: MaticeConfig,
    application: Application,
}

fn application(template: &str, env: Environment, use_file_in_production: bool) -> App {
    let base = tempfile::tempdir().expect("a temporary directory");
    plant("shop", base.path(), false);
    std::fs::create_dir_all(base.path().join("resources/views")).expect("a views folder");
    std::fs::write(base.path().join("resources/views/page.blade.html"), template).expect("a view");
    let settings = MaticeConfig {
        generate_translations_path: base.path().join("out/matice_translations.js"),
        use_generated_translations_file_in_prod: use_file_in_production,
        ..MaticeConfig::new(base.path())
    };
    let built = Application::configure()
        .for_testing(base.path())
        .with_config({
            let settings = settings.clone();
            move |config: &mut Config, _| {
                config
                    .get_mut::<laravel::config::app::App>()
                    .expect("the app section")
                    .env = env.clone();
                // PHP's `app.locale` and `app.fallback_locale`.
                config.set(TranslationConfig {
                    locale: "fr".into(),
                    fallback_locale: "en".into(),
                });
                config.set(settings);
            }
        })
        .with_providers(|providers| {
            providers.add(BladeServiceProvider::new(|_| BladeEngine::new()));
            providers.add(MaticeServiceProvider::new());
        })
        .create();
    App {
        _base: base,
        settings,
        application: built,
    }
}

async fn boot(app: &App) {
    app.application
        .boot()
        .await
        .map_err(|error| error.to_string())
        .expect("booted");
}

/// Renders `page`; a request locale is set first, as a middleware would.
async fn render(app: &App, request_locale: Option<&str>) -> String {
    app.application
        .scope(async || {
            if let Some(locale) = request_locale {
                oxblade_laravel::translation::set_locale(locale)?;
            }
            view("page", ()).render().map(|html| html.into_string())
        })
        .await
        .expect("rendered")
}

/// What `@translations` must write, from the same settings.
fn expected(app: &App, locale: &str, use_cache: bool, locales: &str, restrictions: &Restrictions) -> String {
    Matice::new(app.settings.clone())
        .with_locale(locale)
        .with_fallback_locale("en")
        .generate_from_blade(use_cache, locales, restrictions)
        .expect("generated")
}

#[tokio::test]
async fn provider_gives_the_directive_the_service_and_the_command() {
    let app = application(
        "@translations([\"fr\"], only: [\"auth\"])",
        Environment::Testing,
        true,
    );
    boot(&app).await;
    assert_eq!(
        render(&app, None).await,
        expected(&app, "fr", false, "fr", &Restrictions::new().only(["auth"]))
    );

    // One `Matice` for the container, built from the application's configuration.
    let matice = app.application.resolve::<Matice>().await;
    assert_eq!(matice.locale(), "fr");
    assert_eq!(matice.fallback_locale(), "en");
    assert_eq!(matice.config(), &app.settings);
    assert_eq!(
        matice
            .generate_from_blade(false, "fr", &Restrictions::new())
            .expect("generated"),
        expected(&app, "fr", false, "fr", &Restrictions::new())
    );

    // The command writes the file, with and without the export statement.
    let path = &app.settings.generate_translations_path;
    assert!(!path.exists(), "nothing is written before the command runs");
    app.application
        .command("matice:generate")
        .await
        .assert_successful()
        // Laravel writes informational lines to stderr, as PHP's Artisan does.
        .assert_error_output_contains("Matice translations file generated at");
    let file = std::fs::read_to_string(path).expect("the generated file");
    assert!(file.ends_with("}\n\nexport {Matice}\n"));
    assert!(file.contains("  locale: 'fr',\n  fallbackLocale: 'en',"));
    app.application
        .command("matice:generate --no-export")
        .await
        .assert_successful();
    assert!(
        std::fs::read_to_string(path)
            .expect("rewritten")
            .ends_with("}\n\n")
    );
}

#[tokio::test]
async fn command_status_and_console_match_php() {
    for id in ["default", "missing-lang-directory"] {
        let case = common::cases("command")
            .into_iter()
            .find(|case| case["id"] == id)
            .expect("a command case");
        let php = common::fixtures("command")
            .into_iter()
            .find(|case| case["id"] == id)
            .expect("a command fixture");
        let base = common::setup(&case);
        let settings = common::matice(&case, base.path()).config().clone();
        let generated_path = settings.generate_translations_path.clone();
        let application = Application::configure()
            .for_testing(base.path())
            .with_config(move |config, _| {
                config.set(settings);
            })
            .with_providers(|providers| {
                providers.add(MaticeServiceProvider::new());
            })
            .create();
        let result = application.command("matice:generate").await;
        assert_eq!(result.output(), "", "{id}");
        let stderr = result
            .error_output()
            .replace(base.path().to_str().expect("a UTF-8 test path"), "<base>");
        if php["kind"] == "error" {
            result.assert_exit_code(php["console"]["status"].as_u64().unwrap().try_into().unwrap());
            // Symfony frames the diagnostic in a box. Compare the message inside it.
            let message = php["message"].as_str().unwrap();
            assert!(php["console"]["output"].as_str().unwrap().contains(message));
            assert_eq!(stderr.trim_end(), message, "{id}");
            assert!(!generated_path.exists(), "{id}");
        } else {
            result.assert_exit_code(php["out"]["status"].as_u64().unwrap().try_into().unwrap());
            assert_eq!(stderr, php["out"]["output"].as_str().unwrap(), "{id}");
        }
    }
}

#[tokio::test]
async fn the_request_locale_is_the_page_s_locale() {
    let app = application("@translations(\"fr\")", Environment::Testing, true);
    boot(&app).await;
    let html = render(&app, Some("de")).await;
    assert_eq!(html, expected(&app, "de", false, "fr", &Restrictions::new()));
    assert!(html.contains("  locale: 'de',\n  fallbackLocale: 'en',"));
    assert_eq!(
        render(&app, None).await,
        expected(&app, "fr", false, "fr", &Restrictions::new())
    );
}

#[tokio::test]
async fn outside_production_the_page_is_always_generated() {
    let app = application("@translations", Environment::Testing, true);
    boot(&app).await;
    app.application
        .command("matice:generate")
        .await
        .assert_successful();
    assert_eq!(
        render(&app, None).await,
        expected(&app, "fr", false, "", &Restrictions::new())
    );
    assert!(!render(&app, None).await.contains("Using cached translations"));
}

#[tokio::test]
async fn production_renders_the_generated_file_and_writes_it_on_the_first_render() {
    let app = application(
        "@translations\n@translations([\"en\"], only: [\"auth\"])",
        Environment::Production,
        true,
    );
    boot(&app).await;
    let path = &app.settings.generate_translations_path;
    assert!(!path.exists(), "booting writes nothing");

    let first = render(&app, Some("de")).await;
    let file = std::fs::read_to_string(path).expect("the first render wrote the file");
    assert!(
        file.contains("  locale: 'fr',"),
        "the application's locale: every request shares this file"
    );
    let mut elements = first.split("<script id=\"matice-translations\">").skip(1);
    let plain = elements.next().expect("the first element");
    let restricted = elements.next().expect("the second element");
    assert!(elements.next().is_none());
    assert!(plain.contains("<!-- Using cached translations -->"));
    assert!(plain.contains("; /*\n") && plain.contains("const Matice = {\n  locale: 'de',"));
    assert!(!plain.contains("export {Matice}"));
    // Restrictions keep the page off the shared file: generated inline, with the request's locale.
    assert!(!restricted.contains("Using cached translations"));
    assert!(restricted.contains("\n; const Matice = {\n  locale: 'de',"));
    assert!(restricted.contains(
        "translations: {\"en\":{\"auth\":{\"failed\":\"These credentials do not match our records.\",\"throttle\":\"Too many login attempts. Please try again in :seconds seconds.\"}}}"
    ));

    // A later request in another locale reads the same file, written in its own locale.
    let second = render(&app, Some("en")).await;
    assert!(second.contains("<!-- Using cached translations -->"));
    assert!(second.contains("const Matice = {\n  locale: 'en',\n  fallbackLocale: 'en',"));
    assert_eq!(std::fs::read_to_string(path).expect("unchanged"), file);
}

#[tokio::test]
async fn production_without_the_flag_generates_the_page() {
    let app = application("@translations", Environment::Production, false);
    boot(&app).await;
    assert_eq!(
        render(&app, None).await,
        expected(&app, "fr", false, "", &Restrictions::new())
    );
    assert!(!app.settings.generate_translations_path.exists());
}

#[tokio::test]
async fn the_provider_s_defaults_follow_the_base_path() {
    let base = tempfile::tempdir().expect("a temporary directory");
    plant("shop", base.path(), false);
    std::fs::create_dir_all(base.path().join("resources/views")).expect("a views folder");
    std::fs::write(
        base.path().join("resources/views/page.blade.html"),
        "@translations",
    )
    .expect("a view");
    let application = Application::configure()
        .for_testing(base.path())
        .with_providers(|providers| {
            providers.add(BladeServiceProvider::new(|_| BladeEngine::new()));
            providers.add(MaticeServiceProvider::new());
        })
        .create();
    application
        .boot()
        .await
        .map_err(|error| error.to_string())
        .expect("booted");
    let matice = application.resolve::<Matice>().await;
    assert_eq!(matice.config(), &MaticeConfig::new(base.path()));
    assert_eq!(matice.locale(), "en");
    assert_eq!(matice.fallback_locale(), "en");
    let html = application
        .scope(async || view("page", ()).render().map(|html| html.into_string()))
        .await
        .expect("rendered");
    assert_eq!(
        html,
        Matice::new(MaticeConfig::new(base.path()))
            .generate_from_blade(false, "", &Restrictions::new())
            .expect("generated")
    );
    assert!(
        !base
            .path()
            .join("resources/assets/js/matice_translations.js")
            .exists()
    );
}

/// An application with the providers and the views given, under a temporary base path.
fn application_with_views(views: &[(&str, &str)]) -> (tempfile::TempDir, Application) {
    let base = tempfile::tempdir().expect("a temporary directory");
    plant("shop", base.path(), false);
    std::fs::create_dir_all(base.path().join("resources/views")).expect("a views folder");
    for (name, template) in views {
        std::fs::write(
            base.path()
                .join("resources/views")
                .join(format!("{name}.blade.html")),
            template,
        )
        .expect("a view");
    }
    let application = Application::configure()
        .for_testing(base.path())
        .with_providers(|providers| {
            providers.add(BladeServiceProvider::new(|_| BladeEngine::new()));
            providers.add(MaticeServiceProvider::new());
        })
        .create();
    (base, application)
}

#[tokio::test]
async fn blade_check_holds_the_arguments_to_the_signature() {
    let (_base, application) = application_with_views(&[
        (
            "good",
            "@translations\n@translations([\"fr\"], only: [\"auth\"], except: \"admin\")",
        ),
        ("bad", "@translations(5)\n@translations([\"en\"], 7)"),
    ]);
    application
        .boot()
        .await
        .map_err(|error| error.to_string())
        .expect("booted");
    let output = application
        .command("blade:check")
        .await
        .assert_failed()
        .output()
        .to_owned();
    assert!(output.contains("bad.blade.html"), "{output}");
    assert!(!output.contains("good.blade.html"), "{output}");
    assert!(output.contains("argument-type"), "{output}");
    assert!(output.contains("2 errors, 0 warnings, 0 unchecked"), "{output}");

    let (_base, application) = application_with_views(&[(
        "good",
        "@translations([\"fr\"], only: [\"auth\"], except: \"admin\")",
    )]);
    application
        .boot()
        .await
        .map_err(|error| error.to_string())
        .expect("booted");
    application
        .command("blade:check")
        .await
        .assert_successful()
        .assert_output_contains("Checked 1 Blade templates");
}
