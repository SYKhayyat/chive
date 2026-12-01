//! Where the archive is: the store. What the owner says is in it when the
//! command returns, the owner is the one who takes it off the machine, and any
//! other file holding a catalog is a copy as of the moment it was written.

use std::path::{Path, PathBuf};
use std::process::Command;

use crate::harness::{Env, GIT_ENV, git};

/// The file the owner speaks about after the machine is laid out.
const SAID_OF: &str = "notes.txt";

/// Each file the register says may hold a catalog, in the register's order.
const FILES: [&str; 8] = [
    "`catalog.toml` in the store",
    "the file a link at the store's `catalog.toml` leads to",
    "`catalog.toml` in the directory a link at the store leads to",
    "`catalog.toml` in a store named with `--config-dir`",
    "a file written by `export --to`",
    "a file written by `scan --to`",
    "a file read by `restore --from`",
    "a file read by `import --from`",
];

struct Row {
    the_file: String,
    it_is: String,
    what_is_said_next_is_in_it: String,
}

/// The table in `docs/spec/decisions.md` (D4), row by row.
fn what_the_register_says_holds_a_catalog() -> Vec<Row> {
    let register = include_str!("../docs/spec/decisions.md");
    let heading = "| The file |";
    let mut table = register
        .lines()
        .skip_while(|l| !l.starts_with(heading))
        .take_while(|l| l.starts_with('|'));
    table
        .next()
        .unwrap_or_else(|| panic!("decisions.md (D4) has no table headed {heading:?}"));
    table
        .next()
        .expect("the table in decisions.md (D4) is ruled");
    table
        .map(|line| {
            let cells: Vec<&str> = line.trim_matches('|').split('|').map(str::trim).collect();
            let [the_file, it_is, what_is_said_next_is_in_it] = cells[..] else {
                panic!("a row of the table in decisions.md (D4) has three cells: {line}");
            };
            Row {
                the_file: the_file.to_string(),
                it_is: it_is.to_string(),
                what_is_said_next_is_in_it: what_is_said_next_is_in_it.to_string(),
            }
        })
        .collect()
}

/// A machine on which `the_file` holds a catalog.
struct Machine {
    env: Env,
    the_file: PathBuf,
    /// What every command on this machine is given before its verb.
    always: Vec<String>,
}

impl Machine {
    fn ok(&self, args: &[&str]) -> String {
        let mut all: Vec<&str> = self.always.iter().map(String::as_str).collect();
        all.extend_from_slice(args);
        self.env.ok(&all)
    }

    /// The owner says something, with the one command that says it.
    fn the_owner_speaks(&self) {
        self.ok(&["mark", SAID_OF, "not-needed"]);
    }

    fn holds_what_was_said(&self) -> bool {
        holds_the_mark(&self.the_file)
    }
}

fn holds_the_mark(file: &Path) -> bool {
    std::fs::read_to_string(file)
        .unwrap_or_else(|e| panic!("{} cannot be read: {e}", file.display()))
        .contains(&format!("path = {SAID_OF:?}\nmark = \"not-needed\""))
}

fn elsewhere(env: &Env) -> PathBuf {
    let dir = env.root.join("elsewhere");
    std::fs::create_dir_all(&dir).unwrap();
    dir
}

#[cfg(unix)]
fn link(at: &Path, to: &Path) {
    std::os::unix::fs::symlink(to, at).unwrap();
}

/// Move the store's catalog to `to` and leave a link to it, written as
/// `written`, in its place.
#[cfg(unix)]
fn keep_the_catalog_at(env: &Env, to: &Path, written: &Path) {
    std::fs::rename(env.catalog_file(), to).unwrap();
    link(&env.catalog_file(), written);
}

#[cfg(unix)]
fn a_machine_where_a_catalog_is_in(name: &str, the_file: &str) -> Machine {
    let env = Env::new(name);
    env.put(SAID_OF, "x");
    let home = env.home.to_str().unwrap().to_string();
    let copy = env.root.join("copy.toml");
    let copy_arg = copy.to_str().unwrap().to_string();
    let mut always = Vec::new();
    let the_file = match the_file {
        "`catalog.toml` in the store" => {
            env.scan();
            env.catalog_file()
        }
        "the file a link at the store's `catalog.toml` leads to" => {
            env.scan();
            let kept = elsewhere(&env).join("catalog.toml");
            keep_the_catalog_at(&env, &kept, &kept);
            kept
        }
        "`catalog.toml` in the directory a link at the store leads to" => {
            let kept = elsewhere(&env);
            link(&env.store, &kept);
            env.scan();
            kept.join("catalog.toml")
        }
        "`catalog.toml` in a store named with `--config-dir`" => {
            let named = elsewhere(&env).join("a-store");
            always = vec!["--config-dir".to_string(), named.to_str().unwrap().into()];
            env.ok(&["--config-dir", named.to_str().unwrap(), "scan", &home]);
            assert!(
                !env.catalog_file().exists(),
                "a store named on the command line is the only store"
            );
            named.join("catalog.toml")
        }
        "a file written by `export --to`" => {
            env.scan();
            env.ok(&["export", "--to", &copy_arg]);
            copy
        }
        "a file written by `scan --to`" => {
            env.ok(&["scan", &home, "--to", &copy_arg]);
            copy
        }
        "a file read by `restore --from`" => {
            env.scan();
            std::fs::copy(env.catalog_file(), &copy).unwrap();
            env.restore_exits(0, &copy_arg, &["--yes"]);
            copy
        }
        "a file read by `import --from`" => {
            env.scan();
            std::fs::copy(env.catalog_file(), &copy).unwrap();
            env.ok(&["import", "--from", &copy_arg, "--replace", "--yes"]);
            copy
        }
        other => panic!("this test cannot lay out a machine for {other:?}"),
    };
    Machine {
        env,
        the_file,
        always,
    }
}

#[test]
#[cfg(unix)]
fn a_file_is_the_archive_or_a_copy_exactly_as_the_register_says() {
    let rows = what_the_register_says_holds_a_catalog();
    assert_eq!(
        rows.iter().map(|r| r.the_file.as_str()).collect::<Vec<_>>(),
        FILES,
        "decisions.md (D4) and this test must name the same files: each one needs a machine \
         here on which it holds a catalog"
    );

    for (n, row) in rows.iter().enumerate() {
        let the_file = row.the_file.as_str();
        let is_the_archive = match row.it_is.as_str() {
            "the archive" => true,
            "a copy" => false,
            other => panic!("{the_file}: it is {other:?} in decisions.md (D4)"),
        };
        let reached = match row.what_is_said_next_is_in_it.as_str() {
            "yes" => true,
            "no" => false,
            other => panic!("{the_file}: {other:?} in decisions.md (D4)"),
        };
        assert_eq!(
            reached, is_the_archive,
            "{the_file}: what the owner says next is in a file exactly when decisions.md \
             (D4) calls it the archive"
        );

        let machine = a_machine_where_a_catalog_is_in(&format!("archive_row_{n}"), the_file);
        let before = std::fs::read(&machine.the_file).unwrap();
        machine.the_owner_speaks();
        assert_eq!(
            machine.holds_what_was_said(),
            reached,
            "{the_file}, after the owner marked a file"
        );
        if !is_the_archive {
            assert_eq!(
                std::fs::read(&machine.the_file).unwrap(),
                before,
                "{the_file} is a copy, and a copy is not written again"
            );
        }
    }
}

/// Does not read the register: the files that are the archive, and the files
/// that are not, as this test states them.
#[test]
#[cfg(unix)]
fn only_the_store_holds_what_the_owner_said_last() {
    let the_archive = [
        "`catalog.toml` in the store",
        "the file a link at the store's `catalog.toml` leads to",
        "`catalog.toml` in the directory a link at the store leads to",
        "`catalog.toml` in a store named with `--config-dir`",
    ];
    let a_copy = [
        "a file written by `export --to`",
        "a file written by `scan --to`",
        "a file read by `restore --from`",
        "a file read by `import --from`",
    ];
    for (n, the_file) in the_archive.iter().enumerate() {
        let machine = a_machine_where_a_catalog_is_in(&format!("archive_is_{n}"), the_file);
        machine.the_owner_speaks();
        assert!(machine.holds_what_was_said(), "{the_file} is the archive");
    }
    for (n, the_file) in a_copy.iter().enumerate() {
        let machine = a_machine_where_a_catalog_is_in(&format!("archive_copy_{n}"), the_file);
        machine.the_owner_speaks();
        assert!(!machine.holds_what_was_said(), "{the_file} is a copy");
        assert!(
            holds_the_mark(&machine.env.catalog_file()),
            "{the_file} is a copy, and the store beside it is the archive"
        );
    }
}

#[test]
fn every_command_that_changes_the_archive_changes_the_store_and_no_copy() {
    let env = Env::new("archive_every_verb");
    env.put(SAID_OF, "x");
    env.put("Downloads/junk.iso", "x");
    let home = env.home.to_str().unwrap().to_string();
    let exported = env.root.join("exported.toml");
    let scanned_to = env.root.join("scanned-to.toml");
    env.ok(&["scan", &home, "--to", scanned_to.to_str().unwrap()]);
    env.ok(&["export", "--to", exported.to_str().unwrap()]);
    let copies = [
        (exported.clone(), std::fs::read(&exported).unwrap()),
        (scanned_to.clone(), std::fs::read(&scanned_to).unwrap()),
    ];

    env.ok(&["mark", SAID_OF, "not-needed"]);
    assert!(holds_the_mark(&env.catalog_file()), "mark");

    env.ok(&["unmark", SAID_OF]);
    assert!(
        env.catalog_text()
            .contains(&format!("path = {SAID_OF:?}\nmark = \"unmarked\"")),
        "unmark"
    );

    env.put("turned-up-later.txt", "x");
    env.scan();
    assert!(env.find_entry("turned-up-later.txt").is_some(), "scan");

    env.ok(&["mark", "Downloads/junk.iso", "not-needed", "--removable"]);
    env.ok(&["clean", "--force"]);
    assert!(!env.has("Downloads/junk.iso"), "clean removed the file");
    assert!(
        !env.entry("Downloads/junk.iso").present(),
        "clean: the archive says the file is not here any more"
    );

    for (copy, as_written) in copies {
        assert_eq!(
            std::fs::read(&copy).unwrap(),
            as_written,
            "{} was written once, and is as it was written",
            copy.display()
        );
    }
}

#[test]
#[cfg(unix)]
fn a_catalog_the_store_links_to_is_written_where_the_link_leads() {
    type Written = fn(&Env) -> PathBuf;
    let ways: [(&str, Written, Written); 3] = [
        (
            "by its full path",
            |env| elsewhere(env).join("catalog.toml"),
            |env| elsewhere(env).join("catalog.toml"),
        ),
        (
            "relative to the store",
            |env| elsewhere(env).join("catalog.toml"),
            |_| PathBuf::from("../elsewhere/catalog.toml"),
        ),
        (
            "through a second link",
            |env| elsewhere(env).join("catalog.toml"),
            |env| {
                let second = elsewhere(env).join("a-link-to-it");
                link(&second, Path::new("catalog.toml"));
                second
            },
        ),
    ];
    for (n, (how, kept_at, written)) in ways.into_iter().enumerate() {
        let env = Env::new(&format!("archive_link_{n}"));
        env.put(SAID_OF, "x");
        env.scan();
        let kept = kept_at(&env);
        let written = written(&env);
        keep_the_catalog_at(&env, &kept, &written);

        env.ok(&["mark", SAID_OF, "not-needed"]);
        assert!(
            holds_the_mark(&kept),
            "linked {how}: the file the link leads to holds what was said"
        );
        assert_eq!(
            std::fs::read_link(env.catalog_file()).ok(),
            Some(written),
            "linked {how}: the link is still the link the owner made"
        );
        env.scan();
        assert!(holds_the_mark(&kept), "linked {how}: and after a scan");
        let left_over: Vec<_> = std::fs::read_dir(kept.parent().unwrap())
            .unwrap()
            .flatten()
            .map(|e| e.file_name().to_string_lossy().into_owned())
            .filter(|name| name.contains(".tmp"))
            .collect();
        assert!(left_over.is_empty(), "linked {how}: left {left_over:?}");
    }
}

#[test]
#[cfg(unix)]
fn a_link_to_a_catalog_that_is_not_there_yet_is_where_the_first_scan_writes() {
    let env = Env::new("archive_link_ahead");
    env.put(SAID_OF, "x");
    let kept = elsewhere(&env).join("catalog.toml");
    std::fs::create_dir_all(&env.store).unwrap();
    link(&env.catalog_file(), &kept);

    env.scan();
    assert!(kept.is_file(), "the scan wrote where the link leads");
    assert_eq!(std::fs::read_link(env.catalog_file()).ok(), Some(kept));
}

#[test]
#[cfg(unix)]
fn a_copy_written_onto_the_linked_catalog_waits_for_the_command_at_work() {
    let env = Env::new("archive_link_lock");
    env.put(SAID_OF, "x");
    env.scan();
    let kept = elsewhere(&env).join("catalog.toml");
    keep_the_catalog_at(&env, &kept, &kept);

    let held = chive::store::Store::at(env.store.clone()).lock().unwrap();
    let out = env.exits(3, &["export", "--to", kept.to_str().unwrap()]);
    assert!(out.contains("another chive is at work"), "{out}");
    drop(held);
    env.ok(&["export", "--to", kept.to_str().unwrap()]);
}

const A_RECIPE_OF_THE_OWNERS: &str = r#"
[[recipe]]
name = "from-the-shelf"
about = "a copy kept on a shelf outside the home"
args = ["shelf"]

[[recipe.variant]]
needs = ["cp"]
steps = [{ run = ["cp", "{shelf}/{path}", "{dest}"] }]
"#;

fn copy_whole(from: &Path, to: &Path) {
    std::fs::create_dir_all(to).unwrap();
    for entry in std::fs::read_dir(from).unwrap().flatten() {
        let (src, dst) = (entry.path(), to.join(entry.file_name()));
        if src.is_dir() {
            copy_whole(&src, &dst);
        } else {
            std::fs::copy(&src, &dst).unwrap();
        }
    }
}

#[test]
fn a_store_carried_to_another_machine_restores_what_its_catalog_alone_cannot() {
    let old = Env::new("archive_carried_old");
    old.library("shelf.toml", A_RECIPE_OF_THE_OWNERS);
    let shelf = old.root.join("shelf");
    std::fs::create_dir_all(&shelf).unwrap();
    std::fs::write(shelf.join("thesis.txt"), "four years").unwrap();
    old.put("thesis.txt", "four years");
    old.scan();
    old.ok(&[
        "mark",
        "thesis.txt",
        "backed-up",
        "--recipe",
        "from-the-shelf",
        "--arg",
        &format!("shelf={}", shelf.display()),
    ]);
    let catalog_alone = old.root.join("catalog-alone.toml");
    std::fs::copy(old.catalog_file(), &catalog_alone).unwrap();
    // The old machine is gone: its home is not on any machine that restores.
    std::fs::remove_dir_all(&old.home).unwrap();

    let given_the_file = Env::new("archive_carried_file");
    let out = given_the_file.exits(
        3,
        &[
            "restore",
            "--from",
            catalog_alone.to_str().unwrap(),
            "--yes",
        ],
    );
    assert!(out.contains("no recipe named `from-the-shelf`"), "{out}");
    assert!(!given_the_file.has("thesis.txt"));

    let given_the_store = Env::new("archive_carried_store");
    copy_whole(&old.store, &given_the_store.store);
    given_the_store.ok(&["restore", "--yes"]);
    assert_eq!(given_the_store.read("thesis.txt"), "four years");
    // And from here it is this machine's archive.
    let home = given_the_store.home.to_str().unwrap();
    given_the_store.ok(&["scan", home, "--adopt"]);
    assert_eq!(
        given_the_store.entry("thesis.txt").recipe(),
        "from-the-shelf"
    );
}

fn git_says(dir: &Path, args: &[&str]) -> String {
    let mut c = Command::new("git");
    c.current_dir(dir).args(args);
    for (k, v) in GIT_ENV {
        c.env(k, v);
    }
    let out = c.output().expect("the suite needs git");
    assert!(
        out.status.success(),
        "git {args:?} failed:\n{}",
        String::from_utf8_lossy(&out.stderr)
    );
    String::from_utf8_lossy(&out.stdout).into_owned()
}

#[test]
fn chive_takes_the_archive_nowhere() {
    let env = Env::new("archive_not_sent");
    env.put(SAID_OF, "x");
    env.put("Downloads/junk.iso", "x");
    env.scan();

    // The owner keeps the store in a repository that follows one elsewhere.
    let elsewhere = env.network().join("archive.git");
    git(
        &env.network(),
        &["init", "-q", "--bare", elsewhere.to_str().unwrap()],
    );
    git(&env.store, &["init", "-q", "."]);
    git(&env.store, &["add", "-A"]);
    git(&env.store, &["commit", "-q", "-m", "the archive"]);
    let url = format!("file://{}", elsewhere.display());
    git(&env.store, &["remote", "add", "origin", &url]);
    git(&env.store, &["push", "-q", "-u", "origin", "HEAD"]);
    let committed = git_says(&env.store, &["rev-parse", "HEAD"]);
    let sent = git_says(&elsewhere, &["for-each-ref"]);
    assert!(!sent.is_empty(), "the owner pushed the archive");

    env.ok(&["mark", SAID_OF, "not-needed"]);
    env.put("turned-up-later.txt", "x");
    env.scan();
    env.ok(&["unmark", SAID_OF]);
    env.ok(&["mark", "Downloads/junk.iso", "not-needed", "--removable"]);
    env.ok(&["clean", "--force"]);
    env.ok(&["export"]);

    assert_eq!(
        git_says(&env.store, &["rev-parse", "HEAD"]),
        committed,
        "chive commits nothing"
    );
    assert_eq!(
        git_says(&elsewhere, &["for-each-ref"]),
        sent,
        "chive sends nothing"
    );
    let waiting = git_says(&env.store, &["status", "--porcelain"]);
    assert!(
        waiting.lines().any(|l| l == " M catalog.toml"),
        "what was said is in the file, and committing it is the owner's:\n{waiting}"
    );
}

#[test]
fn no_setting_names_another_place_for_the_archive() {
    for (n, setting) in [
        "[archive]\npath = \"/somewhere/catalog.toml\"\n",
        "archive = \"/somewhere/catalog.toml\"\n",
        "catalog = \"/somewhere/catalog.toml\"\n",
        "[policy.catalog]\npath = \"/somewhere/catalog.toml\"\n",
    ]
    .into_iter()
    .enumerate()
    {
        let env = Env::new(&format!("archive_setting_{n}"));
        env.put(SAID_OF, "x");
        env.config(setting);
        let (out, code) = env.run(&["scan", env.home.to_str().unwrap()]);
        assert_ne!(code, 0, "{setting}\n{out}");
        assert!(out.contains("unknown field"), "{setting}\n{out}");
        assert!(!env.catalog_file().exists(), "{setting}");
    }
}
