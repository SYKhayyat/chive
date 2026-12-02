//! One command at a time changes a store. The commands that only read take
//! no lock and are answered while another chive is at work. A command that
//! has to fetch a git declaration first writes a checkout into the store, so
//! for that once it is a command that writes, and it waits its turn.

#![cfg(unix)]

use std::collections::BTreeSet;
use std::path::Path;

use crate::harness::{Env, git};

/// Every command the register lists as taking no lock of its own, in its
/// order, with what the register says of the store's declarations.
const COMMANDS: [&str; 10] = [
    "`chive status`",
    "`chive holes`",
    "`chive stats`",
    "`chive config show`",
    "`chive clean --dry-run`",
    "`chive export --to <a file outside the store>`",
    "`chive library show`, every declaration fetched",
    "`chive library show`, a git declaration not fetched yet",
    "`chive restore --dry-run`, every declaration fetched",
    "`chive restore --dry-run`, a git declaration not fetched yet",
];

const DECLARATION: &str = r#"
[[recipe]]
name = "from-nas"
about = "copied back from the NAS"

[[recipe.variant]]
needs = ["cp"]
steps = [{ run = ["cp", "/mnt/nas/{path}", "{dest}"] }]
"#;

/// What a command did while another chive held the store.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
enum Met {
    Answered,
    Refused,
}

/// What a command left in the store that was not there before.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
enum Wrote {
    Nothing,
    TheCheckout,
}

/// Every file and directory under the store, but for the lock itself.
fn in_the_store(env: &Env) -> BTreeSet<String> {
    fn walk(dir: &Path, base: &Path, out: &mut BTreeSet<String>) {
        for entry in std::fs::read_dir(dir).into_iter().flatten().flatten() {
            let path = entry.path();
            let name = path
                .strip_prefix(base)
                .unwrap()
                .to_string_lossy()
                .into_owned();
            // What is inside a checkout is git's business.
            let is_checkout = path.join(".git").exists();
            out.insert(name);
            if path.is_dir() && !path.is_symlink() && !is_checkout {
                walk(&path, base, out);
            }
        }
    }
    let mut out = BTreeSet::new();
    walk(&env.store, &env.store, &mut out);
    out.remove(".lock");
    out
}

fn checkouts(env: &Env) -> usize {
    in_the_store(env)
        .iter()
        .filter(|name| name.starts_with("declarations/"))
        .count()
}

/// Run `listed` on a machine with a catalog, once while another chive holds
/// the store and once after it has let go.
fn run_beside_another_chive(listed: &str) -> (Met, Wrote) {
    let env = Env::new("store_lock");
    env.put("notes.txt", "x");
    env.put("junk.bin", "x");
    env.scan();
    env.ok(&["mark", "junk.bin", "not-needed", "--removable"]);

    let (command, declarations) = listed.split_once(", ").unwrap_or((listed, ""));
    if !declarations.is_empty() {
        let published = env.network().join("declared");
        std::fs::create_dir_all(&published).unwrap();
        std::fs::write(published.join("chive.toml"), DECLARATION).unwrap();
        git(&published, &["init", "-q", "."]);
        git(&published, &["add", "-A"]);
        git(&published, &["commit", "-q", "-m", "declaration"]);
        env.config(&format!(
            "[library]\ndeclarations = [\"file://{}\"]\n",
            published.display()
        ));
        match declarations {
            "every declaration fetched" => {
                env.ok(&["library", "fetch"]);
                assert_eq!(checkouts(&env), 1, "{:?}", in_the_store(&env));
            }
            "a git declaration not fetched yet" => assert_eq!(checkouts(&env), 0),
            other => panic!("no machine on which {other}"),
        }
    }
    let outside = env.root.join("copy.toml");
    let outside = outside.to_str().unwrap();
    let args: Vec<&str> = match command {
        "`chive status`" => vec!["status"],
        "`chive holes`" => vec!["holes"],
        "`chive stats`" => vec!["stats"],
        "`chive config show`" => vec!["config", "show"],
        "`chive clean --dry-run`" => vec!["clean", "--dry-run"],
        "`chive export --to <a file outside the store>`" => vec!["export", "--to", outside],
        "`chive library show`" => vec!["library", "show"],
        "`chive restore --dry-run`" => vec!["restore", "--dry-run"],
        other => panic!("no machine on which to run {other}"),
    };

    let before = in_the_store(&env);
    let catalog = env.catalog_text();

    let held = chive::store::Store::at(env.store.clone()).lock().unwrap();
    let (said, code) = env.run(&args);
    let met = match code {
        0 => Met::Answered,
        3 if said.contains("another chive is at work") => Met::Refused,
        _ => panic!("{listed}, beside another chive, exited {code}:\n{said}"),
    };
    assert_eq!(
        in_the_store(&env),
        before,
        "{listed}: the store changed while another chive held it\n{said}"
    );
    drop(held);

    let said = env.ok(&args);
    assert_eq!(env.catalog_text(), catalog, "{listed}\n{said}");
    let new: Vec<String> = in_the_store(&env).difference(&before).cloned().collect();
    let wrote = match new.as_slice() {
        [] => Wrote::Nothing,
        [dir, one] if dir == "declarations" && one.starts_with("declarations/") => {
            Wrote::TheCheckout
        }
        other => panic!("{listed} left {other:?} in the store"),
    };
    (met, wrote)
}

/// The rows of the table under "D49" in the register.
fn the_registers_table() -> Vec<(String, Wrote, Met)> {
    let register = std::fs::read_to_string(
        Path::new(env!("CARGO_MANIFEST_DIR")).join("docs/spec/decisions.md"),
    )
    .unwrap();
    let entry = register
        .split("\n### D49 ")
        .nth(1)
        .expect("the register has an entry for D49");
    entry
        .lines()
        .skip_while(|l| !l.starts_with("| The command "))
        .skip(2)
        .take_while(|l| l.starts_with('|'))
        .map(|line| {
            let cells: Vec<&str> = line.trim_matches('|').split('|').map(str::trim).collect();
            assert_eq!(cells.len(), 3, "a row has three cells: {line}");
            let wrote = match cells[1] {
                "nothing" => Wrote::Nothing,
                "the checkout" => Wrote::TheCheckout,
                other => panic!("a command writes nothing or the checkout, not {other:?}"),
            };
            let met = match cells[2] {
                "answered" => Met::Answered,
                "refused" => Met::Refused,
                other => panic!("a command is answered or refused, not {other:?}"),
            };
            (cells[0].to_string(), wrote, met)
        })
        .collect()
}

#[test]
fn a_command_waits_for_the_store_exactly_when_the_register_says() {
    let table = the_registers_table();
    let listed: Vec<&str> = table.iter().map(|(c, _, _)| c.as_str()).collect();
    assert_eq!(
        listed, COMMANDS,
        "the register's table and the commands this test can run are not the same list"
    );
    for (command, wrote, met) in &table {
        assert_eq!(
            run_beside_another_chive(command),
            (*met, *wrote),
            "{command}"
        );
    }
}

#[test]
fn a_command_that_must_fetch_a_declaration_waits_and_one_that_only_reads_does_not() {
    for command in COMMANDS {
        let expected = if command.ends_with("a git declaration not fetched yet") {
            (Met::Refused, Wrote::TheCheckout)
        } else {
            (Met::Answered, Wrote::Nothing)
        };
        assert_eq!(run_beside_another_chive(command), expected, "{command}");
    }
}

#[test]
fn the_commands_that_take_no_lock_of_their_own_are_the_ones_listed_here() {
    let cli =
        std::fs::read_to_string(Path::new(env!("CARGO_MANIFEST_DIR")).join("src/cli.rs")).unwrap();
    let unlocked = cli
        .split("let writes = ")
        .nth(1)
        .and_then(|rest| rest.split("=> false,").next())
        .expect("`run` in src/cli.rs says which commands only read");
    for arm in [
        "Command::Status { .. }",
        "Command::Holes { .. }",
        "Command::Stats",
        "sub: None | Some(LibraryCmd::Show)",
        "sub: ConfigCmd::Show",
        "Command::Restore { dry_run: true, .. }",
        "Command::Clean { dry_run: true, .. }",
    ] {
        assert!(unlocked.contains(arm), "{arm} is not among:\n{unlocked}");
    }
    assert_eq!(
        unlocked.matches("Command::").count(),
        7,
        "a command that takes no lock is not in this file's list:\n{unlocked}"
    );
}
