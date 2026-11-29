//! `policy.restore.overwrite` says what happens to a file already at a
//! restored file's place. `backup` and `overwrite` both end with the restored
//! file there, for every recipe, including one whose command will not write
//! over anything by itself.

#![cfg(unix)]

use crate::harness::Env;

const BACKUP: &str = "[policy.restore]\noverwrite = \"backup\"\n";
const OVERWRITE: &str = "[policy.restore]\noverwrite = \"overwrite\"\n";

/// An archive whose one backed-up file is the link `link -> target.txt`, and a
/// fresh machine to restore it on.
fn link_archive(name: &str) -> (Env, String) {
    let old = Env::new(&format!("{name}_old"));
    old.put("target.txt", "t");
    old.symlink("link", std::path::Path::new("target.txt"));
    old.scan();
    assert_eq!(old.entry("link").recipe(), "relink");
    let fresh = Env::new(&format!("{name}_new"));
    let archive = fresh.root.join("archive.toml");
    std::fs::copy(old.catalog_file(), &archive).unwrap();
    fresh.put("target.txt", "t");
    (fresh, archive.to_string_lossy().into_owned())
}

fn is_link(env: &Env, rel: &str) -> bool {
    std::fs::symlink_metadata(env.home.join(rel)).is_ok_and(|m| m.file_type().is_symlink())
}

#[test]
fn overwrite_replaces_a_file_in_the_way_of_a_link() {
    let (fresh, archive) = link_archive("way_overwrite_link");
    fresh.put("link", "OCCUPANT");
    fresh.config(OVERWRITE);

    let out = fresh.restore_exits(0, &archive, &["--yes"]);
    assert!(out.contains("restored:     link"), "{out}");
    assert!(is_link(&fresh, "link"), "{out}");
    assert_eq!(fresh.read("link"), "t");
    let left: Vec<_> = std::fs::read_dir(&fresh.home)
        .unwrap()
        .flatten()
        .map(|e| e.file_name().to_string_lossy().into_owned())
        .filter(|n| n != "link" && n != "target.txt")
        .collect();
    assert!(left.is_empty(), "no copy is kept: {left:?}");
}

#[test]
fn backup_keeps_the_file_that_was_in_the_way_of_a_link() {
    let (fresh, archive) = link_archive("way_backup_link");
    fresh.put("link", "OCCUPANT");
    fresh.config(BACKUP);

    let out = fresh.restore_exits(0, &archive, &["--yes"]);
    assert!(is_link(&fresh, "link"), "{out}");
    assert_eq!(fresh.read("link.chive-backup"), "OCCUPANT");
}

#[test]
fn backup_keeps_a_link_to_nothing_as_the_link_it_was() {
    let (fresh, archive) = link_archive("way_backup_dangling");
    fresh.symlink("link", std::path::Path::new("gone"));
    fresh.config(BACKUP);

    let out = fresh.restore_exits(0, &archive, &["--yes"]);
    assert_eq!(fresh.read("link"), "t", "{out}");
    assert_eq!(
        std::fs::read_link(fresh.home.join("link.chive-backup")).unwrap(),
        std::path::Path::new("gone"),
        "a dangling link is a real occupant, and its backup is that link"
    );
}

#[test]
fn a_link_in_the_way_of_a_package_file_is_kept_and_not_written_through() {
    let env = Env::with_tools("way_backup_pkg", &["pm-owner", "pm-install"]);
    env.put("opt/bin/tool", "as shipped");
    env.owns("toolpkg", "opt/bin/tool");
    env.scan();
    assert_eq!(env.entry("opt/bin/tool").recipe(), "install-package");

    env.config(BACKUP);
    std::fs::remove_file(env.home.join("opt/bin/tool")).unwrap();
    env.put("mine/tool", "MINE");
    env.symlink("opt/bin/tool", &env.home.join("mine/tool"));
    let out = env.ok(&["restore", "--yes", "opt/bin/tool"]);
    assert_eq!(
        std::fs::read_link(env.home.join("opt/bin/tool.chive-backup")).unwrap(),
        env.home.join("mine/tool"),
        "{out}"
    );
    assert_eq!(
        env.read("mine/tool"),
        "MINE",
        "the installer wrote through the link that was in the way:\n{out}"
    );
    assert!(!is_link(&env, "opt/bin/tool"), "{out}");
    assert_eq!(env.read("opt/bin/tool").trim(), "installed by pm-install");
}

#[test]
fn a_failed_restore_puts_back_what_was_in_the_way() {
    for (policy, name) in [
        (BACKUP, "way_fail_backup"),
        (OVERWRITE, "way_fail_overwrite"),
    ] {
        let env = Env::new(name);
        env.put("notes.md", "MINE");
        env.config(policy);
        env.scan();
        env.ok(&[
            "mark",
            "notes.md",
            "backed-up",
            "--command",
            "test ! -e '{dest}' && exit 7",
        ]);

        let out = env.exits(1, &["restore", "--yes"]);
        assert!(out.contains("failed:       notes.md"), "{name}:\n{out}");
        assert_eq!(
            env.read("notes.md"),
            "MINE",
            "{name}: the command failed, so the file is as it was:\n{out}"
        );
        assert!(
            !env.has("notes.md.chive-backup"),
            "{name}: and nothing is left behind to refuse the next restore:\n{out}"
        );
        let left: Vec<_> = std::fs::read_dir(&env.home)
            .unwrap()
            .flatten()
            .map(|e| e.file_name().to_string_lossy().into_owned())
            .collect();
        assert_eq!(left, ["notes.md"], "{name}");
    }
}

#[test]
fn a_directory_in_the_way_is_refused_not_replaced() {
    for (policy, name) in [(BACKUP, "way_dir_backup"), (OVERWRITE, "way_dir_overwrite")] {
        let (fresh, archive) = link_archive(name);
        fresh.put("link/inside.md", "KEEP");
        fresh.config(policy);

        let out = fresh.restore_exits(3, &archive, &["--yes"]);
        assert!(out.contains("a directory"), "{name}:\n{out}");
        assert_eq!(fresh.read("link/inside.md"), "KEEP", "{name}");
        assert!(!fresh.has("link/target.txt"), "{name}: nothing was run");
    }
}
