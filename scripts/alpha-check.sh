#!/bin/sh
set -eu
cd "$(dirname "$0")/.."
if [ "${1:-}" != --logged ]; then
 exec python3 scripts/task_log.py alpha-check sh scripts/alpha-check.sh --logged "$@"
fi
shift
task() {
 python3 scripts/task_log.py "$@"
}
export CARGO_TARGET_DIR="${CARGO_TARGET_DIR:-$PWD/build/alpha-target}" ZIG_GLOBAL_CACHE_DIR="$PWD/build/alpha-zig" SOURCE_DATE_EPOCH=0
export RUSTFLAGS="--remap-path-prefix=$PWD=/repados --remap-path-prefix=${CARGO_HOME:-$HOME/.cargo}=/cargo"
verify() {
 echo '45818db81117c8382fa96f2f859af4516135da2dd658c4c17b14b7be98932e34  /Volumes/Models/RePadOS/artifacts/repados-integrated-v015-r2/m1n1-linux.bin' | shasum -a 256 -c -
}
verify
trap 'verify || exit 1' EXIT
for d in system/repados-app-manager/Cargo.toml system/repados-compositor/Cargo.toml system/repados-power/Cargo.toml system/repados-protocol/Cargo.toml system/repados-surface/Cargo.toml shell/Cargo.toml apps/repados-system/Cargo.toml; do
 unit=$(basename "$(dirname "$d")")
 echo "$d"
 verify
 task "$unit-test" cargo test --frozen --manifest-path "$d"
 if [ "${1:-}" = full ]; then
 task "$unit-fmt" cargo fmt --manifest-path "$d" --all --check
 task "$unit-clippy" cargo clippy --frozen --manifest-path "$d" --all-targets -- -D warnings
 features=""
 if [ "$d" = shell/Cargo.toml ]; then
 features="--features repados-ui/alpha"
 task "$unit-test" cargo test --frozen --manifest-path "$d" $features
 fi
 task "$unit-zigbuild" cargo zigbuild $features --frozen --manifest-path "$d" --release --target aarch64-unknown-linux-musl
 fi
 verify
done
task python-tests python3 -m unittest discover -s tests
