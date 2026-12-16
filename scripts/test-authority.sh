#!/bin/sh
# Run a command with a disposable certificate authority as the only trust
# anchor of the TLS libraries (SEC-04.1).
#
#   scripts/test-authority.sh [--authority DIR] [--] command [args...]
#
# The script makes a new authority for each run (an EC P-256 key and a
# self-signed certificate valid for two days) in a temporary directory, and
# names that directory in BITTER_TEST_AUTHORITY: authority.pem and
# authority.key, from which tests issue their own server certificates. The
# command then runs in a private mount namespace in which every system trust
# location shows that authority and nothing else. Nothing outside the
# namespace sees it: the developer's and the runner's trust stores are never
# written, and the directory is removed when the command ends.
#
# --authority DIR uses the authority.pem in DIR, made by the caller, and
# leaves DIR to the caller (the smoke test issues its server certificate
# before it starts the browser).
#
# Why a mount namespace: WebKitGTK 6 has no API to give a network session a
# trust anchor (webkit_network_session_allow_tls_certificate_for_host
# accepts one certificate for one host whatever is wrong with it, which is an
# exception, not an anchor). Its network process verifies certificates with
# glib-networking and GnuTLS, which read the system trust store and no
# environment variable: GnuTLS takes a file (/etc/ssl/certs/ca-certificates.crt
# on Debian and Ubuntu) or the p11-kit trust module (Arch, Fedora, openSUSE),
# whose source directories are compiled in. See
# docs/navigation-policy.md#a-trusted-test-authority.
#
# The namespace comes from bubblewrap when a bubblewrap sandbox can run inside
# another one, which the browser needs because WebKit confines each web
# process with bubblewrap. Ubuntu's AppArmor profile for bubblewrap takes the
# capabilities of programs started inside it, so there the nested sandbox
# fails; the script then uses passwordless sudo, if there is one (CI
# runners), to make the namespace without a user namespace and runs the
# command as the calling user again. Without either it stops with status 77.
set -eu

usage="usage: $0 [--authority DIR] [--] command [args...]"
given=""
if [ "${1:-}" = "--authority" ]; then
    [ $# -ge 2 ] || { echo "$usage" >&2; exit 2; }
    given="$2"
    shift 2
fi
[ "${1:-}" != "--" ] || shift
[ $# -gt 0 ] || { echo "$usage" >&2; exit 2; }
command -v openssl >/dev/null 2>&1 || { echo "$0: openssl is required" >&2; exit 2; }

child=""
if [ -n "$given" ]; then
    [ -f "$given/authority.pem" ] || { echo "$0: no authority.pem in $given" >&2; exit 2; }
    dir="$(cd "$given" && pwd)"
    rm -rf "$dir/trust"
else
    dir="$(mktemp -d "${TMPDIR:-/tmp}/bitter-authority.XXXXXX")"
    # shellcheck disable=SC2329  # called by the EXIT trap
    cleanup() {
        rm -rf "$dir"
    }
    trap cleanup EXIT
fi
trap 'if [ -n "$child" ]; then kill "$child" 2>/dev/null || true; fi; exit 130' INT TERM

if [ -z "$given" ]; then
    serial="$(od -An -N8 -tx1 /dev/urandom | tr -d ' \n')"
    openssl req -x509 -new -newkey ec -pkeyopt ec_paramgen_curve:P-256 -nodes \
        -days 2 -subj "/O=Bitter Browser tests/CN=Disposable test authority $serial" \
        -addext "basicConstraints=critical,CA:TRUE" \
        -addext "keyUsage=critical,keyCertSign,cRLSign" \
        -keyout "$dir/authority.key" -out "$dir/authority.pem" 2>/dev/null
fi

# What the namespace shows at each trust location: the authority alone, as a
# bundle file, an OpenSSL certificate directory or a p11-kit trust source.
mkdir -p "$dir/trust/source/anchors" "$dir/trust/source/blocklist" "$dir/trust/certs"
cp "$dir/authority.pem" "$dir/trust/source/anchors/test-authority.pem"
cp "$dir/authority.pem" "$dir/trust/certs/ca-certificates.crt"
cp "$dir/authority.pem" "$dir/trust/certs/$(openssl x509 -hash -noout -in "$dir/authority.pem").0"
: > "$dir/mounts"
add() {
    printf '%s\t%s\n' "$1" "$2" >> "$dir/mounts"
}
if [ -d /etc/ssl/certs ]; then
    add "$dir/trust/certs" "$(readlink -f /etc/ssl/certs)"
fi
for path in /etc/ssl/cert.pem /etc/ssl/ca-bundle.pem \
    /etc/ca-certificates/extracted/tls-ca-bundle.pem \
    /etc/pki/tls/certs/ca-bundle.crt /etc/pki/tls/cert.pem \
    /etc/pki/ca-trust/extracted/pem/tls-ca-bundle.pem \
    /var/lib/ca-certificates/ca-bundle.pem; do
    if [ -f "$path" ]; then
        target="$(readlink -f "$path")"
        # Files inside /etc/ssl/certs are covered by its directory.
        case $target in /etc/ssl/certs/*) continue ;; esac
        add "$dir/authority.pem" "$target"
    fi
done
for path in /etc/ca-certificates/trust-source /usr/share/ca-certificates/trust-source \
    /etc/pki/ca-trust/source /usr/share/pki/ca-trust-source \
    /etc/pki/trust /usr/share/pki/trust; do
    [ -d "$path" ] && add "$dir/trust/source" "$(readlink -f "$path")"
done
# By target, so a directory is bound before anything inside it.
sort -t "$(printf '\t')" -k2,2 -u -o "$dir/mounts" "$dir/mounts"

export BITTER_TEST_AUTHORITY="$dir"
# A p11-kit configuration of the user could add trust modules of its own.
export P11_KIT_NO_USER_CONFIG=1

run() {
    "$@" &
    child=$!
    status=0
    wait "$child" || status=$?
    child=""
    return "$status"
}

if command -v bwrap >/dev/null 2>&1 &&
    bwrap --dev-bind / / -- bwrap --unshare-all --dev-bind / / -- true >/dev/null 2>&1; then
    set -- --die-with-parent -- "$@"
    # Prepend the bindings, last line first, so they follow the root in
    # the original order.
    while IFS="$(printf '\t')" read -r source target; do
        set -- --ro-bind "$source" "$target" "$@"
    done <<EOF
$(sed '1!G;h;$!d' "$dir/mounts")
EOF
    set -- --dev-bind / / "$@"
    echo "test-authority: private trust store through bubblewrap" >&2
    status=0
    run bwrap "$@" || status=$?
    exit "$status"
fi

if command -v sudo >/dev/null 2>&1 && command -v unshare >/dev/null 2>&1 &&
    command -v setpriv >/dev/null 2>&1 && sudo -n true >/dev/null 2>&1; then
    # The environment of the calling user, readable by that user only.
    (umask 077 && export -p > "$dir/environment")
    cat > "$dir/enter.sh" <<'EOF'
#!/bin/sh
# Runs as root in a new mount namespace: show the authority at each trust
# location, then become the calling user again with the saved environment.
set -eu
dir="$1" uid="$2" gid="$3"
shift 3
while IFS="$(printf '\t')" read -r source target; do
    mount --bind "$source" "$target"
    mount -o remount,bind,ro "$target"
done < "$dir/mounts"
exec setpriv --reuid="$uid" --regid="$gid" --init-groups --inh-caps=-all -- \
    /bin/sh -c '. "$1"; shift; exec "$@"' sh "$dir/environment" "$@"
EOF
    echo "test-authority: private trust store through sudo and a mount namespace" >&2
    status=0
    run sudo -n unshare --mount --propagation private -- \
        /bin/sh "$dir/enter.sh" "$dir" "$(id -u)" "$(id -g)" "$@" || status=$?
    exit "$status"
fi

echo "$0: cannot make a private trust store here: a bubblewrap sandbox cannot run inside another one, and there is no passwordless sudo" >&2
exit 77
