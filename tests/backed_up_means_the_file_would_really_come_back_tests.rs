//! "Backed up" is a promise about another machine: run the recipe there and
//! the file is back as it is here. Evidence that falls short of that — a
//! repository nobody pushed, an edit nobody committed, a package file the
//! owner changed — leaves a hole, and the hole says what is missing.

use crate::harness::{Env, git};

#[test]
fn a_repository_with_no_remote_backs_nothing_up() {
    let env = Env::new("promise_noremote");
    env.put("repo/a.txt", "x");
    env.git_repo("repo");
    env.scan();
    let e = env.entry("repo/a.txt");
    assert_eq!(e.state(), "needs-backup");
    assert!(
        e.declined("checkout-repo").contains("has no remote"),
        "{}",
        e.declined("checkout-repo")
    );
}

/// One published repository holding every way a file can fall short.
fn repo_with_local_work(name: &str) -> (Env, String) {
    let env = Env::new(name);
    env.put("repo/.gitignore", "*.log\n");
    env.put("repo/pushed.txt", "1");
    env.put("repo/edited.txt", "1");
    let repo = env.git_repo("repo");
    let url = env.publish("repo");
    env.put("repo/edited.txt", "2, and never committed");
    env.put("repo/committed.txt", "c");
    git(&repo, &["add", "committed.txt"]);
    git(&repo, &["commit", "-q", "-m", "local only"]);
    env.put("repo/staged.txt", "s");
    git(&repo, &["add", "staged.txt"]);
    env.put("repo/untracked.txt", "u");
    env.put("repo/build.log", "i");
    (env, url)
}

#[test]
fn only_what_is_pushed_and_unchanged_is_backed_up() {
    let (env, url) = repo_with_local_work("promise_pushed");
    env.scan();

    let pushed = env.entry("repo/pushed.txt");
    assert_eq!(pushed.state(), "backed-up");
    assert_eq!(pushed.arg("url"), url);
    assert!(!pushed.arg("branch").is_empty());

    for (file, why) in [
        ("repo/edited.txt", "differs from what is pushed"),
        ("repo/committed.txt", "is not in any commit pushed"),
        ("repo/staged.txt", "is not in any commit pushed"),
        ("repo/untracked.txt", "untracked"),
        ("repo/build.log", "ignored"),
    ] {
        let e = env.entry(file);
        assert_eq!(e.state(), "needs-backup", "{file}");
        assert!(
            e.declined("checkout-repo").contains(why),
            "{file}: {}",
            e.declined("checkout-repo")
        );
    }
}

#[test]
fn pushing_the_work_closes_the_holes() {
    let (env, _) = repo_with_local_work("promise_push_closes");
    env.commit("repo");
    env.push("repo");
    env.scan();
    for file in ["edited.txt", "committed.txt", "staged.txt", "untracked.txt"] {
        assert_eq!(
            env.entry(&format!("repo/{file}")).state(),
            "backed-up",
            "{file}"
        );
    }
    assert_eq!(env.entry("repo/build.log").state(), "needs-backup");
}

#[test]
fn everything_a_scan_calls_backed_up_comes_back_on_an_empty_machine() {
    let (old, _) = repo_with_local_work("promise_roundtrip_old");
    old.scan();
    let backed_up = old.paths_in("backed-up");
    assert!(!backed_up.is_empty());
    let archive = old.catalog_file();

    let fresh = Env::new("promise_roundtrip_new");
    let out = fresh.restore_exits(0, archive.to_str().unwrap(), &["--run-commands", "--yes"]);
    for path in &backed_up {
        assert_eq!(fresh.read(path), old.read(path), "{path}\n{out}");
    }
}

#[test]
fn a_file_on_another_branch_is_restored_from_that_branch() {
    let old = Env::new("promise_branch_old");
    old.put("repo/main.txt", "m");
    let repo = old.git_repo("repo");
    old.publish("repo");
    git(&repo, &["checkout", "-q", "-b", "feature"]);
    old.put("repo/only-here.txt", "f");
    old.commit("repo");
    old.push("repo");
    old.scan();
    let e = old.entry("repo/only-here.txt");
    assert_eq!(e.state(), "backed-up");
    assert_eq!(e.arg("branch"), "feature");

    let fresh = Env::new("promise_branch_new");
    fresh.restore_exits(
        0,
        old.catalog_file().to_str().unwrap(),
        &["--run-commands", "--yes"],
    );
    assert_eq!(fresh.read("repo/only-here.txt"), "f");
}

#[test]
fn a_package_file_the_owner_edited_is_a_hole() {
    let env = Env::with_tools("promise_pkg_edit", &["pm-owner", "pm-verify", "pm-install"]);
    env.put("etc/tool.conf", "the owner's settings");
    env.put("opt/tool", "binary");
    env.owns("tool", "etc/tool.conf");
    env.owns("tool", "opt/tool");
    env.edited_since_install("tool", "etc/tool.conf");
    env.scan();

    assert_eq!(env.entry("opt/tool").state(), "backed-up");
    let conf = env.entry("etc/tool.conf");
    assert_eq!(conf.state(), "needs-backup");
    assert!(
        conf.declined("install-package")
            .contains("differs from what the package ships"),
        "{}",
        conf.declined("install-package")
    );
    let verifies = env
        .calls()
        .iter()
        .filter(|c| c.starts_with("pm-verify"))
        .count();
    assert_eq!(verifies, 1, "a package is verified once, not once per file");
}

#[test]
fn a_backed_up_file_that_goes_missing_is_kept_and_named_not_forgotten() {
    let env = Env::new("promise_missing");
    env.put("repo/a.txt", "a");
    env.put("repo/b.txt", "b");
    env.put("loose.txt", "x");
    env.git_repo("repo");
    env.publish("repo");
    env.scan();

    std::fs::remove_file(env.home.join("repo/a.txt")).unwrap();
    std::fs::remove_file(env.home.join("loose.txt")).unwrap();
    let out = env.scan();
    assert!(
        out.contains("1 backed-up file is not here any more"),
        "{out}"
    );
    let a = env.entry("repo/a.txt");
    assert_eq!(a.state(), "backed-up");
    assert!(!a.present());
    assert!(
        env.find_entry("loose.txt").is_none(),
        "a hole that is gone has nothing to restore"
    );
    assert!(env.ok(&["status", "--missing"]).contains("repo/a.txt"));

    env.ok(&["restore", "--yes"]);
    assert_eq!(env.read("repo/a.txt"), "a");
    env.scan();
    assert!(env.entry("repo/a.txt").present());
}

#[test]
fn a_missing_file_is_dropped_when_its_evidence_is_gone_or_the_owner_says_so() {
    let env = Env::new("promise_missing_drop");
    env.put("repo/a.txt", "a");
    env.put("repo/b.txt", "b");
    let repo = env.git_repo("repo");
    env.publish("repo");
    env.scan();

    // Removed from the repository itself: nothing would bring it back.
    git(&repo, &["rm", "-q", "a.txt"]);
    env.commit("repo");
    env.push("repo");
    env.scan();
    assert!(env.find_entry("repo/a.txt").is_none());

    std::fs::remove_file(env.home.join("repo/b.txt")).unwrap();
    env.scan();
    assert!(env.find_entry("repo/b.txt").is_some());
    env.ok(&["scan", env.home.to_str().unwrap(), "--forget-missing"]);
    assert!(env.find_entry("repo/b.txt").is_none());
}

#[test]
#[cfg(unix)]
fn a_link_that_goes_missing_keeps_the_recipe_it_had() {
    let env = Env::new("promise_missing_link");
    env.put("real.txt", "x");
    env.symlink("link", std::path::Path::new("real.txt"));
    env.scan();
    std::fs::remove_file(env.home.join("link")).unwrap();
    env.scan();
    let link = env.entry("link");
    assert_eq!(link.recipe(), "relink");
    assert!(!link.present());
}

#[test]
#[cfg(unix)]
fn a_link_is_not_dead_while_the_archive_can_rebuild_what_it_points_at() {
    let env = Env::new("promise_link_to_owed");
    env.put("dotfiles/zshrc", "export A=1\n");
    env.git_repo("dotfiles");
    env.publish("dotfiles");
    env.symlink(".zshrc", &env.home.join("dotfiles/zshrc"));
    env.symlink("stale", &env.home.join("never-there"));
    env.scan();

    // The file the link points at is lost. The link is now a link to nothing.
    std::fs::remove_file(env.home.join("dotfiles/zshrc")).unwrap();
    env.scan();
    let link = env.entry(".zshrc");
    assert_eq!(
        link.state(),
        "backed-up",
        "a link to a file the archive owes is not provably dead"
    );
    assert_eq!(env.entry("stale").state(), "not-needed");
    let preview = env.ok(&["clean", "--dry-run"]);
    assert!(!preview.contains(".zshrc"), "{preview}");

    env.ok(&["restore", "--yes"]);
    assert_eq!(env.read(".zshrc"), "export A=1\n");
}
