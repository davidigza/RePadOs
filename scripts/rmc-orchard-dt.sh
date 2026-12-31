#!/bin/sh
# Offline build check only. No path from this test tree to an iPad payload.
set -eu
cd "$(dirname "$0")/.."
grep -Fx 'commit=16d52905a4358a96e1f07d8fab2729418379ee55' upstream/orchard/kernel/upstream.lock
base=$PWD/logs/alpha1-orchard
(cd "$base" && shasum -a 256 -c ../../automation/orchard-j81.sha256)
out=$(mktemp -d "$PWD/build/j81-check.XXXXXX")
cd "$out"
cat > check.dts <<'DTS'
#include "t7001-j81.dts"
&ans { status = "disabled"; };
&ans_mbox { status = "disabled"; };
&pcie { status = "disabled"; };
&pcie_dart1 { status = "disabled"; };
&sound_speakers { status = "disabled"; };
&speaker_amp0 { status = "disabled"; };
&speaker_amp1 { status = "disabled"; };
&mca3 { status = "disabled"; };
DTS
clang -E -x assembler-with-cpp -undef -nostdinc -I"$base" -I"$base/include" check.dts > check.i
dtc -@ -I dts -O dtb -o check.dtb check.i
for label in ans ans_mbox pcie pcie_dart1 mca3 sound_speakers speaker_amp0 speaker_amp1; do
    path=$(fdtget check.dtb /__symbols__ "$label")
    test "$(fdtget check.dtb "$path" status)" = disabled
    driver=$(fdtget check.dtb "$path" compatible)
    case "$label" in
        mca3) test "$driver" = apple,t7001-mca ;;
        sound_speakers) test "$driver" = audio-graph-card2 ;;
        speaker_amp*) test "$driver" = maxim,max98721 ;;
    esac
    echo "$label $path $driver disabled"
done
shasum -a 256 "$out/check.dtb"
