//! A hole is a file that needs backing up and that nothing knows how to. The
//! work list says, for each one, which recipes were considered and why each
//! declined — a hole, not a shrug.

use crate::harness::Env;

fn a_home_with_holes(name: &str) -> Env {
    let env = Env::with_tools(name, &["pm-owner"]);
    env.put("Documents/thesis.pdf", &"x".repeat(4096));
    env.put("opt/unowned/data.bin", &"x".repeat(1024));
    env.put("repo/tracked.txt", "x");
    env.git_repo("repo");
    env.publish("repo");
    env.put("repo/scratch.txt", "xx");
    env.scan();
    env
}

#[test]
fn every_hole_records_why_each_recipe_declined_it() {
    let env = a_home_with_holes("holes_recorded");

    let thesis = env.entry("Documents/thesis.pdf");
    assert_eq!(thesis.state(), "needs-backup");
    assert_eq!(
        thesis.declined("install-package"),
        "no package manager keeps files in a place like this"
    );
    assert_eq!(
        thesis.declined("checkout-repo"),
        "not inside a git work tree"
    );
    assert_eq!(thesis.declined("relink"), "not a symbolic link");

    let unowned = env.entry("opt/unowned/data.bin");
    assert_eq!(
        unowned.declined("install-package"),
        "no package owns it (asked pm)"
    );

    let scratch = env.entry("repo/scratch.txt");
    assert_eq!(
        scratch.declined("checkout-repo"),
        "inside a git work tree, but untracked: git has not been told about it"
    );

    let tracked = env.entry("repo/tracked.txt");
    assert_eq!(tracked.state(), "backed-up");
    assert_eq!(
        tracked.declined("install-package"),
        "",
        "a file something claimed carries no list of who declined"
    );
}

#[test]
fn the_work_list_names_the_recipes_and_their_reasons_largest_hole_first() {
    let env = a_home_with_holes("holes_listed");
    let out = env.ok(&["holes"]);

    assert!(
        out.starts_with("3 holes (5.0 KB) — these need backing up, and nothing knows how yet"),
        "{out}"
    );
    assert!(
        out.contains("Recipes considered, and why each declined:"),
        "{out}"
    );
    for line in [
        "install-package        2  no package manager keeps files in a place like this",
        "1  no package owns it (asked pm)",
        "checkout-repo          2  not inside a git work tree",
        "relink                 3  not a symbolic link",
    ] {
        assert!(out.contains(line), "missing {line:?} in:\n{out}");
    }

    let at = |needle: &str| {
        out.find(needle)
            .unwrap_or_else(|| panic!("{needle}:\n{out}"))
    };
    assert!(at("Documents/thesis.pdf") < at("opt/unowned/data.bin"));
    assert!(at("opt/unowned/data.bin") < at("  repo/scratch.txt"));
    assert!(
        out.contains("             checkout-repo: inside a git work tree, but untracked"),
        "{out}"
    );
    assert!(
        out.contains("chive mark <path> backed-up --recipe"),
        "{out}"
    );
    assert!(
        !out.contains("repo/tracked.txt"),
        "a backed-up file is not a hole:\n{out}"
    );
}

#[test]
fn a_hole_the_owner_or_a_rule_made_says_so_instead_of_listing_recipes() {
    let env = Env::new("holes_owner_and_rule");
    env.config(
        "[[rules]]\nname = \"raw photos\"\nscript = 'if extension == \"nef\" { \"needs-backup\" } else { () }'\n",
    );
    env.put("photo.nef", "x");
    env.put("repo/tracked.txt", "x");
    env.git_repo("repo");
    env.publish("repo");
    env.scan();
    env.ok(&["mark", "repo/tracked.txt", "needs-backup"]);

    let out = env.ok(&["holes"]);
    assert!(out.contains("you marked it needs-backup"), "{out}");
    assert!(
        out.contains("one of your rules decided before any recipe was asked"),
        "{out}"
    );
}

#[test]
fn the_limit_cuts_the_list_and_says_how_many_are_left() {
    let env = Env::new("holes_limit");
    for i in 0..7 {
        env.put(&format!("f{i}"), &"x".repeat(i + 1));
    }
    env.scan();
    let out = env.ok(&["holes", "--limit", "2"]);
    assert!(out.contains("  f6\n"), "{out}");
    assert!(out.contains("  f5\n"), "{out}");
    assert!(!out.contains("  f4\n"), "{out}");
    assert!(out.contains("... and 5 more"), "{out}");
    assert!(
        out.contains("relink                 7  not a symbolic link"),
        "the tally still covers every hole:\n{out}"
    );
}

#[test]
fn a_machine_with_no_holes_says_so() {
    let env = Env::new("holes_none");
    env.put("repo/a", "x");
    env.git_repo("repo");
    env.publish("repo");
    env.scan();
    let out = env.ok(&["holes"]);
    assert!(out.starts_with("0 holes (0 B)"), "{out}");
    assert!(!out.contains("Recipes considered"), "{out}");
}

#[test]
fn one_hole_is_counted_in_the_singular() {
    let env = Env::new("holes_one");
    env.put("loose", "xy");
    env.scan();
    let out = env.ok(&["holes"]);
    assert!(
        out.starts_with("1 hole (2 B) — this needs backing up, and nothing knows how yet"),
        "{out}"
    );
}

#[test]
fn stats_lead_with_the_holes() {
    let env = a_home_with_holes("holes_stats");
    let out = env.ok(&["stats"]);
    let lines: Vec<&str> = out.lines().collect();
    assert_eq!(lines[0], "Catalog: 4 files");
    assert!(lines[1].contains("need backup (holes):"), "{out}");
    assert!(lines[1].contains("3 ( 75.0%)"), "{out}");
    assert!(lines[2].contains("backed up:"), "{out}");
    assert!(out.contains("checkout-repo"), "{out}");
    assert!(out.contains("not needed:"), "{out}");
}

#[test]
#[cfg(unix)]
fn stats_adds_the_lines_the_spec_says_it_may_and_no_others() {
    use std::os::unix::fs::PermissionsExt;
    let after_the_counts = |stats: &str| -> Vec<String> {
        stats
            .lines()
            .skip_while(|l| !l.contains("`chive clean` may remove"))
            .skip(1)
            .map(str::to_string)
            .collect()
    };

    let plain = Env::new("holes_stats_nothing_more");
    plain.put("notes.txt", "x");
    plain.scan();
    let nothing_more = after_the_counts(&plain.ok(&["stats"]));
    assert!(nothing_more.is_empty(), "{nothing_more:?}");

    let env = Env::with_tools("holes_stats_more", &["pm-owner", "pm-list"]);
    env.installed("ripgrep");
    let notes = env.put("notes.txt", "x");
    let link = env.symlink("link", &notes);
    env.put("locked/secret.txt", "x");
    let locked = env.home.join("locked");
    std::fs::set_permissions(&locked, std::fs::Permissions::from_mode(0o000)).unwrap();
    env.scan();
    std::fs::remove_file(link).unwrap();
    env.scan();
    let stats = env.ok(&["stats"]);
    std::fs::set_permissions(&locked, std::fs::Permissions::from_mode(0o755)).unwrap();

    let more = after_the_counts(&stats);
    let about = [
        "backed up but not here:",
        "installed packages:",
        "not accounted for:",
    ];
    assert_eq!(more.len(), about.len(), "{stats}");
    for (line, about) in more.iter().zip(about) {
        assert!(line.contains(about), "{stats}");
    }

    let spec = include_str!("../docs/spec/target-state.md");
    let promised = spec
        .lines()
        .find(|l| l.contains("more lines appear when they apply"))
        .and_then(|l| l.split_whitespace().next())
        .and_then(|word| {
            ["No", "One", "Two", "Three", "Four", "Five"]
                .iter()
                .position(|n| *n == word)
        });
    assert_eq!(promised, Some(more.len()), "target-state.md, `chive stats`");
}

#[test]
fn status_lists_by_state_with_the_recipe_under_each_backed_up_file() {
    let env = a_home_with_holes("holes_status");
    env.ok(&["mark", "opt/unowned/data.bin", "not-needed"]);

    let all = env.ok(&["status"]);
    assert!(
        all.contains(
            "backed-up    chive       document repo/tracked.txt\n    checkout-repo branch="
        ),
        "{all}"
    );
    assert!(
        all.contains("needs-backup chive       document Documents/thesis.pdf"),
        "{all}"
    );
    assert!(
        all.contains("not-needed   owner       data     opt/unowned/data.bin"),
        "{all}"
    );

    let only = |flag: &str| -> Vec<String> {
        env.ok(&["status", flag])
            .lines()
            .filter(|l| !l.starts_with(' '))
            .map(|l| l.split_whitespace().next().unwrap().to_string())
            .collect()
    };
    assert_eq!(only("--backed-up"), ["backed-up"]);
    assert_eq!(only("--needs-backup"), ["needs-backup", "needs-backup"]);
    assert_eq!(only("--not-needed"), ["not-needed"]);
    env.exits(2, &["status", "--backed-up", "--not-needed"]);
}
