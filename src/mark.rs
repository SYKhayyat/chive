//! The owner's marks: the ordered record of what the owner said about a path.
//!
//! The newest mark for a path governs it. A scan reads this log and re-applies
//! it, so a scan can never erase or reorder what the owner said, and because
//! the log is part of the catalog it travels to the next machine.

use std::collections::BTreeMap;

use serde::{Deserialize, Serialize};

use crate::error::{Error, Result};
use crate::model::{RecipeCall, State};

#[derive(Debug, Clone, Copy, PartialEq, Eq, Serialize, Deserialize)]
#[serde(rename_all = "kebab-case")]
pub enum MarkKind {
    /// "Back it up this way." Carries the recipe call.
    BackedUp,
    /// "This needs backing up, whatever chive thinks it knows."
    NeedsBackup,
    /// "Don't bother."
    NotNeeded,
    /// No state of the owner's own: work it out, but ask the built-in recipes
    /// before any declaration.
    GuessFirst,
    /// The owner took their mark back: work it out.
    Unmarked,
}

impl MarkKind {
    pub fn as_str(self) -> &'static str {
        match self {
            MarkKind::BackedUp => "backed-up",
            MarkKind::NeedsBackup => "needs-backup",
            MarkKind::NotNeeded => "not-needed",
            MarkKind::GuessFirst => "guess-first",
            MarkKind::Unmarked => "unmarked",
        }
    }

    /// The state this mark pins, or `None` when it leaves the path to be worked
    /// out from evidence.
    pub fn pins(self) -> Option<State> {
        match self {
            MarkKind::BackedUp => Some(State::BackedUp),
            MarkKind::NeedsBackup => Some(State::NeedsBackup),
            MarkKind::NotNeeded => Some(State::NotNeeded),
            MarkKind::GuessFirst | MarkKind::Unmarked => None,
        }
    }
}

#[derive(Debug, Clone, PartialEq, Eq, Serialize, Deserialize)]
#[serde(deny_unknown_fields)]
pub struct Mark {
    pub seq: u64,
    pub path: String,
    pub mark: MarkKind,
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub recipe: Option<String>,
    #[serde(default, skip_serializing_if = "BTreeMap::is_empty")]
    pub args: BTreeMap<String, String>,
    /// With `not-needed`: `clean` may delete it.
    #[serde(default, skip_serializing_if = "std::ops::Not::not")]
    pub removable: bool,
}

impl Mark {
    pub fn backed_up(path: impl Into<String>, call: RecipeCall) -> Self {
        Mark {
            seq: 0,
            path: path.into(),
            mark: MarkKind::BackedUp,
            recipe: Some(call.recipe),
            args: call.args,
            removable: false,
        }
    }

    pub fn plain(path: impl Into<String>, mark: MarkKind) -> Self {
        Mark {
            seq: 0,
            path: path.into(),
            mark,
            recipe: None,
            args: BTreeMap::new(),
            removable: false,
        }
    }

    /// Not needed, and `clean` may delete it.
    pub fn removable(path: impl Into<String>) -> Self {
        Mark {
            removable: true,
            ..Mark::plain(path, MarkKind::NotNeeded)
        }
    }

    /// Whether this mark speaks for everything below its path as well.
    /// Every word the owner says about a folder does; taking a mark back says
    /// nothing, so the folder above is heard again.
    pub fn covers_what_is_below(&self) -> bool {
        self.mark != MarkKind::Unmarked
    }

    pub fn call(&self) -> Option<RecipeCall> {
        self.recipe.as_ref().map(|recipe| RecipeCall {
            recipe: recipe.clone(),
            args: self.args.clone(),
        })
    }

    /// A `backed-up` mark names a recipe; no other mark may carry one.
    pub fn check(&self) -> Result<()> {
        if self.removable && self.mark != MarkKind::NotNeeded {
            return Err(Error::Catalog(format!(
                "mark {} on {:?} is `{}` and removable; only a `not-needed` file can be",
                self.seq,
                self.path,
                self.mark.as_str()
            )));
        }
        let ok = match self.mark {
            MarkKind::BackedUp => self.recipe.as_deref().is_some_and(|r| !r.is_empty()),
            _ => self.recipe.is_none() && self.args.is_empty(),
        };
        if ok {
            return Ok(());
        }
        Err(Error::Catalog(format!(
            "mark {} on {:?} is `{}` {}",
            self.seq,
            self.path,
            self.mark.as_str(),
            if self.mark == MarkKind::BackedUp {
                "but names no recipe"
            } else {
                "but carries a recipe; only `backed-up` says how"
            }
        )))
    }
}

#[derive(Debug, Default, Clone, PartialEq, Eq)]
pub struct MarkLog {
    marks: Vec<Mark>,
    next_seq: u64,
}

impl MarkLog {
    /// `next_seq` is raised past the highest used number: a hand-edited catalog
    /// with a stale counter must not be handed a number that already exists.
    pub fn new(marks: Vec<Mark>, next_seq: u64) -> Self {
        let mut marks = marks;
        marks.sort_by_key(|m| m.seq);
        let next_seq = match marks.iter().map(|m| m.seq).max() {
            Some(highest) => next_seq.max(highest + 1),
            None => next_seq,
        };
        MarkLog { marks, next_seq }
    }

    pub fn marks(&self) -> &[Mark] {
        &self.marks
    }

    pub fn next_seq(&self) -> u64 {
        self.next_seq
    }

    pub fn is_empty(&self) -> bool {
        self.marks.is_empty()
    }

    pub fn len(&self) -> usize {
        self.marks.len()
    }

    pub fn latest(&self, path: &str) -> Option<&Mark> {
        self.marks.iter().rev().find(|m| m.path == path)
    }

    pub fn append(&mut self, mut mark: Mark) -> Mark {
        mark.seq = self.next_seq;
        self.next_seq += 1;
        self.marks.push(mark.clone());
        mark
    }

    /// Every marked path with the newest mark on it.
    pub fn governing(&self) -> Governing<'_> {
        let mut newest = BTreeMap::new();
        for mark in &self.marks {
            newest.insert(mark.path.as_str(), mark);
        }
        Governing { newest }
    }
}

/// The newest mark on every marked path, and the rule for which of them
/// speaks for a given file: the deepest one that has something to say.
pub struct Governing<'a> {
    newest: BTreeMap<&'a str, &'a Mark>,
}

impl<'a> Governing<'a> {
    /// The mark that decides `path`: its own, unless that was taken back, and
    /// otherwise the one on the nearest folder above it that still stands.
    pub fn of(&self, path: &str) -> Option<&'a Mark> {
        if let Some(own) = self.newest.get(path).copied() {
            if own.mark != MarkKind::Unmarked {
                return Some(own);
            }
        }
        let mut above = path;
        while let Some((parent, _)) = above.rsplit_once('/') {
            if let Some(mark) = self.newest.get(parent).copied() {
                if mark.covers_what_is_below() {
                    return Some(mark);
                }
            }
            above = parent;
        }
        None
    }

    /// Every path that carries a mark of its own.
    pub fn paths(&self) -> impl Iterator<Item = &'a str> + '_ {
        self.newest.keys().copied()
    }

    /// Whether `path` carries a mark of its own.
    pub fn names(&self, path: &str) -> bool {
        self.newest.contains_key(path)
    }

    /// Whether the owner's own word on `path` stands: a mark of its own that
    /// was not taken back.
    pub fn stands_on(&self, path: &str) -> bool {
        self.newest
            .get(path)
            .is_some_and(|mark| mark.mark != MarkKind::Unmarked)
    }
}

/// Two marks with one sequence number would make "newest wins" a coin flip.
pub fn check_unique_seqs(marks: &[Mark]) -> Result<()> {
    let mut seen = std::collections::HashSet::new();
    for m in marks {
        if !seen.insert(m.seq) {
            return Err(Error::Catalog(format!(
                "two marks share seq {} ({} {}): newest-wins would be ambiguous",
                m.seq,
                m.mark.as_str(),
                m.path
            )));
        }
    }
    Ok(())
}

#[cfg(test)]
mod mark_log_tests {
    use super::*;

    fn how() -> RecipeCall {
        RecipeCall::new("run-command", [("command", "echo x > '{dest}'")])
    }

    #[test]
    fn append_hands_out_increasing_sequence_numbers() {
        let mut log = MarkLog::default();
        log.append(Mark::backed_up("a", how()));
        log.append(Mark::plain("b", MarkKind::NotNeeded));
        let seqs: Vec<_> = log.marks().iter().map(|m| m.seq).collect();
        assert_eq!(seqs, vec![0, 1]);
    }

    #[test]
    fn the_newest_mark_for_a_path_governs() {
        let mut log = MarkLog::default();
        log.append(Mark::backed_up("x", how()));
        log.append(Mark::plain("x", MarkKind::NotNeeded));
        assert_eq!(log.latest("x").unwrap().mark, MarkKind::NotNeeded);
        assert_eq!(log.governing().of("x").unwrap().mark, MarkKind::NotNeeded);
    }

    #[test]
    fn a_mark_on_a_folder_governs_what_is_below_until_a_deeper_one_does() {
        let mut log = MarkLog::default();
        log.append(Mark::backed_up("conf", how()));
        log.append(Mark::plain("conf/cache", MarkKind::NotNeeded));
        log.append(Mark::plain("conf/links", MarkKind::GuessFirst));
        log.append(Mark::plain("conf/cache/keep", MarkKind::Unmarked));
        let governing = log.governing();
        let of = |path: &str| governing.of(path).map(|m| (m.path.as_str(), m.mark));
        assert_eq!(of("conf/init.el"), Some(("conf", MarkKind::BackedUp)));
        assert_eq!(
            of("conf/cache/x"),
            Some(("conf/cache", MarkKind::NotNeeded))
        );
        assert_eq!(
            of("conf/links/a"),
            Some(("conf/links", MarkKind::GuessFirst))
        );
        assert_eq!(
            of("conf/cache/keep/y"),
            Some(("conf/cache", MarkKind::NotNeeded)),
            "a mark taken back uncovers the folder above"
        );
        assert_eq!(of("confetti"), None, "a name that merely starts the same");
    }

    #[test]
    fn only_the_three_states_pin_a_path() {
        assert_eq!(MarkKind::BackedUp.pins(), Some(State::BackedUp));
        assert_eq!(MarkKind::NeedsBackup.pins(), Some(State::NeedsBackup));
        assert_eq!(MarkKind::NotNeeded.pins(), Some(State::NotNeeded));
        assert_eq!(MarkKind::GuessFirst.pins(), None);
        assert_eq!(MarkKind::Unmarked.pins(), None);
    }

    #[test]
    fn a_backed_up_mark_must_say_how_and_no_other_mark_may() {
        assert!(Mark::backed_up("a", how()).check().is_ok());
        assert!(Mark::plain("a", MarkKind::BackedUp).check().is_err());
        let mut odd = Mark::plain("a", MarkKind::NotNeeded);
        odd.recipe = Some("relink".into());
        assert!(odd.check().is_err());
    }

    #[test]
    fn a_stale_counter_is_never_reissued() {
        let log = MarkLog::new(vec![Mark::plain("b", MarkKind::NotNeeded)], 0);
        let mut seven = Mark::plain("c", MarkKind::NotNeeded);
        seven.seq = 7;
        let log2 = MarkLog::new(vec![seven], 1);
        assert_eq!(log.next_seq(), 1);
        assert_eq!(log2.next_seq(), 8);
        assert_eq!(MarkLog::new(vec![], 0).next_seq(), 0);
    }

    #[test]
    fn duplicate_sequence_numbers_are_refused() {
        let a = Mark::plain("a", MarkKind::NotNeeded);
        let b = Mark::plain("b", MarkKind::NotNeeded);
        assert!(check_unique_seqs(&[a, b]).is_err());
    }
}
