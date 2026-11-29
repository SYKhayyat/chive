//! A library can be loaded from a declaration kept outside the machine — by
//! path or by git URL — and what it declares beats what chive would guess.

use crate::harness::{Env, git};

const DECLARATION: &str = r#"
[[recipe]]
name = "from-dotfiles"
about = "copied out of the dotfiles checkout"
args = ["src"]

[[recipe.variant]]
needs = ["cp"]
steps = [{ run = ["cp", "{root}/dotfiles/{src}", "{dest}"] }]

[[backup]]
path = ".zshrc"
recipe = "from-dotfiles"
args = { src = "zshrc" }

[[backup]]
path = ".config/app/settings.toml"
recipe = "from-dotfiles"
args = { src = "app-settings.toml" }
"#;

/// A home whose `.zshrc` is a live link into a dotfiles directory (so chive
/// has a guess of its own), plus a declaration file outside the home.
#[cfg(unix)]
fn a_home_and_a_declaration(name: &str) -> (Env, String) {
    let env = Env::new(name);
    env.put("dotfiles/zshrc", "export A=1\n");
    env.put("dotfiles/app-settings.toml", "k = 1\n");
    env.symlink(".zshrc", &env.home.join("dotfiles/zshrc"));
    let decl = env.root.join("declared/chive.toml");
    std::fs::create_dir_all(decl.parent().unwrap()).unwrap();
    std::fs::write(&decl, DECLARATION).unwrap();
    (env, decl.to_string_lossy().into_owned())
}

#[test]
#[cfg(unix)]
fn without_a_declaration_chive_guesses() {
    let (env, _decl) = a_home_and_a_declaration("decl_none");
    env.scan();
    assert_eq!(env.entry(".zshrc").recipe(), "relink");
    assert_eq!(env.entry(".zshrc").decided_by(), "chive");
}

#[test]
#[cfg(unix)]
fn a_declared_recipe_beats_a_guessed_one() {
    let (env, decl) = a_home_and_a_declaration("decl_by_flag");
    env.ok(&["--declare", &decl, "scan", env.home.to_str().unwrap()]);

    let zshrc = env.entry(".zshrc");
    assert_eq!(zshrc.state(), "backed-up");
    assert_eq!(zshrc.recipe(), "from-dotfiles");
    assert_eq!(zshrc.arg("src"), "zshrc");
    assert_eq!(zshrc.decided_by(), "declaration");

    let planned = env.entry(".config/app/settings.toml");
    assert_eq!(planned.recipe(), "from-dotfiles");
    assert!(
        !planned.present(),
        "a declared file that is not here yet is recorded as not here"
    );
}

#[test]
#[cfg(unix)]
fn the_owner_can_put_the_guess_first_for_one_path() {
    let (env, decl) = a_home_and_a_declaration("decl_inverted");
    env.config(&format!("[library]\ndeclarations = [{decl:?}]\n"));
    env.scan();
    assert_eq!(env.entry(".zshrc").recipe(), "from-dotfiles");

    env.ok(&["mark", ".zshrc", "guess-first"]);
    let zshrc = env.entry(".zshrc");
    assert_eq!(
        zshrc.recipe(),
        "relink",
        "for this path the guess now outranks"
    );
    assert_eq!(zshrc.decided_by(), "chive");
    env.scan();
    assert_eq!(
        env.entry(".zshrc").recipe(),
        "relink",
        "and it survives a rescan"
    );
    assert_eq!(
        env.entry(".config/app/settings.toml").recipe(),
        "from-dotfiles",
        "every other path still follows the declaration"
    );

    env.ok(&["unmark", ".zshrc"]);
    assert_eq!(env.entry(".zshrc").recipe(), "from-dotfiles");
}

#[test]
#[cfg(unix)]
fn the_owners_own_mark_still_beats_a_declaration() {
    let (env, decl) = a_home_and_a_declaration("decl_vs_mark");
    env.config(&format!("[library]\ndeclarations = [{decl:?}]\n"));
    env.scan();
    env.ok(&["mark", ".zshrc", "not-needed"]);
    env.scan();
    assert_eq!(env.entry(".zshrc").state(), "not-needed");
    assert_eq!(env.entry(".zshrc").decided_by(), "owner");
}

#[test]
#[cfg(unix)]
fn a_declared_recipe_is_resolved_where_the_declaration_is_loaded_and_refused_where_it_is_not() {
    let (env, decl) = a_home_and_a_declaration("decl_restore");
    env.config(&format!("[library]\ndeclarations = [{decl:?}]\n"));
    env.scan();
    std::fs::remove_file(env.home.join(".zshrc")).unwrap();

    let out = env.ok(&["restore", "--yes"]);
    assert_eq!(env.read(".zshrc"), "export A=1\n");
    assert_eq!(env.read(".config/app/settings.toml"), "k = 1\n");
    assert!(out.contains("running: cp "), "{out}");

    let fresh = Env::new("decl_restore_without");
    let archive = env.catalog_file();
    let plan = fresh.restore_exits(
        3,
        archive.to_str().unwrap(),
        &["--run-commands", "--dry-run"],
    );
    assert!(
        plan.contains("from-dotfiles: no recipe named `from-dotfiles` in this machine's library"),
        "{plan}"
    );

    // The same fresh machine, told where the declaration is.
    fresh.put("dotfiles/zshrc", "export A=1\n");
    fresh.put("dotfiles/app-settings.toml", "k = 1\n");
    fresh.restore_exits(
        0,
        archive.to_str().unwrap(),
        &["--run-commands", "--yes", "--declare", &decl],
    );
    assert_eq!(fresh.read(".zshrc"), "export A=1\n");
}

#[test]
#[cfg(unix)]
fn a_declaration_can_live_in_a_git_repository_and_be_named_by_url() {
    let (env, decl) = a_home_and_a_declaration("decl_by_url");
    let work = env.network().join("work");
    std::fs::create_dir_all(&work).unwrap();
    std::fs::copy(&decl, work.join("chive.toml")).unwrap();
    git(&work, &["init", "-q", "."]);
    git(&work, &["add", "-A"]);
    git(&work, &["commit", "-q", "-m", "declaration"]);
    let url = format!("file://{}", work.display());

    env.config(&format!("[library]\ndeclarations = [{url:?}]\n"));
    env.scan();
    assert_eq!(env.entry(".zshrc").recipe(), "from-dotfiles");
    assert_eq!(env.entry(".zshrc").decided_by(), "declaration");

    // The declaration changes upstream; `library fetch` brings the change in.
    std::fs::write(
        work.join("chive.toml"),
        DECLARATION.replace("src = \"zshrc\"", "src = \"zshrc.new\""),
    )
    .unwrap();
    git(&work, &["commit", "-q", "-am", "move it"]);
    env.scan();
    assert_eq!(env.entry(".zshrc").arg("src"), "zshrc", "not fetched yet");
    let out = env.ok(&["library", "fetch"]);
    assert!(out.contains("updated file://"), "{out}");
    env.scan();
    assert_eq!(
        env.entry(".zshrc").arg("src"),
        "zshrc.new",
        "one edit in the declaration changed the entry that calls it"
    );
}

#[test]
fn a_declaration_row_replaces_a_built_in_row_of_the_same_name() {
    let env = Env::new("decl_overrides_builtin");
    let decl = env.root.join("fix.toml");
    std::fs::write(
        &decl,
        r#"
[[recipe]]
name = "relink"
about = "my own way of making a link"
guess = "symlink"
args = ["target"]
[[recipe.variant]]
needs = ["ln"]
steps = [{ run = ["ln", "-sfn", "--", "{target}", "{dest}"] }]
"#,
    )
    .unwrap();
    let out = env.ok(&["--declare", decl.to_str().unwrap(), "library"]);
    assert!(out.contains("my own way of making a link"), "{out}");
    assert!(
        out.contains(&format!("relink  ({})", decl.display())),
        "{out}"
    );
    assert!(out.contains("install-package  (built in)"), "{out}");

    let plain = env.ok(&["library"]);
    assert!(plain.contains("relink  (built in)"), "{plain}");
    assert!(
        plain.contains("Loaded: the built-in library only."),
        "{plain}"
    );
}

#[test]
fn a_declaration_that_cannot_be_read_stops_the_scan_and_leaves_the_catalog_alone() {
    let env = Env::new("decl_unreadable");
    env.put("a.txt", "x");
    env.scan();
    let before = env.catalog_text();

    let missing = env.root.join("nowhere/chive.toml");
    env.config(&format!(
        "[library]\ndeclarations = [{:?}]\n",
        missing.to_str().unwrap()
    ));
    let (out, code) = env.run(&["scan", env.home.to_str().unwrap()]);
    assert!(code != 0, "{out}");
    assert!(out.contains("cannot read the declaration"), "{out}");
    assert_eq!(env.catalog_text(), before);

    let broken = env.root.join("broken.toml");
    std::fs::write(
        &broken,
        "[[backup]]\npath = \"a.txt\"\nrecipe = \"no-such-recipe\"\n",
    )
    .unwrap();
    env.config(&format!(
        "[library]\ndeclarations = [{:?}]\n",
        broken.to_str().unwrap()
    ));
    let (out, code) = env.run(&["scan", env.home.to_str().unwrap()]);
    assert!(code != 0, "{out}");
    assert!(
        out.contains("calls recipe `no-such-recipe`, which is not in the library"),
        "{out}"
    );
    assert_eq!(env.catalog_text(), before);
}

#[test]
fn the_library_command_says_what_this_machine_can_and_cannot_carry_out() {
    let env = Env::with_tools("decl_library_show", &["pm-install"]);
    env.remove_tool("git");
    let out = env.ok(&["library"]);
    assert!(out.contains("checkout-repo  (built in)"), "{out}");
    assert!(out.contains("here: cannot run"), "{out}");
    assert!(
        out.contains("not available here: variant 1 (no git)"),
        "{out}"
    );
    assert!(out.contains("here: can run via pm"), "{out}");
    assert!(out.contains("alt (no alt-install)"), "{out}");
    assert!(out.contains("harness.toml"), "{out}");
}
