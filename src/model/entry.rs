use std::collections::BTreeMap;
use std::fmt;

use super::{Category, DecidedBy, State};

/// A reference to a recipe in the library, with the arguments this file needs.
///
/// This is what the catalog stores in place of a command. The command is
/// produced on the machine that restores, from that machine's library.
#[derive(Debug, Clone, PartialEq, Eq)]
pub struct RecipeCall {
    pub recipe: String,
    pub args: BTreeMap<String, String>,
}

impl RecipeCall {
    pub fn new<K: Into<String>, V: Into<String>>(
        recipe: impl Into<String>,
        args: impl IntoIterator<Item = (K, V)>,
    ) -> Self {
        RecipeCall {
            recipe: recipe.into(),
            args: args
                .into_iter()
                .map(|(k, v)| (k.into(), v.into()))
                .collect(),
        }
    }
}

impl fmt::Display for RecipeCall {
    fn fmt(&self, f: &mut fmt::Formatter<'_>) -> fmt::Result {
        f.write_str(&self.recipe)?;
        for (k, v) in &self.args {
            write!(f, " {k}={v}")?;
        }
        Ok(())
    }
}

/// What was decided about a file. The variants carry exactly what their state
/// needs, so a hole with a recipe or a backed-up file without one cannot be
/// built.
#[derive(Debug, Clone, PartialEq, Eq)]
pub enum Decision {
    BackedUp(RecipeCall),
    /// `declined` maps each recipe that was considered to why it did not claim
    /// the file. Empty when no recipe was consulted (an owner mark or a rule
    /// decided first).
    NeedsBackup {
        declined: BTreeMap<String, String>,
    },
    NotNeeded,
}

impl Decision {
    pub fn hole() -> Self {
        Decision::NeedsBackup {
            declined: BTreeMap::new(),
        }
    }

    pub fn state(&self) -> State {
        match self {
            Decision::BackedUp(_) => State::BackedUp,
            Decision::NeedsBackup { .. } => State::NeedsBackup,
            Decision::NotNeeded => State::NotNeeded,
        }
    }
}

/// What the scan saw on disk. Facts about the file, independent of the decision.
#[derive(Debug, Clone, PartialEq, Eq, Default)]
pub struct Seen {
    /// `false` when a recipe is known for a path that is not on the machine
    /// that wrote the catalog.
    pub present: bool,
    pub size: i64,
    pub modified: Option<String>,
}

/// One catalog entry, keyed by `path` relative to the scan root.
#[derive(Debug, Clone, PartialEq, Eq)]
pub struct FileEntry {
    pub path: String,
    pub decision: Decision,
    pub decided_by: DecidedBy,
    pub category: Option<Category>,
    pub seen: Seen,
}

impl FileEntry {
    pub fn state(&self) -> State {
        self.decision.state()
    }

    pub fn recipe(&self) -> Option<&RecipeCall> {
        match &self.decision {
            Decision::BackedUp(call) => Some(call),
            _ => None,
        }
    }

    pub fn declined(&self) -> Option<&BTreeMap<String, String>> {
        match &self.decision {
            Decision::NeedsBackup { declined } => Some(declined),
            _ => None,
        }
    }
}

#[cfg(test)]
mod entry_tests {
    use super::*;

    fn entry(decision: Decision) -> FileEntry {
        FileEntry {
            path: "a".into(),
            decision,
            decided_by: DecidedBy::Chive,
            category: None,
            seen: Seen::default(),
        }
    }

    #[test]
    fn the_state_follows_from_the_decision() {
        let call = RecipeCall::new("relink", [("target", "/x")]);
        assert_eq!(
            entry(Decision::BackedUp(call.clone())).state(),
            State::BackedUp
        );
        assert_eq!(entry(Decision::hole()).state(), State::NeedsBackup);
        assert_eq!(entry(Decision::NotNeeded).state(), State::NotNeeded);
        assert_eq!(
            entry(Decision::BackedUp(call.clone())).recipe(),
            Some(&call)
        );
        assert_eq!(entry(Decision::hole()).recipe(), None);
    }

    #[test]
    fn a_recipe_call_prints_its_name_then_its_arguments() {
        let call = RecipeCall::new("install-package", [("package", "jq"), ("kind", "system")]);
        assert_eq!(call.to_string(), "install-package kind=system package=jq");
    }
}
