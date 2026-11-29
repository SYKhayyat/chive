# Target State — chive

This document is canonical. If code disagrees with this document, the code is wrong.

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
| `not-needed` | The owner said don't bother. Safe to ignore, and safe to delete. | yes |

`needs-backup` is the resting state for anything chive cannot explain, and the
assumption is that the file matters: a package manager that was not installed to
ask, a repository git could not list, a file nothing recognises are all
statements about *chive*, not about the file. A hole is never cleanable, so a
file cannot be deleted by chive failing to understand it (D19).

The owner's mark is what moves a file between the three, and the owner can say,
for any file, exactly how to back it up (D30).

### Who may put a file in a state

| Decided by | May produce | Recorded as `decided_by` |
|------------|-------------|--------------------------|
| The owner's mark (`mark`, `unmark`, or a hand-edited catalog) | all three | `owner` |
| One of the owner's `[[rules]]` | `needs-backup`, `not-needed` | `rule` |
| A `[[backup]]` row in a declaration the owner loaded | `backed-up` | `declaration` |
| chive's own guess: a recipe from the library proposed it | `backed-up` | `chive` |
| chive: the file is provably dead | `not-needed` | `chive` |
| chive: nothing explains it | `needs-backup` | `chive` |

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

### How a state is assigned during a scan

For one path, the first of these that applies decides:

1. The path is inside an ignored directory — it is not cataloged at all.
2. The owner's newest mark for the path pins a state (D20). `backed-up` carries
   the recipe the owner gave; `needs-backup` and `not-needed` carry nothing.
   An `unmarked` or `guess-first` mark pins nothing and falls through.
3. One of the owner's rules has an opinion — the rule's state.
4. A recipe backs the file up:
   - a `[[backup]]` row in a loaded declaration names the path — that recipe,
     decided by the declaration; otherwise
   - a recipe in the library proposes itself (the ladder below) — that recipe,
     decided by chive.

   Where the owner marked the path `guess-first`, the two are asked the other
   way round (D29).
5. The file is provably dead — `not-needed`.
6. Otherwise — `needs-backup`, recorded with why each recipe that was asked
   declined.

A path the owner has spoken for — by a mark that pins a state, or by a
`[[backup]]` row — is recorded even when it is not on this machine, with
`present = false`. A recipe for a file that is not here yet is how a new machine
is planned (#45).

A scan and every verb answer "what is this path, right now" through the same
code, so a rescan never changes what a verb just wrote.

### States and `clean`

`chive clean` removes only `not-needed` files (with confirmation unless
`--force`). It can never touch `backed-up` or `needs-backup`. The set it may
remove is exactly the set the owner — or a rule they wrote — named, plus links
that are still links to nothing.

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

[files.args]
kind = "system"
manager = "dpkg"
package = "ripgrep"
```

The command is produced on the machine that restores, at restore time, from
that machine's library and against what that machine actually has (D5). The
entry above becomes `sudo apt-get install --reinstall ripgrep` on a machine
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
about = "a git repository tracks the file; cloning it, or checking the file out, puts it back"
guess = "git"                # the evidence that lets a scan propose it; absent = never guessed
args = ["repo", "file"]      # every call supplies these
optional = ["url"]
inside_root = ["repo"]       # a directory under the restore root; expands to its full path
relative = ["file"]          # a relative path: no `..`, not absolute

[[recipe.variant]]           # one way to carry it out; chosen on the target
needs = ["git"]              # programs that must be on PATH there
steps = [
    { run = ["git", "clone", "--", "{url}", "{repo}"], unless_exists = "{repo}/.git" },
    { run = ["git", "-C", "{repo}", "checkout", "HEAD", "--", "{file}"], if_still_missing = true },
]
```

Recipe fields: `name`, `about`, `guess` (`package` / `git` / `symlink`),
`args`, `optional`, `inside_root`, `relative`, `shell_args` (arguments that are
shell text), `owner_only`, `category` (what the file is when its extension does
not say), and `[[recipe.variant]]`.

Variant fields: `os` (`linux` / `macos` / `windows`; absent means any), `needs`,
`when` (argument values this variant requires), and `steps`. A step is an argv
list — there is no shell. `unless_exists` leaves a step out of the plan when
that path is already there; `if_still_missing = true` skips a step when its turn
comes if an earlier command of the same restore already put the file in place.

Tokens in a step: `{dest}` the file's place on the restoring machine, `{root}`
the directory restored into, `{home}` that machine's home, `{path}` the catalog
path, and `{<argument>}`. An argument's own value may use `{dest}`, `{root}`,
`{home}` and `{path}`.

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
install = ["sudo", "apt-get", "install", "--reinstall", "{package}"]
needs = ["sudo", "apt-get"]
```

A manager answers ownership one of three ways, or not at all:

- `probe` + `name_match` — run a command per file; the package is read out of
  what it prints.
- `owns_path` — a regex against the absolute path; nothing is run (Homebrew's
  Cellar: the formula is the directory right under it).
- `inventory` + `inventory_package` / `inventory_file` / `inventory_path` — run
  one command per scan that lists what is installed (`cargo install --list`).

`territory` is the directories a manager keeps files under; `{home}` is the home
directory. A file anywhere else is never asked about. Whether a manager's
program is on `PATH` is looked up once per scan, not once per file.

`kind` is what makes one entry restorable by a different manager. `apt`,
`pacman`, `dnf`, `apk`, `xbps` and `brew` share the kind `system`: a package one
of them found is installed by whichever of them the target has, preferring the
one that found it. `cargo` and `go` are kinds of their own — a crate name means
nothing to `apt` — so a crate is refused on a machine without `cargo` rather
than handed to another manager.

Shipped managers: `dpkg`, `pacman`, `rpm`, `dnf`, `apk`, `xbps` (Linux system
packages), `brew` (any of Homebrew's Cellars), `cargo` (`~/.cargo/bin`) and `go`
(`~/go/bin`). Nix is deliberately absent: no verb re-derives a file from a
derivation path on a fresh machine.

### The four recipes that ship (D27)

| Recipe | A scan proposes it when | Arguments | On the target |
|--------|------------------------|-----------|---------------|
| `install-package` | a manager in the library owns the file | `package`, `kind`, [`manager`] | installs the package with a manager of that kind |
| `checkout-repo` | a git work tree tracks the file | `repo`, `file`, [`url`] | clones the repository if it is not there, else checks the file out |
| `relink` | the file is a symlink whose target resolves | `target` | makes the link again |
| `run-command` | never; only the owner calls it | `command` | runs the owner's command through `sh -c` |

They are asked in that order and the first to claim a file wins. The order is
the order of the rows, so it is data too.

- **`install-package`** may be the recipe for *any* file a package owns,
  including a config file (D28): reinstalling the package is how
  `/etc/ssh/sshd_config` comes back. It restores the file as shipped; an owner
  who edited it and wants the edit marks or declares that path.
- **`checkout-repo`** records the repository relative to the scan root (`.`
  when the scanned directory is the repository), the file relative to the
  repository, and the origin URL when there is one. On a machine where the
  repository is missing it is cloned — once, however many files it holds — and
  where it is missing with no URL recorded the entry is refused in the plan. A
  repository *above* the scanned directory is not claimed: a restore could not
  put it anywhere.
- **`relink`** records the link's target as written, except that an absolute
  target inside the scanned tree is recorded as `{root}/…`, so the link points
  into the new machine's tree and not the old one's.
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
a repository holding `chive.toml`. A git declaration is cloned the first time it
is needed, into `<config-dir>/declarations/`, and read from that checkout
afterwards; `chive library fetch` updates it.

- A row in a declaration replaces a built-in row of the same name.
- **A declared recipe always beats a guessed one.** A `[[backup]]` row for a
  path outranks whatever the built-in recipes would propose for it.
- **The owner can invert that for one path:** `chive mark <path> guess-first`.
  For that path the guess is asked first, and the declaration only if nothing
  is guessed.
- The owner's own mark on a path outranks both.
- A `[[backup]]` row names one exact path, relative to the scan root, under the
  same containment rule as a catalog path.
- A declaration is the owner's word and is trusted as such, so it is loaded
  only when the owner names it. A catalog never names one to load.
- A declaration that cannot be read, or that does not check out against the
  rest of the library, stops the command. Nothing is scanned or restored with
  half a library.

## The owner's marks

Marks are entries in one ordered log, stored in the catalog with a monotonic
sequence number. The newest mark for a path governs, and a rescan never reorders
or erases the log — it reads it and re-applies it (D20).

```bash
chive mark <path> backed-up --recipe <name> [--arg <name>=<value>]...
chive mark <path> backed-up --command '<shell command>'
chive mark <path> needs-backup     # a hole, whatever chive thinks it knows
chive mark <path> not-needed       # don't bother; clean may remove it
chive mark <path> guess-first      # no state of your own: let the guess outrank a declaration here
chive unmark <path>                # take your mark back; chive works the file out again
```

`--recipe` calls any recipe in this machine's library; a recipe that is not
there, a missing argument, or an argument the recipe does not take is refused
and nothing is recorded. `--command` is short for `--recipe run-command --arg
command=…`: in it, `{dest}` is the file's place on the machine that restores
and `{root}` the directory restored into.

```bash
chive mark conf/emacs.d/init.el backed-up --command "cp ~/dotfiles/emacs.d/init.el '{dest}'"
```

A mark works on a path in any state, including one that is not on this machine
at all.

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
`link_resolves` and `package_name` (the package that owns the file, or `""`). It
returns one of `"backed-up"`, `"needs-backup"`, `"not-needed"`, or `()` for no
opinion. A rule cannot say *how*, so `"backed-up"` from a rule is recorded as a
hole of the rule's until a recipe is marked or declared for the path.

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
chive restore [<path>...] [--from <archive>] [--root <dir>] [--exclude <path>]... [--dry-run] [--yes]
```

One command takes a machine and makes it match the archive (D31). It plans
first, shows what it will do, then applies exactly that.

- **The archive** is `--from <file>`, read directly — a fresh machine needs no
  import first — or this machine's own catalog.
- **The root** is `--root <dir>`; without it, the archive's own root while that
  exists on this machine, and this machine's home when it does not (which is
  every archive that came from another machine).
- **What is restored** is every `backed-up` entry, or only the named paths,
  minus `--exclude`.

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
  - a path the owner named is a hole, is `not-needed`, or is not in the archive.

Entries that need the same command share it: one install per package, one clone
per repository, however many files each restores. Commands are ordered by
recipe — packages, then repositories, then links, then the owner's commands —
and by path within a recipe.

```
Restore plan: into /home/new, from the archive of desktop (/home/old, scanned 2026-11-28T12:00:00+00:00)

Will run 3 command(s), and up to 2 more only for a file still missing by then, to restore 4 file(s):
  1. git clone -- https://example.com/me/dotfiles.git /home/new/dotfiles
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
```

`--dry-run` stops after the plan. Otherwise chive asks `Apply this plan? [y/N]`
(`--yes` skips the question). What runs is what was shown: if the machine
changed while the question was on screen, nothing is run and chive says so.

### Applying

- Everything chive does to make room — the `backup` copy, the destination's
  directory — happens before the first command.
- The directory a file lives in is created for a recipe whose steps name
  `{dest}`. A fresh machine has none of the directories the source layout
  implies. It is not created for a recipe that does not write the file itself;
  a package manager places its own files.
- Every command is attempted unless everything it was for has already failed. A
  failure fails the files that needed that command and no others.
- A file is **restored** only if something is at its place afterwards. A
  command that exits 0 and leaves nothing there is a failure, reported with the
  path.

```
running: git clone -- https://example.com/me/dotfiles.git /home/new/dotfiles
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

### A file already in the way

Before anything runs, chive checks whether something occupies each file's
place — for **every** entry, whatever its recipe. "Occupies" is an lstat
question: a dangling symlink is a real occupant. `policy.restore.overwrite`
decides:

- `refuse` (default) — the file is left alone. D15 as written.
- `backup` — it is copied to `<dest>.chive-backup` first, then the recipe runs.
  A backup that is already there is never written over: the entry is refused.
- `overwrite` — the recipe runs with no copy kept.

Under `backup` and `overwrite`, a file in the way that is a symbolic link
leading out of the root is refused rather than written through.

## Path containment (security boundary)

A catalog is a file that may have come from anywhere — another machine, another
person. Every entry path and every mark path in a catalog is therefore
constrained, and the constraint is enforced in `Catalog` construction so an
invalid path cannot exist in memory:

- relative to the scan root — never absolute, never a drive prefix;
- `/`-separated, no empty segments, no `.` or `..` segments;
- no backslash (a backslash is a legal Unix filename character, but it is how a
  Windows-authored catalog would smuggle a second separator past a join);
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
`restore` when it would write into the archive's own root.

## Policies (config.toml)

Two judgement calls live in `config.toml`, both three-level, both defaulting to
the answer that cannot lose data. `chive config init` writes a commented
template; `chive config show` prints what is actually in effect.

```toml
[policy.restore]
# What restore does when the file it is about to rebuild is already there (D24).
#   refuse    — leave it alone. The default, and D15 as written.
#   backup    — copy the existing file to <dest>.chive-backup, then replace it.
#   overwrite — replace without asking. The escape hatch.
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

- the root does not resolve — it would otherwise scan as an empty catalog;
- the existing catalog describes a different root — a second tree needs a
  second store (`--config-dir`);
- the existing catalog cannot be read — it still holds the owner's marks, and
  a fresh catalog written over it would take every one of them.

chive's own store is never cataloged, matched by its resolved path rather than
its name.

## Categories

Each file is classified into one category by extension. Categories are flavor — they describe what a file is, not what to do with it. A category never implies a state.

| Category | Extensions |
|----------|-----------|
| `document` | pdf, doc, docx, txt, md, rtf, odt, xls, xlsx, ppt, pptx, tex |
| `image` | png, jpg, jpeg, gif, svg, webp, bmp, tiff, tif |
| `code` | rs, py, ts, js, go, cpp, c, h, java, rb, lua, sh, zsh, bash, el, nix |
| `config` | toml, yaml, yml, json, xml, conf, ini, env |
| `program` | deb, rpm, exe, appimage, snap, dmg |
| `audio` | mp3, wav, flac, aac, ogg, m4a |
| `video` | mp4, mkv, avi, webm, mov |
| `archive` | zip, tar, gz, bz2, xz, rar, 7z |
| `data` | csv, sql, db, bin, parquet |

Compound extensions: match on the last extension but special-case known compounds: `.tar.gz` → archive, `.tar.xz` → archive, `.tar.bz2` → archive, `.jpeg` → image (alias for jpg).

Where the extension says nothing, a `backed-up` file takes its recipe's
`category` if the recipe row has one (`install-package`: `program`).

## Ignore list

Directories matching these names are never scanned:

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

The ignore list is stored in the config file and is user-editable.

## Store layout

The config directory defaults to `~/.config/chive/`. It is a git-worthy directory (the versionable part).

```
~/.config/chive/
├── config.toml          # ignore list, declarations, rules, policies
├── catalog.toml         # the catalog: entries + the owner's marks (versionable)
├── library/*.toml       # the owner's own recipe, manager and [[backup]] rows
└── declarations/        # checkouts of declarations named by git URL
```

The catalog TOML is the versionable artifact *and the only store*. It is written
by `chive export`, or by `chive scan --to <path>` directly to a path the user
specifies. There is no derived index beside it (see `why.md`, "One store, not
two").

## Catalog TOML schema

```toml
[meta]
root = "/home/user"          # scan root, resolved
scanned_at = "2026-11-28T12:00:00+00:00"
host = "desktop"
next_seq = 2                 # the next mark's sequence number

# one entry per path
[[files]]
path = "dotfiles/emacs/init.el"          # relative to root
state = "backed-up"
decided_by = "chive"
recipe = "checkout-repo"
category = "code"
present = true
size = 2048
modified = "2026-08-15T10:00:00Z"

[files.args]
file = "emacs/init.el"
repo = "dotfiles"
url = "https://example.com/me/dotfiles.git"

[[files]]
path = "Documents/thesis.pdf"
state = "backed-up"
decided_by = "owner"
recipe = "run-command"
category = "document"
present = true
size = 1048576
modified = "2026-01-15T10:00:00Z"

[files.args]
command = "cp /mnt/nas/thesis.pdf '{dest}'"

[[files]]
path = "Pictures/photo.nef"
state = "needs-backup"                   # a hole
decided_by = "chive"
category = "image"
present = true
size = 25000000
modified = "2025-12-01T14:00:00Z"

[files.declined]                         # every recipe asked, and why it declined
checkout-repo = "not inside a git work tree"
install-package = "no package manager keeps files in a place like this"
relink = "not a symbolic link"

[[files]]
path = ".gtkrc-2.0"
state = "not-needed"                     # a symlink to nothing
decided_by = "chive"
present = true
size = 30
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
path = "Downloads/installer.apk"
mark = "not-needed"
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
- `category` (string) — absent when unclassified.
- `present` (boolean) — whether the path exists on the machine that wrote this
  catalog. `false` means a recipe is known for a file that is not there (#45).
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

An empty `files` or `marks` list is left out of the file rather than written as
`marks = []`, so a mark can always be added by appending a `[[marks]]` table.

Unknown keys are refused, and a state and what it carries must agree. A catalog
written by an earlier model (`verdict`, `restore_method`, `[[acts]]`) does not
load: there is no reader for it (`CLAUDE.md`, "No legacy"), and no command
overwrites a catalog it could not read.

## CLI reference

Global options: `--config-dir <dir>`, and `--declare <path-or-url>` (repeatable).

### chive scan

```bash
chive scan <path> [--to <file>] [--ignore <name>...]
```

Walks `<path>`, asks the library's recipes about each file, applies the owner's
rules and declarations, re-applies the owner's marks, and writes the catalog.
With `--to`, the catalog is also written to that path — the archive is updated
by the scan itself, not by a separate manual export (#44).

```
Scanned 8 files:
          3 backed up    (3 guessed by chive, 0 declared, 0 marked by you)
          4 need backup  (holes — `chive holes` says why)
          1 not needed   (0 marked by you, 0 by rule, 1 provably dead)
```

### chive status

```bash
chive status [--backed-up | --needs-backup | --not-needed]
```

Lists entries: state, who decided, category, path — with the recipe call under
each backed-up file.

```
not-needed   chive       -        .old-profile
backed-up    chive       -        .zshrc
    relink target={root}/dotfiles/zshrc
backed-up    owner       document Documents/thesis.pdf
    run-command command=cp /mnt/nas/thesis.pdf '{dest}'
needs-backup chive       image    Pictures/photo.nef
```

### chive holes

```bash
chive holes [--limit <n>]
```

The work list (D23): every `needs-backup` entry, largest first. It says which
recipes were considered and why each declined — first as a tally over every
hole, then under each file. A hole the owner or a rule made says that instead.

```
2 holes (244.1 KB) — these need backing up, and nothing knows how yet

Recipes considered, and why each declined:
  checkout-repo          1  inside a git work tree, but git does not track it (untracked or ignored)
                         1  not inside a git work tree
  install-package        2  no package manager keeps files in a place like this
  relink                 2  not a symbolic link

   244.1 KB  Pictures/photo.nef
             checkout-repo: not inside a git work tree
             install-package: no package manager keeps files in a place like this
             relink: not a symbolic link
        8 B  dotfiles/scratch.txt
             checkout-repo: inside a git work tree, but git does not track it (untracked or ignored)
             install-package: no package manager keeps files in a place like this
             relink: not a symbolic link

Close a hole by saying how to back the file up, or that it is not needed:
  chive mark <path> backed-up --recipe <name> --arg <name>=<value>
  chive mark <path> backed-up --command '<shell command writing {dest}>'
  chive mark <path> not-needed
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
```

### chive mark / chive unmark

```bash
chive mark <path> <backed-up|needs-backup|not-needed|guess-first> [--recipe <name>] [--arg <name>=<value>]... [--command '<shell>']
chive unmark <path>
```

Appends a mark and re-decides the path. See "The owner's marks".

```
marked: Documents/thesis.pdf — backed-up
  now backed-up, decided by owner
  run-command command=cp /mnt/nas/thesis.pdf '{dest}'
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

Removes `not-needed` files. Without `--force`, lists them and asks for
confirmation. `--dry-run` lists them and stops.

```
Would remove 2 file(s):
  .old-profile
  Downloads/installer.apk
```

### chive library

```bash
chive library [show | fetch]
```

`show` (the default) lists every recipe and manager in force, where each row
came from, and whether this machine can carry it out. `fetch` clones or updates
the declarations named by git URL.

### chive config

```bash
chive config init [--force]
chive config show
```

### chive export

```bash
chive export [--to <file>]
```

Writes the catalog as TOML, marks included. Default: `catalog.toml` in the
config directory.

### chive import

```bash
chive import [--from <file>]
```

Makes a catalog file this machine's catalog, marks included.

## Non-goals

- Byte-level recovery of deleted or unlinked file content. chive re-derives from a source, it does not recover raw bytes.
- Block/FS forensics (inode or MFT parsing) for unlinked data.
- Cloud sync of the catalog itself (user brings their own version control or storage).
- The restore manager (periodic/triggered restore when files go missing). This is open question D2, deliberately not part of the MVP.
- Deciding what "absent" means beyond "nothing is at the path" (D3, open).

## Platform support

- Linux / NixOS
- macOS
- Windows

## Implementation note

This spec is language-independent. The current working assumption is Rust (pending decision D1), but the data model, CLI interface, and catalog format are defined here and do not depend on the implementation language.
