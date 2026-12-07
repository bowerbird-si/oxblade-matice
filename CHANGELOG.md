# Changelog

All notable changes to this package. The format follows
[Keep a Changelog](https://keepachangelog.com/en/1.1.0/), and versions follow the package standards'
versioning rules: while the version is `0.x`, a minor release may break, a patch never does.

## [Unreleased]

### Added

- `Matice`: loading a lang directory, filtering it with `only` and `except`, and writing the `Matice` object as HTML or JavaScript (`generate`, `generate_from_blade`, `generate_file`, `translations`, `list`).
- `@translations` for oxblade 0.3 (`blade::register`): locales as a string or a list, restrictions as a map or named `only:`/`except:` arguments, the request's locale, and the generated file in production. The directive declares its argument types, so `blade:check` reports a wrong argument.
- `MaticeServiceProvider`, `MaticeConfig` and `matice:generate` for Laravel for Rust 0.2 (`laravel` feature).
- The PHP oracle: 215 cases run through genl/matice 1.3.0 in the pinned image, compared case by case, with 28 reviewed differences recorded in `conformance/fixtures/differences.json`.
