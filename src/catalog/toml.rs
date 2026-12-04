//! The catalog file: TOML, and the only store.
//!
//! Serde stays out of the model. The row types here mirror the schema in
//! `docs/spec/target-state.md`, and unknown keys are refused: a catalog from an
//! older model must fail to load rather than be half-read.

use std::collections::BTreeMap;
use std::path::Path;

use serde::Deserialize;

use crate::catalog::{Catalog, Package, Skipped};
use crate::error::{Error, Result};
use crate::mark::{Mark, MarkLog};
use crate::model::{Category, DecidedBy, Decision, FileEntry, RecipeCall, Seen, State};

#[derive(Debug, Deserialize)]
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

#[derive(Debug, Deserialize)]
#[serde(deny_unknown_fields)]
struct TomlMeta {
    root: String,
    scanned_at: String,
    host: String,
    #[serde(default)]
    next_seq: u64,
}

#[derive(Debug, Deserialize)]
#[serde(deny_unknown_fields)]
struct TomlFile {
    path: String,
    state: State,
    decided_by: DecidedBy,
    #[serde(default)]
    recipe: Option<String>,
    #[serde(default)]
    args: BTreeMap<String, String>,
    #[serde(default)]
    declined: BTreeMap<String, String>,
    #[serde(default)]
    removable: bool,
    #[serde(default)]
    dead_link_to: Option<String>,
    #[serde(default)]
    declaration: Option<String>,
    #[serde(default)]
    category: Option<Category>,
    #[serde(default = "default_present")]
    present: bool,
    #[serde(default)]
    size: i64,
    #[serde(default)]
    modified: Option<String>,
}

fn default_present() -> bool {
    true
}

impl TomlFile {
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
    in_stretches_of(text, STRETCH_BYTES, path)
}

fn in_stretches_of(text: &str, at_least: usize, path: &Path) -> Result<Catalog> {
    let doc = match a_stretch_at_a_time(text, at_least) {
        Some(doc) => doc,
        None => whole(text, path)?,
    };
    into_catalog(doc, path)
}

fn whole(text: &str, path: &Path) -> Result<TomlCatalog> {
    toml::from_str(text).map_err(|e| match earlier_model(text) {
        Some(names) => Error::Catalog(format!(
            "{} was written by an earlier chive: it uses {names}, which this one does not \
                 read. It is left as it is. docs/spec/decisions.md (D30) lists what each name \
                 became; rewrite the file by hand, or move it aside and scan again",
            path.display()
        )),
        None => Error::parse(path.to_path_buf(), e.to_string()),
    })
}

fn into_catalog(doc: TomlCatalog, path: &Path) -> Result<Catalog> {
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

/// What one stretch of the file holds. An absent key is told from an empty
/// list, because a list written as `files = []` cannot be added to by a
/// `[[files]]` further down, and only the whole file can refuse that.
#[derive(Deserialize)]
#[serde(deny_unknown_fields)]
struct TomlStretch {
    meta: Option<TomlMeta>,
    skipped: Option<Vec<Skipped>>,
    packages: Option<Vec<Package>>,
    files: Option<Vec<TomlFile>>,
    marks: Option<Vec<Mark>>,
}

/// The most text the TOML library is given at once. It builds a document many
/// times the size of its text before any of it is read out, so this is what
/// keeps that document from growing with the catalog.
const STRETCH_BYTES: usize = 16 * 1024;

/// `text` cut before lines that open a `[[table]]`: at the first such line,
/// and from there at the first one `at_least` bytes on.
fn stretches(text: &str, at_least: usize) -> impl Iterator<Item = &str> {
    let mut rest = text;
    let mut reach = 0;
    std::iter::from_fn(move || {
        if rest.is_empty() {
            return None;
        }
        let cut = rest
            .as_bytes()
            .get(reach..)
            .and_then(|tail| tail.windows(3).position(|w| w == b"\n[["))
            .map_or(rest.len(), |at| reach + at + 1);
        let (stretch, after) = rest.split_at(cut);
        rest = after;
        reach = at_least;
        Some(stretch)
    })
}

/// The file read one stretch after another, or `None` where it is not laid
/// out so that this is the same as reading it whole. `None` says nothing is
/// wrong with the file: the caller reads it whole to find out.
///
/// A stretch that parses ends where a statement ends, so the `[[` the next one
/// starts with opens a table and is not text inside a string. What is left to
/// rule out is a stretch that leans on another: the lines before the first
/// table may hold `meta` and nothing else, and no later stretch may hold
/// `meta`. A `[table.inside]` cut off from the `[[table]]` it belongs to is a
/// stretch that does not parse.
fn a_stretch_at_a_time(text: &str, at_least: usize) -> Option<TomlCatalog> {
    let mut stretches = stretches(text, at_least);
    let head: TomlStretch = toml::from_str(stretches.next()?).ok()?;
    if head.skipped.is_some()
        || head.packages.is_some()
        || head.files.is_some()
        || head.marks.is_some()
    {
        return None;
    }
    let mut doc = TomlCatalog {
        meta: head.meta?,
        skipped: Vec::new(),
        packages: Vec::new(),
        files: Vec::new(),
        marks: Vec::new(),
    };
    for stretch in stretches {
        let part: TomlStretch = toml::from_str(stretch).ok()?;
        if part.meta.is_some() {
            return None;
        }
        doc.skipped.extend(part.skipped.into_iter().flatten());
        doc.packages.extend(part.packages.into_iter().flatten());
        doc.files.extend(part.files.into_iter().flatten());
        doc.marks.extend(part.marks.into_iter().flatten());
    }
    Some(doc)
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

/// The catalog as text. Written here, not through a document the TOML library
/// builds first (D9): the store stays a text file a person reads in a diff,
/// and a write holds the text and nothing else. `meta` first and alone, every
/// list as `[[tables]]` from the stretch reader's cut, a sub-table after all
/// the scalar keys of its element (TOML gives every key after `[files.args]`
/// to that table), and empty lists left out for a hand-appended `[[marks]]`.
pub fn to_catalog_string(catalog: &Catalog) -> String {
    let mut out = String::with_capacity(catalog.files().len() * 256 + 2048);
    out.push_str("[meta]\n");
    line(&mut out, "root", &catalog.root);
    line(&mut out, "scanned_at", &catalog.scanned_at);
    line(&mut out, "host", &catalog.host);
    out.push_str("next_seq = ");
    out.push_str(&catalog.marks().next_seq().to_string());
    out.push('\n');

    for s in catalog.skipped() {
        out.push_str("\n[[skipped]]\n");
        line(&mut out, "path", &s.path);
        line(&mut out, "why", &s.why);
    }

    for p in catalog.packages() {
        out.push_str("\n[[packages]]\n");
        line(&mut out, "name", &p.name);
        line(&mut out, "kind", &p.kind);
        line(&mut out, "manager", &p.manager);
    }

    for e in catalog.files() {
        out.push_str("\n[[files]]\n");
        line(&mut out, "path", &e.path);
        line(&mut out, "state", e.state().as_str());
        line(&mut out, "decided_by", e.decided_by.as_str());
        if let Some(d) = &e.declaration {
            line(&mut out, "declaration", d);
        }
        if let Some(c) = e.category {
            line(&mut out, "category", c.as_str());
        }
        if !e.seen.present {
            out.push_str("present = false\n");
        }
        out.push_str("size = ");
        out.push_str(&e.seen.size.to_string());
        out.push('\n');
        if let Some(m) = &e.seen.modified {
            line(&mut out, "modified", m);
        }
        match &e.decision {
            Decision::BackedUp(call) => {
                line(&mut out, "recipe", &call.recipe);
                sub_table(&mut out, "files.args", &call.args);
            }
            Decision::NeedsBackup { declined } => sub_table(&mut out, "files.declined", declined),
            Decision::NotNeeded {
                removable,
                dead_link_to,
            } => {
                if *removable {
                    out.push_str("removable = true\n");
                }
                if let Some(to) = dead_link_to {
                    line(&mut out, "dead_link_to", to);
                }
            }
        }
    }

    for m in catalog.marks().marks() {
        out.push_str("\n[[marks]]\n");
        out.push_str("seq = ");
        out.push_str(&m.seq.to_string());
        out.push('\n');
        line(&mut out, "path", &m.path);
        line(&mut out, "mark", m.mark.as_str());
        if m.removable {
            out.push_str("removable = true\n");
        }
        if let Some(r) = &m.recipe {
            line(&mut out, "recipe", r);
        }
        sub_table(&mut out, "marks.args", &m.args);
    }
    out
}

fn line(out: &mut String, key: &str, value: &str) {
    key_line(out, key);
    out.push_str(" = ");
    quoted(out, value);
    out.push('\n');
}

fn key_line(out: &mut String, key: &str) {
    if !key.is_empty()
        && key
            .chars()
            .all(|c| c.is_ascii_alphanumeric() || c == '_' || c == '-')
    {
        out.push_str(key);
    } else {
        quoted(out, key);
    }
}

fn sub_table(out: &mut String, name: &str, rows: &BTreeMap<String, String>) {
    if rows.is_empty() {
        return;
    }
    out.push('[');
    out.push_str(name);
    out.push_str("]\n");
    for (key, value) in rows {
        key_line(out, key);
        out.push_str(" = ");
        quoted(out, value);
        out.push('\n');
    }
}

fn quoted(out: &mut String, s: &str) {
    out.push('"');
    for c in s.chars() {
        match c {
            '"' => out.push_str("\\\""),
            '\\' => out.push_str("\\\\"),
            '\u{8}' => out.push_str("\\b"),
            '\t' => out.push_str("\\t"),
            '\n' => out.push_str("\\n"),
            '\u{c}' => out.push_str("\\f"),
            '\r' => out.push_str("\\r"),
            c if (c as u32) < 0x20 || c as u32 == 0x7F => {
                use std::fmt::Write as _;
                let _ = write!(out, "\\u{:04X}", c as u32);
            }
            c => out.push(c),
        }
    }
    out.push('"');
}

/// Renaming over a link would leave the file it leads to as it was and a
/// plain file in the link's place, so the file is replaced where it is kept.
fn atomic_write(path: &Path, bytes: &[u8]) -> Result<()> {
    let path = &crate::catalog::where_it_leads(path)?;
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

    const META: &str = "[meta]\nroot = \"/x\"\nscanned_at = \"t\"\nhost = \"h\"\nnext_seq = 9\n";
    const A_FILE: &str = "[[files]]\npath = \"a\"\nstate = \"needs-backup\"\ndecided_by = \"chive\"\n\
                          [files.declined]\nrelink = \"not a symbolic link\"\n";
    const B_FILE: &str = "[[files]]\npath = \"b/\u{5d0}\"\nstate = \"backed-up\"\ndecided_by = \"owner\"\n\
                          recipe = \"relink\"\n[files.args]\ntarget = \"/x\"\n";
    const A_MARK: &str =
        "[[marks]]\nseq = 1\npath = \"a\"\nmark = \"backed-up\"\nrecipe = \"relink\"\n";

    #[test]
    fn what_chive_writes_is_read_a_stretch_at_a_time() {
        let text = to_catalog_string(&sample_catalog());
        for at_least in [1, STRETCH_BYTES] {
            let doc = a_stretch_at_a_time(&text, at_least).expect("no need to read it whole");
            assert_eq!(
                into_catalog(doc, Path::new("t.toml")).unwrap(),
                sample_catalog()
            );
        }
        assert_eq!(
            stretches(&text, 1).count(),
            1 + text.matches("\n[[").count(),
            "one stretch before the first table and one for each table"
        );
    }

    #[test]
    fn a_file_laid_out_any_other_way_reads_as_it_does_whole() {
        let usual = [META, A_FILE, B_FILE, A_MARK].concat();
        let cases: Vec<(&str, String)> = vec![
            ("the usual order", usual.clone()),
            ("only meta", META.to_string()),
            ("nothing", String::new()),
            ("windows line ends", usual.replace('\n', "\r\n")),
            ("tables indented", usual.replace("[[", "  [[")),
            ("meta last", [A_FILE, A_MARK, B_FILE, META].concat()),
            ("meta in the middle", [A_FILE, META, B_FILE].concat()),
            ("meta twice", [META, A_FILE, META].concat()),
            ("no meta", [A_FILE, B_FILE].concat()),
            (
                "a table header inside a string",
                format!(
                    "{META}[[skipped]]\npath = \"s\"\nwhy = \"\"\"\nfirst\n{A_FILE}\"\"\"\n{B_FILE}"
                ),
            ),
            (
                "a string that ends on a table's line",
                format!("{META}[[skipped]]\npath = \"s\"\nwhy = '''\n[[files]]'''\n{B_FILE}"),
            ),
            (
                "an empty list, then a table of the same name",
                format!("files = []\n{META}{A_FILE}"),
            ),
            (
                "a written-out list, then a table of another name",
                format!(
                    "files = [{{ path = \"z\", state = \"needs-backup\", decided_by = \"owner\" }}]\n\
                     {META}{A_MARK}"
                ),
            ),
            (
                "arguments given after another table",
                format!("{META}{A_MARK}{A_FILE}[marks.args]\ntarget = \"/y\"\n"),
            ),
            (
                "the same arguments given twice, a table apart",
                format!("{META}{B_FILE}{A_MARK}[files.args]\ntarget = \"/y\"\n"),
            ),
            (
                "a table that is also a list",
                format!("{META}{A_FILE}[files]\npath = \"c\"\n"),
            ),
            (
                "a key nobody reads",
                format!("{META}{A_FILE}{B_FILE}colour = \"red\"\n"),
            ),
            (
                "a table nobody reads",
                format!("{META}{A_FILE}[[notes]]\ntext = \"x\"\n{B_FILE}"),
            ),
            (
                "a line that is not TOML",
                format!("{META}{A_FILE}]]\n{B_FILE}"),
            ),
            ("two entries for one path", [META, A_FILE, A_FILE].concat()),
        ];
        let path = Path::new("t.toml");
        let mut read_and_refused = [0, 0];
        for (what, text) in &cases {
            let whole = whole(text, path)
                .and_then(|doc| into_catalog(doc, path))
                .map_err(|e| e.to_string());
            read_and_refused[usize::from(whole.is_err())] += 1;
            for at_least in [1, 60, STRETCH_BYTES] {
                let read = in_stretches_of(text, at_least, path).map_err(|e| e.to_string());
                assert_eq!(read, whole, "{what}, in stretches of {at_least}:\n{text}");
            }
        }
        assert!(
            read_and_refused.iter().all(|n| *n >= 8),
            "the cases are meant to be files chive reads and files it refuses, both: \
             {read_and_refused:?}"
        );
    }

    #[test]
    fn an_escaping_mark_path_is_refused_like_any_entry_path() {
        let text = "[meta]\nroot = \"/x\"\nscanned_at = \"t\"\nhost = \"h\"\n\
                    [[marks]]\nseq = 1\npath = \"../escape\"\nmark = \"not-needed\"\n";
        assert!(from_str(text, Path::new("t.toml")).is_err());
    }

    #[test]
    fn a_catalog_holding_every_kind_of_character_is_written_and_read_back() {
        let mut marks = MarkLog::default();
        marks.append(Mark::backed_up(
            "b/א",
            RecipeCall::new(
                "run-command",
                [
                    ("command", "echo 'a\"b' > '{dest}'"),
                    ("we ird key", "back\\slash"),
                ],
            ),
        ));
        let catalog = Catalog::new(
            "/home/user".into(),
            "2026-11-29T12:00:00+00:00".into(),
            "desktop".into(),
            vec![],
            marks,
        )
        .unwrap()
        .with_skipped(vec![Skipped {
            path: "tab\tand\"quote".into(),
            why: "could not be read: \u{1}\u{7f} é 中\nsecond line".into(),
        }]);
        let text = to_catalog_string(&catalog);

        // Every value stays on its line: no raw newline inside a string, so
        // the stretch reader never cuts one open and a diff shows whole rows.
        let tables = text.matches("\n[[").count();
        assert_eq!(stretches(&text, 1).count(), 1 + tables, "{text}");
        assert!(text.contains("\"we ird key\" = "), "{text}");
        assert!(text.contains("\\u0001"), "{text}");
        assert!(text.contains("\\u007F"), "{text}");

        let path = Path::new("t.toml");
        assert_eq!(from_str(&text, path).unwrap(), catalog);
        let dir = tempfile::tempdir().unwrap();
        let file = dir.path().join("catalog.toml");
        write(&catalog, &file).unwrap();
        assert_eq!(read(&file).unwrap(), catalog);
    }

    #[test]
    fn the_written_catalog_is_laid_out_for_a_person_and_the_stretch_reader() {
        let text = to_catalog_string(&sample_catalog());
        assert!(text.starts_with("[meta]\nroot = "), "{text}");
        let tables = text.matches("\n[[").count();
        assert_eq!(stretches(&text, 1).count(), 1 + tables, "{text}");
        // One list per section, in the order the schema names them, and a
        // sub-table after the scalar keys of its element.
        let tables: Vec<&str> = text
            .lines()
            .filter(|l| l.starts_with("[["))
            .map(|l| l.trim_start_matches("[").split(']').next().unwrap())
            .collect();
        assert_eq!(tables, vec!["files", "files", "marks", "marks"], "{text}");
        for element in text.split("\n[[files]]\n").skip(1) {
            let element = element.split("\n[[marks]]").next().unwrap();
            if let Some(at) = element.find("\n[files.") {
                assert!(element[..at].contains("size = "), "{element}");
                assert!(!element[at..].contains("size = "), "{element}");
            }
        }
        for element in text.split("\n[[marks]]\n").skip(1) {
            if let Some(at) = element.find("\n[marks.") {
                assert!(element[..at].contains("seq = "), "{element}");
            }
        }
    }
}
