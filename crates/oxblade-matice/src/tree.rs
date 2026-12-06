//! `Helpers::makeFolderFilesTree`: the translation tree of a `lang` directory.
//!
//! Every directory directly under the lang directory is a locale. In a locale folder, every entry
//! that does not start with a dot gets an entry under its stem (the name without its last
//! extension), first as an empty array; a directory of that stem is read recursively; a `.json`
//! file of that name is merged into it. JSON files directly in the lang directory and in the
//! additional JSON paths are merged under their file name. PHP also runs `.php` files; this crate
//! leaves those entries empty.

use std::ffi::OsString;
use std::fs;
use std::io;
use std::path::{Path, PathBuf};
use std::sync::Arc;

use crate::array::{self, Array, Value};
use crate::{Error, Result};

/// Recursive reads stop here: a lang directory nested deeper than this is an error, which also
/// stops a symbolic-link cycle. PHP follows links without a limit.
const MAX_DEPTH: usize = 64;

/// The tree of a lang directory: locale keys, each holding that locale's translations.
pub(crate) fn load(lang_directory: &Path, json_paths: &[PathBuf]) -> Result<Array> {
    let mut tree = Array::new();
    for name in directories(lang_directory)? {
        let folder = lang_directory.join(&name);
        let locale = text_of(&name, &folder)?;
        let entries = read_locale_folder(&folder, 0)?;
        array::insert(&mut tree, &locale, Value::Array(entries));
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
        for name in files(&path)? {
            let file = path.join(&name);
            let name = text_of(&name, &file)?;
            // Only the extension `json`, in lower case, as `SplFileInfo::getExtension()` compares it.
            let Some(dot) = name.rfind('.') else {
                continue;
            };
            if &name[dot + 1..] != "json" {
                continue;
            }
            let locale = &name[..dot];
            let loaded = read_json_file(&file)?;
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
fn read_locale_folder(folder: &Path, depth: usize) -> Result<Array> {
    if depth > MAX_DEPTH {
        return Err(Error::DepthExceeded {
            path: folder.to_path_buf(),
        });
    }
    let mut tree = Array::new();
    for name in entries(folder)? {
        let path = folder.join(&name);
        let name = text_of(&name, &path)?;
        if name.starts_with('.') {
            continue;
        }
        let (stem, extension) = stem_and_extension(&name);
        // Every entry starts as an empty array, so a later entry with the same stem empties an
        // earlier one, whatever its extension.
        array::insert(&mut tree, &stem, Value::Array(Array::new()));
        let as_directory = folder.join(&stem);
        if as_directory.is_dir() {
            let entries = read_locale_folder(&as_directory, depth + 1)?;
            array::insert(&mut tree, &stem, Value::Array(entries));
        }
        let as_file = folder.join(format!("{stem}{extension}"));
        if extension == ".json" && as_file.is_file() {
            let loaded = read_json_file(&as_file)?;
            let existing = match array::get(&tree, &stem) {
                Some(Value::Array(entries)) => entries.clone(),
                _ => Array::new(),
            };
            let merged = array::merge(&existing, &loaded);
            array::insert(&mut tree, &stem, Value::Array(merged));
        }
    }
    Ok(tree)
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

/// The names in a directory, in byte order, as `scandir` and the Finder give them. A directory
/// that is not there, or is a file, is PHP's `DirectoryNotFoundException`.
fn entries(directory: &Path) -> Result<Vec<OsString>> {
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
        if !name.to_string_lossy().starts_with('.') {
            names.push(name);
        }
    }
    names.sort_by(|first, second| first.as_encoded_bytes().cmp(second.as_encoded_bytes()));
    Ok(names)
}

/// `File::directories`: the directories directly under a path, dot directories skipped.
fn directories(directory: &Path) -> Result<Vec<OsString>> {
    let mut found = Vec::new();
    for name in entries(directory)? {
        if directory.join(&name).is_dir() {
            found.push(name);
        }
    }
    Ok(found)
}

/// `File::files`: the files directly under a path, dot files skipped.
fn files(directory: &Path) -> Result<Vec<OsString>> {
    if !directory.is_dir() {
        return Err(Error::DirectoryNotFound {
            path: directory.to_path_buf(),
        });
    }
    let mut found = Vec::new();
    for name in entries(directory)? {
        if directory.join(&name).is_file() {
            found.push(name);
        }
    }
    Ok(found)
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

/// `json_decode(File::get($path), true)`: the file must hold a JSON object or an array.
fn read_json_file(path: &Path) -> Result<Array> {
    let bytes = fs::read(path).map_err(|source| Error::Read {
        path: path.to_path_buf(),
        source: Arc::new(source),
    })?;
    let json: serde_json::Value = serde_json::from_slice(&bytes).map_err(|_| Error::InvalidJson {
        path: path.to_path_buf(),
    })?;
    match array::from_json(&json, path)? {
        Value::Array(entries) => Ok(entries),
        _ => Err(Error::InvalidJson {
            path: path.to_path_buf(),
        }),
    }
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
