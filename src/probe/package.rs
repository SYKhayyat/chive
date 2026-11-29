//! "Which package owns this file?" — asked of the managers the library
//! declares, in library order. The first one to name a package claims the file.
//!
//! Asking is best effort and never fatal: a manager whose program is missing or
//! whose answer cannot be read is passed over.

use std::cell::{OnceCell, RefCell};
use std::collections::{HashMap, HashSet};
use std::path::{Path, PathBuf};

use regex::Regex;

use super::Answer;
use crate::catalog::{Package, Skipped};
use crate::error::{Error, Result};
use crate::library::{Library, Manager, Os, os_matches};
use crate::model::RecipeCall;
use crate::runner::Runner;

/// A directory a manager keeps files under. A file anywhere else is never
/// asked about: that is one string comparison in place of one process.
struct Territory(PathBuf);

impl Territory {
    fn holds(&self, abs: &Path) -> bool {
        abs.starts_with(&self.0)
    }
}

enum Way {
    Probe {
        argv: Vec<String>,
        name_match: Regex,
    },
    OwnsPath(Regex),
    Inventory {
        argv: Vec<String>,
        package: Option<Regex>,
        file: Regex,
        /// With `{home}` already filled; `{file}` still to fill.
        path: String,
        listed: OnceCell<HashMap<PathBuf, String>>,
    },
}

/// How a manager says which of a package's files no longer match what the
/// package ships. Asked once per package.
struct Verify {
    argv: Vec<String>,
    changed: Regex,
    installed: bool,
    seen: RefCell<HashMap<String, HashSet<PathBuf>>>,
}

struct Asker {
    name: String,
    kind: String,
    way: Way,
    territory: Vec<Territory>,
    /// Whether the program this manager answers through is on PATH. Looked up
    /// once per scan, never per file.
    installed: bool,
    verify: Option<Verify>,
}

pub struct PackageProber<'a> {
    recipe: String,
    runner: &'a dyn Runner,
    askers: Vec<Asker>,
}

impl<'a> PackageProber<'a> {
    /// The managers that are variants of `recipe` and valid on `os`.
    pub fn new(
        library: &Library,
        recipe: &str,
        runner: &'a dyn Runner,
        home: Option<&Path>,
        os: Os,
    ) -> Result<Self> {
        let mut askers = Vec::new();
        for m in library.managers() {
            if m.recipe != recipe || !os_matches(&m.os, os) {
                continue;
            }
            if let Some(asker) = compile(m, runner, home)? {
                askers.push(asker);
            }
        }
        Ok(PackageProber {
            recipe: recipe.to_string(),
            runner,
            askers,
        })
    }

    /// `here` is whether the file is on disk. One that is not cannot have been
    /// edited, so the only question is which package would put it back.
    pub fn ask(&self, abs: &Path, here: bool) -> Answer {
        let mut asked: Vec<&str> = Vec::new();
        let mut not_installed: Vec<&str> = Vec::new();
        for a in &self.askers {
            if !a.territory.is_empty() && !a.territory.iter().any(|t| t.holds(abs)) {
                continue;
            }
            let package = match &a.way {
                Way::OwnsPath(re) => capture(re, &abs.to_string_lossy()),
                _ if !a.installed => {
                    not_installed.push(&a.name);
                    None
                }
                Way::Probe { argv, name_match } => {
                    asked.push(&a.name);
                    self.probe(argv, name_match, abs)
                }
                Way::Inventory {
                    argv,
                    package,
                    file,
                    path,
                    listed,
                } => {
                    asked.push(&a.name);
                    listed
                        .get_or_init(|| self.inventory(argv, package.as_ref(), file, path))
                        .get(abs)
                        .cloned()
                }
            };
            if let Some(package) = package {
                if here && self.differs_from_shipped(a, &package, abs) {
                    return Answer::Decline(format!(
                        "the package {package} ({}) owns it, but it differs from what the \
                         package ships: installing {package} again would not bring this \
                         file back as it is",
                        a.name
                    ));
                }
                return Answer::Claim(RecipeCall::new(
                    &self.recipe,
                    [
                        ("package", package),
                        ("kind", a.kind.clone()),
                        ("manager", a.name.clone()),
                    ],
                ));
            }
        }
        Answer::Decline(if !asked.is_empty() {
            format!("no package owns it (asked {})", asked.join(", "))
        } else if !not_installed.is_empty() {
            format!(
                "{} could own a file here, but {} not installed to ask",
                not_installed.join(", "),
                if not_installed.len() == 1 {
                    "is"
                } else {
                    "are"
                }
            )
        } else {
            "no package manager keeps files in a place like this".to_string()
        })
    }

    fn differs_from_shipped(&self, asker: &Asker, package: &str, abs: &Path) -> bool {
        let Some(verify) = asker.verify.as_ref().filter(|v| v.installed) else {
            return false;
        };
        if !verify.seen.borrow().contains_key(package) {
            let argv: Vec<String> = verify
                .argv
                .iter()
                .map(|a| a.replace("{package}", package))
                .collect();
            // No success check: `rpm -V` exits non-zero exactly when it has
            // something to report.
            let changed = match self.runner.run(&argv) {
                Ok(out) => out
                    .stdout
                    .lines()
                    .filter_map(|line| capture(&verify.changed, line))
                    .map(PathBuf::from)
                    .collect(),
                Err(_) => HashSet::new(),
            };
            verify
                .seen
                .borrow_mut()
                .insert(package.to_string(), changed);
        }
        verify
            .seen
            .borrow()
            .get(package)
            .is_some_and(|changed| changed.contains(abs))
    }

    fn probe(&self, argv: &[String], name_match: &Regex, abs: &Path) -> Option<String> {
        let abs = abs.to_string_lossy();
        let argv: Vec<String> = argv.iter().map(|a| a.replace("{abs}", &abs)).collect();
        let out = self.runner.run(&argv).ok()?;
        if !out.success() {
            return None;
        }
        // Probes end their answer with a newline; an anchored regex is written
        // against the line.
        capture(name_match, out.stdout.trim())
    }

    fn inventory(
        &self,
        argv: &[String],
        package: Option<&Regex>,
        file: &Regex,
        path: &str,
    ) -> HashMap<PathBuf, String> {
        let mut owned = HashMap::new();
        let Ok(out) = self.runner.run(argv) else {
            return owned;
        };
        if !out.success() {
            return owned;
        }
        let mut current: Option<String> = None;
        for line in out.stdout.lines() {
            if let Some(name) = package.and_then(|re| capture(re, line)) {
                current = Some(name);
            } else if let Some(f) = capture(file, line) {
                if let Some(pkg) = &current {
                    owned.insert(PathBuf::from(path.replace("{file}", &f)), pkg.clone());
                }
            } else {
                // A line that is neither ends the package above it: its files
                // must not be credited to whatever came before.
                current = None;
            }
        }
        owned
    }
}

/// What the managers on this machine said was installed, and which of them
/// could not say.
#[derive(Debug, Default)]
pub struct Inventory {
    pub packages: Vec<Package>,
    /// A manager that is here and whose list could not be read. Its packages
    /// are missing from the archive, which is not the same as there being
    /// none.
    pub unread: Vec<Skipped>,
}

/// The packages the owner installed on purpose, as each manager on this
/// machine lists them. A manager that is not installed contributes nothing;
/// one that is installed and cannot be read is named.
pub fn inventory(library: &Library, runner: &dyn Runner, os: Os) -> Result<Inventory> {
    let mut found = Inventory::default();
    for m in library.managers() {
        let (Some(argv), Some(pattern)) = (&m.list, &m.list_match) else {
            continue;
        };
        if !os_matches(&m.os, os) || !argv.first().is_some_and(|p| runner.has_program(p)) {
            continue;
        }
        let listed = Regex::new(pattern).map_err(|e| {
            Error::Library(format!(
                "manager `{}`: {pattern:?} is not a regex: {e}",
                m.name
            ))
        })?;
        let failure = match runner.run(argv) {
            Ok(out) if out.success() => {
                found.packages.extend(listed_in(&out.stdout, &listed, m));
                continue;
            }
            Ok(out) => out
                .stderr
                .lines()
                .rev()
                .find(|l| !l.trim().is_empty())
                .unwrap_or("it failed without saying why")
                .trim()
                .to_string(),
            Err(e) => e.to_string(),
        };
        if absent(&failure) {
            continue;
        }
        found.unread.push(Skipped {
            path: format!("the packages {} installed", m.name),
            why: format!("`{}` could not list them: {failure}", argv.join(" ")),
        });
    }
    Ok(found)
}

/// Whether a manager's own listing said it is not here at all.
///
/// A row can name a command that is there on every machine (`cat`, `sh`) and
/// read a file that only one distribution has. When that file, or the command
/// itself, is missing, the manager is simply not installed on this machine: it
/// has no packages to contribute, and nothing was lost, so it is not named as
/// unread. A command that ran and failed for any other reason still is.
fn absent(failure: &str) -> bool {
    let said = failure.to_ascii_lowercase();
    said.contains("no such file or directory")
        || said.contains("command not found")
        || said.contains("not found")
}

fn listed_in<'a>(
    stdout: &'a str,
    listed: &'a Regex,
    m: &'a Manager,
) -> impl Iterator<Item = Package> + 'a {
    stdout
        .lines()
        .filter_map(move |line| capture(listed, line))
        .map(move |name| Package {
            name,
            kind: m.kind().to_string(),
            manager: m.name.clone(),
        })
}

fn capture(re: &Regex, text: &str) -> Option<String> {
    re.captures(text)
        .and_then(|c| c.get(1))
        .map(|m| m.as_str().trim().to_string())
        .filter(|s| !s.is_empty())
}

/// `None` when the row has no way of answering ownership (it only installs),
/// or when it needs a home directory and this machine does not name one.
fn compile(m: &Manager, runner: &dyn Runner, home: Option<&Path>) -> Result<Option<Asker>> {
    let regex = |pattern: &str| {
        Regex::new(pattern).map_err(|e| {
            Error::Library(format!(
                "manager `{}`: {pattern:?} is not a regex: {e}",
                m.name
            ))
        })
    };
    let needs_home = |text: &str| text.contains("{home}");
    let fill_home = |text: &str| match home {
        Some(h) => text.replace("{home}", &h.to_string_lossy()),
        None => text.to_string(),
    };

    let mut territory = Vec::new();
    for entry in &m.territory {
        if needs_home(entry) && home.is_none() {
            continue;
        }
        territory.push(Territory(PathBuf::from(fill_home(entry))));
    }
    if !m.territory.is_empty() && territory.is_empty() {
        return Ok(None);
    }

    let way = if let (Some(argv), Some(pattern)) = (&m.probe, &m.name_match) {
        Way::Probe {
            argv: argv.clone(),
            name_match: regex(pattern)?,
        }
    } else if let Some(pattern) = &m.owns_path {
        let pattern = match home {
            Some(h) => pattern.replace("{home}", &regex::escape(&h.to_string_lossy())),
            // No home: the alternative naming it can never match.
            None => pattern.replace("{home}", "\\x00"),
        };
        Way::OwnsPath(regex(&pattern)?)
    } else if let (Some(argv), Some(file), Some(path)) =
        (&m.inventory, &m.inventory_file, &m.inventory_path)
    {
        if needs_home(path) && home.is_none() {
            return Ok(None);
        }
        let path = fill_home(path);
        // An inventory names exact files, so everything outside the directory
        // it places them in is not this manager's to be asked about.
        if territory.is_empty() {
            territory.extend(
                Path::new(&path)
                    .parent()
                    .map(|dir| Territory(dir.to_path_buf())),
            );
        }
        Way::Inventory {
            argv: argv.clone(),
            package: m.inventory_package.as_deref().map(regex).transpose()?,
            file: regex(file)?,
            path,
            listed: OnceCell::new(),
        }
    } else {
        return Ok(None);
    };
    Ok(Some(Asker {
        name: m.name.clone(),
        kind: m.kind().to_string(),
        way,
        territory,
        installed: m.probe_program().is_none_or(|p| runner.has_program(p)),
        verify: match (&m.changed, &m.changed_match) {
            (Some(argv), Some(pattern)) => Some(Verify {
                installed: argv.first().is_some_and(|p| runner.has_program(p)),
                argv: argv.clone(),
                changed: regex(pattern)?,
                seen: RefCell::default(),
            }),
            _ => None,
        },
    }))
}

#[cfg(test)]
mod package_prober_tests {
    use super::*;
    use crate::runner::{Mock, Output};

    const HOME: &str = "/home/u";

    fn ask(mock: &Mock, os: Os, abs: &str) -> Answer {
        let lib = Library::builtin().unwrap();
        PackageProber::new(&lib, "install-package", mock, Some(Path::new(HOME)), os)
            .unwrap()
            .ask(Path::new(abs), true)
    }

    fn claim(answer: Answer) -> RecipeCall {
        match answer {
            Answer::Claim(call) => call,
            Answer::Decline(why) => panic!("declined: {why}"),
        }
    }

    fn decline(answer: Answer) -> String {
        match answer {
            Answer::Decline(why) => why,
            Answer::Claim(call) => panic!("claimed: {call}"),
        }
    }

    /// A manager program that prints `stdout` whatever it is asked.
    fn manager(program: &'static str, stdout: &'static str) -> Mock {
        let mut mock = Mock::with_programs(&[program]);
        mock.on_run(move |argv| {
            Some(if argv[0] == program {
                Output::ok(stdout)
            } else {
                Output::failed(1, "")
            })
        });
        mock
    }

    #[test]
    fn each_linux_manager_reads_the_package_out_of_what_the_real_tool_prints() {
        // The outputs are the documented formats of the real tools, newline
        // and all; a regex written against an imagined format fails here.
        for (program, stdout, name) in [
            ("dpkg", "coreutils: /usr/bin/ls\n", "dpkg"),
            (
                "pacman",
                "/usr/bin/ls is owned by coreutils 9.4-3\n",
                "pacman",
            ),
            ("rpm", "coreutils", "rpm"),
            ("dnf", "coreutils\n", "dnf"),
            ("apk", "/usr/bin/ls is owned by coreutils-9.4-r2\n", "apk"),
            (
                "xbps-query",
                "coreutils-9.4_1: /usr/bin/ls (regular file)\n",
                "xbps",
            ),
        ] {
            let call = claim(ask(&manager(program, stdout), Os::Linux, "/usr/bin/ls"));
            assert_eq!(call.recipe, "install-package", "{name}");
            assert_eq!(call.args["package"], "coreutils", "{name}");
            assert_eq!(call.args["kind"], "system", "{name}");
            assert_eq!(call.args["manager"], name);
        }
    }

    #[test]
    fn a_file_that_no_longer_matches_what_its_package_ships_is_not_claimed() {
        // `dpkg --verify` and `rpm -V` print one line per file that fails a
        // check: nine flags, an optional attribute letter, the path. The
        // third flag is `5` when the content differs; a line for a changed
        // mode or timestamp alone is not about content.
        for (program, verify) in [("dpkg", "dpkg"), ("rpm", "rpm")] {
            let mut mock = Mock::with_programs(&[program]);
            mock.on_run(move |argv| {
                let verifying = argv.iter().any(|a| a == "--verify" || a == "-V");
                Some(if verifying {
                    Output::failed(1, "").with_stdout(
                        "??5?????? c /etc/ssh/sshd_config\n\
                         .M.......   /usr/bin/ssh-agent\n\
                         missing     /usr/share/doc/openssh/README\n",
                    )
                } else if program == "dpkg" {
                    Output::ok("openssh: /x\n")
                } else {
                    Output::ok("openssh")
                })
            });
            let prober = PackageProber::new(
                &Library::builtin().unwrap(),
                "install-package",
                &mock,
                None,
                Os::Linux,
            )
            .unwrap();
            let why = decline(prober.ask(Path::new("/etc/ssh/sshd_config"), true));
            assert!(
                why.contains("differs from what the package ships"),
                "{verify}: {why}"
            );
            claim(prober.ask(Path::new("/usr/bin/ssh-agent"), true));
            claim(prober.ask(Path::new("/usr/bin/ssh"), true));
            // A file that is gone cannot have been edited: the package still
            // puts it back.
            claim(prober.ask(Path::new("/etc/ssh/sshd_config"), false));
            let verifies = mock
                .recorded()
                .iter()
                .filter(|c| c.contains("--verify") || c.contains(" -V "))
                .count();
            assert_eq!(verifies, 1, "{verify}: once per package");
        }
    }

    #[test]
    fn a_claim_names_the_package_and_never_a_command() {
        let call = claim(ask(
            &manager("dpkg", "ripgrep: /usr/bin/rg\n"),
            Os::Linux,
            "/usr/bin/rg",
        ));
        let stored = format!("{call}");
        assert!(!stored.contains("apt-get"), "{stored}");
        assert!(!stored.contains("sudo"), "{stored}");
    }

    #[test]
    fn a_config_file_a_package_owns_is_claimed_like_any_other_file_of_it() {
        let call = claim(ask(
            &manager("dpkg", "openssh-server: /etc/ssh/sshd_config\n"),
            Os::Linux,
            "/etc/ssh/sshd_config",
        ));
        assert_eq!(call.args["package"], "openssh-server");
    }

    #[test]
    fn homebrew_owns_what_is_under_any_of_its_cellars_without_running_anything() {
        let mock = Mock::default();
        for (path, os) in [
            ("/opt/homebrew/Cellar/jq/1.7.1/bin/jq", Os::MacOs),
            ("/usr/local/Cellar/jq/1.7.1/bin/jq", Os::MacOs),
            (
                "/home/linuxbrew/.linuxbrew/Cellar/jq/1.7.1/bin/jq",
                Os::Linux,
            ),
            ("/home/u/.linuxbrew/Cellar/jq/1.7.1/bin/jq", Os::Linux),
        ] {
            let call = claim(ask(&mock, os, path));
            assert_eq!(call.args["package"], "jq", "{path}");
            assert_eq!(call.args["manager"], "brew");
        }
        assert!(mock.recorded().is_empty());
        decline(ask(
            &mock,
            Os::MacOs,
            "/home/other/.linuxbrew/Cellar/jq/1/bin/jq",
        ));
    }

    #[test]
    fn cargo_owns_the_binaries_it_lists_under_the_home_directory() {
        // Verified against `cargo install --list` from cargo 1.100.
        let listing = "ripgrep v14.1.0:\n    rg\nhello-tool v0.1.0 (/private/tmp/hello-tool):\n    ht\nfd-find v10.2.0:\n    fd\n";
        let mut mock = Mock::with_programs(&["cargo"]);
        mock.on_run(move |argv| (argv[0] == "cargo").then(|| Output::ok(listing)));
        let lib = Library::builtin().unwrap();
        let prober = PackageProber::new(
            &lib,
            "install-package",
            &mock,
            Some(Path::new(HOME)),
            Os::MacOs,
        )
        .unwrap();

        let rg = claim(prober.ask(Path::new("/home/u/.cargo/bin/rg"), true));
        assert_eq!(rg.args["package"], "ripgrep");
        assert_eq!(rg.args["kind"], "cargo");
        let fd = claim(prober.ask(Path::new("/home/u/.cargo/bin/fd"), true));
        assert_eq!(fd.args["package"], "fd-find");

        let why = decline(prober.ask(Path::new("/home/u/.cargo/bin/ht"), true));
        assert_eq!(
            why, "no package owns it (asked cargo)",
            "a crate installed from a path is not installable by name"
        );
        assert_eq!(mock.recorded(), ["cargo install --list"], "asked once");
    }

    #[test]
    fn go_owns_a_binary_built_from_a_published_module_and_not_a_local_one() {
        // Verified against `go version -m` from go 1.27.
        let published = "/home/u/go/bin/gopls: go1.27.4\n\tpath\tgolang.org/x/tools/gopls\n\tmod\tgolang.org/x/tools/gopls\tv0.16.1\th1:abc=\n\tbuild\t-buildmode=exe\n";
        let local = "/home/u/go/bin/gt: go1.27.4\n\tpath\texample.com/me/tool/cmd/gt\n\tmod\texample.com/me/tool\t(devel)\t\n";
        let call = claim(ask(
            &manager("go", published),
            Os::Linux,
            "/home/u/go/bin/gopls",
        ));
        assert_eq!(call.args["package"], "golang.org/x/tools/gopls");
        assert_eq!(call.args["kind"], "go");
        decline(ask(&manager("go", local), Os::Linux, "/home/u/go/bin/gt"));
    }

    #[test]
    fn a_file_outside_every_territory_is_asked_of_nobody() {
        let mock = manager("dpkg", "x: /y\n");
        let why = decline(ask(&mock, Os::Linux, "/home/u/Documents/thesis.pdf"));
        assert_eq!(why, "no package manager keeps files in a place like this");
        assert!(mock.recorded().is_empty(), "{:?}", mock.recorded());
    }

    #[test]
    fn the_reason_says_who_was_asked_and_who_could_not_be() {
        let mut silent = Mock::with_programs(&["dpkg"]);
        silent.on_run(|_| Some(Output::failed(1, "dpkg-query: no path found")));
        assert_eq!(
            decline(ask(&silent, Os::Linux, "/usr/local/bin/mine")),
            "no package owns it (asked dpkg)"
        );
        let none = Mock::default();
        let why = decline(ask(&none, Os::Linux, "/home/u/go/bin/tool"));
        assert_eq!(why, "go could own a file here, but is not installed to ask");
    }

    #[test]
    fn a_manager_for_another_os_is_never_consulted() {
        let mock = manager("dpkg", "coreutils: /usr/bin/ls\n");
        decline(ask(&mock, Os::MacOs, "/usr/bin/ls"));
        assert!(mock.recorded().is_empty());
    }

    #[test]
    fn a_row_in_a_declaration_is_a_manager_like_any_built_in() {
        let mut lib = Library::builtin().unwrap();
        lib.merge(
            r#"
[[manager]]
name = "corp"
kind = "system"
probe = ["corp-query", "{abs}"]
name_match = '^owner: (\S+)$'
territory = ["{home}/corp"]
install = ["corp-get", "{package}"]
"#,
            "corp.toml",
        )
        .unwrap();
        let mock = manager("corp-query", "owner: widget\n");
        let prober = PackageProber::new(
            &lib,
            "install-package",
            &mock,
            Some(Path::new(HOME)),
            Os::MacOs,
        )
        .unwrap();
        let call = claim(prober.ask(Path::new("/home/u/corp/bin/widget"), true));
        assert_eq!(call.args["package"], "widget");
        assert_eq!(call.args["manager"], "corp");
        assert_eq!(mock.recorded(), ["corp-query /home/u/corp/bin/widget"]);
        decline(prober.ask(Path::new("/home/u/elsewhere/widget"), true));
        assert_eq!(mock.recorded().len(), 1, "outside its territory: not asked");
    }
}
