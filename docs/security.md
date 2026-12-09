# Security

oxblade-matice turns data files into JavaScript inside an HTML page. This page says what it treats as trusted, what it enforces, and what the application must still do. To report a vulnerability, use the [security policy](../SECURITY.md).

## What is trusted, and what is data

| Trusted | Treated as data |
| --- | --- |
| The application's code and configuration: `MaticeConfig` and its paths | Translation files, which editors, vendors and CMS exports write |
| The deployment: the lang directory and the JSON paths, the folder of the generated file | The names and the links inside the lang directory; the application locale and the request locale, when an application derives them from a request |
| Template authors, who write the directive's arguments | Argument values that templates pass from request data |
| A generated file this crate wrote | Any other file at the same path |

## What the package enforces

- **A translation cannot end the script element.** Every `/` is written `\/`, as PHP's `json_encode` writes it, so `</script>` cannot occur.
- **A translation cannot change how the element ends.** Inside a script element, `<!--` followed by `<script` puts the HTML tokenizer in a state where the element's own `</script>` no longer ends it. The `<` of both sequences is written `\u003C`. PHP writes `<`; the test `the_same_pages_from_php_s_bytes_break` shows PHP's bytes swallowing the rest of the page in html5ever.
- **Line and paragraph separators cannot end a string.** U+2028 and U+2029 are written `\u2028` and `\u2029`, as PHP writes every non-ASCII character.
- **A locale is a string literal.** `'`, `\`, line breaks, both separators, every `<` and every other control character are escaped, so a locale cannot end the string and the generated file always reads back. PHP writes the locale as it is, so a locale with a quote breaks the page's script.
- **`__proto__` is refused everywhere.** As a JSON key, as a folder or a file name, and as a segment of an `only` path: in an object literal it would set the prototype instead of adding a property.
- **The generated file is never inlined as it is.** It is parsed: a comment, the `Matice` object with three fields, one optional export statement, nothing else. The page is written again from its data through the same encoder.
- **The generated file serves pages that ask for all of it.** It is written with the application's locale. A page or a call that selects locales or sets filters gets its own object, so a filter cannot be bypassed by the file being there.
- **The file is written whole or not at all.** A temporary file in the same folder, then a rename.
- **A symbolic link below the lang directory is refused.** A link where a locale folder, a group folder or a JSON file would be read is `Error::Symlink`: a language pack could not add translations from a file outside the directory. The lang directory and the JSON paths themselves may be links.
- **A load is bounded.** At most 32 MiB of JSON and 200000 entries, and every folder is listed and read once. A tree nested deeper than 64 levels is `Error::DepthExceeded`, and an `only` path with more than 64 segments `Error::PathTooDeep`.
- **A plain-text view refuses the directive.**

Each rule is a test in `tests/script_safety.rs`, `tests/generate.rs` or `tests/translations.rs`, and a fuzz target in `fuzz/`.

## What the application must still do

- Keep secrets out of translation files. `only` and `except` decide what the browser receives; they are not access control.
- Own the lang directory and the folder of the generated file. A translation is content the browser executes as code only in the sense that any JSON is: but a writer of these files controls what every visitor's page says.
- Keep the translation set within the load limits when a page must show all of it: 32 MiB of JSON and 200000 entries for one load. oxblade's render budget (8 MiB by default) bounds what a template writes.
- Keep the helper `matice` from npm at the version tested with, 1.2.0.

## Known limits

- The input of a load is bounded; the output budget is charged after the script is built.
- A locale that Laravel for Rust accepts may hold any character; the escaping handles all of them, but a validation at the edge of the application is still the application's.
- The placement of the directive is not checked. Inside an attribute, a `<textarea>`, `<title>` or `<style>` the browser takes the script for text and prints the translations on the page; the directive needs the content of `<body>` or `<head>`.
