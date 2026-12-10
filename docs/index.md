# oxblade-matice

Rust port of `genl/matice`: export Laravel for Rust translations to JavaScript via `@translations` or `matice:generate`.

PHP is the oracle. The output is compared with fixtures that PHP itself produces, case by case, and every deliberate difference is listed in the [README](https://github.com/bowerbird-si/oxblade-matice#differences-from-php).

## Start

| If you want to… | Read |
| --- | --- |
| Install the crate and render a first `Matice` script element | [Getting started](getting-started.md) |
| Register `MaticeServiceProvider`, set `MaticeConfig` and run `matice:generate` | [Laravel for Rust](laravel.md) |

## Guides

| If you want to… | Read |
| --- | --- |
| Understand how `lang/` folders and JSON files are walked and merged | [Translation files](translation-files.md) |
| Use `@translations` in Blade layouts and views | [The directive](blade.md) |
| Limit exported locales and namespaces with `only` and `except` | [Filtering](filtering.md) |
| Build and load the generated ECMAScript module for production | [The generated file](generated-file.md) |
| Call `trans`, `__` and `transChoice` in the browser | [JavaScript](javascript.md) |
| Review script escaping, symlink blocking and size bounds | [Security](security.md) |

## Cookbook

| If you want to… | Read |
| --- | --- |
| Follow tested recipes for filtering, export tests and per-request locales | [Cookbook](cookbook.md) |

## Reference

| If you want to… | Read |
| --- | --- |
| Look up every `Error` variant and fix stale caches or missing globals | [Troubleshooting](troubleshooting.md) |

## Migrating

| If you want to… | Read |
| --- | --- |
| Map `genl/matice` calls, Blade syntax and config keys to Rust | [Migrating from PHP](migrating-from-php.md) |

Community package, not affiliated with Laravel.
