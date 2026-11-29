//! The command line itself: settings, moving a catalog between files, cleaning,
//! and how misuse is answered.

use crate::harness::Env;

#[test]
fn help_and_version_exit_zero_and_misuse_exits_two() {
    let env = Env::new("cli_help");
    let help = env.ok(&["--help"]);
    for verb in [
        "scan", "status", "holes", "stats", "mark", "unmark", "restore", "clean", "library",
        "config", "import", "export",
    ] {
        assert!(help.contains(verb), "help lists `{verb}`:\n{help}");
    }
    for gone in ["teach", "dispose", "withdraw", "plan"] {
        assert!(
            !help.lines().any(|l| l.trim_start().starts_with(gone)),
            "`{gone}` is not a verb any more:\n{help}"
        );
        env.exits(2, &[gone, "x"]);
    }
    assert!(env.ok(&["--version"]).starts_with("chive "));
    env.exits(2, &["no-such-verb"]);
    env.exits(2, &["mark", "only-a-path"]);
}

#[test]
fn every_reading_verb_says_when_there_is_no_catalog() {
    let env = Env::new("cli_no_catalog");
    for verb in [
        vec!["status"],
        vec!["holes"],
        vec!["stats"],
        vec!["restore", "--dry-run"],
        vec!["clean", "--dry-run"],
        vec!["export"],
    ] {
        let out = env.exits(4, &verb);
        assert!(out.contains("no catalog found"), "{out}");
    }
}

#[test]
fn config_show_reports_every_setting_at_its_default() {
    let env = Env::new("cli_config_show");
    let out = env.ok(&["config", "show"]);
    assert!(out.contains("not written yet"), "{out}");
    assert!(
        out.contains("policy.restore.overwrite = \"refuse\""),
        "{out}"
    );
    assert!(
        out.contains("policy.catalog.root_scope = \"warn\""),
        "{out}"
    );
    assert!(out.contains("ignore: 10 directories"), "{out}");
    assert!(out.contains("declarations: none"), "{out}");
    assert!(out.contains("rules:  none"), "{out}");

    env.config(
        "[library]\ndeclarations = [\"/srv/decl\"]\n[policy.restore]\noverwrite = \"backup\"\n\
         [[rules]]\nname = \"mine\"\nscript = '()'\n",
    );
    let out = env.ok(&["--declare", "/srv/extra", "config", "show"]);
    assert!(
        out.contains("policy.restore.overwrite = \"backup\""),
        "{out}"
    );
    assert!(out.contains("  - /srv/decl\n  - /srv/extra"), "{out}");
    assert!(out.contains("  - mine"), "{out}");
}

#[test]
fn config_init_writes_a_template_that_changes_nothing_and_never_clobbers() {
    let env = Env::new("cli_config_init");
    let before = env.ok(&["config", "show"]);
    env.ok(&["config", "init"]);
    let after = env.ok(&["config", "show"]);
    assert_eq!(
        before.replace(
            "not written yet — every setting is at its default (`chive config init`)",
            ""
        ),
        after.replace("read from the file above", ""),
        "an untouched template leaves every setting where it was"
    );

    env.config("ignore = [\"mine\"]\n");
    let out = env.exits(3, &["config", "init"]);
    assert!(out.contains("will not overwrite your settings"), "{out}");
    assert_eq!(
        std::fs::read_to_string(env.store.join("config.toml")).unwrap(),
        "ignore = [\"mine\"]\n"
    );
    env.ok(&["config", "init", "--force"]);
}

#[test]
fn a_typo_in_the_settings_is_an_error_not_a_default() {
    let env = Env::new("cli_config_typo");
    env.put("a", "x");
    for bad in [
        "ignroe = []\n",
        "[policy.restore]\noverwrite = \"yolo\"\n",
        "[library]\ndeclaration = []\n",
    ] {
        env.config(bad);
        let (out, code) = env.run(&["scan", env.home.to_str().unwrap()]);
        assert!(code != 0, "{bad:?} must be refused:\n{out}");
        assert!(out.contains("config.toml"), "{out}");
    }
}

#[test]
fn export_and_import_move_the_whole_catalog_between_stores() {
    let a = Env::new("cli_export_a");
    a.put("notes.md", "x");
    a.put("junk.bin", "x");
    a.scan();
    a.ok(&["mark", "junk.bin", "not-needed"]);
    a.ok(&[
        "mark",
        "notes.md",
        "backed-up",
        "--command",
        "echo n > '{dest}'",
    ]);
    let archive = a.root.join("out/archive.toml");
    std::fs::create_dir_all(archive.parent().unwrap()).unwrap();
    let out = a.ok(&["export", "--to", archive.to_str().unwrap()]);
    assert!(out.contains("exported 2 file(s)"), "{out}");

    let b = Env::new("cli_export_b");
    let out = b.ok(&["import", "--from", archive.to_str().unwrap(), "--yes"]);
    assert!(out.contains("imported 2 file(s) and 2 mark(s)"), "{out}");
    assert_eq!(b.catalog_text(), a.catalog_text());
    assert_eq!(b.ok(&["status"]), a.ok(&["status"]));

    let out = b.exits(1, &["import", "--from", "/no/such/archive.toml"]);
    assert!(out.contains("I/O error"), "{out}");
}

#[test]
fn clean_asks_first_and_removes_only_what_is_not_needed() {
    let env = Env::new("cli_clean");
    env.put("keep.md", "x");
    env.put("junk.bin", "x");
    env.put("more/junk.iso", "x");
    env.scan();
    env.ok(&["mark", "junk.bin", "not-needed", "--removable"]);
    env.ok(&["mark", "more/junk.iso", "not-needed", "--removable"]);

    let preview = env.ok(&["clean", "--dry-run"]);
    assert!(preview.contains("Would remove 2 file(s):"), "{preview}");
    assert!(env.has("junk.bin"));

    // Nobody is at the terminal to say yes.
    let unanswered = env.ok(&["clean"]);
    assert!(
        unanswered.contains("Remove 2 file(s)? [y/N]"),
        "{unanswered}"
    );
    assert!(unanswered.contains("nothing removed"), "{unanswered}");
    assert!(env.has("junk.bin"));

    let out = env.ok(&["clean", "--force"]);
    assert!(out.contains("removed 2 file(s)"), "{out}");
    assert!(!env.has("junk.bin") && !env.has("more/junk.iso"));
    assert!(env.has("keep.md"));
    assert!(
        env.catalog_text().contains("mark = \"not-needed\""),
        "the marks stay: they are what the owner said, not what is on disk"
    );

    let out = env.ok(&["clean", "--force"]);
    assert!(out.contains("nothing to remove"), "{out}");
}

#[test]
#[cfg(unix)]
fn what_clean_leaves_in_the_catalog_is_what_a_scan_would_write() {
    let env = Env::new("cli_clean_rederives");
    env.put("keep.md", "x");
    env.put("junk.bin", "x");
    env.symlink_to_nothing("dead");
    env.scan();
    env.ok(&["mark", "junk.bin", "not-needed"]);
    env.ok(&["clean", "--force"]);

    let junk = env.entry("junk.bin");
    assert_eq!(
        junk.state(),
        "not-needed",
        "the owner still speaks for it, so it is still recorded"
    );
    assert!(!junk.present());
    assert!(
        env.find_entry("dead").is_none(),
        "nobody speaks for a dead link that is gone"
    );

    let files = |text: &str| {
        toml::from_str::<toml::Value>(text)
            .unwrap()
            .get("files")
            .cloned()
    };
    let before = env.catalog_text();
    env.scan();
    assert_eq!(
        files(&before),
        files(&env.catalog_text()),
        "a rescan changed what clean wrote"
    );
}

#[test]
fn clean_counts_only_what_it_removed() {
    let env = Env::new("cli_clean_absent");
    env.put("keep.md", "x");
    env.put("junk.bin", "x");
    env.scan();
    env.ok(&["mark", "junk.bin", "not-needed"]);
    env.ok(&["mark", "never/was/here.iso", "not-needed"]);

    let preview = env.ok(&["clean", "--dry-run"]);
    assert!(
        preview.contains("Would remove 1 file(s):\n  junk.bin\n"),
        "{preview}"
    );
    assert!(!preview.contains("never/was/here.iso"), "{preview}");
    let out = env.ok(&["clean", "--force"]);
    assert!(out.contains("removed 1 file(s)"), "{out}");
}

#[test]
#[cfg(unix)]
fn a_file_clean_cannot_remove_is_a_nonzero_exit() {
    use std::os::unix::fs::PermissionsExt;
    let env = Env::new("cli_clean_failure");
    env.put("locked/junk.bin", "x");
    env.put("free.bin", "x");
    env.scan();
    env.ok(&["mark", "locked/junk.bin", "not-needed", "--removable"]);
    env.ok(&["mark", "free.bin", "not-needed", "--removable"]);
    let dir = env.home.join("locked");
    std::fs::set_permissions(&dir, std::fs::Permissions::from_mode(0o555)).unwrap();

    let (out, code) = env.run(&["clean", "--force"]);
    std::fs::set_permissions(&dir, std::fs::Permissions::from_mode(0o755)).unwrap();
    if std::fs::metadata(dir.join("junk.bin")).is_err() {
        // Running as root: nothing is unremovable, so there is nothing to see.
        return;
    }
    assert_eq!(code, 1, "{out}");
    assert!(out.contains("removed 1 file(s)"), "{out}");
    assert!(out.contains("failed:  locked/junk.bin"), "{out}");
    assert!(
        env.entry("locked/junk.bin").present(),
        "what is still on disk is still recorded as being there"
    );
    assert!(!env.entry("free.bin").present());
}

#[test]
fn the_host_that_was_scanned_is_recorded_without_asking_the_environment() {
    let env = Env::new("cli_hostname");
    env.put("a", "x");
    env.scan();
    let host = env
        .catalog()
        .get("meta")
        .and_then(|m| m.get("host"))
        .and_then(|h| h.as_str())
        .map(str::to_string)
        .unwrap();
    assert!(!host.is_empty());
    #[cfg(unix)]
    assert_ne!(
        host, "unknown",
        "$HOSTNAME is not set here; the kernel was asked"
    );
}
