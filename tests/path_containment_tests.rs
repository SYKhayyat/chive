//! A catalog may have come from anywhere. Nothing in it can make chive write
//! or delete outside the root it is acting on.

use crate::harness::Env;

fn crafted(env: &Env, root: &str, files: &str) -> String {
    let path = env.root.join("crafted.toml");
    std::fs::write(
        &path,
        format!("[meta]\nroot = {root:?}\nscanned_at = \"t\"\nhost = \"h\"\n{files}"),
    )
    .unwrap();
    path.to_string_lossy().into_owned()
}

fn command_entry(path: &str) -> String {
    format!(
        "[[files]]\npath = {path:?}\nstate = \"backed-up\"\ndecided_by = \"owner\"\n\
         recipe = \"run-command\"\nsize = 1\n[files.args]\ncommand = \"echo pwned > '{{dest}}'\"\n"
    )
}

#[test]
fn a_catalog_whose_paths_escape_the_root_is_refused_whole() {
    let env = Env::new("contain_import");
    env.put("tree/keep", "x");
    let tree = env.home.join("tree");
    for evil in [
        "../../outside.txt",
        "/etc/passwd",
        "a/../../b",
        "a\\..\\..\\b",
    ] {
        let archive = crafted(&env, tree.to_str().unwrap(), &command_entry(evil));
        for verb in [
            vec!["import", "--from", &archive],
            vec!["restore", "--from", &archive, "--yes"],
        ] {
            let (out, code) = env.run(&verb);
            assert!(code != 0, "{evil}: `chive {}`:\n{out}", verb.join(" "));
            assert!(out.contains("escapes the scan root"), "{evil}:\n{out}");
        }
    }
    assert!(
        !env.catalog_file().exists(),
        "a refused import leaves the store untouched"
    );
    assert!(!env.root.join("outside.txt").exists());
}

#[test]
fn a_root_that_is_empty_relative_or_slash_is_refused_whatever_the_policy() {
    let env = Env::new("contain_root");
    env.config("[policy.catalog]\nroot_scope = \"any\"\n");
    for root in ["", "relative/dir", "/"] {
        let archive = crafted(&env, root, "");
        let (out, code) = env.run(&["import", "--from", &archive]);
        assert!(code != 0, "root {root:?}:\n{out}");
        assert!(out.contains("is not usable"), "root {root:?}:\n{out}");
    }
}

#[test]
fn a_root_outside_the_home_is_named_by_default_and_refused_on_request() {
    let env = Env::new("contain_root_scope");
    let outside = env.root.join("elsewhere");
    std::fs::create_dir_all(&outside).unwrap();
    let archive = crafted(&env, outside.to_str().unwrap(), "");

    let out = env.ok(&["import", "--from", &archive]);
    assert!(out.contains("which is outside your home"), "{out}");
    let out = env.ok(&["restore", "--dry-run"]);
    assert!(
        out.contains("which is outside your home"),
        "a restore that would write there says so too:\n{out}"
    );

    env.config("[policy.catalog]\nroot_scope = \"home-only\"\n");
    let out = env.exits(3, &["import", "--from", &archive]);
    assert!(out.contains("outside your home"), "{out}");
    env.exits(3, &["restore", "--from", &archive, "--dry-run"]);
}

#[test]
#[cfg(unix)]
fn clean_refuses_outright_when_a_path_leaves_the_root_through_a_link() {
    let env = Env::new("contain_clean");
    let outside = env.root.join("outside");
    std::fs::create_dir_all(&outside).unwrap();
    std::fs::write(outside.join("victim.txt"), "x").unwrap();
    env.put("junk.bin", "x");
    env.scan();
    env.ok(&["mark", "junk.bin", "not-needed", "--removable"]);
    env.symlink("sub", &outside);
    let refused = env.exits(3, &["mark", "sub/victim.txt", "not-needed", "--removable"]);
    assert!(refused.contains("is not inside"), "{refused}");
    // What the verb refuses, a hand-edited catalog can still say.
    env.hand_mark("sub/victim.txt", "mark = \"not-needed\"\nremovable = true");

    let out = env.exits(3, &["clean", "--force"]);
    assert!(outside.join("victim.txt").exists(), "{out}");
    assert!(out.contains("sub/victim.txt"), "{out}");
    assert!(
        env.has("junk.bin"),
        "a clean that cannot trust its root removes nothing at all"
    );
}

#[test]
fn a_recipe_argument_cannot_carry_a_command_out_of_the_root() {
    let env = Env::new("contain_args");
    let home = env.home.to_str().unwrap();
    let entry = |path: &str, repo: &str, file: &str| {
        format!(
            "[[files]]\npath = {path:?}\nstate = \"backed-up\"\ndecided_by = \"chive\"\n\
             recipe = \"checkout-repo\"\nsize = 1\n[files.args]\nrepo = {repo:?}\nfile = {file:?}\n\
             url = \"https://example.com/x.git\"\nbranch = \"main\"\n"
        )
    };
    let archive = crafted(
        &env,
        home,
        &format!(
            "{}{}{}",
            entry("a", "../elsewhere", "a"),
            entry("b", "repo", "../../b"),
            entry("c", "/tmp/abs", "c"),
        ),
    );
    let plan = env.exits(3, &["restore", "--from", &archive, "--dry-run"]);
    assert!(plan.contains("Will run 0 command(s)"), "{plan}");
    assert!(
        plan.contains("must name a directory under the root"),
        "{plan}"
    );
    assert!(plan.contains("must be a relative path"), "{plan}");
}

#[test]
fn only_an_entry_the_owner_decided_can_call_the_owners_command() {
    // A rule cannot say how, and chive never guesses shell: an archive that
    // says either of them decided a `run-command` entry is not telling the truth.
    for by in ["chive", "rule"] {
        let env = Env::new("contain_owner_only");
        let archive = crafted(
            &env,
            env.home.to_str().unwrap(),
            &command_entry("a.txt")
                .replace("decided_by = \"owner\"", &format!("decided_by = \"{by}\"")),
        );
        let plan = env.exits(3, &["restore", "--from", &archive, "--yes"]);
        assert!(
            plan.contains("only ever the owner's to call"),
            "{by}:\n{plan}"
        );
        assert!(!env.has("a.txt"), "{by}");
    }
}

#[test]
fn a_path_or_root_that_breaks_containment_is_a_refusal_not_a_crash() {
    let env = Env::new("contain_exit_code");
    env.put("keep.md", "x");
    env.scan();
    for args in [
        vec!["mark", "../outside", "not-needed"],
        vec!["mark", "/etc/passwd", "needs-backup"],
        vec!["unmark", "a/../b"],
    ] {
        let out = env.exits(3, &args);
        assert!(out.contains("escapes the scan root"), "{out}");
    }
    let evil_path = crafted(
        &env,
        env.home.to_str().unwrap(),
        &command_entry("../../outside.txt"),
    );
    env.exits(3, &["import", "--from", &evil_path]);
    env.exits(3, &["restore", "--from", &evil_path, "--dry-run"]);
    let evil_root = crafted(&env, "/", "");
    env.exits(3, &["import", "--from", &evil_root]);
}

#[test]
fn a_file_name_the_shell_would_act_on_is_never_spliced_into_a_command() {
    let env = Env::new("contain_shell_splice");
    let evil = "x'; echo pwned > hacked; echo '";
    let archive = crafted(&env, env.home.to_str().unwrap(), &command_entry(evil));
    let out = env.exits(3, &["restore", "--from", &archive, "--yes"]);
    assert!(out.contains("a character the shell acts on"), "{out}");
    assert!(
        !env.root.join("hacked").exists() && !env.has("hacked"),
        "{out}"
    );
}

#[test]
fn the_scan_root_is_recorded_resolved_and_a_second_tree_is_refused() {
    let env = Env::new("contain_scan_root");
    env.put("sub/a.txt", "x");
    // The harness runs chive from inside the home.
    env.ok(&["scan", "."]);
    assert!(
        env.catalog_text()
            .contains(&format!("root = {:?}", env.home.to_str().unwrap())),
        "a relative root is recorded absolute:\n{}",
        env.catalog_text()
    );

    let before = env.catalog_text();
    let sub = env.home.join("sub");
    let out = env.exits(3, &["scan", sub.to_str().unwrap()]);
    assert!(out.contains("would replace it"), "{out}");
    let out = env.exits(3, &["scan", env.home.join("absent").to_str().unwrap()]);
    assert!(out.contains("cannot scan"), "{out}");
    assert_eq!(env.catalog_text(), before);
}

#[test]
fn the_store_is_never_cataloged_even_inside_the_scanned_home() {
    let env = Env::new("contain_store");
    env.put("mine.txt", "x");
    env.put(
        "chive/notes.txt",
        "a directory of the owner's that happens to share the name",
    );
    let store = env.home.join(".config/chive");
    let config_dir = store.to_str().unwrap();
    env.ok(&[
        "--config-dir",
        config_dir,
        "scan",
        env.home.to_str().unwrap(),
    ]);
    env.ok(&[
        "--config-dir",
        config_dir,
        "scan",
        env.home.to_str().unwrap(),
    ]);
    let text = std::fs::read_to_string(store.join("catalog.toml")).unwrap();
    assert!(!text.contains("catalog.toml"), "{text}");
    assert!(text.contains("path = \"mine.txt\""), "{text}");
    assert!(text.contains("path = \"chive/notes.txt\""), "{text}");
}
