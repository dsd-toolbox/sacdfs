#!/bin/bash
# The exact heap gate of the upsampled view (tests/upsample_memory.rs, dhat; its three positive controls run
# in the same process and must fail their checks), repeated: N runs quiet, N runs of the glibc 2.17 build,
# N runs under busy processes (3 times the CPUs). The gate file is pinned by its hash in upsample-memory.sha256,
# next to this script: a changed hash is a changed check, to be reviewed again.
# usage: heap-flat.sh OUTDIR [N]   (run in the source tree)
set -u
out=$1 N=${2:-10}; mkdir -p "$out"
pin=$(dirname "$0")/upsample-memory.sha256
want=$(grep -o '^[0-9a-f]\{64\}' "$pin" | head -n 1)
have=$(sha256sum tests/upsample_memory.rs | cut -d' ' -f1)
echo "gate file tests/upsample_memory.rs sha256 $have (upsample-memory.sha256 says $want)" | tee "$out/gate-hash.txt"
[[ $have == "$want" ]] || { echo "FAIL: the gate file is not the one upsample-memory.sha256 names: a changed gate is reviewed again"; exit 1; }
exe() { python3 -I -c 'import json,sys
for l in sys.stdin:
    m = json.loads(l)
    if m.get("reason") == "compiler-artifact" and m.get("executable") and m["target"]["name"] == "upsample_memory" and m["profile"]["test"]:
        print(m["executable"])'; }
std=$(cargo test --locked --no-run --test upsample_memory --message-format=json 2>/dev/null | exe | tail -n 1)
old=$(cargo-zigbuild test --locked --no-run --test upsample_memory --target x86_64-unknown-linux-gnu.2.17 --message-format=json 2>/dev/null | exe | tail -n 1)
echo "standard build: $std"; echo "glibc 2.17 build: $old"
[[ -x $std && -x $old ]] || { echo "FAIL: could not build the test binaries"; exit 1; }
fail=0; : > "$out/runs.tsv"
run() { # LABEL BINARY
    local i s e
    for ((i = 1; i <= N; i++)); do
        s=$(date +%s); "$2" --nocapture > "$out/$1-$i.log" 2>&1; rc=$?; e=$(date +%s)
        printf '%s\t%s\t%s\t%ss\tload %s\n' "$1" "$i" "$([[ $rc == 0 ]] && echo pass || echo FAIL)" "$((e - s))" "$(cut -d' ' -f1-3 /proc/loadavg)" | tee -a "$out/runs.tsv"
        if [[ $rc != 0 ]]; then
            fail=$((fail + 1))
            # The job log must carry the reason of a failed run (the panic and the thread names), not only the
            # pass/FAIL line: the artifact is not always read, and a rerun of this gate takes hours.
            echo "::group::failed run $1 $i (exit $rc): panic lines and the last 60 lines of its log"
            grep -n -A3 'panicked at' "$out/$1-$i.log" | cut -c1-2000 | head -n 40
            tail -n 60 "$out/$1-$i.log" | cut -c1-2000
            echo "::endgroup::"
        fi
    done
}
run quiet "$std"
run glibc217 "$old"
cpus=$(nproc); busy=$((cpus * 3)); pids=()
for ((b = 0; b < busy; b++)); do (while :; do :; done) & pids+=($!); done
echo "$busy busy processes on $cpus CPUs"
run busy "$std"
kill "${pids[@]}" 2>/dev/null; wait 2>/dev/null
grep -h "control" "$out"/quiet-1.log | head -10 > "$out/controls-sample.txt"
echo "heap-flat: $(grep -c pass "$out/runs.tsv") passed, $fail failed of $((3 * N))"
[[ $fail == 0 ]]
