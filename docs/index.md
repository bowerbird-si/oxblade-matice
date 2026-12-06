# oxblade-matice

Rust port of [`genl/matice`](https://github.com/GENL/matice): it hands a Laravel for Rust application's translations to JavaScript, through an `@translations` directive for oxblade that writes them into a page, or a JavaScript file for a bundler.

PHP is the oracle. The output is compared with fixtures that PHP itself produces, case by case, and every deliberate difference is listed in the [README](https://github.com/bowerbird-si/oxblade-matice#differences-from-php).

| If you want to… | Read |
| --- | --- |
| Install the crate and render a first page | [Getting started](getting-started.md) |
| Know which files the crate reads, and how | [Translation files](translation-files.md) |
| Use `@translations` in a view | [The directive](blade.md) |
| Export only some locales or namespaces | [Filtering](filtering.md) |
| Write the JavaScript file for a bundler or for production | [The generated file](generated-file.md) |
| Read the translations in the browser | [JavaScript](javascript.md) |
| Register the provider, set the config and run the command | [Laravel for Rust](laravel.md) |
| Follow a complete recipe | [Cookbook](cookbook.md) |
| Move a project from PHP | [Migrating from PHP](migrating-from-php.md) |
| Fix an error | [Troubleshooting](troubleshooting.md) |
| Know what is escaped and what the application must still do | [Security](security.md) |

Community package, not affiliated with Laravel.
