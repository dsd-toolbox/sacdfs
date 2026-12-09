[sacdfs](../../README.md) › [Documentation](../README.md) › [Install](README.md) › Roon: play your SACD images through sacdfs

# Roon: play your SACD images through sacdfs

Roon is a music player with its own library. This guide lets Roon Server read your SACD images from sacdfs over SMB (a Windows-style network share). About 20 minutes.

**Tested:** 0.4.1-rc.1, with Roon 2.74 (build 1719) as an app on the same TrueNAS machine as sacdfs, over SMB: the whole library, 4,902 DSF files. Not tested: any later release, Roon on another machine, a restart during a scan, the port-445 route with Roon itself (it was checked with a Linux SMB client). [Record](../notes/install-tests.md#roon).

## What you need

- sacdfs running as an app on your NAS, started with `SACDFS_FORMATS=dsf`, `SACDFS_FLATTEN=1`, `SMB_USER` and `SMB_PASSWORD` (Roon asks for a user name and password; [what the options do](docker-podman.md#a-player-on-the-same-computer)). For TrueNAS follow [truenas-scale.md](truenas-scale.md); other hosts, [docker-podman.md](docker-podman.md).
- Roon Server running as an app on the same NAS (its official image).
- A Roon account and the Roon app on a phone, tablet or computer.

## Steps

1. **Put sacdfs on port 445.** Roon's "Add network share" has no port field: it needs SMB on port 445, which the NAS's own SMB service already holds. There are two ways round that.

   - **On TrueNAS, let TrueNAS share sacdfs's files on 445:** follow [truenas-scale.md](truenas-scale.md#share-through-truenass-own-smb-port-445). The share is then `\\nas\sacd\sacd`, with that TrueNAS user. Go on with step 2.
   - **Or give sacdfs its own address:** in the sacdfs app's YAML add this, with a subnet nothing else on the NAS uses:

   <!-- docs-lint: ignore private-info -- an example address for the reader's own network, not a real one -->
   ```yaml
   services:
     sacdfs:
       # ... as in truenas-scale.md, plus:
       networks:
         sacd:
           ipv4_address: 172.29.42.10
   networks:
     sacd:
       ipam:
         config:
           - subnet: 172.29.42.0/24
   ```

   *You should see:* the sacdfs app restarts and shows as running.

2. **Let Roon mount shares.** In the **Roon** app's YAML add `cap_add: [SYS_ADMIN, DAC_READ_SEARCH]` and `security_opt: [apparmor=unconfined]`: Roon mounts network shares itself, inside its container. Restart Roon.

<!-- docs-lint: ignore private-info -- an example address for the reader's own network, not a real one -->
3. **Add the share in Roon.** Settings, Storage, **Add Folder**, **Add network share**. Type `\\172.29.42.10\sacd` and the `SMB_USER` name and password (with TrueNAS's own share: `\\` and the NAS's address, then `\sacd\sacd`, and the TrueNAS user).
   *You should see:* the share listed as watched.

## Check it worked

Roon's log shows `[roon/cifs] Connected`, and the albums appear as Roon imports them. Play one.

## Update

Update Roon Server the way its app is updated on your NAS. After you upgrade sacdfs, Roon picks the changes up at its next scan (every 4 hours). Roon decides what to rescan from folder times ([restarts and rescans](../clients.md#restarts-and-rescans)).

## Remove

In Roon, Settings, Storage, remove the network share. Then remove the extra network from the sacdfs app's YAML if you added it, and the `cap_add` and `security_opt` lines from the Roon app if nothing else needs them.

## If something goes wrong

- **You see:** `could not mount ... tried SMB versions 3, 2.1, 2.0, 1.0` in Roon's log. **Do this:** the Roon app is missing the `cap_add` and `security_opt` of step 2.
- **You see:** each disc twice, or the same album from two places. **Do this:** sacdfs must serve `dsf` only, and if you also have the discs as extracted files, remove those: Roon merges the two copies into one album and may play either.
- **You see:** the NAS very busy for a while after adding the share. **Do this:** that is Roon's audio analysis reading every track in full; wait, or lower the analysis speed in Roon's settings.

## Details

- **`SACDFS_FORMATS=dsf`.** With both formats every track shows twice; Roon plays DSD and converts it itself.
- **Folder art and playlists** next to the images are on the share, byte for byte, and Roon uses them. Write a playlist's entries as relative paths inside the share, as sacdfs names its files; sacdfs never rewrites them. Files added or removed later show up within a few seconds.
- **Port 445.** Roon needs it; see step 1. TrueNAS's own share needs no network change; the Docker network gives the share an address that only apps on the same NAS reach.
- **Playlists.** Write entries as paths relative to the share.
- **Multichannel areas.** Roon shows them as separate albums under its own canonical titles, so the "(Multichannel)" suffix is not visible there.
- **Numbers from earlier checks:** [clients.md](../clients.md#roon).

## See also

- [Install guide: which player](README.md#which-player-or-music-server)
- [Clients](../clients.md)
- [Deployment reference](../deployment.md)

Part of the [DSD Toolbox](https://github.com/dsd-toolbox/dsd-toolbox).
