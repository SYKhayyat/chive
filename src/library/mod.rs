//! The recipe library: named ways to rebuild a file, declared as data.
//!
//! A catalog entry refers to a recipe here by name and supplies arguments. The
//! command is produced by [`resolve`] on the machine that restores.

pub mod resolve;
pub mod source;
pub mod template;

use std::collections::{BTreeMap, BTreeSet};

use regex::Regex;
use serde::Deserialize;

use crate::catalog::escape_reason;
use crate::error::{Error, Result};
use crate::model::{Category, RecipeCall};

pub use resolve::{Command, Machine, Place, Resolved};

pub const BUILTIN_ORIGIN: &str = "built in";

#[derive(Debug, Clone, Copy, PartialEq, Eq, Deserialize)]
#[serde(rename_all = "lowercase")]
pub enum Os {
    Linux,
    MacOs,
    Windows,
}

impl Os {
    pub fn current() -> Os {
        if cfg!(target_os = "macos") {
            Os::MacOs
        } else if cfg!(target_os = "windows") {
            Os::Windows
        } else {
            Os::Linux
        }
    }

    pub fn as_str(self) -> &'static str {
        match self {
            Os::Linux => "linux",
            Os::MacOs => "macos",
            Os::Windows => "windows",
        }
    }
}

/// An empty list means every OS.
pub fn os_matches(list: &[Os], os: Os) -> bool {
    list.is_empty() || list.contains(&os)
}

/// The evidence a scan can gather by itself. A recipe row names one to be
/// proposed without the owner; the gathering is code, the binding is data.
#[derive(Debug, Clone, Copy, PartialEq, Eq, Deserialize)]
#[serde(rename_all = "lowercase")]
pub enum Guess {
    Package,
    Git,
    Symlink,
}

#[derive(Debug, Clone, Deserialize)]
#[serde(deny_unknown_fields)]
pub struct Step {
    pub run: Vec<String>,
    /// Checked when the plan is made: the step is left out if this path is
    /// already there.
    #[serde(default)]
    pub unless_exists: Option<String>,
    /// Checked when the step's turn comes: it is skipped if an earlier command
    /// of the same restore already put the file in place.
    #[serde(default)]
    pub if_still_missing: bool,
}

#[derive(Debug, Clone, Deserialize)]
#[serde(deny_unknown_fields)]
pub struct Variant {
    #[serde(default)]
    pub os: Vec<Os>,
    #[serde(default)]
    pub needs: Vec<String>,
    #[serde(default)]
    pub when: BTreeMap<String, String>,
    /// The steps change the system and must run as root. Where chive is not
    /// root already, each is run through `sudo`, which is then needed too.
    #[serde(default)]
    pub root: bool,
    pub steps: Vec<Step>,
    /// Argument values that move this variant ahead of its equals. Set for
    /// manager variants, so the manager that found a package is tried first.
    #[serde(skip)]
    pub prefer: BTreeMap<String, String>,
    #[serde(skip)]
    pub label: String,
}

#[derive(Debug, Clone, Deserialize)]
#[serde(deny_unknown_fields)]
pub struct Recipe {
    pub name: String,
    #[serde(default)]
    pub about: String,
    #[serde(default)]
    pub guess: Option<Guess>,
    #[serde(default)]
    pub args: Vec<String>,
    #[serde(default)]
    pub optional: Vec<String>,
    #[serde(default)]
    pub inside_root: Vec<String>,
    #[serde(default)]
    pub relative: Vec<String>,
    #[serde(default)]
    pub shell_args: Vec<String>,
    #[serde(default)]
    pub owner_only: bool,
    #[serde(default)]
    pub category: Option<Category>,
    #[serde(default, rename = "variant")]
    pub variants: Vec<Variant>,
    #[serde(skip)]
    pub origin: String,
}

impl Recipe {
    pub fn knows_arg(&self, name: &str) -> bool {
        self.args.iter().chain(&self.optional).any(|a| a == name)
    }
}

#[derive(Debug, Clone, Deserialize)]
#[serde(deny_unknown_fields)]
pub struct Manager {
    pub name: String,
    #[serde(default)]
    kind: Option<String>,
    #[serde(default)]
    pub os: Vec<Os>,
    #[serde(default = "install_package")]
    pub recipe: String,
    pub install: Vec<String>,
    /// argv run after `install` when the file is still missing: a manager
    /// that finds the package already installed has not put a deleted file
    /// back.
    #[serde(default)]
    pub repair: Option<Vec<String>>,
    /// `install` and `repair` must run as root.
    #[serde(default)]
    pub root: bool,
    #[serde(default)]
    needs: Vec<String>,
    #[serde(default)]
    pub probe: Option<Vec<String>>,
    #[serde(default)]
    pub name_match: Option<String>,
    #[serde(default)]
    pub owns_path: Option<String>,
    #[serde(default)]
    pub inventory: Option<Vec<String>>,
    #[serde(default)]
    pub inventory_package: Option<String>,
    #[serde(default)]
    pub inventory_file: Option<String>,
    #[serde(default)]
    pub inventory_path: Option<String>,
    #[serde(default)]
    pub territory: Vec<String>,
    /// argv listing the files of `{package}` that differ from what it ships.
    #[serde(default)]
    pub changed: Option<Vec<String>>,
    /// Regex; capture 1 of a line of `changed`'s output is such a file.
    #[serde(default)]
    pub changed_match: Option<String>,
    /// argv listing the packages the owner installed on purpose.
    #[serde(default)]
    pub list: Option<Vec<String>>,
    /// Regex; capture 1 of a line of `list`'s output is such a package.
    #[serde(default)]
    pub list_match: Option<String>,
    #[serde(skip)]
    pub origin: String,
}

fn install_package() -> String {
    "install-package".to_string()
}

impl Manager {
    pub fn kind(&self) -> &str {
        self.kind.as_deref().unwrap_or(&self.name)
    }

    pub fn needs(&self) -> Vec<String> {
        if !self.needs.is_empty() {
            return self.needs.clone();
        }
        let mut programs: Vec<String> = Vec::new();
        for argv in std::iter::once(&self.install).chain(&self.repair) {
            match argv.first() {
                Some(program) if !programs.contains(program) => programs.push(program.clone()),
                _ => {}
            }
        }
        programs
    }

    /// The program a scan must find on PATH before asking this manager
    /// anything, or `None` when it answers from the path alone.
    pub fn probe_program(&self) -> Option<&str> {
        self.probe
            .as_ref()
            .or(self.inventory.as_ref())
            .and_then(|argv| argv.first())
            .map(String::as_str)
    }

    fn as_variant(&self) -> Variant {
        Variant {
            os: self.os.clone(),
            needs: self.needs(),
            when: [("kind".to_string(), self.kind().to_string())]
                .into_iter()
                .collect(),
            root: self.root,
            steps: std::iter::once((&self.install, false))
                .chain(self.repair.iter().map(|argv| (argv, true)))
                .map(|(argv, if_still_missing)| Step {
                    run: argv.clone(),
                    unless_exists: None,
                    if_still_missing,
                })
                .collect(),
            prefer: [("manager".to_string(), self.name.clone())]
                .into_iter()
                .collect(),
            label: self.name.clone(),
        }
    }
}

/// A `[[backup]]` row: the owner's written word that `path`, or every file
/// below it where it is a folder, is backed up by this recipe call.
#[derive(Debug, Clone, PartialEq, Eq)]
pub struct Binding {
    pub call: RecipeCall,
    pub from: String,
}

#[derive(Debug, Deserialize)]
#[serde(deny_unknown_fields)]
struct BindingRow {
    path: String,
    recipe: String,
    #[serde(default)]
    args: BTreeMap<String, String>,
}

#[derive(Debug, Deserialize)]
#[serde(deny_unknown_fields)]
struct Doc {
    #[serde(default)]
    recipe: Vec<Recipe>,
    #[serde(default)]
    manager: Vec<Manager>,
    #[serde(default)]
    backup: Vec<BindingRow>,
}

#[derive(Debug, Clone, Default)]
pub struct Library {
    recipes: Vec<Recipe>,
    managers: Vec<Manager>,
    bindings: BTreeMap<String, Binding>,
    /// Every file read after the built-in set, in the order it was applied.
    sources: Vec<String>,
}

impl Library {
    pub fn builtin() -> Result<Library> {
        let mut lib = Library::default();
        lib.merge(include_str!("builtin.toml"), BUILTIN_ORIGIN)?;
        lib.sources.clear();
        lib.check()?;
        Ok(lib)
    }

    /// Read one library file over what is already here. A row whose `name` is
    /// already taken replaces that row in place, keeping its position, so a
    /// correction cannot be outranked by the row it corrects.
    ///
    /// Call [`Library::check`] once every file is in: rows may refer to rows a
    /// later file supplies.
    pub fn merge(&mut self, text: &str, origin: &str) -> Result<()> {
        let doc: Doc =
            toml::from_str(text).map_err(|e| Error::parse(origin.into(), e.to_string()))?;
        let bad = |what: String| Error::Library(format!("{origin}: {what}"));

        let mut seen = BTreeSet::new();
        for mut row in doc.recipe {
            if !seen.insert(row.name.clone()) {
                return Err(bad(format!("two recipes are named `{}`", row.name)));
            }
            check_recipe_row(&row).map_err(&bad)?;
            row.origin = origin.to_string();
            for (i, v) in row.variants.iter_mut().enumerate() {
                v.label = format!("variant {}", i + 1);
            }
            match self.recipes.iter_mut().find(|r| r.name == row.name) {
                Some(slot) => *slot = row,
                None => self.recipes.push(row),
            }
        }

        let mut seen = BTreeSet::new();
        for mut row in doc.manager {
            if !seen.insert(row.name.clone()) {
                return Err(bad(format!("two managers are named `{}`", row.name)));
            }
            check_manager_row(&row).map_err(&bad)?;
            row.origin = origin.to_string();
            match self.managers.iter_mut().find(|m| m.name == row.name) {
                Some(slot) => *slot = row,
                None => self.managers.push(row),
            }
        }

        for row in doc.backup {
            if let Some(why) = escape_reason(&row.path) {
                return Err(bad(format!(
                    "[[backup]] path {:?} escapes the scan root: {why}",
                    row.path
                )));
            }
            self.bindings.insert(
                row.path,
                Binding {
                    call: RecipeCall {
                        recipe: row.recipe,
                        args: row.args,
                    },
                    from: origin.to_string(),
                },
            );
        }
        self.sources.push(origin.to_string());
        Ok(())
    }

    /// The checks that need the whole library: every reference must land.
    pub fn check(&self) -> Result<()> {
        for m in &self.managers {
            let Some(recipe) = self.recipe(&m.recipe) else {
                return Err(Error::Library(format!(
                    "{}: manager `{}` is a variant of recipe `{}`, which is not in the library",
                    m.origin, m.name, m.recipe
                )));
            };
            for arg in ["package", "kind", "manager"] {
                if !recipe.knows_arg(arg) {
                    return Err(Error::Library(format!(
                        "{}: manager `{}` supplies `{arg}` to recipe `{}`, which takes no such argument",
                        m.origin, m.name, m.recipe
                    )));
                }
            }
        }
        for (path, b) in &self.bindings {
            let Some(recipe) = self.recipe(&b.call.recipe) else {
                return Err(Error::Library(format!(
                    "{}: [[backup]] for {path:?} calls recipe `{}`, which is not in the library",
                    b.from, b.call.recipe
                )));
            };
            if let Some(why) = call_mismatch(recipe, &b.call) {
                return Err(Error::Library(format!(
                    "{}: [[backup]] for {path:?}: {why}",
                    b.from
                )));
            }
        }
        Ok(())
    }

    pub fn recipes(&self) -> &[Recipe] {
        &self.recipes
    }

    pub fn recipe(&self, name: &str) -> Option<&Recipe> {
        self.recipes.iter().find(|r| r.name == name)
    }

    pub fn managers(&self) -> &[Manager] {
        &self.managers
    }

    /// The recipe that installs what the manager `name` lists.
    pub fn package_recipe(&self, name: &str) -> String {
        self.managers
            .iter()
            .find(|m| m.name == name)
            .map(|m| m.recipe.clone())
            .unwrap_or_else(install_package)
    }

    pub fn bindings(&self) -> &BTreeMap<String, Binding> {
        &self.bindings
    }

    /// The `[[backup]]` row that speaks for `path`, with the path it names:
    /// the row for the path itself, and failing that the one for the nearest
    /// folder above it.
    pub fn binding_for(&self, path: &str) -> Option<(&str, &Binding)> {
        let mut at = path;
        loop {
            if let Some((named, binding)) = self.bindings.get_key_value(at) {
                return Some((named.as_str(), binding));
            }
            at = at.rsplit_once('/')?.0;
        }
    }

    pub fn sources(&self) -> &[String] {
        &self.sources
    }

    /// The recipes a scan may propose by itself, in the order they are asked.
    pub fn ladder(&self) -> Vec<(&Recipe, Guess)> {
        self.recipes
            .iter()
            .filter_map(|r| r.guess.map(|g| (r, g)))
            .collect()
    }

    /// Every way to carry `recipe` out: its own variants, then one per manager
    /// that names it.
    pub fn variants_of(&self, recipe: &Recipe) -> Vec<Variant> {
        recipe
            .variants
            .iter()
            .cloned()
            .chain(
                self.managers
                    .iter()
                    .filter(|m| m.recipe == recipe.name)
                    .map(Manager::as_variant),
            )
            .collect()
    }

    /// Where `recipe` sits in the library, for ordering a plan: packages before
    /// repositories before links before the owner's own commands.
    pub fn position(&self, recipe: &str) -> usize {
        self.recipes
            .iter()
            .position(|r| r.name == recipe)
            .unwrap_or(usize::MAX)
    }
}

/// Why `call` cannot be a call of `recipe`, as far as its arguments go.
pub fn call_mismatch(recipe: &Recipe, call: &RecipeCall) -> Option<String> {
    for required in &recipe.args {
        if !call.args.contains_key(required) {
            return Some(format!(
                "`{}` needs the argument `{required}`, which is missing",
                recipe.name
            ));
        }
    }
    for given in call.args.keys() {
        if !recipe.knows_arg(given) {
            return Some(format!(
                "`{}` takes no argument `{given}` (it takes: {})",
                recipe.name,
                recipe
                    .args
                    .iter()
                    .chain(&recipe.optional)
                    .cloned()
                    .collect::<Vec<_>>()
                    .join(", ")
            ));
        }
    }
    None
}

fn check_name(what: &str, name: &str) -> std::result::Result<(), String> {
    let ok = !name.is_empty()
        && name
            .chars()
            .all(|c| c.is_ascii_lowercase() || c.is_ascii_digit() || c == '-' || c == '_');
    if ok {
        Ok(())
    } else {
        Err(format!(
            "{what} name {name:?} must be lowercase letters, digits, `-` or `_`"
        ))
    }
}

fn check_recipe_row(r: &Recipe) -> std::result::Result<(), String> {
    check_name("recipe", &r.name)?;
    let at = |what: String| format!("recipe `{}`: {what}", r.name);
    for arg in r.args.iter().chain(&r.optional) {
        check_name("argument", arg).map_err(&at)?;
        if template::BUILTINS.contains(&arg.as_str()) {
            return Err(at(format!("`{arg}` is chive's own token, not an argument")));
        }
    }
    for (list, field) in [
        (&r.inside_root, "inside_root"),
        (&r.relative, "relative"),
        (&r.shell_args, "shell_args"),
    ] {
        for arg in list {
            if !r.knows_arg(arg) {
                return Err(at(format!(
                    "`{field}` names `{arg}`, which is not an argument"
                )));
            }
        }
    }
    for (i, v) in r.variants.iter().enumerate() {
        let at = |what: String| format!("recipe `{}`, variant {}: {what}", r.name, i + 1);
        if v.steps.is_empty() {
            return Err(at("has no steps".into()));
        }
        for key in v.when.keys() {
            if !r.knows_arg(key) {
                return Err(at(format!(
                    "`when` names `{key}`, which is not an argument"
                )));
            }
        }
        for step in &v.steps {
            if step.run.is_empty() || step.run[0].is_empty() {
                return Err(at("a step runs nothing".into()));
            }
            for text in step.run.iter().chain(step.unless_exists.as_ref()) {
                for token in template::tokens(text) {
                    if !template::BUILTINS.contains(&token) && !r.knows_arg(token) {
                        return Err(at(format!(
                            "`{{{token}}}` is neither an argument of the recipe nor one of {{dest}}, {{root}}, {{home}}, {{path}}"
                        )));
                    }
                }
            }
        }
    }
    Ok(())
}

fn check_manager_row(m: &Manager) -> std::result::Result<(), String> {
    check_name("manager", &m.name)?;
    let at = |what: String| format!("manager `{}`: {what}", m.name);
    if m.install.is_empty() || m.install[0].is_empty() {
        return Err(at("`install` is empty".into()));
    }
    if m.repair
        .as_ref()
        .is_some_and(|argv| argv.is_empty() || argv[0].is_empty())
    {
        return Err(at("`repair` is empty".into()));
    }
    for (field, argv) in
        std::iter::once(("install", &m.install)).chain(m.repair.iter().map(|argv| ("repair", argv)))
    {
        for token in argv.iter().flat_map(|text| template::tokens(text)) {
            if token != "package" {
                return Err(at(format!(
                    "`{field}` names `{{{token}}}`; the only token there is {{package}}"
                )));
            }
        }
    }
    let ways = [
        m.probe.is_some(),
        m.owns_path.is_some(),
        m.inventory.is_some(),
    ]
    .into_iter()
    .filter(|w| *w)
    .count();
    if ways > 1 {
        return Err(at(
            "answers ownership more than one way; keep one of `probe`, `owns_path`, `inventory`"
                .into(),
        ));
    }
    let regex = |field: &str, pattern: &Option<String>| match pattern {
        Some(p) => Regex::new(&p.replace("{home}", "/home"))
            .map(|_| ())
            .map_err(|e| at(format!("`{field}` is not a regex: {e}"))),
        None => Ok(()),
    };
    regex("name_match", &m.name_match)?;
    regex("owns_path", &m.owns_path)?;
    regex("inventory_package", &m.inventory_package)?;
    regex("inventory_file", &m.inventory_file)?;
    if let Some(argv) = &m.probe {
        if argv.is_empty() || m.name_match.is_none() {
            return Err(at("`probe` needs a program and a `name_match`".into()));
        }
    } else if m.name_match.is_some() {
        return Err(at("`name_match` has no `probe` to read".into()));
    }
    if let Some(argv) = &m.inventory {
        if argv.is_empty() || m.inventory_file.is_none() || m.inventory_path.is_none() {
            return Err(at(
                "`inventory` needs a program, an `inventory_file` and an `inventory_path`".into(),
            ));
        }
    } else if m.inventory_package.is_some()
        || m.inventory_file.is_some()
        || m.inventory_path.is_some()
    {
        return Err(at("`inventory_*` has no `inventory` to read".into()));
    }
    regex("changed_match", &m.changed_match)?;
    regex("list_match", &m.list_match)?;
    for (field, argv, pattern) in [
        ("changed", &m.changed, &m.changed_match),
        ("list", &m.list, &m.list_match),
    ] {
        match (argv, pattern) {
            (None, None) => {}
            (Some(argv), Some(_)) if !argv.is_empty() => {}
            _ => {
                return Err(at(format!(
                    "`{field}` needs a program and a `{field}_match`, and neither stands alone"
                )));
            }
        }
    }
    Ok(())
}

#[cfg(test)]
mod library_tests {
    use super::*;

    #[test]
    fn the_built_in_library_loads_and_ships_four_recipes() {
        let lib = Library::builtin().unwrap();
        let names: Vec<_> = lib.recipes().iter().map(|r| r.name.as_str()).collect();
        assert_eq!(
            names,
            ["install-package", "checkout-repo", "relink", "run-command"]
        );
    }

    #[test]
    fn the_spec_names_the_managers_of_each_kind_as_the_rows_do() {
        let spec = include_str!("../../docs/spec/target-state.md").replace('\n', " ");
        let named_between = |opens: &str, closes: &str| -> Vec<String> {
            let upto = spec.split_once(closes).expect(closes).0;
            let sentence = upto.rsplit_once(opens).expect(opens).1;
            sentence
                .split('`')
                .skip(1)
                .step_by(2)
                .map(str::to_string)
                .collect()
        };
        let lib = Library::builtin().unwrap();
        let rows = |shared: bool| -> Vec<&str> {
            lib.managers()
                .iter()
                .filter(|m| (m.kind() == "system") == shared)
                .map(|m| m.name.as_str())
                .collect()
        };
        assert_eq!(
            named_between("by a different manager. ", " share the kind `system`"),
            rows(true)
        );
        assert_eq!(
            named_between("the one that found it. ", " are kinds of their own"),
            rows(false)
        );
        for own in lib.managers().iter().filter(|m| m.kind() != "system") {
            assert_eq!(own.kind(), own.name);
        }
    }

    #[test]
    fn the_ladder_is_the_order_of_the_rows() {
        let lib = Library::builtin().unwrap();
        let ladder: Vec<_> = lib
            .ladder()
            .into_iter()
            .map(|(r, g)| (r.name.as_str(), g))
            .collect();
        assert_eq!(
            ladder,
            [
                ("install-package", Guess::Package),
                ("checkout-repo", Guess::Git),
                ("relink", Guess::Symlink),
            ]
        );
    }

    #[test]
    fn a_new_manager_is_a_row_and_becomes_a_variant_of_its_recipe() {
        let mut lib = Library::builtin().unwrap();
        lib.merge(
            "[[manager]]\nname = \"corp\"\nkind = \"system\"\ninstall = [\"corp-get\", \"{package}\"]\n",
            "corp.toml",
        )
        .unwrap();
        lib.check().unwrap();
        let install = lib.recipe("install-package").unwrap();
        let corp = lib
            .variants_of(install)
            .into_iter()
            .find(|v| v.label == "corp")
            .expect("the row is a variant");
        assert_eq!(corp.needs, ["corp-get"]);
        assert_eq!(corp.when["kind"], "system");
        assert_eq!(corp.prefer["manager"], "corp");
    }

    #[test]
    fn a_row_with_a_taken_name_replaces_it_in_place() {
        let mut lib = Library::builtin().unwrap();
        let before = lib.managers().iter().position(|m| m.name == "apk").unwrap();
        lib.merge(
            "[[manager]]\nname = \"apk\"\nkind = \"system\"\ninstall = [\"apk\", \"add\", \"{package}\"]\n",
            "fix.toml",
        )
        .unwrap();
        let after = lib.managers().iter().position(|m| m.name == "apk").unwrap();
        assert_eq!(before, after);
        assert_eq!(lib.managers()[after].origin, "fix.toml");
        assert_eq!(lib.managers()[after].install, ["apk", "add", "{package}"]);
        assert_eq!(lib.sources(), ["fix.toml"]);
    }

    #[test]
    fn an_incoherent_row_is_refused_when_it_is_read() {
        for (row, why) in [
            (
                "[[manager]]\nname = \"x\"\ninstall = []\n",
                "an empty install",
            ),
            (
                "[[manager]]\nname = \"x\"\ninstall = [\"x\"]\nprobe = [\"x\", \"{abs}\"]\n",
                "a probe with no name_match",
            ),
            (
                "[[manager]]\nname = \"x\"\ninstall = [\"x\"]\nname_match = \"(\"\nprobe = [\"x\"]\n",
                "a regex that does not compile",
            ),
            (
                "[[manager]]\nname = \"x\"\ninstall = [\"x\"]\nowns_path = \"^/a/([^/]+)\"\nprobe = [\"x\"]\nname_match = \"(.*)\"\n",
                "two ways of answering ownership",
            ),
            (
                "[[manager]]\nname = \"x\"\ninstall = [\"x\", \"{dest}\"]\n",
                "an install naming a token it is never given",
            ),
            (
                "[[manager]]\nname = \"x\"\ninstall = [\"x\"]\nbogus = 1\n",
                "an unknown key",
            ),
            (
                "[[recipe]]\nname = \"r\"\n[[recipe.variant]]\nsteps = [{ run = [\"x\", \"{nope}\"] }]\n",
                "a step naming an argument the recipe does not take",
            ),
            (
                "[[recipe]]\nname = \"r\"\nargs = [\"dest\"]\n",
                "an argument shadowing a built-in token",
            ),
            (
                "[[recipe]]\nname = \"r\"\n[[recipe.variant]]\nsteps = []\n",
                "a variant with no steps",
            ),
            (
                "[[recipe]]\nname = \"Bad Name\"\n",
                "a name that is not a name",
            ),
            (
                "[[backup]]\npath = \"../x\"\nrecipe = \"relink\"\nargs = { target = \"/t\" }\n",
                "a binding that escapes the root",
            ),
        ] {
            let mut lib = Library::builtin().unwrap();
            assert!(lib.merge(row, "t.toml").is_err(), "{why} must be refused");
        }
    }

    #[test]
    fn a_reference_that_lands_nowhere_is_refused_by_the_whole_library_check() {
        for (row, why) in [
            (
                "[[manager]]\nname = \"x\"\nrecipe = \"nope\"\ninstall = [\"x\"]\n",
                "a manager of a recipe that does not exist",
            ),
            (
                "[[manager]]\nname = \"x\"\nrecipe = \"relink\"\ninstall = [\"x\"]\n",
                "a manager of a recipe that takes no package",
            ),
            (
                "[[backup]]\npath = \"a\"\nrecipe = \"nope\"\n",
                "a binding to a recipe that does not exist",
            ),
            (
                "[[backup]]\npath = \"a\"\nrecipe = \"relink\"\n",
                "a binding missing a required argument",
            ),
            (
                "[[backup]]\npath = \"a\"\nrecipe = \"relink\"\nargs = { target = \"/t\", extra = \"1\" }\n",
                "a binding with an argument the recipe does not take",
            ),
        ] {
            let mut lib = Library::builtin().unwrap();
            lib.merge(row, "t.toml").unwrap();
            assert!(lib.check().is_err(), "{why} must be refused");
        }
    }

    #[test]
    fn a_later_binding_for_the_same_path_wins() {
        let mut lib = Library::builtin().unwrap();
        lib.merge(
            "[[backup]]\npath = \"a\"\nrecipe = \"relink\"\nargs = { target = \"/one\" }\n",
            "one.toml",
        )
        .unwrap();
        lib.merge(
            "[[backup]]\npath = \"a\"\nrecipe = \"relink\"\nargs = { target = \"/two\" }\n",
            "two.toml",
        )
        .unwrap();
        let b = &lib.bindings()["a"];
        assert_eq!(b.call.args["target"], "/two");
        assert_eq!(b.from, "two.toml");
    }

    #[test]
    fn a_binding_speaks_for_what_is_below_it_until_a_deeper_one_does() {
        let mut lib = Library::builtin().unwrap();
        for (path, target) in [("conf", "/folder"), ("conf/lisp/a.el", "/file")] {
            lib.merge(
                &format!(
                    "[[backup]]\npath = {path:?}\nrecipe = \"relink\"\nargs = {{ target = {target:?} }}\n"
                ),
                "t.toml",
            )
            .unwrap();
        }
        let named = |path: &str| lib.binding_for(path).map(|(at, _)| at);
        assert_eq!(named("conf"), Some("conf"));
        assert_eq!(named("conf/init.el"), Some("conf"));
        assert_eq!(named("conf/lisp/b.el"), Some("conf"));
        assert_eq!(named("conf/lisp/a.el"), Some("conf/lisp/a.el"));
        assert_eq!(
            named("confetti"),
            None,
            "a name that merely starts the same"
        );
    }
}
