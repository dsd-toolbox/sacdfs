[sacdfs](../../README.md) › [Documentation](../README.md) › [Install](README.md) › TrueNAS SCALE: install sacdfs

# TrueNAS SCALE: install sacdfs

On TrueNAS SCALE, sacdfs is an app. It shows your SACD images (`.iso` files) as DSF and WAV
tracks and shares them over SMB and NFS. About 10 minutes.

**Tested:** 0.7.0, on TrueNAS SCALE 25.10 in a virtual machine: the catalog app, and the share on port 445 with a Linux SMB client and the Plex app. The YAML was last run on 0.6.3. Later releases were not run on TrueNAS by us, and the web screens, Windows and Roon were never part of the test.

The app in the TrueNAS catalog is updated by the catalog's own process, so it can be older
than the newest sacdfs release.

## What you need

- TrueNAS SCALE 24.10 or later, and a login to its web page.
- The path of the dataset that holds your images, for example `/mnt/pool/music`. In Datasets,
  click the dataset to see its path.
- Your network's range, for NFS: the NAS's address with the last number replaced by `0/24`.

## Install from the Apps screen

1. **Find the app.** Apps, Discover Apps, search `sacdfs`. Click it, then Install.
2. **Fill in the form.**
   - **Images Storage:** type Host Path, and the path of your dataset.
   - **SMB Access:** a user and a password. (Access without a login is possible, but
     Windows 11 refuses such shares.)
   - **NFS Clients:** your network's range. The app does not start while this is empty.
   - **SMB Port** and **NFS Port:** `10445` and `12049`, the ports this documentation uses.
     TrueNAS's own file sharing holds 445 and 2049.
3. **Install.** *You should see* the app turn **Running** within about 15 seconds.

The form has no setting for the formats. To show DSF files only, which music servers that
scan the library need, install with YAML.

## Or: install with YAML

1. Apps, Discover Apps, Custom App, **Install via YAML**. Name the app `sacdfs`.
2. Paste this. Change `/mnt/pool/music` to your path, `change-me` to a password of your own,
   and `192.0.2.0/24` to your network's range.

   ```yaml
   services:
     sacdfs:
       # facts:release repo=dsd-toolbox/sacdfs fmt='image: ghcr.io/dsd-toolbox/sacdfs:{version}'
       image: ghcr.io/dsd-toolbox/sacdfs:0.13.0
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

3. **Save.** *You should see* the app turn **Running** within about 10 seconds.

Any setting of [the container](../deployment.md#settings) can go under `environment`, for
example `SACDFS_FORMATS: dsf`.

## Check it worked

Open the app's Logs. *You should see* the number of image files, `mounted`, and
`NFS SERVER INITIALIZED`. Then connect from a computer, with the ports 10445 and 12049:
[mounting the shares on clients](../deployment.md#mounting-the-shares-on-clients).

## Share through TrueNAS's own SMB (port 445)

Windows drive mapping, Roon's "Add network share" and the SMB storage of other TrueNAS apps
cannot name a port. They need SMB on port 445, which TrueNAS's own SMB service holds. So let
sacdfs put its tracks into a dataset, and let TrueNAS share that dataset.

1. **Make an empty dataset.** Datasets, Add Dataset, name `sacdfs`, preset Generic. Its path
   is then `/mnt/pool/sacdfs`.
2. **Share it before sacdfs runs.** Shares, SMB, Add: path `/mnt/pool/sacdfs`, name `sacd`,
   **Export Read Only** on. Under Advanced Options turn on **Use Apple-style Character
   Encoding**, so that titles with `:` or `?` keep their names. TrueNAS cannot save a share
   while sacdfs is mounted in its dataset: to change the share later, stop the app first.
3. **Give SMB a user** if you have none: Credentials, Users, Add, with SMB access.
4. **Install sacdfs with YAML** as above, but put these four parts (`cap_add`, `ports`,
   `volumes`, `environment`) in place of the ones there:

   ```yaml
       cap_add:
         - SYS_ADMIN
         - DAC_OVERRIDE
         - DAC_READ_SEARCH
         - SETPCAP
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
   ```

   *You should see* the app **Running**. The tracks are in the folder `sacd` of
   `/mnt/pool/sacdfs`.
5. **Connect on port 445.** Windows: `\\nas\sacd`. Roon: Add network share, `\\nas\sacd\sacd`.
   macOS: `smb://nas/sacd`. `nas` stands for the name or address of your NAS. Log in as the
   user of step 3.

- TrueNAS's own NFS service cannot share this folder. NFS stays on the app, on port 12049.
- Another TrueNAS app, such as Plex, reaches the tracks through its **SMB share** storage
  type: server = the NAS's address, path `sacd`, the user of step 3. Do not give a catalog
  app the dataset as a Host Path: it would keep an empty folder after sacdfs restarts.
- While sacdfs is not mounted, for example for some seconds after a boot, the folder `sacd`
  refuses access. A player that scans then gets an error, not an empty library.

## Update

- **Catalog app:** the Apps screen offers the update when the catalog has it.
- **YAML app:** change the number in the `image:` line and save.

## Remove

In Apps, open `sacdfs`, Stop, then Delete. If you made the share on port 445, delete the SMB
share first, then the dataset `sacdfs`. Your images stay.

## If something goes wrong

- **The app stays Deploying or turns Stopped.** Open its Logs. Usually the path of the images
  is wrong, or the SMB user or the NFS clients are not set.
- **The share is empty.** The dataset holds no `.iso` files, or the app cannot read it.
- **Clients cannot connect.** Name the ports 10445 and 12049 when you mount, and check that
  **NFS Clients** covers the client's address.
- **Anything else:** [troubleshooting](../troubleshooting.md).

## See also

- [The container](../deployment.md)
- [Players](../clients.md)
- [Install guide](README.md)

Part of the [DSD Toolbox](https://github.com/dsd-toolbox/dsd-toolbox).
