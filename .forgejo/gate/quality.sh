#!/bin/sh
# Release quality gate (docs/quality/README.md). Run in the checkout of the commit under test, with the previous
# release's tag fetched. usage: quality.sh PREVIOUS_TAG
#  - converter path unchanged since PREVIOUS_TAG (src/pcm.rs, examples/dsf_to_wav.rs, and the locked versions of
#    dsd2pcm and dsd-upsample): pass, the page may say "not measured".
#  - changed: docs/quality/<version>.md must exist and carry a measurement (a results table, not "not measured").
# The measurement itself (dsd-measure run suites/sacdfs.toml) is not run here yet; see issue 62.
set -eu
prev=${1:?usage: quality.sh PREVIOUS_TAG}
ver=$(sed -n 's/^version = "\(.*\)"$/\1/p' Cargo.toml | head -n 1); ver=${ver%%-*}
conv=$(git diff --stat "$prev" HEAD -- src/pcm.rs examples/dsf_to_wav.rs)
lock() { git show "$1:Cargo.lock" 2>/dev/null | grep -A1 -E '^name = "(dsd2pcm|dsd-upsample)"$' | grep -v '^--'; }
git show "$prev:Cargo.lock" >/dev/null 2>&1 || { echo "FAIL: no Cargo.lock in $prev"; exit 1; }
deps=$( { lock "$prev"; echo '==='; lock HEAD; } | awk 'BEGIN{s=0} /^===$/{s=1;next} {a[s]=a[s] $0 "\n"} END{if(a[0]!=a[1])print "changed"}')
page=docs/quality/$ver.md
if [ -z "$conv" ] && [ -z "$deps" ]; then echo "converter and its dependencies unchanged since $prev: no measurement required"; exit 0; fi
echo "converter or a converter dependency changed since $prev"; echo "$conv"; [ -z "$deps" ] || echo "dependency versions changed"
[ -f "$page" ] || { echo "FAIL: $page is missing"; exit 1; }
if grep -qi 'no new measurement\|not measured' "$page" || ! grep -q '^|' "$page"; then
  echo "FAIL: $page carries no measurement table"; exit 1
fi
echo "$page carries a measurement"
