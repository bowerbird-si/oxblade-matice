# Filtering

A lang directory often holds more than a page may send: admin screens, long validation texts, passwords reset messages. `only` and `except` choose what leaves the server, in the config for every page or in one directive for one page. This page has the rules, which are PHP's.

## Two settings

- `only` in `MaticeConfig` keeps those namespaces and drops every other one.
- `except` in `MaticeConfig` drops those namespaces.

Both are lists of paths under the lang directory. They decide what the browser receives; they are not access control. Do not keep secrets in translation files.

## Paths

A path is a locale folder with groups under it, or a short name:

| Path | Meaning |
| --- | --- |
| `en/auth` | the group `auth` of locale `en` |
| `en/admin` | the folder `admin` of locale `en`, with everything under it |
| `en/admin/dashboard` | one group under a folder |
| `auth` | the group `auth`, under every locale |
| `en` | the whole locale `en` |

A short name counts for every locale the tree holds. With `Matice::translations(["fr"], …)`, it counts for `fr` only.

## Normalisation

Before a path is used:

- backslashes become slashes;
- slashes at both ends go: `en/admin/` is `en/admin`;
- the text after the last dot goes: `en/auth.php` and `en/auth.json` are `en/auth`.

## Rules

- When a path is both included and excluded, it is excluded.
- `except` runs after `only`, on the tree `only` left. A path of `except` that names a locale `only` dropped is read as a short name.
- An unknown path includes nothing. `only: ["en/nowhere"]` gives `en` a `null` entry named `nowhere`.
- An empty `only` list keeps everything.
- `only: [""]` or `only: ["."]` keeps everything: an empty path is skipped.

## Per page

The arguments of `@translations` replace the config for that page. A key that is present replaces the config value, even with an empty list:

```blade
{{-- the config's `except` still applies, `only` is replaced --}}
@translations(["en"], only: ["auth", "validation"])
```

A page with restrictions, or with a locale list, never uses the generated file in production; see [The generated file](generated-file.md).

A namespace with a slash is a locale and the path below it: `en/admin` is the group `admin` of the locale `en`, even when a locale is named `en.admin` (the file `lang/en.admin.json`), and `en.admin/title` is the path `title` of that locale. PHP joins the first into `en.admin`, and its lookup of the exact key finds that locale first, so `except: ["en/admin"]` kept the group and removed the locale. It strips the text after the last dot of the second before it looks for the locale, so that name ended as `en`.

`__proto__` is refused as a namespace, as it is as a key, and a namespace of `only` may have at most 64 segments.

## From Rust

`Restrictions` holds the per-call filters, and `Matice::translations` takes the locales:

```rust
use oxblade_matice::{Restrictions};

let restrictions = Restrictions::new().only(["auth"]).except(["admin"]);
```

`check_what_a_page_exports` in [`tests/recipes.rs`](https://github.com/bowerbird-si/oxblade-matice/blob/main/crates/oxblade-matice/tests/recipes.rs) shows a test that reads what a page will export.

## Next

[The generated file](generated-file.md) writes the whole tree to disk.
