# chive

The `home.nix` you never wrote — an imperative NixOS configuration, read back off a machine that already exists.

chive scans a machine and puts every file in one of three backup states. For a file that is backed up it keeps a *recipe*: the name of a way to get the file back, and the arguments for it. Move to a new machine — or lose files by accident — and chive rebuilds what is missing from those recipes.

It does not copy bytes anywhere. It re-derives: a package is reinstalled, a repository is checked out again, a symlink is made again. A file that is already there is never touched.

## The three states

Every file is in exactly one.

| State | Meaning | What happens to it |
|-------|---------|--------------------|
| `backed-up` | There is a recipe that rebuilds it | `restore` can put it back |
| `needs-backup` | It needs backing up, and nothing knows how — a **hole** | Never cleaned. Listed by `chive holes` |
| `not-needed` | You said don't bother | `clean` may remove it |

A file chive cannot explain is a hole, and a hole is never cleanable. chive
deleting something is always a consequence of something you said, never of chive
failing to understand a file. The one exception is a symlink that points at
nothing, which is provably dead.

## Quick start

```bash
# scan your home directory
chive scan ~/

# what is backed up, and by which recipe
chive status --backed-up

# what is not backed up yet, largest first, and why each recipe declined it
chive holes

# see what a restore would do (nothing runs)
chive restore --dry-run

# write the catalog somewhere that outlives this machine
chive export --to catalog.toml
```

## Moving to a new machine

```bash
# on the old machine (before it's gone)
chive scan ~/
chive export --to catalog.toml
# commit catalog.toml to a repo, or copy it to removable storage

# on the new machine
chive restore --from catalog.toml
```

`restore` works out a plan, shows it, and asks before running anything. The plan
lists every command in the order it will run, and every file it will *not*
restore, by name, with the reason:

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

The catalog's root is the old machine's. When that directory does not exist
here, `restore` restores into your home; `--root <dir>` puts it somewhere else.
`--dry-run` stops after the plan, `--yes` applies without asking, and naming
paths (or `--exclude <path>`) narrows it.

## Recipes

A recipe is a named, parameterised way to get a file back. The catalog stores
the recipe's **name and arguments** — never a command:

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

The command is worked out on the machine that restores, when it restores. The
entry above was scanned on Debian; on a Mac it becomes `brew reinstall ripgrep`,
and on a machine with no package manager chive knows, the plan says so before
anything runs.

chive ships four recipes:

| Recipe | Gets a file back by | A scan proposes it when |
|--------|---------------------|-------------------------|
| `install-package` | installing the package that owns it | a package manager says it owns the file |
| `checkout-repo` | cloning the repository, or checking the file out | git tracks the file |
| `relink` | making the symlink again | the file is a live symlink |
| `run-command` | running your own shell command | never — only your mark or declaration calls it |

`chive library` prints the library in force on this machine: every recipe, every
package manager, where each came from, and whether it can run here.

## Marking files

Your mark moves a file between the three states, and says exactly how to back it
up.

```bash
# backed up, by a recipe from the library
chive mark notes/todo.txt backed-up --recipe checkout-repo \
    --arg repo=notes --arg file=todo.txt --arg url=https://example.com/me/notes.git

# backed up, by your own command ({dest} is the file's place on the machine that restores)
chive mark Documents/thesis.pdf backed-up --command "cp /mnt/nas/thesis.pdf '{dest}'"

# a hole, whatever chive thinks it knows
chive mark conf/secrets.env needs-backup

# don't bother; clean may remove it
chive mark Downloads/installer.dmg not-needed

# take a mark back; chive works the file out again
chive unmark Downloads/installer.dmg
```

Marks are an ordered log in the catalog, so the last thing you said wins and a
rescan never erases it. The catalog is hand-editable, so you can also just edit
it.

## Declarations

A declaration is a TOML file — yours, or one you fetch — that adds to the
library: new recipes, new package managers, and `[[backup]]` rows that say which
recipe backs up which file.

```toml
# ~/dotfiles/chive.toml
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

Name it in `config.toml`, by path or by git URL, or pass it once with
`--declare`:

```toml
[library]
declarations = ["~/dotfiles/chive.toml", "https://example.com/me/machine.git"]
```

A declared recipe beats a guessed one: `.zshrc` above is backed up by
`from-dotfiles` whatever a scan would have guessed for it. Your own mark beats
both. To let chive's guess win for one file, `chive mark <path>
guess-first`.

A git declaration is cloned once into the store; `chive library fetch` refreshes
it. A recipe is data, not code: its steps are argument lists run without a
shell. The one recipe that takes shell text, `run-command`, can only be called
by a mark or a declaration — never by a catalog entry chive guessed — so read a
declaration you did not write before you load it.

## Cleaning

```bash
chive clean --dry-run    # what would be removed
chive clean              # confirm, then remove the files that are not needed
```

`clean` only ever touches `not-needed` files.

## Settings

```bash
chive config init     # write a commented config.toml
chive config show     # what chive is actually using
```

Two judgement calls, both three-level, both defaulting to the answer that cannot
lose data:

```toml
[policy.restore]
# refuse (default) | backup | overwrite — what to do when the file already exists
overwrite = "refuse"

[policy.catalog]
# home-only | warn (default) | any — how far outside your home a catalog's root
# may point
root_scope = "warn"
```

`root_scope` defaults to `warn` rather than `home-only` because a catalog written
on another machine names *that* machine's root, so refusing outside-home would
refuse the migration chive exists for. chive names the root when it acts on one,
which is the only moment you can notice it is wrong.

An empty, relative, or `/` root is refused regardless — no setting makes `/`
acceptable, because it would place every absolute path inside the root.

## Rules

Say what is not needed in your own words, in `config.toml`:

```toml
[[rules]]
name = "installer packages are not needed"
script = '''
  if path.ends_with(".apk") { "not-needed" } else { () }
'''
```

Rules are [Rhai](https://rhai.rs) scripts — sandboxed, no filesystem or process
access. A rule sees `path`, `size`, `extension`, `is_symlink`, `link_resolves`
and `package_name`, and returns a state or `()` for no opinion. A rule decides
before any declaration or guess.

## Categories

`document · image · code · config · program · audio · video · archive · data`

Categories say what a file is. They don't decide which state it is in.

## The catalog

The catalog is plain text (TOML) and it is the only store. It lives off-box —
committed to a repo, or on storage that survives the machine it describes.

## Commands

| Command | What it does |
|---------|-------------|
| `chive scan <path>` | Walk a directory and record which state every file is in |
| `chive status [--backed-up \| --needs-backup \| --not-needed]` | List files, their state, who decided it, and the recipe |
| `chive holes` | The holes, largest first, with why each recipe declined them |
| `chive stats` | Counts per state, holes first |
| `chive mark <path> <state>` | Say which state a file is in, and how to back it up |
| `chive unmark <path>` | Take your mark back |
| `chive restore [<path>...]` | Show the plan, ask, then rebuild what is missing |
| `chive clean [--dry-run]` | Remove the files that are not needed |
| `chive library [show \| fetch]` | Show the recipe library in force, or refresh declarations |
| `chive config init` | Write a commented `config.toml` with every setting at its default |
| `chive config show` | Print the settings actually in effect |
| `chive export [--to <file>]` | Write the catalog to a file |
| `chive import [--from <file>]` | Make a catalog file this machine's catalog |

## Building

```bash
cargo build --release
```

## Platform

Linux / NixOS · macOS · Windows

## License

MIT — see [LICENSE](LICENSE).
