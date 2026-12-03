#!/bin/bash
# Builds the signed apt repository tree (#74) with reprepro:
#   packaging/apt-repo.sh SITE DEBDIR KEYID
# SITE is the tree to publish (the gh-pages checkout; may be empty). Every .deb already in
# SITE/pool stays, the .deb files in DEBDIR are added, and dists/ and pool/ are rebuilt from
# them, so older versions stay installable. KEYID is a key in the current GnuPG home
# (GNUPGHOME) that signs Release (InRelease and Release.gpg). One suite, "stable", for every
# release the package supports (it is the same package on all of them; see
# docs/install/packages.md). The public key is written to SITE/sacdfs-archive-keyring.asc, with
# sacdfs.sources, the file users copy to /etc/apt/sources.list.d/. APT_URL is where SITE is
# served (default: the project's GitHub Pages).
set -euo pipefail
site=$1 debdir=$2 keyid=$3
url=${APT_URL:-https://dsd-toolbox.github.io/sacdfs}
fail() { echo "FAIL: $*" >&2; exit 1; }
[[ $keyid =~ ^[0-9A-Fa-f]{16,40}$ ]] || fail "KEYID is not a key id or fingerprint"
mkdir -p "$site"
site=$(cd "$site" && pwd)
work=$(mktemp -d)
trap 'rm -rf "$work"' EXIT
mkdir "$work/in" "$work/repo" "$work/repo/conf"

# Old pool first, then the new files; a file name present in both must be the same bytes.
while IFS= read -r -d '' f; do cp -n "$f" "$work/in/"; done < <(find "$site/pool" -name '*.deb' -print0 2>/dev/null)
while IFS= read -r -d '' f; do
    if [[ -e $work/in/${f##*/} ]]; then
        cmp -s "$f" "$work/in/${f##*/}" || fail "${f##*/} is in the pool with other contents"
    else
        cp "$f" "$work/in/"
    fi
done < <(find "$debdir" -maxdepth 1 -name 'sacdfs_*.deb' -print0)
compgen -G "$work/in/sacdfs_*.deb" >/dev/null || fail "no sacdfs .deb files"

cat > "$work/repo/conf/distributions" <<CONF
Origin: sacdfs
Label: sacdfs
Codename: stable
Suite: stable
Architectures: amd64 arm64
Components: main
Description: sacdfs packages
SignWith: $keyid
CONF
for f in "$work/in"/sacdfs_*.deb; do
    reprepro -b "$work/repo" --silent includedeb stable "$f"
done

rm -rf "$site/dists" "$site/pool"
cp -r "$work/repo/dists" "$work/repo/pool" "$site/"
gpg --batch --yes --armor --export "$keyid" > "$site/sacdfs-archive-keyring.asc"
[[ -s $site/sacdfs-archive-keyring.asc ]] || fail "public key not exported"
cat > "$site/sacdfs.sources" <<SRC
Types: deb
URIs: $url
Suites: stable
Components: main
Architectures: amd64 arm64
Signed-By: /etc/apt/keyrings/sacdfs-archive-keyring.asc
SRC
touch "$site/.nojekyll"
cat > "$site/index.html" <<'HTML'
<!doctype html><title>sacdfs apt repository</title>
<p>This is the apt repository of <a href="https://github.com/dsd-toolbox/sacdfs">sacdfs</a>.
How to use it: <a href="https://github.com/dsd-toolbox/sacdfs/blob/main/docs/install/packages.md">the packages guide</a>.
HTML
# The tree verifies against its own public key.
vhome=$(mktemp -d)
gpg --homedir "$vhome" --batch --import "$site/sacdfs-archive-keyring.asc" 2>/dev/null
gpg --homedir "$vhome" --batch --verify "$site/dists/stable/InRelease" >/dev/null 2>&1 || fail "InRelease does not verify"
rm -rf "$vhome"
echo "apt repository in $site: $(cd "$site" && find pool -name '*.deb' | sort | tr '\n' ' ')"
