[sacdfs](../README.md) › [Documentation](README.md) › Packit and testing farm

# Packit and testing farm

[`.packit.yaml`](../.packit.yaml) configures Packit Service to build RPMs in Fedora Copr and
run [`plans/main.fmf`](../plans/main.fmf) on Testing Farm for `fedora-all` and `epel-10` on both
`x86_64` and `aarch64`, triggered on pushes to public `main` only.

No secrets are stored in this repository. Pull requests are not configured because they are not
pushed to GitHub.

## One-time setup outside the repository

A maintainer must do these steps once before Packit Service will run:

1. **Install the Packit GitHub App.** Open
   [Packit-as-a-Service](https://github.com/apps/packit-as-a-service) on GitHub and install it
   on the `dsd-toolbox` organisation, scoped to `dsd-toolbox/sacdfs` (or the whole organisation).
2. **Link a Fedora account (FAS).** Sign in to or create an account at
   [Fedora Account System](https://accounts.fedoraproject.org/). In your FAS profile settings,
   set **GitHub Username** to the GitHub account that installed the app.
   - If Packit cannot verify the account automatically, it opens an issue in its allowlist
     tracker and tags you. Reply with `/packit verify-fas <your-fas-username>`.
   - Until verified, commit statuses stay neutral with `Namespace is not allowed!`.
3. **Copr project (only if using a custom namespace).** As configured (`owner` and `project`
   omitted), Packit creates its own Copr project automatically under the `packit` namespace
   (`packit/dsd-toolbox-sacdfs-main`) and deletes it after 60 days of inactivity. It does not
   touch the existing release COPR project ([COPR](install/packages.md#fedora-and-rhel-copr-updates-through-dnf)),
   which continues to build release tags via `.copr/Makefile`.
   - If you instead want Packit to publish into your own Copr project (for example,
     `sacdfs-main`), create that project in [Copr](https://copr.fedorainfracloud.org/), add
     `packit` as a **builder** under **Settings → Permissions**, and set `owner`, `project`
     (and `preserve_project: true` to disable 60-day cleanup) in `.packit.yaml`.

Packages built by Packit Service must comply with Fedora Copr rules.

## Notes and limits

- **No native nightly trigger.** Packit Service only supports `pull_request`, `commit`, and
  `release` triggers; it has no built-in cron or nightly trigger. `.packit.yaml` therefore runs
  on `commit` to `main$`. If scheduled rebuilds are needed while `main` is quiet (for example,
  to catch Rawhide changes), use a separate scheduler outside `.packit.yaml`.
- **SRPM creation and vendoring.** `.packit.yaml` reuses [`packaging/sacdfs.spec`](../packaging/sacdfs.spec)
  and sets `srpm_build_deps` so Packit builds the SRPM in Copr rather than a restricted sandbox,
  running `cargo vendor` during `post-upstream-clone`. Verify on the first live run that
  `cargo vendor` succeeds in the Copr SRPM builder.
- **Testing Farm and FUSE.** Testing Farm's public ranch provisions full virtual machines with
  their own kernel (`how: virtual`), where `/dev/fuse` is normally present and the `fuse` module
  can be loaded, unlike unprivileged containers. However, Testing Farm's public documentation
  does not formally guarantee `/dev/fuse` across every compose and architecture.
  `plans/main.fmf` therefore runs only the installed-RPM smoke check and the non-FUSE unit tests
  (`cargo test --locked --lib --bins`). Once live runs confirm `/dev/fuse` works on the target
  composes, FUSE mount tests can be considered as a follow-up.
  The `fuse-probe` test in the plan only prints the kernel version and whether `/dev/fuse` exists
  and can be opened; it never fails the run. Results from the live runs (two per compose):

  | Compose | Architecture | Kernel | `/dev/fuse` exists | Opens | Runs |
  | --- | --- | --- | --- | --- | --- |
  | _pending live runs_ | | | | | 0 |

## See also

- [Linux packages](install/packages.md)
- [Releasing](release.md)

Part of the [DSD Toolbox](https://github.com/dsd-toolbox/dsd-toolbox).
