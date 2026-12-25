[sacdfs](../../README.md) › [Documentation](../README.md) › Trace replay and recorded sessions

# Trace replay and recorded sessions

Record of how a read trace (see [Tracing reads](../user-guide.md#tracing-reads)) is replayed against a mount, and of the recorded sessions kept in `tests/fixtures`; for maintainers.

**Replaying a trace.** `scripts/trace-replay.py` sends the opens, reads and closes of a trace
to another mount with the trace's timing: each request as long after the last reply its file had
as in the trace, so a faster mount gets the next one sooner. It prints the read times of one
open file (`--play`, its `r=` number) and how a player buffering it would have fared: when its
audio could start and how long it stalled. `--help` says how traced files map to the mount's.

<!-- docs-run: skip="builds or tests from a source checkout; the docs-run container holds only the commands, not the repository" -->
```sh
sacdfs -vv --log-file /tmp/sacdfs-trace.log /music/Example.iso /mnt/sacd   # then play
scripts/trace-replay.py /tmp/sacdfs-trace.log --play 12                     # the trace's own numbers
scripts/trace-replay.py /tmp/sacdfs-trace.log /mnt/sacd --play 12           # replayed on a mount
scripts/trace-replay.py /tmp/sacdfs-trace.log --anonymise session.trace.gz  # no names or paths
```

`--anonymise` also rounds each file's size up to a multiple of 64 MiB (`--round BYTES`; 0 keeps
the exact sizes), because an album's exact file sizes can tell which disc it is. A read in the
first half of a file keeps its offset; one in the second half keeps its distance from the end,
rounded up to 4 KiB, so a tail read stays the tail and a replay maps it as before. A trace whose
reads of a file come from both ends to within 64 MiB of each other would show the size where
they meet, so it is refused: anonymise a shorter part of the log.

`tests/fixtures/traces/session-456.trace.gz` is one recorded session, anonymised: a network
player on a 32-bit Atom NAS starting 6-channel DSF and WAV tracks from stopped (#456). `session-456-b.trace.gz` is
a later one on the same NAS with #489: four 6-channel WAV starts, three of them while the player
re-read the heads of all 24 files of the album. Its WAV header length can't be inferred from it;
replay it with `--wav-audio-start 268864`. `session-456-c.trace.gz` is a third, with #502:
three starts of the same 6-channel WAV file, each while the player re-read the heads and tails of
the album's other files (`--wav-audio-start 268864` too). `session-456-d.trace.gz` is a fourth, with `--format dsf` and #509: a
6-channel DSF start while the player re-read the other 11 files' heads, taking turns with them
(#512). `session-456-f.trace.gz`, with 0.7.2, is a 6-channel DSF start right after the player
listed the album (#591); it and later traces have rounded sizes.

**Player profiles.** `--profile` prints what a trace shows of one player's start, as JSON: its
probe handles' reads, where its playing handle's first read lands and how big its reads are, how
fast it reads at first (`rate`, times real time) and how far ahead of playback (`lead`, seconds),
and the heads and tails of the folder's other files it re-reads meanwhile (`rescan`), and
whether it takes turns with those re-reads (`turns`: most of its track's reads come right after a
re-read's reply, so it gets its track no faster than they are answered; `--player` then reports
`rescan_ms`, their mean time in its first 6 s).
`--player PROFILE MOUNT` acts that player out against a mount: it reads as fast as the mount
answers, up to its rate and lead, so a slower mount gets fewer requests, as from a real player.
`tests/fixtures/players` holds profiles of ffmpeg, ffprobe then ffmpeg, mpv, GStreamer, VLC, Kodi, Lyrion
Music Server with squeezelite, and the network player of #456, each with the command that derives it from a trace in
`tests/fixtures/traces` (the `player-*` traces are the read research of #456, recorded on a fast
CPU and anonymised; those of Kodi and Lyrion are recorded by `.forgejo/gate/player-trace.sh` from a
one-minute synthetic stereo disc, `scripts/play-disc.py --stereo`, with exact file sizes). foobar2000's reads are
not recorded: it runs on Windows, and the player checks have no Windows machine with it. So no profile here says anything
about how foobar2000 reads. The CI stall gate replays them
([performance.md](performance-measurements.md#the-ci-stall-gate)).

<!-- docs-run: skip="builds or tests from a source checkout; the docs-run container holds only the commands, not the repository" -->
```sh
scripts/trace-replay.py tests/fixtures/traces/player-mpv-wav.trace.gz --play 0 --profile --wav-audio-start 264000
scripts/trace-replay.py --player tests/fixtures/players/zidoo-wav.json /mnt/sacd
```

## See also

- [Tracing reads](../user-guide.md#tracing-reads)
- [Performance](../performance.md)
- [Engineering notes](README.md)

Part of the [DSD Toolbox](https://github.com/dsd-toolbox/dsd-toolbox).
