//! Rust port of genl/matice: Laravel translations for JavaScript, from an `@translations`
//! directive for [oxblade] or a generated file.
//!
//! Upstream: <https://github.com/GENL/matice>
//!
//! The crate reads an application's `lang` directory (JSON files, where PHP reads PHP and JSON),
//! applies the locale and namespace filters, and writes the `Matice` object that the
//! [`matice`](https://www.npmjs.com/package/matice) npm package reads in the browser: the locale,
//! the fallback locale and the translations as JSON.
//!
//! ```
//! use oxblade_matice::{GenerateOptions, Matice, MaticeConfig};
//!
//! # fn main() -> Result<(), Box<dyn std::error::Error>> {
//! let base = std::env::temp_dir().join("oxblade-matice-doc");
//! std::fs::create_dir_all(base.join("lang/en"))?;
//! std::fs::write(base.join("lang/en/auth.json"), r#"{"failed": "These credentials do not match."}"#)?;
//!
//! let matice = Matice::new(MaticeConfig::new(&base));
//! let html = matice.generate("en", &GenerateOptions::new())?;
//! assert!(html.contains(r#""failed":"These credentials do not match.""#));
//! # std::fs::remove_dir_all(&base)?;
//! # Ok(())
//! # }
//! ```
//!
//! Translation files are application-owned data that becomes JavaScript inside HTML. Every value
//! is escaped so it cannot end the script element or change what the browser takes as markup.
//!
//! [oxblade]: https://github.com/bowerbird-si/oxblade

#![forbid(unsafe_code)]
#![deny(missing_docs)]

mod array;
mod config;
mod generator;
mod options;
mod restrict;
mod script;
mod tree;

#[cfg(feature = "blade")]
pub mod blade;
#[cfg(feature = "laravel")]
pub mod laravel;

pub use array::{Key, Value};
pub use config::MaticeConfig;
pub use generator::{Matice, Translations};
pub use options::{GenerateOptions, Locales, Restrictions};

use std::fmt;
use std::path::PathBuf;
use std::sync::Arc;

/// The version of this crate.
///
/// ```
/// assert!(!oxblade_matice::version().is_empty());
/// ```
pub fn version() -> &'static str {
    env!("CARGO_PKG_VERSION")
}

/// Why loading, generating or writing failed.
///
/// PHP throws (`LocaleTranslationsFileOrDirNotFoundException`, a `TypeError`, a Symfony
/// `FileNotFoundException`) or aborts with 400; this crate returns one of these instead.
#[derive(Clone, Debug)]
#[non_exhaustive]
pub enum Error {
    /// A requested locale has no translations.
    /// PHP: `LocaleTranslationsFileOrDirNotFoundException`.
    LocaleNotFound(String),
    /// The generated file was asked for without the HTML wrapper.
    /// PHP: `abort(400, …)`.
    CacheWithoutHtml,
    /// The lang directory, or a JSON path, does not exist or is not a directory.
    /// PHP: Symfony's `DirectoryNotFoundException`.
    DirectoryNotFound {
        /// The path that is not a directory.
        path: PathBuf,
    },
    /// A translation file, or the generated file, could not be read.
    Read {
        /// The file.
        path: PathBuf,
        /// What the operating system reported.
        source: Arc<std::io::Error>,
    },
    /// A JSON translation file does not hold a JSON object or array: invalid JSON, invalid UTF-8,
    /// a scalar root, a number out of range, or nesting deeper than the parser's 128 levels.
    /// PHP: the `TypeError` of `array_merge(…, null)`.
    InvalidJson {
        /// The file.
        path: PathBuf,
    },
    /// A `__proto__` key: in a JSON translation file, or in the tree a folder name, a file name or
    /// an `only` path created. PHP writes it; in an object literal it would set the prototype
    /// instead of creating a property.
    ReservedKey {
        /// The file, or the lang directory for a key that came from a name or a path.
        path: PathBuf,
    },
    /// A symbolic link below the lang directory or a JSON path. PHP follows links, so a language
    /// pack could add translations from a file outside the directory.
    Symlink {
        /// The link.
        path: PathBuf,
    },
    /// The lang directory is nested deeper than 64 levels. PHP follows links without a limit.
    DepthExceeded {
        /// The folder that is too deep.
        path: PathBuf,
    },
    /// A namespace of `only` with more than 64 segments: following it would build a tree too deep
    /// to write. PHP has no limit.
    PathTooDeep(String),
    /// Reading on would pass the bytes one load may read: 32 MiB of JSON, 192 MiB for the
    /// generated file. PHP has no limit.
    InputTooLarge {
        /// The file that would pass the limit.
        path: PathBuf,
        /// The limit, in bytes.
        limit: u64,
    },
    /// The folders of one load hold more than 200000 entries. PHP has no limit.
    TooManyEntries {
        /// The folder whose listing passed the limit.
        path: PathBuf,
        /// The limit.
        limit: usize,
    },
    /// An `@translations` argument PHP would reject with a `TypeError`, or that has no meaning
    /// here.
    InvalidArgument(String),
    /// The generated file exists but is not in the layout this crate writes: a comment header,
    /// the `Matice` object and at most one trailing export statement.
    InvalidCacheFile {
        /// The file.
        path: PathBuf,
    },
    /// The generated file could not be written. PHP: `File::put()` failing.
    Write {
        /// The file.
        path: PathBuf,
        /// What the operating system reported.
        source: Arc<std::io::Error>,
    },
}

impl fmt::Display for Error {
    fn fmt(&self, out: &mut fmt::Formatter<'_>) -> fmt::Result {
        match self {
            Self::LocaleNotFound(locale) => {
                write!(out, "Translations not found for locale: `{locale}`")
            }
            Self::CacheWithoutHtml => out.write_str(
                "Cannot generate translations because when $useCache is true, $wrapInHtml also has to be true.",
            ),
            Self::DirectoryNotFound { path } => write!(
                out,
                "The \"{}\" directory does not exist.",
                path.display()
            ),
            Self::Read { path, source } => {
                write!(out, "cannot read {}: {source}", path.display())
            }
            Self::InvalidJson { path } => write!(
                out,
                "translation file {} does not hold a JSON object or array",
                path.display()
            ),
            Self::ReservedKey { path } => write!(
                out,
                "{} has a `__proto__` key, which a JavaScript object literal cannot hold",
                path.display()
            ),
            Self::Symlink { path } => write!(
                out,
                "{} is a symbolic link: links are not followed below the lang directory",
                path.display()
            ),
            Self::DepthExceeded { path } => write!(
                out,
                "lang directory nested deeper than 64 levels at {}",
                path.display()
            ),
            Self::PathTooDeep(path) => {
                write!(out, "`only` path `{path}` is nested deeper than 64 levels")
            }
            Self::InputTooLarge { path, limit } => write!(
                out,
                "reading {} would pass the {limit} bytes one load may read",
                path.display()
            ),
            Self::TooManyEntries { path, limit } => write!(
                out,
                "the folders below {} hold more than {limit} entries",
                path.display()
            ),
            Self::InvalidArgument(message) => {
                write!(out, "invalid @translations argument: {message}")
            }
            Self::InvalidCacheFile { path } => write!(
                out,
                "generated translations file {} is not in the expected format",
                path.display()
            ),
            Self::Write { path, source } => {
                write!(out, "cannot write {}: {source}", path.display())
            }
        }
    }
}

/// Two errors are equal when they are the same variant with the same path, locale or message.
/// The operating system's part of a read or write failure counts by its kind and text.
impl PartialEq for Error {
    fn eq(&self, other: &Self) -> bool {
        if std::mem::discriminant(self) != std::mem::discriminant(other) {
            return false;
        }
        let same_cause = |first: &Arc<std::io::Error>, second: &Arc<std::io::Error>| {
            first.kind() == second.kind() && first.to_string() == second.to_string()
        };
        match (self, other) {
            (Self::LocaleNotFound(locale), Self::LocaleNotFound(other)) => locale == other,
            (Self::InvalidArgument(message), Self::InvalidArgument(other)) => message == other,
            (
                Self::Read { path, source } | Self::Write { path, source },
                Self::Read {
                    path: other,
                    source: cause,
                }
                | Self::Write {
                    path: other,
                    source: cause,
                },
            ) => path == other && same_cause(source, cause),
            (
                Self::DirectoryNotFound { path }
                | Self::InvalidJson { path }
                | Self::ReservedKey { path }
                | Self::Symlink { path }
                | Self::DepthExceeded { path }
                | Self::InvalidCacheFile { path },
                Self::DirectoryNotFound { path: other }
                | Self::InvalidJson { path: other }
                | Self::ReservedKey { path: other }
                | Self::Symlink { path: other }
                | Self::DepthExceeded { path: other }
                | Self::InvalidCacheFile { path: other },
            ) => path == other,
            (Self::PathTooDeep(path), Self::PathTooDeep(other)) => path == other,
            (
                Self::InputTooLarge { path, limit },
                Self::InputTooLarge {
                    path: other,
                    limit: cause,
                },
            ) => path == other && limit == cause,
            (
                Self::TooManyEntries { path, limit },
                Self::TooManyEntries {
                    path: other,
                    limit: cause,
                },
            ) => path == other && limit == cause,
            (Self::CacheWithoutHtml, Self::CacheWithoutHtml) => true,
            _ => false,
        }
    }
}

impl std::error::Error for Error {
    fn source(&self) -> Option<&(dyn std::error::Error + 'static)> {
        match self {
            Self::Read { source, .. } | Self::Write { source, .. } => Some(source.as_ref()),
            _ => None,
        }
    }
}

/// The result of loading, generating or writing.
pub type Result<T> = std::result::Result<T, Error>;

#[cfg(test)]
mod tests {
    #[test]
    fn version_is_set() {
        assert_eq!(super::version(), env!("CARGO_PKG_VERSION"));
    }

    #[test]
    fn every_error_names_its_cause() {
        use super::Error;
        let path = std::path::PathBuf::from("/srv/app/lang");
        let show = |error: Error| error.to_string();
        let with_path = [
            show(Error::DirectoryNotFound { path: path.clone() }),
            show(Error::Read {
                path: path.clone(),
                source: std::io::Error::other("denied").into(),
            }),
            show(Error::InvalidJson { path: path.clone() }),
            show(Error::ReservedKey { path: path.clone() }),
            show(Error::Symlink { path: path.clone() }),
            show(Error::DepthExceeded { path: path.clone() }),
            show(Error::InputTooLarge {
                path: path.clone(),
                limit: 32 * 1024 * 1024,
            }),
            show(Error::TooManyEntries {
                path: path.clone(),
                limit: 200_000,
            }),
            show(Error::InvalidCacheFile { path: path.clone() }),
            show(Error::Write {
                path: path.clone(),
                source: std::io::Error::other("full").into(),
            }),
        ];
        assert!(
            with_path.iter().all(|message| message.contains("/srv/app/lang")),
            "{with_path:#?}"
        );
        assert!(with_path[1].contains("denied") && with_path[9].contains("full"));
        assert!(with_path[6].contains("33554432") && with_path[7].contains("200000"));
        assert_eq!(
            show(Error::LocaleNotFound("de".into())),
            "Translations not found for locale: `de`"
        );
        assert_eq!(
            show(Error::CacheWithoutHtml),
            "Cannot generate translations because when $useCache is true, $wrapInHtml also has to be true."
        );
        assert!(show(Error::InvalidArgument("a locale".into())).contains("a locale"));
        assert!(show(Error::PathTooDeep("a.b".into())).contains("a.b"));
        // Equal by variant and cause.
        assert_eq!(
            Error::Symlink { path: path.clone() },
            Error::Symlink { path: path.clone() }
        );
        assert_eq!(Error::PathTooDeep("a.b".into()), Error::PathTooDeep("a.b".into()));
        assert_eq!(
            Error::InputTooLarge {
                path: path.clone(),
                limit: 1
            },
            Error::InputTooLarge {
                path: path.clone(),
                limit: 1
            }
        );
        assert_ne!(
            Error::InputTooLarge { path, limit: 1 },
            Error::InputTooLarge {
                path: std::path::PathBuf::from("/srv/app/lang"),
                limit: 2
            }
        );
    }
}
