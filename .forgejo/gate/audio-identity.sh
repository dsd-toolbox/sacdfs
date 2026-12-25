#!/bin/bash
# Tree and audio identity of a candidate against the previous release: both mount the test corpus in five
# output configurations; every name and the sha256 of every file must be the same (docs/test-plan.md:
# "Audio identity", "tree comparison"). usage: audio-identity.sh PREVIOUS CANDIDATE IMAGES_DIR OUTDIR HASH_TREE [ADDITIONS]
#
# ADDITIONS (optional): the files that one candidate version shows in addition to the previous release, for example a
# disc that a fix makes readable. First line "version CANDIDATE after PREVIOUS...": the candidate version and the
# previous versions it is valid against, e.g. "version 0.12.3 after 0.12.2 0.12.1"; the versions are those of
# `BINARY --version`. For any other pair of versions the list is not used and the check is the strict one. Then one entry
# per line: CONFIGS|PATH|TWIN. CONFIGS: configuration names separated by commas, or * for all. PATH: the new file as in
# the hash list ("./disc/Area/01 - Title.dsf"). TWIN: the file of the previous release's tree of the same configuration
# that it must equal, taken from an undamaged disc with the same content. *Why the twin:* the expected content comes from
# the previous release's own output of a disc that always worked, never from what the candidate happens to produce.
# Lines that start with # and empty lines are ignored. The candidate's tree must be the previous release's plus exactly
# the listed files, each with the hash of its twin: a file of the previous release missing or changed, an additional
# file that is not listed, and a listed file that is not there or differs from its twin all fail.
set -u
prev=$(readlink -f "$1") cand=$(readlink -f "$2") imgs=$(readlink -f "$3") out=$4 hashtree=$(readlink -f "$5") list=${6:-}
mkdir -p "$out"; work=$(mktemp -d); mnt=$work/mnt; mkdir -p "$mnt"; fail=0
# The hash of PATH in the hash list FILE, empty if it is not there.
hash_of() { awk -v p="$2" '{ h = $1; sub(/^[^ ]+  /, ""); if ($0 == p) print h }' "$1"; }
# Prints the lines "HASH  PATH" that the list adds in configuration CFG, with the hashes of the twins from the hash list
# FILE of the previous release; fails if a twin is not in it.
expected() { # CFG FILE
    local cfgs path ref h rc=0
    while IFS='|' read -r cfgs path ref; do
        case ",$cfgs," in *",$1,"*|",*,") ;; *) continue ;; esac
        h=$(hash_of "$2" "$ref"); [[ -n $h ]] || { echo "the twin $ref of $path is not in the previous release's tree" >&2; rc=1; continue; }
        printf '%s  %s\n' "$h" "$path"
    done < <(tail -n +2 "$list" | grep -Ev '^(#|$)')
    return $rc
}
mounted() { awk -v m="$mnt" '{ for (i = 7; i <= NF && $i != "-"; i++); if ($5 == m && $(i + 1) ~ /^fuse/) f = 1 } END { exit !f }' /proc/self/mountinfo; }
one() { # BINARY NAME OPTIONS...
    local bin=$1 name=$2; shift 2
    "$bin" --index-cache off "$@" "$imgs" "$mnt" 2> "$out/$name.log" || return 1
    local i; for ((i = 0; i < 100; i++)); do mounted && break; sleep 0.1; done
    "$hashtree" "$mnt" > "$out/$name.sha256" || { fusermount3 -u "$mnt"; return 1; }
    for ((i = 0; i < 100; i++)); do fusermount3 -u "$mnt" 2>/dev/null && break; sleep 0.2; done
    for ((i = 0; i < 50; i++)); do mounted || break; sleep 0.1; done
}
if [[ -n $list ]]; then
    list=$(readlink -f "$list"); have=$("$cand" --version | awk '{ print $2 }'); was=$("$prev" --version | awk '{ print $2 }')
    read -r -a head < <(sed -n '1p' "$list")
    ok=
    if [[ ${head[0]:-} == version && ${head[1]:-} == "$have" && ${head[2]:-} == after ]]; then
        for v in "${head[@]:3}"; do [[ $v == "$was" ]] && ok=1; done
    fi
    if [[ -n $ok ]]; then echo "additions: $(tail -n +2 "$list" | grep -Evc '^(#|$)') lines for $have after $was, from $list"
    else echo "the list of additions is for '${head[*]:1}', not for $have after $was: not used, the check is the strict one"; list=; fi
fi
while IFS='|' read -r cfg opts; do
    # shellcheck disable=SC2086,SC2015
    one "$prev" "prev-$cfg" $opts && one "$cand" "cand-$cfg" $opts || { echo "FAIL $cfg: a mount or hash run failed"; fail=1; continue; }
    n=$(wc -l < "$out/cand-$cfg.sha256")
    if [[ -n $list ]]; then
        sort "$out/prev-$cfg.sha256" > "$out/prev-$cfg.sorted"; sort "$out/cand-$cfg.sha256" > "$out/cand-$cfg.sorted"
        if ! expected "$cfg" "$out/prev-$cfg.sha256" > "$out/add-$cfg.txt" || ! sort "$out/add-$cfg.txt" > "$out/add-$cfg.sorted"; then echo "FAIL $cfg: the twin of a listed file is not in the previous release's tree"; fail=1; continue; fi
        comm -23 "$out/prev-$cfg.sorted" "$out/cand-$cfg.sorted" > "$out/lost-$cfg.txt"
        comm -13 "$out/prev-$cfg.sorted" "$out/cand-$cfg.sorted" > "$out/more-$cfg.txt"
        comm -13 "$out/add-$cfg.sorted" "$out/more-$cfg.txt" > "$out/unlisted-$cfg.txt"
        comm -23 "$out/add-$cfg.sorted" "$out/more-$cfg.txt" > "$out/absent-$cfg.txt"
        if [[ $n -gt 0 && ! -s $out/lost-$cfg.txt && ! -s $out/unlisted-$cfg.txt && ! -s $out/absent-$cfg.txt ]]; then
            echo "ok   $cfg: $n files; those of the previous release identical, $(wc -l < "$out/add-$cfg.sorted") listed additions as expected"
        else
            echo "FAIL $cfg: $n files; $(wc -l < "$out/lost-$cfg.txt") of the previous release missing or changed, $(wc -l < "$out/unlisted-$cfg.txt") not on the list, $(wc -l < "$out/absent-$cfg.txt") on the list but not there or with another hash"
            head -n 5 "$out/lost-$cfg.txt" | sed 's/^/  missing or changed: /'; head -n 5 "$out/unlisted-$cfg.txt" | sed 's/^/  not on the list: /'
            head -n 5 "$out/absent-$cfg.txt" | sed 's/^/  on the list, not there: /'; fail=1
        fi
        continue
    fi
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
