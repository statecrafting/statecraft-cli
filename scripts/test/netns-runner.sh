#!/usr/bin/env bash
# Runs one Linux test binary in a network namespace of its own. $1 is the
# binary, the rest its arguments; cargo can name this script as its runner.
#
# The Linux boundary refuses to launch beside any TCP port 443 listener, and
# beside a same-user UDP listener, in the namespace it reads /proc/net in
# (spec 004 section 3.18). A hosted runner sometimes holds a root listener on
# 443 that the tests cannot control, so there each test binary is given a
# namespace holding no socket but those it opens itself. The check is
# unchanged and still refuses every listener in the namespace the product
# runs in; the namespace changes only what the test sees.
#
# On a GitHub Actions runner, or with SC_TEST_NETNS=1, the namespace is made
# with `sudo -n unshare --net`; root brings the loopback up, and the binary
# then runs as the calling user, with that user's groups, environment and
# working directory and no capability. A namespace that cannot be made fails
# the run, naming the cause: the tests never fall back to the host's sockets
# unseen. Anywhere else, and for a binary that is not a test binary, the
# command is executed unchanged and sudo is never asked for.
#
# SC_TEST_NETNS_LOW_PORTS=1 also lets the user bind ports under 1024, in the
# new namespace only, for the case that holds port 443 there on purpose.
set -euo pipefail

case $1 in
  */deps/* | */build/*/*/out/*) ;;
  *) exec "$@" ;;
esac
if [ -z "${GITHUB_ACTIONS:-}" ] && [ "${SC_TEST_NETNS:-}" != 1 ]; then
  exec "$@"
fi

fail() {
  echo "netns-runner: the test binary needs its own network namespace, and it could not be made: $1" >&2
  exit 1
}

detail=$(sudo -n unshare --net -- true 2>&1) || fail "${detail:-no output}"

# sudo resets the environment, and its loader drops TMPDIR and LD_* before it
# runs, so the caller's is carried in an owner-only file, not in arguments,
# which sudo logs.
saved=$(mktemp /tmp/netns-runner.XXXXXX) || fail "no temporary file"
env -0 >"$saved"

# shellcheck disable=SC2016 # both are expanded by the inner shells, not here
as_user='mapfile -d "" -t saved <"$1"; rm -f "$1"; shift; exec env -i "${saved[@]}" "$@"'
# shellcheck disable=SC2016
as_root='set -eu
saved=$1 uid=$2 gid=$3 low=$4 as_user=$5; shift 5
PATH="$PATH:/usr/sbin:/sbin"
trap "rm -f \"$saved\"" EXIT
ip link set lo up
if [ "$low" = 1 ]; then echo 0 >/proc/sys/net/ipv4/ip_unprivileged_port_start; fi
trap - EXIT
exec setpriv --reuid="$uid" --regid="$gid" --init-groups -- bash -c "$as_user" netns "$saved" "$@"'

exec sudo -n unshare --net -- bash -c "$as_root" netns \
  "$saved" "$(id -u)" "$(id -g)" "${SC_TEST_NETNS_LOW_PORTS:-0}" "$as_user" "$@"
