#!/bin/sh
# Downloads files of the newest published release that is older than VERSION,
# checks them against the release's checksums and prints its version. The
# upgrade checks start from it (OPS-01.1, docs/distribution.md).
#
#   packaging/linux/fetch-previous-release.sh VERSION DIR FILE...
#
# Each FILE is a pattern of `gh release download`, with @VERSION@ for the
# version found. Needs `gh`, with GH_TOKEN and GH_REPO outside a checkout.
#
# Between two releases the tree has the version of the last one. An upgrade
# to the same version is none for a package manager, so the check starts one
# release earlier then.
set -eu

usage='usage: fetch-previous-release.sh VERSION DIR FILE...'
version=${1:?$usage}
dir=${2:?$usage}
shift 2
[ "$#" -gt 0 ] || { echo "$usage" >&2; exit 2; }

published=$(gh release list --limit 50 --exclude-drafts --exclude-pre-releases --json tagName --jq '.[].tagName')
previous=$(printf '%s\nv%s\n' "$published" "$version" | sed -n 's/^v\([0-9]*\.[0-9]*\.[0-9]*\)$/\1/p' \
    | sort -Vu | grep -Fx -B 1 "$version" | head -n 1)
if [ -z "$previous" ] || [ "$previous" = "$version" ]; then
    echo "No published release is older than $version" >&2
    exit 1
fi

sums="bitter-browser-$previous-sha256.txt"
mkdir -p "$dir"
for file in "$sums" "$@"; do
    gh release download "v$previous" --dir "$dir" --skip-existing \
        --pattern "$(printf '%s' "$file" | sed "s/@VERSION@/$previous/g")" >&2
done
(cd "$dir" && sha256sum --ignore-missing -c "$sums") >&2
echo "$previous"
