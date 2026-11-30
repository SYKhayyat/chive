//! A catalog the size of a real home, and what it costs to read and write whole.
//!
//! ```text
//! cargo run --release --example a_catalog_the_size_of_a_real_home -- <dir> [files] [--on-disk]
//! ```
//!
//! Writes `<dir>/store/catalog.toml` for a home at `<dir>/home` holding `files`
//! entries (250,000 unless said), then times each half of what every command
//! does with it. Point the binary at the same store to time a whole command:
//!
//! ```text
//! HOME=<dir>/home CHIVE_CONFIG_DIR=<dir>/store chive status
//! ```
//!
//! With `--on-disk` the home is laid out too, every file the catalog names and
//! its checkouts as git repositories pushed to `<dir>/remotes`, so that a scan
//! has something to walk:
//!
//! ```text
//! HOME=<dir>/home CHIVE_CONFIG_DIR=<dir>/store chive scan <dir>/home
//! ```
//!
//! The catalog is the one `tests/harness/real_home.rs` builds, which is also
//! the one the suite holds the figures in `docs/spec/decisions.md` (D9) to.

use std::collections::BTreeSet;
use std::path::{Path, PathBuf};
use std::process::Command;
use std::time::{Duration, Instant};

use chive::catalog::{self, Catalog};
use chive::model::FileEntry;

#[path = "../tests/harness/real_home.rs"]
mod real_home;

const RUNS: usize = 5;

fn main() {
    let (flags, mut args): (Vec<String>, Vec<String>) =
        std::env::args().skip(1).partition(|a| a.starts_with("--"));
    let on_disk = flags.iter().any(|f| f == "--on-disk");
    if args.is_empty() || flags.iter().any(|f| f != "--on-disk") {
        eprintln!("usage: a_catalog_the_size_of_a_real_home <dir> [files] [--on-disk]");
        std::process::exit(2);
    }
    let dir = PathBuf::from(args.remove(0));
    let mut args = args.into_iter();
    let files: usize = args
        .next()
        .map(|n| n.parse().expect("files is a number"))
        .unwrap_or(250_000);

    let store = dir.join("store");
    std::fs::create_dir_all(&store).expect("store directory");
    std::fs::create_dir_all(dir.join("home")).expect("home directory");
    let root = dir.join("home").canonicalize().expect("home directory");
    let file = store.join("catalog.toml");

    let catalog = real_home::catalog(&root, files);
    catalog::toml::write(&catalog, &file).expect("catalog written");
    let bytes = std::fs::metadata(&file).expect("catalog written").len();
    if on_disk {
        std::fs::create_dir_all(dir.join("remotes")).expect("remotes directory");
        let remotes = dir
            .join("remotes")
            .canonicalize()
            .expect("remotes directory");
        lay_out(&catalog, &root, &remotes);
    }

    let text = std::fs::read_to_string(&file).expect("catalog read");
    let load = fastest(|| {
        std::fs::read_to_string(&file).expect("catalog read");
    });
    let parse = fastest(|| {
        catalog::toml::from_str(&text, &file).expect("catalog parses");
    });
    let render = fastest(|| {
        catalog::toml::to_catalog_string(&catalog);
    });
    let write = fastest(|| {
        catalog::toml::write(&catalog, &file).expect("catalog written");
    });
    let folder = "src/repo-00";
    let below: Vec<FileEntry> = catalog
        .files()
        .iter()
        .filter(|e| e.path.starts_with("src/repo-00/"))
        .cloned()
        .collect();
    let subtree = fastest(|| {
        catalog
            .with_subtree(folder, below.clone())
            .expect("subtree replaced");
    });

    println!("{}", file.display());
    println!(
        "{} files, {} marks, {} packages: {:.1} MB, {} bytes a file",
        catalog.files().len(),
        catalog.marks().len(),
        catalog.packages().len(),
        bytes as f64 / 1e6,
        bytes / catalog.files().len().max(1) as u64
    );
    println!("fastest of {RUNS}:");
    println!("  read the file          {:>8.1} ms", ms(load));
    println!("  parse it               {:>8.1} ms", ms(parse));
    println!("  render it              {:>8.1} ms", ms(render));
    println!("  render and write it    {:>8.1} ms", ms(write));
    println!(
        "  replace a folder of {:>5} in memory {:>8.1} ms",
        below.len(),
        ms(subtree)
    );
    println!(
        "a command that reads:            {:>8.1} ms",
        ms(load + parse)
    );
    println!(
        "a command that reads and writes: {:>8.1} ms",
        ms(load + parse + write)
    );
}

/// Put on disk what `catalog` describes, so that a scan of `root` has it to
/// walk. A file's content is not what the catalog is about: each is two bytes.
fn lay_out(catalog: &Catalog, root: &Path, remotes: &Path) {
    let mut repos = BTreeSet::new();
    let mut not_committed = Vec::new();
    for entry in catalog.files() {
        let path = root.join(&entry.path);
        std::fs::create_dir_all(path.parent().expect("a file is in a directory"))
            .expect("directory made");
        match entry.recipe() {
            Some(call) if call.recipe == "relink" => link(&path),
            Some(call) => {
                repos.insert(call.args["repo"].clone());
                std::fs::write(&path, "x\n").expect("file written");
            }
            None if entry.path.starts_with("src/") => not_committed.push(path),
            None => std::fs::write(&path, "x\n").expect("file written"),
        }
    }
    for repo in &repos {
        let remote = remotes.join(format!("{}.git", repo.replace('/', "-")));
        git(
            remotes,
            &["init", "-q", "--bare", &remote.to_string_lossy()],
        );
        let work = root.join(repo);
        git(&work, &["init", "-q", "-b", "main"]);
        git(&work, &["add", "-A"]);
        git(
            &work,
            &["commit", "-q", "-m", "as the catalog describes it"],
        );
        git(
            &work,
            &["remote", "add", "origin", &remote.to_string_lossy()],
        );
        git(&work, &["push", "-q", "-u", "origin", "main"]);
    }
    // After the commit, so that these are in a checkout and not in git.
    for path in not_committed {
        std::fs::write(&path, "x\n").expect("file written");
    }
}

fn link(path: &Path) {
    #[cfg(unix)]
    std::os::unix::fs::symlink("/bin/sh", path).expect("link made");
    #[cfg(not(unix))]
    std::fs::write(path, "x\n").expect("file written");
}

fn git(dir: &Path, args: &[&str]) {
    let done = Command::new("git")
        .current_dir(dir)
        .args([
            "-c",
            "user.name=chive",
            "-c",
            "user.email=chive@example.invalid",
        ])
        .args(args)
        .status()
        .expect("git runs");
    assert!(done.success(), "git {args:?} in {}", dir.display());
}

fn ms(d: Duration) -> f64 {
    d.as_secs_f64() * 1e3
}

/// The fastest run, because a busy machine only ever adds time.
fn fastest(mut work: impl FnMut()) -> Duration {
    (0..RUNS)
        .map(|_| {
            let start = Instant::now();
            work();
            start.elapsed()
        })
        .min()
        .expect("at least one run")
}
