[sacdfs](../../README.md) › [Documentation](../README.md) › Tag corrections from a sidecar file

# Tag corrections from a sidecar file

Research for issue #895: sacdfs stays read-only, and corrections to the tags it serves come
from a metadata file next to the image. This page lists the sidecar formats that SACD tools
already use, recommends one, and drafts the schema and the plan. The read side is built (#899): see [Tags](../tags.md#tag-corrections-from-a-sidecar-file).

Written 20 Dec 2026.

## What exists

| Tool | File | Holds | Who reads it |
|---|---|---|---|
| foobar2000 `foo_input_sacd` (Super Audio CD Decoder, LGPL-2.1-or-later) | `<image name without extension>.xml` next to the image (option "Store tags with ISO"), or `sacd_metabase/<MD5>.xml` in the player's own folder | Tags per track, ReplayGain, cover pictures. The "metabase" schema, version 1.2 | foobar2000; JRiver Media Center reads it when it has no JRiver sidecar of its own; the fooyin plugin `fooyin-sacdiso` reads and writes it |
| sacd-vfs (dsd-nexus, LGPL-2.1) | `<image file name>.xml` (`Album.iso.xml`), created on the first tag write through its mount | One base64 ID3v2 tag per track and area (root element `SacdId3Overlay`, `version="1.0"`) | sacd-vfs only. Its design note says a foreign XML file of that name is overwritten without a backup |
| JRiver Media Center | `<file name>_<ext>_JRSidecar.xml` (`Album_iso_JRSidecar.xml`), when "Save in sidecars if internal tagging is not supported" is on | JRiver's own library fields | JRiver only. Audirvana users report that nothing else reads it. Its schema was not found documented, and nothing here was checked against a real file |
| `sacd_extract` (some forks) | an XML file from the cue sheet option | Disc information, an export | Nothing reads it back as tags |

| `mpd-sacd` (LGPL-2.1) | the same `<image name without extension>.xml` as foobar2000 (v1.1 and v1.2) | As foobar2000 | Reads it; when a `track` node is present it replaces all the disc's tags of that track, not field by field |
| `m-TAGS` (`foo_tags`, foobar2000 component) | `<image name without extension>.tags` or `!.tags`, JSON | Free-form tags | foobar2000 with that component only |
| Kodi `album.nfo` (XML) | `album.nfo` in the album folder | Album fields and a track list: title, artist, genre, year, review, MusicBrainz album id, thumbnail links | Kodi, Jellyfin, Emby, as a scraper input for a folder of files |
| XMP sidecars | `<file>.xmp` | Photo metadata | Photo tools; not used for audio |
| Kodi `vfs.sacd` / `audiodecoder.sacd`, Audirvana | none | | No sidecar for SACD images |

Tools that keep tags inside the image instead (the SACD image patcher announced on
Hydrogenaudio) are the guarded text rewrite of the issue, not a sidecar, and are out of scope.

### The foobar2000 schema in detail

Source: the `fooyin-sacdiso` plugin (GPL-3.0), which says it is a clean-room implementation of
`foo_input_sacd`'s schema, and its tests, which carry real-looking files. The points marked *(checked)* were
checked on 20 Dec 2026 against the original plugin's published source (the `sacd_metabase`
files, version 1.1 of the schema; the 1.2 additions come from fooyin's plugin only).

```xml
<?xml version="1.0" encoding="utf-8"?>
<!--SACD metabase file-->
<root>
  <store id="C7D3E02E9653F4967F2FD1186B7B1902" type="SACD" version="1.2">
    <track id="1">
      <meta name="title" value="Track One; Part A"/>
      <meta name="artist" value="Artist A; Artist B"/>
      <meta name="album artist" value="Ensemble X"/>
      <meta name="tracknumber" value="1"/>
      <meta name="discnumber" value="1"/>
      <meta name="genre" value="Classical; Chamber"/>
      <meta name="comment" value="Line 1&#13;&#10;Line 2"/>
      <meta name="CUSTOM_NOTE" value="anything"/>
      <replaygain name="replaygain_track_gain" value="-6.20 dB"/>
    </track>
    <albumart id="3"><![CDATA[BASE64 PICTURE]]></albumart>
  </store>
</root>
```

- **`store id`** is the uppercase MD5 of the raw Master TOC, sectors 510 to 519 (20,480
  bytes), the same for 2048-byte and 2064-byte sector images. It names the disc, as sacdfs's
  own disc key does; a store whose id does not match the image is foreign and must be ignored.
- **`track id`** counts from 1 across the areas in disc order: the stereo area's tracks, then
  the multichannel area's. The original source has no `id="0"` and no disc-level node: only `track` nodes *(checked)*; the
  stereo tracks come first, as the plugin numbers its subsongs. foobar2000 can
  "link" the two areas when both have the same track count, copying edits to the same track
  of the other area; the file then holds both.
- **Fields** are free-form `name`/`value` pairs: the names above, any other name, plus
  `replaygain_*` entries. Several values are joined with `;`. Newlines are `&#13;&#10;`.
  So genre, album artist, track and disc numbers, MusicBrainz IDs (as custom names) and
  ReplayGain fit; the format has no per-area levels except through the track ids.
- **Cover art** is `albumart` elements with a numeric id for the picture type (3 front, 4
  back, 8 artist, 0 other; the fooyin tests also use 2 and 6, whose meaning was not found),
  base64 in CDATA. The original source has no `albumart` at all (schema 1.1); cover art is a
  1.2 addition read from fooyin's plugin *(checked)*.
- `mpd-sacd` replaces all of a track's disc tags when a `track` node exists. sacdfs's
  per-field override (below) is a deliberate difference: a file written for those players
  that holds only a few fields would keep the rest of the disc text here, and a file that
  lists every field behaves the same in both.
- An empty `value` in foobar2000: its writer deletes all of a track's `meta` nodes and writes
  back the fields the player holds, so a field it does not hold is simply absent; it has no
  "remove" entry *(checked)*. "An empty value removes the field" is sacdfs's own rule, and
  only matters for files written by hand or by dsdbox.

### Why `album.nfo` and XMP are not candidates

Media servers that read through sacdfs see the ID3 tags in the DSF files it serves; that is
the interoperable output. A sidecar format therefore matters only to the tools that write it
(dsdbox, editors, scripts) and to tools that read the image without sacdfs. On that basis:

- `album.nfo` is one file per folder, not per image: a folder with two images, or an image
  with both areas, has no place to say which disc a track belongs to. It has no per-track
  ReplayGain or free-form frame names and no key tying it to the disc. Its readers (Kodi,
  Jellyfin, Emby) get their tags from sacdfs's DSF files anyway. Not adopted. A later, optional
  step could write one next to the disc for those servers' scrapers; that is a feature of its
  own.
- XMP sidecars are a photo standard, with no audio vocabulary. Not adopted.

## Recommendation

**Read the foobar2000 file, `<image name without extension>.xml`, as the sidecar format.**

- It is the one other tools already share: foobar2000 writes it, fooyin writes it, JRiver reads
  it, and users already have such files next to their images.
- It carries every field the issue names, and the free-form names mean sacdfs needs no schema
  of its own for them.
- Its file name differs from sacd-vfs's `<image file name>.xml`, so the two do not overwrite
  each other. sacd-vfs's file holds opaque ID3 blobs, which a person or script cannot edit; it
  is a later, optional read-only addition (decode the ID3 tag and apply it), not the first step.
- JRiver's own sidecar is not recommended: undocumented, read by JRiver alone.

An own hidden name, `.<image name>.xml`, is **not** needed for the first version. It would only
add a second place to look. Keep it as the fallback if the original source shows that the
foobar2000 schema cannot say "remove this field".

Costs of this choice, to accept knowingly:

- The foobar2000 file name is not hidden by a dot. sacdfs must hide it itself: in the listing,
  never show `<name>.xml` beside an image when it parses as a `store` whose id matches that
  image. A file that is not such a store stays visible under `--sidecars all`, as today.
- Two images with the same base name in one folder (`Album.iso`, `Album.dsf`) share the file
  name. The `store id` tells which image it belongs to.
- On Windows the file needs the hidden attribute to be hidden from the share; SMB may show it
  anyway. Since sacdfs hides it in its own listing this matters only for the source folder.

## Schema draft for sacdfs

sacdfs reads the foobar2000 `store` as it is, and applies it as a layer between the disc's text and the
existing tags directory (TOML, [Tags](../tags.md)):

1. the disc text, as built today;
2. the sidecar: for each track, each `meta` and `replaygain` name replaces the field of that
   name; an empty value removes the field; a name not present changes nothing;
3. the tags directory, as today (a person who set `--tags` made an explicit choice for the
   whole mount, so it wins).

*Assumption, to undo by swapping steps 2 and 3:* the tags directory wins over the sidecar.

- **Names** map to ID3 frames as the TOML keys do: `title`, `artist`, `album`, `album artist`
  (and `albumartist`), `composer`, `genre`, `date`, `tracknumber` with `totaltracks`,
  `discnumber` with `totaldiscs`, `comment`, `performer`; other names become `TXXX:<name>`;
  the MusicBrainz IDs use the frames sacdfs already writes for the tags directory
  (`UFID:http://musicbrainz.org`, `TXXX:MusicBrainz Album Id`), written under their foobar2000
  names when the file has them. `;` splits into several values as foobar2000 does.
- **Track ids** map to areas: id 1 to N the first area, N+1 to 2N the second, as foobar2000
  numbers them. An id outside the disc is ignored with a warning.
- **Art:** the front cover (id 3) is embedded within the existing 960 KiB limit; others are
  ignored for now. A folder picture still passes through as today.
- **Limits (untrusted input):** file at most 4 MiB; at most 255 tracks per area, 64 `meta`
  elements per track, 16 KiB per value, 32 KiB of text per track (the same as the tags
  directory); a picture over 960 KiB is dropped whole; XML nesting deeper than 4, any `DOCTYPE`
  or entity other than the five predefined ones and numeric references: the file is ignored.
- **A bad file** logs one warning that names the file and is ignored as a whole; the mount and the
  disc text still work. A store with a different `id`, more than one `store`, or an unknown
  `type` or `version` is ignored the same way.
- **Parser:** write a small strict one for this subset (elements `root`, `store`, `track`,
  `meta`, `replaygain`, `albumart`, attributes, one CDATA form, five entities and numeric
  references) in the crate, which keeps the fuzz surface small and adds no dependency. If an
  XML crate is preferred instead, it needs the vetting note the project's rules ask for
  (`crate-vet` was not available when this was written, so none was run).

## Live edits and caches

The tags directory layer already does the hard part: it re-reads a file when its mtime or size
changes, gives the changed files a new size, an mtime no older than the tags file and a new NFS
generation, and moves the mtime of the folders above (`src/tags.rs`, [Tags](../tags.md)). The
sidecar uses the same mechanism, keyed by the image instead of the disc key: one extra `stat`
per image at listing time, and the same cache and index fields. Details to settle in the
implementation: a sidecar that appears or disappears (like a tags file), and the folder
mtime when it is the only change.

## Audio is never touched

The sidecar only changes the ID3 chunk of the DSF and WAV files sacdfs builds. A test builds
every file of a disc twice, with and without a sidecar that sets every kind of field, and
compares the bytes outside the tag chunk (header, audio data, padding) for equality, and also
that sizes differ only by the tag chunk's length.

## Implementation plan

1. **Read side, one pull request:** `src/sidecar_tags.rs` (parser, limits, mapping), the
   Master TOC MD5 from the image's sectors 510 to 519, the layer in the tag builder, the file
   hidden from listings, user-guide and tags pages, changelog entry.
2. **Tests:** parser unit tests from the foobar2000 samples above; limits; foreign store;
   malformed files; the audio-bytes test; a mount test that edits the sidecar and checks size,
   mtime and generation change; a hidden-name test on a folder with `--sidecars all`.
3. **Fuzz target** `sidecar_xml` (file bytes to the parser and mapping) for the project's
   fuzz job and OSS-Fuzz, with a seed corpus from the samples.
4. **Later, only if asked:** sacd-vfs's `<image>.xml` (read-only), more picture types, a
   `sacdfs tags` subcommand to write the file (dsdbox can write it directly).

## Sources

- foobar2000 `foo_input_sacd`: Super Audio CD Decoder on SourceForge (`sacddecoder`,
  `sacd_metabase` folder).
- `fooyin-sacdiso` (github.com/husubtw/fooyin-sacdiso): README "XML Metabase Storage" and
  `tools/test_metabase.cpp`.
- dsd-nexus (github.com/wichers/dsd-nexus): `docs/SACD_OVERLAY_VFS_DESIGN.md`, section 3.2.
- JRiver Interact forum threads on SACD image sidecars (topics 115354, 115466, 115938) and the
  Hydrogenaudio thread 106849 on changing tags of a SACD image when the XML is deleted.

## See also

- [Tags and MusicBrainz lookup](../tags.md)
- [Layout](../layout.md)

Part of the [DSD Toolbox](https://github.com/dsd-toolbox/dsd-toolbox).
