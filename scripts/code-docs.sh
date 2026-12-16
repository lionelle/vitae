#!/usr/bin/env bash
# Builds vitae's code documentation (rustdoc, private items included) into
# docs/code/, which is committed so it can be browsed without building:
# open docs/code/vitae/index.html. Warnings fail the build, as in CI.
#
# With --check, it then fails if docs/code/ differs from what git has
# staged (pre-commit) or checked out (CI): the pages must be committed with
# the code they describe. The build starts clean, so a page for an item
# that no longer exists does not linger; rustdoc's output is the same on
# every build with the same toolchain, so an unchanged crate leaves
# docs/code/ unchanged.
set -euo pipefail
cd "$(dirname "$0")/.."
check=false
case "${1:-}" in
  --check) check=true ;;
  "") ;;
  *) echo "usage: scripts/code-docs.sh [--check]" >&2; exit 2 ;;
esac
cargo clean --doc --quiet
RUSTDOCFLAGS="-D warnings" cargo doc --locked --quiet --no-deps --all-features --document-private-items
doc="${CARGO_TARGET_DIR:-target}/doc"
test -f "$doc/vitae/index.html" || { echo "no rustdoc output in $doc" >&2; exit 1; }
mkdir -p docs/code
find docs/code -mindepth 1 -maxdepth 1 ! -name README.md -exec rm -rf {} +
cp -R "$doc/." docs/code/
rm -f docs/code/.lock
if $check; then
  if ! git diff --quiet -- docs/code || [ -n "$(git ls-files --others --exclude-standard -- docs/code)" ]; then
    echo "docs/code/ is out of date: it has been rebuilt; commit it with the code (git add docs/code)" >&2
    exit 1
  fi
fi
echo "Wrote docs/code/vitae/index.html"
