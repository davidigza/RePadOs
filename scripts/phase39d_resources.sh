#!/bin/sh
set -eu
cd "$(dirname "$0")/.."
export CARGO_TARGET_DIR="$PWD/build/phase39d-4e5d5/cargo"
export ZIG_GLOBAL_CACHE_DIR="$PWD/build/phase39d-4e5d5/zig" CARGO_NET_OFFLINE=true SOURCE_DATE_EPOCH=0
verify() {
 python3 -B -c "import sys;sys.path.insert(0,'scripts');import phase39d_memory_audit as audit;audit.verify()"
}
verify
trap 'verify || exit 1' EXIT
for crate in sandbox memory budgeted-surface surface-linux; do
 manifest="system/repados-$crate/Cargo.toml"
 cargo fmt --manifest-path "$manifest" --check
 cargo test --frozen --manifest-path "$manifest"
 cargo clippy --frozen --manifest-path "$manifest" --all-targets --all-features -- -D warnings
 cargo clippy --frozen --target aarch64-unknown-linux-musl --manifest-path "$manifest" --all-targets --all-features -- -D warnings
 cargo zigbuild --release --frozen --target aarch64-unknown-linux-musl --manifest-path "$manifest"
done
manifest=system/repados-app-manager/Cargo.toml
cargo fmt --manifest-path "$manifest" --check
cargo test --frozen --manifest-path "$manifest" --features guest-diagnostics
cargo clippy --frozen --manifest-path "$manifest" --features guest-diagnostics --all-targets --all-features -- -D warnings
cargo clippy --frozen --target aarch64-unknown-linux-musl --manifest-path "$manifest" --features guest-diagnostics --all-targets --all-features -- -D warnings
