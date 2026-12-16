#!/usr/bin/env bash
# Builds vitae's code documentation (rustdoc, private items included) into
# docs/code/, which git ignores but for its README.md: open
# docs/code/vitae/index.html. Warnings fail the build, as they do in CI.
set -euo pipefail
cd "$(dirname "$0")/.."
RUSTDOCFLAGS="-D warnings" cargo doc --no-deps --all-features --document-private-items
doc="${CARGO_TARGET_DIR:-target}/doc"
test -f "$doc/vitae/index.html" || { echo "no rustdoc output in $doc" >&2; exit 1; }
mkdir -p docs/code
find docs/code -mindepth 1 -maxdepth 1 ! -name README.md -exec rm -rf {} +
cp -R "$doc/." docs/code/
rm -f docs/code/.lock
echo "Wrote docs/code/vitae/index.html"
