//! The owner's rules: policy about backup states, as sandboxed scripts.
//!
//! A rule is a claim the owner makes about their own machine ("`.apk` files are
//! not needed"), stated once instead of marked file by file. chive never guesses
//! such a thing from a filename.
//!
//! Rhai, because chive ships a musl-static binary and embedded Python needs
//! glibc's `libpython`. The engine is given no filesystem and no processes:
//! rules decide, they do not run anything.
use std::path::Path;

use rhai::{Dynamic, Engine, Scope};

/// A rule runs once per file, so the budget is per-file rather than per-invocation
/// and is far tighter than a hook's would be: 10,000 operations is ample for
/// `path.ends_with(".apk")` and far below what a wedged loop reaches. Rhai
/// counts operations, not seconds, so the bound is not wall-clock.
const MAX_OPERATIONS: u64 = 10_000;

/// Space bounds, which the operation cap does not cover.
///
/// A script can stay inside its operation budget and still exhaust memory: build
/// one string by repeated concatenation and you have allocated gigabytes inside
/// ten thousand operations. Shall sets all three for exactly this reason
/// (`src/core/rhai_stdlib.rs`) — *"without them an approved script can grow one
/// string or array into the gigabytes inside its operation budget and take the run
/// — or the machine — down with it."* A rule here is less trusted than Shall's
/// (no shell, no filesystem), but a runaway is still a runaway.
///
/// Sized for a per-file predicate. Nothing a rule legitimately computes over one
/// path approaches these.
const MAX_STRING_BYTES: usize = 1 << 20; // 1 MiB
const MAX_ARRAY_ITEMS: usize = 100_000;
const MAX_MAP_ITEMS: usize = 100_000;

use crate::error::{Error, Result};

/// One configured rule.
#[derive(Debug, Clone, PartialEq, Eq, serde::Deserialize, serde::Serialize)]
#[serde(deny_unknown_fields)]
pub struct Rule {
    /// A label for `status` output and error messages. Not evaluated.
    #[serde(default)]
    pub name: String,
    /// The script body. Returns a state name, or `()` for no opinion.
    pub script: String,
}

impl Rule {
    fn label(&self, i: usize) -> String {
        if self.name.is_empty() {
            format!("rule {i}")
        } else {
            self.name.clone()
        }
    }
}

/// What a rule script is shown about one file. The fields are the facts a
/// filename cannot express — whether a symlink resolves, which package owns the
/// file — which is why this replaced a name-based heuristic rather than merely
/// deleting it.
#[derive(Debug, Clone, Default)]
pub struct Facts {
    pub path: String,
    pub size: i64,
    pub extension: String,
    pub is_symlink: bool,
    pub link_resolves: bool,
    /// Offered to scripts as `package_name`: `package` is a reserved word in
    /// Rhai, so a rule naming it does not compile.
    pub package: String,
    /// Inside a git work tree whose ignore rules match the file.
    pub git_ignored: bool,
    /// Inside a git work tree that has not been told about the file and does
    /// not ignore it either: new work nobody has committed.
    pub git_untracked: bool,
}

/// What a rule may say about a file. It cannot say a file is backed up: a
/// rule has no way of saying how.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum Says {
    NeedsBackup,
    /// Don't bother backing it up; leave it where it is.
    NotNeeded,
    /// Don't bother backing it up, and `clean` may delete it.
    Removable,
}

/// The compiled rule set. Scripts are compiled once per scan rather than once
/// per file: a 12,000-file scan evaluates every rule 12,000 times, and parsing
/// the same source each time is pure waste.
pub struct Rules {
    engine: Engine,
    /// The label is an owned `String` and handed back as `&str`; a rule's name
    /// outlives the scan because the compiled set does.
    scripts: Vec<(String, rhai::AST)>,
}

impl Rules {
    /// Compile every rule once. A script that does not compile is a config error
    /// reported at startup, not a per-file failure discovered halfway through a
    /// scan — a rule that silently stops matching would quietly change states.
    pub fn compile(rules: &[Rule]) -> Result<Rules> {
        let mut engine = Engine::new();
        // Operations bound *time*; the three below bound *space*. Both are
        // needed, and having only the first is the gap Shall's stdlib names.
        engine.set_max_operations(MAX_OPERATIONS);
        engine.set_max_string_size(MAX_STRING_BYTES);
        engine.set_max_array_size(MAX_ARRAY_ITEMS);
        engine.set_max_map_size(MAX_MAP_ITEMS);
        // No filesystem, no process, no network: the sandbox is the point, so
        // nothing here widens it.
        engine.disable_symbol("eval");
        let mut scripts = Vec::with_capacity(rules.len());
        for (i, r) in rules.iter().enumerate() {
            let ast = engine
                .compile(&r.script)
                .map_err(|e| Error::Config(format!("{}: {e}", r.label(i))))?;
            scripts.push((r.label(i), ast));
        }
        Ok(Rules { engine, scripts })
    }

    pub fn is_empty(&self) -> bool {
        self.scripts.is_empty()
    }

    /// The first rule with an opinion wins, so rule order in the config is the
    /// precedence the owner wrote.
    pub fn evaluate<'r>(&'r self, facts: &Facts) -> Result<Option<(Says, &'r str)>> {
        if self.scripts.is_empty() {
            return Ok(None);
        }
        let mut scope = Scope::new();
        scope.push("path", facts.path.clone());
        scope.push("size", facts.size);
        scope.push("extension", facts.extension.clone());
        scope.push("is_symlink", facts.is_symlink);
        scope.push("link_resolves", facts.link_resolves);
        scope.push("package_name", facts.package.clone());
        scope.push("git_ignored", facts.git_ignored);
        scope.push("git_untracked", facts.git_untracked);

        for (label, ast) in &self.scripts {
            let out: Dynamic = self
                .engine
                .eval_ast_with_scope(&mut scope, ast)
                .map_err(|e| Error::Config(format!("{label}: {e}")))?;
            let said = as_says(&out).map_err(|e| Error::Config(format!("{label}: {e}")))?;
            if let Some(v) = said {
                return Ok(Some((v, label)));
            }
        }
        Ok(None)
    }
}

/// Interpret a script's return value.
///
/// A unit (`()`) means "no opinion" and moves to the next rule. A state name
/// claims the path. Anything else is an error: a rule returning the wrong thing
/// would otherwise pass silently and change what every later file becomes.
fn as_says(value: &Dynamic) -> std::result::Result<Option<Says>, String> {
    if value.is_unit() {
        return Ok(None);
    }
    let rendered = value.clone().into_string().unwrap_or_default();
    match rendered.as_str() {
        "needs-backup" => Ok(Some(Says::NeedsBackup)),
        "not-needed" => Ok(Some(Says::NotNeeded)),
        "removable" => Ok(Some(Says::Removable)),
        "backed-up" => Err(
            "rule returned \"backed-up\", but a rule cannot say how a file is backed up; \
             mark the file, or declare a recipe for it, and return () here"
                .to_string(),
        ),
        other => Err(format!(
            "rule returned {other:?}; expected \"needs-backup\", \"not-needed\", \
             \"removable\", or () for no opinion"
        )),
    }
}

/// The facts a rule sees, gathered from a path on disk.
pub fn facts_for(abs: &Path, rel: &str, size: i64, asked: &crate::probe::Asked) -> Facts {
    let meta = std::fs::symlink_metadata(abs).ok();
    let is_symlink = meta.as_ref().is_some_and(|m| m.file_type().is_symlink());
    Facts {
        path: rel.to_string(),
        size,
        extension: rel
            .rsplit('/')
            .next()
            .and_then(|name| name.rsplit_once('.'))
            .map(|(_, extension)| extension.to_ascii_lowercase())
            .unwrap_or_default(),
        is_symlink,
        link_resolves: crate::probe::dead::link_resolves_for_rule(abs),
        package: asked.package().unwrap_or_default().to_string(),
        git_ignored: asked.git_ignored,
        git_untracked: asked.git_untracked,
    }
}

#[cfg(test)]
mod rules_tests {
    use super::*;

    fn rules(scripts: &[&str]) -> Rules {
        let owned: Vec<Rule> = scripts
            .iter()
            .enumerate()
            .map(|(i, s)| Rule {
                name: format!("r{i}"),
                script: (*s).to_string(),
            })
            .collect();
        Rules::compile(&owned).unwrap()
    }

    fn facts(path: &str) -> Facts {
        Facts {
            path: path.into(),
            size: 10,
            extension: path.rsplit('.').next().unwrap_or_default().to_string(),
            ..Facts::default()
        }
    }

    #[test]
    fn a_matching_rule_assigns_its_state() {
        let r = rules(&[r#"if path.ends_with(".apk") { "not-needed" } else { () }"#]);
        assert_eq!(
            r.evaluate(&facts("pkg.apk")).unwrap().unwrap().0,
            Says::NotNeeded
        );
    }

    #[test]
    fn a_rule_that_has_no_opinion_returns_nothing() {
        let r = rules(&[r#"if path.ends_with(".apk") { "not-needed" } else { () }"#]);
        assert_eq!(r.evaluate(&facts("notes.md")).unwrap(), None);
    }

    #[test]
    fn the_first_rule_with_an_opinion_wins() {
        let r = rules(&[
            r#"if path.ends_with(".apk") { "not-needed" } else { () }"#,
            r#""needs-backup""#,
        ]);
        assert_eq!(
            r.evaluate(&facts("pkg.apk")).unwrap().unwrap().0,
            Says::NotNeeded,
            "an earlier match must not be overridden by a later catch-all"
        );
    }

    #[test]
    fn no_rules_means_no_opinion() {
        let r = rules(&[]);
        assert!(r.is_empty());
        assert_eq!(r.evaluate(&facts("anything")).unwrap(), None);
    }

    #[test]
    fn a_rule_says_one_of_three_things_and_never_that_a_file_is_backed_up() {
        // One rule each, so no earlier match masks a later one.
        for (script, want) in [
            (r#""needs-backup""#, Says::NeedsBackup),
            (r#""not-needed""#, Says::NotNeeded),
            (r#""removable""#, Says::Removable),
        ] {
            let r = rules(&[script]);
            assert_eq!(r.evaluate(&facts("x")).unwrap().unwrap().0, want);
        }
        let how = rules(&[r#""backed-up""#]);
        let why = how.evaluate(&facts("x")).unwrap_err().to_string();
        assert!(why.contains("cannot say how"), "{why}");
        assert!(why.contains("r0"), "the rule is named: {why}");
    }

    #[test]
    fn a_rule_can_tell_what_git_ignores_from_work_git_has_not_seen() {
        let r =
            rules(&[r#"if git_ignored && !path.ends_with(".env") { "not-needed" } else { () }"#]);
        let mut ignored = facts("proj/.venv/lib/x.py");
        ignored.git_ignored = true;
        assert_eq!(r.evaluate(&ignored).unwrap().unwrap().0, Says::NotNeeded);
        let mut secret = facts("proj/.env");
        secret.git_ignored = true;
        assert_eq!(r.evaluate(&secret).unwrap(), None);
        let mut fresh = facts("proj/new-chapter.md");
        fresh.git_untracked = true;
        assert_eq!(r.evaluate(&fresh).unwrap(), None);
    }

    #[test]
    fn a_rule_sees_facts_a_filename_cannot_express() {
        let r = rules(&[r#"if is_symlink && !link_resolves { "not-needed" } else { () }"#]);
        let mut f = facts("link");
        f.is_symlink = true;
        f.link_resolves = false;
        assert_eq!(
            r.evaluate(&f).unwrap().unwrap().0,
            Says::NotNeeded,
            "a rule may act on link resolution, which the old heuristic could not"
        );
    }

    #[test]
    fn a_rule_can_ask_which_package_owns_the_file() {
        let r = rules(&[r#"if package_name == "games" { "not-needed" } else { () }"#]);
        let mut f = facts("usr/bin/x");
        f.package = "games".into();
        assert_eq!(r.evaluate(&f).unwrap().unwrap().0, Says::NotNeeded);
        assert_eq!(r.evaluate(&facts("usr/bin/y")).unwrap(), None);
        let reserved = Rules::compile(&[Rule {
            name: String::new(),
            script: r#"if package == "games" { "not-needed" } else { () }"#.into(),
        }]);
        assert!(
            reserved.is_err(),
            "`package` is Rhai's own word; if this compiles, the fact can take that name"
        );
    }

    #[test]
    fn a_script_that_does_not_compile_is_refused_at_load() {
        // Failing here rather than per file keeps a typo from silently changing
        // states halfway through a scan.
        let bad = vec![Rule {
            name: "typo".into(),
            script: "if { ".into(),
        }];
        assert!(Rules::compile(&bad).is_err());
    }

    #[test]
    fn a_rule_returning_nonsense_is_an_error_not_a_shrug() {
        let r = rules(&[r#""probably fine""#]);
        assert!(
            r.evaluate(&facts("x")).is_err(),
            "a wrong return value must not pass silently"
        );
    }

    /// Assert a runaway was stopped and that the failure names a bound, without
    /// asserting *which* one fired.
    ///
    /// I checked which fires: for a loop, the operation cap wins, because each
    /// iteration is an operation. The space caps are for the other shape — a
    /// script that allocates a great deal in few operations — and a test that
    /// claimed to be exercising the string cap while the operation cap did the
    /// work would be asserting a mechanism it never reached.
    fn assert_runaway_stopped(script: &str) {
        let r = rules(&[script]);
        let err = r
            .evaluate(&facts("x"))
            .expect_err("a runaway script must be stopped");
        let msg = err.to_string().to_lowercase();
        assert!(
            [
                "operation",
                "size",
                "string",
                "array",
                "map",
                "memory",
                "limit"
            ]
            .iter()
            .any(|w| msg.contains(w)),
            "the failure must name the bound it hit, got {err}"
        );
    }

    #[test]
    fn a_runaway_loop_is_stopped_and_says_which_bound() {
        assert_runaway_stopped(
            r#"
            let s = "";
            for i in 0..100000 { s += "aaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaa"; }
            s
        "#,
        );
    }

    #[test]
    fn a_runaway_array_is_stopped_and_says_which_bound() {
        assert_runaway_stopped(
            r#"
            let a = [];
            for i in 0..1000000 { a.push(i); }
            "not-needed"
        "#,
        );
    }

    #[test]
    fn an_ordinary_rule_is_nowhere_near_any_bound() {
        // Guards the other direction: a bound set so tight that real rules trip it
        // is a bound nobody will trust.
        let r = rules(&[r#"if path.ends_with(".apk") && size > 0 { "not-needed" } else { () }"#]);
        let mut f = facts("pkg.apk");
        f.size = 1024;
        assert_eq!(r.evaluate(&f).unwrap().unwrap().0, Says::NotNeeded);
    }

    #[test]
    fn a_rule_cannot_touch_the_filesystem() {
        let r = rules(&[r#"read_dir("/")"#]);
        // Compilation may succeed for an unknown symbol; evaluation must not,
        // and it must not read anything.
        assert!(
            r.evaluate(&facts("x")).is_err(),
            "the sandbox must refuse filesystem access"
        );
    }

    #[test]
    fn the_extension_fact_is_lowercased() {
        let dir = tempfile::tempdir().unwrap();
        let abs = dir.path().join("FILE.APK");
        std::fs::write(&abs, "x").unwrap();
        let f = facts_for(&abs, "FILE.APK", 1, &crate::probe::Asked::default());
        assert_eq!(f.extension, "apk");
    }

    #[test]
    fn the_extension_fact_is_the_files_own_and_not_its_directorys() {
        let none = Path::new("/nonexistent");
        assert_eq!(facts_for(none, "conf.d/README", 1, None).extension, "");
        assert_eq!(
            facts_for(none, "conf.d/app.TOML", 1, None).extension,
            "toml"
        );
        assert_eq!(facts_for(none, "a.tar.gz", 1, None).extension, "gz");
    }
}
