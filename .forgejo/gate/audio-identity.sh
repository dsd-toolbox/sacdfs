#!/bin/bash
# Tree and audio identity of a candidate against the previous release: both mount the test corpus in five
# output configurations; every name and the sha256 of every file must be the same (docs/test-plan.md:
# "Audio identity", "tree comparison"). usage: audio-identity.sh PREVIOUS CANDIDATE IMAGES_DIR OUTDIR HASH_TREE
set -u
prev=$(readlink -f "$1") cand=$(readlink -f "$2") imgs=$(readlink -f "$3") out=$4 hashtree=$(readlink -f "$5")
mkdir -p "$out"; work=$(mktemp -d); mnt=$work/mnt; mkdir -p "$mnt"; fail=0
mounted() { awk -v m="$mnt" '{ for (i = 7; i <= NF && $i != "-"; i++); if ($5 == m && $(i + 1) ~ /^fuse/) f = 1 } END { exit !f }' /proc/self/mountinfo; }
one() { # BINARY NAME OPTIONS...
    local bin=$1 name=$2; shift 2
    "$bin" --index-cache off "$@" "$imgs" "$mnt" 2> "$out/$name.log" || return 1
    local i; for ((i = 0; i < 100; i++)); do mounted && break; sleep 0.1; done
    "$hashtree" "$mnt" > "$out/$name.sha256" || { fusermount3 -u "$mnt"; return 1; }
    for ((i = 0; i < 100; i++)); do fusermount3 -u "$mnt" 2>/dev/null && break; sleep 0.2; done
    for ((i = 0; i < 50; i++)); do mounted || break; sleep 0.1; done
}
while IFS='|' read -r cfg opts; do
    # shellcheck disable=SC2086,SC2015
    one "$prev" "prev-$cfg" $opts && one "$cand" "cand-$cfg" $opts || { echo "FAIL $cfg: a mount or hash run failed"; fail=1; continue; }
    n=$(wc -l < "$out/cand-$cfg.sha256")
    if [[ $n -gt 0 ]] && cmp -s "$out/prev-$cfg.sha256" "$out/cand-$cfg.sha256"; then echo "ok   $cfg: $n files, names and sha256 identical"
    else echo "FAIL $cfg: $n files; $(diff "$out/prev-$cfg.sha256" "$out/cand-$cfg.sha256" | grep -c '^[<>]') differing lines"; diff "$out/prev-$cfg.sha256" "$out/cand-$cfg.sha256" | head -10; fail=1; fi
done <<'CFG'
default|--format dsf,wav
wav88|--format dsf,wav --pcm-rate 88200
wav352|--format dsf,wav --pcm-rate 352800
flatten|--format dsf,wav --flatten
dsfonly|--format dsf
CFG
rm -rf "$work"; exit $fail
