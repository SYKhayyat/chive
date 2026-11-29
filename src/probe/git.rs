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
    tracked: HashSet<String>,
    url: Option<String>,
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
        let mut dir = abs.parent().map(Path::to_path_buf);
        let mut saw_work_tree = false;
        let mut unreadable: Option<PathBuf> = None;
        // A file a nested checkout does not track may still be tracked by the
        // repository around it, so the walk continues past a miss.
        while let Some(root) = dir.as_deref().and_then(|d| self.nearest_work_tree(d)) {
            saw_work_tree = true;
            if !self.has_git {
                return Answer::Decline(
                    "inside a git work tree, but git is not on this machine to ask".into(),
                );
            }
            match self.tracks(&root, abs) {
                Some(Some((file, url))) => return self.claim(&root, file, url),
                Some(None) => {}
                None => unreadable = Some(root.clone()),
            }
            dir = root.parent().map(Path::to_path_buf);
        }
        Answer::Decline(match (saw_work_tree, unreadable) {
            (false, _) => "not inside a git work tree".into(),
            (true, Some(repo)) => format!(
                "inside a git work tree, but git could not list what {} tracks",
                repo.display()
            ),
            (true, None) => {
                "inside a git work tree, but git does not track it (untracked or ignored)".into()
            }
        })
    }

    fn claim(&self, repo_root: &Path, file: String, url: Option<String>) -> Answer {
        let Ok(rel) = repo_root.strip_prefix(self.scan_root) else {
            return Answer::Decline(format!(
                "tracked by the repository at {}, which is above the scanned tree; \
                 a restore could not put that repository anywhere",
                repo_root.display()
            ));
        };
        let repo = match rel.to_string_lossy().replace('\\', "/") {
            empty if empty.is_empty() => ".".to_string(),
            below => below,
        };
        let mut call = RecipeCall::new(&self.recipe, [("repo", repo), ("file", file)]);
        if let Some(url) = url {
            call.args.insert("url".into(), url);
        }
        Answer::Claim(call)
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

    /// `None`: git would not list this work tree. `Some(None)`: it does not
    /// track `abs`. `Some(Some(..))`: it does, with the file's path in the
    /// repository and the origin URL if there is one.
    fn tracks(&self, repo_root: &Path, abs: &Path) -> Option<Option<(String, Option<String>)>> {
        if !self.repos.borrow().contains_key(repo_root) {
            let listed = self.list(repo_root);
            self.repos
                .borrow_mut()
                .insert(repo_root.to_path_buf(), listed);
        }
        let repos = self.repos.borrow();
        let repo = repos.get(repo_root)?.as_ref()?;
        let file = abs
            .strip_prefix(repo_root)
            .ok()?
            .to_string_lossy()
            .replace('\\', "/");
        Some(
            repo.tracked
                .contains(&file)
                .then(|| (file, repo.url.clone())),
        )
    }

    fn list(&self, repo_root: &Path) -> Option<Repo> {
        let at = repo_root.to_str()?;
        let listed = run_words(self.runner, &["git", "-C", at, "ls-files", "-z"]).ok()?;
        if !listed.success() {
            return None;
        }
        let tracked = listed
            .stdout
            .split('\0')
            .filter(|f| !f.is_empty())
            .map(str::to_string)
            .collect();
        let url = run_words(
            self.runner,
            &["git", "-C", at, "remote", "get-url", "origin"],
        )
        .ok()
        .filter(|out| out.success())
        .map(|out| out.stdout.trim().to_string())
        .filter(|url| !url.is_empty());
        Some(Repo { tracked, url })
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

    /// A git that tracks `files` in every work tree and has `url` as origin.
    fn git(files: &'static [&'static str], url: Option<&'static str>) -> Mock {
        let mut mock = Mock::with_programs(&["git"]);
        mock.on_run(move |argv| {
            if argv.iter().any(|a| a == "ls-files") {
                Some(Output::ok(&files.join("\0")))
            } else if argv.iter().any(|a| a == "remote") {
                Some(match url {
                    Some(u) => Output::ok(&format!("{u}\n")),
                    None => Output::failed(2, "error: No such remote 'origin'"),
                })
            } else {
                None
            }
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

    #[test]
    fn a_tracked_file_is_claimed_with_its_repository_file_and_origin() {
        let dir = tempfile::tempdir().unwrap();
        let root = dir.path().canonicalize().unwrap();
        repo_at(&root, "dotfiles");
        let f = touch(&root, "dotfiles/nested/deep.toml");
        let mock = git(&["nested/deep.toml"], Some("https://example.com/d.git"));
        let call = claim(GitProber::new("checkout-repo", &mock, &root).ask(&f));
        assert_eq!(call.recipe, "checkout-repo");
        assert_eq!(call.args["repo"], "dotfiles");
        assert_eq!(call.args["file"], "nested/deep.toml");
        assert_eq!(call.args["url"], "https://example.com/d.git");
    }

    #[test]
    fn a_repository_with_no_origin_is_claimed_without_a_url() {
        let dir = tempfile::tempdir().unwrap();
        let root = dir.path().canonicalize().unwrap();
        repo_at(&root, "proj");
        let f = touch(&root, "proj/a");
        let mock = git(&["a"], None);
        let call = claim(GitProber::new("checkout-repo", &mock, &root).ask(&f));
        assert!(!call.args.contains_key("url"));
    }

    #[test]
    fn the_scanned_directory_being_the_repository_is_recorded_as_dot() {
        let dir = tempfile::tempdir().unwrap();
        let root = dir.path().canonicalize().unwrap();
        repo_at(&root, "");
        let f = touch(&root, "a");
        let mock = git(&["a"], None);
        let call = claim(GitProber::new("checkout-repo", &mock, &root).ask(&f));
        assert_eq!(call.args["repo"], ".");
    }

    #[test]
    fn each_way_of_not_being_tracked_has_its_own_reason() {
        let dir = tempfile::tempdir().unwrap();
        let root = dir.path().canonicalize().unwrap();
        repo_at(&root, "proj");
        let untracked = touch(&root, "proj/scratch.txt");
        let loose = touch(&root, "loose/notes.txt");

        let mock = git(&["a"], None);
        let prober = GitProber::new("checkout-repo", &mock, &root);
        assert!(decline(prober.ask(&untracked)).contains("does not track it"));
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
        let mock = git(&["sub/a"], None);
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
        let mock = git(&["d0/f0"], None);
        let prober = GitProber::new("checkout-repo", &mock, &root);
        for f in &files {
            prober.ask(f);
        }
        assert_eq!(
            mock.recorded().len(),
            2,
            "one ls-files and one remote lookup, not one per file: {:?}",
            mock.recorded()
        );
    }
}
