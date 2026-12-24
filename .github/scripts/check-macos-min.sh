#!/bin/sh
# SPDX-License-Identifier: GPL-3.0-or-later
# Fails unless each program starts on macOS VERSION, no newer one: the build machine's Xcode must not raise
# the oldest macOS that docs/install/macos.md names, and neither must a C library built into the program.
#   sh .github/scripts/check-macos-min.sh VERSION FILE...
set -eu
want=$1
shift
[ $# -ge 1 ] || { echo "no file given" >&2; exit 2; }
fail=0
for f in "$@"; do
  # LC_BUILD_VERSION has "minos", the older LC_VERSION_MIN_MACOSX has "version".
  got=$(otool -l "$f" | awk '/cmd LC_BUILD_VERSION/ { b = 1 } /cmd LC_VERSION_MIN_MACOSX/ { v = 1 }
    b && $1 == "minos" { print $2; exit } v && $1 == "version" { print $2; exit }')
  if [ "$got" = "$want" ]; then
    echo "ok    $f: macOS $got"
  else
    echo "::error::$f: needs macOS ${got:-unknown}, must stay at $want"
    fail=1
  fi
done
exit $fail
