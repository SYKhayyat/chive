//! The application context: the store, the runner, and the few operations
//! every command passes through.

use std::cell::RefCell;
use std::collections::HashMap;
use std::path::{Path, PathBuf};

use crate::catalog::{Catalog, home_dir, real_path, toml};
use crate::clean::{self, CleanPlan};
use crate::config::Config;
use crate::error::{Error, Result};
use crate::library::source::Declaration;
use crate::library::{self, Library, Machine, Os};
use crate::probe::Ladder;
use crate::runner::{Real, Runner};
use crate::scan::{Request, Scanner};
use crate::store::{Store, StoreLock};

pub struct App {
    pub store: Store,
    runner: Box<dyn Runner>,
    /// Declarations named on the command line, applied after the config's.
    declare: Vec<String>,
    /// PATH is consulted once per program, not once per file that needs it.
    programs: RefCell<HashMap<String, bool>>,
    /// The store's lock, from the moment this command has to write into the
    /// store until it ends.
    held: RefCell<Option<StoreLock>>,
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
            held: RefCell::default(),
        }
    }

    /// Take the store for the rest of this command, unless it already has it.
    pub fn hold_store(&self) -> Result<()> {
        let mut held = self.held.borrow_mut();
        if held.is_none() {
            *held = Some(self.store.lock()?);
        }
        Ok(())
    }

    pub fn runner(&self) -> &dyn Runner {
        self.runner.as_ref()
    }

    pub fn config(&self) -> Result<Config> {
        Config::load(&self.store.config_file())
    }

    /// Every declaration in force, in the order it is applied.
    /// Every declaration in force, in the order they apply. A relative path
    /// is anchored where it was written — the settings file's directory for
    /// one named there, the current directory for one named on the command
    /// line — so it names the same file whichever directory chive runs in.
    pub fn declarations(&self, config: &Config) -> Vec<String> {
        let anchored = |named: &String, base: Option<PathBuf>| match Declaration::parse(named) {
            Declaration::Path(p) if p.is_relative() => base
                .map(|b| b.join(&p).to_string_lossy().into_owned())
                .unwrap_or_else(|| named.clone()),
            _ => named.clone(),
        };
        let from_settings = config
            .library
            .declarations
            .iter()
            .map(|d| anchored(d, Some(self.store.dir.clone())));
        let from_command_line = self
            .declare
            .iter()
            .map(|d| anchored(d, std::env::current_dir().ok()));
        from_settings.chain(from_command_line).collect()
    }

    pub fn library(&self, config: &Config) -> Result<Library> {
        let declarations = self.declarations(config);
        // A checkout is written into the store, so a command that has to
        // fetch one is a command that writes, whichever command it is.
        if library::source::any_unfetched(&self.store, &declarations) {
            self.hold_store()?;
        }
        library::source::load(&self.store, &declarations, self.runner())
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
            is_root: is_root(),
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

    pub fn save_catalog(&self, catalog: &Catalog) -> Result<()> {
        self.store.ensure()?;
        toml::write(catalog, &self.store.default_catalog_file())
    }

    /// Scan `root` and return the catalog (not yet saved), with the owner's
    /// marks from the existing catalog read and re-applied.
    pub fn scan(&self, root: &Path, options: &ScanOptions) -> Result<ScanOutcome> {
        let root = canonical_scan_root(root)?;
        let existing = match self.load_catalog() {
            Ok(c) => Some(c),
            Err(Error::MissingCatalog) => None,
            // A catalog that is there and unreadable still holds the owner's
            // marks. Scanning past it would write a fresh catalog over them.
            Err(e) => {
                return Err(Error::Refused(format!(
                    "the catalog at {} cannot be read ({e}). A scan would replace it, and \
                     every mark in it, with a new one. Repair or move the file, then scan again",
                    self.store.default_catalog_file().display()
                )));
            }
        };
        if let Some(c) = &existing {
            self.same_tree_or_adopted(c, &root, options.adopt)?;
        }
        let marks = existing
            .as_ref()
            .map(|c| c.marks().clone())
            .unwrap_or_default();
        let previous = existing.as_ref().map(Catalog::files).unwrap_or_default();

        let config = self.config()?;
        let library = self.library(&config)?;
        let scanned = self.scanner(
            &library,
            &config,
            &root,
            options.extra_ignore,
            previous,
            |scanner| {
                scanner.scan(
                    &root,
                    &Request {
                        marks: &marks,
                        previous,
                        forget_missing: options.forget_missing,
                        under: None,
                    },
                )
            },
        )?;
        let inventory = crate::probe::package::inventory(&library, self.runner(), Os::current())?;
        let mut skipped = scanned.skipped;
        skipped.extend(inventory.unread);
        let catalog = Catalog::new(
            root.to_string_lossy().into_owned(),
            chrono::Utc::now().to_rfc3339(),
            hostname(),
            scanned.files,
            marks,
        )?
        .with_skipped(skipped)
        .with_packages(inventory.packages);
        Ok(ScanOutcome {
            catalog,
            ignored: scanned.ignored,
            missing: scanned.missing,
        })
    }

    /// A catalog is for one tree. Scanning another over it would replace
    /// every recipe it holds — unless the tree it describes is not on this
    /// machine at all and the owner says this is where it lives now.
    fn same_tree_or_adopted(&self, existing: &Catalog, root: &Path, adopt: bool) -> Result<()> {
        let recorded = Path::new(&existing.root);
        let resolved = std::fs::canonicalize(recorded);
        if recorded == root || resolved.as_deref().is_ok_and(|r| r == root) {
            return Ok(());
        }
        let here = recorded.exists();
        match (here, adopt) {
            (true, _) => Err(Error::Refused(format!(
                "this catalog describes {}; scanning {} would replace it and \
                 every recipe it holds. Use a separate store (`--config-dir \
                 <dir>`) for a second tree",
                existing.root,
                root.display()
            ))),
            (false, false) => Err(Error::Refused(format!(
                "this catalog describes {} (scanned on {}), which is not on this machine. \
                 If {} is where that tree lives now, scan it with `--adopt`: the marks and \
                 the recipes for files not restored yet are kept. Otherwise use a separate \
                 store (`--config-dir <dir>`)",
                existing.root,
                existing.host,
                root.display()
            ))),
            (false, true) => Ok(()),
        }
    }

    /// Build a scanner for `root` and hand it to `work`.
    fn scanner<T>(
        &self,
        library: &Library,
        config: &Config,
        root: &Path,
        extra_ignore: &[String],
        previous: &[crate::model::FileEntry],
        work: impl FnOnce(&Scanner) -> Result<T>,
    ) -> Result<T> {
        let home = resolved_home();
        let ladder = Ladder::new(library, self.runner(), root, home.as_deref(), Os::current())?;
        // The store usually sits inside the home being scanned; cataloging it
        // would make the archive describe itself.
        let skip_dirs =
            [std::fs::canonicalize(&self.store.dir).unwrap_or_else(|_| self.store.dir.clone())];
        let scanner = Scanner::new(
            library,
            ladder,
            config,
            config.compile_rules()?,
            extra_ignore,
            &skip_dirs,
        )
        .knowing(previous);
        work(&scanner)
    }

    /// Re-decide one path against the marks and the evidence as they are now,
    /// and return the catalog with that entry replaced (or dropped, when the
    /// path is not here and nobody speaks for it). A folder is re-decided
    /// file by file: what the owner says about a folder is said about
    /// everything in it, the files that are gone from it included.
    pub fn rederive(&self, catalog: &Catalog, library: &Library, rel: &str) -> Result<Catalog> {
        let root = PathBuf::from(&catalog.root);
        let config = self.config()?;
        let below = format!("{rel}/");
        let is_dir = std::fs::symlink_metadata(root.join(rel)).is_ok_and(|m| m.is_dir())
            || catalog.files().iter().any(|e| e.path.starts_with(&below));
        self.scanner(library, &config, &root, &[], catalog.files(), |scanner| {
            let governing = catalog.marks().governing();
            let mut next = catalog.clone();
            match scanner.entry_for(&root, rel, &governing)? {
                Some(entry) => next.upsert(entry)?,
                None => next.remove(rel),
            }
            if !is_dir {
                return Ok(next);
            }
            let below = scanner.scan(
                &root,
                &Request {
                    marks: catalog.marks(),
                    previous: catalog.files(),
                    forget_missing: false,
                    under: Some(rel),
                },
            )?;
            next.with_subtree(rel, below.files)
        })
    }

    /// Remove what `plan` lists, and return the catalog as the next scan
    /// would write it for the paths that are gone.
    pub fn clean(&self, catalog: &Catalog, library: &Library, plan: &CleanPlan) -> Result<Cleaned> {
        let root = PathBuf::from(&catalog.root);
        let config = self.config()?;
        // Nothing is deleted until the scanner exists: settings that cannot
        // be read must stop a clean while it is still only a plan.
        self.scanner(library, &config, &root, &[], catalog.files(), |scanner| {
            let (gone, failed) = clean::execute(plan);
            let governing = catalog.marks().governing();
            let mut next = catalog.without(&gone.iter().map(String::as_str).collect());
            for rel in &gone {
                if let Some(entry) = scanner.entry_for_unwalked(&root, rel, &governing)? {
                    next.upsert(entry)?;
                }
            }
            Ok(Cleaned {
                catalog: next,
                gone,
                failed,
            })
        })
    }
}

/// What a clean removed, what it could not and why, and the catalog after it.
pub struct Cleaned {
    pub catalog: Catalog,
    pub gone: Vec<String>,
    pub failed: Vec<(String, String)>,
}

/// How a scan is asked for.
#[derive(Debug, Default)]
pub struct ScanOptions<'o> {
    /// Directory names to skip, beyond the config's.
    pub extra_ignore: &'o [String],
    /// Drop backed-up files that are gone instead of carrying them forward.
    pub forget_missing: bool,
    /// Take over a catalog written for a tree that is not on this machine.
    pub adopt: bool,
}

/// A scan's catalog, and what it has to say that the catalog does not hold.
pub struct ScanOutcome {
    pub catalog: Catalog,
    /// Directories not entered because of their name: the name, then where.
    pub ignored: std::collections::BTreeMap<String, Vec<String>>,
    /// Backed-up paths that were here at the last scan and are not now.
    pub missing: Vec<String>,
}

/// Whether this process may change the system without `sudo`.
fn is_root() -> bool {
    #[cfg(unix)]
    {
        // SAFETY: `geteuid` takes no arguments, cannot fail and touches no memory.
        unsafe { libc::geteuid() == 0 }
    }
    #[cfg(not(unix))]
    {
        false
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
            "cannot scan {}: it is not a directory. Scan the directory it is in",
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

    fn scan(app: &App, root: &Path) -> Result<Catalog> {
        app.scan(root, &ScanOptions::default()).map(|o| o.catalog)
    }

    #[test]
    fn save_then_load_round_trips() {
        let fx = fixture();
        std::fs::write(fx.home.join("notes.md"), "x").unwrap();
        let c = scan(&fx.app, &fx.home).unwrap();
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
        let c = scan(&fx.app, &fx.home).unwrap();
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
        let mut first = scan(&fx.app, &fx.home).unwrap();
        first
            .record(Mark::plain("junk.nef", MarkKind::NotNeeded))
            .unwrap();
        fx.app.save_catalog(&first).unwrap();
        let second = scan(&fx.app, &fx.home).unwrap();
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
        let err = scan(&fx.app, &fx.home).unwrap_err();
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
        let c = scan(&fx.app, &fx.home).unwrap();
        fx.app.save_catalog(&c).unwrap();
        assert!(matches!(
            scan(&fx.app, &fx.home.join("sub")),
            Err(Error::Refused(_))
        ));
        assert!(matches!(
            scan(&fx.app, &fx.home.join("absent")),
            Err(Error::Refused(_))
        ));
        assert!(scan(&fx.app, &fx.home.join("sub/..")).is_ok());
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
        let c = scan(&app, &home).unwrap();
        let paths: Vec<_> = c.files().iter().map(|e| e.path.as_str()).collect();
        assert_eq!(paths, ["mine"]);
    }

    #[test]
    fn rederiving_a_path_agrees_with_a_rescan() {
        let fx = fixture();
        std::fs::write(fx.home.join("here"), "x").unwrap();
        let scanned = scan(&fx.app, &fx.home).unwrap();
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
            marked = fx.app.rederive(&marked, &library, path).unwrap();
        }
        fx.app.save_catalog(&marked).unwrap();
        let rescanned = scan(&fx.app, &fx.home).unwrap();
        assert_eq!(rescanned.files(), marked.files());
        assert!(marked.by_path("released").is_none());
        assert!(!marked.by_path("absent").unwrap().seen.present);
    }
}
