//! A catalog made on one machine is restored on another that has a different
//! package manager, or none. The command is chosen there, at restore time, and
//! a recipe that cannot be resolved there is refused before anything runs.

use crate::harness::Env;

/// Machine A: has `pm`, which owns two files of package `tool`, and one file
/// the owner backs up with their own command.
fn machine_a(name: &str) -> (Env, String) {
    let a = Env::with_tools(name, &["pm-owner", "pm-install"]);
    a.put("opt/tool/bin/tool", "binary");
    a.put("opt/tool/share/doc", "doc");
    a.owns("tool", "opt/tool/bin/tool");
    a.owns("tool", "opt/tool/share/doc");
    a.put("notes/todo.txt", "x");
    a.scan();
    a.ok(&[
        "mark",
        "notes/todo.txt",
        "backed-up",
        "--command",
        "echo rebuilt > '{dest}'",
    ]);
    let archive = a.root.join("archive.toml");
    a.ok(&["export", "--to", archive.to_str().unwrap()]);
    (a, archive.to_string_lossy().into_owned())
}

fn machine_like_a_without(name: &str, tools: &[&str]) -> Env {
    let b = Env::with_tools(name, tools);
    // What the made-up packages hold is a fact about the packages, not about
    // the machine: the same on every one.
    b.owns("tool", "opt/tool/bin/tool");
    b.owns("tool", "opt/tool/share/doc");
    b
}

#[test]
fn the_same_archive_runs_a_different_manager_on_a_different_machine() {
    let (a, archive) = machine_a("resolve_a");
    assert!(
        !a.catalog_text().contains("pm-install"),
        "the archive names the package, never machine A's command"
    );

    let b = machine_like_a_without("resolve_b", &["alt-install"]);
    let out = b.restore_exits(0, &archive, &["--run-commands", "--yes"]);

    assert_eq!(
        b.calls(),
        ["alt-install tool"],
        "machine B has no pm, so its own manager was used — once for both files\n{out}"
    );
    assert_eq!(
        b.read("opt/tool/bin/tool").trim(),
        "installed by alt-install"
    );
    assert_eq!(
        b.read("opt/tool/share/doc").trim(),
        "installed by alt-install"
    );
    assert_eq!(b.read("notes/todo.txt").trim(), "rebuilt");
    assert!(out.contains("restored:     opt/tool/bin/tool"), "{out}");
}

#[test]
fn the_manager_that_found_the_package_is_preferred_where_it_exists() {
    let (_a, archive) = machine_a("resolve_prefer_a");
    let b = machine_like_a_without("resolve_prefer_b", &["alt-install", "pm-install"]);
    b.restore_exits(0, &archive, &["--run-commands", "--yes"]);
    assert_eq!(b.calls(), ["pm-install tool"]);
}

#[test]
fn a_machine_that_cannot_resolve_a_recipe_is_told_in_the_plan_before_anything_runs() {
    let (_a, archive) = machine_a("resolve_none_a");
    let c = machine_like_a_without("resolve_none_c", &[]);

    let plan = c.restore_exits(3, &archive, &["--run-commands", "--dry-run"]);
    assert!(plan.contains("Refused"), "{plan}");
    for path in ["opt/tool/bin/tool", "opt/tool/share/doc"] {
        assert!(plan.contains(path), "the refusal names {path}:\n{plan}");
    }
    assert!(
        plan.contains(
            "install-package: needs pm-install, or alt-install, which are not on this machine"
        ),
        "{plan}"
    );
    assert!(c.calls().is_empty(), "a plan runs nothing");
    assert!(!c.has("notes/todo.txt"), "a plan changes nothing");
}

#[test]
fn applying_refuses_the_unresolvable_by_name_and_still_restores_the_rest() {
    let (_a, archive) = machine_a("resolve_partial_a");
    let c = machine_like_a_without("resolve_partial_c", &[]);

    let out = c.restore_exits(3, &archive, &["--run-commands", "--yes"]);
    assert!(
        c.calls().is_empty(),
        "nothing was attempted for the entries that cannot be resolved here"
    );
    assert!(!c.has("opt/tool/bin/tool"));
    assert!(out.contains("refused:      opt/tool/bin/tool"), "{out}");
    assert!(out.contains("refused:      opt/tool/share/doc"), "{out}");
    assert_eq!(c.read("notes/todo.txt").trim(), "rebuilt");
    assert!(out.contains("restored:     notes/todo.txt"), "{out}");
}

#[test]
fn a_built_in_manager_is_resolved_the_same_way() {
    let a = Env::with_tools("resolve_cargo_a", &["cargo"]);
    a.put(".cargo/bin/rg", "binary");
    a.crate_bin("ripgrep", "rg");
    a.scan();
    let archive = a.catalog_file();

    let with_cargo = Env::with_tools("resolve_cargo_b", &["cargo"]);
    with_cargo.crate_bin("ripgrep", "rg");
    with_cargo.restore_exits(0, archive.to_str().unwrap(), &["--run-commands", "--yes"]);
    assert_eq!(with_cargo.read(".cargo/bin/rg").trim(), "built by cargo");
    assert!(
        with_cargo
            .calls()
            .contains(&"cargo install ripgrep".to_string()),
        "{:?}",
        with_cargo.calls()
    );

    let without = Env::new("resolve_cargo_c");
    let plan = without.restore_exits(
        3,
        archive.to_str().unwrap(),
        &["--run-commands", "--dry-run"],
    );
    assert!(
        plan.contains("install-package: needs cargo, which is not on this machine"),
        "{plan}"
    );
}

#[test]
fn a_recipe_this_machines_library_does_not_have_is_refused_by_name() {
    let a = Env::new("resolve_unknown_a");
    a.library(
        "mine.toml",
        r#"
[[recipe]]
name = "from-vault"
args = ["key"]
[[recipe.variant]]
needs = ["sh"]
steps = [{ run = ["sh", "-c", "echo {key} > \"$0\"", "{dest}"] }]
"#,
    );
    a.put("secret.txt", "x");
    a.scan();
    a.ok(&[
        "mark",
        "secret.txt",
        "backed-up",
        "--recipe",
        "from-vault",
        "--arg",
        "key=abc",
    ]);
    let archive = a.catalog_file();

    let b = Env::new("resolve_unknown_b");
    let plan = b.restore_exits(
        3,
        archive.to_str().unwrap(),
        &["--run-commands", "--dry-run"],
    );
    assert!(
        plan.contains("from-vault: no recipe named `from-vault` in this machine's library"),
        "{plan}"
    );

    // The same archive, on a machine whose library has the recipe.
    std::fs::remove_file(a.home.join("secret.txt")).unwrap();
    a.ok(&["restore", "--yes"]);
    assert_eq!(a.read("secret.txt").trim(), "abc");
}
