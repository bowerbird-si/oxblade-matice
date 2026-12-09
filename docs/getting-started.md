# Getting started

This page installs oxblade-matice, prints a first `Matice` object and registers the directive in a Laravel for Rust application. The program takes a minute to run.

## Prerequisites

- Rust 1.99 or newer.
- For the directive, [oxblade](https://oss.bowerbird.si/oxblade/) 0.5.
- For the service provider and the command, [Laravel for Rust](https://laravel.com/rust) 0.2 with [oxblade-laravel](https://oss.bowerbird.si/oxblade/) 0.5.

The lowest releases that compile are oxblade 0.5.0 and oxblade-laravel 0.5.0; CI tests 0.5.1. The crate enables only oxblade's `check` feature on its own; the `laravel` feature brings the rest through oxblade-laravel.

## Install

The crate is not released yet. Install it from Git until the first release:

```toml
[dependencies]
oxblade-matice = { git = "https://github.com/bowerbird-si/oxblade-matice" }
# The quick start builds its lang directory in a temporary folder.
tempfile = "3"
```

The `laravel` feature is off by default. Add it for the service provider and the command; it turns on `blade` too:

```toml
oxblade-matice = { git = "https://github.com/bowerbird-si/oxblade-matice", features = ["laravel"] }
```

## A first object

The program below builds a lang directory with two locales and prints the script element. It is [`crates/oxblade-matice/examples/quickstart.rs`](https://github.com/bowerbird-si/oxblade-matice/blob/main/crates/oxblade-matice/examples/quickstart.rs), and CI runs it.

```rust
use oxblade_matice::{GenerateOptions, Matice, MaticeConfig};

fn main() -> Result<(), Box<dyn std::error::Error>> {
    let base = tempfile::tempdir()?;
    let lang = base.path().join("lang");
    std::fs::create_dir_all(lang.join("en"))?;
    std::fs::write(lang.join("en/greet.json"), r#"{"hello": "Hello :name!"}"#)?;
    std::fs::write(lang.join("fr.json"), r#"{"hello": "Bonjour :name!"}"#)?;

    let matice = Matice::new(MaticeConfig::new(base.path())).with_locale("fr");
    print!("{}", matice.generate("fr", &GenerateOptions::new())?);
    Ok(())
}
```

It prints:

```html
<!-- Matice Laravel Translations generated -->
<script id="matice-translations">
    <!-- Matice Laravel Translations generated -->
; const Matice = {
  locale: 'fr',
  fallbackLocale: 'en',
  translations: {"fr":{"hello":"Bonjour :name!"},"en":{"greet":{"hello":"Hello :name!"}}}
}
;
</script>
```

`Matice::generate("fr", …)` asks for French and gets the fallback locale `en` with it. The layout is PHP's: the `; ` before the object is in PHP's template too.

## In a Laravel for Rust application

Add `MaticeServiceProvider` next to `BladeServiceProvider`. A view then has `@translations`:

```blade
<h1>@translations(["fr"], only: ["auth"])</h1>
```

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

The provider reads `lang/` under the application's base path. The snippet is the middle of a test that boots the application and renders the view: `switch_the_locale_per_request` in [`tests/recipes.rs`](https://github.com/bowerbird-si/oxblade-matice/blob/main/crates/oxblade-matice/tests/recipes.rs).

## Next

- [The directive](blade.md): its arguments and what it does in production.
- [Translation files](translation-files.md): which files are read.
- [JavaScript](javascript.md): reading the object in the browser.
