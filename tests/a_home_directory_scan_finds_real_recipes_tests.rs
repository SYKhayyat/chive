//! `chive scan ~/` used to leave a home directory entirely in the hole state:
//! the only install recipe claimed paths under `/usr` or `/etc`, and a home has
//! none. This file is a home directory, scanned by the real binary.

use crate::harness::Env;

/// A home shaped like one: a cargo-installed binary, a dotfiles repository
/// with an origin, a link into it, a link to nothing, files a made-up package
/// manager owns, an ignored `node_modules`, and a document nothing explains.
fn a_home(name: &str) -> Env {
    let env = Env::with_tools(name, &["cargo", "pm-owner", "pm-install"]);
    env.put(".cargo/bin/rg", "binary");
    env.crate_bin("ripgrep", "rg");
    env.put(".cargo/bin/built-here", "binary");

    env.put("dotfiles/zshrc", "export A=1\n");
    env.put("dotfiles/emacs/init.el", "(setq a 1)\n");
    env.git_repo("dotfiles");
    env.publish("dotfiles");
    #[cfg(unix)]
    {
        env.symlink(".zshrc", &env.home.join("dotfiles/zshrc"));
        env.symlink(".old-profile", &env.home.join("gone"));
    }

    env.put("opt/tool/bin/tool", "binary");
    env.owns("tool", "opt/tool/bin/tool");
    env.put("etc/tool.conf", "k = v\n");
    env.owns("tool", "etc/tool.conf");

    env.put("node_modules/dep/index.js", "x");
    env.put("Documents/thesis.pdf", "years of work");
    env.put("Downloads/installer.tmp", "x");
    env
}

#[test]
#[cfg(unix)]
fn scanning_a_home_directory_produces_real_recipes() {
    let env = a_home("home_scan");
    let summary = env.scan();

    let rg = env.entry(".cargo/bin/rg");
    assert_eq!(rg.state(), "backed-up", "{summary}");
    assert_eq!(rg.recipe(), "install-package");
    assert_eq!(rg.arg("package"), "ripgrep");
    assert_eq!(rg.arg("kind"), "cargo");
    assert_eq!(rg.decided_by(), "chive");
    assert_eq!(rg.category(), "program");

    let nested = env.entry("dotfiles/emacs/init.el");
    assert_eq!(nested.recipe(), "checkout-repo");
    assert_eq!(nested.arg("repo"), "dotfiles");
    assert_eq!(nested.arg("file"), "emacs/init.el");
    assert!(
        nested.arg("url").starts_with("file://"),
        "{}",
        nested.arg("url")
    );

    let link = env.entry(".zshrc");
    assert_eq!(link.recipe(), "relink");
    assert_eq!(link.arg("target"), "{root}/dotfiles/zshrc");

    let tool = env.entry("opt/tool/bin/tool");
    assert_eq!(tool.recipe(), "install-package");
    assert_eq!(tool.arg("package"), "tool");
    assert_eq!(tool.arg("kind"), "harness");
    assert_eq!(tool.arg("manager"), "pm");

    let mut holes = env.paths_in("needs-backup");
    holes.sort();
    assert_eq!(
        holes,
        [
            ".cargo/bin/built-here",
            "Documents/thesis.pdf",
            "Downloads/installer.tmp",
        ],
        "only what nothing explains is a hole\n{summary}"
    );
    assert_eq!(
        env.paths_in("not-needed"),
        [".old-profile"],
        "a link to nothing is the one thing chive may call not needed by itself"
    );
    assert!(
        env.find_entry("node_modules/dep/index.js").is_none(),
        "an ignored directory is not cataloged"
    );
    assert!(summary.contains("6 backed up"), "{summary}");
    assert!(summary.contains("3 need backup"), "{summary}");
}

#[test]
#[cfg(unix)]
fn the_catalog_holds_recipe_names_and_arguments_and_never_a_command() {
    let env = a_home("home_scan_no_commands");
    env.scan();
    let text = env.catalog_text();
    for command in [
        "pm-install",
        "cargo install",
        "git clone",
        "git -C",
        "ln -s",
        "sudo",
        "apt-get",
        "brew",
    ] {
        assert!(
            !text.contains(command),
            "the catalog must not carry {command:?}:\n{text}"
        );
    }
    assert_eq!(
        text.matches(env.home.to_str().unwrap()).count(),
        1,
        "the scanned machine's layout appears once, as meta.root:\n{text}"
    );
}

#[test]
fn a_config_file_a_package_owns_is_backed_up_by_installing_the_package() {
    let env = a_home("home_scan_config");
    env.scan();
    let conf = env.entry("etc/tool.conf");
    assert_eq!(conf.state(), "backed-up");
    assert_eq!(conf.recipe(), "install-package");
    assert_eq!(conf.arg("package"), "tool");
    assert_eq!(conf.category(), "config");
}

#[test]
fn each_package_manager_is_started_a_bounded_number_of_times() {
    let env = Env::with_tools("home_scan_probe_count", &["cargo", "pm-owner"]);
    for i in 0..60 {
        env.put(&format!("Documents/note-{i}.md"), "x");
        env.put(&format!(".cargo/bin/tool-{i}"), "x");
    }
    env.put("opt/a", "x");
    env.put("opt/b", "x");
    env.scan();
    let calls = env.calls();
    let cargo = calls.iter().filter(|c| c.starts_with("cargo")).count();
    let pm = calls.iter().filter(|c| c.starts_with("pm-owner")).count();
    assert_eq!(
        cargo, 2,
        "cargo is asked twice per scan however many files there are — which files \
         it owns, and which crates were installed on purpose: {calls:?}"
    );
    assert_eq!(
        pm, 2,
        "a manager is asked only about files in its territory: {calls:?}"
    );
}

#[test]
fn a_scan_can_write_the_archive_as_it_goes() {
    let env = a_home("home_scan_to");
    let archive = env.root.join("archive.toml");
    env.ok(&[
        "scan",
        env.home.to_str().unwrap(),
        "--to",
        archive.to_str().unwrap(),
    ]);
    assert_eq!(
        std::fs::read_to_string(&archive).unwrap(),
        env.catalog_text()
    );
}

#[test]
fn an_extra_ignored_directory_is_skipped_for_that_scan() {
    let env = Env::new("home_scan_ignore");
    env.put("vendor/lib.js", "x");
    env.put("src/main.rs", "x");
    env.ok(&["scan", env.home.to_str().unwrap(), "--ignore", "vendor"]);
    assert!(env.find_entry("vendor/lib.js").is_none());
    assert!(env.find_entry("src/main.rs").is_some());
}
