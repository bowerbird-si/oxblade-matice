# Conformance

PHP is the oracle. The pinned PHP project in `php/` runs every case in `cases/` through genl/matice
1.3.0 and writes the results to `fixtures/`. The Rust tests compare the package's output with those
fixtures.

```text
conformance/
├── cases/       inputs: one case per call or scenario, each with a stable id
├── lang/        the translation trees the cases use, one folder per tree, as real files
├── php/         the Composer project that pins genl/matice 1.3.0 and Laravel 13.45.0
├── fixtures/    PHP's output, generated and committed, with provenance; differences.json is hand-maintained
├── js/          verify.mjs: the npm helper against the object (maintainer check)
└── generate.sh  the regeneration command named in parity.toml
```

## Trees

A tree under `lang/` is copied into a fresh directory for each case that names it, under `<base>/`.
The lang directory is `<base>/lang`. Files are copied as they are, so both PHP and the port read the
same bytes. One exception proves the move from PHP files to JSON files: a file named `group.php.json`
is written for PHP as `group.php`, a PHP file that returns the JSON's content, and the port reads it as
the JSON group file `group.json`.

## Cases

One line per case in each `cases/*.json` file. A case names its tree and its config, app locale and
fallback locale, locale selection, restrictions, flags, environment and cached file. Case ids that
start with `diff-` are reviewed differences: the port's answer is in `fixtures/differences.json`.

- `translations.json`: `Matice::translations($locales, $options)`. The fixture holds
  `json_encode` of the result, or the exception.
- `generate.json`: `Matice::generate(...)` with every parameter. The fixture holds the string, or the
  exception. `cached: {generated: true}` writes the file with `matice:generate` first.
- `command.json`: `matice:generate`. The fixture holds the exit status, the console output and the file.
- `directive.json`: `@translations` rendered from a real view file, once per request. `template` is the
  PHP Blade and `oxblade` the oxblade form the port renders. The fixture holds the HTML of every request
  and the generated file's content afterwards.

An entry of `fixtures/differences.json` says why the port differs and what it answers: `error` names
the `Error` variant; `replace` rewrites PHP's output into the port's, string by string, and `html` or
`file` add rewrites for the pages or for the generated file of a directive case alone; `same_as`
names a case whose PHP output is the port's answer, and `html_same_as` one whose pages are; `out`
replaces PHP's output. A rewrite that no longer matches PHP's output fails the test.

## The JavaScript helper

`js/verify.mjs` is a maintainer check, not a test: it downloads the npm package `matice` 1.2.0,
checks its integrity, and runs its helper against the object in three loading flows (an inline
script, the generated file, and the page the quick start prints).

```sh
node conformance/js/verify.mjs
```

## Regenerate

Regenerate in the pinned image (`[environment] image` in `parity.toml`), then compare:

```sh
scripts/kit parity regenerate
scripts/kit parity check     # fails if the committed fixtures differ from what PHP generates
```

Never edit a fixture by hand. The php-parity skill describes cases, diffs and differences from PHP.
