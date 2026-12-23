#!/bin/sh
# Builds the Flatpak bundle and records what it was built with (OPS-01.3).
#
# Usage: packaging/linux/build-flatpak.sh VERSION OUT_DIR [WORK_DIR]
#
# The sources are fetched first. The build then runs in a network namespace
# without any network, so a source missing from the manifest stops it. The
# runtime, the SDK and its Rust extension must be installed for the user, as
# in .github/workflows/packages.yml. WORK_DIR (default: the current
# directory) gets the build, the repository and flatpak-builder's state.
#
# BITTER_QUICK_BUILD=1 is for a check that throws the bundle away: it takes
# the OpenSSL of the runtime instead of building its own, which takes most of
# the time, and optimizes less. Never for a bundle people get.
#
# OUT_DIR gets the bundle and, beside it, a .flatpak-build.txt file with the
# commit of everything from Flathub that took part.
set -eu

version=${1:?usage: build-flatpak.sh VERSION OUT_DIR [WORK_DIR]}
out=${2:?usage: build-flatpak.sh VERSION OUT_DIR [WORK_DIR]}
work=${3:-.}
root=$(CDPATH='' cd -- "$(dirname -- "$0")/../.." && pwd)
app_id=br.com.bebitterbebetter.browser.Bitter
manifest=$root/flatpak/$app_id.json
arch=$(flatpak --default-arch)
bundle=$out/bitter-browser-$version-$arch.flatpak

if [ "${BITTER_QUICK_BUILD:-}" = 1 ]; then
    # Beside the manifest, whose sources are relative to it.
    python3 - "$manifest" "$root/flatpak/.quick.json" <<'PY'
import json, sys

with open(sys.argv[1], encoding="utf-8") as file:
    manifest = json.load(file)
manifest["build-options"]["env"].update(CARGO_PROFILE_RELEASE_OPT_LEVEL="1", OPENSSL_NO_VENDOR="1")
with open(sys.argv[2], "w", encoding="utf-8") as file:
    json.dump(manifest, file)
PY
    manifest=$root/flatpak/.quick.json
fi

builder() {
    flatpak-builder --user --disable-rofiles-fuse --force-clean \
        --state-dir="$work/.flatpak-builder" --repo="$work/repo" "$@" "$work/build" "$manifest"
}

if [ "${BITTER_BUILD_WITHOUT_NETWORK:-}" = 1 ]; then
    # Only the header: this namespace has no route to anywhere.
    [ "$(wc -l < /proc/self/net/route)" -le 1 ] || { echo "the build still has a network" >&2; exit 1; }
    echo "Building with the network off"
    builder --disable-download
    exit 0
fi

python3 "$root/scripts/check-flatpak-sources.py"
mkdir -p "$out" "$work"
builder --download-only

set -- env BITTER_BUILD_WITHOUT_NETWORK=1 BITTER_QUICK_BUILD="${BITTER_QUICK_BUILD:-}" sh "$0" "$version" "$out" "$work"
if [ "${GITHUB_ACTIONS:-}" = true ] && ! unshare --map-current-user --net true 2>/dev/null; then
    # Ubuntu runners can restrict unprivileged user namespaces. Only the
    # new namespace uses sudo; the build runs as the runner's user.
    # shellcheck disable=SC2016
    sudo -n unshare --net sh -ec '
        uid=$1 gid=$2
        shift 2
        exec setpriv --reuid="$uid" --regid="$gid" --init-groups --inh-caps=-all -- "$@"
    ' sh "$(id -u)" "$(id -g)" env -i HOME="$HOME" PATH="$PATH" LANG="${LANG:-C.UTF-8}" "$@"
else
    unshare --map-current-user --net "$@"
fi

# An installed bundle updates from the repository it names, and trusts only
# this key for it (DIST-06.3).
flatpak build-bundle "$work/repo" "$bundle" "$app_id" \
    --repo-url=https://browser.bebitterbebetter.com.br/packages/flatpak/ \
    --gpg-keys="$root/packaging/linux/bitter-browser-repositories.gpg" \
    --runtime-repo=https://dl.flathub.org/repo/flathub.flatpakrepo

# flatpak-builder writes the commits of the runtime and the SDK into the
# application (/app/manifest.json), but not those of SDK extensions.
python3 - "$work/build/files/manifest.json" "$bundle" "$version" "$arch" \
    "$(flatpak-builder --version)" > "${bundle%.flatpak}.flatpak-build.txt" <<'PY'
import hashlib, json, subprocess, sys

manifest_path, bundle, version, arch, builder = sys.argv[1:]
with open(manifest_path, encoding="utf-8") as file:
    manifest = json.load(file)


def installed(ref, what="--show-commit"):
    return subprocess.run(["flatpak", "info", "--user", what, ref],
                          check=True, capture_output=True, text=True).stdout.strip()


with open(bundle, "rb") as file:
    digest = hashlib.file_digest(file, "sha256").hexdigest()
print(f"Bitter Browser {version}, Flatpak bundle for {arch}")
print(f"bundle sha256: {digest}")
for kind in ("runtime", "sdk"):
    ref = f"{manifest[kind]}/{arch}/{manifest['runtime-version']}"
    commit = manifest[f"{kind}-commit"]
    if installed(ref) != commit:
        sys.exit(f"{ref}: built with {commit}, but another commit is installed")
    print(f"{ref}: {commit}")
# An extension's branch is that of the freedesktop SDK below the GNOME one.
branches = subprocess.run(["flatpak", "list", "--user", "--runtime", f"--arch={arch}",
                           "--columns=application,branch"],
                          check=True, capture_output=True, text=True).stdout.split("\n")
for extension in manifest["sdk-extensions"]:
    found = [row.split("\t")[1] for row in branches if row.split("\t")[0] == extension]
    if len(found) != 1:
        sys.exit(f"{extension}: expected one installed branch, found {found}")
    ref = f"{extension}/{arch}/{found[0]}"
    print(f"{ref}: {installed(ref)}")
print(f"built with: {builder}, network off")
PY
cat "${bundle%.flatpak}.flatpak-build.txt"
