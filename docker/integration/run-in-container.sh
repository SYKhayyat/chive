#!/bin/sh
# The real-world scenario, run *inside* a disposable distro container as the
# root user — a human using chive on a real machine with a real package manager.
#
# Argument: $1 = the package manager this image has ("dpkg"|"pacman"|"rpm"|
# "apk"|"xbps"). It is what the catalog must name as the manager that found jq.
#
# Two phases, two stores (one store holds one root's catalog):
#   A. scan a REAL package dir (/usr/bin) -> every binary is package-owned; the
#      manager row's probe command + name_match regex run against real manager
#      output.
#   B. scan a fixture tree (/root/fix)  -> real git (flat + nested), a live
#      symlink, a DANGLING symlink, two files whose names look like junk, and an
#      ignored node_modules.
#
# A file's name is not evidence: `work~` needs backing up like any other file
# nothing can rebuild. The dangling symlink is the one thing chive can prove is
# dead, and it is here so that path is exercised against a real filesystem and
# not only by the host suite.
set -u
BROKEN=0
fail() { printf '  FAIL: %s\n' "$1"; BROKEN=1; }
ok() { printf '  ok: %s\n' "$1"; }

# `chive status` prints one line per file — state, who decided, category, path —
# and, for a backed-up file, its recipe call indented on the next line.
state_of() { # the state of the entry whose path ends in $1
    chive status 2>/dev/null | awk -v n="$1" '/^[a-z]/ && ($NF==n || $NF ~ "/" n "$") { print $1; exit }'
}
recipe_of() { # the recipe call of the entry whose path ends in $1
    chive status 2>/dev/null | awk -v n="$1" '
        found { if ($0 ~ /^    /) { sub(/^    /, ""); print } exit }
        /^[a-z]/ && ($NF==n || $NF ~ "/" n "$") { found=1 }'
}

echo "=== phase A: scan a real package directory (/usr/bin) ==="
mkdir -p /state/a
CHIVE_CONFIG_DIR=/state/a chive scan /usr/bin >/dev/null 2>&1
export CHIVE_CONFIG_DIR=/state/a

want="install-package kind=system manager=$1 package=jq"
got="$(recipe_of jq)"
[ "$got" = "$want" ] && ok "jq is backed up by [$got]" \
    || fail "jq recipe mismatch: got [$got], wanted [$want]"

# A second real package: the shell. Exercises multi-entry ownership DB parsing.
sh_state="$(state_of sh)"
[ "$sh_state" = "backed-up" ] && ok "sh is backed up via the real package manager" \
    || fail "sh is not backed up: got [$sh_state]"

echo "=== phase B: scan a fixture home (/root/fix) ==="
mkdir -p /root/fix/repo/nested /root/fix/node_modules
cd /root/fix/repo || exit 1
git init -q .
git config user.email a@b; git config user.name x
printf 'm\n' > tracked.md
printf 'd\n' > nested/deep.toml
git add -A; git commit -qm seed
# A file is backed up by git only if a pushed branch holds it, so the fixture
# has a remote and has pushed to it.
git init -q --bare /root/origin.git
git remote add origin /root/origin.git
git push -q -u origin HEAD
cd /
ln -s "$(command -v jq)" /root/fix/pkglink
printf 'o\n' > /root/fix/work~
printf 'o\n' > /root/fix/conf.md
printf 'o\n' > /root/fix/node_modules/x.js
# A link whose target is gone: provably dead, so `not-needed` — the only state
# chive may reach without the owner that lets `clean` remove a file.
ln -s /root/fix/collected-away /root/fix/dangling

mkdir -p /state/b
export CHIVE_CONFIG_DIR=/state/b
chive scan /root/fix >/dev/null 2>&1

# The link points at a package's file, but the link itself is what is in the
# tree, so the recipe is the link and not the package.
[ "$(state_of pkglink)" = "backed-up" ] && ok "a live symlink is backed up" \
    || fail "symlink pkglink is not backed up: got [$(state_of pkglink)]"
case "$(recipe_of pkglink)" in
    "relink target="*) ok "the symlink's recipe is relink" ;;
    *)                 fail "symlink recipe: got [$(recipe_of pkglink)]" ;;
esac

[ "$(state_of work~)" = "needs-backup" ] \
    && ok "a junk-looking name is a hole, not something clean may remove" \
    || fail "work~ should be needs-backup: got [$(state_of work~)]"
[ "$(state_of conf.md)" = "needs-backup" ] \
    && ok "an unexplained file is a hole" \
    || fail "conf.md should be needs-backup: got [$(state_of conf.md)]"

case "$(chive holes 2>/dev/null)" in
    *"checkout-repo: not inside a git work tree"*) ok "holes says why checkout-repo declined" ;;
    *) fail "holes does not say why checkout-repo declined" ;;
esac

[ "$(state_of dangling)" = "not-needed" ] \
    && ok "a dangling symlink is provably dead, so not-needed" \
    || fail "dangling link should be not-needed: got [$(state_of dangling)]"

tracked="$(state_of repo/tracked.md)"
[ "$tracked" = "backed-up" ] && ok "a git-tracked file at the repo root is backed up" \
    || fail "repo/tracked.md is not backed up: got [$tracked]"
case "$(recipe_of repo/tracked.md)" in
    "checkout-repo branch="*" file=tracked.md repo=repo url=/root/origin.git") ok "its recipe is checkout-repo, addressed inside the root" ;;
    *) fail "repo/tracked.md recipe: got [$(recipe_of repo/tracked.md)]" ;;
esac

nested="$(state_of repo/nested/deep.toml)"
[ "$nested" = "backed-up" ] && ok "a git-tracked NESTED file is backed up" \
    || fail "repo/nested/deep.toml is not backed up: got [$nested]"
case "$(recipe_of repo/nested/deep.toml)" in
    "checkout-repo branch="*" file=nested/deep.toml repo=repo url=/root/origin.git") ok "the nested file is named by its path inside the repo" ;;
    *) fail "repo/nested/deep.toml recipe: got [$(recipe_of repo/nested/deep.toml)]" ;;
esac

case "$(chive status 2>/dev/null)" in
    *"node_modules"*) fail "node_modules leaked into the catalog (should be ignored)" ;;
    *)                ok "node_modules dir is ignored" ;;
esac

echo ""
if [ "$BROKEN" -eq 0 ]; then
    echo "RESULT: PASS ($1)"
else
    echo "RESULT: FAIL ($1)"
fi
exit "$BROKEN"
