# The directive

`@translations` writes the translations into a page as one script element that declares `Matice`. This page shows how to register it, what its arguments mean, and what it does in production.

## Register

With a Laravel for Rust application, `MaticeServiceProvider` registers the directive; see [Laravel for Rust](laravel.md). On its own, an oxblade environment gets it from `blade::register`:

```rust
use std::sync::Arc;

use oxblade::engine::Environment;
use oxblade::loader::MemoryLoader;
use oxblade_matice::{Matice, MaticeConfig, blade};

let matice = Arc::new(Matice::new(MaticeConfig::new(std::path::Path::new("."))));
let environment = blade::register(
    Environment::builder(MemoryLoader::new()).view("page", "@translations"),
    matice,
)?
.build();
let html = environment.render("page", Default::default())?;
```

This is `the_directive_without_laravel` in [`tests/recipes.rs`](https://github.com/bowerbird-si/oxblade-matice/blob/main/crates/oxblade-matice/tests/recipes.rs), with a request locale added.

## What it writes

The element holds JavaScript that declares `Matice` with three fields: `locale`, `fallbackLocale` and `translations`. The JSON of `translations` has one key per locale. The npm package reads it; see [JavaScript](javascript.md).

```html
<!-- Matice Laravel Translations generated -->
<script id="matice-translations">
    <!-- Matice Laravel Translations generated -->
; const Matice = {
  locale: 'fr',
  fallbackLocale: 'en',
  translations: {"fr":{"hello":"Bonjour"},"en":{"hello":"Hello"}}
}
;
</script>
```

## Arguments

`@translations` takes the locales and the restrictions. Both are optional.

| Template | Locales |
| --- | --- |
| `@translations` or `@translations()` | every locale |
| `@translations(None)` | every locale |
| `@translations("en, fr")` | `en` and `fr`; the commas split the string |
| `@translations(["en", "fr"])` | `en` and `fr` |

The fallback locale is always added to a list. `@translations("fr")` with fallback `en` writes both.

The restrictions say which namespaces to export. They can be a map or named arguments:

```blade
@translations(["en"], { only: ["auth"] })
@translations(["en"], only: ["auth"], except: ["admin"])
```

A map from the view data works too. [Filtering](filtering.md) has the rules.

PHP's array syntax does not compile in oxblade: `['only' => ['auth']]` is not a map here.

## The locale

`Matice.locale` is the locale of the request when one was set with `oxblade_laravel::translation::set_locale`, and the application's locale otherwise. The fallback locale comes from `TranslationConfig`, or is `en`.

## In production

With `use_generated_translations_file_in_prod` on, in the `production` environment the directive uses the generated file instead of reading `lang/`:

- When the file exists, its data is written into the page, under the comment `Using cached translations`.
- When it is missing, the first render writes it, with the locale of that request.
- A directive with restrictions never uses the file: a shared file cannot hold one page's filters, so that page is generated from `lang/`.

[The generated file](generated-file.md) has the details.

## Plain-text views

A plain-text view has no place for a script element. There `@translations` is a render error.

## The checker

`blade:check` checks the arguments against the directive's signature. The locales are a string, a list of strings or a map, or `None`; the options are a map, a string or a list of strings. A number where the locales should be is an error the checker reports:

```text
error[argument-type]: expected Option<String | List<String> | Map<String, Any>>, found Int
  --> resources/views/page.blade.html:1:15
1 | @translations(5)
```

## Next

[JavaScript](javascript.md) reads the object in the browser.
