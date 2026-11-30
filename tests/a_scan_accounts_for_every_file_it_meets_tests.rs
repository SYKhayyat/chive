//! Every file a scan meets ends in a state, or the scan says which ones it
//! could not account for and why. Nothing is left out quietly.

use crate::harness::Env;

#[test]
#[cfg(unix)]
fn a_directory_that_cannot_be_read_is_named_not_skipped_in_silence() {
    use std::os::unix::fs::PermissionsExt;
    let env = Env::new("account_unreadable");
    env.put("open.txt", "x");
    env.put("locked/secret.txt", "x");
    let locked = env.home.join("locked");
    std::fs::set_permissions(&locked, std::fs::Permissions::from_mode(0o000)).unwrap();
    let out = env.scan();
    let holes = env.ok(&["holes"]);
    let stats = env.ok(&["stats"]);
    std::fs::set_permissions(&locked, std::fs::Permissions::from_mode(0o755)).unwrap();

    assert!(out.contains("Not accounted for (1)"), "{out}");
    assert!(out.contains("locked"), "{out}");
    assert!(holes.contains("locked"), "{holes}");
    assert!(stats.contains("not accounted for"), "{stats}");
    assert!(env.catalog_text().contains("[[skipped]]"));
}

#[test]
#[cfg(unix)]
fn a_backslash_in_a_name_is_part_of_the_name() {
    let env = Env::new("account_backslash");
    env.put("units/dev-disk-by\\x2duuid.device", "x");
    env.put("a/b", "the real a/b");
    env.put("a\\b", "a different file");
    env.scan();
    assert_eq!(
        env.entry("units/dev-disk-by\\x2duuid.device").state(),
        "needs-backup"
    );
    assert_eq!(env.entry("a/b").state(), "needs-backup");
    assert_eq!(env.entry("a\\b").state(), "needs-backup");
}

#[test]
fn a_catalog_path_cannot_use_a_backslash_to_climb_out() {
    let env = Env::new("account_backslash_escape");
    env.put("f", "x");
    env.scan();
    for evil in ["a\\..\\..\\b", "..\\b", "a\\\\b"] {
        let out = env.exits(3, &["mark", evil, "not-needed"]);
        assert!(!env.catalog_text().contains("[[marks]]"), "{evil}: {out}");
    }
}

#[test]
fn the_scanned_directory_is_scanned_whatever_it_is_called() {
    let env = Env::new("account_root_name");
    let file = env.put("build/report.txt", "x");
    let root = file.parent().unwrap();
    let out = env.ok(&["scan", root.to_str().unwrap()]);
    assert!(out.contains("Scanned 1 file"), "{out}");
}

#[test]
fn a_file_is_not_a_directory_to_scan() {
    let env = Env::new("account_root_file");
    let file = env.put("notes.txt", "x");
    let out = env.exits(3, &["scan", file.to_str().unwrap()]);
    assert!(out.contains("is not a directory"), "{out}");
    assert!(!env.catalog_file().exists());
}

#[test]
fn directories_ignored_by_name_are_counted_out_loud() {
    let env = Env::new("account_ignored");
    env.put("thesis/build/final.pdf", "x");
    env.put("app/node_modules/x.js", "x");
    env.put("lib/node_modules/y.js", "x");
    env.put("kept.txt", "x");
    let out = env.scan();
    assert!(out.contains("Scanned 1 file"), "{out}");
    assert!(
        out.contains("Not looked inside, by name (`ignore` in config.toml): 3"),
        "{out}"
    );
    assert!(out.contains("node_modules x2"), "{out}");
    assert!(out.contains("build x1"), "{out}");
    assert!(out.contains("thesis/build"), "{out}");
}

/// Which of the paragraphs a scan adds below its counts `text` holds, in the
/// order it holds them.
fn paragraphs_below_the_counts(text: &str) -> Vec<&'static str> {
    const OPENS_WITH: [(&str, &str); 4] = [
        ("not here any more", "missing"),
        ("Recorded ", "packages"),
        ("Not accounted for", "skipped"),
        ("Not looked inside", "ignored"),
    ];
    text.lines()
        .filter_map(|line| OPENS_WITH.iter().find(|(opens, _)| line.contains(opens)))
        .map(|(_, paragraph)| *paragraph)
        .collect()
}

#[test]
#[cfg(unix)]
fn a_scan_says_what_it_has_to_add_in_the_order_the_spec_shows() {
    use std::os::unix::fs::PermissionsExt;
    let env = Env::with_tools("account_paragraph_order", &["pm-owner", "pm-list"]);
    env.installed("ripgrep");
    let notes = env.put("notes.txt", "x");
    let link = env.symlink("link", &notes);
    env.put("app/node_modules/x.js", "x");
    env.put("locked/secret.txt", "x");
    let locked = env.home.join("locked");
    std::fs::set_permissions(&locked, std::fs::Permissions::from_mode(0o000)).unwrap();
    env.scan();
    std::fs::remove_file(link).unwrap();
    let out = env.scan();
    std::fs::set_permissions(&locked, std::fs::Permissions::from_mode(0o755)).unwrap();

    let spec = include_str!("../docs/spec/target-state.md");
    let example = spec
        .split("```")
        .find(|block| block.trim_start().starts_with("Scanned "))
        .expect("target-state.md shows what `chive scan` prints");
    let shown = paragraphs_below_the_counts(example);
    assert_eq!(shown.len(), 4, "{example}");
    assert_eq!(paragraphs_below_the_counts(&out), shown, "{out}");
}
