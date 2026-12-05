# Plan: port genl/matice to Laravel for Rust and oxblade

Status: draft for review. Issue: GIN-4784. Crate and repository: `oxblade-matice`.

## 1. Goal

Port [genl/matice](https://github.com/GENL/matice) 1.3.0 (commit `e296770bb0d0ab8e407c754fb7f4e2d226c99e7b`,
MIT, translated code allowed) so a Laravel for Rust application with oxblade can hand its translations to
JavaScript:

- the `@translations` Blade directive, which emits the translations as JSON inside a `<script>` element;
- the `matice:generate` command, which writes a JavaScript file for a bundler;
- locale and namespace filtering (`only`, `except`), and the package's config.

PHP is the oracle. Fixtures compare the emitted JSON and the script tags byte for byte.

Out of scope: the JavaScript helper (`trans`, `__`, `transChoice`, `setLocale`, `getLocale`, `locales`,
`MaticeLocalizationConfig`). It ships as the upstream npm package `matice` and is not rewritten; see section 7.

## 2. What PHP does (read from the source at the pinned commit)

### 2.1 Loading the tree: `Helpers::makeFolderFilesTree($dir)`

1. Every directory directly under `dir` (dot directories skipped) is a locale; its name is the locale key.
2. `readLocaleFolder($folder)`: `scandir` (sorted) and for each entry not starting with `.`:
   - `$extension = '.' . Str::afterLast($name, '.')`, `$stem = basename($name, $extension)`;
   - `$tree[$stem] = []` (so an unreadable file such as `README.md` still creates an empty entry);
   - `is_dir($folder/$stem)` (note: the stem, not the name) → recurse;
   - `is_file($folder/$name)` → merge the file: `.json` via `json_decode(…, true)`, `.php` via `require`.
3. JSON files directly in `dir` and in every `Lang::getLoader()->jsonPaths()` directory: `lang/<locale>.json`
   files are `array_merge`d into `$tree[$locale]` (so they override group files with the same key, in place).

PHP array semantics matter and are part of the contract: `array_merge` keeps string keys in place and
renumbers integer keys from 0; `json_decode` turns canonical decimal object keys into integer keys;
`json_encode` prints a PHP array as a JSON array only when its keys are exactly `0..n-1` in order.

### 2.2 Filtering: `Helpers::applyTranslationRestrictions(&$t, $locales, $options)`

- `only`: the option key when present, else `config('matice.only')`, through `Arr::wrap`.
  Short names (`auth`) expand to `{locale}/auth` for each loaded locale; a full path (`en/auth`) is kept.
  Then `$t = []` and each path is copied with `Arr::get`/`Arr::set` (a missing path sets `null`).
- `except`: same resolution against the already restricted tree, then `Arr::forget`.
- Normalisation of one namespace: `\` → `/`, trim `/` and `\`, drop the text after the last `.` (the
  extension), then `/` → `.` for the dot path.
- A namespace that is both included and excluded is excluded.

### 2.3 Selecting locales: `BladeTranslationsGenerator::translations($locales = [], $options = [])`

Builds the tree, applies the restrictions, then copies each requested locale or throws
`LocaleTranslationsFileOrDirNotFoundException` ("Translations not found for locale: `de`"). With no
locales it returns the whole tree. `isset` decides, so a locale whose value is `null` counts as missing.

### 2.4 Output: `generate($locales = null, $wrapInHtml = true, $useCache = false, $hasExport = true, $options = [])`

- A locale list becomes `locales + [fallback_locale]`, made unique; a string loses all whitespace and is
  split on commas.
- `$useCache && !$wrapInHtml` aborts with 400.
- With `$useCache`: the file at `config('matice.generate_translations_path')` is used when it exists
  (every `export {Matice}` removed by a regex), with the comments "Matice Laravel Translations generated"
  and "Using cached translations"; otherwise a warning and the inline path.
- The JavaScript object (`makeMaticeJSObject`):

  ```js
  const Matice = {
    locale: '<app locale>',
    fallbackLocale: '<config app.fallback_locale>',
    translations: <json_encode default flags>
  }
  <"\nexport {Matice}" when $hasExport>
  ```

  The locales are interpolated unescaped inside single quotes.
- The HTML wrapper (`makeMaticeHtml`): `<!-- Matice Laravel Translations generated -->\n<script
  id="matice-translations">\n    <comments>\n    <object>;\n</script>`.
- `generateFromBlade($useCache, $locales, $options)` turns the cache off when `$options` is not empty and
  calls `generate($locales, true, $useCache, true, $options)`.

### 2.5 The directive: `Blade::directive('translations', …)`

At compile time: `$expression ?: 'null'`; `$useCache = config === true && app()->isProduction()`; when
that is true and the generated file is missing, `Artisan::call('matice:generate')`. The compiled view calls
`generateFromBlade($useCache, $expression)`.

### 2.6 The command: `matice:generate {--no-export}`

Writes a comment header, `Matice::generate(null, false, false, ! --no-export)` and two newlines to
`config('matice.generate_translations_path')`, creating the directory, then prints
`Matice translations file generated at <path>`.

### 2.7 The rest

- Config: `lang_directory` (`lang_path()`), `use_generated_translations_file_in_prod` (`true`),
  `generate_translations_path` (`resource_path('assets/js/matice_translations.js')`), `only` (`[]`),
  `except` (`[]`). Published with `vendor:publish --tag=config`.
- `Translator::macro('list')`: the unfiltered tree.
- Container singleton `matice` → `BladeTranslationsGenerator`; facade `Matice` (`translations`, `generate`,
  `generateFromBlade`).
- Exception `LocaleTranslationsFileOrDirNotFoundException`.

## 3. Coverage matrix (becomes `parity.toml`)

| Id | Upstream | Plan | Core |
| --- | --- | --- | --- |
| `directive.translations` | `@translations` directive | cover: `tests/blade.rs`, `tests/laravel.rs`, directive fixtures | yes |
| `directive.locales` | no argument, `null`, `"en, fr"`, `["en", "fr"]` | cover | yes |
| `directive.options` | `@translations($locales, ['only' => …, 'except' => …])` | cover | yes |
| `directive.generated-file-in-prod` | cache in production, generation when missing, off with options | cover | yes |
| `generator.generate` | `generate(...)` with its five parameters | cover | yes |
| `generator.generate-from-blade` | `generateFromBlade(...)` | cover | yes |
| `generator.cached-file` | reading the generated file, comments, export removal | cover | yes |
| `generator.translations` | `translations($locales, $options)`, unknown locale | cover | yes |
| `generator.locales` | string or list, fallback always included, unique | cover | yes |
| `generator.js-object` | `makeMaticeJSObject`: `Matice` shape, default `json_encode` flags | cover | yes |
| `generator.html` | `makeMaticeHtml`: comments and `<script id="matice-translations">` | cover | yes |
| `helpers.folder-files-tree` | `makeFolderFilesTree`, `readLocaleFolder` | cover for JSON trees; PHP files see `tree.php-files` | yes |
| `helpers.json-paths` | `Lang::getLoader()->jsonPaths()` | cover through `MaticeConfig::json_paths` | no |
| `helpers.apply-translation-restrictions` | `only`, `except`, precedence, overrides | cover | yes |
| `helpers.resolve-namespaces` | short names, full paths, extension stripping | cover | yes |
| `translator.list` | `Translator::macro('list')` | cover: `Matice::list` | no |
| `command.matice-generate` | `matice:generate`, `--no-export` | cover | yes |
| `config.lang_directory` | default `lang_path()` | cover | yes |
| `config.use_generated_translations_file_in_prod` | default `true` | cover | yes |
| `config.generate_translations_path` | default `resource_path('assets/js/matice_translations.js')` | cover | yes |
| `config.only` | default `[]` | cover | yes |
| `config.except` | default `[]` | cover | yes |
| `config.publish` | `vendor:publish --tag=config` | diverge: config is a typed section set in code | no |
| `container.matice` | singleton `matice` | cover: `Matice` bound in the container | no |
| `facade.matice` | `Matice` facade | cover: `Matice` methods | no |
| `exceptions.locale-not-found` | `LocaleTranslationsFileOrDirNotFoundException` | cover the message; the type is `Error::LocaleNotFound` | no |
| `errors.abort-400` | `abort_if($useCache && !$wrapInHtml, 400, …)` | cover the message; a typed `Error` | no |
| `tree.php-files` | `require` of PHP group files | diverge: group files are JSON (see 5.2) | yes |
| `js.helper` | npm package `matice` | diverge: ships as the upstream package, not ported | no |

Planned result: 25 rows, 22 covered, 3 diverged, level `full`.

## 4. Differences from PHP (each needs a reviewer's acceptance)

1. **PHP files are not executed.** A Laravel for Rust application keeps its groups as JSON files
   (`lang/en/auth.json`), the format `oxblade lang` produces and the Blade adapter loads. A `.php` file
   in the lang directory leaves an empty entry, like any file PHP cannot read. Parity is tested by giving
   both sides the same tree, PHP as PHP files and the port as JSON.
2. **The config is code.** `MaticeConfig` is a typed config section with PHP's keys and defaults; there is
   no file to publish.
3. **The JavaScript helper is not ported.** It stays the upstream npm package (section 7).
4. **Locales are escaped.** PHP writes `app()->getLocale()` and the fallback between single quotes without
   escaping them, so a locale containing a quote or a closing script tag breaks the page or injects
   script. The port writes a JavaScript string literal. Output is identical for every locale made of
   letters, digits, `_`, `-` and `.`.
5. **Two sequences are neutralised in the translations.** PHP's `json_encode` already escapes `/` (so
   `</script>` cannot appear) and every non-ASCII character (so U+2028 and U+2029 cannot appear), and the
   port matches that byte for byte. PHP leaves `<!--` and `<script` as they are: together inside one
   script element they put the HTML parser in a state where the element's own `</script>` no longer ends
   it. The port writes `\u003C` for the `<` of those two sequences only.
6. **The generated file is written when the directive renders, not when the view compiles.** oxblade has
   no compile-time hook with application access. In production with the config flag on and no file, the
   first render that needs it writes the file, as PHP's compile step does.
7. **The generated file is written atomically** (a temporary file in the same directory, then a rename).
   PHP's `File::put` can be read half-written by another request.
8. **Errors are values.** PHP throws `LocaleTranslationsFileOrDirNotFoundException`, a `TypeError` for a
   JSON file that does not hold an array, or aborts with 400. The port returns `Error` variants; the
   command and a template that renders one fail with that message.
9. **A lang directory nested deeper than 64 levels is an error** (`Error::DepthExceeded`). PHP follows
   symbolic links without a limit.
10. **Additional JSON paths come from the config** (`MaticeConfig::json_paths`). PHP reads them from the
    translator's loader (`Lang::addJsonPath`), which Laravel for Rust does not have.

Known limits, recorded in `design/decisions/`: a JSON integer `-0` prints as `-0.0` where PHP prints `0`
(the JSON parser keeps negative zero as a float); a translation set larger than oxblade's output budget
(8 MiB by default) fails the render where PHP has no limit.

## 5. Design

### 5.1 One crate, three layers

| Feature | Default | Adds | Depends on |
| --- | --- | --- | --- |
| – | | the tree loader, filtering and the generator | `serde_json` (`preserve_order`), `tracing` |
| `blade` | yes | `blade::register`: `@translations` | oxblade 0.2 |
| `laravel` | no | `MaticeServiceProvider`, `MaticeConfig`, `matice:generate` | laravel-rust 0.2, oxblade-laravel 0.2 |

Same layout as oxblade-icons. Modules: `array` (PHP arrays), `tree`, `restrict`, `generator`, `blade`,
`laravel`. No `unsafe`, no `unwrap`, every public item documented with its PHP equivalent.

### 5.2 `array`: PHP arrays without PHP

`Key` is an integer or a string; `Value` is null, bool, int, float, string or an ordered array. The module
implements:

- from JSON (what `json_decode(…, true)` gives): a JSON array has integer keys; an object's canonical
  decimal keys become integers;
- `array_merge`: string keys keep their first position and take the later value; integer keys are appended
  and renumbered from 0;
- `Arr::get`, `Arr::set`, `Arr::forget` on dot paths, with the literal key tried first;
- `json_encode` with PHP's default flags: `"`, `\`, `/` and the control characters escaped, every
  character above ASCII as `\uXXXX` (surrogate pairs), floats in PHP's `serialize_precision = -1` format
  (`1.0`, `1.0e-5`, `1.0e+16`), and an array printed as a JSON array only for keys `0..n-1` in order;
  plus difference 5.

### 5.3 `tree`: `makeFolderFilesTree`

Reads `lang_directory` exactly as 2.1, following the same string operations for stem and extension, sorted
by file name in byte order, following symbolic links, with the depth cap. Only `.json` files are loaded.

### 5.4 `restrict`: `applyTranslationRestrictions`

As 2.2, with `resolve_namespaces` and `to_dot_path` as its own functions so each has direct tests.

### 5.5 Public API (naming is for the taste review)

```rust
/// PHP: `config/matice.php`.
pub struct MaticeConfig {
    pub lang_directory: PathBuf,
    pub use_generated_translations_file_in_prod: bool,   // true
    pub generate_translations_path: PathBuf,
    pub only: Vec<String>,
    pub except: Vec<String>,
    pub json_paths: Vec<PathBuf>,                        // difference 10
}
impl MaticeConfig { pub fn new(base_path: &Path) -> Self }   // PHP's defaults

/// PHP: `string|string[]|null $locales`.
pub enum Locales { All, List(Vec<String>) }   // From<&str> splits on commas; From<Vec<String>>, From<&[&str]>

/// PHP: `Arr::wrap($value)`: one namespace or a list.
pub enum Namespaces { One(String), Many(Vec<String>) }   // From<&str>, From<Vec<String>>, From<&[&str]>

/// PHP: the `$options` array of `@translations`.
pub struct Options { /* ordered entries */ }
impl Options {
    pub fn new() -> Self;
    pub fn only(self, namespaces: impl Into<Namespaces>) -> Self;    // sets the key
    pub fn except(self, namespaces: impl Into<Namespaces>) -> Self;
    pub fn get(&self, key: &str) -> Option<&Namespaces>;
    pub fn is_empty(&self) -> bool;                                   // PHP: `$options !== []`
}

/// PHP: the parameters of `generate()`.
pub struct Request { pub locales: Locales, pub options: Options, pub wrap_in_html: bool,
                     pub use_cache: bool, pub has_export: bool, pub locale: Option<String> }
impl Request { pub fn new() -> Self; /* builder methods with PHP's names */ }

/// PHP: `app('matice')`, `BladeTranslationsGenerator` and the `Matice` facade.
pub struct Matice { /* MaticeConfig, locale, fallback_locale */ }
impl Matice {
    pub fn new(config: MaticeConfig) -> Self;                    // locale and fallback "en", PHP's defaults
    pub fn locale(self, locale: impl Into<String>) -> Self;       // PHP: `app()->getLocale()`
    pub fn fallback_locale(self, locale: impl Into<String>) -> Self;
    pub fn config(&self) -> &MaticeConfig;
    pub fn list(&self) -> Result<Tree>;                           // PHP: `Translator::list()`
    pub fn translations(&self, locales: impl Into<Locales>, options: &Options) -> Result<Tree>;
    pub fn generate(&self, request: &Request) -> Result<String>;  // PHP: `generate()`
    pub fn generate_from_blade(&self, use_cache: bool, locales: impl Into<Locales>, options: &Options) -> Result<String>;
    pub fn write_generated_file(&self, has_export: bool) -> Result<PathBuf>;   // PHP: `matice:generate`
}

/// PHP: the array `translations()` returns; `to_json()` gives `json_encode`'s bytes.
pub struct Tree { /* ordered locales → value */ }
impl Tree { pub fn locales(&self) -> impl Iterator<Item = &str>; pub fn get(&self, locale: &str) -> Option<&Value>; pub fn to_json(&self) -> Result<String> }

#[non_exhaustive]
pub enum Error {
    LocaleNotFound(String),          // PHP: LocaleTranslationsFileOrDirNotFoundException
    CacheWithoutHtml,                // PHP: abort(400, …)
    DirectoryNotFound(PathBuf),      // PHP: DirectoryNotFoundException
    Read { path: PathBuf, source: Arc<std::io::Error> },
    InvalidJson(PathBuf),            // PHP: TypeError from array_merge(…, null)
    DepthExceeded(PathBuf),
    InvalidArgument(String),         // directive arguments PHP would reject with a TypeError
    Write { path: PathBuf, source: Arc<std::io::Error> },
}
pub type Result<T> = std::result::Result<T, Error>;
```

### 5.6 `blade`: the directive

`blade::register(builder, Arc<Matice>)` registers `directive_fn("translations", …)`. At render:

1. `use_cache = config.use_generated_translations_file_in_prod && request.environment == "production"`.
2. If `use_cache` and the generated file is missing: write it (`write_generated_file(true)`); a failure
   fails the render, as PHP's compile step does.
3. Map the arguments: none or `null` → all locales; a string; a list of strings; a map for the options
   (`only`, `except`, each a string or a list of strings). Anything else is `Error::InvalidArgument`.
4. The locale is the request's (`oxblade_laravel::translation::set_locale`), else the application's.
5. `generate_from_blade(use_cache, locales, options)` is written with `out.raw`.

The oxblade checker reports a custom directive without a static expansion as `unchecked`, not as an
error, so `@translations` passes `blade:check` on oxblade 0.2.

### 5.7 `laravel`: provider and command

- `config()` hook: set `MaticeConfig::new(&config.app.base_path)` when the section is absent, then
  `register_blade_extensions(config, |builder, config| blade::register(builder, matice_from(config)))`.
  The locale and fallback come from `oxblade_laravel::translation::TranslationConfig` when the
  application set it, else `en`.
- `register()`: `app.commands().add::<Generate>()` and `app.instance_as(Matice::new(config))`.
- `matice:generate` with `--no-export` (`#[laravel::console::command]`): writes the file and prints
  PHP's line with `console.info`.

### 5.8 Generated file header

The header comment is PHP's text, byte for byte, including `To load new translations run: php artisan
matice:generate`. The file's bytes are then identical to PHP's, and the production HTML that inlines it
matches the fixtures. The docs give the Rust command. Open question 9.3.

## 6. Parity

### 6.1 Oracle

`conformance/php` pins `genl/matice` 1.3.0, `laravel/framework` 13.45.0 and `orchestra/testbench` ^11.0
in the kit's pinned image. `generate.sh` installs Composer dependencies and runs `generate.php`, a plain
script that boots a Testbench application with `MaticeServiceProvider` and writes one fixture file per case
file. Nothing in the fixtures depends on the clock, randomness or absolute paths: temp paths are replaced
by `<lang>` and `<out>`.

### 6.2 Cases

- `cases/trees.json`: named lang trees. Values are JSON; a `.php` path is written by PHP as
  `<?php return <var_export>;` and by the port as the `.json` file with the same content; `raw` holds exact
  file contents (unreadable extensions, broken JSON).
- `cases/translations.json`: `Matice::translations($locales, $options)` with per-case config (`only`,
  `except`, fallback locale) → `json_encode` of the result, or the exception class and message.
- `cases/generate.json`: `generate()` with every parameter, the cached file present or absent → the string,
  or the abort.
- `cases/directive.json`: Blade templates rendered in a real application (`local`, `production`) → HTML,
  and whether the generated file appeared.
- `cases/command.json`: `matice:generate` with and without `--no-export` → the file's content and the
  console line.

Coverage highlights: a tree with nested folders, JSON group files, `lang/<locale>.json`, a locale folder
and a JSON file with the same stem, dot entries, unreadable extensions, names with several dots, a folder
named `v1.0`, empty folders, integer keys, lists, mixed keys, numbers, floats in every PHP format,
`null`, booleans, duplicate keys, Unicode (astral, U+2028, combining marks), `<`, `>`, `&`, `'`, `</script`,
`<!--`, `<script`, backslashes and slashes; every restriction form (short, full, backslashes, trailing
slash, extensions, empty, both included and excluded, overrides replacing config, unknown paths);
locale selection (all, one, several, duplicates, whitespace, the fallback added, a missing locale, a
locale whose value is null); the generator in every flag combination; the cache present, absent, a
directory in place of the file; the directive in every argument form and environment; the command.

Target: about 150 cases. `[fixtures] count` is the number of cases.

### 6.3 Rust tests

`tests/tree.rs`, `tests/generate.rs`, `tests/blade.rs` (feature `blade`) and `tests/laravel.rs` (feature
`laravel`) build each case's tree in a temp directory and compare with the fixture, printing the case id
on a difference. Unit tests cover `array` (merge, keys, encode) and `restrict` directly.

## 7. The JavaScript helper

The helper is the upstream npm package [`matice`](https://www.npmjs.com/package/matice) (1.2.0, MIT,
`import { trans } from "matice"`); its source did not change between that release and matice 1.3.0. The
port emits the `Matice` object it reads (`Matice.locale`, `Matice.fallbackLocale`,
`Matice.translations`) and the `export {Matice}` of the generated file, so the package works unchanged.

Finding to report to the orchestrator, not to file upstream: `dist/matice.min.js`, the file the upstream
README loads from a CDN, is a webpack bundle with no library target. Loaded with `<script src>` it defines
no global: checked by running it in Node with a `Matice` global defined (`typeof trans` is `undefined`).
Only the CommonJS build, through a bundler, works. So the crate ships no copy of the helper: a copy of
that bundle would do nothing.

## 8. Security

`security_sensitive = true`: the package turns data files into JavaScript inside HTML, and the locale can
come from a request.

- Threat model in `design/threat-model.md`: assets are the HTML response and the generated file; inputs
  are translation files (content, possibly edited outside engineering), the app and request locale,
  template arguments, and the cached file.
- Escaping rules in 4.4 and 4.5, each with a fixture that shows PHP's bytes and a test that shows ours.
- The generated file is only ever read from `generate_translations_path` and written there atomically.
- Fuzz targets with committed corpora: `array_roundtrip` (JSON bytes → `Value` → `json_encode`: the output
  parses, round-trips, and contains none of the raw sequences `</script`, `<!--`, `<script`, U+2028,
  U+2029) and `restrict` (arbitrary namespace strings → restrictions never panic).
- Independent reviews before the release: Codex `gpt-6.2-sol` and Codex `gpt-6.2-astra`, both `xhigh`,
  recorded in the release PR.

## 9. Open questions for the reviewers

1. Is the matrix in section 3 complete against the PHP source?
2. Is difference 5 (escaping `<!--` and `<script`) the right call, or should the port stay byte-identical
   to PHP there?
3. Generated file header: keep PHP's `php artisan matice:generate` line (byte-identical files), or name
   the Rust command?
4. Feature defaults: `blade` on, `laravel` off, like oxblade-icons?
5. API naming (section 5.5).
6. Does anything here need an extension point oxblade 0.2 lacks?

## 10. Order of work

1. Scaffold (done), plan and matrix.
2. Oracle: Composer project, generator, cases, fixtures.
3. Core: `array`, `tree`, `restrict`, `generator`, with parity tests.
4. `blade` directive and `laravel` provider with command.
5. Threat model, fuzz targets, docs, README.
6. Release audits, release PR, `release.yml`, first publish, docs listing.

## 11. Review log (5 Dec 2026)

Reviews of the draft above: Codex `gpt-6.2-sol` at `xhigh` (verdict HOLD, 12 findings) and Opus
`claude-opus-5-5` (naming and docs). Decisions to fold into the sections above, in order:

1. **Directive arguments (blocker 1).** oxblade's `[...]` is a list and `=>` inside it is a conditional
   entry, so PHP's `['only' => …]` is not an options map, and `null` is not a literal. The directive takes
   `@translations`, `@translations(None)`, a string, a list of strings, and a map literal
   (`@translations(["en"], { only: ["auth"] })`) or a map from the view data. PHP template syntax becomes a
   migration difference. The request locale and environment come from `DirectiveContext::request()`.
2. **Filter specification (blocker 2).** Write down exactly: `only` clears the tree only when its
   resolution returns at least one path; a short name expands under the requested locales, else the tree's
   keys, only for locales that pass `isset`; `except` resolves against the restricted tree; the last dot
   suffix is stripped twice (resolver, then dot path); `Arr::get` and `forget` try the exact root key first
   and `set` always splits; `forget` leaves gaps in numeric keys; `only => null` wraps to `[]` and overrides
   the config; unknown option keys filter nothing but switch the cache off. Filters decide what is sent to
   the browser and are not an authorization boundary.
3. **Cached output (blocker 3).** Never inline unverified bytes. Parse the generated file (header, the
   `Matice` object, one trailing export statement), then build the HTML again through our own encoder from
   its data. Escape every `<` in the two locale literals and all control characters there. Remove only the
   trailing export statement, not occurrences inside translations (PHP removes all). Test the final page
   with an HTML parser (html5ever as a dev-dependency): the content after the script stays outside it.
4. **Matrix (blocker 4).** 29 rows in the draft, not 25. Add rows for the public
   `MaticeServiceProvider::makeFolderFilesTree`, the provider's config merge and registration, Composer
   discovery, and `--no-export` on its own. Split the JavaScript row (exports, `TranslationOptions`,
   browser delivery). Every fixture case carries a tagged outcome: output, PHP error (class, message,
   status) or reviewed difference. `parity.toml` starts at `planned`. `security_sensitive = true` from now,
   threat model before the first feature.
5. **JavaScript helper (blocker 5).** Keep the npm package as the helper; do not fork it. Vendor nothing
   until the orchestrator decides, because the upstream browser bundle defines no global. Document both
   loading flows (inline classic script: `Matice` is a global lexical binding; bundled file:
   `window.Matice = Matice`), verify them with Node against generated output, and record the run. A Rust
   test compares our object for the tree of upstream's own JS test with the object that test uses.
6. **Tree (should fix 6).** Locale directories first, then root JSON, then additional paths in first-seen
   order; only immediate lowercase `.json` files; every non-dot entry resets its stem to `[]` before any
   merge, so a later file with the same stem wipes an earlier one; numeric locale names are integer keys
   at the root. Cases for missing root, root that is a file, unreadable JSON, unsupported extensions.
7. **Bytes (should fix 7).** The command appends one line feed. The generated header names the Rust
   command (a recorded byte difference; PHP's header stays in the oracle). Generation at render time
   happens before the options switch the cache off, and its failure is a warning, as PHP ignores the
   Artisan exit status. The file records the app locale of the moment it is written, as in PHP.
8. **Numbers (should fix 8).** Verified locally with PHP 8.5: `json_encode(1.0)` is `1`, `1e16` is
   `10000000000000000`, `1e17` is `1.0e+17`, `-0.0` is `-0`, `json_decode("-0")` is `int(0)`, `1e400` is
   `INF` and `json_encode` returns `false` (PHP prints `translations: ` with nothing after it). Recheck in
   the pinned PHP 8.4 image. A JSON object key `__proto__` is rejected (`Error::ReservedKey`): in an object
   literal it sets the prototype instead of creating a property.
9. **Parity evidence (should fix 9).** Primary suite: identical raw `.json` trees on both sides. The
   PHP-file pairs are migration evidence only. Commit `composer.lock`, set locale, timezone and INI, fail
   regeneration on unexpected exceptions, keep reviewed Rust expectations in
   `conformance/fixtures/differences.json` (hand-maintained).
10. **Bounds (should fix 10).** Temp file created with `create_new` in the target directory, then renamed.
    Symbolic links are followed as PHP does: the lang directory is a trusted application directory.
    Fuzz: JSON round trip, restrictions, locale literal and script assembly, directive arguments, the
    generated-file parser.
11. **API (should fix 11 and Opus).** `blade` on, `laravel` off and implying `blade`; `Request` becomes
    `GenerateOptions` (locales are `generate`'s first argument); `Options` becomes `Restrictions` with
    `only`/`except` builders and a private flag for unknown keys; `Namespaces` is dropped; `Tree` becomes
    `Translations`; `write_generated_file` becomes `generate_file`; `with_locale`/`with_fallback_locale`
    builders with `locale()`/`fallback_locale()` getters; the command type is
    `laravel::TranslationsGeneratorCommand`; `translations` takes a list only; `MaticeConfig` stays
    constructible with struct update syntax (the sibling's convention), the option types are builders.
    Error messages keep PHP's text where PHP has one.
12. **Wording (nit 12).** The directive emits JavaScript that declares `Matice`. `blade:check` reports
    the directive as `unchecked`: that does not fail the check and does not validate the arguments.
