use std::fmt;

use serde::{Deserialize, Serialize};

/// The one of three backup states a file is in.
#[derive(Debug, Clone, Copy, PartialEq, Eq, Serialize, Deserialize)]
#[serde(rename_all = "kebab-case")]
pub enum State {
    /// Something knows how to rebuild it: the catalog holds a recipe call.
    BackedUp,
    /// It needs backing up and nothing knows how yet. A hole.
    NeedsBackup,
    /// The owner said don't bother. Safe to ignore, and safe to delete.
    NotNeeded,
}

impl State {
    pub const ALL: [State; 3] = [State::BackedUp, State::NeedsBackup, State::NotNeeded];

    /// `clean` may remove a file only in this state. A hole is never cleanable:
    /// chive failing to explain a file is not consent to delete it.
    pub fn is_cleanable(self) -> bool {
        matches!(self, State::NotNeeded)
    }

    pub fn as_str(self) -> &'static str {
        match self {
            State::BackedUp => "backed-up",
            State::NeedsBackup => "needs-backup",
            State::NotNeeded => "not-needed",
        }
    }

    pub fn parse(s: &str) -> Option<State> {
        State::ALL.into_iter().find(|v| v.as_str() == s)
    }
}

impl fmt::Display for State {
    fn fmt(&self, f: &mut fmt::Formatter<'_>) -> fmt::Result {
        f.write_str(self.as_str())
    }
}

/// Who put a file in its state.
#[derive(Debug, Clone, Copy, PartialEq, Eq, Serialize, Deserialize)]
#[serde(rename_all = "kebab-case")]
pub enum DecidedBy {
    /// The owner's mark, by verb or by hand-editing the catalog.
    Owner,
    /// One of the owner's `[[rules]]`.
    Rule,
    /// A `[[backup]]` row in a declaration the owner loaded.
    Declaration,
    /// chive's own guess: a recipe a probe proposed, a provably dead file, or
    /// nothing at all.
    Chive,
}

impl DecidedBy {
    pub fn as_str(self) -> &'static str {
        match self {
            DecidedBy::Owner => "owner",
            DecidedBy::Rule => "rule",
            DecidedBy::Declaration => "declaration",
            DecidedBy::Chive => "chive",
        }
    }

    /// Whether whoever decided could have said *how*: the owner's mark and a
    /// declaration carry a recipe call. A rule returns a state and nothing
    /// else, and chive's own guess is never the owner's word.
    pub fn can_say_how(self) -> bool {
        matches!(self, DecidedBy::Owner | DecidedBy::Declaration)
    }
}

impl fmt::Display for DecidedBy {
    fn fmt(&self, f: &mut fmt::Formatter<'_>) -> fmt::Result {
        f.write_str(self.as_str())
    }
}

#[cfg(test)]
mod state_tests {
    use super::*;

    #[test]
    fn only_not_needed_is_cleanable() {
        assert!(State::NotNeeded.is_cleanable());
        assert!(!State::BackedUp.is_cleanable());
        assert!(!State::NeedsBackup.is_cleanable());
    }

    #[test]
    fn every_state_round_trips_through_its_spelling_and_serde() {
        for s in State::ALL {
            assert_eq!(State::parse(s.as_str()), Some(s));
            let parsed: State = toml::Value::String(s.as_str().into()).try_into().unwrap();
            assert_eq!(parsed, s);
        }
    }

    #[test]
    fn the_retired_names_are_not_states() {
        for gone in [
            "restorable",
            "unknown",
            "disposable",
            "not-restorable",
            "temporary",
            "orphaned",
        ] {
            assert_eq!(State::parse(gone), None, "{gone}");
            let parsed: Result<State, _> = toml::Value::String(gone.into()).try_into();
            assert!(parsed.is_err(), "{gone} must not deserialize");
        }
    }

    #[test]
    fn only_a_mark_or_a_declaration_can_say_how() {
        assert!(DecidedBy::Owner.can_say_how());
        assert!(DecidedBy::Declaration.can_say_how());
        assert!(!DecidedBy::Rule.can_say_how());
        assert!(!DecidedBy::Chive.can_say_how());
    }
}
