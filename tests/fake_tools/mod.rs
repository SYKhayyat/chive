//! Fake package managers, real on `PATH`.
//!
//! The harness runs the real `chive` binary, so the managers it drives must be
//! real processes. These are shell scripts that never touch the host: they read
//! a fixture, write only under the scratch `$HOME`, and log every call.
//!
//! Two of them are made-up managers declared to chive by [`HARNESS_LIBRARY`],
//! so the suite means the same thing on Linux and macOS. `cargo` and `brew` are
//! fakes of real tools, each answering chive's built-in row in the real tool's
//! output format.

use std::path::Path;

/// Library rows for the made-up managers. `pm` can say who owns a file and can
/// install; `alt` can only install. Both share one kind, so a package `pm`
/// found is installable by `alt` on a machine that has no `pm`.
pub const HARNESS_LIBRARY: &str = r#"
[[manager]]
name = "pm"
kind = "harness"
probe = ["pm-owner", "{abs}"]
name_match = '^owned by (\S+)$'
territory = ["{home}/opt", "{home}/etc"]
install = ["pm-install", "{package}"]
changed = ["pm-verify", "{package}"]
changed_match = '^changed (.+)$'
list = ["pm-list"]
list_match = '^asked for: (\S+)$'

[[manager]]
name = "alt"
kind = "harness"
install = ["alt-install", "{package}"]
"#;

/// `pm-owner <abs>`: prints "owned by <pkg>" when the fixture says so, else
/// exits 1. The fixture holds `<pkg> <path relative to $HOME>` lines.
const PM_OWNER: &str = r#"#!/bin/sh
echo "pm-owner $*" >> "$CHIVE_FAKE_LOG"
rel="${1#"$HOME"/}"
pkg="$(awk -v want="$rel" '{ p = $1; sub(/^[^ ]+ /, ""); if ($0 == want) { print p; exit } }' "$CHIVE_FAKE_OWNERS" 2>/dev/null)"
[ -n "$pkg" ] || exit 1
echo "owned by $pkg"
"#;

/// `pm-verify <pkg>`: prints "changed <abs>" for each of the package's files
/// the fixture says was edited after install, and exits 1 if there are any,
/// the way `rpm -V` does.
const PM_VERIFY: &str = r#"#!/bin/sh
echo "pm-verify $*" >> "$CHIVE_FAKE_LOG"
[ -f "$CHIVE_FAKE_CHANGED" ] || exit 0
status=0
while read -r pkg rel; do
    if [ "$pkg" = "$1" ]; then
        echo "changed $HOME/$rel"
        status=1
    fi
done < "$CHIVE_FAKE_CHANGED"
exit $status
"#;

/// `pm-list`: prints "asked for: <pkg>" for every package the fixture says
/// the owner installed on purpose, among lines that are not packages.
const PM_LIST: &str = r#"#!/bin/sh
echo "pm-list $*" >> "$CHIVE_FAKE_LOG"
echo "Listing..."
[ -f "$CHIVE_FAKE_INSTALLED" ] || exit 0
while read -r pkg; do
    echo "asked for: $pkg"
done < "$CHIVE_FAKE_INSTALLED"
"#;

/// `pm-install <pkg>` / `alt-install <pkg>`: writes every file the fixture
/// gives that package, under `$HOME`. A package the fixture does not know is a
/// failed install.
const INSTALL: &str = r#"#!/bin/sh
echo "@NAME@ $*" >> "$CHIVE_FAKE_LOG"
found=1
while read -r pkg rel; do
    if [ "$pkg" = "$1" ]; then
        mkdir -p "$(dirname "$HOME/$rel")"
        echo "installed by @NAME@" > "$HOME/$rel"
        found=0
    fi
done < "$CHIVE_FAKE_OWNERS"
[ "$found" = 0 ] && echo "$1" >> "$CHIVE_FAKE_INSTALLED"
[ "$found" = 0 ] || { echo "@NAME@: no package named $1" >&2; exit 1; }
"#;

/// `cargo install --list` in cargo's real format, from a fixture of
/// `<crate> <binary>` lines; `cargo install <crate>` writes that crate's
/// binaries into `$HOME/.cargo/bin`.
const CARGO: &str = r#"#!/bin/sh
echo "cargo $*" >> "$CHIVE_FAKE_LOG"
[ "$1" = "install" ] || exit 1
if [ "$2" = "--list" ]; then
    [ -f "$CHIVE_FAKE_CRATES" ] || exit 0
    while read -r crate bin; do
        printf '%s v1.2.3:\n    %s\n' "$crate" "$bin"
    done < "$CHIVE_FAKE_CRATES"
    exit 0
fi
found=1
while read -r crate bin; do
    if [ "$crate" = "$2" ]; then
        mkdir -p "$HOME/.cargo/bin"
        echo "built by cargo" > "$HOME/.cargo/bin/$bin"
        found=0
    fi
done < "$CHIVE_FAKE_CRATES"
[ "$found" = 0 ] || { echo "error: could not find \`$2\` in registry" >&2; exit 101; }
"#;

/// `brew leaves`: prints every package the fixture says the owner installed on
/// purpose, one to a line, as Homebrew does. It answers nothing else.
const BREW: &str = r#"#!/bin/sh
echo "brew $*" >> "$CHIVE_FAKE_LOG"
[ "$1" = "leaves" ] || exit 1
[ -f "$CHIVE_FAKE_INSTALLED" ] || exit 0
cat "$CHIVE_FAKE_INSTALLED"
"#;

/// The script for a fake tool, or `None` for a name that is not one.
pub fn script(tool: &str) -> Option<String> {
    match tool {
        "pm-owner" => Some(PM_OWNER.to_string()),
        "pm-verify" => Some(PM_VERIFY.to_string()),
        "pm-list" => Some(PM_LIST.to_string()),
        "pm-install" | "alt-install" => Some(INSTALL.replace("@NAME@", tool)),
        "cargo" => Some(CARGO.to_string()),
        "brew" => Some(BREW.to_string()),
        _ => None,
    }
}

/// Write an executable script at `bin/<name>`.
pub fn write_executable(bin: &Path, name: &str, body: &str) {
    std::fs::create_dir_all(bin).unwrap();
    let path = bin.join(name);
    std::fs::write(&path, body).unwrap();
    #[cfg(unix)]
    {
        use std::os::unix::fs::PermissionsExt;
        std::fs::set_permissions(&path, std::fs::Permissions::from_mode(0o755)).unwrap();
    }
}
