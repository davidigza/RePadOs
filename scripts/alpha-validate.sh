#!/bin/sh
# Offline only. Keep the two build trees distinct and propagate every failure.
set -eu
cd "$(dirname "$0")/.."
if [ "${1:-}" != --logged ]; then
 exec python3 scripts/task_log.py alpha-validate sh scripts/alpha-validate.sh --logged "$@"
fi
shift
task() {
 python3 scripts/task_log.py "$@"
}
test "$(rustc --version | cut -d ' ' -f2)" = 1.100.1
test "$(zig version)" = 0.17.1
test "$(cargo-zigbuild --version)" = "cargo-zigbuild 0.25.1"
export CARGO_TARGET_DIR="$PWD/build/alpha-target"
mkdir -p build/alpha-preview
REPADOS_PREVIEW="$PWD/build/alpha-preview" sh scripts/alpha-check.sh full
CARGO_TARGET_DIR="$PWD/build/alpha-repeat" sh scripts/alpha-check.sh full
task power_check python3 scripts/alpha_power_check.py
task bench python3 scripts/alpha_bench.py
task candidate python3 scripts/alpha_candidate.py
