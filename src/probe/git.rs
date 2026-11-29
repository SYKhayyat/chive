//! A file a git work tree tracks is rebuilt by cloning the repository, or by
//! checking the file out of one that is already there.

use std::cell::RefCell;
use std::collections::{HashMap, HashSet};
use std::path::{Path, PathBuf};

use super::Answer;
use crate::model::RecipeCall;
use crate::runner::{Runner, run_words};

/// What git said about one work tree. Asked once per scan, not once per file:
/// a home directory holds whole checkouts, and a process per file is the
/// difference between a scan that finishes and one nobody waits for.
struct Repo {
    /// In the index: git has been told about these.
    tracked: HashSet<String>,
    /// Untracked and matched by an ignore rule. A directory ends in `/` and
    /// stands for everything below it.
    ignored: Ignored,
    /// What a clone would bring, or why nothing says what it would.
    pushed: std::result::Result<Pushed, String>,
}

#[derive(Default)]
struct Ignored {
    files: HashSet<String>,
    dirs: Vec<String>,
}

impl Ignored {
    fn holds(&self, file: &str) -> bool {
        self.files.contains(file) || self.dirs.iter().any(|d| file.starts_with(d.as_str()))
    }
}

/// The branch on a remote that this work tree follows. Its tree is what a
/// clone of that branch produces, which is the only thing a recipe can promise.
struct Pushed {
    /// As git spells it, e.g. `origin/main`.
    upstream: String,
    url: String,
    branch: String,
    tree: HashSet<String>,
    /// Paths whose work-tree content is not the pushed content.
    changed: HashSet<String>,
}

/// Where one file stands with the repositories around it.
pub enum Standing {
    /// A clone brings it back exactly as it is.
    Pushed(RecipeCall),
    /// Git knows the file, but a clone would not bring this content back.
    Short(String),
    Untracked {
        ignored: bool,
    },
    Outside,
    /// A work tree is there and nothing could be learned from it.
    Unknown(String),
}

pub struct GitProber<'a> {
    recipe: String,
    runner: &'a dyn Runner,
    scan_root: &'a Path,
    has_git: bool,
    /// Directory to the nearest work-tree root at or above it.
    nearest: RefCell<HashMap<PathBuf, Option<PathBuf>>>,
    /// Work-tree root to what git listed there; `None` when git would not say.
    repos: RefCell<HashMap<PathBuf, Option<Repo>>>,
}

impl<'a> GitProber<'a> {
    pub fn new(recipe: &str, runner: &'a dyn Runner, scan_root: &'a Path) -> Self {
        GitProber {
            recipe: recipe.to_string(),
            runner,
            scan_root,
            has_git: runner.has_program("git"),
            nearest: RefCell::default(),
            repos: RefCell::default(),
        }
    }

    pub fn ask(&self, abs: &Path) -> Answer {
        Self::answer(self.standing(abs, true))
    }

    pub fn answer(standing: Standing) -> Answer {
        match standing {
            Standing::Pushed(call) => Answer::Claim(call),
            Standing::Short(why) | Standing::Unknown(why) => Answer::Decline(why),
            Standing::Outside => Answer::Decline("not inside a git work tree".into()),
            Standing::Untracked { ignored: true } => Answer::Decline(
                "inside a git work tree, and ignored by it (.gitignore): git will never hold it"
                    .into(),
            ),
            Standing::Untracked { ignored: false } => Answer::Decline(
                "inside a git work tree, but untracked: git has not been told about it".into(),
            ),
        }
    }

    /// `here` is whether the file is on disk. One that is not cannot differ
    /// from what is pushed: the question is only whether a clone holds it.
    pub fn standing(&self, abs: &Path, here: bool) -> Standing {
        let mut dir = abs.parent().map(Path::to_path_buf);
        let mut innermost: Option<Standing> = None;
        // A file a nested checkout does not track may still be tracked by the
        // repository around it, so the walk continues past a miss.
        while let Some(root) = dir.as_deref().and_then(|d| self.nearest_work_tree(d)) {
            if !self.has_git {
                return Standing::Unknown(
                    "inside a git work tree, but git is not on this machine to ask".into(),
                );
            }
            match self.in_repo(&root, abs, here) {
                found @ (Standing::Pushed(_) | Standing::Short(_)) => return found,
                miss => {
                    innermost.get_or_insert(miss);
                }
            }
            dir = root.parent().map(Path::to_path_buf);
        }
        innermost.unwrap_or(Standing::Outside)
    }

    fn in_repo(&self, repo_root: &Path, abs: &Path, here: bool) -> Standing {
        if !self.repos.borrow().contains_key(repo_root) {
            let listed = self.list(repo_root);
            self.repos
                .borrow_mut()
                .insert(repo_root.to_path_buf(), listed);
        }
        let repos = self.repos.borrow();
        let (Some(Some(repo)), Ok(file)) = (
            repos.get(repo_root),
            abs.strip_prefix(repo_root).map(portable),
        ) else {
            return Standing::Unknown(format!(
                "inside a git work tree, but git could not list what {} tracks",
                repo_root.display()
            ));
        };
        let known = repo.tracked.contains(&file)
            || repo.pushed.as_ref().is_ok_and(|p| p.tree.contains(&file));
        if !known {
            return Standing::Untracked {
                ignored: repo.ignored.holds(&file),
            };
        }
        let pushed = match &repo.pushed {
            Ok(pushed) => pushed,
            Err(why) => return Standing::Short(why.clone()),
        };
        if !pushed.tree.contains(&file) {
            return Standing::Short(format!(
                "git tracks it, but it is not in any commit pushed to {}",
                pushed.upstream
            ));
        }
        if here && pushed.changed.contains(&file) {
            return Standing::Short(format!(
                "git tracks it, but it differs from what is pushed to {} \
                 (uncommitted or unpushed changes)",
                pushed.upstream
            ));
        }
        let Ok(rel) = repo_root.strip_prefix(self.scan_root) else {
            return Standing::Short(format!(
                "tracked by the repository at {}, which is above the scanned tree; \
                 a restore could not put that repository anywhere",
                repo_root.display()
            ));
        };
        let repo_arg = match portable(rel) {
            empty if empty.is_empty() => ".".to_string(),
            below => below,
        };
        Standing::Pushed(RecipeCall::new(
            &self.recipe,
            [
                ("repo", repo_arg),
                ("file", file),
                ("url", pushed.url.clone()),
                ("branch", pushed.branch.clone()),
            ],
        ))
    }

    fn nearest_work_tree(&self, dir: &Path) -> Option<PathBuf> {
        let mut visited = Vec::new();
        let mut probe = Some(dir);
        let mut found = None;
        while let Some(d) = probe {
            if let Some(known) = self.nearest.borrow().get(d) {
                found = known.clone();
                break;
            }
            visited.push(d.to_path_buf());
            // `.git` is a directory in a checkout and a file in a worktree or
            // submodule.
            if d.join(".git").exists() {
                found = Some(d.to_path_buf());
                break;
            }
            probe = d.parent();
        }
        let mut memo = self.nearest.borrow_mut();
        for d in visited {
            memo.insert(d, found.clone());
        }
        found
    }

    fn git(&self, at: &str, args: &[&str]) -> Option<String> {
        let mut argv = vec!["git", "-C", at];
        argv.extend_from_slice(args);
        run_words(self.runner, &argv)
            .ok()
            .filter(|out| out.success())
            .map(|out| out.stdout)
    }

    fn list(&self, repo_root: &Path) -> Option<Repo> {
        let at = repo_root.to_str()?;
        let tracked = nul_separated(&self.git(at, &["ls-files", "-z"])?);
        let mut ignored = Ignored::default();
        let others = self.git(
            at,
            &[
                "ls-files",
                "-z",
                "--others",
                "--ignored",
                "--exclude-standard",
                "--directory",
            ],
        );
        for path in nul_separated(&others.unwrap_or_default()) {
            if path.ends_with('/') {
                ignored.dirs.push(path);
            } else {
                ignored.files.insert(path);
            }
        }
        Some(Repo {
            tracked,
            ignored,
            pushed: self.pushed(at),
        })
    }

    fn pushed(&self, at: &str) -> std::result::Result<Pushed, String> {
        let remotes: Vec<String> = self
            .git(at, &["remote"])
            .unwrap_or_default()
            .lines()
            .map(|l| l.trim().to_string())
            .filter(|l| !l.is_empty())
            .collect();
        if remotes.is_empty() {
            return Err(
                "git tracks it, but the repository has no remote: a clone on another \
                 machine would have nowhere to come from"
                    .into(),
            );
        }
        // The branch being worked on, else the remote's own default: either
        // names a commit the remote is known to hold.
        let upstream = self
            .git(
                at,
                &[
                    "rev-parse",
                    "--abbrev-ref",
                    "--symbolic-full-name",
                    "@{upstream}",
                ],
            )
            .or_else(|| {
                self.git(
                    at,
                    &["symbolic-ref", "-q", "--short", "refs/remotes/origin/HEAD"],
                )
            })
            .map(|s| s.trim().to_string())
            .filter(|s| !s.is_empty())
            .ok_or_else(|| {
                "git tracks it, but the branch being worked on follows no branch on a \
                 remote, so nothing says which pushed commit holds it (push it with \
                 `git push -u`)"
                    .to_string()
            })?;
        let remote = remotes
            .iter()
            .filter(|r| upstream.starts_with(&format!("{r}/")))
            .max_by_key(|r| r.len())
            .ok_or_else(|| format!("git tracks it, but {upstream} is not on any remote"))?;
        let branch = upstream[remote.len() + 1..].to_string();
        let url = self
            .git(at, &["remote", "get-url", remote])
            .map(|s| s.trim().to_string())
            .filter(|s| !s.is_empty())
            .ok_or_else(|| format!("git tracks it, but the remote `{remote}` has no URL"))?;
        let tree = self
            .git(at, &["ls-tree", "-r", "-z", "--name-only", &upstream])
            .ok_or_else(|| format!("git tracks it, but git could not read {upstream}"))?;
        let changed = self
            .git(
                at,
                &["diff", "--name-only", "--no-renames", "-z", &upstream, "--"],
            )
            .ok_or_else(|| {
                format!("git tracks it, but git could not compare the work tree with {upstream}")
            })?;
        Ok(Pushed {
            upstream,
            url,
            branch,
            tree: nul_separated(&tree),
            changed: nul_separated(&changed),
        })
    }
}

fn nul_separated(text: &str) -> HashSet<String> {
    text.split('\0')
        .filter(|f| !f.is_empty())
        .map(str::to_string)
        .collect()
}

/// A path as a catalog spells it: `/`-separated on every platform.
fn portable(path: &Path) -> String {
    let text = path.to_string_lossy();
    if cfg!(windows) {
        text.replace('\\', "/")
    } else {
        text.into_owned()
    }
}

#[cfg(test)]
mod git_prober_tests {
    use super::*;
    use crate::runner::{Mock, Output};

    fn repo_at(root: &Path, rel: &str) {
        std::fs::create_dir_all(root.join(rel).join(".git")).unwrap();
    }

    fn touch(root: &Path, rel: &str) -> PathBuf {
        let p = root.join(rel);
        std::fs::create_dir_all(p.parent().unwrap()).unwrap();
        std::fs::write(&p, "").unwrap();
        p
    }

    /// A git whose every work tree tracks `files`, all of them pushed to
    /// `origin/main` at `url` and unchanged. No `url` means no remote at all.
    fn git(files: &'static [&'static str], url: Option<&'static str>) -> Mock {
        git_with(files, files, &[], url)
    }

    fn git_with(
        tracked: &'static [&'static str],
        pushed: &'static [&'static str],
        changed: &'static [&'static str],
        url: Option<&'static str>,
    ) -> Mock {
        let mut mock = Mock::with_programs(&["git"]);
        mock.on_run(move |argv| {
            let has = |word: &str| argv.iter().any(|a| a == word);
            Some(if has("ls-files") && has("--others") {
                Output::ok("junk.log\0out/\0")
            } else if has("ls-files") {
                Output::ok(&tracked.join("\0"))
            } else if has("get-url") {
                Output::ok(&format!("{}\n", url?))
            } else if has("remote") {
                Output::ok(if url.is_some() { "origin\n" } else { "" })
            } else if has("rev-parse") {
                Output::ok("origin/main\n")
            } else if has("ls-tree") {
                Output::ok(&pushed.join("\0"))
            } else if has("diff") {
                Output::ok(&changed.join("\0"))
            } else {
                return None;
            })
        });
        mock
    }

    fn claim(answer: Answer) -> RecipeCall {
        match answer {
            Answer::Claim(call) => call,
            Answer::Decline(why) => panic!("declined: {why}"),
        }
    }

    fn decline(answer: Answer) -> String {
        match answer {
            Answer::Decline(why) => why,
            Answer::Claim(call) => panic!("claimed: {call}"),
        }
    }

    const URL: Option<&str> = Some("https://example.com/d.git");

    #[test]
    fn a_pushed_file_is_claimed_with_its_repository_file_url_and_branch() {
        let dir = tempfile::tempdir().unwrap();
        let root = dir.path().canonicalize().unwrap();
        repo_at(&root, "dotfiles");
        let f = touch(&root, "dotfiles/nested/deep.toml");
        let mock = git(&["nested/deep.toml"], URL);
        let call = claim(GitProber::new("checkout-repo", &mock, &root).ask(&f));
        assert_eq!(call.recipe, "checkout-repo");
        assert_eq!(call.args["repo"], "dotfiles");
        assert_eq!(call.args["file"], "nested/deep.toml");
        assert_eq!(call.args["url"], "https://example.com/d.git");
        assert_eq!(call.args["branch"], "main");
    }

    #[test]
    fn a_repository_with_no_remote_claims_nothing() {
        let dir = tempfile::tempdir().unwrap();
        let root = dir.path().canonicalize().unwrap();
        repo_at(&root, "proj");
        let f = touch(&root, "proj/a");
        let mock = git(&["a"], None);
        let why = decline(GitProber::new("checkout-repo", &mock, &root).ask(&f));
        assert!(why.contains("has no remote"), "{why}");
    }

    #[test]
    fn a_tracked_file_a_clone_would_not_bring_back_as_it_is_says_which_way_it_falls_short() {
        let dir = tempfile::tempdir().unwrap();
        let root = dir.path().canonicalize().unwrap();
        repo_at(&root, "proj");
        let local = touch(&root, "proj/local");
        let edited = touch(&root, "proj/edited");
        let mock = git_with(&["local", "edited"], &["edited"], &["edited"], URL);
        let prober = GitProber::new("checkout-repo", &mock, &root);
        assert!(decline(prober.ask(&local)).contains("not in any commit pushed to origin/main"));
        assert!(decline(prober.ask(&edited)).contains("differs from what is pushed"));
    }

    #[test]
    fn a_file_that_is_gone_is_still_claimed_while_the_pushed_branch_holds_it() {
        let dir = tempfile::tempdir().unwrap();
        let root = dir.path().canonicalize().unwrap();
        repo_at(&root, "proj");
        // git reports a deleted file as changed and no longer lists it.
        let mock = git_with(&[], &["gone"], &["gone"], URL);
        let prober = GitProber::new("checkout-repo", &mock, &root);
        let gone = root.join("proj/gone");
        assert!(matches!(prober.standing(&gone, false), Standing::Pushed(_)));
        assert!(matches!(
            prober.standing(&root.join("proj/never"), false),
            Standing::Untracked { .. }
        ));
    }

    #[test]
    fn the_scanned_directory_being_the_repository_is_recorded_as_dot() {
        let dir = tempfile::tempdir().unwrap();
        let root = dir.path().canonicalize().unwrap();
        repo_at(&root, "");
        let f = touch(&root, "a");
        let mock = git(&["a"], URL);
        let call = claim(GitProber::new("checkout-repo", &mock, &root).ask(&f));
        assert_eq!(call.args["repo"], ".");
    }

    #[test]
    fn each_way_of_not_being_tracked_has_its_own_reason() {
        let dir = tempfile::tempdir().unwrap();
        let root = dir.path().canonicalize().unwrap();
        repo_at(&root, "proj");
        let untracked = touch(&root, "proj/scratch.txt");
        let ignored_file = touch(&root, "proj/junk.log");
        let ignored_dir = touch(&root, "proj/out/deep/a.o");
        let loose = touch(&root, "loose/notes.txt");

        let mock = git(&["a"], URL);
        let prober = GitProber::new("checkout-repo", &mock, &root);
        assert!(decline(prober.ask(&untracked)).contains("untracked"));
        assert!(decline(prober.ask(&ignored_file)).contains("ignored"));
        assert!(decline(prober.ask(&ignored_dir)).contains("ignored"));
        assert_eq!(decline(prober.ask(&loose)), "not inside a git work tree");

        let no_git = Mock::default();
        let prober = GitProber::new("checkout-repo", &no_git, &root);
        assert!(decline(prober.ask(&untracked)).contains("git is not on this machine"));

        let mut broken = Mock::with_programs(&["git"]);
        broken.on_run(|_| Some(Output::failed(128, "fatal: not a git repository")));
        let prober = GitProber::new("checkout-repo", &broken, &root);
        assert!(decline(prober.ask(&untracked)).contains("could not list"));
    }

    #[test]
    fn a_repository_above_the_scanned_tree_is_declined_and_says_why() {
        let dir = tempfile::tempdir().unwrap();
        let outer = dir.path().canonicalize().unwrap();
        repo_at(&outer, "");
        let f = touch(&outer, "sub/a");
        let scan_root = outer.join("sub");
        let mock = git(&["sub/a"], URL);
        let why = decline(GitProber::new("checkout-repo", &mock, &scan_root).ask(&f));
        assert!(why.contains("above the scanned tree"), "{why}");
    }

    #[test]
    fn git_is_asked_once_per_work_tree_however_many_files_it_holds() {
        let dir = tempfile::tempdir().unwrap();
        let root = dir.path().canonicalize().unwrap();
        repo_at(&root, "proj");
        let files: Vec<PathBuf> = (0..40)
            .map(|i| touch(&root, &format!("proj/d{}/f{i}", i % 4)))
            .collect();
        let mock = git(&["d0/f0"], URL);
        let prober = GitProber::new("checkout-repo", &mock, &root);
        for f in &files {
            prober.ask(f);
        }
        assert_eq!(
            mock.recorded().len(),
            7,
            "a fixed handful of questions per work tree, not one per file: {:?}",
            mock.recorded()
        );
    }
}
