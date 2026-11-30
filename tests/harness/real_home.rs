//! A catalog as `chive scan` writes one for a developer's home, at any size.
//!
//! The entries are built through `Catalog::new`, so the catalog is one chive
//! could have written. The mix of states and the text of each entry are copied
//! from what a scan records: checkouts with a pushed branch, loose documents
//! and pictures no recipe claims, links, and what the owner marked not needed.

use std::path::Path;

use chive::catalog::{Catalog, Package, Skipped};
use chive::mark::{Mark, MarkKind, MarkLog};
use chive::model::{Category, DecidedBy, Decision, FileEntry, RecipeCall, Seen};

/// The same sequence on every run, so two measurements are of the same file.
struct Dice(u64);

impl Dice {
    fn roll(&mut self, sides: usize) -> usize {
        self.0 = self
            .0
            .wrapping_mul(6364136223846793005)
            .wrapping_add(1442695040888963407);
        ((self.0 >> 33) as usize) % sides
    }

    fn pick<'a>(&mut self, from: &[&'a str]) -> &'a str {
        from[self.roll(from.len())]
    }
}

const NOT_IN_A_REPO: [(&str, &str); 3] = [
    ("checkout-repo", "not inside a git work tree"),
    (
        "install-package",
        "no package manager keeps files in a place like this",
    ),
    ("relink", "not a symbolic link"),
];

const NOT_PUSHED: [(&str, &str); 3] = [
    (
        "checkout-repo",
        "git tracks it, but the branch being worked on follows no branch on a remote, so nothing says which pushed commit holds it (push it with `git push -u`)",
    ),
    (
        "install-package",
        "no package manager keeps files in a place like this",
    ),
    ("relink", "not a symbolic link"),
];

const WORDS: [&str; 24] = [
    "parser",
    "render",
    "storage",
    "network",
    "handlers",
    "models",
    "fixtures",
    "components",
    "migrations",
    "templates",
    "vendor",
    "internal",
    "scripts",
    "assets",
    "reports",
    "invoices",
    "receipts",
    "letters",
    "drafts",
    "archive",
    "shared",
    "client",
    "server",
    "common",
];

/// A catalog of `files` entries for a home at `root`.
pub fn catalog(root: &Path, files: usize) -> Catalog {
    let mut dice = Dice(0x5eed);
    let mut entries = Vec::with_capacity(files);
    let mut marks = MarkLog::default();
    for i in 0..files {
        // Out of a hundred files: 38 in a pushed checkout, 4 in one that is
        // not pushed, 50 loose, 2 links, 6 not needed.
        entries.push(match i % 100 {
            0..38 => checked_out(&mut dice, i),
            38..42 => unpushed(&mut dice, i),
            42..92 => loose(&mut dice, i),
            92..94 => link(&mut dice, i),
            _ => not_needed(&mut dice, i),
        });
    }
    for i in 0..300 {
        let path = format!("Downloads/{}-{i:03}", dice.pick(&WORDS));
        marks.append(match i % 3 {
            0 => Mark::removable(path),
            1 => Mark::plain(path, MarkKind::NotNeeded),
            _ => Mark::backed_up(
                path,
                RecipeCall::new(
                    "run-command",
                    [("command", "rsync -a nas:backup/'{path}' '{dest}'")],
                ),
            ),
        });
    }
    let packages = (0..180)
        .map(|i| Package {
            name: format!("{}-{i:03}", dice.pick(&WORDS)),
            kind: "homebrew".into(),
            manager: "brew".into(),
        })
        .collect();
    let skipped = (0..12)
        .map(|i| Skipped {
            path: format!("Library/Containers/app-{i:02}"),
            why: "permission denied".into(),
        })
        .collect();
    Catalog::new(
        root.to_string_lossy().into_owned(),
        "2026-11-30T19:24:31.981498+00:00".into(),
        "pine".into(),
        entries,
        marks,
    )
    .expect("a valid catalog")
    .with_packages(packages)
    .with_skipped(skipped)
}

fn seen(dice: &mut Dice) -> Seen {
    Seen {
        present: true,
        size: (dice.roll(1 << 20) * (1 + dice.roll(16))) as i64,
        modified: Some(format!(
            "202{}-{:02}-{:02}T{:02}:{:02}:{:02}Z",
            dice.roll(7),
            1 + dice.roll(12),
            1 + dice.roll(28),
            dice.roll(24),
            dice.roll(60),
            dice.roll(60)
        )),
    }
}

fn declined(reasons: &[(&str, &str); 3]) -> Decision {
    Decision::NeedsBackup {
        declined: reasons
            .iter()
            .map(|(recipe, why)| (recipe.to_string(), why.to_string()))
            .collect(),
    }
}

fn in_a_repo(dice: &mut Dice, i: usize) -> (String, String) {
    let repo = format!("src/repo-{:02}", dice.roll(40));
    let ext = dice.pick(&["rs", "rs", "ts", "py", "go", "md", "toml", "json"]);
    let file = format!(
        "{}/{}/{}/{}_{i}.{ext}",
        dice.pick(&["src", "crates", "packages", "tests", "docs"]),
        dice.pick(&WORDS),
        dice.pick(&WORDS),
        dice.pick(&WORDS),
    );
    (repo, file)
}

fn checked_out(dice: &mut Dice, i: usize) -> FileEntry {
    let (repo, file) = in_a_repo(dice, i);
    FileEntry {
        path: format!("{repo}/{file}"),
        decision: Decision::BackedUp(RecipeCall::new(
            "checkout-repo",
            [
                ("branch", "main"),
                ("file", file.as_str()),
                ("repo", repo.as_str()),
            ],
        )),
        decided_by: DecidedBy::Chive,
        declaration: None,
        category: Some(Category::Code),
        seen: seen(dice),
    }
}

fn unpushed(dice: &mut Dice, i: usize) -> FileEntry {
    let (repo, file) = in_a_repo(dice, i);
    FileEntry {
        path: format!("{repo}/{file}"),
        decision: declined(&NOT_PUSHED),
        decided_by: DecidedBy::Chive,
        declaration: None,
        category: Some(Category::Code),
        seen: seen(dice),
    }
}

fn loose(dice: &mut Dice, i: usize) -> FileEntry {
    let (path, category) = match dice.roll(5) {
        0 => (
            format!(
                "Pictures/20{:02}/{}/IMG_{i:07}.jpg",
                10 + dice.roll(17),
                dice.pick(&WORDS)
            ),
            Category::Image,
        ),
        1 => (
            format!(
                "Documents/{}/{}/{}-{i}.pdf",
                dice.pick(&WORDS),
                dice.pick(&WORDS),
                dice.pick(&WORDS)
            ),
            Category::Document,
        ),
        2 => (
            format!(
                "Library/Application Support/{}/{}/{i:08x}.sqlite",
                dice.pick(&WORDS),
                dice.pick(&WORDS)
            ),
            Category::Data,
        ),
        3 => (
            format!(
                ".config/{}/{}/{}-{i}.toml",
                dice.pick(&WORDS),
                dice.pick(&WORDS),
                dice.pick(&WORDS)
            ),
            Category::Config,
        ),
        _ => (
            format!(
                "Music/{}/{}/{:02} track {i}.flac",
                dice.pick(&WORDS),
                dice.pick(&WORDS),
                1 + dice.roll(20)
            ),
            Category::Audio,
        ),
    };
    FileEntry {
        path,
        decision: declined(&NOT_IN_A_REPO),
        decided_by: DecidedBy::Chive,
        declaration: None,
        category: Some(category),
        seen: seen(dice),
    }
}

fn link(dice: &mut Dice, i: usize) -> FileEntry {
    let name = dice.pick(&WORDS);
    FileEntry {
        path: format!(".local/bin/{name}-{i}"),
        decision: Decision::BackedUp(RecipeCall::new(
            "relink",
            [(
                "target",
                format!("/opt/homebrew/Cellar/{name}/1.{i}/bin/{name}"),
            )],
        )),
        decided_by: DecidedBy::Chive,
        declaration: None,
        category: None,
        seen: seen(dice),
    }
}

fn not_needed(dice: &mut Dice, i: usize) -> FileEntry {
    let by_rule = i.is_multiple_of(2);
    FileEntry {
        path: format!(
            "Downloads/{}/{}-{i}.zip",
            dice.pick(&WORDS),
            dice.pick(&WORDS)
        ),
        decision: Decision::NotNeeded {
            removable: by_rule,
            dead_link_to: None,
        },
        decided_by: if by_rule {
            DecidedBy::Rule
        } else {
            DecidedBy::Owner
        },
        declaration: None,
        category: Some(Category::Archive),
        seen: seen(dice),
    }
}
