//! "Don't bother backing this up" and "delete this" are two things an owner
//! says. `clean` acts on the second and only the second.

use crate::harness::Env;

#[test]
fn a_file_that_is_not_needed_is_left_where_it_is() {
    let env = Env::new("keep_not_needed");
    env.put("proj/.venv/lib/site.py", "derived");
    env.put("Downloads/installer.dmg", "x");
    env.scan();
    let said = env.ok(&["mark", "proj/.venv/lib/site.py", "not-needed"]);
    assert!(said.contains("left where it is"), "{said}");
    let said = env.ok(&[
        "mark",
        "Downloads/installer.dmg",
        "not-needed",
        "--removable",
    ]);
    assert!(said.contains("`chive clean` may remove it"), "{said}");

    let preview = env.ok(&["clean", "--dry-run"]);
    assert!(
        preview.contains("Would remove 1 file(s):\n  Downloads/installer.dmg"),
        "{preview}"
    );
    env.ok(&["clean", "--force"]);
    assert!(env.has("proj/.venv/lib/site.py"));
    assert!(!env.has("Downloads/installer.dmg"));
    assert_eq!(env.entry("proj/.venv/lib/site.py").state(), "not-needed");
}

#[test]
fn a_rule_that_says_not_needed_does_not_arm_clean() {
    let env = Env::new("keep_rule");
    env.config(
        "[[rules]]\nscript = 'if path.contains(\"/.venv/\") { \"not-needed\" } else { () }'\n\
         [[rules]]\nscript = 'if path.ends_with(\".iso\") { \"removable\" } else { () }'\n",
    );
    env.put("proj/.venv/a.py", "x");
    env.put("old.iso", "x");
    let out = env.scan();
    assert!(out.contains("1 of them `chive clean` may remove"), "{out}");
    env.ok(&["clean", "--force"]);
    assert!(env.has("proj/.venv/a.py"));
    assert!(!env.has("old.iso"));
}

#[test]
fn a_rule_can_set_aside_what_git_ignores_without_touching_new_work() {
    let env = Env::new("keep_git_ignored");
    env.config(
        "[[rules]]\nname = \"what git ignores is derived\"\n\
         script = 'if git_ignored && !path.ends_with(\".env\") { \"not-needed\" } else { () }'\n",
    );
    env.put("proj/.gitignore", ".venv/\n.env\n");
    env.put("proj/main.py", "x");
    env.git_repo("proj");
    env.publish("proj");
    env.put("proj/.venv/lib/a.py", "derived");
    env.put("proj/.venv/lib/b.py", "derived");
    env.put("proj/.env", "SECRET=1");
    env.put("proj/new-chapter.md", "work nobody has committed");
    env.scan();

    assert_eq!(env.entry("proj/.venv/lib/a.py").state(), "not-needed");
    assert_eq!(env.entry("proj/.venv/lib/a.py").decided_by(), "rule");
    assert_eq!(env.entry("proj/.env").state(), "needs-backup");
    assert_eq!(env.entry("proj/new-chapter.md").state(), "needs-backup");
    assert_eq!(env.paths_in("needs-backup").len(), 2);
}

#[test]
fn a_rule_cannot_call_a_file_backed_up() {
    let env = Env::new("keep_rule_backed_up");
    env.put("a.txt", "x");
    env.scan();
    let before = env.catalog_text();
    env.config("[[rules]]\nname = \"wishful\"\nscript = '\"backed-up\"'\n");
    let (out, code) = env.run(&["scan", env.home.to_str().unwrap()]);
    assert!(code != 0, "{out}");
    assert!(out.contains("wishful"), "{out}");
    assert!(out.contains("cannot say how"), "{out}");
    assert_eq!(env.catalog_text(), before);
}

#[test]
fn clean_names_and_counts_only_files_that_are_here() {
    let env = Env::new("keep_clean_absent");
    env.put("Downloads/installer.dmg", "x");
    env.scan();
    env.ok(&[
        "mark",
        "Downloads/installer.dmg",
        "not-needed",
        "--removable",
    ]);
    let said = env.ok(&["mark", "Downloads/later.iso", "not-needed", "--removable"]);
    assert!(said.contains("not on this machine"), "{said}");

    let preview = env.ok(&["clean", "--dry-run"]);
    assert!(
        preview.contains("Would remove 1 file(s):\n  Downloads/installer.dmg"),
        "{preview}"
    );
    assert!(!preview.contains("later.iso"), "{preview}");
    let out = env.ok(&["clean", "--force"]);
    assert!(out.contains("removed 1 file(s)"), "{out}");

    // Both marks still stand, and neither file is here to remove.
    env.scan();
    let preview = env.ok(&["clean", "--dry-run"]);
    assert!(preview.contains("Would remove 0 file(s):"), "{preview}");
    let out = env.ok(&["clean", "--force"]);
    assert!(out.contains("nothing to remove"), "{out}");
}

#[test]
#[cfg(unix)]
fn a_rescan_after_clean_changes_nothing() {
    let env = Env::new("keep_clean_rescan");
    env.config(
        "[[rules]]\nname = \"installers\"\n\
         script = 'if path.ends_with(\".apk\") { \"removable\" } else { () }'\n",
    );
    env.put("keep.md", "x");
    env.put("junk.bin", "x");
    env.put("Downloads/one.iso", "x");
    env.put("old.apk", "x");
    env.symlink_to_nothing("dead");
    env.scan();
    env.ok(&["mark", "junk.bin", "not-needed", "--removable"]);
    env.ok(&["mark", "Downloads", "not-needed", "--removable"]);

    let out = env.ok(&["clean", "--force"]);
    assert!(out.contains("removed 4 file(s)"), "{out}");
    let after_clean = env.catalog()["files"].clone();

    env.scan();
    assert_eq!(env.catalog()["files"], after_clean);

    // Only the path the owner named is still spoken for.
    assert_eq!(env.paths_in("not-needed"), ["junk.bin"]);
    assert!(!env.entry("junk.bin").present());
}

#[test]
#[cfg(unix)]
fn a_dead_link_keeps_where_it_pointed_and_clean_shows_it() {
    let env = Env::new("keep_dead_link");
    env.symlink("Photos", std::path::Path::new("/Volumes/External/Photos"));
    env.symlink("old-conf", &env.home.join("conf/gone.toml"));
    env.scan();
    let status = env.ok(&["status"]);
    assert!(
        status.contains("a link to /Volumes/External/Photos, which is not there"),
        "{status}"
    );
    let preview = env.ok(&["clean", "--dry-run"]);
    assert!(
        preview.contains("Photos  (a link to /Volumes/External/Photos, which is not there)"),
        "{preview}"
    );
    assert!(
        preview.contains("old-conf  (a link to {root}/conf/gone.toml"),
        "{preview}"
    );
}
