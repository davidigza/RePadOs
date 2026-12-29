#!/bin/sh

# This script installs the Nix package manager on your system by
# downloading a binary distribution and running its installer script
# (which in turn creates and populates /nix).

{ # Prevent execution if this script was only partially downloaded
oops() {
    echo "$0:" "$@" >&2
    exit 1
}

umask 0022

tmpDir="$(mktemp -d -t nix-binary-tarball-unpack.XXXXXXXXXX || \
          oops "Can't create temporary directory for downloading the Nix binary tarball")"
cleanup() {
    rm -rf "$tmpDir"
}
trap cleanup EXIT INT QUIT TERM

require_util() {
    command -v "$1" > /dev/null 2>&1 ||
        oops "you do not have '$1' installed, which I need to $2"
}

case "$(uname -s).$(uname -m)" in
    Linux.x86_64)
        hash=f2e2db957cdd61d1553e1080e984044413cf46c714ce06ba2e2cc9b84297e678
        path=kvawj1m5k2i6vzyccypvvlbphqyrvx99/nix-2.36.1-x86_64-linux.tar.xz
        system=x86_64-linux
        ;;
    Linux.i?86)
        hash=610b39858d17dfeb5470eee6376d407fc49eca7f7e757ed016eb6d868a6f66fd
        path=3659rbxn72mxg9zh7rlw3hfpjdphm12g/nix-2.36.1-i686-linux.tar.xz
        system=i686-linux
        ;;
    Linux.aarch64)
        hash=ca50328973f037ebb2be99c06929b460c225360d400a41c7d31ea005138333ec
        path=cklgf3ci70qxqivc08g7g8j5hwfjzl48/nix-2.36.1-aarch64-linux.tar.xz
        system=aarch64-linux
        ;;
    Linux.armv6l)
        hash=704c35507acfe3b02f4244184bb646940414871bbb5762b19e03139def31d14f
        path=f3bmpf9s58rv154fxr2cj2xjw9yqvsn8/nix-2.36.1-armv6l-linux.tar.xz
        system=armv6l-linux
        ;;
    Linux.armv7l)
        hash=e063979368197c568b5f6f18b8ac92af16fa1b5e24d4edce9e71b560452c8281
        path=y6y5ixirb9piyd9c8h5qan1kaycpgsnw/nix-2.36.1-armv7l-linux.tar.xz
        system=armv7l-linux
        ;;
    Linux.ppc64)
        hash=7560d4cad1730e0abac014f3f46af6b7525490d2c2936324f0ab89617316da88
        path=vxj1l45ga71aq31hcpr4bsfi5iwdhgq8/nix-2.36.1-powerpc64-linux.tar.xz
        system=powerpc64-linux
        ;;
    Linux.ppc64le)
        hash=ff3ec9a9eed48a9ef1e3b9d617fa2750320f71414f2cbf8e55e2585858326720
        path=vqh807x16qa5a84smia7sivbjdmdwpyf/nix-2.36.1-powerpc64le-linux.tar.xz
        system=powerpc64le-linux
        ;;
    Linux.riscv64)
        hash=4e5fcd17015afdf4118e8019a300f799b1062fe23673068b0896353d69d83c76
        path=16ifbyjns6np8fk7ac2qjygzhk461smg/nix-2.36.1-riscv64-linux.tar.xz
        system=riscv64-linux
        ;;
    Darwin.arm64|Darwin.aarch64)
        hash=b5f22fcfc7c852758e7a3238ed28e64dd7b492fe0e158502b187950f4aaa8b02
        path=m6qxfppn2817jl2k023wykw4aikwg72a/nix-2.36.1-aarch64-darwin.tar.xz
        system=aarch64-darwin
        ;;
    FreeBSD.amd64|FreeBSD.x86_64)
        hash=2a5ca9bc1cfc565b79502d2c45a8fe65860b3232995c38f86f9bfb55015fcd20
        path=j1kw3nvswlmibv9brpfd81d1h87sa9mv/nix-2.36.1-x86_64-freebsd.tar.xz
        system=x86_64-freebsd
        ;;
    *) oops "sorry, there is no binary distribution of Nix for your platform";;
esac

# Use this command-line option to fetch the tarballs using nar-serve or Cachix
if [ "${1:-}" = "--tarball-url-prefix" ]; then
    if [ -z "${2:-}" ]; then
        oops "missing argument for --tarball-url-prefix"
    fi
    url=${2}/${path}
    shift 2
else
    url=https://releases.nixos.org/nix/nix-2.36.1/nix-2.36.1-$system.tar.xz
fi

tarball=$tmpDir/nix-2.36.1-$system.tar.xz

require_util tar "unpack the binary tarball"
if [ "$(uname -s)" != "Darwin" ]; then
    require_util xz "unpack the binary tarball"
fi

if command -v curl > /dev/null 2>&1; then
    fetch() { curl --fail -L "$1" -o "$2"; }
elif command -v wget > /dev/null 2>&1; then
    fetch() { wget "$1" -O "$2"; }
else
    oops "you don't have wget or curl installed, which I need to download the binary tarball"
fi

echo "downloading Nix 2.36.1 binary tarball for $system from '$url' to '$tmpDir'..."
fetch "$url" "$tarball" || oops "failed to download '$url'"

if command -v sha256sum > /dev/null 2>&1; then
    hash2="$(sha256sum -b "$tarball" | cut -c1-64)"
elif command -v shasum > /dev/null 2>&1; then
    hash2="$(shasum -a 256 -b "$tarball" | cut -c1-64)"
elif command -v openssl > /dev/null 2>&1; then
    hash2="$(openssl dgst -r -sha256 "$tarball" | cut -c1-64)"
else
    oops "cannot verify the SHA-256 hash of '$url'; you need one of 'shasum', 'sha256sum', or 'openssl'"
fi

if [ "$hash" != "$hash2" ]; then
    oops "SHA-256 hash mismatch in '$url'; expected $hash, got $hash2"
fi

unpack=$tmpDir/unpack
mkdir -p "$unpack"
tar -xJf "$tarball" -C "$unpack" || oops "failed to unpack '$url'"

script=$(echo "$unpack"/*/install)

[ -e "$script" ] || oops "installation script is missing from the binary tarball!"
export INVOKED_FROM_INSTALL_IN=1
"$script" "$@"

} # End of wrapping
