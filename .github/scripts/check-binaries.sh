#!/bin/sh
# No program, library, package or disc image is committed, except the test images in
# tests/corpus/images/. Scorecard's Binary-Artifacts check is annotated as a whole
# (.github/scorecard.yml), so it no longer reports such a file. Run from the repository root;
# status 1 when a tracked file is refused or the files cannot be listed.
set -u
files=$(git ls-files) || { echo "check-binaries: git ls-files failed" >&2; exit 1; }
# git puts a name with special characters in double quotes, hence the "? at the end.
found=$(printf '%s\n' "$files" | grep -Ei '\.(iso|exe|dll|so|a|o|msi|jar|whl|deb|rpm)"?$' \
    | grep -Ev '^"?tests/corpus/images/')
[ -z "$found" ] && exit 0
echo "check-binaries: binary files are not committed outside tests/corpus/images/:" >&2
printf '%s\n' "$found" >&2
exit 1
