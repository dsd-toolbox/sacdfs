[sacdfs](../README.md) › [Documentation](README.md) › What the mount shows

# What the mount shows

The folders and files sacdfs shows, and what is in them. The [user guide](user-guide.md)
has the details.

## Layout

```text
MOUNTPOINT/
  <directory of the image, relative to SOURCE>/<image file name without .iso>/
    Stereo/
      01 - <title>.dsf
      01 - <title>.wav
      02 - <title>.dsf
      02 - <title>.wav
    Multichannel/
      01 - <title>.dsf
      01 - <title>.wav
```

- Each track is there twice, as a DSF and a WAV file of the same name; `--format` shows one
  kind only. `Stereo` and `Multichannel` appear only for the areas a disc has.
- File names come from the track titles (`NN - Track NN.dsf` for a track without one); repeated
  names get ` (2)`, ` (3)`. `/` and control characters become `_`, and invisible format
  characters (bidi controls such as U+202E, zero-width characters, the soft hyphen) are left out,
  so a title can't make a name read differently from what it is. Tags keep the disc's text,
  and folder names are SOURCE's own, as they are.
- Files that are not SACD images (a DVD-Video or Blu-ray `.iso`, say), folders with no SACD image
  below them (their sidecars too), and tracks the disc cannot play are left out. A box set that
  mixes an SACD with DVD discs shows only the SACD.
- **Sidecar files** next to the images, `folder.jpg`, `cover.png`, an `Artwork/` or `Scans/`
  folder, `.m3u`/`.m3u8` playlists, are shown where they are in `SOURCE`, read-only and byte
  for byte, with their own size and times: players and file managers find the folder art,
  and you can delete extracted copies without losing it. The images among them (folder art)
  also show inside `Stereo/` and `Multichannel/`, as the same file, for servers that look
  only beside the audio. `--sidecars` sets which
  ([user guide](user-guide.md#sidecar-files-art-scans-playlists)). Hidden files are never
  passed, nor a link that points outside `SOURCE`.
- **The whole library** (`--sidecars all`): the mount shows every folder of `SOURCE`, also those
  with no image, and every file that is not an image, read-only and byte for byte, beside the
  images' audio. Off by default
  ([user guide](user-guide.md#the-whole-library---sidecars-all)).

With `--flatten`, a folder whose only content is one image, directly or through a chain of
folders that each hold nothing else, holds that image's `Stereo` and `Multichannel` folders
itself. Folders directly in `SOURCE` (usually artists) are always kept. For example

```text
SOURCE/Artist/2001 - Album [SACD]/Artist - Album (rip)/Album/disc.iso
```

shows as `MOUNTPOINT/Artist/2001 - Album [SACD]/Stereo/01 - Title.dsf` instead of
`MOUNTPOINT/Artist/2001 - Album [SACD]/Artist - Album (rip)/Album/disc/Stereo/01 - Title.dsf`.
It is decided from the file names alone, so it does not slow down mounting. The sidecar files
of the collapsed folders all show in the one that is kept, next to `Stereo`.

## The upsampled view (`--upsample`)

With `--upsample dsd128`, `dsd256` or `dsd512` (or several), each image's first stereo area also
appears as `Stereo [DSD128]`, `Stereo [DSD256]` and/or `Stereo [DSD512]`, next to `Stereo` and `Multichannel`:

- `Stereo`: `01 - Title.dsf`, `01 - Title.wav`, and so on;
- `Stereo [DSD128]`, `Stereo [DSD256]` and `Stereo [DSD512]`: `01 - Title.dsf`, and so on;
- `Multichannel`: as before.

It is there on Linux x86-64 and aarch64, on macOS and on Windows x86-64 ([user guide](user-guide.md#listening-in-dsd128-dsd256-and-dsd512---upsample)).

The files have the same names, in the same order, as the DSF files of `Stereo`, and the same tag
(the tag never says DSD128, DSD256 or DSD512; a player reads the rate from the file's header). Only DSF, and
only for the stereo area: no WAV files and no multichannel folders in this version. A file's size is
exact before anything is converted, so listing and `stat` convert nothing: a DSD128 file is twice the
size of its DSD64 DSF (plus rounding up to whole blocks of the DSF format), a DSD256 file four times, a DSD512 file eight times.
Without `--upsample` none of this exists: no folder, no file, nothing is changed ([user guide](user-guide.md#listening-in-dsd128-dsd256-and-dsd512---upsample)).

## Formats and quality

- **DSF files:** DSD64 (2.8224 MHz, 1 bit). Each track's audio is byte-identical to what the
  reference extractors (pysacd's `pysacd-extract`, scarletbook's `bench decode`) write, with an
  ID3v2.4 tag from the disc's text.
- **WAV files:** the same tracks as 24-bit PCM at 176.4 kHz (or 88.2 or 352.8 kHz), band-limited
  to 40 kHz by default (30 kHz, or about 80 kHz with `--pcm-cutoff wide`) and gapless from one
  track to the next. The tag is in an `id3 ` chunk and a `LIST`/`INFO` chunk; channel masks follow
  the disc's speaker layout (stereo, 5.0, 5.1); files over 4 GiB are RF64.
- **Conversion:** the `dsd2pcm` crate, with its `precise` filter by default or
  `--pcm-filter fast`, the filter of 0.8.x and earlier. The `fast` pass band is flat to
  ±0.004 dB and its stopband at least 109 dB down. The `precise` figures are in
  [the 0.9.0 quality page](quality/0.9.0.md), and DSD silence comes out as digital silence
  ([PCM quality](pcm-quality.md)).
- **Sizes** are exact: listing, `stat` and reading a WAV file's header or tags never decode
  anything. More, and how taggers and scanners are served: [user guide](user-guide.md#formats).

## See also

- [User guide](user-guide.md)
- [Options](options.md)
- [Limits](limits.md)

Part of the [DSD Toolbox](https://github.com/dsd-toolbox/dsd-toolbox).
