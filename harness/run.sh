#!/usr/bin/env bash
# Run the whole chive harness: hermetic host tests + the real-container matrix.
# Mirrors Shall's audit/tools/run-harness.sh.
set -uo pipefail
cd "$(dirname "$0")/.." || exit 1

echo "############################################################"
echo "# 1. HOST harness (hermetic: the real binary on a scratch  "
echo "#    machine with real git, real symlinks, fake managers)   "
echo "############################################################"
cargo test --test main --no-fail-fast || { echo "HOST HARNESS FAILED"; exit 1; }

echo ""
echo "############################################################"
echo "# 2. CONTAINER harness (real package managers per distro)   "
echo "############################################################"
DISTROS="${DISTROS:-ubuntu arch fedora alpine}" ./docker/integration/run.sh
