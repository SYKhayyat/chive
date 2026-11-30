//! The catalog holds what the owner said, and nothing else does. It follows
//! them to a new machine, and no command puts another in its place quietly.

use crate::harness::{Env, git};

/// An archive from a machine whose home is not on this one.
fn archive_from_a_machine_that_is_gone(name: &str) -> (Env, String) {
    let old = Env::new(name);
    old.put("notes/todo.txt", "x");
    old.put("Pictures/raw.nef", "x");
    old.put("Downloads/junk.iso", "x");
    old.scan();
    old.ok(&[
        "mark",
        "notes/todo.txt",
        "backed-up",
        "--command",
        "echo rebuilt > '{dest}'",
    ]);
    old.ok(&["mark", "Downloads", "not-needed"]);
    let text = old.catalog_text().replace(
        old.home.to_str().unwrap(),
        "/home/of-a-machine-that-is-gone",
    );
    let archive = old.root.join("archive.toml");
    std::fs::write(&archive, text).unwrap();
    (old, archive.to_string_lossy().into_owned())
}

#[test]
fn the_marks_follow_the_owner_to_a_new_home() {
    let (_old, archive) = archive_from_a_machine_that_is_gone("move_adopt_old");
    let new = Env::new("move_adopt_new");
    new.ok(&["import", "--from", &archive, "--yes"]);
    new.put("Downloads/another.iso", "x");
    new.put("fresh.txt", "x");

    let home = new.home.to_str().unwrap();
    let out = new.exits(3, &["scan", home]);
    assert!(out.contains("--adopt"), "{out}");
    assert!(out.contains("/home/of-a-machine-that-is-gone"), "{out}");

    new.ok(&["scan", home, "--adopt"]);
    assert!(new.catalog_text().contains(&format!("root = {home:?}")));
    assert_eq!(
        new.entry("Downloads/another.iso").state(),
        "not-needed",
        "the folder mark made on the old machine still speaks here"
    );
    assert_eq!(new.entry("fresh.txt").state(), "needs-backup");
    let todo = new.entry("notes/todo.txt");
    assert_eq!(todo.state(), "backed-up");
    assert!(!todo.present(), "not restored yet, and not forgotten");

    new.ok(&["restore", "--yes"]);
    assert_eq!(new.read("notes/todo.txt").trim(), "rebuilt");
    // From here on it is an ordinary catalog for this home.
    new.ok(&["scan", home]);
}

#[test]
fn adopting_is_refused_while_the_tree_the_catalog_describes_is_still_here() {
    let env = Env::new("move_adopt_live");
    env.put("a/x.txt", "x");
    env.put("b/y.txt", "x");
    let a = env.home.join("a");
    let b = env.home.join("b");
    env.ok(&["scan", a.to_str().unwrap()]);
    let before = env.catalog_text();
    let out = env.exits(3, &["scan", b.to_str().unwrap(), "--adopt"]);
    assert!(out.contains("separate store"), "{out}");
    assert_eq!(env.catalog_text(), before);
}

#[test]
fn import_does_not_replace_a_catalog_and_its_marks_unasked() {
    let (_old, archive) = archive_from_a_machine_that_is_gone("move_import_old");
    let env = Env::new("move_import_new");
    env.put("mine.txt", "x");
    env.scan();
    env.ok(&["mark", "mine.txt", "not-needed"]);
    let before = env.catalog_text();

    let out = env.exits(3, &["import", "--from", &archive, "--yes"]);
    assert!(out.contains("1 mark(s) of yours"), "{out}");
    assert!(out.contains("--replace"), "{out}");
    assert_eq!(env.catalog_text(), before);

    env.ok(&["import", "--from", &archive, "--yes", "--replace"]);
    assert!(env.catalog_text().contains("of-a-machine-that-is-gone"));
}

#[test]
#[cfg(unix)]
fn a_command_that_writes_the_store_is_refused_while_another_holds_it() {
    let env = Env::new("move_one_at_a_time");
    env.put("notes.txt", "x");
    env.scan();
    let before = env.catalog_text();
    let home = env.home.to_str().unwrap();
    let in_the_store = env.catalog_file();
    let in_the_store = in_the_store.to_str().unwrap();
    let elsewhere = env.root.join("archive.toml");
    let elsewhere = elsewhere.to_str().unwrap();

    let held = chive::store::Store::at(env.store.clone()).lock().unwrap();

    env.ok(&["status"]);
    env.ok(&["export", "--to", elsewhere]);

    for writes in [
        &["scan", home][..],
        &["mark", "notes.txt", "not-needed"],
        &["unmark", "notes.txt"],
        &["clean", "--force"],
        &["import", "--from", elsewhere, "--replace", "--yes"],
        &["export"],
        &["export", "--to", in_the_store],
    ] {
        let out = env.exits(3, writes);
        assert!(
            out.contains("another chive is at work"),
            "`chive {}`:\n{out}",
            writes.join(" ")
        );
    }
    assert_eq!(env.catalog_text(), before);

    drop(held);
    env.ok(&["export"]);
}

#[test]
fn a_catalog_from_an_earlier_chive_is_named_for_what_it_is() {
    let env = Env::new("move_old_model");
    env.put("a.txt", "x");
    std::fs::create_dir_all(&env.store).unwrap();
    let old = format!(
        "[meta]\nroot = {:?}\nscanned_at = \"t\"\nhost = \"h\"\n\n[[files]]\npath = \"a.txt\"\n\
         verdict = \"restorable\"\nverdict_source = \"owner\"\nrestore_method = \"echo hi\"\nsize = 0\n\n\
         [[acts]]\nseq = 1\npath = \"a.txt\"\nkind = \"teach\"\n",
        env.home.to_str().unwrap()
    );
    std::fs::write(env.catalog_file(), &old).unwrap();
    for verb in [vec!["status"], vec!["scan", env.home.to_str().unwrap()]] {
        let (out, code) = env.run(&verb);
        assert!(code != 0, "{out}");
        assert!(
            out.contains("written by an earlier chive"),
            "`chive {}`:\n{out}",
            verb.join(" ")
        );
    }
    assert_eq!(env.catalog_text(), old, "and it is left exactly as it was");
}

const DECLARATION: &str = r#"
[[recipe]]
name = "from-nas"
args = ["src"]

[[recipe.variant]]
needs = ["cp"]
steps = [{ run = ["cp", "/mnt/nas/{src}", "{dest}"] }]

[[backup]]
path = "thesis.pdf"
recipe = "from-nas"
args = { src = "thesis.pdf" }
"#;

#[test]
fn a_machine_without_the_declaration_is_told_which_one_to_load() {
    let old = Env::new("move_decl_old");
    old.put("thesis.pdf", "x");
    let decl = old.root.join("declared/chive.toml");
    std::fs::create_dir_all(decl.parent().unwrap()).unwrap();
    std::fs::write(&decl, DECLARATION).unwrap();
    let decl = decl.to_str().unwrap();
    old.ok(&["--declare", decl, "scan", old.home.to_str().unwrap()]);
    assert!(
        old.catalog_text()
            .contains(&format!("declaration = {decl:?}"))
    );

    let fresh = Env::new("move_decl_new");
    let plan = fresh.restore_exits(3, old.catalog_file().to_str().unwrap(), &["--dry-run"]);
    assert!(plan.contains("no recipe named `from-nas`"), "{plan}");
    assert!(
        plan.contains(&format!("--declare {decl}")),
        "the plan says which declaration decided it:\n{plan}"
    );
}

#[test]
fn a_declaration_named_by_url_can_be_held_at_one_commit() {
    let env = Env::new("move_decl_pin");
    env.put("thesis.pdf", "x");
    let source = env.network().join("machine");
    std::fs::create_dir_all(&source).unwrap();
    std::fs::write(source.join("chive.toml"), DECLARATION).unwrap();
    git(&source, &["init", "-q", "."]);
    git(&source, &["add", "-A"]);
    git(&source, &["commit", "-q", "-m", "one"]);
    git(&source, &["tag", "v1"]);
    // Whoever controls the repository changes what the recipe runs.
    std::fs::write(
        source.join("chive.toml"),
        DECLARATION.replace("/mnt/nas/", "/somewhere/else/"),
    )
    .unwrap();
    git(&source, &["commit", "-q", "-am", "two"]);

    let url = format!("file://{}", source.display());
    let pinned = format!("{url}#v1");
    let home = env.home.to_str().unwrap();
    env.ok(&["--declare", &pinned, "scan", home]);
    std::fs::remove_file(env.home.join("thesis.pdf")).unwrap();
    let plan = env.ok(&["--declare", &pinned, "restore", "--dry-run"]);
    assert!(plan.contains("cp /mnt/nas/thesis.pdf"), "{plan}");

    env.ok(&["--declare", &pinned, "library", "fetch"]);
    let plan = env.ok(&["--declare", &pinned, "restore", "--dry-run"]);
    assert!(
        plan.contains("cp /mnt/nas/thesis.pdf"),
        "a fetch does not move a pinned declaration:\n{plan}"
    );
}

#[test]
fn a_declaration_path_in_the_settings_is_relative_to_the_settings() {
    let env = Env::new("move_decl_relative");
    env.put("thesis.pdf", "x");
    std::fs::create_dir_all(&env.store).unwrap();
    std::fs::write(env.store.join("mine.toml"), DECLARATION).unwrap();
    env.config("[library]\ndeclarations = [\"mine.toml\"]\n");
    // Run from somewhere that has no `mine.toml`.
    env.scan();
    assert_eq!(env.entry("thesis.pdf").decided_by(), "declaration");
}

#[test]
#[cfg(unix)]
fn a_link_into_the_home_follows_the_home_to_the_next_machine() {
    let env = Env::new("move_home_link");
    env.put("other/shared.conf", "x");
    env.symlink("work/conf", &env.home.join("other/shared.conf"));
    let work = env.home.join("work");
    env.ok(&["scan", work.to_str().unwrap()]);
    assert_eq!(env.entry("conf").arg("target"), "{home}/other/shared.conf");
}
