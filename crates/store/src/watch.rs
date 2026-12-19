//! Detects the files that changed outside Sendito while it runs: the request
//! files of the collection, the config and the themes.

use std::{
    fs,
    path::{Path, PathBuf},
    time::SystemTime,
};

use crate::collection::{Collection, EXT, join_rel};
use crate::{examples, folder};

/// A file as it was when Sendito last looked: its size and modification time.
#[derive(Debug, Clone, Copy, PartialEq, Eq, PartialOrd, Ord)]
pub struct FileStamp {
    pub len: u64,
    pub modified: SystemTime,
}

/// The files of one kind, by key: a path relative to the collection root for
/// requests, the full path otherwise. Sorted by key.
#[derive(Debug, Clone, PartialEq, Eq, Default)]
pub struct Stamp(Vec<(String, FileStamp)>);

impl Stamp {
    /// The stamp of the file of `key`, when the file was there.
    pub fn get(&self, key: &str) -> Option<FileStamp> {
        self.0
            .binary_search_by(|(k, _)| k.as_str().cmp(key))
            .ok()
            .map(|i| self.0[i].1)
    }

    pub fn is_empty(&self) -> bool {
        self.0.is_empty()
    }
}

fn stamp_of(path: &Path) -> Option<FileStamp> {
    let m = fs::metadata(path).ok()?;
    Some(FileStamp {
        len: m.len(),
        modified: m.modified().ok()?,
    })
}

/// The stamp of each file of `paths` that exists, by full path.
pub fn files(paths: &[PathBuf]) -> Stamp {
    let mut v: Vec<_> = paths
        .iter()
        .filter_map(|p| Some((p.to_string_lossy().into_owned(), stamp_of(p)?)))
        .collect();
    v.sort();
    Stamp(v)
}

/// The request files of the collection, with the skip rules of
/// `Collection::scan`: hidden entries, ignored directories and the examples
/// of a request. A symbolic link to a directory counts as a folder unless it
/// points to an ancestor.
pub fn collection(coll: &Collection) -> Stamp {
    let mut v = Vec::new();
    walk(&coll.root, "", &coll.ignore, &mut v);
    v.sort();
    Stamp(v)
}

fn walk(dir: &Path, rel: &str, ignore: &[String], out: &mut Vec<(String, FileStamp)>) {
    let Ok(rd) = fs::read_dir(dir) else {
        return;
    };
    for e in rd.flatten() {
        let fname = e.file_name().to_string_lossy().into_owned();
        if fname.starts_with('.') {
            continue;
        }
        let Ok(ft) = e.file_type() else { continue };
        let path = e.path();
        let is_dir = if ft.is_symlink() {
            if crate::collection::links_to_ancestor(&path, dir) {
                continue;
            }
            path.is_dir()
        } else {
            ft.is_dir()
        };
        if is_dir {
            if ignore.contains(&fname) || fname.ends_with(examples::DIR_SUFFIX) {
                continue;
            }
            walk(&path, &join_rel(rel, &fname), ignore, out);
        } else if fname != folder::FILE
            && path.extension().is_some_and(|e| e == EXT)
            && let Some(s) = stamp_of(&path)
        {
            out.push((join_rel(rel, &fname), s));
        }
    }
}

/// The stamp of every file Sendito reads and does not write itself.
#[derive(Debug, Clone, PartialEq, Eq, Default)]
pub struct Stamps {
    pub collection: Stamp,
    pub config: Stamp,
    pub themes: Stamp,
}

/// Reads the stamps of the request files of `coll`, of `config` and of the
/// themes in `theme_dirs`.
pub fn now(coll: &Collection, config: &[PathBuf], theme_dirs: &[PathBuf]) -> Stamps {
    let mut theme_files = Vec::new();
    for dir in theme_dirs {
        theme_files.extend(crate::fsio::files_with_ext(dir, "toml"));
    }
    Stamps {
        collection: collection(coll),
        config: files(config),
        themes: files(&theme_files),
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    fn touch(p: &Path, text: &str) {
        fs::write(p, text).unwrap();
    }

    #[test]
    fn a_stamp_follows_the_files_and_their_content() {
        let dir = tempfile::tempdir().unwrap();
        let root = dir.path();
        let coll = Collection::new(root, vec!["skipme".into()]);
        touch(&root.join("a.toml"), "x = 1");
        fs::create_dir(root.join(".sendito")).unwrap();
        touch(&root.join(".sendito/session.toml"), "hidden");
        fs::create_dir(root.join("skipme")).unwrap();
        touch(&root.join("skipme/b.toml"), "x = 2");
        fs::create_dir_all(root.join("Sub/get order.examples")).unwrap();
        touch(&root.join("Sub/c.toml"), "x = 3");
        touch(&root.join("Sub/folder.toml"), "hidden");
        let before = collection(&coll);
        let keys: Vec<&str> = before.0.iter().map(|(k, _)| k.as_str()).collect();
        assert_eq!(keys, ["Sub/c.toml", "a.toml"]);
        assert!(before.get("a.toml").is_some());
        assert!(before.get("nope.toml").is_none());

        // A write changes the stamp; a write with the same size at the same
        // time does not, which the len and mtime cannot see.
        std::thread::sleep(std::time::Duration::from_millis(20));
        touch(&root.join("a.toml"), "x = 12");
        let after = collection(&coll);
        assert_ne!(before.get("a.toml"), after.get("a.toml"));
        assert_eq!(before.get("Sub/c.toml"), after.get("Sub/c.toml"));

        // A new file enters, a removed one leaves.
        touch(&root.join("Sub/d.toml"), "x = 4");
        fs::remove_file(root.join("a.toml")).unwrap();
        let now = collection(&coll);
        assert!(now.get("Sub/d.toml").is_some() && now.get("a.toml").is_none());
        assert_ne!(now, after);
    }

    #[cfg(unix)]
    #[test]
    fn a_symlinked_folder_is_walked_and_ancestor_links_stop() {
        let dir = tempfile::tempdir().unwrap();
        let root = dir.path();
        let real = root.join("real");
        fs::create_dir_all(&real).unwrap();
        touch(&real.join("a.toml"), "x = 1");
        std::os::unix::fs::symlink(&real, root.join("link")).unwrap();
        std::os::unix::fs::symlink(root, real.join("loop")).unwrap();
        let s = collection(&Collection::new(root, Vec::new()));
        let keys: Vec<&str> = s.0.iter().map(|(k, _)| k.as_str()).collect();
        assert_eq!(keys, ["link/a.toml", "real/a.toml"]);
    }

    #[test]
    fn files_stamps_only_what_exists() {
        let dir = tempfile::tempdir().unwrap();
        let a = dir.path().join("a.toml");
        touch(&a, "x = 1");
        let s = files(&[a.clone(), dir.path().join("gone.toml")]);
        assert_eq!(s.0.len(), 1);
        assert!(s.get(&a.to_string_lossy()).is_some());
        assert!(files(&[]).is_empty());
    }
}
