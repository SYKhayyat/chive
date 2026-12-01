//! The scanner: walk the tree and decide which backup state every file is in.
//!
//! For one path, in order, the first that applies decides:
//!
//! 1. behind a directory that is not looked inside — not cataloged at all;
//! 2. the owner's newest mark, on the path or on the nearest folder above
//!    it, if it pins a state;
//! 3. one of the owner's rules;
//! 4. a recipe: a `[[backup]]` row from a declaration, for the path or for
//!    the nearest folder above it, then whatever the library's recipes
//!    propose — the other way round where the owner's mark says `guess-first`;
//! 5. provably dead — `not-needed`;
//! 6. otherwise a hole, recorded with why each recipe declined.

use std::cell::RefCell;
use std::collections::{BTreeMap, BTreeSet, HashSet};
use std::path::{Path, PathBuf};

use walkdir::WalkDir;

use crate::catalog::{Skipped, escape_reason};
use crate::config::Config;
use crate::error::Result;
use crate::library::Library;
use crate::mark::{Governing, Mark, MarkKind, MarkLog};
use crate::model::{Category, DecidedBy, Decision, FileEntry, Seen, State, classify};
use crate::probe::{Asked, Ladder, dead};
use crate::rules::{self, Rules, Says};

pub struct Scanner<'a> {
    library: &'a Library,
    ladder: Ladder<'a>,
    config: &'a Config,
    rules: Rules,
    /// Directory basenames to skip, beyond the config's.
    extra_ignore: &'a [String],
    /// Absolute directories never cataloged whatever the ignore list says,
    /// matched on the resolved path: the thing to exclude is *that* directory,
    /// not every directory sharing its name.
    skip_dirs: &'a [PathBuf],
    /// Paths the catalog had a recipe for when this scan began.
    owed: HashSet<String>,
}

/// Everything one walk found, including what it could not account for.
#[derive(Debug, Default)]
pub struct Scanned {
    pub files: Vec<FileEntry>,
    /// What was met and could not be put in a state, and why.
    pub skipped: Vec<Skipped>,
    /// Directories not entered because of their name: the name, then where.
    pub ignored: BTreeMap<String, Vec<String>>,
    /// Backed-up paths the last scan saw that are not here any more.
    pub missing: Vec<String>,
}

/// What a scan is given besides the tree.
pub struct Request<'r> {
    pub marks: &'r MarkLog,
    /// What the last scan recorded. A backed-up file that has since vanished
    /// is exactly what the archive is for, so it is carried forward from here
    /// instead of being forgotten.
    pub previous: &'r [FileEntry],
    /// Drop backed-up files that are gone instead of carrying them forward.
    pub forget_missing: bool,
    /// Walk only this directory (a catalog path) rather than the whole root.
    pub under: Option<&'r str>,
}

impl<'a> Scanner<'a> {
    pub fn new(
        library: &'a Library,
        ladder: Ladder<'a>,
        config: &'a Config,
        rules: Rules,
        extra_ignore: &'a [String],
        skip_dirs: &'a [PathBuf],
    ) -> Self {
        Scanner {
            library,
            ladder,
            config,
            rules,
            extra_ignore,
            skip_dirs,
            owed: HashSet::new(),
        }
    }

    /// Tell the scanner what the catalog already knows how to rebuild. A link
    /// whose target has gone missing is not dead while the archive still owes
    /// that target: restoring it brings the link back to life.
    pub fn knowing(mut self, previous: &[FileEntry]) -> Self {
        self.owed = previous
            .iter()
            .filter(|e| e.recipe().is_some())
            .map(|e| e.path.clone())
            .collect();
        self
    }

    /// One entry per file under `root`, plus one for every path the owner has
    /// spoken for — by mark or by declaration — that the walk did not reach,
    /// plus every backed-up file that was here last time and is not now.
    pub fn scan(&self, root: &Path, request: &Request) -> Result<Scanned> {
        let governing = request.marks.governing();
        let within = |path: &str| match request.under {
            Some(dir) => path
                .strip_prefix(dir)
                .is_some_and(|rest| rest.starts_with('/')),
            None => true,
        };
        let mut walk = Walk {
            scanner: self,
            root,
            governing: &governing,
            out: Scanned::default(),
            walked: HashSet::new(),
            entered: HashSet::new(),
        };
        match request.under {
            None => walk.from(root)?,
            Some(dir) if self.hidden_by(dir, Is::Directory, &governing).is_none() => {
                walk.from(&root.join(dir))?
            }
            Some(_) => {}
        }
        // Sorted, so a folder the owner named is walked before anything named
        // inside it is asked for.
        let spoken_for: BTreeSet<&str> = governing
            .paths()
            .chain(self.library.bindings().keys().map(String::as_str))
            .collect();
        for path in spoken_for {
            if walk.walked.contains(path) || walk.entered.contains(path) || !within(path) {
                continue;
            }
            let abs = root.join(path);
            if self.named(path, &governing) && is_directory(&abs) {
                if !self.skip_dirs.iter().any(|d| abs.starts_with(d)) {
                    walk.from(&abs)?;
                }
                continue;
            }
            let missing = Missing::from_forgetting(request.forget_missing);
            if let Some(e) = self.decide_unwalked(root, path, &governing, missing)? {
                walk.out.files.push(e);
            }
            walk.walked.insert(path.to_string());
        }
        let Walk {
            mut out, walked, ..
        } = walk;
        for old in request.previous {
            if request.forget_missing || walked.contains(&old.path) || !within(&old.path) {
                continue;
            }
            if let Some(e) = self.still_owed(root, old, governing.of(&old.path)) {
                out.missing.push(e.path.clone());
                out.files.push(e);
            }
        }
        out.files.sort_by(|a, b| a.path.cmp(&b.path));
        out.missing.sort();
        Ok(out)
    }

    fn listed(&self, name: &str) -> bool {
        self.config.is_ignored(name) || self.extra_ignore.iter().any(|i| i == name)
    }

    fn named(&self, rel: &str, governing: &Governing<'_>) -> bool {
        named(rel, governing, self.library)
    }

    fn hidden_by<'p>(&self, rel: &'p str, is: Is, governing: &Governing<'_>) -> Option<&'p str> {
        hidden_by(
            rel,
            is,
            |name| self.listed(name),
            |path| self.named(path, governing),
        )
    }

    /// A backed-up file the last scan saw and this one did not: the entry to
    /// keep for it, or `None` when nothing would bring it back any more.
    fn still_owed(&self, root: &Path, old: &FileEntry, mark: Option<&Mark>) -> Option<FileEntry> {
        let was = old.recipe()?;
        let abs = root.join(&old.path);
        if std::fs::symlink_metadata(&abs).is_ok() {
            // Something is there; the walk just did not catalog it (it sits
            // in a directory that is now ignored).
            return None;
        }
        let owed = |call, decided_by, declaration| {
            let decision = Decision::BackedUp(call);
            FileEntry {
                path: old.path.clone(),
                category: self.category_of(&old.path, &decision),
                decision,
                decided_by,
                declaration,
                seen: Seen {
                    present: false,
                    ..old.seen.clone()
                },
            }
        };
        // A path with a mark of its own was decided before this was asked, so
        // a mark that pins a state here is a folder's. Its recipe is the
        // file's recipe; any other state the owner gave the folder owes
        // nothing.
        if let Some(folder) = mark.filter(|m| m.mark.pins().is_some()) {
            let call = folder
                .call()
                .filter(|_| may_hold_files(root, &folder.path))?;
            return Some(owed(call, DecidedBy::Owner, None));
        }
        let declared = self
            .library
            .binding_for(&old.path)
            .filter(|(folder, _)| may_hold_files(root, folder))
            .map(|(_, b)| (b.call.clone(), DecidedBy::Declaration, Some(b.from.clone())));
        // Evidence that survives the file decides: a package manager's
        // records, a pushed branch. Where the recipe that claimed it can no
        // longer be asked — a link, a repository deleted whole — what it said
        // last time stands.
        let guessed = || {
            let asked = self.ladder.ask_absent(&abs);
            let stands = asked.could_not_say.contains(&was.recipe);
            asked
                .claim
                .or_else(|| stands.then(|| was.clone()))
                .map(|call| (call, DecidedBy::Chive, None))
        };
        let (call, decided_by, declaration) =
            match mark.is_some_and(|m| m.mark == MarkKind::GuessFirst) {
                true => guessed().or(declared),
                false => declared.or_else(guessed),
            }?;
        Some(owed(call, decided_by, declaration))
    }

    /// What a path the walk does not reach is: one that is not on this
    /// machine, or sits where the walk does not go. `None` unless the owner
    /// spoke for the path by name, with a mark of its own or a `[[backup]]`
    /// row: a folder's mark and a rule are about the files that are there.
    pub fn entry_for_unwalked(
        &self,
        root: &Path,
        rel: &str,
        governing: &Governing<'_>,
    ) -> Result<Option<FileEntry>> {
        self.decide_unwalked(root, rel, governing, Missing::Kept)
    }

    fn decide_unwalked(
        &self,
        root: &Path,
        rel: &str,
        governing: &Governing<'_>,
        missing: Missing,
    ) -> Result<Option<FileEntry>> {
        if !governing.names(rel) && !self.library.bindings().contains_key(rel) {
            return Ok(None);
        }
        if self.hidden_by(rel, Is::NotADirectory, governing).is_some() {
            return Ok(None);
        }
        self.decide(root, rel, governing.of(rel), missing)
    }

    /// Whether the catalog owes a file below `rel`: what makes a path that is
    /// not on this machine a folder rather than a file.
    fn owes_a_file_below(&self, rel: &str) -> bool {
        self.owed.iter().any(|owed| {
            owed.strip_prefix(rel)
                .is_some_and(|rest| rest.starts_with('/'))
        })
    }

    /// What one path is, right now. `None` when it is not on this machine and
    /// nobody has spoken for it, or when a scan would not look at it: there
    /// is nothing to record.
    ///
    /// The single owner of this question. A scan and every verb go through
    /// here, so a rescan can never disagree with what a verb just wrote.
    pub fn entry_for(
        &self,
        root: &Path,
        rel: &str,
        governing: &Governing<'_>,
    ) -> Result<Option<FileEntry>> {
        if self.hidden_by(rel, Is::NotADirectory, governing).is_some() {
            return Ok(None);
        }
        self.decide(root, rel, governing.of(rel), Missing::Kept)
    }

    /// `mark` is the mark that governs the path: its own, or a folder's.
    fn decide(
        &self,
        root: &Path,
        rel: &str,
        mark: Option<&Mark>,
        missing: Missing,
    ) -> Result<Option<FileEntry>> {
        let abs = root.join(rel);
        let meta = std::fs::symlink_metadata(&abs).ok();
        let seen = see(meta.as_ref());
        let entry = |decision: Decision, decided_by: DecidedBy| FileEntry {
            path: rel.to_string(),
            category: self.category_of(rel, &decision),
            decision,
            decided_by,
            declaration: None,
            seen: seen.clone(),
        };

        // A directory is where files are, not a file: what the owner said
        // about it is recorded on each file inside. One that is gone is still
        // one while the catalog owes the files that were in it.
        let was_a_folder = || missing == Missing::Kept && self.owes_a_file_below(rel);
        match &meta {
            Some(meta) if meta.is_dir() => return Ok(None),
            None if was_a_folder() => return Ok(None),
            _ => {}
        }

        if let Some((mark, state)) = mark.and_then(|m| Some((m, m.mark.pins()?))) {
            let decision = match (state, mark.call()) {
                (State::BackedUp, Some(call)) => Decision::BackedUp(call),
                (State::NotNeeded, _) if mark.removable => Decision::removable(),
                (State::NotNeeded, _) => Decision::kept(),
                _ => Decision::hole(),
            };
            return Ok(Some(entry(decision, DecidedBy::Owner)));
        }

        let asked = if seen.present {
            self.ladder.ask(&abs)
        } else {
            Asked::default()
        };

        let facts = rules::facts_for(&abs, rel, seen.size, &asked);
        if let Some((says, _rule)) = self.rules.evaluate(&facts)? {
            let decision = match says {
                Says::NeedsBackup => Decision::hole(),
                Says::NotNeeded => Decision::kept(),
                Says::Removable => Decision::removable(),
            };
            return Ok(Some(entry(decision, DecidedBy::Rule)));
        }

        let declared = self
            .library
            .binding_for(rel)
            .map(|(_, b)| (b.call.clone(), DecidedBy::Declaration, Some(b.from.clone())));
        let guessed = asked.claim.clone().map(|c| (c, DecidedBy::Chive, None));
        let guess_first = mark.is_some_and(|m| m.mark == MarkKind::GuessFirst);
        let recipe = if guess_first {
            guessed.or(declared)
        } else {
            declared.or(guessed)
        };
        if let Some((call, decided_by, declaration)) = recipe {
            let mut e = entry(Decision::BackedUp(call), decided_by);
            e.declaration = declaration;
            return Ok(Some(e));
        }

        if !seen.present {
            return Ok(None);
        }
        if dead::is_dangling_link(&abs) {
            if let Some(call) = self.link_to_something_owed(root, &abs) {
                return Ok(Some(entry(Decision::BackedUp(call), DecidedBy::Chive)));
            }
            let dead = Decision::NotNeeded {
                removable: true,
                dead_link_to: std::fs::read_link(&abs).ok().map(|target| {
                    let home = crate::catalog::home_dir().map(|h| crate::catalog::real_path(&h));
                    crate::probe::symlink::portable_target(&target, root, home.as_deref())
                }),
            };
            return Ok(Some(entry(dead, DecidedBy::Chive)));
        }
        Ok(Some(entry(
            Decision::NeedsBackup {
                declined: asked.declined,
            },
            DecidedBy::Chive,
        )))
    }
}

impl Scanner<'_> {
    /// What a file is: what its name says and, where the name is silent, what
    /// the recipe that backs it up says. Never what is in the file, which a
    /// path that is not on this machine does not have.
    fn category_of(&self, rel: &str, decision: &Decision) -> Option<Category> {
        classify(rel).or_else(|| match decision {
            Decision::BackedUp(call) => self.library.recipe(&call.recipe)?.category,
            _ => None,
        })
    }

    /// The recipe for a dangling link that points at a file the catalog can
    /// rebuild. Such a link cannot be proved dead: its target was lost, and
    /// losing things is what the archive is for.
    fn link_to_something_owed(&self, root: &Path, link: &Path) -> Option<crate::model::RecipeCall> {
        let target = std::fs::read_link(link).ok()?;
        let pointed_at = match target.is_absolute() {
            true => target.clone(),
            false => link.parent()?.join(&target),
        };
        let pointed_at = crate::catalog::normalize_lexical(&pointed_at);
        let rel = catalog_path(
            root,
            pointed_at.strip_prefix(root).ok().map(|_| &pointed_at)?,
        )
        .ok()?;
        if !self.owed.contains(&rel) {
            return None;
        }
        let recipe = self.ladder.recipe_for_links()?;
        let home = crate::catalog::home_dir().map(|h| crate::catalog::real_path(&h));
        let spelled = crate::probe::symlink::portable_target(&target, root, home.as_deref());
        Some(crate::model::RecipeCall::new(recipe, [("target", spelled)]))
    }
}

/// One walk of the tree: from the directory scanned, and then from each
/// directory the owner named that the walk before it did not enter.
struct Walk<'w, 'a> {
    scanner: &'w Scanner<'a>,
    root: &'w Path,
    governing: &'w Governing<'w>,
    out: Scanned,
    /// Every path decided so far.
    walked: HashSet<String>,
    /// Every directory looked inside so far.
    entered: HashSet<String>,
}

impl Walk<'_, '_> {
    /// Decide every file below `start`. `start` itself is looked inside
    /// whatever it is called: the owner named it, by scanning it, marking it
    /// or declaring it. The ignore list is about what is found inside.
    fn from(&mut self, start: &Path) -> Result<()> {
        let (scanner, root, governing) = (self.scanner, self.root, self.governing);
        let ignored = RefCell::new(Vec::<(String, String)>::new());
        let walker = WalkDir::new(start)
            .follow_links(false)
            .into_iter()
            .filter_entry(|e| {
                if e.depth() == 0 || !e.file_type().is_dir() {
                    return true;
                }
                if scanner.skip_dirs.iter().any(|d| e.path().starts_with(d)) {
                    return false;
                }
                let name = e.file_name().to_string_lossy();
                let named =
                    || catalog_path(root, e.path()).is_ok_and(|rel| scanner.named(&rel, governing));
                if scanner.listed(&name) && !named() {
                    ignored
                        .borrow_mut()
                        .push((name.into_owned(), shown(root, e.path())));
                    return false;
                }
                true
            });
        for item in walker {
            let entry = match item {
                Ok(entry) => entry,
                Err(e) => {
                    self.out.skipped.push(Skipped {
                        path: e.path().map(|p| shown(root, p)).unwrap_or_default(),
                        why: match e.io_error() {
                            Some(io) => format!("could not be read: {io}"),
                            None => format!("could not be read: {e}"),
                        },
                    });
                    continue;
                }
            };
            if entry.file_type().is_dir() {
                if let Ok(rel) = catalog_path(root, entry.path()) {
                    self.entered.insert(rel);
                }
                continue;
            }
            if !entry.file_type().is_file() && !entry.file_type().is_symlink() {
                continue;
            }
            let rel = match catalog_path(root, entry.path()) {
                Ok(rel) => rel,
                Err(why) => {
                    self.out.skipped.push(Skipped {
                        path: shown(root, entry.path()),
                        why,
                    });
                    continue;
                }
            };
            let mark = governing.of(&rel);
            if let Some(e) = scanner.decide(root, &rel, mark, Missing::Kept)? {
                self.out.files.push(e);
            }
            self.walked.insert(rel);
        }
        for (name, place) in ignored.into_inner() {
            self.out.ignored.entry(name).or_default().push(place);
        }
        Ok(())
    }
}

/// Whether a path is asked about as a directory or as what may be in one.
#[derive(Clone, Copy, PartialEq, Eq)]
pub enum Is {
    Directory,
    NotADirectory,
}

/// Whether the owner named `rel` itself: a mark on it that stands, or a
/// `[[backup]]` row.
pub fn named(rel: &str, governing: &Governing<'_>, library: &Library) -> bool {
    governing.stands_on(rel) || library.bindings().contains_key(rel)
}

/// The directory that keeps `rel` out of a scan's sight, if one does: the
/// nearest one at or above it whose name is `listed`, unless the owner
/// `named` that directory or something between it and `rel`.
pub fn hidden_by(
    rel: &str,
    is: Is,
    listed: impl Fn(&str) -> bool,
    named: impl Fn(&str) -> bool,
) -> Option<&str> {
    let mut at = rel;
    let mut is = is;
    loop {
        if named(at) {
            return None;
        }
        let (above, name) = match at.rsplit_once('/') {
            Some((above, name)) => (Some(above), name),
            None => (None, at),
        };
        if is == Is::Directory && listed(name) {
            return Some(at);
        }
        at = above?;
        is = Is::Directory;
    }
}

fn is_directory(path: &Path) -> bool {
    std::fs::symlink_metadata(path).is_ok_and(|m| m.is_dir())
}

/// What a scan does with the backed-up files that are gone.
#[derive(Clone, Copy, PartialEq, Eq)]
enum Missing {
    Kept,
    Forgotten,
}

impl Missing {
    fn from_forgetting(forget_missing: bool) -> Self {
        match forget_missing {
            true => Missing::Forgotten,
            false => Missing::Kept,
        }
    }
}

/// Whether files can be below `folder`: it is a directory, or it is gone. A
/// file that has taken a folder's place holds nothing.
fn may_hold_files(root: &Path, folder: &str) -> bool {
    std::fs::symlink_metadata(root.join(folder)).map_or(true, |m| m.is_dir())
}

fn see(meta: Option<&std::fs::Metadata>) -> Seen {
    match meta {
        Some(meta) => Seen {
            present: true,
            size: meta.len() as i64,
            modified: meta.modified().ok().map(|t| {
                let dt: chrono::DateTime<chrono::Utc> = t.into();
                dt.format("%Y-%m-%dT%H:%M:%SZ").to_string()
            }),
        },
        None => Seen::default(),
    }
}

/// A path as a person reads it: relative to the root, whatever it holds.
fn shown(root: &Path, path: &Path) -> String {
    path.strip_prefix(root)
        .unwrap_or(path)
        .to_string_lossy()
        .into_owned()
}

/// A file's catalog path — relative to `root`, `/`-separated — or why it
/// cannot have one.
fn catalog_path(root: &Path, path: &Path) -> std::result::Result<String, String> {
    let rel = path.strip_prefix(root).unwrap_or(path);
    let Some(text) = rel.to_str() else {
        return Err("its name is not valid UTF-8, and a catalog is text".into());
    };
    // Only where a backslash is the separator. On Unix it is a character in a
    // name, and rewriting it would record a path that is some other file's.
    let text = if cfg!(windows) {
        text.replace('\\', "/")
    } else {
        text.to_string()
    };
    match escape_reason(&text) {
        Some(why) => Err(format!(
            "its name cannot be written as a catalog path: {why}"
        )),
        None => Ok(text),
    }
}

#[cfg(test)]
mod scan_tests {
    use super::*;
    use crate::library::Os;
    use crate::model::RecipeCall;
    use crate::rules::Rule;
    use crate::runner::{Mock, Output};

    struct Fixture {
        dir: tempfile::TempDir,
        root: PathBuf,
        library: Library,
        config: Config,
        rules: Vec<Rule>,
        runner: Mock,
    }

    impl Fixture {
        fn new() -> Fixture {
            let dir = tempfile::tempdir().unwrap();
            let root = dir.path().canonicalize().unwrap();
            Fixture {
                dir,
                root,
                library: Library::builtin().unwrap(),
                config: Config::default(),
                rules: Vec::new(),
                runner: Mock::default(),
            }
        }

        fn put(&self, rel: &str, body: &str) {
            let p = self.root.join(rel);
            std::fs::create_dir_all(p.parent().unwrap()).unwrap();
            std::fs::write(p, body).unwrap();
        }

        fn declare(&mut self, text: &str) {
            self.library.merge(text, "decl.toml").unwrap();
            self.library.check().unwrap();
        }

        fn rule(&mut self, script: &str) {
            self.rules.push(Rule {
                name: String::new(),
                script: script.into(),
            });
        }

        fn scan(&self, marks: &MarkLog) -> Vec<FileEntry> {
            let ladder = Ladder::new(
                &self.library,
                &self.runner,
                &self.root,
                Some(&self.root),
                Os::Linux,
            )
            .unwrap();
            let _keep = &self.dir;
            Scanner::new(
                &self.library,
                ladder,
                &self.config,
                Rules::compile(&self.rules).unwrap(),
                &[],
                &[],
            )
            .scan(&self.root, &whole_tree(marks))
            .unwrap()
            .files
        }
    }

    fn whole_tree(marks: &MarkLog) -> Request<'_> {
        Request {
            marks,
            previous: &[],
            forget_missing: false,
            under: None,
        }
    }

    fn find<'a>(entries: &'a [FileEntry], path: &str) -> &'a FileEntry {
        entries
            .iter()
            .find(|e| e.path == path)
            .unwrap_or_else(|| panic!("no entry for {path}"))
    }

    fn log(marks: Vec<Mark>) -> MarkLog {
        let mut log = MarkLog::default();
        for m in marks {
            log.append(m);
        }
        log
    }

    fn command(c: &str) -> RecipeCall {
        RecipeCall::new("run-command", [("command", c)])
    }

    const FROM_DOTFILES: &str = r#"
[[recipe]]
name = "from-dotfiles"
args = ["src"]
[[recipe.variant]]
needs = ["cp"]
steps = [{ run = ["cp", "{home}/dotfiles/{src}", "{dest}"] }]

[[backup]]
path = "conf/zshrc"
recipe = "from-dotfiles"
args = { src = "zshrc" }
"#;

    #[test]
    fn a_file_nothing_explains_is_a_hole_that_says_which_recipes_declined() {
        let fx = Fixture::new();
        fx.put("Documents/thesis.pdf", "x");
        let entries = fx.scan(&MarkLog::default());
        let e = find(&entries, "Documents/thesis.pdf");
        assert_eq!(e.state(), State::NeedsBackup);
        assert_eq!(e.decided_by, DecidedBy::Chive);
        let declined = e.declined().unwrap();
        assert_eq!(declined.len(), 3, "{declined:?}");
        assert_eq!(declined["relink"], "not a symbolic link");
        assert_eq!(declined["checkout-repo"], "not inside a git work tree");
    }

    #[test]
    fn ignored_directories_are_not_cataloged() {
        let fx = Fixture::new();
        fx.put("node_modules/pkg/index.js", "x");
        fx.put("src/main.rs", "x");
        let entries = fx.scan(&MarkLog::default());
        assert_eq!(entries.len(), 1);
        assert_eq!(entries[0].path, "src/main.rs");
    }

    #[test]
    fn a_listed_name_hides_what_is_below_it_down_to_what_the_owner_named() {
        fn hides<'p>(rel: &'p str, is: Is, named: &[&str]) -> Option<&'p str> {
            let listed = |name: &str| ["build", "node_modules"].contains(&name);
            hidden_by(rel, is, listed, |path| named.contains(&path))
        }
        let file = Is::NotADirectory;
        assert_eq!(hides("docs/build/a.pdf", file, &[]), Some("docs/build"));
        assert_eq!(hides("docs/build", Is::Directory, &[]), Some("docs/build"));
        assert_eq!(hides("docs/build", file, &[]), None);
        assert_eq!(hides("docs/build/a.pdf", file, &["docs/build"]), None);
        assert_eq!(hides("docs/build/a.pdf", file, &["docs/build/a.pdf"]), None);
        assert_eq!(
            hides("docs/build/fig/a.svg", file, &["docs/build/fig"]),
            None
        );
        assert_eq!(
            hides("docs/build/a.pdf", file, &["docs"]),
            Some("docs/build")
        );
        assert_eq!(
            hides("build/node_modules/p/i.js", file, &["build"]),
            Some("build/node_modules")
        );
        assert_eq!(
            hides("build/node_modules/p/i.js", file, &["build/node_modules"]),
            None
        );
    }

    #[test]
    fn the_owners_mark_pins_each_of_the_three_states() {
        let fx = Fixture::new();
        for f in ["a", "b", "c"] {
            fx.put(f, "x");
        }
        let entries = fx.scan(&log(vec![
            Mark::backed_up("a", command("cp ~/x '{dest}'")),
            Mark::plain("b", MarkKind::NeedsBackup),
            Mark::plain("c", MarkKind::NotNeeded),
        ]));
        let a = find(&entries, "a");
        assert_eq!(a.recipe().unwrap().recipe, "run-command");
        assert_eq!(a.decided_by, DecidedBy::Owner);
        let b = find(&entries, "b");
        assert_eq!(b.state(), State::NeedsBackup);
        assert_eq!(b.decided_by, DecidedBy::Owner);
        assert!(b.declined().unwrap().is_empty(), "no recipe was consulted");
        assert_eq!(find(&entries, "c").state(), State::NotNeeded);
    }

    #[test]
    fn the_newest_mark_governs_and_unmarking_hands_the_path_back() {
        let fx = Fixture::new();
        fx.put("a", "x");
        let entries = fx.scan(&log(vec![
            Mark::plain("a", MarkKind::NotNeeded),
            Mark::backed_up("a", command("true")),
        ]));
        assert_eq!(find(&entries, "a").state(), State::BackedUp);
        let entries = fx.scan(&log(vec![
            Mark::backed_up("a", command("true")),
            Mark::plain("a", MarkKind::Unmarked),
        ]));
        let a = find(&entries, "a");
        assert_eq!(a.state(), State::NeedsBackup);
        assert_eq!(a.decided_by, DecidedBy::Chive);
    }

    #[test]
    fn a_path_the_owner_spoke_for_is_recorded_even_when_it_is_not_here() {
        let mut fx = Fixture::new();
        fx.declare(FROM_DOTFILES);
        let entries = fx.scan(&log(vec![
            Mark::backed_up("future/file", command("echo hi > '{dest}'")),
            Mark::plain("gone/junk", MarkKind::NotNeeded),
            Mark::plain("nowhere", MarkKind::Unmarked),
        ]));
        let future = find(&entries, "future/file");
        assert_eq!(future.state(), State::BackedUp);
        assert!(!future.seen.present);
        assert!(!find(&entries, "gone/junk").seen.present);
        let declared = find(&entries, "conf/zshrc");
        assert_eq!(declared.decided_by, DecidedBy::Declaration);
        assert!(!declared.seen.present);
        assert!(
            entries.iter().all(|e| e.path != "nowhere"),
            "an absent path nobody speaks for is not an entry"
        );
    }

    #[test]
    #[cfg(unix)]
    fn a_declared_recipe_beats_a_guessed_one_unless_the_owner_inverts_that_path() {
        let mut fx = Fixture::new();
        fx.declare(FROM_DOTFILES);
        fx.put("dotfiles/zshrc", "x");
        std::fs::create_dir_all(fx.root.join("conf")).unwrap();
        std::os::unix::fs::symlink(fx.root.join("dotfiles/zshrc"), fx.root.join("conf/zshrc"))
            .unwrap();

        let entries = fx.scan(&MarkLog::default());
        let e = find(&entries, "conf/zshrc");
        assert_eq!(e.recipe().unwrap().recipe, "from-dotfiles");
        assert_eq!(e.decided_by, DecidedBy::Declaration);

        let entries = fx.scan(&log(vec![Mark::plain("conf/zshrc", MarkKind::GuessFirst)]));
        let e = find(&entries, "conf/zshrc");
        assert_eq!(e.recipe().unwrap().recipe, "relink");
        assert_eq!(e.decided_by, DecidedBy::Chive);
    }

    #[test]
    fn guess_first_still_falls_back_to_the_declaration_when_nothing_is_guessed() {
        let mut fx = Fixture::new();
        fx.declare(FROM_DOTFILES);
        fx.put("conf/zshrc", "x");
        let entries = fx.scan(&log(vec![Mark::plain("conf/zshrc", MarkKind::GuessFirst)]));
        assert_eq!(
            find(&entries, "conf/zshrc").decided_by,
            DecidedBy::Declaration
        );
    }

    #[test]
    fn a_rule_decides_before_any_recipe_and_is_recorded_as_the_rules() {
        let mut fx = Fixture::new();
        fx.declare(FROM_DOTFILES);
        fx.rule(r#"if path.ends_with(".apk") { "not-needed" } else { () }"#);
        fx.rule(r#"if path == "conf/zshrc" { "needs-backup" } else { () }"#);
        fx.rule(r#"if path == "junk.iso" { "removable" } else { () }"#);
        for f in ["app.apk", "conf/zshrc", "junk.iso", "plain"] {
            fx.put(f, "x");
        }
        let entries = fx.scan(&MarkLog::default());
        let apk = find(&entries, "app.apk");
        assert_eq!(apk.state(), State::NotNeeded);
        assert_eq!(apk.decided_by, DecidedBy::Rule);
        let zshrc = find(&entries, "conf/zshrc");
        assert_eq!(zshrc.state(), State::NeedsBackup);
        assert_eq!(zshrc.decided_by, DecidedBy::Rule);
        assert!(
            !apk.decision.is_removable(),
            "not needed is not the same as deletable"
        );
        let junk = find(&entries, "junk.iso");
        assert_eq!(junk.state(), State::NotNeeded);
        assert!(junk.decision.is_removable());
        assert_eq!(find(&entries, "plain").decided_by, DecidedBy::Chive);
    }

    #[test]
    fn the_owners_mark_beats_a_rule() {
        let mut fx = Fixture::new();
        fx.rule(r#""not-needed""#);
        fx.put("keep.me", "x");
        let entries = fx.scan(&log(vec![Mark::plain("keep.me", MarkKind::NeedsBackup)]));
        let e = find(&entries, "keep.me");
        assert_eq!(e.state(), State::NeedsBackup);
        assert_eq!(e.decided_by, DecidedBy::Owner);
    }

    #[test]
    #[cfg(unix)]
    fn only_a_link_to_nothing_is_not_needed_without_anyone_saying_so() {
        let fx = Fixture::new();
        fx.put("real", "x");
        fx.put("junk.tmp", "x");
        fx.put("backup~", "x");
        std::os::unix::fs::symlink(fx.root.join("real"), fx.root.join("live")).unwrap();
        std::os::unix::fs::symlink(fx.root.join("gone"), fx.root.join("dead")).unwrap();
        let entries = fx.scan(&MarkLog::default());
        let dead = find(&entries, "dead");
        assert_eq!(dead.state(), State::NotNeeded);
        assert_eq!(dead.decided_by, DecidedBy::Chive);
        let live = find(&entries, "live");
        assert_eq!(live.recipe().unwrap().recipe, "relink");
        assert_eq!(live.recipe().unwrap().args["target"], "{root}/real");
        for looks_like_junk in ["junk.tmp", "backup~"] {
            assert_eq!(
                find(&entries, looks_like_junk).state(),
                State::NeedsBackup,
                "a name is not proof"
            );
        }
    }

    /// A package manager whose files live under the scanned tree, so the scan
    /// can be asked about them on any host.
    const PM: &str = r#"
[[manager]]
name = "pm"
kind = "system"
probe = ["pm-owner", "{abs}"]
name_match = '^(\S+)$'
territory = ["{home}/usr", "{home}/etc"]
install = ["pm-install", "{package}"]
"#;

    #[test]
    fn a_package_claim_wins_over_git_and_fills_in_the_category() {
        let mut fx = Fixture::new();
        fx.declare(PM);
        fx.runner = Mock::with_programs(&["pm-owner", "git"]);
        fx.runner.on_run(|argv| {
            Some(match argv[0].as_str() {
                "pm-owner" if argv[1].ends_with("usr/bin/jq") => Output::ok("jq\n"),
                "pm-owner" if argv[1].ends_with("etc/jq.conf") => Output::ok("jq\n"),
                "git" if argv.iter().any(|a| a == "--others" || a == "diff") => Output::ok(""),
                "git" if argv.iter().any(|a| a == "ls-files" || a == "ls-tree") => {
                    Output::ok("usr/bin/jq\0etc/jq.conf\0usr/tracked")
                }
                "git" if argv.iter().any(|a| a == "get-url") => Output::ok("https://x/r.git\n"),
                "git" if argv.iter().any(|a| a == "remote") => Output::ok("origin\n"),
                "git" if argv.iter().any(|a| a == "rev-parse") => Output::ok("origin/main\n"),
                _ => Output::failed(1, ""),
            })
        });
        std::fs::create_dir_all(fx.root.join(".git")).unwrap();
        for f in ["usr/bin/jq", "etc/jq.conf", "usr/tracked"] {
            fx.put(f, "x");
        }
        let entries = fx.scan(&MarkLog::default());

        let jq = find(&entries, "usr/bin/jq");
        assert_eq!(jq.recipe().unwrap().recipe, "install-package");
        assert_eq!(jq.recipe().unwrap().args["package"], "jq");
        assert_eq!(jq.recipe().unwrap().args["manager"], "pm");
        assert_eq!(
            jq.category,
            Some(crate::model::Category::Program),
            "the recipe says what an extensionless file is"
        );
        let conf = find(&entries, "etc/jq.conf");
        assert_eq!(
            conf.recipe().unwrap().recipe,
            "install-package",
            "a config file a package owns is rebuilt by installing the package"
        );
        assert_eq!(
            conf.category,
            Some(crate::model::Category::Config),
            "the extension still says what a config file is"
        );
        let tracked = find(&entries, "usr/tracked");
        assert_eq!(tracked.recipe().unwrap().recipe, "checkout-repo");
        assert_eq!(tracked.recipe().unwrap().args["repo"], ".");
    }

    #[test]
    fn a_rule_sees_the_owning_package() {
        let mut fx = Fixture::new();
        fx.declare(PM);
        fx.runner = Mock::with_programs(&["pm-owner"]);
        fx.runner
            .on_run(|argv| (argv[0] == "pm-owner").then(|| Output::ok("games\n")));
        fx.rule(r#"if package_name == "games" { "not-needed" } else { () }"#);
        fx.put("usr/bin/x", "x");
        fx.put("other", "x");
        let entries = fx.scan(&MarkLog::default());
        assert_eq!(find(&entries, "usr/bin/x").state(), State::NotNeeded);
        assert_eq!(find(&entries, "other").state(), State::NeedsBackup);
    }

    #[test]
    fn a_skipped_directory_is_matched_by_path_not_by_name() {
        let fx = Fixture::new();
        fx.put("store/catalog.toml", "x");
        fx.put("work/store/notes.md", "x");
        let ladder = Ladder::new(&fx.library, &fx.runner, &fx.root, None, Os::Linux).unwrap();
        let skip = [fx.root.join("store")];
        let entries = Scanner::new(
            &fx.library,
            ladder,
            &fx.config,
            Rules::compile(&[]).unwrap(),
            &[],
            &skip,
        )
        .scan(&fx.root, &whole_tree(&MarkLog::default()))
        .unwrap()
        .files;
        let paths: Vec<_> = entries.iter().map(|e| e.path.as_str()).collect();
        assert_eq!(paths, ["work/store/notes.md"]);
    }
}
