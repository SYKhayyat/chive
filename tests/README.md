# The host harness

The hermetic layer. `cargo test --test main` runs the real `chive` binary
against a scratch machine: a home directory, a config directory and a `PATH`
that holds only what the test put there. See `harness/mod.rs` for the `Env` and
`fake_tools/mod.rs` for the fake-but-executable package managers.

Why a fake manager on `PATH` rather than a mocked `Runner`? So a scan and a
restore run the real process-spawning, `PATH`-lookup and `name_match` code —
only the *other end* of the process is the test's. Two of the fakes are made-up
managers the suite declares to chive through the library, the way an owner
would declare a new one, so a test means the same thing on Linux and macOS.

Why is the scratch `PATH` nothing but the scratch `bin` and `tools`
directories? Because a recipe resolves on the machine that restores, and "this
machine has no such program" has to be something a test can arrange.

What is real: `git` (repos are committed with git, and published by pushing to
a bare repository in the scratch "network"), `sh`, `ln`, the filesystem,
symlinks, and the full CLI. chive is run from inside the scratch home, because
a path given to it means what it means to any command.

A new test for a defect is run against the commit before the fix as well: a
test that passes there pins nothing.

`recorded/` holds what `chive restore` printed on the machine the spec's two
restore blocks show, whole, with the scratch home written `/home/new`. The
files are written by the test that reads them
(`CHIVE_RECORD=1 cargo test chive_prints_what_each_record_holds`, on macOS)
and are not edited by hand.

Every file is listed by hand in `main.rs` (`autotests = false`), and is named
for the one behaviour it pins.
