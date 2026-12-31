#!/bin/sh
set -eu
cd "$(dirname "$0")/.."
export ZIG_GLOBAL_CACHE_DIR="$PWD/build/cinema-zig"
export SOURCE_DATE_EPOCH=0
export CARGO_TARGET_DIR="$PWD/build/cinema-target-r2"
python3 scripts/task_log.py cinema-r2-tests cargo test --frozen --manifest-path shell/Cargo.toml -p repados-ui --features multimedia
python3 scripts/task_log.py cinema-r2-linux cargo zigbuild --frozen --manifest-path shell/Cargo.toml -p repados-ui --features multimedia --target aarch64-unknown-linux-musl --release
if [ ! -e build/rmc-alpha1-j81-diagnostic-r2 ]; then
    python3 scripts/task_log.py cinema-r2-assemble python3 scripts/rmc_candidate.py --revision=-r2 --assemble
fi
python3 scripts/task_log.py cinema-r2-verify python3 scripts/rmc_candidate.py --revision=-r2
