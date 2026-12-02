# Why — chive

Every rule in `target-state.md` has a matching explanation here. If a rule changed, this file changed in the same commit.

## The three states, in backup language (D19, D30)

Three states cover every file without forcing false certainty.

- `backed-up` — something knows how to rebuild it.
- `needs-backup` — it needs backing up and nothing knows how yet. A hole, and
  the largest and most actionable number chive reports.
- `not-needed` — the owner said don't bother. Safe to ignore, safe to delete.

The model before D19 answered two questions with one enum, and that is where
the damage came from. "chive cannot explain this file" and "this file is safe to
delete" are unrelated claims, but `orphaned` asserted both at once — and since a
failed package probe or an unrecognised extension produced exactly that value,
chive's own blindness was recorded as permission to delete.

Three states fix it by removing the claim chive cannot make. A hole is the
resting state for anything unexplained and is never cleanable, so safety is the
*default* rather than something the owner has to remember to apply. Only
`not-needed` is cleanable, and only the owner (or a rule the owner wrote) can
produce it, apart from the one thing chive can prove.

**The names changed on 11-28 (D30), the rule did not.** `restorable` /
`unknown` / `disposable` were named from chive's side of the table: what chive
can do, what chive does not know, what chive may dispose of. The owner's
question is the other one — *is this file backed up?* — and each old name
answered it badly. `unknown` reads as "chive has not looked", when it means the
opposite: chive looked, and the file needs something chive cannot give it.
`disposable` reads as a property of the file, when it is a decision of the
owner's. `restorable` says what is possible and not that anything is in hand.
The new names say what the owner would say: it is backed up, it needs backing
up, it is not needed.

"Verdict" went with them. A verdict is handed down; a state is where a file is,
and the owner's mark is what moves it.

**Protection is not a state.** A file with no recipe is already a hole and
already untouchable, so there is no "protect" verb. A safety property that holds
by default beats one the owner must apply.

## Provably dead is the only `not-needed` chive decides by itself

If nothing automatic may produce `not-needed`, dead symlinks pile up as holes
forever. The line is drawn at *provable* — chive may put a file there only when
it can show the file already cannot do its job:

- a symlink whose target does not resolve. On a `/nix/store`-backed home
  directory this is not an edge case; a collected generation leaves dozens
  behind.

**Removed-package residue** would require remembering that a package once owned
the file. The check is easy; the memory is the problem, because "chive believes
this used to be owned" is a guess wearing a fact's clothes. **A declared
directory** needs no new mechanism: a rule matching the path prefix is the same
statement. Both are available as rules, where the owner makes the claim.

Name-based heuristics are excluded on purpose. `*.tmp`, a trailing `~` — these
are guesses about a file nobody described, and a guess that lands on "delete
this" is the failure D19 exists to remove.

A dangling symlink is `not-needed` rather than `backed-up` for a specific
reason: making the link again would faithfully make the same broken link. A
recipe that cannot produce a working file is not a recipe.

**The proof is of the moment, so `clean` asks for it again.** The catalog
records what a scan saw. `clean` used to act on that record alone: a link that
was dangling at the last scan and had since been replaced by a real file was
deleted as "provably dead", exit 0 — verified, with a file holding the word
PRECIOUS. A proof about last week's file is not a proof about today's, so chive
re-proves its own `not-needed` at the only moment that matters, the one before
the delete. An owner's or a rule's `not-needed` is not re-examined: it never
rested on evidence, so there is no evidence to have gone stale.

## A recipe is a reference, not a command (D26)

A recipe used to be one finished shell string, stored whole, per file. Three
separate problems had that one cause.

**It could not travel.** `sudo apt-get install --reinstall ripgrep` was written
into the catalog at scan time, on the machine being scanned. A catalog made on
Debian handed `apt-get` to a Mac. The whole product is a catalog that outlives
the machine it was made on, and the stored string was a fossil of that machine.

**It could not be said once.** Forty dotfiles copied out of one checkout were
forty copies of one command, and moving the checkout meant forty edits (#63).

**It made chive write shell from data it did not author.** A path, a link
target, a repository directory were spliced into a string and handed to
`sh -c` (#14). A file named with a quote in it was a command.

A reference fixes all three at once. The catalog says *which recipe* and *with
what arguments*; the recipe says how; the machine that restores produces the
command. "Install ripgrep" is the same sentence on every machine, and only the
manager differs — so the sentence is what is stored.

## Variants resolve on the target, at restore time (D5)

D5 asked "per-OS variants, or one portable form?", and neither option says who
picks. The old code picked on the source machine, at scan time — the one place
and moment that cannot know what the target has.

So variants live on the *recipe*, and the choice is made where the answer is
known: on the machine that restores, when it restores, against the programs
actually on its `PATH`. One entry per file, one recipe, many renderings. There
is no per-file `restore_method_macos`, because the file is not what varies.

**Refused in the plan, not failed afterwards.** Resolution is a pure question —
it runs nothing — so chive can ask it for every entry before the first command.
An entry whose recipe cannot be resolved here is refused in the plan, by name,
with the reason: which program is missing, which recipe this machine's library
does not have, which argument the entry lacks. The alternative is what the old
code did: print a Debian command on a Mac in the preview, run it, and report
the failure as an exit code after whatever else had already happened.

"By name" matters as much as "before". A restore that says *12 files could not
be restored* has told the owner nothing they can act on.

## The library is data

The package adapters were already data — seven rows in one file, with a
user directory to add more — and the lesson held: a manager whose output
format chive got wrong could be corrected by its owner that day, without a
release. The ladder above them was not. Which evidence produced which command
was three `if`s in the scanner, so a new kind of recipe meant a new binary.

Now the recipes are rows too, in the same files. What stays in the program is
only what cannot be data: how to gather a kind of evidence (ask a package
manager, ask git, read a link). Which recipe that evidence proposes, in what
order they are asked, what each one runs on which system — all rows.

**A later row replaces an earlier one of the same name, in place.** Appending
would make "improve" and "add" different powers, and only in the case that
matters least: an added row is reached only when the row it corrects is
*silent*, never when it is *confidently wrong* (#55). Keeping the position
means a correction cannot be outranked by the thing it corrects.

**A row that makes no sense is refused when it is read.** A step naming an
argument the recipe does not take, a manager with two ways of answering, a
regex that does not compile: each used to fail silently at the first file that
reached it, or never. A library that half-loads changes what every file
becomes, quietly.

## A package manager is a prober and a variant

A manager answers two questions — *which package owns this file* and *how is a
package installed* — and they used to be one row because the second was
rendered from the first at scan time. They are still one row, for a better
reason: they are the two halves of one recipe, on two machines. The scan half
produces `install-package` with a package name; the restore half is one of
`install-package`'s variants.

That is what makes "a new manager is a new row" true end to end. A corporate
package manager declared in one `[[manager]]` table is asked about files during
a scan and is a way to install during a restore, with no line of the program
knowing its name.

**Kinds.** A package name is only meaningful in a namespace. `ripgrep` is the
same package to `apt`, `pacman` and `brew`, so they share the kind `system` and
any of them may install what another found. A crate is not an `apt` package
even when the names collide, so `cargo` is a kind of its own, and a crate is
refused on a machine without `cargo` rather than handed to a manager that would
install something else under the same name. The manager that found the package
is tried first where the target has several of the kind: on a Linux machine
with both `apt` and Homebrew, a formula goes back through Homebrew.

The assumption inside `system` — that the name is the same across managers —
is usually true and sometimes not (`fd-find` / `fd`). It is recorded as an
assumption in D27 rather than hidden; where it fails, the owner's mark or a
declaration for that path says the right name, and both outrank the guess.

## Scanning a home directory has to find something

`chive scan ~/` is the command the README opens with, and it left a home
directory entirely in the hole state. The install recipe declared the
directories it could own — `/usr`, `/etc`, `/bin` — and a home directory has
none of them, so the one recipe that mattered most never fired on the default
command.

Two things were missing, and both are data now. The managers that keep files
*in* a home directory were not in the library at all — `cargo` installs into
`~/.cargo/bin`, `go` into `~/go/bin`, Homebrew on Linux into `~/.linuxbrew` —
and a territory could not say "under the home directory", because it was a list
of absolute system prefixes. `{home}` in a territory fixes the second; rows for
those managers fix the first, and anyone can add the next one.

**A territory is the directory, not its name anywhere in the path.** The old
prefilter matched `/bin` wherever a `bin` component appeared, so that tests
scanning a scratch home could reach files "owned" by `dpkg`. On a real home that
meant a `dpkg -S` process for every file under every `bin/`, `lib/` and `opt/`
directory of every project — and, once holes started saying who declined them,
the wrong answer: "dpkg could own a file here" about `~/go/bin/tool`. A manager
owns what is under its directories; the tests that needed the loose match now
declare a manager whose territory is under the home they scan.

## The order recipes are asked in

Package ownership is asked first because it is the most portable answer: a
package manager knows where a file goes on any machine. Git is second because
it is common for config and code and exact. A symlink is third because it is
self-describing and says the least.

The order matters: a file a package owns that also sits in a git repository
should be rebuilt by installing the package (portable) rather than by checking
out a repository that must first exist. The order was once reversed in code
("symlink first, because it's cheap", #12): the price of a probe is not the
price of a recipe. It is now the order of the rows in the library, pinned by
`the_ladder_is_the_order_of_the_rows`.

## Four recipes ship (D27)

`install-package`, `checkout-repo` and `relink` are the three classes of file
chive has ever been able to claim by itself. The fourth, `run-command`, is what
the three states need that no guess provides: the owner saying exactly how.

`run-command` is a recipe rather than a special case for a reason. If the
owner's command were a second kind of thing in the catalog, every reader of the
catalog would need two code paths, and the trust question — *who may make chive
run shell?* — would have no single place to be asked. As a recipe it is one row
with `owner_only = true`, and the question is asked where every other recipe is
resolved: an entry that says chive decided it and calls `run-command` is
refused. A scan can never produce shell.

**`checkout-repo` clones.** The old recipe was `git checkout HEAD -- <file>`
in a repository that had to exist already — which, on the fresh machine a
restore is for, it does not. The repository's origin was recorded and never
used. Cloning is the recipe; checking one file out of a repository that is
already there is the fallback for the other case, a file lost on a machine that
still has the checkout.

**A repository above the scanned directory is declined.** It used to get an
absolute, "honestly machine-bound" recipe. A catalog no longer has a place for
a machine-bound recipe — every argument is resolved on the target — and a
restore could not put that repository anywhere under its root. The hole says
so, which tells the owner what to do: scan from the repository.

## `install-package` may cover a config file a package owns (D28)

Reinstalling the package is exactly how `/etc/ssh/sshd_config` comes back, and
refusing to say so would make `chive scan /etc` a list of holes on every machine
that is not NixOS.

It restores the file *as shipped*. That is the honest limit, and it is the
owner's to lift: a mark or a declaration for the path outranks the guess, and
says where the edited copy lives.

It was not honest enough. An `sshd_config` the owner had edited was reported
backed up, and what a restore would have brought back was the vendor's file.
Where a manager can say which of its files no longer match what it shipped
(`changed`), the edited one is a hole (D32). `dpkg --verify` and `rpm -V` both
print one line per file that fails a check; only a content mismatch counts — a
changed timestamp is not an edit. Managers without such a command keep the
claim, because the alternative is to call every package file on those systems
a hole.

The category follows the same honesty. The old code let the manager's name
decide — anything `dpkg` owned was a `program` — which labelled every package's
config file a program. The extension is asked first; the recipe's `category`
fills in only where the extension says nothing, which is the extensionless
binary it was meant for.

## A declaration outranks a guess (D29)

chive infers a machine. A declaration was written on purpose, and that is the
whole argument for its rank: it is the owner's written word about how a file is
backed up, and D16 already says the owner's word overrules inference.

It is also what a guess cannot be — portable by construction. A declaration was
not scraped off a machine that happened to be Debian, and it is not keyed to
one machine's file list, so a path it names is backed up before the file exists
anywhere (#45).

**Invertible per path, by a mark.** A declaration is written for many machines;
one of them will have a file for which the local guess is better. The inversion
is the owner's word about one path on one machine, so it is a mark — it lives
in the catalog with everything else the owner said, and a rescan re-applies it.
A setting in `config.toml` would stay behind with the old machine, which is the
reason D20 gives for keeping marks out of config in the first place.

**By path or by git URL.** A recipe library the owner can extend and share is
only useful where it can be kept: in a repository. A git declaration is cloned
once into the store and read from there; a command never pulls on its own,
because a library that changes underneath a scan changes what files become
without anyone having asked.

**Whoever clones it holds the store (D49).** The first command to need a
declaration clones it, and that may be a command that otherwise only reads:
`library show`, or `restore --dry-run` on a new machine, where the store
arrived without its checkouts. The lock D41 gave the store goes with the
write, not with the command's name, so it is taken where the clone is decided
and a later command cannot forget it. Refusing to clone from a command that
reads was the other answer. It would have made the first thing an owner runs
on a new machine fail until they ran a command they had never needed.

**A declaration that cannot be read stops the command.** Skipping it would turn
every file it backs up into a guess or a hole, silently, and the next `clean` or
`restore` would act on that.

**The catalog never names a declaration to load.** A declaration can define a
recipe that runs anything. It is trusted as the owner's word, so it must be the
owner who names it — on this machine, in config or on the command line — and
not a file that arrived from somewhere.

**A row names a file or a folder, never a pattern.** A row for a folder is the
same statement as a mark on one (D43): this is the recipe of every file in it.
A pattern is a different statement — which files by name, where a folder says
which files by place — and nothing has needed it.

## Commands are argv, never shell; arguments are untrusted

A catalog is data from outside the machine, and its arguments end up in
commands. Running argv lists removes the largest class of problem outright:
there is no quoting to get wrong, because nothing is quoted. A repository named
`$(rm -rf ~)` is a directory name.

What is left is the smaller class, where a well-formed argument still does
harm:

- **An argument that is a path can point out of the root.** `repo = "../.."`
  would send a clone anywhere. A recipe declares which arguments are
  directories under the root, and they are held to the rule entry paths are
  held to.
- **An argument can pose as an option.** `package = "-o APT::…"` is one argv
  element and `apt-get` still reads it as a flag. An argument may not begin
  with `-` where it would start an element, and the built-in `git` and `ln` steps
  also put `--` before the arguments they take from a catalog.
- **The owner's command is shell by definition**, and `{dest}` is spliced into
  it as text. chive cannot know whether the owner wrote `'{dest}'` or
  `"{dest}"` or neither, so a path holding a character the shell acts on is
  refused rather than spliced. It costs the owner a recipe for a file named
  `it's.txt`; it is the only place a file name could become a command.

## Path containment

A catalog path is data from outside the machine — it arrives by `import` or
`restore --from`, and `restore` and `clean` act on it with real filesystem
writes and deletes. An unvalidated `root.join(path)` is a stranger's
instruction to write outside everything chive owns: `../..` in a crafted
catalog is all it takes (#17). The rule is enforced once, at `Catalog`
construction, so no invalid path can exist in memory; restore and clean
re-check containment as defense in depth. Failing closed at the boundary beats
scrubbing paths mid-flight, because a half-sanitized traversal is the bug that
comes back.

## Containment is about the filesystem, not the spelling

`starts_with` compares strings, so it cannot see a symlink under the scan root —
and every subsequent filesystem call follows one. A real home is full of
symlinks, and on a `/nix/store`-backed home it is the normal case.

The re-check resolves the directories leading to the entry and leaves the entry
itself as written. The entry is the thing a restore creates or a clean removes:
resolving it would check where a link *points* and then act on the link, or —
as the code did until 11-28 — hand the link's target to whatever came next.

**The check has to be able to refuse.** `restore` computed the resolved path
and, when the check failed, fell back to the unchecked one and carried on, under
a comment saying a plan that cannot be built is not silently dropped. Verified:
a recipe for `link/new.txt`, with `link` pointing out of the root, wrote
`new.txt` outside it and exited 0. A defense in depth that falls back to no
defense is not one. The entry is now refused in the plan, by name.

**Both sides are resolved the same way.** The root may not exist yet — a
restore into a new directory — and the old code resolved the path through its
existing ancestors but took the root as typed. Below a symlinked directory
(`/tmp` on macOS) every path then resolved "outside" its own root.

**"Outside your home" is the same question (D48).** It was the one check left
that compared spellings. A scan records its root resolved, and `$HOME` was
taken as written, so on a machine whose home is reached through a link the
owner's own catalog was "outside your home": named at every import, and
refused under `home-only`, the setting an owner chooses to be safe. The same
comparison called a link in the home that leads out of it "inside". Both are
resolved now, as far as they exist here; what does not exist here is compared
as text, with its `..` folded first, because a catalog from another machine
names a root this one has never had.

`clean` refuses the whole run rather than skipping the entries it may not
touch: a containment failure that exits 0 having removed something else is the
failure the rule exists to prevent.

`meta.root` is the anchor all of this is relative to. Empty, relative and `/`
are refused at construction: no setting turns those off, because they are a
malformed catalog rather than a judgement call. Whether an absolute root
outside your home is acceptable *is* a judgement call (D25), and it is asked
wherever a catalog from elsewhere is about to decide where chive writes — at
`import`, and at `restore` when the root is the archive's own.

## Catalog root, {dest} and {root}

The catalog stores relative paths so it describes any machine. A recipe still
has to know where to write on the target, so `{dest}` (the file's place) and
`{root}` (the directory restored into) are filled in at restore time. The root
is supplied then, not baked into the catalog, because the same catalog describes
machines with different home directories.

The scan root is recorded resolved. Recording what the owner typed meant every
later command resolved `.` against whatever directory it happened to run in
(#34).

## Recipes never embed the source machine's layout

An absolute path in an argument is a fossil of wherever the catalog was born
(#28): it can only fail on machine B — or, worse, succeed against an unrelated
directory that happens to sit at that path. So `checkout-repo` records the
repository relative to the scan root, and `relink` records an absolute target
inside the scanned tree as `{root}/…`. The second was missing: a restored
`~/.zshrc` pointed at `/home/old-user/dotfiles/zshrc` on a machine that had no
such user. A target outside the scanned tree is recorded as written — `/bin/sh`
is where it is on any machine.

## The owner's marks are one ordered log (D20)

#43 was a data-loss chain assembled from two independent mistakes. Mark a file
protected → rescan → the mark is gone → an older recipe re-applies → `clean`
deletes it. Owner intent was modelled as mutable state *of the scan* rather
than as a durable record the scan *reads*.

The log fixes both halves at once. Every mark is an entry with a monotonic
sequence number in the catalog. The newest for a path governs, so "the last
thing I said wins" is the whole precedence rule. And a rescan reads the log and
re-applies it, so it cannot erase or reorder a mark: the scanner is downstream
of the record, not upstream of it.

The log lives in the catalog rather than in `config.toml` because the catalog
is the file that travels. A mark kept in config stays behind with the old
machine.

`unmark` needs no rule of its own. It hands the path back, and working a path
out already says what it says: a recipe claims it, or it is a hole.

**A scan never replaces a catalog it cannot read.** "A rescan cannot erase a
mark" had one hole. A scan loaded the existing catalog to read its marks, and
treated a catalog that failed to parse exactly like no catalog: it started from
an empty log and wrote a fresh catalog over the old one, exit 0. Verified with a
catalog whose keys had been renamed — which is what every existing catalog
became the moment this change renamed them. An unreadable catalog still holds
the owner's marks; "I cannot read this" and "there is nothing here" must not be
the same answer. The scan refuses, and the file is left exactly as it was.

## Who decided, in one field

There were two tags: `source` (who supplied the recipe: `verified` or
`user_supplied`) and `verdict_source` (who decided the verdict). With a recipe
present the first was implied by the second, and "verified" claimed more than a
probe's guess deserves. `decided_by` says it once: `chive` guessed, a `rule`
decided, a `declaration` declared, the `owner` marked.

## Owner decisions hold; chive's own are decided again

For chive's own guesses the asymmetry is load-bearing in one direction: a scan
that decides again can **retract**. A dangling symlink gets repointed; the next
scan sees a resolving link and it is `backed-up` by `relink`. If chive's own
decisions were held, that stale `not-needed` would outrank the fresh evidence
and `clean` would delete a link the owner had just repaired.

A rule's decision and a declaration's hold for the opposite reason: they are
the owner's policy, so chive does not second-guess them — but editing or
removing the rule or the declaration withdraws them, which is the escape hatch
chive's own guesses do not need.

No setting makes a guess of chive's stand (D51). The register once said one
could, and called it a footgun in the same sentence. It was never built. An
owner who wants a folder left as it is says so with a mark on the folder,
which is in the catalog, names who decided, and can be taken back.

## Marks are conveniences, the catalog is the interface

The TOML is hand-editable and a mark written by hand is exactly as valid as one
written by a verb: append a `[[marks]]` table with a higher `seq`.

This is not a nicety. The archive is committed to a repo, so the owner will
eventually want to move a decision in a diff, drop a hundred marks that no
longer matter, or script a batch — and a format only reachable through a CLI
cannot be reviewed in a diff.

That is also why an empty list is left out of the file. Serialised as
`marks = []`, it made the promise false: a `[[marks]]` table cannot follow a key
of the same name, so the first hand-written mark in a fresh catalog was a parse
error.

## `mark` and `unmark`

`teach`, `dispose` and `withdraw` were three verbs for one act — the owner
saying which state a file is in — named after what chive would do about it.
`mark <path> <state>` is the act, named for what the owner does, and it takes
the state as a word so that the three states are the three things one can say.

`mark … needs-backup` is new, and it is the missing third: the owner could say
"backed up this way" and "not needed", but not "your guess is wrong, this is a
hole". A file a package owns that the owner has edited beyond recognition is
exactly that.

## Rules are the owner's policy, in a sandboxed language

A rule is how the owner states a policy once ("`.apk` files are not needed")
instead of marking three thousand files. The old heuristic did this by guessing
from filenames; a rule is a claim the owner makes about their own machine.

The language choice is constrained by what chive ships: a **musl-static**
binary. Embedded Python requires glibc's `libpython`; Rhai is pure Rust. Rhai
is also sandboxed, with no filesystem or process access. Rules are a decision
surface, not an execution surface — which is why a rule cannot supply a recipe.

A rule that returned `"backed-up"` used to be recorded as a hole, which had a
perverse result: a rule calling a git-tracked file backed up turned a file
chive could rebuild into one it said it could not. It is an error now (D34).
What a rule can say is what an owner can say without saying how: this needs
backing up, this does not, this may be deleted.

`extension` is one word with one meaning (D50). A category is read from the
extension, and a rule is shown it, and for a while those were two readings:
the rule's took what follows the last dot of the whole path, so a file with
no extension in a folder called `proj.d` had the extension `d/readme`, and
`.bashrc` had `bashrc` where the category said it had none. A rule written
from the document's definition did not match the files the document said it
would. Both now ask one function. A rule that means a dot-file by name has
`path` for that.

The fact a rule uses to ask about the owning package is `package_name`.
`package` is a reserved word in Rhai, so the fact the spec had promised under
that name could not appear in a rule that compiled; nothing had tried.

## The archive is the product (D18)

chive's value is answering "what can I rebuild, and how" on a machine that is
not the one it was born on. Cleaning is a *consumer* of a state, not a reason
for one: the only thing that makes a file cleanable is a judgement someone
made, and that is the judgement the archive is built to record.

So the read path follows the product: `holes` lists the backlog largest-first,
and `stats` leads with the hole count because it is the only number on that
screen the owner can do something about.

## A hole says who declined it

A hole is a file the archive cannot rebuild. Naming it makes it a task with a
closing action rather than a status to be tolerated.

But "no recipe claimed this" is only useful if chive says which recipes it
considered and why each one declined. *Not inside a git work tree* and *inside
one, but git does not track it* are different tasks — the second is one
`git add` away from being backed up. *No package manager keeps files here* and
*cargo could own this, but is not installed to ask* are different again. Without
the reasons a hole is a shrug, and `chive scan ~/` produced a shrug at scale.

The reasons are recorded in the catalog, not recomputed by `holes`, because
they are what the scan saw — and the catalog is read on machines that could not
recompute them.

This is not `not_restorable_reason` coming back. That column was in the model,
both schemas and the spec, and every construction site wrote `None`: a claim
the schema made and the code did not keep. `declined` is written by the same
code that makes the decision, from each recipe's own answer, so it cannot be
empty where a recipe was asked.

## Package managers are read by what they actually print

A regex written against imagined output is a bug that only a real machine can
catch (#24: apk's output is path-first, xbps's `-f` lists a package's files
instead of answering ownership, rpm glued the version into the name). Three
disciplines keep the rows honest:

- **Ask the tool for the exact answer when it can give one.** rpm and dnf take
  `--queryformat %{NAME}` and print the bare package name.
- **Anchor on the documented shape when it can't.**
- **Trim before matching.** Probe answers end with a newline; a line-anchored
  regex is written against the line.

The `cargo` and `go` rows were written against the real tools' output (cargo
1.100, go 1.27) and say what they deliberately do not match: a crate installed
from a path or a git URL, and a binary built from a local checkout. Nothing can
install either by name, so claiming them would put a command in a plan that can
only fail.

A probe that answers something no verb can restore from is worse than no
probe: the nix adapter named a `.drv` path that exists only in the source
machine's store, so nix is absent and its files fall through honestly.

## Managers and repositories are asked as little as possible

Each manager used to be asked `--version` per file to learn whether it existed
(#20), then its ownership question twice per file (#50). Whether a program is
on `PATH` is now a lookup of `PATH`, done once per scan — running a program to
learn that it exists runs it, and some answer slowly.

Git was the remaining per-file process: `git ls-files --error-unmatch` and
`git remote get-url` for every file of every checkout. A home directory holds
whole repositories, so that was the difference between a scan that finishes and
one nobody waits for. Git is asked once per work tree — what it tracks and
where its origin is — and every file in it is answered from that.

## One restore command: plan, then apply (D31)

Restoring is the product, and a restore is an act that should always be seen
before it happens. There were three verbs for it — `import`, `plan restore`,
`restore` — and the preview was a separate command the owner had to remember to
run, printing commands that might not be the ones `restore` then ran.

One command does both, in that order, and the plan is not advice: it is the
list that gets executed. If the owner takes ten minutes to answer and the
machine changed underneath, the plan is no longer the plan, and chive runs
nothing rather than something nobody saw.

**Shared commands.** Three hundred files of one repository were three hundred
`git checkout` processes; three files of one package were three installs. The
plan is a list of *commands*, each with the files it restores, so one clone and
one install are what the owner sees and what runs.

**`if_still_missing` is said by the step, not inferred.** After a clone, the
per-file checkouts have nothing left to do. Skipping "any step whose file
already appeared" would have handled that and broken every recipe with two real
steps — fetch, then make executable — where the file appearing after the first
step is the point. So the step that is only a fallback says so in its row, and
every other step runs.

**A named path that cannot be rebuilt is refused by name.** `restore <a hole>`
used to select nothing, do nothing and exit 0.

## Failure is visible in the exit status

`chive restore` is run by scripts and by people; both read the exit code as the
claim "everything I asked for happened." A run that restored nine files and
failed on the tenth must not exit 0 (#18). Every file is still attempted and
reported, but the final status carries the worst outcome: 1 for a command that
failed, 3 for an entry that was refused. `clean` obeys the same rule.

## A question nobody answers is not a no (D47)

chive asks before it removes, rebuilds, or runs shell text it was handed. An
answer of no is the owner deciding, and a command that did what its owner
decided has succeeded. Standard input that ends without a word is something
else: a job with no terminal, a pipe that closed. Nobody decided anything.

`restore` and `import` told the two apart from D39 on. `clean` did not: with
nobody there it printed `nothing removed` and exited 0, so a nightly job
written without `--force` would report success every night and remove
nothing. The exit code is the claim "what I asked for happened, or I decided
against it", and neither is true of it.

The rule is about being asked, so it is one function's and not one command's:
whatever chive asks, silence is never a yes and never a success, and the
message names the flag that would have answered, which is not the same flag
for every command.

chive reads the answer and does not ask whether there is a terminal. A script
that pipes an answer in has answered.

## A restore that produced nothing is a failure

`restored:` used to mean "the command exited 0". `true` is a command that exits
0. A file is restored only if something is at its place afterwards; otherwise
the entry failed, and the message names the path.

## Restore creates the destination's directory

A catalog from machine A records `conf/emacs.d/init.el`; machine B has never
heard of `conf/emacs.d/`. Without it, every recipe that writes into a nested
path fails on exactly the machine a restore is for (#26). chive creates the
directory for a recipe whose steps name `{dest}` — the ones that write the file
themselves — and not for the others: a package manager places its own files,
and a clone makes its own tree.

## A file in the way, and what happens to it (D15, D24)

Refusing to overwrite an existing file is the line between "reconstruct" and
"overwrite". The check applies to **every** entry: it was once a substring test
for `{dest}` in the recipe, which left every git-tracked file unprotected.

"In the way" is an lstat question, not an `exists()` question: a dangling
symlink is a real occupant (#21). The gap between the check and the command's
own write is inherent to running a command — chive cannot make it atomic — so
the rule is checked at the last moment chive controls.

What happens when a file *is* there is the owner's call, three levels rather
than a bool so the escape hatch is named, and the strict one is the default.

**What is in the way is moved, not copied or written over (D39).** The plan
used to say a file "will be replaced" and then run the recipe with the file
still there. That works for a command that overwrites, and for nothing else:
`ln -s` fails with "File exists", `git clone` refuses a directory that is not
empty, and into a directory `ln` quietly makes its link *inside* it. Under
`backup` the failure left a copy at `<dest>.chive-backup` beside an untouched
original — and the next restore then refused because a backup was there.
Moving the occupant first gives every recipe the same clear place to write,
whatever it runs. It also means there is something to put back: a recipe that
fails gets what it displaced returned, so a restore that did not work costs
nothing.

**A backup is never written over.** A second restore found the *restored* file
in the way and put that over the backup — destroying the only copy of what had
been there before, exit 0. The setting whose whole purpose is to keep the
original lost it on the second use. A backup already at that name stops the
entry in the plan. The same holds for what an interrupted `overwrite` set
aside.

**A directory is never deleted.** `overwrite` means "replace the file", and a
directory is not a file. It is refused there, and moved aside whole under
`backup`.

**A link is never written through.** A link in the way is moved like anything
else, so nothing follows it. Where the occupant is left in place — a package
manager replacing its own files — a link leading out of the root is still
refused: that is the containment boundary again, one component later.

## Clean semantics

`clean` removes only what is `not-needed` *and removable*, and that is
structural: nothing automatic is cleanable except what is provably dead *now*.
Confirmation is required unless `--force` (D10): an action that deletes is
previewed and confirmed.

## Not needed is not the same as delete it (D33)

The third state is "the owner said don't bother". That is a statement about
backing up. `clean` read it as permission to delete.

On a developer's machine the difference is the whole product. A scan of one
real work tree found 237,673 files and 168,664 holes; nearly all of them were
things a repository ignores — virtual environments, caches, build output.
Nobody wants those backed up, and nobody wants them deleted: they are the
working state of every project on the machine. With one word for both, the
only way to get the hole count down to the files that matter was to arm
`clean` against a quarter of a million files that must stay.

So deleting is said separately. `removable` is not a fourth state — "is this
backed up?" has the same answer either way — it is the second sentence, and
only a `not-needed` file can carry it. D19 comes out stronger: chive deleting a
file now takes the owner having said *delete*, not merely *don't bother*.

## A folder speaks for what is in it (D35)

`chive mark Downloads not-needed` is what anyone would type, and it was
accepted, recorded an entry for the directory, and changed nothing for the
files in it. The folder is how people think about `.venv`, `Downloads`,
`node_modules`; marking 30,000 files one at a time is not a workflow.

The mark is stored once, on the folder, and applied to each file in it by the
same code that applies any mark, so a file that turns up later is covered and
the catalog never carries a directory as if it were a file. Deepest wins
because that is the only reading that lets "this folder, except that file" be
said at all.

A recipe on a folder was refused here rather than guessed, because one recipe
standing for a tree needs an answer to what `{dest}` means there. D43 is that
answer.

## A recipe for a folder is each file's recipe (D43)

The owner of three hundred files copied from a NAS had two choices: three
hundred marks, or three hundred holes. A folder is how that tree is thought
of, and D35 already let a folder carry a state. Refusing it a recipe left the
one statement the product exists for — *this is how it comes back* — as the
only one that could not be said once.

**`{dest}` keeps one meaning.** The other answer made `{dest}` the folder
wherever the recipe was said of a folder. Then the same recipe means two
things depending on where it was said; a recipe written per file cannot be
given to a folder; every entry needs a field naming the folder its recipe came
from; and "what is in the way" becomes a directory. With `{dest}` always the
file's place the catalog is unchanged and so is `restore`, which only ever
sees files with recipe calls.

**Running once was already there.** A plan runs a command once however many
files need it — that is why one clone restores a repository (D31). A folder's
recipe that does not name the file comes out as the same command for every
file in the folder, so the rule that was there runs it once. "The folder's
recipe runs once" did not have to be built. It had to be noticed.

**`mark` says how often the recipe will run**, because the difference is one
token and the wrong one is expensive: a command that makes the whole tree,
written with `{dest}`, runs once per file, each time aimed at a file's path.
chive cannot know which the owner meant. It can say what it will do, and the
plan shows every command before any of them runs.

**The owner's word, not evidence.** A file that turns up in the folder later
is called backed up, and nothing checked. That is what an owner's mark has
always been: chive's own guess must show the file would come back (D32), the
owner may simply say so (D16), and `restore` reports any file its recipe did
not make. Covering later files is also what keeps the mark one line. Writing
one mark per file at the moment the folder is marked is the three hundred
lines again.

**A folder that is gone is known by what it owed.** A path that is not on the
machine cannot be asked whether it is a file or a folder. While the catalog
owes files below it, it was a folder, and those files stay owed by its recipe
— the lost folder is the case the archive is for (D38). With nothing known
below it, it is one file's, which is what a mark on an absent path has always
meant (#45).

**`guess-first` came with it.** It was refused on a folder for the reason a
recipe was. Once a `[[backup]]` row can back up a folder, the owner needs to
be able to say "here, ask the guess first" about the same folder, or the
inversion D29 promises could only be said file by file.

## A path is the path on disk (D36)

Paths were read against the scan root wherever chive ran. Standing in
`~/Downloads` and marking `installer.dmg` marked `~/installer.dmg` — a
different file, or no file — and said it had worked. With `not-needed`, a path
read against the wrong directory is a deletion of the wrong file. Every other
command on the machine reads a path as "absolute, or from here"; chive does
too, and refuses a path that lands outside the directory the catalog describes.

## "Backed up" has to be true (D32)

The states were renamed so that the owner could read them as answers to "is
this backed up?". Then the answer has to be right. "Git tracks it" is weaker
than "a clone brings this file back": a repository with no remote cannot be
cloned anywhere; a commit that was never pushed is on this disk and nowhere
else; a file on a branch a clone does not check out is not in the clone; an
edit that was never committed is in no commit at all. Each of those was
reported as backed up, and each is exactly the file a person loses with the
machine.

The claim is therefore made against what the remote is known to hold: the
branch this work tree follows, as last pushed. The recipe records that branch
and clones it, so the claim and the restore agree. Git is asked a fixed
handful of questions per repository, not per file.

Telling *ignored* from *untracked* costs one more of those questions and is
worth it: an untracked file is new work, which is the most valuable kind of
hole; an ignored file is usually derived, and occasionally a secret. A rule can
tell them apart, which is what makes D33 usable in one line.

## A scan accounts for what it meets (D37)

"Every file ends in a state" was not true, and where it was not, nothing said
so: a directory the scan could not read, a name with a backslash in it, a name
that is not UTF-8 all vanished with exit 0. A hole count that silently leaves
files out is worse than no count. What cannot be put in a state is recorded
with the reason and shown wherever holes are counted.

The backslash case was a bug with a rule behind it. The scanner rewrote every
backslash to `/` — right on Windows, where it is the separator, and on Unix a
different file's path. The containment rule forbade backslashes outright, so a
Unix file with one could not be cataloged at all. The property the rule
protects is that no path climbs out on *either* kind of machine, so that is
what is checked: the segments are validated under both readings.

The ignore list is said out loud for the same reason. `build`, `dist` and
`target` are names people also give to directories of real work.

## What goes missing is what the archive is for (D38)

A scan rewrote the catalog from what was on disk. A file deleted by accident
was therefore forgotten by the next scan, and a restore after that could only
say "not in this archive". The product's own description — "lose files by
accident, and chive rebuilds what is missing" — held only for an owner who
never scanned twice.

A backed-up entry outlives its file. What keeps this from filling the catalog
with ghosts is that the evidence is asked again: a file removed from the
repository is no longer in the pushed branch, so it is dropped, while a file
merely deleted from the work tree still is, so it is kept. A link cannot be
asked about once it is gone, so what was recorded stands until the owner says
`--forget-missing`.

The same reasoning is why a link is not "provably dead" while the catalog can
rebuild what it points at. Its target was lost; calling the link dead — and
removable — would turn one accident into two.

## Whose word a catalog is (D40)

`run-command` was "only ever the owner's to call", enforced by reading
`decided_by` — out of the catalog being restored. A catalog from anywhere can
say `decided_by = "owner"`. The guard stopped a scan's own guess from calling
shell, which matters, and stopped nothing a person wrote on purpose.

The distinction that is real is between the catalog this machine's owner built
here and a file named on the command line. For the second, a yes to the plan
is not a yes to shell text: it is asked for by name. That does not make an
archive safe — a package name is as good as a command, to someone who controls
a package — and the spec says so rather than implying a sandbox.

## Commands run where a person can see and answer them (D39)

A restore ran each command with no input and kept its output for the failure
message. A package manager that asks "Proceed? [Y/n]" got end-of-file; one that
needs a password asked nobody. The plan has already been approved by then, so
the built-in rows pass each manager's own "assume yes" — and the terminal is
attached anyway, because a password is not something a flag can supply.

`sudo` was spelled into each row. A row now says the command changes the
system, and chive adds `sudo` only where it is not already root: a container
is root and has no `sudo`.

`repair` exists because "install" and "put this file back" are different
requests to most managers. `dnf install` on an installed package does nothing;
`dnf reinstall` on a package that is not installed fails. A new machine needs
the first and a damaged one needs the second, so the row carries both and the
second runs only if the file is still missing.

## What was installed is part of the machine (D42)

chive called itself the `home.nix` nobody wrote, and a `home.nix` is first of
all a list of packages. A scan of `~/` could not see one: system packages live
in `/usr`, `/opt/homebrew`, somewhere that is not the home. Scanning those
trees into further stores records every file a package owns, which is the
wrong shape for the question — the owner did not install ten thousand files,
they installed forty packages.

So the managers are asked what was installed *on purpose*. Each has a command
for exactly that (`apt-mark showmanual`, `pacman -Qqe`, `brew leaves`), because
each needs the distinction itself, to know what an autoremove may take.
Dependencies are left out on purpose: they are the manager's business, and
recording them would pin the old machine's dependency tree onto the new one.

A package is not given a state. The three states answer "is this file backed
up?", and a package is not a file the archive could fail to rebuild: it is in
the list or it is not.

A manager that is installed and cannot produce its list is named, because the
first real machine this ran on had exactly that — a Homebrew owned by another
user — and "no packages recorded" would have read as "nothing was installed".

## The catalog follows its owner (D41)

The marks are the one thing in the catalog nobody can regenerate. A scan had
been taught not to write over a catalog it could not read; `import` still
replaced a perfectly good one without a word. And on a new machine the
imported catalog named the old machine's home, so every later scan was refused
as "a different tree" — the marks could reach the new machine and never be
used there. `--adopt` says "this is where that tree lives now", and is refused
while the old tree is still on the machine, which is the case the refusal was
written for.

A declaration's name is recorded on the entries it decides because the other
machine otherwise has nothing to go on: "no recipe named `from-nas`" does not
say where `from-nas` was defined. A pin exists because a declaration is code
in every sense that matters.

## Categories as extension lists

A file's category is read from its name, and chive does not open a file to
say what it is (D7, ruled 12-01). A category decides nothing: no rule reads it
and no recipe is chosen by it, so what matters is that the word is honest and
the same everywhere. The archive speaks of files that are not there — one that
has gone missing, one on the machine that restores — and a name is all those
have. Reading the bytes would give a file one kind of category while it is
there and another when it is not. The name is also what the owner reads on the
same row.

A name speaks through its extension only. A file whose whole name is a word
from the table is a file called that: a binary called `sh` is not shell
source, and for a while it was listed as `code`. The dot a dot-file begins
with is how its name is spelled, not the start of an extension, so `.bashrc`
has none; but `.tmux.conf` ends in one like any other file, and a home
directory is full of those.

Where the name says nothing, the recipe that backs the file up may say what it
is, and it does not matter who chose the recipe. A file a package owns is a
program whether chive found that out or the owner said so.

Compound extensions (`.tar.gz`) are special-cased because the last-extension
rule gets them wrong.

Camera raw formats (`nef`, `arw`, `cr2`, `dng`, `orf`, `raw`) are images. A raw
photograph is the file this project keeps reaching for when it needs an example
of something nothing can rebuild, and a hole listed with no category reads as a
file chive did not recognise. `zst` sits beside `gz` and `xz` because it is the
same thing, newer.

The table in `target-state.md` and the list in the code are one list written
twice, and they had drifted by seven extensions with nothing to notice. A test
now reads the table and compares it with the code in both directions.

## One store, not two

The TOML file is the versionable artifact meant to be committed off-box, and it
is the only store. A derived SQLite index stood beside it and was written on
every save — and read by nothing. An index can only pay off by avoiding the
*parse*, and D9 forbids avoiding the parse — that is what stops a stale index
impersonating a deleted catalog (#22). Every command reparses the TOML. Delete
the truth and chive says so (exit 4).

What that costs, measured on 237,673 files (a release build, an M-series
laptop): the catalog is 104 MB; a scan takes 12 s, of which reading and writing
the file is a small part; `status` takes 1.1 s; one `mark` — read, re-decide a
path, write — takes 2.8 s. That is acceptable at this size and would not be at
ten times it. The bulk of the file is the decline reasons, repeated on every
hole. Nothing has been done about it: the fix is a change to the one store
(D9), and the number worth acting on is a real home directory's, not a
guess.

## The archive is the store (D4)

"Off the machine" was once a second file. `export --to` wrote the catalog
somewhere the owner would commit, and every `mark` after that changed the
store and left the committed file behind without a word (#44). The obvious
repair is to have chive keep the second file current, and it was built to see:
then a mark written by hand in the committed file — which this document
promises is as good as any other — is erased by the next command, because the
store is still what is read. Two files with one meaning is the thing "One
store, not two" removed, and it comes back the moment the archive is anything
but the store.

So the archive is the store, and the question of keeping it current does not
arise. What does arise is that it has to leave the machine, and that is the
owner's to do, with the tool they already use for everything else they cannot
lose. chive does not commit or push: a push can fail after the mark it was
for has succeeded, two machines can disagree, and each of those would need an
answer chive has no business giving.

The directory is carried, and not the catalog alone, because the catalog only
names recipes. The owner's own are in `library/`, and what to load and which
rules decide are in `config.toml`. A new machine given the catalog file
refuses every entry whose recipe it was not also given.

A link is honoured because that is how a file is kept in one place and used
in another, and a write that replaces the link with a plain file cuts the
archive off from the repository it is committed in — silently, which is #44
again for the owner who had done everything right.

What this does not give: chive does not say whether the store has ever left
the machine, and the store is the one directory a scan does not catalog.

## A name on the ignore list is a guess (D46)

The list is what keeps build output out of a scan. A `node_modules` or a
`target` holds thousands of files, and every one of them can be made again.
It was written down as a rule, "never scanned", and for seven of the ten
names nobody would say otherwise: only a program calls a directory `.git` or
`__pycache__`. `build`, `dist` and `target` are words. A thesis is typeset in
`build`, and a release is kept in `dist`.

The audit of 10-06 called the list "a policy laundered as a default", and it
was right about what the list is: chive deciding, from a name alone, that
files do not count. Everywhere else chive may decide that by itself in one
case only, a file that is provably dead. What keeps the list honest is that
it decides nothing. A file behind a listed name is in no state, `clean`
cannot reach it, and every scan says where each such directory is (D37).

What was missing is the other half of a guess: the owner could not overrule
it. `chive mark Documents/build backed-up --command …` was accepted and
answered "2 now backed-up, decided by owner". The next scan took both files
out of the archive, because the scan asked the list before it asked the mark
and the verb never asked the list at all. "A folder speaks for what is in
it", above, gives `node_modules` as a folder people mark. So a directory the
owner names is looked inside, and a verb and a scan now ask one function
whether a path is in sight, which is the only way they cannot disagree.

Only what was named is opened. A mark on `Documents` is about the files a
scan finds there. If it also opened every listed directory below it, marking
a folder of projects would catalog exactly what the list exists to leave
out, and the owner would have said nothing about `node_modules`.

The three words stay on the list. On the one tree it could be measured on,
the checkout this was written in, taking them off turned 87 cataloged files
into 12,454: 12,367 more holes, 1.7 GB of them, each one declined because the
repository ignores it. How often one of the three holds work that nothing
else holds has not been measured on a real home (D46 says why, and how to).
Until it is, a wrong guess costs a line in every scan and one `mark`.

## What the document shows, chive does (D45)

`target-state.md` shows what chive prints, the files it reads and the lines
an owner types, and those blocks are the part of it most often copied. They
were also the one part nothing checked. An audit found six of them wrong
(#61). They were written again and compared by hand, and two days of rulings
later three were wrong again: a library row short of what D42 added, a plan
short of what D40 added, and a category no table has. Two more had been wrong
all along and reading a file back could not show it: an entry without the
category its recipe gives, and a mark with no entry beside it. They were
found by asking chive what it writes.

Two repairs were on the table. One deletes the examples and keeps what chive
prints in a test file. Then the canonical document no longer shows the
program, and a change to its output is a change to a test, which nobody has
to ask about. The other keeps the examples and makes a test read them. Then
the output cannot change unless the document does, and a change to the
document is the owner's. That is the rule `CLAUDE.md` already has for
behaviour a user would notice, with something behind it.

So every block is held, by kind: what is printed, to the byte; a command
line, by chive accepting it; a file, by chive reading it and doing what the
words beside it say; the store, by a store. The list of blocks is written in
the test, so that deleting an example fails as surely as changing one, and a
new block fails until something holds it. Each block is also shown to its own
check with one thing changed, and the check must fail: a check that looks at
nothing would otherwise pass for ever.

Two of the printed blocks cannot be printed everywhere. The restore plan and
the run are of a second machine, and they show two things that are that
machine's and not chive's: the programs a refused recipe wants, which the
system decides, and what a failed command said, which the command decides.
Checked against the binary, those blocks were green on a Mac and skipped
anywhere else, and a skipped check reads the same as a passed one. Deleting
them would lose the only whole plan the document shows. Rewording them for
each system would make the document say what no one machine printed. So what
chive printed on the test's own machine is kept as a file, taken from the
binary and never written by hand. The document is held to the file
everywhere, since a record does not change with the reader's machine. chive
is held to the file everywhere in its own words, and to every byte on a
machine of the kind that made it.

An example is still only an example. Where a block and the binary disagree,
the rules written in words say which of them is wrong, and where they are
silent the document stands.

## Non-goals

Byte recovery and inode forensics are a different product (D0). The restore
manager (D2) is kept out so the core loop is proven first. What "absent" means
beyond "nothing is at the path" was D3, ruled 12-01 (a directory there is not
the file either): a restore leaves alone
anything already at its place, whatever its contents, exactly as it did before
there was a plan to show it in.

## The code is a suggestion (D17)

The implementation predates the settled purpose, so it encoded a model chive no
longer holds. That is why D17 is permission to rewrite rather than a footnote:
reading the existing code as a contract preserves the accidents along with the
intent.

The failure mode this guards against is not recklessness but **timidity**. An
agent that makes minimal additive changes because breaking something feels
risky produces a model accreted by defensive patches. So: rewrite the module,
change the schema, delete the test that pins an unruled shape.

The limit is about *quality* rather than design: a defect that deletes a file
the owner valued is not softened by the code around it being provisional, a
containment check is not a suggestion because the module holding it is, and
none of this excuses skipping the verify chain. Bold in the rewrite, rigorous in
the verification.
