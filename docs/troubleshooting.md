# Troubleshooting

Diagnose every oxblade-matice `Error` variant, stale production translation files, `blade:check` mismatches and browser globals.

## Errors

| Error | Cause | Fix |
| --- | --- | --- |
| `LocaleNotFound(locale)` | A requested locale has no folder or JSON file under the lang directory. The message is PHP's: "Translations not found for locale: `de`". | Add the locale, or check the name. The fallback locale must exist too: it is added to every list. |
| `DirectoryNotFound { path }` | The lang directory, or a JSON path, is not a directory. | Check `lang_directory` and `json_paths`. |
| `InvalidJson { path }` | A JSON file is not valid JSON, does not hold an object or an array, holds a number that is not finite, or nests deeper than 128 levels. | Fix the file. A `.php` file is not read; convert it with `oxblade lang`. |
| `ReservedKey { path }` | A JSON object has a `__proto__` key, a folder or a file is named `__proto__`, or an `only` path has such a segment. | Rename the key, the folder or the file. In a script element it would set the prototype of the object. |
| `Read { path, source }` | A translation file, or the generated file, could not be read. | Check the path and its permissions. A folder where the generated file should be gives this error. |
| `CacheWithoutHtml` | `GenerateOptions::use_cache(true)` with `wrap_in_html(false)`. | The cache needs the HTML wrapper, as in PHP. |
| `InvalidCacheFile { path }` | The generated file exists but is not in the layout this crate writes. | Run `matice:generate` again. A file in another form is ignored with a warning, not inlined. |
| `Write { path, source }` | The generated file could not be written. | Check the folder's permissions. |
| `DepthExceeded { path }` | The lang directory nests deeper than 64 levels. | Remove the nesting. |
| `Symlink { path }` | A symbolic link stands where a locale folder, a group folder or a JSON file would be read. PHP follows links; this crate does not, because a language pack could add translations from a file outside the lang directory. | Replace the link with the folder or the file. The lang directory and the JSON paths themselves may be links. |
| `PathTooDeep(path)` | A namespace of `only` has more than 64 segments. | Shorten the path. |
| `InputTooLarge { path, limit }` | Reading `path` would pass the bytes one load may read: 32 MiB of JSON, 192 MiB for the generated file. | Split the translation set, or select fewer locales. |
| `TooManyEntries { path, limit }` | The folders of one load hold more than 200000 entries. | Remove what does not belong in the lang directory. |

## The page shows "Using cached translations" but `lang/` changed

In production the directive reads the generated file, not `lang/`. Regenerate it after editing translation files:

```sh
cargo run -- matice:generate
```

## `trans` is undefined

The helper did not load, or it loaded before `Matice` existed. Put `@translations` before the application's script, and load `matice` through a bundler (`dist/matice.min.js` defines no global). When importing the generated file directly, assign it to `window.Matice` first:

```js
import { Matice } from './matice_translations';
import { trans } from 'matice';

window.Matice = Matice;
console.log(trans('auth.failed'));
```

## `blade:check` reports `argument-type` for `@translations`

The checker holds the arguments to the directive's signature: the locales are a string, a list of strings or a map, or `None`; the options are a map, a string or a list of strings. See [The directive](blade.md) for the arguments.

## A number prints differently

The port prints numbers as PHP's `json_encode` does: `1.0` as `1`, `1e17` as `1.0e+17`, non-ASCII text as `\uXXXX`. One case differs: an integer `-0` prints `-0` where PHP prints `0`.

## A directive with restrictions or a locale list is slow in production

It reads `lang/` on every request, because a shared generated file cannot hold one page's filters or one locale's pages. Narrow the tree with the config's `only` instead, so that the generated file holds what every page needs.

## The script element is not where the template has it

The directive writes a comment and the element where it stands, and nothing after it. A translation cannot end the element early. If the layout moves it, check the template around the directive: Blade's whitespace rules apply to the line of the directive.
