# `make check` is the one command a change must pass before it is pushed; the lint job in
# .github/workflows/ci.yml runs the same target, so the two cannot drift. Quiet when green
# (one line per step), the full output of the step that fails, non-zero exit on any failure.
# Heavy checks (the FUSE tests, Miri, the fuzz targets with AddressSanitizer, valgrind, soak, benchmarks, cargo-deny,
# the other platforms) stay CI jobs.

RUFF ?= ruff
SHELLCHECK ?= shellcheck

.PHONY: check
check:
	@fail=0; \
	step() { name=$$1; shift; \
	  if out=$$("$$@" 2>&1); then echo "ok    $$name"; \
	  else echo "FAIL  $$name"; printf '%s\n' "$$out"; fail=1; fi; }; \
	step "cargo fmt"            cargo fmt --all --check; \
	step "cargo fmt (winfsp)"   cargo fmt --manifest-path winfsp/Cargo.toml --check; \
	step "shellcheck"           sh -c "git ls-files -z '*.sh' deploy/sacdfs-ctl | xargs -0 $(SHELLCHECK)"; \
	step "ruff"                 $(RUFF) check; \
	step "check-copies"         sh .github/scripts/check-copies.sh; \
	step "check-binaries"       sh .github/scripts/check-binaries.sh; \
	step "third-party licences" python3 -I scripts/third-party-licenses.py --check; \
	step "clippy"               cargo clippy --all-targets --locked -- -D warnings; \
	step "unit tests (cargo)"   cargo test --locked --lib --bins; \
	step "unit tests (python)"  sh -c 'for t in scripts/test_*.py; do python3 -I "$$t" || exit 1; done'; \
	if [ $$fail -ne 0 ]; then echo "make check: FAILED"; exit 1; fi; \
	echo "make check: all steps passed"
