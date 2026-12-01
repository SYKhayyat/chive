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

/// What happens to something that occupies a file's place.
#[derive(Debug, Clone, PartialEq, Eq)]
pub enum Aside {
    /// Moved to this path and left there: `policy.restore.overwrite = "backup"`.
    Kept(PathBuf),
    /// Moved to this path for the length of the restore, and deleted once the
    /// recipe has put the file back: `overwrite`. A recipe that fails gets
    /// what it displaced put back instead.
    Dropped(PathBuf),
    /// Copied to this path and left where it is, for a recipe that does not
    /// write the file itself: a package manager replaces its own files.
    Copied(PathBuf),
}

impl Aside {
    pub fn path(&self) -> &Path {
        match self {
            Aside::Kept(p) | Aside::Dropped(p) | Aside::Copied(p) => p,
        }
    }

    /// Whether the occupant is out of the way while the recipe runs.
    fn moves(&self) -> bool {
        !matches!(self, Aside::Copied(_))
    }
}

#[derive(Debug, Clone, PartialEq, Eq)]
pub enum Fate {
    /// The recipe resolved; these commands will run for it.
    Run {
        /// Which variant was chosen, for the plan to show.
        via: String,
        /// Indices into [`Plan::steps`], in the order they run.
        steps: Vec<usize>,
        /// The recipe writes the file itself, so its directory must exist.
        writes_dest: bool,
        /// What is done with a file that is in the way.
        aside: Option<Aside>,
        /// Something is at the destination and stays there while the recipe
        /// runs, so its being there afterwards proves nothing.
        left_in_place: bool,
        /// One of the recipe's arguments is shell text.
        shell_text: bool,
    },
    AlreadyHere,
    Refused(String),
}

#[derive(Debug, Clone, PartialEq, Eq)]
pub struct Item {
    /// A package to install rather than a file to rebuild. Nothing is at
    /// `dest` to check afterwards: the manager's exit status is the answer.
    pub package: bool,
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
            .filter(|i| !i.package && matches!(i.fate, Fate::AlreadyHere))
    }

    /// Packages the archive lists that this machine already has.
    pub fn installed_already(&self) -> impl Iterator<Item = &Item> {
        self.items
            .iter()
            .filter(|i| i.package && matches!(i.fate, Fate::AlreadyHere))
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

/// What is at a file's place on the machine that restores.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum Occupant {
    Nothing,
    /// Never the file: the catalog holds no directory.
    Directory,
    /// A file or a link, which is the file whatever is in it and wherever it
    /// leads. The catalog records nothing to hold it against.
    TheFile,
}

/// An lstat, not a stat: a dangling link is a real occupant, and writing over
/// it clobbers what it is about to name. A link to a directory is a link.
pub fn occupant(p: &Path) -> Occupant {
    match std::fs::symlink_metadata(p) {
        Err(_) => Occupant::Nothing,
        Ok(found) if found.is_dir() => Occupant::Directory,
        Ok(_) => Occupant::TheFile,
    }
}

/// Whether anything at all occupies `p`, where the question is whether the
/// path is free rather than whether a file is there.
pub fn present(p: &Path) -> bool {
    occupant(p) != Occupant::Nothing
}

/// Where a file in the way is copied before it is replaced.
pub fn backup_path(dest: &Path) -> PathBuf {
    beside(dest, Overwrite::BACKUP_SUFFIX)
}

/// Where a file being replaced waits until the recipe has succeeded.
fn replaced_path(dest: &Path) -> PathBuf {
    beside(dest, ".chive-replaced")
}

fn beside(dest: &Path, suffix: &str) -> PathBuf {
    let mut name = dest.as_os_str().to_os_string();
    name.push(suffix);
    PathBuf::from(name)
}

/// What a plan is made against, besides the archive.
pub struct Terms<'t> {
    pub root: &'t Path,
    pub overwrite: Overwrite,
    /// Whether shell text the archive carries may run. An archive is a file
    /// that can say anything about who wrote it, so for one handed over from
    /// elsewhere this is a separate yes from the owner.
    pub run_shell_text: bool,
    /// The packages this machine's own managers list as installed, as
    /// (kind, name). One of these is not installed again.
    pub installed: &'t HashSet<(String, String)>,
}

/// Why shell text is not run without being asked for.
pub const SHELL_TEXT_NOT_ALLOWED: &str = "its recipe is a shell command written in the archive \
    itself. Read it, and pass --run-commands to let commands like it run";

/// Decide what restoring would do. Reads the machine, changes nothing.
///
/// `only` narrows to the named paths (empty means every backed-up entry);
/// `except` removes paths from whatever is left.
pub fn plan(
    catalog: &Catalog,
    library: &Library,
    machine: &Machine,
    terms: &Terms,
    only: &[String],
    except: &[String],
) -> Plan {
    let (root, overwrite) = (terms.root, terms.overwrite);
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

    // The software comes first, and only with the whole archive: naming files
    // asks for those files.
    for package in catalog.packages().iter().filter(|_| only.is_empty()) {
        let call = RecipeCall::new(
            library.package_recipe(&package.manager),
            [
                ("package", package.name.as_str()),
                ("kind", package.kind.as_str()),
                ("manager", package.manager.as_str()),
            ],
        );
        let label = format!("package {}", package.name);
        let here = (package.kind.clone(), package.name.clone());
        let fate = if terms.installed.contains(&here) {
            Fate::AlreadyHere
        } else {
            let place = Place {
                rel: &label,
                root,
                dest: root,
            };
            match library.resolve(&call, crate::model::DecidedBy::Chive, &place, machine) {
                Err(why) => Fate::Refused(format!("{}: {why}", call.recipe)),
                Ok(resolved) => Fate::Run {
                    via: resolved.via,
                    // The second command of a manager row repairs a file that
                    // an install left missing. A package has no file to miss.
                    steps: resolved
                        .steps
                        .into_iter()
                        .filter(|command| !command.if_still_missing)
                        .map(|command| {
                            *step_index.entry(command.clone()).or_insert_with(|| {
                                steps.push(command);
                                steps.len() - 1
                            })
                        })
                        .collect(),
                    writes_dest: false,
                    aside: None,
                    left_in_place: false,
                    shell_text: false,
                },
            }
        };
        items.push(Item {
            package: true,
            path: label,
            call: Some(call),
            dest: root.to_path_buf(),
            fate,
        });
    }

    for (path, entry) in selected {
        let dest_or = resolve_under(root, path);
        let dest = dest_or
            .as_ref()
            .cloned()
            .unwrap_or_else(|_| root.join(path));
        let call = entry.and_then(|e| e.recipe()).cloned();
        let mut item = |fate: Fate| {
            items.push(Item {
                package: false,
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

        let at_place = occupant(&dest);
        if at_place == Occupant::TheFile && overwrite == Overwrite::Refuse {
            item(Fate::AlreadyHere);
            continue;
        }
        let place = Place {
            rel: path,
            root,
            dest: &dest,
        };
        let resolved = match library.resolve(call, entry.decided_by, &place, machine) {
            Ok(resolved) => resolved,
            Err(why) => {
                // A declaration that decided the entry and is not loaded here
                // is the likeliest reason, and the owner can only load it if
                // told which one it was.
                let load = entry
                    .declaration
                    .as_ref()
                    .filter(|_| library.binding_for(path).is_none())
                    .map(|d| {
                        format!(
                            ". The declaration {d} decided this entry on the machine that \
                             was scanned; load it here with `--declare {d}`"
                        )
                    })
                    .unwrap_or_default();
                item(Fate::Refused(format!("{}: {why}{load}", call.recipe)));
                continue;
            }
        };
        if resolved.shell_text && !terms.run_shell_text {
            item(Fate::Refused(format!(
                "{}: {SHELL_TEXT_NOT_ALLOWED}",
                call.recipe
            )));
            continue;
        }
        let aside = match in_the_way(&dest, root, overwrite, resolved.writes_dest, at_place) {
            Ok(aside) => aside,
            Err(why) => {
                item(Fate::Refused(why));
                continue;
            }
        };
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
            left_in_place: at_place != Occupant::Nothing
                && !aside.as_ref().is_some_and(Aside::moves),
            aside,
            shell_text: resolved.shell_text,
        });
    }
    Plan {
        root: root.to_path_buf(),
        items,
        steps,
    }
}

/// What to do with whatever occupies `dest`, or why the entry is refused.
///
/// A recipe that writes the file itself gets a clear place to write: what was
/// there is moved, never written over or through, so nothing a failed recipe
/// did is in the way of putting it back. A recipe that does not write the file
/// — a package manager — is left to replace its own files.
///
/// A directory is moved whole or not at all. Deleting one, or leaving it for a
/// command to write into, would take or change everything under it.
fn in_the_way(
    dest: &Path,
    root: &Path,
    overwrite: Overwrite,
    writes_dest: bool,
    at_place: Occupant,
) -> Result<Option<Aside>, String> {
    let directory = match at_place {
        Occupant::Nothing => return Ok(None),
        Occupant::Directory => true,
        Occupant::TheFile => false,
    };
    let free = |path: PathBuf, what: &str| {
        if present(&path) {
            return Err(format!(
                "{what} is still at {}; replacing it would lose the only copy of what was \
                 there before. Move it, then restore again",
                path.display()
            ));
        }
        Ok(path)
    };
    let kept = || {
        free(backup_path(dest), "a backup from an earlier restore")
            .map(|aside| Some(Aside::Kept(aside)))
    };
    let is_link = std::fs::symlink_metadata(dest).is_ok_and(|m| m.file_type().is_symlink());
    match (overwrite, writes_dest) {
        (Overwrite::Refuse, _) if directory => Err(format!(
            "{} is a directory, and a directory is not the file. policy.restore.overwrite = \
             \"refuse\" leaves it where it is: move it out of the way, or set \"backup\" to have \
             it moved aside, then restore again",
            dest.display()
        )),
        (Overwrite::Refuse, _) => Ok(None),
        (Overwrite::Overwrite, _) if directory => Err(format!(
            "{} is a directory, and chive does not delete directories. Move it out of the way, \
             or set policy.restore.overwrite = \"backup\" to have it moved aside",
            dest.display()
        )),
        (Overwrite::Backup, true) => kept(),
        // A link in the way is moved as the link it is. Copying it would follow
        // it, so the backup would hold the target's text, and a package manager
        // would write through the link into a file the owner made themselves.
        (Overwrite::Backup, false) if is_link || directory => kept(),
        (Overwrite::Backup, false) => {
            leads_outside(dest, root)?;
            Ok(Some(Aside::Copied(free(
                backup_path(dest),
                "a backup from an earlier restore",
            )?)))
        }
        (Overwrite::Overwrite, true) => Ok(Some(Aside::Dropped(free(
            replaced_path(dest),
            "what an interrupted restore set aside",
        )?))),
        (Overwrite::Overwrite, false) => {
            leads_outside(dest, root)?;
            Ok(None)
        }
    }
}

/// A link in the way that points out of the root would carry a write out with
/// it, where the occupant is left in place for a command to write over.
fn leads_outside(dest: &Path, root: &Path) -> Result<(), String> {
    let is_link = std::fs::symlink_metadata(dest).is_ok_and(|m| m.file_type().is_symlink());
    if !is_link {
        return Ok(());
    }
    let target = crate::catalog::real_path(dest);
    if target.starts_with(crate::catalog::real_path(root)) {
        return Ok(());
    }
    Err(format!(
        "{} is a symbolic link leading outside the root, to {}; chive will not write through it",
        dest.display(),
        target.display()
    ))
}

#[derive(Debug, Clone, PartialEq, Eq)]
pub enum Outcome {
    Restored,
    /// A package's install command succeeded.
    Installed,
    /// A link is back, and what it points at is not there (yet).
    RestoredDangling(String),
    AlreadyHere,
    Refused(String),
    Failed(String),
}

/// Run the plan. Every step is attempted unless everything it was for has
/// already failed or already appeared; one failure never stops the rest.
///
/// A file counts as restored only if it is at its place afterwards: a command
/// that exits 0 having produced nothing there, or a directory, is a failure.
pub fn apply(
    plan: &Plan,
    runner: &dyn Runner,
    announce: &mut dyn FnMut(&[String]),
) -> Vec<(String, Outcome)> {
    let mut failed: HashMap<usize, String> = HashMap::new();

    // Everything chive does to make room happens before the first command, so
    // a refusal here leaves no recipe half-run.
    for (i, item) in plan.items.iter().enumerate() {
        let Fate::Run {
            writes_dest, aside, ..
        } = &item.fate
        else {
            continue;
        };
        if let Some(aside) = aside {
            if let Err(why) = set_aside(&item.dest, aside) {
                failed.insert(i, why);
                continue;
            }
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
        // file still missing has nothing left to do then. A file that was in
        // the way from the start is not "restored" by still being there.
        let nothing_left = command.if_still_missing
            && users.iter().all(|i| {
                let item = &plan.items[*i];
                matches!(
                    item.fate,
                    Fate::Run {
                        left_in_place: false,
                        ..
                    }
                ) && occupant(&item.dest) == Occupant::TheFile
            });
        if nothing_left {
            continue;
        }
        announce(argv);
        let problem = match runner.run_live(argv) {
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
                Fate::Run { aside, .. } => {
                    let problem = match failed.remove(&i) {
                        Some(why) => Some(why),
                        None if item.package => return (item.path.clone(), Outcome::Installed),
                        None => match occupant(&item.dest) {
                            Occupant::TheFile => None,
                            Occupant::Nothing => Some(format!(
                                "the commands succeeded, but nothing is at {}",
                                item.dest.display()
                            )),
                            Occupant::Directory => Some(format!(
                                "the commands succeeded, but a directory is at {}, and a \
                                 directory is not the file",
                                item.dest.display()
                            )),
                        },
                    };
                    match problem {
                        Some(why) => Outcome::Failed(match aside {
                            Some(aside) => format!("{why}; {}", put_back(&item.dest, aside)),
                            None => why,
                        }),
                        None => {
                            if let Some(Aside::Dropped(waiting)) = aside {
                                let _ = std::fs::remove_file(waiting);
                            }
                            match dangling_target(&item.dest) {
                                Some(target) => Outcome::RestoredDangling(target),
                                None => Outcome::Restored,
                            }
                        }
                    }
                }
            };
            (item.path.clone(), outcome)
        })
        .collect()
}

/// Get what occupies `dest` out of the recipe's way, or keep a copy of it.
fn set_aside(dest: &Path, aside: &Aside) -> Result<(), String> {
    let to = aside.path();
    if present(to) {
        return Err(format!(
            "something appeared at {} after the plan was made",
            to.display()
        ));
    }
    let done = match aside {
        Aside::Kept(_) | Aside::Dropped(_) => std::fs::rename(dest, to),
        Aside::Copied(_) => std::fs::copy(dest, to).map(|_| ()),
    };
    done.map_err(|e| {
        format!(
            "could not {} {} to {}: {e}",
            if aside.moves() { "move" } else { "copy" },
            dest.display(),
            to.display()
        )
    })
}

/// The recipe failed: return what it displaced, and say what became of it.
fn put_back(dest: &Path, aside: &Aside) -> String {
    let waiting = aside.path();
    if !aside.moves() {
        return match std::fs::remove_file(waiting) {
            Ok(()) => "what was there is untouched".to_string(),
            Err(_) => format!("a copy of what was there is at {}", waiting.display()),
        };
    }
    if !present(waiting) {
        return "nothing had been moved out of its way".to_string();
    }
    if present(dest) {
        // Whatever the recipe left is not what was asked for, and is not
        // chive's to delete either.
        return format!(
            "what was there before is at {}, and what the failed recipe left is still at {}",
            waiting.display(),
            dest.display()
        );
    }
    match std::fs::rename(waiting, dest) {
        Ok(()) => "what was there before has been put back".to_string(),
        Err(e) => format!(
            "what was there before is at {} and could not be put back: {e}",
            waiting.display()
        ),
    }
}

/// Where `dest` points, if it is a link to nothing.
fn dangling_target(dest: &Path) -> Option<String> {
    let target = std::fs::read_link(dest).ok()?;
    (std::fs::metadata(dest).is_err()).then(|| target.to_string_lossy().into_owned())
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
            declaration: None,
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
                    ("branch", "main"),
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
            is_root: false,
            has_program: &has,
        };
        let only: Vec<String> = only.iter().map(|s| s.to_string()).collect();
        let terms = Terms {
            root,
            overwrite,
            run_shell_text: true,
            installed: &HashSet::new(),
        };
        plan(c, &lib, &machine, &terms, &only, &[])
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
                "sudo apt-get install -y --reinstall jq",
                "sudo apt-get install -y --reinstall ripgrep",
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
            is_root: false,
            has_program: &has,
        };
        let terms = Terms {
            root: &m.root,
            overwrite: Overwrite::Refuse,
            run_shell_text: true,
            installed: &HashSet::new(),
        };
        let p = plan(&c, &lib, &machine, &terms, &[], &[]);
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

    /// A shell that does what `echo new > <dest>` does, or fails.
    fn shell_writing(dest: &Path, works: bool) -> Mock {
        let dest = dest.to_path_buf();
        let mut mock = Mock::default();
        mock.on_run(move |_| {
            if works {
                std::fs::write(&dest, "new").unwrap();
                None
            } else {
                Some(Output::failed(7, "it did not work"))
            }
        });
        mock
    }

    #[test]
    fn backup_moves_what_is_in_the_way_aside_and_never_over_an_earlier_backup() {
        let m = fresh_machine();
        let dest = m.root.join("a.txt");
        std::fs::write(&dest, "ORIGINAL").unwrap();
        let c = catalog(vec![command("a.txt", "echo new > '{dest}'")]);

        let p = plan_on(&c, &m.root, &ALL, Overwrite::Backup);
        let mock = shell_writing(&dest, true);
        assert_eq!(run(&p, &mock)[0].1, Outcome::Restored);
        assert_eq!(std::fs::read_to_string(&dest).unwrap(), "new");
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
    fn overwrite_replaces_the_file_and_keeps_nothing() {
        let m = fresh_machine();
        let dest = m.root.join("a.txt");
        std::fs::write(&dest, "old").unwrap();
        let c = catalog(vec![command("a.txt", "echo new > '{dest}'")]);
        let p = plan_on(&c, &m.root, &ALL, Overwrite::Overwrite);
        assert_eq!(run(&p, &shell_writing(&dest, true))[0].1, Outcome::Restored);
        assert_eq!(std::fs::read_to_string(&dest).unwrap(), "new");
        let left: Vec<_> = std::fs::read_dir(&m.root).unwrap().flatten().collect();
        assert_eq!(left.len(), 1, "{left:?}");
    }

    #[test]
    fn a_recipe_that_fails_gets_what_it_displaced_put_back() {
        for policy in [Overwrite::Backup, Overwrite::Overwrite] {
            let m = fresh_machine();
            let dest = m.root.join("a.txt");
            std::fs::write(&dest, "the only copy").unwrap();
            let c = catalog(vec![command("a.txt", "echo new > '{dest}'")]);
            let p = plan_on(&c, &m.root, &ALL, policy);
            let outcome = run(&p, &shell_writing(&dest, false)).remove(0).1;
            assert!(
                matches!(&outcome, Outcome::Failed(why) if why.contains("put back")),
                "{policy:?}: {outcome:?}"
            );
            assert_eq!(std::fs::read_to_string(&dest).unwrap(), "the only copy");
            let left: Vec<_> = std::fs::read_dir(&m.root).unwrap().flatten().collect();
            assert_eq!(left.len(), 1, "{policy:?}: {left:?}");
        }
    }

    #[test]
    fn a_recipe_that_does_not_write_the_file_leaves_it_for_the_manager_to_replace() {
        let m = fresh_machine();
        let dest = m.root.join("usr/bin/rg");
        std::fs::create_dir_all(dest.parent().unwrap()).unwrap();
        std::fs::write(&dest, "old binary").unwrap();
        let c = catalog(vec![package("usr/bin/rg", "ripgrep")]);
        let p = plan_on(&c, &m.root, &ALL, Overwrite::Backup);
        assert!(matches!(
            &p.items[0].fate,
            Fate::Run {
                aside: Some(Aside::Copied(_)),
                left_in_place: true,
                ..
            }
        ));
        run(&p, &Mock::default());
        assert_eq!(std::fs::read_to_string(&dest).unwrap(), "old binary");
        assert_eq!(
            std::fs::read_to_string(backup_path(&dest)).unwrap(),
            "old binary"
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
            // A link in the way is moved like any other occupant, so the
            // recipe writes a new file and never through the link.
            let direct = p.items.iter().find(|i| i.path == "direct").unwrap();
            match policy {
                Overwrite::Refuse => assert_eq!(direct.fate, Fate::AlreadyHere),
                _ => assert!(
                    matches!(&direct.fate, Fate::Run { aside: Some(a), .. } if a.moves()),
                    "{policy:?}: {:?}",
                    direct.fate
                ),
            }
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
    #[cfg(unix)]
    fn only_nothing_and_a_directory_are_not_the_file() {
        use std::os::unix::fs::symlink;
        let m = fresh_machine();
        let at = |name: &str| m.root.join(name);
        std::fs::create_dir(at("directory")).unwrap();
        std::fs::write(at("file"), "anything").unwrap();
        std::fs::write(at("empty"), "").unwrap();
        symlink("file", at("link-to-a-file")).unwrap();
        symlink("directory", at("link-to-a-directory")).unwrap();
        symlink("gone", at("link-to-nothing")).unwrap();

        assert_eq!(occupant(&at("nothing")), Occupant::Nothing);
        assert_eq!(occupant(&at("directory")), Occupant::Directory);
        for the_file in [
            "file",
            "empty",
            "link-to-a-file",
            "link-to-a-directory",
            "link-to-nothing",
        ] {
            assert_eq!(occupant(&at(the_file)), Occupant::TheFile, "{the_file}");
        }
    }

    #[test]
    fn a_step_for_a_file_still_missing_runs_when_only_a_directory_is_at_its_place() {
        let m = fresh_machine();
        let c = catalog(vec![tracked("dotfiles/a", "dotfiles", "a")]);
        let p = plan_on(&c, &m.root, &ALL, Overwrite::Refuse);
        let root = m.root.clone();
        let mut mock = Mock::default();
        mock.on_run(move |argv| {
            if argv[1] == "clone" {
                std::fs::create_dir_all(root.join("dotfiles/a")).unwrap();
            }
            None
        });
        let outcomes = run(&p, &mock);
        assert_eq!(mock.recorded().len(), 2, "{:?}", mock.recorded());
        assert!(
            matches!(&outcomes[0].1, Outcome::Failed(why) if why.contains("a directory is at")),
            "{outcomes:?}"
        );
    }

    #[test]
    fn backup_moves_a_directory_aside_whole_for_a_recipe_that_does_not_write_the_file() {
        let m = fresh_machine();
        let dest = m.root.join("usr/bin/rg");
        std::fs::create_dir_all(&dest).unwrap();
        std::fs::write(dest.join("precious"), "x").unwrap();
        let c = catalog(vec![package("usr/bin/rg", "ripgrep")]);
        let p = plan_on(&c, &m.root, &ALL, Overwrite::Backup);
        assert!(
            matches!(
                &p.items[0].fate,
                Fate::Run {
                    aside: Some(Aside::Kept(_)),
                    left_in_place: false,
                    ..
                }
            ),
            "{:?}",
            p.items[0].fate
        );
        assert_eq!(run(&p, &shell_writing(&dest, true))[0].1, Outcome::Restored);
        assert_eq!(
            std::fs::read_to_string(backup_path(&dest).join("precious")).unwrap(),
            "x"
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
            entry("junk", Decision::kept(), DecidedBy::Owner),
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
