[sacdfs](../README.md) › [Documentation](README.md) › Before you delete extracts: sacdfs verify

# Before you delete extracts: `sacdfs verify`

If you extracted DSF or DFF files from your images before (with `sacd_extract`, pysacd or
another tool), sacdfs can replace them: it serves every track from the image on demand.
`sacdfs verify` checks, file by file, whether each extract is safe to delete. It reads the
extracts and the images and writes a report; it never deletes, moves or changes a file.

```text
sacdfs verify [OPTIONS] SOURCE [EXTRACTS]...
```

`SOURCE` is the image file or directory of images, as for mounting. `EXTRACTS` are files or
directories searched recursively for `.dsf`, `.dff`, `.flac` and `.wav` files; without them,
`SOURCE` itself is searched, for extracts kept next to their images. Nothing needs to be
mounted: the files sacdfs would serve are read in-process, through the same code as a mount.

For example:

<!-- docs-run: skip="needs the reader's own SACD images or a running mount, which the docs-run container does not have" -->
```sh
# Extracts next to the images; then list what is safe to delete.
sacdfs verify -o report.tsv ~/music/sacd-images
awk -F'\t' '$1 == "IDENTICAL" && $11 == "" {print $2}' report.tsv

# Extracts in a folder per artist and album under ~/music/dsf/, images likewise under ~/music/sacd-images/.
sacdfs verify -o report.tsv --map ~/music/dsf ~/music/sacd-images ~/music/sacd-images ~/music/dsf
```

The first column of each row of the report is the file's [status](#the-statuses). The `awk`
line lists the `IDENTICAL` files whose `loses` column is empty: their audio and their tags are
both served by sacdfs. To keep the tags and cover art of the others before you delete them,
run [`sacdfs tags import`](tags.md#from-extracts-sacdfs-tags-import) with `--tags DIR` and the
same arguments.

## Options

| Verify option | Meaning |
|---|---|
| `--map FROM TO` | Extracts under `FROM` belong to the images under `TO`, a directory in `SOURCE`; for extracts kept in a tree of their own that mirrors the images' folders. Repeat it for more trees; the longest `FROM` that applies wins. |
| `-o`, `--output FILE` | Write the report to `FILE` instead of standard output. |
| `--pauses MODE` | Compare with the files sacdfs serves with `--pauses MODE`: `dropped` (the default) or `kept`, for extracts that hold each track's pause. |
| `--resume` | With `-o`: keep the rows of an earlier report at `FILE` for files whose size and modification time haven't changed, except ERROR rows, and check only the rest. A row checked with another `--pauses` mode is checked again, as is every row of a report from 0.6.5 or earlier, which doesn't record the mode. In a folder where a DSF or DFF file changed, its NO-MATCH, DIFFERENT and IDENTICAL-CHAIN rows are checked again too, since a gapless chain is checked as a whole. An interrupted run leaves every row it finished in `FILE.partial`, so `--resume` picks up where it stopped. |
| `--threads N` | Files checked at once, and DST decoder threads; `0` (the default) means one per CPU. |
| `--cache-mb N` | Size of the cache of decoded frames, in MiB (default `64`). |
| `-q`, `--quiet` | No progress line on standard error. |
| `-v`, `--verbose` | Log more; `RUST_LOG` overrides it. |

## How a file is matched

An extract belongs to the images in its folder, or in the nearest
folder above it that holds images (after `--map`). Among the tracks sacdfs shows for those
images, the candidates are those with the extract's channel count and samples per channel;
the track whose number the file name starts with is tried first. The audio is compared by the
SHA-256 of the raw DSD: the samples the header counts, interleaved, earliest sample first,
whatever the container (DSF or DFF), bit order, block size, padding or tags. Only candidates
are decoded, so a library is read about once.

## The statuses

| Status | Meaning | Delete? |
|---|---|---|
| `IDENTICAL` | sacdfs serves the same audio (the `image`, `area` and `track` columns say which track). | Safe for the audio; see `loses` for tags. |
| `IDENTICAL-PAUSE` | The extract is a served track plus pauses: the track's audio is inside it with silence before and/or after, up to 60 s in all, or it is a track cut short where sacdfs serves only silence beyond the end. The reason says what surrounds the track and how it was measured. | Safe for the audio: the silence is not served, nothing else is lost. |
| `IDENTICAL-CHAIN` | The extract is one file of a gapless chain (`sacd_extract -z`): with the other files of the chain, it holds the audio of consecutive served tracks, joined, give or take silence at the ends. The reason names the files and the tracks. | Safe for the audio: sacdfs serves all of it, in its tracks. |
| `DIFFERENT` | A track of the same length and channels exists, but its audio differs. | Keep it. |
| `NO-MATCH` | No track of those images has the file's channel count and length, or the file isn't at SACD's 2.8224 MHz, or no image is in its folder, above it, or in its subfolders (two levels down). The reason names the nearest track by length. It also holds a track plus audio that is not silence (a hidden track, applause, the next track's start), or a track cut short with audio missing: the reason gives the length and level of the extra audio. | Keep it. |
| `UNSUPPORTED` | A file that can't be compared, such as a DST-compressed DFF; the reason says why. Decompress it (to a plain DSD DFF or DSF) and check again. | Keep it. |
| `ERROR` | The file is truncated, broken or unreadable, or sacdfs could not read its track. | Keep it until you know why. |
| `NOT-COMPARABLE` | FLAC or WAV. A CD-layer rip isn't in the SACD image at all, and a PCM conversion of the SACD layer made by another converter never matches sacdfs's WAV bit for bit. | Your call: sacdfs's WAV replaces it only if you prefer it. |

## Pauses and silence

Extracts made with the pauses kept (`sacd_extract -b`, `pysacd-extract -b`)
hold the track plus the pause audio before or after it, and older extractors drop the last frame
of a disc or side. verify looks for the served track inside such an extract (or the extract
inside the served track) and measures the audio outside the common part, per region. A region is
**silence** if it is the DSD idle pattern exactly, or the balanced residue of a noise shaper: no
window of 4096 samples with more than two bits of imbalance between ones and zeros, that is,
at or below -60.2 dB (one bit reads -66.2 dB). When everything extra is silence the status is
`IDENTICAL-PAUSE`; otherwise `NO-MATCH` with the length and level of the extra audio (a level
above -60.2 dB): you decide about those. Up to 60 s of difference in length is
considered; sacdfs does not serve pauses, so deleting an `IDENTICAL-PAUSE` extract drops its
silence. The summary counts these files in the reclaimable space.

## Gapless chains

Extracts written as one chain without padding (`sacd_extract -z`, with or
without `-b`) end on a whole DSF block (4096 bytes per channel), all but the last, and carry the
rest of their track into the next file, so no file of the chain but the area's last matches a
track on its own. verify finds them: DSF files in one folder whose names start with consecutive
track numbers, of one channel count, each but the last a whole number of blocks. It joins their
audio and compares it with the served tracks of those numbers, of one area, joined, under the
rules for pauses and silence above. When they match, every file of the chain is
`IDENTICAL-CHAIN`, and its row names its own track; the `sha256` column holds the digest of the
whole chain. Otherwise each file keeps its own status, and the reason says what the chain lacks or
holds besides. A chain of only some of an area's tracks lacks audio when its last track ends on a
whole block: `sacd_extract` holds that block back for a next file that it doesn't write, so it is
in no file, and the files are reported `NO-MATCH` ("they lack audio sacdfs serves").

A chain made with `-z -b` holds every pause, which sacdfs serves only with `--pauses kept`, and
one made with `-z` alone holds none. When a chain matches only in the other mode, the reason says
so; check it again with that `--pauses`.

## What a deletion would lose

The `loses` column lists what the extract's tags hold that
sacdfs's own tag for the track doesn't: `musicbrainz` (MusicBrainz IDs), `art` (embedded
pictures), `replaygain`, and `other=` with the frame names (a changed title shows up as
`TIT2`, a genre as `TCON`; at most 32 names of up to 128 characters, then `+N more`). sacdfs's tags come from the disc's text only, so anything a
tagger added is listed here. The same information written another way doesn't count: an
ID3v2.3 date (`TYER` and `TDAT`, day and month in either order) that sacdfs's `TDRC` holds, a disc number of `1/1` (sacdfs
leaves it out for a single disc), a track number with the total (`3/12`) where sacdfs has `3` and 12 is the area's track count, a `PERFORMER` that is sacdfs's artist, empty frames. The
summary counts the IDENTICAL files that lose each kind.

## The report

The report is tab-separated, one row per file, with a header row: `status`, `path`,
`bytes`, `mtime`, `image`, `area`, `track`, `channels`, `samples`, `sha256` (of the
compared audio), `loses`, `reason` and `pauses` (the `--pauses` mode the file was checked with;
reports from 0.6.5 and earlier lack this column, and are still read). Tabs, newlines and backslashes in fields are
escaped (`\t`, `\n`, `\\`), as are other control characters and bytes of a path that
aren't UTF-8 (`\xNN`). The summary goes to standard error: counts and bytes by status, the
reclaimable bytes (the IDENTICAL files), and the tags they carry. With no `-o`, or a stream,
the `NO-MATCH` and `DIFFERENT` rows come last, after the gapless chains are checked.

**Exit status:** 0 when every DSF and DFF file is IDENTICAL, 2 when any is not, 1 when the
check couldn't run or didn't finish.

### Interrupted runs

A report under its own name is a finished one. A file that can't be checked, for any reason,
gets an ERROR row. While a run is under way its rows go to `FILE.partial`, and `FILE` appears only
when every file has been checked. Once the run has started writing, a report already at `FILE`
moves to `FILE.previous` (the log says so), and is removed when the run finishes. So after a run
that stopped, there is no `FILE`:

- `FILE.partial` holds what it had checked. `--resume` picks up from there.
- `FILE.previous` is the last finished report, from before that run. Rows in it may be out of date:
  look at it, or rename it back, knowing that. `--resume` uses its rows only for files with the
  same size and modification time.

A run that fails before it starts writing (a bad path, for example) leaves `FILE` as it was. A
run without `--resume` starts `FILE.partial` afresh. With no `-o`, or with `-o` naming a descriptor
(`/dev/stdout`, `/dev/stderr`, `/dev/fd/N`, even if it is redirected to a regular file) or a named
pipe, the rows are written as they are made, after whatever is there, and only the exit status
says whether the run finished; `--resume` has nothing to read there. A symbolic link to a pipe or
a device counts as a file: it is replaced by the report.

## Notes

- A directory named `verify` given as `SOURCE` to mount needs a path (`./verify`):
  `sacdfs verify ...` is always this command.
- Only `.dsf`, `.dff`, `.flac` and `.wav` files are looked at. Folder art, playlists and other
  files are not audio: they are counted in the summary ("not audio, not checked"), never
  listed in the report, and never touched. sacdfs passes its sidecar files through itself
  ([Sidecar files](user-guide.md#sidecar-files-art-scans-playlists)), so those next to the images stay
  where they are.
- A sacdfs mount can't be given as `EXTRACTS` (its files are what verify compares with), and
  mounts inside `EXTRACTS` are skipped.
- A file sacdfs's tree leaves out (a track it can't play, a damaged image) has no candidate:
  NO-MATCH or ERROR, never IDENTICAL.

## See also

- [User guide](user-guide.md)
- [Tags and MusicBrainz lookup](tags.md): `sacdfs tags import` copies tags from extracts
- [Options](options.md)

Part of the [DSD Toolbox](https://github.com/dsd-toolbox/dsd-toolbox).
