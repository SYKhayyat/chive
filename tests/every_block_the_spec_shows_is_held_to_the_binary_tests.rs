//! D45: what `docs/spec/target-state.md` shows in a fenced block is what chive
//! does. Every block of that document is listed in [`HELD`] with the check
//! that holds the real binary to it, on a machine built here. Two blocks show
//! what a second machine printed, and are held as a [`Record`] is.

#![cfg(unix)]

use std::collections::{BTreeMap, BTreeSet};
use std::os::unix::fs::PermissionsExt;
use std::panic::{AssertUnwindSafe, catch_unwind};
use std::path::Path;

use crate::harness::{Env, git};

fn document(rel: &str) -> String {
    let path = Path::new(env!("CARGO_MANIFEST_DIR")).join(rel);
    std::fs::read_to_string(&path).unwrap_or_else(|e| panic!("{}: {e}", path.display()))
}

fn spec() -> String {
    document("docs/spec/target-state.md")
}

/// Every fenced block of `doc`: the word after the fence, and the body.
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

/// The one block of `doc` that begins with `starts`.
fn block(doc: &str, starts: &str) -> String {
    let found: Vec<String> = blocks(doc)
        .into_iter()
        .map(|(_, body)| body)
        .filter(|body| body.starts_with(starts))
        .collect();
    assert_eq!(found.len(), 1, "blocks beginning with {starts:?}");
    found.into_iter().next().unwrap()
}

/// What a block shows, by the word after its fence.
#[derive(Clone, Copy, Debug, PartialEq, Eq, PartialOrd, Ord)]
enum Shows {
    Printed,
    CommandLine,
    File,
    Directory,
}

impl Shows {
    fn fence(self) -> &'static str {
        match self {
            Shows::Printed => "",
            Shows::CommandLine => "bash",
            Shows::File => "toml",
            Shows::Directory => "text",
        }
    }

    /// The same four, as the first column of D45's table names them.
    fn in_the_register(self) -> &'static str {
        match self {
            Shows::Printed => "none",
            other => other.fence(),
        }
    }

    const ALL: [Shows; 4] = [
        Shows::Printed,
        Shows::CommandLine,
        Shows::File,
        Shows::Directory,
    ];
}

/// One block of the document: how it begins, what it shows, and the check
/// that holds chive to it. The check is given the block's body.
struct Held {
    starts: &'static str,
    shows: Shows,
    by: fn(&str),
}

const fn held(starts: &'static str, shows: Shows, by: fn(&str)) -> Held {
    Held { starts, shows, by }
}

const HELD: &[Held] = &[
    // Recipes
    held(
        "[[files]]\npath = \"opt/bin/rg\"",
        Shows::File,
        an_entry_is_one_chive_reads_as_written,
    ),
    held(
        "[[recipe]]\nname = \"checkout-repo\"",
        Shows::File,
        a_library_row_is_the_row_chive_ships,
    ),
    held(
        "[[manager]]\nname = \"dpkg\"",
        Shows::File,
        a_library_row_is_the_row_chive_ships,
    ),
    held(
        "[[packages]]",
        Shows::File,
        a_package_row_is_one_chive_reads_as_written,
    ),
    // Declarations
    held(
        "[[recipe]]\nname = \"from-dotfiles\"",
        Shows::File,
        the_declaration_backs_up_the_file_it_names,
    ),
    held(
        "[library]",
        Shows::File,
        the_declarations_are_named_as_the_settings_name_them,
    ),
    // The owner's marks
    held(
        "chive mark <path> backed-up --recipe <name>",
        Shows::CommandLine,
        chive_accepts_every_command_line,
    ),
    held(
        "chive mark conf/emacs.d backed-up",
        Shows::CommandLine,
        chive_accepts_every_command_line,
    ),
    held(
        "chive mark conf/emacs.d/init.el backed-up",
        Shows::CommandLine,
        chive_accepts_every_command_line,
    ),
    // Rules
    held(
        "[[rules]]\nname = \"installer packages are not needed\"",
        Shows::File,
        the_rule_about_installers_decides_what_it_says,
    ),
    held(
        "[[rules]]\nname = \"what git ignores is derived\"",
        Shows::File,
        the_rule_about_ignored_files_decides_what_it_says,
    ),
    // Restore
    held(
        "chive restore ",
        Shows::CommandLine,
        chive_accepts_every_command_line,
    ),
    held(
        "Restore plan: into /home/new",
        Shows::Printed,
        restore_plans,
    ),
    held("running: git clone", Shows::Printed, restore_runs),
    // Policies
    held(
        "[policy.restore]",
        Shows::File,
        the_policies_shown_are_the_defaults,
    ),
    // Store layout
    held(
        "~/.config/chive/",
        Shows::Directory,
        a_store_holds_what_the_layout_shows,
    ),
    // Catalog TOML schema
    held(
        "[meta]",
        Shows::File,
        the_catalog_is_read_and_written_back_the_same,
    ),
    // CLI reference
    held(
        "chive scan ",
        Shows::CommandLine,
        chive_accepts_every_command_line,
    ),
    held("Scanned 8 files:", Shows::Printed, scan_prints),
    held(
        "chive status ",
        Shows::CommandLine,
        chive_accepts_every_command_line,
    ),
    held(
        "not-needed   chive       -        .old-profile",
        Shows::Printed,
        status_prints,
    ),
    held(
        "chive holes ",
        Shows::CommandLine,
        chive_accepts_every_command_line,
    ),
    held("2 holes (244.1 KB)", Shows::Printed, holes_prints),
    held(
        "chive stats",
        Shows::CommandLine,
        chive_accepts_every_command_line,
    ),
    held("Catalog: 8 files", Shows::Printed, stats_prints),
    held(
        "chive mark <path> <backed-up|",
        Shows::CommandLine,
        chive_accepts_every_command_line,
    ),
    held(
        "marked: Documents/thesis.pdf — backed-up",
        Shows::Printed,
        mark_prints_for_a_command,
    ),
    held(
        "marked: Downloads/installer.apk — not-needed, removable",
        Shows::Printed,
        mark_prints_for_a_removable_file,
    ),
    held(
        "marked: Pictures — not-needed",
        Shows::Printed,
        mark_prints_for_a_folder,
    ),
    held(
        "marked: conf/emacs.d — backed-up",
        Shows::Printed,
        mark_prints_for_a_folders_recipe,
    ),
    held(
        "unmarked: Downloads/installer.apk",
        Shows::Printed,
        unmark_prints,
    ),
    held(
        "chive clean ",
        Shows::CommandLine,
        chive_accepts_every_command_line,
    ),
    held("Would remove 2 file(s):", Shows::Printed, clean_prints),
    held(
        "chive library ",
        Shows::CommandLine,
        chive_accepts_every_command_line,
    ),
    held(
        "chive config init",
        Shows::CommandLine,
        chive_accepts_every_command_line,
    ),
    held(
        "chive export ",
        Shows::CommandLine,
        chive_accepts_every_command_line,
    ),
    held(
        "chive import ",
        Shows::CommandLine,
        chive_accepts_every_command_line,
    ),
];

/// Which entry of [`HELD`] each block of the document belongs to, in the
/// document's order. A block nothing holds, a block two entries claim, and an
/// entry with no block or with two are each a failure, and so is an entry
/// that says a block shows one thing where its fence says another.
fn every_block_with_what_holds_it() -> Vec<(String, &'static Held)> {
    let found = blocks(&spec());
    let mut wrong = Vec::new();
    let mut paired = Vec::new();
    for (fence, body) in &found {
        let first = body.lines().next().unwrap_or_default();
        let holders: Vec<&Held> = HELD.iter().filter(|h| body.starts_with(h.starts)).collect();
        match holders.as_slice() {
            [] => wrong.push(format!("nothing holds the block beginning {first:?}")),
            [one] if one.shows.fence() != fence => wrong.push(format!(
                "the block beginning {first:?} is fenced {fence:?}, and is held as {:?}",
                one.shows
            )),
            [one] => paired.push((body.clone(), *one)),
            many => wrong.push(format!(
                "{} entries claim the block beginning {first:?}",
                many.len()
            )),
        }
    }
    for h in HELD {
        let n = found
            .iter()
            .filter(|(_, body)| body.starts_with(h.starts))
            .count();
        if n != 1 {
            wrong.push(format!(
                "{n} blocks begin {:?}; there must be one",
                h.starts
            ));
        }
    }
    assert!(
        wrong.is_empty(),
        "target-state.md and HELD disagree about which blocks there are:\n  {}",
        wrong.join("\n  ")
    );
    paired
}

#[test]
fn chive_does_what_every_block_of_the_spec_shows() {
    let mut failed = Vec::new();
    for (body, held) in every_block_with_what_holds_it() {
        if catch_unwind(AssertUnwindSafe(|| (held.by)(&body))).is_err() {
            failed.push(held.starts.lines().last().unwrap_or_default());
        }
    }
    assert!(
        failed.is_empty(),
        "chive does not do what target-state.md shows in {} block(s), each reported above:\n  {}",
        failed.len(),
        failed.join("\n  ")
    );
}

fn another_letter(c: char) -> char {
    if c == 'x' { 'y' } else { 'x' }
}

/// A block with one thing in it changed, of the kind every check must
/// notice: a letter of what is printed, the command of a command line, the
/// first key of a file, the first name in the directory.
fn changed(shows: Shows, body: &str) -> String {
    let at = match shows {
        Shows::Printed => body.rfind(|c: char| c.is_ascii_alphabetic()),
        Shows::CommandLine => body.find("chive ").and_then(|line| {
            Some(line + 5 + body[line + 5..].find(|c: char| c.is_ascii_alphabetic())?)
        }),
        Shows::File => body
            .find(" = ")
            .and_then(|eq| body[..eq].rfind(|c: char| c.is_ascii_alphabetic())),
        Shows::Directory => body
            .find('\n')
            .and_then(|nl| Some(nl + body[nl..].find(|c: char| c.is_ascii_alphabetic())?)),
    }
    .unwrap_or_else(|| panic!("nothing to change in the block:\n{body}"));
    let was = body[at..].chars().next().unwrap();
    format!("{}{}{}", &body[..at], another_letter(was), &body[at + 1..])
}

/// A check that noticed nothing would hold nothing, and every other test of
/// this file would still pass. So each block is shown to its own check with
/// one thing changed, and the check must fail.
#[test]
fn no_block_can_change_without_its_check_failing() {
    let mut unnoticed = Vec::new();
    for (body, held) in every_block_with_what_holds_it() {
        let other = changed(held.shows, &body);
        if catch_unwind(AssertUnwindSafe(|| (held.by)(&other))).is_ok() {
            unnoticed.push(format!("{}\n--- passed as ---\n{other}", held.starts));
        }
    }
    assert!(
        unnoticed.is_empty(),
        "{} block(s) were changed and the check that holds each one passed:\n\n{}",
        unnoticed.len(),
        unnoticed.join("\n\n")
    );
}

/// The table under D45 says which kinds of block the document may hold. The
/// document has blocks of exactly those kinds, and no other.
#[test]
fn the_spec_holds_the_kinds_of_block_the_register_says_and_no_others() {
    let register = document("docs/spec/decisions.md");
    let entry = register
        .split("\n### D45 ")
        .nth(1)
        .expect("the register has an entry for D45");
    let ruled: BTreeSet<String> = entry
        .lines()
        .skip_while(|l| !l.starts_with("| The word after the fence"))
        .skip(2)
        .take_while(|l| l.starts_with('|'))
        .map(|row| {
            row.split('|')
                .nth(1)
                .unwrap()
                .trim()
                .trim_matches('`')
                .to_string()
        })
        .collect();
    let known: BTreeSet<String> = Shows::ALL
        .iter()
        .map(|s| s.in_the_register().to_string())
        .collect();
    assert_eq!(
        ruled, known,
        "D45's table and this file name different kinds of block"
    );
    let in_the_document: BTreeSet<String> = blocks(&spec())
        .into_iter()
        .map(|(fence, _)| {
            if fence.is_empty() {
                "none".to_string()
            } else {
                fence
            }
        })
        .collect();
    assert_eq!(
        in_the_document, ruled,
        "target-state.md has a kind of block D45 does not rule on, or lacks one it does"
    );
}

/// Stated here and not read from anywhere: how many blocks of each kind the
/// document shows. Deleting the examples, which is the other answer to #61,
/// fails this before it fails anything else.
#[test]
fn the_spec_still_shows_its_thirty_seven_blocks() {
    let mut counted: BTreeMap<Shows, usize> = BTreeMap::new();
    for (_, held) in every_block_with_what_holds_it() {
        *counted.entry(held.shows).or_default() += 1;
    }
    let stated = BTreeMap::from([
        (Shows::Printed, 12),
        (Shows::CommandLine, 14),
        (Shows::File, 10),
        (Shows::Directory, 1),
    ]);
    assert_eq!(counted, stated);
}

/// The README is a second document that shows blocks. One of them is the
/// spec's restore plan, and must be. Each of the others is the spec's own
/// block word for word, and held where that is; or command lines, each held
/// as the spec's are; or one of three files held here. Any other fails.
#[test]
fn the_readme_shows_nothing_the_spec_s_checks_do_not_hold() {
    let readme = document("README.md");
    let spec = spec();
    assert_eq!(
        block(&readme, "Restore plan: into /home/new"),
        block(&spec, "Restore plan: into /home/new"),
        "the README's plan is the spec's"
    );
    let the_spec_s: BTreeSet<String> = blocks(&spec).into_iter().map(|(_, body)| body).collect();
    let mut lines = 0;
    for (fence, body) in blocks(&readme) {
        if the_spec_s.contains(&body) {
            continue;
        }
        match fence.as_str() {
            "bash" => lines += every_option_is_one_the_command_takes(&body),
            "toml" if body.contains("name = \"from-dotfiles\"") => {
                the_declaration_backs_up_the_file_it_names(&body)
            }
            "toml" if body.starts_with("[policy.restore]") => {
                the_policies_shown_are_the_defaults(&body)
            }
            "toml" if body.starts_with("[[rules]]") => {
                the_readme_s_rules_decide_what_they_say(&body)
            }
            _ => panic!(
                "nothing holds the README's block beginning {:?}",
                body.lines().next().unwrap_or_default()
            ),
        }
    }
    assert!(lines > 20, "only {lines} command lines were found to check");
}

fn the_readme_s_rules_decide_what_they_say(shown: &str) {
    let env = Env::new("readme_rules");
    env.config(shown);
    env.put("work/.gitignore", ".venv/\n.env\n");
    env.git_repo("work");
    env.put("work/.venv/pyvenv.cfg", "home = /usr\n");
    env.put("work/.env", "SECRET=1\n");
    env.put("Downloads/installer.apk", "apk");
    env.scan();
    let derived = env.entry("work/.venv/pyvenv.cfg");
    assert_eq!(
        (derived.state(), derived.decided_by()),
        ("not-needed".into(), "rule".into())
    );
    assert_eq!(env.entry("work/.env").state(), "needs-backup");
    assert_eq!(env.entry("Downloads/installer.apk").state(), "not-needed");
    assert_eq!(
        env.ok(&["clean", "--dry-run"]).lines().collect::<Vec<_>>(),
        ["Would remove 1 file(s):", "  Downloads/installer.apk"],
        "only what a rule called removable"
    );
}

// ---- the machines the document's examples are about -----------------------

const DOTFILES_URL: &str = "https://example.com/me/dotfiles.git";
const THESIS_COMMAND: &str = "cp /mnt/nas/thesis.pdf '{dest}'";

/// The machine the examples are about, before the owner has marked anything:
/// eight files, of which chive can explain three.
fn the_documented_machine(name: &str) -> Env {
    let env = Env::new(name);
    env.symlink(".old-profile", Path::new("/nix/store/gone-profile"));
    env.symlink(".zshrc", &env.home.join("dotfiles/zshrc"));
    env.put("Documents/thesis.pdf", "thesis");
    env.put("Downloads/installer.apk", "apk");
    // 244.1 KB, as `chive holes` shows it.
    env.put("Pictures/photo.nef", &"r".repeat(249_958));
    env.put("dotfiles/emacs/init.el", ";; init\n");
    env.put("dotfiles/zshrc", "# zshrc\n");
    let repo = env.git_repo("dotfiles");
    git(&repo, &["branch", "-M", "main"]);
    env.publish("dotfiles");
    git(&repo, &["remote", "set-url", "origin", DOTFILES_URL]);
    env.put("dotfiles/scratch.txt", "123456789");
    env
}

/// The same machine once the owner has said how the thesis is backed up and
/// that the installer may go.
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
    env.ok(&[
        "mark",
        "Downloads/installer.apk",
        "not-needed",
        "--removable",
    ]);
    env
}

/// A machine with the folder the marks section talks about.
fn a_machine_with_an_emacs_folder(name: &str) -> Env {
    let env = Env::new(name);
    for file in ["init.el", "early-init.el", "custom.el"] {
        env.put(&format!("conf/emacs.d/{file}"), ";; emacs\n");
    }
    env.scan();
    env
}

fn assert_prints(what: &str, printed: &str, documented: &str) {
    assert!(
        printed.trim_end() == documented.trim_end(),
        "`{what}` does not print what the spec shows.\n\n--- the spec ---\n{documented}\n\n\
         --- chive ---\n{printed}\n"
    );
}

// ---- blocks that show what a command prints --------------------------------

/// The scan the document shows is of the documented machine on a day when
/// every paragraph a scan may add has something to say: it has been scanned
/// before, and a file a pushed branch holds has been deleted since.
fn scan_prints(shown: &str) {
    let env = the_documented_machine("spec_scan");
    env.install_tool("brew");
    env.install_tool("cargo");
    for n in 1..=35 {
        env.installed(&format!("formula-{n}"));
    }
    for n in 1..=7 {
        env.crate_bin(&format!("crate-{n}"), &format!("tool-{n}"));
    }
    env.put("app/node_modules/dep/index.js", "x");
    env.put("lib/node_modules/dep/index.js", "x");
    env.put("Private/diary.txt", "x");
    let private = env.home.join("Private");
    std::fs::set_permissions(&private, std::fs::Permissions::from_mode(0o000)).unwrap();
    env.scan();
    std::fs::remove_file(env.home.join("dotfiles/emacs/init.el")).unwrap();
    let printed = env.scan();
    std::fs::set_permissions(&private, std::fs::Permissions::from_mode(0o755)).unwrap();
    assert_prints("chive scan", &printed, shown);
}

fn status_prints(shown: &str) {
    let env = the_documented_machine_marked("spec_status");
    assert_prints("chive status", &env.ok(&["status"]), shown);
}

fn holes_prints(shown: &str) {
    let env = the_documented_machine_marked("spec_holes");
    assert_prints("chive holes", &env.ok(&["holes"]), shown);
}

fn stats_prints(shown: &str) {
    let env = the_documented_machine_marked("spec_stats");
    assert_prints("chive stats", &env.ok(&["stats"]), shown);
}

fn clean_prints(shown: &str) {
    let env = the_documented_machine_marked("spec_clean");
    assert_prints(
        "chive clean --dry-run",
        &env.ok(&["clean", "--dry-run"]),
        shown,
    );
}

fn mark_prints_for_a_command(shown: &str) {
    let env = the_documented_machine("spec_mark_command");
    env.scan();
    let printed = env.ok(&[
        "mark",
        "Documents/thesis.pdf",
        "backed-up",
        "--command",
        THESIS_COMMAND,
    ]);
    assert_prints("chive mark … backed-up --command", &printed, shown);
}

fn mark_prints_for_a_removable_file(shown: &str) {
    let env = the_documented_machine("spec_mark_removable");
    env.scan();
    let printed = env.ok(&[
        "mark",
        "Downloads/installer.apk",
        "not-needed",
        "--removable",
    ]);
    assert_prints("chive mark … not-needed --removable", &printed, shown);
}

fn mark_prints_for_a_folder(shown: &str) {
    let env = the_documented_machine("spec_mark_folder");
    env.scan();
    let printed = env.ok(&["mark", "Pictures", "not-needed"]);
    assert_prints("chive mark <folder> not-needed", &printed, shown);
}

fn mark_prints_for_a_folders_recipe(shown: &str) {
    let env = a_machine_with_an_emacs_folder("spec_mark_folder_recipe");
    let printed = env.ok(&[
        "mark",
        "conf/emacs.d",
        "backed-up",
        "--command",
        "cp '/mnt/nas/{path}' '{dest}'",
    ]);
    assert_prints("chive mark <folder> backed-up --command", &printed, shown);
}

fn unmark_prints(shown: &str) {
    let env = the_documented_machine_marked("spec_unmark");
    let printed = env.ok(&["unmark", "Downloads/installer.apk"]);
    assert_prints("chive unmark", &printed, shown);
}

/// The archive of the documented machine as the restore example has it: made
/// on `desktop`, rooted at `/home/old`, with the package entry the Recipes
/// section shows.
fn the_documented_archive(old: &Env, to: &Path) {
    let package_entry = block(&spec(), "[[files]]\npath = \"opt/bin/rg\"");
    let mut archive = String::new();
    for line in old.catalog_text().lines() {
        let line = match line.split_once(" = ") {
            Some(("root", _)) => "root = \"/home/old\"".to_string(),
            Some(("host", _)) => "host = \"desktop\"".to_string(),
            Some(("scanned_at", _)) => "scanned_at = \"2026-11-28T12:00:00+00:00\"".to_string(),
            _ => line.to_string(),
        };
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

/// What `restore` prints on a new machine given the documented archive, with
/// that machine's home written as the document writes it.
fn restore_on_a_new_machine(name: &str, extra: &[&str], exits: i32) -> (Env, String) {
    let old = the_documented_machine_marked(&format!("{name}_old"));
    let fresh = Env::new(&format!("{name}_new"));
    let archive = fresh.root.join("archive.toml");
    the_documented_archive(&old, &archive);
    // `example.com` is the documented origin; this machine reaches the
    // published repository under that name.
    let published = format!(
        "url.file://{}.insteadOf",
        old.network().join("dotfiles.git").display()
    );
    let home = fresh.home.to_str().unwrap().to_string();
    let out = fresh
        .cmd()
        .env("GIT_CONFIG_COUNT", "1")
        .env("GIT_CONFIG_KEY_0", published)
        .env("GIT_CONFIG_VALUE_0", DOTFILES_URL)
        .args([
            "restore",
            "--from",
            archive.to_str().unwrap(),
            "--root",
            &home,
        ])
        .args(extra)
        .output()
        .unwrap();
    let printed = String::from_utf8_lossy(&out.stdout).replace(&home, "/home/new");
    assert_eq!(out.status.code(), Some(exits), "{printed}");
    // The scratch machines share a disk, so the old one must outlive the clone.
    drop(old);
    (fresh, printed)
}

// ---- the two blocks that are a record ---------------------------------------

/// What `restore` printed, whole, on the machine the documented archive was
/// carried to. Part of it is that machine's and no rule of chive's: which
/// programs a refused recipe wants is the system's, and what a failed command
/// says is the command's. So no other kind of machine prints the plan and the
/// run to the byte. The document is held to the file, on every machine, and
/// [`chive_prints_what_each_record_holds`] holds chive to it.
struct Record {
    file: &'static str,
    extra: &'static [&'static str],
    exits: i32,
    /// What the restore leaves in the new home.
    leaves: &'static [(&'static str, &'static str)],
}

const THE_PLAN: Record = Record {
    file: "restore_dry_run.txt",
    extra: &["--dry-run"],
    exits: 3,
    leaves: &[],
};

const THE_RUN: Record = Record {
    file: "restore_yes_run_commands.txt",
    extra: &["--yes", "--run-commands"],
    exits: 1,
    leaves: &[
        ("dotfiles/emacs/init.el", ";; init\n"),
        (".zshrc", "# zshrc\n"),
    ],
};

const RECORDS: [&Record; 2] = [&THE_PLAN, &THE_RUN];

/// The system the records were taken on.
const RECORDED_ON: &str = "macos";

/// Set on a machine of that system to take the records again:
/// `CHIVE_RECORD=1 cargo test chive_prints_what_each_record_holds`.
const TAKE_THE_RECORDS_AGAIN: &str = "CHIVE_RECORD";

/// What chive printed on one machine, and what the thesis's command says
/// there when it is run without chive.
#[derive(Clone)]
struct Printed {
    text: String,
    the_command_said: String,
}

impl Record {
    fn rel(&self) -> String {
        format!("tests/recorded/{}", self.file)
    }

    fn text(&self) -> String {
        document(&self.rel())
    }

    fn printed_here(&self) -> Printed {
        let name = format!("spec_{}", self.file.trim_end_matches(".txt"));
        let (fresh, text) = restore_on_a_new_machine(&name, self.extra, self.exits);
        for (file, holds) in self.leaves {
            assert_eq!(fresh.read(file), *holds, "{file}");
        }
        let home = fresh.home.to_str().unwrap();
        let thesis = THESIS_COMMAND.replace("{dest}", &format!("{home}/Documents/thesis.pdf"));
        let said = fresh.tool("sh").args(["-c", &thesis]).output().unwrap();
        assert!(
            !said.status.success(),
            "`{thesis}` worked here, and on the documented machine nothing is at /mnt/nas"
        );
        Printed {
            text,
            the_command_said: String::from_utf8_lossy(&said.stderr)
                .trim()
                .replace(home, "/home/new"),
        }
    }

    fn take(&self, printed: &str) {
        let path = Path::new(env!("CARGO_MANIFEST_DIR")).join(self.rel());
        std::fs::create_dir_all(path.parent().unwrap()).unwrap();
        // Another test may be reading the record while this one writes it.
        let whole = path.with_extension("taken");
        std::fs::write(&whole, printed).unwrap();
        std::fs::rename(&whole, &path).unwrap();
    }
}

fn assert_is_the_record(record: &Record, shown: &str) {
    let recorded = record.text();
    assert!(
        shown.trim_end() == recorded.trim_end(),
        "target-state.md does not show what {} holds. The record is what chive printed, \
         and the document follows it.\n\n--- the spec ---\n{shown}\n\n--- the record ---\n\
         {recorded}\n",
        record.rel()
    );
}

fn restore_plans(shown: &str) {
    assert_is_the_record(&THE_PLAN, shown);
}

fn restore_runs(shown: &str) {
    // The plan's last paragraph says what --run-commands is for, and is not
    // printed to an owner who has passed it.
    let plan = block(&spec(), "Restore plan: into /home/new");
    let (plan, asks) = plan.rsplit_once("\n\n").unwrap();
    assert!(asks.contains("--run-commands"), "{asks}");
    assert_is_the_record(&THE_RUN, &format!("{plan}\n\n{shown}"));
}

/// The two places where a restore prints the restoring machine's words: the
/// programs a refused recipe wants and the machine lacks, between these two,
/// and what a command that failed said for itself, after [`SAID`].
const WANTS: (&str, &str) = (": needs ", " not on this machine");
const SAID: &str = " — exit code 1: ";

/// `text` with other words in those two places.
fn with_the_machine_s_words_as(text: &str, wants: &str, said: &str) -> String {
    let lines: Vec<String> = text
        .trim_end()
        .lines()
        .map(|line| {
            let wanted = line
                .strip_suffix(WANTS.1)
                .and_then(|l| l.split_once(WANTS.0));
            if let Some((chive_s, _)) = line.split_once(SAID) {
                format!("{chive_s}{SAID}{said}")
            } else if let Some((chive_s, _)) = wanted {
                format!("{chive_s}{}{wants}{}", WANTS.0, WANTS.1)
            } else {
                line.to_string()
            }
        })
        .collect();
    lines.join("\n")
}

fn chive_s_own_words(text: &str) -> String {
    with_the_machine_s_words_as(text, "…", "…")
}

/// How what chive printed parts from a record, if it does. Every machine is
/// held to chive's own words, and to quoting a failed command as that command
/// speaks there. A machine of the record's kind is held to every byte.
fn parts_from(record: &str, printed: &Printed, of_the_record_s_kind: bool) -> Option<String> {
    let (record, text) = (record.trim_end(), printed.text.trim_end());
    let both = format!("--- the record ---\n{record}\n\n--- chive ---\n{text}\n");
    if chive_s_own_words(text) != chive_s_own_words(record) {
        return Some(format!("chive's own words are not the record's.\n\n{both}"));
    }
    let misquoted = text
        .lines()
        .filter_map(|line| line.split_once(SAID))
        .find(|(_, said)| *said != printed.the_command_said);
    if let Some((_, said)) = misquoted {
        return Some(format!(
            "chive says the command said {said:?}, and run by hand here it says {:?}",
            printed.the_command_said
        ));
    }
    if of_the_record_s_kind && text != record {
        return Some(format!(
            "this machine is of the record's kind and does not print it to the byte. If chive \
             is right, take the record again ({TAKE_THE_RECORDS_AGAIN}=1) and bring \
             target-state.md to it.\n\n{both}"
        ));
    }
    None
}

#[test]
fn chive_prints_what_each_record_holds() {
    let this = std::env::consts::OS;
    let mut parted = Vec::new();
    for record in RECORDS {
        let here = record.printed_here();
        if std::env::var_os(TAKE_THE_RECORDS_AGAIN).is_some() {
            assert_eq!(
                this, RECORDED_ON,
                "the records are what a machine of one system printed, and the document \
                 shows that machine"
            );
            record.take(&here.text);
        }
        if let Some(how) = parts_from(&record.text(), &here, this == RECORDED_ON) {
            parted.push(format!("{}: {how}", record.rel()));
        }
    }
    assert!(parted.is_empty(), "{}", parted.join("\n\n"));
}

/// Stated here and read from nowhere: the words of the records that are the
/// recording machine's, which a machine of another kind is not held to.
const THE_RECORDING_MACHINE_S: [&str; 2] = [
    "brew, which is",
    "cp: /mnt/nas/thesis.pdf: No such file or directory",
];

/// Words a machine of another kind could put in the same two places.
const ANOTHER_MACHINE_S: [&str; 2] = [
    "sudo and apt-get, or brew, which are",
    "cp: cannot stat '/mnt/nas/thesis.pdf': No such file or directory",
];

/// A record that held nothing off the recording machine would pass there for
/// ever. So each letter of each record is changed in turn. A machine of the
/// record's kind must part from every one; a machine of another kind from
/// every one but the letters stated above, and from no other word.
#[test]
fn a_record_holds_every_machine_to_all_but_the_recording_machine_s_words() {
    let letters = |s: &str| s.chars().filter(char::is_ascii_alphabetic).count();
    for record in RECORDS {
        let text = record.text();
        let what = record.rel();
        let as_recorded = Printed {
            text: text.clone(),
            the_command_said: THE_RECORDING_MACHINE_S[1].to_string(),
        };
        assert_eq!(parts_from(&text, &as_recorded, true), None, "{what}");

        let elsewhere = Printed {
            text: with_the_machine_s_words_as(&text, ANOTHER_MACHINE_S[0], ANOTHER_MACHINE_S[1]),
            the_command_said: ANOTHER_MACHINE_S[1].to_string(),
        };
        assert_eq!(parts_from(&text, &elsewhere, false), None, "{what}");
        assert!(parts_from(&text, &elsewhere, true).is_some(), "{what}");
        let misquoting = Printed {
            the_command_said: THE_RECORDING_MACHINE_S[1].to_string(),
            ..elsewhere.clone()
        };
        assert_eq!(
            parts_from(&text, &misquoting, false).is_some(),
            text.contains(SAID),
            "{what}"
        );

        let mut not_held_elsewhere = 0;
        for (at, was) in text.char_indices().filter(|(_, c)| c.is_ascii_alphabetic()) {
            let moved = format!("{}{}{}", &text[..at], another_letter(was), &text[at + 1..]);
            assert!(
                parts_from(&moved, &as_recorded, true).is_some(),
                "{what}: letter {at} changed, and the recording machine still agrees"
            );
            if parts_from(&moved, &as_recorded, false).is_none() {
                not_held_elsewhere += 1;
            }
        }
        let stated: usize = THE_RECORDING_MACHINE_S
            .iter()
            .map(|words| text.matches(words).count() * letters(words))
            .sum();
        assert!(
            stated > 0,
            "{what} has none of the recording machine's words"
        );
        assert_eq!(not_held_elsewhere, stated, "{what}");
    }
}

// ---- blocks that show a command line ----------------------------------------

const NESTED: &[(&str, &str)] = &[
    ("config", "init"),
    ("config", "show"),
    ("library", "show"),
    ("library", "fetch"),
];

/// The command a line calls, `["config", "init"]` for a nested one.
fn command_of(line: &str) -> Vec<&str> {
    let words: Vec<&str> = line.split_whitespace().collect();
    let mut command = vec![words[1]];
    let second = words.get(2).map(|w| w.trim_start_matches('['));
    if let Some(second) = second.filter(|s| NESTED.contains(&(words[1], s))) {
        command.push(second);
    }
    command
}

/// Every `--option` written in `text`.
fn options_in(text: &str) -> BTreeSet<String> {
    let mut found = BTreeSet::new();
    let mut rest = text;
    while let Some(at) = rest.find("--") {
        let option: String = rest[at..]
            .chars()
            .take_while(|c| c.is_ascii_lowercase() || *c == '-')
            .collect();
        rest = &rest[at + option.len().max(2)..];
        if option.len() > 2 {
            found.insert(option);
        }
    }
    found
}

/// For each `chive …` line of a shell block: the command exists and takes
/// every option on the line. Returns how many lines there were.
fn every_option_is_one_the_command_takes(body: &str) -> usize {
    let env = Env::new("spec_command_line");
    let mut lines = 0;
    // A line that ends in `\` goes on in the next.
    let body = body.replace("\\\n", " ");
    for line in body.lines().filter(|l| l.starts_with("chive ")) {
        let command = command_of(line);
        let mut args = command.clone();
        args.push("--help");
        let help = env.ok(&args);
        let takes = options_in(&help);
        // What stands after a `#` is said to the reader, not to chive.
        let said = line.split("  # ").next().unwrap();
        for option in options_in(said) {
            assert!(
                takes.contains(&option),
                "the document shows `{line}`, and `chive {} --help` has no {option}:\n{help}",
                command.join(" ")
            );
        }
        for nested in commands_offered_in_brackets(said) {
            env.ok(&[command[0], nested, "--help"]);
        }
        lines += 1;
    }
    lines
}

/// The bare words a line offers between `[` and `]`, as `[show | fetch]`
/// does: each is a command of its own under the line's command.
fn commands_offered_in_brackets(said: &str) -> Vec<&str> {
    let mut offered = Vec::new();
    let mut depth = 0usize;
    for word in said.split_whitespace() {
        depth += word.matches('[').count();
        let bare = word.trim_matches(['[', ']', '.']);
        let is_a_word =
            !bare.is_empty() && bare.chars().all(|c| c.is_ascii_lowercase() || c == '-');
        if depth > 0 && is_a_word && !bare.starts_with('-') {
            offered.push(bare);
        }
        depth = depth.saturating_sub(word.matches(']').count());
    }
    offered
}

/// A line with no `<placeholder>` and no `[choice]` in it is one the owner
/// could type as it stands.
fn can_be_typed_as_it_stands(line: &str) -> bool {
    !line.contains('<') && !line.contains('[')
}

/// A file of [`a_machine_with_an_emacs_folder`], for a line that says `<path>`.
const A_FILE_OF_THE_MACHINE: &str = "conf/emacs.d/custom.el";

/// The words an owner types for a line: the line as it stands, or with a
/// file of the machine where it says `<path>`. A line with any other blank
/// or choice in it cannot be typed, and is held by its options alone.
fn as_it_is_typed(line: &str) -> Option<Vec<String>> {
    let said = line.replace("<path>", A_FILE_OF_THE_MACHINE);
    can_be_typed_as_it_stands(&said).then(|| words(&said))
}

/// A blank that offers words, as `<backed-up|needs-backup>` does, cannot be
/// typed. Each word it offers stands in that place on a line of the document
/// that is typed, so chive has been given every one of them.
fn every_word_a_choice_offers_is_typed_on_some_line(line: &str) {
    let offered: Vec<&str> = line.split_whitespace().collect();
    let typed: Vec<Vec<String>> = blocks(&spec())
        .iter()
        .filter(|(fence, _)| fence == Shows::CommandLine.fence())
        .flat_map(|(_, body)| body.lines())
        .filter(|l| l.starts_with("chive "))
        .filter_map(as_it_is_typed)
        .collect();
    for (at, blank) in offered.iter().enumerate() {
        let choice = blank
            .strip_prefix('<')
            .and_then(|b| b.strip_suffix('>'))
            .filter(|b| b.contains('|'));
        for word in choice.into_iter().flat_map(|c| c.split('|')) {
            assert!(
                typed
                    .iter()
                    .any(|t| t[1] == offered[1] && t.get(at).is_some_and(|w| w == word)),
                "`{line}` offers {word:?}, and no line of the document that can be typed \
                 gives `chive {}` that word",
                offered[1]
            );
        }
    }
}

/// The words of a shell line, with `'…'` and `"…"` each one word and nothing
/// read after an unquoted `#`.
fn words(line: &str) -> Vec<String> {
    let mut out = Vec::new();
    let mut word = String::new();
    let mut started = false;
    let mut quote: Option<char> = None;
    for c in line.chars() {
        match (quote, c) {
            (Some(q), c) if c == q => quote = None,
            (Some(_), c) => word.push(c),
            (None, '\'' | '"') => {
                quote = Some(c);
                started = true;
            }
            (None, '#') if !started => break,
            (None, c) if c.is_whitespace() => {
                if started {
                    out.push(std::mem::take(&mut word));
                    started = false;
                }
            }
            (None, c) => {
                word.push(c);
                started = true;
            }
        }
    }
    if started {
        out.push(word);
    }
    out
}

/// A synopsis is checked against `--help` in both directions: it shows no
/// option the command lacks, and the command has none the document's
/// synopses leave out. A line that can be typed is typed, on a machine that
/// has the folder it names, and must be accepted; what it says after `#`
/// about how often the recipe runs is what `mark` then says.
fn chive_accepts_every_command_line(body: &str) {
    assert!(
        every_option_is_one_the_command_takes(body) > 0,
        "the block shows no `chive …` line:\n{body}"
    );
    for line in body.lines().filter(|l| l.starts_with("chive ")) {
        every_word_a_choice_offers_is_typed_on_some_line(line);
        let Some(typed) = as_it_is_typed(line) else {
            continue;
        };
        let env = a_machine_with_an_emacs_folder("spec_typed");
        let args: Vec<&str> = typed[1..].iter().map(String::as_str).collect();
        let printed = env.ok(&args);
        if line.contains("# once for each file") {
            assert!(printed.contains("it runs once for each file"), "{printed}");
        }
        if line.contains("# once for the folder") {
            assert!(
                printed.contains("it runs once for the whole folder"),
                "{printed}"
            );
        }
    }
}

/// The other direction, over the whole document: an option a command takes
/// is shown on some line for that command.
#[test]
fn the_spec_shows_every_option_every_command_takes() {
    let env = Env::new("spec_every_option");
    let everywhere = ["--help", "--config-dir", "--declare"];
    let mut shown: BTreeMap<Vec<String>, BTreeSet<String>> = BTreeMap::new();
    for (fence, body) in blocks(&spec()) {
        if fence != "bash" {
            continue;
        }
        for line in body.lines().filter(|l| l.starts_with("chive ")) {
            let command: Vec<String> = command_of(line).iter().map(|w| w.to_string()).collect();
            let said = line.split("  # ").next().unwrap();
            shown.entry(command).or_default().extend(options_in(said));
        }
    }
    let commands = [
        "scan", "status", "holes", "stats", "mark", "unmark", "restore", "clean", "import",
        "export",
    ];
    let mut all: Vec<Vec<String>> = commands.iter().map(|c| vec![c.to_string()]).collect();
    all.extend(
        NESTED
            .iter()
            .map(|(a, b)| vec![a.to_string(), b.to_string()]),
    );
    let mut missing = Vec::new();
    for command in all {
        let mut args: Vec<&str> = command.iter().map(String::as_str).collect();
        args.push("--help");
        let takes = options_in(&env.ok(&args));
        // `chive library [show | fetch]` is one line for both.
        let on_its_line = shown.get(&command).or_else(|| shown.get(&command[..1]));
        if command.len() == 1 && on_its_line.is_none() {
            missing.push(format!("`chive {}` is on no line", command.join(" ")));
            continue;
        }
        for option in takes {
            if everywhere.contains(&option.as_str()) {
                continue;
            }
            if !on_its_line.is_some_and(|s| s.contains(&option)) {
                missing.push(format!("`chive {}` takes {option}", command.join(" ")));
            }
        }
    }
    assert!(
        missing.is_empty(),
        "target-state.md shows no command line with these:\n  {}",
        missing.join("\n  ")
    );
}

// ---- blocks that show a file -------------------------------------------------

fn import_as_a_catalog(env: &Env, rows: &str) {
    let file = env.root.join("shown.toml");
    std::fs::write(
        &file,
        format!("[meta]\nroot = \"/home/old\"\nscanned_at = \"t\"\nhost = \"h\"\n\n{rows}\n"),
    )
    .unwrap();
    env.ok(&["import", "--yes", "--from", file.to_str().unwrap()]);
}

fn an_entry_is_one_chive_reads_as_written(shown: &str) {
    let env = Env::new("spec_entry");
    import_as_a_catalog(&env, shown);
    let written = env.catalog();
    let shown: toml::Value = toml::from_str(shown).unwrap();
    // chive adds a size to an entry that has none; every key shown is kept.
    for (key, value) in shown["files"][0].as_table().unwrap() {
        assert_eq!(written["files"][0].get(key), Some(value), "{key}");
    }
    each_category_is_the_one_chive_gives("spec_entry_category", &shown);
}

/// An import carries any word across, so reading a catalog back says nothing
/// of the categories in it. Here chive is asked: each entry's category is the
/// one it gives a file of that name, and where the name says nothing, the one
/// the recipe that backs the entry up gives.
fn each_category_is_the_one_chive_gives(machine: &str, catalog: &toml::Value) {
    let files = catalog["files"].as_array().unwrap();
    let recipe_of = |f: &toml::Value| f.get("recipe").and_then(|r| r.as_str().map(str::to_string));
    let named = Env::new(machine);
    for f in files.iter().filter(|f| recipe_of(f).is_none()) {
        named.put(f["path"].as_str().unwrap(), "x");
    }
    named.scan();
    for f in files {
        let path = f["path"].as_str().unwrap();
        if let Some(recipe) = recipe_of(f) {
            let mut said = vec!["mark", path, "backed-up", "--recipe", &recipe];
            let args: Vec<String> = f["args"]
                .as_table()
                .unwrap()
                .iter()
                .map(|(name, value)| format!("{name}={}", value.as_str().unwrap()))
                .collect();
            for arg in &args {
                said.extend(["--arg", arg]);
            }
            named.ok(&said);
        }
        let shown = f.get("category").and_then(|c| c.as_str()).unwrap_or("");
        assert_eq!(
            named.entry(path).category(),
            shown,
            "the category of {path}, backed up by {:?}",
            recipe_of(f).unwrap_or_default()
        );
    }
}

fn a_package_row_is_one_chive_reads_as_written(shown: &str) {
    let env = Env::new("spec_package");
    import_as_a_catalog(&env, shown);
    let written = env.catalog();
    let shown: toml::Value = toml::from_str(shown).unwrap();
    assert_eq!(written.get("packages"), shown.get("packages"));
}

fn a_library_row_is_the_row_chive_ships(shown: &str) {
    let shipped: toml::Value = toml::from_str(&document("src/library/builtin.toml")).unwrap();
    let shown: toml::Value = toml::from_str(shown).unwrap();
    let (table, rows) = shown
        .as_table()
        .and_then(|t| t.iter().next())
        .expect("the block shows one kind of row");
    let row = rows.as_array().and_then(|r| r.first()).unwrap();
    let name = row.get("name").and_then(|n| n.as_str()).unwrap();
    let in_the_library = shipped
        .get(table)
        .and_then(|rows| rows.as_array())
        .and_then(|rows| {
            rows.iter()
                .find(|r| r.get("name").and_then(|n| n.as_str()) == Some(name))
        })
        .unwrap_or_else(|| panic!("chive ships no [[{table}]] named {name}"));
    assert_eq!(row, in_the_library, "[[{table}]] {name}");
}

fn the_declaration_backs_up_the_file_it_names(shown: &str) {
    let env = Env::new("spec_declaration");
    let file = env.network().join("chive.toml");
    std::fs::write(&file, shown).unwrap();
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

fn the_declarations_are_named_as_the_settings_name_them(shown: &str) {
    let env = Env::new("spec_library_setting");
    env.config(shown);
    let out = env.ok(&["config", "show"]);
    let settings: toml::Value = toml::from_str(shown).unwrap();
    let named = settings["library"]["declarations"].as_array().unwrap();
    assert_eq!(named.len(), 2);
    for declaration in named {
        let line = format!("  - {}", declaration.as_str().unwrap());
        assert!(out.lines().any(|l| l == line), "{out}");
    }
}

fn the_rule_about_installers_decides_what_it_says(shown: &str) {
    let env = Env::new("spec_rule_installers");
    env.config(shown);
    env.put("Downloads/installer.apk", "apk");
    env.put("Downloads/notes.txt", "notes");
    env.scan();
    let apk = env.entry("Downloads/installer.apk");
    assert_eq!(
        (apk.state(), apk.decided_by()),
        ("not-needed".into(), "rule".into())
    );
    assert_eq!(env.entry("Downloads/notes.txt").state(), "needs-backup");
}

fn the_rule_about_ignored_files_decides_what_it_says(shown: &str) {
    let env = Env::new("spec_rule_ignored");
    env.config(shown);
    env.put("work/.gitignore", ".venv/\n.env\n");
    env.put("work/main.py", "print()\n");
    env.git_repo("work");
    env.put("work/.venv/pyvenv.cfg", "home = /usr\n");
    env.put("work/.env", "SECRET=1\n");
    env.put("work/new.py", "print()\n");
    env.scan();
    let derived = env.entry("work/.venv/pyvenv.cfg");
    assert_eq!(
        (derived.state(), derived.decided_by()),
        ("not-needed".into(), "rule".into())
    );
    assert_eq!(env.entry("work/.env").state(), "needs-backup", "a secret");
    assert_eq!(env.entry("work/new.py").state(), "needs-backup", "new work");
}

fn the_policies_shown_are_the_defaults(shown: &str) {
    let said = |env: &Env| -> Vec<String> {
        env.ok(&["config", "show"])
            .lines()
            .filter(|l| l.starts_with("policy."))
            .map(str::to_string)
            .collect()
    };
    let untouched = Env::new("spec_policy_defaults");
    let written = Env::new("spec_policy_shown");
    written.config(shown);
    assert_eq!(said(&written).len(), 2);
    assert_eq!(
        said(&written),
        said(&untouched),
        "the block is introduced as the defaults"
    );
}

fn sorted_by_path(mut catalog: toml::Value) -> toml::Value {
    if let Some(files) = catalog.get_mut("files").and_then(|f| f.as_array_mut()) {
        files.sort_by_key(|f| f.get("path").and_then(|p| p.as_str()).map(str::to_string));
    }
    catalog
}

/// The whole catalog the document shows is read, and written back key for
/// key, and each entry's category is the one chive gives.
fn the_catalog_is_read_and_written_back_the_same(shown: &str) {
    let env = Env::new("spec_catalog");
    let file = env.root.join("shown.toml");
    std::fs::write(&file, shown).unwrap();
    env.ok(&["import", "--yes", "--from", file.to_str().unwrap()]);
    let written = env.catalog();
    let shown: toml::Value = toml::from_str(shown).unwrap();
    assert_eq!(sorted_by_path(written), sorted_by_path(shown.clone()));
    each_category_is_the_one_chive_gives("spec_catalog_category", &shown);
    the_marks_shown_make_the_entries_the_owner_decided(&shown);
}

/// What the owner decided, in a catalog: each such entry by its path, less
/// the size and the date, which are the file's and not the owner's.
fn decided_by_the_owner(catalog: &toml::Value) -> BTreeMap<String, toml::Table> {
    let files = catalog.get("files").and_then(|f| f.as_array());
    files
        .into_iter()
        .flatten()
        .filter(|f| f["decided_by"].as_str() == Some("owner"))
        .map(|f| {
            let mut entry = f.as_table().unwrap().clone();
            entry.remove("size");
            entry.remove("modified");
            (f["path"].as_str().unwrap().to_string(), entry)
        })
        .collect()
}

/// A catalog chive wrote holds an entry for every path its owner spoke for.
/// The marks the example shows are said again through `mark`, on a machine
/// that has the files the example says are here, and what the owner decided
/// there is what the example shows: no entry more, and none less.
fn the_marks_shown_make_the_entries_the_owner_decided(shown: &toml::Value) {
    let env = Env::new("spec_catalog_marks");
    for f in shown["files"].as_array().unwrap() {
        if f.get("present").and_then(|p| p.as_bool()) != Some(false) {
            env.put(f["path"].as_str().unwrap(), "x");
        }
    }
    env.scan();
    for mark in shown["marks"].as_array().unwrap() {
        let mut said = vec!["mark", mark["path"].as_str().unwrap()];
        said.push(mark["mark"].as_str().unwrap());
        if let Some(recipe) = mark.get("recipe") {
            said.extend(["--recipe", recipe.as_str().unwrap()]);
        }
        let args: Vec<String> = mark
            .get("args")
            .and_then(|a| a.as_table())
            .into_iter()
            .flatten()
            .map(|(name, value)| format!("{name}={}", value.as_str().unwrap()))
            .collect();
        for arg in &args {
            said.extend(["--arg", arg]);
        }
        if mark.get("removable").and_then(|r| r.as_bool()) == Some(true) {
            said.push("--removable");
        }
        env.ok(&said);
    }
    assert_eq!(
        decided_by_the_owner(&env.catalog()),
        decided_by_the_owner(shown),
        "what the owner decided on a machine given the marks shown, and what the example shows"
    );
}

// ---- the block that shows a directory ----------------------------------------

/// A store that has been through `config init`, a scan, a library file of the
/// owner's and a declaration named by URL holds what the layout shows, and
/// one thing more that the document says is not part of the archive.
fn a_store_holds_what_the_layout_shows(shown: &str) {
    let env = Env::new("spec_store");
    env.ok(&["config", "init"]);
    env.library(
        "mine.toml",
        "[[recipe]]\nname = \"mine\"\nargs = []\n\n[[recipe.variant]]\nsteps = [{ run = [\"true\"] }]\n",
    );
    let work = env.network().join("machine");
    std::fs::create_dir_all(&work).unwrap();
    std::fs::write(work.join("chive.toml"), "").unwrap();
    git(&work, &["init", "-q", "."]);
    git(&work, &["add", "-A"]);
    git(&work, &["commit", "-q", "-m", "declaration"]);
    let url = format!("file://{}", work.display());
    env.put("notes.txt", "x");
    env.ok(&["--declare", &url, "scan", env.home.to_str().unwrap()]);
    assert!(env.ok(&["library"]).contains("mine"));

    let mut lines = shown.lines();
    assert_eq!(lines.next(), Some("~/.config/chive/"));
    let mut in_the_layout = BTreeSet::new();
    for line in lines {
        let name = line
            .trim_start_matches([' ', '├', '└', '─', '│'])
            .split_whitespace()
            .next()
            .unwrap();
        let (top, below) = name.split_once('/').unwrap_or((name, ""));
        let here = env.store.join(top);
        match below {
            "" if name.ends_with('/') => assert!(here.is_dir(), "{name} is a directory"),
            "" => assert!(here.is_file(), "{name} is a file"),
            "*.toml" => {
                let all_toml = std::fs::read_dir(&here)
                    .unwrap()
                    .flatten()
                    .all(|e| e.path().extension().is_some_and(|x| x == "toml"));
                assert!(all_toml, "{name}");
            }
            other => panic!("the layout shows {other:?}, which this check cannot read"),
        }
        in_the_layout.insert(top.to_string());
    }
    let in_the_store: BTreeSet<String> = std::fs::read_dir(&env.store)
        .unwrap()
        .flatten()
        .map(|e| e.file_name().to_string_lossy().into_owned())
        .filter(|name| name != ".lock")
        .collect();
    assert_eq!(in_the_store, in_the_layout);
}
