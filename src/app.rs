//! The application context: the store, the runner, and the few operations
//! every command passes through.

use std::cell::RefCell;
use std::collections::HashMap;
use std::path::{Path, PathBuf};

use crate::catalog::{Catalog, home_dir, real_path, toml};
use crate::config::Config;
use crate::error::{Error, Result};
use crate::library::{self, Library, Machine, Os};
use crate::probe::Ladder;
use crate::runner::{Real, Runner};
use crate::scan::{Scanner, Unrecorded};
use crate::store::Store;

/// A finished scan: the catalog (not yet saved), and what could not go in it.
#[derive(Debug)]
pub struct ScanReport {
    pub catalog: Catalog,
    pub unrecorded: Vec<Unrecorded>,
}

pub struct App {
    pub store: Store,
    runner: Box<dyn Runner>,
    /// Declarations named on the command line, applied after the config's.
    declare: Vec<String>,
    /// PATH is consulted once per program, not once per file that needs it.
    programs: RefCell<HashMap<String, bool>>,
}

impl App {
    pub fn new(store: Store, declare: Vec<String>) -> App {
        App::with_runner(store, Box::new(Real), declare)
    }

    pub fn with_runner(store: Store, runner: Box<dyn Runner>, declare: Vec<String>) -> App {
        App {
            store,
            runner,
            declare,
            programs: RefCell::default(),
        }
    }

    pub fn runner(&self) -> &dyn Runner {
        self.runner.as_ref()
    }

    pub fn config(&self) -> Result<Config> {
        Config::load(&self.store.config_file())
    }

    /// Every declaration in force, in the order it is applied.
    pub fn declarations(&self, config: &Config) -> Vec<String> {
        config
            .library
            .declarations
            .iter()
            .chain(&self.declare)
            .cloned()
            .collect()
    }

    pub fn library(&self, config: &Config) -> Result<Library> {
        library::source::load(&self.store, &self.declarations(config), self.runner())
    }

    pub fn has_program(&self, program: &str) -> bool {
        *self
            .programs
            .borrow_mut()
            .entry(program.to_string())
            .or_insert_with(|| self.runner.has_program(program))
    }

    /// This machine, as a recipe is resolved against it.
    pub fn machine<'a>(&self, has_program: &'a dyn Fn(&str) -> bool) -> Machine<'a> {
        Machine {
            os: Os::current(),
            home: home_dir(),
            has_program,
        }
    }

    /// The catalog file is the only store. No file means no catalog.
    pub fn load_catalog(&self) -> Result<Catalog> {
        let file = self.store.default_catalog_file();
        if !file.exists() {
            return Err(Error::MissingCatalog);
        }
        toml::read(&file)
    }

    /// The catalog a command is about to write over, or `None` when there is
    /// none. One that is there and cannot be read stops the command: it still
    /// holds the owner's marks, and writing past it would take every one.
    pub fn catalog_about_to_be_replaced(&self, command: &str) -> Result<Option<Catalog>> {
        match self.load_catalog() {
            Ok(c) => Ok(Some(c)),
            Err(Error::MissingCatalog) => Ok(None),
            Err(e) => Err(Error::Refused(format!(
                "the catalog at {} cannot be read ({e}). {command} would replace it, and \
                 every mark in it, with a new one. Repair or move the file, then try again",
                self.store.default_catalog_file().display()
            ))),
        }
    }

    pub fn save_catalog(&self, catalog: &Catalog) -> Result<()> {
        self.store.ensure()?;
        toml::write(catalog, &self.store.default_catalog_file())
    }

    /// Scan `root`, with the owner's marks from the existing catalog read and
    /// re-applied.
    pub fn scan(&self, root: &Path, extra_ignore: &[String]) -> Result<ScanReport> {
        let root = canonical_scan_root(root)?;
        let existing = self.catalog_about_to_be_replaced("A scan")?;
        if let Some(c) = &existing {
            let recorded = Path::new(&c.root);
            if recorded != root.as_path()
                && std::fs::canonicalize(recorded).unwrap_or_else(|_| recorded.to_path_buf())
                    != root.as_path()
            {
                return Err(Error::Refused(format!(
                    "this catalog describes {}; scanning {} would replace it and \
                     every recipe it holds. Use a separate store (`--config-dir \
                     <dir>`) for a second tree",
                    c.root,
                    root.display()
                )));
            }
        }
        let marks = existing
            .as_ref()
            .map(|c| c.marks().clone())
            .unwrap_or_default();

        let config = self.config()?;
        let library = self.library(&config)?;
        let home = resolved_home();
        let ladder = Ladder::new(
            &library,
            self.runner(),
            &root,
            home.as_deref(),
            Os::current(),
        )?;
        let skip_dirs = self.never_cataloged_dirs();
        let scanner = Scanner::new(
            &library,
            ladder,
            &config,
            config.compile_rules()?,
            extra_ignore,
            &skip_dirs,
        );
        let scanned = scanner.scan(&root, &marks)?;
        Ok(ScanReport {
            catalog: Catalog::new(
                root.to_string_lossy().into_owned(),
                chrono::Utc::now().to_rfc3339(),
                hostname(),
                scanned.files,
                marks,
            )?,
            unrecorded: scanned.unrecorded,
        })
    }

    /// The store usually sits inside the home being scanned; cataloging it
    /// would make the archive describe itself.
    fn never_cataloged_dirs(&self) -> [PathBuf; 1] {
        [real_path(&self.store.dir)]
    }

    /// Why a path of this catalog is never cataloged whoever speaks for it, or
    /// `None`. A verb asks before recording a mark that could have no effect.
    pub fn never_cataloged(&self, catalog: &Catalog, rel: &str) -> Result<Option<String>> {
        Ok(crate::scan::never_cataloged(
            &self.config()?,
            &[],
            &self.never_cataloged_dirs(),
            Path::new(&catalog.root),
            rel,
        ))
    }

    /// Re-decide each path against the marks and the evidence as they are now,
    /// and return the catalog with those entries replaced (or dropped, where a
    /// path is not here and nobody speaks for it).
    pub fn rederive(
        &self,
        catalog: &Catalog,
        library: &Library,
        paths: &[&str],
    ) -> Result<Catalog> {
        let root = PathBuf::from(&catalog.root);
        let config = self.config()?;
        let home = resolved_home();
        let ladder = Ladder::new(
            library,
            self.runner(),
            &root,
            home.as_deref(),
            Os::current(),
        )?;
        let skip_dirs = self.never_cataloged_dirs();
        let scanner = Scanner::new(
            library,
            ladder,
            &config,
            config.compile_rules()?,
            &[],
            &skip_dirs,
        );
        let mut next = catalog.clone();
        for rel in paths {
            match scanner.entry_for(&root, rel, catalog.marks().latest(rel))? {
                Some(entry) => next.upsert(entry)?,
                None => next.remove(rel),
            }
        }
        Ok(next)
    }
}

/// The home directory with its symlinks resolved. A scan compares it with
/// paths under a resolved root, and `$HOME` is often spelled through a link.
fn resolved_home() -> Option<PathBuf> {
    home_dir().map(|h| real_path(&h))
}

/// The absolute, symlink-free scan root. Resolved once, here, so no later
/// command resolves what the owner typed against whatever directory it runs in.
///
/// `canonicalize` fails only for a path that does not exist, and that case
/// must refuse: it would otherwise scan as an empty catalog and replace a real
/// one.
fn canonical_scan_root(root: &Path) -> Result<PathBuf> {
    let resolved = std::fs::canonicalize(root).map_err(|e| {
        Error::Refused(format!(
            "cannot scan {}: {e}; an unresolvable root would scan as an empty \
             catalog and overwrite the existing one, and that catalog is the archive",
            root.display()
        ))
    })?;
    if !resolved.is_dir() {
        return Err(Error::Refused(format!(
            "cannot scan {}: it is not a directory. Scan the directory that holds it",
            root.display()
        )));
    }
    Ok(resolved)
}

/// The machine's name, asked of the kernel: `$HOSTNAME` is exported by
/// interactive shells only. Never fails — a missing name must not stop a scan.
fn hostname() -> String {
    gethostname()
        .or_else(|| std::env::var("HOSTNAME").ok())
        .filter(|s| !s.is_empty())
        .unwrap_or_else(|| "unknown".to_string())
}

#[cfg(unix)]
fn gethostname() -> Option<String> {
    let mut buf = vec![0u8; 256];
    // SAFETY: `buf` is exactly `buf.len()` bytes and the kernel writes no more
    // than that.
    let rc = unsafe { libc::gethostname(buf.as_mut_ptr().cast(), buf.len()) };
    if rc != 0 {
        return None;
    }
    let end = buf.iter().position(|&b| b == 0).unwrap_or(buf.len());
    String::from_utf8(buf[..end].to_vec()).ok()
}

#[cfg(not(unix))]
fn gethostname() -> Option<String> {
    None
}

#[cfg(test)]
mod app_tests {
    use super::*;
    use crate::mark::{Mark, MarkKind, MarkLog};
    use crate::model::{DecidedBy, State};
    use crate::runner::Mock;

    struct Fixture {
        _dir: tempfile::TempDir,
        home: PathBuf,
        app: App,
    }

    fn fixture() -> Fixture {
        let dir = tempfile::tempdir().unwrap();
        let home = dir.path().join("home");
        std::fs::create_dir_all(&home).unwrap();
        let app = App::with_runner(
            Store::at(dir.path().join("store")),
            Box::new(Mock::default()),
            Vec::new(),
        );
        Fixture {
            _dir: dir,
            home,
            app,
        }
    }

    #[test]
    fn save_then_load_round_trips() {
        let fx = fixture();
        std::fs::write(fx.home.join("notes.md"), "x").unwrap();
        let c = fx.app.scan(&fx.home, &[]).unwrap().catalog;
        fx.app.save_catalog(&c).unwrap();
        assert_eq!(fx.app.load_catalog().unwrap(), c);
    }

    #[test]
    fn no_file_is_a_missing_catalog() {
        let fx = fixture();
        assert!(matches!(fx.app.load_catalog(), Err(Error::MissingCatalog)));
    }

    #[test]
    fn a_scan_records_the_resolved_root_and_what_it_found() {
        let fx = fixture();
        std::fs::write(fx.home.join("notes.md"), "x").unwrap();
        let c = fx.app.scan(&fx.home, &[]).unwrap().catalog;
        assert_eq!(
            c.root,
            fx.home.canonicalize().unwrap().to_string_lossy(),
            "the root is recorded resolved, not as typed"
        );
        assert!(!c.scanned_at.is_empty());
        assert_eq!(c.files().len(), 1);
        assert_eq!(c.files()[0].state(), State::NeedsBackup);
    }

    #[test]
    fn a_scan_re_applies_the_marks_it_read() {
        let fx = fixture();
        std::fs::write(fx.home.join("junk.nef"), "x").unwrap();
        let mut first = fx.app.scan(&fx.home, &[]).unwrap().catalog;
        first
            .record(Mark::plain("junk.nef", MarkKind::NotNeeded))
            .unwrap();
        fx.app.save_catalog(&first).unwrap();
        let second = fx.app.scan(&fx.home, &[]).unwrap().catalog;
        let e = second.by_path("junk.nef").unwrap();
        assert_eq!(e.state(), State::NotNeeded);
        assert_eq!(e.decided_by, DecidedBy::Owner);
        assert_eq!(second.marks().len(), 1);
    }

    #[test]
    fn a_scan_refuses_to_replace_a_catalog_it_cannot_read() {
        let fx = fixture();
        std::fs::write(fx.home.join("a"), "x").unwrap();
        fx.app.store.ensure().unwrap();
        let file = fx.app.store.default_catalog_file();
        std::fs::write(&file, "this is not a catalog").unwrap();
        let err = fx.app.scan(&fx.home, &[]).unwrap_err();
        assert!(matches!(err, Error::Refused(_)), "{err}");
        assert_eq!(
            std::fs::read_to_string(&file).unwrap(),
            "this is not a catalog"
        );
    }

    #[test]
    fn a_scan_of_a_different_tree_or_of_nothing_is_refused() {
        let fx = fixture();
        std::fs::create_dir_all(fx.home.join("sub")).unwrap();
        let c = fx.app.scan(&fx.home, &[]).unwrap().catalog;
        fx.app.save_catalog(&c).unwrap();
        assert!(matches!(
            fx.app.scan(&fx.home.join("sub"), &[]),
            Err(Error::Refused(_))
        ));
        assert!(matches!(
            fx.app.scan(&fx.home.join("absent"), &[]),
            Err(Error::Refused(_))
        ));
        assert!(fx.app.scan(&fx.home.join("sub/.."), &[]).is_ok());
    }

    #[test]
    fn the_store_is_never_cataloged() {
        let dir = tempfile::tempdir().unwrap();
        let home = dir.path().join("home");
        let store = Store::at(home.join(".config/chive"));
        std::fs::create_dir_all(&store.dir).unwrap();
        std::fs::write(store.config_file(), "").unwrap();
        std::fs::write(home.join("mine"), "x").unwrap();
        let app = App::with_runner(store, Box::new(Mock::default()), Vec::new());
        let c = app.scan(&home, &[]).unwrap().catalog;
        let paths: Vec<_> = c.files().iter().map(|e| e.path.as_str()).collect();
        assert_eq!(paths, ["mine"]);
    }

    #[test]
    fn rederiving_a_path_agrees_with_a_rescan() {
        let fx = fixture();
        std::fs::write(fx.home.join("here"), "x").unwrap();
        let scanned = fx.app.scan(&fx.home, &[]).unwrap().catalog;
        let library = Library::builtin().unwrap();
        let mut marks = MarkLog::default();
        for m in [
            Mark::plain("here", MarkKind::NotNeeded),
            Mark::plain("absent", MarkKind::NotNeeded),
            Mark::plain("released", MarkKind::Unmarked),
        ] {
            marks.append(m);
        }
        let mut marked = Catalog::new(
            scanned.root.clone(),
            scanned.scanned_at.clone(),
            scanned.host.clone(),
            scanned.files().to_vec(),
            marks,
        )
        .unwrap();
        for path in ["here", "absent", "released"] {
            marked = fx.app.rederive(&marked, &library, &[path]).unwrap();
        }
        fx.app.save_catalog(&marked).unwrap();
        let rescanned = fx.app.scan(&fx.home, &[]).unwrap().catalog;
        assert_eq!(rescanned.files(), marked.files());
        assert!(marked.by_path("released").is_none());
        assert!(!marked.by_path("absent").unwrap().seen.present);
    }
}
