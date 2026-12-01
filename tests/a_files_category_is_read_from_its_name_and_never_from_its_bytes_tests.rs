//! What a file is, chive reads from its name. It never opens a file to ask,
//! so a path has one category on every machine, whether or not the file is
//! there. Where the name says nothing, the recipe that backs the file up may
//! say, whoever chose the recipe.
//!
//! Every file here whose bytes matter carries the real signature of some
//! other kind of file, so reading what is in a file, in place of its name or
//! where its name is silent, fails these tests.

use crate::harness::Env;

const PNG: &[u8] = b"\x89PNG\r\n\x1a\n\0\0\0\rIHDR";
const JPEG: &[u8] = b"\xff\xd8\xff\xe0\0\x10JFIF\0";
const PDF: &[u8] = b"%PDF-1.7\n%\xe2\xe3\xcf\xd3\n";
const ZIP: &[u8] = b"PK\x03\x04\x14\0\0\0\x08\0";
const ELF: &[u8] = b"\x7fELF\x02\x01\x01\0\0\0\0\0\0\0\0\0";
const SCRIPT: &[u8] = b"#!/bin/sh\nexit 0\n";

const NO_CATEGORY: &str = "";

fn put(env: &Env, rel: &str, bytes: &[u8]) -> std::path::PathBuf {
    let path = env.put(rel, "");
    std::fs::write(&path, bytes).unwrap();
    path
}

fn install_package(pkg: &str) -> Vec<String> {
    [
        "backed-up",
        "--recipe",
        "install-package",
        "--arg",
        &format!("package={pkg}"),
        "--arg",
        "kind=harness",
    ]
    .map(String::from)
    .to_vec()
}

fn mark(env: &Env, path: &str, rest: &[String]) -> String {
    let mut args = vec!["mark", path];
    args.extend(rest.iter().map(String::as_str));
    env.ok(&args)
}

fn assert_categories(env: &Env, expected: &[(&str, &str)]) {
    for (path, category) in expected {
        assert_eq!(
            env.entry(path).category(),
            *category,
            "the category of {path}, in:\n{}",
            env.catalog_text()
        );
    }
}

#[test]
fn what_is_in_a_file_does_not_change_what_its_name_says() {
    let env = Env::new("category_bytes_against_name");
    let files: &[(&str, &[u8], &str)] = &[
        ("Pictures/scan.png", PDF, "image"),
        ("Documents/letter.pdf", PNG, "document"),
        ("Music/song.mp3", ZIP, "audio"),
        ("src/build.sh", ELF, "code"),
        ("backups/home.tar.gz", SCRIPT, "archive"),
        ("tables/empty.csv", b"", "data"),
    ];
    for (path, bytes, _) in files {
        put(&env, path, bytes);
    }
    env.scan();
    for (path, _, category) in files {
        assert_categories(&env, &[(path, category)]);
    }
}

#[test]
fn a_name_that_says_nothing_leaves_a_file_without_a_category_whatever_is_in_it() {
    let env = Env::new("category_silent_name");
    let files: &[(&str, &[u8])] = &[
        ("README", PNG),
        ("bin/run", SCRIPT),
        ("bin/tool", ELF),
        (".face", JPEG),
        ("notes.xyzzy", PDF),
    ];
    for (path, bytes) in files {
        put(&env, path, bytes);
    }
    env.scan();
    for (path, _) in files {
        assert_categories(&env, &[(path, NO_CATEGORY)]);
    }
    let status = env.ok(&["status"]);
    let row = status
        .lines()
        .find(|line| line.ends_with(" README"))
        .unwrap_or_else(|| panic!("no row for README in:\n{status}"));
    assert_eq!(
        row.split_whitespace().collect::<Vec<_>>(),
        ["needs-backup", "chive", "-", "README"]
    );
}

/// A name says what a file is by its extension and by nothing else: a name
/// that is itself a word from the table has no extension, and neither has a
/// name whose only dot is the one it begins with.
#[test]
fn a_name_speaks_only_through_an_extension() {
    let env = Env::new("category_extension_only");
    let expected = [
        ("bin/sh", NO_CATEGORY),
        ("bin/go", NO_CATEGORY),
        ("bin/tar", NO_CATEGORY),
        ("raw", NO_CATEGORY),
        (".env", NO_CATEGORY),
        (".bashrc", NO_CATEGORY),
        ("prod.env", "config"),
        (".tmux.conf", "config"),
        (".eslintrc.json", "config"),
        (".emacs.el", "code"),
        ("proj/.gitlab-ci.yml", "config"),
        (".backup.tar.zst", "archive"),
    ];
    for (path, _) in expected {
        env.put(path, "x");
    }
    env.scan();
    assert_categories(&env, &expected);
}

#[test]
#[cfg(unix)]
fn a_file_that_cannot_be_opened_has_the_category_its_name_gives() {
    use std::os::unix::fs::PermissionsExt;

    let env = Env::new("category_unreadable");
    let locked = put(&env, "Pictures/locked.png", PDF);
    std::fs::set_permissions(&locked, std::fs::Permissions::from_mode(0o000)).unwrap();
    env.scan();
    assert_categories(&env, &[("Pictures/locked.png", "image")]);
}

#[test]
fn a_file_that_is_not_on_this_machine_has_the_category_its_name_gives() {
    let env = Env::new("category_absent");
    env.put("here.txt", "x");
    env.scan();
    let command = ["backed-up", "--command", "true"].map(String::from);
    mark(&env, "Pictures/elsewhere.nef", &command);
    mark(&env, "bin/elsewhere", &command);
    let expected = [
        ("Pictures/elsewhere.nef", "image"),
        ("bin/elsewhere", NO_CATEGORY),
    ];
    assert_categories(&env, &expected);
    assert!(!env.entry("Pictures/elsewhere.nef").present());
    env.scan();
    assert_categories(&env, &expected);
}

const DECLARATION: &str = r#"
[[backup]]
path = "opt/declared/bin/declared"
recipe = "install-package"
args = { package = "declared", kind = "harness" }
"#;

/// `install-package` is the recipe that carries a category: `program`.
#[test]
fn a_recipe_says_what_a_file_is_where_its_name_does_not_whoever_chose_the_recipe() {
    let env = Env::with_tools("category_from_recipe", &["pm-owner", "pm-install"]);
    put(&env, "opt/guessed/bin/guessed", PNG);
    env.owns("guessed", "opt/guessed/bin/guessed");
    put(&env, "opt/guessed/bin/lua", PNG);
    env.owns("guessed", "opt/guessed/bin/lua");
    put(&env, "opt/marked/bin/marked", PNG);
    put(&env, "opt/folder/bin/first", PNG);
    put(&env, "opt/folder/bin/second", PNG);
    put(&env, "opt/declared/bin/declared", PNG);
    put(&env, "opt/gone/bin/gone", PNG);
    let declaration = env.root.join("declared/chive.toml");
    std::fs::create_dir_all(declaration.parent().unwrap()).unwrap();
    std::fs::write(&declaration, DECLARATION).unwrap();
    let scan = || {
        env.ok(&[
            "--declare",
            declaration.to_str().unwrap(),
            "scan",
            env.home.to_str().unwrap(),
        ])
    };

    scan();
    mark(&env, "opt/marked/bin/marked", &install_package("marked"));
    mark(&env, "opt/folder", &install_package("folder"));
    mark(&env, "opt/gone/bin/gone", &install_package("gone"));
    mark(&env, "opt/absent/bin/absent", &install_package("absent"));
    std::fs::remove_file(env.home.join("opt/gone/bin/gone")).unwrap();

    let expected = [
        ("opt/guessed/bin/guessed", "program"),
        ("opt/guessed/bin/lua", "program"),
        ("opt/marked/bin/marked", "program"),
        ("opt/folder/bin/first", "program"),
        ("opt/folder/bin/second", "program"),
        ("opt/declared/bin/declared", "program"),
        ("opt/gone/bin/gone", "program"),
        ("opt/absent/bin/absent", "program"),
    ];
    for (path, _) in expected {
        assert_eq!(env.entry(path).recipe(), "install-package", "{path}");
    }
    assert_categories(&env, &expected);
    scan();
    assert!(!env.entry("opt/gone/bin/gone").present());
    assert_categories(&env, &expected);
}

#[test]
fn a_name_that_says_what_a_file_is_outranks_its_recipe() {
    let env = Env::with_tools("category_name_first", &["pm-owner", "pm-install"]);
    env.put("etc/guessed.conf", "k = v\n");
    env.owns("guessed", "etc/guessed.conf");
    env.put("etc/marked.conf", "k = v\n");
    env.put("opt/folder/bin/run", "x");
    env.put("opt/folder/notes.md", "x");
    env.scan();
    mark(&env, "etc/marked.conf", &install_package("marked"));
    mark(&env, "opt/folder", &install_package("folder"));

    let expected = [
        ("etc/guessed.conf", "config"),
        ("etc/marked.conf", "config"),
        ("opt/folder/bin/run", "program"),
        ("opt/folder/notes.md", "document"),
    ];
    assert_categories(&env, &expected);
    env.scan();
    assert_categories(&env, &expected);
}

#[test]
fn a_file_with_a_silent_name_and_no_recipe_that_says_has_no_category() {
    let env = Env::with_tools("category_nobody_says", &["pm-owner", "pm-install"]);
    put(&env, "bin/by-command", ELF);
    put(&env, "bin/kept", ELF);
    put(&env, "bin/hole", ELF);
    env.scan();
    mark(
        &env,
        "bin/by-command",
        &["backed-up", "--command", "true"].map(String::from),
    );
    mark(&env, "bin/kept", &["not-needed".to_string()]);

    let expected = [
        ("bin/by-command", NO_CATEGORY),
        ("bin/kept", NO_CATEGORY),
        ("bin/hole", NO_CATEGORY),
    ];
    assert_categories(&env, &expected);
    env.scan();
    assert_categories(&env, &expected);
}
