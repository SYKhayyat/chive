//! Every file on the machine ends up in one of three states. Where a scan
//! cannot record a file at all, it says which and why; it never drops one in
//! silence, never mistakes one file for another, and never writes an empty
//! catalog for a tree that has files in it.

use crate::harness::Env;

#[test]
#[cfg(unix)]
fn a_backslash_in_a_name_is_not_a_path_separator() {
    let env = Env::new("scan_backslash");
    env.put("a/b", "the file in the directory");
    std::fs::write(
        env.home.join("a\\b"),
        "the file with a backslash in its name",
    )
    .unwrap();

    let out = env.scan();
    assert_eq!(
        env.entry("a/b").state(),
        "needs-backup",
        "the file in the directory is itself, whatever sits beside it"
    );
    assert_eq!(env.paths_in("needs-backup"), ["a/b"]);
    assert!(
        out.contains("a\\b") && out.contains("not recorded"),
        "a file the catalog cannot hold is named:\n{out}"
    );
}

#[test]
#[cfg(unix)]
fn a_directory_that_cannot_be_read_is_named() {
    use std::os::unix::fs::PermissionsExt;
    let env = Env::new("scan_unreadable");
    env.put("open.md", "x");
    env.put("locked/secret.md", "x");
    let dir = env.home.join("locked");
    std::fs::set_permissions(&dir, std::fs::Permissions::from_mode(0o000)).unwrap();
    let readable_anyway = std::fs::read_dir(&dir).is_ok();

    let (out, code) = env.run(&["scan", env.home.to_str().unwrap()]);
    std::fs::set_permissions(&dir, std::fs::Permissions::from_mode(0o755)).unwrap();
    if readable_anyway {
        // Running as root: nothing is unreadable, so there is nothing to see.
        return;
    }
    assert_eq!(code, 0, "{out}");
    assert_eq!(env.entry("open.md").state(), "needs-backup");
    assert!(
        out.contains("not recorded") && out.contains("locked"),
        "what a scan could not read is named:\n{out}"
    );
}

#[test]
fn a_scan_root_that_is_a_file_is_refused() {
    let env = Env::new("scan_file_root");
    let file = env.put("notes.md", "x");
    let out = env.exits(3, &["scan", file.to_str().unwrap()]);
    assert!(out.contains("not a directory"), "{out}");
    assert!(
        !env.catalog_file().exists(),
        "and no empty catalog is written"
    );
}

#[test]
fn the_directory_the_owner_named_is_scanned_whatever_it_is_called() {
    let env = Env::new("scan_root_named_build");
    env.put("build/out.bin", "x");
    env.put("build/target/deep.o", "x");
    let root = env.home.join("build");

    env.ok(&["scan", root.to_str().unwrap()]);
    assert_eq!(
        env.paths_in("needs-backup"),
        ["out.bin"],
        "the ignore list is about the directories inside the scanned one"
    );
}
