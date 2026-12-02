pub mod toml;

use std::path::{Component, Path};

use crate::config::RootScope;
use crate::error::{Error, Result};
use crate::mark::{self, Mark, MarkLog};
use crate::model::FileEntry;

/// Why `path` cannot be joined onto a root without leaving it, or `None`.
///
/// A path is relative, `/`-separated, and names nothing outside the directory
/// it is joined to: no `..`, no `.` segments, no empty segments, no absolute
/// form, no drive prefix, no NUL. A backslash is allowed as a character, and
/// read as a separator too when the segments are checked.
pub fn escape_reason(path: &str) -> Option<&'static str> {
    if path.is_empty() {
        return Some("paths are non-empty");
    }
    if path.contains('\0') {
        return Some("paths never contain NUL");
    }
    // A backslash is an ordinary character in a Unix file name and a
    // separator on Windows. The catalog travels between the two, so a path is
    // held to the rule under both readings: whichever machine joins it, no
    // segment climbs.
    for seg in path.split(['/', '\\']) {
        match seg {
            "" => return Some("segments are non-empty (no `//`, no `\\\\`)"),
            "." => return Some("no `.` segments"),
            ".." => return Some("`..` cannot be joined safely"),
            _ => {}
        }
    }
    let first = path.split(['/', '\\']).next().unwrap_or("");
    let bytes = first.as_bytes();
    if bytes.len() == 2 && bytes[1] == b':' && bytes[0].is_ascii_alphabetic() {
        return Some("no drive-letter prefixes");
    }
    if Path::new(path)
        .components()
        .any(|c| !matches!(c, Component::Normal(_)))
    {
        return Some("paths are relative to the scan root");
    }
    None
}

/// The containment rule every catalog path must satisfy. `Catalog` only ever
/// holds validated paths, so an invalid one cannot exist in memory.
pub fn validate_path(path: &str) -> Result<()> {
    match escape_reason(path) {
        Some(why) => Err(Error::Catalog(format!(
            "entry path {path:?} escapes the scan root: {why}"
        ))),
        None => Ok(()),
    }
}

/// The root a catalog claims, checked for the properties that make it usable as
/// the anchor every containment check is relative to.
///
/// Two separate refusals, because they are two different things (D25). A root
/// that is empty, relative, or `/` is a *malformed* catalog and no setting can
/// make it acceptable — it would mean "every absolute path is inside the root".
/// A root that is absolute but outside your home is a *judgement call*, and
/// `RootScope` is where the owner answers it.
pub fn validate_root(root: &str) -> Result<()> {
    let refuse = |why: &str| {
        Err(Error::Catalog(format!(
            "catalog root {root:?} is not usable: {why}"
        )))
    };
    if root.trim().is_empty() {
        return refuse("the root is empty");
    }
    let p = Path::new(root);
    if !p.is_absolute() {
        return refuse(
            "the root must be absolute, or a later command resolves it against whatever cwd it runs from",
        );
    }
    // `/` as a root makes every absolute path "inside" it, which is exactly the
    // claim containment exists to prevent.
    if p.components().count() <= 1 {
        return refuse("`/` contains everything, so nothing is inside the root");
    }
    Ok(())
}

/// Whether an absolute `root` may be accepted under `scope`, and what to say
/// about it when it may (D25). Returns a note to print rather than swallowing the
/// observation: the moment a root is announced is the only moment the owner can
/// notice it is the wrong one.
pub fn root_in_scope(root: &str, scope: RootScope) -> Result<Option<String>> {
    if scope == RootScope::Any {
        return Ok(None);
    }
    let Some(home) = home_dir() else {
        return Ok(Some(format!(
            "catalog root is {root:?}; HOME and USERPROFILE are unset, so chive cannot tell whether it is inside your home"
        )));
    };
    // Both sides are resolved as far as they exist here: `$HOME` is often a
    // link, and a root may be a link that leads out of the home. A catalog
    // from another machine names a root that is not here, so what is left of
    // it has its `..` folded as text and is resolved once more:
    // `/home/u/../etc` starts with `/home/u` only as a spelling (#47).
    let place = |path: &Path| real_path(&normalize_lexical(&real_path(path)));
    if place(Path::new(root)).starts_with(place(&home)) {
        return Ok(None);
    }
    match scope {
        RootScope::Any | RootScope::Warn => Ok(Some(format!(
            "catalog root is {root:?}, which is outside your home ({}); chive will write and delete only inside it",
            home.display()
        ))),
        RootScope::HomeOnly => Err(Error::Refused(format!(
            "catalog root {root:?} is outside your home ({}); a catalog from another machine may name a path you do not want cleaned. Scan it yourself, or set policy.catalog.root_scope",
            home.display()
        ))),
    }
}

/// Join `rel` onto the root chive is about to act against, and prove the result
/// is inside it.
///
/// The root is a parameter rather than `self.root` because restore runs against
/// the *target* machine's `--root`, which on a fresh machine is not the root the
/// catalog was written against. Checking against `self.root` would validate the
/// wrong path and prove nothing about where the write lands (issue #48).
pub fn resolve_under(root: &Path, rel: &str) -> Result<std::path::PathBuf> {
    validate_path(rel)?;
    let joined = root.join(rel);
    // Only the directories leading to the entry are followed. The entry itself
    // is the thing a restore creates or a clean removes, so a link there is
    // acted on as a link, never through it.
    let out = match (joined.parent(), joined.file_name()) {
        (Some(parent), Some(name)) => real_path(parent).join(name),
        _ => real_path(&joined),
    };
    let root_real = real_path(root);
    if !out.starts_with(&root_real) {
        return Err(Error::Refused(format!(
            "{rel:?} resolves to {}, which is outside the root {}",
            out.display(),
            root_real.display()
        )));
    }
    Ok(out)
}

/// `path` with every symlink in its existing part resolved.
///
/// The deepest existing ancestor is canonicalised and the rest re-appended: the
/// file itself may not exist yet (a restore creates it), and neither may the
/// root. Both sides of a containment check must go through this, or a root
/// below a symlinked directory (`/tmp` on macOS) is "outside" itself.
pub fn real_path(path: &Path) -> std::path::PathBuf {
    let mut tail: Vec<&std::ffi::OsStr> = Vec::new();
    let mut probe = path;
    let mut out = loop {
        match probe.canonicalize() {
            Ok(real) => break real,
            Err(_) => match (probe.file_name(), probe.parent()) {
                (Some(name), Some(parent)) => {
                    tail.push(name);
                    probe = parent;
                }
                _ => break probe.to_path_buf(),
            },
        }
    };
    for name in tail.iter().rev() {
        out.push(name);
    }
    out
}

/// A chain of links longer than this is taken for one that never ends.
const MOST_LINKS: usize = 40;

/// The file a write to `path` lands in: `path` itself, or the file the links
/// at `path` lead to, whether or not that file is there yet.
pub fn where_it_leads(path: &Path) -> Result<std::path::PathBuf> {
    let mut at = path.to_path_buf();
    for _ in 0..MOST_LINKS {
        let Ok(target) = std::fs::read_link(&at) else {
            return Ok(at);
        };
        at = match at.parent() {
            Some(dir) => dir.join(target),
            None => target,
        };
    }
    Err(Error::Io(std::io::Error::other(format!(
        "{} is a link that never leads to a file",
        path.display()
    ))))
}

/// Resolve `.` and `..` in a path *textually`, leaving a leading `/` and any
/// prefix before the first `..` that cannot be resolved.
///
/// Deliberately not `canonicalize`: this runs on paths from a catalog that
/// describes a different machine, so the path usually does not exist here, and a
/// filesystem-dependent answer would be both unavailable and racy.
pub fn normalize_lexical(p: &Path) -> std::path::PathBuf {
    let mut out: Vec<std::ffi::OsString> = Vec::new();
    for comp in p.components() {
        match comp {
            Component::CurDir => {}
            Component::ParentDir => {
                // Only a `..` that can consume a real segment is consumed; a
                // leading one has nowhere to go and is kept, so the result stays
                // absolute and the comparison cannot be satisfied by it.
                match out.last() {
                    Some(last) if last != ".." => {
                        out.pop();
                    }
                    _ => out.push("..".into()),
                }
            }
            other => out.push(other.as_os_str().to_os_string()),
        }
    }
    let mut s = std::path::PathBuf::from("/");
    for seg in out {
        s.push(seg);
    }
    s
}

/// The user's home, or `None` when the environment does not say.
pub fn home_dir() -> Option<std::path::PathBuf> {
    std::env::var_os("HOME")
        .or_else(|| std::env::var_os("USERPROFILE"))
        .filter(|s| !s.is_empty())
        .map(std::path::PathBuf::from)
}

/// A catalog: metadata, every recorded path, and the owner's marks.
///
/// Paths are relative to the scan root, so the same catalog describes a machine
/// whose home sits at a different absolute path.
#[derive(Debug, Clone, PartialEq, Eq)]
pub struct Catalog {
    /// The absolute scan root on the machine that produced this catalog.
    pub root: String,
    pub scanned_at: String,
    pub host: String,
    /// Sorted by `path`.
    files: Vec<FileEntry>,
    marks: MarkLog,
    skipped: Vec<Skipped>,
    packages: Vec<Package>,
}

/// A package the owner installed on purpose, as a manager on the scanned
/// machine listed it. Not a file: a scan of a home directory never walks
/// where a system package lives, and the software on a machine is as much a
/// part of it as the files.
#[derive(
    Debug, Clone, PartialEq, Eq, PartialOrd, Ord, Hash, serde::Serialize, serde::Deserialize,
)]
#[serde(deny_unknown_fields)]
pub struct Package {
    pub name: String,
    /// The namespace the name lives in: any manager of this kind installs it.
    pub kind: String,
    /// The manager that listed it, preferred where the target has it.
    pub manager: String,
}

/// Something the last scan met and could not put in a state: a directory it
/// was not allowed to read, a name no catalog can hold. Recorded so that
/// "every file is accounted for" stays true when it is not the whole truth.
#[derive(Debug, Clone, PartialEq, Eq, serde::Serialize, serde::Deserialize)]
#[serde(deny_unknown_fields)]
pub struct Skipped {
    /// As the scan saw it. Not a catalog path: it may not be writable as one.
    pub path: String,
    pub why: String,
}

impl Catalog {
    /// Every path — entries and marks alike — is validated here, so a `Catalog`
    /// in memory never addresses a file outside the scan root.
    pub fn new(
        root: String,
        scanned_at: String,
        host: String,
        files: Vec<FileEntry>,
        marks: MarkLog,
    ) -> Result<Self> {
        validate_root(&root)?;
        for e in &files {
            validate_path(&e.path)?;
        }
        for m in marks.marks() {
            validate_path(&m.path)?;
            m.check()?;
        }
        mark::check_unique_seqs(marks.marks())?;
        let mut files = files;
        files.sort_by(|a, b| a.path.cmp(&b.path));
        if let Some(pair) = files.windows(2).find(|w| w[0].path == w[1].path) {
            return Err(Error::Catalog(format!(
                "two entries share the path {:?}",
                pair[0].path
            )));
        }
        Ok(Catalog {
            root,
            scanned_at,
            host,
            files,
            marks,
            skipped: Vec::new(),
            packages: Vec::new(),
        })
    }

    pub fn with_packages(mut self, mut packages: Vec<Package>) -> Self {
        packages.sort();
        packages.dedup();
        self.packages = packages;
        self
    }

    pub fn packages(&self) -> &[Package] {
        &self.packages
    }

    pub fn with_skipped(mut self, skipped: Vec<Skipped>) -> Self {
        self.skipped = skipped;
        self
    }

    pub fn skipped(&self) -> &[Skipped] {
        &self.skipped
    }

    pub fn marks(&self) -> &MarkLog {
        &self.marks
    }

    pub fn resolve(&self, rel: &str) -> Result<std::path::PathBuf> {
        resolve_under(Path::new(&self.root), rel)
    }

    /// Record an owner mark, stamping it with the next sequence number. The
    /// same checks as the constructor apply, so a verb cannot write a mark the
    /// next load would refuse.
    pub fn record(&mut self, mark: Mark) -> Result<Mark> {
        validate_path(&mark.path)?;
        mark.check()?;
        Ok(self.marks.append(mark))
    }

    pub fn files(&self) -> &[FileEntry] {
        &self.files
    }

    pub fn by_path(&self, path: &str) -> Option<&FileEntry> {
        self.files
            .binary_search_by(|e| e.path.as_str().cmp(path))
            .ok()
            .map(|i| &self.files[i])
    }

    pub fn upsert(&mut self, entry: FileEntry) -> Result<()> {
        validate_path(&entry.path)?;
        match self.files.binary_search_by(|e| e.path.cmp(&entry.path)) {
            Ok(i) => self.files[i] = entry,
            Err(i) => self.files.insert(i, entry),
        }
        Ok(())
    }

    pub fn remove(&mut self, path: &str) {
        if let Ok(i) = self.files.binary_search_by(|e| e.path.as_str().cmp(path)) {
            self.files.remove(i);
        }
    }

    /// The same catalog without the entries for `paths`. The marks stay: they
    /// are the record of what the owner said, not of what is on disk.
    pub fn without(&self, paths: &std::collections::HashSet<&str>) -> Catalog {
        Catalog {
            root: self.root.clone(),
            scanned_at: self.scanned_at.clone(),
            host: self.host.clone(),
            files: self
                .files
                .iter()
                .filter(|e| !paths.contains(e.path.as_str()))
                .cloned()
                .collect(),
            marks: self.marks.clone(),
            skipped: self.skipped.clone(),
            packages: self.packages.clone(),
        }
    }

    /// The same catalog with every entry below the directory `dir` replaced
    /// by `files`.
    pub fn with_subtree(&self, dir: &str, files: Vec<FileEntry>) -> Result<Catalog> {
        let below = format!("{dir}/");
        let mut next = self.clone();
        next.files.retain(|e| !e.path.starts_with(&below));
        for entry in files {
            next.upsert(entry)?;
        }
        Ok(next)
    }
}

#[cfg(test)]
mod catalog_tests {
    use super::*;
    use crate::mark::MarkKind;
    use crate::model::{Category, DecidedBy, Decision, RecipeCall, Seen, State};

    fn cat(root: &str, files: Vec<FileEntry>) -> Result<Catalog> {
        Catalog::new(
            root.into(),
            "t".into(),
            "h".into(),
            files,
            MarkLog::default(),
        )
    }

    fn entry(path: &str) -> FileEntry {
        FileEntry {
            path: path.into(),
            decision: Decision::hole(),
            decided_by: DecidedBy::Chive,
            declaration: None,
            category: Some(Category::Document),
            seen: Seen {
                present: true,
                size: 1,
                modified: None,
            },
        }
    }

    #[test]
    fn by_path_finds_and_misses() {
        let mut c = cat("/home/u", vec![entry("b"), entry("a")]).unwrap();
        c.upsert(entry("c")).unwrap();
        assert!(c.by_path("a").is_some());
        assert!(c.by_path("b").is_some());
        assert!(c.by_path("c").is_some());
        assert!(c.by_path("missing").is_none());
    }

    #[test]
    fn constructor_sorts_by_path_and_refuses_a_duplicate() {
        let c = cat("/r", vec![entry("zeta"), entry("alpha")]).unwrap();
        let paths: Vec<_> = c.files().iter().map(|e| e.path.as_str()).collect();
        assert_eq!(paths, vec!["alpha", "zeta"]);
        assert!(cat("/r", vec![entry("a"), entry("a")]).is_err());
    }

    #[test]
    fn reinserting_an_existing_path_updates_in_place() {
        let mut c = cat("/r", vec![entry("a")]).unwrap();
        let mut upgraded = entry("a");
        upgraded.decision = Decision::BackedUp(RecipeCall::new("relink", [("target", "/x")]));
        c.upsert(upgraded).unwrap();
        assert_eq!(c.files().len(), 1);
        assert_eq!(c.by_path("a").unwrap().state(), State::BackedUp);
    }

    #[test]
    fn a_backslash_is_a_character_in_a_name_until_it_is_used_to_climb() {
        // systemd writes unit files named like this by the dozen.
        assert!(cat("/r", vec![entry("units/dev-disk-by\\x2duuid.device")]).is_ok());
        assert!(cat("/r", vec![entry("a\\win")]).is_ok());
    }

    #[test]
    fn escapes_are_refused_at_construction() {
        for evil in [
            "../outside.txt",
            "a/../../outside.txt",
            "./hidden",
            "a/./b",
            "/etc/passwd",
            "a\\..\\b",
            "..\\b",
            "a\\\\b",
            "C:/Users/x",
            "C:\\Users\\x",
            "",
            "a/../b",
            "a//b",
        ] {
            let err = cat("/r", vec![entry(evil)]);
            assert!(err.is_err(), "{evil:?} must be refused");
        }
    }

    #[test]
    fn escape_refusal_names_the_reason() {
        let err = cat("/r", vec![entry("../outside.txt")]).unwrap_err();
        assert!(err.to_string().contains("escapes the scan root"));
    }

    #[test]
    fn ordinary_nested_paths_are_accepted() {
        cat(
            "/r",
            vec![
                entry("conf/emacs.d/init.el"),
                entry("my docs/file name.txt"),
                entry("dot.file"),
            ],
        )
        .unwrap();
    }

    #[test]
    fn upsert_validates_like_the_constructor() {
        let mut c = cat("/r", vec![]).unwrap();
        assert!(c.upsert(entry("../evil")).is_err());
        assert!(c.files().is_empty());
    }

    #[test]
    fn an_escaping_mark_path_is_refused_like_any_entry_path() {
        let marks = MarkLog::new(vec![Mark::plain("../escape", MarkKind::NotNeeded)], 1);
        assert!(Catalog::new("/r".into(), "t".into(), "h".into(), vec![], marks).is_err());
    }

    #[test]
    fn a_malformed_mark_is_refused_at_construction() {
        let marks = MarkLog::new(vec![Mark::plain("a", MarkKind::BackedUp)], 1);
        assert!(Catalog::new("/r".into(), "t".into(), "h".into(), vec![], marks).is_err());
    }

    #[test]
    fn record_appends_stamps_and_refuses_an_escaping_path() {
        let mut c = cat("/r", vec![]).unwrap();
        let recorded = c.record(Mark::plain("a", MarkKind::NotNeeded)).unwrap();
        assert_eq!(recorded.seq, 0);
        assert_eq!(c.marks().next_seq(), 1);
        assert!(
            c.record(Mark::plain("../escape", MarkKind::NotNeeded))
                .is_err()
        );
        assert_eq!(c.marks().len(), 1, "a refused mark is never stored");
    }

    #[test]
    fn removing_entries_keeps_the_marks() {
        let mut c = cat("/r", vec![entry("a"), entry("b")]).unwrap();
        c.record(Mark::plain("a", MarkKind::NotNeeded)).unwrap();
        let gone: std::collections::HashSet<&str> = ["a"].into_iter().collect();
        let next = c.without(&gone);
        assert!(next.by_path("a").is_none());
        assert!(next.by_path("b").is_some());
        assert_eq!(next.marks().len(), 1);
    }

    #[test]
    fn a_root_that_is_empty_relative_or_slash_is_refused() {
        for bad in ["", "   ", ".", "relative/path", "/"] {
            assert!(validate_root(bad).is_err(), "{bad:?} must be refused");
        }
        assert!(validate_root("/home/u").is_ok());
        assert!(validate_root("/etc").is_ok());
    }

    #[test]
    fn a_root_outside_home_is_refused_under_home_only_and_named_under_warn() {
        let home = home_dir().expect("a home dir");
        let base = tempfile::tempdir().unwrap();
        let outside = base.path().join("elsewhere").to_string_lossy().to_string();
        assert!(root_in_scope(&outside, RootScope::HomeOnly).is_err());
        // `/home/u/../etc` starts with `/home/u` as a spelling.
        let dotted = format!("{}/../etc", home.display());
        assert!(root_in_scope(&dotted, RootScope::HomeOnly).is_err());
        assert!(root_in_scope(&home.to_string_lossy(), RootScope::HomeOnly).is_ok());
        assert!(root_in_scope(&outside, RootScope::Warn).unwrap().is_some());
        assert_eq!(root_in_scope(&outside, RootScope::Any).unwrap(), None);
        let inside = home.join("Documents").to_string_lossy().to_string();
        assert_eq!(root_in_scope(&inside, RootScope::Warn).unwrap(), None);
    }

    #[test]
    #[cfg(unix)]
    fn resolve_refuses_a_path_that_escapes_through_a_symlink() {
        let base = tempfile::tempdir().unwrap();
        let root = base.path().join("root");
        let outside = base.path().join("outside");
        std::fs::create_dir_all(&root).unwrap();
        std::fs::create_dir_all(&outside).unwrap();
        std::fs::write(outside.join("victim.txt"), "x").unwrap();
        std::os::unix::fs::symlink(&outside, root.join("link")).unwrap();

        let c = cat(root.to_str().unwrap(), vec![]).unwrap();
        assert!(c.resolve("link/victim.txt").is_err());
        assert!(c.resolve("link/not-yet-there.txt").is_err());
        assert!(c.resolve("inside.txt").is_ok());
        // The link itself is an entry of the root, whatever it points at.
        assert_eq!(
            c.resolve("link").unwrap(),
            root.canonicalize().unwrap().join("link")
        );
    }

    #[test]
    #[cfg(unix)]
    fn a_root_that_does_not_exist_yet_below_a_symlinked_directory_contains_its_own_paths() {
        // `/tmp` on macOS is a link to `/private/tmp`: a restore into a root
        // that is still to be created there must not find every path "outside".
        let base = tempfile::tempdir().unwrap();
        std::fs::create_dir_all(base.path().join("real")).unwrap();
        std::os::unix::fs::symlink(base.path().join("real"), base.path().join("alias")).unwrap();
        let root = base.path().join("alias/new-home");
        let got = resolve_under(&root, "conf/zshrc").unwrap();
        assert!(
            got.ends_with("real/new-home/conf/zshrc"),
            "{}",
            got.display()
        );
    }

    #[test]
    #[cfg(unix)]
    fn a_write_lands_where_the_links_lead_and_a_link_to_itself_is_refused() {
        use std::os::unix::fs::symlink;
        let base = tempfile::tempdir().unwrap();
        let at = |name: &str| base.path().join(name);

        assert_eq!(where_it_leads(&at("plain")).unwrap(), at("plain"));

        symlink(at("kept/catalog.toml"), at("by-full-path")).unwrap();
        assert_eq!(
            where_it_leads(&at("by-full-path")).unwrap(),
            at("kept/catalog.toml"),
            "the file need not be there yet"
        );

        symlink("kept/catalog.toml", at("beside")).unwrap();
        symlink("beside", at("through-a-second")).unwrap();
        assert_eq!(
            where_it_leads(&at("through-a-second")).unwrap(),
            at("kept/catalog.toml")
        );

        symlink("round", at("round")).unwrap();
        let refused = where_it_leads(&at("round")).unwrap_err().to_string();
        assert!(refused.contains("never leads to a file"), "{refused}");
    }
}
