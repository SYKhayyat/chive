//! The scanner: walk the tree and decide which backup state every file is in.
//!
//! For one path, in order, the first that applies decides:
//!
//! 1. inside an ignored directory — not cataloged at all;
//! 2. the owner's newest mark, if it pins a state;
//! 3. one of the owner's rules;
//! 4. a recipe: a `[[backup]]` row from a declaration, then whatever the
//!    library's recipes propose — the other way round where the owner marked
//!    the path `guess-first`;
//! 5. provably dead — `not-needed`;
//! 6. otherwise a hole, recorded with why each recipe declined.

use std::path::{Path, PathBuf};

use walkdir::{DirEntry, WalkDir};

use crate::catalog::escape_reason;
use crate::config::Config;
use crate::error::Result;
use crate::library::Library;
use crate::mark::{Mark, MarkKind, MarkLog};
use crate::model::{DecidedBy, Decision, FileEntry, RecipeCall, Seen, State, classify};
use crate::probe::{Asked, Ladder, dead};
use crate::rules::{self, Rules};

/// Something a scan met, or was told about, and could not put in the catalog.
#[derive(Debug, Clone, PartialEq, Eq)]
pub struct Unrecorded {
    /// As a person would name it: relative to the scan root where it has such
    /// a name, the full path where it does not.
    pub path: String,
    pub why: String,
}

/// What a scan produced: the entries, and everything it has to own up to.
#[derive(Debug, Default)]
pub struct Scanned {
    pub files: Vec<FileEntry>,
    pub unrecorded: Vec<Unrecorded>,
}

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
        }
    }

    /// One entry per file under `root`, plus one for every path the owner has
    /// spoken for — by mark or by declaration — that the walk did not reach.
    /// A recipe for a file that is not here yet is how a new machine is planned.
    pub fn scan(&self, root: &Path, marks: &MarkLog) -> Result<Scanned> {
        let governing = marks.governing();
        let mut out = Scanned::default();
        let mut walked = std::collections::HashSet::new();
        let walker = WalkDir::new(root)
            .follow_links(false)
            .into_iter()
            .filter_entry(|e| self.include(e));
        for entry in walker {
            let entry = match entry {
                Ok(entry) => entry,
                Err(e) => {
                    out.unrecorded.push(Unrecorded {
                        path: e
                            .path()
                            .map(|p| shown(root, p))
                            .unwrap_or_else(|| root.display().to_string()),
                        why: match e.io_error() {
                            Some(io) => format!("could not be read: {io}"),
                            None => format!("could not be read: {e}"),
                        },
                    });
                    continue;
                }
            };
            if !entry.file_type().is_file() && !entry.file_type().is_symlink() {
                continue;
            }
            let rel = match relative(root, entry.path()) {
                Ok(rel) => rel,
                Err(why) => {
                    out.unrecorded.push(Unrecorded {
                        path: shown(root, entry.path()),
                        why,
                    });
                    continue;
                }
            };
            if let Some(e) = self.decide(root, &rel, governing.get(rel.as_str()).copied())? {
                out.files.push(e);
            }
            walked.insert(rel);
        }
        let spoken_for = governing
            .iter()
            .filter(|(_, mark)| mark.mark != MarkKind::Unmarked)
            .map(|(path, _)| (*path, "marked"))
            .chain(
                self.library
                    .bindings()
                    .keys()
                    .map(|path| (path.as_str(), "declared")),
            );
        for (path, how) in spoken_for {
            if walked.contains(path) {
                continue;
            }
            if let Some(why) = self.never_cataloged(root, path) {
                out.unrecorded.push(Unrecorded {
                    path: path.to_string(),
                    why: format!("{how}, but it is {why}; it is never cataloged"),
                });
            } else if let Some(e) = self.decide(root, path, governing.get(path).copied())? {
                out.files.push(e);
            }
            walked.insert(path.to_string());
        }
        out.files.sort_by(|a, b| a.path.cmp(&b.path));
        Ok(out)
    }

    fn never_cataloged(&self, root: &Path, rel: &str) -> Option<String> {
        never_cataloged(self.config, self.extra_ignore, self.skip_dirs, root, rel)
    }

    /// What one path is, right now. `None` when it is not on this machine and
    /// nobody has spoken for it: there is nothing to record.
    ///
    /// The single owner of this question. A scan and every verb go through
    /// here, so a rescan can never disagree with what a verb just wrote.
    pub fn entry_for(
        &self,
        root: &Path,
        rel: &str,
        mark: Option<&Mark>,
    ) -> Result<Option<FileEntry>> {
        if self.never_cataloged(root, rel).is_some() {
            return Ok(None);
        }
        self.decide(root, rel, mark)
    }

    /// [`Scanner::entry_for`], for a path already known to be one a catalog
    /// may hold: the walk only reaches such paths, and asking again for every
    /// file of a home directory is an lstat each.
    fn decide(&self, root: &Path, rel: &str, mark: Option<&Mark>) -> Result<Option<FileEntry>> {
        let abs = root.join(rel);
        let seen = see(&abs);
        let category = classify(rel);
        let entry = |decision: Decision, decided_by: DecidedBy| FileEntry {
            path: rel.to_string(),
            decision,
            decided_by,
            category,
            seen: seen.clone(),
        };

        if let Some((mark, state)) = mark.and_then(|m| Some((m, m.mark.pins()?))) {
            let decision = match (state, mark.call()) {
                (State::BackedUp, Some(call)) => Decision::BackedUp(call),
                (State::NotNeeded, _) => Decision::NotNeeded,
                _ => Decision::hole(),
            };
            return Ok(Some(entry(decision, DecidedBy::Owner)));
        }

        let declared = self.library.bindings().get(rel);
        if !seen.present && declared.is_none() {
            return Ok(None);
        }
        let declared = declared.map(|b| (b.call.clone(), DecidedBy::Declaration));
        let backed_up = |(call, decided_by): (RecipeCall, DecidedBy)| {
            let mut e = entry(Decision::BackedUp(call.clone()), decided_by);
            e.category = category.or(self.library.recipe(&call.recipe).and_then(|r| r.category));
            e
        };

        let asked = if seen.present {
            self.ladder.ask(&abs)
        } else {
            Asked::default()
        };

        let facts = rules::facts_for(&abs, rel, seen.size, asked.package());
        if let Some((state, _rule)) = self.rules.evaluate(&facts)? {
            return Ok(Some(match (state, declared) {
                (State::NotNeeded, _) => entry(Decision::NotNeeded, DecidedBy::Rule),
                // A rule cannot say how. Its "backed-up" is a hole of the
                // owner's until a declaration, or a mark, does.
                (State::BackedUp, Some(declared)) => backed_up(declared),
                (State::BackedUp | State::NeedsBackup, _) => {
                    entry(Decision::hole(), DecidedBy::Rule)
                }
            }));
        }

        let guessed = asked.claim.clone().map(|c| (c, DecidedBy::Chive));
        let guess_first = mark.is_some_and(|m| m.mark == MarkKind::GuessFirst);
        let recipe = if guess_first {
            guessed.or(declared)
        } else {
            declared.or(guessed)
        };
        if let Some(recipe) = recipe {
            return Ok(Some(backed_up(recipe)));
        }

        if dead::is_dangling_link(&abs) {
            return Ok(Some(entry(Decision::NotNeeded, DecidedBy::Chive)));
        }
        Ok(Some(entry(
            Decision::NeedsBackup {
                declined: asked.declined,
            },
            DecidedBy::Chive,
        )))
    }

    fn include(&self, entry: &DirEntry) -> bool {
        if !entry.file_type().is_dir() {
            return true;
        }
        if self.skip_dirs.iter().any(|d| entry.path().starts_with(d)) {
            return false;
        }
        // The ignore list is about what is inside the scanned directory. The
        // directory the owner named is scanned whatever it is called.
        entry.depth() == 0
            || !is_ignored_name(
                self.config,
                self.extra_ignore,
                &entry.file_name().to_string_lossy(),
            )
    }
}

/// Why `rel` is never cataloged whoever speaks for it, or `None`: it is inside
/// one of `skip_dirs` (chive's own store), inside a directory the ignore list
/// names, or is itself a directory — an entry is one file.
pub fn never_cataloged(
    config: &Config,
    extra_ignore: &[String],
    skip_dirs: &[PathBuf],
    root: &Path,
    rel: &str,
) -> Option<String> {
    let abs = root.join(rel);
    if skip_dirs.iter().any(|d| abs.starts_with(d)) {
        return Some("inside chive's own store".to_string());
    }
    let mut directories: Vec<&str> = rel.split('/').collect();
    directories.pop();
    if let Some(name) = directories
        .into_iter()
        .find(|name| is_ignored_name(config, extra_ignore, name))
    {
        return Some(format!("inside an ignored directory (`{name}`)"));
    }
    // An lstat: a link to a directory is a link, and a link is a file.
    std::fs::symlink_metadata(&abs)
        .is_ok_and(|m| m.is_dir())
        .then(|| "a directory, and an entry is one file".to_string())
}

fn is_ignored_name(config: &Config, extra_ignore: &[String], name: &str) -> bool {
    config.is_ignored(name) || extra_ignore.iter().any(|i| i == name)
}

fn see(abs: &Path) -> Seen {
    match std::fs::symlink_metadata(abs) {
        Ok(meta) => Seen {
            present: true,
            size: meta.len() as i64,
            modified: meta.modified().ok().map(|t| {
                let dt: chrono::DateTime<chrono::Utc> = t.into();
                dt.format("%Y-%m-%dT%H:%M:%SZ").to_string()
            }),
        },
        Err(_) => Seen::default(),
    }
}

/// A file's catalog path: relative to `root` and `/`-separated, or why the
/// catalog cannot hold it.
///
/// A backslash is a separator only where the platform says so. On Unix it is a
/// character in a name, and turning it into `/` would record a different file.
fn relative(root: &Path, path: &Path) -> std::result::Result<String, String> {
    let below = path.strip_prefix(root).unwrap_or(path);
    let Some(text) = below.to_str() else {
        return Err("its name is not valid UTF-8, and the catalog is text".to_string());
    };
    let rel = if cfg!(windows) {
        text.replace('\\', "/")
    } else {
        text.to_string()
    };
    if rel.contains('\\') {
        return Err(
            "the catalog cannot hold a name with a backslash in it: on another machine it \
             would read as a path separator"
                .to_string(),
        );
    }
    match escape_reason(&rel) {
        Some(why) => Err(format!("the catalog cannot hold this path: {why}")),
        None => Ok(rel),
    }
}

/// A path as the owner would recognise it in a message.
fn shown(root: &Path, path: &Path) -> String {
    match path.strip_prefix(root) {
        Ok(below) if !below.as_os_str().is_empty() => below.to_string_lossy().into_owned(),
        _ => path.to_string_lossy().into_owned(),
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
            .scan(&self.root, marks)
            .unwrap()
            .files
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
        fx.rule(r#"if path == "claimed" { "backed-up" } else { () }"#);
        for f in ["app.apk", "conf/zshrc", "claimed", "plain"] {
            fx.put(f, "x");
        }
        let entries = fx.scan(&MarkLog::default());
        let apk = find(&entries, "app.apk");
        assert_eq!(apk.state(), State::NotNeeded);
        assert_eq!(apk.decided_by, DecidedBy::Rule);
        let zshrc = find(&entries, "conf/zshrc");
        assert_eq!(zshrc.state(), State::NeedsBackup);
        assert_eq!(zshrc.decided_by, DecidedBy::Rule);
        let claimed = find(&entries, "claimed");
        assert_eq!(
            claimed.state(),
            State::NeedsBackup,
            "a rule cannot say how, so its claim is a hole"
        );
        assert_eq!(claimed.decided_by, DecidedBy::Rule);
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
                "git" if argv.iter().any(|a| a == "ls-files") => {
                    Output::ok("usr/bin/jq\0etc/jq.conf\0usr/tracked")
                }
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
        .scan(&fx.root, &MarkLog::default())
        .unwrap()
        .files;
        let paths: Vec<_> = entries.iter().map(|e| e.path.as_str()).collect();
        assert_eq!(paths, ["work/store/notes.md"]);
    }
}
