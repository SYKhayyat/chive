//! The command line: parsing, and a thin dispatch to the operations.

use std::collections::BTreeMap;
use std::path::{Path, PathBuf};

use clap::{Parser, Subcommand};

use crate::app::{App, ScanOptions};
use crate::catalog::{self, Catalog};
use crate::clean;
use crate::config::{Config, Overwrite};
use crate::error::{Error, Result};
use crate::library::{self, Library, Os, call_mismatch, os_matches};
use crate::mark::{Mark, MarkKind};
use crate::model::{DecidedBy, Decision, FileEntry, RecipeCall, State};
use crate::restore::{self, Fate, Outcome, Plan};
use crate::scan;
use crate::store::Store;

/// chive — know, for every file on a machine, whether it is backed up, and
/// rebuild a machine from that record.
#[derive(Debug, Parser)]
#[command(name = "chive", version, about)]
pub struct Cli {
    /// Override the config directory (default: $CHIVE_CONFIG_DIR, else ~/.config/chive).
    #[arg(global = true, long)]
    config_dir: Option<PathBuf>,

    /// Also load this declaration: a TOML file, a directory holding chive.toml,
    /// or a git URL. Applied after the ones in config.toml; may be repeated.
    #[arg(global = true, long, value_name = "PATH-OR-URL")]
    declare: Vec<String>,

    #[command(subcommand)]
    command: Command,
}

#[derive(Debug, Subcommand)]
enum Command {
    /// Walk a directory and record which backup state every file is in.
    Scan {
        /// The directory to scan.
        path: PathBuf,
        /// Directory names to skip, beyond the ones in config.toml.
        #[arg(long)]
        ignore: Vec<String>,
        /// Also write the catalog to this file.
        #[arg(long)]
        to: Option<PathBuf>,
        /// Drop backed-up files that are gone, instead of keeping their
        /// recipes for `chive restore`.
        #[arg(long)]
        forget_missing: bool,
        /// Take over a catalog written for a directory that is not on this
        /// machine, keeping its marks: this is where that tree lives now.
        #[arg(long)]
        adopt: bool,
    },
    /// List files and their backup state.
    Status {
        /// Only the files that are backed up.
        #[arg(long, conflicts_with_all = ["needs_backup", "not_needed", "missing"])]
        backed_up: bool,
        /// Only the holes.
        #[arg(long, conflicts_with_all = ["backed_up", "not_needed", "missing"])]
        needs_backup: bool,
        /// Only the files that are not needed.
        #[arg(long, conflicts_with_all = ["backed_up", "needs_backup", "missing"])]
        not_needed: bool,
        /// Only the backed-up files that are not on this machine.
        #[arg(long)]
        missing: bool,
    },
    /// The holes, largest first, with why each recipe declined them.
    Holes {
        /// Show at most this many files.
        #[arg(long, default_value_t = 50)]
        limit: usize,
    },
    /// Counts per backup state, holes first.
    Stats,
    /// Say which backup state a file is in, and how to back it up.
    Mark {
        /// The file or folder, as you would name it to any command: absolute,
        /// or relative to where you are. It need not exist here. A folder
        /// speaks for everything in it.
        path: String,
        /// backed-up, needs-backup, not-needed, or guess-first (no state of your
        /// own: let chive's own guess outrank any declaration for this file).
        state: String,
        /// With backed-up: the library recipe that rebuilds the file.
        #[arg(long, conflicts_with = "command")]
        recipe: Option<String>,
        /// With --recipe: an argument for it, as name=value. May be repeated.
        #[arg(long = "arg", value_name = "NAME=VALUE", requires = "recipe")]
        args: Vec<String>,
        /// With backed-up: your own shell command. {dest} is the file's place
        /// on the machine that restores, {root} the directory restored into.
        /// Said of a folder, it is the command of every file in it, and one
        /// that names neither {dest} nor {path} runs once for them all.
        #[arg(long)]
        command: Option<String>,
        /// With not-needed: `chive clean` may delete it. Without this, a file
        /// that is not needed is left where it is.
        #[arg(long)]
        removable: bool,
    },
    /// Take your mark back; chive works the file out again.
    Unmark {
        /// The file or folder, absolute or relative to where you are.
        path: String,
    },
    /// Make this machine match the archive: show the plan, then apply it.
    Restore {
        /// Restore only these files (default: everything that is backed up).
        /// Named as they will be on disk: absolute, or relative to where you
        /// are.
        paths: Vec<String>,
        /// The archive to restore from (default: this machine's catalog).
        #[arg(long)]
        from: Option<PathBuf>,
        /// The directory to restore into (default: the archive's own root if it
        /// exists here, otherwise your home).
        #[arg(long)]
        root: Option<PathBuf>,
        /// Leave these files out.
        #[arg(long)]
        exclude: Vec<String>,
        /// Show the plan and stop.
        #[arg(long)]
        dry_run: bool,
        /// Apply without asking.
        #[arg(long)]
        yes: bool,
        /// With --from: also run the shell commands the archive itself
        /// carries. They are shown in the plan; --yes alone never runs them.
        #[arg(long)]
        run_commands: bool,
    },
    /// Delete the files marked removable, and links that point at nothing.
    Clean {
        /// Show what would be removed and stop.
        #[arg(long)]
        dry_run: bool,
        /// Remove without asking.
        #[arg(long)]
        force: bool,
    },
    /// Show the recipe library in force here, or refresh declarations.
    Library {
        #[command(subcommand)]
        sub: Option<LibraryCmd>,
    },
    /// Show or create the settings file.
    Config {
        #[command(subcommand)]
        sub: ConfigCmd,
    },
    /// Make a catalog file this machine's catalog.
    Import {
        /// The catalog to load.
        #[arg(long)]
        from: Option<PathBuf>,
        /// Replace the catalog this machine already has, and its marks.
        #[arg(long)]
        replace: bool,
        /// Import without asking, shell commands included.
        #[arg(long)]
        yes: bool,
    },
    /// Write this machine's catalog to a file.
    Export {
        #[arg(long)]
        to: Option<PathBuf>,
    },
}

#[derive(Debug, Subcommand)]
enum LibraryCmd {
    /// List every recipe and manager, where it came from, and whether this
    /// machine can carry it out.
    Show,
    /// Fetch or update the declarations named by git URL.
    Fetch,
}

#[derive(Debug, Subcommand)]
enum ConfigCmd {
    /// Write a commented config.toml that changes nothing until edited.
    Init {
        /// Overwrite an existing config.toml.
        #[arg(long)]
        force: bool,
    },
    /// Print the settings in effect.
    Show,
}

/// Parse `argv` (program name first) and run the command. Returns the exit code.
pub fn run(argv: impl IntoIterator<Item = String>) -> Result<i32> {
    let cli = match Cli::try_parse_from(argv) {
        Ok(c) => c,
        Err(e) => {
            use clap::error::ErrorKind;
            return match e.kind() {
                ErrorKind::DisplayHelp | ErrorKind::DisplayVersion => {
                    print!("{e}");
                    Ok(0)
                }
                _ => {
                    eprint!("{e}");
                    Ok(2)
                }
            };
        }
    };
    let app = App::new(Store::resolve(cli.config_dir), cli.declare);
    let writes = match &cli.command {
        Command::Status { .. }
        | Command::Holes { .. }
        | Command::Stats
        | Command::Library {
            sub: None | Some(LibraryCmd::Show),
        }
        | Command::Config {
            sub: ConfigCmd::Show,
        }
        | Command::Restore { dry_run: true, .. }
        | Command::Clean { dry_run: true, .. } => false,
        // Without `--to`, an export rewrites the store's own catalog.
        Command::Export { to: Some(to) } if !app.store.holds(to) => false,
        _ => true,
    };
    if writes {
        app.hold_store()?;
    }
    match cli.command {
        Command::Scan {
            path,
            ignore,
            to,
            forget_missing,
            adopt,
        } => cmd_scan(
            &app,
            &path,
            &ScanOptions {
                extra_ignore: &ignore,
                forget_missing,
                adopt,
            },
            to,
        ),
        Command::Status {
            backed_up,
            needs_backup,
            not_needed,
            missing,
        } => cmd_status(
            &app,
            if backed_up || missing {
                Some(State::BackedUp)
            } else if needs_backup {
                Some(State::NeedsBackup)
            } else if not_needed {
                Some(State::NotNeeded)
            } else {
                None
            },
            missing,
        ),
        Command::Holes { limit } => cmd_holes(&app, limit),
        Command::Stats => cmd_stats(&app),
        Command::Mark {
            path,
            state,
            recipe,
            args,
            command,
            removable,
        } => cmd_mark(&app, &path, &state, recipe, &args, command, removable),
        Command::Unmark { path } => cmd_unmark(&app, &path),
        Command::Restore {
            paths,
            from,
            root,
            exclude,
            dry_run,
            yes,
            run_commands,
        } => cmd_restore(
            &app,
            from,
            root,
            &paths,
            &exclude,
            Consent {
                dry_run,
                yes,
                run_commands,
            },
        ),
        Command::Clean { dry_run, force } => cmd_clean(&app, dry_run, force),
        Command::Library { sub } => match sub.unwrap_or(LibraryCmd::Show) {
            LibraryCmd::Show => cmd_library_show(&app),
            LibraryCmd::Fetch => cmd_library_fetch(&app),
        },
        Command::Config { sub } => match sub {
            ConfigCmd::Init { force } => cmd_config_init(&app, force),
            ConfigCmd::Show => cmd_config_show(&app),
        },
        Command::Import { from, replace, yes } => cmd_import(&app, from, replace, yes),
        Command::Export { to } => cmd_export(&app, to),
    }
}

fn cmd_scan(app: &App, root: &Path, options: &ScanOptions, to: Option<PathBuf>) -> Result<i32> {
    let scanned = app.scan(root, options)?;
    let catalog = &scanned.catalog;
    app.save_catalog(catalog)?;
    if let Some(dest) = to {
        catalog::toml::write(catalog, &dest)?;
        println!("wrote catalog to {}", dest.display());
    }
    let count = |state: State, by: Option<DecidedBy>| {
        catalog
            .files()
            .iter()
            .filter(|e| e.state() == state && by.is_none_or(|b| e.decided_by == b))
            .count()
    };
    let removable = catalog
        .files()
        .iter()
        .filter(|e| e.decision.is_removable())
        .count();
    println!(
        "Scanned {} {}:",
        thousands(catalog.files().len()),
        plural(catalog.files().len(), "file", "files")
    );
    println!(
        "  {:>9} backed up    ({} guessed by chive, {} declared, {} marked by you)",
        thousands(count(State::BackedUp, None)),
        thousands(count(State::BackedUp, Some(DecidedBy::Chive))),
        thousands(count(State::BackedUp, Some(DecidedBy::Declaration))),
        thousands(count(State::BackedUp, Some(DecidedBy::Owner))),
    );
    println!(
        "  {:>9} need backup  (holes — `chive holes` says why)",
        thousands(count(State::NeedsBackup, None)),
    );
    println!(
        "  {:>9} not needed   ({} marked by you, {} by rule, {} provably dead)",
        thousands(count(State::NotNeeded, None)),
        thousands(count(State::NotNeeded, Some(DecidedBy::Owner))),
        thousands(count(State::NotNeeded, Some(DecidedBy::Rule))),
        thousands(count(State::NotNeeded, Some(DecidedBy::Chive))),
    );
    if removable > 0 {
        println!(
            "            {} of them `chive clean` may remove; the rest are left where they are",
            thousands(removable)
        );
    }
    if !scanned.missing.is_empty() {
        let n = scanned.missing.len();
        println!();
        println!(
            "{} backed-up {} not here any more. `chive restore` rebuilds {}, \
             `chive status --missing` lists {}, `chive scan --forget-missing` drops {}.",
            thousands(n),
            plural(n, "file is", "files are"),
            plural(n, "it", "them"),
            plural(n, "it", "them"),
            plural(n, "it", "them"),
        );
    }
    if !catalog.packages().is_empty() {
        let mut per_manager: BTreeMap<&str, usize> = BTreeMap::new();
        for p in catalog.packages() {
            *per_manager.entry(p.manager.as_str()).or_default() += 1;
        }
        let n = catalog.packages().len();
        println!();
        println!(
            "Recorded {} installed {} ({}). `chive restore` installs the ones a machine lacks.",
            thousands(n),
            plural(n, "package", "packages"),
            per_manager
                .iter()
                .map(|(m, n)| format!("{m} {}", thousands(*n)))
                .collect::<Vec<_>>()
                .join(", ")
        );
    }
    print_skipped(catalog, 10);
    if !scanned.ignored.is_empty() {
        let total: usize = scanned.ignored.values().map(Vec::len).sum();
        println!();
        println!(
            "Not looked inside, by name (`ignore` in config.toml): {}",
            thousands(total)
        );
        let mut names: Vec<_> = scanned.ignored.iter().collect();
        names.sort_by(|a, b| b.1.len().cmp(&a.1.len()).then_with(|| a.0.cmp(b.0)));
        for (name, places) in names {
            // A directory's places are met in readdir order, which differs
            // between machines; sort them so the line does not change with
            // the reader. The record a machine writes must hold on another.
            let mut shown: Vec<&str> = places.iter().map(String::as_str).collect();
            shown.sort_unstable();
            let shown: Vec<&str> = shown.into_iter().take(3).collect();
            println!(
                "  {name} x{}  {}{}",
                places.len(),
                shown.join(", "),
                if places.len() > shown.len() {
                    ", ..."
                } else {
                    ""
                }
            );
        }
    }
    Ok(0)
}

/// What the last scan met and could not put in a state. Said wherever the
/// owner counts holes: a number that leaves these out is not the number.
fn print_skipped(catalog: &Catalog, limit: usize) {
    let skipped = catalog.skipped();
    if skipped.is_empty() {
        return;
    }
    println!();
    println!(
        "Not accounted for ({}) — in no state, and missing from the archive:",
        thousands(skipped.len())
    );
    for s in skipped.iter().take(limit) {
        println!("  {}: {}", s.path, s.why);
    }
    if skipped.len() > limit {
        println!(
            "  ... and {} more (`chive holes` lists them all)",
            thousands(skipped.len() - limit)
        );
    }
}

fn plural<'a>(n: usize, one: &'a str, many: &'a str) -> &'a str {
    if n == 1 { one } else { many }
}

fn cmd_status(app: &App, filter: Option<State>, only_missing: bool) -> Result<i32> {
    let catalog = app.load_catalog()?;
    let governing = catalog.marks().governing();
    let owners_mark = |e: &FileEntry| {
        (e.decided_by == DecidedBy::Owner)
            .then(|| governing.of(&e.path))
            .flatten()
            .map(|mark| mark.seq)
    };
    let listed: Vec<(&FileEntry, Option<u64>)> = catalog
        .files()
        .iter()
        .filter(|e| filter.is_none_or(|f| e.state() == f) && !(only_missing && e.seen.present))
        .map(|e| (e, owners_mark(e)))
        .collect();
    // Rows that only read alike are not a group: nothing in the catalog says
    // they were decided together, so only one mark of the owner's joins rows.
    let one_group = |(a, mark_a): &(&FileEntry, Option<u64>),
                     (b, mark_b): &(&FileEntry, Option<u64>)| {
        mark_a.is_some() && mark_a == mark_b && SaidBeneath::of(a) == SaidBeneath::of(b)
    };
    for group in listed.chunk_by(one_group) {
        for (entry, _) in group {
            println!(
                "{:<13}{:<12}{:<9}{}",
                entry.state().as_str(),
                entry.decided_by.as_str(),
                entry.category.map_or("-", |c| c.as_str()),
                entry.path
            );
        }
        let lines = SaidBeneath::of(group[0].0).lines(group.len());
        // Without this a line under several rows reads as the last row's alone.
        if group.len() > 1 && !lines.is_empty() {
            println!("    the {} files above:", thousands(group.len()));
        }
        for line in lines {
            println!("    {line}");
        }
    }
    Ok(0)
}

/// What `status` says under a file's row. For a group it is said once, under
/// the last row, so a row it differs for cannot be in the group.
#[derive(PartialEq)]
struct SaidBeneath<'a> {
    recipe: Option<&'a RecipeCall>,
    dead_link_to: Option<&'a str>,
    removable: bool,
    present: bool,
}

impl<'a> SaidBeneath<'a> {
    fn of(entry: &'a FileEntry) -> Self {
        let (removable, dead_link_to) = match &entry.decision {
            Decision::NotNeeded {
                removable,
                dead_link_to,
            } => (*removable, dead_link_to.as_deref()),
            _ => (false, None),
        };
        SaidBeneath {
            recipe: entry.recipe(),
            dead_link_to,
            removable,
            present: entry.seen.present,
        }
    }

    fn lines(&self, files: usize) -> Vec<String> {
        let mut lines = Vec::new();
        if let Some(call) = self.recipe {
            lines.push(call.to_string());
        }
        if let Some(target) = self.dead_link_to {
            lines.push(format!(
                "{} to {target}, which is not there",
                plural(files, "a link", "links")
            ));
        }
        if self.removable {
            lines.push(format!(
                "`chive clean` may remove {}",
                plural(files, "it", "them")
            ));
        }
        if !self.present {
            lines.push("not on this machine".to_string());
        }
        lines
    }
}

fn cmd_holes(app: &App, limit: usize) -> Result<i32> {
    let catalog = app.load_catalog()?;
    let mut holes: Vec<_> = catalog
        .files()
        .iter()
        .filter(|e| e.state() == State::NeedsBackup)
        .collect();
    holes.sort_by(|a, b| {
        b.seen
            .size
            .cmp(&a.seen.size)
            .then_with(|| a.path.cmp(&b.path))
    });
    let total: i64 = holes.iter().map(|e| e.seen.size).sum();
    println!(
        "{} {} ({}) — {} backing up, and nothing knows how yet",
        thousands(holes.len()),
        if holes.len() == 1 { "hole" } else { "holes" },
        human_bytes(total),
        if holes.len() == 1 {
            "this needs"
        } else {
            "these need"
        }
    );
    if holes.is_empty() {
        print_skipped(&catalog, usize::MAX);
        return Ok(0);
    }

    let mut tally: BTreeMap<&str, BTreeMap<&str, usize>> = BTreeMap::new();
    for e in &holes {
        for (recipe, why) in e.declined().into_iter().flatten() {
            *tally
                .entry(recipe.as_str())
                .or_default()
                .entry(why.as_str())
                .or_default() += 1;
        }
    }
    if !tally.is_empty() {
        println!();
        println!("Recipes considered, and why each declined:");
        for (recipe, reasons) in &tally {
            let mut reasons: Vec<_> = reasons.iter().collect();
            reasons.sort_by(|a, b| b.1.cmp(a.1).then_with(|| a.0.cmp(b.0)));
            for (i, (why, files)) in reasons.into_iter().enumerate() {
                println!(
                    "  {:<16} {:>7}  {why}",
                    if i == 0 { recipe } else { "" },
                    thousands(*files)
                );
            }
        }
    }

    println!();
    for e in holes.iter().take(limit) {
        println!("  {:>9}  {}", human_bytes(e.seen.size), e.path);
        match (e.decided_by, e.declined()) {
            (DecidedBy::Owner, _) => println!("             you marked it needs-backup"),
            (DecidedBy::Rule, _) => {
                println!("             one of your rules decided before any recipe was asked")
            }
            (_, Some(declined)) => {
                for (recipe, why) in declined {
                    println!("             {recipe}: {why}");
                }
            }
            _ => {}
        }
    }
    if holes.len() > limit {
        println!(
            "  ... and {} more (`chive holes --limit N`)",
            thousands(holes.len() - limit)
        );
    }
    println!();
    println!("Close a hole by saying how to back the file up, or that it is not needed:");
    println!("  chive mark <path> backed-up --recipe <name> --arg <name>=<value>");
    println!("  chive mark <path> backed-up --command '<shell command writing {{dest}}>'");
    println!("  chive mark <path> not-needed");
    println!("A folder speaks for every file in it, whichever of these you say about it.");
    print_skipped(&catalog, usize::MAX);
    Ok(0)
}

fn cmd_stats(app: &App) -> Result<i32> {
    let c = app.load_catalog()?;
    let total = c.files().len();
    let count = |state: State| c.files().iter().filter(|e| e.state() == state).count();
    let pct = |n: usize| {
        if total == 0 {
            0.0
        } else {
            100.0 * n as f64 / total as f64
        }
    };
    let (holes, backed, not_needed) = (
        count(State::NeedsBackup),
        count(State::BackedUp),
        count(State::NotNeeded),
    );
    println!("Catalog: {} files", thousands(total));
    // The hole count leads: it is the one number here the owner can act on.
    println!(
        "  need backup (holes): {:>9} ({:>5.1}%)  <- nothing knows how to rebuild these",
        thousands(holes),
        pct(holes)
    );
    println!(
        "  backed up:           {:>9} ({:>5.1}%)",
        thousands(backed),
        pct(backed)
    );
    let mut by_recipe: BTreeMap<&str, usize> = BTreeMap::new();
    for call in c.files().iter().filter_map(|e| e.recipe()) {
        *by_recipe.entry(call.recipe.as_str()).or_default() += 1;
    }
    for (recipe, n) in by_recipe {
        println!("    {recipe:<19}{:>9}", thousands(n));
    }
    println!(
        "  not needed:          {:>9} ({:>5.1}%)",
        thousands(not_needed),
        pct(not_needed)
    );
    let removable = c
        .files()
        .iter()
        .filter(|e| e.decision.is_removable())
        .count();
    println!("    `chive clean` may remove {:>5}", thousands(removable));
    let missing = c
        .files()
        .iter()
        .filter(|e| e.recipe().is_some() && !e.seen.present)
        .count();
    if missing > 0 {
        println!(
            "  backed up but not here: {:>6}  <- `chive restore` rebuilds these",
            thousands(missing)
        );
    }
    if !c.packages().is_empty() {
        println!(
            "  installed packages:  {:>9}  <- recorded beside the files; `chive restore` installs them",
            thousands(c.packages().len())
        );
    }
    if !c.skipped().is_empty() {
        println!(
            "  not accounted for:   {:>9}  <- in no state; `chive holes` names them",
            thousands(c.skipped().len())
        );
    }
    Ok(0)
}

fn cmd_mark(
    app: &App,
    path: &str,
    state: &str,
    recipe: Option<String>,
    args: &[String],
    command: Option<String>,
    removable: bool,
) -> Result<i32> {
    let config = app.config()?;
    let library = app.library(&config)?;
    let catalog = app.load_catalog()?;
    let root = PathBuf::from(&catalog.root);
    let typed = path;
    let path = &catalog_path_of(typed, &root)?;
    let how = recipe.is_some() || command.is_some();
    if removable && state != "not-needed" {
        return Err(Error::Refused(format!(
            "--removable goes with `not-needed`; a `{state}` file is never deleted"
        )));
    }
    let mark = match state {
        "backed-up" => {
            let call = match (recipe, command) {
                (Some(recipe), None) => RecipeCall {
                    recipe,
                    args: parse_args(args)?,
                },
                (None, Some(command)) => RecipeCall::new("run-command", [("command", command)]),
                _ => {
                    return Err(Error::Refused(
                        "`backed-up` needs to know how: pass --recipe <name> (see `chive library`) \
                         or --command '<shell command>'"
                            .into(),
                    ));
                }
            };
            let Some(known) = library.recipe(&call.recipe) else {
                return Err(Error::Refused(format!(
                    "no recipe named `{}` in this machine's library; `chive library` lists them",
                    call.recipe
                )));
            };
            if let Some(why) = call_mismatch(known, &call) {
                return Err(Error::Refused(why));
            }
            Mark::backed_up(path, call)
        }
        "needs-backup" | "not-needed" | "guess-first" if how => {
            return Err(Error::Refused(format!(
                "only `backed-up` says how; `{state}` takes no --recipe or --command"
            )));
        }
        "needs-backup" => Mark::plain(path, MarkKind::NeedsBackup),
        "not-needed" if removable => Mark::removable(path),
        "not-needed" => Mark::plain(path, MarkKind::NotNeeded),
        "guess-first" => Mark::plain(path, MarkKind::GuessFirst),
        other => {
            return Err(Error::Refused(format!(
                "{other:?} is not a mark; use backed-up, needs-backup, not-needed or guess-first"
            )));
        }
    };
    let catalog = record(app, catalog, &library, mark)?;
    println!(
        "marked: {path} — {state}{}",
        if removable { ", removable" } else { "" }
    );
    describe(&catalog, &library, &config, path);
    Ok(0)
}

fn cmd_unmark(app: &App, path: &str) -> Result<i32> {
    let config = app.config()?;
    let library = app.library(&config)?;
    let catalog = app.load_catalog()?;
    let path = &catalog_path_of(path, Path::new(&catalog.root))?;
    let catalog = record(
        app,
        catalog,
        &library,
        Mark::plain(path, MarkKind::Unmarked),
    )?;
    println!("unmarked: {path}");
    describe(&catalog, &library, &config, path);
    Ok(0)
}

/// The catalog path an owner means by a path they typed. They name a file the
/// way they name it to any other command — absolute, or relative to where
/// they are standing — and never relative to a root they would have to
/// remember: a path read against the wrong directory marks the wrong file.
fn catalog_path_of(typed: &str, root: &Path) -> Result<String> {
    let typed_path = Path::new(typed);
    let abs = if typed_path.is_absolute() {
        typed_path.to_path_buf()
    } else {
        std::env::current_dir().map_err(Error::Io)?.join(typed_path)
    };
    let abs = catalog::normalize_lexical(&abs);
    // The directories on the way are resolved, as a scan resolves them; the
    // last name is not, because a link is cataloged as a link.
    let resolved = match (abs.parent(), abs.file_name()) {
        (Some(parent), Some(name)) => catalog::real_path(parent).join(name),
        _ => abs.clone(),
    };
    let outside = || {
        Error::Refused(format!(
            "{typed} is {}, which is not inside {} — the directory this catalog describes. \
             Name the file as it is on disk: absolute, or relative to where you are",
            resolved.display(),
            root.display()
        ))
    };
    let rel = resolved
        .strip_prefix(catalog::real_path(root))
        .map_err(|_| outside())?;
    let rel = rel.to_str().ok_or_else(|| {
        Error::Refused(format!("{typed} is not valid UTF-8, and a catalog is text"))
    })?;
    let rel = if cfg!(windows) {
        rel.replace('\\', "/")
    } else {
        rel.to_string()
    };
    if rel.is_empty() {
        return Err(Error::Refused(format!(
            "{typed} is the scanned directory itself; name a file or a folder inside it"
        )));
    }
    match catalog::escape_reason(&rel) {
        Some(why) => Err(Error::Refused(format!(
            "{typed} cannot be a catalog path: {why}"
        ))),
        None => Ok(rel),
    }
}

/// Record a mark, re-decide the path it governs, and save once.
fn record(app: &App, mut catalog: Catalog, library: &Library, mark: Mark) -> Result<Catalog> {
    let path = mark.path.clone();
    catalog.record(mark)?;
    let catalog = app.rederive(&catalog, library, &path)?;
    app.save_catalog(&catalog)?;
    Ok(catalog)
}

fn describe(catalog: &Catalog, library: &Library, config: &Config, path: &str) {
    let below = format!("{path}/");
    let inside: Vec<_> = catalog
        .files()
        .iter()
        .filter(|e| e.path.starts_with(&below))
        .collect();
    let is_dir =
        std::fs::symlink_metadata(Path::new(&catalog.root).join(path)).is_ok_and(|m| m.is_dir());
    let governing = catalog.marks().governing();
    let hidden_by = scan::hidden_by(
        path,
        match is_dir {
            true => scan::Is::Directory,
            false => scan::Is::NotADirectory,
        },
        |name| config.is_ignored(name),
        |named| scan::named(named, &governing, library),
    );
    if let Some(dir) = hidden_by {
        let name = dir.rsplit('/').next().unwrap_or(dir);
        let nobody = "neither a mark nor a `[[backup]]` row names";
        match dir == path {
            true => println!(
                "  a folder chive does not look inside: `{name}` is on the ignore list, and {nobody} it"
            ),
            false => println!(
                "  not in the catalog: {dir} is not looked inside (`{name}` is on the ignore list), and {nobody} this path"
            ),
        }
        if !inside.is_empty() {
            println!(
                "  {} file(s) in it are still in the catalog",
                thousands(inside.len())
            );
        }
        return;
    }
    if catalog.by_path(path).is_none() && (is_dir || !inside.is_empty()) {
        let mut states: BTreeMap<String, usize> = BTreeMap::new();
        for e in &inside {
            *states
                .entry(format!("{}, decided by {}", e.state(), e.decided_by))
                .or_default() += 1;
        }
        match inside.len() {
            0 => println!("  a folder with no files in it yet; what turns up in it is covered"),
            n => println!("  a folder; of the {} file(s) in it:", thousands(n)),
        }
        for (what, n) in states {
            println!("    {:>7} now {what}", thousands(n));
        }
        if let Some(call) = catalog.marks().latest(path).and_then(Mark::call) {
            println!("  {call}");
            println!(
                "  {}",
                if library.names_the_file(&call) {
                    "the recipe names {dest} or {path}, which are each file's own: it runs once for each file"
                } else {
                    "the recipe names neither {dest} nor {path}: it runs once for the whole folder"
                }
            );
        }
        return;
    }
    match catalog.by_path(path) {
        Some(e) => {
            println!("  now {}, decided by {}", e.state(), e.decided_by);
            if let Some(call) = e.recipe() {
                println!("  {call}");
            }
            if e.state() == State::NotNeeded {
                println!(
                    "  {}",
                    if e.decision.is_removable() {
                        "`chive clean` may remove it"
                    } else {
                        "left where it is: `chive clean` does not touch it (mark it with --removable for that)"
                    }
                );
            }
            if !e.seen.present {
                println!("  not on this machine — recorded for the one that restores");
            }
        }
        None => println!("  not on this machine and nothing speaks for it — no entry"),
    }
}

fn parse_args(args: &[String]) -> Result<BTreeMap<String, String>> {
    let mut out = BTreeMap::new();
    for arg in args {
        let Some((name, value)) = arg.split_once('=') else {
            return Err(Error::Refused(format!("--arg {arg:?} is not name=value")));
        };
        if out.insert(name.to_string(), value.to_string()).is_some() {
            return Err(Error::Refused(format!("--arg {name} is given twice")));
        }
    }
    Ok(out)
}

/// The root a restore runs against when the owner did not pass `--root`: the
/// archive's own root while it exists on this machine, and this machine's home
/// when it does not — which is every archive that came from another machine.
fn default_restore_root(catalog: &Catalog) -> PathBuf {
    let recorded = PathBuf::from(&catalog.root);
    if recorded.exists() {
        return recorded;
    }
    catalog::home_dir().unwrap_or(recorded)
}

/// What the owner has agreed to before the plan is shown.
struct Consent {
    dry_run: bool,
    yes: bool,
    run_commands: bool,
}

fn cmd_restore(
    app: &App,
    from: Option<PathBuf>,
    root: Option<PathBuf>,
    only: &[String],
    except: &[String],
    consent: Consent,
) -> Result<i32> {
    let catalog = match &from {
        Some(file) => catalog::toml::read(file)?,
        None => app.load_catalog()?,
    };
    let config = app.config()?;
    let root = match root {
        Some(named) => named,
        None => {
            let root = default_restore_root(&catalog);
            // An archive may have come from anywhere; where it sends writes on
            // this machine is the owner's call, the same one `import` asks.
            if let Some(note) =
                catalog::root_in_scope(&root.to_string_lossy(), config.root_scope())?
            {
                eprintln!("note: {note}");
            }
            root
        }
    };
    // One spelling of the root for everything the plan names: `{root}` and
    // `{dest}` must agree, and `{dest}` is resolved.
    let root = catalog::real_path(&root);
    let named = |typed: &[String]| -> Result<Vec<String>> {
        typed.iter().map(|t| catalog_path_of(t, &root)).collect()
    };
    let (only, except) = (named(only)?, named(except)?);
    let library = app.library(&config)?;
    let has_program = |p: &str| app.has_program(p);
    let machine = app.machine(&has_program);
    // Asked once: what this machine's own managers say is installed.
    let installed: std::collections::HashSet<(String, String)> =
        if catalog.packages().is_empty() || !only.is_empty() {
            Default::default()
        } else {
            crate::probe::package::inventory(&library, app.runner(), Os::current())?
                .packages
                .into_iter()
                .map(|p| (p.kind, p.name))
                .collect()
        };
    let make_plan = |run_shell_text: bool| {
        restore::plan(
            &catalog,
            &library,
            &machine,
            &restore::Terms {
                root: &root,
                overwrite: config.overwrite(),
                run_shell_text,
                installed: &installed,
            },
            &only,
            &except,
        )
    };

    // Shown in full, shell text included: the owner cannot agree to a
    // command they have not seen.
    let shown_plan = make_plan(true);
    let shell_text = shown_plan
        .to_run()
        .filter(|i| {
            matches!(
                i.fate,
                Fate::Run {
                    shell_text: true,
                    ..
                }
            )
        })
        .count();
    // The machine's own catalog holds what its owner typed. An archive named
    // on the command line is a file from somewhere, and says so itself.
    let needs_its_own_yes = from.is_some() && !consent.run_commands && shell_text > 0;
    let holes = catalog
        .files()
        .iter()
        .filter(|e| e.state() == State::NeedsBackup)
        .count();
    print_plan(
        &shown_plan,
        &catalog,
        config.overwrite(),
        only.is_empty().then_some(holes),
    );
    if needs_its_own_yes {
        println!();
        println!(
            "{} of these {} rebuilt by a shell command written in the archive itself (the \
             `sh -c` lines above). Saying yes to the plan does not run {}: that takes \
             --run-commands, or a yes of its own when asked.",
            thousands(shell_text),
            plural(shell_text, "files is", "files are"),
            plural(shell_text, "it", "them"),
        );
    }
    let without_shell_text = || make_plan(false);
    let exit_for = |plan: &Plan| if plan.refused().count() > 0 { 3 } else { 0 };

    if consent.dry_run {
        return Ok(if needs_its_own_yes {
            exit_for(&without_shell_text())
        } else {
            exit_for(&shown_plan)
        });
    }
    if shown_plan.to_run().count() == 0 {
        println!();
        println!("Nothing to run.");
        return Ok(exit_for(&shown_plan));
    }
    let mut run_shell_text = !needs_its_own_yes;
    if !consent.yes {
        match ask("Apply this plan? [y/N] ") {
            Answer::Yes => {}
            Answer::No => {
                println!("nothing was run");
                return Ok(0);
            }
            Answer::None => return Err(nobody_answered("nothing was run", "--yes")),
        }
        if needs_its_own_yes {
            run_shell_text = match ask(&format!(
                "Also run the {} shell {} this archive brings with it? [y/N] ",
                thousands(shell_text),
                plural(shell_text, "command", "commands")
            )) {
                Answer::Yes => true,
                Answer::No => false,
                Answer::None => {
                    eprintln!(
                        "nobody answered, so the shell text is not run. Pass --run-commands \
                         to run it without being asked"
                    );
                    false
                }
            };
        }
        // The answer may have taken a while. What runs must be what was shown.
        if make_plan(true) != shown_plan {
            return Err(Error::Refused(
                "the machine changed while the plan was on screen; nothing was run. \
                 Run `chive restore` again to see the plan as it is now"
                    .into(),
            ));
        }
    }
    let plan = if run_shell_text {
        shown_plan
    } else {
        without_shell_text()
    };
    let unfinished = exit_for(&plan);

    println!();
    let outcomes = restore::apply(&plan, app.runner(), &mut |argv| {
        println!("running: {}", shown(argv));
    });
    let mut failed = false;
    for (path, outcome) in &outcomes {
        match outcome {
            Outcome::Restored => println!("restored:     {path}"),
            Outcome::Installed => println!("installed:    {path}"),
            Outcome::RestoredDangling(target) => {
                println!("restored:     {path} — a link to {target}, which is not there")
            }
            Outcome::AlreadyHere => println!("already here: {path}"),
            Outcome::Refused(why) => println!("refused:      {path} — {why}"),
            Outcome::Failed(why) => {
                failed = true;
                println!("failed:       {path} — {why}");
            }
        }
    }
    Ok(if failed { 1 } else { unfinished })
}

fn nobody_answered(so: &str, flag: &str) -> Error {
    Error::Refused(format!(
        "nobody answered, so {so}. Pass {flag} to go ahead without being asked"
    ))
}

fn print_plan(plan: &Plan, catalog: &Catalog, overwrite: Overwrite, holes: Option<usize>) {
    println!(
        "Restore plan: into {}, from the archive of {} ({}, scanned {})",
        plan.root.display(),
        catalog.host,
        catalog.root,
        catalog.scanned_at
    );

    let running = plan.to_run().filter(|i| !i.package).count();
    let installing = plan.to_run().filter(|i| i.package).count();
    let fallback = plan.steps.iter().filter(|c| c.if_still_missing).count();
    println!();
    print!(
        "Will run {} command(s)",
        thousands(plan.steps.len() - fallback)
    );
    if fallback > 0 {
        print!(
            ", and up to {} more only for a file still missing by then,",
            thousands(fallback)
        );
    }
    if installing > 0 {
        print!(
            " to install {} {} and",
            thousands(installing),
            plural(installing, "package", "packages")
        );
    }
    println!(" to restore {} file(s):", thousands(running));
    // Listed in the order they run. A long run of fallback commands is one
    // line and a count: a clone is followed by a checkout per file.
    let mut i = 0;
    while i < plan.steps.len() {
        let command = &plan.steps[i];
        let run = plan.steps[i..]
            .iter()
            .take_while(|c| c.if_still_missing)
            .count();
        println!(
            "  {}. {}{}",
            i + 1,
            shown(&command.argv),
            if command.if_still_missing {
                "   (only if still missing)"
            } else {
                ""
            }
        );
        let users = plan.users_of(i);
        for item in users.iter().take(5) {
            println!("       {}", item.path);
        }
        if users.len() > 5 {
            println!("       ... and {} more", thousands(users.len() - 5));
        }
        if run > 3 {
            println!(
                "  {}-{}. {} more like it, each only if its file is still missing",
                i + 2,
                i + run,
                thousands(run - 1)
            );
            i += run;
        } else {
            i += 1;
        }
    }
    let asides = |moved: bool| -> Vec<(&restore::Item, &Path)> {
        plan.to_run()
            .filter_map(|i| match &i.fate {
                Fate::Run {
                    aside: Some(restore::Aside::Kept(b)),
                    ..
                } if moved => Some((i, b.as_path())),
                Fate::Run {
                    aside: Some(restore::Aside::Copied(b)),
                    ..
                } if !moved => Some((i, b.as_path())),
                _ => None,
            })
            .collect()
    };
    for (moved, title) in [
        (true, "In the way, moved aside first and kept:"),
        (false, "In the way, copied aside first:"),
    ] {
        let displaced = asides(moved);
        if !displaced.is_empty() {
            println!();
            println!("{title}");
            for (item, backup) in displaced {
                println!("  {} -> {}", item.dest.display(), backup.display());
            }
        }
    }
    let replaced = plan
        .to_run()
        .filter(|i| {
            matches!(
                i.fate,
                Fate::Run {
                    aside: Some(restore::Aside::Dropped(_)),
                    ..
                } | Fate::Run {
                    aside: None,
                    left_in_place: true,
                    ..
                }
            )
        })
        .count();
    if replaced > 0 {
        println!();
        println!(
            "{} file(s) in the way will be replaced with no copy kept (policy.restore.overwrite = \"overwrite\"). \
             If a recipe fails, what it would have replaced is put back.",
            thousands(replaced)
        );
    }

    let installed = plan.installed_already().count();
    if installed > 0 {
        println!();
        println!(
            "Installed already: {} {}, left as {}.",
            thousands(installed),
            plural(installed, "package", "packages"),
            plural(installed, "it is", "they are"),
        );
    }

    let here: Vec<_> = plan.already_here().collect();
    if !here.is_empty() {
        println!();
        println!(
            "Already here, left alone: {} (policy.restore.overwrite = \"{}\")",
            thousands(here.len()),
            match overwrite {
                Overwrite::Refuse => "refuse",
                Overwrite::Backup => "backup",
                Overwrite::Overwrite => "overwrite",
            }
        );
        for item in here.iter().take(10) {
            println!("  {}", item.path);
        }
        if here.len() > 10 {
            println!("  ... and {} more", thousands(here.len() - 10));
        }
    }

    let refused: Vec<_> = plan.refused().collect();
    if !refused.is_empty() {
        println!();
        println!(
            "Refused — cannot be done on this machine, so nothing will be run for these: {}",
            thousands(refused.len())
        );
        for (item, why) in refused {
            println!("  {}", item.path);
            println!("      {why}");
        }
    }

    if let Some(holes) = holes.filter(|h| *h > 0) {
        println!();
        println!(
            "Not in this plan: {} hole(s) the archive has no recipe for (`chive holes`).",
            thousands(holes)
        );
    }
}

fn cmd_clean(app: &App, dry_run: bool, force: bool) -> Result<i32> {
    let catalog = app.load_catalog()?;
    let root = PathBuf::from(&catalog.root);
    let plan = clean::plan(&catalog, &root);
    if !plan.outside.is_empty() {
        // Refuse rather than skip: a clean that drops the entries it may not
        // touch and removes the rest has still acted on an untrustworthy root.
        eprintln!(
            "refused {} path(s) that resolve outside the scan root:",
            plan.outside.len()
        );
        for rel in &plan.outside {
            eprintln!("  {rel}");
        }
        return Err(Error::Refused(format!(
            "{} path(s) resolve outside {}; nothing was removed",
            plan.outside.len(),
            root.display()
        )));
    }
    if !plan.no_longer_dead.is_empty() {
        println!(
            "Keeping {} file(s) chive called dead at the last scan and that no longer are (scan again):",
            plan.no_longer_dead.len()
        );
        for rel in &plan.no_longer_dead {
            println!("  {rel}");
        }
    }
    let list = |plan: &clean::CleanPlan| {
        println!("Would remove {} file(s):", plan.remove.len());
        for (rel, _) in &plan.remove {
            let dead = catalog.by_path(rel).and_then(|e| match &e.decision {
                Decision::NotNeeded { dead_link_to, .. } => dead_link_to.as_deref(),
                _ => None,
            });
            match dead {
                Some(target) => println!("  {rel}  (a link to {target}, which is not there)"),
                None => println!("  {rel}"),
            }
        }
    };
    if dry_run {
        list(&plan);
        return Ok(0);
    }
    if plan.remove.is_empty() {
        println!("nothing to remove");
        return Ok(0);
    }
    let config = app.config()?;
    let library = app.library(&config)?;
    if !force {
        list(&plan);
        match ask(&format!("Remove {} file(s)? [y/N] ", plan.remove.len())) {
            Answer::Yes => {}
            Answer::No => {
                println!("nothing removed");
                return Ok(0);
            }
            Answer::None => return Err(nobody_answered("nothing was removed", "--force")),
        }
    }
    let cleaned = app.clean(&catalog, &library, &plan)?;
    app.save_catalog(&cleaned.catalog)?;
    println!("removed {} file(s)", cleaned.gone.len());
    for (rel, why) in &cleaned.failed {
        println!("failed:  {rel} — {why}");
    }
    Ok(if cleaned.failed.is_empty() { 0 } else { 1 })
}

fn cmd_library_show(app: &App) -> Result<i32> {
    let config = app.config()?;
    let library = app.library(&config)?;
    let has_program = |p: &str| app.has_program(p);
    let os = Os::current();

    println!("Recipes, in the order a scan asks them:");
    for recipe in library.recipes() {
        println!();
        println!("  {}  ({})", recipe.name, recipe.origin);
        if !recipe.about.is_empty() {
            println!("      {}", recipe.about);
        }
        let mut takes: Vec<String> = recipe.args.clone();
        takes.extend(recipe.optional.iter().map(|a| format!("[{a}]")));
        if !takes.is_empty() {
            println!("      arguments: {}", takes.join(", "));
        }
        println!(
            "      {}",
            match (recipe.guess, recipe.owner_only) {
                (Some(_), _) => "a scan proposes it by itself",
                (None, true) => "never guessed, and only yours to call",
                (None, false) => "never guessed: call it with a mark or a declaration",
            }
        );
        let (mut able, mut unable) = (Vec::new(), Vec::new());
        for v in library.variants_of(recipe) {
            if !os_matches(&v.os, os) {
                continue;
            }
            let missing: Vec<&str> = v
                .needs
                .iter()
                .map(String::as_str)
                .filter(|p| !has_program(p))
                .collect();
            if missing.is_empty() {
                able.push(v.label.clone());
            } else {
                unable.push(format!("{} (no {})", v.label, missing.join(", ")));
            }
        }
        match (able.is_empty(), unable.is_empty()) {
            (true, true) => println!("      here: no variant for {}", os.as_str()),
            (false, _) => println!("      here: can run via {}", able.join(", ")),
            (true, false) => println!("      here: cannot run"),
        }
        if !unable.is_empty() {
            println!("      not available here: {}", unable.join("; "));
        }
    }

    println!();
    println!("Package managers:");
    for m in library.managers() {
        println!(
            "  {:<10} kind {:<8} {:<26} ({})",
            m.name,
            m.kind(),
            if !os_matches(&m.os, os) {
                "not for this system"
            } else if m.needs().iter().all(|p| has_program(p)) {
                "installed"
            } else {
                "not installed"
            },
            m.origin
        );
    }

    println!();
    println!(
        "Declared [[backup]] rows: {}",
        thousands(library.bindings().len())
    );
    if library.sources().is_empty() {
        println!("Loaded: the built-in library only.");
    } else {
        println!("Loaded over the built-in library, in order:");
        for source in library.sources() {
            println!("  {source}");
        }
    }
    Ok(0)
}

fn cmd_library_fetch(app: &App) -> Result<i32> {
    let config = app.config()?;
    let done = library::source::fetch(&app.store, &app.declarations(&config), app.runner())?;
    if done.is_empty() {
        println!("no declaration is named by git URL; nothing to fetch");
    }
    for line in done {
        println!("{line}");
    }
    app.library(&config)?;
    Ok(0)
}

fn cmd_config_init(app: &App, force: bool) -> Result<i32> {
    let path = app.store.config_file();
    if path.exists() && !force {
        return Err(Error::Refused(format!(
            "{} already exists; chive will not overwrite your settings (pass --force)",
            path.display()
        )));
    }
    app.store.ensure().map_err(Error::Io)?;
    std::fs::write(&path, crate::config::CONFIG_TEMPLATE).map_err(Error::Io)?;
    println!("wrote {}", path.display());
    println!("every key is optional and commented out — uncomment one to change it");
    println!("`chive config show` prints what chive is using");
    Ok(0)
}

fn cmd_config_show(app: &App) -> Result<i32> {
    let path = app.store.config_file();
    let config: Config = app.config()?;
    println!("{}", path.display());
    println!(
        "  {}",
        if path.exists() {
            "read from the file above"
        } else {
            "not written yet — every setting is at its default (`chive config init`)"
        }
    );
    println!();
    println!("policy.restore.overwrite = {:?}", config.overwrite());
    println!("   refuse    leave a file that is already there alone");
    println!("   backup    move it to <dest>.chive-backup, then rebuild the file");
    println!("   overwrite replace it without asking");
    println!();
    println!("policy.catalog.root_scope = {:?}", config.root_scope());
    println!("   home-only refuse a catalog root outside your home");
    println!("   warn      accept it and name it (default)");
    println!("   any       accept anything, silently");
    println!();
    println!("ignore: {} directories", config.ignore.len());
    let declarations = app.declarations(&config);
    if declarations.is_empty() {
        println!("declarations: none — the built-in recipe library only (`chive library`)");
    } else {
        println!("declarations, in the order they are applied:");
        for d in &declarations {
            println!("  - {d}");
        }
    }
    if config.rules.is_empty() {
        println!("rules:  none — every unexplained file is a hole (`chive holes`)");
    } else {
        println!("rules:  {} configured", config.rules.len());
        for (i, r) in config.rules.iter().enumerate() {
            if r.name.is_empty() {
                println!("  - rule {i}");
            } else {
                println!("  - {}", r.name);
            }
        }
    }
    Ok(0)
}

fn cmd_import(app: &App, from: Option<PathBuf>, replace: bool, yes: bool) -> Result<i32> {
    let store_file = app.store.default_catalog_file();
    let path = from.unwrap_or_else(|| store_file.clone());
    let catalog = catalog::toml::read(&path)?;
    let config = app.config()?;
    if let Some(note) = catalog::root_in_scope(&catalog.root, config.root_scope())? {
        eprintln!("note: {note}");
    }
    let same_file = match (path.canonicalize(), store_file.canonicalize()) {
        (Ok(a), Ok(b)) => a == b,
        _ => false,
    };
    if same_file {
        println!(
            "{} is this machine's catalog already, and it reads cleanly",
            path.display()
        );
        return Ok(0);
    }
    // The catalog here holds what its owner said, and nothing else does.
    // Putting another in its place is the same loss a scan refuses to cause.
    if store_file.exists() && !replace {
        let what = match app.load_catalog() {
            Ok(mine) => format!(
                "{} file(s) and {} mark(s) of yours, for {}",
                thousands(mine.files().len()),
                thousands(mine.marks().len()),
                mine.root
            ),
            Err(e) => format!("a catalog that cannot be read ({e})"),
        };
        return Err(Error::Refused(format!(
            "this machine already has a catalog: {what}. Importing would replace it, marks \
             and all. Keep a copy if you want one (`chive export --to <file>`), then import \
             with --replace"
        )));
    }
    let library = app.library(&config)?;
    // One command may be the recipe of every file in a folder: it is shown
    // once, however many files carry it.
    let mut shell_text: Vec<(&str, Vec<&str>)> = Vec::new();
    let mut shown: BTreeMap<&str, usize> = BTreeMap::new();
    for e in catalog.files() {
        let text = e.recipe().and_then(|call| {
            let recipe = library.recipe(&call.recipe)?;
            recipe.shell_args.iter().find_map(|a| call.args.get(a))
        });
        let Some(text) = text else { continue };
        let at = *shown.entry(text.as_str()).or_insert_with(|| {
            shell_text.push((text.as_str(), Vec::new()));
            shell_text.len() - 1
        });
        shell_text[at].1.push(e.path.as_str());
    }
    if !shell_text.is_empty() {
        println!(
            "This catalog carries {} shell {} of its own. Once it is imported they are this \
             machine's, and `chive restore` runs them like any you wrote:",
            thousands(shell_text.len()),
            plural(shell_text.len(), "command", "commands")
        );
        for (text, paths) in &shell_text {
            match paths.len() - 1 {
                0 => println!("  {}", paths[0]),
                more => println!("  {} and {} more", paths[0], thousands(more)),
            }
            println!("      {text}");
        }
        if !yes {
            match ask("Import it? [y/N] ") {
                Answer::Yes => {}
                Answer::No => {
                    println!("nothing was imported");
                    return Ok(0);
                }
                Answer::None => return Err(nobody_answered("nothing was imported", "--yes")),
            }
        }
    }
    app.save_catalog(&catalog)?;
    println!(
        "imported {} file(s) and {} mark(s) from {}",
        thousands(catalog.files().len()),
        thousands(catalog.marks().len()),
        path.display()
    );
    Ok(0)
}

fn cmd_export(app: &App, to: Option<PathBuf>) -> Result<i32> {
    let catalog = app.load_catalog()?;
    let path = to.unwrap_or_else(|| app.store.default_catalog_file());
    catalog::toml::write(&catalog, &path)?;
    println!(
        "exported {} file(s) to {}",
        thousands(catalog.files().len()),
        path.display()
    );
    Ok(0)
}

#[derive(Debug, Clone, Copy, PartialEq, Eq)]
enum Answer {
    Yes,
    No,
    /// Standard input ended without a word: nobody is there. Not the same as
    /// a no, which is a decision.
    None,
}

fn ask(prompt: &str) -> Answer {
    use std::io::Write;
    eprint!("{prompt}");
    let _ = std::io::stderr().flush();
    let mut line = String::new();
    match std::io::stdin().read_line(&mut line) {
        Ok(0) | Err(_) => Answer::None,
        Ok(_) => match line.trim().to_ascii_lowercase().as_str() {
            "y" | "yes" => Answer::Yes,
            _ => Answer::No,
        },
    }
}

/// A command as a person would type it. For reading only: what runs is the
/// argv list, never this string.
fn shown(argv: &[String]) -> String {
    argv.iter()
        .map(|word| {
            let plain = !word.is_empty()
                && word
                    .chars()
                    .all(|c| c.is_ascii_alphanumeric() || "-_./=:@%+,".contains(c));
            if plain {
                word.clone()
            } else {
                format!("'{}'", word.replace('\'', "'\\''"))
            }
        })
        .collect::<Vec<_>>()
        .join(" ")
}

fn human_bytes(n: i64) -> String {
    const UNITS: [&str; 5] = ["B", "KB", "MB", "GB", "TB"];
    let mut v = n as f64;
    let mut u = 0;
    while v >= 1024.0 && u < UNITS.len() - 1 {
        v /= 1024.0;
        u += 1;
    }
    if u == 0 {
        format!("{n} B")
    } else {
        format!("{v:.1} {}", UNITS[u])
    }
}

fn thousands(n: usize) -> String {
    let digits = n.to_string();
    let mut out = String::new();
    for (i, c) in digits.chars().enumerate() {
        if i > 0 && (digits.len() - i).is_multiple_of(3) {
            out.push(',');
        }
        out.push(c);
    }
    out
}

#[cfg(test)]
mod cli_unit_tests {
    use super::*;

    #[test]
    fn a_command_is_shown_so_that_pasting_it_would_run_the_same_argv() {
        let argv: Vec<String> = ["sh", "-c", "cp a 'b c'", "", "plain/path.txt"]
            .iter()
            .map(|s| s.to_string())
            .collect();
        assert_eq!(
            shown(&argv),
            r#"sh -c 'cp a '\''b c'\''' '' plain/path.txt"#
        );
    }

    #[test]
    fn sizes_and_counts_read_at_a_glance() {
        assert_eq!(human_bytes(512), "512 B");
        assert_eq!(human_bytes(2 * 1024 * 1024), "2.0 MB");
        assert_eq!(thousands(1_234_567), "1,234,567");
        assert_eq!(thousands(999), "999");
    }

    #[test]
    fn recipe_arguments_are_name_equals_value_and_given_once() {
        let ok = parse_args(&["package=jq".into(), "note=a=b".into()]).unwrap();
        assert_eq!(ok["package"], "jq");
        assert_eq!(ok["note"], "a=b");
        assert!(parse_args(&["novalue".into()]).is_err());
        assert!(parse_args(&["a=1".into(), "a=2".into()]).is_err());
    }
}
