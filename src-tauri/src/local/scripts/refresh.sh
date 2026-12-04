command -v apt-get >/dev/null || { echo "This server doesn't use apt."; exit 3; }
$APT update || exit 1
up="$(apt list --upgradable 2>/dev/null | grep 'upgradable from')"
echo
echo "$(printf '%s' "$up" | grep -c .) updates available ($(printf '%s' "$up" | grep -c -- '-security') security)."
