//! `status` keeps one row for every file. Neighbouring files one mark of the
//! owner's decided are one group, and what stands under their rows is said
//! once. Rows that only read alike are not a group.

use crate::harness::Env;

const FILES: [&str; 3] = ["early.el", "init.el", "lisp/a.el"];

fn home_with_a_tree(name: &str) -> Env {
    let env = Env::new(name);
    for f in FILES {
        env.put(&format!("conf/emacs.d/{f}"), f);
    }
    env.put("notes.md", "x");
    env.scan();
    env
}

fn copy_from(place: &str) -> String {
    format!("cp '{place}/{{path}}' '{{dest}}'")
}

fn lines(status: &str) -> Vec<&str> {
    status.lines().collect()
}

#[test]
fn files_one_recipe_backs_up_are_one_group_and_the_recipe_is_said_once() {
    let env = home_with_a_tree("group_one_recipe");
    env.ok(&[
        "mark",
        "conf/emacs.d",
        "backed-up",
        "--command",
        &copy_from("/nas"),
    ]);

    let status = env.ok(&["status", "--backed-up"]);
    let said = lines(&status);
    assert_eq!(
        said[..4],
        [
            "backed-up    owner       code     conf/emacs.d/early.el",
            "backed-up    owner       code     conf/emacs.d/init.el",
            "backed-up    owner       code     conf/emacs.d/lisp/a.el",
            "    the 3 files above:",
        ],
        "{status}"
    );
    assert!(said[4].starts_with("    "), "{status}");
    assert!(
        said[4].contains("command=cp '/nas/{path}' '{dest}'"),
        "{status}"
    );
    assert_eq!(said.len(), 5, "{status}");
}

#[test]
fn a_group_ends_where_what_is_said_changes() {
    let env = home_with_a_tree("group_ends");
    env.ok(&[
        "mark",
        "conf/emacs.d",
        "backed-up",
        "--command",
        &copy_from("/nas"),
    ]);
    env.ok(&[
        "mark",
        "conf/emacs.d/lisp/a.el",
        "backed-up",
        "--command",
        &copy_from("/elsewhere"),
    ]);

    let status = env.ok(&["status", "--backed-up"]);
    let said = lines(&status);
    assert_eq!(said.len(), 6, "{status}");
    assert!(said[0].ends_with("conf/emacs.d/early.el"), "{status}");
    assert!(said[1].ends_with("conf/emacs.d/init.el"), "{status}");
    assert_eq!(said[2], "    the 2 files above:", "{status}");
    assert!(said[3].contains("/nas/"), "{status}");
    assert!(said[4].ends_with("conf/emacs.d/lisp/a.el"), "{status}");
    assert!(said[5].contains("/elsewhere/"), "{status}");
}

#[test]
fn a_file_that_is_not_here_is_not_grouped_with_those_that_are() {
    let env = home_with_a_tree("group_missing");
    env.ok(&[
        "mark",
        "conf/emacs.d",
        "backed-up",
        "--command",
        &copy_from("/nas"),
    ]);
    std::fs::remove_file(env.home.join("conf/emacs.d/init.el")).unwrap();
    env.scan();

    let status = env.ok(&["status", "--backed-up"]);
    assert!(!status.contains("above"), "{status}");
    assert_eq!(status.matches("command=cp").count(), 3, "{status}");
    let said = lines(&status);
    let missing = said
        .iter()
        .position(|l| l.ends_with("conf/emacs.d/init.el"))
        .unwrap();
    assert_eq!(said[missing + 2], "    not on this machine", "{status}");
    assert_eq!(status.matches("not on this machine").count(), 1, "{status}");
}

#[test]
fn files_clean_may_remove_are_one_group() {
    let env = Env::new("group_removable");
    env.put("Downloads/a.bin", "a");
    env.put("Downloads/b.bin", "b");
    env.put("Downloads/keep/c.bin", "c");
    env.scan();
    env.ok(&["mark", "Downloads", "not-needed", "--removable"]);
    env.ok(&["mark", "Downloads/keep", "not-needed"]);

    let status = env.ok(&["status", "--not-needed"]);
    assert_eq!(
        lines(&status),
        [
            "not-needed   owner       data     Downloads/a.bin",
            "not-needed   owner       data     Downloads/b.bin",
            "    the 2 files above:",
            "    `chive clean` may remove them",
            "not-needed   owner       data     Downloads/keep/c.bin",
        ],
        "{status}"
    );
}

#[test]
fn a_file_alone_in_what_is_said_of_it_reads_as_it_did() {
    let env = home_with_a_tree("group_alone");
    env.ok(&[
        "mark",
        "conf/emacs.d/init.el",
        "backed-up",
        "--command",
        &copy_from("/nas"),
    ]);

    let status = env.ok(&["status"]);
    let said = lines(&status);
    assert_eq!(said.len(), 5, "{status}");
    assert!(!status.contains("above"), "{status}");
    assert_eq!(
        said[0],
        "needs-backup chive       code     conf/emacs.d/early.el"
    );
    assert_eq!(
        said[1],
        "backed-up    owner       code     conf/emacs.d/init.el"
    );
    assert!(said[2].contains("command=cp"), "{status}");
    assert_eq!(
        said[3],
        "needs-backup chive       code     conf/emacs.d/lisp/a.el"
    );
    assert_eq!(said[4], "needs-backup chive       document notes.md");
}

#[test]
fn two_files_told_the_same_thing_one_at_a_time_are_not_a_group() {
    let env = home_with_a_tree("group_two_marks");
    for f in ["early.el", "init.el"] {
        env.ok(&[
            "mark",
            &format!("conf/emacs.d/{f}"),
            "backed-up",
            "--command",
            "restore-emacs-conf",
        ]);
    }

    let status = env.ok(&["status", "--backed-up"]);
    assert_eq!(
        lines(&status),
        [
            "backed-up    owner       code     conf/emacs.d/early.el",
            "    run-command command=restore-emacs-conf",
            "backed-up    owner       code     conf/emacs.d/init.el",
            "    run-command command=restore-emacs-conf",
        ],
        "{status}"
    );
}

#[test]
fn two_folders_told_the_same_thing_are_two_groups() {
    let env = Env::new("group_two_folders");
    for f in ["one/a.bin", "one/b.bin", "two/c.bin", "two/d.bin"] {
        env.put(&format!("old/{f}"), f);
    }
    env.scan();
    env.ok(&["mark", "old/one", "not-needed", "--removable"]);
    env.ok(&["mark", "old/two", "not-needed", "--removable"]);

    let status = env.ok(&["status", "--not-needed"]);
    assert_eq!(
        lines(&status),
        [
            "not-needed   owner       data     old/one/a.bin",
            "not-needed   owner       data     old/one/b.bin",
            "    the 2 files above:",
            "    `chive clean` may remove them",
            "not-needed   owner       data     old/two/c.bin",
            "not-needed   owner       data     old/two/d.bin",
            "    the 2 files above:",
            "    `chive clean` may remove them",
        ],
        "{status}"
    );
}

#[test]
#[cfg(unix)]
fn two_files_chive_decided_alike_are_not_a_group() {
    let env = Env::new("group_chive_alike");
    let gone = std::path::Path::new("/Volumes/External/Photos");
    env.symlink("links/a", gone);
    env.symlink("links/b", gone);
    env.scan();

    let status = env.ok(&["status", "--not-needed"]);
    assert!(!status.contains("above"), "{status}");
    assert_eq!(
        status
            .matches("    a link to /Volumes/External/Photos, which is not there")
            .count(),
        2,
        "{status}"
    );
}

/// The conditions `docs/spec/decisions.md` (D44) gives for two rows being one
/// group, in the order it gives them.
fn what_the_register_says_makes_a_group() -> Vec<String> {
    let register = include_str!("../docs/spec/decisions.md")
        .split_whitespace()
        .collect::<Vec<_>>()
        .join(" ");
    let opening = "Two rows of `status` are one group when all of these hold:";
    let (_, rest) = register
        .split_once(opening)
        .unwrap_or_else(|| panic!("decisions.md (D44) has no sentence opening {opening:?}"));
    let (conditions, _) = rest
        .split_once('.')
        .expect("the sentence in decisions.md (D44) ends");
    conditions
        .split(';')
        .map(|c| c.trim().to_string())
        .collect()
}

fn a_pair(name: &str, files: &[&str]) -> Env {
    let env = Env::new(name);
    for f in files {
        env.put(&format!("pair/{f}"), f);
    }
    env.scan();
    env
}

fn say(env: &Env, path: &str, command: &str) {
    env.ok(&["mark", path, "backed-up", "--command", command]);
}

fn two_marks_that_say_the_same() -> String {
    let env = a_pair("rule_two_marks", &["a.txt", "b.txt"]);
    say(&env, "pair/a.txt", "fetch-the-pair");
    say(&env, "pair/b.txt", "fetch-the-pair");
    env.ok(&["status"])
}

fn one_mark_with_another_files_row_between() -> String {
    let env = a_pair("rule_between", &["a.txt", "b.txt", "c.txt"]);
    say(&env, "pair", "fetch-the-pair");
    say(&env, "pair/b.txt", "fetch-b-alone");
    env.ok(&["status"])
}

fn one_mark_and_one_file_gone() -> String {
    let env = a_pair("rule_gone", &["a.txt", "b.txt"]);
    say(&env, "pair", "fetch-the-pair");
    std::fs::remove_file(env.home.join("pair/b.txt")).unwrap();
    env.scan();
    let gone = env.entry("pair/b.txt");
    assert_eq!(
        (gone.decided_by().as_str(), gone.present()),
        ("owner", false),
        "the folder's mark still decides the file that is gone"
    );
    env.ok(&["status"])
}

type StatusOfAHome = fn() -> String;

/// Each condition the register gives, with a home in which it alone fails.
const WITHOUT: [(&str, StatusOfAHome); 3] = [
    (
        "one mark of the owner's decided both files",
        two_marks_that_say_the_same,
    ),
    (
        "the rows stand next to one another",
        one_mark_with_another_files_row_between,
    ),
    (
        "the same lines stand under both",
        one_mark_and_one_file_gone,
    ),
];

#[test]
fn two_rows_are_one_group_exactly_when_the_register_says() {
    assert_eq!(
        what_the_register_says_makes_a_group(),
        WITHOUT.map(|(condition, _)| condition),
        "decisions.md (D44) and this test must name the same conditions: \
         each one needs a home here in which it alone fails"
    );

    let env = a_pair("rule_all_hold", &["a.txt", "b.txt"]);
    say(&env, "pair", "fetch-the-pair");
    let status = env.ok(&["status"]);
    assert_eq!(
        lines(&status),
        [
            "backed-up    owner       document pair/a.txt",
            "backed-up    owner       document pair/b.txt",
            "    the 2 files above:",
            "    run-command command=fetch-the-pair",
        ],
        "every condition holds, so the two rows are one group"
    );

    for (condition, home) in WITHOUT {
        let status = home();
        assert_eq!(
            status.matches("command=fetch-the-pair").count(),
            2,
            "without {condition:?} each row keeps its own lines:\n{status}"
        );
        assert!(
            !status.contains("files above:"),
            "without {condition:?} the rows are not a group:\n{status}"
        );
    }
}
