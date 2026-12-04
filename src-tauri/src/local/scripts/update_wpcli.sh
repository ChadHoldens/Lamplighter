p="$(command -v wp 2>/dev/null)" || { echo "WP-CLI isn't installed on this server."; exit 3; }
real="$(readlink -f "$p")"
if dpkg -S "$real" >/dev/null 2>&1; then
  echo "WP-CLI here comes from the $(dpkg -S "$real" | cut -d: -f1) package. Update it with Install Updates instead."; exit 3
fi
command -v curl >/dev/null 2>&1 || { echo "curl is needed to download WP-CLI."; exit 1; }
command -v php >/dev/null 2>&1 || { echo "PHP isn't installed, so WP-CLI can't run."; exit 1; }
old="$(timeout 15 php "$real" --allow-root --version </dev/null 2>/dev/null | awk '{print $2}')"
t="$(mktemp -d)"; trap 'rm -rf "$t"' EXIT
base=https://raw.githubusercontent.com/wp-cli/builds/gh-pages/phar
echo "Downloading the latest WP-CLI…"
curl -fsSL --max-time 180 "$base/wp-cli.phar" -o "$t/wp-cli.phar" || { echo "Download failed; nothing was changed."; exit 1; }
curl -fsSL --max-time 30 "$base/wp-cli.phar.sha512" -o "$t/sum" || { echo "Couldn't fetch the checksum; nothing was changed."; exit 1; }
want="$(awk '{print $1}' "$t/sum")"; got="$(sha512sum "$t/wp-cli.phar" | awk '{print $1}')"
[ -n "$want" ] && [ "$want" = "$got" ] || { echo "The checksum didn't match; nothing was changed."; exit 1; }
echo "Checksum OK."
new="$(timeout 15 php "$t/wp-cli.phar" --allow-root --version </dev/null 2>/dev/null | awk '{print $2}')"
[ -n "$new" ] || { echo "The download doesn't run on this server's PHP; nothing was changed."; exit 1; }
if [ "$new" = "$old" ]; then echo "WP-CLI $old is already the latest."; exit 0; fi
$S install -m 755 -o root -g root "$t/wp-cli.phar" "$real" || exit 1
echo "WP-CLI updated: ${old:-unknown} → $(timeout 15 php "$real" --allow-root --version </dev/null 2>/dev/null | awk '{print $2}') ($real)"
