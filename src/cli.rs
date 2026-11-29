//! The command line: parsing, and a thin dispatch to the operations.

use std::collections::BTreeMap;
use std::path::{Path, PathBuf};

use clap::{Parser, Subcommand};

use crate::app::App;
use crate::catalog::{self, Catalog};
use crate::clean;
use crate::config::{Config, Overwrite};
use crate::error::{Error, Result};
use crate::library::{self, Library, Os, call_mismatch, os_matches};
use crate::mark::{Mark, MarkKind};
use crate::model::{DecidedBy, RecipeCall, State};
use crate::restore::{self, Fate, InTheWay, Outcome, Plan};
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
        /// The directory to scan (usually `~/`).
        path: PathBuf,
        /// Extra directory names to skip, beyond the config ignore list.
        #[arg(long)]
        ignore: Vec<String>,
        /// Also write the catalog here, so the archive is current after a scan.
        #[arg(long)]
        to: Option<PathBuf>,
    },
    /// List files and their backup state.
    Status {
        /// Only files something knows how to rebuild.
        #[arg(long, conflicts_with_all = ["needs_backup", "not_needed"])]
        backed_up: bool,
        /// Only holes: files that need backing up and nothing knows how.
        #[arg(long, conflicts_with_all = ["backed_up", "not_needed"])]
        needs_backup: bool,
        /// Only files the owner said not to bother with.
        #[arg(long, conflicts_with_all = ["backed_up", "needs_backup"])]
        not_needed: bool,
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
        /// The file, relative to the scanned directory. It need not exist here.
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
        #[arg(long)]
        command: Option<String>,
    },
    /// Take your mark back; chive works the file out again.
    Unmark {
        /// The file, relative to the scanned directory.
        path: String,
    },
    /// Make this machine match the archive: show the plan, then apply it.
    Restore {
        /// Restore only these files (default: everything that is backed up).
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
    },
    /// Delete the files marked not-needed.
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
    match cli.command {
        Command::Scan { path, ignore, to } => cmd_scan(&app, &path, &ignore, to),
        Command::Status {
            backed_up,
            needs_backup,
            not_needed,
        } => cmd_status(
            &app,
            if backed_up {
                Some(State::BackedUp)
            } else if needs_backup {
                Some(State::NeedsBackup)
            } else if not_needed {
                Some(State::NotNeeded)
            } else {
                None
            },
        ),
        Command::Holes { limit } => cmd_holes(&app, limit),
        Command::Stats => cmd_stats(&app),
        Command::Mark {
            path,
            state,
            recipe,
            args,
            command,
        } => cmd_mark(&app, &path, &state, recipe, &args, command),
        Command::Unmark { path } => cmd_unmark(&app, &path),
        Command::Restore {
            paths,
            from,
            root,
            exclude,
            dry_run,
            yes,
        } => cmd_restore(&app, from, root, &paths, &exclude, dry_run, yes),
        Command::Clean { dry_run, force } => cmd_clean(&app, dry_run, force),
        Command::Library { sub } => match sub.unwrap_or(LibraryCmd::Show) {
            LibraryCmd::Show => cmd_library_show(&app),
            LibraryCmd::Fetch => cmd_library_fetch(&app),
        },
        Command::Config { sub } => match sub {
            ConfigCmd::Init { force } => cmd_config_init(&app, force),
            ConfigCmd::Show => cmd_config_show(&app),
        },
        Command::Import { from } => cmd_import(&app, from),
        Command::Export { to } => cmd_export(&app, to),
    }
}

fn cmd_scan(app: &App, root: &Path, ignore: &[String], to: Option<PathBuf>) -> Result<i32> {
    let report = app.scan(root, ignore)?;
    let catalog = report.catalog;
    app.save_catalog(&catalog)?;
    if let Some(dest) = to {
        catalog::toml::write(&catalog, &dest)?;
        println!("wrote catalog to {}", dest.display());
    }
    let count = |state: State, by: Option<DecidedBy>| {
        catalog
            .files()
            .iter()
            .filter(|e| e.state() == state && by.is_none_or(|b| e.decided_by == b))
            .count()
    };
    println!("Scanned {} files:", thousands(catalog.files().len()));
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
    if !report.unrecorded.is_empty() {
        const SHOWN: usize = 20;
        eprintln!(
            "not recorded: {} path(s) this scan could not put in the catalog",
            thousands(report.unrecorded.len())
        );
        for u in report.unrecorded.iter().take(SHOWN) {
            eprintln!("  {} — {}", u.path, u.why);
        }
        if report.unrecorded.len() > SHOWN {
            eprintln!(
                "  ... and {} more",
                thousands(report.unrecorded.len() - SHOWN)
            );
        }
    }
    Ok(0)
}

fn cmd_status(app: &App, filter: Option<State>) -> Result<i32> {
    let catalog = app.load_catalog()?;
    for entry in catalog.files() {
        if filter.is_some_and(|f| entry.state() != f) {
            continue;
        }
        println!(
            "{:<13}{:<12}{:<9}{}",
            entry.state().as_str(),
            entry.decided_by.as_str(),
            entry.category.map_or("-", |c| c.as_str()),
            entry.path
        );
        if let Some(call) = entry.recipe() {
            println!("    {call}");
        }
        if !entry.seen.present {
            println!("    not on this machine");
        }
    }
    Ok(0)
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
    Ok(0)
}

fn cmd_mark(
    app: &App,
    path: &str,
    state: &str,
    recipe: Option<String>,
    args: &[String],
    command: Option<String>,
) -> Result<i32> {
    let config = app.config()?;
    let library = app.library(&config)?;
    let how = recipe.is_some() || command.is_some();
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
        "not-needed" => Mark::plain(path, MarkKind::NotNeeded),
        "guess-first" => Mark::plain(path, MarkKind::GuessFirst),
        other => {
            return Err(Error::Refused(format!(
                "{other:?} is not a mark; use backed-up, needs-backup, not-needed or guess-first"
            )));
        }
    };
    let catalog = record(app, &library, mark)?;
    println!("marked: {path} — {state}");
    describe(&catalog, path);
    Ok(0)
}

fn cmd_unmark(app: &App, path: &str) -> Result<i32> {
    let config = app.config()?;
    let library = app.library(&config)?;
    let catalog = record(app, &library, Mark::plain(path, MarkKind::Unmarked))?;
    println!("unmarked: {path}");
    describe(&catalog, path);
    Ok(0)
}

/// Record a mark, re-decide the path it governs, and save once.
fn record(app: &App, library: &Library, mark: Mark) -> Result<Catalog> {
    let path = mark.path.clone();
    let mut catalog = app.load_catalog()?;
    catalog::validate_path(&path)?;
    if let Some(why) = app.never_cataloged(&catalog, &path)? {
        return Err(Error::Refused(format!(
            "{path} is {why}; chive never catalogs it, so a mark there would change \
             nothing and none was recorded"
        )));
    }
    catalog.record(mark)?;
    let catalog = app.rederive(&catalog, library, &[&path])?;
    app.save_catalog(&catalog)?;
    Ok(catalog)
}

fn describe(catalog: &Catalog, path: &str) {
    match catalog.by_path(path) {
        Some(e) => {
            println!("  now {}, decided by {}", e.state(), e.decided_by);
            if let Some(call) = e.recipe() {
                println!("  {call}");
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

fn cmd_restore(
    app: &App,
    from: Option<PathBuf>,
    root: Option<PathBuf>,
    only: &[String],
    except: &[String],
    dry_run: bool,
    yes: bool,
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
    let library = app.library(&config)?;
    let has_program = |p: &str| app.has_program(p);
    let machine = app.machine(&has_program);
    let make_plan = || {
        restore::plan(
            &catalog,
            &library,
            &machine,
            &root,
            config.overwrite(),
            only,
            except,
        )
    };

    let plan = make_plan();
    let holes = catalog
        .files()
        .iter()
        .filter(|e| e.state() == State::NeedsBackup)
        .count();
    print_plan(
        &plan,
        &catalog,
        config.overwrite(),
        only.is_empty().then_some(holes),
    );
    let refused = plan.refused().count() > 0;
    let unfinished = if refused { 3 } else { 0 };

    if dry_run {
        return Ok(unfinished);
    }
    if plan.to_run().count() == 0 {
        println!();
        println!("Nothing to run.");
        return Ok(unfinished);
    }
    if !yes {
        if !confirm("Apply this plan? [y/N] ") {
            println!("nothing was run");
            return Ok(0);
        }
        // The answer may have taken a while. What runs must be what was shown.
        if make_plan() != plan {
            return Err(Error::Refused(
                "the machine changed while the plan was on screen; nothing was run. \
                 Run `chive restore` again to see the plan as it is now"
                    .into(),
            ));
        }
    }

    println!();
    let outcomes = restore::apply(&plan, app.runner(), &mut |argv| {
        println!("running: {}", shown(argv));
    });
    let mut failed = false;
    for (path, outcome) in &outcomes {
        match outcome {
            Outcome::Restored => println!("restored:     {path}"),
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

fn print_plan(plan: &Plan, catalog: &Catalog, overwrite: Overwrite, holes: Option<usize>) {
    println!(
        "Restore plan: into {}, from the archive of {} ({}, scanned {})",
        plan.root.display(),
        catalog.host,
        catalog.root,
        catalog.scanned_at
    );

    let running = plan.to_run().count();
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
    let in_the_way = |wanted: fn(&InTheWay) -> bool| {
        plan.to_run().filter_map(move |item| match &item.fate {
            Fate::Run { in_the_way, .. } if wanted(in_the_way) => Some((item, in_the_way)),
            _ => None,
        })
    };
    let kept: Vec<_> = in_the_way(|w| matches!(w, InTheWay::KeptAt(_))).collect();
    if !kept.is_empty() {
        println!();
        println!("Files in the way, copied aside first:");
        for (item, way) in kept {
            if let InTheWay::KeptAt(backup) = way {
                println!("  {} -> {}", item.dest.display(), backup.display());
            }
        }
    }
    let replaced =
        in_the_way(|w| matches!(w, InTheWay::AsideAt(_) | InTheWay::LeftForTheCommand)).count();
    if replaced > 0 {
        println!();
        println!(
            "{} file(s) in the way will be replaced with no copy kept (policy.restore.overwrite = \"overwrite\").",
            thousands(replaced)
        );
    }

    let here: Vec<_> = plan.already_here().collect();
    if !here.is_empty() {
        println!();
        println!(
            "Already here, left alone: {} (policy.restore.overwrite = \"{}\")",
            thousands(here.len()),
            overwrite.as_str()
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
    if dry_run {
        println!("Would remove {} file(s):", plan.remove.len());
        for (rel, _) in &plan.remove {
            println!("  {rel}");
        }
        return Ok(0);
    }
    if plan.remove.is_empty() {
        println!("nothing to remove");
        return Ok(0);
    }
    if !force {
        println!("Would remove {} file(s):", plan.remove.len());
        for (rel, _) in &plan.remove {
            println!("  {rel}");
        }
        if !confirm(&format!("Remove {} file(s)? [y/N] ", plan.remove.len())) {
            println!("nothing removed");
            return Ok(0);
        }
    }
    // Read before anything is removed: a library that cannot be loaded must
    // stop the command while the catalog still matches the disk.
    let library = app.library(&app.config()?)?;
    let (gone, failed) = clean::execute(&plan);
    let gone_paths: Vec<&str> = gone.iter().map(String::as_str).collect();
    app.save_catalog(&app.rederive(&catalog, &library, &gone_paths)?)?;
    println!("removed {} file(s)", gone.len());
    for (rel, why) in &failed {
        println!("failed:  {rel} — {why}");
    }
    Ok(if failed.is_empty() { 0 } else { 1 })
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
    println!(
        "policy.restore.overwrite = \"{}\"",
        config.overwrite().as_str()
    );
    println!("   refuse    leave a file that is already there alone");
    println!("   backup    copy it to <dest>.chive-backup, then replace it");
    println!("   overwrite replace it without asking");
    println!();
    println!(
        "policy.catalog.root_scope = \"{}\"",
        config.root_scope().as_str()
    );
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

fn cmd_import(app: &App, from: Option<PathBuf>) -> Result<i32> {
    let path = from.unwrap_or_else(|| app.store.default_catalog_file());
    let catalog = catalog::toml::read(&path)?;
    app.catalog_about_to_be_replaced("An import")?;
    let config = app.config()?;
    if let Some(note) = catalog::root_in_scope(&catalog.root, config.root_scope())? {
        eprintln!("note: {note}");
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

fn confirm(prompt: &str) -> bool {
    use std::io::Write;
    eprint!("{prompt}");
    let _ = std::io::stderr().flush();
    let mut line = String::new();
    let read = std::io::stdin()
        .read_line(&mut line)
        .map(|_| line.trim().to_ascii_lowercase());
    matches!(read, Ok(ref s) if s == "y" || s == "yes")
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
