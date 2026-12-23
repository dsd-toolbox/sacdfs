[sacdfs](../../README.md) › [Documentation](../README.md) › [Notes](README.md) › Verifying speculative readings

# Verifying speculative readings

Status: measurement tooling is in; the numbers are not yet recorded. No recommendation is made until they are.

## The question

A cold seek starts with a provisional reading, which is not checked against a pass from the area's first sector (see [Design](../design.md)). Should sacdfs verify those readings in the background, on local images, and drop the frames of a refuted one?

## What exists

- `Disc::settle_speculation` runs the library's verifying pass over each area on a clone of the library disc and counts the verdicts on the readings that finished cursors registered. `Disc::verdicts` adds them up (confirmed, refuted, unverified). The mount never calls it.
- `Disc::readings` already counts provisional and exact starts.
- Tests in `tests/library_index.rs`: `settle_speculation_counts_the_verdicts` (corpus, every case, exhaustive tuning) and `settle_speculation_on_real_discs` (prints one line per image: readings, verdicts, seconds of the pass).

## Commands

<!-- docs-run: skip="builds and tests from a source checkout" -->
```sh
cargo test --locked --test library_index settle_speculation -- --nocapture
SACDFS_REAL_IMAGES=/path/to/images cargo test --release --locked --test library_index settle_speculation_on_real_discs -- --nocapture
```

## Results

Not recorded yet: the first measuring run did not finish in the time allowed. The expected cost is already known in kind: the pass reads the whole audio of each area once, so on a local image it costs one sequential read of the image, and on a network share the same read over the network.

## Recommendation

Open. Decide from the refuted count on the corpus and on real discs: if it is zero on real discs, do not verify; if it is not, verify only when idle on local images and file the follow-up (`notify_inval_inode` of the refuted range).

## See also

- [Design](../design.md)
- [Planned work](../planned.md)

Part of the [DSD Toolbox](https://github.com/dsd-toolbox/dsd-toolbox).
