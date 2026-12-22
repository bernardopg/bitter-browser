#!/bin/sh
# Make signed, static APT, RPM and Flatpak repositories from verified release
# assets.
# Usage: build-update-repositories.sh VERSION ASSET_DIR OUTPUT_DIR FINGERPRINT
# Requires GnuPG, apt-ftparchive, dpkg-deb, createrepo_c, rpm, rpmsign,
# flatpak and ostree.
set -eu

here=$(CDPATH='' cd -- "$(dirname -- "$0")" && pwd)
version=${1:?usage: build-update-repositories.sh VERSION ASSET_DIR OUTPUT_DIR FINGERPRINT}
assets=$(realpath "${2:?}")
output=${3:?}
key=${4:?}
case $version in *[!0-9.]*) exit 2 ;; esac
printf '%s\n' "$version" | grep -Eq '^[0-9]+\.[0-9]+\.[0-9]+$'
case $key in *[!0-9A-Fa-f]*) exit 2 ;; esac
test "${#key}" -eq 40
test ! -e "$output" && test ! -L "$output" || { echo "Output already exists: $output" >&2; exit 1; }

work=$(mktemp -d "$(dirname -- "$output")/.bitter-update-repos.XXXXXXXX")
trap 'rm -rf "$work"' EXIT
trap 'exit 1' HUP INT TERM
mkdir -p "$work/site/rpm/Packages"
sums=$assets/bitter-browser-$version-sha256.txt

verify() {
    awk -v name="$1" '$2 == name && length($1) == 64 && $1 ~ /^[0-9a-f]+$/ { print; count++ } END { exit count != 1 }' "$sums" > "$work/checksum"
    (cd "$assets" && sha256sum -c "$work/checksum")
}

for arch in amd64 arm64; do
    name=bitter-browser_${version}-1_$arch.deb
    [ -f "$assets/$name" ] || continue
    verify "$name"
    test "$(dpkg-deb -f "$assets/$name" Package)" = bitter-browser
    test "$(dpkg-deb -f "$assets/$name" Version)" = "$version-1"
    test "$(dpkg-deb -f "$assets/$name" Architecture)" = "$arch"
    apt=$work/site/apt/$arch
    mkdir -p "$apt/pool"
    install -m644 "$assets/$name" "$apt/pool/"
    (
        cd "$apt"
        apt-ftparchive packages pool > Packages
        gzip -n -9 -c Packages > Packages.gz
        apt-ftparchive -o APT::FTPArchive::Release::Origin="Bitter Browser" \
            -o APT::FTPArchive::Release::Architectures="$arch" release . > "$work/Release"
        mv "$work/Release" Release
        gpg --batch --local-user "$key" --output InRelease --clearsign Release
        gpg --batch --local-user "$key" --output Release.gpg --armor --detach-sign Release
    )
done
test -d "$work/site/apt"

for arch in x86_64 aarch64; do
    set -- "$assets"/bitter-browser-"$version"-1.*."$arch".rpm
    [ -f "$1" ] || continue
    test "$#" -eq 1
    name=${1##*/}
    verify "$name"
    test "$(rpm -qp --qf '%{NAME} %{VERSION} %{ARCH}' "$1")" = "bitter-browser $version $arch"
    package=$work/site/rpm/Packages/$name
    install -m644 "$1" "$package"
    # The RPM stored here is signed separately from upstream release assets.
    rpmsign --define "_gpg_name $key" --addsign "$package"
done
test -n "$(ls -A "$work/site/rpm/Packages")"
createrepo_c "$work/site/rpm"
gpg --batch --local-user "$key" --armor --detach-sign "$work/site/rpm/repodata/repomd.xml"

set --
for arch in x86_64 aarch64; do
    name=bitter-browser-$version-$arch.flatpak
    [ -f "$assets/$name" ] || continue
    verify "$name"
    set -- "$@" "$assets/$name"
done
[ $# -gt 0 ] || { echo "No Flatpak bundle of $version in $assets" >&2; exit 1; }
sh "$here/build-flatpak-repository.sh" "$work/site/flatpak" "$key" \
    https://browser.bebitterbebetter.com.br/packages/flatpak/ "$@"

gpg --batch --export "$key" > "$work/site/bitter-browser-repositories.gpg"
gpg --batch --armor --export "$key" > "$work/site/bitter-browser-repositories.asc"
test -s "$work/site/bitter-browser-repositories.gpg"
# The publishing host may serve the files under a different account.
chmod -R a+rX "$work/site"
mv -T -- "$work/site" "$output"
