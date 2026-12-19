#!/bin/bash
# Wrapper: the shared Miri runner and its tables live in scripts/ so the public
# GitHub workflows can use them after .forgejo/ is stripped on publish.
exec "$(dirname "$0")/../../scripts/miri.sh" "$@"
