# shellcheck shell=sh
# The key that signs the update repositories and the Flatpak bundles.
# Sourced by publish-repositories.sh and sign-flatpak-bundle.sh.

# import_repository_key DIR PUBLIC_KEY: imports the secret key of the
# environment into a new GnuPG home at DIR and exports GNUPGHOME. It must be
# the key in the file PUBLIC_KEY, which the packages trust.
import_repository_key() {
    : "${REPOSITORY_GPG_PRIVATE_KEY:?}" "${REPOSITORY_GPG_FINGERPRINT:?}"
    _expected=$(gpg --batch --show-keys --with-colons "$2" | awk -F: '/^fpr/ {print $10; exit}')
    [ "$REPOSITORY_GPG_FINGERPRINT" = "$_expected" ] || {
        echo "REPOSITORY_GPG_FINGERPRINT is not the key in $2 ($_expected)" >&2
        exit 1
    }
    export GNUPGHOME="$1"
    mkdir -m700 "$GNUPGHOME"
    if [ -n "${REPOSITORY_GPG_PASSPHRASE:-}" ]; then
        # Every gpg call, including the one rpmsign makes, reads gpg.conf.
        printf '%s' "$REPOSITORY_GPG_PASSPHRASE" > "$GNUPGHOME/passphrase"
        printf 'pinentry-mode loopback\npassphrase-file %s\n' "$GNUPGHOME/passphrase" > "$GNUPGHOME/gpg.conf"
    fi
    printf '%s\n' "$REPOSITORY_GPG_PRIVATE_KEY" | gpg --batch --quiet --import
    gpg --batch --list-secret-keys "$REPOSITORY_GPG_FINGERPRINT" >/dev/null
}
