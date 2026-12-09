//! `Helpers::makeFolderFilesTree`: the translation tree of a `lang` directory.
//!
//! Every directory directly under the lang directory is a locale. In a locale folder, every entry
//! that does not start with a dot gets an entry under its stem (the name without its last
//! extension), first as an empty array; a directory of that stem is read recursively; a `.json`
//! file of that name is merged into it. JSON files directly in the lang directory and in the
//! additional JSON paths are merged under their file name. PHP also runs `.php` files; this crate
//! leaves those entries empty.
//!
//! Two things PHP does not do, because a language pack supplies files and names:
//!
//! - a symbolic link is not followed where a locale folder, a group folder or a JSON file would be
//!   read: it is [`Error::Symlink`]. The lang directory and the JSON paths themselves may be links;
//! - one load reads at most [`Limits::DEFAULT`] bytes of JSON and lists at most that many entries,
//!   and every folder once, where PHP reads a folder again for each of its entries that shares a
//!   stem with it.

use std::collections::HashMap;
use std::ffi::OsString;
use std::fs::{self, File};
use std::io::{self, Read};
use std::path::{Path, PathBuf};
use std::sync::Arc;

use crate::array::{self, Array, Value};
use crate::{Error, Result};

/// Recursive reads stop here: a lang directory nested deeper than this is an error. PHP has no
/// limit.
const MAX_DEPTH: usize = 64;

/// What one load may read. PHP has no limit.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub(crate) struct Limits {
    /// The JSON bytes the files of one load may hold together.
    pub bytes: u64,
    /// The entries the folders of one load may hold together.
    pub entries: usize,
}

impl Limits {
    /// 32 MiB of JSON and 200000 entries: many times the translations of a large application.
    pub const DEFAULT: Self = Self {
        bytes: 32 * 1024 * 1024,
        entries: 200_000,
    };
}

/// The generated file a directive may read at most: every byte of JSON it holds can grow to six
/// when it is escaped.
pub(crate) const MAX_CACHE_BYTES: u64 = 6 * Limits::DEFAULT.bytes;

/// The tree of a lang directory: locale keys, each holding that locale's translations.
pub(crate) fn load(lang_directory: &Path, json_paths: &[PathBuf]) -> Result<Array> {
    load_with(lang_directory, json_paths, Limits::DEFAULT)
}

/// [`load`] under other limits.
pub(crate) fn load_with(lang_directory: &Path, json_paths: &[PathBuf], limits: Limits) -> Result<Array> {
    Loader::new(limits).load(lang_directory, json_paths)
}

struct Loader {
    limits: Limits,
    bytes_left: u64,
    entries_left: usize,
    /// Every folder read once, whatever PHP revisits it: PHP reads a folder again for each of its
    /// entries that shares a stem with it, so a crafted tree multiplies the work at every level.
    folders: HashMap<PathBuf, Array>,
    /// The folders listed so far.
    listings: usize,
    /// Every listing, so a folder the lang directory lists twice, for its folders and for its
    /// JSON files, is read once.
    names: HashMap<PathBuf, Vec<OsString>>,
    /// Every JSON file read once and charged once, whatever PHP revisits it.
    files: HashMap<PathBuf, Array>,
}

impl Loader {
    fn new(limits: Limits) -> Self {
        Self {
            limits,
            bytes_left: limits.bytes,
            entries_left: limits.entries,
            folders: HashMap::new(),
            listings: 0,
            names: HashMap::new(),
            files: HashMap::new(),
        }
    }

    fn load(&mut self, lang_directory: &Path, json_paths: &[PathBuf]) -> Result<Array> {
        let mut tree = Array::new();
        for name in self.listed(lang_directory)? {
            let folder = lang_directory.join(&name);
            if self.is_link_to(&folder, true)? {
                return Err(Error::Symlink { path: folder });
            }
            if !folder.is_dir() {
                continue;
            }
            let text = text_of(&name, &folder)?;
            let locale = reserved(&text, &folder)?;
            let entries = self.read_locale_folder(&folder, 0)?;
            array::insert(&mut tree, locale, Value::Array(entries));
        }
        for path in json_paths_in_order(lang_directory, json_paths) {
            // A missing additional path is skipped, as `File::exists` skips it.
            match path.try_exists() {
                Ok(false) => continue,
                Ok(true) => {}
                Err(source) => {
                    return Err(Error::Read {
                        path: path.clone(),
                        source: Arc::new(source),
                    });
                }
            }
            for name in self.listed(&path)? {
                let file = path.join(&name);
                if !file.is_file() {
                    continue;
                }
                let name = text_of(&name, &file)?;
                // Only the extension `json`, in lower case, as `SplFileInfo::getExtension()`
                // compares it.
                let Some(dot) = name.rfind('.') else {
                    continue;
                };
                if &name[dot + 1..] != "json" {
                    continue;
                }
                if self.is_link_to(&file, false)? {
                    return Err(Error::Symlink { path: file });
                }
                let locale = reserved(&name[..dot], &file)?;
                let loaded = self.read_json_file(&file)?;
                let existing = match array::get(&tree, locale) {
                    Some(Value::Array(entries)) => entries.clone(),
                    _ => Array::new(),
                };
                let merged = array::merge(&existing, &loaded);
                array::insert(&mut tree, locale, Value::Array(merged));
            }
        }
        Ok(tree)
    }

    /// `readLocaleFolder`.
    fn read_locale_folder(&mut self, folder: &Path, depth: usize) -> Result<Array> {
        if let Some(entries) = self.folders.get(folder) {
            return Ok(entries.clone());
        }
        if depth > MAX_DEPTH {
            return Err(Error::DepthExceeded {
                path: folder.to_path_buf(),
            });
        }
        let mut tree = Array::new();
        for name in self.listed(folder)? {
            let path = folder.join(&name);
            let name = text_of(&name, &path)?;
            let (stem, extension) = stem_and_extension(&name);
            // Every entry starts as an empty array, so a later entry with the same stem empties an
            // earlier one, whatever its extension.
            array::insert(&mut tree, reserved(&stem, &path)?, Value::Array(Array::new()));
            let as_directory = folder.join(&stem);
            if self.is_link_to(&as_directory, true)? {
                return Err(Error::Symlink {
                    path: as_directory.clone(),
                });
            }
            if as_directory.is_dir() {
                let entries = self.read_locale_folder(&as_directory, depth + 1)?;
                array::insert(&mut tree, &stem, Value::Array(entries));
            }
            let as_file = folder.join(format!("{stem}{extension}"));
            if extension == ".json" && as_file.is_file() {
                if self.is_link_to(&as_file, false)? {
                    return Err(Error::Symlink {
                        path: as_file.clone(),
                    });
                }
                let loaded = self.read_json_file(&as_file)?;
                let existing = match array::get(&tree, &stem) {
                    Some(Value::Array(entries)) => entries.clone(),
                    _ => Array::new(),
                };
                let merged = array::merge(&existing, &loaded);
                array::insert(&mut tree, &stem, Value::Array(merged));
            }
        }
        self.folders.insert(folder.to_path_buf(), tree.clone());
        Ok(tree)
    }

    /// The names in a directory, in byte order, as `scandir` and the Finder give them. A directory
    /// that is not there, or is a file, is PHP's `DirectoryNotFoundException`. The listing counts
    /// against the entry limit before anything is read.
    fn listed(&mut self, directory: &Path) -> Result<Vec<OsString>> {
        if let Some(names) = self.names.get(directory) {
            return Ok(names.clone());
        }
        let read = match fs::read_dir(directory) {
            Ok(read) => read,
            // A file where a directory should be gets Finder's message: PHP says it does not exist.
            Err(source)
                if matches!(
                    source.kind(),
                    io::ErrorKind::NotFound | io::ErrorKind::NotADirectory
                ) =>
            {
                return Err(Error::DirectoryNotFound {
                    path: directory.to_path_buf(),
                });
            }
            Err(source) => {
                return Err(Error::Read {
                    path: directory.to_path_buf(),
                    source: Arc::new(source),
                });
            }
        };
        let mut names: Vec<OsString> = Vec::new();
        for entry in read {
            // A directory that is a file, or cannot be listed: the same message PHP's Finder gives.
            let entry = entry.map_err(|_| Error::DirectoryNotFound {
                path: directory.to_path_buf(),
            })?;
            let name = entry.file_name();
            if name.to_string_lossy().starts_with('.') {
                continue;
            }
            // Charged as it is listed, so the limit also bounds the listing.
            if names.len() >= self.entries_left {
                return Err(Error::TooManyEntries {
                    path: directory.to_path_buf(),
                    limit: self.limits.entries,
                });
            }
            names.push(name);
        }
        self.entries_left -= names.len();
        self.listings += 1;
        names.sort_by(|first, second| first.as_encoded_bytes().cmp(second.as_encoded_bytes()));
        self.names.insert(directory.to_path_buf(), names.clone());
        Ok(names)
    }

    /// Whether `path` is a symbolic link to a folder (`folder`) or to a file: what PHP follows.
    fn is_link_to(&self, path: &Path, folder: bool) -> Result<bool> {
        let is_link = match fs::symlink_metadata(path) {
            Ok(metadata) => metadata.file_type().is_symlink(),
            Err(source) if source.kind() == io::ErrorKind::NotFound => false,
            Err(source) => {
                return Err(Error::Read {
                    path: path.to_path_buf(),
                    source: Arc::new(source),
                });
            }
        };
        Ok(is_link && if folder { path.is_dir() } else { path.is_file() })
    }

    /// `json_decode(File::get($path), true)`: the file must hold a JSON object or an array. At
    /// most the bytes left to this load are read, one more to know the file is too large.
    fn read_json_file(&mut self, path: &Path) -> Result<Array> {
        // PHP reads a file again for each entry that shares a stem with it: once here.
        if let Some(entries) = self.files.get(path) {
            return Ok(entries.clone());
        }
        let failed = |source: io::Error| Error::Read {
            path: path.to_path_buf(),
            source: Arc::new(source),
        };
        let file = File::open(path).map_err(failed)?;
        let mut bytes = Vec::new();
        file.take(self.bytes_left.saturating_add(1))
            .read_to_end(&mut bytes)
            .map_err(failed)?;
        if bytes.len() as u64 > self.bytes_left {
            return Err(Error::InputTooLarge {
                path: path.to_path_buf(),
                limit: self.limits.bytes,
            });
        }
        self.bytes_left -= bytes.len() as u64;
        let json: serde_json::Value = serde_json::from_slice(&bytes).map_err(|_| Error::InvalidJson {
            path: path.to_path_buf(),
        })?;
        let entries = match array::from_json(&json, path)? {
            Value::Array(entries) => entries,
            _ => {
                return Err(Error::InvalidJson {
                    path: path.to_path_buf(),
                });
            }
        };
        self.files.insert(path.to_path_buf(), entries.clone());
        Ok(entries)
    }
}

/// A folder or file name that becomes a key: `__proto__` is refused there too, not only in JSON.
fn reserved<'a>(key: &'a str, path: &Path) -> Result<&'a str> {
    if key == "__proto__" {
        return Err(Error::ReservedKey {
            path: path.to_path_buf(),
        });
    }
    Ok(key)
}

/// PHP's `$extension = '.' . Str::afterLast($name, '.'); $stem = basename($name, $extension)`: the
/// stem keeps every dot but the last, and a name without a dot is its own stem with an extension
/// that matches no file.
fn stem_and_extension(name: &str) -> (String, String) {
    match name.rfind('.') {
        Some(index) if index > 0 => (name[..index].to_owned(), name[index..].to_owned()),
        _ => (name.to_owned(), format!(".{name}")),
    }
}

/// The lang directory first, then every additional JSON path, each once, in the order given.
fn json_paths_in_order(lang_directory: &Path, json_paths: &[PathBuf]) -> Vec<PathBuf> {
    let mut paths = vec![lang_directory.to_path_buf()];
    for path in json_paths {
        if !paths.iter().any(|seen| seen.as_os_str() == path.as_os_str()) {
            paths.push(path.clone());
        }
    }
    paths
}

fn text_of(name: &OsString, path: &Path) -> Result<String> {
    name.to_str().map(str::to_owned).ok_or_else(|| Error::Read {
        path: path.to_path_buf(),
        source: Arc::new(io::Error::new(
            io::ErrorKind::InvalidData,
            "the file name is not UTF-8",
        )),
    })
}

#[cfg(test)]
mod tests {
    use super::*;

    fn write(path: &Path, text: &str) {
        let parent = path.parent().expect("a parent");
        std::fs::create_dir_all(parent).expect("a folder");
        std::fs::write(path, text).expect("written");
    }

    fn load(base: &Path, limits: Limits) -> Result<Array> {
        load_with(&base.join("lang"), &[], limits)
    }

    fn json(base: &Path, limits: Limits) -> String {
        match load(base, limits) {
            Ok(tree) => {
                let mut out = String::new();
                array::json_encode(&Value::Array(tree), &mut out);
                out
            }
            Err(error) => format!("error: {error}"),
        }
    }

    fn shop(base: &Path) {
        write(&base.join("lang/en/auth.json"), r#"{"failed":"no"}"#);
        write(&base.join("lang/fr/auth.json"), r#"{"failed":"non"}"#);
    }

    #[test]
    fn a_folder_is_read_once_for_all_the_entries_that_share_its_stem() {
        let base = tempfile::tempdir().expect("a temporary directory");
        write(&base.path().join("lang/en/a/b.json"), r#"{"b":1}"#);
        write(&base.path().join("lang/en/a.json"), r#"{"a":1}"#);
        for extra in ["a.php", "a.txt", "a.md"] {
            write(&base.path().join("lang/en").join(extra), "");
        }
        let mut loader = Loader::new(Limits::DEFAULT);
        let tree = loader.load(&base.path().join("lang"), &[]).expect("loaded");
        assert_eq!(
            loader.listings, 3,
            "the lang folder, en and a: PHP lists a five times"
        );
        let mut out = String::new();
        array::json_encode(&Value::Array(tree), &mut out);
        assert_eq!(out, r#"{"en":{"a":{"b":{"b":1}}}}"#);
    }

    #[test]
    fn the_limits_stop_a_load_before_it_reads_or_lists_too_much() {
        let base = tempfile::tempdir().expect("a temporary directory");
        shop(base.path());
        // en sorts first: its 15 bytes leave 5 of 20, and fr's 16 do not fit.
        assert_eq!(
            load(
                base.path(),
                Limits {
                    bytes: 20,
                    entries: 4
                }
            )
            .unwrap_err(),
            Error::InputTooLarge {
                path: base.path().join("lang/fr/auth.json"),
                limit: 20
            }
        );
        // The lang folder holds two entries, so listing en passes 2.
        assert_eq!(
            load(
                base.path(),
                Limits {
                    bytes: 31,
                    entries: 2
                }
            )
            .unwrap_err(),
            Error::TooManyEntries {
                path: base.path().join("lang/en"),
                limit: 2
            }
        );
        assert_eq!(
            json(
                base.path(),
                Limits {
                    bytes: 31,
                    entries: 4
                }
            ),
            r#"{"en":{"auth":{"failed":"no"}},"fr":{"auth":{"failed":"non"}}}"#
        );
    }

    #[cfg(unix)]
    #[test]
    fn links_are_not_followed_where_translations_would_be_read() {
        let base = tempfile::tempdir().expect("a temporary directory");
        let outside = base.path().join("outside");
        write(&outside.join("auth.json"), r#"{"secret":"outside"}"#);
        std::fs::create_dir_all(base.path().join("outside/fr")).expect("a folder");
        std::fs::copy(
            outside.join("auth.json"),
            base.path().join("outside/fr/auth.json"),
        )
        .expect("copied");
        let link = std::os::unix::fs::symlink;
        let at = |name: &str| base.path().join("lang").join(name);
        std::fs::create_dir_all(at("en")).expect("a folder");
        write(&at("en/auth.json"), r#"{"failed":"no"}"#);
        // A JSON file through a link.
        link("../../outside/auth.json", at("en/admin.json")).expect("a link");
        assert_eq!(
            load(base.path(), Limits::DEFAULT).unwrap_err(),
            Error::Symlink {
                path: at("en/admin.json")
            }
        );
        std::fs::remove_file(at("en/admin.json")).expect("removed");
        // A locale folder through a link.
        link("../outside/fr", at("fr")).expect("a link");
        assert_eq!(
            load(base.path(), Limits::DEFAULT).unwrap_err(),
            Error::Symlink { path: at("fr") }
        );
        std::fs::remove_file(at("fr")).expect("removed");
        // A group folder through a link.
        link("../../outside", at("en/admin")).expect("a link");
        assert_eq!(
            load(base.path(), Limits::DEFAULT).unwrap_err(),
            Error::Symlink { path: at("en/admin") }
        );
        std::fs::remove_file(at("en/admin")).expect("removed");
        // A link to a file PHP does not read leaves its empty stem, as PHP leaves it.
        link("../../outside/auth.json", at("en/notes.txt")).expect("a link");
        assert_eq!(
            json(base.path(), Limits::DEFAULT),
            r#"{"en":{"auth":{"failed":"no"},"notes":[]}}"#
        );
        std::fs::remove_file(at("en/notes.txt")).expect("removed");
        // The lang directory itself may be a link: a deployment's `current` folder is one.
        let real = base.path().join("real-lang");
        std::fs::rename(at(""), &real).expect("moved");
        link("real-lang", base.path().join("lang")).expect("a link");
        assert_eq!(
            json(base.path(), Limits::DEFAULT),
            r#"{"en":{"auth":{"failed":"no"}}}"#
        );
    }

    #[test]
    fn a_proto_folder_or_file_name_is_refused_with_its_path() {
        let base = tempfile::tempdir().expect("a temporary directory");
        write(&base.path().join("lang/en/__proto__.json"), r#"{"a":1}"#);
        assert_eq!(
            load(base.path(), Limits::DEFAULT).unwrap_err(),
            Error::ReservedKey {
                path: base.path().join("lang/en/__proto__.json")
            }
        );
        std::fs::remove_file(base.path().join("lang/en/__proto__.json")).expect("removed");
        write(&base.path().join("lang/__proto__/auth.json"), r#"{"a":1}"#);
        assert_eq!(
            load(base.path(), Limits::DEFAULT).unwrap_err(),
            Error::ReservedKey {
                path: base.path().join("lang/__proto__")
            }
        );
        std::fs::remove_dir_all(base.path().join("lang/__proto__")).expect("removed");
    }

    #[test]
    fn a_json_file_is_read_once_however_many_entries_share_its_stem() {
        let base = tempfile::tempdir().expect("a temporary directory");
        write(&base.path().join("lang/en/a/b.json"), r#"{"b":1}"#);
        write(&base.path().join("lang/en/a.json"), r#"{"a":1}"#);
        // 7 bytes each. PHP reads a.json twice, for the folder `a` and for its own entry.
        assert_eq!(
            json(
                base.path(),
                Limits {
                    bytes: 14,
                    entries: 8
                }
            ),
            r#"{"en":{"a":{"b":{"b":1},"a":1}}}"#
        );
    }

    #[test]
    fn the_entry_limit_stops_a_listing_at_the_limit() {
        let base = tempfile::tempdir().expect("a temporary directory");
        for index in 0..5 {
            write(&base.path().join("five").join(index.to_string()), "");
        }
        let mut loader = Loader::new(Limits { bytes: 1, entries: 3 });
        assert_eq!(
            loader.listed(&base.path().join("five")).unwrap_err(),
            Error::TooManyEntries {
                path: base.path().join("five"),
                limit: 3
            }
        );
    }
}
