# Migrating from PHP

Maps every `genl/matice` call, Blade directive, configuration key and command to its equivalent in oxblade-matice.

## Before you start

- Convert the PHP language files to JSON with `oxblade lang`. The directive reads `lang/<locale>/<group>.json` where PHP ran `lang/<locale>/<group>.php`.
- Keep `lang/<locale>.json` where it is. It is read the same way.

## Calls

| PHP | Rust |
| --- | --- |
| `Matice::translations()` | `matice.translations(Vec::<String>::new(), &Restrictions::new())?` |
| `Matice::translations(['en', 'fr'])` | `matice.translations(["en", "fr"], &Restrictions::new())?` |
| `Matice::translations(['en'], ['only' => 'auth'])` | `matice.translations(["en"], &Restrictions::new().only(["auth"]))?` |
| `Matice::generate()` | `matice.generate("", &GenerateOptions::new())?` |
| `Matice::generate('en, fr')` | `matice.generate("en, fr", &GenerateOptions::new())?` |
| `Matice::generate(null, false)` | `matice.generate("", &GenerateOptions::new().wrap_in_html(false))?` |
| `Matice::generate(null, false, false, false)` | `matice.generate("", &GenerateOptions::new().wrap_in_html(false).has_export(false))?` |
| `Matice::generate(null, true, true)` | `matice.generate("", &GenerateOptions::new().use_cache(true))?` |
| `Matice::generateFromBlade(true, 'en')` | `matice.generate_from_blade(true, "en", &Restrictions::new())?` |
| `Lang::list()` | `matice.list()?` |
| `app('matice')` | `app.resolve::<Matice>().await` |
| `app()->setLocale('fr')` | `oxblade_laravel::translation::set_locale("fr")?` in the request, or `Matice::with_locale` |
| `catch (LocaleTranslationsFileOrDirNotFoundException $e)` | `Err(Error::LocaleNotFound(locale))` |

## Templates

Side by side, PHP Blade and oxblade filter locales and namespaces with the same `@translations` directive:

```blade
{{-- PHP Blade (genl/matice) --}}
@translations(['en', 'fr'], ['only' => ['auth'], 'except' => ['admin']])
```

```blade
{{-- oxblade (oxblade-matice) --}}
@translations(["en", "fr"], only: ["auth"], except: ["admin"])
```

| PHP Blade | oxblade |
| --- | --- |
| `@translations` | `@translations` |
| `@translations('en, fr')` | `@translations("en, fr")` |
| `@translations(['en', 'fr'])` | `@translations(["en", "fr"])` |
| `@translations(null, ['only' => ['auth']])` | `@translations(None, { only: ["auth"] })` |
| `@translations($locale, ['only' => ['auth']])` | `@translations(locale, { only: ["auth"] })` or `@translations(locale, only: ["auth"])` |

`locale` is a field of the view data. Strings use double quotes.

## Configuration

| PHP `config/matice.php` | Rust `MaticeConfig` |
| --- | --- |
| `lang_directory` | `lang_directory` |
| `use_generated_translations_file_in_prod` | `use_generated_translations_file_in_prod` |
| `generate_translations_path` | `generate_translations_path` |
| `only`, `except` | `only`, `except` |
| `Lang::addJsonPath($path)` | `json_paths` |
| `php artisan vendor:publish --tag=config` | nothing to publish: set `MaticeConfig` in `with_config` |

## Commands

| PHP | Rust |
| --- | --- |
| `php artisan matice:generate` | `cargo run -- matice:generate` |
| `php artisan matice:generate --no-export` | `cargo run -- matice:generate --no-export` |

## Every difference

Each item is a row of `parity.toml` with the status `diverged`.

1. **Group files are JSON.** PHP runs `lang/<locale>/<group>.php`. The port reads `lang/<locale>/<group>.json`; a `.php` file leaves an empty entry. Convert with `oxblade lang`.
2. **The config is code.** `MaticeConfig` replaces `config/matice.php`; `vendor:publish` has nothing to publish.
3. **The application adds the provider.** Composer's package discovery has no counterpart: add `MaticeServiceProvider` to the providers.
4. **Errors are values.** `Error` replaces the exception, the `TypeError` and the `abort(400)`. [Troubleshooting](troubleshooting.md) lists each variant.
5. **The locale is escaped.** PHP writes the locale between single quotes as it is; a quote in it breaks the page's script. The port writes a JavaScript string literal.
6. **`<!--` and `<script` are written `\u003C` in translations.** In PHP's output those two sequences together stop the script element from ending. [Security](security.md) shows it.
7. **The generated file is read back, never inlined.** The port parses the file and writes its data again through its own encoder. A file in another form is ignored with a warning. PHP inlines any bytes.
8. **Only the trailing `export {Matice}` is removed.** PHP also removes the text `export {Matice}` inside translations.
9. **The file is written at the first render, not at compile time.** A view that is only compiled writes no file. The file is written with the application's locale, where PHP writes the locale of the request that compiled the view; each page is written in its request's locale. The header of the file names `cargo run -- matice:generate`.
10. **A page or a call that selects locales or sets filters does not use the generated file.** PHP returns the file whatever was asked for, so a filter or an unknown locale was ignored once the file existed.
11. **Some values are refused.** A `__proto__` key, a folder or a file named `__proto__`, an `only` path with such a segment or with more than 64 segments, a number that is not finite and nesting over 128 levels are errors; PHP writes the first, builds the others, prints nothing for the number and decodes up to 512 levels.
12. **Symbolic links below the lang directory are refused.** PHP follows them; a language pack could add translations from a file outside the directory.
13. **One load is bounded.** At most 32 MiB of JSON and 200000 entries, and every folder is read once.
14. **A namespace with a slash is a locale and a path below it.** With a locale named `en.admin`, PHP's `except: ["en/admin"]` removed that locale and kept the group, and `only: ["en.admin/title"]` exported `en`. The locale before the slash is taken as it is spelled.
15. **The helper is the npm package.** It is unchanged and is loaded through a bundler. The CDN bundle of the PHP package's README defines no global.

A known limit: an integer `-0` in a JSON file prints `-0` where PHP prints `0`.

## Check the result

The conformance cases of the repository are PHP's answers for 223 inputs. The port matches each one, except the cases whose id starts with `diff-`, which are the differences above.
