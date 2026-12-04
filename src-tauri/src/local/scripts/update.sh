command -v apt-get >/dev/null || { echo "This server doesn't use apt."; exit 3; }
$APT update || exit 1
echo
$APT -y -o Dpkg::Options::=--force-confdef -o Dpkg::Options::=--force-confold --with-new-pkgs upgrade || exit 1
echo
if [ -f /var/run/reboot-required ]; then echo "Done. A reboot is needed to finish these updates."; else echo "Done. No reboot needed."; fi
