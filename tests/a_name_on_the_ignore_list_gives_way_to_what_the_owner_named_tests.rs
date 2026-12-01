//! The ignore list is a guess about a name. A directory with a listed name is
//! not looked inside, and that says nothing of the files in it. What the owner
//! named, by scanning it, marking it or declaring it, is looked at whatever it
//! is called, and nothing else behind the name is.

use std::collections::BTreeSet;

use crate::harness::Env;

/// A directory of the owner's own work, with a name the list holds.
const BUILD: &str = "Documents/build";
const THESIS: &str = "Documents/build/thesis.pdf";
const FIGURE: &str = "Documents/build/figures/one.svg";

/// Everything the register says an owner may have said, in its order.
const SAID: [&str; 12] = [
    "nothing",
    "`chive scan Documents/build`",
    "`chive mark Documents/build needs-backup`",
    "`chive mark Documents/build not-needed`",
    "`chive mark Documents/build backed-up --command …`",
    "`chive mark Documents/build guess-first`",
    "`chive mark Documents/build needs-backup`, then `chive unmark Documents/build`",
    "a `[[backup]]` row whose `path` is `Documents/build`",
    "`chive mark Documents/build/thesis.pdf needs-backup`",
    "`chive mark Documents/build/thesis.pdf needs-backup`, then `chive unmark Documents/build/thesis.pdf`",
    "`chive mark Documents/build/figures needs-backup`",
    "`chive mark Documents not-needed`",
];

const HOW: &str = "cp '/mnt/nas/{path}' '{dest}'";

/// What the binary did on a machine where the owner said one thing.
#[derive(Debug, PartialEq, Eq)]
struct Outcome {
    looked_inside: bool,
    /// The files of `Documents/build` the catalog holds, named from there.
    holds: BTreeSet<String>,
}

/// One row of the catalog, as far as a verb and a scan must agree on it.
type Decided = (String, String, String, String);

fn decided_under(env: &Env, dir: &str) -> Vec<Decided> {
    let catalog = env.catalog();
    let rows = catalog.get("files").and_then(|f| f.as_array());
    let text = |row: &toml::Value, key: &str| {
        row.get(key)
            .and_then(|v| v.as_str())
            .unwrap_or_default()
            .to_string()
    };
    rows.into_iter()
        .flatten()
        .filter(|row| dir.is_empty() || text(row, "path").starts_with(&format!("{dir}/")))
        .map(|row| {
            (
                text(row, "path"),
                text(row, "state"),
                text(row, "decided_by"),
                text(row, "recipe"),
            )
        })
        .collect()
}

/// The places a scan says it did not look inside.
fn not_looked_inside(scan_said: &str) -> BTreeSet<String> {
    scan_said
        .lines()
        .skip_while(|l| !l.starts_with("Not looked inside"))
        .skip(1)
        .take_while(|l| l.starts_with("  "))
        .filter_map(|l| l.trim().split_once("  "))
        .flat_map(|(_, places)| places.split(", "))
        .map(str::to_string)
        .collect()
}

/// Lay out a home, let the owner say `said`, and scan once more.
fn after_the_owner_has_said(said: &str) -> Outcome {
    let env = Env::new("listed_name");
    env.put(THESIS, "x");
    env.put(FIGURE, "x");
    env.put("Documents/notes.txt", "x");
    let home = env.home.to_str().unwrap().to_string();
    let build = env.home.join(BUILD).to_str().unwrap().to_string();

    let mut scanned = home.as_str();
    let mut below = BUILD;
    let verbs: &[&[&str]] = match said {
        "nothing" => &[],
        "`chive scan Documents/build`" => {
            scanned = build.as_str();
            below = "";
            &[]
        }
        "`chive mark Documents/build needs-backup`" => &[&["mark", BUILD, "needs-backup"]],
        "`chive mark Documents/build not-needed`" => &[&["mark", BUILD, "not-needed"]],
        "`chive mark Documents/build backed-up --command …`" => {
            &[&["mark", BUILD, "backed-up", "--command", HOW]]
        }
        "`chive mark Documents/build guess-first`" => &[&["mark", BUILD, "guess-first"]],
        "`chive mark Documents/build needs-backup`, then `chive unmark Documents/build`" => {
            &[&["mark", BUILD, "needs-backup"], &["unmark", BUILD]]
        }
        "a `[[backup]]` row whose `path` is `Documents/build`" => {
            env.library(
                "mine.toml",
                &format!(
                    "[[backup]]\npath = {BUILD:?}\nrecipe = \"run-command\"\nargs = {{ command = {HOW:?} }}\n"
                ),
            );
            &[]
        }
        "`chive mark Documents/build/thesis.pdf needs-backup`" => {
            &[&["mark", THESIS, "needs-backup"]]
        }
        "`chive mark Documents/build/thesis.pdf needs-backup`, then `chive unmark Documents/build/thesis.pdf`" => {
            &[&["mark", THESIS, "needs-backup"], &["unmark", THESIS]]
        }
        "`chive mark Documents/build/figures needs-backup`" => {
            &[&["mark", "Documents/build/figures", "needs-backup"]]
        }
        "`chive mark Documents not-needed`" => &[&["mark", "Documents", "not-needed"]],
        other => panic!("no machine on which the owner has said {other:?}"),
    };

    env.ok(&["scan", scanned]);
    for verb in verbs {
        env.ok(verb);
    }
    let written = decided_under(&env, below);
    let scan_said = env.ok(&["scan", scanned]);
    assert_eq!(
        decided_under(&env, below),
        written,
        "{said}: the next scan wrote something else than the command did"
    );

    let from_build = |path: &str| match below {
        "" => path.to_string(),
        dir => path[dir.len() + 1..].to_string(),
    };
    Outcome {
        looked_inside: !not_looked_inside(&scan_said).contains(BUILD),
        holds: written.iter().map(|(path, ..)| from_build(path)).collect(),
    }
}

fn files(names: &[&str]) -> BTreeSet<String> {
    names.iter().map(|n| n.to_string()).collect()
}

struct Row {
    said: String,
    it_is: String,
    the_catalog_holds: String,
}

/// The table in `docs/spec/decisions.md` (D46), row by row.
fn what_the_register_says_of_a_listed_name() -> Vec<Row> {
    let register = include_str!("../docs/spec/decisions.md");
    let heading = "| What the owner has said |";
    let mut table = register
        .lines()
        .skip_while(|l| !l.starts_with(heading))
        .take_while(|l| l.starts_with('|'));
    table
        .next()
        .unwrap_or_else(|| panic!("decisions.md (D46) has no table headed {heading:?}"));
    table
        .next()
        .expect("the table in decisions.md (D46) is ruled");
    table
        .map(|line| {
            let cells: Vec<&str> = line.trim_matches('|').split('|').map(str::trim).collect();
            let [said, it_is, the_catalog_holds] = cells[..] else {
                panic!("a row of the table in decisions.md (D46) has three cells: {line}");
            };
            Row {
                said: said.to_string(),
                it_is: it_is.to_string(),
                the_catalog_holds: the_catalog_holds.to_string(),
            }
        })
        .collect()
}

#[test]
fn a_listed_directory_is_looked_inside_exactly_when_the_register_says() {
    let rows = what_the_register_says_of_a_listed_name();
    let said: Vec<&str> = rows.iter().map(|r| r.said.as_str()).collect();
    assert_eq!(
        said, SAID,
        "decisions.md (D46) and this test list different things an owner may say"
    );
    for row in rows {
        let ruled = Outcome {
            looked_inside: match row.it_is.as_str() {
                "looked inside" => true,
                "not looked inside" => false,
                other => panic!("{}: the register says it is {other:?}", row.said),
            },
            holds: match row.the_catalog_holds.as_str() {
                "every file" => files(&["thesis.pdf", "figures/one.svg"]),
                "that file" => files(&["thesis.pdf"]),
                "the files of that folder" => files(&["figures/one.svg"]),
                "nothing" => files(&[]),
                other => panic!(
                    "{}: the register says the catalog holds {other:?}",
                    row.said
                ),
            },
        };
        assert_eq!(after_the_owner_has_said(&row.said), ruled, "{}", row.said);
    }
}

#[test]
fn only_what_the_owner_named_is_looked_at_behind_a_listed_name() {
    let every_file: &[&str] = &["thesis.pdf", "figures/one.svg"];
    let ruled: [(bool, &[&str]); 12] = [
        (false, &[]),
        (true, every_file),
        (true, every_file),
        (true, every_file),
        (true, every_file),
        (true, every_file),
        (false, &[]),
        (true, every_file),
        (false, &["thesis.pdf"]),
        (false, &[]),
        (false, &["figures/one.svg"]),
        (false, &[]),
    ];
    for (said, (looked_inside, holds)) in SAID.iter().zip(ruled) {
        let ruled = Outcome {
            looked_inside,
            holds: files(holds),
        };
        assert_eq!(after_the_owner_has_said(said), ruled, "{said}");
    }
}

#[test]
fn a_folder_the_owner_backed_up_is_rebuilt_whatever_it_is_called() {
    let env = Env::new("listed_name_restored");
    let nas = env.root.join("nas");
    std::fs::create_dir_all(nas.join(BUILD)).unwrap();
    std::fs::write(nas.join(THESIS), "the thesis").unwrap();
    env.put(THESIS, "the thesis");
    env.scan();
    let how = format!("cp '{}/{{path}}' '{{dest}}'", nas.display());
    env.ok(&["mark", BUILD, "backed-up", "--command", &how]);
    env.scan();

    std::fs::remove_file(env.home.join(THESIS)).unwrap();
    let said = env.scan();
    assert!(
        said.contains("1 backed-up file is not here any more"),
        "{said}"
    );
    env.ok(&["restore", "--yes"]);
    assert_eq!(env.read(THESIS), "the thesis");
}

#[test]
fn the_list_applies_again_inside_a_directory_the_owner_named() {
    let env = Env::new("listed_name_inside");
    env.put(THESIS, "x");
    env.put("Documents/build/node_modules/pkg/index.js", "x");
    env.scan();
    env.ok(&["mark", BUILD, "needs-backup"]);
    let said = env.scan();

    assert_eq!(env.entry(THESIS).decided_by(), "owner");
    assert!(
        env.find_entry("Documents/build/node_modules/pkg/index.js")
            .is_none(),
        "{}",
        env.catalog_text()
    );
    assert_eq!(
        not_looked_inside(&said),
        files(&["Documents/build/node_modules"]),
        "{said}"
    );
}

#[test]
fn taking_a_mark_back_says_that_the_directory_is_not_looked_inside() {
    let env = Env::new("listed_name_taken_back");
    env.put(THESIS, "x");
    env.put(FIGURE, "x");
    env.scan();
    env.ok(&["mark", BUILD, "needs-backup"]);
    env.ok(&["mark", THESIS, "not-needed"]);

    let said = env.ok(&["unmark", BUILD]);
    assert!(
        said.contains(
            "a folder chive does not look inside: `build` is on the ignore list, \
             and neither a mark nor a `[[backup]]` row names it"
        ),
        "{said}"
    );
    assert!(
        said.contains("1 file(s) in it are still in the catalog"),
        "{said}"
    );

    let said = env.ok(&["unmark", THESIS]);
    assert!(
        said.contains(
            "not in the catalog: Documents/build is not looked inside (`build` is on the \
             ignore list), and neither a mark nor a `[[backup]]` row names this path"
        ),
        "{said}"
    );
    assert!(
        env.catalog().get("files").is_none(),
        "{}",
        env.catalog_text()
    );
}

#[test]
fn a_name_the_owner_put_on_the_list_gives_way_to_their_mark_as_well() {
    let env = Env::new("listed_name_owners_list");
    env.config("ignore = [\"vendor\"]\n");
    env.put("vendor/lib.c", "x");
    env.put("scratch/a.txt", "x");
    env.put("kept.txt", "x");
    env.scan();
    assert!(env.find_entry("vendor/lib.c").is_none());

    env.ok(&["mark", "vendor", "needs-backup"]);
    env.ok(&["mark", "scratch", "needs-backup"]);
    let said = env.ok(&["scan", env.home.to_str().unwrap(), "--ignore", "scratch"]);
    assert!(!said.contains("Not looked inside"), "{said}");
    assert_eq!(env.entry("vendor/lib.c").decided_by(), "owner");
    assert_eq!(env.entry("scratch/a.txt").decided_by(), "owner");
}

#[test]
fn a_listed_name_is_no_verdict_and_clean_leaves_what_is_behind_it() {
    let env = Env::new("listed_name_clean");
    env.put("Downloads/old.iso", "x");
    env.put("Downloads/build/thesis.pdf", "x");
    env.scan();
    env.ok(&["mark", "Downloads", "not-needed", "--removable"]);
    env.scan();
    env.ok(&["clean", "--force"]);

    assert!(!env.has("Downloads/old.iso"));
    assert!(env.has("Downloads/build/thesis.pdf"));
    assert!(env.find_entry("Downloads/build/thesis.pdf").is_none());
}

/// The names under "Ignore list" in `target-state.md`, in its order.
fn the_names_the_spec_lists() -> Vec<String> {
    let spec = include_str!("../docs/spec/target-state.md");
    let section = spec
        .split("\n## ")
        .find(|s| s.starts_with("Ignore list\n"))
        .expect("target-state.md has an Ignore list section");
    section
        .lines()
        .filter_map(|l| l.strip_prefix("- `")?.strip_suffix('`'))
        .map(str::to_string)
        .collect()
}

/// The names a scan with no settings does not look inside, out of `names`.
fn the_names_a_scan_skips(machine: &str, names: &[&str]) -> BTreeSet<String> {
    let env = Env::new(machine);
    for name in names {
        env.put(&format!("{name}/inside.txt"), "x");
    }
    let said = env.scan();
    let skipped = not_looked_inside(&said);
    for name in names {
        assert_eq!(
            env.find_entry(&format!("{name}/inside.txt")).is_none(),
            skipped.contains(*name),
            "{name}: {said}"
        );
    }
    skipped
}

#[test]
fn the_spec_the_code_and_the_settings_file_list_the_same_names() {
    let spec = the_names_the_spec_lists();
    assert_eq!(spec, chive::config::DEFAULT_IGNORE, "src/config.rs");

    let env = Env::new("listed_name_settings");
    env.ok(&["config", "init"]);
    let settings = std::fs::read_to_string(env.store.join("config.toml")).unwrap();
    let offered = settings
        .lines()
        .find_map(|l| l.strip_prefix("# ignore = "))
        .expect("the settings file `config init` writes shows the default list");
    let offered: Vec<String> = offered
        .trim_matches(['[', ']'])
        .split(", ")
        .map(|n| n.trim_matches('"').to_string())
        .collect();
    assert_eq!(spec, offered, "the file `chive config init` writes");

    let mut names: Vec<&str> = spec.iter().map(String::as_str).collect();
    let listed = files(&names);
    names.push("src");
    assert_eq!(the_names_a_scan_skips("listed_name_spec", &names), listed);
}

#[test]
fn ten_names_are_on_the_list_and_a_word_like_any_other_is_not() {
    let listed = [
        ".git",
        ".svn",
        "node_modules",
        "target",
        "__pycache__",
        ".cache",
        "dist",
        "build",
        ".next",
        ".nuxt",
    ];
    let mut names = listed.to_vec();
    names.extend(["out", "bin", "vendor", ".venv", "Documents"]);
    assert_eq!(
        the_names_a_scan_skips("listed_name_ten", &names),
        files(&listed)
    );
}
