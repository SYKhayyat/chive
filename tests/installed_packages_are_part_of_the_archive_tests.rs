//! A machine is its files and the software its owner installed. A scan of a
//! home directory never walks `/usr`, so what was installed is asked of the
//! package managers themselves and travels in the archive.

use crate::harness::Env;

const TOOLS: [&str; 3] = ["pm-owner", "pm-list", "pm-install"];

fn old_machine(name: &str) -> Env {
    let old = Env::with_tools(name, &TOOLS);
    old.put("notes.txt", "x");
    for pkg in ["ripgrep", "jq"] {
        old.owns(pkg, &format!("opt/{pkg}"));
        old.installed(pkg);
    }
    old
}

#[test]
fn a_scan_records_what_the_owner_installed_without_walking_where_it_lives() {
    let old = old_machine("inventory_scan");
    let out = old.scan();
    assert!(
        out.contains("Recorded 2 installed packages (pm 2)"),
        "{out}"
    );
    let catalog = old.catalog_text();
    assert!(catalog.contains("[[packages]]"), "{catalog}");
    assert!(
        catalog.contains("name = \"ripgrep\"\nkind = \"harness\"\nmanager = \"pm\""),
        "{catalog}"
    );
    assert!(old.ok(&["stats"]).contains("installed packages:"));
    let lists = old
        .calls()
        .iter()
        .filter(|c| c.starts_with("pm-list"))
        .count();
    assert_eq!(lists, 1, "asked once per scan");
}

#[test]
fn a_new_machine_installs_what_it_lacks_and_leaves_what_it_has() {
    let old = old_machine("inventory_restore_old");
    old.scan();
    let archive = old.catalog_file();

    let fresh = Env::with_tools("inventory_restore_new", &TOOLS);
    fresh.owns("ripgrep", "opt/ripgrep");
    fresh.owns("jq", "opt/jq");
    fresh.installed("jq");

    let plan = fresh.restore_exits(0, archive.to_str().unwrap(), &["--dry-run"]);
    assert!(plan.contains("pm-install ripgrep"), "{plan}");
    assert!(plan.contains("package ripgrep"), "{plan}");
    assert!(!plan.contains("pm-install jq"), "{plan}");
    assert!(plan.contains("Installed already: 1 package"), "{plan}");

    let out = fresh.restore_exits(0, archive.to_str().unwrap(), &["--yes"]);
    assert!(out.contains("installed:    package ripgrep"), "{out}");
    let installs: Vec<_> = fresh
        .calls()
        .into_iter()
        .filter(|c| c.starts_with("pm-install"))
        .collect();
    assert_eq!(installs, ["pm-install ripgrep"]);
}

#[test]
fn a_package_no_manager_here_can_install_is_refused_by_name() {
    let old = old_machine("inventory_refuse_old");
    old.scan();
    let bare = Env::new("inventory_refuse_new");
    let plan = bare.restore_exits(3, old.catalog_file().to_str().unwrap(), &["--dry-run"]);
    assert!(plan.contains("package ripgrep"), "{plan}");
    assert!(plan.contains("install-package:"), "{plan}");
}

#[test]
fn naming_files_restores_those_files_and_no_packages() {
    let old = old_machine("inventory_named_old");
    old.scan();
    old.ok(&[
        "mark",
        "notes.txt",
        "backed-up",
        "--command",
        "echo n > '{dest}'",
    ]);
    let fresh = Env::with_tools("inventory_named_new", &TOOLS);
    let out = fresh.restore_exits(
        0,
        old.catalog_file().to_str().unwrap(),
        &["--run-commands", "--yes", "notes.txt"],
    );
    assert!(!out.contains("pm-install"), "{out}");
}

#[test]
fn a_manager_that_cannot_list_its_packages_is_named_not_passed_over() {
    let env = Env::with_tools("inventory_unread", &["pm-owner", "pm-install"]);
    crate::fake_tools::write_executable(
        &env.bin,
        "pm-list",
        "#!/bin/sh\necho 'the database is locked' >&2\nexit 1\n",
    );
    env.put("notes.txt", "x");
    let out = env.scan();
    assert!(out.contains("Not accounted for (1)"), "{out}");
    assert!(out.contains("the packages pm installed"), "{out}");
    assert!(out.contains("the database is locked"), "{out}");
    assert!(env.ok(&["holes"]).contains("the packages pm installed"));
}
