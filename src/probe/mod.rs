//! How a scan proposes a recipe without being told.
//!
//! Each recipe row with a `guess` is asked in library order. The first to claim
//! the file wins; every one that declines says why, and those reasons are what
//! `chive holes` shows for a file nothing claimed.

pub mod dead;
pub mod git;
pub mod package;
pub mod symlink;

use std::collections::BTreeMap;
use std::path::Path;

use crate::error::Result;
use crate::library::{Guess, Library, Os};
use crate::model::RecipeCall;
use crate::runner::Runner;

pub enum Answer {
    Claim(RecipeCall),
    Decline(String),
}

/// What the whole ladder said about one file.
#[derive(Debug, Clone, PartialEq, Eq, Default)]
pub struct Asked {
    pub claim: Option<RecipeCall>,
    pub declined: BTreeMap<String, String>,
    /// Inside a git work tree whose ignore rules match the file.
    pub git_ignored: bool,
    /// Inside a git work tree that has not been told about the file, and
    /// whose ignore rules do not match it.
    pub git_untracked: bool,
    /// Recipes that had no way of answering, as opposed to answering no.
    pub could_not_say: Vec<String>,
}

impl Asked {
    pub fn package(&self) -> Option<&str> {
        self.claim
            .as_ref()
            .and_then(|c| c.args.get("package"))
            .map(String::as_str)
    }
}

enum Prober<'a> {
    Package(package::PackageProber<'a>),
    Git(git::GitProber<'a>),
    Symlink(symlink::SymlinkProber<'a>),
}

impl Prober<'_> {
    fn guess(&self) -> Guess {
        match self {
            Prober::Package(_) => Guess::Package,
            Prober::Git(_) => Guess::Git,
            Prober::Symlink(_) => Guess::Symlink,
        }
    }
}

/// Whether a claim carries exactly the arguments its evidence promises a
/// recipe row: the library checks rows against that promise when it loads.
fn supplied_as_promised(guess: Guess, call: &RecipeCall) -> bool {
    let (always, sometimes) = guess.supplies();
    always.iter().all(|a| call.args.contains_key(*a))
        && call
            .args
            .keys()
            .all(|a| always.contains(&a.as_str()) || sometimes.contains(&a.as_str()))
}

pub struct Ladder<'a> {
    rungs: Vec<(String, Prober<'a>)>,
}

impl<'a> Ladder<'a> {
    pub fn new(
        library: &Library,
        runner: &'a dyn Runner,
        scan_root: &'a Path,
        home: Option<&Path>,
        os: Os,
    ) -> Result<Ladder<'a>> {
        let mut rungs = Vec::new();
        for (recipe, guess) in library.ladder() {
            let prober = match guess {
                Guess::Package => Prober::Package(package::PackageProber::new(
                    library,
                    &recipe.name,
                    runner,
                    home,
                    os,
                )?),
                Guess::Git => Prober::Git(git::GitProber::new(&recipe.name, runner, scan_root)),
                Guess::Symlink => {
                    Prober::Symlink(symlink::SymlinkProber::new(&recipe.name, scan_root, home))
                }
            };
            rungs.push((recipe.name.clone(), prober));
        }
        Ok(Ladder { rungs })
    }

    /// The recipe that claims symbolic links, if the library has one.
    pub fn recipe_for_links(&self) -> Option<&str> {
        self.rungs.iter().find_map(|(recipe, prober)| {
            matches!(prober, Prober::Symlink(_)).then_some(recipe.as_str())
        })
    }

    /// Ask every recipe about a file that is on disk.
    pub fn ask(&self, abs: &Path) -> Asked {
        self.ask_about(abs, true)
    }

    /// Ask about a path where nothing is any more. Only evidence that does
    /// not need the file can answer: a package manager's records, a pushed
    /// branch. A recipe that reads the file itself lands in `could_not_say`.
    pub fn ask_absent(&self, abs: &Path) -> Asked {
        self.ask_about(abs, false)
    }

    fn ask_about(&self, abs: &Path, here: bool) -> Asked {
        let mut asked = Asked::default();
        // Asked up front, not at its turn on the ladder: the owner's rules see
        // these facts whichever recipe ends up claiming the file.
        let mut standing = self.rungs.iter().find_map(|(_, prober)| match prober {
            Prober::Git(p) => Some(p.standing(abs, here)),
            _ => None,
        });
        if let Some(git::Standing::Untracked { ignored }) = &standing {
            asked.git_ignored = *ignored;
            asked.git_untracked = !*ignored;
        }
        for (recipe, prober) in &self.rungs {
            let answer = match prober {
                Prober::Package(p) => p.ask(abs, here),
                Prober::Git(p) => match standing.take() {
                    Some(standing) => git::GitProber::answer(standing),
                    None => p.ask(abs),
                },
                Prober::Symlink(_) if !here => {
                    asked.could_not_say.push(recipe.clone());
                    continue;
                }
                Prober::Symlink(p) => p.ask(abs),
            };
            match answer {
                Answer::Claim(call) => {
                    debug_assert!(
                        supplied_as_promised(prober.guess(), &call),
                        "{recipe} was claimed with {call}"
                    );
                    asked.claim = Some(call);
                    break;
                }
                Answer::Decline(why) => {
                    asked.declined.insert(recipe.clone(), why);
                }
            }
        }
        asked
    }
}

#[cfg(test)]
mod ladder_tests {
    use super::*;
    use crate::runner::Mock;

    #[test]
    fn a_file_nothing_claims_carries_a_reason_from_every_recipe_asked() {
        let dir = tempfile::tempdir().unwrap();
        let root = dir.path().canonicalize().unwrap();
        std::fs::write(root.join("notes.md"), "x").unwrap();
        let lib = Library::builtin().unwrap();
        let mock = Mock::default();
        let ladder = Ladder::new(&lib, &mock, &root, Some(&root), Os::Linux).unwrap();
        let asked = ladder.ask(&root.join("notes.md"));
        assert_eq!(asked.claim, None);
        let recipes: Vec<_> = asked.declined.keys().map(String::as_str).collect();
        assert_eq!(recipes, ["checkout-repo", "install-package", "relink"]);
        assert!(asked.declined.values().all(|why| !why.is_empty()));
    }

    #[test]
    #[cfg(unix)]
    fn the_first_recipe_to_claim_wins_and_later_ones_are_not_asked() {
        let dir = tempfile::tempdir().unwrap();
        let root = dir.path().canonicalize().unwrap();
        std::fs::write(root.join("real"), "x").unwrap();
        std::os::unix::fs::symlink(root.join("real"), root.join("link")).unwrap();
        let lib = Library::builtin().unwrap();
        let mock = Mock::default();
        let ladder = Ladder::new(&lib, &mock, &root, Some(&root), Os::Linux).unwrap();
        let asked = ladder.ask(&root.join("link"));
        assert_eq!(asked.claim.as_ref().unwrap().recipe, "relink");
        assert!(asked.declined.contains_key("install-package"));
        assert!(asked.declined.contains_key("checkout-repo"));
        assert!(!asked.declined.contains_key("relink"));
    }
}
