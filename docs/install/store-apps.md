[sacdfs](../../README.md) › [Documentation](../README.md) › [Install](README.md) › Unraid and TrueNAS app-store entries

# Unraid and TrueNAS app-store entries

sacdfs has a TrueNAS catalog app and an Unraid Community Applications template in the repository. The TrueNAS app is listed in the community train of the TrueNAS apps catalog; the Unraid template is not listed yet, so on Unraid you copy the template file in by hand.

**Tested:** 0.7.0, the TrueNAS catalog app, installed on TrueNAS SCALE 25.10.8 in a VM through the API calls behind the Apps screen; the stores' own catalog tooling and a TrueNAS install on 0.6.4; the Unraid template's container under rootless Podman on 0.6.3. Not tested: the template on Unraid, the Unraid listing, the TrueNAS web form, updates through the catalog. [Records](../notes/store-submissions.md).

**Not walked since 0.7.0** (checked on 7 Dec 2026): the TrueNAS catalog's listing was looked up that day (not installed): the community train lists app version 0.7.2 (chart 1.0.5). The Unraid template is not listed.

## TrueNAS: the catalog app

Install it from the catalog, not from the repository's folder: TrueNAS installs catalog apps only from its catalog. Apps, Discover Apps, search `sacdfs` ([guide](truenas-scale.md#install-from-the-apps-screen)). New sacdfs releases reach the listed app through the catalog's own update process, so it can trail a release.

The listed app's form has SMB and NFS ports that default to 30602 and 30603, and no Formats or One Folder Per Disc options. For those, use "Install via YAML" ([guide](truenas-scale.md#or-install-with-yaml)). Three options of the repository's copy are not in the listed app yet: **Mount Folder** (binds a dataset over `/srv`, so TrueNAS's own SMB share can serve sacdfs's files on port 445; [guide](truenas-scale.md#share-through-truenass-own-smb-port-445)), **SMB Share From The App** and **NFS Export From The App**. The app's definition is in [deploy/truenas/sacdfs/](../../deploy/truenas/sacdfs/).

## Unraid: install from the template file

The template is [deploy/unraid/sacdfs.xml](../../deploy/unraid/sacdfs.xml). Copy it into Unraid's user templates, then Docker, Add Container, pick `sacdfs`: the steps are in [unraid.md](unraid.md), untested on Unraid. The template does not make the container privileged. It passes the device and capabilities in **Extra Parameters** (`--device=/dev/fuse --cap-drop=ALL --cap-add=SYS_ADMIN --cap-add=DAC_OVERRIDE --cap-add=DAC_READ_SEARCH --cap-add=SETUID --cap-add=SETGID --cap-add=NET_BIND_SERVICE --cap-add=SETPCAP --security-opt no-new-privileges:true --security-opt apparmor=unconfined`), plus a 30 second stop timeout and the health check. If you edit that field, keep those.

## What both run

The same published image as [deploy/nas-compose.yaml](../../deploy/nas-compose.yaml), named by its release tag, with the FUSE device, all capabilities dropped but the seven the programs need ([why each one](../deployment.md#privileges)), no new privileges, AppArmor unconfined, SMB on port 10445 and NFS on 12049 (the NAS's own services hold 445 and 2049; the listed TrueNAS app suggests 30602 and 30603 instead), the images mounted read-only at `/images`, and the index cache at `/cache`. Every setting is in the [deployment guide](../deployment.md).

Reports are welcome through the [NAS test report form](https://github.com/dsd-toolbox/sacdfs/issues/new?template=nas-test-report.yml). The submission record, with what was checked for each release: [store submissions](../notes/store-submissions.md).

## See also

- [TrueNAS SCALE](truenas-scale.md)
- [Unraid](unraid.md)
- [Deployment reference](../deployment.md)

Part of the [DSD Toolbox](https://github.com/dsd-toolbox/dsd-toolbox).
