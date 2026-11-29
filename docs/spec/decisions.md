# Decisions — chive

Every open question lives here with a status. Do not answer an open question in code. When a question is answered, the ruling ships in the same commit — into `decisions.md`, and into `target-state.md` plus `why.md` if it is a rule rather than a detail.

## Open questions

| ID | Question | Status | Notes |
|----|----------|--------|-------|
| D1 | Implementation language — Rust or Common Lisp | **open** | Rust is the reality on disk (7k lines, `Cargo.toml`, musl-static integration targets), so this is a register question rather than a build question. Recorded against #8. CL's REPL advantage is real but is the only thing CL still buys; the code has no use for it. |
| D2 | Restore manager: call restore periodically or when N files go missing | **open** | Non-goal for MVP. The catalog data model does not preclude a manager later. |
| D3 | What counts as "absent" on a target machine | **open** | Unchanged by D5/D26: `restore` still acts on named files or on everything backed up, and a file already at its place is left alone under D15/D24 whatever its contents. What 11-28 settled is the neighbouring question — a recipe that cannot be *resolved* on the target is refused in the plan (D5) — not what "absent" means. |
| D4 | Where the off-box catalog lives | **open** | MVP: user brings their own git/storage. chive produces the TOML. D29 rules where a *declaration* may live (a path or a git URL); it says nothing about the catalog, and `restore --from` takes a file path only so as not to answer this. |
| D5 | Cross-platform recipes: per-OS variants or one portable form | **ruled 11-28** | Variants live on the recipe and resolve at run time. See D5 below. |
| D7 | Category taxonomy: extension lists vs MIME-type detection | **open** | MVP: extension lists. MIME can be added without changing the catalog format. |
| D12 | GUI framework: Tauri vs egui/iced | **open** | MVP: CLI only. GUI is phase 2. |
| D13 | Project license | **ruled 10-06: MIT** | Was open; `Cargo.toml` said MIT while `README.md` and `docs/SUMMARY.md` said all-rights-reserved and no LICENSE file existed. MIT wins because it is the only value a machine reads. LICENSE file added. |
| D32 | What a scan does with a file it cannot record | **open** | Raised 11-29. "Every file on the machine ends up in exactly one of three states" is not true for three kinds of file: one whose name holds a backslash (the containment rule forbids it in a catalog path), one whose name is not UTF-8 (the catalog is text), and anything under a directory the scan may not read. Until 11-29 all three were dropped without a word, and a `a\b` beside a directory `a/` holding `b` made the whole scan fail. *Built, never ruled*: the scan names each one on stderr with the reason, records nothing for it, and still exits 0. Whether the catalog should carry them (so `holes` and `stats` can count them, and a later machine can see them) is the question. |
| D33 | Which extensions the `image` and `archive` categories hold | **open** | Raised 11-29. The table in `target-state.md` does not list `nef`, `arw`, `cr2`, `dng`, `orf`, `raw` (image) or `zst` / `.tar.zst` (archive); the code classifies all of them, and the spec's own catalog example shows `Pictures/photo.nef` as `category = "image"`. The table and the example cannot both be right. The code was left as it is. |
| D34 | The exit status when nobody answers `Apply this plan?` or `Remove N file(s)?` | **open** | Raised 11-29. `restore` and `clean` exit 0 when the answer is no, including when stdin is closed and there was nobody to ask. The spec's rule for `restore` is "0 when everything selected was restored or was already here", which a declined plan does not meet; nothing says which code it should be instead. Left as it is. |
| D35 | Whether `import` may replace a catalog that is already there | **open** | Raised 11-29. `chive import --from <file>` makes that file this machine's catalog, as the spec says — and so replaces the existing catalog and every mark in it without asking. D20 stops a *scan* from doing that to a catalog it cannot read, and since 11-29 `import` is stopped the same way ("no command overwrites a catalog it could not read"). Over a catalog it *can* read, nothing says whether `import` should refuse, ask, or merge. That part is left as it is. |

## Ruled decisions

### D0 — Framing: reconstruction engine

- **Status**: ruled
- **Why**: The product's value is the restore. "Recovery tool" implied byte-level resurrection; "lifecycle manager" buried the point. Reconstruction matches the mechanism (recipe, not bytes).
- **Ruling**: chive is framed as a reconstruction engine. Byte-level recovery and inode forensics are non-goals.

### D1 (reopened) — Language

- **Status**: open (reopened)
- **Why reopened**: Rust was chosen early on the assumption of "extreme speed." After reading Shall's code, the flexibility argument for CL does not hold: Shall achieves its flexibility via data-file adapters and a REPL that is explicitly "a thin front end over the one parser" (`src/app/adapters.rs`, `src/app/repl.rs`). chive's recipes are the same shape. But CL's REPL is genuinely useful for interactive exploration. The tradeoff is real.
- **Considerations**: chive is Shall's sibling (may share code). Tauri forces Rust in the GUI tier. CL shipping a single binary to 3 platforms is harder. CL's REPL advantage can be replicated with a Rust REPL (or `eval | jq` pattern from Shall).
- **Ruling**: none yet. The spec is language-independent. Current working assumption: Rust.

### D6 — Restore addressing: by relative path

- **Status**: ruled
- **Why**: Opaque IDs are not portable across machines. Relative paths are human-readable, git-friendly, and match how the catalog is used (you see a path, you restore it).
- **Ruling**: All restore commands use relative paths. Internally the path is the primary key.

### D8 — Compound extensions

- **Status**: ruled
- **Why**: `.tar.gz` and `.jpeg` are common. The last-extension rule gets them wrong. The list is short and stable.
- **Ruling**: Special-case `.tar.gz`, `.tar.xz`, `.tar.bz2` as archive. `.jpeg` as alias for `.jpg`.

### D9 — Storage authority

- **Status**: ruled
- **Why**: Dual stores (SQLite + TOML) create ambiguity about which is the source of truth. Shall's lesson: the file is the truth.
- **Ruling**: The TOML catalog file is the source of truth, and it is the *only* store. The TOML is what gets committed off-box.
- **Amended 10-06**: the derived index is deleted. It was written on every save and read by nothing — `db::load` and the schema-version gate had zero non-test callers, and the "fast queries (status, restorable-set)" the ruling names do not exist. Deleting it *satisfies* D9 rather than contradicting it: an index can only pay off by avoiding the parse, and the parse is what D9 forbids skipping. What went with it was not optional — five `FromStr` impls on the domain model existed only for its reader. See `why.md`, "One store, not two".

### D10 — Clean confirmation

- **Status**: ruled
- **Why**: Deletion must be previewed and confirmed. This mirrors Shall's removal guard (U26 rule).
- **Ruling**: `chive clean` requires confirmation unless `--force`. `--dry-run` prints what would be removed.

### D11 — TOML schema

- **Status**: ruled for MVP
- **Why**: An AI cannot build without a concrete schema. The schema is defined in `target-state.md` and can evolve.
- **Ruling**: The TOML schema in `target-state.md` is the MVP schema. Fields may be added later; fields are never removed (forward-compatible).
- **Overtaken by D17, D19 and D30**: the schema has been replaced twice since (10-06, 11-28) under D17's permission, and `CLAUDE.md` forbids old-format readers. What still holds is the first sentence: the schema in `target-state.md` is the schema.

### D14 — Status assignment: orphaned vs not-restorable

- **Status**: superseded by D19
- **Why**: Without this split, `clean` is either too aggressive or too conservative. Separating them makes `clean` safe by default.
- **Ruling**: `orphaned` is the automatic default for files with no provenance. `not-restorable` is only assigned by explicit owner action (`chive protect`). Clean removes orphaned; clean never touches not-restorable.
- **Superseded because**: the split was answering a question chive should never have been asked. See D19.

### D15 — Restore never clobbers

- **Status**: ruled
- **Why**: Reconstruction fills gaps. Overwriting existing files is a different operation with different risks.
- **Ruling**: If `{dest}` already exists, chive refuses to restore that file. The user must delete or move it first.

### D16 — The owner's recipe overrules inference

- **Status**: ruled, amended by D20, renamed by D30
- **Why**: The owner's explicit recipe is stronger evidence of intent than any automatic detection. Saying *how to rebuild this file* is a statement; a scan-time guess is only a guess.
- **Ruling**: A recipe the owner marks for a path wins over every automatic answer for that path. Marking works on a file in any state and always makes it `backed-up`, decided by the owner.
- **Amended by**: D20 — an owner state and an owner recipe are two entries in one ordered log, so the later one governs rather than one class outranking another.
- **Renamed by D30 (11-28)**: this was `chive teach <path> --method "<shell>"`. It is `chive mark <path> backed-up --recipe <name> --arg k=v` or `--command '<shell>'`. Under D26 the owner's shell command is the argument of the `run-command` recipe rather than a string stored in place of one.
- **Extended by D29**: a recipe in a declaration the owner loaded is the owner's written word too. It outranks a guess; the owner's own mark on the path outranks it.

### D17 — The existing code is provisional

- **Status**: ruled
- **Why**: The implementation was scaffolded before the product's purpose was settled, and it encodes a model the purpose no longer supports: four statuses designed around `clean`, a flat catalog with no hierarchy, and a `mark` verb that does not survive a rescan. Treating that code as a contract would preserve the mistakes; treating it as untouchable would make the correct fixes (#38, #41, #43) strictly harder than the wrong ones. A rewrite that keeps reverse-engineering intent from provisional code is not a rewrite.
- **Ruling**: Every line of `src/` is a **suggestion, not a contract**, and an AI working here should not be afraid to change it drastically. The status model and its names, the CLI surface and its flags, the catalog TOML schema, the store layout, the module structure and the provenance/scan internals may be rewritten, deleted, or replaced from scratch without asking. A large honest rewrite that lands the purpose is the preferred outcome over a small safe patch that preserves the wrong model. Specifically not wanted: minimal additive or defensive changes made out of a fear of breaking things, preserved signatures and schema shapes because something already depends on them, tests that pin behaviour nobody ruled on, and fixes contorted to fit the existing architecture instead of reshaping the architecture to fit the fix.
- **Not part of the ruling** — this is permission, not a waiver. Real defects are still fixed in the same change with a resolving test (#32, #33, #34 and #43 destroy data through ordinary commands). Security boundaries are not suggestions (path containment, #14). The verify chain still runs (`CLAUDE.md:46-48`). Rewrite boldly, then verify hard.
- **Stated in**: `PLAN.md` ("The code is a suggestion") and `docs/spec/why.md`.
- **Note 10-06**: D18–D23 have since removed the three symptoms this ruling named (four statuses → D19; the erased `mark` → D20). The flat catalog and missing hierarchy (#41) remain, and the ruling still governs how they are addressed.

### D18 — The archive is the product

- **Status**: ruled (closes #40)
- **Why**: chive's value is answering "what can I rebuild, and how" on a machine that is not the one it was born on. Every design choice that did not serve that question had drifted toward serving `clean`, and the evidence was in the register itself: D10 spent a ruling on a clean confirmation prompt while the archive's headline flow was broken (#35, #44), D14 shaped the status model around `clean`, and `stats` led with percentages rather than holes. Cleaning is a consumer of a verdict, not the reason the verdict exists.
- **Ruling**: chive is the `home.nix` nobody wrote: an imperative NixOS configuration, read back off a machine that already exists. The catalog is the product — a portable, versionable, plain-text record of how to re-derive what matters. Deleting is a side benefit that happens when the owner has already decided something is disposable.
- **Consequence**: any status, verb, or view that does not answer "can this be rebuilt, and how" earns its place only by serving `clean`. `holes` (#46) is the primary read path; `stats` leads with the hole count and demotes percentages.

### D19 — Three verdicts, and only the owner may call a file disposable

- **Status**: ruled (closes #38, supersedes D14)
- **Why**: The four statuses answered two different questions with one enum, so "chive cannot explain this file" and "this file is safe to delete" collapsed into the same value. A file chive failed to explain — a package probe that missed, a repo it could not reach, an unrecognised extension — was recorded as `orphaned`, which is cleanable. The scan's inability to explain something was being treated as permission to delete it, and nothing in the enum distinguished "I checked and it's junk" from "I have no idea what this is."
- **Ruling**: an entry is in exactly one of three states.

  | Verdict | Meaning | Clean |
  |---------|---------|-------|
  | `restorable` | A recipe exists; chive can re-derive it. | never |
  | `unknown` | It matters (assumed) and chive cannot rebuild it. A hole. | never |
  | `disposable` | The owner has judged it a known gap; safe to delete. | yes |

  Two consequences, both load-bearing:

  1. **Protection is not a state.** Under the old model `not-restorable` was "protected," which implied a separate act to achieve safety. Here a file with no recipe is already `unknown`, and `unknown` is never cleanable — so safety is the default and `mark --status not-restorable` has nothing left to change. It is deleted as a verb, not deprecated.
  2. **No automatic answer may produce `disposable`.** See D21 for what may, and D22 for what that means when evidence changes.

  `temporary` and `orphaned` are removed, along with every config key, status spelling, test, and doc line that named them. There is no reader for the old values (see `CLAUDE.md` "No legacy").

- **Renamed by D30 (11-28)**: the three states are now `backed-up`, `needs-backup` and `not-needed`, and the word "verdict" is gone from the user-visible model. The rule this entry made is unchanged: three states, a hole is never cleanable, and nothing automatic may produce the cleanable one except provable-dead.
- **Tightened 11-28 (defect fix)**: `clean` acted on what the last scan saw, so a link that was dangling then and had since been replaced by a real file was deleted as "provably dead", exit 0. chive's own `not-needed` is now re-proved when `clean` runs; a file that is no longer a link to nothing is kept and named. An owner's or a rule's `not-needed` is not re-examined — it never rested on evidence.

### D20 — Owner intent is one ordered log in the catalog; the last act wins

- **Status**: ruled (closes #43, amends D16)
- **Why**: #43 is a data-loss chain, not a correctness bug: `mark` a file protected → routine rescan → the verdict is gone and an older taught recipe re-applies → `clean` deletes it. Two defects composed. `mark` wrote only to the catalog the scanner then replaced (so the verdict never survived a scan), and scan rule 2 re-applied any taught recipe over any verdict (so even a surviving verdict was overruled). Both halves are the same mistake: owner intent was modelled as mutable state of the *scan* rather than as a durable, ordered record the scan *reads*.
- **Ruling**: owner acts — `teach`, `dispose`, `withdraw` — are entries in one ordered log. Each is stamped with a monotonic sequence number and lives **in the catalog**, which is the chive file that travels off-box. Consequences:

  - **Last act wins.** Teach then dispose leaves the file `disposable`; dispose then teach leaves it `restorable`. One rule, no precedence table, and it matches the owner's mental model: the most recent thing I said.
  - **A rescan never reorders or erases the log.** It reads it and re-applies the newest act per path. This is what makes the verdict durable, and it is why verdicts cannot live in `config.toml`: the catalog is what a new machine imports, so a verdict kept in config stays behind with the old machine (this is also the write-path half of #44 — a verdict in the catalog is carried by `export` with no extra plumbing).
  - **Withdrawal is a first-class act.** `withdraw` clears the log entry for a path; the entry then reverts to whatever chive can prove, which is `restorable` if a recipe remains and `unknown` if none does. This needs no separate rule — it falls out of "recipe present ⇒ restorable, absent ⇒ unknown."
  - Verbs are conveniences, not the interface. The catalog is hand-editable and a hand-written verdict is exactly as valid as one written by a verb.

- **Renamed by D30 (11-28)**: the log is `[[marks]]`, an entry is a *mark*, and the verbs are `chive mark <path> <backed-up|needs-backup|not-needed|guess-first>` and `chive unmark <path>` (was `teach` / `dispose` / `withdraw`). The ruling is unchanged: one ordered log in the catalog, newest per path wins, a rescan re-applies it and never reorders or erases it.
- **Tightened 11-28 (defect fix)**: a scan treated a catalog it could not parse as no catalog at all and wrote a fresh one over it, taking every mark with it, exit 0. A catalog that is present and unreadable now stops the scan (exit 3) and is left exactly as it was. This is the same guarantee as "a rescan never erases the log", for the case where the log could not be read.

### D21 — Verdict rules are user config, in Rhai

- **Status**: ruled (lands with #38)
- **Why**: `temporary` did one job — it made `clean` useful on day one by auto-classifying thousands of files chive would otherwise have to ask about. Removing it (D19) leaves the owner with no way to say "`.apk` files are disposable" except writing three thousand entries by hand. The old heuristic did this by guessing from filenames, which is the exact failure D19 forbids; the fix is to let the owner state the rule instead of chive guessing it, in a language where a rule can see what a filename cannot (owner, size, realpath, whether the symlink resolves).
- **Ruling**: `config.toml` gains a `rules` list. Each rule is a Rhai script returning a verdict or nothing:

  ```toml
  [[rules]]
  name = "installer packages are disposable"
  script = '''
    if path.ends_with(".apk") { "disposable" } else { () }
  '''
  ```

  A rule may return any of the three verdicts. Rules are evaluated in order, first non-nothing result wins, and are compiled once per scan rather than once per file. A script that does not compile is refused at *load* — a rule that silently stops matching would quietly change verdicts mid-scan. **Rhai, not Python:** chive ships a musl-static binary (`docker/integration/README.md`) and its Alpine/Void integration targets depend on that; embedded Python needs glibc's `libpython` and would break the static build. Rhai is also sandboxed with no filesystem or process access unless granted, which matters while #14 (chive fabricating shell from untrusted data) is open — a rule language that could spawn a process would re-open that whole class.
- **Renamed by D30 (11-28)**: a rule returns `"backed-up"`, `"needs-backup"`, `"not-needed"` or `()`. As before, a rule cannot say *how*, so `"backed-up"` from a rule is recorded as a hole of the rule's.
- **Corrected 11-28**: the fact documented as `package` could never be used — `package` is a reserved word in Rhai, so a rule naming it did not compile. It is offered as `package_name`. The fact documented as `in_ignored_dir` was never provided (a file in an ignored directory is not cataloged, so no rule ever runs for one) and is no longer listed.
- **Narrowed 10-06 while implementing**: two provable-dead cases were dropped rather than shipped. *Removed-package residue* would need chive to remember that a package once owned the file; the check is easy but the memory is a guess wearing a fact's clothes, which is the inference D19 removes. *A declared directory* needs no new mechanism — a rule matching the path prefix says the same thing, so a built-in would be a second way to say one thing. Both are available to the owner as rules, where the owner is the one making the claim.

### D22 — Owner verdicts are sticky; chive's own are not

- **Status**: ruled
- **Why**: The question "what happens when evidence changes underneath a standing verdict?" only arises for verdicts chive *inferred*. For owner verdicts there is nothing to rule on — an owner act is the newest word and only the owner may supersede it. The asymmetry matters because D21's evidence rule only pays off if chive can retract its own inference: a dangling symlink gets repointed, and a recomputing scan promotes it to `restorable` via `ln -s`. An inferred `disposable` that outranked that fresh evidence would let `clean` delete a link the owner just repaired.
- **Ruling**: stickiness is a per-verdict setting, defaulted per origin:

  | Origin | Default | Meaning |
  |--------|---------|---------|
  | Owner (`mark` / `unmark`, or hand-edited) | sticky | Survives rescan until the owner changes it. |
  | Chive's own guess (a recipe a probe proposed, provable-dead, a hole) | recompute | Decided again from evidence every scan — and, for provable-dead, again when `clean` runs (D19, 11-28). |
  | Rule (`[[rules]]`) | sticky | Owner-authored policy, so treated as owner intent — but withdrawable by editing or removing the rule. |
  | Declaration (`[[backup]]`, D29) | sticky | The owner's written word, like a rule: it holds while the declaration is loaded and says so, and is withdrawn by editing the declaration or by no longer loading it. |

  **Sticky-inferred is configurable and is a footgun.** It re-opens #43 through config: a stale `disposable` becomes permanent, because a verdict that nothing may revise is a verdict nothing may correct. It is a legitimate setting (an owner who has audited a subtree may want it frozen) and its hazard is recorded in `why.md` next to the rule.

### D23 — `chive holes` is the work list

- **Status**: ruled (closes #46's missing-verb half); output extended 11-28
- **Why**: The loop the product is built around — see what has no recipe, say how — had no verb. `status` was a flat dump, `stats` led with percentages, and `README.md:61` documented a "teach me" view that does not exist. Under D18 the backlog of holes is the thing the owner most wants to see, so it gets a verb rather than a flag.
- **Ruling**: `chive holes` lists the `needs-backup` entries, largest first. `stats` keeps its counts but leads with the hole count and moves percentages below. `status` remains the flat by-state listing.
- **Extended 11-28 (owner instruction)**: "`holes` must say which recipes were considered and why each declined — a hole, not a shrug." Each hole records, per recipe the scan asked, the reason it declined; `holes` leads with a tally of those reasons and prints them under each file. A hole the owner or a rule made says that instead, because no recipe was asked.

### D24 — How much may `restore` overwrite (owner ruling 10-06)

- **Status**: ruled
- **Why**: The lamdan audit (2026-10-06) found that D15's no-clobber guarantee is a substring test: `build_plan` computes `dest` only when the recipe literally contains `{dest}`, so no git-tracked file is ever protected. Verified — `restore` on a dotfiles repo destroyed a local edit and reported `restored:`, exit 0. The deferred half of issue #21 asked whether *package* recipes may overwrite a present dest; it was never decided, and the audit found the answer was the wrong way round: a git recipe places the file at exactly `root + path`, so it is not exempt at all.
- **Sibling precedent (Shall).** Shall's rule is `is_deployed_shim` (`src/app/shim_manager.rs:90`): overwrite only what you can prove is yours — a redeploy of Shall's own shim proceeds, an unmanaged same-named file is refused. Its `copy_over` additionally removes the old entry before making the new one, and `config init` / `module create` / `export` all refuse without `--force`. So the answer is *refuse*, with a named escape hatch — never a silent overwrite.
- **Ruling**: three levels, in `config.toml`, safe by default:

  | `restore.overwrite` | Meaning |
  |---------------------|---------|
  | `refuse` (default) | An existing `{dest}` is never written. D15 as written. |
  | `backup` | The existing file is copied to `<dest>.chive-backup` first, then replaced. Shall's `copy_over` shape. |
  | `overwrite` | Replace without asking. The escape hatch, written where the decision lives (Shall's `ExecTrust::Warn`). |

  This applies to **every** entry, not only `{dest}`-bearing recipes — a package recipe's dest is still `root + path`. The setting changes what happens *after* chive knows a file is there; it never removes the knowledge.

- **Tightened 11-28 (defect fix)**: under `backup`, a second restore copied the *restored* file over `<dest>.chive-backup`, destroying the only copy of what had been there first, exit 0. A backup that is already there is never written over: the entry is refused in the plan, by name, and nothing is run for it. *Built, never ruled*: refusing was chosen over numbering the backups (`.chive-backup.1`, …) because it keeps the one documented name and loses nothing; the owner may prefer numbering.
- **Tightened 11-28**: under `backup` and `overwrite`, a file in the way that is a symbolic link leading out of the root is refused rather than written through — most commands write through a link, which would carry the write out of the root (D25's boundary).

### D25 — How much is an imported catalog's root trusted (owner ruling 10-06)

- **Status**: ruled
- **Why**: The audit found `Catalog.root` is stored verbatim and never validated, while every containment check is relative to it. Verified — a catalog with `root = "/tmp/elsewhere"` imports, then `clean --force` deletes that file, exit 0. `root = "/"` is accepted. The entry-path traversal rules are sound and constrain the *relative* part; the absolute anchor is unchecked, and the doc comment describing the relative rule reads as though the whole path were covered.
- **Sibling precedent (Shall).** Shall asks this question of data it did not author with `ExecTrust` (`src/config/config.rs:520`): `owner-only` / `not-world-writable` (default) / `warn`, where the escape hatch is "written where the decision lives." Shall also gates untrusted paths with `safe_relative` (`src/model/vendor.rs:153`), which drops `..`, roots, and drive prefixes outright.
- **Ruling**: two parts, and the split is the point.
  - **Unconditional, no setting**: an empty, relative, or `/` root is refused at `Catalog::new` (exit 3, `Error::Refused`). No configuration turns this off — it is a malformed catalog, not a judgement call. This is `safe_relative`'s half.
  - **Judgement call, in `config.toml`**: whether an imported catalog may name a root outside your own home.

  | `catalog.root_scope` | Meaning |
  |----------------------|---------|
  | `home-only` (default) | An imported root must live inside the current user's home. Otherwise refuse. |
  | `warn` | Accept any absolute root, naming it loudly on import. For a deliberate `chive scan /etc`. |
  | `any` | Accept anything. |

- **Extended 11-28**: `restore --from <archive>` reads an archive without importing it, so the same judgement is asked there: when the root it would write into is the archive's own (no `--root` given) the policy above applies — named under `warn`, refused under `home-only`.
- **Inconsistent, noticed 11-29**: the table above calls `home-only` the default. `target-state.md`, `why.md`, the config template and the code all say `warn`, with the reason (a catalog from another machine names that machine's root, so `home-only` would refuse the migration). This entry was not edited to match: which of the two the owner ruled is theirs to say.
- **Brought into line 11-29**: this entry says an unusable root is refused with exit 3. It exited 1 (`Error::Catalog`), as did a path that breaks containment, which #37 also records as exit 3. Both are `Error::Refused` now.

### D5 — Variants live on the recipe and resolve at run time (owner ruling 11-28)

- **Status**: ruled (closes #4; the D5 half of #64)
- **Why**: D5 offered "per-OS variants" or "one portable form", and neither says *who picks the variant*. The code had picked at scan time, on the source machine: `restore = "sudo apt-get install --reinstall {pkg}"` was rendered into the catalog as a finished string, so a catalog made on Debian handed `apt-get` to a Mac, and `plan restore` printed a Debian command there with the failure surfacing only as a non-zero exit after the fact.
- **Ruling** (the owner's words): *"variants live on the recipe and resolve at run time."* A recipe has variants; a variant says which OS it is for, which programs it needs and which arguments it requires. The variant is chosen on the machine that restores, at restore time, against what that machine actually has. *"If a recipe cannot be resolved here, say so in the plan before anything runs, instead of failing after."*
- **Consequences**:
  - There is no per-file variant and no `restore_method_macos` twin. One entry per file, one recipe, many renderings.
  - A recipe that cannot be resolved on the target is **refused in the plan, by name, with the reason** — which program is missing, which recipe is not in this machine's library, which argument the entry lacks. Nothing is run for that entry; everything else in the plan still is.
  - A package manager is a variant of `install-package` (D27), so "which manager does this machine have" is the same question as "which variant fits".

### D26 — The catalog stores a reference and arguments (owner ruling 11-28)

- **Status**: ruled (closes #63; the D26 half of #64; closes the generated-shell half of #14)
- **Why**: A recipe was one flat shell string stored whole, per file. That made the catalog unportable (D5), made the same command a copy-paste across every file it applied to (#63), and meant chive fabricated shell from data it did not write — a path, a link target, a repository directory — and ran it through `sh -c` (#14).
- **Ruling** (the owner's words): *"the catalog stores a reference and arguments."* *"A catalog entry stores the recipe name and its arguments, never a finished shell string."* A `backed-up` entry holds `recipe = "<name>"` and `args = { … }`. The command is produced from the library on the machine that restores.
- **Consequences**:
  - Every command chive runs is an argv list. There is no shell entry point in the runner. A value from a catalog is one argument, whatever characters it holds.
  - The owner's own command (`chive mark … --command`) is the `command` argument of the `run-command` recipe, and that recipe is the only place `sh -c` appears. Only an entry the owner decided — by mark or by declaration — may call it; an entry that says chive decided it and calls `run-command` is refused.
  - Arguments are data from a file that may have come from anywhere, so they are held to the containment boundary: an argument a recipe declares to be a directory under the root may not leave it, an argument cannot begin with `-` where a command would read it as an option, and a path holding a character the shell acts on is not spliced into the owner's shell text.
  - The library is data. A new recipe or a new manager is a row in TOML; nothing in the program names `dpkg`.

### D27 — Four recipes ship (owner ruling 11-28)

- **Status**: ruled (#64 item 3)
- **Why**: These are the only classes of file chive has ever claimed, plus the one thing the three states need that none of them provide: a way for the owner to say exactly how.
- **Ruling** (the owner's words): *"Keep a small library of recipes: install a package, check out a repo, relink a symlink, plus whatever the three states need."* *"those four recipes ship."*

  | Recipe | A scan proposes it when | What it does on the target |
  |--------|------------------------|----------------------------|
  | `install-package` | a package manager in the library owns the file | installs the package with whichever manager of the same kind the machine has |
  | `checkout-repo` | a git work tree tracks the file | clones the repository if it is not there, else checks the file out |
  | `relink` | the file is a symbolic link whose target resolves | makes the link again |
  | `run-command` | never — only the owner calls it | runs the owner's command |

- **Built, never ruled**: that the fourth is `run-command`. The owner named three and "whatever the three states need"; #64's sketch said "whatever the symlink/dead verdicts already need". A dead link needs no recipe (it is `not-needed`), and what `backed-up` needs that no guess provides is the owner's own command, so that is what was built. If a different fourth was meant, this is the row to change.
- **Built, never ruled**: that package names live in *kinds*. `apt`, `pacman`, `dnf`, `apk`, `xbps` and `brew` share the kind `system` — a package one of them found is installed by whichever of them the target has, on the assumption the name is the same. `cargo` and `go` are kinds of their own, because a crate name means nothing to `apt`. Where the assumption fails for a package, a declaration or a mark for that path says the right thing.

### D28 — `install-package` may cover a config file a package owns (owner ruling 11-28)

- **Status**: ruled (#64 item 4)
- **Why**: Reinstalling the package is how `/etc/ssh/sshd_config` comes back, and refusing it is what would make `chive scan /etc` useless on every machine that is not NixOS.
- **Ruling** (the owner's words): *"the install recipe may also cover config files belonging to a package."* A file a manager says its package owns is `backed-up` by `install-package`, whatever kind of file it is.
- **Consequence**: what the file *is* still comes from its extension where that says something (`sshd_config.conf` is `config`), and from the recipe's own `category` (`program`) only where it does not. The old code let the manager's name override the extension, which labelled a package's config file a program.
- **Not ruled, and worth knowing**: installing a package restores the file as shipped, not as edited. An owner who edited a package's config file and wants the edit back marks or declares that path; the mark outranks the guess.

### D29 — A declaration outranks the built-in library, invertible per path (owner ruling 11-28)

- **Status**: ruled (#64 item 5, and its "declarations off-box" section)
- **Why**: chive *infers* a machine; a declaration was written on purpose. It was not scraped off a box that happened to be Debian, so it restores anywhere, and it is where a recipe can live that is not keyed to one machine's file list.
- **Ruling** (the owner's words): *"A library can also be loaded from a declaration outside the box, by path or git url, and a declared recipe always beats a guessed one."* *"a declaration outranks the built-in library, invertible per path."*
  - A declaration is a library file: `[[recipe]]` and `[[manager]]` rows, plus `[[backup]]` rows that say which recipe backs up which path.
  - A row in a declaration replaces a built-in row of the same name.
  - A `[[backup]]` row beats whatever the built-in recipes would guess for that path.
  - The owner can invert that for one path: `chive mark <path> guess-first`. For that path the guess is asked first and the declaration only if nothing is guessed.
  - The owner's own mark on a path still outranks both (D16, D20).
- **Built, never ruled**:
  - **What a declaration is.** A TOML file in chive's own library format, named in `config.toml` (`[library] declarations = […]`) or with `--declare`: a path to a file, a directory holding `chive.toml`, or a git URL of a repository holding `chive.toml`. #64 proposed reading a *Shall* module (`chive --shall <path-or-url>`); that was not built — "reads a declaration" is the requirement the ruling states, and a reader for Shall's grammar is a separate piece of work the ruling does not ask for.
  - **A git declaration is cloned the first time it is needed**, into `<config-dir>/declarations/`, and read from that checkout afterwards; `chive library fetch` updates it. A command never pulls on its own, so the library does not change underneath a scan.
  - **`[[backup]]` names one exact path.** No globs and no folders: whether one row may stand for a tree is #39's question and is still the owner's.
  - **A declaration is trusted as the owner's word.** It can define a recipe that runs anything, so it is loaded only when the owner names it. The catalog never names a declaration to load.
  - **A declaration that cannot be read stops the command.** Skipping it would silently turn everything it backs up into a guess or a hole.
  - **The inversion is a mark** (`guess-first`), so it lives in the catalog with the owner's other words and survives a rescan.

### D30 — The model is named in backup language (owner instruction 11-28)

- **Status**: instructed; the names themselves are *built, never ruled*
- **Why** (the owner's words): *"Rename the user-visible model to the backup language above; the old names are what produced the confusion."* The language above:
  - *can be backed up — something knows how to rebuild it*
  - *needs backing up, but nothing knows how yet — the hole, and the number that matters most*
  - *the owner said don't bother — safe to ignore, and safe to delete*

  and: *"The owner's mark is what moves a file between the three, and the owner can also say, for any file, exactly how to back it up."*
- **Built** (the owner asked not to be consulted on naming; these are the calls made):

  | Was | Is |
  |-----|----|
  | verdict | state |
  | `restorable` | `backed-up` |
  | `unknown` | `needs-backup` |
  | `disposable` | `not-needed` |
  | `verdict_source` (`owner` / `rule` / `chive`) | `decided_by` (`owner` / `rule` / `declaration` / `chive`) |
  | `source` (`verified` / `user_supplied`) | gone — `decided_by` says it: `chive` guessed, the owner marked, a declaration declared |
  | `restore_method = "<shell>"` | `recipe = "<name>"` + `args` |
  | owner act, `[[acts]]`, `kind` | mark, `[[marks]]`, `mark` |
  | `teach --method` | `mark <path> backed-up --recipe … / --command …` |
  | `dispose` | `mark <path> not-needed` |
  | `withdraw` | `unmark <path>` |
  | — | `mark <path> needs-backup` (the owner overrules a guess: "this is a hole") |
  | — | `mark <path> guess-first` (D29) |
  | `status --restorable / --unknown / --disposable` | `status --backed-up / --needs-backup / --not-needed` |
  | `adapters/*.toml` | `library/*.toml` (recipes, managers and `[[backup]]` rows in one format) |

  `scan`, `holes`, `stats`, `clean`, `restore`, `import`, `export` and `config` keep their names: the owner used the first two as they are, and `restore` is already the backup word for the other direction.
- **No legacy** (`CLAUDE.md`): a catalog from before this change does not load. It is refused with the parse error, and — this is the 11-28 defect fix under D20 — it is never overwritten by the command that refused it.

### D31 — One command restores: it plans, shows, then applies (owner instruction 11-28)

- **Status**: instructed; the flags and exit codes are *built, never ruled*
- **Why** (the owner's words): *"one command that takes a fresh machine and makes it match what this archive says. It plans first, shows what it will do, then applies — and it refuses, by name, anything it cannot resolve here rather than half-doing it."*
- **Built**: `chive restore [<path>…] [--from <archive>] [--root <dir>] [--exclude <path>]… [--dry-run] [--yes]`.
  - It reads the archive directly (`--from`), so a fresh machine needs no `import` first.
  - It prints the plan: every command, the files each restores, the files already there and left alone (D15/D24), and every entry it refuses, each with its reason.
  - `--dry-run` stops there. Otherwise it asks, and applies exactly the plan it showed: if the machine changed while the question was on screen, it runs nothing and says so. `--yes` skips the question.
  - Entries that need the same command share it — one install per package, one clone per repository.
  - A path the owner names that the archive cannot rebuild (a hole, a `not-needed` file, a path that is not in it) is refused by name rather than silently skipped.
  - Exit 0 when everything selected is restored or already there; 1 when a command failed; 3 when nothing failed but something was refused. `--dry-run` exits 3 when the plan refuses anything, so a script can ask "can this archive be rebuilt here?".
- **Removed**: `chive plan restore` (it is `restore --dry-run`) and `restore --all` (it is `restore` with no paths). `CHIVE_DRY_RUN` is gone too: it faked results rather than skipping actions, so a "dry-run" scan recorded a different machine from a real one (#57).
- **Not answered here**: D3. A file already at its place is left alone whatever its contents, as before.

### Calls made 11-29 while bringing the code to `target-state.md`

- **Status**: *built, never ruled* — each is where the spec states an outcome and not how to reach it, or is silent. Each is the owner's to reverse. Where the spec was explicit the code was simply corrected, and those are listed in `PLAN.md` (Phase 1, 11-29), not here.
- **A file in the way is moved, not copied (D24).** The spec says `backup` copies the occupant to `<dest>.chive-backup` and that `backup` and `overwrite` both *replace* it. Copying left the occupant in place, so any recipe whose command will not write over a file — `relink`'s `ln -s` — failed with "File exists" under both settings, and a link to nothing in the way could not be copied at all. Built:
  - under `backup` the occupant is renamed to `<dest>.chive-backup` before the first command, whatever the recipe. A link stays the link it was, and nothing writes through it;
  - under `overwrite` it is renamed to `<dest>.chive-replacing` for a recipe whose steps name `{dest}`, and for any recipe when the occupant is a link; it is removed once the file is back. For a package manager or a checkout replacing a plain file, the occupant is left for the command to replace, as before — chive may not have the right to move a file the manager does;
  - when the restore of that file fails, the occupant is renamed back, so the machine is as it was and no stale backup refuses the next restore. If the failed command left something at the file's place, that is not deleted: the occupant stays where it was moved and the failure says where;
  - a **directory** in the way is refused in the plan under both settings. chive replaces a file or a link, never a tree.
- **Step 1 outranks a mark and a declaration.** "The path is inside an ignored directory — it is not cataloged at all" is the first step, but a mark or a `[[backup]]` row for such a path was cataloged anyway, which made `chive mark node_modules/x not-needed` followed by `clean` delete the file; the same reached chive's own store. Built: `mark` and `unmark` refuse such a path (exit 3, nothing recorded); a mark written by hand, or a `[[backup]]` row, for one stays where it is and the scan names it as having no effect. Not built: any way to catalog one file inside an ignored directory — the owner takes the directory off the ignore list.
- **A mark names one file, and a directory is not one (#39).** `chive mark Downloads not-needed` gave the directory an entry as though it were a file: every view counted it, and `clean` failed on it at every run (exit 1), having no way to remove it. Built: a path that is a directory on this machine is never cataloged; `mark` and `unmark` refuse it (exit 3), and a hand-written mark or a `[[backup]]` row for one is named by the scan. This is the smallest thing that is true until #39 is ruled — it says "not built", it does not answer what a folder mark should mean.
- **The directory the owner names is scanned whatever it is called.** `chive scan ~/proj/build` scanned nothing and wrote an empty catalog, because `build` is on the ignore list. The list now applies to directories *inside* the scanned one. A scan root that is a file is refused (exit 3); it too wrote an empty catalog.
- **A rule's `"backed-up"` and a declaration (D21).** The spec says it is a hole "until a recipe is marked or declared for the path". The declared half was missing: the rule's hole stood even with a `[[backup]]` row for the path. Built: the entry is `backed-up` with the declared recipe, `decided_by = "declaration"`. A recipe chive merely guesses still does not satisfy the rule, as the sentence reads.
- **`clean` leaves what a scan would write.** It dropped the entry of every file it removed, so an owner-marked file vanished from the catalog until the next scan put it back with `present = false`. It now re-decides each removed path through the same code a scan uses. It also lists and counts only files that are there: a `not-needed` path that is not on this machine was shown under "Would remove" and counted as removed.
- **A rule's `extension` fact is the file's own.** `conf.d/README` had the extension `d/readme`.

