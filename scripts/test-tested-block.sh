#!/bin/bash
# SPDX-License-Identifier: GPL-3.0-or-later
#
# The steps of release.yml that make the block "Tested before release" and add it to the notes, run as they stand there: a
# release goes out whether the script that makes the block is missing, fails, prints nothing or prints something else.
# usage: scripts/test-tested-block.sh
set -euo pipefail
cd "$(dirname "$0")/.."
yml=$PWD/.github/workflows/release.yml work=$(mktemp -d)
trap 'rm -rf "$work"' EXIT
fail() { echo "FAIL: $*" >&2; exit 1; }

step() { # NAME: the script of that step
    awk -v name="      - name: $1" '
        $0 == name { found = 1; next }
        found && /^      - / { exit }
        body { sub(/^          /, ""); print }
        found && /^        run: \|$/ { body = 1 }' "$yml"
}
step "Count what was run" > "$work/count"
step "The notes, with the block" > "$work/notes"
[ -s "$work/count" ] && [ -s "$work/notes" ] || fail "a step is missing in release.yml"

# The words after "Not covered" on the release page say what the test plan's list says: every item of the list has its words here.
text=$(awk '/^          NOT_COVERED: >-$/ { on = 1; next } on && /^            / { sub(/^ +/, ""); printf "%s ", $0; next } on { exit }' "$yml")
list=$(awk '/^## What no release job tests$/ { on = 1; next } on && /^## / { exit } on && /^- / { n++ } END { print n + 0 }' docs/quality/README.md)
words=("images of real discs" "NAS hardware" "listening and playback on a DAC" "Windows 10 and 11 as a desktop" "the Finder and players on macOS")
[ "$list" = "${#words[@]}" ] || fail "the test plan lists $list things no release job tests, this script knows ${#words[@]}: change the plan, release.yml and this list together"
plan=$(sed -n '/^## What no release job tests$/,/^## How it works$/p' docs/quality/README.md | tr -d ',')
for w in "${words[@]}"; do
    case $text in *"$w"*) ;; *) fail "release.yml does not name: $w" ;; esac
    grep -qiF "$w" <<< "$plan" || fail "the test plan does not name: $w"
done
# And release.yml names nothing else: without the remarks in brackets, each item between commas is one of these words.
while IFS= read -r item; do
    known=no
    for w in "${words[@]}"; do [ "$item" != "$w" ] || known=yes; done
    [ "$known" = yes ] || fail "release.yml names something that the test plan's list does not have: $item"
done < <(sed -E 's/ *\([^)]*\)//g; s/\. *$//; s/, */\n/g' <<< "$text")
echo "ok: release.yml and the test plan name the same gaps"

run() { (cd "$work/run" && TAG=v9.9.9 GITHUB_REPOSITORY=o/r NOT_COVERED="a (b)" bash --noprofile --norc -eo pipefail "$1") > "$work/log" 2>&1; }
check() { # CASE SCRIPT yes|no: SCRIPT stands in for tested-before-release.sh (empty: there is none)
    rm -rf "$work/run"; mkdir -p "$work/run/.github/scripts" "$work/run/tested"
    [ -z "$2" ] || printf '%s\n' "$2" > "$work/run/.github/scripts/tested-before-release.sh"
    echo "the notes" > "$work/run/release-notes.md"
    run "$work/count" || fail "$1: the counting step ended with $?"
    [ ! -f "$work/run/tested.md" ] || cp "$work/run/tested.md" "$work/run/tested/"
    run "$work/notes" || fail "$1: the publishing job's step ended with $?"
    if [ "$3" = yes ]; then
        # shellcheck disable=SC2016 # as above
        [ "$(cat "$work/run/release-notes.md")" = "$(printf 'the notes\n\n## Tested before release\n\n- $(touch ran) `touch ran`')" ] || fail "$1: the block is not in the notes as it was"
    else
        [ "$(cat "$work/run/release-notes.md")" = "the notes" ] || fail "$1: the notes changed"
        grep -q '^::warning' "$work/log" || fail "$1: no warning"
    fi
    [ ! -e "$work/run/ran" ] || fail "$1: text of the block was run"
    echo "ok: $1"
}
# shellcheck disable=SC2016 # the block's text is no command
check "it prints a block" 'printf "%s\n" "## Tested before release" "" "- \$(touch ran) \`touch ran\`"' yes
check "the script is missing" "" no
check "it fails without output" "exit 7" no
check "it fails after half a block" 'echo "## Tested before release"; exit 1' no
check "it prints nothing" "exit 0" no
check "it prints something else" "echo hello" no
check "it prints far too much" 'echo "## Tested before release"; head -c 9000 /dev/zero | tr "\0" x' no
