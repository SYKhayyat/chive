# chive real-world harness

Two layers, mirroring Shall.

**Host harness (`tests/harness` + `tests/*_tests.rs`)** — hermetic, runs with
`cargo test`, no Docker. The real `chive` binary scans a scratch machine laid out
like a real one: real git repos (flat and nested), real symlinks, and
package-owned files answered by *real executable fake* package managers that
the suite declares to chive the way an owner would declare a new one. The
scratch machine's `PATH` holds nothing else, so a recipe that needs a program
the machine lacks is refused there exactly as it would be on a bare install.
Each built-in manager row's `name_match` is unit-tested against the output
format the real tool documents; the containers are where it meets the tool.

**Container harness (`docker/integration`)** — disposable Linux images, one per
native package manager. Each installs a real package (warming the ownership DB),
copies in a statically-linked `chive`, and scans a real `/usr/bin` + a fixture
tree. This is where the built-in `[[manager]]` rows face a **real** `dpkg -S`,
`pacman -Qo`, `rpm -qf`, `apk info -W`, `xbps-query -o`. No mocks.

```
./docker/integration/run.sh                 # ubuntu arch fedora alpine [void]
DISTROS="ubuntu fedora" ./docker/integration/run.sh
BUILD_ONLY=1 ./docker/integration/run.sh
```

The container binary must be **statically linked** (a Nix/glibc binary dies in a
foreign image because its interpreter lives under `/nix/store`). Build it with the
committed script and place it at `docker/integration/context/chive`:

```bash
./docker/integration/build-static.sh
```

A dynamically-linked `cargo build --release` will not work here, and that is not a
close call: the image has no `/nix/store` to find the interpreter in.

### What it has found

**This table is not maintained.** It rotted once already — it described the
pre-#24 adapter state for two days after #24 landed, because a hand-kept results
table for a test suite is a snapshot nobody re-runs. The run output is the record;
this file explains how to produce it.

What the container layer has caught that the host suite could not:

- **Real manager output.** The `apk` and `xbps` bugs of #24 were *confirmed* here
  after the host fakes proposed them: `apk info -W` is path-first, and `xbps-query
  -f` lists a package's files instead of answering ownership. Both are why each
  manager row asks its manager for the exact bare name where it can.
- **The static-link requirement itself.** Only a container notices that the binary
  links against a `/nix/store` interpreter.

Current known limits:

- `void`'s image build is blocked on this box by the rootless Docker network
  rewriting TLS (`SSL certificate subject does not match ... repo.voidlinux.org`).
  The xbps row's `name_match` is covered instead by a unit test over the output
  format `xbps-query -o` documents.
- `dnf` is unreachable in the container layer: `rpm` is asked first and always
  answers on Fedora.
- The layer checks what a scan *records*. It does not run a restore. The
  images run as root, where the built-in rows need no `sudo`, so a restore
  phase is possible and is the obvious next thing to add: it is where
  `apt-get install -y --reinstall`, `pacman -S --noconfirm`, `dnf -y install`
  then `reinstall`, `apk add` then `fix`, and `xbps-install -Sy` then `-fy`
  would each meet the real tool for the first time.
- `dpkg --verify` and `rpm -V` (the `changed` rows) are not exercised either.
- Nothing ran this layer after the recipe-library rewrite or the changes that
  followed it — the machine that made them had no Docker. The script's fixture
  half was run on a host; the package half has not met a real manager since.
