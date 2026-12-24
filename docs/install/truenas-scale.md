[sacdfs](../../README.md) › [Documentation](../README.md) › [Install](README.md) › TrueNAS SCALE: install sacdfs

# TrueNAS SCALE: install sacdfs

sacdfs shows your SACD images (`.iso` files) as folders of DSF and WAV files that clients read over SMB or NFS. On TrueNAS SCALE, install it from the Apps screen: it is in the community train of the TrueNAS apps catalog. About 10 minutes.

A custom app pasted in as YAML is the alternative, for settings the catalog form doesn't have.

**Tested:** 0.7.0, the catalog app and TrueNAS's own SMB share, on TrueNAS SCALE 25.10.8 in a VM through the API calls behind the screens; the YAML on 0.6.3. Not tested: the web screens, Windows, macOS and Roon clients, a real Plex scan, a kernel NFS mount of the app's export, a TrueNAS restart with the catalog app, an update through the catalog. [Record](../notes/install-tests.md#truenas-scale).

**Not walked since 0.7.0** (checked on 7 Dec 2026): the catalog app and the YAML have not been run on TrueNAS since 0.7.0. The catalog's listing was looked up on 7 Dec 2026 (not installed): the community train lists sacdfs app version 0.7.2 (chart 1.0.5), so the listed app trails the current release. Read the line above as the last time, not as a check of the current release.

## What you need

- TrueNAS SCALE 24.10 or later, and a login to its web page.
- The path of the dataset (TrueNAS's name for a storage folder) that holds your SACD images, for example `/mnt/pool/music`.
- Your network, for who may use NFS: your NAS's address with the last number replaced by `0/24`.

## Install from the Apps screen

1. **Find the dataset's path.** In Datasets, click the dataset that holds your images; the path is shown (for example `/mnt/pool/music`). *You should see* a path starting `/mnt/`.
2. **Find the app.** Apps, Discover Apps, search `sacdfs`. *You should see* sacdfs, train `community`. Click it, then Install.
3. **Fill in the form.**
   - **Images Storage:** Type **Host Path**, and the path from step 1. Leave the cache on its ixVolume.
   - **SMB Access:** a user and a password, or guests without one (everyone on your network; Windows 11 refuses that). With a user, set **SMB User** and **SMB Password**.
   - **NFS Clients:** your network, or `*` to allow every host on purpose. The app does not start with this empty while its NFS export is on.
   - **An app from 0.11 or earlier** that had no SMB user was open to everyone. When you update it, choose under **SMB Access**, and set the NFS clients.
   - An older form has no **SMB Access:** set a user and a password, or add the environment variable `SMB_GUEST` with the value `1` for guests.
   - **SMB Port** and **NFS Port:** set **10445** and **12049**, the ports the rest of this guide uses (the form suggests 30602 and 30603; any free port works if you mount with it).
4. **Install.** *You should see* the app turn **Running** within about 15 seconds.

The form has no Formats option: for DSF only (Roon, MPD), use the YAML below.

## Or: install with YAML

1. **Find the dataset's path,** as above.
2. **Open the custom app form.** Apps, Discover Apps, Custom App, **Install via YAML**. Name the app `sacdfs`.
3. **Paste the file.** Change the `/mnt/pool/music` line to your path, `change-me` to a password of your own (the SMB login for `music`), and `192.0.2.0/24` to your network.

   ```yaml
   services:
     sacdfs:
       # facts:release repo=dsd-toolbox/sacdfs fmt='image: ghcr.io/dsd-toolbox/sacdfs:{version}'
       image: ghcr.io/dsd-toolbox/sacdfs:0.12.1
       # /facts
       restart: unless-stopped
       devices:
         - /dev/fuse
       cap_drop:                    # only the capabilities it needs (docs/deployment.md#privileges)
         - ALL
       cap_add:
         - SYS_ADMIN
         - DAC_OVERRIDE
         - DAC_READ_SEARCH
         - SETUID
         - SETGID
         - NET_BIND_SERVICE
         - SETPCAP
       security_opt:
         - no-new-privileges:true
         - apparmor=unconfined
       ports:
         - "10445:445"
         - "12049:2049"
       volumes:
         - /mnt/pool/music:/images:ro
         - sacdfs-cache:/cache
       environment:
         SACDFS_FLATTEN: "1"
         SMB_USER: music
         SMB_PASSWORD: change-me
         NFS_CLIENTS: 192.0.2.0/24
       healthcheck:
         test: ["CMD", "/usr/local/bin/healthcheck.sh"]
         interval: 30s
         timeout: 10s
         start_period: 300s
   volumes:
     sacdfs-cache:
   ```

   The images are mounted read-only; sacdfs never writes to them. TrueNAS's own SMB and NFS hold ports 445 and 2049, so this app's shares are on **10445** (SMB) and **12049** (NFS).
4. **Save.** *You should see* the app turn **Running** within about 10 seconds.
5. **Stop it** when you need to with the app's Stop button: stop and start take about 2 seconds. [Why not a forced kill](docker-podman.md#update).

## Share through TrueNAS's own SMB (port 445)

Windows drive mapping, Roon's "Add network share" and the SMB storage of other TrueNAS apps (Plex) have no port field: they need SMB on port 445, which TrueNAS's own SMB service holds. Instead of the app's share on 10445, sacdfs can show its files in a dataset, and TrueNAS shares that dataset on 445 like any other. No network changes. About 10 more minutes.

1. **Make an empty dataset.** Datasets, Add Dataset, name `sacdfs`, preset **Generic**. *You should see* `/mnt/pool/sacdfs`.
2. **Share it, before sacdfs runs.** Shares, SMB, Add: path `/mnt/pool/sacdfs`, name `sacd`, **Export Read Only** on; under Advanced Options turn on **Use Apple-style Character Encoding** (track titles with `:` or `?` then keep their names). Turn the SMB service on if asked. TrueNAS refuses to save a share whose dataset holds a running sacdfs mount ("child mount is not a ZFS dataset"): to edit the share later, stop the sacdfs app first.
3. **Give SMB a user,** if you have none: Credentials, Users, Add, with SMB access.
4. **Install sacdfs with YAML,** as above, with these changes: no `ports`, `SMB: "0"`, and the dataset bound over `/srv` with shared propagation. The catalog app's form doesn't offer this yet.

   ```yaml
   services:
     sacdfs:
       # facts:release repo=dsd-toolbox/sacdfs fmt='image: ghcr.io/dsd-toolbox/sacdfs:{version}'
       image: ghcr.io/dsd-toolbox/sacdfs:0.12.1
       # /facts
       restart: unless-stopped
       devices:
         - /dev/fuse
       cap_drop:
         - ALL
       cap_add:
         - SYS_ADMIN
         - DAC_OVERRIDE
         - DAC_READ_SEARCH
         - SETPCAP
       security_opt:
         - no-new-privileges:true
         - apparmor=unconfined
       ports:
         - "12049:2049"
       volumes:
         - /mnt/pool/music:/images:ro
         - sacdfs-cache:/cache
         - type: bind
           source: /mnt/pool/sacdfs
           target: /srv
           bind:
             propagation: rshared
       environment:
         SACDFS_FLATTEN: "1"
         SMB: "0"
         NFS_CLIENTS: 192.0.2.0/24
       healthcheck:
         test: ["CMD", "/usr/local/bin/healthcheck.sh"]
         interval: 30s
         timeout: 10s
         start_period: 300s
   volumes:
     sacdfs-cache:
   ```

   *You should see* the app **Running**, and in Datasets nothing new: the files are in the folder `sacd` of `/mnt/pool/sacdfs`.
5. **Connect on port 445.** Windows: map `\\nas\sacd`; Roon: Add network share, `\\nas\sacd\sacd`; macOS: `smb://nas/sacd`. Log in as the user of step 3. The discs are in the folder `sacd`.

- **NFS:** TrueNAS's own NFS cannot export the mount (the kernel's NFS server needs options TrueNAS doesn't set), so NFS stays on the app, on 12049. Leave out `DAC_READ_SEARCH`, the NFS port and set `NFS: "0"` if nothing uses NFS.
- **Other apps on the same NAS:** a catalog app (Plex) reads it through its **SMB share** storage type: server = the NAS's own address, path `sacd`, the user of step 3, read-only; the discs are then in the folder `sacd` of that storage's mount path. Don't give a catalog app the dataset as a Host Path: the form binds it without `rslave`, so the app keeps an empty or dead folder after sacdfs restarts or starts later. A custom (YAML) app can bind it with `rslave`: [deployment guide](../deployment.md#players-on-the-same-host-no-smb-hop).
- **At boot**, TrueNAS's SMB starts before the apps. Until sacdfs has mounted (seconds), the folder `sacd` refuses access, so a player scanning then sees an error, not an empty library (since 0.7.1; 0.7.0 and earlier show an empty folder).

## Check it worked

Open the app's Logs. *You should see* the number of image files, `mounted`, the SMB share and `NFS SERVER INITIALIZED`. Then mount it from a computer, naming the ports: [linux-client.md](linux-client.md#on-other-ports) (Windows: `net use ... /TCPPORT:10445`; macOS: see the [deployment guide](../deployment.md#truenas-scale)). Open a folder and play a DSF or WAV file.

## Update

- **Catalog app:** the Apps screen offers an update some time after each release, through the catalog's own update process. Apply it there.
- **YAML app:** change the `image:` line to the new release and save.
- **Own SMB share (port 445):** the same, in the YAML of that app. The dataset and the share stay.

## Remove

In Apps, open `sacdfs`, Stop, then Delete (choose whether to remove its cache volume). If you made the port-445 share, delete the SMB share in Shares first, then the `sacdfs` dataset. Your images dataset stays.

## If something goes wrong

- **You see:** the app stays **Deploying** or turns **Stopped**. **Do this:** open its Logs. A wrong path in the YAML (step 3) is the usual cause: fix the `/mnt/...` line and save again.
- **You see:** the share is empty. **Do this:** the dataset path is wrong or holds no `.iso` files, or the images are in a folder the app can't read. Check step 1 and the dataset's permissions.
- **You see:** clients can't connect. **Do this:** name the ports 10445 and 12049 when you mount ([linux-client.md](linux-client.md#on-other-ports)), and check `NFS_CLIENTS` covers the client's address.

## Details

### Options and reasons

- **Settings:** `sacdfs-cache` keeps the seek index across updates (a few MB). The default cache (`SACDFS_CACHE_MB`: 32 MiB, or 16 under a memory limit below 256 MiB) suits a NAS; leave it out. `NFS_CLIENTS` takes one address (`192.0.2.15`), a network (`192.0.2.0/24`), a comma-separated list of them, or `*`. For Roon or MPD add `SACDFS_FORMATS: dsf` (see your server's guide). Every setting: [deployment guide](../deployment.md#truenas-scale).
- **Catalog app:** what is in this repository and what the listed app differs in: [store-apps.md](store-apps.md#truenas-the-catalog-app).
- **Players on the same NAS, without SMB:** a player installed as a custom app (Navidrome, Jellyfin, ...) can read sacdfs's mount directly: give sacdfs a dataset of its own (for example `pool/apps/sacdfs-mnt`) bound over `/srv` with `rshared`, and bind it into the player with `ro,rslave`; the library is then `/music/sacd`. The YAML, what happens on a restart and what to avoid (catalog apps can't set `rslave`) are in the [deployment guide](../deployment.md#players-on-the-same-host-no-smb-hop). Roon on the same NAS: [roon.md](roon.md).

### More problems

- **Harmless log lines:** a few NFS-Ganesha `CRIT` lines about D-Bus and `Cannot register NFS V4 on UDP`, and Samba's `parse_dfs_path_strict: Hostname <address> is not ours.` (logged when a client connects by IP address instead of by name).
- **Another app on the same NAS can mount sacdfs through TrueNAS's "SMB share" (`cifs`) storage type on port 445 only:** that type has no port field, so it can't reach 10445. Use [TrueNAS's own SMB share](#share-through-truenass-own-smb-port-445) of sacdfs's dataset.

## See also

- [Install guide](README.md)
- [App stores](store-apps.md)
- [Deployment reference](../deployment.md)
- [Beta testing](../beta-testing.md)

Part of the [DSD Toolbox](https://github.com/dsd-toolbox/dsd-toolbox).
