//! Making a machine match an archive: plan first, then apply exactly the plan.
//!
//! [`plan`] decides the fate of every selected entry without touching anything.
//! An entry whose recipe cannot be resolved on this machine is refused there,
//! by name, so nothing is ever half-done for it. [`apply`] runs the commands
//! the plan lists and nothing else.

use std::collections::{HashMap, HashSet};
use std::path::{Path, PathBuf};

use crate::catalog::{Catalog, resolve_under};
use crate::config::Overwrite;
use crate::library::{Command, Library, Machine, Place};
use crate::model::{RecipeCall, State};
use crate::runner::Runner;

#[derive(Debug, Clone, PartialEq, Eq)]
pub enum Fate {
    /// These steps of the plan will run for it.
    Run {
        via: String,
        steps: Vec<usize>,
        /// The file's directory is created first.
        writes_dest: bool,
        /// What happens, before anything runs, to a file that is in the way.
        in_the_way: InTheWay,
    },
    /// A file is already there and the policy is to leave it alone.
    AlreadyHere,
    /// Nothing will be run for it, and this is why.
    Refused(String),
}

/// What chive does about a file occupying the place of one it is restoring.
#[derive(Debug, Clone, PartialEq, Eq)]
pub enum InTheWay {
    Nothing,
    /// Moved here and kept (`backup`).
    KeptAt(PathBuf),
    /// Moved here while the recipe runs, and removed once the file is back
    /// (`overwrite`, for a recipe that will not write over an occupant).
    AsideAt(PathBuf),
    /// Left where it is: the command that restores the file replaces it
    /// (`overwrite`, for a package manager or a checkout).
    LeftForTheCommand,
}

impl InTheWay {
    /// Where the occupant is moved before the first command, if it is.
    fn moved_to(&self) -> Option<&Path> {
        match self {
            InTheWay::KeptAt(p) | InTheWay::AsideAt(p) => Some(p),
            InTheWay::Nothing | InTheWay::LeftForTheCommand => None,
        }
    }
}

#[derive(Debug, Clone, PartialEq, Eq)]
pub struct Item {
    pub path: String,
    /// `None` for a path the owner named that the archive does not back up.
    pub call: Option<RecipeCall>,
    pub dest: PathBuf,
    pub fate: Fate,
}

#[derive(Debug, Clone, PartialEq, Eq)]
pub struct Plan {
    pub root: PathBuf,
    pub items: Vec<Item>,
    /// Every distinct command, in the order it would run. Entries that need
    /// the same command share it: one clone for a repository, one install for
    /// a package, however many files each restores.
    pub steps: Vec<Command>,
}

impl Plan {
    pub fn refused(&self) -> impl Iterator<Item = (&Item, &str)> {
        self.items.iter().filter_map(|i| match &i.fate {
            Fate::Refused(why) => Some((i, why.as_str())),
            _ => None,
        })
    }

    pub fn already_here(&self) -> impl Iterator<Item = &Item> {
        self.items
            .iter()
            .filter(|i| matches!(i.fate, Fate::AlreadyHere))
    }

    pub fn to_run(&self) -> impl Iterator<Item = &Item> {
        self.items
            .iter()
            .filter(|i| matches!(i.fate, Fate::Run { .. }))
    }

    /// The files a step restores.
    pub fn users_of(&self, step: usize) -> Vec<&Item> {
        self.items
            .iter()
            .filter(|i| matches!(&i.fate, Fate::Run { steps, .. } if steps.contains(&step)))
            .collect()
    }
}

/// Whether something occupies `p`. An lstat, not `exists()`: a dangling link is
/// a real occupant, and writing over it clobbers what it is about to name.
pub fn present(p: &Path) -> bool {
    std::fs::symlink_metadata(p).is_ok()
}

/// Where a file in the way is kept under `backup`.
pub fn backup_path(dest: &Path) -> PathBuf {
    beside(dest, Overwrite::BACKUP_SUFFIX)
}

/// Where a file in the way waits under `overwrite` until the recipe has put
/// the restored one in its place.
fn aside_path(dest: &Path) -> PathBuf {
    beside(dest, ".chive-replacing")
}

fn beside(dest: &Path, suffix: &str) -> PathBuf {
    let mut name = dest.as_os_str().to_os_string();
    name.push(suffix);
    PathBuf::from(name)
}

/// Decide what restoring would do. Reads the machine, changes nothing.
///
/// `only` narrows to the named paths (empty means every backed-up entry);
/// `except` removes paths from whatever is left.
pub fn plan(
    catalog: &Catalog,
    library: &Library,
    machine: &Machine,
    root: &Path,
    overwrite: Overwrite,
    only: &[String],
    except: &[String],
) -> Plan {
    let except: HashSet<&str> = except.iter().map(String::as_str).collect();
    let mut items = Vec::new();
    let mut steps: Vec<Command> = Vec::new();
    let mut step_index: HashMap<Command, usize> = HashMap::new();

    let mut selected: Vec<(&str, Option<&crate::model::FileEntry>)> = if only.is_empty() {
        catalog
            .files()
            .iter()
            .filter(|e| e.state() == State::BackedUp)
            .map(|e| (e.path.as_str(), Some(e)))
            .collect()
    } else {
        only.iter()
            .map(|p| (p.as_str(), catalog.by_path(p)))
            .collect()
    };
    selected.retain(|(path, _)| !except.contains(path));
    selected.sort_by_key(|(path, entry)| {
        let position = entry
            .and_then(|e| e.recipe())
            .map(|c| library.position(&c.recipe))
            .unwrap_or(usize::MAX);
        (position, *path)
    });
    selected.dedup_by_key(|(path, _)| *path);

    for (path, entry) in selected {
        let dest_or = resolve_under(root, path);
        let dest = dest_or
            .as_ref()
            .cloned()
            .unwrap_or_else(|_| root.join(path));
        let call = entry.and_then(|e| e.recipe()).cloned();
        let mut item = |fate: Fate| {
            items.push(Item {
                path: path.to_string(),
                call: call.clone(),
                dest: dest.clone(),
                fate,
            })
        };
        let Some(entry) = entry else {
            item(Fate::Refused("not in this archive".into()));
            continue;
        };
        let Some(call) = entry.recipe() else {
            item(Fate::Refused(
                match entry.state() {
                    State::NotNeeded => "marked not-needed, so there is nothing to rebuild it from",
                    _ => "a hole: it needs backing up and nothing knows how yet",
                }
                .into(),
            ));
            continue;
        };
        if let Err(e) = &dest_or {
            item(Fate::Refused(e.to_string()));
            continue;
        }

        let occupant = std::fs::symlink_metadata(&dest).ok();
        if let Some(occupant) = &occupant {
            if overwrite == Overwrite::Refuse {
                item(Fate::AlreadyHere);
                continue;
            }
            if let Some(why) = leads_outside(&dest, root) {
                item(Fate::Refused(why));
                continue;
            }
            if occupant.is_dir() {
                item(Fate::Refused(format!(
                    "a directory is in the way at {}; chive replaces a file or a link, \
                     never a directory",
                    dest.display()
                )));
                continue;
            }
        }

        let place = Place {
            rel: path,
            root,
            dest: &dest,
        };
        let resolved = match library.resolve(call, entry.decided_by, &place, machine) {
            Err(why) => {
                item(Fate::Refused(format!("{}: {why}", call.recipe)));
                continue;
            }
            Ok(resolved) => resolved,
        };

        let in_the_way = match (&occupant, overwrite) {
            (None, _) | (Some(_), Overwrite::Refuse) => InTheWay::Nothing,
            (Some(_), Overwrite::Backup) => InTheWay::KeptAt(backup_path(&dest)),
            // A command that writes `{dest}` itself may refuse to write over
            // what is there (`ln -s`), and any command writes *through* a link
            // rather than replacing it. Either way chive has to make the room.
            (Some(occupant), Overwrite::Overwrite)
                if resolved.writes_dest || occupant.file_type().is_symlink() =>
            {
                InTheWay::AsideAt(aside_path(&dest))
            }
            (Some(_), Overwrite::Overwrite) => InTheWay::LeftForTheCommand,
        };
        match &in_the_way {
            InTheWay::KeptAt(backup) if present(backup) => {
                item(Fate::Refused(format!(
                    "a backup from an earlier restore is still at {}; replacing it would \
                     lose the only copy of what was there before. Move it, then restore again",
                    backup.display()
                )));
                continue;
            }
            InTheWay::AsideAt(aside) if present(aside) => {
                item(Fate::Refused(format!(
                    "{} is left over from an earlier restore that did not finish; it is \
                     what used to be at {}. Move it, then restore again",
                    aside.display(),
                    dest.display()
                )));
                continue;
            }
            _ => {}
        }

        let indices = resolved
            .steps
            .into_iter()
            .map(|command| {
                *step_index.entry(command.clone()).or_insert_with(|| {
                    steps.push(command);
                    steps.len() - 1
                })
            })
            .collect();
        item(Fate::Run {
            via: resolved.via,
            steps: indices,
            writes_dest: resolved.writes_dest,
            in_the_way,
        });
    }
    Plan {
        root: root.to_path_buf(),
        items,
        steps,
    }
}

/// A link in the way that points out of the root would carry a write out with
/// it: most commands write through a link rather than replace it.
fn leads_outside(dest: &Path, root: &Path) -> Option<String> {
    let is_link = std::fs::symlink_metadata(dest).is_ok_and(|m| m.file_type().is_symlink());
    if !is_link {
        return None;
    }
    let target = crate::catalog::real_path(dest);
    if target.starts_with(crate::catalog::real_path(root)) {
        return None;
    }
    Some(format!(
        "{} is a symbolic link leading outside the root, to {}; chive will not write through it",
        dest.display(),
        target.display()
    ))
}

#[derive(Debug, Clone, PartialEq, Eq)]
pub enum Outcome {
    Restored,
    AlreadyHere,
    Refused(String),
    Failed(String),
}

/// Run the plan. Every step is attempted unless everything it was for has
/// already failed or already appeared; one failure never stops the rest.
///
/// A file counts as restored only if something is at its place afterwards: a
/// command that exits 0 having produced nothing is a failure.
pub fn apply(
    plan: &Plan,
    runner: &dyn Runner,
    announce: &mut dyn FnMut(&[String]),
) -> Vec<(String, Outcome)> {
    let mut failed: HashMap<usize, String> = HashMap::new();
    // The items whose place chive emptied, and where the occupant went.
    let mut moved: HashMap<usize, &Path> = HashMap::new();

    // Everything chive does to make room happens before the first command, so
    // a refusal here leaves no recipe half-run.
    for (i, item) in plan.items.iter().enumerate() {
        let Fate::Run {
            writes_dest,
            in_the_way,
            ..
        } = &item.fate
        else {
            continue;
        };
        if let Some(to) = in_the_way.moved_to() {
            if present(to) {
                failed.insert(
                    i,
                    format!(
                        "something appeared at {} after the plan was made",
                        to.display()
                    ),
                );
                continue;
            }
            // A rename, not a copy: a link in the way stays the link it was,
            // and nothing the recipe does can write through it.
            if let Err(e) = std::fs::rename(&item.dest, to) {
                failed.insert(
                    i,
                    format!(
                        "could not move {} aside to {}: {e}",
                        item.dest.display(),
                        to.display()
                    ),
                );
                continue;
            }
            moved.insert(i, to);
        }
        let made = match item.dest.parent() {
            Some(parent) if *writes_dest => std::fs::create_dir_all(parent)
                .map_err(|e| format!("could not create {}: {e}", parent.display())),
            _ => Ok(()),
        };
        if let Err(why) = made {
            failed.insert(i, why);
        }
    }

    for (step, command) in plan.steps.iter().enumerate() {
        let argv = &command.argv;
        let users: Vec<usize> = plan
            .items
            .iter()
            .enumerate()
            .filter(|(i, item)| {
                !failed.contains_key(i)
                    && matches!(&item.fate, Fate::Run { steps, .. } if steps.contains(&step))
            })
            .map(|(i, _)| i)
            .collect();
        if users.is_empty() {
            continue;
        }
        // An earlier step can restore more than it was asked for: one clone
        // brings every file of a repository. A step that says it is only for a
        // file still missing has nothing left to do then. A file left in place
        // for the command to replace is not "restored" by still being there.
        let nothing_left = command.if_still_missing
            && users.iter().all(|i| {
                let item = &plan.items[*i];
                let left_in_place = matches!(
                    item.fate,
                    Fate::Run {
                        in_the_way: InTheWay::LeftForTheCommand,
                        ..
                    }
                );
                !left_in_place && present(&item.dest)
            });
        if nothing_left {
            continue;
        }
        announce(argv);
        let problem = match runner.run(argv) {
            Ok(out) if out.success() => None,
            Ok(out) => Some(describe_failure(argv, &out.stderr, out.code)),
            Err(e) => Some(format!("could not run {}: {e}", argv[0])),
        };
        if let Some(problem) = problem {
            for i in users {
                failed.insert(i, problem.clone());
            }
        }
    }

    plan.items
        .iter()
        .enumerate()
        .map(|(i, item)| {
            let outcome = match &item.fate {
                Fate::AlreadyHere => Outcome::AlreadyHere,
                Fate::Refused(why) => Outcome::Refused(why.clone()),
                Fate::Run { in_the_way, .. } => {
                    let problem = match failed.remove(&i) {
                        Some(why) => Some(why),
                        None if present(&item.dest) => None,
                        None => Some(format!(
                            "the commands succeeded, but nothing is at {}",
                            item.dest.display()
                        )),
                    };
                    let aside = moved.get(&i).copied();
                    match (problem, aside) {
                        (None, Some(aside)) if matches!(in_the_way, InTheWay::AsideAt(_)) => {
                            match std::fs::remove_file(aside) {
                                Ok(()) => Outcome::Restored,
                                Err(e) => Outcome::Failed(format!(
                                    "the file is restored, but what it replaced could not \
                                     be removed from {}: {e}",
                                    aside.display()
                                )),
                            }
                        }
                        (None, _) => Outcome::Restored,
                        (Some(why), Some(aside)) => {
                            Outcome::Failed(format!("{why}{}", put_back(aside, &item.dest)))
                        }
                        (Some(why), None) => Outcome::Failed(why),
                    }
                }
            };
            (item.path.clone(), outcome)
        })
        .collect()
}

/// Undo making room for a restore that failed, and say what was done. The
/// occupant goes back only into an empty place: whatever a failed command left
/// there is not chive's to delete.
fn put_back(aside: &Path, dest: &Path) -> String {
    if present(dest) {
        return format!("; what was there before is at {}", aside.display());
    }
    match std::fs::rename(aside, dest) {
        Ok(()) => String::new(),
        Err(e) => format!(
            "; what was there before is at {} and could not be put back: {e}",
            aside.display()
        ),
    }
}

fn describe_failure(argv: &[String], stderr: &str, code: Option<i32>) -> String {
    let code = code.map_or("?".to_string(), |c| c.to_string());
    let stderr = stderr.trim();
    if stderr.is_empty() {
        format!("exit code {code}: {}", argv.join(" "))
    } else {
        format!("exit code {code}: {stderr}")
    }
}

#[cfg(test)]
mod restore_tests {
    use super::*;
    use crate::library::Os;
    use crate::mark::MarkLog;
    use crate::model::{DecidedBy, Decision, FileEntry, Seen};
    use crate::runner::{Mock, Output};

    fn entry(path: &str, decision: Decision, decided_by: DecidedBy) -> FileEntry {
        FileEntry {
            path: path.into(),
            decision,
            decided_by,
            category: None,
            seen: Seen {
                present: true,
                size: 1,
                modified: None,
            },
        }
    }

    fn command(path: &str, c: &str) -> FileEntry {
        entry(
            path,
            Decision::BackedUp(RecipeCall::new("run-command", [("command", c)])),
            DecidedBy::Owner,
        )
    }

    fn package(path: &str, name: &str) -> FileEntry {
        entry(
            path,
            Decision::BackedUp(RecipeCall::new(
                "install-package",
                [("package", name), ("kind", "system"), ("manager", "dpkg")],
            )),
            DecidedBy::Chive,
        )
    }

    fn tracked(path: &str, repo: &str, file: &str) -> FileEntry {
        entry(
            path,
            Decision::BackedUp(RecipeCall::new(
                "checkout-repo",
                [
                    ("repo", repo),
                    ("file", file),
                    ("url", "https://example.com/r.git"),
                ],
            )),
            DecidedBy::Chive,
        )
    }

    fn catalog(files: Vec<FileEntry>) -> Catalog {
        Catalog::new(
            "/old/home".into(),
            "t".into(),
            "h".into(),
            files,
            MarkLog::default(),
        )
        .unwrap()
    }

    struct Box_ {
        _dir: tempfile::TempDir,
        root: PathBuf,
    }

    fn fresh_machine() -> Box_ {
        let dir = tempfile::tempdir().unwrap();
        let root = dir.path().canonicalize().unwrap();
        Box_ { _dir: dir, root }
    }

    fn plan_on(c: &Catalog, root: &Path, programs: &[&str], overwrite: Overwrite) -> Plan {
        plan_only(c, root, programs, overwrite, &[])
    }

    fn plan_only(
        c: &Catalog,
        root: &Path,
        programs: &[&str],
        overwrite: Overwrite,
        only: &[&str],
    ) -> Plan {
        let lib = Library::builtin().unwrap();
        let has = |p: &str| programs.contains(&p);
        let machine = Machine {
            os: Os::Linux,
            home: Some(root.to_path_buf()),
            has_program: &has,
        };
        let only: Vec<String> = only.iter().map(|s| s.to_string()).collect();
        plan(c, &lib, &machine, root, overwrite, &only, &[])
    }

    fn run(plan: &Plan, runner: &dyn Runner) -> Vec<(String, Outcome)> {
        apply(plan, runner, &mut |_| {})
    }

    const ALL: [&str; 4] = ["sh", "git", "sudo", "apt-get"];

    #[test]
    fn an_entry_this_machine_cannot_resolve_is_refused_in_the_plan_and_never_run() {
        let m = fresh_machine();
        let c = catalog(vec![
            package("usr/bin/rg", "ripgrep"),
            command("a.txt", "echo hi > '{dest}'"),
        ]);
        let p = plan_on(&c, &m.root, &["sh"], Overwrite::Refuse);
        let refused: Vec<_> = p.refused().map(|(i, why)| (i.path.as_str(), why)).collect();
        assert_eq!(refused.len(), 1);
        assert_eq!(refused[0].0, "usr/bin/rg");
        assert!(
            refused[0].1.starts_with("install-package: needs "),
            "{}",
            refused[0].1
        );
        assert_eq!(p.steps.len(), 1, "only the resolvable entry has a command");

        let mock = Mock::default();
        let outcomes = run(&p, &mock);
        assert_eq!(mock.recorded().len(), 1);
        assert!(mock.recorded()[0].starts_with("sh -c echo hi"));
        assert!(matches!(outcomes[0].1, Outcome::Refused(_)));
    }

    #[test]
    fn files_of_one_package_share_one_install_and_packages_come_first() {
        let m = fresh_machine();
        let c = catalog(vec![
            command("a.txt", "true"),
            package("usr/bin/rg", "ripgrep"),
            package("usr/share/man/rg.1", "ripgrep"),
            package("usr/bin/jq", "jq"),
        ]);
        let p = plan_on(&c, &m.root, &ALL, Overwrite::Refuse);
        let commands: Vec<String> = p.steps.iter().map(|s| s.argv.join(" ")).collect();
        assert_eq!(
            commands,
            [
                "sudo apt-get install --reinstall jq",
                "sudo apt-get install --reinstall ripgrep",
                "sh -c true",
            ]
        );
        assert_eq!(p.users_of(1).len(), 2);
    }

    #[test]
    fn one_clone_restores_a_whole_repository_and_the_checkouts_it_made_moot_are_skipped() {
        let m = fresh_machine();
        let c = catalog(vec![
            tracked("dotfiles/a", "dotfiles", "a"),
            tracked("dotfiles/sub/b", "dotfiles", "sub/b"),
        ]);
        let p = plan_on(&c, &m.root, &ALL, Overwrite::Refuse);
        assert_eq!(p.steps.len(), 3, "one clone, two checkouts: {:?}", p.steps);

        let root = m.root.clone();
        let mut mock = Mock::default();
        mock.on_run(move |argv| {
            if argv[1] == "clone" {
                std::fs::create_dir_all(root.join("dotfiles/sub")).unwrap();
                std::fs::write(root.join("dotfiles/a"), "a").unwrap();
                std::fs::write(root.join("dotfiles/sub/b"), "b").unwrap();
            }
            None
        });
        let outcomes = run(&p, &mock);
        assert_eq!(mock.recorded().len(), 1, "{:?}", mock.recorded());
        assert!(outcomes.iter().all(|(_, o)| *o == Outcome::Restored));
    }

    #[test]
    fn a_later_step_runs_even_when_an_earlier_one_made_the_file_unless_it_says_otherwise() {
        // Fetch, then make executable: the file exists after the first step,
        // and the second is still the recipe.
        let m = fresh_machine();
        let mut lib = Library::builtin().unwrap();
        lib.merge(
            r#"
[[recipe]]
name = "fetch-tool"
args = ["from"]
[[recipe.variant]]
steps = [
    { run = ["cp", "{from}", "{dest}"] },
    { run = ["chmod", "+x", "{dest}"] },
]
"#,
            "decl.toml",
        )
        .unwrap();
        let c = catalog(vec![entry(
            "bin/tool",
            Decision::BackedUp(RecipeCall::new("fetch-tool", [("from", "/srv/tool")])),
            DecidedBy::Declaration,
        )]);
        let has = |_: &str| true;
        let machine = Machine {
            os: Os::Linux,
            home: None,
            has_program: &has,
        };
        let p = plan(&c, &lib, &machine, &m.root, Overwrite::Refuse, &[], &[]);
        let root = m.root.clone();
        let mut mock = Mock::default();
        mock.on_run(move |argv| {
            if argv[0] == "cp" {
                std::fs::write(root.join("bin/tool"), "x").unwrap();
            }
            None
        });
        run(&p, &mock);
        assert_eq!(mock.recorded().len(), 2, "{:?}", mock.recorded());
        assert!(mock.recorded()[1].starts_with("chmod +x "));
    }

    #[test]
    fn a_file_already_here_is_left_alone_by_default() {
        let m = fresh_machine();
        std::fs::write(m.root.join("a.txt"), "PRECIOUS").unwrap();
        let c = catalog(vec![command("a.txt", "echo new > '{dest}'")]);
        let p = plan_on(&c, &m.root, &ALL, Overwrite::Refuse);
        assert_eq!(p.already_here().count(), 1);
        assert!(p.steps.is_empty());
        let mock = Mock::default();
        assert_eq!(run(&p, &mock)[0].1, Outcome::AlreadyHere);
        assert!(mock.recorded().is_empty());
        assert_eq!(
            std::fs::read_to_string(m.root.join("a.txt")).unwrap(),
            "PRECIOUS"
        );
    }

    #[test]
    #[cfg(unix)]
    fn a_dangling_link_in_the_way_counts_as_a_file_in_the_way() {
        let m = fresh_machine();
        std::os::unix::fs::symlink(m.root.join("gone"), m.root.join("a.txt")).unwrap();
        let c = catalog(vec![command("a.txt", "echo new > '{dest}'")]);
        let p = plan_on(&c, &m.root, &ALL, Overwrite::Refuse);
        assert_eq!(p.already_here().count(), 1);
    }

    #[test]
    fn backup_keeps_the_file_in_the_way_and_never_over_an_earlier_backup() {
        let m = fresh_machine();
        let dest = m.root.join("a.txt");
        std::fs::write(&dest, "ORIGINAL").unwrap();
        let c = catalog(vec![command("a.txt", "echo new > '{dest}'")]);

        let p = plan_on(&c, &m.root, &ALL, Overwrite::Backup);
        let mut mock = Mock::default();
        let writes = dest.clone();
        mock.on_run(move |_| {
            assert!(!writes.exists(), "the place is empty when the command runs");
            std::fs::write(&writes, "new").unwrap();
            None
        });
        assert_eq!(run(&p, &mock)[0].1, Outcome::Restored);
        assert_eq!(
            std::fs::read_to_string(backup_path(&dest)).unwrap(),
            "ORIGINAL"
        );

        std::fs::write(&dest, "SECOND").unwrap();
        let again = plan_on(&c, &m.root, &ALL, Overwrite::Backup);
        let (item, why) = again.refused().next().expect("refused by name");
        assert_eq!(item.path, "a.txt");
        assert!(why.contains("a backup from an earlier restore"), "{why}");
        assert!(again.steps.is_empty());
        run(&again, &mock);
        assert_eq!(
            std::fs::read_to_string(backup_path(&dest)).unwrap(),
            "ORIGINAL",
            "the only copy of the original survives"
        );
    }

    #[test]
    fn overwrite_runs_the_recipe_with_no_backup() {
        let m = fresh_machine();
        std::fs::write(m.root.join("a.txt"), "old").unwrap();
        let c = catalog(vec![command("a.txt", "echo new > '{dest}'")]);
        let p = plan_on(&c, &m.root, &ALL, Overwrite::Overwrite);
        assert_eq!(p.to_run().count(), 1);
        let mock = Mock::default();
        run(&p, &mock);
        assert_eq!(mock.recorded().len(), 1);
        assert!(!backup_path(&m.root.join("a.txt")).exists());
    }

    #[test]
    fn a_command_that_fails_leaves_the_file_that_was_in_the_way_where_it_was() {
        for policy in [Overwrite::Backup, Overwrite::Overwrite] {
            let m = fresh_machine();
            let dest = m.root.join("a.txt");
            std::fs::write(&dest, "ORIGINAL").unwrap();
            let c = catalog(vec![command("a.txt", "echo new > '{dest}'")]);
            let p = plan_on(&c, &m.root, &ALL, policy);
            let mut mock = Mock::default();
            mock.on_run(|_| Some(Output::failed(1, "no")));
            assert!(matches!(run(&p, &mock)[0].1, Outcome::Failed(_)));
            assert_eq!(std::fs::read_to_string(&dest).unwrap(), "ORIGINAL");
            let left: Vec<_> = std::fs::read_dir(&m.root).unwrap().flatten().collect();
            assert_eq!(left.len(), 1, "{policy:?}: nothing is left beside it");
        }
    }

    #[test]
    fn what_a_failed_command_left_behind_is_not_deleted_to_put_the_old_file_back() {
        let m = fresh_machine();
        let dest = m.root.join("a.txt");
        std::fs::write(&dest, "ORIGINAL").unwrap();
        let c = catalog(vec![command("a.txt", "echo new > '{dest}'")]);
        let p = plan_on(&c, &m.root, &ALL, Overwrite::Overwrite);
        let mut mock = Mock::default();
        let writes = dest.clone();
        mock.on_run(move |_| {
            std::fs::write(&writes, "HALF").unwrap();
            Some(Output::failed(1, "no"))
        });
        let outcome = run(&p, &mock).remove(0).1;
        let Outcome::Failed(why) = outcome else {
            panic!("{outcome:?}");
        };
        assert!(why.contains("what was there before is at"), "{why}");
        assert_eq!(std::fs::read_to_string(&dest).unwrap(), "HALF");
        assert_eq!(
            std::fs::read_to_string(aside_path(&dest)).unwrap(),
            "ORIGINAL"
        );
    }

    #[test]
    #[cfg(unix)]
    fn a_path_that_leaves_the_root_through_a_link_is_refused_not_followed() {
        let m = fresh_machine();
        let outside = tempfile::tempdir().unwrap();
        std::os::unix::fs::symlink(outside.path(), m.root.join("link")).unwrap();
        std::fs::write(outside.path().join("victim"), "x").unwrap();
        std::os::unix::fs::symlink(outside.path().join("victim"), m.root.join("direct")).unwrap();
        let c = catalog(vec![
            command("link/new.txt", "echo pwned > '{dest}'"),
            command("direct", "echo pwned > '{dest}'"),
        ]);
        for policy in [Overwrite::Refuse, Overwrite::Backup, Overwrite::Overwrite] {
            let p = plan_on(&c, &m.root, &ALL, policy);
            let through_dir = p.items.iter().find(|i| i.path == "link/new.txt").unwrap();
            assert!(
                matches!(&through_dir.fate, Fate::Refused(why) if why.contains("outside the root")),
                "{policy:?}: {:?}",
                through_dir.fate
            );
            let direct = p.items.iter().find(|i| i.path == "direct").unwrap();
            assert!(
                !matches!(direct.fate, Fate::Run { .. }),
                "{policy:?}: a link out of the root must never be written through"
            );
            assert!(p.steps.is_empty(), "{policy:?}");
        }
        assert!(!outside.path().join("new.txt").exists());
    }

    #[test]
    fn a_command_that_exits_zero_and_leaves_nothing_is_a_failure() {
        let m = fresh_machine();
        let c = catalog(vec![command("a.txt", "true")]);
        let p = plan_on(&c, &m.root, &ALL, Overwrite::Refuse);
        let outcomes = run(&p, &Mock::default());
        assert!(
            matches!(&outcomes[0].1, Outcome::Failed(why) if why.contains("nothing is at")),
            "{outcomes:?}"
        );
    }

    #[test]
    fn one_failure_fails_only_the_files_that_needed_it() {
        let m = fresh_machine();
        let c = catalog(vec![
            command("a.txt", "false"),
            command("sub/b.txt", "echo b > '{dest}'"),
        ]);
        let p = plan_on(&c, &m.root, &ALL, Overwrite::Refuse);
        let root = m.root.clone();
        let mut mock = Mock::default();
        mock.on_run(move |argv| {
            if argv[2] == "false" {
                Some(Output::failed(1, "boom\n"))
            } else {
                std::fs::write(root.join("sub/b.txt"), "b").unwrap();
                None
            }
        });
        let outcomes = run(&p, &mock);
        assert_eq!(
            outcomes[0],
            ("a.txt".into(), Outcome::Failed("exit code 1: boom".into()))
        );
        assert_eq!(outcomes[1], ("sub/b.txt".into(), Outcome::Restored));
    }

    #[test]
    fn the_directory_is_made_for_a_recipe_that_writes_the_file_and_not_for_a_package() {
        let m = fresh_machine();
        let c = catalog(vec![
            command("deep/er/a.txt", "echo a > '{dest}'"),
            package("usr/bin/rg", "ripgrep"),
        ]);
        let p = plan_on(&c, &m.root, &ALL, Overwrite::Refuse);
        run(&p, &Mock::default());
        assert!(m.root.join("deep/er").is_dir());
        assert!(!m.root.join("usr").exists());
    }

    #[test]
    fn a_named_path_the_archive_cannot_rebuild_is_refused_by_name() {
        let m = fresh_machine();
        let c = catalog(vec![
            command("a.txt", "true"),
            entry("hole.nef", Decision::hole(), DecidedBy::Chive),
            entry("junk", Decision::NotNeeded, DecidedBy::Owner),
        ]);
        let p = plan_only(
            &c,
            &m.root,
            &ALL,
            Overwrite::Refuse,
            &["hole.nef", "junk", "typo"],
        );
        let refused: HashMap<&str, &str> =
            p.refused().map(|(i, why)| (i.path.as_str(), why)).collect();
        assert!(refused["hole.nef"].contains("a hole"));
        assert!(refused["junk"].contains("not-needed"));
        assert_eq!(refused["typo"], "not in this archive");
        assert!(p.steps.is_empty());

        let everything = plan_on(&c, &m.root, &ALL, Overwrite::Refuse);
        assert_eq!(everything.items.len(), 1, "unnamed holes are not in a plan");
    }
}
