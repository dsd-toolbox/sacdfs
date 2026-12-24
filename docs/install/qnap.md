[sacdfs](../../README.md) › [Documentation](../README.md) › [Install](README.md) › QNAP: install sacdfs

# QNAP: install sacdfs

This page moved. The steps for QNAP are in [Install on a NAS by hand](nas-binary.md#qnap). [The installer](README.md#the-installer-one-line) does the same in one line.

The step that writes `autorun.sh` to the boot flash, which the installer calls "step 8" of this page (0.12.2; earlier releases said "step 10"), is under "Start with the NAS" in that section.

## Moving an earlier install out of the shared folder

If you installed sacdfs 0.6.3 or earlier, its files are inside a shared folder. Run [the installer](README.md#the-installer-one-line) again: it moves them to `/share/CACHEDEV1_DATA/.sacdfs` and the tracks to `/share/CACHEDEV1_DATA/sacd`.

## See also

- [Install on a NAS by hand](nas-binary.md)
- [Install guide](README.md)

Part of the [DSD Toolbox](https://github.com/dsd-toolbox/dsd-toolbox).
