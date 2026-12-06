# Translation files

oxblade-matice reads a lang directory the way the PHP package does, folder by folder and file by file, with one change: translation groups are JSON files where PHP keeps PHP files. This page shows what is read, in which order, and what is left out.

## The layout

The lang directory holds one folder per locale, and one JSON file per locale:

```text
lang/
├── en/                      the locale folder
│   ├── auth.json            the group `auth`
│   └── admin/
│       └── dashboard.json   the group `admin.dashboard`
├── fr/
│   └── auth.json
├── en.json                  strings without a group
└── fr.json
```

For that directory, `Matice::translations` gives this object, as PHP's `Matice::translations()` gives it:

```json
{"en":{"auth":{"failed":"No"},"admin":{"dashboard":{"title":"Dashboard"}},"Welcome":"Hello"},"fr":{"auth":{"failed":"Non"}}}
```

## Group files

A locale folder is read with the same rules as PHP's `makeFolderFilesTree`:

- Entries whose name starts with a dot are skipped.
- Every other entry gets a key under its stem: the name without its last extension. `dashboard.json` is `dashboard`, and `a.b.c.json` is `a.b`.
- A folder is read the same way, recursively.
- A `.json` file is merged into the entry of its stem. A later entry with the same stem empties an earlier one: `auth.json` followed by `auth.md` leaves `auth` empty, because PHP resets the entry for every entry it meets.

PHP runs `lang/<locale>/<group>.php` files as code. This crate never runs code: a `.php` group file leaves an empty entry. Convert PHP language files to JSON with the oxblade command:

```sh
oxblade lang lang --out lang
```

## Locale JSON files

`lang/<locale>.json` holds strings without a group. They are merged into the locale after its folder, so a key there replaces a group of the same name, in place.

## More JSON paths

PHP also reads every path the application added with `Lang::addJsonPath()`. Laravel for Rust has no such method, so the paths come from the config:

```rust
use oxblade_matice::MaticeConfig;

let config = MaticeConfig {
    json_paths: vec!["resources/translations/shared".into()],
    ..MaticeConfig::new(std::path::Path::new("."))
};
```

Each path holds `<locale>.json` files. They are merged after the lang directory, in the order given; a missing path is skipped.

## Value rules

PHP arrays decide what the JSON looks like, and the crate follows PHP:

- Object keys that are whole numbers become integer keys. Where a file is merged, integer keys are renumbered from 0 in order of appearance: `{"a":1,"5":"five"}` prints as `{"a":1,"0":"five"}`.
- An array prints as a JSON list only when its keys are `0..n-1` in order. An empty object or array prints as `[]`.
- Numbers keep PHP's format: `1.0` prints as `1`, `1e17` as `1.0e+17`.
- A float `-0.0` prints as `-0`.

## Refused values

Three things PHP accepts are refused here, each with an error:

- a `__proto__` key: `Error::ReservedKey`;
- a number that is not finite, such as `1e400`: `Error::InvalidJson`;
- nesting deeper than 128 levels: `Error::InvalidJson`.

See [Security](security.md) for why.

## Next

[Filtering](filtering.md) shows how to export part of the tree.
