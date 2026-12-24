[sacdfs](../README.md) › [Documentation](README.md) › Compatibility: what each player shows

# Compatibility: what each player shows

This page is written by the workflow `players` (`examples/player_check`); do not edit it by hand. On each release candidate the workflow imports the CC0 test corpus into each player and compares what the player shows (tracks, titles, artists, albums, art, and stereo and multichannel areas kept apart) with the files' own tags; a field a player cannot show is "not checked" and a player that was not run is "not run", never a pass.

| Player | Version | Release tested | Result | Known issues |
|---|---|---|---|---|
| Jellyfin | 12.4 | 0.12.2 | pass (455 of 455 tracks) | no file has a cover, so covers were not tested; 452 files have no artist, which is not compared |
| Navidrome | 0.64.2 | 0.12.2 | pass (455 of 455 tracks) | no file has a cover, so covers were not tested; 452 files have no artist, which is not compared; 8 very long texts are cut by the player at 1024 characters; 9 times discs with the same tags are shown as one album |
| Lyrion (LMS) | 9.1.1 | 0.12.2 | pass (455 of 455 tracks) | no file has a cover, so covers were not tested; 452 files have no artist, which is not compared |
| MPD | 0.24.4 | 0.12.2 | pass (455 of 455 tracks) | art not checked: the player does not report it; 452 files have no artist, which is not compared; albums not checked: the player gives no album id |
| MinimServer | - | 0.12.2 | not run | not run automatically yet; by hand on 0.12.0 (2.2 update 279): 455 of 455 tracks, nothing wrong |
| Windows Explorer | - | 0.12.2 | not run | runs in the Windows jobs of the gate, not here |
| Plex | - | 0.12.2 | not run | not tested here: needs a plex.tv account, which the automatic checks do not have; earlier hand runs: [clients.md](clients.md#plex) |
| Roon | - | 0.12.2 | not run | not tested here: needs a licence and a NAS install; earlier hand runs: [clients.md](clients.md#roon) |

0.12.2 in the table is a release candidate that was not published; its changes are part of 0.12.3.

## See also

- [Clients](clients.md)
- [Test plan](test-plan.md)

Part of the [DSD Toolbox](https://github.com/dsd-toolbox/dsd-toolbox).
