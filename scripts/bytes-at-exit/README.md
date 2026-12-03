# Bytes at exit

`shim.c` is a counting allocator for `LD_PRELOAD`: it counts every byte allocated and not freed
(a size header in each block, so no free event is lost) and prints one line at exit:
`bytes-at-exit pid=… live_bytes=… live_blocks=… peak_bytes=… allocs=…`
(to the file in `BYTES_AT_EXIT_FILE` if set, else stderr).

`selftest.sh` is its positive control: a clean program must report 0 and the same program leaving
three 1000-byte blocks must report exactly 3000. Run it whenever `shim.c` changes.

The gate on the released binary (lab host, needs FUSE): mount an image with the unmodified release
build under the shim, make 1, 10 and 130 conversions of the upsampled view, unmount, and compare the
`live_bytes` of the daemon's line across the three counts on the same build. Equal is the condition;
a difference needs a named cause in bytes. The helper process the daemon forks prints its own line
(its own pid). Not wired into CI.

Limits: a block that a library maps by itself (`mmap`) is not counted; blocks the dynamic loader
allocated before the shim was bound are served from a small static arena and are not counted.
