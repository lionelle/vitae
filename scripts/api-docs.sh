#!/usr/bin/env bash
# Builds vitae's code documentation (rustdoc, private items included) into
# docs/api/, which git ignores: open docs/api/vitae/index.html. Warnings fail
# the build, as they do in CI.
set -euo pipefail
cd "$(dirname "$0")/.."
RUSTDOCFLAGS="-D warnings" cargo doc --no-deps --all-features --document-private-items
doc="${CARGO_TARGET_DIR:-target}/doc"
test -f "$doc/vitae/index.html" || { echo "no rustdoc output in $doc" >&2; exit 1; }
rm -rf docs/api
mkdir -p docs/api
cp -R "$doc/." docs/api/
rm -f docs/api/.lock
echo "Wrote docs/api/vitae/index.html"
