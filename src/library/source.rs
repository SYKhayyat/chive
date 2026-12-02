//! Where library rows come from, and in what order they are applied.
//!
//! 1. the built-in set;
//! 2. `<config-dir>/library/*.toml`, in name order;
//! 3. each declaration, in the order the owner listed them.
//!
//! A later row replaces an earlier one of the same name, so the owner's word
//! always lands on top of what chive ships.

use std::path::{Path, PathBuf};

use super::Library;
use crate::catalog::home_dir;
use crate::error::{Error, Result};
use crate::runner::{Runner, run_words};
use crate::store::Store;

/// The file a declaration directory or repository must hold.
pub const DECLARATION_FILE: &str = "chive.toml";

/// A declaration as the owner named it.
#[derive(Debug, Clone, PartialEq, Eq)]
pub enum Declaration {
    Path(PathBuf),
    /// A repository, and the commit, tag or branch to hold it at if the owner
    /// named one (`<url>#<rev>`). A declaration can define a recipe that runs
    /// anything, so what it says tomorrow is whoever controls the repository;
    /// a pin makes it what the owner read today.
    Git {
        url: String,
        rev: Option<String>,
    },
}

impl Declaration {
    pub fn parse(named: &str) -> Declaration {
        let scp_like = !named.starts_with('/')
            && !named.starts_with('.')
            && !named.starts_with('~')
            && named
                .split_once(':')
                .is_some_and(|(host, path)| host.contains('@') && !path.is_empty());
        if named.contains("://") || scp_like {
            return match named.rsplit_once('#') {
                Some((url, rev)) if !rev.is_empty() => Declaration::Git {
                    url: url.to_string(),
                    rev: Some(rev.to_string()),
                },
                _ => Declaration::Git {
                    url: named.to_string(),
                    rev: None,
                },
            };
        }
        let expanded = match named.strip_prefix("~/") {
            Some(rest) => home_dir()
                .map(|h| h.join(rest))
                .unwrap_or_else(|| PathBuf::from(named)),
            None => PathBuf::from(named),
        };
        Declaration::Path(expanded)
    }

    /// Where a git declaration is checked out under the store.
    pub fn checkout_dir(store: &Store, url: &str) -> PathBuf {
        let readable: String = url
            .chars()
            .map(|c| {
                if c.is_ascii_alphanumeric() || c == '.' || c == '_' {
                    c
                } else {
                    '-'
                }
            })
            .collect();
        // Two URLs that differ only in punctuation must not share a checkout.
        let mut hash: u64 = 0xcbf2_9ce4_8422_2325;
        for b in url.bytes() {
            hash ^= u64::from(b);
            hash = hash.wrapping_mul(0x0000_0100_0000_01b3);
        }
        store
            .declarations_dir()
            .join(format!("{}-{hash:016x}", readable.trim_matches('-')))
    }
}

fn is_fetched(checkout: &Path) -> bool {
    checkout.join(".git").exists()
}

/// Whether [`load`] would have to clone a git declaration into the store.
pub fn any_unfetched(store: &Store, declarations: &[String]) -> bool {
    declarations.iter().any(|named| {
        matches!(Declaration::parse(named), Declaration::Git { .. })
            && !is_fetched(&Declaration::checkout_dir(store, named))
    })
}

/// Build the library this machine uses.
///
/// A declaration that cannot be read is an error, never skipped: its rows would
/// silently stop applying, and every file they backed up would quietly become a
/// guess or a hole.
pub fn load(store: &Store, declarations: &[String], runner: &dyn Runner) -> Result<Library> {
    let mut lib = Library::builtin()?;
    for path in toml_files(&store.library_dir())? {
        let text = std::fs::read_to_string(&path).map_err(Error::Io)?;
        lib.merge(&text, &path.to_string_lossy())?;
    }
    for named in declarations {
        let file = match Declaration::parse(named) {
            Declaration::Path(p) => declaration_file(&p),
            Declaration::Git { url, rev } => {
                // Keyed by the name as written, so the same repository held
                // at two commits is two checkouts.
                let dir = Declaration::checkout_dir(store, named);
                if !is_fetched(&dir) {
                    clone(runner, &url, rev.as_deref(), &dir)?;
                }
                dir.join(DECLARATION_FILE)
            }
        };
        let text = std::fs::read_to_string(&file).map_err(|e| {
            Error::Library(format!(
                "cannot read the declaration {named:?} ({}): {e}",
                file.display()
            ))
        })?;
        lib.merge(&text, named)?;
    }
    lib.check()?;
    Ok(lib)
}

/// Bring every git declaration up to date. Returns what was done, per URL.
pub fn fetch(store: &Store, declarations: &[String], runner: &dyn Runner) -> Result<Vec<String>> {
    let mut done = Vec::new();
    for named in declarations {
        let Declaration::Git { url, rev } = Declaration::parse(named) else {
            continue;
        };
        let dir = Declaration::checkout_dir(store, named);
        if !is_fetched(&dir) {
            clone(runner, &url, rev.as_deref(), &dir)?;
            done.push(format!("fetched {named}"));
            continue;
        }
        let at = dir.to_string_lossy().into_owned();
        let git = |args: &[&str]| -> Result<()> {
            let mut argv = vec!["git", "-C", &at];
            argv.extend_from_slice(args);
            let out = run_words(runner, &argv)?;
            if out.success() {
                return Ok(());
            }
            Err(Error::Library(format!(
                "could not update the declaration {named}: {}",
                out.stderr.trim()
            )))
        };
        match &rev {
            // A pin is the point of a pin: fetching brings new history in and
            // leaves the checkout where the owner put it.
            Some(rev) => {
                git(&["fetch", "--quiet", "--tags", "origin"])?;
                git(&["checkout", "--quiet", "--detach", rev, "--"])?;
                done.push(format!("{url} is held at {rev}"));
            }
            None => {
                git(&["pull", "--ff-only"])?;
                done.push(format!("updated {url}"));
            }
        }
    }
    Ok(done)
}

fn clone(runner: &dyn Runner, url: &str, rev: Option<&str>, dir: &Path) -> Result<()> {
    if let Some(parent) = dir.parent() {
        std::fs::create_dir_all(parent).map_err(Error::Io)?;
    }
    if rev.is_some_and(|r| r.starts_with('-')) {
        return Err(Error::Library(format!(
            "the declaration {url} is pinned at {:?}, which git would read as an option",
            rev.unwrap_or_default()
        )));
    }
    let at = dir.to_string_lossy().into_owned();
    // A pinned commit may be anywhere in the history, so that clone is whole.
    let argv: Vec<&str> = match rev {
        Some(_) => vec!["git", "clone", "--quiet", "--", url, &at],
        None => vec!["git", "clone", "--depth", "1", "--", url, &at],
    };
    let failed =
        |why: &str| Error::Library(format!("could not fetch the declaration {url}: {why}"));
    let out = run_words(runner, &argv).map_err(|e| failed(&e.to_string()))?;
    if !out.success() {
        return Err(failed(out.stderr.trim()));
    }
    if let Some(rev) = rev {
        let out = run_words(
            runner,
            &[
                "git", "-C", &at, "checkout", "--quiet", "--detach", rev, "--",
            ],
        )
        .map_err(|e| failed(&e.to_string()))?;
        if !out.success() {
            // A checkout at the wrong commit must not be read as the pin.
            let _ = std::fs::remove_dir_all(dir);
            return Err(failed(&format!(
                "it has no commit, tag or branch {rev:?}: {}",
                out.stderr.trim()
            )));
        }
    }
    Ok(())
}

fn declaration_file(path: &Path) -> PathBuf {
    if path.is_dir() {
        path.join(DECLARATION_FILE)
    } else {
        path.to_path_buf()
    }
}

/// The `*.toml` files in `dir`, sorted: `read_dir` order is unspecified, and
/// the order decides which row wins.
fn toml_files(dir: &Path) -> Result<Vec<PathBuf>> {
    let read = match std::fs::read_dir(dir) {
        Ok(read) => read,
        Err(e) if e.kind() == std::io::ErrorKind::NotFound => return Ok(Vec::new()),
        Err(e) => {
            return Err(Error::Library(format!(
                "cannot read {}: {e}",
                dir.display()
            )));
        }
    };
    let mut files: Vec<PathBuf> = read
        .flatten()
        .map(|e| e.path())
        .filter(|p| p.extension().is_some_and(|e| e == "toml"))
        .collect();
    files.sort();
    Ok(files)
}

#[cfg(test)]
mod source_tests {
    use super::*;
    use crate::runner::{Mock, Output};

    const ROW: &str = "[[manager]]\nname = \"corp\"\ninstall = [\"corp-get\", \"{package}\"]\n";

    #[test]
    fn a_url_may_name_the_commit_to_hold_the_declaration_at() {
        assert_eq!(
            Declaration::parse("https://example.com/me/machine.git#v1.2"),
            Declaration::Git {
                url: "https://example.com/me/machine.git".into(),
                rev: Some("v1.2".into())
            }
        );
        assert_eq!(
            Declaration::parse("git@example.com:me/machine.git"),
            Declaration::Git {
                url: "git@example.com:me/machine.git".into(),
                rev: None
            }
        );
        // A path is a path, whatever characters it holds.
        assert_eq!(
            Declaration::parse("/srv/decl#old/chive.toml"),
            Declaration::Path("/srv/decl#old/chive.toml".into())
        );
    }

    #[test]
    fn a_name_with_a_scheme_or_an_scp_host_is_a_git_url_and_anything_else_a_path() {
        for url in [
            "https://example.com/me/machine.git",
            "file:///srv/decl.git",
            "ssh://git@example.com/me/m",
            "git@example.com:me/machine.git",
        ] {
            assert_eq!(
                Declaration::parse(url),
                Declaration::Git {
                    url: url.into(),
                    rev: None
                },
                "{url}"
            );
        }
        for path in [
            "/srv/decl/chive.toml",
            "./decl",
            "decl/chive.toml",
            "C:/decl",
        ] {
            assert_eq!(
                Declaration::parse(path),
                Declaration::Path(path.into()),
                "{path}"
            );
        }
    }

    #[test]
    fn store_rows_then_declarations_are_applied_over_the_built_in_set() {
        let dir = tempfile::tempdir().unwrap();
        let store = Store::at(dir.path().join("store"));
        std::fs::create_dir_all(store.library_dir()).unwrap();
        std::fs::write(store.library_dir().join("mine.toml"), ROW).unwrap();
        let decl = dir.path().join("decl");
        std::fs::create_dir_all(&decl).unwrap();
        std::fs::write(
            decl.join(DECLARATION_FILE),
            "[[manager]]\nname = \"corp\"\ninstall = [\"corp-get\", \"--now\", \"{package}\"]\n",
        )
        .unwrap();

        let only_store = load(&store, &[], &Mock::default()).unwrap();
        let corp = only_store.managers().iter().find(|m| m.name == "corp");
        assert_eq!(corp.unwrap().install, ["corp-get", "{package}"]);

        let named = decl.to_string_lossy().into_owned();
        let with_decl = load(&store, std::slice::from_ref(&named), &Mock::default()).unwrap();
        let corp = with_decl.managers().iter().find(|m| m.name == "corp");
        assert_eq!(corp.unwrap().install, ["corp-get", "--now", "{package}"]);
        assert_eq!(corp.unwrap().origin, named);
    }

    #[test]
    fn a_declaration_that_cannot_be_read_stops_the_load() {
        let dir = tempfile::tempdir().unwrap();
        let store = Store::at(dir.path().join("store"));
        let missing = dir.path().join("nope.toml").to_string_lossy().into_owned();
        let err = load(&store, &[missing], &Mock::default()).unwrap_err();
        assert!(
            err.to_string().contains("cannot read the declaration"),
            "{err}"
        );
    }

    #[test]
    fn a_git_declaration_is_cloned_once_and_read_from_its_checkout() {
        let dir = tempfile::tempdir().unwrap();
        let store = Store::at(dir.path().join("store"));
        let url = "https://example.com/me/machine.git".to_string();
        let checkout = Declaration::checkout_dir(&store, &url);
        let mut mock = Mock::with_programs(&["git"]);
        mock.on_run(|argv| {
            if argv[1] == "clone" {
                let dir = PathBuf::from(argv.last().unwrap());
                std::fs::create_dir_all(dir.join(".git")).unwrap();
                std::fs::write(dir.join(DECLARATION_FILE), ROW).unwrap();
            }
            Some(Output::ok(""))
        });
        let lib = load(&store, std::slice::from_ref(&url), &mock).unwrap();
        assert!(lib.managers().iter().any(|m| m.name == "corp"));
        load(&store, std::slice::from_ref(&url), &mock).unwrap();
        assert_eq!(
            mock.recorded(),
            [format!(
                "git clone --depth 1 -- {url} {}",
                checkout.display()
            )],
            "the second load reads the checkout"
        );
        assert!(checkout.starts_with(store.declarations_dir()));
    }

    #[test]
    fn a_clone_that_fails_is_reported_and_nothing_is_loaded() {
        let dir = tempfile::tempdir().unwrap();
        let store = Store::at(dir.path().join("store"));
        let mut mock = Mock::with_programs(&["git"]);
        mock.on_run(|_| Some(Output::failed(128, "fatal: repository not found")));
        let err = load(&store, &["https://example.com/x.git".into()], &mock).unwrap_err();
        assert!(err.to_string().contains("repository not found"), "{err}");
    }
}
