#!/bin/sh
set -eu
cd "$(dirname "$0")/.."
mkdir -p build
mode=${1:---demo}
case "$mode" in --demo|--preview) ;; *) echo 'Expected --demo or --preview' >&2; exit 2;; esac
cargo run --manifest-path shell/Cargo.toml -p repados-ui --release --frozen -- "$mode" build/home.png
echo "$PWD/build/home.png"
