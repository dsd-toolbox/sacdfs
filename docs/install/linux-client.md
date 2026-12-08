[sacdfs](../../README.md) › [Documentation](../README.md) › [Install](README.md) › Linux: mount the sacdfs shares

# Linux: mount the sacdfs shares

This connects a Linux computer to a sacdfs server over NFS or SMB, so your player sees the discs
as a normal folder. About 5 minutes.

**Tested:** 0.6.0, on Fedora 45: NFS 4.2 and SMB 3.1.1 mounted by hand; the `/etc/fstab` lines, other ports and an SMB user on 0.4.0. Not tested: `x-systemd.automount` with NFS, distributions other than Fedora as clients. [Record](../notes/install-tests.md#linux-client-mounts).

## What you need

- A running sacdfs server that shares the discs over SMB or NFS: [Docker or Podman](docker-podman.md), or your NAS's guide.
- The server's name or address. Below it is `nas`: replace it with yours.
- A terminal on the Linux computer, and `sudo` rights.

## Steps

1. **Install the mount tools.** Fedora or RHEL:

   <!-- docs-run: setup="dnf -y -q install sudo tar iproute wget less && echo assumeyes=True >> /etc/dnf/dnf.conf && mkdir -p /volume1/music /etc/systemd/system" -->
   ```sh
   sudo dnf install nfs-utils cifs-utils
   ```

   Debian or Ubuntu:

   <!-- docs-run: group=deb-linux-client image=debian setup="apt-get update -qq && apt-get install -y -qq sudo curl ca-certificates && echo 'APT::Get::Assume-Yes \"true\";' > /etc/apt/apt.conf.d/90yes" -->
   ```sh
   sudo apt install nfs-common cifs-utils
   ```

2. **Make an empty folder to mount on.**

   <!-- docs-run: -->
   ```sh
   sudo mkdir -p /mnt/sacd
   ```

3. **Mount the share.** Use NFS (the first line) or SMB (the second). One is enough.

   <!-- docs-run: skip="needs the reader's own SACD images or a running mount, which the docs-run container does not have" -->
   ```sh
   sudo mount -t nfs4 -o ro,vers=4.2 nas:/sacd /mnt/sacd
   sudo mount -t cifs //nas/sacd /mnt/sacd -o ro,guest,vers=3.1.1
   ```

   *You should see* nothing: the prompt comes back. Three cases need another line:

   - The server has a user name and password (`SMB_USER`): use [a password file](#a-password-for-smb) instead of `guest`.
   - The server uses other ports, as a NAS's container does: add [the ports](#on-other-ports).
   - A music player scans the share, or you copy from it: add `,rsize=262144` to the SMB options. A scan
     then costs the server about a seventh of the work, and copies are faster ([why](../deployment.md#linux)).

4. **To mount at every start,** add **one** of these lines to the end of `/etc/fstab` (open it with
   `sudo nano /etc/fstab`), then type `sudo systemctl daemon-reload && sudo mount -a`:

   ```text
   nas:/sacd   /mnt/sacd  nfs4  ro,vers=4.2,_netdev,nofail  0 0
   //nas/sacd  /mnt/sacd  cifs  ro,guest,vers=3.1.1,_netdev,nofail,x-systemd.automount  0 0
   ```

   *You should see* nothing from `mount -a`. `_netdev` waits for the network, `nofail` lets the
   computer start when the server is down, and `x-systemd.automount` mounts the share the first
   time something opens it.

## Check it worked

<!-- docs-run: skip="needs the reader's own SACD images or a running mount, which the docs-run container does not have" -->
```sh
findmnt /mnt/sacd
ls /mnt/sacd
```

*You should see* `nfs4` or `cifs` and `ro` from `findmnt`, and one folder per disc from `ls`. Open
a `.dsf` or `.wav` file in your player.

## Update

Nothing to update on this computer: the mount tools come with the system's own updates. After
the server is upgraded or restarted, a Linux client carries on by itself.

## Remove

<!-- docs-run: skip="needs the reader's own SACD images or a running mount, which the docs-run container does not have" -->
```sh
sudo umount /mnt/sacd
sudo rmdir /mnt/sacd
```

If you added a line to `/etc/fstab` in step 4, delete it. If you made a password file, delete
that too (`sudo rm /root/.sacd-smb`).

## If something goes wrong

- **You see** `mount: ... bad option` or `wrong fs type`. **Do this:** the tools of step 1 are missing.
  Install them.
- **You see** `Connection refused` or `No route to host`, or the command waits a long time.
  **Do this:** the server isn't running, or the name is wrong. Try the server's address in place of
  its name, and check that the server is up ([Docker or Podman, step 3](docker-podman.md#steps)).
  If the server uses other ports, see [on other ports](#on-other-ports).
- **You see** `Permission denied` (SMB). **Do this:** the server has a user name and password. Use
  [a password file](#a-password-for-smb).
- **You see** `could not connect to ::1` when you mount SMB on the server's own computer, and the
  mount then works. **Do this:** nothing. The client tries IPv6 first.

## Details

### A password for SMB

If the server has an `SMB_USER`, keep the password in a file only root can read:

<!-- docs-run: skip="needs the reader's own SACD images or a running mount, which the docs-run container does not have" -->
```sh
sudoedit /root/.sacd-smb
```

In the editor, type these two lines with the server's `SMB_USER` and `SMB_PASSWORD` after the `=` signs, then save and close:

```text
username=music
password=PASSWORD-OF-THE-SERVER
```

Then keep the file private and mount with it:

<!-- docs-run: skip="needs the reader's own SACD images or a running mount, which the docs-run container does not have" -->
```sh
sudo chmod 600 /root/.sacd-smb
sudo mount -t cifs //nas/sacd /mnt/sacd -o ro,credentials=/root/.sacd-smb,vers=3.1.1
```

In `/etc/fstab`, replace `guest` with `credentials=/root/.sacd-smb`.

### On other ports

If the server publishes other ports (as on [TrueNAS](truenas-scale.md), or with the Compose file the NAS guides use), add them. Leave out `credentials=...` and write `guest` if the server has no SMB user:

<!-- docs-run: skip="needs the reader's own SACD images or a running mount, which the docs-run container does not have" -->
```sh
sudo mount -t nfs4 -o ro,vers=4.2,port=12049 nas:/sacd /mnt/sacd
sudo mount -t cifs //nas/sacd /mnt/sacd -o ro,credentials=/root/.sacd-smb,vers=3.1.1,port=10445
```

More about clients on other systems: [deployment guide](../deployment.md#mounting-the-shares-on-clients).

## See also

- [Docker or Podman](docker-podman.md)
- [Deployment: mounting the shares](../deployment.md#mounting-the-shares-on-clients)
- [Clients](../clients.md)

Part of the [DSD Toolbox](https://github.com/dsd-toolbox/dsd-toolbox).
