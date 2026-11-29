//! "For one path, the first of these that applies decides." The steps a scan
//! goes through are an order, and each test here is one place where a later
//! step used to win over an earlier one.

use crate::harness::Env;

const APK_RULE: &str = "[[rules]]\nname = \"apk\"\n\
                        script = 'if path.ends_with(\".apk\") { \"not-needed\" } else { () }'\n";

#[test]
fn a_mark_cannot_put_a_file_in_an_ignored_directory_into_the_catalog() {
    let env = Env::new("order_ignored_mark");
    env.put("node_modules/dep/index.js", "x");
    env.put("keep.md", "x");
    env.scan();
    assert!(env.find_entry("node_modules/dep/index.js").is_none());
    let before = env.catalog_text();

    for args in [
        vec!["mark", "node_modules/dep/index.js", "not-needed"],
        vec!["mark", "node_modules/dep/index.js", "needs-backup"],
        vec!["mark", "node_modules/absent.js", "not-needed"],
        vec!["unmark", "node_modules/dep/index.js"],
    ] {
        let out = env.exits(3, &args);
        assert!(
            out.contains("ignored directory") && out.contains("node_modules"),
            "`chive {}`:\n{out}",
            args.join(" ")
        );
    }
    assert_eq!(env.catalog_text(), before, "a refused mark leaves no trace");

    let out = env.ok(&["clean", "--force"]);
    assert!(out.contains("nothing to remove"), "{out}");
    assert!(env.has("node_modules/dep/index.js"));
}

#[test]
fn a_mark_written_by_hand_for_an_ignored_path_is_kept_and_not_cataloged() {
    let env = Env::new("order_ignored_hand_mark");
    env.put("node_modules/dep/index.js", "x");
    env.put("keep.md", "x");
    env.scan();
    let mut text = env.catalog_text();
    text.push_str(
        "\n[[marks]]\nseq = 0\npath = \"node_modules/dep/index.js\"\nmark = \"not-needed\"\n",
    );
    std::fs::write(env.catalog_file(), text).unwrap();

    let out = env.scan();
    assert!(
        env.find_entry("node_modules/dep/index.js").is_none(),
        "an ignored directory comes before the owner's mark:\n{}",
        env.catalog_text()
    );
    assert!(
        out.contains("node_modules/dep/index.js") && out.contains("ignored directory"),
        "a mark that has no effect is named, not dropped in silence:\n{out}"
    );
    assert!(
        env.catalog_text().contains("node_modules/dep/index.js"),
        "the mark itself stays in the log"
    );
    env.ok(&["clean", "--force"]);
    assert!(env.has("node_modules/dep/index.js"));
}

#[test]
fn a_declaration_cannot_put_a_file_in_an_ignored_directory_into_the_catalog() {
    let env = Env::new("order_ignored_declared");
    env.put("keep.md", "x");
    env.library(
        "mine.toml",
        "[[backup]]\npath = \".cache/app/state\"\nrecipe = \"run-command\"\n\
         args = { command = \"true\" }\n",
    );
    let out = env.scan();
    assert!(env.find_entry(".cache/app/state").is_none());
    assert!(
        out.contains(".cache/app/state") && out.contains("ignored directory"),
        "{out}"
    );
}

#[test]
fn chives_own_store_is_never_cataloged_even_by_a_mark() {
    let env = Env::new("order_store_mark");
    env.put("keep.md", "x");
    // The store where it usually is: inside the home being scanned.
    let store = env.home.join(".config/chive");
    let run = |args: &[&str]| {
        let out = env
            .cmd()
            .env("CHIVE_CONFIG_DIR", &store)
            .args(args)
            .output()
            .unwrap();
        (
            format!(
                "{}{}",
                String::from_utf8_lossy(&out.stdout),
                String::from_utf8_lossy(&out.stderr)
            ),
            out.status.code().unwrap(),
        )
    };
    let (out, code) = run(&["scan", env.home.to_str().unwrap()]);
    assert_eq!(code, 0, "{out}");

    let (out, code) = run(&["mark", ".config/chive/catalog.toml", "not-needed"]);
    assert_eq!(code, 3, "{out}");
    assert!(out.contains("chive's own store"), "{out}");
    let (status, _) = run(&["status"]);
    assert!(!status.contains(".config/chive"), "{status}");
    let (out, _) = run(&["clean", "--force"]);
    assert!(out.contains("nothing to remove"), "{out}");
}

#[test]
fn a_path_that_is_not_here_is_recorded_only_when_the_owner_spoke_for_it() {
    let env = Env::new("order_absent_rule");
    env.config(APK_RULE);
    env.put("keep.md", "x");
    env.scan();

    env.ok(&["mark", "ghost.apk", "needs-backup"]);
    assert!(!env.entry("ghost.apk").present());

    let out = env.ok(&["unmark", "ghost.apk"]);
    assert!(
        env.find_entry("ghost.apk").is_none(),
        "nobody speaks for it any more, and it is not here; a rule about a file \
         that does not exist is not a reason to record one:\n{out}"
    );
    assert!(out.contains("no entry"), "{out}");
    env.scan();
    assert!(env.find_entry("ghost.apk").is_none());
}

#[test]
fn a_rules_backed_up_is_a_hole_until_a_recipe_is_declared_for_the_path() {
    let env = Env::new("order_rule_backed_up");
    env.config(
        "[[rules]]\nname = \"vault\"\n\
         script = 'if path.starts_with(\"vault/\") { \"backed-up\" } else { () }'\n",
    );
    env.put("vault/keys.db", "x");
    env.scan();
    let e = env.entry("vault/keys.db");
    assert_eq!(e.state(), "needs-backup");
    assert_eq!(e.decided_by(), "rule");

    env.library(
        "mine.toml",
        "[[backup]]\npath = \"vault/keys.db\"\nrecipe = \"run-command\"\n\
         args = { command = \"cp /mnt/nas/keys.db '{dest}'\" }\n",
    );
    env.scan();
    let e = env.entry("vault/keys.db");
    assert_eq!(
        e.state(),
        "backed-up",
        "the rule said backed-up and the declaration says how"
    );
    assert_eq!(e.decided_by(), "declaration");
    assert_eq!(e.recipe(), "run-command");
}
