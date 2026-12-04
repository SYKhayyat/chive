# Decisions — chive

Every open question lives here with a status. Do not answer an open question in code. When a question is answered, the ruling ships in the same commit — into `decisions.md`, and into `target-state.md` plus `why.md` if it is a rule rather than a detail.

## Open questions

| ID | Question | Status | Notes |
|----|----------|--------|-------|
| D1 | Implementation language — Rust or Common Lisp | **open** | Rust is the reality on disk (7k lines, `Cargo.toml`, musl-static integration targets), so this is a register question rather than a build question. Recorded against #8. CL's REPL advantage is real but is the only thing CL still buys; the code has no use for it. |
| D2 | Restore manager: call restore periodically or when N files go missing | **open** | Non-goal for MVP. The catalog data model does not preclude a manager later. |
| D3 | What counts as "absent" on a target machine | **ruled by delegation 12-01** | Nothing at the file's place, or a directory there. Anything else at the place is the file, and chive does not look inside it. The owner's instruction was to pick the open decision the code depends on most and settle it; no answer was named. See "Decided 12-01" below. |
| D4 | Where the off-box catalog lives | **ruled by delegation 12-01** | In the store. The archive is the directory chive keeps its catalog in, what the owner says is in it when the command returns, and the owner is the one who takes it off the machine; chive sends it nowhere. Any other file holding a catalog is a copy. The owner's instruction was to order everything unresolved and settle the first; no answer was named. See "Decided 12-01, the first of the plan" below. |
| D5 | Cross-platform recipes: per-OS variants or one portable form | **ruled 11-28** | Variants live on the recipe and resolve at run time. See D5 below. |
| D7 | Category taxonomy: extension lists vs MIME-type detection | **ruled by delegation 12-01** | The name. A file's category is read from its name, and chive does not open a file to say what it is. Where the name says nothing, the recipe that backs the file up may say. The owner's instruction was to settle the next open decision the code depends on most; no answer was named. See "Decided 12-01, the next one" below. |
| D12 | GUI framework: Tauri vs egui/iced | **open** | MVP: CLI only. GUI is phase 2. |
| D13 | Project license | **ruled 10-06: MIT** | Was open; `Cargo.toml` said MIT while `README.md` and `docs/SUMMARY.md` said all-rights-reserved and no LICENSE file existed. MIT wins because it is the only value a machine reads. LICENSE file added. |
| D32–D42 | What an audit of the 11-28 rewrite found | **ruled by delegation 11-29** | The owner's instruction was "fix every finding thoroughly, at its root. make your own decisions." See "Decided 11-29" below; each is the owner's to reverse. |
| D43 | A recipe for a folder: may one recipe stand for a tree, and what `{dest}` means then (#39) | **ruled by delegation 11-30** | Yes, and `{dest}` is still one file's place. The owner's instruction was to write the answer; none was named. See "Decided 11-30" below; the owner's to reverse. |
| D44 | Grouped rendering: rows that belong to one another, said as one group (#41) | **ruled by delegation 11-30** | `status` lists neighbouring files that one mark of the owner's decided as one group, and says once what stands under them. Rows that only read alike are not joined. The owner's instruction named the aim and that boundary and asked for the smallest honest version; the shape is the agent's. See "Decided 11-30" below; the owner's to reverse. |
| D45 | The examples in `target-state.md`: held by a test, or deleted (#61) | **ruled by delegation 12-01** | Held. What a fenced block of `target-state.md` shows is what chive does, and one test file holds the real binary to every block; a block nothing holds fails the suite, and so does a check that notices nothing. The owner's instruction was to settle the next unresolved item; no answer was named. See "Decided 12-01, after the audit of the plan" below. |
| D46 | The default ignore list, and what a path behind a name on it is (#15) | **ruled by delegation 12-01** | A name on the list is a guess about a directory and no verdict on its files. What the owner named, by scanning it, marking it or declaring it, is looked at whatever it is called, and nothing else behind the name is. The ten names stay; whether `build`, `dist` and `target` belong among them was not measured on a real home. The owner's instruction was to settle the next item of the open list; no answer was named. See "Decided 12-01, the next of the open list" below. |
| D47 | A question nobody answers: is it a no ((b) of the plan's item 6) | **ruled by delegation 12-01** | No. Standard input that ends without a word is nobody: what the question was about does not happen, the command says so and names the flag that answers ahead of time, and it exits 3. `clean` exited 0 there. See "Decided 12-01, the five disagreements of the plan's item 6" below. |
| D48 | "Outside your home": the path as written, or the place ((c) of item 6) | **ruled by delegation 12-01** | The place. `$HOME` and the root are each resolved as far as they exist here. A home reached through a link is home, and a link in the home that leads out of it is not. |
| D49 | A command that reads, and has to fetch a declaration first ((d) of item 6) | **ruled by delegation 12-01** | It holds the store's lock from then on, whichever command it is. `library show` and `restore --dry-run` cloned into a store another chive held. |
| D50 | "The extension": one reading or two ((g) of item 6) | **ruled by delegation 12-01** | One, D7's: what follows the last dot inside the file's own name. A rule was shown `d/readme` for `proj.d/README` and `bashrc` for `.bashrc`. |
| D51 | Sticky-inferred as a setting: missing, or never meant ((e) of item 6) | **ruled by delegation 12-01** | Never built and not to be. Whether a decision holds follows from who made it. D22's sentence is corrected. |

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
- **Corrected 11-30 (the documents, not the code)**: the code has read `.tar.zst` as an archive, `zst` as an archive extension, and six camera raw formats (`nef`, `arw`, `cr2`, `dng`, `orf`, `raw`) as images since the first scan was written, each pinned by a test, and none of the seven was in this ruling or in the table in `target-state.md`. The table was the side that was wrong: the same document's own catalog example and `status` output show `Pictures/photo.nef` as `image`, which the table as written made impossible. The table and the compound list now name all of them, and a test in `src/model/category.rs` reads the table out of `target-state.md` and holds it against the code in both directions. Decided under the owner's instruction to fix whichever side is wrong; reversing it is deleting the extensions from the code and the table together. D7 is untouched: these are still extension lists.

### D9 — Storage authority

- **Status**: ruled
- **Why**: Dual stores (SQLite + TOML) create ambiguity about which is the source of truth. Shall's lesson: the file is the truth.
- **Ruling**: The TOML catalog file is the source of truth, and it is the *only* store. The TOML is what gets committed off-box.
- **Amended 10-06**: the derived index is deleted. It was written on every save and read by nothing — `db::load` and the schema-version gate had zero non-test callers, and the "fast queries (status, restorable-set)" the ruling names do not exist. Deleting it *satisfies* D9 rather than contradicting it: an index can only pay off by avoiding the parse, and the parse is what D9 forbids skipping. What went with it was not optional — five `FromStr` impls on the domain model existed only for its reader. See `why.md`, "One store, not two".
- **Measured 11-30** (a measurement, not a ruling; nothing was changed, and the figures for a read are from before the read in stretches, two entries down): what the ruling costs on a catalog of 250,000 files built by `tests/harness/real_home.rs`, which is 80.7 MB (a release build, an M6 with 16 GB). `stats`, which only reads, takes 0.8 s and 1.7 GB of memory; one `mark` of one file, which reads and writes, takes 1.8 s and 3.35 GB. The disk is 30 ms of that. The rest is the TOML library building a document of its own out of the text and again out of the catalog: parsing takes 0.7 s and rendering 0.8 s, and against the size of the file, reading it held 16 times its size in memory at the peak and writing it held 19.5 times its size (12-04: 1.6, the entry below). The multiple for writing, and the one for reading as the entry after the next gives it now, are what `tests/reading_and_writing_the_catalog_costs_what_the_register_says_tests.rs` holds the code to, within a tenth either way, so that neither the cost nor this register moves without the other. It counts what the process is holding at one moment. The gigabytes above are what the system charged, and for `mark` that is near the sum of the two peaks, though the read is over before the write begins. Seconds are not held: they moved threefold with what else the machine was doing. This catalog is lighter than a real one, at 322 bytes a file against the 437 of the home measured in `why.md`, "One store, not two", where the decline reasons are the bulk of the file and here they are 29% of it. The two agree on the rate, about 10 ms a megabyte to read and 22 to 27 to read and write; at that rate the 104 MB of that home would take some 2.2 GB to read, which nobody measured. To measure again: `cargo run --release --example a_catalog_the_size_of_a_real_home -- <dir>`.
- **Measured 11-30, one read beside a scan** (also from before the read in stretches): the same home laid out on disk by the same example with `--on-disk` (250,000 files, the checkouts as 40 git repositories with a pushed branch), scanned, and then read. The scan records 250,300 entries, the 300 being marked paths with no file, in a catalog of 86.7 MB.

  | On those 250,000 files | Time | Memory |
  |------------------------|------|--------|
  | `scan`, over a home it has scanned before | 14.2 s | 3.6 GB |
  | `status`, printing every entry | 1.1 s | 1.9 GB |

  A read is a thirteenth of a scan in time and half of it in memory. Of the scan's 14.2 s about 1.6 s is the file, going by the parse and render times above; its memory is all the file, since one `mark` on this catalog takes 1.9 s and 3.7 GB or more and walks nothing. Each figure is the fastest of four runs or more, taken while the machine was busy with other work: `stats` on this catalog took 0.92 s, where the 0.8 s above, taken on a quiet machine, scales to 0.86; and two scans in seven showed 2.4 GB. No test holds these. The home in `why.md` has a scan at 12 s and `status` at 1.1 s.
- **Built 11-30 on the owner's instruction, the read in stretches** (the ruling stands: the file is the only store, and every byte of it is still parsed, by the same library, with the same refusals). The measurement above says where a read's memory went: not into the catalog but into the document the TOML library builds of the whole text before any of it is read out. `catalog::toml::from_str` now cuts the text before a line that opens a `[[table]]`, about every 16 KB, and gives the library one stretch at a time, so its document is never of more than a stretch. Against the size of the file, reading it holds 4.4 times its size in memory at the peak, where it held 16; the text is 1 of that and the catalog as chive holds it is 3. Measured as before on the same two catalogs, the two builds run in turn on the same machine while it was busy, each figure the fastest and the smallest of nine runs under `/usr/bin/time -l` (the scans, of three):

  | | Before | After |
  |---|--------|-------|
  | `stats`, the 80.7 MB catalog | 0.76 s, 1.69 GB | 0.71 s, 0.55 GB |
  | `status`, the same | 1.11 s, 1.69 GB | 0.98 s, 0.55 GB |
  | one `mark` of one file, the same | 1.74 s, 3.38 GB | 1.71 s, 2.56 GB |
  | `stats`, the scanned home (250,300 entries, 85.9 MB here) | 0.87 s, 1.90 GB | 0.78 s, 0.59 GB |
  | `status`, the same | 1.19 s, 1.90 GB | 1.01 s, 0.59 GB |
  | `scan` over it | 13.2 s, 3.6 GB | 14.5 s, 2.4 GB |

  A read takes a third of the memory it took, and so does everything that reads: a `mark` and a scan each lose the same gigabyte and keep what the write costs, which this did not touch. It buys almost no time. The library parses every byte at the rate it did, 0.75 s for the 80.7 MB in process before and 0.74 s after; the tenth a read gains is memory the system no longer has to hand over, and the scan's time did not move (13.2 to 15.1 s before, 14.5 to 15.4 s after). A file whose stretches do not each stand alone is read whole, exactly as before and at the old cost: one with `meta` anywhere but first, a list written out as `files = [...]`, a multi-line string holding a line that starts with `[[`, a `[table.inside]` apart from its `[[table]]`. So is any file that does not parse, so that what is refused, and the words it is refused in, are the whole file's. chive writes none of these layouts. `a_file_laid_out_any_other_way_reads_as_it_does_whole` in `src/catalog/toml.rs` holds twenty such layouts to reading the same both ways. Reversing it is `from_str` calling `whole` alone, and the 4.4 here going back to 16.

- **Measured 12-04, the write, written here** (the writer lever of the Scale plan; the same catalog of 250,000 files, an i5-1035G1 with 11 GB, release): the text is rendered straight from the catalog, not through a document the TOML library builds first; writing it holds 1.6 times its size where the library's write held 19.5 (that figure, measured on the M6, held on this machine too — the test passed against it before this change). On this machine, rendering the 80.7 MB fell from 6.5 s to 1.2 s and rendering plus writing from 7.3 s to 1.6 s. The written bytes change where a value holds a quote, a backslash or a newline: the library chose a literal or a multi-line string, this writes one basic string with the short escapes, so every value stays on its line. Everything it writes reads back the same, and `the_written_catalog_is_laid_out_for_a_person_and_the_stretch_reader` holds the layout to `meta` first, one `[[table]]` a line, a sub-table after its element's keys. Reversing it is `to_catalog_string` calling `toml::to_string` again, and the 1.6 here going back to 19.5.

### D10 — Clean confirmation

- **Status**: ruled
- **Why**: Deletion must be previewed and confirmed. This mirrors Shall's removal guard (U26 rule).
- **Ruling**: `chive clean` requires confirmation unless `--force`. `--dry-run` prints what would be removed. With nobody there to confirm, nothing is removed and the exit is 3 (D47, 12-01).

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
- **Extended by D43 (11-30)**: from one file to a folder. A recipe the owner gives a folder is the recipe of every file in it, and outranks a guess for each of them the same way.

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
- **Ruling**: whether a verdict is sticky follows from its origin, and nothing sets it (D51):

  | Origin | It is | Meaning |
  |--------|-------|---------|
  | Owner (`mark` / `unmark`, or hand-edited) | sticky | Survives rescan until the owner changes it. |
  | Chive's own guess (a recipe a probe proposed, provable-dead, a hole) | recompute | Decided again from evidence every scan — and, for provable-dead, again when `clean` runs (D19, 11-28). |
  | Rule (`[[rules]]`) | sticky | Owner-authored policy, so treated as owner intent — but withdrawable by editing or removing the rule. |
  | Declaration (`[[backup]]`, D29) | sticky | The owner's written word, like a rule: it holds while the declaration is loaded and says so, and is withdrawn by editing the declaration or by no longer loading it. |

  **Corrected 12-01 (D51).** This entry said stickiness was a setting, and that a sticky guess of chive's own could be configured. No such setting was ever built and none is to be: a verdict that nothing may revise is a verdict nothing may correct.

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

  *Changed by D39 (11-29): the file in the way is **moved** to `<dest>.chive-backup`, and under `overwrite` moved aside and deleted once the recipe has succeeded; either way it is put back if the recipe fails.*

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
  | `home-only` | An imported root must live inside the current user's home. Otherwise refuse. |
  | `warn` (default) | Accept any absolute root, naming it loudly on import. A catalog from another machine, or a deliberate `chive scan /etc`. |
  | `any` | Accept anything. |

- **Corrected 11-30 (this table, not the code)**: the table marked `home-only` as the default. The default has been `warn` since the commit that built the ruling (bcc7552, 10-06), whose message says so and why: a catalog written on another machine names *that* machine's root, which by construction is not your home, so `home-only` refuses the migration chive exists for — it broke the cross-machine tests, which is how it was found. `target-state.md`, the README, the config template and the tests all say `warn`; only this table kept the first draft. A test in `src/config.rs` now reads the `(default)` marks out of this file and holds them against the code. Decided under the owner's instruction to fix whichever side is wrong; reversing it is changing the code's default and this table together.

- **Corrected 12-01 (the code, D48)**: "outside your home" is said of the place. The code compared the root, which a scan records resolved, with `$HOME` as it is spelled, so a home reached through a link was outside itself and a link in the home that leads out of it was inside.

- **Extended 11-28**: `restore --from <archive>` reads an archive without importing it, so the same judgement is asked there: when the root it would write into is the archive's own (no `--root` given) the policy above applies — named under `warn`, refused under `home-only`.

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
- **Built, never ruled**: that package names live in *kinds*. `dpkg`, `pacman`, `rpm`, `dnf`, `apk`, `xbps` and `brew` share the kind `system` — a package one of them found is installed by whichever of them the target has, on the assumption the name is the same. `cargo` and `go` are kinds of their own, because a crate name means nothing to `dpkg`. Where the assumption fails for a package, a declaration or a mark for that path says the right thing.
- **Corrected 11-30 (the documents, not the code)**: this entry and `target-state.md` listed the managers that share `system` as `apt`, `pacman`, `dnf`, `apk`, `xbps` and `brew`. No row is named `apt` — the Debian row is `dpkg`, which is what a catalog entry's `manager` argument holds and what `target-state.md`'s own list of shipped managers and catalog example say — and `rpm`, which has shared the kind since its row was written, was left out. Both lists now name the seven rows, and a test in `src/library/mod.rs` reads the two lists of names out of `target-state.md` and holds them against the built-in rows. Decided under the owner's instruction to fix whichever side is wrong; nothing about which managers share a kind changed.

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
  - **`[[backup]]` names a path, never a pattern.** No globs. *Changed by D43 (11-30)*: it was one exact path, so as not to answer #39. A row that names a folder now backs up every file in it; the row for the nearest folder decides, and a row for the file itself outranks it.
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
- **Not answered here**: D3. A file already at its place is left alone whatever its contents, as before. (D3 was ruled on 12-01, below.)


## Decided 11-29, under the owner's instruction to decide

On 11-29 the owner read an audit of the 11-28 rewrite — what the code did
against the brief, the spec, and what the software ought to do where nobody
had written it down — and answered it with: *"please fix every finding
thoroughly, at its root. make your own decisions."* D32–D42 are those
decisions. Each is **ruled by delegation**: made by the agent that did the
work, on that instruction, and the owner's to reverse like any other. Each
entry opens with what the audit found, on the real binary.

### D32 — "Backed up" is a promise about another machine (ruled by delegation 11-29)

- **Found**: of seven files a scan called backed up through git, three came back on an empty machine. The others were in a repository with no remote, in a commit never pushed, on a branch a clone would not check out, staged and never committed. A locally edited tracked file, and a package's config file the owner had edited, were called backed up as well.
- **Ruling**: a file is `backed-up` only when running its recipe on a machine that has nothing would bring back **this** file. Evidence that falls short leaves a hole, and the hole says what is missing.
  - **git.** A file is claimed when the branch being worked on follows a branch on a remote (else the remote's own default branch), the file is in that pushed branch's tree, and the work tree's copy does not differ from it. The recipe records the remote's `url` and the `branch`, both now required, and a clone checks that branch out. A repository with no remote, a branch with no upstream, a tracked file that is not pushed, and a file that differs from what is pushed each decline with their own reason.
  - **Packages.** A manager row may carry `changed` + `changed_match`: a command, run once per package, that lists the files whose content is no longer what the package ships. Such a file is declined. `dpkg` and `rpm` have rows. This narrows D28 without reversing it: a config file a package owns is still backed up by installing the package — unless the owner edited it, when installing the package would bring back a different file.
  - **Ignored versus untracked.** A file git has not been told about declines as *untracked* (new work, a real hole) or as *ignored* (the repository's own rules say git will never hold it), and a rule sees the difference as `git_untracked` / `git_ignored`.
- **Not built**: a `changed` row for `pacman`, `apk`, `xbps`, `brew`, `cargo` or `go`. For those D28 stands unqualified.
- **Cost accepted**: three more git commands per repository, and one verify per owning package (`dpkg --verify` reads every file of that package).

### D33 — `not-needed` does not mean "delete it" (ruled by delegation 11-29)

- **Found**: on a real 230,249-file tree, 167,533 files were holes, almost all of them ignored by a repository — virtual environments, caches, build output. The only way to take them out of the hole count was `not-needed`, and `not-needed` was exactly the set `clean` deletes. The brief's third state is "the owner said don't bother", which is a statement about backing up.
- **Ruling**: there are still three states. `not-needed` means *don't bother backing this up* and nothing more. Whether `clean` may delete a file is a separate statement, `removable`, that only ever accompanies `not-needed`:
  - the owner: `chive mark <path> not-needed --removable`;
  - a rule: return `"removable"` (`"not-needed"` leaves the file alone);
  - chive: a symlink to nothing, the one thing it may call dead (D19, D21).
  `clean` removes removable files and no others.
- **Why not a fourth state**: the question a state answers is "is this backed up?", and both kinds of `not-needed` answer it the same way. D19's guarantee gets stronger: deleting now needs the owner to have said *delete*, where before it needed them to have said *not needed*.
- **A dead link keeps where it pointed** (`dead_link_to`), and `clean` shows it. A link to a volume that is not mounted is indistinguishable from a link to nothing, and the target is the only thing the owner would need to make it again.

### D34 — A rule cannot call a file backed up (ruled by delegation 11-29)

- **Found**: `target-state.md` said two things. The table of who may produce a state gave a rule `needs-backup` and `not-needed`; the Rules section let it return `"backed-up"`, recorded as a hole. So a rule returning `"backed-up"` for a file chive *could* rebuild turned it into a hole.
- **Ruling**: a rule returns `"needs-backup"`, `"not-needed"`, `"removable"` or `()`. `"backed-up"` stops the scan and names the rule: a rule has no way of saying how. This corrects D21's "a rule may return any of the three".

### D35 — A mark on a folder speaks for everything in it (ruled by delegation 11-29; settles part of #39 and #41)

- **Found**: `chive mark Downloads not-needed` was accepted, recorded an entry for the directory, and did nothing for the files in it; `clean` then failed on the directory.
- **Ruling**: a `needs-backup` or `not-needed` mark on a path governs that path and everything below it. The deepest mark wins (ruled 10-06 for #41), and taking a mark back uncovers the one above. A directory has no entry of its own: what was said about it is recorded on each file inside, decided by the owner. A file that turns up later is covered without another word.
- **Settled by D43 (11-30)**: a recipe for a folder, which this entry refused rather than guessed. `backed-up` and `guess-first` on a folder were refused here; they now speak for everything in it like the other two.

### D36 — A path is named as it is on disk (ruled by delegation 11-29)

- **Found**: `mark`, `unmark` and `restore` read a path against the scan root whatever directory they ran in, and accepted a path that was not there. Standing in `~/Downloads`, `chive mark installer.dmg not-needed` marked `~/installer.dmg` — some other file, or none — and reported success. An absolute path inside the root was refused as "catalog is invalid".
- **Ruling**: a path the owner types is absolute, or relative to where they are standing, like a path given to any other command. It is resolved the way a scan resolves it and must land inside the scanned directory (for `restore`, the directory being restored into); otherwise it is refused, exit 3. A path that is not on this machine is still accepted (#45) and the answer says so.
- **Changed with it**: the harness, and every example in the docs, now runs chive from inside the home.

### D37 — A scan accounts for everything it meets (ruled by delegation 11-29)

- **Found**: a directory the scan could not read, a file with a backslash in its name (systemd writes them by the dozen), and a name that is not UTF-8 were all left out without a word, exit 0. A scan of a directory itself named `build` cataloged nothing. Two files `a\b` and `a/b` aborted the whole scan.
- **Ruling**: nothing is left out silently.
  - What a scan meets and cannot put in a state is recorded in the catalog (`[[skipped]]`: the path as seen, and why) and said by `scan`, `holes` and `stats`.
  - A backslash is a character in a name. On Unix it is kept as written; a catalog path is checked for `..`, `.` and empty segments under **both** readings of the separator, so the path stays contained on whichever machine joins it. This replaces "no backslash" in the containment rule.
  - The ignore list applies to what is found inside the scanned directory, never to that directory itself. A path that is not a directory is not scanned.
  - A scan says how many directories it did not enter because of their name, and where. The list itself is unchanged (#15 was still open; D46 settles it).

### D38 — A rescan keeps what has gone missing (ruled by delegation 11-29)

- **Found**: delete a tracked file, scan, and `restore` said "not in this archive". The case chive exists for — a file lost by accident — worked only if the owner never scanned again.
- **Ruling**: a `backed-up` entry whose file is gone is kept, `present = false`, and the scan says how many there are. Evidence that survives the file decides whether it is still owed: a package manager's records, a pushed branch. Where the recipe that claimed it cannot be asked any more — a link, a repository deleted whole — what it said last time stands. An entry whose evidence now says no (the file was removed from the repository) is dropped. `chive scan --forget-missing` drops them all; `chive status --missing` lists them.
- **Not answered**: D2 (a manager that restores by itself) and D3 (what "absent" means beyond "nothing is at the path"). (D3 was ruled on 12-01, below.)

### D39 — A restore replaces what it said it would, and puts back what it could not (ruled by delegation 11-29)

- **Found**: under `overwrite` and `backup` the plan said a file in the way "will be replaced", and nothing removed it: `ln` failed with "File exists". Under `backup` that left a `.chive-backup` copy beside an untouched original, which then made the next restore refuse. Package installs ran with no terminal and captured output, so a manager's question had nobody to answer it; `dnf reinstall` cannot install a package that is not there, which is every package on a new machine; the commands were hard-wired to `sudo`, which a root shell in a container does not have.
- **Ruling**:
  - For a recipe that writes the file itself, what is in the way is **moved**, not copied or written over: to `<dest>.chive-backup` under `backup` (kept), to `<dest>.chive-replaced` under `overwrite` (deleted once the file is back). If the recipe fails, what it displaced is put back. A directory in the way is never deleted: `overwrite` refuses it, `backup` moves it.
  - A link in the way is moved like anything else, so it is never written through. The refusal for "a link leading out of the root" now applies only where the occupant is left in place (a package manager's own files).
  - Commands run with the terminal attached: they read chive's input, and what they print is shown as it is printed.
  - A manager row says `root = true` instead of spelling `sudo`; `sudo` is used, and needed, only where chive is not root. `install` carries the manager's own "assume yes". A row may carry `repair`, run only if the file is still missing after `install`.
  - A link restored before what it points at is reported as restored, with where it points and that nothing is there.
  - A plan nobody answers (no terminal) exits 3, not 0. An explicit "no" is still 0. D47 holds every question chive asks to this, `clean`'s among them.
- **Not verified**: the built-in rows against the real `apt-get`, `pacman`, `dnf`, `apk` and `xbps-install`. They follow each tool's documented flags.

### D40 — Shell text an archive brings needs its own yes (ruled by delegation 11-29)

- **Found**: a catalog that says `decided_by = "owner"` over a `run-command` ran its shell text under `restore --from <file> --yes`. "Only the owner may call it" was a claim the file made about itself.
- **Ruling**: the machine's own catalog holds what its owner typed, and `--yes` covers it. An archive named with `--from` is a file from somewhere:
  - its shell text is shown in the plan, and runs only with `--run-commands` or a second, separate yes at the prompt. `--yes` alone refuses those entries by name, exit 3;
  - `import` lists the shell text a catalog carries and asks before making it this machine's own (`--yes` to skip the question);
  - an entry that says a *declaration* decided it may call an owner-only recipe only where a declaration loaded on this machine binds that path to that call.
- **What this does not claim**: that an archive is safe. A package name, a crate, a repository URL from an archive are run as written, and installing software is running it. The boundary is the plan the owner reads; this ruling makes sure a shell command cannot ride through on a yes that was given for something else.

### D41 — The catalog follows its owner and is never replaced unasked (ruled by delegation 11-29)

- **Found**: `import` over an existing catalog replaced it and every mark in it without a word — the loss a scan had just been taught to refuse. After importing the old machine's catalog on a new one, `scan` was refused for ever, because the root differed; the marks could not follow the owner.
- **Ruling**:
  - `import` refuses while this machine has a catalog, saying how many marks it holds; `--replace` is the owner saying so.
  - `chive scan <dir> --adopt` takes over a catalog written for a directory that is **not on this machine**: the marks are kept, the root becomes `<dir>`, and backed-up files not restored yet stay owed (D38). While the directory the catalog describes is still here, adopting is refused — that is a second tree, and it wants a second store.
  - One command at a time changes a store: the commands that write hold a lock, and a second one is refused rather than left to write back what it read. A command that has to fetch a declaration before it can read is one of them, for that once (D49, 12-01).
  - A catalog written before the three backup states is refused with that reason, not with a parse error. There is still no reader for it.
  - An entry a declaration decided records which declaration (`declaration = "<as the owner named it>"`), so a machine that has not loaded it can say which to load. A declaration named by URL may be held at a commit, tag or branch (`<url>#<rev>`); `library fetch` does not move a pinned one. A relative path in `config.toml` is relative to `config.toml`.
  - A link whose absolute target is inside the home directory but outside the scanned tree is recorded against `{home}`.

### D42 — What the owner installed is part of the archive (ruled by delegation 11-29)

- **Found**: `chive scan ~/` recorded no system packages at all. The catalog is one tree, and what `apt` or `brew` installed lives in another. "The `home.nix` you never wrote" is, more than anything, a list of packages.
- **Ruling**: a manager row may carry `list` + `list_match`: a command, run once per scan, that lists the packages the owner installed *on purpose* — `apt-mark showmanual`, `pacman -Qqe`, `brew leaves` — not the ones that came along as dependencies. They are recorded in the catalog as `[[packages]]` (name, kind, the manager that listed it), beside the files and not as files.
  - `restore` with no paths installs the packages this machine lacks, before any file, through the same `install-package` resolution as a file's (so the same kinds, and the same refusal by name where no manager fits). What this machine's own managers already list is left alone. Naming files restores files only.
  - A manager that is installed and cannot list its packages is named, in `[[skipped]]`, wherever holes are counted. Its packages are missing from the archive, which is different from there being none.
  - A package has no file to check, so its install succeeds when the command does, and the `repair` step is not used.
- **Not built**: versions (see below); `go` (it has no list of what was installed on purpose); removing from the target what the archive does not list — chive adds, and never uninstalls.
- **Corrected 11-30 (`target-state.md`, not the code)**: the commit that built this ruling gave `stats` a line for the recorded packages, pinned by a test, and left the sentence in `target-state.md` that counts the lines `stats` adds when they apply at two — the missing files and what the scan could not account for. The sentence was the side that was wrong: packages are in the archive by this ruling, and `scan` already says how many it recorded. It now names all three, and a test in `tests/holes_say_which_recipes_declined_tests.rs` reads the count out of `target-state.md` and holds it against what the binary prints. Decided under the owner's instruction to fix whichever side is wrong; reversing it is deleting the line from `stats` and the clause from the sentence together.
- **Not verified**: every `list` row. `brew leaves` could not run where this was written (the Homebrew there belongs to another user, which is how the "cannot list" path was found); the Linux rows follow each tool's documentation.

### Still open after 11-29

- **Nothing pins a version.** A restore installs the package as the repositories have it now and checks out the branch as it is now. Recorded as a non-goal in `target-state.md`; reversible.
- **Scale.** One TOML file is read and written whole by every command (D9, which has the measurement of 11-30). See `why.md`, "One store, not two", for what that costs at a quarter of a million files.
- D1, D2, D12; #42. #39's folder recipes were on this list until D43, #41's grouped rendering until D44, D3 and D7 until they were ruled on 12-01, D4, with #44, until it was ruled later the same day, #15 (the default ignore list) until D46 after that, and #61 until D45 after that. `docs/PLAN-2026-12-01.md` puts everything still unresolved, here and elsewhere in this file, in the order it has to be settled in.

## Merging the spec-conformance attempt (11-29)

A second attempt at the same rewrite (`ink-farm/2026-11-29-conformance`) worked
from the same base and changed 25 files; this one changed 51. Both were held
against the spec, and where they disagreed the ruling above decided it:

- **Rejected: a scan that names what it could not record only on stderr.** That
  attempt left the file out of the catalog and said so once while printing. D37
  says a scan accounts for everything it meets, and `holes` and `stats` can only
  count what the catalog carries. Ours records them and names them; that stands.
- **Rejected: refusing a directory in the way under `backup`.** `target-state.md`
  says a directory is never deleted — `overwrite` refuses the entry, `backup`
  moves the directory aside whole. That attempt made `backup` refuse it too.
- **Kept: a link in the way is moved as the link it is.** Copying a link follows
  it, so the backup would hold the target's text and a package manager would
  write through the link into a file the owner made themselves. D39 forbids
  exactly that write. `set_aside` now renames a link whatever the entry is.
- **Kept: the policy tests** for what is in the way, less the directory case
  above.
- **Not carried over: the spec-output conformance test** (464 lines, which reads
  the example blocks out of `target-state.md` and holds them against the
  binary). Its blocks describe one machine's example run, and the examples no
  longer match what the ruled behaviour prints — the document has to be
  re-derived from the binary first, which is its own piece of work, and the
  branch keeps the test in the meantime.

Found while merging, and ruled here: **a manager whose own listing says its file
or command is not there is not installed on this machine.** The `apk` row runs
`cat /etc/apk/world` on any Linux; where that file is missing, nothing was lost,
so the manager is absent rather than unread, and a scan does not name it.

## Decided 11-30, under the owner's instruction to write the answer

#39's recipe half had been refused rather than guessed since D35, and four
documents called it the owner's. On 11-30 the owner was given the question in
one sentence and what each answer would cost — each one built in a throwaway
copy and run against the suite — and answered: *"write the answer into the
decisions file in the project own voice and make the code agree."* No answer
was named. D43 is therefore **ruled by delegation**, like D32–D42: made by the
agent that did the work, on that instruction, and the owner's to reverse.

### D43 — One recipe may stand for a folder, and `{dest}` is still one file's place (ruled by delegation 11-30; closes #39)

- **Found**: the refusal held only at the `mark` verb. A `backed-up` mark that reached a folder any other way — written by hand, or made before the folder existed — gave the *directory* an entry of its own, counted as a file and called backed up, while every file in it stayed a hole; on a new machine `restore` ran that recipe once with `{dest}` as the folder. The code had half-answered the question the register called open. A `[[backup]]` row and a hand-written `guess-first` for a folder were dropped without a word.
- **The question**: when the owner gives one recipe for a folder, is `{dest}` the folder — the recipe runs once and must produce the tree — or each file in it?
- **Ruling**: each file. A recipe given to a folder is the recipe of every file in it, and `{dest}` and `{path}` mean there what they mean everywhere: one file's place, one file's catalog path.
  - **It is the same call on every file.** The mark is stored once, on the folder (D35); each file below carries the call, decided by the owner. Nothing stands for the folder, and the catalog gains no field.
  - **Running once is D31's doing, not a second meaning of `{dest}`.** Entries that need the same command share it. A recipe that names neither `{dest}` nor `{path}` comes out the same for every file in the folder, so it runs once and restores them all (`tar xf /mnt/nas/emacs.tar -C '{root}/conf'`). One that names either runs once for each file (`cp '/mnt/nas/{path}' '{dest}'`). `mark` says which it will be.
  - **Every mark on a folder speaks for what is in it**, `guess-first` included: D35 refused it for the reason it refused a recipe. Deepest wins as before — a file's own mark, or a nearer folder's, outranks the folder's recipe — and taking a mark back uncovers the one above.
  - **A `[[backup]]` row may name a folder**, and then backs up every file in it. The row for the nearest folder decides; a row for the file itself outranks it. The order between mark, rule, declaration and guess is unchanged.
  - **A file that goes missing from the folder is still owed** by the folder's recipe (D38). A folder that is gone whole is still a folder while the catalog owes a file that was in it.
- **Why not `{dest}` as the folder**: it was built and measured — three times the change, over eight files instead of three. Every entry needs a field naming the folder its recipe was given for; `{dest}` means two things depending on where the recipe was said; a recipe written per file cannot be given to a folder at all; and what is "in the way" (D24) becomes a whole directory. The one thing it buys, `git clone <url> '{dest}'` said of a folder, is written `'{root}/<folder>'` under this ruling — and a repository cloned in place is already one clone by chive's own guess (D31).
- **Why not "no"**: the tree chive cannot guess — a copy on a NAS, a tarball — stays one mark per file, which is #39's complaint.
- **What it costs**:
  - A file that turns up later in the folder is called backed up on the owner's word, as any marked file is; only `restore` finds out if the recipe does not make it (exit 1, "the commands succeeded, but nothing is at …"). `chive mark <file> needs-backup` inside the folder says otherwise.
  - A tree command written with `{dest}` — `git clone <url> '{dest}'` — runs once for each file, aimed at that file's path. chive cannot tell it from a per-file command. `mark` says how often the recipe will run, and the plan shows every command before any runs.
  - A path that is not on this machine is one file's unless the catalog owes files below it: the files of a folder are known only from a scan. So a folder's recipe cannot plan a folder no machine has scanned (#45 stays per file), and a mark made on an absent path goes from "this path" to "every file in it" when a folder turns up there.
- **Not built**: a token for the folder itself, which would let one library recipe be written for folders (`{dest}` would keep its meaning; the entry would need the field above). `restore <folder>` and `--exclude <folder>`: both still name files. Globs.

### D44 — `status` lists the files of one mark as one group (ruled by delegation 11-30; #41's grouped rendering)

The owner's instruction on 11-30 was that rows that belong to one another
should be rendered as one group rather than twice, in the smallest honest
version, and then that two rows that look alike but belong to different groups
must not be joined. No shape was named, so this is **ruled by delegation** like
D43, and the owner's to reverse.

**What makes two rows a group.** Two rows of `status` are one group when all of
these hold: one mark of the owner's decided both files; the rows stand next to
one another; the same lines stand under both. If any one of them fails, each
row keeps its own lines.

- **Found**: `status` printed what it says under a row — the recipe call, that a link points at nothing, that `clean` may remove the file, that the file is not on this machine — again under every row. Since D43 one mark on a folder gives every file in it the same call, so a folder of a thousand files printed one call a thousand times.
- **Ruling**: the paragraph above, which `two_rows_are_one_group_exactly_when_the_register_says` reads out of this file and holds to the binary: it names the same conditions, in a home where they all hold the rows are one group, and for each condition there is a home where it alone fails and they are not. A group's rows come first, one for each file as before; then a line that counts them, `the 3 files above:`; then the lines, once.
  - **Reading alike is not belonging.** Two files the owner told the same thing one at a time are two marks, and each keeps its own lines. So do two folders told the same thing: two groups, never one. The first build of this joined any neighbours with the same lines beneath; that was the over-reach the owner's second sentence names.
  - **What chive, a rule or a declaration decided is never grouped.** The catalog records no one thing such rows hang from — only that they came out the same — so they print as they did before this ruling.
  - **A row outside a group prints as it did**, and so does a row with nothing under it.
  - **Every file keeps its row, in the catalog's order.** Nothing is folded away, so `status | grep <path>` finds what it found.
  - **The counting line is not decoration.** Without it a line under several rows reads as the last row's alone.
  - **A file that is not here leaves the group**, because "not on this machine" is said of it and not of its neighbours. A file with a deeper mark of its own was never in it (D35).
- **Why not a heading for the folder** (the hierarchy D17 and D35 name): a heading above indented rows changes every line `status` prints. It can be built on top of this; it was not asked for by "smallest".
- **Not built**:
  - A group for the files of one `[[backup]]` row that names a folder — the parallel of a folder's mark. The catalog records the declaration and not the row, and `status` does not load the library; telling two rows apart needs one or the other.
  - A group for the files one package owns. Their calls are equal, which is resemblance until something records the package as the thing they share.
  - `holes`. It lists by size, so neighbours there are not relatives, and its table of recipes already counts each reason once.
  - Files of one mark that are not next to one another. Bringing them together means reordering the list.
  - `restore`'s plan, which already lists the files of one command under it.
- **What it costs**: the lines of a group stand under its last row, so in a long group they are far from the first. A script that read the line under a row as that row's has to read the counting line too.
- **Reversing it**: `SaidBeneath` and the grouping in `cmd_status` in `src/cli.rs`, `tests/status_lists_the_files_of_one_mark_as_one_group_tests.rs`, and the sentence about groups under `chive status` in `target-state.md`.
- **Not read**: `why.md`, and `target-state.md` beyond the `chive status` paragraph — the instruction was to read this register's entries for #41 and the rendering code only. Nothing was added to `why.md`; the reasons are here.

## Decided 12-01, under the owner's instruction to pick one and settle it

Six decisions were still on the open list: D1, D2, D3, D4, D7 and D12. On 12-01
the owner's instruction was: *"Pick the one of those whose answer the code most
depends on, settle it the way #39 was settled: the ruling written into
decisions.md in the project own voice, then the code made to agree, then a test
that pins the ruling to the code."* No answer was named. D3 is therefore
**ruled by delegation**, like D32–D44: made by the agent that did the work, on
that instruction, and the owner's to reverse.

**Why D3.** The table at the top says of each of the other five that no code
waits for it: Rust is what is on disk (D1); a restore manager is a non-goal and
the catalog does not preclude one (D2); the owner brings their own storage
(D4); extension lists are built, and MIME can be added without changing the
catalog (D7); the GUI is phase 2 (D12). D3 is the one question the program
asks while it runs. Every `restore` asks it of every file, in three places, and
D31 and D38 each wrote "not answered" beside it.

### D3 — A file is absent when nothing that could be the file is at its place (ruled by delegation 12-01)

**The ruling.** A file the archive owes is absent from the machine that
restores when nothing is at its place, or a directory is. Anything else there
is the file, and chive does not look inside it.

| What is at the file's place | The file is | `restore` under `refuse` | A recipe that leaves it there has |
|---|---|---|---|
| nothing | absent | rebuilds it | failed |
| a directory | absent | refuses it by name | failed |
| a file, whatever is in it | here | leaves it alone | restored |
| an empty file | here | leaves it alone | restored |
| a link that leads to a file | here | leaves it alone | restored |
| a link that leads to a directory | here | leaves it alone | restored |
| a link that leads nowhere | here | leaves it alone | restored |

`a_file_is_here_or_absent_exactly_as_the_register_says` reads this table out of
this file and holds every row to the binary twice: it leaves that thing at a
file's place and restores under `refuse`, and it restores with a recipe that
leaves that thing there. A row the test has no shell text for fails it, and so
does a row it has that the table lacks.

That test follows this table, so it would follow a reversal written here and
built. `only_nothing_and_a_directory_make_a_file_absent`, beside it, does not
read this file: it holds the binary to the same seven verdicts as they are
written in the test, and `only_nothing_and_a_directory_are_not_the_file` holds
`occupant` to them in `src/restore.rs`. Reversing this ruling means changing
those two as well, by hand, and saying so.

- **Found**, on the real binary: `restore` already had one answer — "is anything at the path", an lstat — and asked it in the plan, before a step that is only for a file still missing, and after the commands had run. It was the right answer for everything but a directory:
  - A directory where a backed-up file belongs was listed under "Already here, left alone" by the default policy, `refuse`, and the restore exited 0. The other two policies already knew it was not the file: `backup` moved it aside whole, and `overwrite` refused it by name.
  - A recipe that left a directory at the file's place — `mkdir '{dest}'`, or D43's tree command aimed at one file, `git clone <url> '{dest}'` — was reported `restored`, exit 0.
  - A clone that left a directory at a file's place made the checkout after it, which is only for a file still missing, not run.
  - Under `backup`, a directory in the way of a file a package owns was copied as a file is. The copy failed, so the install never ran for it, and the failure said a copy of what was there had been kept when none had.
- **The question**: the archive owes a file, and on the machine that restores something is at its path. Is the file there?
- **Ruling**: the paragraph and the table above.
  - **Nothing is compared.** Not the contents, not the size, not the date. The catalog holds a recipe for a file, with a size and a date, and no hash (D26). Nothing pins a version, so what a recipe rebuilds may honestly differ from what was scanned. And a file that differs is as likely the owner's newer work as damage, which a restore does not clobber (D15).
  - **A directory is the one thing chive can know is not the file.** The catalog never holds a directory (D43): every entry is a file or a link. No record of what the file was is needed to say so.
  - **A link is the file, wherever it leads.** The question is asked of the path and never of what a link points at. A link to nothing is there, and writing over it would clobber what it is about to name. A link to a directory is a link.
  - **Absent does not mean "rebuild it".** Where nothing is, the file is rebuilt. A directory is absent *and in the way*, and what happens to something in the way is D24's: `refuse` refuses the entry by name and exits 3, and no longer says "already here"; `backup` moves the directory aside whole, whatever the recipe; `overwrite` refuses it as before, because a directory is never deleted.
  - **One question, asked one way.** The plan, the step that is only for a file still missing, and the check after the commands all ask it of `occupant` in `src/restore.rs`. A recipe has restored a file exactly when this table says the file is here.
  - **A package is absent when this machine's own manager does not list it** (D42). Unchanged, and said here because it is the same question about the other thing an archive holds.
- **Why not "anything at the path"**, which is what was built: it told the owner a file was here on a machine where it was not, and exited 0 on a tree that did not match the archive.
- **Why not call an empty file absent**: a download that died leaves one, and so does the owner — `.hushlogin`, `.keep`, a lock file. chive cannot tell the two apart, and rebuilding over the second is the clobbering D15 forbids.
- **What it costs**:
  - A restore that met a directory in a file's place exited 0 and now exits 3, with the entry under "Refused". A script that took 0 for "this machine matches" was being told something untrue.
  - A file that a failed recipe left half-written is here on the next restore under `refuse`. chive names the failure when it happens and leaves what the recipe wrote, which is not chive's to delete; the owner removes it, or restores under `backup`.
  - The wrong kind of thing is here: a file where the archive owes a link, a link where it owes a file. The catalog records how a file is rebuilt, not what kind of thing comes out.
- **Not built**:
  - A check the owner asks for by name — is what is here what was scanned — which D2's restore manager would need. The catalog would have to record a hash first.
  - A way to rebuild one named file that is here without changing the policy for every file.
  - **The machine that scans is not touched.** There a folder that turns up where a file was is a folder (D43): the files in it are cataloged, a mark on the path now speaks for them, and the entry for the file that was there goes without being listed as missing. That is the same reading of the disk — the file is not there — but nothing says so, and whether a scan should name it is not ruled here.
- **Reversing it**: `Occupant` and `occupant` in `src/restore.rs`, which stand where `present` stood in the plan and in `apply`; the directory arms of `in_the_way`; `tests/a_file_is_absent_when_nothing_or_a_directory_is_at_its_place_tests.rs` and the unit test named above, which state the ruling themselves; this table; and the Non-goals line in `target-state.md`.
- **Not read**: `target-state.md` and `why.md`. The instruction was to read the open list and the code it names. Three lines elsewhere called D3 open and were corrected by their own words, without reading around them: the Non-goals line in `target-state.md`, one clause in `why.md`, and the item in `PLAN.md`. Neither document says anything else about this ruling; the reasons are here.

## Decided 12-01, the next one, under the same instruction

Five decisions were on the open list after D3: D1, D2, D4, D7 and D12. The
owner's instruction, later on 12-01, was: *"Settle the next open decision from
the list at the end of docs/spec/decisions.md - D1, D2, D3, D4, D7 or D12,
whichever the code most depends on now."* D3 was already ruled. No answer was
named. D7 is therefore **ruled by delegation**, like D3 and D32–D44: made by
the agent that did the work, on that instruction, and the owner's to reverse.

**Why D7.** It was the only open decision a source file named:
`src/model/category.rs` pointed at it to say the list of categories could grow.
And it is the only one of the five the program answers while it runs — every
scan, of every file. A ruling on D1 changes no line, because Rust is what is on
disk. D2 and D12 are about things that are not built. D4 has code built so as
not to answer it: `restore --from` takes a file path and nothing else.

### D7 — What a file is, is read from its name (ruled by delegation 12-01)

**The ruling.** A file's category is read from its name. chive does not open a
file to say what it is. Where the name says nothing, the recipe that backs the
file up says, if its row in the library has a `category`, whoever chose the
recipe. A file neither speaks for has no category.

| The name | The recipe | The category |
|---|---|---|
| has an extension in the table (`scan.png`) | any, or none | the name's, whatever is in the file |
| says nothing (`README`, `sh`, `.bashrc`, `notes.xyzzy`) | has a `category` (`install-package`) | the recipe's |
| says nothing | has none, or the file is not backed up | none; `status` shows `-` |

"The table" is the Categories table in `target-state.md`, which a test in
`src/model/category.rs` already holds to the code in both directions (D8).

A name speaks through its extension and through nothing else. The extension is
what follows the last dot inside the name, and the dot a name begins with is
part of the name. So `README`, `sh`, `.bashrc` and `.env` have no extension,
and `.tmux.conf` has `conf`.

- **Found**, on the real binary:
  - Extension lists were what ran, and only they. A PDF named `scan.png` was an `image`. A PNG named `README` had no category.
  - A path that is not on the machine got its category the same way: `chive mark Pictures/gone.nef backed-up …` recorded an `image` "for the one that restores", with no file to open.
  - **One rule was built in one place and not its siblings.** `target-state.md` says a backed-up file whose extension says nothing takes its recipe's category. That held where chive guessed the recipe and where a declaration gave it. It did not hold where the owner gave it: `bin/tool`, marked `backed-up` with `install-package`, was shown `-`, and so was every file below a folder marked that way (D43). The same file, with the same recipe, was a `program` or nothing by who had chosen the recipe.
  - A file that had gone missing (D38) kept whatever category the catalog last held, copied, and was not asked again.
  - **A name with no dot in it was read as an extension.** `bin/sh`, `bin/go` and `bin/lua` were `code`, `bin/tar` was an `archive`, and a file called `raw` was an `image`. Because the name comes first, a `bin/lua` that a package owns was `code` and its recipe was never asked.
  - **A name that begins with a dot was not read at all.** `.tmux.conf`, `.eslintrc.json` and `.gitlab-ci.yml` had no category, though each ends in an extension the table has. No document said so. The line that did it has been in `classify` since the scaffold of 09-05, and the only dot-file its tests named was `.bashrc`, which has no extension under either reading.
  - `category.rs` said the category is stored as a string "so the taxonomy can grow without a schema change", and pointed here. That is not so: a catalog that names a category this chive does not have is refused whole, as a parse error.
- **The question**: is a file what its name says, or what its first bytes say?
- **Ruling**: the paragraph and the table above.
  - **A category decides nothing.** No rule reads it, no recipe is chosen by it, and `restore` does not look at it. It is one word on a row of `status` and one line in the catalog. A wrong one costs a wrong word, so the question is only which source is honest and cheap.
  - **The archive speaks of files that are not there.** A file a rescan keeps after it has gone missing (D38), a path the owner marks before it exists, and every file on the machine that restores have a name and nothing else. Reading bytes would leave the catalog holding two kinds of category: one read from the file where it happened to be there on the day of the scan, one read from the name where it was not.
  - **The name is what the owner reads.** The category stands on the same row as the path, and the path is the key (D6). `image` beside `scan.png` can be checked by eye. `document` beside `scan.png` is a claim the owner would have to open the file to believe.
  - **It is the same answer on every machine.** The lists are in the binary and written once more in `target-state.md`. There is no table of signatures that differs by machine or by version, and nothing to install.
  - **A scan opens no file to classify it.** A file chive cannot read still has its category.
  - **The recipe is the second voice, and it does not matter who chose it.** A file a package owns is a `program` because `install-package` says so, whether chive guessed that recipe, a declaration gave it, the owner marked the file, or the owner marked the folder it is in. The name still comes first: `etc/tool.conf` is `config` under the same recipe.
  - **An extension is the only way a name speaks.** A name that is itself a word from the table is a file called that, not a file of that kind: a binary called `sh` is not shell source. The dot a dot-file begins with is how its name is spelled, so `.env` has no extension, and what follows a later dot is one like any other: `.tmux.conf` is `config`.
  - **One place decides.** `Scanner::category_of` in `src/scan.rs` is asked for every entry a scan or a verb writes, a missing file's included, and `classify` in `src/model/category.rs` is the one reading of a name it asks.
- **Why not read the bytes**, the other side of the question: for the reasons above, and because it buys a word nothing acts on at the price of opening every file on every scan.
- **Why not read the bytes only where the name says nothing**: that is where it would help most — `README`, `bin/run` — and it is the same split. The file would have a category while it is there and lose the means to have one when it is not. For the files chive can explain, the recipe already answers.
- **What it costs**:
  - A name can lie, and chive believes it.
  - A file whose name says nothing and that no recipe explains has no category: `README`, `Makefile`, a script with no extension, a dot-file with none (`.bashrc`, `.env`). `status` shows `-`.
  - An extension the table does not have is no category until the table and the code both have it.
  - Changed by this ruling: a file with a silent name that the owner backed up with `install-package`, by its own mark or its folder's, is now a `program`. A missing file's category is asked again on every scan, so one edited by hand in the catalog is put right, as it already was for a file that is there. A file whose whole name is a word from the table (`bin/sh`, `raw`) has lost the category it had, or has its recipe's. A dot-file with an extension (`.tmux.conf`) has gained one.
- **Not built**:
  - Any reading of a file's contents, and any dependency for it.
  - A way for the owner to say what a file is, by mark or by an extension list in the config.
  - **A catalog that names a tenth category.** A chive that does not know the word refuses the whole catalog. So adding a category is a change to the catalog format, and the comment that said otherwise now says this. Whether such a catalog should be read, with the word kept or dropped, is not ruled here.
  - **The `extension` a rule sees is not touched.** The owner's rules (D21) are given an `extension` of their own, computed in `src/rules.rs` and not by `classify`, and it reads a name differently: `.bashrc` has the extension `bashrc`, `.env` has `env`, and `proj.d/README` has `d/readme`, because the last dot is looked for in the whole path. A rule decides a state, which a category never does, so that fact belongs to D21 and is not changed under this ruling. The two readings now disagree in the open.
- **Reversing it**: `category_of` in `src/scan.rs`, which would need the scan root and the bytes; `classify` in `src/model/category.rs` and its two tests about names without an extension and dot-files; `tests/a_files_category_is_read_from_its_name_and_never_from_its_bytes_tests.rs`, which states the ruling itself and gives every file the real signature of another kind of file; the two sentences under the Categories table in `target-state.md`; the first two paragraphs of "Categories as extension lists" in `why.md`; this entry.
- **Checked by building the reversal**: with a reader of signatures put first in `category_of`, `what_is_in_a_file_does_not_change_what_its_name_says` fails on its first row — `Pictures/scan.png`, with a PDF inside, comes out a `document` — and three more of that file's tests fail with it. With the reader put after the name, that test passes and `a_name_that_says_nothing_leaves_a_file_without_a_category_whatever_is_in_it` fails instead: `README`, with a PNG inside, comes out an `image`. Two more fail with it. No test that existed before this ruling failed either way.
- **Not read**: `target-state.md` beyond its Categories section, and `why.md` beyond "Categories as extension lists". The instruction was to read this entry and the code it names; the code's own test reads that one section, and the why entry is its pair. `PLAN.md`'s line that lists D7 was struck by its own words.

## Decided 12-01, the first of the plan, under the owner's instruction to order what is open

Four decisions were on the open list after D7: D1, D2, D4 and D12. The owner's
instruction, later on 12-01, was to write one ordered plan of everything
unresolved — *"every unresolved decision and open item, the order they must be
settled in, what each unblocks, and the proof each needs"* — and then: *"settle
the top one the way #39 was settled, through to a green suite."* The plan is
`docs/PLAN-2026-12-01.md`. No answer was named. D4 is therefore **ruled by
delegation**, like D3, D7 and D32–D44: made by the agent that did the work, on
that instruction, and the owner's to reverse.

**Why D4 is first.** Three other open things cannot be settled before it.
Scale is a change to the one store (D9), and whether the store may stop being a
text file a person reads and commits depends on whether the store is the thing
that leaves the machine. D2's manager restores from an archive, and has to be
told where one is. #44 — a decision that never reaches the archive — is this
question under another number. Against that, D1 holds up only D12, and D12
only #42.

### D4 — The archive is the store, and the owner carries it (ruled by delegation 12-01; settles #44)

**The ruling.** The archive is the store: the directory chive keeps its
catalog in. What the owner says is in it when the command returns. The owner
is the one who takes it off the machine — to a repository, a synced folder, a
disk — and chive sends it nowhere. Any other file that holds a catalog is a
copy, as it was when it was written.

| The file | It is | What the owner says next is in it |
|---|---|---|
| `catalog.toml` in the store | the archive | yes |
| the file a link at the store's `catalog.toml` leads to | the archive | yes |
| `catalog.toml` in the directory a link at the store leads to | the archive | yes |
| `catalog.toml` in a store named with `--config-dir` | the archive | yes |
| a file written by `export --to` | a copy | no |
| a file written by `scan --to` | a copy | no |
| a file read by `restore --from` | a copy | no |
| a file read by `import --from` | a copy | no |

`a_file_is_the_archive_or_a_copy_exactly_as_the_register_says` reads this table
out of this file and holds every row to the binary: it lays out a machine on
which that file holds a catalog, marks a file, and looks in it. A row the test
has no machine for fails it, and so does a machine it has that the table
lacks.

That test follows this table, so it would follow a reversal written here and
built. `only_the_store_holds_what_the_owner_said_last`, beside it, does not
read this file: it holds the binary to the same eight verdicts as they are
written in the test. Reversing this ruling means changing it as well, by hand,
and saying so.

- **Found**, on the real binary:
  - **The way off the machine that the documents taught was a copy.** `README.md` said `chive export --to catalog.toml`, then commit that file. A `mark` after it changed the store and not the copy, exit 0, and nothing said the copy was behind. That is #44 as it was filed, and it was still so.
  - **A catalog alone is not enough to restore from.** A file marked `backed-up` with a recipe out of the store's own `library/` was refused on a new machine that had been given the catalog file: `no recipe named … in this machine's library`, exit 3. The same store, copied whole to another new machine, restored it with `chive restore` — no `--from`, no `import`. The owner's recipes, their rules, their ignore list and the names of their declarations are in the store beside the catalog, and in no copy of it.
  - **A catalog the store only linked to was cut loose by the first write.** With `<store>/catalog.toml` a link to a file in the owner's dotfiles repository, the next command that wrote the catalog put a plain file where the link had been. The repository's file stayed as it was from then on, exit 0, without a word. This is #44 again, for the owner who had already done what this ruling asks.
  - A copy written with `export --to` onto that linked file took no lock, since the file is not under the store's directory, so it could write back over what another command was recording.
  - **The spec had said both things.** Store layout calls the directory "git-worthy (the versionable part)" and the catalog "the versionable artifact *and the only store*", and the Non-goals leave syncing it to the owner. The same document said of `scan --to` that "the archive is updated by the scan itself": a second file, called the archive.
- **The question**: a store is on the machine, and something has to outlive the machine. Are they one thing or two — and if two, who keeps the second one current?
- **Ruling**: the paragraph and the table above.
  - **One file, so there is nothing to keep current.** D9 made the catalog the only store because two of them leave it unsaid which is true. An archive beside the store is the second one again. `mark`, `unmark`, `scan`, `clean` and `import` write the store's catalog, and no other file unless the owner names one with `--to`, so what was said last is in the archive by construction and not by a step someone remembers.
  - **The store is a directory, and the directory is what is carried.** `catalog.toml` says which recipe backs up a file. `library/` and `config.toml` say what the owner's own recipes are, which declarations to load, and which rules decide. A catalog that leaves without them is refused, entry by entry, on the machine that restores.
  - **Where the store is, is the owner's to say**, by any of the four ways in the table. Through a link the catalog is replaced where it is kept, and the link stays the link the owner made: `where_it_leads` in `src/catalog/mod.rs` is asked by the one function that writes a catalog. A link to a file that is not there yet is where the first scan writes.
  - **chive sends it nowhere and fetches it from nowhere.** It makes no commit, pushes nothing and uploads nothing, and no setting names a second place: `config.toml` has no key for one, and a key that tries is refused as unknown. The Non-goal stands as it was written, and is now a ruling.
  - **A copy is the owner's, and chive keeps no account of it.** `export --to` and `scan --to` write one; `restore --from` and `import --from` read one and do not write it. A copy is right for what it is for — a file to hand to somebody, a snapshot on a stick — and carries the catalog and nothing else.
  - **On another machine, a store put where a store goes is that machine's store.** `chive restore` rebuilds from it, and `chive scan <dir> --adopt` makes it describe the new tree (D41). `--config-dir` reads one where it lies.
- **Why not a second place that chive keeps current** — `archive = "<path>"` in `config.toml`, written by every command that writes the store, which is what #44 proposed: it was built in a throwaway copy. It is 16 lines and breaks none of the 371 tests. Then a mark written by hand into the committed file — which `why.md`, "Marks are conveniences, the catalog is the interface", promises is as good as one made by a verb — was erased by the next command, exit 0, because the store is what is read. The archive, lying in the scanned home, was cataloged as one more file and called a hole. And it carries the catalog alone, which is the refusal found above.
- **Why not a setting for where the one catalog is kept**: a link already says it, and now holds. A setting would also take the catalog away from the `library/` and `config.toml` it cannot be restored without. Not built, not measured.
- **Why not have chive commit and push**: `target-state.md` has called that a non-goal since the first draft, and the reasons have not moved. Credentials, a network, a push that fails after the mark it was for has succeeded, and two machines that disagree would all become chive's. A store in a repository is one `git commit` away from safe, by a tool the owner already trusts with everything else.
- **What it costs**:
  - **An archive that has never left the machine dies with it, and chive does not say so.** The store is the one directory a scan never catalogs, so not even D32's question — would this come back on a machine that has nothing — is asked of the thing every other answer is written in.
  - **A store is trusted whole.** Its catalog is this machine's own under D40: shell text in it runs on the yes that approves the plan, where the same catalog named with `--from` needs a yes of its own. Measured both ways. A store's `library/` may define a recipe that runs anything. So a store is carried from the owner's own machines; an archive from anybody else is a file, named with `--from`.
  - **The catalog is as big as it is, in a repository.** Measured on the catalog of 250,000 files that D9's figures are for, 80.7 MB: git takes 0.4 s to add it and holds it in 7.3 MB. One `mark` is a change of 13 lines to a person and a second 7.3 MB to git until `git gc` packs the two into 6.0 MB. GitHub warns about a file over 50 MiB and refuses one over 100 MiB; the fixture is 77 MiB, and the real home measured in `why.md`, "One store, not two", at 104 MB, is 99. So Scale has a second reason, and a limit on its answers: whatever makes the store cheaper has to leave it a text file a person can read in a diff.
  - **One store is one tree** (D41). Two machines cannot both write one archive. Each has its own, in a directory or a branch of its own.
  - **Every scan changes the file**, if only in the time it records. A store in a repository has something to commit after each one.
  - **Two things in the store are not the archive**: `.lock`, and the checkouts under `declarations/`, which `config.toml` names by URL and any machine fetches again. chive writes no ignore file for them.
  - **A catalog the store links to, lying inside the scanned tree, is a file of that tree**, and a scan catalogs it like any other. Only the store's own directory is left out.
- **Not built**:
  - **Saying whether the archive has left the machine.** It would be D32's question asked of the store, and for a store in a repository chive already knows how to ask it. It is the first thing this ruling makes possible to ask, and it is a line in `scan` and `stats` that nobody has ruled on.
  - `restore --from` naming a store, or a URL. A store is read with `--config-dir`; a URL is something the owner clones.
  - An ignore file, or keeping `.lock` and `declarations/` somewhere else.
  - Bringing two catalogs together. An archive from one machine and the marks made on another are still one or the other (`import --replace`).
  - **Left as they are**: `export` with no `--to` writes the store's catalog over itself, which puts a catalog edited by hand back in chive's own layout and does nothing else; and `scan --to`, which is a scan and a copy in one command.
- **Reversing it**: `where_it_leads` in `src/catalog/mod.rs`, and the lines that ask it in `atomic_write` in `src/catalog/toml.rs` and `Store::holds` in `src/store.rs`; `tests/the_archive_is_the_store_and_the_owner_carries_it_tests.rs`, which states the ruling itself; "The archive" in `target-state.md`, with the sentences under Store layout, `chive scan`, `chive export` and the Non-goals that now point at it; "The archive is the store" in `why.md`; the two flows at the top of `README.md`; this entry. A second place needs a key in `Config`, and `no_setting_names_another_place_for_the_archive` names the four spellings it refuses today.
- **Checked by building the reversal**: with the catalog renamed over a link, as it was, four tests of that file fail — the link's row of the table, the same file in `only_the_store_holds_what_the_owner_said_last`, and the two tests about links. With `archive.path` added to `config.toml` and written by every save, the 16 lines above, `no_setting_names_another_place_for_the_archive` fails. No test that existed before this ruling failed either way.
- **Read, and not read**: in `target-state.md`, "What chive is", "Whose word a catalog is", "Restore" as far as the plan, "Catalog root", "Store layout", the CLI reference for `scan`, `clean`, `library`, `config`, `export` and `import`, the Non-goals and the two sections after them; in `why.md`, "Marks are conveniences", "The archive is the product", "Whose word a catalog is", "The catalog follows its owner", "One store, not two" and the Non-goals. The rest of both documents was not read for this ruling. The example blocks of output in `target-state.md` were not touched and are still held by nothing (#61).

## Decided 12-01, the next of the open list, under the owner's instruction to settle it

After D4 the open list ("Still open after 11-29") read: versions, Scale, D1,
D2, D12, #15, #42 and #61. The owner's instruction, later on 12-01, was:
*"Take the next unresolved item in the open list, settle it the way D4 was:
ruling in the file in the project own voice, code agreeing, and the test that
fails if the ruling were reversed."* No answer was named. D46 is therefore
**ruled by delegation**, like D3, D4, D7 and D32–D44: made by the agent that
did the work, on that instruction, and the owner's to reverse.

**Why #15 is next.** `docs/PLAN-2026-12-01.md` puts what is unresolved in one
order. #61 comes before #15 in it and is not taken here: the same instruction
says an attempt at it is on the branch `ink-mac/2026-12-01-d45-spec-blocks`,
as D45, and that one block there still disagrees with the binary. The number
D45 is left for it. Of what remains on the open list the plan has #15 first,
before Scale, versions, D2, D1, and D12 with #42.

**What the plan said of it, and what changed.** The plan asked for a
measurement on a real home before any ruling on the list, and refused to
rule the list by delegation, because no fact on the binary picked an answer.
Both still hold for one half of #15, which names belong on the list. The
other half, what a name on the list is, did have a fact on the binary, and it
is the first thing under "Found" below. So the ruling has two parts, and says
which of them a fact decided.

### D46 — A name on the ignore list is a guess, and what the owner named outranks it (ruled by delegation 12-01; settles #15)

**The ruling.** A name on the ignore list is a guess about a directory:
programs fill a directory of that name with what they can make again, so
chive does not look inside it. The guess is no verdict on the files, which
are in no state and are not in the archive. What the owner named is looked at
whatever it is called: the directory they scan, a directory with a mark on it
that stands, a directory a `[[backup]]` row names, and any one path named in
either way. Nothing else behind a listed name is looked at. The default list
is the ten names it was.

| What the owner has said | `Documents/build` is | Of what is in it, the catalog holds |
|---|---|---|
| nothing | not looked inside | nothing |
| `chive scan Documents/build` | looked inside | every file |
| `chive mark Documents/build needs-backup` | looked inside | every file |
| `chive mark Documents/build not-needed` | looked inside | every file |
| `chive mark Documents/build backed-up --command …` | looked inside | every file |
| `chive mark Documents/build guess-first` | looked inside | every file |
| `chive mark Documents/build needs-backup`, then `chive unmark Documents/build` | not looked inside | nothing |
| a `[[backup]]` row whose `path` is `Documents/build` | looked inside | every file |
| `chive mark Documents/build/thesis.pdf needs-backup` | not looked inside | that file |
| `chive mark Documents/build/thesis.pdf needs-backup`, then `chive unmark Documents/build/thesis.pdf` | not looked inside | nothing |
| `chive mark Documents/build/figures needs-backup` | not looked inside | the files of that folder |
| `chive mark Documents not-needed` | not looked inside | nothing |

`a_listed_directory_is_looked_inside_exactly_when_the_register_says` reads
this table out of this file and holds every row to the binary. For each row
it lays out a home with `Documents/build/thesis.pdf` and
`Documents/build/figures/one.svg`, says what the row says, looks in the
catalog, scans again, and looks again: what the command wrote and what the
scan after it wrote must be the same rows, and the scan must name
`Documents/build` among the directories it did not look inside exactly where
the table says so. A row the test has no machine for fails it, and so does a
machine it has that the table lacks.

That test follows this table, so it would follow a reversal written here and
built. `only_what_the_owner_named_is_looked_at_behind_a_listed_name`, beside
it, does not read this file: it holds the binary to the same twelve verdicts
as they are written in the test. The list has the same pair.
`the_spec_the_code_and_the_settings_file_list_the_same_names` reads the names
out of `target-state.md` and holds `DEFAULT_IGNORE`, the file `chive config
init` writes, and a scan to them.
`ten_names_are_on_the_list_and_a_word_like_any_other_is_not` names the ten
itself. Reversing either half of this ruling means changing a test by hand,
and saying so.

- **Found**, on the real binary:
  - **A folder the owner backed up was taken out of the archive by the next scan.** `chive mark Documents/build backed-up --command "cp /nas/{path} {dest}"` answered `2 now backed-up, decided by owner`, and `status` listed both files with the recipe. After one `chive scan`, `status --backed-up` listed nothing, exit 0. The scan's only word about it was the line it prints for any listed directory, `build x1  Documents/build`. A restore on another machine would have rebuilt neither file. The scan asked the list before it asked the mark; the verb did not ask the list at all.
  - **The same for every other word the owner can say about a folder.** `needs-backup`, `not-needed` and `guess-first` on a listed directory were each recorded by the command and undone by the next scan. A `[[backup]]` row naming one did nothing at any time: the scan never went in, so the declaration decided no file.
  - **Marks on single files held, and marks on folders did not.** `chive mark dist/release.tar.gz needs-backup` survived every scan, because a scan asks about each marked path by name. `chive mark Documents/build/figures needs-backup`, one level down, was dropped.
  - **A mark taken back left its file in the catalog for good.** After `mark` and `unmark` on a file behind a listed name the file stayed, a hole decided by chive, though no scan would ever have found it and its neighbours were not there.
  - **The spec said none of this.** Scan step 1 read "inside an ignored directory — it is not cataloged at all", and `chive mark node_modules/pkg/index.js not-needed --removable` cataloged the file and let `clean` remove it. That is disagreement (a) of the plan, and the same question as #15 from the other side.
  - **`why.md` already names `node_modules` among the folders people mark** ("A folder speaks for what is in it", D35), and `target-state.md` already says a rescan never changes what a verb just wrote.
  - **The list was in three places, held by nothing.** The ten names are in `target-state.md`, in `DEFAULT_IGNORE` in `src/config.rs`, and in the settings file `chive config init` writes. They agreed.
  - **What the three words keep out, on the one tree that could be measured.** The checkout this was written in, after the debug builds, the suite and clippy of this work, scanned with the ten names: 87 files, and a catalog of 27,989 bytes. Scanned with `build`, `dist` and `target` taken out of `ignore`: 12,454 files and 5,427,625 bytes. The 12,367 files between are 1.7 GB, all of them under `target`, and `checkout-repo` declined each for one reason: the repository ignores it. The count is of that moment; `target` grows with every build. No directory named `build` or `dist` is in that tree outside `target`. To take it again, in a scratch store: `chive --config-dir <dir> scan <checkout>`, then the same with `ignore = [".git", ".svn", "node_modules", "__pycache__", ".cache", ".next", ".nuxt"]` in that store's `config.toml`, then `chive --config-dir <dir> holes`.
- **The question**: #15 was filed as "'everything meaningful' vs defaults that skip `build`/`dist`/`target` and clean `*.tmp`". The cleaning went with D19 and D33, and the silence went with D37. What was left is whether a default that leaves files out by the name of their directory is right, and what a path behind such a name is.
- **Ruling**: the paragraph and the table above.
  - **A listed name decides nothing.** The files behind it are in no state. They are not `not-needed`, `clean` cannot remove them, `restore` does not rebuild them, and they are not counted as holes. Every scan says how many directories it did not look inside and where each is (D37). That is what makes it a guess and not a rule: nothing follows from it but work not done.
  - **What the owner said of one path outranks what a list says of a name.** This is D16, D20 and D22 applied to the one place they had not reached. It holds for a name the owner wrote into `ignore` themselves and for one given with `scan --ignore`: a mark is about one directory, the list is about every directory of that name, and the narrower word wins, as the deepest mark does (D35).
  - **Naming is one of three acts.** Scanning the directory, which D37 already ruled. A mark on it that stands: `backed-up`, `needs-backup`, `not-needed` or `guess-first`, each of which speaks for what is below it. A `[[backup]]` row whose `path` it is, which is the owner's word by D29. A mark taken back names nothing, and the directory closes again.
  - **Only what was named.** A mark on a folder above does not open a listed directory below it, and inside a directory the owner named the list applies again. Otherwise `chive mark ~/work needs-backup` would catalog every `node_modules` under it, and the owner would have said nothing about them.
  - **One path named behind a listed name is recorded, and the rest of the directory is not.** A file, or a folder with what is in it. The scan still names the directory as not looked inside.
  - **A verb and a scan ask one function.** `hidden_by` in `src/scan.rs` says which directory, if any, keeps a path out of sight. The walk, the paths a scan asks about by name, `mark`, `unmark` and `clean` all go through it, so the next scan writes what the command wrote.
  - **The commands say so.** `unmark` on a listed directory answers that chive does not look inside it, and why. It used to answer `2 now needs-backup, decided by chive`, and the next scan dropped both. `unmark` on a file behind a listed name answers that the file is not in the catalog, and which directory hides it.
  - **The default list is the ten names**, in the three places, and a test holds the three to each other.
- **Why the three words stay**: taking them off was measured on the one tree available, above. One small Rust checkout went from 87 entries to 12,454, and every added entry was a hole whose own text says git will never hold it. The other side of the balance, how often a `build`, `dist` or `target` holds work that nothing else holds, could not be measured (below). With this ruling a wrong guess is said at every scan and costs the owner one `mark`; a list without the three costs every owner of a Rust or a JavaScript project thousands of holes at the first scan. That is a reason to keep them until someone measures, and no more than that.
- **Why not skip the three only where a repository ignores the directory**: it was not built. It is the answer that would replace a name with evidence, and D33 already gives a rule the fact it needs (`git_ignored`). It makes the list two lists with two meanings, asks git about every such directory before the scan knows whether to enter it, and walks every `build` in an unpacked source tree that is in no repository. Whether that is a good trade is what the missing measurement decides.
- **Why not let a mark on the folder above open what is below**: it was built, as a reversal. `chive mark Documents not-needed` then cataloged `Documents/build`, and `clean` after `chive mark Downloads not-needed --removable` removed a file in `Downloads/build` that no scan had ever shown the owner.
- **What it costs**:
  - **Work in a directory called `build`, `dist` or `target` that nobody has named is still not in the archive.** The scan names the directory. `holes` and `stats` do not, and a count of holes leaves those files out.
  - **Marking a `node_modules` catalogs every file in it.** That is what the owner asked for, and the catalog pays for it (Scale).
  - **A mark on a folder does not reach behind a listed name inside it.** `mark Downloads not-needed --removable` and `clean` leave `Downloads/build` on disk and out of the catalog. `mark` counts "the files in it" without saying that a directory in it was not looked inside.
  - **A scan lists a directory as not looked inside while one file or folder in it is cataloged**, where the owner named only that.
  - **`scan --ignore` is for one scan.** A verb run afterwards does not know the name, as before this ruling.
  - **Each directory the owner named behind a listed name is one more walk.**
- **Not measured**: the plan's proof for #15 is a count, on a real home, of the listed directories that hold a file no pushed repository holds. The owner's rule for this work was that nothing outside the repository be read, so no home was scanned. The number that would reverse "the three words stay" is that count for `build`, `dist` and `target`. To take it: scan the home into a scratch store with the seven-name `ignore` above, then in what `chive --config-dir <dir> holes` lists, count the holes under a `build/`, a `dist/` or a `target/` whose `checkout-repo` line does not say the repository ignores the file.
- **Found and not ruled**:
  - `holes` and `stats` say what is in `[[skipped]]` and do not say the directories not looked inside, which are not recorded in the catalog at all. D37 chose that. After this ruling it is the one place where files are left out of a count without a word in the command that counts.
  - A file that was cataloged, and whose directory is then put on the list, leaves the catalog at the next scan with no line of its own, backed up or not. The scan names the directory.
  - `chive config show` prints `ignore: 10 directories` and not the names.
- **Not built**:
  - Patterns, or a path on the list in place of a name.
  - Opening a listed directory for one scan without a mark.
  - A word from `mark` on a folder about the listed directories inside it.
  - The three words by evidence, above.
- **Reversing it**: `hidden_by`, `named` and `Walk` in `src/scan.rs`, with the lines of `Scanner::scan`, `entry_for` and `decide_unwalked` that ask them; `Governing::stands_on` in `src/mark.rs`; the first lines of `describe` in `src/cli.rs`; `DEFAULT_IGNORE` and the settings text in `src/config.rs`; `tests/a_name_on_the_ignore_list_gives_way_to_what_the_owner_named_tests.rs`, which states the ruling itself; "Ignore list" in `target-state.md`, with step 1 of "How a state is assigned during a scan" and the sentences under "What a scan must not lose", "The owner's marks" and `chive scan` that point at it; "A name on the ignore list is a guess" in `why.md`; this entry.
- **Checked by building the reversal**: five were built, each alone, and the whole suite run.
  - `build`, `dist` and `target` taken off `DEFAULT_IGNORE` and out of the settings text: both tests of the list fail, and four more of the new file whose machines need `build` to be a listed name. Three older tests fail with them, one in `src/config.rs` and two in `tests/`.
  - The scan as it was, never entering a listed name: both tests of the table fail on the row `chive mark Documents/build needs-backup`, and three more of the new file, among them `a_folder_the_owner_backed_up_is_rebuilt_whatever_it_is_called`.
  - A mark on the folder above counted as naming: both tests of the table, `the_list_applies_again_inside_a_directory_the_owner_named` and `a_listed_name_is_no_verdict_and_clean_leaves_what_is_behind_it`.
  - A mark taken back still counted as naming: both tests of the table and `taking_a_mark_back_says_that_the_directory_is_not_looked_inside`.
  - The verbs as they were, deciding a path whether or not a scan looks at it: the same three.
  - In the last four, no test that existed before this ruling failed: nothing had held any of it.
- **Read, and not read**: in `target-state.md`, "How a state is assigned during a scan", "What a scan must not lose", "The owner's marks", "Ignore list", and the CLI reference for `scan`, `status`, `mark` and `unmark`; in `why.md`, "Scanning a home directory has to find something", "Owner decisions hold; chive's own are decided again", "A folder speaks for what is in it", "A scan accounts for what it meets" and the headings; `docs/PLAN-2026-12-01.md`, whole; `triage.csv` and `PLAN.md` where they name #15; the opening of `docs/lamdan/whole-repo-2026-10-06.md`, for the audit's own words about the list. The plan, the register and the document on the branch that holds D45 were read from this repository's own objects, and nothing of them was taken. The rest of `target-state.md` and `why.md` was not read for this ruling. No example block of `target-state.md` was changed and none was added: what `scan`, `status`, `holes` and `stats` print is as it was.

## Decided 12-01, after the audit of the plan, under the owner's instruction to settle the next item

After D46 the open list ("Still open after 11-29") read: versions, Scale, D1,
D2, D12, #42 and #61. The owner's instruction, later on 12-01, was to audit
every mark `docs/PLAN-2026-12-01.md` calls settled, and then: *"settle the
next unresolved item the way D4 and D46 were settled: the ruling in the file
in the project's own voice, the code agreeing, and a test that fails if the
ruling were reversed."* No answer was named. D45 is therefore **ruled by
delegation**, like D3, D4, D7, D32–D44 and D46: made by the agent that did
the work, on that instruction, and the owner's to reverse.

**Why #61 is next.** The plan has it fourth. Before it, items 0 and 1 are
settled, item 2 is the owner's reading of rulings already made, and item 3 is
a workflow that proves nothing until it has run on the owner's account. #61
is the first that is a decision, and the first on the open list above. Every
ruling still to come that changes what a command prints — the archive's own
state, folders in the views, the defects in the exit codes — adds a block to
`target-state.md` or changes one. While nothing held the blocks, each of
those would have added one more thing checked by eye.

**Where this entry comes from.** It was written earlier on 12-01 on the
branch `ink-mac/2026-12-01-d45-spec-blocks`, commit `b992f44`, from a tree
that had D4 and not D46, and was never merged; D46's preamble leaves the
number for it. The ruling, its table and its test are that branch's. They
were brought into this tree and nothing was taken on trust: every check was
run against this binary, every reversal was built again, and more was asked
of the blocks than the branch's test asked. What that found is said below,
each time with the words "in this tree". What the branch found and this tree
did not take again is said too.

### D45 — What `target-state.md` shows in a block is what chive does (ruled by delegation 12-01; closes #61)

#61 is the number `PLAN.md` gives it. `triage.csv` lists the same finding against issue 58 on GitHub.

**The ruling.** A fenced block in `target-state.md` is an example of the
rules written in words around it, and chive does what it shows. Every block is
held to the real binary by a test, on a machine the test builds. A block that
no test holds fails the suite, and so does a test whose block is gone. The
word after the fence says what the block shows, and that says how it is held.

| The word after the fence | The block shows | chive is held to it by |
|---|---|---|
| none | what a command prints | printing exactly that, to the byte, on the machine the test builds for it |
| `bash` | a command line | accepting it: the command is there and takes every option on the line. A line that can be typed, as it stands or with a file where it says `<path>`, is typed |
| `toml` | a file chive reads or writes | reading it as it is written, and doing what the words beside it say. What a catalog shows of a category, and of what the owner decided, is what chive writes when asked |
| `text` | the directory the store is | a store that holds those names and no others |

**Two printed blocks are a record** (the owner's word, 12-01, after the
ruling). The restore plan and the run show the documented archive on a second
machine, and part of what they print is that machine's and no rule of chive's:
which programs a refused recipe wants is decided by the system, and what a
failed command says is the command's own. So no other kind of machine prints
those two blocks to the byte, and the test used to pass them unchecked
anywhere but on a Mac. Now what chive really printed on the test's own machine
is kept whole in `tests/recorded/`, one file for `restore --dry-run` and one
for `restore --yes --run-commands`, written by the test from the binary
(`CHIVE_RECORD=1`) and by no hand. Three things are held:

| What is held | To what | Where |
|---|---|---|
| the block in `target-state.md` | the record, to the byte | every machine |
| chive, in its own words, and the words of a failed command as that command speaks when the test runs it without chive | the record with the machine's words left out; the command itself | every machine |
| chive, every byte | the record | a machine of the system the record was taken on |

The machine's words are two: what stands between `needs` and `not on this
machine`, and what follows `exit code 1:`. In the two records they are `brew,
which is` and `cp: /mnt/nas/thesis.pdf: No such file or directory`.
`a_record_holds_every_machine_to_all_but_the_recording_machine_s_words`
states those two itself, changes every letter of both records in turn, and
requires a machine of the record's kind to part from each one, and a machine
of another kind from each one but those.

`the_spec_holds_the_kinds_of_block_the_register_says_and_no_others` reads the
first table out of this file: the document has blocks of these four kinds and of no
other. `chive_does_what_every_block_of_the_spec_shows` runs the check for
every block and names each one that fails. Both are in
`tests/every_block_the_spec_shows_is_held_to_the_binary_tests.rs`, whose list
`HELD` has one line for each of the document's 37 blocks.

That list is written in the test and read from nowhere, and
`the_spec_still_shows_its_thirty_seven_blocks` states the count itself: 12
printed, 14 command lines, 10 files, 1 directory. So the two ways of
reversing this ruling each fail something without this entry being touched.
Deleting an example leaves a line of `HELD` with no block. Leaving an example
unheld leaves a block with no line.

There is a third way, and until this tree nothing failed for it: a check
that looks at nothing. `no_block_can_change_without_its_check_failing` shows
every block to its own check with one thing changed — a letter of what is
printed, the command of a command line, the first key of a file, the first
name in the directory — and the check must fail.

- **Found**, on the real binary:
  - **The test that held the blocks was lost two days before, and the blocks had already moved.** It was written on 11-29, found no block wrong, and was not carried through the merge of that day (see "Merging the spec-conformance attempt"). Run against the binary of 12-01, 7 of its 11 checks failed. That count is the branch's; the old test was not run again in this tree.
  - **Three blocks were wrong, each against a rule the same document states in words.** The `dpkg` row had no `list`, though "Installed packages" says a manager is asked what was installed on purpose and D42 names `apt-mark showmanual`. The restore plan, here and in `README.md`, ended before the paragraph D40 added, which says a yes to the plan does not run the shell text an archive brings; the sentence after the block already described it. The catalog example called `.venv/pyvenv.cfg` a `config`, and `cfg` is in no row of the Categories table. That one was never true, and importing a catalog never showed it: an import carries any word across. In this tree each of the three corrections was taken out again, and the test failed on that block.
  - **In this tree, all 37 blocks passed as the branch left them.** D46's preamble says one block on the branch still disagreed with the binary. By the branch's test, on this binary, after D46, none did.
  - **In this tree, two more blocks were wrong, and the branch's test passed both.** Each was found by asking chive and not by reading the file back. The package entry under "Recipes", here and in `README.md`, showed no `category`. "Categories" says a `backed-up` file whose name says nothing takes its recipe's, and names `install-package`: `program`. `chive mark opt/bin/rg backed-up --recipe install-package …` writes `category = "program"`. And the catalog example had a mark on `Downloads/installer.apk` and no entry for that path. "How a state is assigned during a scan" says a path the owner has spoken for is recorded, here or not. The example's three marks, said through `mark`, leave three entries decided by the owner, and the example showed two. Both are of the kind the `config` was: a catalog chive reads without a word and would not have written.
  - **The other four failures were the old test's**, by the branch's account. The document's `scan` block had been rewritten to show every paragraph a scan may add, and the test's machine had nothing for them to say. The dead link pointed somewhere else, the scratch file was a byte short, the branch had another name, and a second rule had been added to the document where the test counted settings.
  - **No block was right where the binary was wrong.** No line of `src/` changed under this ruling.
  - **The blocks are of one machine, and it can be built.** Eight files: a dead link, a link into a dotfiles repository, two files of that repository on a pushed branch and one it has not been told about, a thesis, an installer, a photograph. The `scan` block is that machine scanned a second time after one pushed file was deleted, with two package managers, a directory it may not read and two `node_modules`. `status`, `holes`, `stats`, `mark`, `unmark` and `clean` are that machine after two marks. The restore plan and the run are its archive on a second machine.
- **The question**: the document is canonical and shows examples. Are the examples kept and held to the binary, or deleted, with the rule each one showed stated in words and the output asserted in a test file?
- **Ruling**: the paragraph and the table above.
  - **The words decide which side is wrong.** Where a block and the binary part company, the rule written in words says which of them moved. Where the words are silent, the document stands as its first line says, and the code is wrong. All five wrong blocks were of the first kind.
  - **A change to what chive prints is a change to `target-state.md`.** It cannot be made in the code alone any more: the suite fails until the block says the new thing. `CLAUDE.md` already makes a change a user would notice the owner's, and a change to that document the owner's. This is the same rule with a test behind it.
  - **Printed means every byte.** The whole of what the command writes to its output is the block, less the space at its end. For the two restore blocks the bytes are the record's. An excerpt cannot be held that way, so the `status` block, which showed six of the machine's eight rows, now shows the eight.
  - **A command line is held in both directions.** No line shows an option its command lacks, and `the_spec_shows_every_option_every_command_takes` holds the other side: every option a command takes is on some line for it. `--config-dir` and `--declare` are said once, above the reference, and `--help` is not written down. In this tree three things were added, because a word on a line that is neither the command nor an option was held only where the line could be typed as it stood. A line whose only blank is `<path>` is typed with a file of the machine, so `needs-backup`, `not-needed`, `guess-first` and `unmark` are each given to chive. A blank that offers words, as `<backed-up|needs-backup|not-needed|guess-first>` does, may offer only words that some typed line gives that command in that place. A bare word offered in brackets, as in `chive library [show | fetch]`, is a command of its own and is asked for its help.
  - **A file is read by the binary, and then asked to do what the words say.** The two library rows are the rows `src/library/builtin.toml` ships, key for key. The declaration backs up the file it names. Each rule decides the files the paragraph beside it says it decides, and leaves the ones it says it leaves. The policies are the defaults. The catalog is read and written back key for key. Then chive is asked two things that reading a file back cannot show. Each entry's category, in the catalog and in the package entry under "Recipes", is the one chive gives: by the name, and where the name says nothing, by the recipe the entry names. And the marks the example shows, said through `mark` on a machine that has the files the example says are here, leave exactly the entries the example says the owner decided, key for key but for size and date.
  - **The directory is the store a real run leaves.** After `config init`, a scan, a library file and a declaration named by URL, the store holds what the block shows and `.lock`, which the document says is not part of the archive. The block is now fenced `text`, so that a block with no word after the fence is always something printed.
  - **`README.md` is held with it.** Its restore plan must be the spec's, word for word. Each of its other blocks is either one of the spec's unchanged, or command lines held as the spec's are, or one of three files held by the same checks. A block that is none of those fails `the_readme_shows_nothing_the_spec_s_checks_do_not_hold`.
- **Why not delete the blocks**, which is what the audit of 10-06 asked for (L1-f): it was not built. The blocks are 320 of the document's 1,369 lines, and they are the only place the catalog's layout, a library row and a whole plan are shown rather than described. Deleting them moves what chive prints into a test file, where a change to it is a change to a test and no longer a change to the canonical document, so the rule that makes it the owner's stops applying. And the audit's reason was that the blocks have no checker. Tests in ten files of this repository already read a table, a sentence or a number out of a document and hold the code to it, and two of them were written when the document turned out to be the side that was wrong (D8, D42). The checker is the project's own habit, applied to the one genre it had skipped.
- **Why not hold them by hand once more**: it was done on 11-28, and three days later five blocks were wrong.
- **What it costs**:
  - **Two blocks are a Mac's, and are held as a record** (see above). The restore plan refuses the package for want of `brew`, and the run shows `cp` wording its failure the BSD way. On another system chive is held to all of both blocks but those words, and the words themselves are held only to the record. Five reversals were built on the Mac the records were taken on. The document's plan naming another manager failed the block's check. The record wording `cp`'s failure another way failed the block's check and chive's. chive wording a line of the plan differently failed chive's check, and failed it again with the Mac counted as another kind of machine. A second system manager for macOS in the built-in library, so that the binary names other programs, passed with the Mac counted as another kind and failed with it counted as the record's. A `cp` that words its failure the GNU way did the same.
  - **A Mac whose `cp` is not the system's fails the record.** The kind of machine is told by the system alone, and the record holds such a Mac to the system's `cp`.
  - **The record is taken on one system.** Taking it again anywhere else is refused, since the document shows that machine. The programs another system names are held to nothing but their frame; what its `cp` says is held to its `cp`.
  - **The `scan` block needs a directory chive may not read.** Run as root, nothing is unreadable, and that block cannot be printed. Not tried.
  - **Nothing here has run on Linux.** It was written and run on macOS with Rust 1.100.
  - **Every change of wording is two edits**, the code and the block, in one commit.
  - **A fake `brew` is on the scratch `PATH` of one test**, beside the fake `cargo`, and answers `brew leaves` only.
  - **The check for a `text` block reads one layout.** A second directory drawn in the document would need a check of its own, and the test says so when it meets one.
  - **A value chive only carries is not held.** Measured in this tree, once: every line of every block was changed by one character, one line at a time, and the test file run. Of the 99 lines of the 12 printed blocks, none could change. Of the 175 lines of the other 25 blocks that are not a comment, 44 could, with nothing failing. They are: the values of a `[[packages]]` row (6); in the catalog example the root, the host, the time, the counter, what a scan could not read and why, every size and date, the arguments of `checkout-repo`, the reasons under `declined`, where the dead link led, and the last letter of two paths (28); `needs` in the declaration (1); the name of a blank, such as `<file>` or `<n>` (6); and shell text inside quotes (3). chive reads each of them and holds none to anything. The script that took the count was not kept, so no command produces the figure again and nothing holds it. What is kept is the test that changes one thing in each block.
  - **A blank with another name is not typed.** `chive unmark <path>` is typed; written `chive unmark <file>` it would be held by its options alone, and it has none.
- **Found and not ruled**:
  - `chive config show` prints the two policies as `Refuse` and `Warn`, the names in the source, where `config.toml` takes `"refuse"` and `"warn"`. The document shows no output for `config show`, so no block disagrees.
  - `scan` counts a backed-up file that is no longer here among the files it "Scanned": the block's `Scanned 8 files` is seven files on disk and one kept under D38. The document and the binary agree; whether the word is right is not ruled here.
  - `tests/a_scan_accounts_for_every_file_it_meets_tests.rs` still reads the `scan` block for the order of its paragraphs, on another machine. It is weaker than the check here and was left.
  - The catalog example is still not a catalog one scan wrote. Its sizes and dates are made up, and its reasons under `declined` are the binary's words copied by hand: the `holes` block shows the same three reasons and is held to the byte, and nothing compares the two. Whether an example of a file must be a file chive wrote, whole, is not ruled here. This entry asks it of the categories and of what the owner decided, and of nothing else.
- **Not built**:
  - A check of `decisions.md`'s own examples, or of `why.md`, which has no block. The tables in this register that a test reads are held by those tests.
  - The blocks of `docker/integration/README.md`.
  - Output for the commands the document shows none for: `library`, `config`, `export`, `import`, and `clean` without `--dry-run`.
  - A record of the two restore blocks taken on Linux. There chive is held to the Mac's record less the machine's words, and that has been run only on a Mac counted as another kind of machine.
- **Reversing it**: `tests/every_block_the_spec_shows_is_held_to_the_binary_tests.rs` and its two lines in `tests/main.rs`; the two records in `tests/recorded/` and `Env::tool` in `tests/harness/mod.rs`; the fake `brew` in `tests/fake_tools/mod.rs`; "What a block shows" in `target-state.md` and the sentence about the machine above the CLI reference; "What the document shows, chive does" in `why.md`; this entry. The seven changes to the blocks themselves stand either way: the five that were wrong were wrong, and the other two are the whole `status` listing and the word `text` on one fence.
- **Checked by building the reversal**: twenty-three were built in this tree, each alone. The branch's ten are among them and each failed as the branch says.
  - **The ruling reversed.** A block added that nothing holds, the `stats` example deleted, which is the other answer applied to one block, and the line for the `stats` block taken out of `HELD`: each fails `chive_does_what_every_block_of_the_spec_shows`, `the_spec_still_shows_its_thirty_seven_blocks` and `no_block_can_change_without_its_check_failing`. The `text` row struck from the table above: `the_spec_holds_the_kinds_of_block_the_register_says_and_no_others`. The check for the `stats` block replaced by one that looks at nothing: `no_block_can_change_without_its_check_failing`, and no other test of the suite.
  - **A block changed.** One character of the `holes` block; `--force` put on the `scan` line; a state misspelt on a line that says `<path>`; a word of the choice misspelt; `fetch` misspelt in `[show | fetch]`: each fails `chive_does_what_every_block_of_the_spec_shows`, which names the block. `--adopt` left off the `scan` line fails `the_spec_shows_every_option_every_command_takes`.
  - **A correction taken out.** The `dpkg` row without `list`; the plan without D40's paragraph; the catalog's `config` given back; the package entry without `category`; the marked installer without its entry; the `status` block as six rows of eight; the store layout fenced with no word. Each fails on its block. The plan and the package entry fail `the_readme_shows_nothing_the_spec_s_checks_do_not_hold` as well, since `README.md` then shows a block the spec does not.
  - **`README.md` changed alone.** Its package entry without `category`, and one word of its plan: `the_readme_shows_nothing_the_spec_s_checks_do_not_hold`.
  - **The binary changed.** One word of the `scan` summary in `src/cli.rs` ("the rest are left" to "the rest stay"), and one of the restore plan ("only if still missing" to "only if missing"): the whole suite was run for each, `chive_does_what_every_block_of_the_spec_shows` failed, and no test that existed before this ruling did. Nothing else holds those words. `category = "program"` taken off `install-package` in `src/library/builtin.toml`: that test fails on the package entry, with four older tests.
- **Read, and not read**: every fenced block of `target-state.md` and of `README.md`, with the paragraphs on either side of each; in `target-state.md` also the opening, "Categories", "Store layout" and the whole CLI reference; `docs/lamdan/whole-repo-2026-10-06.md`, L1-f and its closing sections; the test of 11-29 as it stands on `origin/ink-farm/2026-11-29-conformance`, read from this repository's own objects. The rest of `target-state.md` and all of `why.md` but its headings and "The archive is the store" were not read for this ruling. That is the branch's reading. In this tree: this entry and its test, whole, from the branch's commit; every block of `target-state.md` and of `README.md`; in `target-state.md`, the opening, "Recipes" as far as the library, "Categories", "Catalog TOML schema", and the paragraph of "How a state is assigned during a scan" about a path the owner has spoken for; in `why.md`, the two sections for D45 and D46; `docs/PLAN-2026-12-01.md`, whole. Nothing was run on Linux, or as root.

## Decided 12-01, the five disagreements of the plan's item 6, under the owner's instruction to settle the next item

After D45 the open list ("Still open after 11-29") read: versions, Scale, D1,
D2, D12 and #42. The owner's instruction, later on 12-01, was: *"find the next
item not settled and settle it in this turn, the way D4 and D46 were: the
ruling written into decisions.md in the project own voice, the code agreeing,
and the test that fails if the ruling were reversed. Do not audit the done
marks and do not re-read the whole spec."* No answer was named. D47–D51 are
therefore **ruled by delegation**, like D3, D4, D7, D32–D46: made by the agent
that did the work, on that instruction, and the owner's to reverse.

**What the next item was.** The tree this was done in was `main` at `8a5f88d`,
which did not have D45: by the plan, #61 was next. Its settlement was one
commit ahead, on the branch `ink-mac/2026-12-01-d45-spec-blocks` (`d92c8b6`),
and `main` was moved forward to it. That is not this work and was not audited
again. It was checked as far as taking it needs: the suite was green on it,
200 and 197; a count changed in the `clean` block of `target-state.md` failed
three tests of `every_block_the_spec_shows_is_held_to_the_binary_tests`, and
the words `Would remove` changed in the binary failed two of them and four
older tests.

**Why item 6 is next after it.** `docs/PLAN-2026-12-01.md` has item 5 before
it: the manager rows run against the real tools. That is a measurement on
Linux in containers, not a ruling, and this machine cannot make it. Item 6 is
seven places where the spec and the binary disagreed and no register said so.
D46 settled (a) and D45 settled (f). The five that were left are below, one
ruling each. The plan gave them no numbers, because a number makes a thing
the owner's; they have numbers now, so that the owner can write "read" or
"reversed" beside each. The plan said the owner is asked before (b) and (c),
which change an exit code and a refusal, and rules (e) and (g). The
instruction above is that asking, and its answer was to settle them.

**What the plan had wrong.** It said of (d) that `status`, `holes` and `stats`
clone a git declaration into the store without the lock, and that this was
read in the code and not run. Those three commands do not load the library at
all. Two others do: `chive library show` and `chive restore --dry-run`. Run
on the binary, both wrote a checkout into a store another chive held. D49 is
about those two.

### D47 — A question nobody answers is not a no (ruled by delegation 12-01; (b) of the plan's item 6)

**The ruling.** chive asks four questions. A yes does what was asked. A no is
a decision: what the question was about does not happen, and the command
exits 0 unless something else was left undone. Standard input that ends
without a word is nobody. Then what the question was about does not happen
either, the command says that nobody answered and names the flag that answers
ahead of time, and it does not exit 0.

| The question | Who asks it | A yes | A no | Nobody there |
|---|---|---|---|---|
| `Remove … file(s)? [y/N]` | `chive clean` | done, exit 0 | not done, exit 0 | not done, exit 3 |
| `Apply this plan? [y/N]` | `chive restore` | done, exit 0 | not done, exit 0 | not done, exit 3 |
| `Also run the … shell command this archive brings with it? [y/N]` | `chive restore --from <file>`, after a yes to the plan | done, exit 0 | not done, exit 3 | not done, exit 3 |
| `Import it? [y/N]` | `chive import --from <file>`, of a catalog that carries shell text | done, exit 0 | not done, exit 0 | not done, exit 3 |

"Done" is what the question asked about: the file removed, the file rebuilt,
the file the shell text rebuilds, the catalog made this machine's.

`each_question_comes_to_what_the_register_says_for_a_yes_a_no_and_nobody`
reads this table out of this file and holds every cell to the binary: for
each row it builds a machine on which chive is about to ask that question,
types the answer, and looks at the exit code and at the file. A row the test
has no machine for fails it, and so does a machine it has that the table
lacks. `nobody_is_never_a_yes_and_never_a_success`, beside it, does not read
this file: it holds the binary to the same twelve cells as they are written
in the test. `chive_asks_no_question_this_file_does_not_put` counts the
questions in `src/cli.rs`, so a fifth one fails until it has a row.

- **Found**, on the real binary:
  - **`chive clean` with nobody there exited 0.** With one removable file and standard input at its end it printed `Remove 1 file(s)? [y/N] nothing removed`. A script could not tell an owner who said no from a job that asked nobody and cleaned nothing. `restore` and `import` have exited 3 in the same place since D39.
  - **A test held the 0.** `clean_asks_first_and_removes_only_what_is_not_needed` in `tests/cli_tests.rs` ran `clean` under the comment "Nobody is at the terminal to say yes" and required success.
  - **The second question of `restore --from` took silence for a no without a word.** The exit was 3 either way, since the file was not rebuilt, and nothing said that the shell text had been left out because nobody was there.
  - **One sentence named one flag.** `nobody answered … Pass --yes` was written for `restore` and `import`. `clean` has no `--yes`.
- **The question**: D39 says "A plan nobody answers (no terminal) exits 3, not 0. An explicit 'no' is still 0." D10 says `clean` requires confirmation. Is the list `clean` shows a plan in D39's sense?
- **Ruling**: the paragraph and the table above.
  - **It is.** D39's sentence is about being asked, not about `restore`. Every question chive puts is answered three ways, by one function (`ask` in `src/cli.rs`). `confirm`, which folded a no and nobody into one, is gone.
  - **Nobody is the end of standard input**: no terminal, `/dev/null`, a pipe that closes, the end-of-file key. chive does not ask whether there is a terminal. It reads, so `yes | chive clean` is an answer.
  - **An empty line is a no.** The question offers it: `[y/N]`.
  - **The flag that is named is the one that works there**: `--force` for `clean`, `--yes` for `restore` and `import`, `--run-commands` for the shell text.
  - **The shell text's own question comes after a yes to the plan.** If nobody answers it, the rest of the plan runs, because the owner said yes to that; the shell text does not, and the command says why. The exit is 3, as after a no: a file the archive holds was not rebuilt.
- **Why not leave `clean` at 0**, since nothing was removed and nothing was lost: the exit code is the claim "what I asked for happened, or I decided against it". Neither is true. `why.md`, "Failure is visible in the exit status", already says `clean` obeys the rule `restore` does.
- **Why not make a no exit 3 as well**: D39 kept a no at 0, and the reason holds. Someone looked at the list and decided.
- **What it costs**:
  - **A script that ran `chive clean` with no `--force` and read 0 now reads 3.** It was removing nothing.
  - `chive clean < /dev/null` was a way to see the list. `chive clean --dry-run` is that way.
- **Not built**: `--yes` for `clean` (D10 named the flag `--force`); asking whether standard input is a terminal.
- **Reversing it**: the three arms for nobody in `cmd_clean`, `cmd_restore` and `cmd_import` in `src/cli.rs`, and the one for the shell text; `tests/a_question_nobody_answers_is_not_a_no_tests.rs`, which states the ruling itself; `clean_asks_first_and_removes_only_what_is_not_needed` in `tests/cli_tests.rs`; "A question nobody answers" under "Applying" in `target-state.md`, with the sentence under `chive clean` that points at it; "A question nobody answers is not a no" in `why.md`; the sentence in `README.md` under "Cleaning"; the two sentences under D10 and D39 here that point at this entry; this entry.
- **Checked by building the reversal**: four were built, each alone, and the whole suite run.
  - `clean` as it was, `nothing removed` and 0: both tests of the table, `an_unanswered_question_names_the_flag_that_answers_it`, and the older test in `cli_tests`.
  - `restore` exiting 0 when nobody answers: the same three, and two older tests, among them `a_plan_nobody_answers_is_not_a_success`.
  - `import` exiting 0 when nobody answers: the same three, and `importing_shows_the_shell_text_a_catalog_carries_and_asks`.
  - Silence at the shell text's question taken for a yes: both tests of the table.
- **Read, and not read**: in `target-state.md`, "States and `clean`", "Restore" from the plan to "A file already in the way", and the CLI reference for `clean`. No block there shows a question or its answer, and none was added; in `why.md`, "Failure is visible in the exit status", "Clean semantics" and "Commands run where a person can see and answer them". D10, D39 and D40 here.

### D48 — A home reached through a link is still home (ruled by delegation 12-01; (c) of the plan's item 6)

**The ruling.** Whether a catalog's root is outside your home (D25) is asked
of two places, not of two spellings. `$HOME` and the root are each resolved as
far as they exist on this machine, and then compared.

| `$HOME` | The catalog's root is | The root is |
|---|---|---|
| names the home directory | the home directory | inside your home |
| names the home directory | a folder in it | inside your home |
| names the home directory | a folder in it that is not there | inside your home |
| names the home directory | a directory beside it | outside your home |
| names the home directory | a link in it to a directory beside it | outside your home |
| is a link to the home directory | the home directory | inside your home |
| is a link to the home directory | a folder in it | inside your home |
| is a link to the home directory | the link | inside your home |
| is a link to the home directory | a folder under the link | inside your home |
| is a link to the home directory | a folder under the link that is not there | inside your home |
| is a link to the home directory | a directory beside it | outside your home |

`a_root_is_inside_the_home_exactly_where_the_register_says` reads this table
out of this file and holds every row to the binary. For each row it builds
the machine and imports a catalog with that root twice: under `home-only`,
which refuses a root outside the home, and under `warn`, which names one. The
two must agree with each other and with the row.
`a_root_is_judged_by_where_it_is_and_not_by_how_it_is_spelled`, beside it,
does not read this file.

- **Found**, on the real binary:
  - **A home reached through a link was outside itself.** A scan records the root with its links resolved (D36). `$HOME` was compared as it is spelled. Where `$HOME` is a link, `restore --from` the owner's own catalog was refused under `home-only`, exit 3, as `outside your home`; `import` asks the same function. A home under `/tmp` or `/var` on macOS is one, and so is `/home` where it is a link to `/var/home`.
  - **The other way round, a link in the home that leads out of it was inside.** A root spelled `~/mnt`, where `mnt` is a link to a directory elsewhere, was accepted without a word under `warn` and under `home-only`. `restore` then resolves the root and writes where the link leads.
- **The question**: D25 says "outside your home". Outside which, the path as written or the place?
- **Ruling**: the place. `why.md` already says it of every other containment check: "Containment is about the filesystem, not the spelling", and "Both sides are resolved the same way". `root_in_scope` in `src/catalog/mod.rs` was the one check that compared spellings.
  - **Resolved as far as it exists.** A catalog from another machine names a root that is not here. The part of it that is here is resolved, the rest has its `..` folded as text, and the result is resolved once more. `/home/u/../etc` is still outside `/home/u` (#47).
  - **The message names `$HOME` as the owner spells it.**
- **Why not accept a root that is inside by either reading**: the link that leads out of the home would stay inside, and that is the case D25 exists for.
- **What it costs**: **a root that is a link out of the home is now named under `warn` and refused under `home-only`.** That is a refusal that was not there. It is the one D25 promised.
- **Not built**: anything for Windows. The tests are for a system with links.
- **Reversing it**: the one line in `root_in_scope` that says what a place is; `tests/a_home_reached_through_a_link_is_still_home_tests.rs`, which states the ruling itself; the last sentences of "Path containment" in `target-state.md`; the paragraph on "outside your home" in "Containment is about the filesystem, not the spelling" in `why.md`; the correction under D25 here; this entry.
- **Checked by building the reversal**: with the two compared as they are spelled, as before, all three tests of that file fail, the table's on the row "a link in it to a directory beside it". No test that existed before this ruling failed.
- **Read, and not read**: in `target-state.md`, "Path containment" and "Policies (config.toml)"; in `why.md`, "Path containment" and "Containment is about the filesystem, not the spelling". D25 and D36 here.

### D49 — A command that has to fetch a declaration holds the store while it does (ruled by delegation 12-01; (d) of the plan's item 6)

**The ruling.** One command at a time changes a store (D41). A command that
only reads takes no lock and is answered while another chive is at work. A
git declaration that has not been fetched yet is cloned into the store the
first time any command needs it (D29), and that clone is a change to the
store: the command that makes it takes the lock first and keeps it until it
ends, whichever command it is. While another chive holds the store it is
refused, and writes nothing.

| The command | What it writes into the store | While another chive holds the store it is |
|---|---|---|
| `chive status` | nothing | answered |
| `chive holes` | nothing | answered |
| `chive stats` | nothing | answered |
| `chive config show` | nothing | answered |
| `chive clean --dry-run` | nothing | answered |
| `chive export --to <a file outside the store>` | nothing | answered |
| `chive library show`, every declaration fetched | nothing | answered |
| `chive library show`, a git declaration not fetched yet | the checkout | refused |
| `chive restore --dry-run`, every declaration fetched | nothing | answered |
| `chive restore --dry-run`, a git declaration not fetched yet | the checkout | refused |

Every other command writes the catalog or the settings and has held the lock
since D41. `a_command_waits_for_the_store_exactly_when_the_register_says`
reads this table out of this file and holds every row to the binary: it runs
the command while the test holds the store's lock, requires that nothing in
the store changed, lets go, runs it again, and looks at what is new in the
store. `a_command_that_must_fetch_a_declaration_waits_and_one_that_only_reads_does_not`,
beside it, does not read this file.
`the_commands_that_take_no_lock_of_their_own_are_the_ones_listed_here` reads
the list of them in `run` in `src/cli.rs`, so an eighth fails until it has a
row.

- **Found**, on the real binary: with a git declaration named in `config.toml` and not fetched, `chive library show` and `chive restore --dry-run` each cloned it into `<store>/declarations/` while another chive held the store's lock, exit 0. Two of them at once would clone into one directory; that was not run. The plan named three other commands, which do not load the library (above).
- **The question**: D41 says "the commands that write hold a lock". D29 says a declaration is cloned at first need. A command that reads, at first need, writes. Which ruling gives way?
- **Ruling**: neither. The lock goes with the write, not with the command's name.
  - **One place decides.** `App::library` in `src/app.rs` is the only way a command gets a library. It asks `any_unfetched` in `src/library/source.rs`, and takes the lock if a clone is coming. A command added later cannot forget.
  - **`run` takes the lock through the same function** (`App::hold_store`) for the commands that always write, so a command holds it once however it came to need it.
  - **Once every declaration is fetched, the two commands read and are answered** beside a scan, as before.
- **Why not have a command that reads refuse to clone**, and say `chive library fetch`: on a new machine the store arrives without its checkouts (D4: they are chive's working files, and any machine fetches them again). `chive restore --dry-run` is the first thing an owner runs there, and it would be refused until they ran a command they have never needed. `target-state.md` says "cloned the first time it is needed".
- **What it costs**: `chive library show` and `chive restore --dry-run` can now be refused with `another chive is at work`, once, on a machine that has not fetched a declaration yet.
- **Found and not ruled**: a clone that is interrupted leaves a directory without `.git`, and the next command clones into it. Whether git accepts that directory was not tried.
- **Not built**: a lock on Windows (`target-state.md` says there is none).
- **Reversing it**: the three lines in `App::library`, with `App::hold_store` and `any_unfetched`; `tests/whoever_writes_into_the_store_holds_its_lock_tests.rs`, which states the ruling itself; the bullet under "The catalog follows its owner (D41)" in `target-state.md` and the sentence under "Declarations (D29)"; "Whoever clones it holds the store" in `why.md`, under "A declaration outranks a guess"; the sentence under D41 here; this entry.
- **Checked by building the reversal**: with the three lines taken out of `App::library`, both tests of the table fail on the row "`chive library show`, a git declaration not fetched yet": the store had a checkout in it that was not there before, while the test held the lock. No test that existed before this ruling failed.
- **Read, and not read**: in `target-state.md`, the opening of "Declarations (D29)", "The catalog follows its owner (D41)", "The archive" and the CLI reference for `library`; in `why.md`, "A declaration outranks a guess (D29)" and "The catalog follows its owner (D41)". D29 and D41 here.

### D50 — The extension is one thing, to a category and to a rule (ruled by delegation 12-01; (g) of the plan's item 6)

**The ruling.** "The extension" is what follows the last dot inside a file's
own name, in lower case. The dot a name begins with is part of the name. A
name with no other dot has no extension, and neither has a name that ends in
its dot. A category is read from it (D7), and a rule is shown it as the fact
`extension` (D21): the same word for the same file, and `""` in a rule where
there is none.

| The file | Its extension | Its category |
|---|---|---|
| `Documents/notes.md` | `md` | `document` |
| `Music/SONG.MP3` | `mp3` | `audio` |
| `Downloads/APP.APK` | `apk` | none |
| `README` | none | none |
| `.bashrc` | none | none |
| `.env` | none | none |
| `prod.env` | `env` | `config` |
| `.tmux.conf` | `conf` | `config` |
| `proj.d/README` | none | none |
| `proj.d/notes.md` | `md` | `document` |
| `backup.tar.gz` | `gz` | `archive` |
| `notes.` | none | none |

`a_rule_and_a_category_read_the_extension_the_register_says` reads this table
out of this file and holds every row to the binary. For each file it scans a
home with one rule, which speaks only for files whose `extension` is the word
in the row, and requires that the rule decided the file; then it scans the
file with no rule and reads its category from the catalog.
`the_extension_is_what_follows_the_last_dot_inside_the_name`, beside it, does
not read this file.

- **Found**, on the real binary:
  - **A rule was shown a folder's name.** For `proj.d/README` the fact `extension` was `d/readme`: the rule's reading took what follows the last dot of the whole path.
  - **A rule was shown a dot-file's name.** `.bashrc` had the extension `bashrc` and `.env` had `env`, where D7 says of the same files that they have none.
  - `target-state.md` defines the extension once, under "Categories", and lists it among the facts a rule sees without another definition. Two functions read it, in `src/model/category.rs` and in `src/rules.rs`.
- **The question**: D7 and D21 each say "the extension". One reading or two?
- **Ruling**: one, and it is D7's, which the spec already states. `extension` in `src/model/category.rs` is the one function; `classify` and `facts_for` both ask it.
  - **A compound is still read by its last part.** `backup.tar.gz` has the extension `gz` to a rule. That it is an archive as a whole is D8, and is the category's business.
  - **A name that ends in its dot has no extension.** `classify` used to read `a.b.` as `b`.
- **Why not give a rule the dot-file's name**, so that `extension == "bashrc"` keeps working: a rule has `path` for that, and `path.ends_with(".bashrc")` says what is meant. Two readings of one word in one document is what this item was.
- **What it costs**: **a rule that tested `extension` against a dot-file's name, or against text with a `/` in it, no longer matches.** The file is decided again at the next scan, by the next rule or by chive. No rule in this repository does.
- **Not built**: a fact for the whole compound (`tar.gz`).
- **Reversing it**: `extension` in `src/model/category.rs`, with the lines of `classify` and of `facts_for` in `src/rules.rs` that ask it; `tests/the_extension_is_one_thing_to_a_category_and_to_a_rule_tests.rs`, which states the ruling itself; the paragraph on the extension under "Categories" in `target-state.md` and the sentence after the facts under "Rules"; the paragraph on `extension` in "Rules are the owner's policy, in a sandboxed language" in `why.md`; this entry.
- **Checked by building the reversal**: with `facts_for` reading what follows the last dot of the path, as before, all three tests of that file fail: the table's on `.bashrc`, and `a_rule_is_not_shown_a_folders_name_or_a_dot_files_name_as_an_extension` on `proj.d/README`, where a rule was shown `d/readme`. No test that existed before this ruling failed.
- **Read, and not read**: in `target-state.md`, "Rules" and "Categories"; in `why.md`, "Rules are the owner's policy, in a sandboxed language" and "Categories as extension lists". D7, D8 and D21 here.

### D51 — Nothing freezes what chive guessed (ruled by delegation 12-01; (e) of the plan's item 6)

**The ruling.** Whether a decision holds across a scan follows from who made
it, and no setting changes that. The owner's word holds until the owner takes
it back, whether it was said with a mark, a rule or a declaration. What chive
decided by itself is decided again from the evidence at every scan.

| Who decided | When the evidence changes | When they take it back |
|---|---|---|
| the owner, with a mark | it holds | decided again |
| a rule | it holds | decided again |
| a declaration | it holds | decided again |
| chive, by itself | decided again | nothing to take back |

`a_decision_holds_or_is_made_again_exactly_as_the_register_says` reads this
table out of this file and holds every row to the binary. Each row is a link
that leads nowhere, decided by the one the row names. The link is then
repaired, which is evidence chive's own guess would follow, and the home is
scanned; then the mark is taken back, the rule removed or the declaration no
longer loaded, and it is scanned again.
`the_owners_word_holds_and_chives_own_guess_is_made_again`, beside it, does
not read this file. `no_setting_makes_a_guess_of_chives_stand` names six
spellings of such a setting and requires each to be refused as unknown.

- **Found**: D22 said "stickiness is a per-verdict setting, defaulted per origin", and "Sticky-inferred is configurable and is a footgun … its hazard is recorded in `why.md` next to the rule". There is no such setting: `config.toml` refuses any key it does not know. `why.md` records no such hazard. It says the opposite, under "Owner decisions hold; chive's own are decided again": if chive's own decisions were held, `clean` would delete a link the owner had just repaired. The binary agreed with `why.md` and `target-state.md`, and D22's sentence agreed with nothing.
- **The question**: is the setting missing, or is the sentence wrong?
- **Ruling**: the sentence was wrong, and it is gone from D22. The table there now says what follows from each origin, not what it defaults to.
  - **A guess that nothing may revise is a guess nothing may correct.** D22 said so itself, of the setting it then allowed. D19 and D33 stand on the retraction: `clean` removes a dead link only if it is still dead when `clean` runs.
  - **An owner who wants a subtree to stay as it is has a word for it**: a mark on the folder (D35). It is in the catalog, it says who decided, and `unmark` takes it back.
- **Why not build the setting**: it would be a second way to say what a mark says, kept in `config.toml`, which stays behind on the old machine (D20's reason for keeping marks out of it). Not built, not measured.
- **What it costs**: nothing the binary did changes. D22 reads differently.
- **Reversing it**: a key in `Config` in `src/config.rs` and the place in `App::scan` or in `decide` in `src/scan.rs` that would honour it; `tests/nothing_freezes_what_chive_guessed_tests.rs`, which states the ruling itself; D22's ruling here; the paragraph under the table of "Who may put a file in a state" in `target-state.md`; the last paragraph of "Owner decisions hold; chive's own are decided again" in `why.md`; this entry.
- **Checked by building the reversal**: two were built, each alone, and the whole suite run.
  - A guess of chive's kept from the last catalog whenever chive would decide the file again: both tests of the table fail on the row "chive, by itself", and four older tests with them, among them `a_dead_link_that_is_repaired_is_backed_up_again_at_the_next_scan`.
  - `sticky_inferred` added to `[policy.catalog]`: `no_setting_makes_a_guess_of_chives_stand` fails, and nothing else.
- **Read, and not read**: in `target-state.md`, "Who may put a file in a state" and the paragraph on a rule's decision under "Rules"; in `why.md`, "Owner decisions hold; chive's own are decided again". D19, D20, D22, D33 and D35 here. `target-state.md` named no such setting. It now says in one sentence that there is none.
