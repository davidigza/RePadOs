#!/bin/sh
set -eu
cd "$(dirname "$0")/.."
test "$(rustc --version | cut -d ' ' -f2)" = 1.100.1
test "$(zig version)" = 0.17.1
test "$(cargo-zigbuild --version)" = "cargo-zigbuild 0.25.1"
target=aarch64-unknown-linux-musl
export CARGO_TARGET_DIR="$PWD/shell/target"
export ZIG_GLOBAL_CACHE_DIR="$CARGO_TARGET_DIR/zig-cache"
export SOURCE_DATE_EPOCH=0
export RUSTFLAGS="--remap-path-prefix=$PWD=/repados --remap-path-prefix=${CARGO_HOME:-$HOME/.cargo}=/cargo"
cargo zigbuild --manifest-path system/repados-power/Cargo.toml --release --frozen --target "$target"
out=build/apps/repados-power-0.1.0
mkdir -p build/apps
cp "$CARGO_TARGET_DIR/$target/release/repados-power" "$out"
file "$out"
shasum -a 256 "$out" > "$out.sha256"
cat "$out.sha256"
