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
| The deployment: the lang directory and the JSON paths, the directory of the generated file | The names and the symbolic links inside the lang directory; the application and request locale, when an application derives them from a request |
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
| A symbolic link adds a file or a folder from outside the lang directory | A link where a locale folder, a group folder or a JSON file would be read is `Error::Symlink`. The lang directory and the JSON paths themselves may be links | unit test with links to a file outside the root; fixture `diff-tree-symlinks` |
| A tree nested too deep | Recursion stops at 64 levels with `Error::DepthExceeded` | fixture `diff-deep-nesting` |
| A crafted tree multiplies the work: PHP reads a folder again for each entry that shares a stem with it | Every folder is listed and read once | unit test |
| Unbounded input | One load reads at most 32 MiB of JSON and lists at most 200000 entries, counted before anything is parsed; the generated file is read up to 192 MiB | unit tests |
| An `only` path from template data builds a tree too deep to write | At most 64 segments below the locale (`Error::PathTooDeep`) | unit test |
| A `__proto__` key arrives as a folder name, a file name or an `only` path | Refused where the name becomes a key, and once more in the finished tree | unit tests; fixtures `diff-proto-folder-name`, `diff-options-only-proto` |
| A locale named `en.admin` makes `except: ["en/admin"]` remove the locale and keep the group | A namespace with a slash is walked as its segments, without PHP's lookup of the exact key | fixtures `diff-except-qualified-namespace`, `diff-only-qualified-namespace` |
| The first request's locale, or an unknown request locale, is written into the shared generated file | The file is written with the application's locale; each page is written in its request's locale | fixture `diff-production-cold-cache-request-locale` |
| The generated file bypasses `only`, `except` or a locale list | A page or a call that selects locales or sets filters does not use the file | fixtures `diff-production-warm-cache-explicit-locales`, `diff-cache-explicit-restrictions` |
| A path escapes the lang directory | Entry names come from reading a directory and are joined to it; a directory entry name cannot contain a slash. Root paths come from configuration | review |
| Two requests generate the file at once | A new temporary file (`create_new`) in the target directory, then a rename. Readers see whole files only | unit test |
| An export filter is mistaken for access control | `only` and `except` decide what is sent to the browser. Translation files must not hold secrets | docs |
| Unbounded output | Nesting is bounded by the JSON parser (128 levels) and the input by the load limits above. oxblade's render budget (8 MiB by default) bounds what a template writes, after the script is built | docs |
| The directive stands inside an attribute, a `<textarea>`, a `<title>` or a `<style>` | Not detected: the browser takes the script for text and prints the translations. The docs name the placements that work | docs |

Warnings name paths, never translation content.

## Out of scope

The JavaScript helper (the upstream npm package `matice`), and what the browser does with the page after
the script element.
