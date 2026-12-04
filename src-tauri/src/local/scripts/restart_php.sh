units="$(systemctl list-units --type=service --state=running --no-legend --plain 'php*-fpm*' | awk '{print $1}')"
[ -n "$units" ] || { echo "No PHP-FPM services are running on this server."; exit 0; }
for u in $units; do
  v="${u#php}"; v="${v%-fpm.service}"
  if [ -x "/usr/sbin/php-fpm$v" ]; then
    echo "Checking $u config…"
    $S "/usr/sbin/php-fpm$v" -t 2>&1 || { echo "Config test failed; $u was not restarted."; exit 1; }
  fi
  echo "Restarting $u…"
  $S systemctl restart "$u" || exit 1
  if systemctl is-active --quiet "$u"; then echo "  $u is running."
  else echo "  $u failed to start:"; $S systemctl status "$u" --no-pager -n 15; exit 1; fi
done
