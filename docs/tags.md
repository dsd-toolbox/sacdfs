[sacdfs](../README.md) › [Documentation](README.md) › Tags and MusicBrainz lookup

# Tags and MusicBrainz lookup

How to give the files sacdfs shows your own tags. They live in a tags directory, one TOML file
per disc, and a mount with `--tags DIR` serves them. You can fill the directory three ways:

- by hand: [the tags file](#your-own-tags---tags);
- from extracts you already have: [`sacdfs tags import`](#from-extracts-sacdfs-tags-import);
- from MusicBrainz, for discs with little or no text:
  [`sacdfs tags fetch`](#looking-tags-up-sacdfs-tags-fetch), or the mount's
  [`--musicbrainz`](#in-the-background---musicbrainz), with AcoustID
  [audio fingerprints](#by-audio-fingerprint---acoustid) as the last resort.

The tags every disc gets without any of this are in the [user guide](user-guide.md#tags).

## Your own tags (`--tags`)

The tags from the disc's text are often thin: no genre, no MusicBrainz IDs, no art, names as
the label typed them. A **tags directory** holds your own, one small TOML file per disc, and a
mount with `--tags DIR` (`SACDFS_TAGS` in the container) serves them in the DSF and WAV files.
The mount stays read-only: you edit the tags files, not the audio files. To mount a directory
that is itself named `tags`, write it `./tags`, since `sacdfs tags ...` is always the tags
command.

- **One file per disc, named by its disc key**, `DIR/<key>.toml`. The key is a hash of the
  disc's table of contents, not of its path, so renaming or moving the image keeps its tags,
  and two copies of one disc share them. `sacdfs tags key [--tags DIR] IMAGE...` prints it
  (with `--tags`, also the file's path and whether it exists).
- **A disc without a file is unchanged** by this layer, byte for byte, and so is a track the
  file sets nothing for. A changed file gets a new size, a modification time no older than the tags
  file, and a new NFS generation, so players and `rsync` see it.
- **When edits show:** when SOURCE is a directory, adding, editing or removing a tags file
  shows within a few seconds, without a remount: the files' tags, sizes and modification
  times change, and so do the modification times of the disc's folders and every folder above,
  so players that skip unchanged folders (Roon) find the edit on their next scan. Edits made
  while sacdfs is stopped show after the mount the same way (sacdfs keeps which disc each image
  is in its cache directory). With a single image as SOURCE, remount after editing.
- **Files open during an edit:** a file a player has open when its tags change fails with an
  I/O error at its next read once anything looks it up or lists its folder again, because the kernel drops the
  old version of the file. Opening it again reads the new one.

A tags file looks like this:

```toml
[album]                         # every file of the disc
genre = "Jazz"
art = "cover.jpg"               # a JPEG or PNG in the tags directory, embedded (APIC)
"TXXX:MusicBrainz Album Id" = "4c6c..."

[track.3]                       # track 3, both areas
title = "Corrected Title"
"UFID:http://musicbrainz.org" = "a1b2..."

[multichannel.album]            # one area only: [stereo.*] or [multichannel.*]
album = "Album Name (5.1)"

[stereo.track.3]
"TXXX:replaygain_track_gain" = "-6.20 dB"
```

- **Keys:** `title`, `artist`, `album`, `album_artist`, `composer`, `genre`, `date`, `track`
  (`n` or `n/N`), `disc` (`n` or `n/N`), `publisher`, `copyright`, `isrc` (or their ID3 ids,
  `TIT2`, `TCON` ...), and any ID3 frame as `sacdfs verify` names it: a text frame (`TBPM`),
  `TXXX:description`, `COMM:description`, `UFID:owner`. An empty value removes the item.
  Levels apply in the order `[album]`, `[<area>.album]`, `[track.N]`, `[<area>.track.N]`; the
  later wins. `N` is the track's number, 1 to 255, with no sign or leading zeros (`[track.3]`,
  not `[track.03]`): a section that writes it another way is not applied, while the rest of the
  file is; the log has a warning that names the section, and `sacdfs tags import` lists it as
  `not applied:`. A file with an unknown key or section is ignored, with a warning in the log.
- **Art** is embedded only when the file names a picture with `art`, up to 960 KiB (the
  tag's limit is 1 MiB). The name is a plain file name, with no folder or drive, in the tags
  directory. Folder art passes through either way ([Sidecar
  files](user-guide.md#sidecar-files-art-scans-playlists)). While a disc is
  listed, its cover stays in memory once, shared by its DSF and WAV files: under a
  [memory limit](deployment.md#under-a-memory-limit) fewer images stay listed, and going
  through the library takes longer. A cover picture you replace while mounted is sure to show
  only once you also edit the tags file, or remount.
- **Album name:** an `album` the file sets gets no ` (Multichannel)` suffix: you named it. Put
  a name for the multichannel copy in `[multichannel.album]`.

## Tag corrections from a sidecar file

sacdfs also reads the metadata file that foobar2000's SACD plugin writes: `<image name without extension>.xml`
in the folder of the image (`Album.xml` for `Album.iso`; fooyin's SACD plugin writes it too, and mpd-sacd and JRiver
read it). It is read, never written: the mount stays read-only, and you edit the file outside it, with one of those
players or by hand. Nothing needs to be switched on.

The sidecar sits between the text on the disc and a [tags file](#your-own-tags---tags):

1. the disc's own text;
2. the sidecar: each field it sets replaces the field of that name, an empty value removes it, and a field it does
   not name stays as it is, so a file that sets only a genre changes only the genre;
3. your tags file, if you gave `--tags`, which wins over both.

```xml
<?xml version="1.0" encoding="utf-8"?>
<root>
  <store id="C7D3E02E9653F4967F2FD1186B7B1902" type="SACD" version="1.2">
    <track id="0"><meta name="genre" value="Classical"/></track>
    <track id="1">
      <meta name="title" value="Corrected title"/>
      <meta name="tracknumber" value="1"/>
      <meta name="musicbrainz_albumid" value="..."/>
      <replaygain name="replaygain_track_gain" value="-6.20 dB"/>
    </track>
    <albumart id="3"><![CDATA[BASE64 PICTURE]]></albumart>
  </store>
</root>
```

- **Which disc.** `store id` is the MD5 of the disc's Master TOC (as foobar2000 computes it). A store of another disc
  is ignored. `track id` counts from 1 across the areas in disc order (the stereo area's tracks, then the
  multichannel area's); `0` is the whole disc (sacdfs's reading: other tools may not write it).
- **Fields.** `title`, `artist`, `album`, `album artist`, `composer`, `genre`, `date`, `tracknumber` (with
  `totaltracks`), `discnumber` (with `totaldiscs`), `comment`, `publisher`, `copyright` and `isrc` set the tag of that
  name. The `musicbrainz_*` names set the MusicBrainz frames of the [tags file](#your-own-tags---tags); `replaygain`
  elements and any other name are written as user-defined frames. A name given twice is joined with `; `: sacdfs keeps a value as one
  text and does not split it at `;`.
- **Picture.** The front cover (`albumart id="3"`, a JPEG or PNG) is embedded, up to the size a tags file's picture may
  have; others are ignored. It stays in memory until sacdfs stops, once per disc, also when the disc is no longer
  listed: a large library with such covers needs memory for all of them.
- **Edits** are served at once: the files of the disc get a new size, modification time and file generation, and the
  directories above move their modification time, so that NFS and SMB clients and media servers look again. One exception:
  if no image had a sidecar file yet, the first one you add while mounted can take up to a day to show on files that
  were looked at before. Restart sacdfs to see it at once.
- **Not shown.** When `--sidecars` would show it (`all`, or `xml` in the list), the `<image name>.xml` of an image that
  is a metabase file is left out of the listing.
- **Hostile files.** The file is read by a strict reader of its own: at most 4 MiB, nesting at most 4 deep, 255 tracks per area,
  64 fields of 16 KiB per track, 32 KiB of text per track, no `DOCTYPE` and no entity but the five predefined ones. A
  file over a limit, that does not read, or that belongs to another disc is ignored whole, with one warning in the log;
  the disc's own text is served as without it. A picture that is not valid, or too large, is left out alone. Another
  tool's file of the same name (sacd-vfs's `Album.iso.xml` has another name; a note of your own does not look like a
  store) is not touched.
- Two copies of one disc each read the file next to them.

The format and the choice of it are in the [research note](research/sidecar-formats.md).

## From extracts: `sacdfs tags import`

Before you delete extracts, copy what their tags have and sacdfs's lack into the tags
directory:

<!-- docs-run: skip="needs the reader's own SACD images or a running mount, which the docs-run container does not have" -->
```sh
sacdfs tags import --tags ~/music/sacd-tags --map ~/music/dsf ~/music/sacd-images \
    ~/music/sacd-images ~/music/dsf
```

It runs `sacdfs verify` with the same arguments (`SOURCE`, `EXTRACTS`, `--map`, `--output`,
`--resume` ...) and reads the tags of the IDENTICAL and IDENTICAL-PAUSE files only: the frames
a deletion would lose, and the front cover. A value every track of an area shares goes in
`[stereo.album]` or `[multichannel.album]` (in `[album]` when both areas share it), the rest
per track; the picture becomes `<key>.jpg` or `.png`. A tags file that exists keeps its
values; only keys it lacks are added, so run it again after more extracts are matched. It
writes nothing but the tags directory (verify's report goes to `DIR/.last-import.tsv` unless
`--output` says otherwise); the extracts and images are only read. Binary frames other than
the picture (`PRIV`, `RVA2`, `GEOB` ...) cannot be kept; the summary lists them. DFF text
chunks are not imported.

It writes only what the mount uses: a picture of up to 960 KiB; per track, values of up to
16 KiB, 64 keys and 32 KiB of text in all (the tag sacdfs builds holds at most 1 MiB, with the
picture and the disc's own text); and up to about 2 MiB of text per disc, since every track's
tag is built from that tags file. A value over a limit is left out whole, never cut; so is a
picture import cannot read (anything but a plain JPEG or PNG). Each
picture or value left out is listed as `not kept:`, with its extract and disc: keep those
extracts, as their tags file lacks it. A disc whose tags file, with what import adds, would be
over 3 MiB gets nothing added and is listed as `not kept:` too; the file is left as it was.
The summary lists at most 32 `not kept:` lines and counts the rest.

**Exit status:** 0 when every extract was handled, as `sacdfs verify` means it: each DSF and DFF
file matched and its tags were read (a FLAC or WAV file can't be compared, and doesn't count
against this). 2 when any extract didn't match or couldn't be checked, when a tag or tags file
couldn't be read or written, when a picture or value was not kept, or when a tags file it read has a
section that is not applied: what could be done was done, the rows are in the report, and the
summary says how many were left out. 1 when the import couldn't run or didn't finish.

**From beets:** the beets-pysacd plug-in is archived and no longer developed; tags files it wrote still work.

## Looking tags up: `sacdfs tags fetch`

For a disc with little or no text, `sacdfs tags fetch` looks it up on MusicBrainz and writes
what it finds to the disc's tags file:

<!-- docs-run: skip="needs the reader's own SACD images or a running mount, which the docs-run container does not have" -->
```sh
sacdfs tags fetch --tags ~/music/sacd-tags --dry-run ~/music/sacd-images/disc.iso   # look first
sacdfs tags fetch --tags ~/music/sacd-tags ~/music/sacd-images/disc.iso
sacdfs tags fetch --tags ~/music/sacd-tags --lookup-name --lookup-durations ~/music/sacd-images/*.iso
```

This command and the mount's `--musicbrainz` ([below](#in-the-background---musicbrainz)) are
the only parts of sacdfs that use the network, and nothing is sent unless you run the command
or turn the option on.

The steps run in this order, and the first one that finds a match or an ambiguity ends the
lookup. A disc that none of them identifies can be identified by its audio with `--acoustid`
([below](#by-audio-fingerprint---acoustid)).

| Step | Needs | Sent to MusicBrainz | A track may be off by, and the mean over the disc |
|---|---|---|---|
| Barcode or catalogue number (always) | a number in the disc's album or disc catalogue field | the numbers | 15 s, 5 s |
| `--lookup-name` | an album and an artist, from the disc's text or the [image's path](user-guide.md#tags) | those names | 6 s, 3 s |
| `--lookup-durations` | 4 tracks or more | the tracks' start times | 2.5 s, 1 s |

- **What makes a match:** a release that carries the number or the names searched for, with a
  medium of the same track count on which every track fits, and no more ISRCs that disagree than
  agree. A set's discs are told apart by the disc's own set number, if it has one.
- **What it refuses:** when no release fits, or when several fit and differ in any album, artist
  or track text, it writes nothing and says why, with the release IDs, so you can check them on
  musicbrainz.org. A wrong match is worse than none, so expect refusals. Box sets holding the
  same disc, or two discs with the same durations, are refused unless the disc's set number
  settles it. To use such a match, copy what you want into the tags file by hand.
- **What it writes:** `album`, `album_artist`, `title` and `artist`, and the MusicBrainz IDs
  (`TXXX:MusicBrainz Release Group Id`, `UFID:http://musicbrainz.org`). With a number it also
  writes `date` and `TXXX:MusicBrainz Album Id`. A name or durations find the album but not the
  pressing, so those two are left out, and so is any ID that several matching releases don't share.
- **What it leaves alone:** the disc's own text is kept, so a disc with text gets only the IDs. A
  value already in the tags file wins, at any level, an empty one included. Comments in that file
  aren't kept, as with `tags import`, since the file is written anew. `Track NN` stored by an
  earlier `tags import` isn't taken for an edit and is replaced, so a title you set by hand to exactly
  that text is too.
- **ISRCs that disagree refuse a release,** even when its titles and durations fit, since it may be
  another edition. The command says so; `--lookup-name` may find a release that fits, or you can write
  the disc's tags by hand. Expect to write about 1 disc in 10 by hand.
- **File names don't change:** a track stays `NN - Track NN.dsf`, with the new title in its tag,
  so that a player's history of the file isn't moved a second time. Files whose tags changed get a
  new modification time, and folders move, as with any edit of a tags file.
- **A multichannel album name** gets ` (Multichannel)` as the mount's does; with
  `--no-multichannel-album-suffix` on your mount, pass the same option here.
- **Once per disc:** a disc whose tags hold a release group ID isn't asked about again, even if one
  of its areas didn't fit. Remove that line to ask again.
- **Rate:** at most 1 request per second, so a disc takes a few seconds and a popular album's name
  search up to about half a minute. Run one at a time: two at once would exceed the rate.
- **When the service is busy:** MusicBrainz answers 503 now and then. Each request gets 5
  tries, at growing waits, or as long as a `Retry-After` asks, up to an hour. A disc that gets no answer waits for the next one (1
  minute, then 2, 4 and 8), and gets a second try at the end of the run. 5 discs in a row without an
  answer end the run, and so does a 403, or a request to wait over an hour. Running it again asks
  nothing about the discs already matched.
- **What MusicBrainz sees:** the User-Agent names sacdfs and its project URL, with nothing about you; MusicBrainz also sees your
  IP address, as any site does.

**Exit status:** 0 when every image matched or was already looked up. 2 when any was refused or
failed, or an area didn't fit the release its other area matched; what could be written was. A
tags file that doesn't parse is left as it is, and nothing is asked for that disc.

### By audio fingerprint: `--acoustid`

`sacdfs tags fetch --acoustid` (or `--lookup-acoustid`) is the last resort, for discs with no
barcode or catalogue number, no usable name and no matching durations. Only when the other steps
find nothing, not even an ambiguity, it fingerprints the first two minutes of each track of the
stereo area and looks the fingerprints up in [AcoustID](https://acoustid.org), which names the
MusicBrainz recordings. The release holding the most of those recordings, at their places on the
disc, then goes through the same checks as the other steps.

<!-- docs-run: skip="uses a personal account, key or password, so it cannot run unattended" -->
```sh
export ACOUSTID_API_KEY=...   # your own application key, see below
sacdfs tags fetch --tags ~/music/sacd-tags --acoustid --dry-run ~/music/sacd-images/disc.iso
sacdfs tags fetch --tags ~/music/sacd-tags --lookup-name --lookup-durations --acoustid ~/music/sacd-images/*.iso
```

- **What it needs:** Chromaprint's `fpcalc` program (Fedora: `dnf install chromaprint-tools`;
  RHEL 10: `chromaprint-tools` from EPEL 10, untested; Debian and Ubuntu:
  `libchromaprint-tools`, untested), on `PATH` or given with `--fpcalc PATH` (as root, give the
  full path, such as `--fpcalc /usr/bin/fpcalc`, rather than trust `PATH`). The container image
  doesn't include it ([why](deployment.md#acoustid-and-the-container)).
- **The key:** an AcoustID **application** key of your own. Sign in at acoustid.org and
  register an application ("New application"); the key it shows goes in `ACOUSTID_API_KEY`, or in
  a file named by `--acoustid-key-file FILE`. A user key (the one acoustid.org shows for
  submitting fingerprints) is refused for lookups, and the run says so. sacdfs ships no key.
- **What is sent to AcoustID** (api.acoustid.org, over HTTPS): your key, and for each track of the
  stereo area 10 s long or more (shorter ones are left out) its Chromaprint fingerprint (made from its first two minutes at most, a compact
  summary from which the audio can't be rebuilt) and its length in seconds. Nothing else: no
  names, no paths, no catalogue numbers. MusicBrainz is then asked for the releases AcoustID named,
  by ID, as in the other steps. AcoustID also sees your IP address, as any site does.
- **What makes a match:** more than half of the tracks AcoustID knows must be, on a medium of the
  release, the same recordings at the same places; then the release must pass the other steps'
  checks, with each track within 6 s and the mean within 3 s (these limits are a judgement, not
  yet tuned on real discs). Of several such releases, the one holding the most recordings wins; if
  those left disagree in any text, nothing is written. A multichannel area isn't fingerprinted: it
  may take the release its stereo area's audio names, if its own tracks fit it.
- **What it writes:** as a match by name: the names, the release group and recording IDs, and no
  date or release ID, since a fingerprint finds the recordings, not the pressing.
- **How hard it works:** one disc at a time, on one thread, at the lowest CPU priority (nice 19) and
  the idle I/O class; `fpcalc` inherits both. The audio is decoded as it is fingerprinted, a
  second at a time, with a decoder of its own, in under 1 MiB of memory. While the 1-minute load average is over `--max-load` (default: the number of
  CPUs), it waits; on macOS and Windows, which have no `/proc/loadavg`, it doesn't. At most `--acoustid-budget` discs a day are fingerprinted (default 20; a mount has the same option); the rest
  are left for the next run, which makes it suited to a daily cron job. At most 2.5 requests a
  second go to AcoustID (it allows 3), each with a timeout and up to 4 tries; a refused key ends
  the run.
- **What it keeps:** the day's count, and what became of each disc fingerprinted, in
  `.acoustid-state` in the tags directory (by a hash of the image's path, with its size and
  modification time). A disc fingerprinted without a match isn't fingerprinted again for 30 days,
  unless its image changes; a match is also in its tags file, so it isn't asked about again at all.
  If AcoustID answered but the MusicBrainz read after it failed (busy, over the rate), the recordings and release ids per track are kept for a day: the next try reads only MusicBrainz, makes no AcoustID request and does not count against the budget. MusicBrainz answers of 429 or 5xx are retried 8 times over about four minutes, at least as long as `Retry-After` says, in a mount and in `tags fetch` alike.
  Within a run, each answer is kept, so nothing is asked twice. `--dry-run` counts against the
  budget but keeps no verdict. Runs on the same tags directory (a cron job and a mount with
  `--musicbrainz=acoustid`) share the count: each reads and writes the file under the lock
  `.acoustid-state.lock` beside it. On Windows nothing is locked, so two runs at once there can
  pass the budget.
- **Stopping:** Ctrl-C or SIGTERM stops at the next second of audio or the next disc: nothing is
  written for a disc half done, its budget is given back, and the next run starts where this one
  stopped. A second Ctrl-C ends the run at once. On Windows the first Ctrl-C ends the run at once,
  and the CPU seconds read 0.
- **What it says:** a line per disc fingerprinted (tracks, seconds of audio, tracks AcoustID knows,
  releases read, the time and CPU seconds), and at the end `acoustid: N queued, N fingerprinted,
  N skipped, N left for another day; N tracks, N requests; N CPU seconds`.

To fingerprint inside a mount, see [`--musicbrainz=acoustid`](#in-the-background---musicbrainz).

### In the background: `--musicbrainz`

With `--musicbrainz`, the mount does the same lookup by itself, for the discs that need it:

<!-- docs-run: skip="needs the reader's own SACD images or a running mount, which the docs-run container does not have" -->
```sh
sacdfs --tags ~/music/sacd-tags --musicbrainz ~/music/sacd-images ~/music/sacd
sacdfs --tags ~/music/sacd-tags --musicbrainz=name,durations ~/music/sacd-images ~/music/sacd
```

- **Which discs:** those with a track that has no title, or no album or artist, on the disc or in
  its tags file. A disc with all of that is not asked about, so on most libraries only a few discs
  are. The steps, the limits and what is written are those of `tags fetch` above;
  `--musicbrainz=name`, `=durations` or `=name,durations` add the same steps, and the multichannel album follows
  the mount's `--no-multichannel-album-suffix`.
- **When:** 30 s after the mount, one disc after another on a single thread, then once an hour for
  what's left or new to it. At most 1 request per second, with the same waits and retries as
  `tags fetch` when the service is busy; 5 discs in a row without an answer end that round until
  the next, and a 403, or a request to wait over an hour, stops lookups for a day.
- **No read waits for it.** Listings, reads and tags are served exactly as without it; the lookup
  runs beside them, and reads only the TOCs of images at the lowest CPU and I/O priority.
- **What you see:** a match is written to the disc's tags file, and the mount serves it as any edit
  of that file: the files' tags change, and their modification time and their folders' move, so
  scanners read them again (with a single image as `SOURCE`, at the next mount). File names stay
  `NN - Track NN`, as with `tags fetch`.
- **Once per disc:** a match stays in the tags file. Which discs had nothing missing or found no
  match is kept in the seek index cache directory (`--index-cache`), so a restart doesn't ask again.
  A disc without a match is asked about again after 30 days, since MusicBrainz grows; an image that
  changes is looked at anew. With `--index-cache off` this is kept only until the mount stops.
- **Hand edits win,** as with `tags fetch`: a value in the tags file is never replaced.
- **The tags directory must be writable,** or the mount refuses to start and says so.
- **The log** has a line for each disc it asked about, with the match or the reason there is none,
  and a summary after each round: `musicbrainz: pass done: ...` (at `-v`).
- **What is sent:** the disc's catalogue numbers, and with the two options the album and artist
  names or the tracks' start times, to musicbrainz.org over HTTPS, with the User-Agent above.
  Nothing is sent without `--musicbrainz`.
- **Don't run `tags fetch` on the same discs while it runs:** each keeps to 1 request per second on
  its own, so the two together would exceed it.
- **By audio fingerprint, `--musicbrainz=acoustid`** (also `=name,durations,acoustid`): a disc that
  no other step identifies is fingerprinted and looked up in AcoustID, as `tags fetch --acoustid`
  does ([above](#by-audio-fingerprint---acoustid)): the same key (`ACOUSTID_API_KEY` in the mount's
  environment), `fpcalc` on the `PATH`, the same matching, what is sent, the budget of 20 discs a
  day and the `.acoustid-state` file, which the two share. Without the key or a working `fpcalc`
  the mount refuses to start. It runs on the lookup's one thread at the lowest priority, and before
  each track it waits until no client has read audio for 10 s and the load average is under the
  number of CPUs; a track under way (at most 120 s of audio) is not interrupted. A disc the day's
  budget leaves out is asked about again the next day. A disc this mount had already found no
  match for before you turned it on waits its 30 days. The summary after each round adds
  `acoustid: so far in this mount: N queued, N done, ...` with the CPU seconds.

## What has been tested

- **`tags fetch`, by number, name and durations:** real discs with their text hidden showed no
  wrong match. By number: 60 discs, of which 44 got tags for at least one area; 5 were refused
  because their ISRCs disagreed, each of them rightly, and `--lookup-name` found nothing for
  those. By name: 30 discs, of which 15 did. 19 of 21 discs without text matched, and their folder names agreed.
  `--lookup-durations` alone matched only 2 real discs, both right, so its limits are a judgement.
  The retries on a busy service were tested with recorded answers, not with a real outage.
- **`--musicbrainz`:** on a sample of 395 real images the first round took about 4 minutes and 111
  requests. 23 discs lacked text and were asked about; 19 matched, each tags file byte for byte
  what `tags fetch` writes for it. After a restart nothing was read or asked. Listings and reads
  took as long as on a mount without the option while the lookups ran.
- **`--acoustid` and `--musicbrainz=acoustid`:** tested with synthetic discs, a stand-in for
  `fpcalc` and recorded answers, and the real `fpcalc` on synthetic audio. On 24 December 2026
  version 0.12.0 also ran against the real AcoustID and MusicBrainz services, with an application
  key and real discs. One disc without a usable barcode was identified by its sound alone: all 12
  tracks were known, and their durations differed by 0.3 s at most. Because sound cannot tell which
  pressing it is, no date and no release id were written. Values edited by hand stayed as they were.
  Two other discs, with 26 known tracks, were refused and nothing was written, because no release
  had matching durations. That is a small sample: it shows that the lookup works, not how often it
  finds a disc.

## See also

- [User guide](user-guide.md)
- [Options](options.md)
- [Before you delete extracts](verify.md)
- [AcoustID and the container](deployment.md#acoustid-and-the-container)

Part of the [DSD Toolbox](https://github.com/dsd-toolbox/dsd-toolbox).
