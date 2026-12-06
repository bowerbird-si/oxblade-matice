# Laravel for Rust

With the `laravel` feature, a Laravel for Rust application gets the directive, the command and the `Matice` service from one service provider, and the settings in one config section. This page shows how to register the provider, what each setting does, and where the locale comes from.

## Register the provider

Add `MaticeServiceProvider` next to `BladeServiceProvider`:

```rust
use oxblade_laravel::{BladeEngine, BladeServiceProvider};
use oxblade_matice::laravel::MaticeServiceProvider;

let application = laravel::Application::configure()
    .with_providers(|providers| {
        providers.add(BladeServiceProvider::new(|_| BladeEngine::new()));
        providers.add(MaticeServiceProvider::new());
    })
    .create();
```

The provider gives `@translations` to Blade, `matice:generate` to the console and `Matice` to the container. Resolve `Matice` where a handler needs the translations in Rust:

```rust
let matice = application.resolve::<oxblade_matice::Matice>().await;
```

## Configuration

The settings are the `MaticeConfig` section. Set them in the application's `with_config` callback; the provider's defaults are PHP's.

| Setting | Default | PHP: `config/matice.php` |
| --- | --- | --- |
| `lang_directory` | `<base path>/lang` | `lang_directory` |
| `use_generated_translations_file_in_prod` | `true` | the same key |
| `generate_translations_path` | `<base path>/resources/assets/js/matice_translations.js` | the same key |
| `only` | `[]` | `only` |
| `except` | `[]` | `except` |
| `json_paths` | `[]` | the paths of `Lang::addJsonPath()` |

```rust
use oxblade_matice::MaticeConfig;

let application = laravel::Application::configure()
    .with_config(|config: &mut laravel::config::Config, _| {
        let matice = config.section_mut::<MaticeConfig>();
        matice.only = vec!["auth".into(), "validation".into()];
    })
    .with_providers(|providers| {
        providers.add(oxblade_laravel::BladeServiceProvider::new(|_| {
            oxblade_laravel::BladeEngine::new()
        }));
        providers.add(MaticeServiceProvider::new());
    })
    .create();
```

`section_mut` changes one setting and keeps the provider's defaults for the others. The test `set_the_config_section` in [`tests/recipes.rs`](https://github.com/bowerbird-si/oxblade-matice/blob/main/crates/oxblade-matice/tests/recipes.rs) runs this callback. PHP publishes a config file with `vendor:publish`; here the section is the config.

## Where the locale comes from

| Value | Source | Default |
| --- | --- | --- |
| `Matice.locale` | the request locale, set with `oxblade_laravel::translation::set_locale` | `TranslationConfig.locale` |
| `Matice.fallbackLocale` | `TranslationConfig.fallback_locale` | `en` |

`TranslationConfig` is oxblade-laravel's section, read from `APP_LOCALE` and `APP_FALLBACK_LOCALE`. `@translations` adds the fallback locale to every list of locales.

## The command

```sh
cargo run -- matice:generate
cargo run -- matice:generate --no-export
```

It writes the file of [The generated file](generated-file.md) and prints where.

## What PHP has and this crate does not

- No config file to publish: the section is set in code.
- No package discovery: the application adds the provider itself.
- No `Matice` facade: the service in the container has the same methods.
