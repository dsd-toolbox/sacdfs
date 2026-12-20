[sacdfs](../README.md) › [Documentation](README.md) › Planned work

# Planned work

Every item the design notes, the deployment guide, the ARM test plan and the Packit page call a follow-up,
planned or about to change, in one table. Each row has an issue number. When an item is done, remove its row
here and its sentence in the source file.

| File | Section | What is planned | Issue |
|---|---|---|---|
| [deployment.md](deployment.md) | Exposure of the shares | The container will refuse to start SMB with neither `SMB_USER` nor `SMB_GUEST=1`, and NFS without `NFS_CLIENTS`; for now it warns | #794 |
| [design.md](design.md) | The seccomp deny-list (0.9.1) | A full-suite system call census per release and platform, to keep the deny-list right (planned for 0.10) | #803 |
| [design.md](design.md) | The seccomp deny-list (0.9.1) | Run the deny-list tests on the ARM board and turn the filter on for aarch64 | #802 |
| [design.md](design.md) | Mount point inside SOURCE | An image that is a symbolic link into the mount point is not detected by the scan | #796 |
| [design.md](design.md) | Speculative reading | Verify the speculation in the background on idle local images, then drop refuted frames | #799 |
| [design.md](design.md) | Stalled images | TOC loads on a growing thread pool instead of a fixed 8 | #797 |
| [design.md](design.md) | Tags: cover picture | Share one cover picture between the track files of a disc | #798 |
| [packit.md](packit.md) | Testing Farm plan | FUSE mount tests, once `/dev/fuse` is confirmed on the composes the plan uses | #800 |
| [arm64-test-plan.md](arm64-test-plan.md) | What is published for aarch64 | `.rpm` and `.deb` install and remove in userland containers on the board | #804 |
| [arm64-test-plan.md](arm64-test-plan.md) | Legs | The userland leg (suite on Debian, Ubuntu, Fedora, UBI) run from the candidate gate, not by hand | #805 |
| [arm64-test-plan.md](arm64-test-plan.md) | What is published for aarch64 | A share test on the container image built on the board | #813 |
| [arm64-test-plan.md](arm64-test-plan.md) | Planned, not yet written | The installer script on aarch64, run in a userland container | #812 |
| [arm64-test-plan.md](arm64-test-plan.md) | Planned, not yet written | FUSE mount tests in KVM guests: kernel 6.12 or later, enterprise kernels, a 64K-page kernel | #810 |
| [arm64-test-plan.md](arm64-test-plan.md) | Planned, not yet written | NFS export mounted by a guest client, end to end | #811 |
