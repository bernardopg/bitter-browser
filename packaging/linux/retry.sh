# shellcheck shell=sh
# Retries for package mirrors that fail now and then. Sourced by the CI
# scripts (test-install.sh, verify-published.sh, scripts/ci-apt-install.sh);
# it changes no signature or key check.

# retry COMMAND [ARG...]: runs COMMAND up to three times, waiting 15 and then
# 60 seconds between tries, and returns the status of the last try.
retry() {
    retry_times 3 "$@"
}

# retry_site COMMAND [ARG...]: the same for a command that reaches the
# project's website, five times in about eight minutes. The website does not
# answer some CI machines for minutes (every release since 0.9.0).
retry_site() {
    retry_times 5 "$@"
}

# retry_times TRIES COMMAND [ARG...]: waits 15, 60, 135 and 240 seconds.
retry_times() {
    _retry_most=$1
    shift
    _retry_try=1
    while :; do
        "$@" && return 0
        _retry_status=$?
        if [ "$_retry_try" -ge "$_retry_most" ]; then
            echo "Failed $_retry_try times (status $_retry_status): $*" >&2
            return "$_retry_status"
        fi
        _retry_delay=$((_retry_try * _retry_try * 15))
        echo "Try $_retry_try failed (status $_retry_status): $*; again in ${_retry_delay}s" >&2
        sleep "$_retry_delay"
        _retry_try=$((_retry_try + 1))
    done
}

# zypper_install PACKAGE...: refreshes the repositories, then installs.
# openSUSE's mirrors time out at times ("Timeout reached Curl error (28)"
# on download.opensuse.org, four CI jobs on 2026-12-16); zypper then skips
# the repository and the installation fails, so both steps are retried.
zypper_install() {
    retry zypper --non-interactive refresh || return
    retry zypper --non-interactive install "$@"
}

# apt_refresh_site: `apt-get update` that fails when one repository does not
# answer. By default apt only warns, and the next command fails instead.
apt_refresh_site() {
    retry_site apt-get -o APT::Update::Error-Mode=any update
}
