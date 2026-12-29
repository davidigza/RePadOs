#!/bin/bash

set -euo pipefail

trap 'echo "ERROR: linea $LINENO, codigo $?"' ERR

ROOT="$HOME/Documents/RePadOS"
REPO="$ROOT/upstream/ipad-nixos"

cd "$REPO"

export NIX_CONFIG="${NIX_CONFIG:-}
extra-experimental-features = nix-command flakes"

echo "===== FASE 28G ====="

echo "===== VALIDACION SSH ROOT ====="

sudo ssh \
    -n \
    -i /etc/nix/builder_ed25519 \
    -o UserKnownHostsFile="$REPO/keys/known_hosts_vz" \
    -o StrictHostKeyChecking=yes \
    -o BatchMode=yes \
    -p 31022 \
    builder@127.0.0.1 \
    'echo DAEMON_KEY_OK; uname -m'

echo "===== REGISTRO SSH ROOT ====="

sudo mkdir -p /var/root/.ssh
sudo chmod 700 /var/root/.ssh
sudo touch /var/root/.ssh/known_hosts
sudo chmod 600 /var/root/.ssh/known_hosts

sudo sh -c '
    cat "$1" /var/root/.ssh/known_hosts |
    sort -u > /var/root/.ssh/known_hosts.tmp
    cat /var/root/.ssh/known_hosts.tmp \
        > /var/root/.ssh/known_hosts
    rm /var/root/.ssh/known_hosts.tmp
' sh "$REPO/keys/known_hosts_vz"

echo "===== REGISTRO NIX BUILDER ====="

if sudo test -e /etc/nix/machines; then
    sudo cp -p /etc/nix/machines \
        "/etc/nix/machines.backup-$(date +%Y%m%d-%H%M%S)"
fi

printf '%s\n' \
    'ssh-ng://builder@127.0.0.1:31022 aarch64-linux,x86_64-linux /etc/nix/builder_ed25519 1 1 benchmark,big-parallel,kvm,nixos-test -' \
    | sudo tee /etc/nix/machines

sudo chmod 644 /etc/nix/machines

echo "===== VALIDACION STORE REMOTO ====="

NIX_BIN="$(command -v nix)"

sudo "$NIX_BIN" \
    --extra-experimental-features "nix-command flakes" \
    store ping \
    --store 'ssh-ng://builder@127.0.0.1:31022?ssh-key=/etc/nix/builder_ed25519'

echo "===== PRUEBA COMPILACION REMOTA ====="

sh tools/builder.sh build \
    --wait \
    --who repados-builder-test \
    --extra-experimental-features "nix-command flakes" \
    --max-jobs 0 \
    --impure \
    --print-build-logs \
    --expr '
        let
            flake = builtins.getFlake (toString ./.);
            pkgs = import flake.inputs.nixpkgs {
                system = "x86_64-linux";
            };
        in pkgs.runCommand "repados-remote-test-28g" {} 
            "uname -m > $out"
    ' \
    -o "$ROOT/build/remote-builder-test" \
    </dev/null

cat "$ROOT/build/remote-builder-test"

echo "===== REMOTE BUILDER TEST OK ====="

echo "===== COMPILACION KERNEL ORCHARD ====="

date

mkdir -p artifacts/live

sh tools/builder.sh build \
    --wait \
    --who repados-touch \
    --extra-experimental-features "nix-command flakes" \
    --max-jobs 0 \
    --print-build-logs \
    .#packages.x86_64-linux.m1n1-orchard-main-touch-demo \
    -o artifacts/live/gcroot-repados-touch \
    </dev/null

echo "===== FIN COMPILACION ====="

date

ls -lh artifacts/live/gcroot-repados-touch/

find -L artifacts/live/gcroot-repados-touch \
    -maxdepth 1 -type f \
    -exec shasum -a 256 {} \;

echo "===== FASE 28G COMPLETADA ====="

