[sacdfs](../../README.md) › [Documentation](../README.md) › Reconcile survey: sacdfs

# Reconcile survey: sacdfs

Machine-made on 2026-11-30T22:09:24Z by `pipeline/reconcile_survey.py` (no model). Public main 7c27997a03 of dsd-toolbox/sacdfs. Read this instead of exploring; decide per item (checklist in the issue).

## Headline

- branches published equivalent: 61
- branches unpublished: 117
- branches stale: 14
- github prs: 5
- github prs bots: 4
- internal prs: 0
- unpaired github issues: 24
- orphan twins: 0
- internal only issues: 14

## Code: branches by repository

### aclater/sacdfs-work (CANONICAL) (default `main`)

Classes: UNPUBLISHED 68, equivalent (every commit's patch is public) 3, equivalent (its tree is a public tree) 6, merged 13

UNPUBLISHED (decide: bring in / park / drop as superseded):

| branch | ahead | files | last | by | base history | stale | first commit |
|---|---|---|---|---|---|---|---|
| `ci/lab-gates` | 6 | 11 | 2026-11-30 | aclater | public history |  | Lab CI: ci.yml on the lab-fuse runner label |
| `harden/bytes-at-exit` | 2 | 3 | 2026-11-28 | aclater | public history |  | bytes-at-exit: a counting allocator shim for LD_PRELOAD, with its positive control |
| `harden/deny-list` | 2 | 4 | 2026-11-25 | sacdfs agent | public history |  | WIP deny-list (local only, test file missing) |
| `harden/deny-list-nnp-skip` | 1 | 1 | 2026-11-26 | sacdfs agent | public history |  | deny_list test: skip the no-privilege case when NoNewPrivs is already set |
| `harden/deny-list-p3` | 48 | 27 | 2026-11-25 | aclater | public history |  | STATUS-harden: plan for the unmount helper (M0) |
| `harden/deny-list-r2` | 27 | 17 | 2026-11-25 | aclater | public history |  | STATUS-harden: plan for the unmount helper (M0) |
| `harden/docs-zenodo-from-0.9.0` | 1 | 1 | 2026-11-26 | sacdfs agent | public history |  | README: archive with a DOI from 0.9.0 on, not 0.8.0 |
| `harden/drop-caps` | 33 | 22 | 2026-11-25 | aclater | public history |  | STATUS-harden: plan for the unmount helper (M0) |
| `harden/f2-warnings` | 2 | 7 | 2026-11-25 | aclater | public history |  | Warn at start when the shares are open to everyone (F2); docs for #624 |
| `harden/f2-warnings-r2` | 1 | 7 | 2026-11-25 | aclater | public history |  | Warn at start when the shares are open to everyone (F2); docs for #624 |
| `harden/heap-gate-epoch` | 2 | 3 | 2026-11-30 | aclater | public history |  | tests: the no-growth gate lets crossbeam-epoch collect before it reads the heap |
| `harden/heap-gate-samples` | 2 | 37 | 2026-11-29 | aclater | public history |  | carry (local reconstruction of PR 651's tree, not pushed) |
| `harden/release-0.9.1-draft` | 1 | 25 | 2026-11-26 | aclater | public history |  | Release 0.9.1: version, changelog, install guides and deploy files at 0.9.1 |
| `harden/release-0.9.1-draft-nofigures` | 1 | 26 | 2026-11-26 | aclater | public history |  | Release 0.9.1: version, changelog, install guides and deploy files at 0.9.1 |
| `harden/release-hash` | 1 | 5 | 2026-11-25 | aclater | public history |  | release: the hash lists fail on a file or directory that cannot be read |
| `harden/release-pages-gate` | 3 | 6 | 2026-11-30 | aclater | public history |  | README: the upsampled view of 0.10.0 (DSD128 and DSD256), as a subsection of Quick start |
| `harden/release-pages-gate2` | 3 | 6 | 2026-11-30 | aclater | public history |  | README: the upsampled view of 0.10.0 (DSD128 and DSD256), as a subsection of Quick start |
| `harden/scarletbook-1.1.1` | 1 | 3 | 2026-11-25 | sacdfs agent | public history |  | WIP scarletbook 1.1.1: pin, lock, comparison example (parked behind the unmount helper fix |
| `harden/scarletbook-1.1.1-r2` | 3 | 9 | 2026-11-25 | aclater | public history |  | WIP scarletbook 1.1.1: pin, lock, comparison example (parked behind the unmount helper fix |
| `harden/truenas-catalog-0.10.0` | 1 | 1 | 2026-11-30 | aclater | public history |  | TrueNAS catalog files for 0.10.0: the four-line change, as a patch (not submitted) |
| `harden/truenas-hold` | 1 | 2 | 2026-11-30 | aclater | public history |  | TrueNAS catalog: on hold in the release steps and the test plan |
| `harden/truenas-hold2` | 1 | 2 | 2026-11-30 | aclater | public history |  | TrueNAS catalog: on hold in the release steps and the test plan |
| `harden/truenas-hold3` | 1 | 2 | 2026-11-30 | aclater | public history |  | TrueNAS catalog: on hold in the release steps and the test plan |
| `harden/truenas-hold4` | 1 | 2 | 2026-11-30 | aclater | public history |  | TrueNAS catalog: on hold in the release steps and the test plan |
| `harden/truenas-hold5` | 1 | 2 | 2026-11-30 | aclater | public history |  | TrueNAS catalog: not submitted, in the release steps and the test plan |
| `harden/unmount-helper` | 17 | 13 | 2026-11-25 | sacdfs agent | public history |  | STATUS-harden: plan for the unmount helper (M0) |
| `harden/unmount-helper-r2` | 25 | 14 | 2026-11-25 | aclater | public history |  | STATUS-harden: plan for the unmount helper (M0) |
| `harden/upsample-0.10.0-a-lint` | 1 | 9 | 2026-11-30 | aclater | public history |  | Release 0.10.0: version, changelog and citation |
| `harden/upsample-0.10.0-a1` | 1 | 9 | 2026-11-30 | aclater | public history |  | Release 0.10.0: version, changelog and citation |
| `harden/upsample-0.10.0-release` | 1 | 9 | 2026-11-30 | aclater | public history |  | Release 0.10.0: version, changelog and citation |
| `harden/upsample-ci-fixes-legs` | 1 | 37 | 2026-11-29 | aclater | public history |  | carry (local reconstruction of PR 651's tree, not pushed) |
| `harden/upsample-ci-fixes-legs2` | 1 | 37 | 2026-11-29 | aclater | public history |  | carry (local reconstruction of PR 651's tree, not pushed) |
| `harden/upsample-copr-note` | 1 | 1 | 2026-11-30 | aclater | public history |  | Install guide: say what the COPR repository carries until it is rebuilt |
| `harden/upsample-cut` | 1 | 34 | 2026-11-26 | aclater | public history |  | Add the opt-in upsampled view (--upsample): DSD128 and DSD256 DSF files |
| `harden/upsample-cut-final` | 1 | 34 | 2026-11-27 | aclater | public history |  | Add the opt-in upsampled view (--upsample): DSD128 and DSD256 DSF files |
| `harden/upsample-cut-on-0.9.1` | 1 | 56 | 2026-11-26 | aclater | public history |  | Release 0.9.1: version, changelog, install guides and deploy files at 0.9.1 |
| `harden/upsample-cut-rc1` | 1 | 34 | 2026-11-27 | aclater | public history |  | Add the opt-in upsampled view (--upsample): DSD128 and DSD256 DSF files |
| `harden/upsample-cut-rc2` | 1 | 34 | 2026-11-27 | aclater | public history |  | Add the opt-in upsampled view (--upsample): DSD128 and DSD256 DSF files |
| `harden/upsample-cut-rc3` | 1 | 34 | 2026-11-28 | aclater | public history |  | Add the opt-in upsampled view (--upsample): DSD128 and DSD256 DSF files |
| `harden/upsample-cut-rc4` | 1 | 34 | 2026-11-28 | aclater | public history |  | Add the opt-in upsampled view (--upsample): DSD128 and DSD256 DSF files |
| `harden/upsample-cut-rc5` | 1 | 34 | 2026-11-28 | aclater | public history |  | Add the opt-in upsampled view (--upsample): DSD128 and DSD256 DSF files |
| `harden/upsample-cut-rc6` | 1 | 34 | 2026-11-28 | aclater | public history |  | Add the opt-in upsampled view (--upsample): DSD128 and DSD256 DSF files |
| `harden/upsample-fuzz-wait` | 2 | 34 | 2026-11-28 | aclater | public history |  | Add the opt-in upsampled view (--upsample): DSD128 and DSD256 DSF files |
| `harden/upsample-pool` | 2 | 34 | 2026-11-28 | aclater | public history |  | Add the opt-in upsampled view (--upsample): DSD128 and DSD256 DSF files |
| `harden/upsample-rc-diag` | 4 | 34 | 2026-11-27 | aclater | public history |  | Add the opt-in upsampled view (--upsample): DSD128 and DSD256 DSF files |
| `harden/upsample-rc1-release` | 1 | 35 | 2026-11-28 | aclater | public history |  | Add the opt-in upsampled view (--upsample): DSD128 and DSD256 DSF files |
| `harden/upsample-rc2` | 4 | 8 | 2026-11-30 | aclater | public history |  | tests: the no-growth gate lets crossbeam-epoch collect before it reads the heap |
| `harden/upsample-rc2-s1` | 1 | 8 | 2026-11-30 | aclater | public history |  | Release 0.10.0-rc.2: the no-growth check of the upsampled view, and the version |
| `harden/upsample-rc2-squash` | 1 | 8 | 2026-11-30 | aclater | public history |  | Release 0.10.0-rc.2: the no-growth check of the upsampled view, and the version |
| `harden/upsample-rc3-legs` | 2 | 35 | 2026-11-28 | aclater | public history |  | Add the opt-in upsampled view (--upsample): DSD128 and DSD256 DSF files |
| `harden/upsample-rc4-legs` | 3 | 36 | 2026-11-28 | aclater | public history |  | Add the opt-in upsampled view (--upsample): DSD128 and DSD256 DSF files |
| `harden/upsample-readme` | 1 | 1 | 2026-11-30 | aclater | public history |  | README: the upsampled view of 0.10.0 (DSD128 and DSD256) |
| `harden/upsample-readme-facts` | 2 | 1 | 2026-11-30 | aclater | public history |  | README: the upsampled view of 0.10.0 (DSD128 and DSD256) |
| `harden/upsample-readme2` | 1 | 1 | 2026-11-30 | aclater | public history |  | README: the upsampled view of 0.10.0 (DSD128 and DSD256), as a subsection of Quick start |
| `harden/upsample-scratch` | 3 | 34 | 2026-11-28 | aclater | public history |  | Add the opt-in upsampled view (--upsample): DSD128 and DSD256 DSF files |
| `harden/upsample-scrub-roles` | 1 | 34 | 2026-11-28 | aclater | public history |  | Add the opt-in upsampled view (--upsample): DSD128 and DSD256 DSF files |
| `harden/upsample-soak-maxread` | 2 | 35 | 2026-11-28 | aclater | public history |  | Add the opt-in upsampled view (--upsample): DSD128 and DSD256 DSF files |
| `harden/upsample-soak-nodirect` | 2 | 34 | 2026-11-28 | aclater | public history |  | Add the opt-in upsampled view (--upsample): DSD128 and DSD256 DSF files |
| `harden/upsample-view` | 24 | 36 | 2026-11-26 | sacdfs agent | public history |  | STATUS-upsample: scope and test plan of the first version |
| `harden/upsample-view-0.9.1` | 58 | 35 | 2026-11-30 | aclater | public history |  | STATUS-upsample: scope and test plan of the first version |
| `main` | 1 | 7 | 2026-11-30 | merge-bot | public history |  | ci: product pipeline on the internal Git server (security approvals, tag by rule, major re |
| `pipeline/setup` | 1 | 7 | 2026-11-30 | pipeline | public history |  | ci: product pipeline on the internal Git server (security approvals, tag by rule, major re |
| `release/0.9.1-c2` | 1 | 46 | 2026-11-25 | aclater | public history |  | 0.9.1 candidate: privilege hardening, release hash lists, exposure warnings, scarletbook 1 |
| `release/0.9.1-c4` | 1 | 46 | 2026-11-25 | aclater | public history |  | 0.9.1 candidate: privilege hardening, release hash lists, exposure warnings, scarletbook 1 |
| `release/0.9.1-c5` | 1 | 48 | 2026-11-25 | aclater | public history |  | 0.9.1 candidate: privilege hardening, release hash lists, exposure warnings, scarletbook 1 |
| `release/0.9.1-c6` | 1 | 48 | 2026-11-25 | aclater | public history |  | 0.9.1 candidate: privilege hardening, release hash lists, exposure warnings, scarletbook 1 |
| `release/0.9.1-c7` | 1 | 49 | 2026-11-25 | aclater | public history |  | 0.9.1 candidate: privilege hardening, release hash lists, exposure warnings, scarletbook 1 |
| `release/0.9.1-cand` | 1 | 46 | 2026-11-25 | aclater | public history |  | 0.9.1 candidate: privilege hardening, release hash lists, exposure warnings, scarletbook 1 |

Tags that differ from the public tag of the same name: none. Tags not public (no rc/test): none.

### aclater/sacdfs-dev (old, reference only) (default `main`)

Classes: UNPUBLISHED 23, equivalent (every commit's patch is public) 3, merged 28

UNPUBLISHED (decide: bring in / park / drop as superseded):

| branch | ahead | files | last | by | base history | stale | first commit |
|---|---|---|---|---|---|---|---|
| `cli-trim-560` | 1 | 20 | 2026-11-22 | aclater | public history |  | Fewer options in --help: fold three pairs, hide the tuning options (#560) |
| `deploy/truenas-catalog-sync` | 2 | 7 | 2026-11-25 | aclater | public history |  | TrueNAS app: the changes the catalog's 0.8.0 copy needed (declared risk, README markup, ex |
| `docs/perf-disc-label` | 5 | 6 | 2026-11-25 | aclater | public history |  | Docs: the per-read log's discs, plain DSD and multichannel DST, the right way round |
| `docs/system-rollout` | 2 | 50 | 2026-11-24 | aclater | public history |  | Docs: .docs.toml, lint findings cleared, licence files and citation |
| `fix/628-estale-631-eio` | 2 | 12 | 2026-11-25 | aclater | public history |  | Fold art: one kernel generation per node number, open changed art as it is (#631, #628) |
| `measure/read-trace` | 1 | 1 | 2026-11-24 | aclater | public history |  | MEASUREMENT ONLY: SACDFS_TRACE_READS logs each counted image read (offset, length) |
| `pcm-dsd2pcm` | 3 | 13 | 2026-11-23 | aclater | public history |  | WAV conversion by dsd2pcm 0.1.1 instead of scarletbook-pcm 0.7.0 |
| `release-0.2.0` | 1 | 5 | 2026-11-02 | aclater | public history | yes | Release 0.2.0 |
| `release/0.6.4` | 14 | 83 | 2026-11-15 | aclater | public history | yes | Installer: stop on unsupported systems before downloading, and --report |
| `release/0.8.0` | 2 | 2 | 2026-11-24 | aclater | public history |  | Linux client guide: credentials file under /etc/sacdfs, no placeholder value on the passwo |
| `release/0.9.1-c2` | 1 | 46 | 2026-11-25 | aclater | public history |  | 0.9.1 candidate: privilege hardening, release hash lists, exposure warnings, scarletbook 1 |
| `release/0.9.1-c3` | 1 | 46 | 2026-11-25 | aclater | public history |  | 0.9.1 candidate: privilege hardening, release hash lists, exposure warnings, scarletbook 1 |
| `release/0.9.1-c4` | 1 | 46 | 2026-11-25 | aclater | public history |  | 0.9.1 candidate: privilege hardening, release hash lists, exposure warnings, scarletbook 1 |
| `release/0.9.1-c5` | 1 | 48 | 2026-11-25 | aclater | public history |  | 0.9.1 candidate: privilege hardening, release hash lists, exposure warnings, scarletbook 1 |
| `release/0.9.1-c6` | 1 | 48 | 2026-11-25 | aclater | public history |  | 0.9.1 candidate: privilege hardening, release hash lists, exposure warnings, scarletbook 1 |
| `release/0.9.1-c7` | 1 | 49 | 2026-11-25 | aclater | public history |  | 0.9.1 candidate: privilege hardening, release hash lists, exposure warnings, scarletbook 1 |
| `release/0.9.1-cand` | 1 | 46 | 2026-11-25 | aclater | public history |  | 0.9.1 candidate: privilege hardening, release hash lists, exposure warnings, scarletbook 1 |
| `review/maintainability-zig-notes` | 1 | 4 | 2026-11-21 | aclater | public history |  | Review: maintainability: one copy of the zig setup and of the release notes' text |
| `seek-28` | 6 | 13 | 2026-11-01 | aclater | public history | yes | library_seek: measure scarletbook 0.5.2's seeking against the locator (#28) |
| `spike-macos` | 3 | 21 | 2026-11-15 | aclater | public history | yes | Spike: macOS front end over local NFS (#420) |
| `spike-winfsp` | 4 | 27 | 2026-11-15 | aclater | public history | yes | Spike: Windows front end on WinFsp over the core (#419) |
| `store-apps` | 7 | 18 | 2026-11-15 | Adam Clater | public history | yes | deploy/casaos: CasaOS and ZimaOS app store entry |
| `t8-musl-release-244` | 4 | 15019 | 2026-11-07 | aclater | public history | yes | Static musl release binaries with jemalloc (draft, #244) |

Tags that differ from the public tag of the same name: none. Tags not public (no rc/test): none.

<!-- docs-lint: ignore old-owner -- the machine-made survey names the old repository on purpose -->
### aclater/sacdfs (old, reference only) (default `main`)

Classes: UNPUBLISHED 26, identical 1, merged 7

UNPUBLISHED (decide: bring in / park / drop as superseded):

| branch | ahead | files | last | by | base history | stale | first commit |
|---|---|---|---|---|---|---|---|
| `batch/0.9.0-dsd2pcm` | 1 | 40 | 2026-11-25 | aclater | public history |  | WAV conversion by dsd2pcm 0.2, with a filter option (0.9.0) |
| `cli-trim-560` | 1 | 20 | 2026-11-22 | aclater | public history |  | Fewer options in --help: fold three pairs, hide the tuning options (#560) |
| `dependabot/cargo/cargo-0bc81d8853` | 1 | 2 | 2026-11-30 | dependabot[bot] | public history |  | deps: Bump the cargo group across 1 directory with 3 updates |
| `dependabot/cargo/fuzz/cargo-fuzz-3929c00de2` | 1 | 2 | 2026-11-30 | dependabot[bot] | public history |  | deps: Bump the cargo-fuzz group across 1 directory with 2 updates |
| `dependabot/cargo/winfsp/cargo-winfsp-9c6fe8e427` | 1 | 2 | 2026-11-30 | dependabot[bot] | public history |  | deps: Bump the cargo-winfsp group across 1 directory with 3 updates |
| `dependabot/pip/dot-github/requirements/ci-tools-af62e7e19c` | 1 | 1 | 2026-11-27 | dependabot[bot] | public history |  | ci: bump ruff |
| `docs/facts-update` | 1 | 13 | 2026-11-30 | docs-facts | public history |  | Docs: refresh generated facts |
| `pcm-dsd2pcm` | 3 | 13 | 2026-11-23 | aclater | public history |  | WAV conversion by dsd2pcm 0.1.1 instead of scarletbook-pcm 0.7.0 |
| `pipeline/public-checks` | 3 | 6 | 2026-11-30 | aclater | public history |  | Add the security-approvals check and the tag rule (tagging is off) |
| `release-0.2.0` | 1 | 5 | 2026-11-02 | aclater | public history | yes | Release 0.2.0 |
| `release/0.6.4` | 14 | 83 | 2026-11-15 | aclater | public history | yes | Installer: stop on unsupported systems before downloading, and --report |
| `release/review-sacdfs-rc2-s1` | 1 | 8 | 2026-11-30 | aclater | public history |  | Release 0.10.0-rc.2: the no-growth check of the upsampled view, and the version |
| `release/sacdfs-0.10.0-rc1-review` | 1 | 5 | 2026-11-28 | aclater | public history |  | Release 0.10.0-rc.1: version and changelog |
| `release/sacdfs-0.10.0-rc1-review-2` | 1 | 5 | 2026-11-28 | aclater | public history |  | Release 0.10.0-rc.1: version and changelog |
| `release/sacdfs-copr-note-6f443ebc` | 1 | 1 | 2026-11-30 | aclater | public history |  | Install guide: say what the COPR repository carries until it is rebuilt |
| `release/sacdfs-rc2-s1` | 1 | 8 | 2026-11-30 | aclater | public history |  | Release 0.10.0-rc.2: the no-growth check of the upsampled view, and the version |
| `release/sacdfs-readme-9934cd08` | 1 | 1 | 2026-11-30 | aclater | public history |  | README: the upsampled view of 0.10.0 (DSD128 and DSD256) |
| `release/sacdfs-truenas-hold-a2a44b30` | 1 | 2 | 2026-11-30 | aclater | public history |  | TrueNAS catalog: on hold in the release steps and the test plan |
| `release/sacdfs-truenas-hold-aeb6a8b0` | 1 | 2 | 2026-11-30 | aclater | public history |  | TrueNAS catalog: on hold in the release steps and the test plan |
| `release/sacdfs-truenas-hold-d7a5b59b` | 1 | 2 | 2026-11-30 | aclater | public history |  | TrueNAS catalog: on hold in the release steps and the test plan |
| `review/maintainability-zig-notes` | 1 | 4 | 2026-11-21 | aclater | public history |  | Review: maintainability: one copy of the zig setup and of the release notes' text |
| `seek-28` | 6 | 13 | 2026-11-01 | aclater | public history | yes | library_seek: measure scarletbook 0.5.2's seeking against the locator (#28) |
| `spike-macos` | 3 | 21 | 2026-11-15 | aclater | public history | yes | Spike: macOS front end over local NFS (#420) |
| `spike-winfsp` | 4 | 27 | 2026-11-15 | aclater | public history | yes | Spike: Windows front end on WinFsp over the core (#419) |
| `store-apps` | 7 | 18 | 2026-11-15 | Adam Clater | public history | yes | deploy/casaos: CasaOS and ZimaOS app store entry |
| `t8-musl-release-244` | 4 | 15019 | 2026-11-07 | aclater | public history | yes | Static musl release binaries with jemalloc (draft, #244) |

Tags that differ from the public tag of the same name: none. Tags not public (no rc/test): none.

## Pull requests

GitHub open: 5

- #658 deps: Bump the cargo-winfsp group across 1 directory with 3 updates (dependabot[bot], BOT, 1 days, checks red: tests, fmt + clippy, tests (arm64), readme options, base main)
- #657 deps: Bump the cargo group across 1 directory with 3 updates (dependabot[bot], BOT, 1 days, checks red: package test (Ubuntu 24.04, x86_64), package test (Ubuntu 22.04, x86_64), binary (x86_64-windows), Windows (WinFsp) clippy, tests and corpus mount, base main)
- #656 deps: Bump the cargo-fuzz group across 1 directory with 2 updates (dependabot[bot], BOT, 1 days, checks red: file handles (arm64), nfs export, coverage, tests (i686), base main)
- #619 ci: bump ruff from 0.17.3 to 0.17.5 in /.github/requirements in the ci-tools group across  (dependabot[bot], BOT, 6 days, checks green, base main)
- #540 Review: maintainability — one copy of the zig setup and of the release notes' text (aclater, 9 days, checks green, base main)

Internal open:


## Issues

GitHub open: 24. Unpaired on GitHub (no internal twin yet): #674, #673, #672, #641, #625, #624, #599, #595, #589, #588, #583, #560, #556, #529, #522, #507, #493, #487, #485, #456, #420, #296, #284, #280

Twins whose GitHub issue is not open: none
Duplicate twins of one GitHub issue: none

Internal issues that duplicate a GitHub issue by title (old repos: close pointing at the twin):

- none

Internal-only issues (no GitHub counterpart; move the relevant ones to the canonical repo):

- aclater/agents#739 sacdfs: digest-pin head 268c615c for v0.10.0 (issue 729) ['review']
- aclater/agents#737 sacdfs: final 0.10.0 release commit 81028b9c (issue 729) ['review']
- aclater/agents#736 sacdfs: harden/upsample-rc2 60b833e5 (rc.2 head, PR 660; issue 729) ['review']
- aclater/agents#735 sacdfs: harden/heap-gate-epoch de8f0a3a (heap gate fix for rc.2; issue 729) ['review']
- aclater/agents#733 devsys: docs-auditor-sacdfs-work f0a61719 (Docs Auditor read grant on aclater/sacdfs-work) ['review']
- aclater/agents#729 OWNER: release upconversion in sacdfs (0.10.0) publicly as soon as possible []
- aclater/agents#725 sacdfs: 0.10.0-rc.1 pull request 654 has 11 failing checks and no fix since 29 Nov 01:28 C []
- aclater/agents#716 sacdfs-work: harden/upsample-cut-rc5 03abb384 (rc5 = rc4 + docs: amber wording) ['review']
- aclater/agents#699 sacdfs-work: harden/upsample-cut-rc3 43b7d841 (rc3: reused read buffer + kept worker threa ['review']
- aclater/agents#696 devsys: audit/window-end-canary 371927e6 (sacdfs and pysacd active: true; canary half of # ['review']
- aclater/agents#572 sacdfs: view RC2 b64ccaf8 (src read) ['review']
- aclater/agents#383 sacdfs: upsample view opens with direct I/O dd2d7249 (code 54890912) ['review']
- aclater/agents#316 sacdfs 0.9.1 release candidate 70b71df5 (combined squashed: #290 #293 #298 #314 #294 #295  ['review']
- aclater/agents#273 sacdfs: hardening part 1, unmount helper (8c16db7) ['fix', 'review']

## Releases

- latest public tag: v0.10.0; manifest on internal main: 0.10.0; agree: True
<!-- docs-lint: ignore old-owner -- the machine-made survey names the old repository on purpose -->
- internal release branches with unpublished work: [('aclater/sacdfs-work', 'harden/release-0.9.1-draft'), ('aclater/sacdfs-work', 'harden/release-0.9.1-draft-nofigures'), ('aclater/sacdfs-work', 'harden/release-hash'), ('aclater/sacdfs-work', 'harden/release-pages-gate'), ('aclater/sacdfs-work', 'harden/release-pages-gate2'), ('aclater/sacdfs-work', 'release/0.9.1-c2'), ('aclater/sacdfs-work', 'release/0.9.1-c4'), ('aclater/sacdfs-work', 'release/0.9.1-c5'), ('aclater/sacdfs-work', 'release/0.9.1-c6'), ('aclater/sacdfs-work', 'release/0.9.1-c7'), ('aclater/sacdfs-work', 'release/0.9.1-cand'), ('aclater/sacdfs-dev', 'release-0.2.0'), ('aclater/sacdfs-dev', 'release/0.6.4'), ('aclater/sacdfs-dev', 'release/0.8.0'), ('aclater/sacdfs-dev', 'release/0.9.1-c2'), ('aclater/sacdfs-dev', 'release/0.9.1-c3'), ('aclater/sacdfs-dev', 'release/0.9.1-c4'), ('aclater/sacdfs-dev', 'release/0.9.1-c5'), ('aclater/sacdfs-dev', 'release/0.9.1-c6'), ('aclater/sacdfs-dev', 'release/0.9.1-c7'), ('aclater/sacdfs-dev', 'release/0.9.1-cand'), ('aclater/sacdfs', 'release-0.2.0'), ('aclater/sacdfs', 'release/0.6.4'), ('aclater/sacdfs', 'release/review-sacdfs-rc2-s1'), ('aclater/sacdfs', 'release/sacdfs-0.10.0-rc1-review'), ('aclater/sacdfs', 'release/sacdfs-0.10.0-rc1-review-2'), ('aclater/sacdfs', 'release/sacdfs-copr-note-6f443ebc'), ('aclater/sacdfs', 'release/sacdfs-rc2-s1'), ('aclater/sacdfs', 'release/sacdfs-readme-9934cd08'), ('aclater/sacdfs', 'release/sacdfs-truenas-hold-a2a44b30'), ('aclater/sacdfs', 'release/sacdfs-truenas-hold-aeb6a8b0'), ('aclater/sacdfs', 'release/sacdfs-truenas-hold-d7a5b59b')]

## See also

- [Reconcile of 2026-12-02](reconcile-2026-12.md): what was done from this survey
- [Parked work](parked-work.md): the branches that were neither brought in nor superseded

Part of the [DSD Toolbox](https://github.com/dsd-toolbox/dsd-toolbox).
