//! Where chive keeps its state, and which file is which.
//!
//! ```text
//! <config-dir>/
//! ├── config.toml      # ignore list, declarations, rules, policies
//! ├── catalog.toml     # the catalog: entries + the owner's marks
//! ├── library/*.toml   # the owner's own recipe and manager rows
//! └── declarations/    # checkouts of declarations named by git URL
//! ```

use std::path::{Path, PathBuf};

/// The resolved set of paths chive will read and write.
#[derive(Debug, Clone)]
pub struct Store {
    pub dir: PathBuf,
}

impl Store {
    /// `--config-dir` wins; else `$CHIVE_CONFIG_DIR`; else `~/.config/chive`.
    pub fn resolve(cli_dir: Option<PathBuf>) -> Self {
        let dir = match cli_dir {
            Some(d) => d,
            None => std::env::var_os("CHIVE_CONFIG_DIR")
                .map(PathBuf::from)
                .unwrap_or_else(default_config_dir),
        };
        Store { dir }
    }

    /// For tests and callers that already know their root.
    pub fn at(dir: PathBuf) -> Self {
        Store { dir }
    }

    pub fn config_file(&self) -> PathBuf {
        self.dir.join("config.toml")
    }

    /// The catalog. A link here leads to where the owner keeps it.
    pub fn default_catalog_file(&self) -> PathBuf {
        self.dir.join("catalog.toml")
    }

    /// The owner's own library rows, read after the built-in set.
    pub fn library_dir(&self) -> PathBuf {
        self.dir.join("library")
    }

    /// Where a declaration named by git URL is checked out.
    pub fn declarations_dir(&self) -> PathBuf {
        self.dir.join("declarations")
    }

    /// Create the directory if it does not exist.
    pub fn ensure(&self) -> std::io::Result<()> {
        std::fs::create_dir_all(&self.dir)
    }

    /// Whether `path` is a file of this store, however it is spelled. The
    /// catalog is one wherever it is kept: the store may only link to it.
    pub fn holds(&self, path: &Path) -> bool {
        let resolved = |p: &Path| {
            crate::catalog::real_path(&std::path::absolute(p).unwrap_or_else(|_| p.to_path_buf()))
        };
        let path = resolved(path);
        path.starts_with(resolved(&self.dir))
            || crate::catalog::where_it_leads(&self.default_catalog_file())
                .is_ok_and(|kept| path == resolved(&kept))
    }

    /// Take the store for one command that changes it. A command reads the
    /// catalog, changes it, and writes it back whole; two of them at once
    /// each write back what they read, and the second erases what the first
    /// recorded. The lock is released when the guard is dropped, or when the
    /// process dies.
    pub fn lock(&self) -> crate::error::Result<StoreLock> {
        use crate::error::Error;
        self.ensure().map_err(Error::Io)?;
        let path = self.dir.join(LOCK_FILE);
        let file = std::fs::OpenOptions::new()
            .create(true)
            .truncate(false)
            .write(true)
            .open(&path)
            .map_err(Error::Io)?;
        if !try_lock(&file) {
            return Err(Error::Refused(format!(
                "another chive is at work on {} (it holds {}). Wait for it to finish, then \
                 run this again",
                self.dir.display(),
                path.display()
            )));
        }
        Ok(StoreLock { _file: file })
    }
}

const LOCK_FILE: &str = ".lock";

/// Held for as long as a command may change the store.
#[derive(Debug)]
pub struct StoreLock {
    _file: std::fs::File,
}

#[cfg(unix)]
fn try_lock(file: &std::fs::File) -> bool {
    use std::os::unix::io::AsRawFd;
    // SAFETY: the descriptor belongs to `file`, which outlives the call, and
    // `flock` touches no memory.
    unsafe { libc::flock(file.as_raw_fd(), libc::LOCK_EX | libc::LOCK_NB) == 0 }
}

/// No advisory lock is taken where there is no `flock`.
#[cfg(not(unix))]
fn try_lock(_file: &std::fs::File) -> bool {
    true
}

/// The default config directory (`~/.config/chive` on Unix; `%APPDATA%`-style
/// on Windows), falling back to a `.chive` dir in the home if nothing is set.
fn default_config_dir() -> PathBuf {
    if let Some(home) = std::env::var_os("HOME") {
        return PathBuf::from(home).join(".config").join("chive");
    }
    if let Some(home) = std::env::var_os("USERPROFILE") {
        return PathBuf::from(home).join(".config").join("chive");
    }
    Path::new(".").join(".chive")
}

#[cfg(test)]
mod store_tests {
    use super::*;

    #[test]
    fn explicit_cli_path_wins_fallback() {
        let dir = tempfile::tempdir().unwrap();
        let s = Store::resolve(Some(dir.path().to_path_buf()));
        assert_eq!(s.dir, dir.path().to_path_buf());
    }

    #[test]
    fn sub_paths_are_relative_to_dir() {
        let s = Store::at(PathBuf::from("/tmp/chive-s"));
        assert_eq!(
            s.default_catalog_file(),
            PathBuf::from("/tmp/chive-s/catalog.toml")
        );
    }

    #[test]
    #[cfg(unix)]
    fn the_store_is_held_by_one_command_at_a_time() {
        let base = tempfile::tempdir().unwrap();
        let s = Store::at(base.path().join("chive"));
        let held = s.lock().unwrap();
        let second = s.lock().unwrap_err().to_string();
        assert!(second.contains("another chive is at work"), "{second}");
        drop(held);
        s.lock().unwrap();
    }

    #[test]
    #[cfg(unix)]
    fn a_file_of_the_store_is_recognised_through_a_link_and_before_it_exists() {
        let base = tempfile::tempdir().unwrap();
        let s = Store::at(base.path().join("chive"));
        assert!(s.holds(&s.default_catalog_file()));
        assert!(!s.holds(&base.path().join("archive.toml")));
        assert!(!s.holds(&base.path().join("chive-archive.toml")));

        s.ensure().unwrap();
        let link = base.path().join("link");
        std::os::unix::fs::symlink(&s.dir, &link).unwrap();
        assert!(s.holds(&link.join("catalog.toml")));
        assert!(s.holds(&s.dir.join("..").join("chive").join("catalog.toml")));

        let kept = base.path().join("kept.toml");
        assert!(!s.holds(&kept));
        std::os::unix::fs::symlink(&kept, s.default_catalog_file()).unwrap();
        assert!(
            s.holds(&kept),
            "the catalog the store links to is the store's"
        );
        assert!(!s.holds(&base.path().join("archive.toml")));
    }

    #[test]
    fn ensure_creates_missing_directory() {
        let base = tempfile::tempdir().unwrap();
        let s = Store::at(base.path().join("nested").join("chive"));
        assert!(!s.dir.exists());
        s.ensure().unwrap();
        assert!(s.dir.exists());
    }
}
