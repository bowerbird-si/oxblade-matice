//! The package's settings. PHP: `config/matice.php`.

use std::path::{Path, PathBuf};

/// The package's settings. PHP: `config/matice.php`, with PHP's keys and defaults.
///
/// Set the section in the application's `with_config` callback, in code: there is no file to
/// publish. [`MaticeConfig::new`] gives PHP's defaults for an application's base path.
///
/// ```
/// use oxblade_matice::MaticeConfig;
///
/// let config = MaticeConfig {
///     only: vec!["auth".into()],
///     ..MaticeConfig::new(std::path::Path::new("/srv/app"))
/// };
/// assert_eq!(config.lang_directory, std::path::PathBuf::from("/srv/app/lang"));
/// ```
#[derive(Clone, Debug, PartialEq, Eq)]
pub struct MaticeConfig {
    /// Where the locale folders and `<locale>.json` files are.
    /// PHP: `lang_directory`, default `lang_path()`.
    pub lang_directory: PathBuf,
    /// Whether `@translations` uses the generated file in production, and writes it when it is
    /// missing. PHP: `use_generated_translations_file_in_prod`, default `true`.
    pub use_generated_translations_file_in_prod: bool,
    /// Where `matice:generate` writes. PHP: `generate_translations_path`, default
    /// `resource_path('assets/js/matice_translations.js')`.
    pub generate_translations_path: PathBuf,
    /// Namespaces to export; every other one is dropped. PHP: `only`, default `[]`.
    pub only: Vec<String>,
    /// Namespaces that are never exported. PHP: `except`, default `[]`.
    pub except: Vec<String>,
    /// More folders whose `<locale>.json` files are merged into the tree, after the lang
    /// directory, in this order. PHP: `Lang::addJsonPath()`, which Laravel for Rust does not have.
    pub json_paths: Vec<PathBuf>,
}

impl MaticeConfig {
    /// PHP's defaults under an application's base path: `lang` for the translations and
    /// `resources/assets/js/matice_translations.js` for the generated file.
    pub fn new(base_path: &Path) -> Self {
        Self {
            lang_directory: base_path.join("lang"),
            use_generated_translations_file_in_prod: true,
            generate_translations_path: base_path
                .join("resources")
                .join("assets")
                .join("js")
                .join("matice_translations.js"),
            only: Vec::new(),
            except: Vec::new(),
            json_paths: Vec::new(),
        }
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn defaults_follow_the_config_file() {
        let config = MaticeConfig::new(Path::new("/srv/app"));
        assert_eq!(config.lang_directory, PathBuf::from("/srv/app/lang"));
        assert!(config.use_generated_translations_file_in_prod);
        assert_eq!(
            config.generate_translations_path,
            PathBuf::from("/srv/app/resources/assets/js/matice_translations.js")
        );
        assert!(config.only.is_empty() && config.except.is_empty() && config.json_paths.is_empty());
        let changed = MaticeConfig {
            only: vec!["auth".into()],
            ..config.clone()
        };
        assert_eq!(changed.only, ["auth"]);
        assert_eq!(
            changed.generate_translations_path,
            config.generate_translations_path
        );
    }
}
