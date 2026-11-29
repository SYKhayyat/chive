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
    /// Recipe name to the reason it declined, for every recipe asked before the
    /// claim (or all of them, when nothing claimed).
    pub declined: BTreeMap<String, String>,
}

impl Asked {
    /// The owning package, when a package manager made the claim.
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
                    Prober::Symlink(symlink::SymlinkProber::new(&recipe.name, scan_root))
                }
            };
            rungs.push((recipe.name.clone(), prober));
        }
        Ok(Ladder { rungs })
    }

    pub fn ask(&self, abs: &Path) -> Asked {
        let mut asked = Asked::default();
        for (recipe, prober) in &self.rungs {
            let answer = match prober {
                Prober::Package(p) => p.ask(abs),
                Prober::Git(p) => p.ask(abs),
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
