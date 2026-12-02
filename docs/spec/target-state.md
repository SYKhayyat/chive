# Target State — chive

This document is canonical. If code disagrees with this document, the code is wrong.

**What a block shows, chive does** (D45). Every fenced block here is an example
of the rules written around it, and each is held to the real binary by
`tests/every_block_the_spec_shows_is_held_to_the_binary_tests.rs`, on a machine
that test builds: a block with no word after the fence is what a command
prints, to the byte; a `bash` block is a command line chive accepts; a `toml`
block is a file chive reads or writes; the `text` block is the store. The
plan and the run under "Restore" are a record: what chive printed on a second
machine, a Mac with no `brew` and nothing at `/mnt/nas`, kept in
`tests/recorded/`. They are held to that record to the byte, and chive is
held to it in every word that is not that machine's own. A block
no test holds fails the suite. So what chive prints is changed here, in the
same change as the code, and not in the code alone.

## What chive is

chive is the `home.nix` you never wrote: an imperative NixOS configuration, read
back off a machine that already exists.

It scans a machine and records, for every file, how that file would be rebuilt.
The record is the catalog. When you move to a new machine or lose files by
accident, chive rebuilds what is missing from it.

chive does not recover bytes. It re-derives: a package is installed, a
repository is cloned, a symlink is made again. A file that is already there is
left alone unless the owner's policy says otherwise.

**The archive is the product.** Deleting is a side benefit: it happens where the
owner has already said a file is not needed, and it is not a reason for a state
to exist (D18).

## The three states

Every file on the machine ends up in exactly one of three states.

| State | Meaning | `clean` |
|-------|---------|---------|
| `backed-up` | Something knows how to rebuild it: the catalog holds a recipe call. | never |
| `needs-backup` | It needs backing up, and nothing knows how yet. A **hole** — and the count of these is the number that matters most. | never |
| `not-needed` | The owner said don't bother backing it up. It is left where it is. | only where it is also *removable* |

`needs-backup` is the resting state for anything chive cannot explain, and the
assumption is that the file matters: a package manager that was not installed to
ask, a repository git could not list, a file nothing recognises are all
statements about *chive*, not about the file. A hole is never cleanable, so a
file cannot be deleted by chive failing to understand it (D19).

The owner's mark is what moves a file between the three, and the owner can say,
for any file, exactly how to back it up (D30).

**`backed-up` is a promise about another machine** (D32): run the recipe on a
machine that has nothing, and this file is back as it is here. Evidence that
falls short of that — a repository nobody pushed, an edit nobody committed, a
package's file the owner changed — leaves a hole, and the hole says what is
missing.

**`not-needed` is not "delete it"** (D33). Whether `clean` may delete a file is
a second thing to say, *removable*, and only a `not-needed` file can be.
A virtual environment is not needed and must not be deleted; an old installer
is not needed and may be. The owner says which.

### Who may put a file in a state

| Decided by | May produce | Recorded as `decided_by` |
|------------|-------------|--------------------------|
| The owner's mark (`mark`, `unmark`, or a hand-edited catalog) | all three | `owner` |
| One of the owner's `[[rules]]` | `needs-backup`, `not-needed` (removable or not) | `rule` |
| A `[[backup]]` row in a declaration the owner loaded | `backed-up` | `declaration` |
| chive's own guess: a recipe from the library proposed it | `backed-up` | `chive` |
| chive: the file is provably dead | `not-needed`, removable | `chive` |
| chive: nothing explains it | `needs-backup` | `chive` |

**Who decided is also how long it holds** (D22, D51). The owner's word — a
mark, a rule, a declaration — holds until the owner takes it back. What chive
decided by itself is decided again from the evidence at every scan, and no
setting makes it stand.

**Provably dead** is the only way chive puts a file in `not-needed` by itself,
and it is narrow on purpose. chive may do so only when it can *prove* the file
already cannot do its job, never when it merely looks like junk:

- a symlink whose target does not resolve. This is not a corner case — a
  `/nix/store`-backed home directory is full of them once a generation is
  collected.

That is the whole list. Removed-package residue and "a directory the owner
declared" were considered and left out (D21): both are available to the owner as
a rule, where the owner is the one making the claim. Name-based heuristics —
`*.tmp`, a trailing `~` — do **not** qualify; guessing from a filename is the
inference D19 removed.

The proof is of the moment. `clean` proves it again before removing anything
chive itself called dead: a link that has been repaired, or replaced by a real
file, since the last scan is kept and named.

A link to a volume that is not mounted looks exactly like a link to nothing.
So the entry keeps where the link pointed (`dead_link_to`), and `clean` shows
it before asking: the target is the one thing the owner would need to make the
link again.

### How a state is assigned during a scan

For one path, the first of these that applies decides:

1. The path is behind a directory that is not looked inside ("Ignore list")
   — it is not cataloged at all.
2. The owner's mark pins a state (D20): the newest mark on the path itself, or
   failing that on the nearest folder above it (D35). `backed-up` carries the
   recipe the owner gave, to the file or to the folder (D43); `needs-backup`
   and `not-needed` carry nothing, and `not-needed` may be removable. A
   `guess-first` mark pins nothing and falls through; an `unmarked` one hands
   the path back to the folder above.
3. One of the owner's rules has an opinion — the rule's state.
4. A recipe backs the file up:
   - a `[[backup]]` row in a loaded declaration names the path, or failing
     that the nearest folder above it (D43) — that recipe, decided by the
     declaration; otherwise
   - a recipe in the library proposes itself (the ladder below) — that recipe,
     decided by chive.

   Where the owner's mark says `guess-first`, the two are asked the other
   way round (D29).
5. The file is provably dead — `not-needed`.
6. Otherwise — `needs-backup`, recorded with why each recipe that was asked
   declined.

A path the owner has spoken for — by a mark that pins a state, or by a
`[[backup]]` row — is recorded even when it is not on this machine, with
`present = false`. A recipe for a file that is not here yet is how a new machine
is planned (#45). A path that is not here is one file's — unless the catalog
still owes files below it, when it is a folder that is gone, and has no entry
(D43).

A scan and every verb answer "what is this path, right now" through the same
code, so a rescan never changes what a verb just wrote.

### What a scan must not lose (D37, D38)

**Nothing is left out in silence.** What a scan meets and cannot put in a state
— a directory it may not read, a name that is not UTF-8 — is recorded in the
catalog with the reason (`[[skipped]]`) and said by `scan`, `holes` and
`stats`. A scan also says how many directories it did not enter because of
their name, and where they are. The ignore list applies to what is found
inside the scanned directory, never to that directory itself, and never to
one the owner named (D46).

**A backed-up file that has gone missing is kept.** It is what the archive is
for. Its entry stays, `present = false`, and the scan says how many there are.
Evidence that survives the file decides whether it is still owed: a package
manager's records, a pushed branch. A recipe the owner gave the folder it was
in, by mark or by declaration, owes it as it did while the file was there
(D43). Where the recipe that claimed it can no longer be asked — a link, a
repository deleted whole — what it said last time stands. An entry whose
evidence now says no is dropped, and `chive scan --forget-missing` drops them
all.

### States and `clean`

`chive clean` removes only files that are `not-needed` **and removable** (with
confirmation unless `--force`). It can never touch `backed-up` or
`needs-backup`, and it does not touch a `not-needed` file nobody called
removable. The set it may remove is exactly the set the owner — or a rule they
wrote — said to delete, plus links that are still links to nothing.

## Recipes

A recipe is a named way to rebuild a file. It lives in the library; the catalog
points at it (D26). A catalog entry stores the recipe's name and the arguments
this file needs — never a finished command:

```toml
[[files]]
path = "opt/bin/rg"
state = "backed-up"
decided_by = "chive"
recipe = "install-package"
category = "program"

[files.args]
kind = "system"
manager = "dpkg"
package = "ripgrep"
```

The command is produced on the machine that restores, at restore time, from
that machine's library and against what that machine actually has (D5). The
entry above becomes `sudo apt-get install -y --reinstall ripgrep` on a machine
with `apt-get`, `brew reinstall ripgrep` on a Mac, and on a machine with
neither it is refused in the plan with the reason — before anything runs.

### The library is data

A new recipe or a new package manager is a new row in TOML, not a change to the
program. The rows are read in this order, and a later row with the same `name`
replaces an earlier one in place:

1. the built-in library (`src/library/builtin.toml`);
2. `<config-dir>/library/*.toml`, in file-name order;
3. each declaration, in the order the owner listed them (below).

A row that makes no sense is refused when it is read, with the file and the row
named — never half-applied, and never discovered halfway through a scan: a
step naming an argument the recipe does not take, a manager with two ways of
answering ownership, a regex that does not compile, a `[[backup]]` row calling
a recipe that is not there. `chive library` prints the library in force, where
each row came from, and what this machine can and cannot carry out.

```toml
[[recipe]]
name = "checkout-repo"
about = "a branch pushed to a remote holds the file as it is here; cloning it, or checking the file out, puts it back"
guess = "git"                # the evidence that lets a scan propose it; absent = never guessed
args = ["repo", "file", "url", "branch"]   # every call supplies these
inside_root = ["repo"]       # a directory under the restore root; expands to its full path
relative = ["file"]          # a relative path: no `..`, not absolute

[[recipe.variant]]           # one way to carry it out; chosen on the target
needs = ["git"]              # programs that must be on PATH there
steps = [
    { run = ["git", "clone", "--branch", "{branch}", "--", "{url}", "{repo}"], unless_exists = "{repo}/.git" },
    { run = ["git", "-C", "{repo}", "checkout", "HEAD", "--", "{file}"], if_still_missing = true },
]
```

Recipe fields: `name`, `about`, `guess` (`package` / `git` / `symlink`),
`args`, `optional`, `inside_root`, `relative`, `shell_args` (arguments that are
shell text), `owner_only`, `category` (what the file is when its extension does
not say), and `[[recipe.variant]]`.

Variant fields: `os` (`linux` / `macos` / `windows`; absent means any), `needs`,
`when` (argument values this variant requires), `root` (the steps change the
system: they run through `sudo` where chive is not root already), and `steps`. A step is an argv
list — there is no shell. `unless_exists` leaves a step out of the plan when
that path is already there; `if_still_missing = true` skips a step when its turn
comes if an earlier command of the same restore already put the file in place.

Tokens in a step: `{dest}` the file's place on the restoring machine, `{root}`
the directory restored into, `{home}` that machine's home, `{path}` the catalog
path, and `{<argument>}`. An argument's own value may use `{dest}`, `{root}`,
`{home}` and `{path}`. `{dest}` and `{path}` are always one file's, also where
the recipe was given to a folder (D43).

### Variants and package managers

The variant is chosen on the target: the first whose `os` and `when` match and
whose `needs` are all on `PATH`.

A package manager is a row of its own, and it is two things at once: during a
scan it answers "which package owns this file", and during a restore it is a
variant of `install-package`.

```toml
[[manager]]
name = "dpkg"
kind = "system"                       # the namespace its package names live in
os = ["linux"]
probe = ["dpkg", "-S", "{abs}"]       # how it answers ownership
name_match = '^([^: ]+)'              # capture 1, against trimmed stdout, is the package
territory = ["/usr", "/bin", "/sbin", "/etc", "/lib", "/lib64", "/opt", "/var/lib/dpkg"]
install = ["apt-get", "install", "-y", "--reinstall", "{package}"]
root = true                           # through `sudo`, unless chive is root already
list = ["apt-mark", "showmanual"]     # what the owner installed on purpose (D42)
list_match = '^(\S+)$'
changed = ["dpkg", "--verify", "{package}"]            # which of its files were edited
changed_match = '^(?:..5\S*|missing)\s+(?:[a-z]\s+)?(/.*)$'
```

A manager answers ownership one of three ways, or not at all:

- `probe` + `name_match` — run a command per file; the package is read out of
  what it prints.
- `owns_path` — a regex against the absolute path; nothing is run (Homebrew's
  Cellar: the formula is the directory right under it).
- `inventory` + `inventory_package` / `inventory_file` / `inventory_path` — run
  one command per scan that lists what is installed (`cargo install --list`).

`changed` + `changed_match` is how a manager says which of a package's files no
longer hold what the package ships (D32). It is run once per package; capture 1
of the regex, against each line it prints, is such a file. That file is not
backed up by installing the package — the install would bring back a different
file — so it is a hole. A manager without the pair claims every file it owns.

`install` runs after the owner has approved the plan, so it carries the
manager's own "assume yes" and does not stop to ask. `repair` is a second
command, run only if the file is still missing after `install`: a manager that
finds the package already installed does nothing, which does not put a deleted
file back. `root = true` says both change the system (D39).

`territory` is the directories a manager keeps files under; `{home}` is the home
directory. A file anywhere else is never asked about. Whether a manager's
program is on `PATH` is looked up once per scan, not once per file.

`list` + `list_match` is how a manager says what the owner installed on purpose
(D42) — see "Installed packages" below.

`kind` is what makes one entry restorable by a different manager. `dpkg`,
`pacman`, `rpm`, `dnf`, `apk`, `xbps` and `brew` share the kind `system`: a
package one of them found is installed by whichever of them the target has,
preferring the one that found it. `cargo` and `go` are kinds of their own — a
crate name means nothing to `dpkg` — so a crate is refused on a machine without
`cargo` rather than handed to another manager.

Shipped managers: `dpkg`, `pacman`, `rpm`, `dnf`, `apk`, `xbps` (Linux system
packages), `brew` (any of Homebrew's Cellars), `cargo` (`~/.cargo/bin`) and `go`
(`~/go/bin`). Nix is deliberately absent: no verb re-derives a file from a
derivation path on a fresh machine.

### Installed packages (D42)

A machine is its files and the software its owner installed. A scan of a home
directory never walks where a system package lives, so the packages are asked
for directly: each manager on the machine that has a `list` command is run
once, and every package it names — the ones installed on purpose, not their
dependencies — is recorded in the catalog as a `[[packages]]` row.

```toml
[[packages]]
name = "ripgrep"
kind = "system"
manager = "brew"
```

A package is not a file and is in none of the three states: it is installed or
it is not. `restore` with no paths installs the ones this machine lacks, before
any file, by the same resolution as a file's `install-package` — a manager of
the same kind, preferring the one that listed it, refused by name where none
fits. What this machine's managers already list is left alone. chive adds; it
never uninstalls.

A manager that is here and cannot list its packages is recorded in
`[[skipped]]` and named: its packages are missing from the archive, which is
not the same as there being none.

Shipped `list` rows: `dpkg` (`apt-mark showmanual`), `pacman` (`-Qqe`), `dnf`
(`repoquery --userinstalled`), `apk` (`/etc/apk/world`), `xbps` (`xbps-query
-m`), `brew` (`leaves`), `cargo` (`install --list`).

### The four recipes that ship (D27)

| Recipe | A scan proposes it when | Arguments | On the target |
|--------|------------------------|-----------|---------------|
| `install-package` | a manager in the library owns the file | `package`, `kind`, [`manager`] | installs the package with a manager of that kind |
| `checkout-repo` | a branch pushed to a remote holds the file exactly as it is here | `repo`, `file`, `url`, `branch` | clones that branch if the repository is not there, else checks the file out |
| `relink` | the file is a symlink whose target resolves | `target` | makes the link again |
| `run-command` | never; only the owner calls it | `command` | runs the owner's command through `sh -c` |

They are asked in that order and the first to claim a file wins. The order is
the order of the rows, so it is data too.

- **`install-package`** may be the recipe for *any* file a package owns,
  including a config file (D28): reinstalling the package is how
  `/etc/ssh/sshd_config` comes back. It restores the file as shipped. Where
  the manager can say a file was edited since (`changed`), the edited file is
  a hole instead (D32); where it cannot, the claim stands, and an owner who
  wants their edit marks or declares that path.
- **`checkout-repo`** claims a file only when a clone would bring back this
  file (D32): the branch being worked on follows a branch on a remote (failing
  that, the remote's own default branch is used), the file is in that pushed
  branch, and the copy on disk does not differ from it. It records the
  repository relative to the scan root (`.` when the scanned directory is the
  repository), the file relative to the repository, the remote's URL, and the
  branch. On a machine where the repository is missing that branch is cloned —
  once, however many files it holds. Everything short of that declines with
  its own reason: no remote, no upstream, not in any pushed commit, differs
  from what is pushed, untracked, ignored. A repository *above* the scanned
  directory is not claimed: a restore could not put it anywhere.
- **`relink`** records the link's target as written, except that an absolute
  target inside the scanned tree is recorded as `{root}/…`, and one inside the
  home directory as `{home}/…`, so the link points into the new machine's tree
  and not the old one's. A link restored before what it points at is reported
  as restored, with where it points and that nothing is there yet.
- **`run-command`** is the owner's own command, exactly as they wrote it. It is
  `owner_only`: an entry may call it only if the owner decided that entry, by
  mark or by declaration.

### Arguments are untrusted

A catalog may have come from anywhere, and its arguments end up in commands. So:

- Every command is an argv list. An argument is one argument, whatever
  characters it holds; nothing a catalog says is ever parsed by a shell, except
  the text of the owner's own `run-command`.
- An argument a recipe declares `inside_root` must name a directory under the
  root being restored into, checked the way entry paths are (below). One it
  declares `relative` may not contain `..` or be absolute.
- An argument that would start an argv element may not begin with `-`, where a
  command would read it as an option.
- In a `shell_args` argument, `{dest}`, `{root}`, `{home}` and `{path}` are
  spliced into shell text. If the value to splice holds a character the shell
  acts on (`'` `"` `` ` `` `$` `\` or a newline), the entry is refused: chive
  cannot know how the owner's command quotes it.

### Whose word a catalog is (D40)

"The owner decided this" is something a catalog says about itself, and a file
can say anything. So it matters which catalog is speaking:

- **This machine's own catalog** holds what its owner typed here. Its shell
  text runs when the owner approves the plan. A store the owner carried from
  another machine and put in place is this machine's own (D4).
- **An archive named with `--from`** is a file from somewhere. Its shell text
  is shown in the plan like everything else, and runs only with
  `--run-commands` or a second, separate yes at the prompt. `--yes` alone
  refuses those entries by name. `import` lists the shell text a catalog
  carries, and asks, before making it this machine's own.
- **An entry that says a declaration decided it** may call an owner-only recipe
  only where a declaration loaded on this machine binds that path to that
  call.

None of this makes an archive safe to restore unread. A package name, a crate
or a repository URL in an archive is run as written, and installing software
is running it. The boundary is the plan the owner reads before saying yes;
these rules make sure a shell command cannot ride through on a yes that was
given for something else.

## Declarations (D29)

A declaration is a library file kept outside the machine: recipes, managers,
and `[[backup]]` rows that say which recipe backs up which path.

```toml
[[recipe]]
name = "from-dotfiles"
args = ["src"]

[[recipe.variant]]
needs = ["cp"]
steps = [{ run = ["cp", "{root}/dotfiles/{src}", "{dest}"] }]

[[backup]]
path = ".zshrc"
recipe = "from-dotfiles"
args = { src = "zshrc" }
```

It is named in `config.toml`, or per command with `--declare <path-or-url>`
(applied after the config's):

```toml
[library]
declarations = ["~/dotfiles/chive.toml", "https://example.com/me/machine.git"]
```

Each is a path to a TOML file, a directory holding `chive.toml`, or a git URL of
a repository holding `chive.toml`. A relative path in `config.toml` is relative
to `config.toml`; one given to `--declare` is relative to where chive runs. A
git declaration is cloned the first time it is needed, into
`<config-dir>/declarations/`, and read from that checkout afterwards;
`chive library fetch` updates it. The command that clones it holds the
store's lock from then on, whichever command it is (D49).

A URL may end in `#<rev>` — a commit, a tag or a branch — to hold the
declaration there. A declaration can define a recipe that runs anything, so
what it says tomorrow is up to whoever controls the repository; a pin makes it
what the owner read today, and `library fetch` does not move it.

- A row in a declaration replaces a built-in row of the same name.
- **A declared recipe always beats a guessed one.** A `[[backup]]` row for a
  path outranks whatever the built-in recipes would propose for it.
- **The owner can invert that for one path:** `chive mark <path> guess-first`.
  For that path — or, said of a folder, for every file in it — the guess is
  asked first, and the declaration only if nothing is guessed.
- The owner's own mark on a path outranks both.
- A `[[backup]]` row names a path relative to the scan root, under the same
  containment rule as a catalog path: a file, or a folder, which backs up
  every file in it (D43). The row for the nearest folder decides, and a row
  for the file itself outranks it. A row never names a pattern.
- A declaration is the owner's word and is trusted as such, so it is loaded
  only when the owner names it. A catalog never names one to load.
- A declaration that cannot be read, or that does not check out against the
  rest of the library, stops the command. Nothing is scanned or restored with
  half a library.
- An entry a declaration decided records which one, as the owner named it
  (`declaration`). A machine that has not loaded it refuses the entry and says
  which declaration to load.

## The owner's marks

Marks are entries in one ordered log, stored in the catalog with a monotonic
sequence number. The newest mark for a path governs, and a rescan never reorders
or erases the log — it reads it and re-applies it (D20).

```bash
chive mark <path> backed-up --recipe <name> [--arg <name>=<value>]...
chive mark <path> backed-up --command '<shell command>'
chive mark <path> needs-backup     # a hole, whatever chive thinks it knows
chive mark <path> not-needed       # don't bother backing it up; it stays where it is
chive mark <path> not-needed --removable   # ...and `chive clean` may delete it
chive mark <path> guess-first      # no state of your own: let the guess outrank a declaration here
chive unmark <path>                # take your mark back; chive works the file out again
```

**A path is named as it is on disk** (D36): absolute, or relative to where the
owner is standing, like a path given to any other command. It must land
inside the scanned directory; anything else is refused. Read against the wrong
directory, a path marks the wrong file — and a wrong `not-needed --removable`
is a deletion.

**A folder speaks for everything in it** (D35, D43). A mark on a folder
governs every file below it, including files that turn up later. The deepest
mark wins, and taking one back uncovers the one above. A folder has no entry
of its own: each file in it carries the decision, decided by the owner. A
folder a scan would not look inside because of its name is looked inside
once it is marked ("Ignore list", D46).

**A recipe given to a folder is the recipe of every file in it** (D43).
`{dest}` and `{path}` are still one file's. A recipe that names either
therefore runs once for each file. One that names neither comes out as the
same command for every file, and entries that need the same command share
it, so it runs once for the whole folder. `mark` says which it will be.

```bash
chive mark conf/emacs.d backed-up --command "cp '/mnt/nas/{path}' '{dest}'"               # once for each file
chive mark conf/emacs.d backed-up --command "tar xf /mnt/nas/emacs.tar -C '{root}/conf'"  # once for the folder
```

A command that makes the whole tree must not name `{dest}`: `git clone <url>
'{dest}'` said of a folder is run for each file, aimed at that file's path.
Say `'{root}/conf/emacs.d'`. A file that turns up in the folder later is
backed up on the owner's word, as any marked file is; `chive mark <file>
needs-backup` says otherwise.

`--recipe` calls any recipe in this machine's library; a recipe that is not
there, a missing argument, or an argument the recipe does not take is refused
and nothing is recorded. `--command` is short for `--recipe run-command --arg
command=…`: in it, `{dest}` is the file's place on the machine that restores
and `{root}` the directory restored into.

```bash
chive mark conf/emacs.d/init.el backed-up --command "cp ~/dotfiles/emacs.d/init.el '{dest}'"
```

A mark works on a path in any state, including one that is not on this machine
at all. Such a path is one file's until a folder is found there.

**The log is the interface.** The verbs are conveniences. The catalog is
hand-editable TOML, and a mark written by hand is exactly as valid as one
written by a verb: append a `[[marks]]` table with a higher `seq`.

## Rules

`config.toml` carries a `rules` list. Each rule is a Rhai script that returns a
state or nothing; rules run in order and the first non-nothing result wins.

```toml
[[rules]]
name = "installer packages are not needed"
script = '''
  if path.ends_with(".apk") { "not-needed" } else { () }
'''
```

A script sees the file's `path`, `size`, `extension`, `is_symlink`,
`link_resolves`, `package_name` (the package that owns the file, or `""`),
`git_ignored` (a repository's own ignore rules match it) and `git_untracked`
(it is in a repository that has not been told about it and does not ignore it:
new work). It returns `"needs-backup"`, `"not-needed"` (leave it where it is),
`"removable"` (not needed, and `clean` may delete it), or `()` for no opinion.
`extension` is the extension as "Categories" defines it, and `""` where the
name has none (D50).

A rule cannot say a file is backed up: it has no way of saying how. A rule that
returns `"backed-up"` stops the scan and is named (D34).

`git_ignored` is what makes a developer's home workable. Almost every hole in
one is something a repository ignores — a virtual environment, a cache, build
output — and one rule sets all of it aside without touching new work or the
secrets that are ignored for a different reason:

```toml
[[rules]]
name = "what git ignores is derived"
script = '''
  if git_ignored && !path.ends_with(".env") { "not-needed" } else { () }
'''
```

A rule's decision is recorded with `decided_by = "rule"`. It holds while the
rule is in the config and says so; removing the rule takes the decision back at
the next scan (D22).

A script that does not compile, or returns something that is not a state, stops
the scan at load — a rule that silently stopped matching would quietly change
what every later file becomes. The engine is bounded in **time and space**: an
operation cap, plus caps on string, array and map size. It has no filesystem and
no processes.

## Restore

```bash
chive restore [<path>...] [--from <archive>] [--root <dir>] [--exclude <path>]... [--dry-run] [--yes] [--run-commands]
```

One command takes a machine and makes it match the archive (D31). It plans
first, shows what it will do, then applies exactly that.

- **The archive** is this machine's store, its own or one carried from
  another machine (D4). `--from <file>` reads a copy of a catalog instead,
  directly: a fresh machine needs no import first.
- **The root** is `--root <dir>`; without it, the archive's own root while that
  exists on this machine, and this machine's home when it does not (which is
  every archive that came from another machine).
- **What is restored** is every `backed-up` entry and every recorded package
  this machine lacks (D42) — or only the named paths — minus `--exclude`. Paths are named as they will be on disk (D36): absolute,
  or relative to where the owner is standing, and inside the root.

### The plan

For each selected entry the plan decides one of three things, without changing
anything:

- **Run** — the recipe resolved; these commands will run for it.
- **Already here** — something occupies the file's place and
  `policy.restore.overwrite` is `refuse`. It is left alone.
- **Refused** — nothing will be run for it, and the plan says why, by name:
  - the recipe cannot be resolved on this machine (a program it needs is not
    installed, the recipe is not in this machine's library, the entry lacks an
    argument the recipe needs here);
  - the path, or an argument, would leave the root;
  - under `backup`, a backup from an earlier restore is still in the way;
  - under `overwrite`, what is in the way is a directory;
  - the recipe is shell text the archive itself carries, and the owner has not
    said to run it (D40);
  - a path the owner named is a hole, is `not-needed`, or is not in the archive.

Entries that need the same command share it: one install per package, one clone
per repository, one run of a folder's recipe that does not name the file
(D43), however many files each restores. Commands are ordered by
recipe — packages, then repositories, then links, then the owner's commands —
and by path within a recipe.

```
Restore plan: into /home/new, from the archive of desktop (/home/old, scanned 2026-11-28T12:00:00+00:00)

Will run 3 command(s), and up to 2 more only for a file still missing by then, to restore 4 file(s):
  1. git clone --branch main -- https://example.com/me/dotfiles.git /home/new/dotfiles
       dotfiles/emacs/init.el
       dotfiles/zshrc
  2. git -C /home/new/dotfiles checkout HEAD -- emacs/init.el   (only if still missing)
       dotfiles/emacs/init.el
  3. git -C /home/new/dotfiles checkout HEAD -- zshrc   (only if still missing)
       dotfiles/zshrc
  4. ln -s -- /home/new/dotfiles/zshrc /home/new/.zshrc
       .zshrc
  5. sh -c 'cp /mnt/nas/thesis.pdf '\''/home/new/Documents/thesis.pdf'\'''
       Documents/thesis.pdf

Refused — cannot be done on this machine, so nothing will be run for these: 1
  opt/bin/rg
      install-package: needs brew, which is not on this machine

Not in this plan: 2 hole(s) the archive has no recipe for (`chive holes`).

1 of these files is rebuilt by a shell command written in the archive itself (the `sh -c` lines above). Saying yes to the plan does not run it: that takes --run-commands, or a yes of its own when asked.
```

`--dry-run` stops after the plan. Otherwise chive asks `Apply this plan? [y/N]`
(`--yes` skips the question). What runs is what was shown: if the machine
changed while the question was on screen, nothing is run and chive says so.
Where an archive given with `--from` brings shell text of its own, a second
question asks about that, and only that (D40).

### Applying

- Everything chive does to make room — moving aside what is in the way, the
  destination's directory — happens before the first command.
- Commands run with the terminal attached: they read what the owner types, and
  what they print is shown as it is printed. A package manager that asks for a
  password can be answered.
- The directory a file lives in is created for a recipe whose steps name
  `{dest}`. A fresh machine has none of the directories the source layout
  implies. It is not created for a recipe that does not write the file itself;
  a package manager places its own files.
- Every command is attempted unless everything it was for has already failed. A
  failure fails the files that needed that command and no others.
- A file is **restored** only if something is at its place afterwards. A
  command that exits 0 and leaves nothing there is a failure, reported with the
  path.
- A recipe that fails has what it displaced put back, and the failure says so.

```
running: git clone --branch main -- https://example.com/me/dotfiles.git /home/new/dotfiles
running: ln -s -- /home/new/dotfiles/zshrc /home/new/.zshrc
running: sh -c 'cp /mnt/nas/thesis.pdf '\''/home/new/Documents/thesis.pdf'\'''
refused:      opt/bin/rg — install-package: needs brew, which is not on this machine
restored:     dotfiles/emacs/init.el
restored:     dotfiles/zshrc
restored:     .zshrc
failed:       Documents/thesis.pdf — exit code 1: cp: /mnt/nas/thesis.pdf: No such file or directory
```

**Exit status.** 0 when everything selected was restored or was already here; 1
when any command failed; 3 when nothing failed but something was refused.
`--dry-run` exits 3 when the plan refuses anything. `clean` follows the same
honesty rule: a path it could not remove makes the exit non-zero.

**A question nobody answers** (D47). chive asks before it applies a plan,
before it runs shell text an archive brought, before `import` makes such text
this machine's own, and before `clean` removes anything. Where standard input
ends without a word — there is no terminal — nobody answered. What the
question was about does not happen, chive says that nobody answered and names
the flag that answers ahead of time (`--yes`, `--run-commands`, `--force`),
and the exit is 3: a script must be able to tell. Answering "no" is a
decision and exits 0, and an empty line is a no.

### A file already in the way

Before anything runs, chive checks whether something occupies each file's
place — for **every** entry, whatever its recipe. "Occupies" is an lstat
question: a dangling symlink is a real occupant. `policy.restore.overwrite`
decides:

- `refuse` (default) — the file is left alone. D15 as written.
- `backup` — it is moved to `<dest>.chive-backup`, then the recipe runs. A
  backup that is already there is never written over: the entry is refused.
- `overwrite` — it is moved out of the way, the recipe runs, and once the file
  is back what was moved is deleted.

What is in the way is **moved**, never written over and never written through
(D39): a recipe gets a clear place to write, whatever it runs, and a link in
the way cannot carry a write somewhere else. If the recipe fails, what it
displaced is put back. A directory in the way is never deleted: `overwrite`
refuses the entry, `backup` moves the directory aside whole.

A recipe that does not write the file itself — a package manager placing its
own files — is left to replace them in place. Under `backup` the file is copied
aside first; and there, a link in the way that leads out of the root is refused
rather than left for a command to write through.

## Path containment (security boundary)

A catalog is a file that may have come from anywhere — another machine, another
person. Every entry path and every mark path in a catalog is therefore
constrained, and the constraint is enforced in `Catalog` construction so an
invalid path cannot exist in memory:

- relative to the scan root — never absolute, never a drive prefix;
- `/`-separated, no empty segments, no `.` or `..` segments;
- held to that rule under **both** readings of a backslash. On Unix a backslash
  is a character in a name (systemd writes `dev-disk-by\x2duuid.device`), and
  a scan keeps it; on Windows it is a separator. A catalog travels between the
  two, so its segments are checked split on `/` and on `\` alike, and no path
  climbs on whichever machine joins it (D37);
- no NUL.

A catalog whose paths break the rule is refused whole — by `import`, and by
`restore --from` — and the store is left untouched. `restore` and `clean`
re-check that a joined path still lands under the root before touching the
filesystem (defense in depth):

- The check is against **resolved** paths. `starts_with` compares spellings, so
  a symlink under the root satisfies it while every later filesystem call
  follows the link out. The directories leading to the entry are resolved; the
  entry itself is not, because it is the thing being created or removed — a
  link there is acted on as a link, never through it.
- The check is against **the root chive is about to act against**, not the root
  the catalog was written against. On a fresh machine those differ.
- The root is resolved the same way as the path, including when it does not
  exist yet, so a root below a symlinked directory contains its own paths.
- `restore` **refuses** an entry that fails it, by name. `clean` refuses the
  whole run (exit 3) and removes nothing: a containment failure that exits 0
  having removed something else is the failure this rule exists to prevent.

The same rule covers a recipe argument that names a directory (above), and a
`[[backup]]` path in a declaration.

`meta.root` itself is validated at construction: empty, relative, and `/` are
refused outright. `policy.catalog.root_scope` governs only the judgement call of
whether a root outside your home is acceptable — asked by `import`, and by
`restore` when it would write into the archive's own root. Outside is said of
the place and not of the spelling (D48): `$HOME` and the root are each
resolved as far as they exist on this machine. A home reached through a link
is home, and a root that is a link leading out of the home is outside it.

## Policies (config.toml)

Two judgement calls live in `config.toml`, both three-level, both defaulting to
the answer that cannot lose data. `chive config init` writes a commented
template; `chive config show` prints what is actually in effect.

```toml
[policy.restore]
# What restore does when the file it is about to rebuild is already there (D24).
#   refuse    — leave it alone. The default, and D15 as written.
#   backup    — move the existing file to <dest>.chive-backup, then rebuild it.
#   overwrite — replace it, keeping no copy. The escape hatch.
overwrite = "refuse"

[policy.catalog]
# How far outside your home a catalog's root may point (D25).
#   home-only — refuse a root outside your home.
#   warn      — accept it, and name it. The default.
#   any       — accept anything, silently.
root_scope = "warn"
```

`root_scope` defaults to `warn` rather than `home-only` because a catalog written
on another machine names *that* machine's root, which by construction is not your
home; refusing outside-home by default would refuse the migration chive exists
for. Independent of this setting, an empty, relative, or `/` root is refused at
construction — no configuration makes `/` acceptable, because it would place every
absolute path inside the root.

Unknown keys in `config.toml` are refused: a typo must not silently change how
chive scans.

## Catalog root

Every catalog entry is addressed by `path` relative to the scan root. The scan
root is the path passed to `chive scan` (e.g. `~/`), recorded resolved —
absolute and symlink-free — so no later command resolves what the owner typed
against whatever directory it runs in.

A scan refuses (exit 3) rather than replace the catalog it would write over when:

- the root does not resolve, or is not a directory — it would otherwise scan
  as an empty catalog;
- the existing catalog describes a different root that is on this machine — a
  second tree needs a second store (`--config-dir`);
- the existing catalog describes a root that is **not** on this machine, and
  the owner has not said `--adopt`;
- the existing catalog cannot be read — it still holds the owner's marks, and
  a fresh catalog written over it would take every one of them.

chive's own store is never cataloged, matched by its resolved path rather than
its name.

### The catalog follows its owner (D41)

- `chive scan <dir> --adopt` takes over a catalog written for a directory that
  is not on this machine — the one a new machine imported. The marks are kept,
  the root becomes `<dir>`, and backed-up files not restored yet stay owed.
- `import` refuses while this machine already has a catalog, and says how many
  marks it holds. `--replace` is the owner saying so.
- One command at a time changes a store. The commands that write hold a lock;
  a second one is refused rather than left to write back what it read. A
  command that only reads takes none and is answered meanwhile. One that has
  to fetch a git declaration first is, for that once, a command that writes
  (D49).

## Categories

Each file is classified into one category by extension. Categories are flavor — they describe what a file is, not what to do with it. A category never implies a state.

| Category | Extensions |
|----------|-----------|
| `document` | pdf, doc, docx, txt, md, rtf, odt, xls, xlsx, ppt, pptx, tex |
| `image` | png, jpg, jpeg, gif, svg, webp, bmp, tiff, tif, nef, arw, cr2, dng, orf, raw |
| `code` | rs, py, ts, js, go, cpp, c, h, java, rb, lua, sh, zsh, bash, el, nix |
| `config` | toml, yaml, yml, json, xml, conf, ini, env |
| `program` | deb, rpm, exe, appimage, snap, dmg |
| `audio` | mp3, wav, flac, aac, ogg, m4a |
| `video` | mp4, mkv, avi, webm, mov |
| `archive` | zip, tar, gz, bz2, xz, zst, rar, 7z |
| `data` | csv, sql, db, bin, parquet |

Compound extensions: match on the last extension but special-case known compounds: `.tar.gz` → archive, `.tar.xz` → archive, `.tar.bz2` → archive, `.tar.zst` → archive, `.jpeg` → image (alias for jpg).

The name is all that is read. chive does not open a file to say what it is,
so a path has the same category on every machine, whether or not the file is
there.

The extension is what follows the last dot inside the name. The dot a name
begins with is part of the name: `README`, `sh`, `.bashrc` and `.env` have no
extension, and `.tmux.conf` has `conf`. A name that ends in its dot has none,
and a folder's name is no part of it: `proj.d/README` has none. It is in
lower case. A rule's `extension` is this same word (D50).

Where the extension says nothing, a `backed-up` file takes its recipe's
`category` if the recipe row has one (`install-package`: `program`), whoever
chose the recipe: chive, a declaration, or the owner's mark on the file or on
a folder above it.

## Ignore list

A directory with one of these names is not looked inside, wherever it is
found:

- `.git`
- `.svn`
- `node_modules`
- `target`
- `__pycache__`
- `.cache`
- `dist`
- `build`
- `.next`
- `.nuxt`

Nothing behind such a name is cataloged. That is not a state: the files are
neither backed up nor not needed, `clean` never removes them, and they are
not in the archive. `scan` says how many directories it did not look inside,
and where each one is (D37).

**A name on the list is a guess, and what the owner named outranks it**
(D46). The names are those of directories that programs fill with what they
can make again. Three of them, `build`, `dist` and `target`, are also words
people give to directories of their own work. So a directory is looked
inside, whatever it is called, once the owner has named it:

- by scanning it: `chive scan <the directory>`;
- by a mark on it that stands, which is any mark but one taken back with
  `unmark`;
- by a `[[backup]]` row whose `path` it is.

A single file the owner marked, or that a row names, is recorded wherever it
is. A folder named inside a directory that is not looked inside is looked
inside itself, and the rest of that directory is not.

**Only what was named is looked at.** A mark on a folder speaks for the files
a scan finds in it (D35). It does not open a listed directory further down:
`chive mark Documents not-needed` leaves `Documents/build` as it was. The
list applies again inside a directory the owner named, so `node_modules`
inside a marked `build` is not looked inside until it is named too.

`mark` and `unmark` re-decide a path by the same rule, so the next scan
writes what the command wrote. Taking back the mark that named a directory
closes it again, and `unmark` says so.

The list is `ignore` in `config.toml`, and writing that key replaces the
whole list. `chive scan --ignore <name>` adds a name for that one scan. A
name the owner put on the list gives way to what they named in the same way:
a mark is about one directory, and the list is about every directory of that
name.

## Store layout

The config directory defaults to `~/.config/chive/`. It is a git-worthy directory (the versionable part).

```text
~/.config/chive/
├── config.toml          # ignore list, declarations, rules, policies
├── catalog.toml         # the catalog: entries + the owner's marks (versionable)
├── library/*.toml       # the owner's own recipe, manager and [[backup]] rows
└── declarations/        # checkouts of declarations named by git URL
```

The catalog TOML is the only store. There is no derived index beside it (see
`why.md`, "One store, not two").

### The store is the archive (D4)

This directory is the archive. What the owner says — a mark, a scan, a clean —
is in it when the command returns, and no other command has to be run for it
to be.

- **The owner takes it off the machine**: the directory kept in a repository,
  in a synced folder, on a disk. chive makes no commit, pushes nothing and
  uploads nothing, and no setting names a second place to write.
- **Where the store is, is the owner's to say**: `--config-dir`,
  `CHIVE_CONFIG_DIR`, a link where the directory would be, or a link where
  `catalog.toml` would be. A catalog is written where a link leads, and the
  link stays a link.
- **The directory is what is carried, not the catalog alone.** `library/` and
  `config.toml` hold the owner's own recipes, the declarations to load and the
  rules, and an entry whose recipe the restoring machine does not have is
  refused by name. On another machine the directory, put where a store goes
  or named with `--config-dir`, is that machine's store: `chive restore`
  rebuilds from it, and `chive scan <dir> --adopt` makes it describe the new
  tree (D41). It is trusted as the owner's own (D40).
- **Any other file that holds a catalog is a copy**, as it was when it was
  written: what `export --to` and `scan --to` write, and what `restore --from`
  and `import --from` read. chive does not write a copy again, and does not
  know whether one is behind.
- `.lock` and the checkouts under `declarations/` are chive's working files.
  They are in the directory and are not part of the archive.

## Catalog TOML schema

```toml
[meta]
root = "/home/user"          # scan root, resolved
scanned_at = "2026-11-29T12:00:00+00:00"
host = "desktop"
next_seq = 3                 # the next mark's sequence number

# what the owner installed on purpose, as the managers listed it
[[packages]]
name = "ripgrep"
kind = "system"
manager = "dpkg"

# what the last scan met and could not put in a state
[[skipped]]
path = "Private"
why = "could not be read: Permission denied (os error 13)"

# one entry per path
[[files]]
path = "dotfiles/emacs/init.el"          # relative to root
state = "backed-up"
decided_by = "chive"
recipe = "checkout-repo"
category = "code"
size = 2048
modified = "2026-08-15T10:00:00Z"

[files.args]
branch = "main"
file = "emacs/init.el"
repo = "dotfiles"
url = "https://example.com/me/dotfiles.git"

[[files]]
path = "Documents/thesis.pdf"
state = "backed-up"
decided_by = "owner"
recipe = "run-command"
category = "document"
present = false                          # a recipe for a file that is not here
size = 1048576
modified = "2026-01-15T10:00:00Z"

[files.args]
command = "cp /mnt/nas/thesis.pdf '{dest}'"

[[files]]
path = "Pictures/photo.nef"
state = "needs-backup"                   # a hole
decided_by = "chive"
category = "image"
size = 25000000
modified = "2025-12-01T14:00:00Z"

[files.declined]                         # every recipe asked, and why it declined
checkout-repo = "not inside a git work tree"
install-package = "no package manager keeps files in a place like this"
relink = "not a symbolic link"

[[files]]
path = ".venv/pyvenv.cfg"
state = "not-needed"                     # not backed up, and left where it is
decided_by = "owner"
size = 120
modified = "2026-10-06T00:54:00Z"

[[files]]
path = "Downloads/installer.apk"
state = "not-needed"
decided_by = "owner"
removable = true                         # the owner said it may go
size = 52428800
modified = "2026-03-02T09:30:00Z"

[[files]]
path = ".old-profile"
state = "not-needed"                     # a symlink to nothing
decided_by = "chive"
removable = true                         # `chive clean` may delete it
dead_link_to = "/nix/store/gone-profile"
size = 23
modified = "2026-10-06T00:54:00Z"

# the owner's marks, in order. The newest `seq` for a path governs.
[[marks]]
seq = 0
path = "Documents/thesis.pdf"
mark = "backed-up"
recipe = "run-command"

[marks.args]
command = "cp /mnt/nas/thesis.pdf '{dest}'"

[[marks]]
seq = 1
path = ".venv"                           # a folder: everything below it
mark = "not-needed"

[[marks]]
seq = 2
path = "Downloads/installer.apk"
mark = "not-needed"
removable = true
```

File fields:
- `path` (string, required) — relative to root.
- `state` (string, required) — `backed-up`, `needs-backup`, or `not-needed`.
- `decided_by` (string, required) — `owner`, `rule`, `declaration`, or `chive`.
- `recipe` (string) — the library recipe. Present exactly when `backed-up`.
- `args` (table of strings) — the recipe's arguments. Only beside `recipe`.
- `declined` (table of strings) — recipe name to why it declined. Only on a
  `needs-backup` entry, and empty when no recipe was asked (the owner or a rule
  decided first).
- `removable` (boolean) — `chive clean` may delete the file. Only on a
  `not-needed` entry; left out when false.
- `dead_link_to` (string) — for a link chive found pointing at nothing, where
  it pointed. Only on a `not-needed` entry.
- `declaration` (string) — the declaration that decided the entry, as the
  owner named it. Only where `decided_by = "declaration"`.
- `category` (string) — absent when unclassified.
- `present` (boolean) — whether the path exists on the machine that wrote this
  catalog; left out when true. `false` means a recipe is known for a file that
  is not there: one planned for a new machine (#45), or one that has gone
  missing and is still owed (D38).
- `size` (integer) — bytes, informational.
- `modified` (string) — ISO 8601, informational.

Mark fields:
- `seq` (integer, required) — monotonic and unique. `meta.next_seq` is the next
  value to use; chive never hands out one that is already there.
- `path` (string, required) — relative to root.
- `mark` (string, required) — `backed-up`, `needs-backup`, `not-needed`,
  `guess-first`, or `unmarked`.
- `recipe`, `args` — on a `backed-up` mark, which must name a recipe. No other
  mark may carry one.
- `removable` (boolean) — on a `not-needed` mark only.

A mark speaks for its path and everything below it (D35, D43); `unmarked`
hands both back to the folder above.

Skipped fields: `path` (string) — as the scan saw it, relative to the root,
and not necessarily writable as a catalog path, or a description such as "the
packages brew installed"; `why` (string). The list is replaced by each scan.

Package fields: `name`, `kind`, `manager` (strings, all required). The list is
replaced by each scan.

An empty `files` or `marks` list is left out of the file rather than written as
`marks = []`, so a mark can always be added by appending a `[[marks]]` table.

Unknown keys are refused, and a state and what it carries must agree. A catalog
written by an earlier model (`verdict`, `restore_method`, `[[acts]]`) does not
load: there is no reader for it (`CLAUDE.md`, "No legacy"), and no command
overwrites a catalog it could not read.

## CLI reference

Global options: `--config-dir <dir>`, and `--declare <path-or-url>` (repeatable).

What the commands print is shown below for one machine. Its home holds eight
files: a link to nothing, a link into a dotfiles repository, two files that
repository has pushed and one it has not been told about, a thesis, an
installer and a photograph. The owner has said how the thesis is backed up and
that the installer may be removed. The `scan` shown is from before those two
marks, on a day when one of the pushed files had been deleted. The folder
`conf/emacs.d` under `chive mark` is another machine's, with three files in it.

### chive scan

```bash
chive scan <path> [--to <file>] [--ignore <name>...] [--forget-missing] [--adopt]
```

Walks `<path>`, asks the library's recipes about each file, applies the owner's
rules and declarations, re-applies the owner's marks, and writes the catalog.
With `--to`, a copy of the catalog is also written to that path, as of this
scan. The archive is the store, which every scan writes (D4).

`--forget-missing` drops backed-up entries whose file is gone instead of
keeping them for `restore` (D38). `--adopt` takes over a catalog written for a
directory that is not on this machine (D41). `--ignore <name>` adds a name to
the ignore list for this scan.

```
Scanned 8 files:
          3 backed up    (3 guessed by chive, 0 declared, 0 marked by you)
          4 need backup  (holes — `chive holes` says why)
          1 not needed   (0 marked by you, 0 by rule, 1 provably dead)
            1 of them `chive clean` may remove; the rest are left where they are

1 backed-up file is not here any more. `chive restore` rebuilds it, `chive status --missing` lists it, `chive scan --forget-missing` drops it.

Recorded 42 installed packages (brew 35, cargo 7). `chive restore` installs the ones a machine lacks.

Not accounted for (1) — in no state, and missing from the archive:
  Private: could not be read: Permission denied (os error 13)

Not looked inside, by name (`ignore` in config.toml): 3
  node_modules x2  app/node_modules, lib/node_modules
  .git x1  dotfiles/.git
```

The last four paragraphs appear only when there is something to say.

### chive status

```bash
chive status [--backed-up | --needs-backup | --not-needed | --missing]
```

Lists entries: state, who decided, category, path — with the recipe call under
each backed-up file, and whether `clean` may remove a file that is not needed.
Neighbouring files that one mark of the owner's decided are listed together,
and what stands under them is said once under the last, after a line that
counts them. Files that only read alike are not joined (D44).
`--missing` lists the backed-up files that are not on this machine.

```
not-needed   chive       -        .old-profile
    a link to /nix/store/gone-profile, which is not there
    `chive clean` may remove it
backed-up    chive       -        .zshrc
    relink target={root}/dotfiles/zshrc
backed-up    owner       document Documents/thesis.pdf
    run-command command=cp /mnt/nas/thesis.pdf '{dest}'
not-needed   owner       -        Downloads/installer.apk
    `chive clean` may remove it
needs-backup chive       image    Pictures/photo.nef
backed-up    chive       code     dotfiles/emacs/init.el
    checkout-repo branch=main file=emacs/init.el repo=dotfiles url=https://example.com/me/dotfiles.git
needs-backup chive       document dotfiles/scratch.txt
backed-up    chive       -        dotfiles/zshrc
    checkout-repo branch=main file=zshrc repo=dotfiles url=https://example.com/me/dotfiles.git
```

### chive holes

```bash
chive holes [--limit <n>]
```

The work list (D23): every `needs-backup` entry, largest first. It says which
recipes were considered and why each declined — first as a tally over every
hole, then under each file. A hole the owner or a rule made says that instead.
What the last scan could not account for is listed after the holes: a count
that left it out would not be the count.

```
2 holes (244.1 KB) — these need backing up, and nothing knows how yet

Recipes considered, and why each declined:
  checkout-repo          1  inside a git work tree, but untracked: git has not been told about it
                         1  not inside a git work tree
  install-package        2  no package manager keeps files in a place like this
  relink                 2  not a symbolic link

   244.1 KB  Pictures/photo.nef
             checkout-repo: not inside a git work tree
             install-package: no package manager keeps files in a place like this
             relink: not a symbolic link
        9 B  dotfiles/scratch.txt
             checkout-repo: inside a git work tree, but untracked: git has not been told about it
             install-package: no package manager keeps files in a place like this
             relink: not a symbolic link

Close a hole by saying how to back the file up, or that it is not needed:
  chive mark <path> backed-up --recipe <name> --arg <name>=<value>
  chive mark <path> backed-up --command '<shell command writing {dest}>'
  chive mark <path> not-needed
A folder speaks for every file in it, whichever of these you say about it.
```

### chive stats

```bash
chive stats
```

Leads with the hole count, because that is the number the owner can act on
(D18). Percentages come after.

```
Catalog: 8 files
  need backup (holes):         2 ( 25.0%)  <- nothing knows how to rebuild these
  backed up:                   4 ( 50.0%)
    checkout-repo              2
    relink                     1
    run-command                1
  not needed:                  2 ( 25.0%)
    `chive clean` may remove     2
```

Three more lines appear when they apply: how many backed-up files are not on
this machine, how many installed packages the archive records (D42), and how
many paths the last scan could not account for.

### chive mark / chive unmark

```bash
chive mark <path> <backed-up|needs-backup|not-needed|guess-first> [--recipe <name>] [--arg <name>=<value>]... [--command '<shell>'] [--removable]
chive unmark <path>
```

Appends a mark and re-decides the path. See "The owner's marks".

```
marked: Documents/thesis.pdf — backed-up
  now backed-up, decided by owner
  run-command command=cp /mnt/nas/thesis.pdf '{dest}'
```

```
marked: Downloads/installer.apk — not-needed, removable
  now not-needed, decided by owner
  `chive clean` may remove it
```

```
marked: Pictures — not-needed
  a folder; of the 1 file(s) in it:
          1 now not-needed, decided by owner
```

```
marked: conf/emacs.d — backed-up
  a folder; of the 3 file(s) in it:
          3 now backed-up, decided by owner
  run-command command=cp '/mnt/nas/{path}' '{dest}'
  the recipe names {dest} or {path}, which are each file's own: it runs once for each file
```

```
unmarked: Downloads/installer.apk
  now needs-backup, decided by chive
```

### chive restore

See "Restore".

### chive clean

```bash
chive clean [--dry-run] [--force]
```

Removes the files that are `not-needed` and removable. Without `--force`, lists
them and asks for confirmation. `--dry-run` lists them and stops. A no removes
nothing and exits 0; if nobody answers, nothing is removed and the exit is 3
(D47).

```
Would remove 2 file(s):
  .old-profile  (a link to /nix/store/gone-profile, which is not there)
  Downloads/installer.apk
```

### chive library

```bash
chive library [show | fetch]
```

`show` (the default) lists every recipe and manager in force, where each row
came from, and whether this machine can carry it out. `fetch` clones or updates
the declarations named by git URL; one pinned with `#<rev>` stays where it is
pinned.

### chive config

```bash
chive config init [--force]
chive config show
```

### chive export

```bash
chive export [--to <file>]
```

Writes a copy of the catalog as TOML, marks included, to `--to <file>`. A copy
is not written again when the archive changes (D4). Without `--to` it writes
the store's own `catalog.toml` over itself, in chive's layout.

### chive import

```bash
chive import [--from <file>] [--replace] [--yes]
```

Makes a catalog file this machine's catalog, marks included. It refuses while
this machine already has one, unless `--replace` (D41). It lists the shell text
the catalog carries — each command once, however many files carry it — and
asks before going on, unless `--yes` (D40).

## Non-goals

- Byte-level recovery of deleted or unlinked file content. chive re-derives from a source, it does not recover raw bytes.
- Block/FS forensics (inode or MFT parsing) for unlinked data.
- Sending the archive anywhere. The store is the archive and the owner carries it, with their own version control or storage; chive makes no commit, pushes nothing and syncs nothing (D4, ruled 12-01).
- The restore manager (periodic/triggered restore when files go missing). This is open question D2, deliberately not part of the MVP.
- Comparing what is at a file's place with what the archive describes. Whatever is there is the file, unless it is a directory (D3, ruled 12-01).
- Pinning a version. A restore installs a package as its repository has it
  now, and checks out a branch as it is now — not as either was when scanned.
- Uninstalling. The archive lists what the owner installed; a restore installs
  what is missing and never removes what the archive does not mention.

## Platform support

- Linux / NixOS
- macOS — where the suite runs today.
- Windows — intended, and unproven: the library has `cmd` variants for
  `relink` and `run-command`, paths are stored `/`-separated, and nothing has
  ever run there. There is no store lock on Windows.

The built-in package manager rows follow each tool's documented output and
flags. Only Homebrew has been run against the real tool since the rows were
last changed; the container harness (`docker/integration`) is where the others
meet theirs.

## Implementation note

This spec is language-independent. The current working assumption is Rust (pending decision D1), but the data model, CLI interface, and catalog format are defined here and do not depend on the implementation language.
