//! When the owner's policy says a file in the way is to be replaced, it is
//! replaced — whatever the recipe — and when the recipe then fails, what was
//! there is put back. Nothing is lost to a restore that did not work.

use crate::harness::Env;

const OVERWRITE: &str = "[policy.restore]\noverwrite = \"overwrite\"\n";
const BACKUP: &str = "[policy.restore]\noverwrite = \"backup\"\n";

/// A home whose `link` used to be a symlink and is now an ordinary file.
#[cfg(unix)]
fn link_replaced_by_a_file(name: &str, policy: &str) -> Env {
    let env = Env::new(name);
    env.put("real.txt", "data");
    env.symlink("link", std::path::Path::new("real.txt"));
    env.scan();
    std::fs::remove_file(env.home.join("link")).unwrap();
    env.put("link", "i am a file now");
    env.config(policy);
    env
}

fn litter(env: &Env) -> Vec<String> {
    let mut found = Vec::new();
    for e in walkdir(&env.home) {
        if e.contains(".chive-") {
            found.push(e);
        }
    }
    found
}

fn walkdir(dir: &std::path::Path) -> Vec<String> {
    let mut out = Vec::new();
    for e in std::fs::read_dir(dir).unwrap().flatten() {
        out.push(e.file_name().to_string_lossy().into_owned());
        if e.file_type().unwrap().is_dir() {
            out.extend(walkdir(&e.path()));
        }
    }
    out
}

#[test]
#[cfg(unix)]
fn under_overwrite_a_file_where_a_link_belongs_is_replaced_by_the_link() {
    let env = link_replaced_by_a_file("replace_overwrite", OVERWRITE);
    let out = env.ok(&["restore", "--yes"]);
    assert!(out.contains("restored:     link"), "{out}");
    assert_eq!(
        std::fs::read_link(env.home.join("link")).unwrap(),
        std::path::Path::new("real.txt")
    );
    assert_eq!(litter(&env), Vec::<String>::new(), "{out}");
}

#[test]
#[cfg(unix)]
fn under_backup_what_was_in_the_way_is_moved_aside_and_kept() {
    let env = link_replaced_by_a_file("replace_backup", BACKUP);
    let out = env.ok(&["restore", "--yes"]);
    assert!(
        std::fs::symlink_metadata(env.home.join("link"))
            .unwrap()
            .file_type()
            .is_symlink(),
        "{out}"
    );
    assert_eq!(env.read("link.chive-backup"), "i am a file now");
}

#[test]
fn when_the_recipe_fails_what_was_in_the_way_is_put_back() {
    for (name, policy) in [("replace_fail_o", OVERWRITE), ("replace_fail_b", BACKUP)] {
        let env = Env::new(name);
        env.put("notes.txt", "mine, and the only copy");
        env.scan();
        env.ok(&[
            "mark",
            "notes.txt",
            "backed-up",
            "--command",
            "echo half > '{dest}.partial'; rm '{dest}.partial'; exit 7",
        ]);
        env.config(policy);
        let (out, code) = env.run(&["restore", "--yes"]);
        assert_eq!(code, 1, "{out}");
        assert_eq!(env.read("notes.txt"), "mine, and the only copy", "{out}");
        assert!(out.contains("put back"), "{out}");
        assert_eq!(litter(&env), Vec::<String>::new(), "{out}");
    }
}

#[test]
#[cfg(unix)]
fn a_directory_in_the_way_is_never_deleted() {
    let env = Env::new("replace_dir");
    env.put("real.txt", "data");
    env.symlink("link", std::path::Path::new("real.txt"));
    env.scan();
    std::fs::remove_file(env.home.join("link")).unwrap();
    env.put("link/precious.txt", "x");

    env.config(OVERWRITE);
    let out = env.exits(3, &["restore", "--yes"]);
    assert!(out.contains("is a directory"), "{out}");
    assert_eq!(env.read("link/precious.txt"), "x");
    assert!(
        !env.has("link/real.txt"),
        "nothing was written into the directory either:\n{out}"
    );

    env.config(BACKUP);
    env.ok(&["restore", "--yes"]);
    assert!(
        std::fs::symlink_metadata(env.home.join("link"))
            .unwrap()
            .file_type()
            .is_symlink()
    );
    assert_eq!(env.read("link.chive-backup/precious.txt"), "x");
}

#[test]
#[cfg(unix)]
fn a_link_restored_before_what_it_points_at_says_so() {
    let old = Env::new("replace_dangling_old");
    old.put("data/big.bin", "a hole");
    old.symlink("shortcut", std::path::Path::new("data/big.bin"));
    old.scan();

    let fresh = Env::new("replace_dangling_new");
    let out = fresh.restore_exits(
        0,
        old.catalog_file().to_str().unwrap(),
        &["--run-commands", "--yes"],
    );
    assert!(
        out.contains("restored:     shortcut — a link to data/big.bin, which is not there"),
        "{out}"
    );
}

#[test]
fn a_command_runs_with_the_terminal_attached() {
    let env = Env::new("replace_live");
    env.put("answer.txt", "x");
    env.scan();
    env.ok(&[
        "mark",
        "answer.txt",
        "backed-up",
        "--command",
        "echo 'Proceed? [Y/n]'; read reply; echo \"$reply\" > '{dest}'",
    ]);
    std::fs::remove_file(env.home.join("answer.txt")).unwrap();

    use std::io::Write;
    let mut child = env
        .cmd()
        .args(["restore", "--yes"])
        .stdin(std::process::Stdio::piped())
        .stdout(std::process::Stdio::piped())
        .stderr(std::process::Stdio::piped())
        .spawn()
        .unwrap();
    child
        .stdin
        .take()
        .unwrap()
        .write_all(b"yes please\n")
        .unwrap();
    let out = child.wait_with_output().unwrap();
    let text = String::from_utf8_lossy(&out.stdout);
    assert!(out.status.success(), "{text}");
    assert!(
        text.contains("Proceed? [Y/n]"),
        "what the command prints is shown as it runs:\n{text}"
    );
    assert_eq!(env.read("answer.txt").trim(), "yes please");
}

#[test]
fn a_plan_nobody_answers_is_not_a_success() {
    let env = Env::new("replace_no_answer");
    env.put("a.txt", "x");
    env.scan();
    env.ok(&[
        "mark",
        "a.txt",
        "backed-up",
        "--command",
        "echo x > '{dest}'",
    ]);
    std::fs::remove_file(env.home.join("a.txt")).unwrap();
    let out = env.exits(3, &["restore"]);
    assert!(out.contains("--yes"), "{out}");
    assert!(!env.has("a.txt"));
}

#[test]
fn restore_takes_paths_the_way_every_other_command_does() {
    let env = Env::new("replace_paths");
    env.put("docs/a.txt", "x");
    env.put("docs/b.txt", "x");
    env.scan();
    for f in ["docs/a.txt", "docs/b.txt"] {
        env.ok(&["mark", f, "backed-up", "--command", "echo back > '{dest}'"]);
        std::fs::remove_file(env.home.join(f)).unwrap();
    }
    let out = env
        .cmd()
        .current_dir(env.home.join("docs"))
        .args(["restore", "--yes", "a.txt"])
        .output()
        .unwrap();
    assert!(
        out.status.success(),
        "{}",
        String::from_utf8_lossy(&out.stderr)
    );
    assert!(env.has("docs/a.txt"));
    assert!(!env.has("docs/b.txt"));
}

#[test]
#[cfg(unix)]
fn a_link_in_the_way_is_moved_and_never_written_through() {
    let env = Env::new("replace_link_outside");
    let outside = env.root.join("outside");
    std::fs::create_dir_all(&outside).unwrap();
    std::fs::write(outside.join("victim"), "untouched").unwrap();
    env.put("conf", "x");
    env.scan();
    env.ok(&[
        "mark",
        "conf",
        "backed-up",
        "--command",
        "echo new > '{dest}'",
    ]);
    std::fs::remove_file(env.home.join("conf")).unwrap();
    env.symlink("conf", &outside.join("victim"));

    env.config(OVERWRITE);
    env.ok(&["restore", "--yes"]);
    assert_eq!(env.read("conf").trim(), "new");
    assert!(
        !std::fs::symlink_metadata(env.home.join("conf"))
            .unwrap()
            .file_type()
            .is_symlink()
    );
    assert_eq!(
        std::fs::read_to_string(outside.join("victim")).unwrap(),
        "untouched"
    );
}
