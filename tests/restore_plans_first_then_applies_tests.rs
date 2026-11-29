//! One command takes a fresh machine and makes it match the archive. It shows
//! what it will do, then does exactly that.

use crate::harness::Env;

/// The old machine: a published dotfiles repository, a link into it, a file
/// the owner backs up with a command, a hole, and something not needed.
#[cfg(unix)]
fn old_machine(name: &str) -> (Env, String) {
    let old = Env::new(name);
    for i in 0..12 {
        old.put(
            &format!("dotfiles/conf/file-{i}"),
            &format!("contents {i}\n"),
        );
    }
    old.put("dotfiles/zshrc", "export A=1\n");
    old.git_repo("dotfiles");
    old.publish("dotfiles");
    old.symlink(".zshrc", &old.home.join("dotfiles/zshrc"));
    old.put("notes/todo.txt", "x");
    old.put("Pictures/raw.nef", "irreplaceable");
    old.put("Downloads/junk.iso", "x");
    old.scan();
    old.ok(&[
        "mark",
        "notes/todo.txt",
        "backed-up",
        "--command",
        "echo rebuilt > '{dest}'",
    ]);
    old.ok(&["mark", "Downloads/junk.iso", "not-needed"]);
    let archive = old.root.join("archive.toml");
    old.ok(&["export", "--to", archive.to_str().unwrap()]);
    (old, archive.to_string_lossy().into_owned())
}

#[test]
#[cfg(unix)]
fn a_fresh_machine_is_made_to_match_the_archive() {
    let (_old, archive) = old_machine("restore_fresh_old");
    let fresh = Env::new("restore_fresh_new");

    let out = fresh.restore_exits(0, &archive, &["--run-commands", "--yes"]);

    for i in 0..12 {
        assert_eq!(
            fresh.read(&format!("dotfiles/conf/file-{i}")),
            format!("contents {i}\n")
        );
    }
    assert_eq!(fresh.read("dotfiles/zshrc"), "export A=1\n");
    assert_eq!(
        std::fs::read_link(fresh.home.join(".zshrc")).unwrap(),
        fresh.home.join("dotfiles/zshrc"),
        "the link points into the new machine's home, not the old one's"
    );
    assert_eq!(fresh.read(".zshrc"), "export A=1\n");
    assert_eq!(fresh.read("notes/todo.txt").trim(), "rebuilt");
    assert!(!fresh.has("Pictures/raw.nef"), "a hole cannot be rebuilt");
    assert!(
        !fresh.has("Downloads/junk.iso"),
        "what is not needed is not rebuilt"
    );

    let ran: Vec<&str> = out.lines().filter(|l| l.starts_with("running: ")).collect();
    assert_eq!(
        ran.iter().filter(|l| l.contains("git clone")).count(),
        1,
        "one clone for thirteen files: {ran:?}"
    );
    assert!(
        !ran.iter().any(|l| l.contains("checkout")),
        "the clone brought every file, so no checkout was needed: {ran:?}"
    );
    assert!(
        out.contains("1 hole(s) the archive has no recipe for"),
        "{out}"
    );
}

#[test]
#[cfg(unix)]
fn the_plan_is_shown_and_nothing_happens_until_it_is_accepted() {
    let (_old, archive) = old_machine("restore_plan_old");
    let fresh = Env::new("restore_plan_new");

    let plan = fresh.restore_exits(0, &archive, &["--run-commands", "--dry-run"]);
    assert!(plan.contains("Restore plan: into "), "{plan}");
    assert!(plan.contains("git clone --branch "), "{plan}");
    assert!(plan.contains("ln -s -- "), "{plan}");
    assert!(plan.contains("sh -c 'echo rebuilt > "), "{plan}");
    assert!(
        std::fs::read_dir(&fresh.home).unwrap().next().is_none(),
        "a dry run leaves the machine as it was"
    );

    // No terminal to answer on: the question is asked and not answered.
    let unanswered = fresh.restore_exits(3, &archive, &[]);
    assert!(
        unanswered.contains("Apply this plan? [y/N]"),
        "{unanswered}"
    );
    assert!(
        unanswered.contains("nobody answered, so nothing was run"),
        "{unanswered}"
    );
    assert!(std::fs::read_dir(&fresh.home).unwrap().next().is_none());
}

#[test]
#[cfg(unix)]
fn restoring_again_leaves_what_is_already_there_alone() {
    let (_old, archive) = old_machine("restore_twice_old");
    let fresh = Env::new("restore_twice_new");
    fresh.restore_exits(0, &archive, &["--run-commands", "--yes"]);
    fresh.put("notes/todo.txt", "edited since");

    let again = fresh.restore_exits(0, &archive, &["--run-commands", "--yes"]);
    assert!(again.contains("Already here, left alone: 15"), "{again}");
    assert!(again.contains("Nothing to run."), "{again}");
    assert_eq!(fresh.read("notes/todo.txt"), "edited since");
}

#[test]
#[cfg(unix)]
fn a_file_lost_from_a_repository_that_is_still_here_is_checked_out_not_cloned() {
    let (old, _archive) = old_machine("restore_lost_file");
    std::fs::remove_file(old.home.join("dotfiles/conf/file-3")).unwrap();
    std::fs::remove_file(old.home.join(".zshrc")).unwrap();

    let out = old.ok(&["restore", "--yes"]);
    assert_eq!(old.read("dotfiles/conf/file-3"), "contents 3\n");
    assert_eq!(old.read(".zshrc"), "export A=1\n");
    assert!(!out.contains("git clone"), "{out}");
    assert!(out.contains("checkout HEAD -- conf/file-3"), "{out}");
}

#[test]
#[cfg(unix)]
fn named_paths_narrow_the_restore_and_a_named_hole_is_refused_by_name() {
    let (_old, archive) = old_machine("restore_named_old");
    let fresh = Env::new("restore_named_new");

    fresh.restore_exits(0, &archive, &["--run-commands", "--yes", "notes/todo.txt"]);
    assert!(fresh.has("notes/todo.txt"));
    assert!(!fresh.has("dotfiles"));

    let out = fresh.restore_exits(
        3,
        &archive,
        &[
            "--run-commands",
            "--yes",
            "Pictures/raw.nef",
            "no/such/file",
        ],
    );
    assert!(out.contains("Pictures/raw.nef"), "{out}");
    assert!(
        out.contains("a hole: it needs backing up and nothing knows how yet"),
        "{out}"
    );
    assert!(out.contains("not in this archive"), "{out}");

    fresh.restore_exits(
        0,
        &archive,
        &["--run-commands", "--yes", "--exclude", ".zshrc"],
    );
    assert!(fresh.has("dotfiles/zshrc"));
    assert!(!fresh.has(".zshrc"));
}

#[test]
fn a_command_that_fails_is_a_nonzero_exit_and_the_rest_still_runs() {
    let env = Env::new("restore_failure");
    env.put("a.txt", "x");
    env.put("b.txt", "x");
    env.put("c.txt", "x");
    env.scan();
    env.ok(&[
        "mark",
        "a.txt",
        "backed-up",
        "--command",
        "echo no >&2; exit 7",
    ]);
    env.ok(&[
        "mark",
        "b.txt",
        "backed-up",
        "--command",
        "echo b > '{dest}'",
    ]);
    env.ok(&["mark", "c.txt", "backed-up", "--command", "true"]);
    for f in ["a.txt", "b.txt", "c.txt"] {
        std::fs::remove_file(env.home.join(f)).unwrap();
    }

    let out = env.exits(1, &["restore", "--yes"]);
    assert!(
        out.contains("failed:       a.txt — exit code 7: no"),
        "{out}"
    );
    assert!(out.contains("restored:     b.txt"), "{out}");
    assert!(
        out.contains("failed:       c.txt — the commands succeeded, but nothing is at"),
        "a command that exits 0 and leaves no file did not restore it:\n{out}"
    );
    assert_eq!(env.read("b.txt").trim(), "b");
}

#[test]
fn the_directory_a_restored_file_lives_in_is_made_for_it() {
    let env = Env::new("restore_parent_dir");
    env.put("deep/er/still/file.txt", "x");
    env.scan();
    env.ok(&[
        "mark",
        "deep/er/still/file.txt",
        "backed-up",
        "--command",
        "echo back > '{dest}'",
    ]);
    std::fs::remove_dir_all(env.home.join("deep")).unwrap();
    env.ok(&["restore", "--yes"]);
    assert_eq!(env.read("deep/er/still/file.txt").trim(), "back");
}

#[test]
fn an_archive_from_another_machine_restores_into_this_home_by_default() {
    let old = Env::new("restore_root_old");
    old.put("conf/app.toml", "x");
    old.scan();
    old.ok(&[
        "mark",
        "conf/app.toml",
        "backed-up",
        "--command",
        "echo here > '{dest}'",
    ]);
    let archive = old.root.join("archive.toml");
    old.ok(&["export", "--to", archive.to_str().unwrap()]);
    // The old machine is gone: its root exists nowhere.
    std::fs::remove_dir_all(&old.home).unwrap();

    let fresh = Env::new("restore_root_new");
    fresh.ok(&[
        "restore",
        "--from",
        archive.to_str().unwrap(),
        "--yes",
        "--run-commands",
    ]);
    assert_eq!(fresh.read("conf/app.toml").trim(), "here");

    let elsewhere = fresh.root.join("staging");
    fresh.ok(&[
        "restore",
        "--from",
        archive.to_str().unwrap(),
        "--root",
        elsewhere.to_str().unwrap(),
        "--yes",
        "--run-commands",
    ]);
    assert!(elsewhere.join("conf/app.toml").exists());
}

#[test]
fn overwrite_policy_decides_what_happens_to_a_file_in_the_way() {
    let env = Env::new("restore_overwrite_policy");
    env.put("a.txt", "MINE");
    env.scan();
    env.ok(&[
        "mark",
        "a.txt",
        "backed-up",
        "--command",
        "echo new > '{dest}'",
    ]);

    let out = env.ok(&["restore", "--yes"]);
    assert!(out.contains("Already here, left alone: 1"), "{out}");
    assert_eq!(env.read("a.txt"), "MINE");

    env.config("[policy.restore]\noverwrite = \"backup\"\n");
    let out = env.ok(&["restore", "--yes"]);
    assert!(
        out.contains("In the way, moved aside first and kept:"),
        "{out}"
    );
    assert_eq!(env.read("a.txt").trim(), "new");
    assert_eq!(env.read("a.txt.chive-backup"), "MINE");

    std::fs::remove_file(env.home.join("a.txt.chive-backup")).unwrap();
    env.put("a.txt", "MINE AGAIN");
    env.config("[policy.restore]\noverwrite = \"overwrite\"\n");
    let out = env.ok(&["restore", "--yes"]);
    assert!(out.contains("replaced with no copy kept"), "{out}");
    assert_eq!(env.read("a.txt").trim(), "new");
    assert!(!env.has("a.txt.chive-backup"));
}

#[test]
fn a_scanned_directory_that_is_itself_a_repository_is_cloned_back_whole() {
    let old = Env::new("restore_root_is_repo_old");
    old.put("README.md", "hello\n");
    old.put("src/lib.rs", "// code\n");
    old.git_repo("");
    old.publish("");
    old.scan();
    assert_eq!(old.entry("src/lib.rs").arg("repo"), ".");

    let fresh = Env::new("restore_root_is_repo_new");
    let target = fresh.root.join("checkout");
    let out = fresh.ok(&[
        "restore",
        "--from",
        old.catalog_file().to_str().unwrap(),
        "--root",
        target.to_str().unwrap(),
        "--yes",
    ]);
    assert_eq!(
        std::fs::read_to_string(target.join("src/lib.rs")).unwrap(),
        "// code\n",
        "{out}"
    );
    assert_eq!(
        std::fs::read_to_string(target.join("README.md")).unwrap(),
        "hello\n"
    );
}
