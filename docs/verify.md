[sacdfs](../README.md) › [Documentation](README.md) › Before you delete extracts: sacdfs verify

# Before you delete extracts: `sacdfs verify`

You may have DSF or DFF files that you extracted from your images earlier. sacdfs serves the
same tracks from the images, so you can delete those files and keep only the images.
`sacdfs verify` tells you, file by file, which ones are safe to delete. It reads the files and
the images and writes a report. It never deletes, moves or changes anything.

```text
sacdfs verify [OPTIONS] SOURCE [EXTRACTS]...
```

`SOURCE` is the image or the folder of images, as for mounting. `EXTRACTS` are the files to
check, or folders that are searched for `.dsf`, `.dff`, `.flac` and `.wav` files. Without
`EXTRACTS`, `SOURCE` itself is searched. Nothing needs to be mounted.

**Extracts next to the images:**

<!-- docs-run: skip="needs the reader's own SACD images or a running mount, which the docs-run container does not have" -->
```sh
sacdfs verify -o report.tsv ~/music/sacd-images
```

**Extracts in a folder tree of their own**, with the same folders below it as the images
have. `--map` says which tree belongs to which:

<!-- docs-run: skip="needs the reader's own SACD images or a running mount, which the docs-run container does not have" -->
```sh
sacdfs verify -o report.tsv --map ~/music/dsf ~/music/sacd-images ~/music/sacd-images ~/music/dsf
```

*You should see* a summary like this one, and the report in `report.tsv`:

```text
sacdfs verify: 3 files, 2 of them DSF or DFF
  IDENTICAL             1    24.3 KiB
  IDENTICAL-PAUSE       0         0 B
  IDENTICAL-CHAIN       0         0 B
  DIFFERENT             1    24.3 KiB
  NO-MATCH              0         0 B
  UNSUPPORTED           0         0 B
  ERROR                 0         0 B
  NOT-COMPARABLE        1   284.3 KiB
Reclaimable: 24.3 KiB in 1 IDENTICAL files (sacdfs serves the same audio).
Nothing was deleted. Keep every file that is not IDENTICAL; see the report for each.
```

To list the files whose audio and tags sacdfs both serves:

<!-- docs-run: skip="needs the reader's own SACD images or a running mount, which the docs-run container does not have" -->
```sh
awk -F'\t' '$1 == "IDENTICAL" && $11 == "" {print $2}' report.tsv
```

A file that is `IDENTICAL` but has something in the `loses` column carries tags or cover art
that sacdfs does not have. Copy those first with
[`sacdfs tags import`](tags.md#from-extracts-sacdfs-tags-import), which takes the same
arguments.

## The statuses

| Status | Meaning | Delete? |
|---|---|---|
| `IDENTICAL` | sacdfs serves the same audio. The `image`, `area` and `track` columns say which track. | Yes, for the audio. Look at `loses` for the tags. |
| `IDENTICAL-PAUSE` | The file is a served track plus silence before or after it (up to 60 s in all), as extractors write that keep the pauses. | Yes. Only the silence goes. |
| `IDENTICAL-CHAIN` | The file is one of a gapless chain (`sacd_extract -z`). Together, the files of the chain hold the audio of the tracks sacdfs serves. | Yes. |
| `DIFFERENT` | A track of the same length and channels exists, but the audio differs. | No. |
| `NO-MATCH` | No track fits: another length or channel count, another sample rate than 2.8224 MHz, extra audio that is not silence, or no image found for the file. The `reason` column says which, and names the nearest track. | No. |
| `UNSUPPORTED` | The file cannot be compared, for example a DFF with DST compression. Decompress it and check again. | No. |
| `ERROR` | The file is cut short, broken or unreadable, or sacdfs could not read its track. | No, until you know why. |
| `NOT-COMPARABLE` | A FLAC or WAV file. PCM made by another converter never matches sacdfs's WAV files bit for bit, and a rip of the CD layer is not in the image at all. | Your decision. |

**Exit status:** 0 when every DSF and DFF file is IDENTICAL, 2 when any is not, 1 when the
check could not run or did not finish.

## How a file is matched

- An extract belongs to the images in its own folder, or in the nearest folder above it that
  holds images, or up to two levels below it. `--map` sends a separate tree of extracts to
  the tree of images first. Without a fitting image the file is `NO-MATCH`, and the reason
  names `--map`.
- Among the tracks of those images, verify takes those with the same channel count and the
  same number of samples, and compares the audio by its SHA-256.
- Only the audio counts. The container (DSF or DFF), the bit order, the block size, padding
  and tags make no difference.

## Pauses

Some extractors keep the pause before or after each track (`sacd_extract -b`). verify finds
the served track inside such a file and looks at what is left over. If all of it is digital
silence, the file is `IDENTICAL-PAUSE`. If not (a hidden track, applause), it is `NO-MATCH`,
and the reason gives the length and level of the extra audio.

If you mount with `--pauses kept`, check with `sacdfs verify --pauses kept`: such files are
then `IDENTICAL`.

## What a deletion would lose

The `loses` column lists what the extract's tags hold and sacdfs's tag for the track does not:
`musicbrainz` (MusicBrainz IDs), `art` (embedded pictures), `replaygain`, and `other=` with
the names of other frames. A title you corrected shows as `TIT2`, a genre you added as `TCON`.
The same information written another way does not count.

## The report

A tab-separated file with a header row and one row per file. The columns: `status`, `path`,
`bytes`, `mtime`, `image`, `area`, `track`, `channels`, `samples`, `sha256` (of the compared
audio), `loses`, `reason`, `pauses`. Tabs and newlines inside a field are written as `\t` and
`\n`. The summary goes to standard error.

## Options

| Verify option | Meaning |
|---|---|
| `--map FROM TO` | Extracts under `FROM` belong to the images under `TO`, a folder in `SOURCE`. Repeat it for more trees. |
| `-o`, `--output FILE` | Write the report to `FILE`. Without it, the report goes to standard output. |
| `--resume` | With `-o`: keep the rows of an earlier report for files whose size and time did not change, and check only the rest. |
| `--pauses MODE` | `dropped` (the default) or `kept`: compare with the files a mount with the same `--pauses` serves. |
| `--threads N` | Files checked at once. `0` (the default) is one per CPU. |
| `--cache-mb N` | Cache of decoded audio in MiB (default `64`). |
| `-q`, `--quiet` | No progress line. |
| `-v`, `--verbose` | Log more. |

A long run can be interrupted. Its finished rows are in `FILE.partial`, and the same command
with `--resume` carries on from there. `FILE` itself appears only when every file was checked.

## Notes

- A folder named `verify` as `SOURCE` of a mount must be written `./verify`, because
  `sacdfs verify` is always this command.
- Pictures, playlists and other files are not audio. verify counts them in the summary and
  does not list or touch them.
- A sacdfs mount cannot be given as `EXTRACTS`.

## See also

- [Tags](tags.md): keep the tags of extracts before you delete them
- [User guide](user-guide.md)
- [Options](options.md)

Part of the [DSD Toolbox](https://github.com/dsd-toolbox/dsd-toolbox).
