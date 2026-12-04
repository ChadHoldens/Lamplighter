set -o pipefail
export DEBIAN_FRONTEND=noninteractive NEEDRESTART_MODE=l LC_ALL=C
S=""; [ "$(id -u)" -ne 0 ] && S="sudo -n"
APT="$S env DEBIAN_FRONTEND=noninteractive NEEDRESTART_MODE=l apt-get -o DPkg::Lock::Timeout=180 -q"
