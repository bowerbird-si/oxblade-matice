# Plan: port genl/matice to Laravel for Rust and oxblade

Status: reviewed design of record (revision 2). Issue: GIN-4784. Crate and repository: `oxblade-matice`.
Revision 1 was reviewed on 5 Dec 2026 by Codex `gpt-6.2-sol` (`xhigh`, verdict HOLD, 12 findings) and by
Opus `claude-opus-5-5` (naming and docs). Every finding is folded into this revision; section 11 keeps the
log. Targets: oxblade 0.3, oxblade-laravel 0.3, laravel-rust 0.2.

## 1. Goal

Port [genl/matice](https://github.com/GENL/matice) 1.3.0 (commit `e296770bb0d0ab8e407c754fb7f4e2d226c99e7b`,
MIT, so code may be translated) so a Laravel for Rust application with oxblade can hand its translations to
JavaScript:

- the `@translations` Blade directive, which emits the translations as JSON inside a `<script>` element;
- the `matice:generate` command, which writes a JavaScript file for a bundler;
- locale and namespace filtering (`only`, `except`), and the package's config.

PHP is the oracle. Fixtures compare the emitted JSON and the script tags byte for byte.

Out of scope: the JavaScript helper (`trans`, `__`, `transChoice`, `setLocale`, `getLocale`, `locales`,
`MaticeLocalizationConfig`). It is the upstream npm package `matice` and is not rewritten (section 7).

## 2. What PHP does (read from the source at the pinned commit)

### 2.1 Loading the tree: `Helpers::makeFolderFilesTree($dir)` (`Helpers.php` 21–105)

1. Every directory directly under `dir` (`File::directories`, dot directories skipped) is a locale; the
   directory's name is the key.
2. `readLocaleFolder($folder)`: `scandir` (sorted); for each entry not starting with `.`:
   - `$extension = '.' . Str::afterLast($name, '.')`; `$stem = basename($name, $extension)`. A name with no
     dot is its own stem; `a.b.c` has stem `a.b`; a directory named `v1.0` has stem `v1`.
   - `$tree[$stem] = []`, for every entry, before anything is merged. A later entry with the same stem
     wipes an earlier one: `auth.json` followed by `auth.md` leaves `auth` empty.
   - `is_dir($folder/$stem)` (the stem, not the name) → recurse.
   - `is_file($folder/$name)` → merge the file: `.json` through `json_decode(…, true)`, `.php` through
     `require`. Both go through `array_merge`, so string keys keep their first position and take the later
     value, and integer keys are renumbered from 0 at that level.
3. JSON files directly in `dir` and in every path of `Lang::getLoader()->jsonPaths()` (first-seen order,
   missing paths skipped): each immediate file with the extension `json` (lower-case) is `array_merge`d into
   `$tree[$locale]`, so `lang/en.json` overrides a group of the same name in place.

`json_decode(…, true)` makes integer keys of canonical in-range decimal object keys (`"0"`, `"-1"`), and
keeps `"-0"`, `"+1"`, `"00"` as strings. A locale directory named `123` is an integer key at the root.
`json_encode` prints a PHP array as a JSON array only when its keys are exactly `0..n-1` in order.
`json_decode` returns `null` for invalid JSON and for anything nested deeper than 512; `array_merge(…, null)`
or a scalar root is a `TypeError`.

### 2.2 Filtering: `Helpers::applyTranslationRestrictions(&$t, $locales, $options)` (`Helpers.php` 118–207)

- `only`: `$options['only']` when that key exists, else `config('matice.only')`, through `Arr::wrap`
  (`null` wraps to `[]`). `except`: the same, after `only`.
- `resolveNamespaces($namespaces, $tree, $locales)`:
  - each namespace: `\` → `/`, trim `/` and `\`, drop the text after the last `.`; empty results are skipped;
  - the first path segment is a locale when `isset($tree[$segment])`: the path is kept;
  - otherwise it is a short name and expands to `{locale}/name` for every loaded locale (the requested
    locales, else the tree's keys) for which `isset($tree[$locale])`.
- `only`: when the resolution returns at least one path, `$t = []` and each path is copied with
  `Arr::get($copy, path)` then `Arr::set($t, path, value)`; a path the tree lacks sets `null`.
  `namespaceToDotPath` repeats the normalisation and strips the last `.` again, so `en/a.b.c` becomes `en.a`.
  When the resolution returns nothing, the tree is left whole.
- `except`: `Arr::forget($t, path)` for each resolved path. Numeric keys keep their gaps.
- `Arr::get` and `Arr::forget` try the exact root key first and then walk the dot path; `Arr::set` always
  splits and replaces scalar parents with arrays. `isset` is false for `null`.
- A namespace that is both included and excluded is excluded. Filters decide what is sent to the browser;
  they are not an authorization boundary.

### 2.3 Selecting locales: `translations($locales = [], $options = [])` (`BladeTranslationsGenerator.php` 165–178)

Builds the tree, applies the restrictions, copies each requested locale for which `isset` holds or throws
`LocaleTranslationsFileOrDirNotFoundException` ("Translations not found for locale: `de`"), and returns the
selection, or the whole tree when no locale was requested.

### 2.4 Output: `generate($locales = null, $wrapInHtml = true, $useCache = false, $hasExport = true, $options = [])` (`BladeTranslationsGenerator.php` 50–153)

- A string loses PCRE `\s` and is split on commas without empty fields; an array is taken as is. A non-empty
  selection gets the fallback locale appended and is made unique with PHP's loose string comparison
  (`"1"` and `"1.0"` are the same). `translations()` does neither.
- `$useCache && !$wrapInHtml` aborts with 400 ("Cannot generate translations because when $useCache is true,
  $wrapInHtml also has to be true.").
- Cache hit (`File::exists` on `config('matice.generate_translations_path')`): the file's bytes are inlined,
  every occurrence of `export {Matice}` removed, with the comments "Matice Laravel Translations generated"
  and "Using cached translations". Locales, filters and `$hasExport` play no part.
- Cache miss: `Log::warning` and `error_log`, then the inline path.
- The object (`makeMaticeJSObject`): `const Matice = {\n  locale: '<app locale>',\n  fallbackLocale:
  '<config app.fallback_locale>',\n  translations: <json_encode, default flags>\n}\n`, then `\nexport {Matice}`
  when `$hasExport`. The locales are interpolated without escaping.
- `json_encode` with default flags escapes `"`, `\`, `/`, the short control escapes, and every character
  above ASCII as `\uXXXX`. With `serialize_precision = -1` an integral double prints without a fraction:
  `1.0` is `1`, `1e16` is `10000000000000000`, `1e17` is `1.0e+17`, `-0.0` is `-0`. `json_encode` returns
  `false` for a non-finite number (`1e400` decodes to `INF`), and PHP then prints `translations: ` with
  nothing after it.
- The wrapper (`makeMaticeHtml`): `<!-- Matice Laravel Translations generated -->\n<script
  id="matice-translations">\n    ` + each comment as `<!-- text -->\n` + the object + `;\n</script>`.
  The export marker is stripped on this path too, also inside translations.
- `generateFromBlade($useCache, $locales, $options)`: the cache is switched off when `$options !== []`
  (unknown keys count), then `generate($locales, true, $useCache, true, $options)`.

### 2.5 The directive (`MaticeServiceProvider.php` 58–70)

At compile time: `$expression ?: 'null'`; `$useCache = config === true && app()->isProduction()`; when that
holds and the generated file is missing, `Artisan::call('matice:generate')` (exit status ignored). The
compiled view calls `generateFromBlade($useCache, $expression)`.

### 2.6 The command: `matice:generate {--no-export}` (`TranslationsGeneratorCommand.php`)

Writes a comment header, `Matice::generate(null, false, false, ! --no-export)` and one line feed to
`config('matice.generate_translations_path')`, creating the directory, then prints
`Matice translations file generated at <path>`. The file records the app locale of that moment.

### 2.7 The rest

- Config (`config/matice.php`): `lang_directory` (`lang_path()`), `use_generated_translations_file_in_prod`
  (`true`), `generate_translations_path` (`resource_path('assets/js/matice_translations.js')`), `only`
  (`[]`), `except` (`[]`). Published with `vendor:publish --tag=config`.
- `Translator::macro('list')` and the public static `MaticeServiceProvider::makeFolderFilesTree`: the
  unfiltered tree.
- Container singleton `matice` → `BladeTranslationsGenerator`; facade `Matice` and the alias `Matice`;
  discovery through Composer's `extra.laravel`.
- Exception `LocaleTranslationsFileOrDirNotFoundException`.

## 3. Coverage matrix (becomes `parity.toml`; 36 rows)

| Id | Upstream | Status | Core |
| --- | --- | --- | --- |
| `directive.translations` | `@translations` directive | covered | yes |
| `directive.locales` | no argument, `null`, `"en, fr"`, `["en", "fr"]` | covered | yes |
| `directive.options` | `@translations($locales, ['only' => …, 'except' => …])` | covered | yes |
| `directive.generated-file-in-prod` | cache in production, generation when missing | diverged: the file is written when the directive first renders, not when the view compiles | yes |
| `generator.generate` | `generate(...)` with its five parameters | covered | yes |
| `generator.generate-from-blade` | `generateFromBlade(...)` | covered | yes |
| `generator.cached-file` | reading the generated file | diverged: the file is parsed and encoded again, never inlined as bytes; only the trailing export statement is removed | yes |
| `generator.translations` | `translations($locales, $options)`, unknown locale | covered | yes |
| `generator.locales` | string or list, fallback added, unique | covered | yes |
| `generator.js-object` | `makeMaticeJSObject`: the `Matice` object | diverged: locales are escaped string literals; `<!--` and `<script` are neutralised | yes |
| `generator.html` | `makeMaticeHtml`: comments and `<script id="matice-translations">` | covered | yes |
| `helpers.make-folder-files-tree` | `Helpers::makeFolderFilesTree`, `readLocaleFolder` | covered | yes |
| `helpers.tree-php-files` | `require` of PHP group files | diverged: group files are JSON | yes |
| `helpers.json-paths` | `Lang::getLoader()->jsonPaths()` | covered through `MaticeConfig::json_paths` | no |
| `helpers.apply-translation-restrictions` | `only`, `except`, precedence, overrides | covered | yes |
| `helpers.resolve-namespaces` | short names, full paths, double suffix strip | covered | yes |
| `provider.make-folder-files-tree` | public `MaticeServiceProvider::makeFolderFilesTree` | covered | no |
| `translator.list` | `Translator::macro('list')` | covered: `Matice::list` | no |
| `command.matice-generate` | `matice:generate` | diverged: the header names the Rust command | yes |
| `command.no-export` | `--no-export` | covered | yes |
| `config.lang_directory` | default `lang_path()` | covered | yes |
| `config.use_generated_translations_file_in_prod` | default `true` | covered | yes |
| `config.generate_translations_path` | default `resource_path('assets/js/matice_translations.js')` | covered | yes |
| `config.only` | default `[]` | covered | yes |
| `config.except` | default `[]` | covered | yes |
| `config.publish` | `vendor:publish --tag=config` | diverged: the config is a typed section | no |
| `provider.register-boot` | `MaticeServiceProvider::register` and `boot` | covered | no |
| `provider.discovery` | Composer `extra.laravel` | diverged: the application adds the provider | no |
| `container.matice` | singleton `matice` | covered | no |
| `facade.matice` | `Matice` facade and alias | covered | no |
| `exceptions.locale-not-found` | `LocaleTranslationsFileOrDirNotFoundException` | covered: same message, `Error::LocaleNotFound` | no |
| `errors.typed` | exceptions, `abort(400, …)` | diverged: errors are values | no |
| `tree.value-rules` | integer keys, lists, floats, escapes | covered | yes |
| `tree.reserved-and-range` | `__proto__` keys, `1e400`, depth | diverged: these are errors here | yes |
| `js.exports` | `trans`, `__`, `transChoice`, `setLocale`, `getLocale`, `locales`, `MaticeLocalizationConfig`, `TranslationOptions` | covered: the upstream npm package, unchanged; our object equals the object its own test uses | no |
| `js.browser-bundle` | `dist/matice.min.js` from a CDN | diverged: it defines no global upstream; load the npm package through a bundler | no |

26 covered, 10 diverged, 0 planned: level `full`. Coverage for the tracker is 26 of 36.

## 4. Differences from PHP (each needs a reviewer's acceptance; each is in the README)

1. **Translation groups are JSON files, not executed PHP.** The crate reads `lang/<locale>/<group>.json`
   and `lang/<locale>.json`, the format `oxblade lang` writes and the Blade adapter loads, with PHP's
   rules. A `.php` file leaves an empty entry under its stem, as any file PHP cannot read does.
2. **The JavaScript helper is the npm package `matice`**, not part of this crate (section 7).
3. **The config is code**: `MaticeConfig`, a typed section with PHP's keys and defaults. Nothing to publish.
4. **Locales are escaped.** PHP writes both locales between single quotes as they are. The port writes a
   JavaScript string literal (`'`, `\`, line and paragraph separators, every control character, and every
   `<` as `\uXXXX` or its short escape). Identical bytes for `[A-Za-z0-9_.-]`.
5. **`<!--` and `<script` are neutralised in the translations**: their `<` is written `\u003C`. Together in
   one script element they stop the element's own `</script>` from ending it (HTML tokenizer: escape start,
   double escape start, double escaped). PHP's default escaping already covers `</script` (`\/`) and
   U+2028/U+2029 (`\uXXXX`), and the port matches those bytes.
6. **The generated file is written when the directive first renders**, not when the view compiles: oxblade
   has no compile-time hook with application access. Generation runs before the options switch the cache
   off, and a failed generation is a warning, as PHP ignores the Artisan exit status.
7. **The generated file is written atomically**: a new temporary file in the target directory, then a rename.
8. **The generated file is parsed, never inlined as bytes.** The header comment, the `Matice` object and one
   trailing export statement must match the layout this crate writes (PHP's layout, bar the header). The
   HTML is built again from the file's data through the same encoder as the inline path. A file in another
   form is ignored with a warning and the translations are generated inline.
9. **Only the trailing `export {Matice}` is removed.** PHP removes every occurrence, including inside
   translations.
10. **The generated header names the Rust command**: `To load new translations run: cargo run --
    matice:generate`. Every other byte of the file is PHP's.
11. **Errors are values**: `Error::LocaleNotFound`, `CacheWithoutHtml` (PHP's 400 message), `DirectoryNotFound`,
    `Read`, `InvalidJson`, `ReservedKey`, `DepthExceeded`, `InvalidArgument`, `InvalidCacheFile`, `Write`.
12. **A lang directory nested deeper than 64 levels is an error.** Symbolic links are followed, as PHP
    follows them: the lang directory is a trusted application directory.
13. **Additional JSON paths come from the config** (`MaticeConfig::json_paths`). PHP reads them from the
    translator's loader.
14. **The template syntax is oxblade's**: `@translations(None)`, `@translations(["en"], { only: ["auth"] })`
    or `@translations(["en"], only: ["auth"])`. PHP's array syntax is a compile error in oxblade.
15. **Rejected values**: a JSON object key `__proto__` (in an object literal it sets the prototype instead of
    creating a property); a number out of range such as `1e400` (PHP prints `translations: ` and nothing);
    nesting deeper than 128 levels, the JSON parser's limit (PHP: 512).
16. **`blade:check` checks the arguments.** The directive is registered with a signature through `directive_fn_with_signature` (oxblade 0.3): a number where the locales should be is an `argument-type` error.
17. **Known limits**: a JSON integer `-0` prints `-0` where PHP prints `0` (the JSON parser keeps
    negative zero as a float); a translation set larger than oxblade's output budget (8 MiB) fails the
    render; items of a locale list must be strings.

## 5. Design

### 5.1 One crate, three layers

| Feature | Default | Adds | Depends on |
| --- | --- | --- | --- |
| – | | the tree loader, filtering and the generator | `serde_json` (`preserve_order`), `tracing` |
| `blade` | yes | `blade::register`: `@translations` | oxblade 0.3 |
| `laravel` | no (implies `blade`) | `MaticeServiceProvider`, `matice:generate` | laravel-rust 0.2, oxblade-laravel 0.3 |

Modules: `array` (PHP arrays), `tree`, `restrict`, `generator`, `script` (the generated file and the
JavaScript literals), `blade`, `laravel`. Dev-dependencies: `tempfile`, `tokio`, `html5ever` (the security
test). No `unsafe`, no `unwrap`, every public item documented with its PHP equivalent.

### 5.2 `array`: PHP arrays without PHP

`Key` is an integer or a string; `Value` is null, bool, int, float, string or an ordered array. The module
implements: from JSON (`json_decode(…, true)`), `array_merge`, `Arr::get`/`set`/`forget`, `isset`, and
`json_encode` with PHP's default flags and float format (exponential form when the decimal point sits at or
before `1e-4` or above `1e17`), plus difference 5.

### 5.3 `tree`, `restrict`

As 2.1 and 2.2, with `resolve_namespaces` and `to_dot_path` as their own functions.

### 5.4 Public API (naming from the Opus review)

```rust
/// PHP: `config/matice.php`.
#[derive(Debug, Clone, PartialEq, Eq)]
pub struct MaticeConfig {
    pub lang_directory: PathBuf,                          // PHP: lang_directory
    pub use_generated_translations_file_in_prod: bool,    // PHP: same name, true
    pub generate_translations_path: PathBuf,              // PHP: generate_translations_path
    pub only: Vec<String>,                                // PHP: only
    pub except: Vec<String>,                              // PHP: except
    pub json_paths: Vec<PathBuf>,                         // PHP: Lang::addJsonPath()
}
impl MaticeConfig { pub fn new(base_path: &Path) -> Self }   // PHP's defaults

/// PHP: the `string|string[]|null $locales` parameter of `generate()`.
#[non_exhaustive] pub enum Locales { #[default] All, List(Vec<String>) }   // From<&str> splits on commas

/// PHP: the `$options` array of `@translations` and `generateFromBlade()`.
pub struct Restrictions { /* only, except: Option<Vec<String>>; unknown keys: bool */ }
impl Restrictions {
    pub fn new() -> Self;
    pub fn only(self, namespaces: impl IntoIterator<Item = impl AsRef<str>>) -> Self;
    pub fn except(self, namespaces: impl IntoIterator<Item = impl AsRef<str>>) -> Self;
    pub fn is_empty(&self) -> bool;        // PHP: `$options === []`
}

/// PHP: `$wrapInHtml`, `$useCache`, `$hasExport` and `$options` of `generate()`.
#[non_exhaustive] pub struct GenerateOptions { /* … */ }
impl GenerateOptions {
    pub fn new() -> Self;                  // wrapped in HTML, no cache, export statement, no restrictions
    pub fn wrap_in_html(self, bool) -> Self;
    pub fn use_cache(self, bool) -> Self;
    pub fn has_export(self, bool) -> Self;
    pub fn restrictions(self, Restrictions) -> Self;
}

/// PHP: `BladeTranslationsGenerator`, `app('matice')`, the `Matice` facade.
#[derive(Clone, Debug)] pub struct Matice { /* Arc<MaticeConfig>, locale, fallback_locale */ }
impl Matice {
    pub fn new(config: MaticeConfig) -> Self;                      // locale and fallback "en"
    pub fn with_locale(self, locale: impl Into<String>) -> Self;    // PHP: app()->getLocale()
    pub fn with_fallback_locale(self, locale: impl Into<String>) -> Self;
    pub fn locale(&self) -> &str;
    pub fn fallback_locale(&self) -> &str;
    pub fn config(&self) -> &MaticeConfig;
    pub fn list(&self) -> Result<Translations>;                     // PHP: Lang::list()
    pub fn translations(&self, locales: impl IntoIterator<Item = impl AsRef<str>>, restrictions: &Restrictions) -> Result<Translations>;
    pub fn generate(&self, locales: impl Into<Locales>, options: &GenerateOptions) -> Result<String>;
    pub fn generate_from_blade(&self, use_cache: bool, locales: impl Into<Locales>, restrictions: &Restrictions) -> Result<String>;
    pub fn generate_file(&self, has_export: bool) -> Result<PathBuf>;   // PHP: matice:generate
}

/// PHP: the array `translations()` returns.
#[derive(Clone, Debug, PartialEq)] pub struct Translations { /* … */ }
impl Translations {
    pub fn locales(&self) -> impl Iterator<Item = &str>;
    pub fn get(&self, locale: &str) -> Option<&Value>;
    pub fn to_json(&self) -> String;        // PHP: json_encode($translations), plus difference 5
}
pub use array::{Key, Value};

#[non_exhaustive] pub enum Error { LocaleNotFound(String), CacheWithoutHtml, DirectoryNotFound(PathBuf),
    Read { path: PathBuf, source: Arc<std::io::Error> }, InvalidJson { path: PathBuf },
    ReservedKey { path: PathBuf }, DepthExceeded { path: PathBuf }, InvalidArgument(String),
    InvalidCacheFile(PathBuf), Write { path: PathBuf, source: Arc<std::io::Error> } }
pub type Result<T> = std::result::Result<T, Error>;
```

`MaticeConfig` stays constructible with struct update syntax (the sibling package's convention); the
option types are builders.

### 5.5 `blade`: the directive

`blade::register(builder, Arc<Matice>) -> oxblade::Result<builder>` registers `directive_fn("translations")`
(oxblade 0.3 returns a result). At render:

1. `use_cache = config.use_generated_translations_file_in_prod && request.environment == "production"`.
2. If `use_cache` and the generated file is missing: `generate_file(true)`; a failure is logged as a warning.
3. Arguments (verified with a probe on oxblade 0.3): none or `None` → all locales; a string; a list of
   strings. Restrictions: an unlabeled map (`{ only: ["auth"] }`, a map from the view data) or labeled
   arguments (`only: ["auth"]`, `except: "admin"`). More than two unlabeled arguments, another label, or
   another value type is `Error::InvalidArgument`.
4. The locale is the request's (`oxblade_laravel::translation::set_locale`), else the application's.
5. `generate_from_blade(use_cache, locales, restrictions)` is written with `out.raw`.

### 5.6 `laravel`: provider and command

- `config()`: set `MaticeConfig::new(&config.app.base_path)` when the section is absent, then
  `register_blade_extensions(config, |builder, config| blade::register(builder, matice_from(config)))`.
  The locale and fallback come from `oxblade_laravel::translation::TranslationConfig` when set, else `en`.
- `register()`: `app.commands().add::<TranslationsGeneratorCommand>()` and `app.instance_as(Matice::new(config))`,
  built from the final configuration, the same instance the directive uses.
- `TranslationsGeneratorCommand` (`matice:generate {--no-export}`, `#[laravel::console::command]`):
  `generate_file(! no_export)` then `console.info(format!("Matice translations file generated at {}", …))`.

### 5.7 `script`: the generated file and the literals

- `generate_file`: the header (2.6 with difference 10), `const Matice = {…}\n`, `\nexport {Matice}` when
  requested, one line feed. Written through a new temporary file (`create_new`) in the target directory and
  renamed.
- `parse_generated_file`: optional leading block comments and whitespace; `const Matice = {\n  locale: `;
  a quoted string literal with a strict escape set; `,\n  fallbackLocale: `; a literal; `,\n  translations: `;
  JSON (serde_json, byte offset); `\n}` and either the end, or `\n\nexport {Matice}` and the end. Anything
  else is `Error::InvalidCacheFile`.
- `js_string_literal(text)`: difference 4.

## 6. Parity

### 6.1 Oracle

`conformance/php` pins `genl/matice` 1.3.0, `laravel/framework` 13.45.0 and `orchestra/testbench` ^11.0
(`composer.lock` committed) in the kit's pinned image. `generate.sh` installs the dependencies and runs
`generate.php`, a script that boots one Testbench application per case with `MaticeServiceProvider`, sets
the locale, timezone and INI (`serialize_precision = -1`), and writes one fixture file per case file. It
fails on any exception a case does not expect. Temp paths become `<lang>`, `<out>` and `<base>`.

### 6.2 Cases

- `trees.json`: named trees. `raw` files are written byte for byte on both sides (the primary evidence);
  `json` values are encoded by each side (`json_encode`, `serde_json`); `php` values are written by PHP as
  `<?php return <var_export>;` and by the port as the `.json` file with the same content (migration
  evidence; a tree never mixes a `php` file with a `json` file of the same stem); `dirs` are empty folders.
- `translations.json`, `generate.json`, `directive.json` (PHP template and its oxblade form), `command.json`
  and `js-contract.json` (the tree of upstream's own JavaScript test). Each case names its tree and its
  config, app locale and fallback, locale selection, restrictions, flags, environment and cached file.
- Fixtures (`fixtures/<group>.json`): provenance, then per case `{"id", "kind": "output" | "error", …}`:
  the output (`json_encode` of a tree, the HTML, the file's content and the console line), or the PHP class,
  message and HTTP status.
- `fixtures/differences.json` (hand-maintained, listed in `parity.toml`): for every case whose Rust result
  is a reviewed difference, the reason and the Rust expectation.

Coverage: nested folders; JSON group files; `lang/<locale>.json`; a folder and a file with one stem; dot
entries; unsupported extensions; names with several dots; a `v1.0` folder; empty folders; integer,
canonical, sparse and mixed keys; lists; numbers and floats in each PHP form; `null`, booleans; duplicate
keys; Unicode (astral, U+2028, combining marks); `<`, `>`, `&`, `'`, `</script`, `<!--`, `<script`,
`export {Matice}`; slashes and backslashes; missing root; root that is a file; invalid JSON; a scalar root;
a `__proto__` key; every restriction form (short, full, backslashes, trailing slash, extensions, dotted
names, empty, both included and excluded, a `null` override, unknown keys, overrides replacing the config,
unknown paths, a non-empty `only` that resolves to nothing); additional JSON paths (order, duplicates,
missing); locale selection (all, one, several, duplicates, whitespace, the fallback added, a missing locale,
a locale whose value is null, numeric locale names); every flag combination of `generate()`; the cache
present, absent, a directory in its place; the directive in every argument form and environment (compile
only, cold and warm cache, options on a cold cache, a second request in another locale); the command with
and without `--no-export`.

Target: about 160 cases. `[fixtures] count` is the number of cases.

### 6.3 Rust tests

`tests/tree.rs`, `tests/generate.rs`, `tests/script.rs`, `tests/blade.rs` (feature `blade`),
`tests/laravel.rs` (feature `laravel`) and `tests/script_safety.rs` build each case's tree in a temp
directory and compare with the fixture or, for a listed difference, with `differences.json`; a failure
prints the case id. `script_safety.rs` parses hostile pages with html5ever and asserts that the script
element holds exactly our script and that the content after it is a sibling. Unit tests cover `array`,
`restrict` and `script`.

## 7. The JavaScript helper

The helper is the upstream npm package [`matice`](https://www.npmjs.com/package/matice), pinned to the
artifact `matice-1.2.0.tgz` (sha512 `TMcWkKWctB8kc41UtYxTei8EPRNRBZur3FOLI5glxoxFDyhuW0pMIMwzzSZozATd9vYbk+4uh5dxdtGN+M2PJA==`),
whose CommonJS build and declarations are unchanged since. The port emits the object it reads
(`Matice.locale`, `Matice.fallbackLocale`, `Matice.translations`) and the `export {Matice}` of the
generated file.

Two loading flows, both verified with Node against generated output and recorded in the release PR:
- inline classic script: `@translations` declares `Matice` as a global lexical binding; a later module
  (the helper, bundled) reads it;
- bundled file: `import Matice from "./matice_translations.js"; window.Matice = Matice;` before the helper
  runs, because the helper's free `Matice` is a global lookup.

Not shipped by this crate: a copy of the helper. Upstream's browser bundle `dist/matice.min.js` is a
webpack build without a library target; loaded with a `<script src>` tag it defines no global (checked by
running it in Node with a `Matice` global defined). The npm package works through a bundler. This is an
upstream bug, reported to the orchestrator and not filed by this session. The crate could serve a wrapper
that turns the unchanged CommonJS modules into globals; that is a new artifact upstream does not ship, so
it waits for the orchestrator's decision.

## 8. Security

`security_sensitive = true`: the package turns data files into JavaScript inside HTML, and the locale can
come from a request.

- `design/threat-model.md` before the first feature. Assets: the HTML response, the generated file.
  Inputs: translation files (content may be edited outside engineering), the app and request locale,
  template arguments, the generated file.
- Rules: differences 4, 5, 8, 12, 15. Each has a fixture with PHP's bytes and a test with ours.
- The generated file is read only from `generate_translations_path` and written only there, atomically.
- Fuzz targets with committed corpora: `json_roundtrip` (JSON bytes → `Value` → `json_encode`: the output
  parses, has the same normalized value, and contains none of the raw sequences `</script`, `<!--`,
  `<script`, U+2028, U+2029), `restrict` (arbitrary namespace strings), `script_assembly` (locale strings
  and JSON → the HTML; same sequences absent from the script body, the script element intact under
  html5ever), `directive_arguments` (arbitrary oxblade values → never a panic), `generated_file` (arbitrary
  bytes → parse or `Error`, never a panic).
- Independent reviews before the release: Codex `gpt-6.2-sol` and Codex `gpt-6.2-astra`, both `xhigh`,
  recorded in the release PR.

## 9. Order of work

1. Scaffold, plan (done).
2. Threat model; oracle: Composer project, generator, cases; fixtures from the pinned image.
3. `parity.toml` with every row.
4. Core: `array`, `tree`, `restrict`, `script`, `generator`, with parity tests.
5. `blade` directive; `laravel` provider and command; the HTML parser test; fuzz targets.
6. Docs (Opus outline: index, getting-started, translation-files, blade, filtering, generated-file,
   javascript, laravel, migrating-from-php), README prose through Opus, CHANGELOG.
7. Release audits, release PR, `release.yml`, first publish, docs listing.
