# Security

oxblade-matice turns data files into JavaScript inside an HTML page. This page says what it treats as trusted, what it enforces, and what the application must still do. To report a vulnerability, use the [security policy](../SECURITY.md).

## What is trusted, and what is data

| Trusted | Treated as data |
| --- | --- |
| The application's code and configuration: `MaticeConfig` and its paths | Translation files, which editors, vendors and CMS exports write |
| The deployment: the lang directory, the symbolic links in it, the folder of the generated file | The application locale and the request locale, when an application derives them from a request |
| Template authors, who write the directive's arguments | Argument values that templates pass from request data |
| A generated file this crate wrote | Any other file at the same path |

## What the package enforces

- **A translation cannot end the script element.** Every `/` is written `\/`, as PHP's `json_encode` writes it, so `</script>` cannot occur.
- **A translation cannot change how the element ends.** Inside a script element, `<!--` followed by `<script` puts the HTML tokenizer in a state where the element's own `</script>` no longer ends it. The `<` of both sequences is written `\u003C`. PHP writes `<`; the test `the_same_pages_from_php_s_bytes_break` shows PHP's bytes swallowing the rest of the page in html5ever.
- **Line and paragraph separators cannot end a string.** U+2028 and U+2029 are written `\u2028` and `\u2029`, as PHP writes every non-ASCII character.
- **A locale is a string literal.** `'`, `\`, line breaks, both separators and every `<` are escaped. PHP writes the locale as it is, so a locale with a quote breaks the page's script.
- **`__proto__` is refused.** In an object literal it would set the prototype instead of adding a property.
- **The generated file is never inlined as it is.** It is parsed: a comment, the `Matice` object with three fields, one optional export statement, nothing else. The page is written again from its data through the same encoder.
- **The file is written whole or not at all.** A temporary file in the same folder, then a rename.
- **A symbolic-link cycle ends.** Recursion stops at 64 levels.
- **A plain-text view refuses the directive.**

Each rule is a test in `tests/script_safety.rs`, `tests/generate.rs` or `tests/translations.rs`, and a fuzz target in `fuzz/`.

## What the application must still do

- Keep secrets out of translation files. `only` and `except` decide what the browser receives; they are not access control.
- Own the lang directory and the folder of the generated file. A translation is content the browser executes as code only in the sense that any JSON is: but a writer of these files controls what every visitor's page says.
- Bound the size of the translation set. Files are not bounded; oxblade's render budget (8 MiB by default) bounds what a template writes.
- Keep the helper `matice` from npm at the version tested with, 1.2.0.

## Known limits

- Files are not size-bounded, and the output budget is charged after the script is built.
- A locale that Laravel for Rust accepts may hold any character; the escaping handles all of them, but a validation at the edge of the application is still the application's.
