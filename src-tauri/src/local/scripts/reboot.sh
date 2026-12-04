echo "Rebooting $(hostname) now."
$S nohup sh -c 'sleep 2; systemctl reboot' >/dev/null 2>&1 &
exit 0
