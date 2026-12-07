[sacdfs](../../README.md) › [Documentation](../README.md) › [Notes](README.md) › Soak memory steps

# Soak memory steps

Record of the investigation behind the soak's use of `VmSwap` (sacdfs 0.4.1-rc.2 to 0.6.0), kept for maintainers. The rule it explains is in [Development](../development.md#the-soak).

**What the steps are.** In four
2.5-hour soaks run side by side on one busy host (three of the same build and one 0.4.1-rc.2),
the resident size fell in two steps of about 4.5 and 9 MiB at the same two samples in all four,
and then crept back up. The malloc heap's size and its free bytes (glibc `malloc_info`) did not
change at those samples, and it is one arena (the limit from #73), so nothing was freed or trimmed.
The kernel had paged out the pages of a quiet process and paged them in again as they were used.
Checked directly: `madvise(MADV_PAGEOUT)` on the heap of a running soak took 31.8 MiB off `VmRSS`
and put 31.8 MiB in `VmSwap`, and most of it was back within a minute under the soak's reads.
So the steps are the host's reclaim, not sacdfs's allocations, and they show up on a loaded host
that has swap (a zram device counts). Since 0.6.0 the soak records `VmSwap` and judges
resident plus swapped memory, which reclaim leaves where it was; a leak that gets swapped out
still counts. Runs recorded before then have no swap column, so their steps are explained by this
only where the same samples moved on parallel runs.

## See also

- [Development: the soak](../development.md#the-soak)
- [Design](../design.md)

Part of the [DSD Toolbox](https://github.com/dsd-toolbox/dsd-toolbox).
