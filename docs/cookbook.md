# Cookbook

Tested oxblade-matice recipes for per-page filtering, export assertions, per-request locales and reading generated bundles.

Every recipe below runs as a test in [`tests/recipes.rs`](https://github.com/bowerbird-si/oxblade-matice/blob/main/crates/oxblade-matice/tests/recipes.rs) on the lang directory shown in [Translation files](translation-files.md).

## Ship only what a page needs

**Goal.** A layout sends two locales and two namespaces to the browser, not the whole tree.

**Setup.** The `shop` lang directory of the tests: locales `de`, `en` and `fr`, with groups `auth`, `passwords` and `admin.dashboard`.

**Template.**

```blade
<h1>@translations(["fr"], only: ["auth"], except: ["admin"])</h1>
```

**How it works.** `["fr"]` names the locales; the fallback locale `en` is added. `only: ["auth"]` is a short name, so it counts for both locales. `except: ["admin"]` runs after `only` and finds nothing to drop here. The page gets this object:

```json
{"fr":{"auth":{"failed":"Ces identifiants ne correspondent pas \u00e0 nos enregistrements."}},"en":{"auth":{"failed":"These credentials do not match our records.","throttle":"Too many login attempts. Please try again in :seconds seconds."}}}
```

**Pitfall.** A page with restrictions never uses the generated file in production. If the page is slow because it reads `lang/` on every request, narrow the tree with the config's `only` instead.

The test is `ship_only_what_a_page_needs`.

## Check what a page exports

**Goal.** A test asserts which strings a page sends, before a change to `only` or `except` ships them all.

**Setup.** `Matice::translations` returns the same object the directive writes.

**Code.**

```rust
let restrictions = Restrictions::new().only(["auth"]);
let exported = matice.translations(["fr"], &restrictions)?.to_json();
```

**How it works.** `to_json` gives PHP's `json_encode` of the tree: non-ASCII text as `\uXXXX`, slashes as `\/`. Compare it with a string, or parse it.

**Pitfall.** `translations` does not add the fallback locale; `generate` and the directive do. The test lists both locales, so that `exported` is what the page holds.

The test is `check_what_a_page_exports`.

## Switch the locale per request

**Goal.** A French visitor gets `Matice.locale === "fr"`, a German visitor `"de"`, from the same view.

**Setup.** A Laravel for Rust application with `BladeServiceProvider` and `MaticeServiceProvider`, and a view with `@translations`.

**Code.** In a middleware, before the view renders:

```rust
oxblade_laravel::translation::set_locale("fr")?;
```

**How it works.** The directive reads the request locale first and the application's locale second. The generated file is not written per locale: in production its `locale` is the locale of the request that wrote it.

**Pitfall.** `set_locale` refuses a locale with `/`, `\`, `..` or a NUL byte, as Laravel does.

The test is `switch_the_locale_per_request`.

## Read the generated file from Rust

**Goal.** A build step writes the file, and a test checks the data that went into it.

**Code.**

```rust
let path = matice.generate_file(true)?;
let json = matice.translations(["en", "fr"], &Restrictions::new())?.to_json();
```

**How it works.** `generate_file` applies the config's `only` and `except`; `translations` applies the ones you pass. With the same filters, the file contains `json`. The recipe's config sets `only` to two paths, and passes no restrictions to `translations`, which then applies the config's.

The test is `read_the_generated_file_before_the_bundler_does`.
