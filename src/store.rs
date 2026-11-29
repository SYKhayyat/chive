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

    /// The default catalog TOML destination (`catalog.toml` in the config dir),
    /// used when `export`/`scan` gets no explicit `--to`.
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
    fn ensure_creates_missing_directory() {
        let base = tempfile::tempdir().unwrap();
        let s = Store::at(base.path().join("nested").join("chive"));
        assert!(!s.dir.exists());
        s.ensure().unwrap();
        assert!(s.dir.exists());
    }
}
