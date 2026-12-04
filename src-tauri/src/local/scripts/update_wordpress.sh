command -v wp >/dev/null 2>&1 || { echo "WP-CLI isn't installed on this server, so WordPress can't be updated from Lamplighter."; exit 3; }
command -v curl >/dev/null 2>&1 || { echo "curl is needed to check sites after updating."; exit 1; }
umask 077   # backups hold database dumps: owner-only
# Premium plugins' download links carry licence tokens; keep them out of the output and logs.
hide() { sed -E -e 's#(from )https?://[^ ]+#\1[download link hidden]#' -e 's/^/     /'; }
# Run WP-CLI as the site's file owner, never as root on someone else's files.
as_owner() {
  o="$1"; shift
  if [ "$o" = root ]; then timeout 900 $S wp --allow-root "$@"
  elif [ "$o" = "$(id -un)" ]; then timeout 900 wp "$@"
  elif [ "$(id -u)" -eq 0 ]; then timeout 900 runuser -u "$o" -- wp "$@"
  else timeout 900 sudo -n -u "$o" wp "$@"; fi
}
code() {
  [ -n "$1" ] || { echo 000; return; }
  curl -s -o /dev/null -w '%{http_code}' -L --max-redirs 5 --max-time 25 -A 'Lamplighter/1.0 (site check)' "$1/" 2>/dev/null || true
}
NGX="$($S nginx -T 2>/dev/null)"
sites="$( { printf '%s\n' "$NGX" | awk '/^[[:space:]]*root[[:space:]]/ { r = $2; sub(/;.*/, "", r); print r }'
            grep -hi '^[[:space:]]*DocumentRoot' /etc/apache2/sites-enabled/* 2>/dev/null | awk '{ gsub(/"/, "", $2); print $2 }'
            $S find /var/www /srv /home -maxdepth 4 -name wp-config.php -printf '%h\n' 2>/dev/null; } | grep -v '^$' | sed 's:/*$::' | sort -u)"
stamp="$(date +%Y%m%d-%H%M%S)"
B="${HOME:-/root}/wp-backups"
mkdir -p "$B" && chmod 700 "$B"
found=0; updated=0; problems=0; broke=0
# Paid plugins and themes refuse downloads without an active licence for the site. Each item that
# fails gets one retry on its own, which shows why: licence refusals are listed at the end instead of
# counting the site as a problem, and anything else still does.
T="$(mktemp)"; trap 'rm -f "$T"' EXIT
needs=""
update_all() {   # $1 = plugin or theme
  as_owner "$owner" "$1" update --all --format=csv --path="$d" </dev/null 2>&1 | tee "$T" | hide && return 0
  failed="$(awk -F, 'NF == 4 && $4 == "Error" { print $1 }' "$T")"
  [ -n "$failed" ] || return 1
  rc=0
  for item in $failed; do
    if as_owner "$owner" "$1" update "$item" --path="$d" </dev/null >"$T" 2>&1; then
      echo "     $item updated on a second try."
    elif grep -qiE 'unauthori[sz]ed|forbidden|update package not available|licen[cs]e|purchase code|\b40[13]\b' "$T"; then
      echo "     $item needs an active licence on this site to download updates."
      needs="$needs$item $name;"
    else
      hide < "$T"; rc=1
    fi
  done
  return $rc
}
for d in $sites; do
  [ -f "$d/wp-includes/version.php" ] || continue
  found=$((found + 1)); [ "$found" -le 25 ] || break
  name="$(basename "$d")"; [ "$name" = public ] && name="$(basename "$(dirname "$d")")"
  owner="$(stat -c %U "$d/wp-includes/version.php")"
  ro="--path=$d --skip-plugins --skip-themes"
  echo
  echo "== $name"
  if ! as_owner "$owner" core is-installed $ro >/dev/null 2>&1; then
    echo "   WP-CLI can't read this site (database unreachable or a wp-config.php error). Skipped."
    problems=$((problems + 1)); continue
  fi
  home="$(as_owner "$owner" option get home $ro 2>/dev/null)"
  before="$(code "$home")"
  dest="$B/$name-$stamp"
  mkdir -p "$dest"
  echo "   Backing up to $dest"
  if ! as_owner "$owner" db export - $ro 2>/dev/null | gzip > "$dest/database.sql.gz"; then
    echo "   Database backup failed (is mysqldump installed?), so nothing was updated."
    problems=$((problems + 1)); continue
  fi
  if ! tar -czf "$dest/plugins-themes.tar.gz" -C "$d/wp-content" plugins themes 2>/dev/null; then
    echo "   Plugin and theme backup failed, so nothing was updated."
    problems=$((problems + 1)); continue
  fi
  # Keep the 5 newest backups of this site.
  ls -1dt "$B/$name"-20[0-9][0-9][0-1][0-9][0-3][0-9]-[0-9]* 2>/dev/null | tail -n +6 | while read -r old; do rm -rf -- "$old"; done
  ok=1
  echo "   WordPress $(as_owner "$owner" core version $ro 2>/dev/null):"
  as_owner "$owner" core update --path="$d" 2>&1 | hide || ok=0
  as_owner "$owner" core update-db --path="$d" 2>&1 | hide || ok=0
  echo "   Plugins:"
  update_all plugin || ok=0
  echo "   Themes:"
  update_all theme || ok=0
  after="$(code "$home")"
  if [ "$before" != 000 ] && [ "$before" -lt 500 ] && { [ "$after" = 000 ] || [ "$after" -ge 500 ]; }; then
    echo "   ⚠ $home answered $before before updating and $after after. The backup is in $dest."
    broke=$((broke + 1))
  elif [ "$ok" = 1 ]; then
    echo "   Done. $home answers $after."
    updated=$((updated + 1))
  else
    echo "   Some updates didn't install (see above). $home answers $after."
    problems=$((problems + 1))
  fi
done
echo
[ "$found" -gt 0 ] || { echo "No WordPress sites found on this server."; exit 0; }
echo "WordPress: $updated of $found site$( [ "$found" = 1 ] || echo s) updated, $problems with problems, $broke not loading after the update."
# "Needs a licence: breakdance (site-a, site-b); acf-pro (site-c)"
[ -z "$needs" ] || printf '%s' "$needs" | awk 'BEGIN { RS = ";" } NF {
    if (!($1 in s)) { k[++c] = $1; s[$1] = $2 } else s[$1] = s[$1] ", " $2 }
  END { printf "Needs a licence: "; for (i = 1; i <= c; i++) printf "%s%s (%s)", (i > 1 ? "; " : ""), k[i], s[k[i]]; print "" }'
[ "$broke" -eq 0 ] || exit 4
[ "$problems" -eq 0 ] || exit 1
