//! One recipe can stand for a folder. It is the recipe of every file in the
//! folder, `{dest}` is still one file's place, and a command that comes out the
//! same for every file runs once.

use crate::harness::Env;

const FILES: [&str; 3] = ["early.el", "init.el", "lisp/a.el"];

/// A home with a folder nothing can explain, and a place outside it that
/// holds a copy of each file under the same path.
fn home_with_a_tree(name: &str) -> (Env, String) {
    let env = Env::new(name);
    let nas = env.root.join("nas");
    for f in FILES {
        env.put(&format!("conf/emacs.d/{f}"), f);
        let copy = nas.join("conf/emacs.d").join(f);
        std::fs::create_dir_all(copy.parent().unwrap()).unwrap();
        std::fs::write(copy, f).unwrap();
    }
    env.put("notes.md", "x");
    env.scan();
    (env, nas.to_string_lossy().into_owned())
}

/// Copies one file: it names `{dest}`, so it is a command per file.
fn file_by_file(nas: &str) -> String {
    format!("cp '{nas}/{{path}}' '{{dest}}'")
}

/// Copies the tree, and counts how often it was run.
fn whole_tree(nas: &str) -> String {
    format!(
        "echo ran >> '{nas}/runs' && mkdir -p '{{root}}/conf' && cp -R '{nas}/conf/emacs.d' '{{root}}/conf/'"
    )
}

fn file(f: &str) -> String {
    format!("conf/emacs.d/{f}")
}

fn archive_of(env: &Env) -> String {
    let archive = env.root.join("archive.toml");
    env.ok(&["export", "--to", archive.to_str().unwrap()]);
    archive.to_string_lossy().into_owned()
}

#[test]
fn a_recipe_given_to_a_folder_is_the_recipe_of_every_file_in_it() {
    let (env, nas) = home_with_a_tree("tree_every_file");
    let command = file_by_file(&nas);
    let said = env.ok(&["mark", "conf/emacs.d", "backed-up", "--command", &command]);
    assert!(said.contains("3 file(s)"), "{said}");

    assert_eq!(env.catalog_text().matches("[[marks]]").count(), 1);
    assert!(
        env.find_entry("conf/emacs.d").is_none(),
        "a folder is not a file"
    );
    for f in FILES {
        let e = env.entry(&file(f));
        assert_eq!(e.state(), "backed-up", "{f}");
        assert_eq!(e.decided_by(), "owner", "{f}");
        assert_eq!(e.recipe(), "run-command", "{f}");
        assert_eq!(e.arg("command"), command, "{f}");
    }
    assert_eq!(env.paths_in("needs-backup"), ["notes.md"]);

    env.put("conf/emacs.d/lisp/later.el", "x");
    env.scan();
    assert_eq!(env.entry(&file("lisp/later.el")).arg("command"), command);
}

#[test]
fn the_deepest_word_wins_inside_a_folder_that_has_a_recipe() {
    let (env, nas) = home_with_a_tree("tree_deepest");
    let command = file_by_file(&nas);
    env.ok(&["mark", "conf/emacs.d", "backed-up", "--command", &command]);
    env.ok(&["mark", &file("init.el"), "backed-up", "--command", "true"]);
    env.ok(&["mark", "conf/emacs.d/lisp", "needs-backup"]);
    env.scan();

    assert_eq!(env.entry(&file("init.el")).arg("command"), "true");
    assert_eq!(env.entry(&file("lisp/a.el")).state(), "needs-backup");
    assert_eq!(env.entry(&file("early.el")).arg("command"), command);

    env.ok(&["unmark", &file("init.el")]);
    assert_eq!(env.entry(&file("init.el")).arg("command"), command);
}

#[test]
fn a_recipe_that_names_the_file_runs_once_for_each_file() {
    let (env, nas) = home_with_a_tree("tree_per_file");
    let said = env.ok(&[
        "mark",
        "conf/emacs.d",
        "backed-up",
        "--command",
        &file_by_file(&nas),
    ]);
    assert!(said.contains("once for each file"), "{said}");

    let new = Env::new("tree_per_file_new");
    let out = new.restore_exits(0, &archive_of(&env), &["--yes", "--run-commands"]);
    assert!(
        out.contains("Will run 3 command(s) to restore 3 file(s)"),
        "{out}"
    );
    for f in FILES {
        assert_eq!(new.read(&file(f)), f);
    }
}

#[test]
fn a_recipe_that_does_not_name_the_file_runs_once_for_the_whole_folder() {
    let (env, nas) = home_with_a_tree("tree_once");
    let said = env.ok(&[
        "mark",
        "conf/emacs.d",
        "backed-up",
        "--command",
        &whole_tree(&nas),
    ]);
    assert!(said.contains("once for the whole folder"), "{said}");

    let new = Env::new("tree_once_new");
    let out = new.restore_exits(0, &archive_of(&env), &["--yes", "--run-commands"]);
    assert!(
        out.contains("Will run 1 command(s) to restore 3 file(s)"),
        "{out}"
    );
    let runs = std::fs::read_to_string(format!("{nas}/runs")).unwrap();
    assert_eq!(runs.lines().count(), 1, "{out}");
    for f in FILES {
        assert_eq!(new.read(&file(f)), f);
    }
}

#[test]
fn a_file_that_goes_missing_from_the_folder_is_still_owed() {
    let (env, nas) = home_with_a_tree("tree_missing");
    let command = file_by_file(&nas);
    env.ok(&["mark", "conf/emacs.d", "backed-up", "--command", &command]);

    std::fs::remove_file(env.home.join(file("init.el"))).unwrap();
    env.scan();
    let gone = env.entry(&file("init.el"));
    assert!(!gone.present());
    assert_eq!(gone.state(), "backed-up");
    assert_eq!(gone.decided_by(), "owner");
    assert_eq!(gone.arg("command"), command);
    env.ok(&["restore", "--yes"]);
    assert_eq!(env.read(&file("init.el")), "init.el");

    std::fs::remove_dir_all(env.home.join("conf")).unwrap();
    env.scan();
    let first = env.paths_in("backed-up");
    assert_eq!(first, FILES.map(file));
    assert!(
        env.find_entry("conf/emacs.d").is_none(),
        "a folder is not a file"
    );
    env.scan();
    assert_eq!(env.paths_in("backed-up"), first, "a rescan agrees");
    env.ok(&["restore", "--yes"]);
    for f in FILES {
        assert_eq!(env.read(&file(f)), f);
    }
}

#[test]
fn a_mark_made_before_the_folder_was_there_or_written_by_hand_says_the_same() {
    let (env, nas) = home_with_a_tree("tree_other_routes");
    let command = file_by_file(&nas);

    env.ok(&["mark", "later", "backed-up", "--command", &command]);
    assert!(!env.entry("later").present());
    env.put("later/a.txt", "x");
    env.scan();
    assert!(env.find_entry("later").is_none(), "a folder is not a file");
    assert_eq!(env.entry("later/a.txt").arg("command"), command);

    env.hand_mark(
        "conf/emacs.d",
        &format!(
            "mark = \"backed-up\"\nrecipe = \"run-command\"\n\n[marks.args]\ncommand = {command:?}"
        ),
    );
    assert!(
        env.find_entry("conf/emacs.d").is_none(),
        "a folder is not a file"
    );
    for f in FILES {
        assert_eq!(env.entry(&file(f)).arg("command"), command, "{f}");
    }
}

fn rows_for_the_folder(nas: &str) -> String {
    format!(
        r#"
[[recipe]]
name = "from-nas"
args = ["at"]

[[recipe.variant]]
needs = ["cp"]
steps = [{{ run = ["cp", "{{at}}/{{path}}", "{{dest}}"] }}]

[[backup]]
path = "conf/emacs.d"
recipe = "from-nas"
args = {{ at = "{nas}" }}

[[backup]]
path = "conf/emacs.d/init.el"
recipe = "from-nas"
args = {{ at = "/elsewhere" }}
"#
    )
}

#[test]
fn a_backup_row_may_name_a_folder() {
    let (env, nas) = home_with_a_tree("tree_declared");
    env.library("mine.toml", &rows_for_the_folder(&nas));
    env.scan();

    assert!(
        env.find_entry("conf/emacs.d").is_none(),
        "a folder is not a file"
    );
    for f in ["early.el", "lisp/a.el"] {
        let e = env.entry(&file(f));
        assert_eq!(e.decided_by(), "declaration", "{f}");
        assert_eq!(e.recipe(), "from-nas", "{f}");
        assert_eq!(e.arg("at"), nas, "{f}");
    }
    assert_eq!(
        env.entry(&file("init.el")).arg("at"),
        "/elsewhere",
        "the row for the file itself is the deeper one"
    );
    assert_eq!(env.paths_in("needs-backup"), ["notes.md"]);

    env.ok(&["mark", &file("early.el"), "needs-backup"]);
    assert_eq!(env.entry(&file("early.el")).decided_by(), "owner");

    std::fs::remove_file(env.home.join(file("lisp/a.el"))).unwrap();
    env.scan();
    let gone = env.entry(&file("lisp/a.el"));
    assert!(!gone.present());
    assert_eq!(gone.decided_by(), "declaration");
    env.ok(&["restore", "--yes"]);
    assert_eq!(env.read(&file("lisp/a.el")), "lisp/a.el");
}

#[test]
fn a_folders_row_may_call_the_owners_own_command() {
    let (env, nas) = home_with_a_tree("tree_declared_command");
    env.library(
        "mine.toml",
        &format!(
            "[[backup]]\npath = \"conf/emacs.d\"\nrecipe = \"run-command\"\nargs = {{ command = \"{}\" }}\n",
            file_by_file(&nas)
        ),
    );
    env.scan();
    std::fs::remove_file(env.home.join(file("early.el"))).unwrap();
    env.scan();
    env.ok(&["restore", "--yes"]);
    assert_eq!(env.read(&file("early.el")), "early.el");
}

#[test]
#[cfg(unix)]
fn guess_first_on_a_folder_puts_the_guess_first_for_every_file_in_it() {
    let (env, nas) = home_with_a_tree("tree_guess_first");
    env.symlink("conf/emacs.d/link.el", &env.home.join("notes.md"));
    env.library("mine.toml", &rows_for_the_folder(&nas));
    env.scan();
    assert_eq!(env.entry(&file("link.el")).recipe(), "from-nas");

    let said = env.ok(&["mark", "conf/emacs.d", "guess-first"]);
    assert!(said.contains("4 file(s)"), "{said}");
    assert_eq!(env.entry(&file("link.el")).recipe(), "relink");
    assert_eq!(env.entry(&file("link.el")).decided_by(), "chive");
    assert_eq!(
        env.entry(&file("early.el")).recipe(),
        "from-nas",
        "nothing guesses this one, so the row still backs it up"
    );
}

#[test]
fn forgetting_what_is_missing_leaves_the_mark_to_plan_the_path_and_a_rescan_agrees() {
    let (env, nas) = home_with_a_tree("tree_forgotten");
    env.ok(&[
        "mark",
        "conf/emacs.d",
        "backed-up",
        "--command",
        &whole_tree(&nas),
    ]);
    std::fs::remove_dir_all(env.home.join("conf")).unwrap();
    env.scan();
    assert_eq!(env.paths_in("backed-up"), FILES.map(file));

    env.ok(&["scan", env.home.to_str().unwrap(), "--forget-missing"]);
    let forgotten = env.paths_in("backed-up");
    assert_eq!(forgotten, ["conf/emacs.d"]);
    assert!(!env.entry("conf/emacs.d").present());
    env.scan();
    assert_eq!(env.paths_in("backed-up"), forgotten, "a rescan agrees");
}

#[test]
fn a_file_that_takes_a_folders_place_is_one_file_and_owes_nothing_below_it() {
    let (env, nas) = home_with_a_tree("tree_replaced");
    let command = file_by_file(&nas);
    env.ok(&["mark", "conf/emacs.d", "backed-up", "--command", &command]);
    std::fs::remove_dir_all(env.home.join("conf/emacs.d")).unwrap();
    env.put("conf/emacs.d", "now a file");
    env.scan();
    assert_eq!(env.paths_in("backed-up"), ["conf/emacs.d"]);
    assert!(env.entry("conf/emacs.d").present());
}

#[test]
fn importing_shows_a_folders_command_once() {
    let (env, nas) = home_with_a_tree("tree_import");
    let command = file_by_file(&nas);
    env.ok(&["mark", "conf/emacs.d", "backed-up", "--command", &command]);

    let new = Env::new("tree_import_new");
    let out = new.ok(&["import", "--from", &archive_of(&env), "--yes"]);
    assert!(out.contains("carries 1 shell command of its own"), "{out}");
    assert!(out.contains("conf/emacs.d/early.el and 2 more"), "{out}");
    assert_eq!(out.matches(&command).count(), 1, "{out}");
}
