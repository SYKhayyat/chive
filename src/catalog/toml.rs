//! The catalog file: TOML, and the only store.
//!
//! Serde stays out of the model. The row types here mirror the schema in
//! `docs/spec/target-state.md`, and unknown keys are refused: a catalog from an
//! older model must fail to load rather than be half-read.

use std::collections::BTreeMap;
use std::path::Path;

use serde::{Deserialize, Serialize};

use crate::catalog::{Catalog, Package, Skipped};
use crate::error::{Error, Result};
use crate::mark::{Mark, MarkLog};
use crate::model::{Category, DecidedBy, Decision, FileEntry, RecipeCall, Seen, State};

#[derive(Debug, Serialize, Deserialize)]
#[serde(deny_unknown_fields)]
struct TomlCatalog {
    meta: TomlMeta,
    // An empty list is left out rather than written as `marks = []`: the owner
    // adds a mark by appending a `[[marks]]` table, and that cannot follow a
    // key of the same name.
    #[serde(default, skip_serializing_if = "Vec::is_empty")]
    skipped: Vec<Skipped>,
    #[serde(default, skip_serializing_if = "Vec::is_empty")]
    packages: Vec<Package>,
    #[serde(default, skip_serializing_if = "Vec::is_empty")]
    files: Vec<TomlFile>,
    #[serde(default, skip_serializing_if = "Vec::is_empty")]
    marks: Vec<Mark>,
}

#[derive(Debug, Serialize, Deserialize)]
#[serde(deny_unknown_fields)]
struct TomlMeta {
    root: String,
    scanned_at: String,
    host: String,
    #[serde(default)]
    next_seq: u64,
}

#[derive(Debug, Serialize, Deserialize)]
#[serde(deny_unknown_fields)]
struct TomlFile {
    path: String,
    state: State,
    decided_by: DecidedBy,
    #[serde(default, skip_serializing_if = "Option::is_none")]
    recipe: Option<String>,
    #[serde(default, skip_serializing_if = "BTreeMap::is_empty")]
    args: BTreeMap<String, String>,
    #[serde(default, skip_serializing_if = "BTreeMap::is_empty")]
    declined: BTreeMap<String, String>,
    #[serde(default, skip_serializing_if = "is_false")]
    removable: bool,
    #[serde(default, skip_serializing_if = "Option::is_none")]
    dead_link_to: Option<String>,
    #[serde(default, skip_serializing_if = "Option::is_none")]
    declaration: Option<String>,
    #[serde(default, skip_serializing_if = "Option::is_none")]
    category: Option<Category>,
    #[serde(default = "default_present", skip_serializing_if = "is_true")]
    present: bool,
    #[serde(default)]
    size: i64,
    #[serde(default, skip_serializing_if = "Option::is_none")]
    modified: Option<String>,
}

fn default_present() -> bool {
    true
}

fn is_true(b: &bool) -> bool {
    *b
}

fn is_false(b: &bool) -> bool {
    !*b
}

impl TomlFile {
    fn from_entry(e: &FileEntry) -> Self {
        let (recipe, args, declined) = match &e.decision {
            Decision::BackedUp(call) => (
                Some(call.recipe.clone()),
                call.args.clone(),
                BTreeMap::new(),
            ),
            Decision::NeedsBackup { declined } => (None, BTreeMap::new(), declined.clone()),
            Decision::NotNeeded { .. } => (None, BTreeMap::new(), BTreeMap::new()),
        };
        let (removable, dead_link_to) = match &e.decision {
            Decision::NotNeeded {
                removable,
                dead_link_to,
            } => (*removable, dead_link_to.clone()),
            _ => (false, None),
        };
        TomlFile {
            path: e.path.clone(),
            state: e.state(),
            decided_by: e.decided_by,
            recipe,
            args,
            declined,
            removable,
            dead_link_to,
            declaration: e.declaration.clone(),
            category: e.category,
            present: e.seen.present,
            size: e.seen.size,
            modified: e.seen.modified.clone(),
        }
    }

    fn into_entry(self, index: usize, catalog: &Path) -> Result<FileEntry> {
        let refuse = |why: &str| {
            Err(Error::Catalog(format!(
                "entry {:?} ({}: files[{index}]) {why}",
                self.path,
                catalog.display()
            )))
        };
        if self.size < 0 {
            return refuse("has a negative size");
        }
        if self.state != State::NotNeeded && (self.removable || self.dead_link_to.is_some()) {
            return refuse("is marked removable, or as a dead link, but is not `not-needed`");
        }
        if self.declaration.is_some() && self.decided_by != DecidedBy::Declaration {
            return refuse("names a declaration but was not decided by one");
        }
        let decision = match (self.state, self.recipe.clone()) {
            (State::BackedUp, Some(recipe)) if !recipe.is_empty() => {
                if !self.declined.is_empty() {
                    return refuse("is backed up and also lists recipes that declined it");
                }
                Decision::BackedUp(RecipeCall {
                    recipe,
                    args: self.args.clone(),
                })
            }
            (State::BackedUp, _) => return refuse("is `backed-up` but names no recipe"),
            (_, Some(_)) => return refuse("names a recipe but is not `backed-up`"),
            (_, None) if !self.args.is_empty() => {
                return refuse("carries recipe arguments but names no recipe");
            }
            (State::NeedsBackup, None) => Decision::NeedsBackup {
                declined: self.declined.clone(),
            },
            (State::NotNeeded, None) if !self.declined.is_empty() => {
                return refuse("is `not-needed` and also lists recipes that declined it");
            }
            (State::NotNeeded, None) => Decision::NotNeeded {
                removable: self.removable,
                dead_link_to: self.dead_link_to.clone(),
            },
        };
        Ok(FileEntry {
            path: self.path,
            decision,
            decided_by: self.decided_by,
            declaration: self.declaration,
            category: self.category,
            seen: Seen {
                present: self.present,
                size: self.size,
                modified: self.modified,
            },
        })
    }
}

pub fn read(path: &Path) -> Result<Catalog> {
    let text = std::fs::read_to_string(path).map_err(Error::Io)?;
    from_str(&text, path)
}

pub fn write(catalog: &Catalog, path: &Path) -> Result<()> {
    atomic_write(path, to_catalog_string(catalog).as_bytes())
}

/// Parse catalog text. `path` is only for error messages.
pub fn from_str(text: &str, path: &Path) -> Result<Catalog> {
    let doc: TomlCatalog = toml::from_str(text).map_err(|e| match earlier_model(text) {
        Some(names) => Error::Catalog(format!(
            "{} was written by an earlier chive: it uses {names}, which this one does not \
                 read. It is left as it is. docs/spec/decisions.md (D30) lists what each name \
                 became; rewrite the file by hand, or move it aside and scan again",
            path.display()
        )),
        None => Error::parse(path.to_path_buf(), e.to_string()),
    })?;
    let files = doc
        .files
        .into_iter()
        .enumerate()
        .map(|(i, f)| f.into_entry(i, path))
        .collect::<Result<Vec<_>>>()?;
    Catalog::new(
        doc.meta.root,
        doc.meta.scanned_at,
        doc.meta.host,
        files,
        MarkLog::new(doc.marks, doc.meta.next_seq),
    )
    .map(|c| c.with_skipped(doc.skipped).with_packages(doc.packages))
}

/// The names only a catalog from before the three backup states uses, if
/// `text` uses any. Said so that the refusal names the reason; nothing here
/// reads such a catalog.
fn earlier_model(text: &str) -> Option<String> {
    let found: Vec<&str> = ["verdict", "verdict_source", "restore_method"]
        .into_iter()
        .filter(|key| {
            text.lines().any(|l| {
                l.trim_start()
                    .strip_prefix(key)
                    .is_some_and(|rest| rest.trim_start().starts_with('='))
            })
        })
        .chain(
            text.lines()
                .any(|l| l.trim() == "[[acts]]")
                .then_some("[[acts]]"),
        )
        .collect();
    (!found.is_empty()).then(|| {
        found
            .iter()
            .map(|n| format!("`{n}`"))
            .collect::<Vec<_>>()
            .join(", ")
    })
}

pub fn to_catalog_string(catalog: &Catalog) -> String {
    let doc = TomlCatalog {
        meta: TomlMeta {
            root: catalog.root.clone(),
            scanned_at: catalog.scanned_at.clone(),
            host: catalog.host.clone(),
            next_seq: catalog.marks().next_seq(),
        },
        skipped: catalog.skipped().to_vec(),
        packages: catalog.packages().to_vec(),
        files: catalog.files().iter().map(TomlFile::from_entry).collect(),
        marks: catalog.marks().marks().to_vec(),
    };
    toml::to_string(&doc).expect("catalog must serialize")
}

fn atomic_write(path: &Path, bytes: &[u8]) -> Result<()> {
    let dir = path.parent().unwrap_or_else(|| Path::new("."));
    let tmp = dir.join(format!(
        ".{}.tmp.{}",
        path.file_name()
            .and_then(|s| s.to_str())
            .unwrap_or("catalog"),
        std::process::id()
    ));
    std::fs::write(&tmp, bytes).map_err(Error::Io)?;
    std::fs::rename(&tmp, path).map_err(Error::Io)
}

#[cfg(test)]
mod toml_tests {
    use super::*;
    use crate::mark::MarkKind;

    fn seen(size: i64) -> Seen {
        Seen {
            present: true,
            size,
            modified: Some("2026-08-15T10:00:00Z".into()),
        }
    }

    fn sample_catalog() -> Catalog {
        let backed = FileEntry {
            path: "dotfiles/init.el".into(),
            decision: Decision::BackedUp(RecipeCall::new(
                "checkout-repo",
                [("repo", "dotfiles"), ("file", "init.el")],
            )),
            decided_by: DecidedBy::Chive,
            declaration: None,
            category: Some(Category::Code),
            seen: seen(2048),
        };
        let hole = FileEntry {
            path: "Pictures/photo.nef".into(),
            decision: Decision::NeedsBackup {
                declined: [("relink".to_string(), "not a symbolic link".to_string())]
                    .into_iter()
                    .collect(),
            },
            decided_by: DecidedBy::Chive,
            declaration: None,
            category: Some(Category::Image),
            seen: seen(25),
        };
        let mut marks = MarkLog::default();
        marks.append(Mark::plain("Documents/notes.pdf", MarkKind::NotNeeded));
        marks.append(Mark::backed_up(
            "conf/zshrc",
            RecipeCall::new("run-command", [("command", "cp ~/d/zshrc '{dest}'")]),
        ));
        Catalog::new(
            "/home/user".into(),
            "2026-09-04T12:00:00Z".into(),
            "desktop".into(),
            vec![backed, hole],
            marks,
        )
        .unwrap()
    }

    #[test]
    fn round_trips_metadata_files_and_marks() {
        let dir = tempfile::tempdir().unwrap();
        let p = dir.path().join("catalog.toml");
        let c = sample_catalog();
        write(&c, &p).unwrap();
        let back = read(&p).unwrap();
        assert_eq!(back, c);
        assert_eq!(back.marks().len(), 2);
        assert_eq!(back.marks().next_seq(), 2);
    }

    #[test]
    fn the_file_stores_a_recipe_name_and_arguments_and_no_command() {
        let text = to_catalog_string(&sample_catalog());
        assert!(text.contains("state = \"backed-up\""), "{text}");
        assert!(text.contains("recipe = \"checkout-repo\""), "{text}");
        assert!(text.contains("repo = \"dotfiles\""), "{text}");
        assert!(text.contains("state = \"needs-backup\""), "{text}");
        assert!(text.contains("relink = \"not a symbolic link\""), "{text}");
        assert!(text.contains("decided_by = \"chive\""), "{text}");
        assert!(text.contains("[[marks]]"), "{text}");
        assert!(text.contains("mark = \"not-needed\""), "{text}");
        assert!(!text.contains("git -C"), "no rendered command:\n{text}");
    }

    fn with_file(body: &str) -> String {
        format!("[meta]\nroot = \"/x\"\nscanned_at = \"t\"\nhost = \"h\"\n[[files]]\n{body}")
    }

    #[test]
    fn a_state_and_what_it_carries_must_agree() {
        let base = "path = \"a\"\ndecided_by = \"owner\"\nsize = 0\n";
        for (bad, why) in [
            ("state = \"backed-up\"\n", "backed up with no recipe"),
            (
                "state = \"not-needed\"\nrecipe = \"relink\"\n",
                "a recipe beside not-needed",
            ),
            (
                "state = \"needs-backup\"\nrecipe = \"relink\"\n",
                "a recipe beside a hole",
            ),
            (
                "state = \"needs-backup\"\nargs = { a = \"b\" }\n",
                "arguments with no recipe",
            ),
            (
                "state = \"not-needed\"\ndeclined = { relink = \"x\" }\n",
                "declines beside not-needed",
            ),
        ] {
            let text = with_file(&format!("{base}{bad}"));
            assert!(from_str(&text, Path::new("t.toml")).is_err(), "{why}");
        }
    }

    #[test]
    fn a_hand_written_entry_needs_only_its_path_its_state_and_who_decided() {
        let required = [
            "path = \"a\"\n",
            "state = \"needs-backup\"\n",
            "decided_by = \"owner\"\n",
        ];
        let c = from_str(&with_file(&required.concat()), Path::new("t.toml")).unwrap();
        let entry = c.by_path("a").unwrap();
        assert_eq!(entry.decision, Decision::hole());
        assert_eq!(entry.category, None);
        assert_eq!(
            entry.seen,
            Seen {
                present: true,
                size: 0,
                modified: None,
            }
        );

        for left_out in required {
            let rest: String = required.into_iter().filter(|l| *l != left_out).collect();
            assert!(
                from_str(&with_file(&rest), Path::new("t.toml")).is_err(),
                "loaded without {left_out}"
            );
        }
    }

    #[test]
    fn a_catalog_from_the_retired_model_is_refused_not_reinterpreted() {
        let verdicts = with_file(
            "path = \"a\"\nverdict = \"restorable\"\nverdict_source = \"owner\"\n\
             restore_method = \"echo hi\"\nsize = 0\n",
        );
        assert!(from_str(&verdicts, Path::new("t.toml")).is_err());
        let acts = "[meta]\nroot = \"/x\"\nscanned_at = \"t\"\nhost = \"h\"\n\
                    [[acts]]\nseq = 1\npath = \"a\"\nkind = \"dispose\"\n";
        assert!(from_str(acts, Path::new("t.toml")).is_err());
    }

    #[test]
    fn a_hand_written_mark_is_as_valid_as_a_verbs() {
        let text = r#"
[meta]
root = "/x"
scanned_at = "t"
host = "h"
next_seq = 2

[[marks]]
seq = 1
path = "future/x"
mark = "backed-up"
recipe = "run-command"
args = { command = "echo built > '{dest}'" }
"#;
        let c = from_str(text, Path::new("t.toml")).unwrap();
        let mark = c.marks().latest("future/x").unwrap();
        assert_eq!(mark.mark, MarkKind::BackedUp);
        assert_eq!(
            mark.call().unwrap().args["command"],
            "echo built > '{dest}'"
        );
        assert_eq!(c.marks().next_seq(), 2);
    }

    #[test]
    fn a_mark_can_be_appended_by_hand_to_a_catalog_that_has_none() {
        let c = Catalog::new(
            "/x".into(),
            "t".into(),
            "h".into(),
            vec![],
            MarkLog::default(),
        )
        .unwrap();
        let mut text = to_catalog_string(&c);
        text.push_str("\n[[marks]]\nseq = 0\npath = \"a\"\nmark = \"not-needed\"\n");
        let back = from_str(&text, Path::new("t.toml")).unwrap();
        assert_eq!(back.marks().len(), 1);
    }

    #[test]
    fn an_escaping_mark_path_is_refused_like_any_entry_path() {
        let text = "[meta]\nroot = \"/x\"\nscanned_at = \"t\"\nhost = \"h\"\n\
                    [[marks]]\nseq = 1\npath = \"../escape\"\nmark = \"not-needed\"\n";
        assert!(from_str(text, Path::new("t.toml")).is_err());
    }
}
