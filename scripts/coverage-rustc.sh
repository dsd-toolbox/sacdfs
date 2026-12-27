#!/usr/bin/env bash
# RUSTC_WRAPPER for the nightly coverage job: compiles the crates from the registry without coverage counters.
# cargo-llvm-cov puts `-C instrument-coverage` on every crate, but its report leaves the registry's crates out.
# In the upsampling engine (dsd-upsample, dsd-dsp) the counters cost far more time than the arithmetic: a test of
# 2 seconds took minutes, and the job ran into its time limit (#1171). sacdfs's own crates keep their counters.
set -euo pipefail

case ${CARGO_MANIFEST_DIR:-} in
  */registry/src/*) ;;
  *) exec "$@" ;;
esac

args=()
while [ $# -gt 0 ]; do
  if [ "$1" = -C ] && [ "${2:-}" = instrument-coverage ]; then
    shift 2
  elif [ "$1" = -Cinstrument-coverage ]; then
    shift
  else
    args+=("$1")
    shift
  fi
done
exec "${args[@]}"
