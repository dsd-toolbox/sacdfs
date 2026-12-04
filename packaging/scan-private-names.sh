#!/bin/bash
# Fails when a private name is in the tree to publish (#74):
#   packaging/scan-private-names.sh SITE
# PRIVATE_NAMES (optional) is an extra extended regular expression. The release log is public,
# so this prints only the path of a file that matched, never the matching text.
set -euo pipefail
site=$1
pat='\.home\.arpa\b|\b(192\.168|10\.[0-9]+)\.[0-9]+\.[0-9]+\b'
[[ -z ${PRIVATE_NAMES:-} ]] || pat="$pat|$PRIVATE_NAMES"
bad=0
while IFS= read -r -d '' f; do
    # The package files are binary but their control data and file lists are text.
    case $f in
        *.deb) { dpkg-deb -I "$f"; dpkg-deb -c "$f"; } > /dev/null 2>&1 || { echo "::error::cannot read ${f#"$site"/}"; bad=1; continue; }
               hit=$({ dpkg-deb -I "$f"; dpkg-deb -c "$f"; } 2>&1 | grep -cEi -- "$pat" || :) ;;
        *) hit=$(grep -cEi -- "$pat" "$f" || :) ;;
    esac
    if [[ $hit -gt 0 ]]; then echo "::error::private name in ${f#"$site"/}"; bad=1; fi
done < <(find "$site" -type f -not -path "$site/.git/*" -print0 | sort -z)
[[ $bad -eq 0 ]] || { echo "::error::private names in the tree to publish"; exit 1; }
echo "no private names in the tree to publish"
