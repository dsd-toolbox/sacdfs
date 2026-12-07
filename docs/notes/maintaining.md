[sacdfs](../../README.md) › [Documentation](../README.md) › [Engineering records](README.md) › Maintaining sacdfs

# Maintaining sacdfs

A record of how the maintainers run issues and CI, moved out of CONTRIBUTING.md. Outside
contributors do not need it; [CONTRIBUTING.md](../../CONTRIBUTING.md) is the page for them.

## Issues: milestones, labels and claiming

Every open issue says which release it is for, how important it is, where it stands and what kind
of work it is.

- **Milestone:** the release it is planned for, `Docs` for documentation-only work (it merges to
  `main` without a release), or `Later`. Umbrella issues have none.
- **Priority:** `P1` must be in its milestone's release; `P2` is planned for it and can slip one
  release; `P3` is nice to have.
- **Status:** `status: in progress` (claimed), `status: in review` (a PR is open),
  `status: fixed on main` (merged; the issue stays open until the release ships and has been
  verified), `status: needs decision` (waiting on the maintainer).
- **Type:** `bug`, `enhancement`, `performance`, `documentation`, `plan`, or `tracking`.

**Claiming.** Before starting on an issue, check that nobody has claimed it. Comment
`Claimed by <your name>` and add `status: in progress`. If you stop without a PR, say so and remove
the label. When you open a PR, switch the label to `status: in review`; the PR says `Closes #N`
only if it fully resolves the issue, else `Part of #N`. Do not start on an issue someone else has
claimed; ask on it.

## How CI is kept fast

- A pull request's required checks finish in about 6 minutes. A new push cancels the superseded
  run (`concurrency`, per workflow and ref); runs on main, tags and schedules are never cancelled.
- Rust jobs restore a cargo cache that only main writes (`Swatinem/rust-cache`, `save-if`). A job
  that main never runs reads another job's cache with `shared-key` and saves none.
- A pull request that changes only Markdown files (other than `docs/options.md`) skips the build
  and test jobs. A required check must still report, and a workflow skipped by a `paths` filter
  leaves its checks pending, so workflows with required checks call
  `.github/workflows/changes.yml` and skip jobs by `if` (a skipped job reports success), or by
  step for a matrix job. `changes.yml` also says whether a pull request touches Rust or CI files,
  the container image's files or `.github`; a pull request that touches none reports those checks
  as skipped.
- The macOS and Windows workflows run on a pull request only when platform-specific code changes,
  and always on main pushes, release tags and a nightly schedule, as do the container and `nfs`
  checks. Only workflows with no required check use `paths` or `paths-ignore`, such as the
  informational benchmark ([performance](performance-measurements.md#the-ci-benchmark)).
- Keep new jobs short, and put slow, rarely-failing ones on main, tags or a schedule.

## See also

- [Engineering records](README.md)
- [Releasing](../release.md)

Part of the [DSD Toolbox](https://github.com/dsd-toolbox/dsd-toolbox).
