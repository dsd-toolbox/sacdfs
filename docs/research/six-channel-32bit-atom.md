[sacdfs](../../README.md) › [Documentation](../README.md) › 6-channel DST on 32-bit Atom NAS CPUs

# 6-channel DST on 32-bit Atom NAS CPUs

Where the CPU time goes when the `i686` build serves a 6-channel DST area, what makes it slower
than the x86_64 build, and which changes are worth making. Measured on 16 Dec 2026 with sacdfs
0.11.0 (scarletbook 1.3.2, dsd2pcm 0.2.1). Issue #518.

## Summary

- **DST decoding is the stage that matters.** On the i686 build it takes 82 % of the CPU of a
  6-channel WAV read with the `fast` filter, 70 % with `precise`, and nearly all of a DSF read.
  It costs **1.9 times** the CPU of the x86_64 build on the same core, but there the x86_64
  build decodes in scarletbook's AVX2 path, which an Atom does not have, so the penalty on an
  Atom is smaller (see [Function-level profile](#function-level-profile)).
- **The conversion is the smaller part.** dsd2pcm's `fast` filter costs 1.45 times the x86_64
  build, `precise` 1.68 times, with the stand-in's AVX2 kernels; on the SSE2 kernels an Atom runs,
  1.35 and 1.26 times. Even a free conversion would leave 6-channel WAV below 2 times
  real time on an AS-302T-class CPU if decoding stays as it is.
- **Compiler flags give nothing.** `-C target-cpu=atom` (SSSE3, MOVBE, the in-order Atom's
  scheduling) decodes about 8 % slower and converts no faster. Turning overflow checks off
  changes nothing measurable. A second i686 archive built for SSSE3 is not worth it.
- **The output is byte-identical** across every build and option measured.

The proposed targets (DSF at least 3 times real time, WAV `fast` at least 2 times) depend on DST
decoding getting about 1.4 times faster on 32-bit x86. That is work in scarletbook.

## How it was measured

There is no Atom among the test machines. The stand-in is a Ryzen 9 5950X (Zen 3, out of order, far more
cache, about 3 times the clock of an Atom D2700), with every process pinned. This hides what an
in-order core with a 512 KiB L2 does to the same code: the ratios below are between two builds on
the same core, not Atom speeds.

Two scripts measure it on a CI runner:

- [`scripts/stage_32bit.sh`](../../scripts/stage_32bit.sh) builds
  [`examples/stage_32bit.rs`](../../examples/stage_32bit.rs) for x86_64 (as released), for i686
  as released (`target-cpu=pentium4`, static musl), with `target-cpu=atom`, and without overflow
  checks. Each runs on one pinned CPU, in process and without FUSE: a fresh tree and engine (one
  thread, no cache) read every DSF file of the area (DST decoding plus the DSF layout); the
  converter turns the same DSD into 176.4 kHz PCM frame by frame, as the filesystem calls it; a
  scan-only pass (0.6 to 1 ms per audio second) is the overhead of the fresh tree. The builds run
  in turn, four rounds.
- [`scripts/profile_32bit.sh`](../../scripts/profile_32bit.sh) mounts the same image with each
  build, pinned to 2 cores and their SMT siblings, and reads the area through FUSE as DSF and as
  WAV at 1, 2 and 4 threads.

The input is the multichannel area of `tests/corpus/images/dst-features-2ch-6ch.iso`: 3 tracks,
6 channels, 0.467 s of DST. It is short, so every figure is a median over many passes.

## Stage split

CPU seconds per second of audio, one core, median of four rounds (the spread between rounds was
under 10 %, except one `pcm-fast` round of the i686 build at 0.027):

| Stage | x86_64 | i686 | i686 / x86_64 | i686 `target-cpu=atom` |
| --- | --- | --- | --- | --- |
| DST decoding and DSF layout | 0.0795 | 0.150 | 1.89 | 0.163 |
| Conversion, `fast` | 0.0226 | 0.0327 | 1.45 | 0.036 |
| Conversion, `precise` | 0.0383 | 0.0643 | 1.68 | 0.067 |
| One pass over the decoded bytes | 0.0004 | 0.0007 | (64-bit adds) | 0.0005 |

Share of the i686 build's CPU per 6-channel read: DSF, decoding nearly all; WAV `fast`,
decoding 82 % and conversion 18 %; WAV `precise`, decoding 70 % and conversion 30 %.

One build of the i686 binary, in one run, decoded at 0.086 (1.23 times x86_64), while the
`atom` build of the same run decoded at 0.154 and every later build of the same source at 0.144
to 0.152. It was not reproduced. If it is real, the decoder's speed on 32-bit x86 depends on
where its code lands (alignment of the hot loops); that is worth checking in scarletbook before
any rewrite.

## Through FUSE

Times real time of the whole read, 2 cores and their SMT siblings, median of 3 rounds of 8 mounts
(the fixed cost of each mount weighs heavily on 0.467 s of audio, so the absolute speeds are
lower bounds):

| Format | Threads | x86_64 | i686 | i686 CPU / x86_64 CPU | i686 system time |
| --- | --- | --- | --- | --- | --- |
| DSF | 1 | 14.1 | 7.8 | 1.85 | 41 % |
| DSF | 2 | 17.4 | 9.9 | 1.72 | 40 % |
| DSF | 4 | 17.7 | 10.0 | 1.81 | 38 % |
| WAV `fast` | 1 | 9.9 | 5.5 | 1.75 | 35 % |
| WAV `fast` | 2 | 11.1 | 6.2 | 1.77 | 32 % |
| WAV `fast` | 4 | 11.6 | 6.8 | 1.75 | 30 % |
| WAV `precise` | 1 | 8.9 | 4.7 | 2.03 | 28 % |
| WAV `precise` | 2 | 10.4 | 5.2 | 1.99 | 31 % |
| WAV `precise` | 4 | 12.6 | 7.5 | 1.73 | 30 % |

- **System time** is 30 to 41 % of the i686 build's CPU against 21 to 25 % for x86_64. On the
  stand-in, a 32-bit program's system calls go through the 64-bit kernel's compatibility layer;
  an AS-302T runs a 32-bit kernel, where this cost differs. It is not a finding about our code
  until it is measured on the real CPU.
- **Threads:** on the stand-in, the second thread adds 11 to 27 %, and the SMT siblings (4
  threads) 1 to 44 %, unevenly between formats. An in-order Atom gains more from Hyper-Threading than Zen 3 does, so the
  default (one thread per logical CPU: 4 on a 2-core Atom) stays until the real CPU says
  otherwise.
- **First play:** the first 64 KiB of a fresh mount took 7 to 10 ms on the i686 build and 4 to
  5 ms on x86_64 (DSF); WAV's first 64 KiB, header and start, under 0.5 ms on both.
- **Startup** (mount, list the area, unmount) took 59 to 83 ms of CPU on the i686 build and 8 ms
  on x86_64. It happens once per mount, not per track, and part of it is the same
  compatibility layer.

## What this means on an AS-302T-class CPU

The AS-302T read multichannel DST at 1.27 times real time before scarletbook 0.6.1 made 32-bit
DST about 1.7 times faster, so about 2.2 times real time as DSF is expected now (not measured).
If the stage shares above hold on the Atom (an assumption: an in-order core may weigh them
differently), the same CPU would read 6-channel WAV at about 1.8 times real time with `fast` and
1.5 times with `precise`.

| Change | DSF | WAV `fast` | WAV `precise` |
| --- | --- | --- | --- |
| Today (projected) | 2.2 | 1.8 | 1.5 |
| DST decoding 1.4 times faster on i686 | 3.1 | 2.4 | 1.9 |
| Conversion 1.3 times faster on i686 | 2.2 | 1.9 | 1.7 |
| Both | 3.1 | 2.5 | 2.1 |

## Causes and changes, ranked by gain

1. **DST decoding on 32-bit x86 (scarletbook): the 1.89 times penalty, measured against the
   x86_64 build's AVX2 path.** Up to 1.4 times
   faster 6-channel decoding on i686 is the change that meets the DSF and WAV targets. The
   requirement for scarletbook names the hardware, this measurement and the target; which of
   its functions take the time is in [Function-level profile](#function-level-profile): the generic
   `dst::run` path, with `leading_zeros` alone 10 % of the i686 build's decoding.
2. **The conversion on 32-bit x86 (dsd2pcm): 1.35 times (`fast`), 1.26 times (`precise`) on
   the SSE2 kernels an Atom runs (1.45 and 1.68 times with the stand-in's AVX2 kernels).**
   Candidates in dsd2pcm's own code, to be measured there: the paired first-stage lookups
   convert each sum from a 64-bit integer to a double, which 32-bit x86 with SSE2 has no
   instruction for, while the value always fits 32 bits; the SSE2 lane kernels' independent sums
   against the 8 vector registers of 32-bit x86. At most 18 to 30 % of a WAV read's CPU.
3. **Build settings of the i686 archive (sacdfs).** Measured, neither adopted (#622):
   dsd2pcm in one codegen unit (as scarletbook already is, #270) and profile-guided optimisation of
   the i686 build, which the toolchain cannot build for that target. Fat
   LTO was measured before and is slower (#270). Each is kept only with a measured gain and
   byte-identical output.

Measured and rejected: `-C target-cpu=atom` (a second SSSE3 archive), and turning overflow
checks off in the release profile.

## dsd2pcm in one codegen unit (#622)

`[profile.release.package.dsd2pcm] codegen-units = 1` was built next to the released settings
(`scripts/stage_32bit.sh 40 x64,x64-cgu,i686,i686-cgu 4`, four rounds, one CI runner, one pinned CPU;
lowest of the four rounds per stage, CPU s per audio s):

| Build | DST+DSF | pcm-fast | pcm-precise |
|---|---|---|---|
| x86_64 | 0.0876 | 0.0198 | 0.0352 |
| x86_64, dsd2pcm one unit | 0.0897 | 0.0230 | 0.0424 |
| i686 | 0.1448 | 0.0298 | 0.0596 |
| i686, dsd2pcm one unit | 0.1426 | 0.0359 | 0.0762 |

All outputs are byte-identical (same hashes). One unit is no faster on a converter stage (it is 15 to
28 % slower on i686 and 16 to 20 % on x86_64, with noisy rounds) and gains 1.5 % on DST decoding, under the
3 % bar. It is not adopted.

## Profile-guided optimisation (#622)

`scripts/stage_32bit.sh 40 x64,i686,i686-pgo 4` builds an instrumented i686 musl binary
(`-C profile-generate`), trains it on the 6-channel image, merges the profile with `llvm-profdata` and
rebuilds with `-C profile-use`. On the lab runner the first step fails: `can't find crate for
profiler_builtins`, because the toolchain's standard library for `i686-unknown-linux-musl` ships no
profiler runtime. No PGO gain could be measured, and a release build that depends on a profile
cannot be made reproducible from the pinned toolchain. PGO is left out of the i686 archive. It can be
tried again if a toolchain ships the profiler runtime for that target.

## Function-level profile

The CI runners have neither `perf` nor valgrind, so `examples/stage_32bit.rs` has its own sampling
profiler: with `STAGE_PROFILE` set, a 1 ms CPU-time timer records where each stage is running, and
[`scripts/prof_32bit.sh`](../../scripts/prof_32bit.sh) names the samples by function and crate from
line tables (`addr2line`). Both builds are as released apart from line tables, on one pinned CPU of
the stand-in, 6,500 to 25,000 samples per stage and build. The timed decoding came out 12 to 15 % below the
stage split above on both builds (0.070 and 0.128 CPU s per audio s), the same ratio within 4 %.

**The stand-in picks code paths an Atom does not have.** Both scarletbook and dsd2pcm choose a
code path for the CPU at run time. On the stand-in's Zen 3:

- scarletbook's x86_64 build decodes in its AVX2 path (`dispatch::avx2::run`, 84 % of the
  stage), while its i686 build runs the generic `dst::run::<…, u32>`. So the 1.89 times above
  compares AVX2 on x86_64 with no AVX2 on i686. An AS-302T-class Atom has no AVX2, so the 32-bit
  penalty that matters there is smaller than measured, by an amount the stand-in cannot show
  without a way to keep scarletbook off AVX2.
- dsd2pcm's i686 build also uses its AVX2 and FMA kernels on the stand-in. Capped to SSE2, as on
  an Atom (`DSD2PCM_SIMD=sse2` on both builds), the conversion's 32-bit penalty is **1.35 times**
  (`fast`: 0.0230 against 0.0310) and **1.26 times** (`precise`: 0.0473 against 0.0597), not
  1.45 and 1.68.

### DST decoding on i686

Share of the i686 build's decoding CPU (run 17890; names are scarletbook's own functions, as the
line tables give them; the inlined `core` helpers are listed where they ran):

| Where | i686 share | i686 CPU s per audio s | x86_64 CPU s per audio s |
| --- | --- | --- | --- |
| `dst::run::<2, 6, 4, u32>` and what it inlines | 61 % | 0.078 | (AVX2 path) |
| `dst::run::<2, 6, 16, u32>` | 12 % | 0.015 | (AVX2 path) |
| `dst::run::<1, 6, 16, u32>`, `<1, 6, 4, u32>` | 12 % | 0.016 | (AVX2 path) |
| inlined in these: `leading_zeros` | 10.2 % | 0.0130 | 0.0002 |
| inlined in these: `wrapping_mul` | 1.9 % | 0.0025 | 0.0001 |
| inlined in these: `unchecked_shl` | 1.9 % | 0.0024 | 0.0005 |
| zig's `memset` and `memcpy` (the C library of the static build) | 5.5 % | 0.0071 | (glibc, no line tables) |
| `Lane::build_tables`, `Bits::rice`, `read_ptable` | 1.5 % | 0.0018 | 0.0018 |

`leading_zeros` is the clearest 32-bit cost: 10 % of the i686 build's decoding against 0.2 % on
x86_64. Neither the SSE2 baseline nor the Saltwell Atom has `LZCNT`, so `-C target-cpu=atom`
does not remove it. The requirement for scarletbook carries these figures (see the summary
comment of #518).

### Conversion on i686

With `DSD2PCM_SIMD=sse2` (run 17891), almost all of the conversion is in
`dispatch::sse2::run_lanes` and what it inlines, on both builds:

| Function (inlined into `run_lanes`) | `precise` i686 | `precise` x86_64 | `fast` i686 | `fast` x86_64 |
| --- | --- | --- | --- | --- |
| `mac` and `pairs::<Plain, 1, SV>` (the FIR sums) | 0.0256 | 0.0264 | 0.0131 | 0.0103 |
| `run_lanes` itself (loads, stores, spills) | 0.0133 | 0.0040 | 0.0036 | 0.0021 |
| first-stage lookups (`s1_n::<u32, …>` on i686, `s1_pairs_lane` on x86_64) | 0.0068 | 0.0056 | 0.0040 | 0.0034 |
| `wrapping_add` | 0.0022 | 0.0003 | 0.0008 | 0.0002 |

The FIR sums cost about the same on both builds (1.27 times for `fast`, 0.97 for `precise`). The 32-bit penalty sits in `run_lanes`' own code,
3.3 times the x86_64 cost for `precise`, where i686 works on 2 vectors at a time (`SV` = 2)
against 4 on x86_64: the 8 SSE registers of 32-bit x86. That is where #623 should look first.

With dsd2pcm's AVX2 kernels on the i686 build (an i686 binary on a modern CPU, not an Atom), zig's
`memset` takes 18.5 % of a `precise` conversion (0.0122 CPU s per audio s), and the i686 build
converts slower with AVX2 than capped to SSE2 (0.066 against 0.060). It does not affect an Atom.

## Real hardware

Every ratio above comes from an out-of-order core. The AS-302T's CPU is an Atom of the Saltwell
generation (32 nm, 2 cores with Hyper-Threading, in order, SSSE3, no AVX; reported as a D2700 in
#456, listed as a CE5335 elsewhere). A second-hand AS-302T, or a mini-ITX board with an Atom
D2550, D2700 or N2800 of the same generation, would give real numbers; no current listing price
was found. Buying one is the owner's decision. Until then, results from AS-302T users on GitHub
count as the real-hardware measurements: `scripts/stage_32bit.sh` runs anywhere with a Rust
toolchain, and `examples/stage_32bit.rs` built for i686 runs on the NAS itself.

## See also

- [Performance](../performance.md)
- [32-bit x86 install notes](../install/binary.md#32-bit-x86)
- [Starting playback on a slow CPU](../notes/slow-cpu-playback.md)

Part of the [DSD Toolbox](https://github.com/dsd-toolbox/dsd-toolbox).
