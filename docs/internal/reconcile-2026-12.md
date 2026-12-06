[sacdfs](../../README.md) › [Documentation](../README.md) › Reconcile of the local repositories with the public one, 2 Dec 2026

# Reconcile of the local repositories with the public one, 2 Dec 2026

Done by the sacdfs Developer from `RECONCILE-SURVEY.md` (public main 7c27997a03, internal main d66ee8e). Nothing was deleted: no branch, tag or commit. Branches are listed, not moved: the Developer may push only `feat/`, `fix/`, `docs/` and `harden/` branches, so moving to `archive/` is left to the owner (proposal below).

## Result in one table

| area | decision |
|---|---|
| Code | 4 branches brought in as pull requests (below); 1 owner branch left in place; 2 parked; the rest of the 68 unpublished branches in this repository are superseded by 0.9.1 and 0.10.0 |
| Pull requests | internal: none open. GitHub bots: skip all four for now (below). Outsiders: none; #540 is the owner's |
| Issues | no internal duplicates in the old repositories, no orphan twins; 24 open GitHub issues have no twin yet (importer); 14 internal-only issues stay where they are (below) |
| Releases | manifest 0.10.0, CHANGELOG 0.10.0, latest public tag v0.10.0: they agree, no change needed |

## Brought in (fresh branches on main, one pull request each)

- `docs/zenodo-doi-0.9.0`: README says the archive DOI starts with 0.9.0 (from `harden/docs-zenodo-from-0.9.0`).
- `harden/deny-list-nnp-skip-main`: the deny-list test skips the no-privilege case when NoNewPrivs is already set (from `harden/deny-list-nnp-skip`).
- `harden/bytes-at-exit-main`: the counting allocator shim and its self-test, `scripts/bytes-at-exit/` (from `harden/bytes-at-exit`, 2 commits).
- `harden/release-pages-gate-main`: the "release pages" check, `scripts/check-release-pages.py` and its tests, with the docs-check job and the test-plan line (from `harden/release-pages-gate2`, one commit; the conflict in `docs/test-plan.md` was resolved by keeping main's TrueNAS "not submitted" wording). Its 16 tests and the check itself pass on this branch (python only; the CI checks have not run yet).

The pull requests were written without building or running the Rust tests on this host; the lab checks decide.

## Left in place

- `ci/lab-gates` (the lab CI and candidate gate workflows): the owner worked on it on 2 Dec, so a second copy would collide. `AGENTS.md` names those workflows, main does not carry them yet. Owner: open it as a pull request, or say that I should re-apply it.

## Parked

See `parked-work.md`: the TrueNAS catalog patch (the owner raises catalog changes), the stale spikes in the old repositories, and pull request 540 (needs a rebase by the owner).

## Dropped as superseded (kept, not deleted)

Each family was checked against main (CHANGELOG entry plus the file or setting on main), not diffed commit by commit. The survey calls them unpublished because the releases were squashed.

| branch | last commit | superseded by |
|---|---|---|
| `harden/deny-list` | 2026-11-25 | privilege hardening (seccomp deny-list, dropped capabilities, unmount helper): shipped in 0.9.1 (CHANGELOG 0.9.1; `src/deny_list.rs`, `src/unmount_helper.rs`, `tests/deny_list.rs` on main) |
| `harden/deny-list-p3` | 2026-11-25 | privilege hardening (seccomp deny-list, dropped capabilities, unmount helper): shipped in 0.9.1 (CHANGELOG 0.9.1; `src/deny_list.rs`, `src/unmount_helper.rs`, `tests/deny_list.rs` on main) |
| `harden/deny-list-r2` | 2026-11-25 | privilege hardening (seccomp deny-list, dropped capabilities, unmount helper): shipped in 0.9.1 (CHANGELOG 0.9.1; `src/deny_list.rs`, `src/unmount_helper.rs`, `tests/deny_list.rs` on main) |
| `harden/drop-caps` | 2026-11-25 | privilege hardening (seccomp deny-list, dropped capabilities, unmount helper): shipped in 0.9.1 (CHANGELOG 0.9.1; `src/deny_list.rs`, `src/unmount_helper.rs`, `tests/deny_list.rs` on main) |
| `harden/f2-warnings` | 2026-11-25 | the open-shares warning: shipped in 0.9.1 (CHANGELOG 0.9.1, "The entry point warns about open shares") |
| `harden/f2-warnings-r2` | 2026-11-25 | the open-shares warning: shipped in 0.9.1 (CHANGELOG 0.9.1, "The entry point warns about open shares") |
| `harden/heap-gate-epoch` | 2026-11-30 | upsampled view build-up, release candidates and gate fixes: shipped in 0.10.0 (CHANGELOG 0.10.0 and 0.10.0-rc.2; `src/upsample/`, `tests/upsample_memory.rs` with the epoch settle on main) |
| `harden/heap-gate-samples` | 2026-11-29 | upsampled view build-up, release candidates and gate fixes: shipped in 0.10.0 (CHANGELOG 0.10.0 and 0.10.0-rc.2; `src/upsample/`, `tests/upsample_memory.rs` with the epoch settle on main) |
| `harden/release-0.9.1-draft` | 2026-11-26 | 0.9.1 release candidates and drafts: v0.9.1 is public and CHANGELOG lists it |
| `harden/release-0.9.1-draft-nofigures` | 2026-11-26 | 0.9.1 release candidates and drafts: v0.9.1 is public and CHANGELOG lists it |
| `harden/release-hash` | 2026-11-25 | 0.9.1 release candidates and drafts: v0.9.1 is public and CHANGELOG lists it |
| `harden/release-pages-gate` | 2026-11-30 | README subsection and COPR note: already on main (README "Listening in DSD128 and DSD256", `docs/install/packages.md`); the release-pages check itself is brought in separately |
| `harden/release-pages-gate2` | 2026-11-30 | README subsection and COPR note: already on main (README "Listening in DSD128 and DSD256", `docs/install/packages.md`); the release-pages check itself is brought in separately |
| `harden/scarletbook-1.1.1` | 2026-11-25 | scarletbook 1.1.1 pin: `scarletbook = "=1.1.1"` is on main |
| `harden/scarletbook-1.1.1-r2` | 2026-11-25 | scarletbook 1.1.1 pin: `scarletbook = "=1.1.1"` is on main |
| `harden/truenas-hold` | 2026-11-30 | TrueNAS "not submitted" wording: already in `docs/release.md` and `docs/test-plan.md` on main |
| `harden/truenas-hold2` | 2026-11-30 | TrueNAS "not submitted" wording: already in `docs/release.md` and `docs/test-plan.md` on main |
| `harden/truenas-hold3` | 2026-11-30 | TrueNAS "not submitted" wording: already in `docs/release.md` and `docs/test-plan.md` on main |
| `harden/truenas-hold4` | 2026-11-30 | TrueNAS "not submitted" wording: already in `docs/release.md` and `docs/test-plan.md` on main |
| `harden/truenas-hold5` | 2026-11-30 | TrueNAS "not submitted" wording: already in `docs/release.md` and `docs/test-plan.md` on main |
| `harden/unmount-helper` | 2026-11-25 | privilege hardening (seccomp deny-list, dropped capabilities, unmount helper): shipped in 0.9.1 (CHANGELOG 0.9.1; `src/deny_list.rs`, `src/unmount_helper.rs`, `tests/deny_list.rs` on main) |
| `harden/unmount-helper-r2` | 2026-11-25 | privilege hardening (seccomp deny-list, dropped capabilities, unmount helper): shipped in 0.9.1 (CHANGELOG 0.9.1; `src/deny_list.rs`, `src/unmount_helper.rs`, `tests/deny_list.rs` on main) |
| `harden/upsample-0.10.0-a-lint` | 2026-11-30 | upsampled view build-up, release candidates and gate fixes: shipped in 0.10.0 (CHANGELOG 0.10.0 and 0.10.0-rc.2; `src/upsample/`, `tests/upsample_memory.rs` with the epoch settle on main) |
| `harden/upsample-0.10.0-a1` | 2026-11-30 | upsampled view build-up, release candidates and gate fixes: shipped in 0.10.0 (CHANGELOG 0.10.0 and 0.10.0-rc.2; `src/upsample/`, `tests/upsample_memory.rs` with the epoch settle on main) |
| `harden/upsample-0.10.0-release` | 2026-11-30 | upsampled view build-up, release candidates and gate fixes: shipped in 0.10.0 (CHANGELOG 0.10.0 and 0.10.0-rc.2; `src/upsample/`, `tests/upsample_memory.rs` with the epoch settle on main) |
| `harden/upsample-ci-fixes-legs` | 2026-11-29 | upsampled view build-up, release candidates and gate fixes: shipped in 0.10.0 (CHANGELOG 0.10.0 and 0.10.0-rc.2; `src/upsample/`, `tests/upsample_memory.rs` with the epoch settle on main) |
| `harden/upsample-ci-fixes-legs2` | 2026-11-29 | upsampled view build-up, release candidates and gate fixes: shipped in 0.10.0 (CHANGELOG 0.10.0 and 0.10.0-rc.2; `src/upsample/`, `tests/upsample_memory.rs` with the epoch settle on main) |
| `harden/upsample-copr-note` | 2026-11-30 | README subsection and COPR note: already on main (README "Listening in DSD128 and DSD256", `docs/install/packages.md`); the release-pages check itself is brought in separately |
| `harden/upsample-cut` | 2026-11-26 | upsampled view build-up, release candidates and gate fixes: shipped in 0.10.0 (CHANGELOG 0.10.0 and 0.10.0-rc.2; `src/upsample/`, `tests/upsample_memory.rs` with the epoch settle on main) |
| `harden/upsample-cut-final` | 2026-11-27 | upsampled view build-up, release candidates and gate fixes: shipped in 0.10.0 (CHANGELOG 0.10.0 and 0.10.0-rc.2; `src/upsample/`, `tests/upsample_memory.rs` with the epoch settle on main) |
| `harden/upsample-cut-on-0.9.1` | 2026-11-26 | upsampled view build-up, release candidates and gate fixes: shipped in 0.10.0 (CHANGELOG 0.10.0 and 0.10.0-rc.2; `src/upsample/`, `tests/upsample_memory.rs` with the epoch settle on main) |
| `harden/upsample-cut-rc1` | 2026-11-27 | upsampled view build-up, release candidates and gate fixes: shipped in 0.10.0 (CHANGELOG 0.10.0 and 0.10.0-rc.2; `src/upsample/`, `tests/upsample_memory.rs` with the epoch settle on main) |
| `harden/upsample-cut-rc2` | 2026-11-27 | upsampled view build-up, release candidates and gate fixes: shipped in 0.10.0 (CHANGELOG 0.10.0 and 0.10.0-rc.2; `src/upsample/`, `tests/upsample_memory.rs` with the epoch settle on main) |
| `harden/upsample-cut-rc3` | 2026-11-28 | upsampled view build-up, release candidates and gate fixes: shipped in 0.10.0 (CHANGELOG 0.10.0 and 0.10.0-rc.2; `src/upsample/`, `tests/upsample_memory.rs` with the epoch settle on main) |
| `harden/upsample-cut-rc4` | 2026-11-28 | upsampled view build-up, release candidates and gate fixes: shipped in 0.10.0 (CHANGELOG 0.10.0 and 0.10.0-rc.2; `src/upsample/`, `tests/upsample_memory.rs` with the epoch settle on main) |
| `harden/upsample-cut-rc5` | 2026-11-28 | upsampled view build-up, release candidates and gate fixes: shipped in 0.10.0 (CHANGELOG 0.10.0 and 0.10.0-rc.2; `src/upsample/`, `tests/upsample_memory.rs` with the epoch settle on main) |
| `harden/upsample-cut-rc6` | 2026-11-28 | upsampled view build-up, release candidates and gate fixes: shipped in 0.10.0 (CHANGELOG 0.10.0 and 0.10.0-rc.2; `src/upsample/`, `tests/upsample_memory.rs` with the epoch settle on main) |
| `harden/upsample-fuzz-wait` | 2026-11-28 | upsampled view build-up, release candidates and gate fixes: shipped in 0.10.0 (CHANGELOG 0.10.0 and 0.10.0-rc.2; `src/upsample/`, `tests/upsample_memory.rs` with the epoch settle on main) |
| `harden/upsample-pool` | 2026-11-28 | upsampled view build-up, release candidates and gate fixes: shipped in 0.10.0 (CHANGELOG 0.10.0 and 0.10.0-rc.2; `src/upsample/`, `tests/upsample_memory.rs` with the epoch settle on main) |
| `harden/upsample-rc-diag` | 2026-11-27 | upsampled view build-up, release candidates and gate fixes: shipped in 0.10.0 (CHANGELOG 0.10.0 and 0.10.0-rc.2; `src/upsample/`, `tests/upsample_memory.rs` with the epoch settle on main) |
| `harden/upsample-rc1-release` | 2026-11-28 | upsampled view build-up, release candidates and gate fixes: shipped in 0.10.0 (CHANGELOG 0.10.0 and 0.10.0-rc.2; `src/upsample/`, `tests/upsample_memory.rs` with the epoch settle on main) |
| `harden/upsample-rc2` | 2026-11-30 | upsampled view build-up, release candidates and gate fixes: shipped in 0.10.0 (CHANGELOG 0.10.0 and 0.10.0-rc.2; `src/upsample/`, `tests/upsample_memory.rs` with the epoch settle on main) |
| `harden/upsample-rc2-s1` | 2026-11-30 | upsampled view build-up, release candidates and gate fixes: shipped in 0.10.0 (CHANGELOG 0.10.0 and 0.10.0-rc.2; `src/upsample/`, `tests/upsample_memory.rs` with the epoch settle on main) |
| `harden/upsample-rc2-squash` | 2026-11-30 | upsampled view build-up, release candidates and gate fixes: shipped in 0.10.0 (CHANGELOG 0.10.0 and 0.10.0-rc.2; `src/upsample/`, `tests/upsample_memory.rs` with the epoch settle on main) |
| `harden/upsample-rc3-legs` | 2026-11-28 | upsampled view build-up, release candidates and gate fixes: shipped in 0.10.0 (CHANGELOG 0.10.0 and 0.10.0-rc.2; `src/upsample/`, `tests/upsample_memory.rs` with the epoch settle on main) |
| `harden/upsample-rc4-legs` | 2026-11-28 | upsampled view build-up, release candidates and gate fixes: shipped in 0.10.0 (CHANGELOG 0.10.0 and 0.10.0-rc.2; `src/upsample/`, `tests/upsample_memory.rs` with the epoch settle on main) |
| `harden/upsample-readme` | 2026-11-30 | README subsection and COPR note: already on main (README "Listening in DSD128 and DSD256", `docs/install/packages.md`); the release-pages check itself is brought in separately |
| `harden/upsample-readme-facts` | 2026-11-30 | README subsection and COPR note: already on main (README "Listening in DSD128 and DSD256", `docs/install/packages.md`); the release-pages check itself is brought in separately |
| `harden/upsample-readme2` | 2026-11-30 | README subsection and COPR note: already on main (README "Listening in DSD128 and DSD256", `docs/install/packages.md`); the release-pages check itself is brought in separately |
| `harden/upsample-scratch` | 2026-11-28 | upsampled view build-up, release candidates and gate fixes: shipped in 0.10.0 (CHANGELOG 0.10.0 and 0.10.0-rc.2; `src/upsample/`, `tests/upsample_memory.rs` with the epoch settle on main) |
| `harden/upsample-scrub-roles` | 2026-11-28 | upsampled view build-up, release candidates and gate fixes: shipped in 0.10.0 (CHANGELOG 0.10.0 and 0.10.0-rc.2; `src/upsample/`, `tests/upsample_memory.rs` with the epoch settle on main) |
| `harden/upsample-soak-maxread` | 2026-11-28 | upsampled view build-up, release candidates and gate fixes: shipped in 0.10.0 (CHANGELOG 0.10.0 and 0.10.0-rc.2; `src/upsample/`, `tests/upsample_memory.rs` with the epoch settle on main) |
| `harden/upsample-soak-nodirect` | 2026-11-28 | upsampled view build-up, release candidates and gate fixes: shipped in 0.10.0 (CHANGELOG 0.10.0 and 0.10.0-rc.2; `src/upsample/`, `tests/upsample_memory.rs` with the epoch settle on main) |
| `harden/upsample-view` | 2026-11-26 | upsampled view build-up, release candidates and gate fixes: shipped in 0.10.0 (CHANGELOG 0.10.0 and 0.10.0-rc.2; `src/upsample/`, `tests/upsample_memory.rs` with the epoch settle on main) |
| `harden/upsample-view-0.9.1` | 2026-11-30 | upsampled view build-up, release candidates and gate fixes: shipped in 0.10.0 (CHANGELOG 0.10.0 and 0.10.0-rc.2; `src/upsample/`, `tests/upsample_memory.rs` with the epoch settle on main) |
| `main` |  | merge-bot commit on main itself |
| `pipeline/setup` | 2026-12-02 | already merged to main (pull request 1) |
| `release/0.9.1-c2` | 2026-11-25 | 0.9.1 release candidates and drafts: v0.9.1 is public and CHANGELOG lists it |
| `release/0.9.1-c4` | 2026-11-25 | 0.9.1 release candidates and drafts: v0.9.1 is public and CHANGELOG lists it |
| `release/0.9.1-c5` | 2026-11-25 | 0.9.1 release candidates and drafts: v0.9.1 is public and CHANGELOG lists it |
| `release/0.9.1-c6` | 2026-11-25 | 0.9.1 release candidates and drafts: v0.9.1 is public and CHANGELOG lists it |
| `release/0.9.1-c7` | 2026-11-25 | 0.9.1 release candidates and drafts: v0.9.1 is public and CHANGELOG lists it |
| `release/0.9.1-cand` | 2026-11-25 | 0.9.1 release candidates and drafts: v0.9.1 is public and CHANGELOG lists it |

Old `-dev` and the older public repository: their unpublished branches are the same families (0.9.1 candidates, `cli-trim-560`, `fix/628-estale-631-eio`, `pcm-dsd2pcm`, `batch/0.9.0-dsd2pcm`, release-0.10.0 review branches, `store-apps`; CHANGELOG records #560, #628, #631, dsd2pcm 0.2 and CasaOS) and stay as they are. Not confirmed as shipped, so left as reference only: `deploy/truenas-catalog-sync`, `docs/perf-disc-label`, `docs/system-rollout`, `measure/read-trace`, `docs/facts-update`, `pipeline/public-checks`.

## Pull requests

- GitHub bot pull requests 656, 657, 658 (cargo, cargo-fuzz and cargo-winfsp groups): skip. Every one has red checks on GitHub, and a three-crate group bump needs the lab checks and a look at each crate. Dependabot raises them again; the twin flow takes them one at a time.
- GitHub bot pull request 619 (ruff 0.17.3 to 0.17.5): take, but not done: `.github/requirements/ruff.txt` is installed with `--require-hashes` and I do not have the hash list the bot proposed for the same wheels; I did not guess it. Open work: add the bot's list and bring the bump in.
- Pull request 540 (the owner's): parked, see above.

## Issues

- The importer has not made twins for the 24 open GitHub issues listed in the survey (#674 down to #280). I cannot create issues: the importer must run.
- Internal duplicates in the old repositories: none to close.
- Internal-only issues (the 14 in `aclater/agents`): release review records for 0.9.1 and 0.10.0 and one lab note; all describe finished releases. Not moved. #729 (owner: release the upsampling) is done by 0.10.0 and the owner can close it.

## Needs the owner

1. Archive `aclater/sacdfs-dev` and the old public-history repository as read-only references, and move the superseded and parked branches under `archive/` (I may not push that namespace). Recommendation: yes.
2. `ci/lab-gates`: pull request or leave to me.
3. Pull request 540: rebase or drop. Recommendation: rebase later.
4. TrueNAS catalog patch: keep parked.
5. Run the importer for the 24 unpaired GitHub issues.

## See also

- [Reconcile survey](RECONCILE-SURVEY.md): the machine-made survey it started from
- [Parked work](parked-work.md): the branches left parked

Part of the [DSD Toolbox](https://github.com/dsd-toolbox/dsd-toolbox).
