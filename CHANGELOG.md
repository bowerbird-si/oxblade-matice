# Changelog

All notable changes to this package. The format follows
[Keep a Changelog](https://keepachangelog.com/en/1.1.0/), and versions follow the package standards'
versioning rules: while the version is `0.x`, a minor release may break, a patch never does.

## [Unreleased]

## [0.5.0] - 2026-12-27

Requires `oxblade` 0.9 (was 0.8) and `laravel-rust` 0.7 (was 0.5).

### Changed

- **Breaking:** requires `oxblade` 0.9 (was 0.8) and `laravel-rust` 0.7 (was 0.5).

### Migration from 0.4
Update your dependencies in `Cargo.toml`.
Before:

```toml
[dependencies]
oxblade = "0.8"
laravel-rust = "0.5"
oxblade-matice = "0.4"
```

After:

```toml
[dependencies]
oxblade = "0.9"
laravel-rust = "0.7"
oxblade-matice = "0.5"
```

## [0.4.0] - 2026-12-23

Requires `oxblade` 0.8 (was 0.7) and `laravel-rust` 0.5 (was 0.4).

### Changed

- **Breaking:** requires `oxblade` 0.8 (was 0.7) and `laravel-rust` 0.5 (was 0.4).

### Added

- A Discord community badge, a "Questions and help" contact in the issue chooser and `SUPPORT.md`.

### Fixed

- The install commands, feature table and requirement lines in the README and the guides name the current versions.

### Migration from 0.3

Update your dependencies in `Cargo.toml`.

Before:

```toml
[dependencies]
oxblade = "0.7"
laravel-rust = "0.4"
oxblade-matice = "0.3"
```

After:

```toml
[dependencies]
oxblade = "0.8"
laravel-rust = "0.5"
oxblade-matice = "0.4"
```

## [0.3.0] - 2026-12-17

Requires `oxblade` 0.7 (was 0.6) and `laravel-rust` 0.4 (was 0.3).

### Changed

- **Breaking:** requires `oxblade` 0.7 (was 0.6) and `laravel-rust` 0.4 (was 0.3).

### Migration from 0.2

Update your dependencies in `Cargo.toml`.

Before:

```toml
[dependencies]
oxblade = "0.6"
laravel-rust = "0.3"
oxblade-matice = "0.2"
```

After:

```toml
[dependencies]
oxblade = "0.7"
laravel-rust = "0.4"
oxblade-matice = "0.3"
```


## [0.2.1] - 2026-12-12

### Changed

- Expanded the PHP parity cases for directive filters, compile-only rendering, locale escaping and command output.

## [0.2.0] - 2026-12-11

Requires `oxblade` 0.6 (feature `blade`), `oxblade-laravel` 0.6, and `laravel-rust` 0.3 (feature
`laravel`), up from `oxblade` 0.5, `oxblade-laravel` 0.5, and `laravel-rust` 0.2.

### Changed

- **Breaking:** requires `oxblade` 0.6 (was 0.5), `oxblade-laravel` 0.6 (was 0.5), and
  `laravel-rust` 0.3 (was 0.2). Standalone generation (`default-features = false`) still has no
  oxblade or framework dependency.

### Migration from 0.1

Update `oxblade`, `oxblade-matice`, and (with the `laravel` feature) `laravel-rust` and
`oxblade-laravel` together. No changes are needed to `MaticeConfig`, `MaticeServiceProvider`, or
`@translations` calls.

Before:

```toml
[dependencies]
oxblade-matice = { version = "0.1", features = ["laravel"] }
```

After:

```toml
[dependencies]
oxblade-matice = { version = "0.2", features = ["laravel"] }
```

## [0.1.0] - 2026-12-09

### Added

- `Matice`: loading a lang directory, filtering it with `only` and `except`, and writing the `Matice` object as HTML or JavaScript (`generate`, `generate_from_blade`, `generate_file`, `translations`, `list`).
- `@translations` for oxblade 0.5 (`blade::register`): locales as a string or a list, restrictions as a map or named `only:`/`except:` arguments, the request's locale, and the generated file in production. The directive declares its argument types, so `blade:check` reports a wrong argument.
- `MaticeServiceProvider`, `MaticeConfig` and `matice:generate` for Laravel for Rust 0.2 (`laravel` feature).
- The PHP oracle: 223 cases run through genl/matice 1.3.0 in the pinned image, compared case by case, with 40 reviewed differences recorded in `conformance/fixtures/differences.json`.
- What PHP does not do, for translations that a language pack supplies: symbolic links below the lang directory are refused (`Error::Symlink`); one load reads at most 32 MiB of JSON and 200000 entries and reads every folder once; `__proto__` is refused as a folder or a file name and as an `only` path, which may have at most 64 segments; a namespace with a slash is a locale and the path below it, whatever locales are named; the generated file is written with the application's locale, each page is written in its request's locale, and a page or a call that selects locales or sets filters does not use it.
