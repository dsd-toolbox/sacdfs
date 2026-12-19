#!/bin/bash
# Builds the signed apt repository tree (#74) with apt-ftparchive (apt-utils; reprepro keeps one version per package):
#   packaging/apt-repo.sh SITE DEBDIR KEYID
# SITE is the tree to publish (the gh-pages checkout; may be empty). Every .deb already in
# SITE/pool stays, the .deb files in DEBDIR are added, and dists/ and pool/ are rebuilt from
# them, so older versions stay installable. KEYID is a key in the current GnuPG home
# (GNUPGHOME) that signs Release (InRelease and Release.gpg). One suite, "stable", for every
# release the package supports (it is the same package on all of them; see
# docs/install/packages.md). The public key is written to SITE/sacdfs-archive-keyring.asc, with
# sacdfs.sources, the file users copy to /etc/apt/sources.list.d/. APT_URL is where SITE is
# served (default: the project's GitHub Pages). APT_KEY_FPR, when set, is the full fingerprint
# the signing key must have (the one in the guide); another key fails the build. Needs
# apt-ftparchive (package apt-utils) and gpg.
set -euo pipefail
site=$1 debdir=$2 keyid=$3
url=${APT_URL:-https://dsd-toolbox.github.io/sacdfs}
fail() { echo "FAIL: $*" >&2; exit 1; }
[[ $keyid =~ ^[0-9A-Fa-f]{16,40}$ ]] || fail "KEYID is not a key id or fingerprint"
if [[ -n ${APT_KEY_FPR:-} ]]; then
    want=$(tr -d ' ' <<< "$APT_KEY_FPR" | tr a-f A-F)
    [[ $want =~ ^[0-9A-F]{40}$ ]] || fail "APT_KEY_FPR is not a full fingerprint"
    have=$(gpg --batch --with-colons --fingerprint "$keyid" | awk -F: '/^fpr/ {print $10; exit}' | tr a-f A-F)
    [[ $have == "$want" ]] || fail "the signing key's fingerprint is not the pinned one"
fi
command -v apt-ftparchive >/dev/null || fail "apt-ftparchive is not installed (package apt-utils)"
mkdir -p "$site"
site=$(cd "$site" && pwd)
work=$(mktemp -d)
trap 'rm -rf "$work"' EXIT
mkdir "$work/in" "$work/repo"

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

# Every .deb stays in the pool, so every version is in the index (apt-ftparchive lists them all).
pool=$work/repo/pool/main/s/sacdfs
mkdir -p "$pool"
cp "$work/in"/sacdfs_*.deb "$pool/"
dist=$work/repo/dists/stable
for arch in amd64 arm64; do
    mkdir -p "$dist/main/binary-$arch"
    (cd "$work/repo" && apt-ftparchive --arch "$arch" packages pool > "dists/stable/main/binary-$arch/Packages")
    gzip -9nk "$dist/main/binary-$arch/Packages"
done
(cd "$dist" && apt-ftparchive \
    -o APT::FTPArchive::Release::Origin=sacdfs \
    -o APT::FTPArchive::Release::Label=sacdfs \
    -o APT::FTPArchive::Release::Codename=stable \
    -o APT::FTPArchive::Release::Suite=stable \
    -o APT::FTPArchive::Release::Architectures="amd64 arm64" \
    -o APT::FTPArchive::Release::Components=main \
    -o APT::FTPArchive::Release::Description="sacdfs packages" \
    release . > ../Release.tmp) && mv "$dist/../Release.tmp" "$dist/Release"
gpg --batch --yes --default-key "$keyid" --clearsign -o "$dist/InRelease" "$dist/Release"
gpg --batch --yes --default-key "$keyid" --armor --detach-sign -o "$dist/Release.gpg" "$dist/Release"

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
# The landing page: the project's logo and favicon (docs/assets) and a strip of the sibling tools.
src=$(cd "$(dirname "${BASH_SOURCE[0]}")/.." && pwd)
cp "$src/docs/assets/icon.svg" "$site/icon.svg"
cp "$src/docs/assets/icon.svg" "$site/favicon.svg"
cp "$src/docs/assets/icon.ico" "$site/favicon.ico"
rm -rf "$site/family"
mkdir "$site/family"
cp "$src"/docs/assets/family/*.svg "$site/family/"
cat > "$site/index.html" <<'HTML'
<!doctype html>
<html lang="en">
<head>
<meta charset="utf-8">
<meta name="viewport" content="width=device-width, initial-scale=1">
<meta name="color-scheme" content="light dark">
<title>sacdfs apt repository</title>
<link rel="icon" href="favicon.svg" type="image/svg+xml">
<link rel="icon" href="favicon.ico" sizes="any">
<style>
  :root { color-scheme: light dark; --fg: #1b1f2a; --bg: #ffffff; --link: #1f4fd1; --rule: #c9cfdc; }
  @media (prefers-color-scheme: dark) { :root { --fg: #e8ecf6; --bg: #14182a; --link: #9bbcff; --rule: #3a4260; } }
  body { font: 1rem/1.55 system-ui, sans-serif; color: var(--fg); background: var(--bg); max-width: 40rem; margin: 3rem auto; padding: 0 1rem; }
  a { color: var(--link); }
  header { display: flex; align-items: center; gap: 1rem; }
  header img { width: 64px; height: 64px; }
  h1 { margin: 0; font-size: 1.6rem; }
  nav { margin-top: 3rem; padding-top: 1rem; border-top: 1px solid var(--rule); }
  nav p { margin: 0 0 .75rem; }
  nav ul { list-style: none; margin: 0; padding: 0; display: flex; flex-wrap: wrap; gap: 1rem 1.25rem; }
  nav a { display: flex; align-items: center; gap: .5rem; }
  nav img { width: 32px; height: 32px; }
</style>
</head>
<body>
<header>
<img src="icon.svg" alt="" width="64" height="64">
<h1>sacdfs apt repository</h1>
</header>
<main>
<p>This is the apt repository of <a href="https://github.com/dsd-toolbox/sacdfs">sacdfs</a>.
How to use it: <a href="https://github.com/dsd-toolbox/sacdfs/blob/main/docs/install/packages.md">the packages guide</a>.</p>
</main>
<nav aria-label="Other dsd-toolbox tools">
<p>sacdfs is part of <a href="https://github.com/dsd-toolbox">dsd-toolbox</a>.</p>
<ul>
<li><a href="https://github.com/dsd-toolbox/dsd-toolbox"><img src="family/dsdbox.svg" alt="" width="32" height="32">dsdbox</a></li>
<li><a href="https://github.com/dsd-toolbox/dsd2pcm-rs"><img src="family/dsd2pcm-rs.svg" alt="" width="32" height="32">dsd2pcm-rs</a></li>
<li><a href="https://github.com/dsd-toolbox/dsd-upsample-rs"><img src="family/dsd-upsample-rs.svg" alt="" width="32" height="32">dsd-upsample-rs</a></li>
<li><a href="https://github.com/dsd-toolbox/dsd-measure"><img src="family/dsd-measure.svg" alt="" width="32" height="32">dsd-measure</a></li>
<li><a href="https://github.com/dsd-toolbox/ffmpeg-dsf"><img src="family/ffmpeg-dsf.svg" alt="" width="32" height="32">ffmpeg-dsf</a></li>
<li><a href="https://github.com/dsd-toolbox/dsdup-gst"><img src="family/dsdup-gst.svg" alt="" width="32" height="32">dsdup-gst</a></li>
</ul>
</nav>
</body>
</html>
HTML
# The tree verifies against its own public key.
vhome=$(mktemp -d)
gpg --homedir "$vhome" --batch --import "$site/sacdfs-archive-keyring.asc" 2>/dev/null
gpg --homedir "$vhome" --batch --verify "$site/dists/stable/InRelease" >/dev/null 2>&1 || fail "InRelease does not verify"
rm -rf "$vhome"
echo "apt repository in $site: $(cd "$site" && find pool -name '*.deb' | sort | tr '\n' ' ')"
