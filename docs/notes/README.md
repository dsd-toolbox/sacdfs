[sacdfs](../../README.md) › [Documentation](../README.md) › Notes

# Notes

These are the project's engineering records, kept for maintainers. They are not user documentation.

## The notes

- [Maintaining sacdfs](maintaining.md): issue labels, claiming work and the CI design
- [Install test records](install-tests.md): what each install guide was checked on, by version and system
- [Store submissions](store-submissions.md): the Unraid template and the TrueNAS catalog app, with what was checked for each release
- [Client tests](client-tests.md): the per-release client test logs behind the clients page
- [Trace replay](trace-replay.md): replaying a read trace against a mount, and the recorded sessions kept as fixtures
- [Performance measurements](performance-measurements.md): the measurements behind the figures on the performance page, by release
- [Release test results](test-results.md): the results of the release test plan for 0.4.1-rc.2 to 0.7.2
- [Deployment measurements](deployment-measurements.md): memory, sizing, same-host and client-mount measurements behind the deployment page
- [Starting playback on a slow CPU](slow-cpu-playback.md): the measurements behind the start-up changes for slow CPUs
- [What a listing costs over SMB](samba-listing-cost.md): the Samba request counts and the directory-lease study
- [Soak memory steps](soak-memory-steps.md): why the soak judges resident plus swapped memory
- [PCM converter history](pcm-converter-history.md): the decision to use scarletbook-pcm and the comparison with the converter it replaced
- [NFS upstream](nfs-upstream.md): the vendored NFS protocol layer compared with nfs3_server, and why it stays
- [Design history](design-history.md): the history and measurements cut from the design page
- [Verifying speculative readings](speculation-verify.md): the counter and the measurement behind the question of verifying in the background

## See also

- [Documentation index](../README.md)
- [Design](../design.md)
- [Development](../development.md)

Part of the [DSD Toolbox](https://github.com/dsd-toolbox/dsd-toolbox).
