# Translations-in-script threat model

oxblade-matice turns an application's translation files into JavaScript inside an HTML response, and it
writes and reads back a generated JavaScript file. This model covers that surface. PHP's package has the
same surface without these controls.

## Assets

- The integrity of the HTML response: the `<script id="matice-translations">` element holds exactly the
  script this crate built. No translation can end the element early or add markup after it.
- The generated file at `generate_translations_path`, and the pages that read it.

## Trust boundaries

| Trusted | Treated as data |
| --- | --- |
| Application code and configuration: `MaticeConfig`, its paths, provider registration | Translation file contents: editors, vendors and CMS exports write them |
| The deployment: the lang directory, the symbolic links in it, the directory of the generated file | The application and request locale, when an application derives them from a request |
| Template authors, who write the directive's arguments | Argument values that templates pass from request data |
| This crate's own generated file | Any other file at the same path: a PHP application's artifact, an editor |

## Threats and controls

| Threat | Control | Proof |
| --- | --- | --- |
| A translation closes the script element with `</script>` | Every `/` is written `\/`, as PHP's `json_encode` does | fixtures with `</script>`; fuzz invariants |
| A translation changes the HTML tokenizer so the element's own `</script>` no longer ends it (`<!--`, then `<script`) | The `<` of both sequences is written `\u003C` | fixture with PHP's bytes; `script_safety.rs` parses the page |
| U+2028 or U+2029 ends a JavaScript string | Every character above ASCII is written `\uXXXX` | fixture |
| Invalid UTF-8 in a file | Rejected when the file is parsed (`Error::InvalidJson`) | unit test |
| A `__proto__` key sets an object's prototype in the object literal | Rejected (`Error::ReservedKey`) | fixture with PHP's bytes; unit test |
| A locale holds a quote, a backslash, a line break, `</script>` or `<script` | Written through the string literal encoder: `'`, `\`, every control character, both separators, and every `<` are escaped | unit tests; `script_assembly` fuzz |
| Another program wrote the generated file | The file is never inlined as bytes. It is parsed (leading comments, the fixed object layout, strict string literals, JSON, one optional export statement) and the HTML is built again from its data through the same encoders as the inline path. A file in another form is ignored with a warning and the translations are generated inline | `script.rs` unit tests; `generated_file` fuzz |
| A symbolic link cycle, or a tree nested too deep | Recursion stops at 64 levels with `Error::DepthExceeded` | unit test |
| A path escapes the lang directory | Entry names come from reading a directory and are joined to it; a directory entry name cannot contain a slash. Root paths come from configuration | review |
| Two requests generate the file at once | A new temporary file (`create_new`) in the target directory, then a rename. Readers see whole files only | unit test |
| An export filter is mistaken for access control | `only` and `except` decide what is sent to the browser. Translation files must not hold secrets | docs |
| Unbounded output | Nesting is bounded by the JSON parser (128 levels). File sizes are not bounded: they are application files. oxblade's render budget (8 MiB by default) bounds what a template writes, after the script is built | docs |

Warnings name paths, never translation content.

## Out of scope

The JavaScript helper (the upstream npm package `matice`), and what the browser does with the page after
the script element.
