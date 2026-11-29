//! `docs/spec/target-state.md` shows what chive prints and what its files look
//! like. Every block here is read out of that document and held against the
//! real binary, on the one machine the document's examples describe, so the
//! document cannot drift from the program without a test saying so.

use std::path::Path;

use crate::harness::Env;

fn document(rel: &str) -> String {
    let path = Path::new(env!("CARGO_MANIFEST_DIR")).join(rel);
    std::fs::read_to_string(&path).unwrap_or_else(|e| panic!("{}: {e}", path.display()))
}

fn spec() -> String {
    document("docs/spec/target-state.md")
}

/// Every fenced block of `doc`: its language tag and its body.
fn blocks(doc: &str) -> Vec<(String, String)> {
    let mut out = Vec::new();
    let mut open: Option<(String, Vec<&str>)> = None;
    for line in doc.lines() {
        match (&mut open, line.strip_prefix("```")) {
            (None, Some(tag)) => open = Some((tag.trim().to_string(), Vec::new())),
            (Some(_), Some(_)) => {
                let (tag, body) = open.take().unwrap();
                out.push((tag, body.join("\n")));
            }
            (Some((_, body)), None) => body.push(line),
            (None, None) => {}
        }
    }
    assert!(open.is_none(), "a fenced block is never closed");
    out
}

/// The one block of `doc` whose first line is `first`.
fn block(doc: &str, first: &str) -> String {
    let found: Vec<String> = blocks(doc)
        .into_iter()
        .map(|(_, body)| body)
        .filter(|body| body.lines().next() == Some(first))
        .collect();
    assert_eq!(
        found.len(),
        1,
        "expected exactly one block starting with {first:?}; the document changed, \
         so this test has to be pointed at the new block"
    );
    found.into_iter().next().unwrap()
}

fn assert_prints(what: &str, printed: &str, documented: &str) {
    assert!(
        printed.trim_end() == documented.trim_end(),
        "`{what}` does not print what the spec shows.\n\n--- the spec ---\n{documented}\n\n\
         --- chive ---\n{printed}\n"
    );
}

const DOTFILES_URL: &str = "https://example.com/me/dotfiles.git";
const THESIS_COMMAND: &str = "cp /mnt/nas/thesis.pdf '{dest}'";

/// The machine the spec's examples are about, before the owner has marked
/// anything: eight files, of which chive can explain three.
#[cfg(unix)]
fn the_documented_machine(name: &str) -> Env {
    let env = Env::new(name);
    env.symlink_to_nothing(".old-profile");
    env.symlink(".zshrc", &env.home.join("dotfiles/zshrc"));
    env.put("Documents/thesis.pdf", "thesis");
    env.put("Downloads/installer.apk", "apk");
    // 244.1 KB, as `chive holes` shows it.
    env.put("Pictures/photo.nef", &"r".repeat(249_958));
    env.put("dotfiles/emacs/init.el", ";; init\n");
    env.put("dotfiles/zshrc", "# zshrc\n");
    let repo = env.git_repo("dotfiles");
    env.publish("dotfiles");
    crate::harness::git(&repo, &["remote", "set-url", "origin", DOTFILES_URL]);
    env.put("dotfiles/scratch.txt", "12345678");
    env
}

/// The same machine once the owner has said how the thesis is backed up and
/// that the installer is not needed.
#[cfg(unix)]
fn the_documented_machine_marked(name: &str) -> Env {
    let env = the_documented_machine(name);
    env.scan();
    env.ok(&[
        "mark",
        "Documents/thesis.pdf",
        "backed-up",
        "--command",
        THESIS_COMMAND,
    ]);
    env.ok(&["mark", "Downloads/installer.apk", "not-needed"]);
    env
}

#[test]
#[cfg(unix)]
fn scan_prints_the_summary_the_spec_shows() {
    let env = the_documented_machine("spec_scan");
    assert_prints(
        "chive scan",
        &env.scan(),
        &block(&spec(), "Scanned 8 files:"),
    );
}

#[test]
#[cfg(unix)]
fn mark_and_unmark_print_what_the_spec_shows() {
    let env = the_documented_machine("spec_mark");
    env.scan();
    let spec = spec();
    assert_prints(
        "chive mark … backed-up",
        &env.ok(&[
            "mark",
            "Documents/thesis.pdf",
            "backed-up",
            "--command",
            THESIS_COMMAND,
        ]),
        &block(&spec, "marked: Documents/thesis.pdf — backed-up"),
    );
    env.ok(&["mark", "Downloads/installer.apk", "not-needed"]);
    assert_prints(
        "chive unmark",
        &env.ok(&["unmark", "Downloads/installer.apk"]),
        &block(&spec, "unmarked: Downloads/installer.apk"),
    );
}

#[test]
#[cfg(unix)]
fn holes_stats_and_clean_print_what_the_spec_shows() {
    let env = the_documented_machine_marked("spec_reads");
    let spec = spec();
    assert_prints(
        "chive holes",
        &env.ok(&["holes"]),
        &block(
            &spec,
            "2 holes (244.1 KB) — these need backing up, and nothing knows how yet",
        ),
    );
    assert_prints(
        "chive stats",
        &env.ok(&["stats"]),
        &block(&spec, "Catalog: 8 files"),
    );
    assert_prints(
        "chive clean --dry-run",
        &env.ok(&["clean", "--dry-run"]),
        &block(&spec, "Would remove 2 file(s):"),
    );
}

/// The spec's `status` block is an excerpt: four of the machine's eight files.
/// Every line of it must be a line `status` prints, in the same order, and a
/// file's recipe line must directly follow the file.
#[test]
#[cfg(unix)]
fn status_prints_every_line_the_spec_shows() {
    let env = the_documented_machine_marked("spec_status");
    let printed = env.ok(&["status"]);
    let printed: Vec<&str> = printed.lines().collect();
    let documented = block(&spec(), "not-needed   chive       -        .old-profile");
    let mut at = 0;
    let mut previous: Option<usize> = None;
    for line in documented.lines() {
        let found = printed[at..]
            .iter()
            .position(|p| *p == line)
            .unwrap_or_else(|| {
                panic!(
                    "`chive status` never prints the spec's line {line:?} (after line {at}):\n{}",
                    printed.join("\n")
                )
            })
            + at;
        if line.starts_with("    ") {
            assert_eq!(
                Some(found),
                previous.map(|p| p + 1),
                "{line:?} belongs under the file above it"
            );
        }
        previous = Some(found);
        at = found + 1;
    }
}

/// The archive of the documented machine as the spec's restore example has
/// it: made on `desktop`, rooted at `/home/old`, plus the Debian package entry
/// the "Recipes" section shows.
#[cfg(target_os = "macos")]
fn the_documented_archive(old: &Env, to: &Path) {
    let spec = spec();
    let package_entry = blocks(&spec)
        .into_iter()
        .map(|(_, body)| body)
        .find(|body| body.contains("path = \"opt/bin/rg\""))
        .expect("the Recipes section shows an install-package entry");
    let mut archive = String::new();
    for line in old.catalog_text().lines() {
        let line = match line.split_once(" = ") {
            Some(("root", _)) => "root = \"/home/old\"".to_string(),
            Some(("host", _)) => "host = \"desktop\"".to_string(),
            Some(("scanned_at", _)) => "scanned_at = \"2026-11-28T12:00:00+00:00\"".to_string(),
            _ => line.to_string(),
        };
        // The package entry goes in with the other files, ahead of the marks.
        if line == "[[marks]]" && !archive.contains("opt/bin/rg") {
            archive.push_str(&package_entry);
            archive.push_str("\n\n");
        }
        archive.push_str(&line);
        archive.push('\n');
    }
    assert!(archive.contains("opt/bin/rg"), "{archive}");
    std::fs::write(to, archive).unwrap();
}

/// The plan and the run the spec shows are a Mac's: the package entry is
/// refused for want of `brew`, and `cp` words its failure the BSD way. Another
/// system prints its own managers there, so these two blocks are held against
/// the binary on macOS only.
#[test]
#[cfg(target_os = "macos")]
fn restore_prints_the_plan_and_the_run_the_spec_shows() {
    let old = the_documented_machine_marked("spec_restore_old");
    let fresh = Env::new("spec_restore_new");
    let archive = fresh.root.join("archive.toml");
    the_documented_archive(&old, &archive);
    let archive = archive.to_str().unwrap();
    let home = fresh.home.to_str().unwrap();
    let spec = spec();
    let plan = block(
        &spec,
        "Restore plan: into /home/new, from the archive of desktop (/home/old, scanned 2026-11-28T12:00:00+00:00)",
    );

    let shown = fresh
        .restore_exits(3, archive, &["--dry-run"])
        .replace(home, "/home/new");
    assert_prints("chive restore --dry-run", &shown, &plan);
    assert_eq!(
        block(&document("README.md"), plan.lines().next().unwrap()),
        plan,
        "the README shows the same plan as the spec"
    );

    // `example.com` is the documented origin; this machine reaches the
    // published repository under that name.
    let published = format!(
        "url.file://{}.insteadOf",
        old.network().join("dotfiles.git").display()
    );
    let out = fresh
        .cmd()
        .env("GIT_CONFIG_COUNT", "1")
        .env("GIT_CONFIG_KEY_0", published)
        .env("GIT_CONFIG_VALUE_0", DOTFILES_URL)
        .args(["restore", "--from", archive, "--root", home, "--yes"])
        .output()
        .unwrap();
    assert_eq!(
        out.status.code(),
        Some(1),
        "a command failed, so the exit is 1"
    );
    let printed = String::from_utf8_lossy(&out.stdout).replace(home, "/home/new");
    let run = block(
        &spec,
        &format!("running: git clone -- {DOTFILES_URL} /home/new/dotfiles"),
    );
    assert_prints("chive restore --yes", &printed, &format!("{plan}\n\n{run}"));
    assert_eq!(fresh.read("dotfiles/emacs/init.el"), ";; init\n");
    assert_eq!(fresh.read(".zshrc"), "# zshrc\n");
}

fn sorted_by_path(mut catalog: toml::Value) -> toml::Value {
    if let Some(files) = catalog.get_mut("files").and_then(|f| f.as_array_mut()) {
        files.sort_by_key(|f| f.get("path").and_then(|p| p.as_str()).map(str::to_string));
    }
    catalog
}

#[test]
fn the_catalog_the_spec_shows_loads_and_is_written_back_the_same() {
    let env = Env::new("spec_schema");
    let documented = blocks(&spec())
        .into_iter()
        .map(|(_, body)| body)
        .find(|body| body.starts_with("[meta]"))
        .expect("the spec shows a whole catalog");
    let file = env.root.join("documented.toml");
    std::fs::write(&file, &documented).unwrap();

    env.ok(&["import", "--from", file.to_str().unwrap()]);
    let written: toml::Value = toml::from_str(&env.catalog_text()).unwrap();
    let shown: toml::Value = toml::from_str(&documented).unwrap();
    assert_eq!(
        sorted_by_path(written),
        sorted_by_path(shown),
        "what chive writes is, key for key, the catalog the spec shows"
    );
}

#[test]
fn the_entry_the_spec_shows_for_a_package_is_a_valid_entry_as_written() {
    let env = Env::new("spec_entry");
    let entry = blocks(&spec())
        .into_iter()
        .map(|(_, body)| body)
        .find(|body| body.contains("path = \"opt/bin/rg\""))
        .expect("the Recipes section shows an install-package entry");
    let file = env.root.join("one-entry.toml");
    std::fs::write(
        &file,
        format!("[meta]\nroot = \"/home/old\"\nscanned_at = \"t\"\nhost = \"h\"\n\n{entry}\n"),
    )
    .unwrap();
    env.ok(&["import", "--from", file.to_str().unwrap()]);
    let e = env.entry("opt/bin/rg");
    assert_eq!(e.recipe(), "install-package");
    assert_eq!(e.arg("package"), "ripgrep");
}

/// The library rows the spec shows for `checkout-repo` and `dpkg` are the rows
/// chive ships, not a paraphrase of them.
#[test]
fn the_library_rows_the_spec_shows_are_the_rows_chive_ships() {
    let shipped: toml::Value = toml::from_str(&document("src/library/builtin.toml")).unwrap();
    let row = |doc: &toml::Value, table: &str, name: &str| -> toml::Value {
        doc.get(table)
            .and_then(|rows| rows.as_array())
            .and_then(|rows| {
                rows.iter()
                    .find(|r| r.get("name").and_then(|n| n.as_str()) == Some(name))
            })
            .cloned()
            .unwrap_or_else(|| panic!("no [[{table}]] named {name}"))
    };
    let spec = spec();
    for (table, name) in [("recipe", "checkout-repo"), ("manager", "dpkg")] {
        let shown = blocks(&spec)
            .into_iter()
            .map(|(_, body)| body)
            .find(|body| {
                body.starts_with(&format!("[[{table}]]"))
                    && body.contains(&format!("name = \"{name}\""))
            })
            .unwrap_or_else(|| panic!("the spec shows no [[{table}]] row for {name}"));
        let shown: toml::Value = toml::from_str(&shown).unwrap();
        assert_eq!(
            row(&shown, table, name),
            row(&shipped, table, name),
            "[[{table}]] {name}"
        );
    }
}

#[test]
#[cfg(unix)]
fn the_declaration_the_spec_shows_backs_up_the_file_it_names() {
    let env = Env::new("spec_declaration");
    let declaration = blocks(&spec())
        .into_iter()
        .map(|(_, body)| body)
        .find(|body| body.contains("name = \"from-dotfiles\""))
        .expect("the Declarations section shows one");
    let file = env.network().join("chive.toml");
    std::fs::write(&file, declaration).unwrap();
    env.put("dotfiles/zshrc", "# zshrc\n");
    env.symlink(".zshrc", &env.home.join("dotfiles/zshrc"));

    env.ok(&[
        "--declare",
        file.to_str().unwrap(),
        "scan",
        env.home.to_str().unwrap(),
    ]);
    let e = env.entry(".zshrc");
    assert_eq!(e.decided_by(), "declaration");
    assert_eq!(e.recipe(), "from-dotfiles");
    assert_eq!(e.arg("src"), "zshrc");
}

#[test]
fn the_settings_the_spec_shows_are_settings_chive_accepts() {
    let spec = spec();
    let settings: Vec<String> = blocks(&spec)
        .into_iter()
        .filter(|(tag, _)| tag == "toml")
        .map(|(_, body)| body)
        .filter(|body| {
            ["[library]", "[policy.", "[[rules]]"]
                .iter()
                .any(|table| body.starts_with(table))
        })
        .collect();
    assert_eq!(settings.len(), 3, "declarations, policies and a rule");
    for block in settings {
        let env = Env::new("spec_settings");
        env.config(&block);
        let out = env.ok(&["config", "show"]);
        if block.starts_with("[policy.") {
            assert!(
                out.contains("policy.restore.overwrite = \"refuse\"")
                    && out.contains("policy.catalog.root_scope = \"warn\""),
                "the documented values are the defaults:\n{out}"
            );
        }
    }
}

/// Every `chive …` line in the spec's shell blocks names a command that
/// exists and only options that command takes.
#[test]
fn every_command_line_the_spec_shows_is_one_chive_accepts() {
    let env = Env::new("spec_synopsis");
    let nested = [
        ("config", "init"),
        ("config", "show"),
        ("library", "show"),
        ("library", "fetch"),
    ];
    let mut checked = 0;
    for (_, body) in blocks(&spec()).into_iter().filter(|(tag, _)| tag == "bash") {
        for line in body.lines().filter(|l| l.starts_with("chive ")) {
            let words: Vec<&str> = line.split_whitespace().collect();
            let mut command = vec![words[1]];
            // `chive library [show | fetch]`
            let second = words.get(2).map(|w| w.trim_start_matches('['));
            if let Some(second) = second.filter(|s| nested.contains(&(words[1], s))) {
                command.push(second);
            }
            let mut args = command.clone();
            args.push("--help");
            let help = env.ok(&args);
            let mut rest = line;
            while let Some(at) = rest.find("--") {
                let flag: String = rest[at..]
                    .chars()
                    .take_while(|c| c.is_ascii_lowercase() || *c == '-')
                    .collect();
                assert!(
                    help.split_whitespace().any(|w| w == flag),
                    "the spec shows `{line}`, and `chive {} --help` has no {flag}:\n{help}",
                    command.join(" ")
                );
                rest = &rest[at + flag.len()..];
                checked += 1;
            }
        }
    }
    assert!(checked > 20, "only {checked} options were found to check");
}
