[sacdfs](../README.md) › [Documentation](README.md) › Compatibility

# Compatibility: what each player shows

This page is a snapshot: the candidate gate's `players` job generates it (`scripts/player_check.py page`) into the job's `players` artifact, and a Developer copies it here in a pull request. Do not edit it by hand. On each release candidate the job imports a reference library, the CC0 test corpus, into each player and compares what the player shows (tracks, titles, artists, albums, art, and stereo and multichannel areas kept apart) with the files' own tags. A field a player cannot show is "not checked", and a player that was not run is "not run", never a pass. The settings to use with each player and the older hand-run results are in [Clients](clients.md).

| Player | Version | Release tested | Result | Known issues |
|---|---|---|---|---|
| Jellyfin | - | none | not run | not run in this release |
| Navidrome | - | none | not run | not run in this release |
| Lyrion (LMS) | - | none | not run | not run in this release |
| MPD | - | none | not run | not run in this release |
| MinimServer | - | none | not run | no driver yet: the library is read over UPnP |
| Windows Explorer | - | none | not run | runs in the Windows jobs of the gate, not here |
| Plex | - | none | not run | needs a plex.tv account; run by hand with the owner's account |
| Roon | - | none | not run | needs a licence and a NAS install; run by hand |
