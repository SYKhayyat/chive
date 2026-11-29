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

What is real: `git` (repos are committed with git), `sh`, `ln`, the filesystem,
symlinks, and the full CLI.

Every file is listed by hand in `main.rs` (`autotests = false`), and is named
for the one behaviour it pins.
