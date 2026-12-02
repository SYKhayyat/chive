//! One scratch machine per `Env`, driven through the real `chive` binary.
//!
//! Real: `git`, `sh`, `ln`, the filesystem, and the whole CLI. Fake: package
//! managers (`tests/fake_tools`).
//!
//! A test that can see the developer's home, working directory or package
//! manager is a test whose result means nothing — and one that could *run* the
//! developer's package manager is worse. So `PATH` here is not the host's with
//! a directory in front: it is two scratch directories and nothing else. `bin`
//! holds the fakes a test installs, `tools` holds pass-throughs to the handful
//! of real programs the suite needs. `brew`, `apt-get` and the real `cargo` are
//! simply not there to be found.

#![allow(dead_code)]

pub mod real_home;

use std::path::{Path, PathBuf};
use std::process::{Command, Stdio};

use crate::fake_tools::{HARNESS_LIBRARY, script, write_executable};

/// The real programs a scratch machine may run.
const REAL_TOOLS: &[&str] = &[
    "git", "sh", "ln", "cp", "cat", "mkdir", "dirname", "awk", "rm", "true", "false",
];

/// Git determinism, on every child rather than process-globally: other tests
/// spawn from other threads, and a process-wide `set_var` races them.
pub const GIT_ENV: &[(&str, &str)] = &[
    ("GIT_AUTHOR_NAME", "chive-tests"),
    ("GIT_AUTHOR_EMAIL", "test@example.invalid"),
    ("GIT_COMMITTER_NAME", "chive-tests"),
    ("GIT_COMMITTER_EMAIL", "test@example.invalid"),
    ("GIT_CONFIG_GLOBAL", "absent-chive-gitconfig"),
    ("GIT_CONFIG_SYSTEM", "absent-chive-gitconfig"),
];

/// The machine lives in the system's temporary directory, not under `target/`:
/// that is inside chive's own repository, and a scan there would find every
/// scratch file "inside a git work tree". It is removed when the `Env` goes.
///
///   <root>/home        the scanned home (also `$HOME`)
///   <root>/store       `CHIVE_CONFIG_DIR`
///   <root>/bin         fake tools this machine has
///   <root>/tools       pass-throughs to real programs
///   <root>/owners      which fake package owns which file
///   <root>/crates      which fake crate installs which binary
///   <root>/changed     which package files were edited after install
///   <root>/installed   which packages the owner installed on purpose
///   <root>/calls.log   every fake-tool invocation
pub struct Env {
    _scratch: tempfile::TempDir,
    pub root: PathBuf,
    pub home: PathBuf,
    pub store: PathBuf,
    pub bin: PathBuf,
    tools: PathBuf,
    owners: PathBuf,
    crates: PathBuf,
    changed: PathBuf,
    installed: PathBuf,
    calls: PathBuf,
}

impl Env {
    /// A fresh machine. `name` only labels the directory, for a person reading
    /// a failure.
    pub fn new(name: &str) -> Env {
        let scratch = tempfile::Builder::new()
            .prefix(&format!("chive-{name}-"))
            .tempdir()
            .unwrap();
        // Resolved, so paths a test builds compare equal to paths chive prints.
        let root = scratch.path().canonicalize().unwrap();
        let env = Env {
            _scratch: scratch,
            home: root.join("home"),
            store: root.join("store"),
            bin: root.join("bin"),
            tools: root.join("tools"),
            owners: root.join("owners"),
            crates: root.join("crates"),
            changed: root.join("changed"),
            installed: root.join("installed"),
            calls: root.join("calls.log"),
            root,
        };
        std::fs::create_dir_all(&env.home).unwrap();
        std::fs::create_dir_all(&env.bin).unwrap();
        std::fs::write(&env.owners, "").unwrap();
        std::fs::write(&env.calls, "").unwrap();
        for tool in REAL_TOOLS {
            let real = find_on_host_path(tool)
                .unwrap_or_else(|| panic!("the suite needs `{tool}` on PATH"));
            write_executable(
                &env.tools,
                tool,
                &format!("#!/bin/sh\nexec \"{}\" \"$@\"\n", real.display()),
            );
        }
        env
    }

    /// A fresh machine that knows the made-up managers, and has these fakes.
    pub fn with_tools(name: &str, tools: &[&str]) -> Env {
        let env = Env::new(name);
        env.library("harness.toml", HARNESS_LIBRARY);
        for tool in tools {
            env.install_tool(tool);
        }
        env
    }

    pub fn install_tool(&self, tool: &str) {
        let body = script(tool).unwrap_or_else(|| panic!("no fake tool named {tool}"));
        write_executable(&self.bin, tool, &body);
    }

    /// Take a real program away from this machine.
    pub fn remove_tool(&self, tool: &str) {
        std::fs::remove_file(self.tools.join(tool)).unwrap();
    }

    /// A library file in this machine's store.
    pub fn library(&self, file: &str, rows: &str) {
        let dir = self.store.join("library");
        std::fs::create_dir_all(&dir).unwrap();
        std::fs::write(dir.join(file), rows).unwrap();
    }

    pub fn config(&self, text: &str) {
        std::fs::create_dir_all(&self.store).unwrap();
        std::fs::write(self.store.join("config.toml"), text).unwrap();
    }

    pub fn cmd(&self) -> Command {
        self.program(Path::new(env!("CARGO_BIN_EXE_chive")))
    }

    /// One of this machine's real programs, given what chive hands a command
    /// it runs here: the same `PATH`, the same environment, the same directory.
    pub fn tool(&self, name: &str) -> Command {
        self.program(&self.tools.join(name))
    }

    fn program(&self, program: &Path) -> Command {
        let mut c = Command::new(program);
        c.current_dir(&self.home).stdin(Stdio::null()).env_clear();
        let path = format!("{}:{}", self.bin.display(), self.tools.display());
        c.env("PATH", path)
            .env("HOME", &self.home)
            .env("CHIVE_CONFIG_DIR", &self.store)
            .env("CHIVE_FAKE_OWNERS", &self.owners)
            .env("CHIVE_FAKE_CRATES", &self.crates)
            .env("CHIVE_FAKE_CHANGED", &self.changed)
            .env("CHIVE_FAKE_INSTALLED", &self.installed)
            .env("CHIVE_FAKE_LOG", &self.calls);
        for (k, v) in GIT_ENV {
            c.env(k, v);
        }
        c
    }

    /// Run chive; returns (stdout + stderr, exit code).
    pub fn run(&self, args: &[&str]) -> (String, i32) {
        let out = self.cmd().args(args).output().expect("chive should run");
        let text = format!(
            "{}{}",
            String::from_utf8_lossy(&out.stdout),
            String::from_utf8_lossy(&out.stderr)
        );
        (text, out.status.code().unwrap_or(-1))
    }

    /// Run chive and require exit 0.
    pub fn ok(&self, args: &[&str]) -> String {
        let (out, code) = self.run(args);
        assert!(
            code == 0,
            "`chive {}` exited {code}, not 0:\n{out}",
            args.join(" ")
        );
        out
    }

    /// Run chive and require this exit code.
    pub fn exits(&self, code: i32, args: &[&str]) -> String {
        let (out, got) = self.run(args);
        assert!(
            got == code,
            "`chive {}` exited {got}, not {code}:\n{out}",
            args.join(" ")
        );
        out
    }

    pub fn scan(&self) -> String {
        self.ok(&["scan", self.home.to_str().unwrap()])
    }

    /// `chive restore --from <archive> --root <this home> <extra...>`.
    ///
    /// The root is named because every scratch machine shares one filesystem:
    /// the machine an archive came from is still on disk, so chive would find
    /// the archive's own root and restore into that.
    pub fn restore_from(&self, archive: &str, extra: &[&str]) -> (String, i32) {
        let mut args = vec![
            "restore",
            "--from",
            archive,
            "--root",
            self.home.to_str().unwrap(),
        ];
        args.extend_from_slice(extra);
        self.run(&args)
    }

    /// [`Env::restore_from`], requiring this exit code.
    pub fn restore_exits(&self, code: i32, archive: &str, extra: &[&str]) -> String {
        let (out, got) = self.restore_from(archive, extra);
        assert!(
            got == code,
            "`chive restore --from {archive} {}` exited {got}, not {code}:\n{out}",
            extra.join(" ")
        );
        out
    }

    // ---- the catalog, read as the file it is ------------------------------

    pub fn catalog_file(&self) -> PathBuf {
        self.store.join("catalog.toml")
    }

    pub fn catalog_text(&self) -> String {
        std::fs::read_to_string(self.catalog_file()).expect("a catalog has been written")
    }

    pub fn catalog(&self) -> toml::Value {
        toml::from_str(&self.catalog_text()).expect("the catalog is TOML")
    }

    /// The `[[files]]` row for `rel`, if the catalog has one.
    pub fn find_entry(&self, rel: &str) -> Option<Entry> {
        self.catalog()
            .get("files")
            .and_then(|f| f.as_array())
            .and_then(|rows| {
                rows.iter()
                    .find(|r| r.get("path").and_then(|p| p.as_str()) == Some(rel))
            })
            .cloned()
            .map(Entry)
    }

    pub fn entry(&self, rel: &str) -> Entry {
        self.find_entry(rel)
            .unwrap_or_else(|| panic!("no catalog entry for {rel:?} in:\n{}", self.catalog_text()))
    }

    /// Every catalog path in `state`.
    pub fn paths_in(&self, state: &str) -> Vec<String> {
        self.catalog()
            .get("files")
            .and_then(|f| f.as_array())
            .map(|rows| {
                rows.iter()
                    .filter(|r| r.get("state").and_then(|s| s.as_str()) == Some(state))
                    .filter_map(|r| r.get("path").and_then(|p| p.as_str()))
                    .map(str::to_string)
                    .collect()
            })
            .unwrap_or_default()
    }

    /// Append a mark to the catalog by hand, as an owner editing the file
    /// would, then scan so it takes effect. `rest` is the lines after `path`.
    pub fn hand_mark(&self, path: &str, rest: &str) {
        let seq = 1000 + self.catalog_text().matches("[[marks]]").count();
        let text = format!(
            "{}\n[[marks]]\nseq = {seq}\npath = {path:?}\n{rest}\n",
            self.catalog_text()
        );
        std::fs::write(self.catalog_file(), text).unwrap();
        self.scan();
    }

    // ---- building the machine ---------------------------------------------

    pub fn put(&self, rel: &str, body: &str) -> PathBuf {
        let p = self.home.join(rel);
        std::fs::create_dir_all(p.parent().unwrap()).unwrap();
        std::fs::write(&p, body).unwrap();
        p
    }

    pub fn read(&self, rel: &str) -> String {
        std::fs::read_to_string(self.home.join(rel))
            .unwrap_or_else(|e| panic!("cannot read {rel}: {e}"))
    }

    /// Whether something occupies `home/<rel>`, a dangling link included.
    pub fn has(&self, rel: &str) -> bool {
        std::fs::symlink_metadata(self.home.join(rel)).is_ok()
    }

    #[cfg(unix)]
    pub fn symlink(&self, link_rel: &str, target: &Path) -> PathBuf {
        let link = self.home.join(link_rel);
        std::fs::create_dir_all(link.parent().unwrap()).unwrap();
        std::os::unix::fs::symlink(target, &link).unwrap();
        link
    }

    pub fn symlink_to_nothing(&self, link_rel: &str) -> PathBuf {
        self.symlink(link_rel, Path::new("nowhere-at-all"))
    }

    /// Commit everything under `home/<rel>` as a real git repository.
    pub fn git_repo(&self, rel: &str) -> PathBuf {
        let repo = self.home.join(rel);
        std::fs::create_dir_all(&repo).unwrap();
        git(&repo, &["init", "-q", "."]);
        git(&repo, &["add", "-A"]);
        git(&repo, &["commit", "-q", "-m", "seed"]);
        repo
    }

    /// "The network": a directory that is no machine's home, where a published
    /// repository or a declaration lives.
    pub fn network(&self) -> PathBuf {
        let net = self.root.join("network");
        std::fs::create_dir_all(&net).unwrap();
        net
    }

    /// Publish `home/<rel>` to a bare repository on the network and make that
    /// its origin. Returns the URL.
    pub fn publish(&self, rel: &str) -> String {
        let network = &self.network();
        let repo = self.home.join(rel);
        let name = if rel.is_empty() { "home" } else { rel };
        let bare = network.join(format!("{}.git", name.replace('/', "-")));
        git(network, &["init", "-q", "--bare", bare.to_str().unwrap()]);
        let url = format!("file://{}", bare.display());
        git(&repo, &["remote", "add", "origin", &url]);
        self.push(rel);
        url
    }

    /// Push the branch `home/<rel>` is on, and make the remote its upstream.
    pub fn push(&self, rel: &str) {
        git(
            &self.home.join(rel),
            &["push", "-q", "-u", "origin", "HEAD"],
        );
    }

    /// Commit everything in `home/<rel>` as it is now, without pushing.
    pub fn commit(&self, rel: &str) {
        let repo = self.home.join(rel);
        git(&repo, &["add", "-A"]);
        git(&repo, &["commit", "-q", "-m", "more"]);
    }

    /// Say that fake package `pkg` owns `home/<rel>`, without creating it.
    pub fn owns(&self, pkg: &str, rel: &str) {
        append(&self.owners, &format!("{pkg} {rel}\n"));
    }

    /// Say that the owner installed fake package `pkg` on purpose.
    pub fn installed(&self, pkg: &str) {
        append(&self.installed, &format!("{pkg}\n"));
    }

    /// Say that `home/<rel>` no longer matches what fake package `pkg` ships.
    pub fn edited_since_install(&self, pkg: &str, rel: &str) {
        append(&self.changed, &format!("{pkg} {rel}\n"));
    }

    /// Say that fake crate `krate` installs `~/.cargo/bin/<bin>`.
    pub fn crate_bin(&self, krate: &str, bin: &str) {
        append(&self.crates, &format!("{krate} {bin}\n"));
    }

    /// Every fake-tool invocation so far, one per line.
    pub fn calls(&self) -> Vec<String> {
        std::fs::read_to_string(&self.calls)
            .unwrap_or_default()
            .lines()
            .map(str::to_string)
            .collect()
    }

    pub fn forget_calls(&self) {
        std::fs::write(&self.calls, "").unwrap();
    }
}

/// One `[[files]]` row of a catalog.
pub struct Entry(toml::Value);

impl Entry {
    fn text(&self, key: &str) -> String {
        self.0
            .get(key)
            .and_then(|v| v.as_str())
            .unwrap_or_default()
            .to_string()
    }

    pub fn state(&self) -> String {
        self.text("state")
    }

    pub fn decided_by(&self) -> String {
        self.text("decided_by")
    }

    /// The recipe name, or "" when the entry has none.
    pub fn recipe(&self) -> String {
        self.text("recipe")
    }

    pub fn category(&self) -> String {
        self.text("category")
    }

    pub fn present(&self) -> bool {
        self.0
            .get("present")
            .and_then(|v| v.as_bool())
            .unwrap_or(true)
    }

    /// A recipe argument, or "" when it is not given.
    pub fn arg(&self, name: &str) -> String {
        self.table("args", name)
    }

    /// Why `recipe` declined this file, or "" when it was not asked.
    pub fn declined(&self, recipe: &str) -> String {
        self.table("declined", recipe)
    }

    fn table(&self, table: &str, key: &str) -> String {
        self.0
            .get(table)
            .and_then(|t| t.get(key))
            .and_then(|v| v.as_str())
            .unwrap_or_default()
            .to_string()
    }
}

pub fn git(dir: &Path, args: &[&str]) {
    let git = find_on_host_path("git").expect("the suite needs git");
    let mut c = Command::new(git);
    c.current_dir(dir).args(args);
    for (k, v) in GIT_ENV {
        c.env(k, v);
    }
    let out = c
        .output()
        .unwrap_or_else(|e| panic!("git {args:?} did not start: {e}"));
    assert!(
        out.status.success(),
        "git {args:?} failed:\n{}",
        String::from_utf8_lossy(&out.stderr)
    );
}

fn append(file: &Path, line: &str) {
    use std::io::Write;
    std::fs::OpenOptions::new()
        .create(true)
        .append(true)
        .open(file)
        .unwrap()
        .write_all(line.as_bytes())
        .unwrap();
}

fn find_on_host_path(program: &str) -> Option<PathBuf> {
    let path = std::env::var_os("PATH")?;
    std::env::split_paths(&path)
        .map(|dir| dir.join(program))
        .find(|p| p.is_file())
}
