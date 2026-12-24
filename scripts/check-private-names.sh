#!/usr/bin/env bash
# Fail if commit identities or tracked files carry private details (adapted from pysacd).
# - Commit identities (author and committer): names in the home.arpa special-use domain,
#   private (RFC 1918) IPv4 addresses, and the regex in $PRIVATE_NAMES (a repository
#   variable, kept outside the repo).
# - Tracked files: home.arpa names and $PRIVATE_NAMES. Generic paths such as /mnt/smb and
#   private example addresses are normal in a filesystem's docs and tests, so they aren't
#   flagged here; real addresses belong in $PRIVATE_NAMES.
# - Lines added by each commit from $BASE_SHA to HEAD, with the patterns of the tracked files:
#   every commit is published, so a line that a later commit removes again still counts.
#   Only the place is printed. Without a usable $BASE_SHA this part is skipped (it says so).
# Commits listed in scripts/private-names-known-commits are already public in main's
# history (and in an immutable tag), so they are skipped. Never add new ones there.
# Commits are checked from $BASE_SHA (exclusive) to HEAD, or all of history.
set -euo pipefail

files='\.home\.arpa\b'
ids="$files"'|\b192\.168\.[0-9]{1,3}\.[0-9]{1,3}\b|\b10\.[0-9]{1,3}\.[0-9]{1,3}\.[0-9]{1,3}\b'
ids="$ids"'|\b172\.(1[6-9]|2[0-9]|3[01])\.[0-9]{1,3}\.[0-9]{1,3}\b'
if [ -n "${PRIVATE_NAMES:-}" ]; then
    files="$files|$PRIVATE_NAMES"
    ids="$ids|$PRIVATE_NAMES"
fi
status=0

# A search has three outcomes: git grep and grep exit 0 (a hit), 1 (clean) or anything else
# (the check itself failed). Only 0 and 1 are answers; a failure stops the check (exit 2)
# instead of passing it, e.g. for an invalid PRIVATE_NAMES regex.
# An empty alternative (a leading or trailing |, or only blanks) would match every line.
if [ -n "${PRIVATE_NAMES:-}" ] && printf '%s' "$PRIVATE_NAMES" | grep -qE '^[[:space:]]*$|^\||\|$|\|\||\(\||\|\)'; then
    echo "::error::PRIVATE_NAMES has an empty alternative or is blank; refusing to run"
    exit 2
fi
failed() { echo "::error::the check itself failed ($1)"; exit 2; }

# This script spells the patterns out, and the known-commits list names a domain
rc=0
git grep -nIiE -e "$files" -- . ':(exclude)scripts/check-private-names.sh' \
    ':(exclude)scripts/private-names-known-commits' \
    ':(exclude)scripts/test-check-private-names.sh' || rc=$?
case $rc in
    0) echo "::error::private details found in tracked files (matches above)"; status=1 ;;
    1) ;;
    *) failed "$rc" ;;
esac

range=HEAD
if [ -n "${BASE_SHA:-}" ] && [ "${BASE_SHA}" != "0000000000000000000000000000000000000000" ] \
        && git cat-file -e "${BASE_SHA}^{commit}" 2>/dev/null; then
    range="${BASE_SHA}..HEAD"
fi

if [ "$range" = HEAD ]; then
    echo "no usable BASE_SHA: the lines added by each commit are not scanned"
else
    tmp=$(mktemp -d)
    trap 'rm -rf "$tmp"' EXIT
    # -c shows a merge commit as a combined diff, where a line that no parent has carries one + per parent
    git -c diff.noprefix=false -c diff.mnemonicPrefix=false log -c -p --no-color --no-ext-diff --no-textconv \
        --format='commit %h' "$range" -- . ':(exclude)scripts/check-private-names.sh' \
        ':(exclude)scripts/private-names-known-commits' \
        ':(exclude)scripts/test-check-private-names.sh' > "$tmp/log" || failed "git log $?"
    # Line N of "places" says where line N of "added" comes from, so that only the text is searched
    : > "$tmp/places"
    : > "$tmp/added"
    LC_ALL=C awk -v places="$tmp/places" -v added="$tmp/added" '
        /^commit / { commit = $2; parents = 0; next }
        /^diff / { parents = 0; next }
        /^@@/ {
            match($0, /^@+/); parents = RLENGTH - 1
            plus = ""; for (i = 0; i < parents; i++) plus = plus "+"
            match($0, /\+[0-9]+/); line = substr($0, RSTART + 1, RLENGTH - 1) + 0
            next
        }
        !parents { if (/^\+\+\+ /) { path = substr($0, 5); sub(/^b\//, "", path) } next }
        /^\\/ { next }
        {
            mark = substr($0, 1, parents)
            if (mark == plus) {
                print commit " " path ":" line > places
                print substr($0, parents + 1) > added
            }
            if (mark !~ /-/) line++
        }' "$tmp/log" || failed "awk $?"
    rc=0
    grep -naiE -e "$files" "$tmp/added" > "$tmp/hits" || rc=$?
    [ "$rc" -le 1 ] || failed "$rc"
    if [ "$rc" -eq 0 ]; then
        cut -d: -f1 "$tmp/hits" | awk 'NR == FNR { hit[$1]; next } FNR in hit' - "$tmp/places"
        echo "::error::private details in lines a commit adds (places above); a later commit that removes them does not help, the commit itself must change"
        status=1
    fi
fi

# An empty or missing list is fine (grep exits 1); the list is data, not a search for a private name
known=$({ grep -oE '^[0-9a-f]{7,40}' scripts/private-names-known-commits 2>/dev/null || true; } | tr '\n' '|' | sed 's/|$//')
if git rev-parse --verify -q HEAD >/dev/null; then
    log=$(git log --format='%H %h %an <%ae> %cn <%ce>' "$range") || failed "git log $?"
    # Stopgap of 3 Dec 2026, to be removed when the agents get a publishable bot identity:
    # an author or committer e-mail that is exactly <product>-agent@noreply.home.arpa is not a
    # private detail here. Only the whole <address> is dropped (case-sensitive); the same
    # domain anywhere else (files, names, other addresses) still fails. Commits carrying it
    # must not be published to the public mirror as they are.
    log=$(printf '%s\n' "$log" | sed -E 's/<[a-z0-9]+(-[a-z0-9]+)*-agent@noreply\.home\.arpa>//g') || failed "sed exited $?"
    rc=0
    hits=$(printf '%s\n' "$log" | grep -iE -e "$ids") || rc=$?
    [ "$rc" -le 1 ] || failed "$rc"
    if [ -n "$known" ] && [ -n "$hits" ]; then
        rc=0
        hits=$(printf '%s\n' "$hits" | grep -vE "^($known)") || rc=$?
        [ "$rc" -le 1 ] || failed "$rc"
    fi
    if [ -n "$hits" ]; then
        printf '%s\n' "$hits" | cut -d' ' -f2-
        echo "::error::private details found in commit identities (matches above)"
        status=1
    fi
fi

[ "$status" -eq 0 ] && echo "no private details found"
exit "$status"
