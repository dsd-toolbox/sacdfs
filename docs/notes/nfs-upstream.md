[sacdfs](../../README.md) › [Documentation](../README.md) › [Notes](README.md) › NFS upstream

# The NFS protocol layer and upstream

The question (#287): should the NFS front end depend on upstream's NFSv3 server, nfs3_server, instead of the protocol layer vendored from nfsserve 0.11.0 in `src/nfs/proto`? This note holds the comparison with nfs3_server 0.12.0 (with nfs3_types 0.6.0), the decision, and what is left to do. Compared on 9 December 2026 by reading both source trees; the comparison was not run against a build of the two.

## Decision

**The vendored copy stays, and upstream is now visible to the dependency checks.** `Cargo.toml` lists `nfs3_server = "0.12.0"` as an optional dependency that no feature enables and no code uses. It puts the crate and its dependencies into `Cargo.lock`, so `cargo deny check advisories` and `cargo audit` report an advisory against nfs3_server or nfs3_types when one is published, without anyone remembering to compare. `deny.toml` allows the Unlicense for the two upstream crates that carry it (a public-domain dedication, compatible with GPL-3.0-or-later). Nothing is compiled from it.

Reasons, in order of weight:

1. **MSRV.** nfs3_server 0.12.0 needs Rust 1.88 and sacdfs builds with 1.85 (checked in CI). Depending on it means raising the minimum Rust version of every build, packages included, for one optional feature.
2. **API fit.** Upstream has no hook for FSSTAT (it answers a fixed 1 TiB), reserves the first 8 bytes of a file handle for the server's own generation, and uses `tracing` and `anyhow`; sacdfs uses `log` and `std::io::Error` and derives handles from the file system. The front end (`src/nfs/mod.rs`, `src/nfs/serve.rs`) and the handle code would be rewritten against a different trait, in a change that cannot be built on the maintenance host and touches the macOS client path.
3. **Limits that exist only here.** Upstream bounds records and the calls in flight per transaction tracker, but in 0.12.0 we found no bound on connections at once, no bound on replies waiting to be written per connection, and no connection that gives way to a new one. The vendored `tcp` is built for these.
4. **Weight.** The published crate pulls in `anyhow`, `bytes`, `derive-where`, `tracing` and nfs3_types and its macros; the vendored copy needs only tokio, async-trait, byteorder and num-*.
5. **Licence** is not a reason either way: nfs3_server is BSD-3-Clause like the vendored code; nfs3_types is Unlicense.

Who follows advisories afterwards: the dependency check, through the listed crate. A report names nfs3_server, which is not the code that runs; the person who gets it compares the fix with `src/nfs/proto` as described in the header of `src/nfs/proto/mod.rs` and ports it.

**To undo:** delete the `nfs3_server` line from `Cargo.toml`, the `exceptions` block from `deny.toml`, and run `cargo update -w`. **To go further** (drop the copy): items 1 and 2 above are the conditions: Rust 1.88 accepted, and upstream gaining FSSTAT and handle hooks and connection bounds. Revisit at each upstream release.

## Comparison by file

"Ours" is `src/nfs/proto`; "upstream" is nfs3_server 0.12.0 and nfs3_types 0.6.0.

| Area | Upstream 0.12.0 | Ours | Result |
|---|---|---|---|
| `vfs` (file system trait) | `NfsReadFileSystem`/`NfsFileSystem`; handle trait with 56 usable bytes after an 8-byte server generation; `authorize` hook; `fsinfo` hook | `id_to_fh` and `fh_to_id` required and async; `serverid`; `fsstat` and `permits` hooks | Upstream gained the credential hook and a handle trait; it still has no FSSTAT hook |
| `rpcwire` | Record limit is optional (`max_rpc_record_size`, default none); AUTH_SYS parsed and passed to `authorize`; `AUTH_TOOWEAK` for refused calls | Record bound always on ([`MAX_RECORD`]); refused calls get AUTH_ERROR; ping excepted | Equal in effect when upstream's limit is set; ours is not optional |
| `tcp` | Builder; listener gives up after 16 consecutive failed accepts; 256 active transactions per connection | Bounded calls in flight per connection and connections at once; a failed accept does not stop the server; replies not yet written bounded; an idle connection makes room | Ours covers more; no connection bound found upstream |
| `xdr` / nfs3_types | `BoundedVec` and `BoundedOpaque` with compile-time limits; decoder reads `Vec::with_capacity(len)` in `vec.rs` after a length check | Variable-length data read as it arrives, never allocated from its declared length | Upstream bounds by type; whether its `with_capacity` is guarded by the data left in the record was not verified here and is the first thing to check |
| `transaction_tracker` | Bounded (256); locks taken with `expect("lock is poisoned")` | Bounded; no panic on a poisoned lock or a clock near the epoch | Ours does not panic on those |
| `nfs_handlers` | FSSTAT fixed 1 TiB; PATHCONF says 32768-byte names and a link maximum of 0; READDIR with cookie verifier left unchecked (commented out) | FSSTAT from the file system; PATHCONF 255-byte names and 1 link; READDIR limits saturate and start from the cookie; a failed SETATTR guard answered once | Upstream's SETATTR guard path answers in its own way; ours differ on the points listed |
| `mount_handlers` | MNT offers AUTH_NULL and AUTH_UNIX | MNT offers AUTH_SYS only; refuses a path longer than MNTPATHLEN | Ours is narrower |
| `portmap_handlers`, `context` | As nfsserve | As nfsserve | No difference found |
| Not vendored | `fs_util`, `memfs`, `nfs_ext` | Left out | Not needed |

What upstream fixed that our limits do not cover: nothing found. The record limit, the credential hook and bounded decoding exist upstream now, and ours exist already.

What we changed that upstream lacks: the FSSTAT hook, fixed per-file-system handles with no server-start generation, bounds on connections and unwritten replies, and the MNT, PATHCONF and READDIR corrections above.

## Tests

The hostile-input tests (`tests/nfs.rs`) and the fuzz target (`fuzz/fuzz_targets/nfs_rpc.rs`, with its seeds) run on the vendored layer, which this change does not touch; the pull request's checks run them.

## To offer upstream

Whether to send these is for a later decision; none of it concerns a published advisory.

- A hook for FSSTAT, so a file system can report its real size.
- Bounds on connections at once and on replies waiting to be written.
- No panic on a poisoned lock in the transaction tracker.
- PATHCONF values that match a read-only file system with no hard links, and a mount path length check.

## See also

- [Design: the NFS front end](../design.md)
- [Notes](README.md)

Part of the [DSD Toolbox](https://github.com/dsd-toolbox/dsd-toolbox).
