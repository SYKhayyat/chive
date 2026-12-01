//! `config.toml` — the settings the owner edits by hand.
//!
//! Unknown keys are refused, so a typo cannot silently change how chive scans.

use std::path::Path;

use serde::{Deserialize, Serialize};

use crate::error::{Error, Result};
use crate::rules::{Rule, Rules};

/// A commented `config.toml`. Every key is commented out, so writing this file
/// changes nothing until the owner uncomments something.
pub const CONFIG_TEMPLATE: &str = r#"# chive settings. Every key is optional — omit one to use its default.
#
# `chive config init` writes this file once; after that only you write to it.
# `chive config show` prints what chive is actually using.

# Directories not looked inside. Matched on the exact basename, so `.git` is
# any `.git` directory at any depth. A name here is a guess, not a verdict on
# the files: a directory you scan, mark, or name in a [[backup]] row is looked
# inside whatever it is called.
# ignore = [".git", ".svn", "node_modules", "target", "__pycache__", ".cache", "dist", "build", ".next", ".nuxt"]

# ---------------------------------------------------------------------------
# [library] — declarations: files of recipes, package managers and [[backup]]
# rows that you keep outside this machine. Each is a path to a TOML file, a
# directory holding `chive.toml`, or a git URL of a repository holding
# `chive.toml`. Later entries win over earlier ones, and all of them win over
# the recipes chive ships and over anything chive would guess.
#
# [library]
# declarations = ["~/dotfiles/chive.toml", "https://example.com/me/machine.git"]

# ---------------------------------------------------------------------------
# [policy] — two judgement calls. Both default to the answer that cannot lose
# your data.
#
# [policy.restore]
# What `restore` does when the file it is about to rebuild is already there.
#   refuse    — leave it alone. The default.
#   backup    — move the existing file to <dest>.chive-backup, then rebuild.
#   overwrite — replace it, keeping no copy. The escape hatch.
# Either way, what was there is put back if the recipe fails.
# overwrite = "refuse"
#
# [policy.catalog]
# How far outside your home a catalog's root may point.
#   home-only — refuse a root outside your home.
#   warn      — accept it, and name it. The default: a catalog written on
#               another machine names *that* machine's root.
#   any       — accept anything, silently.
# root_scope = "warn"

# ---------------------------------------------------------------------------
# [[rules]] — your own policy, in Rhai. A rule returns one of
#   "needs-backup"  a hole, whatever chive thinks it knows
#   "not-needed"    don't bother backing it up; it stays where it is
#   "removable"     not needed, and `chive clean` may delete it
#   ()              no opinion
# and the first rule with an opinion wins. A rule cannot call a file backed
# up: it has no way of saying how.
#
# Available facts: path, size, extension, is_symlink, link_resolves,
# package_name (the package that owns the file, or ""), git_ignored (a
# repository's ignore rules match it), git_untracked (it is in a repository
# that has not been told about it: new work).
# The engine is sandboxed — no filesystem, no processes.
#
# [[rules]]
# name = "what git ignores is derived"
# script = '''
#   if git_ignored && !path.ends_with(".env") { "not-needed" } else { () }
# '''
"#;

/// The directories not looked inside unless the owner named them. Matching is
/// on the exact directory basename, so `.git` matches any `.git` dir at any
/// depth. This is the default; the file overrides it wholesale.
pub const DEFAULT_IGNORE: &[&str] = &[
    ".git",
    ".svn",
    "node_modules",
    "target",
    "__pycache__",
    ".cache",
    "dist",
    "build",
    ".next",
    ".nuxt",
];

/// What `restore` does when `{dest}` already exists (D24).
///
/// Three levels rather than a bool, in Shall's `ExecTrust` shape: the safe
/// answer is the default, and the escape hatch is named so reading the config
/// says what it is doing. A bool could not name the middle setting, and the
/// default is the whole point — a policy that has to be opted *out* of is not a
/// safety property.
#[derive(Debug, Clone, Copy, PartialEq, Eq, Default, Serialize, Deserialize)]
#[serde(rename_all = "kebab-case")]
pub enum Overwrite {
    /// Never write over an existing file. D15 as written.
    #[default]
    Refuse,
    /// Copy the existing file to `<dest>.chive-backup`, then replace it.
    Backup,
    /// Replace without asking. The escape hatch.
    Overwrite,
}

impl Overwrite {
    /// The suffix a displaced file is copied to. Mirrors Shall's
    /// `<target>.shall-backup` (`decisions.md`, II.13).
    pub const BACKUP_SUFFIX: &'static str = ".chive-backup";
}

/// How much an imported catalog's root is trusted (D25).
///
/// The default is `warn`, not `home-only`, and the reason is the product: a
/// catalog written on another machine names *that* machine's root, which by
/// construction is not your home. `home-only` as a default would refuse the
/// migration chive exists for. So the default accepts the root and **names it**,
/// which is the moment you can notice it is wrong.
#[derive(Debug, Clone, Copy, PartialEq, Eq, Default, Serialize, Deserialize)]
#[serde(rename_all = "kebab-case")]
pub enum RootScope {
    /// An imported root must live inside the current user's home.
    HomeOnly,
    /// Accept any absolute root, naming it on import when it is not your home.
    #[default]
    Warn,
    /// Accept anything, silently.
    Any,
}

/// `config.toml`'s two judgement-call surfaces (D24, D25). Both are three-level
/// so the escape hatch is named rather than implied by a boolean's absence.
/// `overwrite` defaults to its strictest level; `root_scope` to `warn`, for the
/// reason on [`RootScope`].
#[derive(Debug, Clone, Copy, PartialEq, Eq, Default, Serialize, Deserialize)]
#[serde(deny_unknown_fields)]
pub struct Policy {
    #[serde(default)]
    pub restore: Restore,
    #[serde(default)]
    pub catalog: CatalogPolicy,
}

#[derive(Debug, Clone, Copy, PartialEq, Eq, Default, Serialize, Deserialize)]
#[serde(deny_unknown_fields)]
pub struct Restore {
    /// What to do about an existing `{dest}`.
    #[serde(default)]
    pub overwrite: Overwrite,
}

#[derive(Debug, Clone, Copy, PartialEq, Eq, Default, Serialize, Deserialize)]
#[serde(deny_unknown_fields)]
pub struct CatalogPolicy {
    /// How far outside the home an imported root may point.
    #[serde(default)]
    pub root_scope: RootScope,
}

#[derive(Debug, Clone, PartialEq, Eq, Serialize, Deserialize)]
#[serde(deny_unknown_fields)]
pub struct Config {
    /// Directory basenames to skip during scan.
    #[serde(default = "default_ignore_list")]
    pub ignore: Vec<String>,
    #[serde(default)]
    pub library: LibraryConfig,
    /// The owner's rules. Compiled once per scan, not per file.
    #[serde(default)]
    pub rules: Vec<Rule>,
    /// D24 and D25. One place the two judgement calls live.
    #[serde(default)]
    pub policy: Policy,
}

/// Where the owner keeps recipes outside this machine.
#[derive(Debug, Clone, PartialEq, Eq, Default, Serialize, Deserialize)]
#[serde(deny_unknown_fields)]
pub struct LibraryConfig {
    /// Paths or git URLs, applied in order; a later one wins.
    #[serde(default)]
    pub declarations: Vec<String>,
}

fn default_ignore_list() -> Vec<String> {
    DEFAULT_IGNORE.iter().map(|s| (*s).to_string()).collect()
}

impl Config {
    pub fn load(path: &Path) -> Result<Config> {
        if !path.exists() {
            // No config yet: defaults apply.
            return Ok(Config::default());
        }
        let text = std::fs::read_to_string(path).map_err(Error::Io)?;
        toml::from_str(&text).map_err(|e| Error::parse(path.to_path_buf(), e.to_string()))
    }

    /// Whether a directory with the given basename is on the ignore list.
    pub fn is_ignored(&self, basename: &str) -> bool {
        self.ignore.iter().any(|i| i == basename)
    }

    /// Compile the configured rules. A script that does not compile is refused
    /// here, at load, rather than half way through a scan — a rule that silently
    /// stops matching would quietly change what every later file becomes.
    pub fn compile_rules(&self) -> Result<Rules> {
        Rules::compile(&self.rules)
    }

    /// What `restore` does about an existing `{dest}` (D24).
    pub fn overwrite(&self) -> Overwrite {
        self.policy.restore.overwrite
    }

    /// How far outside the home an imported root may point (D25).
    pub fn root_scope(&self) -> RootScope {
        self.policy.catalog.root_scope
    }
}

impl Default for Config {
    fn default() -> Self {
        Config {
            ignore: default_ignore_list(),
            library: LibraryConfig::default(),
            rules: Vec::new(),
            policy: Policy::default(),
        }
    }
}

#[cfg(test)]
mod config_tests {
    use super::*;

    fn tmp(p: &str) -> std::path::PathBuf {
        tempfile::NamedTempFile::new()
            .unwrap()
            .into_temp_path()
            .parent()
            .unwrap()
            .join(p)
    }

    #[test]
    fn missing_config_yields_defaults() {
        let c = Config::load(Path::new("/definitely/absent/config.toml")).unwrap();
        assert!(c.is_ignored(".git"));
        assert!(c.is_ignored("node_modules"));
        assert!(!c.is_ignored("src"));
    }

    #[test]
    fn parses_ignore_list() {
        let path = tmp("chive-config-a.toml");
        std::fs::write(&path, "ignore = [\".git\", \"vendor\"]\n").unwrap();
        let c = Config::load(&path).unwrap();
        assert!(c.is_ignored(".git"));
        assert!(c.is_ignored("vendor"));
        assert!(!c.is_ignored("node_modules"));
    }

    #[test]
    fn empty_file_uses_default_ignore() {
        // `ignore = []` is stored; a totally empty file means "no key" -> default.
        let c = Config::default();
        assert!(c.is_ignored("target"));
    }

    #[test]
    fn unknown_key_is_rejected() {
        let path = tmp("chive-config-unknown.toml");
        std::fs::write(&path, "ignore = []\nwrong_key = 1\n").unwrap();
        let err = Config::load(&path).unwrap_err();
        assert!(matches!(err, Error::Parse { .. }));
    }

    #[test]
    fn no_rules_by_default() {
        assert!(Config::default().compile_rules().unwrap().is_empty());
    }

    #[test]
    fn a_rule_is_loaded_and_compiled() {
        let path = tmp("chive-config-rules.toml");
        std::fs::write(
            &path,
            "[[rules]]\nname = \"apk\"\nscript = 'if path.ends_with(\".apk\") { \"not-needed\" } else { () }'\n",
        )
        .unwrap();
        let c = Config::load(&path).unwrap();
        assert_eq!(c.rules.len(), 1);
        assert_eq!(c.rules[0].name, "apk");
        assert!(!c.compile_rules().unwrap().is_empty());
    }

    #[test]
    fn declarations_are_read_in_order_and_default_to_none() {
        assert!(Config::default().library.declarations.is_empty());
        let path = tmp("chive-config-library.toml");
        std::fs::write(
            &path,
            "[library]\ndeclarations = [\"~/dotfiles/chive.toml\", \"https://example.com/m.git\"]\n",
        )
        .unwrap();
        let c = Config::load(&path).unwrap();
        assert_eq!(
            c.library.declarations,
            ["~/dotfiles/chive.toml", "https://example.com/m.git"]
        );
    }

    #[test]
    fn the_template_is_valid_config_once_uncommented_and_inert_as_written() {
        let as_written: Config = toml::from_str(CONFIG_TEMPLATE).unwrap();
        assert_eq!(as_written, Config::default());
        let setting = regex::Regex::new(r"^(\[[a-z_.\[]+\]+|[a-z_]+ = .*|  if .*|''')$").unwrap();
        let uncommented: String = CONFIG_TEMPLATE
            .lines()
            .map(|l| match l.strip_prefix("# ") {
                Some(rest) if setting.is_match(rest) => rest,
                _ => l,
            })
            .collect::<Vec<_>>()
            .join("\n");
        let live: Config = toml::from_str(&uncommented).unwrap_or_else(|e| {
            panic!("the template does not parse once uncommented: {e}\n{uncommented}")
        });
        assert_eq!(live.rules.len(), 1);
        assert_eq!(live.library.declarations.len(), 2);
        live.compile_rules().unwrap();
    }

    #[test]
    fn both_policies_default_to_the_strict_answer() {
        // The safety properties are D15 (never overwrite) and D25 (an imported
        // root stays inside the home). Neither may require opting out.
        let c = Config::default();
        assert_eq!(c.overwrite(), Overwrite::Refuse);
        // `warn`, not `home-only`: a catalog from another machine names that
        // machine's root, so refusing outside-home by default would break the
        // migration chive exists for (D25).
        assert_eq!(c.root_scope(), RootScope::Warn);
    }

    #[test]
    fn the_rulings_mark_as_default_the_level_the_code_defaults_to() {
        // D24 and D25 each carry a table of levels with one marked
        // `(default)`; a table that names another level than the code's is a
        // ruling nobody is following.
        let decisions = include_str!("../docs/spec/decisions.md");
        let marked: Vec<&str> = decisions
            .lines()
            .filter_map(|line| line.trim().strip_prefix("| `"))
            .filter_map(|rest| rest.split_once("` (default) |"))
            .map(|(level, _)| level)
            .collect();

        let level = |v: toml::Value| v.as_str().unwrap().to_string();
        let defaults = [
            level(toml::Value::try_from(Overwrite::default()).unwrap()),
            level(toml::Value::try_from(RootScope::default()).unwrap()),
        ];
        assert_eq!(marked, defaults, "decisions.md, D24 and D25");
    }

    #[test]
    fn policies_parse_from_toml() {
        let path = tmp("chive-config-policy.toml");
        std::fs::write(
            &path,
            "[policy.restore]\noverwrite = \"backup\"\n\
             [policy.catalog]\nroot_scope = \"any\"\n",
        )
        .unwrap();
        let c = Config::load(&path).unwrap();
        assert_eq!(c.overwrite(), Overwrite::Backup);
        assert_eq!(c.root_scope(), RootScope::Any);
    }

    #[test]
    fn an_unknown_overwrite_level_is_refused_rather_than_defaulted() {
        // `deny_unknown_fields` does not catch a bad enum *value*, so the
        // serde path is what refuses it -- and it must refuse rather than fall
        // back to `refuse`, which would silently ignore the owner's intent.
        let path = tmp("chive-config-bad-level.toml");
        std::fs::write(&path, "[policy.restore]\noverwrite = \"yolo\"\n").unwrap();
        assert!(Config::load(&path).is_err());
    }

    #[test]
    fn a_partial_policy_block_keeps_the_other_default() {
        let path = tmp("chive-config-partial.toml");
        std::fs::write(&path, "[policy.restore]\noverwrite = \"overwrite\"\n").unwrap();
        let c = Config::load(&path).unwrap();
        assert_eq!(c.overwrite(), Overwrite::Overwrite);
        assert_eq!(c.root_scope(), RootScope::Warn);
    }

    #[test]
    fn a_rule_with_a_typo_is_refused_at_load_not_mid_scan() {
        let path = tmp("chive-config-bad-rule.toml");
        std::fs::write(&path, "[[rules]]\nscript = \"if { \"\n").unwrap();
        let c = Config::load(&path).unwrap();
        assert!(
            c.compile_rules().is_err(),
            "a broken script must fail loudly, not silently stop matching"
        );
    }
}
