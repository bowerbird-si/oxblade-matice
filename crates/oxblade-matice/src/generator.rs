//! `BladeTranslationsGenerator`: loading, filtering and writing the `Matice` object.

use std::borrow::Cow;
use std::fs::{self, OpenOptions};
use std::io::{self, Write};
use std::path::{Path, PathBuf};
use std::sync::Arc;

use crate::array::{self, Array, Key, Value};
use crate::options::{GenerateOptions, Locales, Restrictions, php_loose_eq};
use crate::script;
use crate::{Error, MaticeConfig, Result, restrict, tree};

/// The translations of the selected locales, in the order PHP builds them. PHP: the array
/// `Matice::translations()` returns.
#[derive(Clone, Debug, PartialEq)]
pub struct Translations {
    entries: Array,
}

impl Translations {
    /// The locales, in order. A numeric locale name prints as PHP prints its integer key.
    pub fn locales(&self) -> impl Iterator<Item = Cow<'_, str>> + '_ {
        self.entries.iter().map(|(key, _)| key.as_text())
    }

    /// One locale's translations. PHP: `$translations[$locale] ?? null`.
    pub fn get(&self, locale: &str) -> Option<&Value> {
        array::get(&self.entries, locale)
    }

    /// One entry by its key, for a locale whose name is an integer.
    pub fn get_key(&self, key: &Key) -> Option<&Value> {
        self.entries
            .iter()
            .find(|(found, _)| found == key)
            .map(|(_, value)| value)
    }

    /// Whether there is no locale.
    pub fn is_empty(&self) -> bool {
        self.entries.is_empty()
    }

    /// `json_encode($translations)` with PHP's default flags: the bytes that go into the
    /// `Matice` object. The `<` of `<!--` and `<script` is written `\u003C` where PHP writes `<`.
    pub fn to_json(&self) -> String {
        script::json(&self.entries)
    }

    pub(crate) fn new(entries: Array) -> Self {
        Self { entries }
    }
}

/// Loads translations and writes the `Matice` object for JavaScript.
///
/// PHP: `BladeTranslationsGenerator`, bound as `app('matice')` and used through the `Matice`
/// facade. The locale and the fallback locale are the application's; the fallback is added to
/// every locale list and written to the object.
///
/// ```
/// # use oxblade_matice::{GenerateOptions, Matice, MaticeConfig};
/// # fn main() -> Result<(), Box<dyn std::error::Error>> {
/// let base = std::env::temp_dir().join("oxblade-matice-generator");
/// std::fs::create_dir_all(base.join("lang/en"))?;
/// std::fs::write(base.join("lang/en.json"), r#"{"Welcome": "Welcome!"}"#)?;
///
/// let matice = Matice::new(MaticeConfig::new(&base)).with_locale("fr");
/// let object = matice.generate("en", &GenerateOptions::new().wrap_in_html(false))?;
/// assert!(object.starts_with("const Matice = {\n  locale: 'fr',\n  fallbackLocale: 'en',\n"));
/// # std::fs::remove_dir_all(&base)?;
/// # Ok(())
/// # }
/// ```
#[derive(Clone, Debug)]
pub struct Matice {
    config: Arc<MaticeConfig>,
    locale: String,
    fallback_locale: String,
}

impl Matice {
    /// A generator for these settings, with locale and fallback locale `en`, PHP's defaults.
    pub fn new(config: MaticeConfig) -> Self {
        Self {
            config: Arc::new(config),
            locale: "en".to_owned(),
            fallback_locale: "en".to_owned(),
        }
    }

    /// The locale written as `Matice.locale`. PHP: `app()->getLocale()`.
    pub fn with_locale(mut self, locale: impl Into<String>) -> Self {
        self.locale = locale.into();
        self
    }

    /// The locale written as `Matice.fallbackLocale` and added to every locale list.
    /// PHP: `config('app.fallback_locale')`.
    pub fn with_fallback_locale(mut self, locale: impl Into<String>) -> Self {
        self.fallback_locale = locale.into();
        self
    }

    /// PHP: `app()->getLocale()`.
    pub fn locale(&self) -> &str {
        &self.locale
    }

    /// PHP: `config('app.fallback_locale')`.
    pub fn fallback_locale(&self) -> &str {
        &self.fallback_locale
    }

    /// PHP: `config('matice')`.
    pub fn config(&self) -> &MaticeConfig {
        &self.config
    }

    /// Every translation, without `only` or `except`. PHP: `Lang::list()` (`Translator::macro('list')`)
    /// and `MaticeServiceProvider::makeFolderFilesTree()`.
    pub fn list(&self) -> Result<Translations> {
        Ok(Translations::new(tree::load(
            &self.config.lang_directory,
            &self.config.json_paths,
        )?))
    }

    /// The filtered translations of these locales, in the order given; an unknown locale is
    /// [`Error::LocaleNotFound`]. No locale gives the whole tree. PHP: `Matice::translations($locales, $options)`.
    /// Unlike `generate()`, the fallback locale is not added and the list is not deduplicated.
    pub fn translations<I, S>(&self, locales: I, restrictions: &Restrictions) -> Result<Translations>
    where
        I: IntoIterator<Item = S>,
        S: AsRef<str>,
    {
        let locales: Vec<String> = locales
            .into_iter()
            .map(|locale| locale.as_ref().to_owned())
            .collect();
        Ok(Translations::new(self.select(&locales, restrictions)?))
    }

    /// The `Matice` object as HTML, or as JavaScript without the wrapper. PHP:
    /// `Matice::generate($locales, $wrapInHtml, $useCache, $hasExport, $options)`.
    ///
    /// With the cache on, the generated file is used when it exists and holds what this crate (or
    /// PHP) wrote: its data is read and written again, never inlined as it is.
    pub fn generate(&self, locales: impl Into<Locales>, options: &GenerateOptions) -> Result<String> {
        self.generate_for(&self.locale, locales, options)
    }

    /// What `@translations` writes: `generate()` wrapped in HTML. PHP:
    /// `Matice::generateFromBlade($useCache, $locales, $options)`. As in PHP, the generated file is
    /// not used when restrictions are set, and it is not used when locales are selected either:
    /// the file holds every locale with the config's filters, and a page that asks for less gets
    /// less.
    pub fn generate_from_blade(
        &self,
        use_cache: bool,
        locales: impl Into<Locales>,
        restrictions: &Restrictions,
    ) -> Result<String> {
        let options = GenerateOptions::new()
            .use_cache(use_cache)
            .restrictions(restrictions.clone());
        self.generate_for(&self.locale, locales, &options)
    }

    /// Writes the generated file and returns its path: the header, the `Matice` object of every
    /// locale with the application's locale, and `export {Matice}` when asked for. The file is
    /// written whole or not at all: a new temporary file in the same folder, then a rename.
    /// PHP: `php artisan matice:generate [--no-export]`.
    pub fn generate_file(&self, has_export: bool) -> Result<PathBuf> {
        let translations = self.select(&[], &Restrictions::new())?;
        let file = script::generated_file(
            &self.locale,
            &self.fallback_locale,
            &script::json(&translations),
            has_export,
        );
        let path = &self.config.generate_translations_path;
        write_whole(path, file.as_bytes())?;
        Ok(path.clone())
    }

    /// PHP's compile step: in production with the config flag on, the generated file is written
    /// when it is missing. A failure is logged and left to the render, as PHP ignores the
    /// command's exit status.
    pub(crate) fn ensure_generated_file(&self) {
        let path = &self.config.generate_translations_path;
        match path.try_exists() {
            Ok(true) => {}
            Ok(false) => {
                if let Err(error) = self.generate_file(true) {
                    tracing::warn!(path = %path.display(), %error, "could not generate the matice translations file");
                }
            }
            Err(error) => {
                tracing::warn!(path = %path.display(), %error, "could not check the matice translations file")
            }
        }
    }

    /// This generator with another locale, for a request that set its own. PHP: `App::setLocale()`.
    pub(crate) fn in_locale(&self, locale: &str) -> Self {
        Self {
            config: Arc::clone(&self.config),
            locale: locale.to_owned(),
            fallback_locale: self.fallback_locale.clone(),
        }
    }

    /// `generate()` for one locale: the application's, or the request's.
    pub(crate) fn generate_for(
        &self,
        locale: &str,
        locales: impl Into<Locales>,
        options: &GenerateOptions,
    ) -> Result<String> {
        let locales = self.selection(locales.into());
        if options.reads_cache() && !options.wraps_html() {
            return Err(Error::CacheWithoutHtml);
        }
        // The generated file holds every locale with the config's filters. A call that selects
        // locales or sets filters gets its own object: PHP returns the file whatever was asked for.
        let shared = locales.is_empty() && options.filters().is_empty();
        if options.reads_cache() && shared {
            match self.cached() {
                // A cache hit returns the file's data and fallback locale, with this call's
                // locale: a request that set its own keeps it.
                Ok(Some(file)) => return Ok(script::html(&file.body_in(locale), true)),
                Ok(None) => tracing::warn!(
                    path = %self.config.generate_translations_path.display(),
                    "Trying to use the cached matice translations file but the file was not found."
                ),
                // PHP reads any bytes; this crate only uses a file it can parse and that is not
                // too large, and otherwise does what PHP does for a missing one.
                Err(error @ (Error::InvalidCacheFile { .. } | Error::InputTooLarge { .. })) => {
                    tracing::warn!(
                        path = %self.config.generate_translations_path.display(),
                        %error,
                        "ignoring the generated matice translations file"
                    )
                }
                Err(error) => return Err(error),
            }
        }
        let translations = self.select(&locales, options.filters())?;
        // PHP builds the object without the export statement on the HTML path.
        let object = script::object(
            locale,
            &self.fallback_locale,
            &script::json(&translations),
            options.exports() && !options.wraps_html(),
        );
        Ok(if options.wraps_html() {
            script::html(&object, false)
        } else {
            object
        })
    }

    /// PHP's locale list: the fallback locale is appended and equal locales are kept once, in
    /// `generate()`; `translations()` and `matice:generate` take the list as it is.
    fn selection(&self, locales: Locales) -> Vec<String> {
        match locales {
            // PHP: an empty array is "no locale", like `null`.
            Locales::All => Vec::new(),
            Locales::List(locales) if locales.is_empty() => Vec::new(),
            Locales::List(mut locales) => {
                locales.push(self.fallback_locale.clone());
                let mut unique: Vec<String> = Vec::with_capacity(locales.len());
                for locale in locales {
                    if !unique.iter().any(|seen| php_loose_eq(seen, &locale)) {
                        unique.push(locale);
                    }
                }
                unique
            }
        }
    }

    /// `translations()`: load, restrict, select.
    fn select(&self, locales: &[String], restrictions: &Restrictions) -> Result<Array> {
        let mut translations = tree::load(&self.config.lang_directory, &self.config.json_paths)?;
        restrict::apply(
            &mut translations,
            locales,
            restrictions.only_namespaces().unwrap_or(&self.config.only),
            restrictions.except_namespaces().unwrap_or(&self.config.except),
            &self.config.lang_directory,
        )?;
        if array::has_reserved_key(&translations) {
            return Err(Error::ReservedKey {
                path: self.config.lang_directory.clone(),
            });
        }
        let mut selected = Array::new();
        for locale in locales {
            match array::get(&translations, locale) {
                Some(value) if !matches!(value, Value::Null) => {
                    let value = value.clone();
                    array::insert(&mut selected, locale, value);
                }
                _ => return Err(Error::LocaleNotFound(locale.clone())),
            }
        }
        Ok(if selected.is_empty() {
            translations
        } else {
            selected
        })
    }

    /// The generated file, when it exists and this crate can read it: at most
    /// [`tree::MAX_CACHE_BYTES`], then `Error::InputTooLarge`. An existing file that cannot be
    /// read is an error, as `File::get` is; a file in another form is `Error::InvalidCacheFile`.
    /// The caller logs both before generating inline.
    fn cached(&self) -> Result<Option<script::GeneratedFile>> {
        use std::io::Read;

        let path = &self.config.generate_translations_path;
        match path.try_exists() {
            Ok(false) => return Ok(None),
            Ok(true) => {}
            Err(source) => {
                return Err(Error::Read {
                    path: path.clone(),
                    source: Arc::new(source),
                });
            }
        }
        let failed = |source: std::io::Error| Error::Read {
            path: path.clone(),
            source: Arc::new(source),
        };
        let mut bytes = Vec::new();
        fs::File::open(path)
            .map_err(failed)?
            .take(tree::MAX_CACHE_BYTES.saturating_add(1))
            .read_to_end(&mut bytes)
            .map_err(failed)?;
        if bytes.len() as u64 > tree::MAX_CACHE_BYTES {
            return Err(Error::InputTooLarge {
                path: path.clone(),
                limit: tree::MAX_CACHE_BYTES,
            });
        }
        script::parse_generated_file(&bytes, path).map(Some)
    }
}

/// Writes `bytes` to `path`, whole or not at all: a new temporary file in the same folder, then a
/// rename over `path`. Two writers race to the last rename; a reader never sees half a file.
fn write_whole(path: &Path, bytes: &[u8]) -> Result<()> {
    let failed = |source: io::Error| Error::Write {
        path: path.to_path_buf(),
        source: Arc::new(source),
    };
    if path.file_name().is_none_or(|name| name.is_empty()) {
        return Err(failed(io::Error::new(
            io::ErrorKind::InvalidInput,
            "the path has no file name",
        )));
    }
    let folder = path
        .parent()
        .filter(|parent| !parent.as_os_str().is_empty())
        .unwrap_or(Path::new(""));
    fs::create_dir_all(folder).map_err(failed)?;
    let name = path
        .file_name()
        .map(|name| name.to_string_lossy().into_owned())
        .unwrap_or_default();
    for attempt in 0..100 {
        let temporary = folder.join(format!(".{name}.{}.{}.tmp", std::process::id(), attempt));
        let mut file = match OpenOptions::new().write(true).create_new(true).open(&temporary) {
            Ok(file) => file,
            Err(source) if source.kind() == io::ErrorKind::AlreadyExists => continue,
            Err(source) => return Err(failed(source)),
        };
        let written = file
            .write_all(bytes)
            .and_then(|()| file.sync_all())
            .and_then(|()| fs::rename(&temporary, path));
        if let Err(source) = written {
            let _ = fs::remove_file(&temporary);
            return Err(failed(source));
        }
        return Ok(());
    }
    Err(failed(io::Error::other("no free name for a temporary file")))
}

#[cfg(test)]
mod tests {
    use super::*;

    fn base(name: &str) -> PathBuf {
        let base = std::env::temp_dir().join(format!("oxblade-matice-{}-{}", std::process::id(), name));
        let _ = fs::remove_dir_all(&base);
        fs::create_dir_all(base.join("lang/en/auth")).expect("a temporary directory");
        fs::write(base.join("lang/en.json"), r#"{"Welcome":"Hello"}"#).expect("a file");
        fs::write(base.join("lang/en/auth.json"), r#"{"failed":"Nope"}"#).expect("a file");
        fs::write(base.join("lang/fr.json"), r#"{"Welcome":"Bonjour"}"#).expect("a file");
        base
    }

    #[test]
    fn list_and_select() {
        let base = base("select");
        let matice = Matice::new(MaticeConfig::new(&base));
        let all = matice.list().expect("loaded");
        assert_eq!(all.locales().collect::<Vec<_>>(), ["en", "fr"]);
        assert_eq!(all.get("fr").and_then(Value::as_array).map(<[_]>::len), Some(1));
        let restricted = matice
            .translations(["en"], &Restrictions::new().only(["auth"]))
            .expect("loaded");
        assert_eq!(restricted.to_json(), r#"{"en":{"auth":{"failed":"Nope"}}}"#);
        assert_eq!(
            matice.translations(["fr"], &Restrictions::new().only(["en/auth"])),
            Err(Error::LocaleNotFound("fr".into()))
        );
        assert_eq!(
            matice.translations(["nl"], &Restrictions::new()),
            Err(Error::LocaleNotFound("nl".into()))
        );
        assert_eq!(all.get_key(&Key::Str("fr".into())), all.get("fr"));
        let _ = fs::remove_dir_all(base);
    }

    #[test]
    fn generate_matches_php_s_flags() {
        let base = base("generate");
        let matice = Matice::new(MaticeConfig::new(&base)).with_locale("fr");
        let html = matice.generate("fr", &GenerateOptions::new()).expect("generated");
        assert!(html.starts_with("<!-- Matice Laravel Translations generated -->\n<script id=\"matice-translations\">\n    <!-- Matice Laravel Translations generated -->\n; const Matice = {\n  locale: 'fr',\n  fallbackLocale: 'en',\n  translations: {\"fr\":{\"Welcome\":\"Bonjour\"},\"en\":{\"auth\":{\"failed\":\"Nope\"},\"Welcome\":\"Hello\"}}\n}\n;\n</script>"));
        assert_eq!(
            matice.generate("nl", &GenerateOptions::new()),
            Err(Error::LocaleNotFound("nl".into()))
        );
        let blank = Matice::new(MaticeConfig::new(&base.join("nowhere")));
        assert_eq!(
            blank.generate("en", &GenerateOptions::new()),
            Err(Error::DirectoryNotFound {
                path: base.join("nowhere/lang")
            })
        );
        let _ = fs::remove_dir_all(base);
    }

    #[test]
    fn the_cache_is_read_back_and_a_missing_file_falls_back() {
        let base = base("cache");
        let config = MaticeConfig {
            generate_translations_path: base.join("out/deep/matice_translations.js"),
            ..MaticeConfig::new(&base)
        };
        let matice = Matice::new(config.clone()).with_locale("de");
        let inline = matice
            .generate("en", &GenerateOptions::new().use_cache(true))
            .expect("generated");
        assert!(inline.contains("\n; const Matice = {") && !inline.contains("Using cached translations"));
        let path = matice.generate_file(true).expect("written");
        assert_eq!(path, config.generate_translations_path);
        assert_eq!(
            fs::read_to_string(&path)
                .expect("read")
                .matches("export {Matice}")
                .count(),
            1
        );
        let cached = matice
            .generate("", &GenerateOptions::new().use_cache(true))
            .expect("generated");
        assert!(cached.contains("<!-- Using cached translations -->\n; /*\n"));
        assert!(cached.contains("  locale: 'de',"));
        assert!(!cached.contains("export {Matice}"));
        // A call that selects locales does not take the shared file.
        assert!(
            !matice
                .generate("en", &GenerateOptions::new().use_cache(true))
                .expect("generated")
                .contains("Using cached translations")
        );
        fs::write(&path, "const Matice = { cached: true };").expect("a foreign file");
        let foreign = matice
            .generate("en", &GenerateOptions::new().use_cache(true))
            .expect("generated");
        assert_eq!(foreign, inline);
        assert_eq!(
            matice.generate("en", &GenerateOptions::new().use_cache(true).wrap_in_html(false)),
            Err(Error::CacheWithoutHtml)
        );
        let _ = fs::remove_dir_all(base);
    }

    #[test]
    fn blade_generation_switches_the_cache_off_for_restrictions() {
        let base = base("blade");
        let config = MaticeConfig {
            generate_translations_path: base.join("out/matice_translations.js"),
            ..MaticeConfig::new(&base)
        };
        let matice = Matice::new(config);
        matice.generate_file(true).expect("written");
        let cached = matice
            .generate_from_blade(true, "", &Restrictions::new())
            .expect("generated");
        assert!(cached.contains("Using cached translations"));
        // Locales selected: the page gets its own object, as with restrictions.
        assert!(
            !matice
                .generate_from_blade(true, "fr", &Restrictions::new())
                .expect("generated")
                .contains("Using cached translations")
        );
        let inline = matice
            .generate_from_blade(true, "fr", &Restrictions::new().only(["welcome"]))
            .expect("generated");
        assert!(inline.contains("<!-- Matice Laravel Translations generated -->\n; const Matice"));
        assert!(inline.contains("\"fr\":{\"welcome\":null}"));
        let other = matice
            .generate_from_blade(true, "fr", &Restrictions::new().then_other())
            .expect("generated");
        assert!(!other.contains("Using cached translations"));
        let _ = fs::remove_dir_all(base);
    }

    #[test]
    fn files_are_written_whole_into_a_new_folder() {
        let base = base("write");
        let path = base.join("a/b/c/translations.js");
        write_whole(&path, b"one").expect("written");
        write_whole(&path, b"two").expect("written again");
        assert_eq!(fs::read(&path).expect("read"), b"two");
        assert_eq!(fs::read_dir(base.join("a/b/c")).expect("listed").count(), 1);
        assert!(matches!(
            write_whole(Path::new(""), b"x"),
            Err(Error::Write { .. })
        ));
        let _ = fs::remove_dir_all(base);
    }
}
