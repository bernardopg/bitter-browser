#!/bin/sh
# Bitter Browser installer.
#
#   curl -fsSL https://browser.bebitterbebetter.com.br/install.sh | sh
#   curl -fsSL https://browser.bebitterbebetter.com.br/install.sh | sh -s -- --method flatpak
#
# Options:
#   --method auto|deb|rpm|pacman|tarball|flatpak   (default: auto)
#   --version X.Y.Z    install this release instead of the latest one
#   --uninstall        remove what this method installed
#   --dry-run          resolve release metadata and print the install commands
#
# auto picks the native package for Debian/Ubuntu (.deb), Fedora and openSUSE
# Tumbleweed (.rpm) and Arch Linux (pacman), and the portable archive in
# ~/.local elsewhere. On Tumbleweed it replaces the portable archive that
# earlier versions of this script installed.
# The native packages then update with the system: the .deb and the .rpm add
# the signed Bitter Browser repository, and on Arch Linux this script adds
# the signed pacman repository and trusts its key. The Flatpak updates from
# a signed repository too, with `flatpak update`.
# Every download is checked against the release's SHA-256 checksum file
# before anything is installed. Read this script before piping it to sh.
set -eu

repo=bernardopg/bitter-browser
app_id=br.com.bebitterbebetter.browser.Bitter
# The key that signs the pacman repository (packaging/arch/bitter-browser-packages.asc).
pacman_key=A22AFBDCDAA14B6958228038CAEA87029C2D9818
zypper_repo=/etc/zypp/repos.d/bitter-browser.repo
pacman_conf=/etc/pacman.conf
flatpak_repo=https://browser.bebitterbebetter.com.br/packages/flatpak/
# Each architecture has its own pacman repository.
case $(uname -m) in
    aarch64) pacman_repo=bitter-browser-aarch64 ;;
    *) pacman_repo=bitter-browser ;;
esac
# The key of the RPM repository, as RPM writes it.
rpm_key=5f0aed1c11fd703645d97efeab96d0b89dfc79e5
method=auto
version=
uninstall=0
dry_run=0

say() { printf '%s\n' "$*"; }
die() { printf 'install.sh: %s\n' "$*" >&2; exit 1; }
valid_version() {
    case $1 in *[!0-9.]*) return 1 ;; esac
    printf '%s\n' "$1" | grep -Eq '^[0-9]+\.[0-9]+\.[0-9]+$'
}
run() {
    say "+ $*"
    [ "$dry_run" = 1 ] || "$@"
}

while [ $# -gt 0 ]; do
    case $1 in
        --method) method=${2:?--method needs a value}; shift 2 ;;
        --method=*) method=${1#--method=}; shift ;;
        --version) version=${2:?--version needs a value}; shift 2 ;;
        --version=*) version=${1#--version=}; shift ;;
        --uninstall) uninstall=1; shift ;;
        --dry-run) dry_run=1; shift ;;
        -h|--help) say 'Usage: install.sh [--method auto|deb|rpm|pacman|tarball|flatpak] [--version X.Y.Z] [--uninstall] [--dry-run]'; exit 0 ;;
        *) die "unknown option $1" ;;
    esac
done
version=${version#v}

[ "$(uname -s)" = Linux ] || die "Bitter Browser runs on Linux only."
need() { command -v "$1" >/dev/null 2>&1; }
if [ "$(id -u)" = 0 ]; then sudo=; elif need sudo; then sudo=sudo; elif need doas; then sudo=doas; else sudo=; fi
as_root() {
    if [ "$(id -u)" = 0 ] || [ -z "$sudo" ]; then run "$@"; else run "$sudo" "$@"; fi
}

distro_family() {
    [ -r /etc/os-release ] || { echo other; return; }
    # shellcheck disable=SC1091
    ids=$(. /etc/os-release; printf '%s %s' "${ID:-}" "${ID_LIKE:-}")
    case " $ids " in
        *" arch "*|*" archlinux "*) echo arch ;;
        *" fedora "*|*" rhel "*) echo fedora ;;
        *" opensuse-tumbleweed "*) echo tumbleweed ;;
        *" debian "*|*" ubuntu "*) echo debian ;;
        *) echo other ;;
    esac
}

if [ "$(id -u)" = 0 ]; then portable_prefix=/usr/local; else portable_prefix=$HOME/.local; fi
portable_installer=$portable_prefix/share/bitter-browser/install.sh

if [ "$method" = auto ]; then
    case $(distro_family) in
        arch) method=pacman ;;
        fedora) method=rpm ;;
        tumbleweed)
            method=rpm
            # Up to 0.9.3 this script installed the portable archive here.
            if [ "$uninstall" = 1 ] && [ -x "$portable_installer" ] && ! rpm -q bitter-browser >/dev/null 2>&1; then
                method=tarball
            fi ;;
        debian) method=deb ;;
        *) method=tarball ;;
    esac
fi
case $method in deb|rpm|pacman|tarball|flatpak) ;; *) die "unknown method $method" ;; esac

if [ "$uninstall" = 1 ]; then
    case $method in
        # The package has no configuration to keep; `remove` would leave its
        # name in dpkg's list.
        deb) as_root apt-get purge -y bitter-browser ;;
        rpm)
            if need dnf; then as_root dnf remove -y bitter-browser
            elif need zypper; then
                as_root zypper --non-interactive remove bitter-browser
                as_root rm -f "$zypper_repo"
            else die "dnf or zypper is required"; fi
            # Trusted at install, and by DNF at the first update. RPM names a
            # key by the end of its fingerprint, or by all of it since RPM 6.
            rpm -qa 'gpg-pubkey*' --qf '%{name}-%{version}-%{release} %{version}\n' |
                while read -r key id; do
                    case $rpm_key in
                        *"$id") as_root rpmkeys --delete "$id" 2>/dev/null || as_root rpm -e "$key" ;;
                    esac
                done
            ;;
        pacman)
            as_root pacman -R --noconfirm bitter-browser
            if grep -q "^\[$pacman_repo\]\$" "$pacman_conf" 2>/dev/null; then
                # Only this section: its settings up to the next one, whatever
                # they were changed to.
                as_root sed -i "/^\[$pacman_repo\]\$/,/^[[:space:]]*\[/{
                    /^\[$pacman_repo\]\$/d
                    /^[[:space:]]*[A-Za-z]*[[:space:]]*=/d
                    /^[[:space:]]*\$/d
                }" "$pacman_conf"
            fi
            as_root rm -f "/var/lib/pacman/sync/$pacman_repo.db" "/var/lib/pacman/sync/$pacman_repo.db.sig"
            as_root pacman-key --delete "$pacman_key" 2>/dev/null || true
            ;;
        flatpak) run flatpak uninstall --user -y "$app_id" ;;
        tarball)
            if [ -x "$portable_installer" ]; then
                run "$portable_installer" --prefix "$portable_prefix" --uninstall
                run rm -f "$portable_installer"
                run rmdir "$portable_prefix/share/bitter-browser" 2>/dev/null || true
            elif [ "$(id -u)" = 0 ] && [ -x "$HOME/.local/share/bitter-browser/install.sh" ]; then
                # Older installers saved the root uninstall script under HOME.
                run "$HOME/.local/share/bitter-browser/install.sh" --prefix "$portable_prefix" --uninstall
                run rm -f "$HOME/.local/share/bitter-browser/install.sh"
            else
                die "no portable install found in $portable_prefix"
            fi ;;
    esac
    say ""
    say "Bitter Browser is removed. Your profile and downloads stay; to remove the"
    say "profile too, see https://browser.bebitterbebetter.com.br/docs/distribution/#uninstall"
    exit 0
fi

machine=$(uname -m)
case $machine in
    x86_64) deb_arch=amd64 ;;
    aarch64) deb_arch=arm64 ;;
    *) die "release packages are unavailable for $machine; build from source." ;;
esac

need curl || die "curl is required."
need sha256sum || die "sha256sum (coreutils) is required."

if [ -z "$version" ]; then
    # /releases/latest redirects to /releases/tag/vX.Y.Z.
    latest=$(curl -fsSLI --proto '=https' --tlsv1.2 -o /dev/null -w '%{url_effective}' "https://github.com/$repo/releases/latest")
    version=${latest##*/v}
fi
valid_version "$version" || die "expected a release version in X.Y.Z format"
base=https://github.com/$repo/releases/download/v$version
say "Installing Bitter Browser $version ($method)"

tmp=$(mktemp -d)
trap 'rm -rf "$tmp"' EXIT
trap 'exit 1' HUP INT TERM
fetch() {
    # Every asset name below consists of letters, digits, dots, underscores
    # and hyphens. Escape dots before matching the entire checksum line.
    asset_pattern=$(printf '%s' "$1" | sed 's/\./\\./g')
    grep -E "^[0-9a-f]{64}  $asset_pattern\$" "$tmp/sums" > "$tmp/one" &&
        [ "$(wc -l < "$tmp/one")" -eq 1 ] || die "$1 does not have a unique release checksum"
    run curl -fL --proto '=https' --tlsv1.2 --retry 3 -o "$tmp/$1" "$base/$1"
    if [ "$dry_run" = 0 ]; then
        (cd "$tmp" && sha256sum -c one) || die "checksum mismatch for $1; nothing was installed"
    fi
}
curl -fsSL --proto '=https' --tlsv1.2 -o "$tmp/sums" "$base/bitter-browser-$version-sha256.txt" ||
    die "release v$version not found"

case $method in
    deb)
        file=bitter-browser_${version}-1_${deb_arch}.deb
        fetch "$file"
        as_root apt-get install -y "$tmp/$file"
        ;;
    rpm)
        version_pattern=$(printf '%s' "$version" | sed 's/\./\\./g')
        sed -nE "s/^[0-9a-f]{64}  (bitter-browser-$version_pattern-[0-9]+\.[a-z0-9_]+\.$machine\.rpm)\$/\1/p" \
            "$tmp/sums" > "$tmp/rpm"
        [ "$(wc -l < "$tmp/rpm")" -eq 1 ] || die "expected one $machine RPM in release v$version"
        file=$(cat "$tmp/rpm")
        fetch "$file"
        if need dnf; then
            as_root dnf install -y "$tmp/$file"
            # Trust the repository key now, so the first update asks nothing.
            as_root rpm --import /etc/pki/rpm-gpg/RPM-GPG-KEY-bitter-browser
        elif need zypper; then
            as_root zypper --non-interactive install --allow-unsigned-rpm "$tmp/$file"
            as_root rpm --import /etc/pki/rpm-gpg/RPM-GPG-KEY-bitter-browser
            # The package adds the repository from 0.9.4 on.
            [ -e "$zypper_repo" ] ||
                as_root sh -c "{ cat /etc/yum.repos.d/bitter-browser.repo; echo autorefresh=1; } > $zypper_repo"
            if [ -x "$portable_installer" ]; then
                say "Removing the portable copy in $portable_prefix, which the package replaces."
                run "$portable_installer" --prefix "$portable_prefix" --uninstall
                run rm -f "$portable_installer"
                run rmdir "$portable_prefix/share/bitter-browser" 2>/dev/null || true
            fi
        elif [ "$dry_run" = 1 ]; then as_root dnf install -y "$tmp/$file"
        else die "dnf or zypper is required"; fi
        ;;
    pacman)
        file=bitter-browser-$version-1-$machine.pkg.tar.zst
        grep -Fq "  $file" "$tmp/sums" ||
            die "release v$version has no pacman package for $machine; choose --method tarball or flatpak."
        fetch "$file"
        fetch bitter-browser-packages.asc
        if [ "$dry_run" = 0 ]; then
            need gpg || die "gpg (gnupg) is required."
            mkdir -m700 "$tmp/gnupg"
            found=$(gpg --homedir "$tmp/gnupg" --batch --show-keys --with-colons "$tmp/bitter-browser-packages.asc" |
                awk -F: '/^fpr/ {print $10; exit}')
            [ "$found" = "$pacman_key" ] || die "the release signing key is not $pacman_key; nothing was installed"
        fi
        # Trust the key for this repository only, then add the repository, so
        # pacman -Syu updates the browser with the rest of the system.
        # Makes the local signing key that --lsign-key needs, if there is none.
        as_root pacman-key --init
        as_root pacman-key --add "$tmp/bitter-browser-packages.asc"
        as_root pacman-key --lsign-key "$pacman_key"
        if ! grep -q "^\[$pacman_repo\]\$" "$pacman_conf" 2>/dev/null; then
            as_root sh -c "printf '\n[$pacman_repo]\nSigLevel = PackageRequired DatabaseRequired\nServer = https://github.com/$repo/releases/latest/download\n' >> $pacman_conf"
        fi
        as_root pacman -U --noconfirm "$tmp/$file"
        ;;
    flatpak)
        [ "$dry_run" = 1 ] || need flatpak || die "flatpak is not installed; see https://flatpak.org/setup/"
        file=bitter-browser-$version-$machine.flatpak
        fetch "$file"
        run flatpak remote-add --user --if-not-exists flathub https://dl.flathub.org/repo/flathub.flatpakrepo
        run flatpak install --user -y --noninteractive --or-update "$tmp/$file"
        # From 0.9.4 on the bundle names the signed repository it updates
        # from. When it replaces an older one, Flatpak keeps the signature
        # check of the older one, which was off; turn it on.
        flatpak_updates=0
        if [ "$dry_run" = 0 ]; then
            origin=$(flatpak info --user --show-origin "$app_id")
            if flatpak remotes --user --columns=name,url | grep -Fq "$origin	$flatpak_repo"; then
                run flatpak remote-modify --user --gpg-verify "$origin"
                flatpak_updates=1
            fi
        fi
        ;;
    tarball)
        archive=bitter-browser-$version-linux-$machine
        file=$archive.tar.xz
        fetch "$file"
        run tar -xJf "$tmp/$file" -C "$tmp"
        run "$tmp/$archive/install.sh" --prefix "$portable_prefix"
        # Keep the installer so --uninstall works later.
        run install -Dm755 "$tmp/$archive/install.sh" "$portable_installer"
        ;;
esac

if [ "$dry_run" = 1 ]; then
    say "Dry run complete. No package was downloaded or installed."
    exit 0
fi
say ""
say "Bitter Browser $version is installed."
case $method in
    deb) say "Updates come with the system: sudo apt update && sudo apt upgrade." ;;
    rpm)
        if need dnf; then say "Updates come with the system: sudo dnf upgrade."
        else say "Updates come with the system: sudo zypper dup."; fi ;;
    pacman) say "Updates come with the system: sudo pacman -Syu." ;;
    flatpak)
        if [ "$flatpak_updates" = 1 ]; then say "Updates come with your other Flatpaks: flatpak update."
        else say "Run this script again to update; this version does not update itself."; fi ;;
    tarball) say "Run this script again to update." ;;
esac
say "Make it your default browser in Preferences > General > Default browser,"
say "or run: xdg-settings set default-web-browser $app_id.desktop"
