# For a COPR project of your own with source type "SCM" and method "make srpm": COPR then runs
# `make -f .copr/Makefile srpm outdir=... spec=...`. The releases do not use it: the release workflow
# gives COPR the source RPM of the release page (packaging/copr-build.py). It runs in a checkout, with
# network, so the crates are vendored here (packaging/make-srpm.sh, #460) and the build itself is offline.
# `spec` is COPR's path to the spec, which packaging/make-srpm.sh does not use.
srpm:
	test -n "$(outdir)"
	dnf -y install cargo rust gcc git rpm-build xz
	packaging/make-srpm.sh HEAD "$(outdir)"
