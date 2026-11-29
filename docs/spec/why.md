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

**A declaration that cannot be read stops the command.** Skipping it would turn
every file it backs up into a guess or a hole, silently, and the next `clean` or
`restore` would act on that.

**The catalog never names a declaration to load.** A declaration can define a
recipe that runs anything. It is trusted as the owner's word, so it must be the
owner who names it — on this machine, in config or on the command line — and
not a file that arrived from somewhere.

**One row, one path.** Whether a single row may stand for a tree is #39's
question, with an unsettled half (`{dest}` per file or per folder) that is the
owner's. `[[backup]]` names one exact path so as not to answer it.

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
surface, not an execution surface — which is why a rule cannot supply a recipe,
and why its `"backed-up"` is a hole until someone who can say how does.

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

**A backup is never written over.** `backup` copies the file in the way to
`<dest>.chive-backup`. A second restore found the *restored* file in the way and
copied that over the backup — destroying the only copy of what had been there
before, exit 0. The setting whose whole purpose is to keep the original lost it
on the second use. A backup already at that name stops the entry in the plan.

**A link out of the root is not written through.** Under `backup` and
`overwrite` a recipe is about to write at a path that is occupied; if the
occupant is a link leading out of the root, most commands follow it. That is
the containment boundary again, one component later.

## Clean semantics

`clean` removes only `not-needed` files, and that is structural: nothing
automatic is cleanable except what is provably dead *now*. Confirmation is
required unless `--force` (D10): an action that deletes is previewed and
confirmed.

## Categories as extension lists

Extension-based classification is the MVP because it is simple and
deterministic. MIME-type detection is a future improvement (D7). Compound
extensions (`.tar.gz`) are special-cased because the last-extension rule gets
them wrong.

## One store, not two

The TOML file is the versionable artifact meant to be committed off-box, and it
is the only store. A derived SQLite index stood beside it and was written on
every save — and read by nothing. An index can only pay off by avoiding the
*parse*, and D9 forbids avoiding the parse — that is what stops a stale index
impersonating a deleted catalog (#22). Every command reparses the TOML. Delete
the truth and chive says so (exit 4).

## Non-goals

Byte recovery and inode forensics are a different product (D0). The restore
manager (D2) is kept out so the core loop is proven first. What "absent" means
beyond "nothing is at the path" is D3 and still open: a restore leaves alone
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
