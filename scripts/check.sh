#!/bin/sh
# Local checks to run before every pull request.
#
# Format, clippy and tests run side by side. Clippy has its own build folder so
# that it does not wait for the tests to release theirs.
set -u
cd "$(dirname "$0")/.."

cargo fmt --all -- --check &
fmt=$!
cargo clippy -q -j 4 --target-dir target/clippy --workspace --all-targets -- -D warnings &
clippy=$!
cargo test -q -j 4 --workspace &
tests=$!

status=0
wait $fmt || { echo "FAILED: format (run 'cargo fmt --all')" >&2; status=1; }
wait $clippy || { echo "FAILED: clippy" >&2; status=1; }
wait $tests || { echo "FAILED: tests" >&2; status=1; }
[ $status -eq 0 ] && echo "All checks passed."
exit $status
