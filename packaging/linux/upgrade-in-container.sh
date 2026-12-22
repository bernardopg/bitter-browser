#!/bin/sh
# Checks that a person's data survives the upgrade of an installed package
# (OPS-01.1, docs/distribution.md). Run on a machine with Docker, from
# anywhere:
#
#   packaging/linux/upgrade-in-container.sh IMAGE deb|rpm|pacman OLD_VERSION OLD_PKG_DIR VERSION PKG_DIR
#
# OLD_PKG_DIR holds the package of the earlier release and its source
# archive, as published; PKG_DIR the package to upgrade to. Both are laid
# out as packaging/linux/test-install.sh expects them.
#
# 1. As root, with the container's usual confinement: install the earlier
#    release and what the check needs, then keep the result as an image.
#    The earlier release's own test-install.sh does this, because the one
#    here checks what the new package holds.
# 2. As the user `probe`, in a container that lets bubblewrap work: use the
#    browser (scripts/profile-upgrade-check.py seed).
# 3. As root, with the usual confinement again: upgrade the package. The
#    earlier one added the update repository, which can offer a published
#    package of the same version, so the executable is compared with the
#    one in PKG_DIR.
# 4. As in step 2: open the same profile with the new version (verify).
#
# Root never gets the relaxed options, which make the host's /proc/sys
# writable: see packaging/linux/probe-in-container.sh.
set -eu

usage='usage: upgrade-in-container.sh IMAGE deb|rpm|pacman OLD_VERSION OLD_PKG_DIR VERSION PKG_DIR'
image=${1:?$usage}
format=${2:?$usage}
old_version=${3:?$usage}
old_pkgs=$(realpath "${4:?$usage}")
version=${5:?$usage}
pkgs=$(realpath "${6:?$usage}")
source=$(CDPATH='' cd -- "$(dirname -- "$0")/../.." && pwd)
name="bitter-upgrade-$$"
old_source=$(mktemp -d "${TMPDIR:-/tmp}/bitter-upgrade.XXXXXX")

# shellcheck disable=SC2329  # called by the EXIT trap
cleanup() {
    docker rm -f "$name" >/dev/null 2>&1 || true
    docker rmi -f "$name" >/dev/null 2>&1 || true
    rm -rf "$old_source"
}
trap cleanup EXIT
trap 'exit 130' INT TERM

chmod 755 "$old_source"
tar -xzf "$old_pkgs/bitter-browser-$old_version.tar.gz" -C "$old_source" --strip-components=1

# Installs a package as root in the image and keeps the result as the image.
install_as_root() {
    # `docker commit` keeps the user of the last step, so root is named.
    docker run --name "$name" --user root -e BITTER_KEEP_FOR_PROBE=1 \
        -v "$2:/src:ro" -v "$3:/pkgs:ro" "$1" \
        sh /src/packaging/linux/test-install.sh "$format" "$4" /pkgs
    docker commit "$name" "$name" >/dev/null
    docker rm "$name" >/dev/null
}

# Runs one step of the check as the user `probe` and keeps its home directory.
as_probe() {
    docker run --name "$name" --user probe -e HOME=/home/probe -e GDK_BACKEND=x11 \
        --security-opt seccomp=unconfined --security-opt systempaths=unconfined \
        --security-opt apparmor=unconfined -v "$source:/src:ro" "$name" \
        /src/scripts/headless-session.sh -- timeout 180 python3 /src/scripts/profile-upgrade-check.py \
        "$1" --home /home/probe/upgrade /usr/bin/bitter-ui
    docker commit "$name" "$name" >/dev/null
    docker rm "$name" >/dev/null
}

echo "Step 1: install $format $old_version on $image"
install_as_root "$image" "$old_source" "$old_pkgs" "$old_version"
echo "Step 2: use Bitter Browser $old_version"
as_probe seed
echo "Step 3: upgrade to $version"
install_as_root "$name" "$source" "$pkgs" "$version"
docker run --rm -v "$pkgs:/pkgs:ro" "$name" sh -euc '
    case $1 in
        deb) dpkg-deb --fsys-tarfile "/pkgs/bitter-browser_$2-1_$(dpkg --print-architecture).deb" \
                | tar -xO ./usr/bin/bitter-ui > /tmp/bitter-ui ;;
        pacman) tar -xOf "/pkgs/pkg/bitter-browser-$2-1-x86_64.pkg.tar.zst" usr/bin/bitter-ui > /tmp/bitter-ui ;;
        rpm) rpm -qp --dump "$(find /pkgs -name "bitter-browser-$2-1.*.$(uname -m).rpm" | head -n 1)" 2>/dev/null \
                | sed -n "s|^/usr/bin/bitter-ui [0-9]* [0-9]* \([0-9a-f]*\) .*|\1|p" > /tmp/sum ;;
    esac
    [ "$1" = rpm ] || sha256sum < /tmp/bitter-ui | cut -d " " -f 1 > /tmp/sum
    installed=$(sha256sum < /usr/bin/bitter-ui | cut -d " " -f 1)
    [ "$installed" = "$(cat /tmp/sum)" ] || {
        echo "The installed bitter-ui is not the one of the package: $installed, expected $(cat /tmp/sum)" >&2
        exit 1
    }
    echo "The installed bitter-ui is the one of the package"
' sh "$format" "$version"
echo "Step 4: open the profile with Bitter Browser $version"
as_probe verify
