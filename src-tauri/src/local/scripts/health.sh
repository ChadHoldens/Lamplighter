export LC_ALL=C
. /etc/os-release 2>/dev/null; echo "os=${PRETTY_NAME:-unknown}"; echo "osver=${VERSION_ID:-}"
echo "kernel=$(uname -r)"
echo "uptime=$(cut -d. -f1 /proc/uptime 2>/dev/null)"
echo "load=$(cut -d' ' -f1-3 /proc/loadavg 2>/dev/null)"
[ -f /var/run/reboot-required ] && echo "reboot=yes" || echo "reboot=no"
if command -v apt >/dev/null 2>&1; then
  up="$(apt list --upgradable 2>/dev/null | grep 'upgradable from')"
  echo "updates=$(printf '%s' "$up" | grep -c .)"
  echo "security=$(printf '%s' "$up" | grep -c -- '-security')"
  printf '%s\n' "$up" | head -80 | awk '/upgradable from/ {
    split($1, a, "/"); sec = ($1 ~ /-security/) ? 1 : 0
    old = $0; sub(/.*upgradable from: /, "", old); sub(/\].*/, "", old)
    print "pkg=" a[1] "|" $2 "|" old "|" sec }'
  dpkg-query -W -f='${Package}|${Version}|${db:Status-Abbrev}\n' 'php*-fpm' 'php*-cli' 'libapache2-mod-php*' nginx apache2 \
    'mysql-server-*' 'mariadb-server' 'postgresql-[0-9]*' redis-server docker-ce docker.io "linux-image-$(uname -r)" openssh-server 2>/dev/null \
    | awk -F'|' '$3 ~ /^ii/ {print "inst=" $1 "|" $2}'
fi
df -P / 2>/dev/null | awk 'NR==2 {gsub("%","",$5); print "disk="$5}'
# Local disks (no RAM, snap or container filesystems): mount|type|size|used|available in kB, then inode use.
DFX="-l -x tmpfs -x devtmpfs -x squashfs -x overlay -x efivarfs -x fuse.snapfuse"
df -PT $DFX 2>/dev/null | awk 'NR > 1 && $3 > 0 && $7 !~ /^\/(snap|run|sys|proc|dev)(\/|$)/ { print "fs=" $7 "|" $2 "|" $3 "|" $4 "|" $5 }' | head -12
df -Pi $DFX 2>/dev/null | awk 'NR > 1 && $5 ~ /%$/ { sub(/%/, "", $5); print "inodes=" $6 "|" $5 }' | head -12
awk '/^MemTotal:/ {t=$2} /^MemAvailable:/ {a=$2} /^SwapTotal:/ {st=$2} /^SwapFree:/ {sf=$2}
     END { if (t) print "mem=" t "|" a "|" st "|" sf }' /proc/meminfo 2>/dev/null
# Processes the kernel killed for lack of memory in the last day (needs root to read the kernel log).
if [ "$(id -u)" = 0 ] && command -v journalctl >/dev/null 2>&1; then
  oom="$(timeout 10 journalctl -k --since -24h --no-pager -o cat 2>/dev/null | grep -E 'Killed process [0-9]+')"
  echo "oom=$(printf '%s' "$oom" | grep -c .)|$(printf '%s\n' "$oom" | sed -nE 's/.*Killed process [0-9]+ \(([^)]*)\).*/\1/p' | sort | uniq -c | sort -rn | awk '{print $2}' | head -3 | paste -sd, -)"
fi
found=0
for svc in $(systemctl list-units --type=service --state=running --no-legend --plain 'php*-fpm*' 2>/dev/null | awk '{print $1}'); do
  found=1
  pid="$(systemctl show -p MainPID --value "$svc")"
  bin="$(readlink "/proc/$pid/exe" 2>/dev/null | sed 's/ (deleted)$//')"
  ver="$("$bin" -v 2>/dev/null | awk 'NR==1 {print $2}')"
  pkg="$(dpkg -S "$bin" 2>/dev/null | cut -d: -f1 | head -1)"
  pv="$( [ -n "$pkg" ] && dpkg-query -W -f='${Version}' "$pkg" 2>/dev/null)"
  st=ok; grep -qE 'php.*\(deleted\)' "/proc/$pid/maps" 2>/dev/null && st=stale
  echo "php=$ver|$svc|$pv|$st"
done
if [ "$found" = 0 ] && systemctl is-active --quiet apache2 2>/dev/null && ls /etc/apache2/mods-enabled/php*.load >/dev/null 2>&1; then
  pid="$(systemctl show -p MainPID --value apache2)"
  st=ok; grep -qE 'php.*\(deleted\)' "/proc/$pid/maps" 2>/dev/null && st=stale
  echo "php=$(php -v 2>/dev/null | awk 'NR==1 {print $2}')|apache2 mod_php||$st"; found=1
fi
[ "$found" = 0 ] && command -v php >/dev/null 2>&1 && echo "php=$(php -v 2>/dev/null | awk 'NR==1 {print $2}')|cli only||ok"
for w in nginx apache2 lshttpd caddy; do systemctl is-active --quiet "$w" 2>/dev/null && echo "web=$w"; done

# --- Websites: virtual hosts and the certificates they use
NGX=""; refs=""
if command -v nginx >/dev/null 2>&1 && systemctl is-active --quiet nginx 2>/dev/null; then
  NGX="$(timeout 10 nginx -T 2>/dev/null)"
  printf '%s\n' "$NGX" | awk '
    function flush() { if (names != "") print "vhost=nginx|" names "|" root "|" ssl; names = ""; root = ""; ssl = 0 }
    /^[[:space:]]*#/ { next }
    /^[[:space:]]*server[[:space:]]*\{/ { flush() }
    /^[[:space:]]*server_name[[:space:]]/ { l = $0; sub(/^[[:space:]]*server_name[[:space:]]+/, "", l); sub(/;.*/, "", l); names = (names == "" ? l : names " " l) }
    /^[[:space:]]*root[[:space:]]/ { if (root == "") { r = $2; sub(/;.*/, "", r); root = r } }
    /^[[:space:]]*listen[^;]*(443|ssl)/ { ssl = 1 }
    END { flush() }' | sort -u | head -80
  refs="$(printf '%s\n' "$NGX" | awk '/^[[:space:]]*ssl_certificate[[:space:]]/ { c = $2; sub(/;.*/, "", c); print c }')"
fi
if [ -d /etc/apache2/sites-enabled ] && systemctl is-active --quiet apache2 2>/dev/null; then
  for f in /etc/apache2/sites-enabled/*; do
    [ -r "$f" ] || continue
    awk '
      tolower($1) ~ /^<virtualhost/ { names = ""; root = ""; ssl = ($0 ~ /:443/) }
      tolower($1) == "servername" || tolower($1) == "serveralias" { for (i = 2; i <= NF; i++) names = names " " $i }
      tolower($1) == "documentroot" { root = $2; gsub(/"/, "", root) }
      tolower($1) == "</virtualhost>" { if (names != "") print "vhost=apache|" substr(names, 2) "|" root "|" ssl }' "$f"
  done | sort -u | head -80
  refs="$refs
$(grep -hi '^[[:space:]]*SSLCertificateFile' /etc/apache2/sites-enabled/* 2>/dev/null | awk '{ gsub(/"/, "", $2); print $2 }')"
fi
refs="$(printf '%s\n' "$refs" | sed 's/^[[:space:]]*//' | grep -v '^$' | sort -u)"
for c in $( { printf '%s\n' "$refs"; ls -1 /etc/letsencrypt/live/*/fullchain.pem 2>/dev/null; } | grep -v '^$' | sort -u | head -40); do
  [ -r "$c" ] || continue
  end="$(openssl x509 -enddate -noout -in "$c" 2>/dev/null | cut -d= -f2)"
  [ -n "$end" ] || continue
  ts="$(date -d "$end" +%s 2>/dev/null)"
  sans="$(openssl x509 -noout -ext subjectAltName -in "$c" 2>/dev/null | grep -o 'DNS:[^,]*' | sed 's/DNS://' | tr '\n' ',' | sed 's/,$//')"
  used=0; printf '%s\n' "$refs" | grep -qxF "$c" && used=1
  echo "cert=$c|$ts|$used|$sans"
done
if ls -d /etc/letsencrypt/live/*/ >/dev/null 2>&1; then
  if systemctl is-active --quiet certbot.timer 2>/dev/null || systemctl is-active --quiet snap.certbot.renew.timer 2>/dev/null || [ -f /etc/cron.d/certbot ]; then
    echo "certbot=on"; else echo "certbot=off"; fi
fi

# --- Services: failed systemd units, Docker containers, PM2 apps, language runtimes
systemctl --failed --no-legend --plain 2>/dev/null | awk 'NF { print "failed=" $1 }' | head -20
# logrotate config errors (e.g. two files rotating the same log). -d is a dry run: no rotation, no state file update.
if [ "$(id -u)" = 0 ] && command -v logrotate >/dev/null 2>&1 && [ -r /etc/logrotate.conf ]; then
  timeout 20 logrotate -d /etc/logrotate.conf 2>&1 | grep '^error:' | grep -v 'found error in file' | sort -u | head -5 | sed 's/^error: */logrotate=/'
  dpkg-query -W -f='${Conffiles}\n' 2>/dev/null | awk '$1 ~ /^\/etc\/logrotate\.d\// && $NF == "obsolete" {print $1}' | sort -u \
    | while read -r f; do [ -f "$f" ] && echo "lrobsolete=$f"; done
fi
if command -v docker >/dev/null 2>&1 && systemctl is-active --quiet docker 2>/dev/null; then
  ids="$(docker ps -aq 2>/dev/null | head -60)"
  [ -n "$ids" ] && timeout 15 docker inspect -f '{{.Name}}|{{.State.Status}}|{{.State.ExitCode}}|{{if .State.Health}}{{.State.Health.Status}}{{end}}|{{.HostConfig.RestartPolicy.Name}}|{{.Config.Image}}' $ids 2>/dev/null | sed 's/^\///; s/^/ctr=/'
fi
if command -v pm2 >/dev/null 2>&1 && command -v node >/dev/null 2>&1; then
  for d in /root/.pm2 /home/*/.pm2; do
    [ -S "$d/rpc.sock" ] || continue   # only ask a PM2 that is already running; never start one
    PM2_HOME="$d" U="$(stat -c %U "$d")" timeout 15 pm2 jlist 2>/dev/null | U="$(stat -c %U "$d")" timeout 10 node -e '
      let s = ""; process.stdin.on("data", d => s += d).on("end", () => { try {
        for (const p of JSON.parse(s.slice(s.indexOf("[")))) { const e = p.pm2_env || {};
          console.log("pm2=" + (p.name || "") + "|" + (e.status || "") + "|" + (e.restart_time || 0) + "|" + process.env.U + "|" + (e.node_version || "")) }
      } catch (err) {} })'
  done
fi
command -v node >/dev/null 2>&1 && echo "rt=Node.js|$(node -v 2>/dev/null | sed 's/^v//')|$(command -v node)"
for d in /root/.nvm/versions/node/* /home/*/.nvm/versions/node/*; do [ -x "$d/bin/node" ] && echo "rt=Node.js|${d##*/v}|$d (nvm)"; done 2>/dev/null | head -10
command -v python3 >/dev/null 2>&1 && echo "rt=Python|$(python3 -V 2>&1 | awk '{print $2}')|$(command -v python3)"
command -v ruby >/dev/null 2>&1 && echo "rt=Ruby|$(ruby -v 2>/dev/null | awk '{print $2}')|$(command -v ruby)"
command -v go >/dev/null 2>&1 && echo "rt=Go|$(go version 2>/dev/null | awk '{print $3}' | sed 's/^go//')|$(command -v go)"
command -v java >/dev/null 2>&1 && echo "rt=Java|$(java -version 2>&1 | awk -F'"' 'NR==1 {print $2}')|$(command -v java)"
command -v composer >/dev/null 2>&1 && echo "rt=Composer|$(composer --version 2>/dev/null | awk '{print $3}')|$(command -v composer)"

# --- WP-CLI itself: version, path, and whether a system package owns it
if command -v wp >/dev/null 2>&1; then
  wpbin="$(readlink -f "$(command -v wp)")"
  wpsrc=phar; dpkg -S "$wpbin" >/dev/null 2>&1 && wpsrc=pkg
  echo "wpcli=$(timeout 15 wp --allow-root --version </dev/null 2>/dev/null | awk '{print $2}')|$wpbin|$wpsrc"
fi

# --- WordPress: version from each install; plugin/theme updates via WP-CLI (cached data only, no update check)
n=0
for d in $( { printf '%s\n' "$NGX" | awk '/^[[:space:]]*root[[:space:]]/ { r = $2; sub(/;.*/, "", r); print r }'
              grep -hi '^[[:space:]]*DocumentRoot' /etc/apache2/sites-enabled/* 2>/dev/null | awk '{ gsub(/"/, "", $2); print $2 }'
              find /var/www /srv /home -maxdepth 4 -name wp-config.php -printf '%h\n' 2>/dev/null; } | grep -v '^$' | sed 's:/*$::' | sort -u); do
  [ -f "$d/wp-includes/version.php" ] || continue
  n=$((n + 1)); [ "$n" -le 10 ] || break
  v="$(awk -F"'" '/^\$wp_version/ { print $2 }' "$d/wp-includes/version.php")"
  cli=0; plugins=""; themes=""
  if command -v wp >/dev/null 2>&1; then
    owner="$(stat -c %U "$d/wp-includes/version.php")"
    if [ "$owner" = root ]; then W="wp --allow-root"; else W="runuser -u $owner -- wp"; fi
    flags="--path=$d --skip-update-check --skip-plugins --skip-themes --quiet --format=csv"
    if out="$(timeout 25 $W plugin list $flags --update=available --fields=name,version,update_version </dev/null 2>/dev/null)"; then
      cli=1
      plugins="$(printf '%s\n' "$out" | tail -n +2 | tr '\n' ';')"
      themes="$(timeout 25 $W theme list $flags --update=available --fields=name,version,update_version </dev/null 2>/dev/null | tail -n +2 | tr '\n' ';')"
    else
      cli=2
    fi
  fi
  echo "wp=$d|$v|$cli|$plugins|$themes"
done
echo "done=1"
