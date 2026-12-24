[sacdfs](../../README.md) › [Documentation](../README.md) › [Notes](README.md) › Verifying speculative readings

# Verifying speculative readings

Status: measured on the corpus; recommendation: do not verify. Real-disc numbers are still missing (see Results).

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

Corpus (first command above, release build, 0.08 s for the whole test): 525 provisional readings were made, and the verifying pass gave a verdict on all 525. The test asserts that none is refuted on any corpus case, and it passes: sacdfs serves an exact reading whenever it is in doubt, so the readings it keeps provisional are the ones the pass confirms.

Real discs (second command): not measured. No real disc images were available for this run, so the test printed only "needs real disc images". Run it on a machine that has them to fill this in.

Cost of the pass, from what it does: it reads the whole audio of each area once, so on a local image it costs one sequential read of the image plus the frame scan's CPU, and on a network share the same read over the network. The corpus images are too small to give a useful time.

## Recommendation

Do not verify in the background. The refuted count is zero on the corpus, so there is nothing to drop, and the pass would cost a full read of the image for no change in what is served. No follow-up issue is filed.

Revisit if the real-disc run (second command) ever shows a refuted reading: then verify only when idle on local images, and drop the frames of the refuted range with `notify_inval_inode`.

## See also

- [Design](../design.md)
- [Planned work](../planned.md)

Part of the [DSD Toolbox](https://github.com/dsd-toolbox/dsd-toolbox).
