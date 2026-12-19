# COPR builds the source RPM with `make -f .copr/Makefile srpm outdir=... spec=...` (source type "SCM",
# method "make srpm", triggered by the webhook on a tag push). It runs in a checkout of the tag, with
# network, so the crates are vendored here (packaging/make-srpm.sh, #460) and the build itself is offline.
# `spec` is COPR's path to the spec, which packaging/make-srpm.sh does not use.
srpm:
	test -n "$(outdir)"
	dnf -y install cargo rust gcc git rpm-build xz
	packaging/make-srpm.sh HEAD "$(outdir)"
