//! The owner names files the way they name them to any command, and a folder
//! stands for what is inside it.

use crate::harness::Env;

fn dev_home(name: &str) -> Env {
    let env = Env::new(name);
    env.put("proj/.venv/lib/a.py", "x");
    env.put("proj/.venv/lib/deep/b.py", "x");
    env.put("proj/.venv/pyvenv.cfg", "x");
    env.put("proj/notes.md", "x");
    env.put("Downloads/one.iso", "x");
    env.put("Downloads/two.iso", "x");
    env.scan();
    env
}

#[test]
fn a_folder_marked_not_needed_takes_every_file_in_it_out_of_the_holes() {
    let env = dev_home("folder_not_needed");
    assert_eq!(env.paths_in("needs-backup").len(), 6);
    let said = env.ok(&["mark", "proj/.venv", "not-needed"]);
    assert!(said.contains("3 file(s)"), "{said}");

    for f in ["lib/a.py", "lib/deep/b.py", "pyvenv.cfg"] {
        let e = env.entry(&format!("proj/.venv/{f}"));
        assert_eq!(e.state(), "not-needed", "{f}");
        assert_eq!(e.decided_by(), "owner", "{f}");
    }
    assert_eq!(env.entry("proj/notes.md").state(), "needs-backup");
    assert!(
        env.find_entry("proj/.venv").is_none(),
        "a folder is not a file"
    );

    // A file that turns up later is covered without another word.
    env.put("proj/.venv/lib/new.py", "x");
    env.scan();
    assert_eq!(env.entry("proj/.venv/lib/new.py").state(), "not-needed");
    assert_eq!(
        env.paths_in("needs-backup"),
        ["Downloads/one.iso", "Downloads/two.iso", "proj/notes.md"]
    );
}

#[test]
fn the_deepest_mark_wins_and_taking_one_back_uncovers_the_one_above() {
    let env = dev_home("folder_deepest");
    env.ok(&["mark", "proj", "not-needed"]);
    env.ok(&["mark", "proj/notes.md", "needs-backup"]);
    env.ok(&[
        "mark",
        "proj/.venv/pyvenv.cfg",
        "backed-up",
        "--command",
        "python -m venv .venv",
    ]);
    assert_eq!(env.entry("proj/notes.md").state(), "needs-backup");
    assert_eq!(env.entry("proj/.venv/pyvenv.cfg").state(), "backed-up");
    assert_eq!(env.entry("proj/.venv/lib/a.py").state(), "not-needed");

    env.ok(&["unmark", "proj/notes.md"]);
    assert_eq!(
        env.entry("proj/notes.md").state(),
        "not-needed",
        "with its own mark gone, the folder's speaks for it again"
    );
    env.ok(&["unmark", "proj"]);
    assert_eq!(env.entry("proj/notes.md").state(), "needs-backup");
    assert_eq!(env.entry("proj/.venv/lib/a.py").state(), "needs-backup");
    assert_eq!(env.entry("proj/.venv/pyvenv.cfg").state(), "backed-up");
}

#[test]
fn a_folder_marked_removable_is_cleaned_file_by_file() {
    let env = dev_home("folder_removable");
    env.ok(&["mark", "Downloads", "not-needed", "--removable"]);
    let out = env.ok(&["clean", "--force"]);
    assert!(out.contains("removed 2 file(s)"), "{out}");
    assert!(!env.has("Downloads/one.iso"));
    assert!(env.has("proj/notes.md"));
}

#[test]
fn a_recipe_is_for_a_file_and_not_for_a_folder() {
    let env = dev_home("folder_recipe");
    let before = env.catalog_text();
    let out = env.exits(3, &["mark", "proj", "backed-up", "--command", "true"]);
    assert!(out.contains("is a folder"), "{out}");
    assert_eq!(env.catalog_text(), before);
}

#[test]
fn a_path_is_named_as_it_is_on_disk_from_wherever_the_owner_stands() {
    let env = dev_home("folder_cwd");
    env.put("one.iso", "the other one.iso, in the home itself");
    env.scan();

    // Standing in Downloads, `one.iso` is Downloads/one.iso.
    let out = env
        .cmd()
        .current_dir(env.home.join("Downloads"))
        .args(["mark", "one.iso", "not-needed", "--removable"])
        .output()
        .unwrap();
    assert!(
        out.status.success(),
        "{}",
        String::from_utf8_lossy(&out.stderr)
    );
    assert_eq!(env.entry("Downloads/one.iso").state(), "not-needed");
    assert_eq!(
        env.entry("one.iso").state(),
        "needs-backup",
        "the file of the same name in the scanned directory is not the one that was named"
    );

    // An absolute path, and one that climbs and comes back, name the same file.
    let abs = env.home.join("Downloads/two.iso");
    env.ok(&["mark", abs.to_str().unwrap(), "not-needed"]);
    assert_eq!(env.entry("Downloads/two.iso").state(), "not-needed");
    env.ok(&["unmark", "proj/../Downloads/two.iso"]);
    assert_eq!(env.entry("Downloads/two.iso").state(), "needs-backup");

    // Outside the scanned directory there is nothing to mark.
    let out = env.exits(3, &["mark", "../elsewhere.txt", "not-needed"]);
    assert!(out.contains("is not inside"), "{out}");
}
