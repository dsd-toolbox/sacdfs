#!/bin/bash
# Build a release tag and a ref of this tree, then run scripts/cpu_ab.py on both (#447: the CPU cost of the
# idle decoder threads, 6-channel DST read, 0.10.1 against the current tree). Run in a source tree, on the
# performance runner: forge try REPO REF -- "perf: bash scripts/cpu_ab.sh v0.10.1 5"
#   cpu_ab.sh BASE_TAG [ROUNDS]     BASE_TAG is a vX.Y.Z tag of the public repository; the head is the checked-out tree.
set -euo pipefail
tag=${1:?base tag}
printf '%s\n' "$tag" | grep -Eq '^v[0-9]+\.[0-9]+\.[0-9]+$' || { echo "not a vX.Y.Z tag: $tag"; exit 2; }
rounds=${2:-5}
work=$(mktemp -d)
trap 'git worktree remove --force "$work/base" 2>/dev/null || true; rm -rf "$work"' EXIT
lscpu | grep -E 'Model name|^CPU\(s\)|Thread|Core|Socket'
git rev-parse -q --verify "refs/tags/$tag" >/dev/null || git fetch -q --depth=1 https://github.com/dsd-toolbox/sacdfs "refs/tags/$tag:refs/tags/$tag"
git worktree add -f "$work/base" "$tag"
(cd "$work/base" && cargo build --release --locked -q)
cargo build --release --locked -q
cp "$work/base/target/release/sacdfs" "$work/sacdfs-base"
cp target/release/sacdfs "$work/sacdfs-head"
echo "base $tag $(git rev-parse "$tag^{commit}"); head $(git rev-parse HEAD)"
python3 -I scripts/cpu_ab.py "$work/sacdfs-base" "$work/sacdfs-head" "$rounds"
