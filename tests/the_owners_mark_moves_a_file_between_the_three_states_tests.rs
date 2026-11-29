//! The owner's mark is what moves a file between the three states, and the
//! owner can say, for any file, exactly how to back it up. A mark is durable:
//! a scan reads it and re-applies it, and it travels in the catalog.

use crate::harness::Env;

fn scanned(name: &str) -> Env {
    let env = Env::new(name);
    env.put("Pictures/photo.nef", "raw");
    env.put("conf/app.toml", "k = 1\n");
    env.scan();
    env
}

/// The property behind every test here: what a verb wrote is exactly what the
/// next scan would have written.
fn assert_a_rescan_changes_nothing(env: &Env) {
    let files = |text: &str| -> toml::Value {
        let v: toml::Value = toml::from_str(text).unwrap();
        v.get("files")
            .cloned()
            .unwrap_or(toml::Value::Array(vec![]))
    };
    let marks = |text: &str| -> toml::Value {
        let v: toml::Value = toml::from_str(text).unwrap();
        v.get("marks")
            .cloned()
            .unwrap_or(toml::Value::Array(vec![]))
    };
    let before = env.catalog_text();
    env.scan();
    let after = env.catalog_text();
    assert_eq!(files(&before), files(&after), "a rescan changed an entry");
    assert_eq!(marks(&before), marks(&after), "a rescan changed the marks");
}

#[test]
fn a_file_starts_as_a_hole_and_the_mark_moves_it_to_each_state() {
    let env = scanned("mark_three_states");
    let photo = "Pictures/photo.nef";
    assert_eq!(env.entry(photo).state(), "needs-backup");
    assert_eq!(env.entry(photo).decided_by(), "chive");

    env.ok(&["mark", photo, "not-needed"]);
    assert_eq!(env.entry(photo).state(), "not-needed");
    assert_eq!(env.entry(photo).decided_by(), "owner");
    assert_a_rescan_changes_nothing(&env);

    let out = env.ok(&[
        "mark",
        photo,
        "backed-up",
        "--command",
        "cp /mnt/nas/photo.nef '{dest}'",
    ]);
    assert!(out.contains("now backed-up, decided by owner"), "{out}");
    let e = env.entry(photo);
    assert_eq!(e.state(), "backed-up");
    assert_eq!(e.recipe(), "run-command");
    assert_eq!(e.arg("command"), "cp /mnt/nas/photo.nef '{dest}'");
    assert_a_rescan_changes_nothing(&env);

    env.ok(&["mark", photo, "needs-backup"]);
    assert_eq!(env.entry(photo).state(), "needs-backup");
    assert_eq!(env.entry(photo).decided_by(), "owner");
    assert_a_rescan_changes_nothing(&env);

    let out = env.ok(&["unmark", photo]);
    assert!(out.contains("now needs-backup, decided by chive"), "{out}");
    assert_eq!(env.entry(photo).decided_by(), "chive");
    assert!(!env.entry(photo).declined("relink").is_empty());
    assert_a_rescan_changes_nothing(&env);
}

#[test]
fn the_newest_mark_wins_whichever_way_round() {
    let env = scanned("mark_newest_wins");
    let f = "conf/app.toml";
    env.ok(&["mark", f, "backed-up", "--command", "true"]);
    env.ok(&["mark", f, "not-needed"]);
    env.scan();
    assert_eq!(env.entry(f).state(), "not-needed");

    env.ok(&["mark", f, "backed-up", "--command", "true"]);
    env.scan();
    assert_eq!(env.entry(f).state(), "backed-up");
}

#[test]
fn the_owner_can_call_any_recipe_in_the_library_by_name() {
    let env = Env::with_tools("mark_recipe", &[]);
    env.put("opt/tool/bin/tool", "binary");
    env.scan();
    let f = "opt/tool/bin/tool";
    assert_eq!(
        env.entry(f).state(),
        "needs-backup",
        "no manager on this machine could be asked"
    );

    env.ok(&[
        "mark",
        f,
        "backed-up",
        "--recipe",
        "install-package",
        "--arg",
        "package=tool",
        "--arg",
        "kind=harness",
    ]);
    let e = env.entry(f);
    assert_eq!(e.recipe(), "install-package");
    assert_eq!(e.arg("package"), "tool");
    assert_eq!(e.decided_by(), "owner");
    assert_a_rescan_changes_nothing(&env);
}

#[test]
fn a_mark_that_does_not_make_sense_is_refused_and_nothing_is_recorded() {
    let env = scanned("mark_refusals");
    let before = env.catalog_text();
    let f = "conf/app.toml";
    for (args, says) in [
        (vec!["mark", f, "backed-up"], "needs to know how"),
        (
            vec!["mark", f, "backed-up", "--recipe", "no-such-recipe"],
            "no recipe named `no-such-recipe`",
        ),
        (
            vec!["mark", f, "backed-up", "--recipe", "relink"],
            "needs the argument `target`",
        ),
        (
            vec![
                "mark",
                f,
                "backed-up",
                "--recipe",
                "relink",
                "--arg",
                "target=/t",
                "--arg",
                "bogus=1",
            ],
            "takes no argument `bogus`",
        ),
        (
            vec!["mark", f, "not-needed", "--command", "true"],
            "only `backed-up` says how",
        ),
        (vec!["mark", f, "restorable"], "is not a mark"),
        (vec!["mark", "../outside", "not-needed"], "is not inside"),
        (vec!["mark", "/etc/passwd", "not-needed"], "is not inside"),
        (vec!["unmark", "a/../../b"], "is not inside"),
        (
            vec!["mark", f, "needs-backup", "--removable"],
            "--removable goes with `not-needed`",
        ),
    ] {
        let (out, code) = env.run(&args);
        assert!(
            code != 0,
            "`chive {}` must be refused:\n{out}",
            args.join(" ")
        );
        assert!(out.contains(says), "`chive {}`:\n{out}", args.join(" "));
    }
    assert_eq!(env.catalog_text(), before, "a refused mark leaves no trace");
}

#[test]
fn a_recipe_marked_for_a_file_that_is_not_here_reaches_the_machine_that_needs_it() {
    let old = scanned("mark_absent_old");
    let out = old.ok(&[
        "mark",
        "future/tool.conf",
        "backed-up",
        "--command",
        "echo planned > '{dest}'",
    ]);
    assert!(out.contains("not on this machine"), "{out}");
    assert!(!old.entry("future/tool.conf").present());
    assert_a_rescan_changes_nothing(&old);
    assert!(
        !old.entry("future/tool.conf").present(),
        "a rescan keeps the entry and keeps it honest about being absent"
    );

    let fresh = Env::new("mark_absent_new");
    fresh.restore_exits(
        0,
        old.catalog_file().to_str().unwrap(),
        &["--run-commands", "--yes", "future/tool.conf"],
    );
    assert_eq!(fresh.read("future/tool.conf").trim(), "planned");
}

#[test]
fn marks_travel_with_the_catalog() {
    let old = scanned("mark_travel_old");
    old.ok(&["mark", "Pictures/photo.nef", "not-needed"]);
    let archive = old.root.join("archive.toml");
    old.ok(&["export", "--to", archive.to_str().unwrap()]);

    let fresh = Env::new("mark_travel_new");
    let out = fresh.ok(&["import", "--from", archive.to_str().unwrap()]);
    assert!(out.contains("1 mark(s)"), "{out}");
    assert_eq!(fresh.entry("Pictures/photo.nef").state(), "not-needed");
    assert_eq!(fresh.entry("Pictures/photo.nef").decided_by(), "owner");
    let marks = fresh.catalog();
    let marks = marks.get("marks").and_then(|m| m.as_array()).unwrap();
    assert_eq!(marks.len(), 1);
    assert_eq!(
        marks[0].get("mark").and_then(|m| m.as_str()),
        Some("not-needed")
    );
}

#[test]
fn unmarking_a_file_chive_can_explain_hands_it_back_to_the_guess() {
    let env = Env::new("mark_unmark_explained");
    env.put("repo/tracked.txt", "x");
    env.git_repo("repo");
    env.publish("repo");
    env.scan();
    let f = "repo/tracked.txt";
    assert_eq!(env.entry(f).recipe(), "checkout-repo");

    env.ok(&["mark", f, "not-needed"]);
    assert_eq!(env.entry(f).state(), "not-needed");
    env.ok(&["unmark", f]);
    let e = env.entry(f);
    assert_eq!(e.state(), "backed-up");
    assert_eq!(e.recipe(), "checkout-repo");
    assert_eq!(e.decided_by(), "chive");
    assert_a_rescan_changes_nothing(&env);
}

#[test]
fn marking_not_needed_a_path_that_is_not_here_is_recorded_and_survives_a_rescan() {
    let env = scanned("mark_absent_not_needed");
    env.ok(&["mark", "old/cache.bin", "not-needed"]);
    assert_eq!(env.entry("old/cache.bin").state(), "not-needed");
    assert!(!env.entry("old/cache.bin").present());
    assert_a_rescan_changes_nothing(&env);

    let out = env.ok(&["unmark", "old/cache.bin"]);
    assert!(out.contains("no entry"), "{out}");
    assert!(env.find_entry("old/cache.bin").is_none());
    assert_a_rescan_changes_nothing(&env);
}

#[test]
fn a_hand_written_mark_is_as_good_as_a_verbs() {
    let env = scanned("mark_by_hand");
    let mut text = env.catalog_text();
    text.push_str("\n[[marks]]\nseq = 41\npath = \"conf/app.toml\"\nmark = \"not-needed\"\n");
    std::fs::write(env.catalog_file(), text).unwrap();
    env.scan();
    assert_eq!(env.entry("conf/app.toml").state(), "not-needed");
    assert_eq!(env.entry("conf/app.toml").decided_by(), "owner");
    env.ok(&["mark", "Pictures/photo.nef", "not-needed"]);
    assert!(
        env.catalog_text().contains("seq = 42"),
        "a verb never reuses a number the owner wrote:\n{}",
        env.catalog_text()
    );
}

#[test]
fn marking_needs_a_catalog_to_mark_in() {
    let env = Env::new("mark_no_catalog");
    let out = env.exits(4, &["mark", "a", "not-needed"]);
    assert!(out.contains("no catalog found"), "{out}");
}

/// An entry is one file. A directory given an entry was counted as a file by
/// every view, and `clean` failed on it at every run.
#[test]
fn a_mark_names_one_file_and_a_directory_is_not_one() {
    let env = Env::new("mark_directory");
    env.put("Downloads/a.iso", "x");
    env.scan();
    let before = env.catalog_text();

    let out = env.exits(3, &["mark", "Downloads", "not-needed"]);
    assert!(out.contains("a directory"), "{out}");
    assert_eq!(env.catalog_text(), before, "a refused mark leaves no trace");

    // The same said by hand, and by a declaration.
    let mut text = before.clone();
    text.push_str("\n[[marks]]\nseq = 0\npath = \"Downloads\"\nmark = \"not-needed\"\n");
    std::fs::write(env.catalog_file(), text).unwrap();
    let out = env.scan();
    assert!(env.find_entry("Downloads").is_none(), "{out}");
    assert!(
        out.contains("Downloads") && out.contains("a directory"),
        "{out}"
    );
    assert!(out.contains("Scanned 1 files"), "{out}");
    let out = env.ok(&["clean", "--force"]);
    assert!(out.contains("nothing to remove"), "{out}");
    assert!(env.has("Downloads/a.iso"));
}
