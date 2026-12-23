//! A collection of functions that make common system-level operations easier to
//! perform.
//!
//! In most cases, these are convenience wrappers that reduce verbosity and take an
//! opinionated stance on how to interpret errors.

use std::env;
use std::fs;
use std::path::{Path, PathBuf};

pub trait AsString {
    fn as_string(&self) -> String;
}

impl AsString for PathBuf {
    fn as_string(&self) -> String {
        self.display().to_string()
    }
}

impl AsString for Path {
    fn as_string(&self) -> String {
        self.display().to_string()
    }
}

/// Returns the `HOME` path as derived from the environment, or [`this_dir`] if an
/// error occurred while getting the value of `HOME`.
pub fn home_dir() -> PathBuf {
    env::var_os("HOME")
        .map(PathBuf::from)
        .unwrap_or_else(this_dir)
}

/// Returns the path of the working directory, or [`this_dir`] if an error occurred
/// while retrieving the value.
pub fn working_dir() -> PathBuf {
    env::current_dir().unwrap_or_else(|_| this_dir())
}

/// Returns the path for `"."`.
pub fn this_dir() -> PathBuf {
    PathBuf::from(".")
}

/// Returns the base directory of `path`.
///
/// If `path` is either empty or a single component value, such as `"foo"`, the base
/// directory will be [`this_dir`]. If `path` terminates in a root, then the path
/// itself is returned.
pub fn base_dir<P: AsRef<Path>>(path: P) -> PathBuf {
    let path = path.as_ref();
    path.parent()
        .map(|parent| {
            if parent == Path::new("") {
                this_dir()
            } else {
                parent.to_path_buf()
            }
        })
        .unwrap_or_else(|| {
            if path == Path::new("") {
                this_dir()
            } else {
                path.to_path_buf()
            }
        })
}

/// Extracts the base directory of `path` and normalizes the value of `path` based
/// on the resulting base directory.
///
/// Returns a tuple whose first component is the normalized path and whose second
/// component is the base directory.
///
/// This function is equivalent to [`base_dir`] in determining the base directory.
pub fn extract_dir<P: AsRef<Path>>(path: P) -> (PathBuf, PathBuf) {
    let path = path.as_ref();
    if path.is_dir() {
        (path.to_path_buf(), path.to_path_buf())
    } else if let Some(parent) = path.parent() {
        if parent == Path::new("") {
            let dir = this_dir();
            (dir.join(path), dir)
        } else {
            (path.to_path_buf(), parent.to_path_buf())
        }
    } else if path == Path::new("") {
        let dir = this_dir();
        (dir.join(path), dir)
    } else {
        (path.to_path_buf(), path.to_path_buf())
    }
}

/// Returns a pretty version of `path` by attempting to strip the prefix if it matches
/// the value of [`home_dir`] and replacing it with `"~/"`, otherwise `path` itself is
/// returned.
pub fn pretty_path<P: AsRef<Path>>(path: P) -> String {
    let path = path.as_ref().as_string();
    match strip_dir(&path, &home_dir().as_string()) {
        Some(rest) => format!("~/{rest}"),
        None => path,
    }
}

/// Returns the remainder of `path` after removing `dir`, but only if `dir` matches
/// whole path components, otherwise `None`. The remainder never starts with `/`.
///
/// For example, `/a/foo` is stripped from `/a/foo/x` giving `x`, but not from
/// `/a/foobar/x`.
///
/// Comparison is string-based rather than path-based so that details such as a
/// trailing `/` in `path` are preserved in the remainder.
pub fn strip_dir<'a>(path: &'a str, dir: &str) -> Option<&'a str> {
    let rest = path.strip_prefix(dir)?;
    if rest.is_empty() || dir.ends_with('/') {
        Some(rest)
    } else {
        rest.strip_prefix('/')
    }
}

/// Returns `true` if `path` is a directory.
pub fn is_dir<P: AsRef<Path>>(path: P) -> bool {
    Path::new(path.as_ref()).is_dir()
}

/// Returns a lexicographically-sorted list of files contained in `dir`, quietly
/// discarding any I/O errors when reading the directory.
///
/// Symbolic links are followed, so a link is included if it ultimately refers to a
/// file. Broken links, and links to directories, are excluded.
pub fn list_files<P: AsRef<Path>>(dir: P) -> Vec<PathBuf> {
    let mut entries = match dir.as_ref().read_dir() {
        Ok(entries) => entries
            .flat_map(|entry| entry.ok().filter(is_file_entry).map(|e| e.path()))
            .collect(),
        Err(_) => {
            vec![]
        }
    };
    entries.sort();
    entries
}

/// Returns `true` if `entry` is a file, following symbolic links.
///
/// The file type reported by `entry` is used when possible, since it is usually
/// obtained when reading the directory and requires no additional system call.
/// Only symbolic links require the target to be queried.
fn is_file_entry(entry: &fs::DirEntry) -> bool {
    match entry.file_type() {
        Ok(t) if t.is_symlink() => fs::metadata(entry.path())
            .map(|meta| meta.is_file())
            .unwrap_or(false),
        Ok(t) => t.is_file(),
        Err(_) => false,
    }
}

/// Returns a lexicographically-sorted list of files and directories contained
/// in `dir`, quietly discarding any I/O errors when reading the directory.
pub fn list_dir<P: AsRef<Path>>(dir: P) -> Vec<PathBuf> {
    let mut entries = match dir.as_ref().read_dir() {
        Ok(entries) => entries
            .flat_map(|entry| entry.ok().map(|e| e.path()))
            .collect(),
        Err(_) => {
            vec![]
        }
    };
    entries.sort();
    entries
}

/// Returns the canonicalized form of `path`, or `path` itself if the canonicalization
/// failed for any reason.
pub fn canonicalize<P: AsRef<Path>>(path: P) -> PathBuf {
    path.as_ref()
        .canonicalize()
        .unwrap_or_else(|_| path.as_ref().to_path_buf())
}

/// Returns the file name portion of `path`, or `path` itself if the file name cannot
/// be extracted.
pub fn file_name<P: AsRef<Path>>(path: P) -> String {
    path.as_ref()
        .file_name()
        .map(|name| name.to_string_lossy().to_string())
        .unwrap_or(path.as_ref().as_string())
}

#[cfg(test)]
mod tests {
    use super::*;

    #[cfg(unix)]
    #[test]
    fn list_files_follows_symlinks() {
        use std::os::unix::fs::symlink;

        let dir = env::temp_dir().join(format!("ped-list-files-{}", std::process::id()));
        let _ = fs::remove_dir_all(&dir);
        fs::create_dir_all(dir.join("sub")).unwrap();
        fs::write(dir.join("real.toml"), "").unwrap();
        symlink(dir.join("real.toml"), dir.join("link.toml")).unwrap();
        symlink(dir.join("missing.toml"), dir.join("broken.toml")).unwrap();
        symlink(dir.join("sub"), dir.join("dirlink")).unwrap();

        let names: Vec<String> = list_files(&dir)
            .iter()
            .map(|p| p.file_name().unwrap().to_string_lossy().into_owned())
            .collect();
        let _ = fs::remove_dir_all(&dir);

        assert_eq!(names, vec!["link.toml", "real.toml"]);
    }

    #[test]
    fn strip_dir_on_component_boundary() {
        assert_eq!(strip_dir("/a/foo/x", "/a/foo"), Some("x"));
        assert_eq!(strip_dir("/a/foo/x/", "/a/foo"), Some("x/"));
        assert_eq!(strip_dir("/a/foo/", "/a/foo"), Some(""));
        assert_eq!(strip_dir("/a/foo", "/a/foo"), Some(""));
    }

    #[test]
    fn strip_dir_with_trailing_slash() {
        assert_eq!(strip_dir("/a/foo/x", "/a/foo/"), Some("x"));
        assert_eq!(strip_dir("/etc/hosts", "/"), Some("etc/hosts"));
        assert_eq!(strip_dir("/", "/"), Some(""));
    }

    #[test]
    fn strip_dir_not_on_component_boundary() {
        assert_eq!(strip_dir("/a/foobar/x", "/a/foo"), None);
        assert_eq!(strip_dir("/a/foobar", "/a/foo"), None);
        assert_eq!(strip_dir("/Users/dave/x", "/Users/d"), None);
    }

    #[test]
    fn strip_dir_unrelated() {
        assert_eq!(strip_dir("/b/x", "/a"), None);
        assert_eq!(strip_dir("/a", "/a/foo"), None);
    }
}
