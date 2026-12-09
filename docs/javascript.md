# JavaScript

The browser side is the npm package `matice`: it reads the `Matice` object that `@translations` or the generated file provides, and gives `trans`, `__` and `transChoice`. This page shows the two ways to load it and what to expect.

## The package

oxblade-matice does not rewrite the helper. Install the upstream package:

```sh
npm install matice@1.2.0
```

Its JavaScript did not change between that release and the PHP package's 1.3.0. The object this crate writes is the one the package reads, and [`conformance/js/verify.mjs`](https://github.com/bowerbird-si/oxblade-matice/blob/main/conformance/js/verify.mjs) checks that it does.

## The object

A page with `@translations` holds a script element that declares `Matice`:

```js
const Matice = {
  locale: 'fr',
  fallbackLocale: 'en',
  translations: {"fr":{"greet":{"me":"Bonjour!"}},"en":{"greet":{"me":"Hello!"}}}
}
```

The package reads `Matice.locale`, `Matice.fallbackLocale` and `Matice.translations` when it first translates.

## Flow 1: inline in the page

Put `@translations` in the layout, before the application's script. A classic script declares `Matice` for every script that runs after it, and the bundled helper finds it:

```blade
<head>
    @translations
    <script src="/assets/app.js" defer></script>
</head>
```

```js
import { trans } from "matice";

trans("greet.me"); // "Bonjour!" when the locale is fr
```

## Flow 2: the generated file

When the translations come from the generated file instead, import the file and assign it to the global before the helper runs. The file's `Matice` is a module binding; the helper looks for a global:

```js
import { Matice } from "./matice_translations.js";
import { trans } from "matice";

window.Matice = Matice;
```

## The helpers

| Helper | What it does |
| --- | --- |
| `trans(key, options)` | translates; throws when the key is missing |
| `__(key, options)` | translates; returns the key when it is missing |
| `transChoice(key, count, args, locale)` | translates with a plural form |
| `setLocale(locale)`, `getLocale()` | change and read the locale after the page loaded |
| `locales()` | the locales in the object |
| `MaticeLocalizationConfig` | `locale`, `fallbackLocale` and `locales` |

`options` are `args` (the values of `:name` placeholders), `pluralize` and `locale`. The package's README has pluralization and its rules.

## The browser bundle

The README of the PHP package also loads `dist/matice.min.js` from a CDN. That file is a webpack bundle without a library target: loaded with a script tag, it defines no global, so `trans` is not available. Load the package through a bundler, as above. This is why this crate ships no copy of it.

## Next

[The generated file](generated-file.md) writes the file for the second flow.
