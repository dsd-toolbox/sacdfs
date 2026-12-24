[sacdfs](../../README.md) › [Documentation](../README.md) › Release quality comparison

# Release quality comparison

Every release from 0.9.0 on publishes `docs/quality/<version>.md`, which measures the WAV view
of that release against the previous one.

- [0.9.0](0.9.0.md): `precise` becomes the default filter
- [0.10.0](0.10.0.md): converter unchanged; not measured
- [0.10.1](0.10.1.md): converter unchanged; not measured
- [0.11.0](0.11.0.md): the upsampled view measured for the first time; both builds equal
- [0.11.1](0.11.1.md): dsd-upsample 0.1.0 to 0.2.0; the upsampled view measured, both builds equal
- [0.12.0](0.12.0.md): converters unchanged; the upsampled view measured with the Rust dsd-measure, both builds equal

The WAV view is measured with [dsd-measure](https://github.com/dsd-toolbox/dsd-measure) 0.1.2
(commit 3eaec2d, pinned in [suites/sacdfs.toml](../../suites/sacdfs.toml)): the same synthetic
DSD64 signals go through the converter of the new build and of the previous release's tag, at
every output rate, and the table gives SINAD and THD+N of a 1 kHz tone at 0 dB SACD, the noise
floor from 20 Hz to 20 kHz, alias rejection (88.2 and 176.4 kHz only) and a null test against
the previous release on the suite's multitone signal. The converter is the code behind the WAV
files (`sacdfs::pcm`, through the example `dsf_to_wav`): the mount adds the header, tags and
frame cache and leaves the samples as they are, which the release test plan checks against the
mount. DSF, DFF and ISO output is not measured: it is passed through bit for bit, which the
test suite checks. The figures are what the suite reads; they make no claim about audibility.
A change of 0.01 dB or more, or a null that is no longer identical, is flagged, and a
regression blocks the release unless it is accepted and recorded in that version's page and its
CHANGELOG entry.

> **Status, 23 Dec 2026:** the Python dsd-measure is retired and nothing here installs it. `scripts/quality-upsample.sh` builds the Rust dsd-measure from a pinned commit and runs the suite with `source = "dsd64"` devices; it stops until that commit is pinned. The figures of the released pages below are from the retired tool (0.1.2); the Rust level figures read 3.01 dB higher, the others are unchanged. Until the Rust figures are measured, the quality figures of a release are missing and a release waits for them.

## The upsampled view

The DSD128, DSD256 and DSD512 files of `--upsample` are made by a separate converter, the `dsd-upsample`
engine, and have a suite of their own, [suites/sacdfs-upsample.toml](../../suites/sacdfs-upsample.toml),
with the same pinned dsd-measure. The example `dsf_upsample` runs the engine's file conversion
with the view's options, which the test suite holds the view's files to byte for byte. dsd-measure
has no device class that is fed DSD and returns DSD, so the suite's devices use `source = "dsd64"` and
(a `source = "dsd64"` device) first makes each test signal into DSD64 with dsd-measure's
reference modulator; the figures (SINAD and THD of a 1 kHz tone at 0 dB SACD, A-weighted noise
floor and dynamic range) include that DSD64 stage and compare two builds on equal input. They
are not absolute figures of the upsampling step. A change of 0.1 dB or more between the previous
release and the candidate is flagged.

`scripts/quality-upsample.sh PREVIOUS_TAG` builds both examples, runs the suite and prints the
figures; it runs on a dedicated test machine, not on a small host. [0.11.0](0.11.0.md) carries
the first figures (0.10.0 to 0.10.4 all used dsd-upsample 0.1.0, so old and new were equal
there), and [0.11.1](0.11.1.md) measures the bump to dsd-upsample 0.2.0. dsd-measure stays at 0.1.2:
0.1.3 gives figures that differ by up to 0.17 dB (see the 0.11.0 page).

## When the converter did not change

If the converter's path is byte for byte the same as in the previous release's tag, the page may
say so instead of carrying a table: the page names the two tags and shows the empty result of
`git diff --stat <previous tag> <tag> -- src/pcm.rs examples/dsf_to_wav.rs`, and lists any change
of a dependency that the converter uses (`cargo tree -p dsd2pcm`). The same synthetic signals through
identical code give identical output, so a measurement would only repeat the previous page. If the
converter or one of its dependencies did change, the measurement above is required; a release
that cannot be measured is not published until it is, or until the owner changes this rule.

## See also

- [PCM quality](../pcm-quality.md): the targets and how they are tested
- [Performance](../performance.md): throughput by release

Part of the [DSD Toolbox](https://github.com/dsd-toolbox/dsd-toolbox).
