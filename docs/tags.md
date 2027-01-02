[sacdfs](../README.md) › [Documentation](README.md) › Tags

# Tags

Every file sacdfs shows has a tag made from the text on the disc
([user guide](user-guide.md#tags)). This page is about changing or adding tags. The mount is
read-only, so a tag editor cannot write to the files: you put your tags into small files
beside sacdfs, and sacdfs serves them inside the DSF and WAV files.

There are four ways:

- write a tags file by hand: [Your own tags](#your-own-tags---tags);
- let a sidecar file next to the image correct the tags:
  [Tag corrections from a sidecar file](#tag-corrections-from-a-sidecar-file);
- copy the tags of files you extracted earlier:
  [`sacdfs tags import`](#from-extracts-sacdfs-tags-import);
- look a disc up on MusicBrainz: [`sacdfs tags fetch`](#looking-tags-up-sacdfs-tags-fetch).

## Your own tags (`--tags`)

A **tags directory** holds one small TOML file per disc. A mount with `--tags DIR` serves
them (`SACDFS_TAGS` in the container).

Each file is named by the **disc key**, `DIR/<key>.toml`. The key is made from the disc's
table of contents, not from its path. So the tags stay with the disc when you rename or move
the image. This prints the key, the file's path and whether the file exists:

<!-- docs-run: skip="needs the reader's own SACD images or a running mount, which the docs-run container does not have" -->
```sh
sacdfs tags key --tags ~/music/sacd-tags ~/music/sacd-images/disc.iso
```

*You should see* one line with the key (32 hexadecimal digits), the path
`~/music/sacd-tags/<key>.toml`, `none` or `exists`, and the image.

A tags file looks like this:

```toml
[album]                         # every file of the disc
genre = "Jazz"
art = "cover.jpg"               # a JPEG or PNG in the tags directory
"TXXX:MusicBrainz Album Id" = "4c6c..."

[track.3]                       # track 3, in both areas
title = "Corrected Title"

[multichannel.album]            # one area only: [stereo.*] or [multichannel.*]
album = "Album Name (5.1)"

[stereo.track.3]
"TXXX:replaygain_track_gain" = "-6.20 dB"
```

- **Keys:** `title`, `artist`, `album`, `album_artist`, `composer`, `genre`, `date`, `track`,
  `disc`, `publisher`, `copyright`, `isrc`. Any ID3 frame works too, by its name: a text
  frame (`TBPM`), `TXXX:description`, `COMM:description`, `UFID:owner`.
- **An empty value removes the field.** A field the file does not name stays as the disc has
  it.
- **Order:** `[album]`, then `[<area>.album]`, then `[track.N]`, then `[<area>.track.N]`. The
  later one wins. Write the track number without a leading zero: `[track.3]`, not
  `[track.03]`.
- **Cover art** is embedded when `art` names a JPEG or PNG file in the tags directory, up to
  960 KiB.
- **File names do not change.** A track you give a new title keeps its file name; the title
  is in the tag.
- **Mistakes:** a file with an unknown key or section is ignored, and the log has a warning.
- **Edits show within a few seconds**, without a remount. The files get a new size and time,
  and so do the folders above them, so a player finds the change on its next scan. A file
  that a player has open at that moment gives a read error; opening it again reads the new
  one. If `SOURCE` is a single image, remount after an edit.
- To mount a folder that is itself named `tags`, write `./tags`: `sacdfs tags` is always the
  tags command.

## Tag corrections from a sidecar file

sacdfs reads the metadata file that the SACD plugin of foobar2000 writes: `Album.xml` next to
`Album.iso`. Nothing needs to be switched on. sacdfs only reads the file; you edit it outside
the mount, with such a player or by hand.

The order is: the text on the disc, then the sidecar file, then your tags file (`--tags`),
which wins over both. A field the sidecar sets replaces the disc's field. An empty value
removes it. A field it does not name stays.

```xml
<?xml version="1.0" encoding="utf-8"?>
<root>
  <store id="C7D3E02E9653F4967F2FD1186B7B1902" type="SACD" version="1.2">
    <track id="0"><meta name="genre" value="Classical"/></track>
    <track id="1">
      <meta name="title" value="Corrected title"/>
      <replaygain name="replaygain_track_gain" value="-6.20 dB"/>
    </track>
    <albumart id="3"><![CDATA[BASE64 PICTURE]]></albumart>
  </store>
</root>
```

- **Which disc:** `store id` is the MD5 of the disc's Master TOC, as foobar2000 computes it.
  A store for another disc is ignored.
- **Which track:** `track id` counts from 1 through the stereo area and then the
  multichannel area. `0` is the whole disc.
- **Fields:** `title`, `artist`, `album`, `album artist`, `composer`, `genre`, `date`,
  `tracknumber`, `discnumber`, `comment`, `publisher`, `copyright`, `isrc` and the
  `musicbrainz_*` names. These have a standard place in the tag too:

  | Name in the file | ID3 frame |
  |---|---|
  | `originaldate` or `original release date`, else `originalyear` | `TDOR` |
  | `bpm` | `TBPM` |
  | `initialkey` | `TKEY` |
  | `acoustid_id` | `TXXX:Acoustid Id` |
  | `acoustid_fingerprint` | `TXXX:Acoustid Fingerprint` |

  Of several original dates the fullest counts, so a year never replaces a date of that year.
  Write dates as `1959-08-17`, `1959-08` or `1959`. Other names and `replaygain` elements
  become user-defined frames (`TXXX`) under their own name.
- **Limits:** 64 fields and 32 KiB of text for a track, 16 KiB for one value. An AcoustID
  fingerprint of a few KiB fits.
- **Picture:** the front cover (`albumart id="3"`, JPEG or PNG) is embedded.
- **Edits** are served at once. One exception: the first sidecar file you add to a library
  that had none can take up to a day to show on files that were already looked at. Restart
  sacdfs to see it at once.
- **A file sacdfs cannot use** (over 4 MiB, not well-formed, for another disc) is ignored as
  a whole, with one warning in the log. The disc's own text is then served.

## From extracts: `sacdfs tags import`

If you have DSF files that you extracted and tagged earlier, copy their tags into the tags
directory before you delete them:

<!-- docs-run: skip="needs the reader's own SACD images or a running mount, which the docs-run container does not have" -->
```sh
sacdfs tags import --tags ~/music/sacd-tags --map ~/music/dsf ~/music/sacd-images \
    ~/music/sacd-images ~/music/dsf
```

It takes the arguments of [`sacdfs verify`](verify.md) and runs the same check. From the
files that verify finds `IDENTICAL` or `IDENTICAL-PAUSE`, it reads the tags that sacdfs's own
tag lacks, and the front cover, and writes them to the disc's tags file.

*You should see* a last line such as
`tags import: 12 matched extracts read; 1 tags files written (1 new), 9 keys added, 1 pictures`.

- A tags file that exists keeps its values. Only missing keys are added, so you can run the
  command again later.
- It writes only into the tags directory. The extracts and the images are only read. The
  verify report is in `.last-import.tsv` there.
- A picture over 960 KiB, or a value over 16 KiB, is left out and listed as `not kept:`. Keep
  those extracts.
- **Exit status:** 0 when every extract matched and its tags were read, 2 when something was
  left out, 1 when the import could not run.

## Looking tags up: `sacdfs tags fetch`

For a disc with little or no text, `sacdfs tags fetch` looks the disc up on
[MusicBrainz](https://musicbrainz.org) and writes what it finds to the disc's tags file.
Look first, with `--dry-run`, then write:

<!-- docs-run: skip="needs the reader's own SACD images or a running mount, which the docs-run container does not have" -->
```sh
sacdfs tags fetch --tags ~/music/sacd-tags --dry-run ~/music/sacd-images/disc.iso
sacdfs tags fetch --tags ~/music/sacd-tags ~/music/sacd-images/disc.iso
```

*You should see* one line per area with the match, or `nothing written:` and the reason, and
a summary line starting `tags fetch:`.

This command and `--musicbrainz` (below) are the only parts of sacdfs that use the network.
Nothing is sent unless you run the command or turn the option on.

The lookup tries these steps in order and stops at the first that gives an answer:

| Step | Needs | Sent to MusicBrainz |
|---|---|---|
| Barcode or catalogue number (always) | a number in the disc's text | the numbers |
| `--lookup-name` | an album and an artist, from the disc's text or the image's path | those names |
| `--lookup-durations` | 4 tracks or more | the start times of the tracks |

- **A match** is a release with the same number of tracks, whose track lengths fit, and whose
  ISRCs do not contradict the disc's.
- **It refuses rather than guesses.** If no release fits, or several fit and differ in any
  name, it writes nothing and prints the release IDs, so that you can look at them on
  musicbrainz.org. Then write the tags file by hand.
- **It writes** `album`, `album_artist`, `title`, `artist` and the MusicBrainz IDs. A match
  by number also gives `date` and the release ID.
- **It keeps** the disc's own text and every value already in the tags file. Comments in the
  tags file are lost, because the file is written anew.
- **File names do not change.**
- **Rate:** at most 1 request per second. Run one `tags fetch` at a time.
- **MusicBrainz sees** your IP address and a User-Agent that names sacdfs. Nothing about you.
- **Exit status:** 0 when every image matched or was looked up before, 2 when any was refused
  or failed.

### By audio fingerprint: `--acoustid`

The last resort, for a disc that no other step identifies. `sacdfs tags fetch --acoustid`
makes a fingerprint of the first two minutes of each stereo track and asks
[AcoustID](https://acoustid.org) which recordings they are.

<!-- docs-run: skip="uses a personal account, key or password, so it cannot run unattended" -->
```sh
export ACOUSTID_API_KEY=your-application-key
sacdfs tags fetch --tags ~/music/sacd-tags --acoustid --dry-run ~/music/sacd-images/disc.iso
```

- **You need** the program `fpcalc` from Chromaprint (Fedora: `dnf install
  chromaprint-tools`; Debian and Ubuntu: `apt install libchromaprint-tools`), and an AcoustID
  **application** key of your own. Sign in at acoustid.org and register an application. The
  key goes in `ACOUSTID_API_KEY` or in a file named by `--acoustid-key-file`. A user key is
  refused. sacdfs ships no key.
- **Sent to AcoustID:** your key, and for each track its fingerprint and its length. No
  names, no paths. The audio cannot be rebuilt from a fingerprint.
- **Limits:** one disc at a time at the lowest priority, and at most `--acoustid-budget`
  discs a day (default 20). The rest wait for the next run, so a daily scheduled run works
  well. The count is kept in `.acoustid-state` in the tags directory.
- A disc without a match is not fingerprinted again for 30 days.
- The container image has no `fpcalc`, so this step does not run in the container.

This step was tested with synthetic discs, recorded answers and the real `fpcalc` on
synthetic audio. On 2026-12-24 version 0.12.0 also ran against the real AcoustID and
MusicBrainz services, with an application key and real discs: one disc without a usable
barcode was identified by sound alone (all 12 tracks known, durations within 0.3 s; no date
or release id written, and hand edits kept); two other discs (26 known tracks) were refused
because no release had matching durations. That small sample shows the lookup works, not how
often it finds a disc.

### In the background: `--musicbrainz`

A mount with `--musicbrainz` does the same lookup by itself, for the discs that lack a track
title, an album or an artist:

<!-- docs-run: skip="needs the reader's own SACD images or a running mount, which the docs-run container does not have" -->
```sh
sacdfs --tags ~/music/sacd-tags --musicbrainz ~/music/sacd-images ~/music/sacd
```

- `--musicbrainz=name,durations` adds the two extra steps of `tags fetch`.
  `--musicbrainz=acoustid` adds the fingerprint step, with the same key, `fpcalc` and daily
  budget.
- The lookup starts 30 seconds after the mount, takes one disc after another, and runs again
  once an hour for new discs. No read or listing waits for it.
- A match is written to the disc's tags file and shows like any edit of that file.
- A disc without a match is asked about again after 30 days.
- The tags directory must be writable, or the mount refuses to start.
- Do not run `tags fetch` on the same discs at the same time: together they would pass the
  rate of 1 request per second.

## See also

- [User guide](user-guide.md#tags): the tags every disc gets without any of this
- [Before you delete extracts](verify.md)
- [Options](options.md)

Part of the [DSD Toolbox](https://github.com/dsd-toolbox/dsd-toolbox).
