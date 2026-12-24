[sacdfs](../README.md) › [Documentation](README.md) › Limits

# Limits

What sacdfs does not do, and how it behaves at the edges.

- Read-only: nothing on the mount can be written, renamed or deleted.
- Runs on Linux, on Windows 10 and 11 x64 ([windows.md](install/windows.md)) and on macOS,
  where it mounts through the Mac's own NFS client ([macos.md](install/macos.md)). Other
  systems read the files over SMB or NFS from a NAS or Linux computer that runs sacdfs
  ([deployment](deployment.md)). The builds are listed under
  [Platforms](../README.md#platforms).
- DSF and WAV output only: no DSDIFF (DFF), no FLAC, no DoP, no 44.1/48 kHz or 16-bit PCM.
- The upsampled view (`--upsample`) has no WAV files and no multichannel folders, and is only
  for stereo areas. It works on Linux x86-64 and aarch64, on macOS and on Windows x86-64 ([layout](layout.md#the-upsampled-view---upsample)).
- No tag editing: tags come from the disc, and `--tags` overrides them from files you write or
  fetch ([tags](tags.md)).
- New or removed images and sidecar files show up without a remount, within a few seconds
  (a folder is read again when its modification time in `SOURCE` changes). A new image
  inside a folder that was a single image's chain under `--flatten` needs a remount.
- A DSF file's header read decodes the track's first quarter second or so (a WAV file's
  decodes nothing); a program that reads every audio file (fingerprinting, loudness scans)
  converts every WAV file, so use `--format dsf` for those.
- A damaged image shows up as missing directories or files, filled audio (with a warning in
  the log) or an I/O error on one file. It never stops the mount.
- A disc whose first master table of contents copy (sector 510) is unusable is served from its
  second or third copy, with a warning in the log. Damage behind an intact signature (area pointers,
  the version field) is not repaired; a disc with no usable copy is not shown
  ([damaged images](user-guide.md#images-that-change-and-damaged-images)).

## See also

- [What the mount shows](layout.md)
- [Options](options.md)
- [Platforms](../README.md#platforms)

Part of the [DSD Toolbox](https://github.com/dsd-toolbox/dsd-toolbox).
