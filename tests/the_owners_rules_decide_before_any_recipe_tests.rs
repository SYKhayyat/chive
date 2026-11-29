//! The owner's rules, end to end: a rule decides before any recipe is asked,
//! taking the rule away takes its decision away, and what chive decided by
//! itself is decided again from the evidence on every scan.

use crate::harness::Env;

const APK_RULE: &str = "[[rules]]\nname = \"installer packages can go\"\n\
                        script = 'if path.ends_with(\".apk\") { \"removable\" } else { () }'\n";

#[test]
fn a_rule_marks_what_it_matches_and_clean_removes_exactly_that() {
    let env = Env::new("rules_clean");
    env.config(APK_RULE);
    env.put("Downloads/app.apk", "x");
    env.put("Downloads/thesis.pdf", "x");
    env.put("Downloads/junk.tmp", "x");
    let summary = env.scan();

    let apk = env.entry("Downloads/app.apk");
    assert_eq!(apk.state(), "not-needed");
    assert_eq!(apk.decided_by(), "rule");
    assert!(
        summary.contains("1 not needed   (0 marked by you, 1 by rule, 0 provably dead)"),
        "{summary}"
    );

    let preview = env.ok(&["clean", "--dry-run"]);
    assert!(
        preview.contains("Would remove 1 file(s):\n  Downloads/app.apk"),
        "{preview}"
    );
    assert!(env.has("Downloads/app.apk"), "a dry run removes nothing");

    env.ok(&["clean", "--force"]);
    assert!(!env.has("Downloads/app.apk"));
    assert!(env.has("Downloads/thesis.pdf"));
    assert!(
        env.has("Downloads/junk.tmp"),
        "a name that looks like junk is not a reason to delete"
    );
    assert!(env.find_entry("Downloads/app.apk").is_none());
}

#[test]
fn removing_the_rule_takes_its_decision_back() {
    let env = Env::new("rules_withdrawn");
    env.config(APK_RULE);
    env.put("Downloads/app.apk", "x");
    env.scan();
    assert_eq!(env.entry("Downloads/app.apk").state(), "not-needed");

    env.config("");
    env.scan();
    let apk = env.entry("Downloads/app.apk");
    assert_eq!(apk.state(), "needs-backup");
    assert_eq!(apk.decided_by(), "chive");
    let out = env.ok(&["clean", "--force"]);
    assert!(out.contains("nothing to remove"), "{out}");
    assert!(env.has("Downloads/app.apk"));
}

#[test]
fn the_owners_mark_outranks_a_rule() {
    let env = Env::new("rules_vs_mark");
    env.config(APK_RULE);
    env.put("Downloads/keep.apk", "x");
    env.scan();
    env.ok(&[
        "mark",
        "Downloads/keep.apk",
        "backed-up",
        "--command",
        "cp /mnt/nas/keep.apk '{dest}'",
    ]);
    env.scan();
    assert_eq!(env.entry("Downloads/keep.apk").state(), "backed-up");
    let out = env.ok(&["clean", "--force"]);
    assert!(out.contains("nothing to remove"), "{out}");
    assert!(env.has("Downloads/keep.apk"));
}

#[test]
fn a_rule_that_does_not_compile_stops_the_scan_and_leaves_the_catalog_alone() {
    let env = Env::new("rules_broken");
    env.put("a", "x");
    env.scan();
    let before = env.catalog_text();
    env.config("[[rules]]\nname = \"typo\"\nscript = 'if {'\n");
    let (out, code) = env.run(&["scan", env.home.to_str().unwrap()]);
    assert!(code != 0, "{out}");
    assert!(out.contains("typo"), "the error names the rule:\n{out}");
    assert_eq!(env.catalog_text(), before);

    env.config("[[rules]]\nscript = '\"disposable\"'\n");
    let (out, code) = env.run(&["scan", env.home.to_str().unwrap()]);
    assert!(code != 0, "{out}");
    assert!(
        out.contains("expected \"needs-backup\", \"not-needed\", \"removable\""),
        "{out}"
    );
    assert_eq!(env.catalog_text(), before);
}

#[test]
#[cfg(unix)]
fn a_dead_link_that_is_repaired_is_backed_up_again_at_the_next_scan() {
    let env = Env::new("rules_retract_dead");
    let target = env.home.join("target.txt");
    env.symlink("link", &target);
    env.scan();
    assert_eq!(env.entry("link").state(), "not-needed");
    assert_eq!(env.entry("link").decided_by(), "chive");

    env.put("target.txt", "x");
    env.scan();
    let link = env.entry("link");
    assert_eq!(
        link.state(),
        "backed-up",
        "what chive decided by itself is decided again from the evidence"
    );
    assert_eq!(link.recipe(), "relink");
    let out = env.ok(&["clean", "--force"]);
    assert!(out.contains("nothing to remove"), "{out}");
    assert!(env.has("link"));
}

#[test]
#[cfg(unix)]
fn a_rule_sees_what_a_filename_cannot_say() {
    let env = Env::with_tools("rules_facts", &["pm-owner"]);
    env.config(
        "[[rules]]\nscript = 'if package_name == \"games\" { \"not-needed\" } else { () }'\n\
         [[rules]]\nscript = 'if is_symlink && link_resolves && size < 100 { \"needs-backup\" } else { () }'\n",
    );
    env.put("opt/games/doom", "x");
    env.owns("games", "opt/games/doom");
    env.put("opt/tool/tool", "x");
    env.owns("tool", "opt/tool/tool");
    env.put("real", "x");
    env.symlink("link", &env.home.join("real"));
    env.scan();

    assert_eq!(env.entry("opt/games/doom").state(), "not-needed");
    assert_eq!(env.entry("opt/games/doom").decided_by(), "rule");
    assert_eq!(env.entry("opt/tool/tool").recipe(), "install-package");
    let link = env.entry("link");
    assert_eq!(link.state(), "needs-backup");
    assert_eq!(link.decided_by(), "rule");
}
