//! What it takes for a file the archive owes to be absent from the machine
//! that restores: nothing at its place, or a directory there. Anything else at
//! the place is the file, and chive does not look inside it.

use std::path::Path;

use crate::harness::Env;

const PLACE: &str = "conf/tool.conf";

/// Each thing the register says can be at a file's place, with the shell text
/// that leaves it at `{dest}`.
const OCCUPANTS: [(&str, &str); 7] = [
    ("nothing", "true"),
    ("a directory", "mkdir '{dest}'"),
    (
        "a file, whatever is in it",
        "echo not what was scanned > '{dest}'",
    ),
    ("an empty file", ": > '{dest}'"),
    (
        "a link that leads to a file",
        "ln -s ../elsewhere.txt '{dest}'",
    ),
    ("a link that leads to a directory", "ln -s . '{dest}'"),
    ("a link that leads nowhere", "ln -s nowhere-at-all '{dest}'"),
];

struct Row {
    occupant: String,
    the_file_is: String,
    under_refuse: String,
    a_recipe_that_leaves_it: String,
}

/// The table in `docs/spec/decisions.md` (D3), row by row.
fn what_the_register_says_is_at_a_files_place() -> Vec<Row> {
    let register = include_str!("../docs/spec/decisions.md");
    let heading = "| What is at the file's place |";
    let mut table = register
        .lines()
        .skip_while(|l| !l.starts_with(heading))
        .take_while(|l| l.starts_with('|'));
    table
        .next()
        .unwrap_or_else(|| panic!("decisions.md (D3) has no table headed {heading:?}"));
    table
        .next()
        .expect("the table in decisions.md (D3) is ruled");
    table
        .map(|line| {
            let cells: Vec<&str> = line.trim_matches('|').split('|').map(str::trim).collect();
            let [occupant, the_file_is, under_refuse, a_recipe_that_leaves_it] = cells[..] else {
                panic!("a row of the table in decisions.md (D3) has four cells: {line}");
            };
            Row {
                occupant: occupant.to_string(),
                the_file_is: the_file_is.to_string(),
                under_refuse: under_refuse.to_string(),
                a_recipe_that_leaves_it: a_recipe_that_leaves_it.to_string(),
            }
        })
        .collect()
}

/// Rebuilds the file from a copy kept outside the home.
const FROM_A_COPY: &str = "cp '{copy}' '{dest}'";

/// A machine whose archive owes [`PLACE`] to `recipe`, and where nothing is
/// at that place any more.
fn a_machine_owed_the_file(name: &str, recipe: &str) -> Env {
    let env = Env::new(name);
    env.put(PLACE, "as it was scanned");
    env.put("elsewhere.txt", "x");
    let copy = env.root.join("copy-of-tool.conf");
    std::fs::write(&copy, "as it was scanned").unwrap();
    env.scan();
    let recipe = recipe.replace("{copy}", copy.to_str().unwrap());
    env.ok(&["mark", PLACE, "backed-up", "--command", &recipe]);
    std::fs::remove_file(env.home.join(PLACE)).unwrap();
    env
}

fn leave(what: &str, dest: &Path) {
    let made = std::process::Command::new("sh")
        .arg("-c")
        .arg(what.replace("{dest}", dest.to_str().unwrap()))
        .status()
        .unwrap();
    assert!(made.success(), "{what}");
}

/// What is at `path`, told apart as finely as anything here can change it.
fn seen_at(path: &Path) -> String {
    let Ok(meta) = std::fs::symlink_metadata(path) else {
        return "nothing".into();
    };
    if meta.is_dir() {
        let inside = std::fs::read_dir(path).unwrap().count();
        format!("a directory holding {inside}")
    } else if meta.file_type().is_symlink() {
        format!("a link to {}", std::fs::read_link(path).unwrap().display())
    } else {
        format!(
            "a file reading {:?}",
            std::fs::read_to_string(path).unwrap()
        )
    }
}

#[derive(Debug, Clone, Copy, PartialEq, Eq)]
enum UnderRefuse {
    RebuildsIt,
    LeavesItAlone,
    RefusesItByName,
}

#[derive(Debug, Clone, Copy, PartialEq, Eq)]
enum ARecipeHas {
    Restored,
    Failed,
}

/// What the binary does, under `refuse`, about a file whose place holds
/// `occupant`.
fn restore_under_refuse(name: &str, occupant: &str, leaves_it: &str) -> UnderRefuse {
    let env = a_machine_owed_the_file(name, FROM_A_COPY);
    let place = env.home.join(PLACE);
    leave(leaves_it, &place);
    let before = seen_at(&place);
    let (out, code) = env.run(&["restore", "--yes"]);
    let untouched = || {
        assert_eq!(seen_at(&place), before, "{occupant}:\n{out}");
        assert!(!out.contains("running:"), "{occupant}:\n{out}");
    };
    if out.contains(&format!("restored:     {PLACE}")) {
        assert_eq!(code, 0, "{occupant}:\n{out}");
        assert_eq!(env.read(PLACE), "as it was scanned", "{occupant}");
        UnderRefuse::RebuildsIt
    } else if out.contains("Already here, left alone: 1") {
        assert_eq!(code, 0, "{occupant}:\n{out}");
        untouched();
        UnderRefuse::LeavesItAlone
    } else if out.contains("Refused") && out.contains(&format!("{PLACE} is {occupant}")) {
        assert_eq!(code, 3, "{occupant}:\n{out}");
        untouched();
        UnderRefuse::RefusesItByName
    } else {
        panic!("{occupant}: restore neither rebuilt, left alone nor refused the file:\n{out}")
    }
}

/// What the binary says of a recipe that leaves `occupant` at the file's
/// place and exits 0.
fn a_recipe_that_leaves(name: &str, occupant: &str, leaves_it: &str) -> ARecipeHas {
    let env = a_machine_owed_the_file(name, leaves_it);
    let (out, code) = env.run(&["restore", "--yes"]);
    if out.contains(&format!("restored:     {PLACE}")) {
        assert_eq!(code, 0, "{occupant}:\n{out}");
        ARecipeHas::Restored
    } else if out.contains(&format!("failed:       {PLACE}")) {
        assert_eq!(code, 1, "{occupant}:\n{out}");
        ARecipeHas::Failed
    } else {
        panic!("{occupant}: the recipe neither restored the file nor failed:\n{out}")
    }
}

/// The ruling, said here and read from nowhere. The register can be rewritten
/// and the program with it; this cannot change without someone changing it.
#[test]
#[cfg(unix)]
fn only_nothing_and_a_directory_make_a_file_absent() {
    for (n, (occupant, leaves_it)) in OCCUPANTS.into_iter().enumerate() {
        let (under_refuse, a_recipe_has) = match occupant {
            "nothing" => (UnderRefuse::RebuildsIt, ARecipeHas::Failed),
            "a directory" => (UnderRefuse::RefusesItByName, ARecipeHas::Failed),
            _ => (UnderRefuse::LeavesItAlone, ARecipeHas::Restored),
        };
        assert_eq!(
            restore_under_refuse(&format!("ruled_refuse_{n}"), occupant, leaves_it),
            under_refuse,
            "{occupant} is at the file's place"
        );
        assert_eq!(
            a_recipe_that_leaves(&format!("ruled_recipe_{n}"), occupant, leaves_it),
            a_recipe_has,
            "a recipe left {occupant} at the file's place"
        );
    }
}

#[test]
#[cfg(unix)]
fn a_file_is_here_or_absent_exactly_as_the_register_says() {
    let rows = what_the_register_says_is_at_a_files_place();
    assert_eq!(
        rows.iter().map(|r| r.occupant.as_str()).collect::<Vec<_>>(),
        OCCUPANTS.map(|(occupant, _)| occupant),
        "decisions.md (D3) and this test must name the same things: each one needs shell \
         text here that leaves it at a file's place"
    );

    for (n, (row, (occupant, leaves_it))) in rows.iter().zip(OCCUPANTS).enumerate() {
        let here = match row.the_file_is.as_str() {
            "here" => true,
            "absent" => false,
            other => panic!("{occupant}: the file is {other:?} in decisions.md (D3)"),
        };
        let under_refuse = match row.under_refuse.as_str() {
            "rebuilds it" => UnderRefuse::RebuildsIt,
            "leaves it alone" => UnderRefuse::LeavesItAlone,
            "refuses it by name" => UnderRefuse::RefusesItByName,
            other => panic!("{occupant}: under refuse, {other:?} in decisions.md (D3)"),
        };
        let a_recipe_has = match row.a_recipe_that_leaves_it.as_str() {
            "restored" => ARecipeHas::Restored,
            "failed" => ARecipeHas::Failed,
            other => panic!("{occupant}: a recipe that leaves it {other:?} in decisions.md (D3)"),
        };
        assert_eq!(
            (
                under_refuse == UnderRefuse::LeavesItAlone,
                a_recipe_has == ARecipeHas::Restored
            ),
            (here, here),
            "{occupant}: a file is left alone, and a recipe has restored it, exactly when \
             decisions.md (D3) says it is here"
        );

        assert_eq!(
            restore_under_refuse(&format!("absent_refuse_{n}"), occupant, leaves_it),
            under_refuse,
            "{occupant} is at the file's place"
        );
        assert_eq!(
            a_recipe_that_leaves(&format!("absent_recipe_{n}"), occupant, leaves_it),
            a_recipe_has,
            "a recipe left {occupant} at the file's place"
        );
    }
}

#[test]
fn a_directory_where_a_file_belongs_keeps_everything_in_it() {
    let env = a_machine_owed_the_file("absent_dir_kept", FROM_A_COPY);
    env.put(&format!("{PLACE}/precious.txt"), "x");

    let plan = env.exits(3, &["restore", "--dry-run"]);
    assert!(plan.contains("Will run 0 command(s)"), "{plan}");
    let out = env.exits(3, &["restore", "--yes"]);
    assert!(out.contains("policy.restore.overwrite"), "{out}");
    assert_eq!(env.read(&format!("{PLACE}/precious.txt")), "x");
}

#[test]
fn a_recipe_that_made_a_directory_is_told_what_it_made() {
    let env = a_machine_owed_the_file("absent_dir_made", "mkdir '{dest}'");
    let out = env.exits(1, &["restore", "--yes"]);
    assert!(
        out.contains("the commands succeeded, but a directory is at"),
        "{out}"
    );
    assert!(
        env.home.join(PLACE).is_dir(),
        "what the recipe made is not chive's to delete"
    );
}
