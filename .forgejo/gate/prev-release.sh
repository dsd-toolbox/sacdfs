#!/bin/sh
# The highest final release tag below the version in Cargo.toml (or $1), from the public repository's tags
# (read only). usage: prev-release.sh [VERSION]
v=${1:-$(sed -n 's/^version = "\(.*\)"$/\1/p' Cargo.toml | head -n 1)}
v=${v%%-*}
git ls-remote --tags https://github.com/dsd-toolbox/sacdfs 'refs/tags/v[0-9]*' | sed 's|.*refs/tags/v||' | grep -v '[-^]' \
  | { cat; echo "$v"; } | sort -uV | grep -B1 -x "$v" | head -n 1 | grep -vx "$v" | sed 's/^/v/' | grep . \
  || { echo "no previous final release below $v" >&2; exit 1; }
