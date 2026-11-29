//! Four ways an ordinary command destroyed something and exited 0. Each test
//! here was first written against the code that had the defect and watched to
//! fail there.

use crate::harness::Env;

/// `restore` resolved a path's containment and, when the check failed, fell
/// back to the unchecked path and wrote through it.
#[test]
#[cfg(unix)]
fn restore_does_not_write_outside_the_root_through_a_linked_directory() {
    let env = Env::new("defect_restore_escape");
    let outside = env.root.join("outside");
    std::fs::create_dir_all(&outside).unwrap();
    env.put("keep.txt", "x");
    env.scan();
    env.symlink("link", &outside);
    // `chive mark` would refuse this path itself; a catalog edited by hand, or
    // handed over by someone else, is how it gets in.
    env.hand_mark(
        "link/new.txt",
        "mark = \"backed-up\"\nrecipe = \"run-command\"\n[marks.args]\ncommand = \"echo pwned > '{dest}'\"",
    );

    let out = env.exits(3, &["restore", "--yes"]);
    assert!(
        !outside.join("new.txt").exists(),
        "restore wrote outside the root:\n{out}"
    );
    assert!(
        out.contains("link/new.txt"),
        "the refusal names the path:\n{out}"
    );
    assert!(out.contains("outside the root"), "{out}");
}

/// `clean` acted on what the last scan saw. A link that was dangling then, and
/// has since been replaced by a real file, was deleted as "provably dead".
#[test]
#[cfg(unix)]
fn clean_does_not_delete_what_is_no_longer_provably_dead() {
    let env = Env::new("defect_clean_stale_dead");
    env.symlink("notes", &env.root.join("gone"));
    env.symlink("still-dead", &env.root.join("gone-too"));
    env.scan();
    assert_eq!(env.entry("notes").state(), "not-needed");
    assert_eq!(env.entry("notes").decided_by(), "chive");

    std::fs::remove_file(env.home.join("notes")).unwrap();
    env.put("notes", "PRECIOUS");

    let out = env.ok(&["clean", "--force"]);
    assert_eq!(
        env.read("notes"),
        "PRECIOUS",
        "clean deleted a real file on the strength of a stale observation:\n{out}"
    );
    assert!(out.contains("no longer are"), "{out}");
    assert!(out.contains("notes"), "{out}");
    assert!(
        !env.has("still-dead"),
        "what is still dead is still removed"
    );
    assert!(out.contains("removed 1 file(s)"), "{out}");
}

/// Under `overwrite = "backup"` the file in the way is copied to
/// `<dest>.chive-backup`. A second restore copied the *restored* file over that
/// backup, destroying the only copy of the original.
#[test]
fn a_second_backup_restore_does_not_destroy_the_first_backup() {
    let env = Env::new("defect_backup_clobber");
    env.put("a.txt", "ORIGINAL");
    env.config("[policy.restore]\noverwrite = \"backup\"\n");
    env.scan();
    env.ok(&[
        "mark",
        "a.txt",
        "backed-up",
        "--command",
        "echo restored > '{dest}'",
    ]);
    env.ok(&["restore", "--yes", "a.txt"]);
    assert_eq!(env.read("a.txt.chive-backup"), "ORIGINAL");

    let out = env.exits(3, &["restore", "--yes", "a.txt"]);
    assert_eq!(
        env.read("a.txt.chive-backup"),
        "ORIGINAL",
        "the second restore overwrote the only copy of the original:\n{out}"
    );
    assert!(
        out.contains("a backup from an earlier restore is still at"),
        "{out}"
    );
    assert_eq!(env.read("a.txt").trim(), "restored", "and nothing was run");
}

/// A scan treated a catalog it could not parse as no catalog at all, and wrote
/// a fresh one over it — taking every owner mark with it.
#[test]
fn a_scan_does_not_replace_a_catalog_it_cannot_read() {
    let env = Env::new("defect_scan_erases_marks");
    env.put("junk.bin", "x");
    env.scan();
    env.ok(&["mark", "junk.bin", "not-needed"]);

    // What a catalog from before the rename looks like to this version.
    let damaged = env
        .catalog_text()
        .replace("state = ", "verdict = ")
        .replace("[[marks]]", "[[acts]]");
    std::fs::write(env.catalog_file(), &damaged).unwrap();

    let out = env.exits(3, &["scan", env.home.to_str().unwrap()]);
    assert_eq!(
        env.catalog_text(),
        damaged,
        "scan replaced a catalog it could not read, and the owner's marks with it:\n{out}"
    );
    assert!(out.contains("cannot be read"), "{out}");
    assert!(out.contains("every mark in it"), "{out}");

    let other = env.root.join("other.toml");
    std::fs::write(
        &other,
        format!(
            "[meta]\nroot = {:?}\nscanned_at = \"t\"\nhost = \"h\"\n",
            env.home
        ),
    )
    .unwrap();
    for verb in [
        vec!["status"],
        vec!["holes"],
        vec!["mark", "junk.bin", "needs-backup"],
        vec!["clean", "--force"],
        vec!["restore", "--yes"],
        vec!["export"],
        vec!["import", "--from", other.to_str().unwrap()],
    ] {
        let (out, code) = env.run(&verb);
        assert!(
            code != 0,
            "`chive {}` must not act on it:\n{out}",
            verb.join(" ")
        );
        assert_eq!(env.catalog_text(), damaged, "`chive {}`", verb.join(" "));
    }
    assert!(env.has("junk.bin"));
}
