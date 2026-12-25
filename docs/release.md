[sacdfs](../README.md) › [Documentation](README.md) › Releasing

# Releasing

How a sacdfs release is made, from the checks before the tag to the assets after it. The
process shared by the DSD Toolbox projects is in its
[CI/CD guide](https://github.com/dsd-toolbox/dsd-toolbox/blob/main/docs/ci-cd.md).

## Steps

A maintainer tags the release; the workflow `.github/workflows/release.yml` then builds, tests and
publishes it. A release candidate's tag (`vX.Y.Z-rcN` or `vX.Y.Z-rc.N`) does not start it: a candidate is
tested by the gate and by the dry run (step 3), and nothing of it is published. Version tags (`v*`) are immutable, so a tag that went wrong is followed by a new
version, never moved.

The tests of step 2 are run on the project's own hardware, because they need real
discs, NAS systems and real players, which CI does not have. Their results go into
[clients](clients.md), the "Tested" line of each install guide and the release notes.

0. **Tell the users,** when the version changes something they have to prepare for (an option, a file
   name, a tag, a format, an upgrade that takes a step): open an issue "Preparing for X.Y.Z" when the first
   candidate is there. It says what changes, what to do, what to test, how to get the candidate (start a dry run on its commit, as in step 3, and link that run), and until when
   an answer counts for this version. [Before a new version](beta-testing.md#before-a-new-version) points there.
1. **Before:** `main` is green, the scarletbook pin is the one meant for the release, and
   the docs describe the release (README, docs/).
2. **Test:** run the [release test plan](test-plan.md) on a release candidate (a tag
   with `-rc` in its version): its client, protocol, upgrade, performance and soak checks. Its
   [exit criteria](test-plan.md#exit-criteria) decide whether the final version is tagged. Also
   follow the install guides ([Windows](install/windows.md), [macOS](install/macos.md),
   [TrueNAS](install/truenas-scale.md), [store apps](install/store-apps.md)) on the candidate.
   A guide's "Tested" line is changed only to a version the guide was followed on. The
   release notes list each of the four under `### Install guides` in CHANGELOG.md, one bullet
   each: `- Windows: walked on X.Y.Z-rc.N, YYYY-MM-DD` or `- Windows: not walked, last on
   A.B.C` (the names are Windows, macOS, TrueNAS, Store apps). `scripts/check-release-pages.py`
   fails the release pull request when the list is missing, a guide is missing from it, or a
   bullet and the guide's "Tested" line name different versions.
3. **Dry run:** on the `main` commit that will be tagged, run the workflow by hand: Actions,
   "release", "Run workflow" (or `gh workflow run release.yml -R dsd-toolbox/sacdfs --ref main`).
   It builds and tests every archive, package and the image, runs the container share test, and
   publishes nothing; its summary lists the assets and checksums a tag would publish. Pull
   requests that change the release files run it too.
   A pull request builds the Windows zip only when platform-specific code changes, so this run is the
   check of it before the tag. The macOS archives are built on the tag and follow the release (below).
   A red job blocks the tag. Put the
   link to the run in the release notes.
4. **Release pull request:** bump `version` in `Cargo.toml` (and `Cargo.lock`, with
   `cargo update -p sacdfs --offline`; the same in `winfsp/` and `fuzz/`, which have their own
   lock files), and rename `## [Unreleased]` in CHANGELOG.md to
   `## [X.Y.Z] - YYYY-MM-DD`, with a new empty `## [Unreleased]` above it. That section
   becomes the release notes. At the end of the file, point `[Unreleased]` at
   `compare/vX.Y.Z...HEAD` and add `[X.Y.Z]: .../compare/v<previous>...vX.Y.Z`, so every
   heading links to its changes. Date the heading with the day the tag will be pushed (UTC).
   In the same pull request, point the install instructions at the new version: the guides
   in `docs/install/`, `deploy/nas-compose.yaml`, the Unraid template
   (`deploy/unraid/sacdfs.xml`, `<Repository>`) and the TrueNAS catalog app
   (`deploy/truenas/sacdfs/ix_values.yaml`, `images.image.tag`, and `app_version` in
   `app.yaml`). The required check "docs version drift" (`scripts/check-version-drift.py`)
   fails while any of them names another version. Leave the `@sha256:...` digest out of those
   three files here: the previous release's digest is stale, and the check fails on a digest
   for a version that is not published yet (step 7 adds the new one). Merge it once its checks pass.

   **Between the merge and the published release,** the weekly `docs` jobs `facts`, `links` (external
   links, `compare/vX.Y.Z`) and `commands` are red on `main`: they read the latest published release,
   the release assets and the tag, none of which exist yet. This is expected and no gate is to be
   loosened for it. The required `docs version drift` check needs the new version in the guides in
   this pull request, so the docs cannot wait for the release. Keep the window short: tag straight
   after the merge, and do not leave a merged release pull request untagged over a weekly run
   (Monday). The jobs go green once the release is published; a red weekly run inside the window
   needs no fix.
   The dry run on the release candidate also lets the music servers read a library through its
   binary (workflow `players`, [player check](test-plan.md#player-check)). Read its result there: a
   failure is only a warning for now and does not stop the release, because the check has not yet run on
   GitHub's machines. The warning says whether sacdfs shows something wrong, or only a player or its
   download failed; if sacdfs does, look at it before the tag. Copy the page `compatibility.md` from the
   artifact `players` into [compatibility.md](compatibility.md) by pull request.
   **To do once:** with the first release after a green run of `players` on GitHub on a commit of
   `main`, make it strict: `STRICT: true` in `.github/workflows/players.yml`, and change this
   paragraph. From then on there is no tag while it is red; when only a player or its download failed,
   the answer is "Re-run failed jobs".
5. **Tag** the merge commit on `main`: `git tag -a vX.Y.Z -m "sacdfs X.Y.Z" && git push origin vX.Y.Z`.
   The workflow stops before building anything if the tag isn't `v` plus Cargo.toml's
   version, if CHANGELOG.md has no section for it, or if the tagged commit is on neither `main`
   nor a `release/*` branch (`.github/scripts/check-tag-reachable.sh`). A patch release cut
   from an earlier tag instead of `main` is pushed as a branch `release/X.Y.Z` first and tagged
   there.

   **Signing:** the signing jobs read their secrets from the environment `release` (only `v*`
   tags may use it, 10 minutes after the job is ready): `macos-sign` signs and notarises both
   macOS archives (`MACOS_CERT_P12_BASE64`, `MACOS_CERT_PASSWORD`, `MACOS_SIGN_IDENTITY`,
   `MACOS_NOTARY_KEY_ID`, `MACOS_NOTARY_ISSUER`, `MACOS_NOTARY_KEY_P8_BASE64`), and, when the
   repository variable `WINDOWS_SIGNING` is `required`, `windows-sign` signs `sacdfs-win.exe`
   through SSL.com eSigner (`ES_USERNAME`, `ES_PASSWORD`, `ES_CREDENTIAL_ID`,
   `ES_TOTP_SECRET`), then builds the Windows setup from the signed program and signs
   `sacdfs.msi`, the bundle's engine and the bundle the same way; the signed setup is
   published in place of the unsigned one. The setup's signing has not run yet: its first
   run is the first tag with `WINDOWS_SIGNING` set to `required`, so make that tag a release
   candidate. Nobody has to approve the run: after the tag it signs and publishes by itself.
   **It publishes at once; there is no draft.** The final tag is made when the candidate gate and GitHub's
   checks are green, so that is the moment to stop a release, not later. Read the notes before it: the artifact
   `notes` of the candidate's dry run is the page without the figures of "Tested before release". After it,
   read the published page and check the files (step 6); a wrong sentence is corrected on the page, a wrong
   file needs a new version.
   Read the checks of the tagged commit before the tag, or in those 10 minutes, and cancel the run
   if one is red. A missing secret
   stops the release before anything is published. `WINDOWS_SIGNING` is `off` (the zip and the setup are
   published unsigned) until the certificate is in place; any value other than `off` or
   `required` stops the run in preflight. Dry runs never sign, and build no macOS
   archives.
6. **After:** the release has its archives, packages and `install.sh`, each with `.sha256` and
   `.intoto.jsonl`, and `SHA256SUMS`; `ghcr.io/dsd-toolbox/sacdfs:X.Y.Z` and `:latest` exist (`ghcr.io/aclater/sacdfs` is frozen at 0.7.2
   for existing users). Check one asset with `gh attestation verify`. The workflow's last image step
   has already verified the image index, each architecture's image by its digest and each `-<arch>` tag. A version with a hyphen
   that is no candidate (`0.2.0-beta.1`) is marked as a pre-release and doesn't move `:latest`; up to 0.10.0
   candidates were published that way.
7. **Image digest pin:** straight after the GitHub release, in one commit, pin
   `ghcr.io/dsd-toolbox/sacdfs:X.Y.Z@sha256:...` in `deploy/nas-compose.yaml`,
   `deploy/unraid/sacdfs.xml` and the `tag` in `deploy/truenas/sacdfs/ix_values.yaml`. The digest is
   that of the image index: `skopeo inspect --raw docker://ghcr.io/dsd-toolbox/sacdfs:X.Y.Z | sha256sum`.
   Compare it with the digest the release run's last image step printed before you pin. The release
   archive's copy of `nas-compose.yaml` names the tag only. `scripts/check-version-drift.py` compares
   all three files with the published image index once the release exists. So `docs-check` fails on
   `main` from the publication until this commit; that is intended, so that a missing pin shows.
   In the same commit, run `python3 scripts/check-version-drift.py --write-tested`: it copies the release
   page's block "Tested before release" into README.md. The same check fails while the README has other figures than the page.

   **TrueNAS catalog.** The release steps do not submit the app to the TrueNAS catalog
   (truenas/apps); its copy there is updated separately and can trail a release. Keep the files in
   `deploy/truenas/` current (the tag and the digest of the image index above, and `app_version`);
   `version` in `app.yaml` stays as it is, the catalog numbers its own.
8. **Roll-up:** update [RELEASES.md](https://github.com/dsd-toolbox/dsd-toolbox/blob/main/RELEASES.md)
   in dsd-toolbox/dsd-toolbox (the minor version's summary and release list).

## Checking the macOS signing before a tag

A dry run does not sign. To prove the signing and notarisation setup (the environment `release`
and its six `MACOS_*` secrets) without a tag: `gh workflow run release.yml -R dsd-toolbox/sacdfs
--ref BRANCH -f sign_check=true`. Job `macos-sign` then signs, notarises and verifies the run's
unsigned archives, and discards the signed ones: nothing is uploaded, attached to a release or
published. The environment must allow the branch for the run to start; it normally allows `v*`
tags only.

## macOS archives of an earlier release

A tag's run builds, tests, signs and notarises both macOS archives and adds them to the release after
it is out (job `release-macos`), when the repository variable `SACDFS_MACOS_RELEASE` is `true`. *Why
after it:* GitHub's Apple silicon machines can be out for hours, and no other file should wait for
them. Until then the notes say that the macOS files follow, and the issue "the macOS files are not out
yet" is open; "Re-run failed jobs" of that run brings them, without a new version. A dry run builds no
macOS archive: the nightly macOS workflow and the signing check above cover them before a tag. To add them later to a release whose run held them back, while the run's artifacts
last (7 days): `gh workflow run release.yml -R dsd-toolbox/sacdfs --ref main -f macos_run=RUN_ID
-f tag=vX.Y.Z`. The job `macos-publish` checks that the run is the tag's successful release
run and that the release has no macOS assets yet, verifies the checksums, attests the two
archives, uploads them with their `.sha256` and `.intoto.jsonl`, appends their two lines to
`SHA256SUMS` (the other lines stay byte for byte) and adds the macOS lines to the notes. It
builds nothing and leaves the tag and the other assets alone. It needs
docs/install/macos.md on `main` to describe the archives, since the notes link to it. It runs
alone in the concurrency group `release-assets-<tag>`, and stops before replacing
`SHA256SUMS` if the file changed since it read it. A run that
fails after its first upload leaves the release half done, and a new run stops at "already has
macOS assets": delete the macOS assets it uploaded (`gh release delete-asset`), put back
`SHA256SUMS` from the run's log if it was replaced, and run it again.

## Linux aarch64 files that follow the release

> **ARM is back (18 Dec 2026).** Each candidate tag also starts an ARM release check (workflow `candidate-gate-arm64.yml`, a run of its own so that a queued ARM job cannot hold the next candidate's gate) on the lab's aarch64 board (legs `arm64-tests`, `arm64-soak`, `arm64-image`, `arm64-packages` and `arm64-guests`, in sequence), and the aarch64 files are listed in the release checklist again. The nightly ARM run stays off. The verdict does not read these legs: they show in the jobs of the ARM run, and a red or queued one neither delays nor fails the verdict.

The release does not wait for any Linux aarch64 job (jobs with the suffix `-arm` in
`release.yml`), and a red one does not stop it: the other platforms' files are published, and the
notes say that the aarch64 files follow. Releases on GitHub can have assets added after they are
published (the repository's "immutable releases" setting is off; check it before relying on this:
`gh api repos/dsd-toolbox/sacdfs/releases/latest --jq .immutable` prints `false`). If it were
turned on, files could not be added to a published release, and this part of the workflow would
have to give way: either the release stays a draft until the aarch64 part ends, or the aarch64
files get a release of their own.

When the aarch64 builds and tests pass, job `release-arm` adds to the same release, from the
same tagged commit: the aarch64 archive, the `.rpm` and the `.deb`, each with its `.sha256` and
attestation (`.intoto.jsonl`). It also replaces `install.sh` by the one that has the aarch64
archive's checksum built in (the lines of the published one stay, only lines are added), with
its `.sha256`, attestation and line of `SHA256SUMS`; the other lines of `SHA256SUMS` stay byte
for byte and three lines follow. Jobs `image-publish-arm` (the version's tag and `:latest`,
while it is still this version's, become a manifest list of amd64 and arm64) and
`apt-publish-arm` (final versions) add the rest; `arm-finish` then takes the "files follow" line
out of the notes. `.github/scripts/arm-files.sh` checks the file list of each step exactly: the
first release's Linux files (no aarch64 file) and the aarch64 step's six files.

If an aarch64 job fails, the release stays as it is, job `arm-issue` opens an issue
"Release vX.Y.Z: the Linux aarch64 files are not out yet" labelled with the repository variable `RELEASE_ISSUE_LABEL` (the maintenance label), and running the
failed jobs of the release run again ("Re-run failed jobs") does the rest, with no new version.
The aarch64 artifacts are kept for 30 days. The issue closes itself when the files are out.
Every step is safe to run again: `release-arm` stops with a notice when the release has the
aarch64 archive already, and replaces files of an earlier try that stopped half way.

A dry run by hand shows the same: with `-f arm_fail=true` the aarch64 build fails on purpose,
job "dry run summary" is complete without it, and "dry run summary, aarch64" says what did not
pass; a second dry run without `arm_fail` lists the aarch64 files that the tag's step would add
and stamps the installer with them.

## Linux packages of an earlier release

If a release's container image was not published, push the tested image of its release run (amd64; the run must be the tag's push and built the tag's commit): `gh workflow run release.yml -R dsd-toolbox/sacdfs --ref main -f image_tag=vX.Y.Z -f image_run=RUN_ID`. It builds nothing; it moves `:latest` only when the tag is the newest published release (otherwise `:latest` is left as it is), and attests as the normal job does. The run's `GitHub release` job must have succeeded.

Every release run packs and tests the `.rpm` and `.deb` packages and the source RPM
(`packaging/`). To add them to a release made before the packages existed: `gh workflow run release.yml -R dsd-toolbox/sacdfs --ref main -f packages_tag=vX.Y.Z`. The run
checks the release's x86_64 and aarch64 archives against `SHA256SUMS` and their attestations
(releases up to 0.7.2 were attested under the `aclater` account, which GitHub does not move with a
repository, so those are verified with `--owner aclater` and that account's workflow as the signer),
packs them and the tag's source, runs the package and SRPM tests, then (job
`packages-publish`) attests the five files, uploads them with their `.sha256` and
`.intoto.jsonl`, appends their lines to `SHA256SUMS` (the other lines stay byte for byte) and
adds the package lines to the notes. It builds no binary and leaves the tag and the other
assets alone. A run that fails after its first upload leaves the release half done, and a new
run stops at "already has packages": delete the package assets it uploaded
(`gh release delete-asset`), put back `SHA256SUMS` from the run's log if it was replaced, and
run it again.

## crates.io

On a tag of a final version (no hyphen, so not `0.4.0-beta.1`), the `crates-publish` job runs after the GitHub release: it asks the crates.io API whether that
version is there already, and if so logs it and stops; otherwise it publishes with
crates.io trusted publishing (`rust-lang/crates-io-auth-action`, no stored token). The crate
holds only what `cargo install` and `cargo build` need (`include` in Cargo.toml): check
with `cargo package --list` when adding files that the build reads. Pre-releases are not
published to crates.io.

<!-- docs-audit:begin -->
## After the release: run the docs audit

After the release: run the docs audit. Do it once the tag, the packages and the release notes are public, and before the release is announced.

1. Run the `docs-audit` workflow from the Actions tab of the repository (Run workflow). It runs the docs lint, the link check with external URLs and the docs facts check, and fails if any of them does.
2. Open the checklist it prints: every page that mentions a version, a command-line option or a platform, to compare with the release just published. Fix each mismatch in a docs-only change, or write down why it is right.
3. Record the result in the release notes or the release checklist: the workflow run, and how many checklist items were fixed.

Every project also runs this audit each month (the `docs-monthly` workflow in the DSD Toolbox repository), so a missed audit shows up within a month.
<!-- docs-audit:end -->

## See also

- [Release test plan](test-plan.md)
- [Changelog](../CHANGELOG.md)
- [Contributing](../CONTRIBUTING.md)
- [Install guide](install/README.md)

Part of the [DSD Toolbox](https://github.com/dsd-toolbox/dsd-toolbox).
