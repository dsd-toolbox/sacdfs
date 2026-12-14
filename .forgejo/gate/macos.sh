#!/bin/bash
# SPDX-License-Identifier: GPL-3.0-or-later
# Runs inside the macOS VM, in the copied source tree (candidate-gate.yml, job macos): build, then the NFS mount compared
# with the Linux reference (fuse.sha256), then the upsampled view. Exits 1 on the first failure.
set -euo pipefail
cargo build --locked --release --features nfs --bins --example dsf_upsample
tests/macos-nfs.sh target/release/sacdfs-nfs nfs.sha256
cmp fuse.sha256 nfs.sha256
echo "$(wc -l < nfs.sha256) files: identical to Linux"
tests/macos-upsample.sh target/release/sacdfs-nfs target/release/examples/dsf_upsample
